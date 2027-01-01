//! The door for the owner's other devices. Tailscale hands their requests to the gateway's second socket file. The order
//! matters: first a firewall rule closes everything else on this computer to them, and only at the very end does
//! Tailscale accept connections. If anything fails on the way, it all closes again.

use std::{
    fs,
    net::Ipv4Addr,
    thread::sleep,
    time::{Duration, Instant},
};

use crate::{
    REVISION,
    install::{Installer, Problem, UNITS, delete},
    installed_below,
    tailscale::{OURS, PROGRAM, System, system},
};

const RULE: &str = "etc/aidirectio/tailscale.nft";
/// Tailscale can't start without the rule.
const RULE_FIRST: &str = "etc/systemd/system/tailscaled.service.d/aidirectio-door.conf";
const SOCKET: &str = "aidirectio-phone.socket";
const GATEWAY: &str = "aidirectio-gateway.service";
const HOSTS: &str = "etc/hosts";
/// Marks our line in there.
const MARK: &str = "# AIDirectio";
const TARGET: &str = "unix:/run/aidirectio/phone.sock";

/// The computer's name in the private network and on the public list of certificates.
fn is_name(name: &str) -> bool {
    let plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    (1..=30).contains(&name.len()) && name.bytes().all(plain) && !name.starts_with('-') && !name.ends_with('-')
}

/// Whether this computer has the name, or the name with a number because another device has it already.
fn has_name(network: &str, name: &str) -> bool {
    let own = network.split_once("\"Self\"").map_or("", |(_, own)| own);
    let full = own.split_once("\"DNSName\"").map_or("", |(_, rest)| rest);
    let full = full.split('"').nth(1).unwrap_or_default();
    let first = full.split('.').next().unwrap_or_default();
    let more = first
        .strip_prefix(name)
        .map(|more| more.strip_prefix('-').unwrap_or(more));
    !first.is_empty() && more.is_some_and(|more| more.bytes().all(|byte| byte.is_ascii_digit()))
}

/// This computer's line for the file of known names, such as `100.64.0.1 home.tail1.ts.net`.
fn own_line(network: &str) -> Option<String> {
    let (_, own) = network.split_once("\"Self\"")?;
    let own = own.split("\"Peer\"").next()?;
    let after = |word: &str| own.split_once(word).and_then(|(_, rest)| rest.split('"').nth(1));
    let name = after("\"DNSName\"")?.trim_end_matches('.');
    let address: Ipv4Addr = after("\"TailscaleIPs\"")?.parse().ok()?;
    let plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-.".contains(&byte);
    let sound = name.contains('.') && name.len() < 254 && name.bytes().all(plain);
    let [first, second, ..] = address.octets();
    (sound && first == 100 && second & 0b1100_0000 == 64).then(|| format!("{address} {name} {MARK}"))
}

impl Installer {
    /// Lets this computer's own browser find the page. Names are looked up here as before Tailscale, so the private
    /// name would be unknown. Only a convenience: if the file can't be read, it stays as it is.
    pub(crate) fn know_own_name(&self, yes: bool) -> Result<(), Problem> {
        let path = self.at(HOSTS);
        let (false, Ok(before)) = (path.is_symlink(), fs::read_to_string(&path)) else {
            return Ok(());
        };
        let mut after: String = before
            .split_inclusive('\n')
            .filter(|line| !line.trim_end().ends_with(MARK))
            .collect();
        if let Some(line) = own_line(&(self.network)()).filter(|_| yes) {
            if !after.is_empty() && !after.ends_with('\n') {
                after.push('\n');
            }
            after += &line;
            after.push('\n');
        }
        if after != before {
            self.write(HOSTS, after.as_bytes(), 0o644)?;
            self.attempt("restorecon", &["-F", &path.to_string_lossy()]);
        }
        Ok(())
    }

    /// Gives this computer the name that devices will use, and waits until the private network knows it. The page is
    /// tied to that name.
    fn name_computer(&self, name: &str) -> Result<(), Problem> {
        if has_name(&(self.network)(), name) {
            return Ok(());
        }
        self.must("tailscale", &["set", &format!("--hostname={name}")])?;
        let start = Instant::now();
        while !has_name(&(self.network)(), name) {
            if start.elapsed() > Duration::from_secs(20) {
                return Err(Problem::Step("Tailscale didn't take the name.".into()));
            }
            sleep(Duration::from_millis(500));
        }
        Ok(())
    }

    fn only_ours(&self) -> Result<(), Problem> {
        if self.at(OURS).exists() && self.at(PROGRAM).exists() {
            return Ok(());
        }
        Err(Problem::Step("This Tailscale isn't from AIDirectio.".into()))
    }

