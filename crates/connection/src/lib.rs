//! Whether this home has an internet address of its own. `router` asks the router, one outside server says which
//! address it sees, and `judge` decides what that means, so every case can be tested without having it. Nothing is
//! changed, kept or written to a log.

mod router;

use std::{
    fs,
    net::Ipv4Addr,
    path::Path,
    process::{Command, Stdio},
    thread,
};

use serde::Serialize;

pub use router::Router;

/// Made for this question, open source, and says that it keeps no records. It answers over IPv4 only.
const OUTSIDE: &str = "https://api.ipify.org";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Home {
    /// There is no connection, or the outside server doesn't answer.
    Offline,
    /// A VPN is on. The outside would see its address, so nobody was asked.
    Vpn,
    /// This computer is on the internet without a router in between.
    Direct,
    /// The router has the address that the outside sees.
    Own,
    /// The router's address is from the range that providers use for sharing (CGNAT).
    Shared,
    /// The router isn't on the internet itself: the provider shares addresses in another way, or there is a second
    /// router or a VPN on the router.
    Behind,
    /// The router doesn't tell.
    Unsure,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub home: Home,
    /// What the outside server saw.
    pub outside: Option<Ipv4Addr>,
    /// What the router says it has.
    pub router: Option<Ipv4Addr>,
    /// Where the router's own page is.
    pub gateway: Option<Ipv4Addr>,
    /// This computer also has an address of the newer kind.
    pub ipv6: bool,
    /// The router lets programs in the home open ports.
    pub upnp: bool,
}

/// The way from here to the internet, as the system would take it now.
#[derive(Debug, Clone, PartialEq)]
struct Route {
    device: String,
    gateway: Option<Ipv4Addr>,
    source: Ipv4Addr,
}

/// Asks the router and, unless a VPN is on, the outside server. Takes a few seconds.
pub fn check() -> Report {
    let mut report = Report {
        home: Home::Offline,
        outside: None,
        router: None,
        gateway: None,
        ipv6: has_ipv6(),
        upnp: false,
    };
    let Some(route) = route("-4", "1.1.1.1").and_then(|text| parse(&text)) else {
        return report;
    };
    if is_vpn(Path::new("/sys/class/net"), &route.device) {
        report.home = Home::Vpn;
        return report;
    }
    report.gateway = route.gateway;
    let asking = thread::spawn(|| aidirectio_download::quiet_text(OUTSIDE, 64).ok());
    let (router, upnp) = match route.gateway {
        Some(gateway) => router::ask(gateway, route.source),
        // A dial-up connection: what this computer has is what a router would have.
        None => (Router::Has(route.source), false),
    };
    let outside = asking.join().ok().flatten();
    report.outside = outside.and_then(|text| String::from_utf8(text).ok()?.trim().parse().ok());
    report.upnp = upnp;
    if let Router::Has(address) = router {
        report.router = Some(address);
    }
    report.home = match report.outside {
        None => Home::Offline,
        Some(outside) if outside == route.source => Home::Direct,
        Some(outside) => judge(outside, router),
    };
    report
}

/// What it means that the outside sees one address and the router has another.
pub fn judge(outside: Ipv4Addr, router: Router) -> Home {
    match router {
        Router::Silent => Home::Unsure,
        Router::HasNone => Home::Behind,
        Router::Has(address) if address == outside => Home::Own,
        Router::Has(address) if is_shared(address) => Home::Shared,
        Router::Has(_) => Home::Behind,
    }
}

/// 100.64.0.0/10, set aside for providers that share addresses.
fn is_shared(address: Ipv4Addr) -> bool {
    let [first, second, ..] = address.octets();
    first == 100 && (64..128).contains(&second)
}

