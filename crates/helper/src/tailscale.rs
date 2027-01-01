//! Installs Tailscale from its official packages, asks it for a sign-in, and removes it again. The system's own package
//! manager does the work, so it checks every package and keeps Tailscale up to date later. The key it checks with is
//! built in. A Tailscale that the user installed is never changed.

use std::{fs, path::Path};

use crate::install::{Installer, Problem, delete};

pub(crate) const PROGRAM: &str = "usr/bin/tailscale";
/// Also tells that this Tailscale is from us. It keeps it from sending its log, with addresses and times, to its makers.
pub(crate) const OURS: &str = "etc/systemd/system/tailscaled.service.d/aidirectio.conf";
const NO_LOGS: &str = "[Service]\nEnvironment=TS_NO_LOGS_NO_SUPPORT=true\n";

/// Fingerprint 2596 A99E AAB3 3821 893C 0A79 458C A832 957F 5868, for all systems.
const KEY: &[u8] = include_bytes!("../keys/tailscale.gpg");
const KEY_AS_TEXT: &[u8] = include_bytes!("../keys/tailscale.asc");
const KEY_NAME: &str = "2596a99eaab33821893c0a79458ca832957f5868";
const APT_KEY: &str = "usr/share/keyrings/tailscale-archive-keyring.gpg";
const APT_LIST: &str = "etc/apt/sources.list.d/tailscale.list";
const DNF_KEY: &str = "etc/pki/rpm-gpg/RPM-GPG-KEY-aidirectio-tailscale";
const DNF_LIST: &str = "etc/yum.repos.d/tailscale.repo";

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum System {
    Fedora,
    /// Debian or Ubuntu, with the name of its release.
    Apt(&'static str, String),
    Arch,
}

pub(crate) fn system(root: &Path) -> Option<System> {
    // Read-only systems such as Silverblue install in another way.
    if root.join("run/ostree-booted").exists() {
        return None;
    }
    let about = fs::read_to_string(root.join("etc/os-release")).ok()?;
    let value = |name: &str| {
        let line = about
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))?;
        Some(line.trim_matches(['"', '\'']).to_string())
    };
    let id = value("ID")?;
    let like = value("ID_LIKE").unwrap_or_default();
    let is = |name: &str| id == name || like.split_whitespace().any(|one| one == name);
    let apt = |name, codename: Option<String>| {
        let codename = codename.or_else(|| value("VERSION_CODENAME"))?;
        let plain = !codename.is_empty() && codename.bytes().all(|byte| byte.is_ascii_lowercase());
        plain.then_some(System::Apt(name, codename))
    };
    if id == "fedora" {
        Some(System::Fedora)
    } else if is("ubuntu") {
        apt("ubuntu", value("UBUNTU_CODENAME"))
    } else if is("debian") {
        apt("debian", value("DEBIAN_CODENAME"))
    } else if is("arch") {
        Some(System::Arch)
    } else {
        None
    }
}

impl Installer {
    pub fn install_tailscale(&self) -> Result<(), Problem> {
        let _lock = self.lock()?;
        let system = system(&self.root).ok_or(Problem::NotSupported)?;
        if !self.at(PROGRAM).exists() {
            let installed = self.add_tailscale(&system);
            // If only the last step failed, it stays, closed as it should be, and the next try goes on from there.
            if installed.is_err() && !self.at(PROGRAM).exists() {
                self.clear_tailscale(&system)?;
            }
            installed?;
        }
        self.sign_in()
    }

    fn add_tailscale(&self, system: &System) -> Result<(), Problem> {
        // Before anything starts it.
        self.write(OURS, NO_LOGS.as_bytes(), 0o644)?;
        match system {
            System::Fedora => {
                self.write(DNF_KEY, KEY_AS_TEXT, 0o644)?;
                let list = format!(
                    "[tailscale-stable]\nname=Tailscale stable\n\
                     baseurl=https://pkgs.tailscale.com/stable/fedora/$basearch\nenabled=1\ntype=rpm\n\
                     repo_gpgcheck=1\ngpgcheck=1\ngpgkey=file:///{DNF_KEY}\n"
                );
                self.write(DNF_LIST, list.as_bytes(), 0o644)?;
                self.must("dnf", &["-y", "install", "tailscale"])?;
            }
            System::Apt(name, codename) => {
                self.write(APT_KEY, KEY, 0o644)?;
                let list =
                    format!("deb [signed-by=/{APT_KEY}] https://pkgs.tailscale.com/stable/{name} {codename} main\n");
                self.write(APT_LIST, list.as_bytes(), 0o644)?;
                self.must("apt-get", &["update"])?;
                self.apt(&["install", "tailscale", "tailscale-archive-keyring"])?;
            }
            // In Arch's own packages. Only "-S", because a partial update can break Arch.
            System::Arch => self.must("pacman", &["-S", "--noconfirm", "--needed", "tailscale"])?,
        }
        self.must("systemctl", &["daemon-reload"])?;
        self.must("systemctl", &["enable", "--now", "tailscaled.service"])
    }