    pub(crate) fn is_open(&self) -> bool {
        self.at(RULE_FIRST).exists()
    }

    pub fn open_door(&self, name: &str) -> Result<(), Problem> {
        let _lock = self.lock()?;
        self.only_ours()?;
        if !is_name(name) {
            return Err(Problem::Step("This name can't be used.".into()));
        }
        let revision = fs::read_to_string(self.at("opt/aidirectio/REVISION")).unwrap_or_default();
        if installed_below(&self.root).is_none() || revision.trim() != REVISION {
            return Err(Problem::Step("AIDirectio's own parts need an update first.".into()));
        }
        let result = self.open_step_by_step(name);
        if result.is_err() {
            self.shut()?;
        }
        result
    }

    fn open_step_by_step(&self, name: &str) -> Result<(), Problem> {
        if !["usr/bin/nft", "usr/sbin/nft"]
            .iter()
            .any(|path| self.at(path).exists())
        {
            match system(&self.root).ok_or(Problem::NotSupported)? {
                System::Fedora => self.must("dnf", &["-y", "install", "nftables"])?,
                System::Apt(..) => self.apt(&["install", "nftables"])?,
                System::Arch => self.must("pacman", &["-S", "--noconfirm", "--needed", "nftables"])?,
            }
        }
        self.write(RULE, include_bytes!("../units/tailscale.nft"), 0o644)?;
        self.write(
            RULE_FIRST,
            format!("[Service]\nExecStartPre=nft -f /{RULE}\n").as_bytes(),
            0o644,
        )?;
        self.write(
            &format!("{UNITS}/{SOCKET}"),
            include_bytes!("../units/aidirectio-phone.socket"),
            0o644,
        )?;
        let labels = [RULE, RULE_FIRST, &format!("{UNITS}/{SOCKET}")].map(|path| self.at(path));
        for path in labels {
            self.attempt("restorecon", &["-F", &path.to_string_lossy()]);
        }
        self.must("nft", &["-f", &self.at(RULE).to_string_lossy()])?;
        self.must("systemctl", &["daemon-reload"])?;
        self.name_computer(name)?;
        // The gateway gets its socket files when it starts.
        self.must("systemctl", &["stop", GATEWAY])?;
        self.must("systemctl", &["enable", "--now", SOCKET])?;
        // Tailscale fetches the certificate when the first device comes.
        self.must(
            "timeout",
            &["60", "tailscale", "serve", "--bg", "--yes", "--https=443", TARGET],
        )?;
        self.know_own_name(true)?;
        self.must("tailscale", &["set", "--shields-up=false"])
    }

    pub fn close_door(&self) -> Result<(), Problem> {
        let _lock = self.lock()?;
        self.shut()
    }

    /// The other way round: first nobody may connect, and the rule goes last.
    pub(crate) fn shut(&self) -> Result<(), Problem> {
        if !self.is_open() && !self.at(RULE).exists() {
            return Ok(());
        }
        if self.at(PROGRAM).exists() {
            self.attempt("systemctl", &["start", "tailscaled.service"]);
        }
        if self.at(PROGRAM).exists() && !self.attempt("tailscale", &["set", "--shields-up"]) {
            // Then the rule has to stay, and only the page goes.
            self.close_page()?;
            return Err(Problem::Step("Tailscale didn't answer.".into()));
        }
        self.close_page()?;
        self.know_own_name(false)?;
        delete(&self.at(RULE_FIRST))?;
        delete(self.at(RULE).parent().expect("it has a folder"))?;
        self.attempt("systemctl", &["daemon-reload"]);
        self.attempt("nft", &["delete", "table", "inet", "aidirectio"]);
        Ok(())
    }