/// Asks the system which way it would take. Nothing is sent.
fn route(family: &str, to: &str) -> Option<String> {
    let program = ["/usr/bin/ip", "/usr/sbin/ip"]
        .into_iter()
        .find(|path| Path::new(path).exists())?;
    let answer = Command::new(program)
        .args([family, "-j", "route", "get", to])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    answer
        .status
        .success()
        .then(|| String::from_utf8_lossy(&answer.stdout).into())
}

fn parse(text: &str) -> Option<Route> {
    let all: serde_json::Value = serde_json::from_str(text).ok()?;
    let one = all.get(0)?;
    let address = |name: &str| one[name].as_str()?.parse().ok();
    Some(Route {
        device: one["dev"].as_str()?.into(),
        gateway: address("gateway"),
        source: address("prefsrc")?,
    })
}

fn has_ipv6() -> bool {
    let address = || -> Option<std::net::Ipv6Addr> {
        let all: serde_json::Value = serde_json::from_str(&route("-6", "2606:4700:4700::1111")?).ok()?;
        all.get(0)?["prefsrc"].as_str()?.parse().ok()
    };
    // Only these are valid on the internet.
    address().is_some_and(|address| address.segments()[0] & 0xe000 == 0x2000)
}

fn is_vpn(devices: &Path, device: &str) -> bool {
    let device = devices.join(device);
    let about = fs::read_to_string(device.join("uevent")).unwrap_or_default();
    device.join("tun_flags").exists() || about.lines().any(|line| line == "DEVTYPE=wireguard")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_case_is_told_apart() {
        let outside = Ipv4Addr::new(203, 0, 113, 7);
        for (router, home) in [
            (Router::Has(outside), Home::Own),
            (Router::Has(Ipv4Addr::new(100, 64, 0, 1)), Home::Shared),
            (Router::Has(Ipv4Addr::new(100, 127, 255, 1)), Home::Shared),
            (Router::Has(Ipv4Addr::new(100, 128, 0, 1)), Home::Behind),
            (Router::Has(Ipv4Addr::new(10, 1, 2, 3)), Home::Behind),
            (Router::Has(Ipv4Addr::new(198, 51, 100, 1)), Home::Behind),
            (Router::HasNone, Home::Behind),
            (Router::Silent, Home::Unsure),
        ] {
            assert_eq!(judge(outside, router), home, "{router:?}");
        }
    }

    #[test]
    fn reads_the_way_to_the_internet() {
        let usual = r#"[{"dst":"1.1.1.1","gateway":"192.168.0.1","dev":"eth0","prefsrc":"192.168.0.9","flags":[]}]"#;
        let route = parse(usual).unwrap();
        assert_eq!(route.gateway, Some(Ipv4Addr::new(192, 168, 0, 1)));
        assert_eq!(
            (route.device.as_str(), route.source),
            ("eth0", Ipv4Addr::new(192, 168, 0, 9))
        );
        let tunnel = r#"[{"dst":"1.1.1.1","dev":"wg0","table":"51820","prefsrc":"10.2.0.2"}]"#;
        assert_eq!(parse(tunnel).unwrap().gateway, None);
        for bad in ["", "[]", "[{}]", r#"[{"dev":"eth0"}]"#] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_vpn_is_noticed() {
        let devices = std::env::temp_dir().join(format!("aidirectio-devices-{}", std::process::id()));
        for (name, file, content) in [
            ("eth0", "uevent", "INTERFACE=eth0\n"),
            ("wlo1", "uevent", "DEVTYPE=wlan\n"),
            ("home", "uevent", "DEVTYPE=wireguard\nINTERFACE=home\n"),
            ("work", "tun_flags", "0x1001"),
        ] {
            fs::create_dir_all(devices.join(name)).unwrap();
            fs::write(devices.join(name).join(file), content).unwrap();
        }
        let vpns = ["eth0", "wlo1", "home", "work"].map(|name| is_vpn(&devices, name));
        fs::remove_dir_all(&devices).unwrap();
        assert_eq!(vpns, [false, false, true, true]);
    }
}