    /// Another program may be installing updates, so it waits for a while.
    pub(crate) fn apt(&self, action: &[&str]) -> Result<(), Problem> {
        let quiet = [
            "DEBIAN_FRONTEND=noninteractive",
            "apt-get",
            "-y",
            "-o",
            "DPkg::Lock::Timeout=120",
        ];
        self.must("env", &[&quiet, action].concat())
    }

    pub fn connect_tailscale(&self) -> Result<(), Problem> {
        let _lock = self.lock()?;
        if !self.at(PROGRAM).exists() {
            return Err(Problem::Step("Tailscale isn't installed.".into()));
        }
        self.must("systemctl", &["start", "tailscaled.service"])?;
        self.sign_in()
    }

    /// Asks Tailscale for a page to sign in, and ends. Tailscale goes on by itself once the user has signed in there.
    fn sign_in(&self) -> Result<(), Problem> {
        let mut arguments = vec!["up", "--timeout=10s"];
        if self.at(OURS).exists() {
            // No other device may connect to this computer, and the system goes on looking up names as before. Setting
            // these beforehand isn't enough: this forgets them on a computer that isn't signed in.
            arguments.extend(["--reset", "--accept-dns=false"]);
            // If the door is open, our firewall rule closes everything else.
            arguments.extend((!self.is_open()).then_some("--shields-up"));
        }
        // It usually ends before the user has signed in, which is no fault: the page is ready within a second or two.
        self.attempt("tailscale", &arguments);
        Ok(())
    }

    /// Only if it's from us.
    pub fn remove_tailscale(&self) -> Result<(), Problem> {
        let _lock = self.lock()?;
        if !self.at(OURS).exists() {
            return Err(Problem::Step("This Tailscale isn't from AIDirectio.".into()));
        }
        let system = system(&self.root).ok_or(Problem::NotSupported)?;
        // What stays open is closed below, once Tailscale is gone.
        let _ = self.shut();
        // Without the internet, only this computer forgets the sign-in.
        self.attempt("timeout", &["20", "tailscale", "logout"]);
        self.attempt("systemctl", &["disable", "--now", "tailscaled.service"]);
        match system {
            System::Fedora => self.must("dnf", &["-y", "remove", "tailscale"])?,
            System::Apt(..) => self.apt(&["purge", "tailscale", "tailscale-archive-keyring"])?,
            System::Arch => self.must("pacman", &["-R", "--noconfirm", "tailscale"])?,
        }
        self.clear_tailscale(&system)
    }