    fn close_page(&self) -> Result<(), Problem> {
        self.attempt("timeout", &["20", "tailscale", "serve", "--https=443", "off"]);
        self.attempt("systemctl", &["disable", "--now", SOCKET]);
        Ok(delete(&self.at(UNITS).join(SOCKET))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::tests::Computer;

    fn computer(name: &str) -> Computer {
        let computer = Computer::new(&format!("door-{name}"));
        for (path, text) in [
            (PROGRAM, ""),
            ("usr/bin/nft", ""),
            (OURS, ""),
            ("etc/os-release", "ID=fedora\n"),
            ("opt/aidirectio/REVISION", REVISION),
            ("opt/aidirectio/ollama/VERSION", "1"),
        ] {
            let path = computer.root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        computer
    }

    const NETWORK: &str = r#"{ "Self": { "HostName": "x", "DNSName": "home.tail1.ts.net." }, "Peer": {} }"#;

    #[test]
    fn opens_last_and_closes_first() {
        let computer = computer("order");
        let before = computer.files();
        let mut installer = computer.installer("");
        installer.network = Box::new(|| NETWORK.into());
        installer.open_door("home").unwrap();
        let place = |start: &str| {
            computer
                .ran
                .borrow()
                .iter()
                .position(|one| one.starts_with(start))
                .unwrap()
        };
        let open = place("tailscale set --shields-up=false");
        assert!(place("nft -f") < place("timeout 60 tailscale serve") && place("timeout 60 tailscale serve") < open);
        assert_eq!(open + 1, computer.ran.borrow().len());
        assert!(installer.is_open());
        // Turning Tailscale on again leaves it open.
        installer.connect_tailscale().unwrap();
        assert!(!computer.ran.borrow().last().unwrap().contains("shields-up"));
        computer.ran.borrow_mut().clear();
        installer.close_door().unwrap();
        assert!(place("tailscale set --shields-up") < place("nft delete"));
        let mut after = computer.files();
        after.retain(|file| !file.ends_with("aidirectio-helper.lock"));
        assert_eq!(after, before);
    }

    #[test]
    fn a_failure_closes_it_again_and_the_rule_stays_while_tailscale_is_open() {
        for fails in ["nft", "timeout"] {
            let computer = computer(&format!("fails-{fails}"));
            let mut installer = computer.installer("");
            installer.network = Box::new(|| NETWORK.into());
            installer.run = Box::new(move |program, _| (program != fails).then_some(()).ok_or_else(String::new));
            assert!(installer.open_door("home").is_err(), "{fails}");
            assert!(!installer.is_open(), "{fails}");
        }
        let computer = computer("stuck");
        let mut installer = computer.installer("");
        installer.network = Box::new(|| NETWORK.into());
        installer.open_door("home").unwrap();
        installer.run = Box::new(|program, _| (program != "tailscale").then_some(()).ok_or_else(String::new));
        assert!(installer.close_door().is_err());
        assert!(installer.is_open());
        assert!(!computer.root.join(UNITS).join(SOCKET).exists());
        fs::remove_file(computer.root.join(OURS)).unwrap();
        assert!(installer.open_door("home").is_err());
    }

    #[test]
    fn knows_when_the_name_is_there() {
        for (name, expected) in [("home", true), ("hom", false), ("home-2", false), ("x", false)] {
            assert_eq!(has_name(NETWORK, name), expected, "{name}");
        }
        assert!(has_name(&NETWORK.replace("home.", "home-1."), "home"));
        assert!(!has_name(&NETWORK.replace("home.", "home-office."), "home") && !has_name("", "home"));
    }

    #[test]
    fn this_computer_knows_its_own_page_while_the_door_is_open() {
        let network = r#"{ "TailscaleIPs": ["1.1.1.1"], "Self": { "DNSName": "home.tail1.ts.net.", "TailscaleIPs": ["100.64.0.7", "fd7a::1"] }, "Peer": { "TailscaleIPs": ["100.64.0.9"] } }"#;
        let computer = computer("hosts");
        let hosts = computer.root.join(HOSTS);
        let before = "127.0.0.1 localhost\n# mine\n10.0.0.2 printer";
        fs::write(&hosts, before).unwrap();
        let mut installer = computer.installer("");
        installer.network = Box::new(|| network.into());
        for _ in 0..2 {
            installer.open_door("home").unwrap();
            let line = "100.64.0.7 home.tail1.ts.net # AIDirectio\n";
            assert_eq!(fs::read_to_string(&hosts).unwrap(), format!("{before}\n{line}"));
        }
        installer.close_door().unwrap();
        assert_eq!(fs::read_to_string(&hosts).unwrap(), format!("{before}\n"));
        for bad in [
            network.replace("home.tail1", "a b"),
            network.replace("home.tail1", r"a\nb"),
            network.replace("100.64.0.7", "192.168.0.7"),
            network.replace(r#""100.64.0.7", "fd7a::1""#, ""),
            String::new(),
        ] {
            assert_eq!(own_line(&bad), None, "{bad}");
        }
    }

    #[test]
    fn names_are_plain() {
        for good in ["home", "my-ai-2"] {
            assert!(is_name(good), "{good}");
        }
        for bad in ["", "-home", "home-", "Home", "my home", "a.b", "--ssh", &"a".repeat(31)] {
            assert!(!is_name(bad), "{bad}");
        }
    }
}