    /// What we wrote, and what Tailscale kept.
    fn clear_tailscale(&self, system: &System) -> Result<(), Problem> {
        self.shut()?;
        match system {
            System::Fedora => {
                self.attempt("rpmkeys", &["--delete", KEY_NAME]);
                delete(&self.at(DNF_LIST))?;
                delete(&self.at(DNF_KEY))?;
            }
            System::Apt(..) => {
                delete(&self.at(APT_LIST))?;
                delete(&self.at(APT_KEY))?;
            }
            System::Arch => {}
        }
        if !self.at(PROGRAM).exists() {
            for kept in ["var/lib/tailscale", "var/cache/tailscale"] {
                delete(&self.at(kept))?;
            }
        }
        delete(self.at(OURS).parent().expect("it has a folder"))?;
        self.attempt("systemctl", &["daemon-reload"]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::tests::Computer;

    fn computer(name: &str, about: &str) -> Computer {
        let computer = Computer::new(&format!("tailscale-{name}"));
        fs::write(computer.root.join("etc/os-release"), about).unwrap();
        computer
    }

    #[test]
    fn knows_the_systems_it_can_do() {
        let apt = |name, codename: &str| Some(System::Apt(name, codename.into()));
        for (about, expected) in [
            ("ID=fedora\n", Some(System::Fedora)),
            ("ID=debian\nVERSION_CODENAME=trixie\n", apt("debian", "trixie")),
            (
                "ID=ubuntu\nID_LIKE=debian\nVERSION_CODENAME=noble\n",
                apt("ubuntu", "noble"),
            ),
            (
                "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\nVERSION_CODENAME=zara\nUBUNTU_CODENAME=noble\n",
                apt("ubuntu", "noble"),
            ),
            ("ID=arch\n", Some(System::Arch)),
            ("ID=endeavouros\nID_LIKE=arch\n", Some(System::Arch)),
            ("ID=debian\nVERSION_CODENAME=\"x main\"\n", None),
            ("ID=debian\n", None),
            ("ID=rocky\nID_LIKE=\"rhel fedora\"\n", None),
        ] {
            assert_eq!(system(&computer("systems", about).root), expected, "{about}");
        }
    }

    #[test]
    fn installs_closed_and_leaves_nothing_behind() {
        for (name, about, install, remove) in [
            (
                "fedora",
                "ID=fedora\n",
                "dnf -y install tailscale",
                "dnf -y remove tailscale",
            ),
            (
                "debian",
                "ID=debian\nVERSION_CODENAME=trixie\n",
                "env DEBIAN_FRONTEND=noninteractive apt-get -y -o DPkg::Lock::Timeout=120 install tailscale \
                 tailscale-archive-keyring",
                "env DEBIAN_FRONTEND=noninteractive apt-get -y -o DPkg::Lock::Timeout=120 purge tailscale \
                 tailscale-archive-keyring",
            ),
            (
                "arch",
                "ID=arch\n",
                "pacman -S --noconfirm --needed tailscale",
                "pacman -R --noconfirm tailscale",
            ),
        ] {
            let computer = computer(name, about);
            let before = computer.files();
            let installer = computer.installer("");
            installer.install_tailscale().unwrap();
            let place = |action: &str| computer.ran.borrow().iter().position(|one| one == action);
            let up = place("tailscale up --timeout=10s --reset --accept-dns=false --shields-up");
            assert!(place(install).is_some() && place(install) < up, "{name}");
            assert!(
                fs::read_to_string(computer.root.join(OURS))
                    .unwrap()
                    .contains("TS_NO_LOGS_NO_SUPPORT=true")
            );
            installer.remove_tailscale().unwrap();
            assert!(place(remove).is_some());
            let mut after = computer.files();
            after.retain(|file| !file.ends_with("aidirectio-helper.lock"));
            assert_eq!(after, before, "{name}");
        }
    }

    #[test]
    fn a_tailscale_of_the_user_is_not_changed() {
        let computer = computer("theirs", "ID=fedora\n");
        fs::create_dir_all(computer.root.join("usr/bin")).unwrap();
        fs::write(computer.root.join(PROGRAM), "").unwrap();
        let installer = computer.installer("");
        installer.install_tailscale().unwrap();
        installer.connect_tailscale().unwrap();
        assert!(installer.remove_tailscale().is_err());
        assert!(!computer.root.join(DNF_LIST).exists());
        let ran = computer.ran.borrow();
        assert!(
            ran.iter()
                .all(|one| one == "tailscale up --timeout=10s" || one == "systemctl start tailscaled.service")
        );
    }

    #[test]
    fn a_failed_installation_is_undone() {
        let computer = computer("fails", "ID=fedora\n");
        let before = computer.files();
        let mut installer = computer.installer("");
        installer.run = Box::new(|program, _| (program != "dnf").then_some(()).ok_or_else(String::new));
        assert!(installer.install_tailscale().is_err());
        let mut after = computer.files();
        after.retain(|file| !file.ends_with("aidirectio-helper.lock"));
        assert_eq!(after, before);
        fs::write(computer.root.join("etc/os-release"), "ID=rocky\n").unwrap();
        assert!(matches!(installer.install_tailscale(), Err(Problem::NotSupported)));
    }
}
