//! Tailscale, the private network between the user's devices. Its state is read here without any rights. Changes go
//! through the helper, and signing in happens in the user's own browser.

use std::{
    net::IpAddr,
    path::Path,
    process::{Command, Stdio},
};

use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::ollama::{Busy, Work, help};

const PROGRAM: &str = "/usr/bin/tailscale";
/// Written by the helper when it installs Tailscale.
const OURS: &str = "/etc/systemd/system/tailscaled.service.d/aidirectio.conf";
/// Written by the helper while other devices may connect.
const OPEN: &str = "/etc/systemd/system/tailscaled.service.d/aidirectio-door.conf";
const CERTIFICATES: &str = "https://console.tailscale.com/admin/dns";
const CONSOLE: &str = "https://console.tailscale.com/admin/machines";
const SIGN_IN: &str = "https://login.tailscale.com/";
/// From here on, connections are quantum-safe and Tailscale says so.
const NEW_ENOUGH: [u32; 3] = [1, 106, 5];
const QUANTUM_SAFE: &str = "wg-v1-ts-pqh-v1";

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    Missing,
    /// Installed, but its service doesn't answer.
    Off,
    SignedOut,
    /// The page to sign in is ready.
    Waiting,
    /// Whoever looks after the network has to allow this computer.
    Approval,
    Starting,
    /// Signed in, but switched off by the user.
    Paused,
    Connected,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Safety {
    QuantumSafe,
    Ordinary,
    /// There was no connection yet.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Device {
    name: String,
    system: String,
    online: bool,
    safety: Safety,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tailscale {
    stage: Stage,
    version: Option<String>,
    outdated: bool,
    /// Installed by AIDirectio.
    ours: bool,
    /// No other device may connect to this computer. Unknown if Tailscale doesn't say.
    closed: Option<bool>,
    account: Option<String>,
    devices: Vec<Device>,
    /// This computer's name in the private network, such as `home`, and the whole of it.
    name: Option<String>,
    pub(crate) full_name: Option<String>,
    #[serde(skip)]
    pub(crate) address: Option<IpAddr>,
    /// The network allows certificates, which browsers need.
    certificates: bool,
    /// Devices the user allowed can reach AIDirectio, and nothing else.
    pub(crate) open: bool,
}

fn ask(arguments: &[&str]) -> Option<String> {
    let answer = Command::new("/usr/bin/timeout")
        .args(["5", PROGRAM])
        .args(arguments)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    answer
        .status
        .success()
        .then(|| String::from_utf8_lossy(&answer.stdout).into())
}

fn status() -> Option<Value> {
    serde_json::from_str(&ask(&["status", "--json"])?).ok()
}

#[tauri::command(async)]
pub fn tailscale() -> Tailscale {
    let there = Path::new(PROGRAM).exists();
    let mut found = there
        .then(status)
        .flatten()
        .map_or_else(nothing, |status| read(&status));
    if !there {
        found.stage = Stage::Missing;
    }
    found.ours = there && Path::new(OURS).exists();
    if found.stage == Stage::Connected {
        found.closed = ask(&["get", "shields-up"]).and_then(|text| text.trim().parse().ok());
    }
    found.open = found.ours && found.closed == Some(false) && Path::new(OPEN).exists();
    found
}

/// For the log: only its version and state.
pub fn in_short() -> String {
    let found = tailscale();
    let ours = if found.ours {
        ""
    } else {
        ", not installed by AIDirectio"
    };
    match found.stage {
        Stage::Missing => "Not installed".into(),
        stage => format!("{} ({stage:?}{ours})", found.version.as_deref().unwrap_or("Unknown")),
    }
}

/// How the computers in the private network are called, which the log must not show.
pub fn names() -> Vec<String> {
    let found = tailscale();
    let devices = found.devices.into_iter().map(|one| one.name);
    devices
        .chain(found.name)
        .chain(found.full_name)
        .chain(found.account)
        .collect()
}

fn nothing() -> Tailscale {
    Tailscale {
        stage: Stage::Off,
        version: None,
        outdated: false,
        ours: false,
        closed: None,
        account: None,
        devices: vec![],
        name: None,
        full_name: None,
        address: None,
        certificates: false,
        open: false,
    }
}

fn read(status: &Value) -> Tailscale {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let version = text(&status["Version"]);
    let version = version.split('-').next().unwrap_or_default().to_string();
    let stage = match status["BackendState"].as_str().unwrap_or_default() {
        "Running" => Stage::Connected,
        "Stopped" => Stage::Paused,
        "NeedsMachineAuth" => Stage::Approval,
        "NeedsLogin" if page(status).is_some() => Stage::Waiting,
        "NeedsLogin" => Stage::SignedOut,
        "Starting" | "NoState" => Stage::Starting,
        _ => Stage::Off,
    };
    let own = &status["Self"]["UserID"];
    let devices = status["Peer"].as_object().into_iter().flat_map(|all| all.values());
    let mut devices: Vec<_> = devices
        // Not what other people share, nor Tailscale's own services.
        .filter(|one| one["UserID"] == *own)
        .map(|one| Device {
            name: match text(&one["DNSName"]).split('.').next() {
                Some(name) if !name.is_empty() => name.into(),
                _ => text(&one["HostName"]),
            },
            system: text(&one["OS"]),
            online: one["Online"] == true,
            // The first is only there while a connection lasts, and in older versions.
            safety: match [&one["Protocol"], &one["LastProtocol"]].map(|one| one.as_str().unwrap_or_default()) {
                [QUANTUM_SAFE, _] | ["", QUANTUM_SAFE] => Safety::QuantumSafe,
                ["", ""] => Safety::Unknown,
                _ => Safety::Ordinary,
            },
        })
        .collect();
    devices.sort_by(|one, other| (!one.online, &one.name).cmp(&(!other.online, &other.name)));
    let full_name = text(&status["Self"]["DNSName"]).trim_end_matches('.').to_string();
    // It becomes part of an address, so nothing unusual may be in it.
    let plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-.".contains(&byte);
    let full_name = Some(full_name).filter(|name| name.contains('.') && name.bytes().all(plain));
    let mut addresses = status["Self"]["TailscaleIPs"].as_array().into_iter().flatten();
    Tailscale {
        stage,
        name: full_name.as_ref().and_then(|name| Some(name.split('.').next()?.into())),
        address: addresses.find_map(|one| one.as_str()?.parse().ok()),
        certificates: status["CertDomains"].as_array().is_some_and(|all| !all.is_empty()),
        full_name,
        outdated: is_old(&version),
        version: Some(version),
        account: status["User"][own.to_string()]["LoginName"].as_str().map(Into::into),
        devices,
        ..nothing()
    }
}

fn is_old(version: &str) -> bool {
    let mut parts = version.split('.').map(|part| part.parse().unwrap_or(0));
    let parts: [u32; 3] = std::array::from_fn(|_| parts.next().unwrap_or(0));
    parts < NEW_ENOUGH
}

/// The page to sign in. Only Tailscale's own site is ever opened.
fn page(status: &Value) -> Option<&str> {
    let page = status["AuthURL"].as_str()?;
    let rest = page.strip_prefix(SIGN_IN)?;
    let plain = rest
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"/-_".contains(&byte));
    (plain && !rest.is_empty()).then_some(page)
}

#[tauri::command(async)]
pub fn open_tailscale_sign_in() -> bool {
    status().as_ref().and_then(page).is_some_and(crate::browse)
}

/// The page where the user allows certificates for the network.
#[tauri::command(async)]
pub fn open_tailscale_certificates() -> bool {
    crate::browse(CERTIFICATES)
}

/// Where the user looks after the whole network: devices, names, and who may join.
#[tauri::command(async)]
pub fn open_tailscale_console() -> bool {
    crate::browse(CONSOLE)
}

/// Installs it if it's missing, then asks for a page to sign in.
#[tauri::command(async)]
pub fn set_up_tailscale(work: State<Work>) -> Result<(), &'static str> {
    let _busy = Busy::start(&work)?;
    let there = Path::new(PROGRAM).exists();
    let action = if there {
        "connect-tailscale"
    } else {
        "install-tailscale"
    };
    help(&[action], Stdio::null(), |_| {}).map_err(word)
}

#[tauri::command(async)]
pub fn remove_tailscale(work: State<Work>) -> Result<(), &'static str> {
    let _busy = Busy::start(&work)?;
    help(&["remove-tailscale"], Stdio::null(), |_| {}).map_err(word)
}

pub(crate) fn word(problem: &'static str) -> &'static str {
    if problem == "failed" {
        "tailscale-failed"
    } else {
        problem
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_stage_is_told_apart() {
        let stage = |state: &str, page: &str| read(&json!({ "BackendState": state, "AuthURL": page })).stage;
        assert_eq!(stage("NeedsLogin", ""), Stage::SignedOut);
        assert_eq!(
            stage("NeedsLogin", "https://login.tailscale.com/a/0123ab"),
            Stage::Waiting
        );
        assert_eq!(stage("Running", ""), Stage::Connected);
        assert_eq!(stage("Stopped", ""), Stage::Paused);
        assert_eq!(stage("NeedsMachineAuth", ""), Stage::Approval);
        assert_eq!(stage("something new", ""), Stage::Off);
        for bad in [
            "https://login.tailscale.com.evil.example/a/1",
            "http://login.tailscale.com/a/1",
            "https://login.tailscale.com/a/1?next=https://evil.example",
            "https://login.tailscale.com/",
            "--help",
        ] {
            assert_eq!(stage("NeedsLogin", bad), Stage::SignedOut, "{bad}");
        }
    }

    #[test]
    fn shows_own_devices_and_how_safe_their_connection_is() {
        let device = |name: &str, user: u32, online: bool, now: &str, last: &str| {
            let full = format!("{name}.tail1.ts.net.");
            json!({ "HostName": "localhost", "DNSName": full, "OS": "android", "UserID": user, "Online": online,
                "Protocol": now, "LastProtocol": last })
        };
        let found = read(&json!({
            "Version": "1.106.7-tabc-gdef",
            "BackendState": "Running",
            "Self": { "UserID": 5, "DNSName": "home.tail1.ts.net.", "TailscaleIPs": ["100.64.0.1", "fd7a::1"] },
            "CertDomains": ["home.tail1.ts.net"],
            "User": { "5": { "LoginName": "me@example.com" } },
            "Peer": {
                "a": device("tablet", 5, false, "", ""),
                "b": device("phone", 5, true, "", QUANTUM_SAFE),
                "c": device("friend", 6, true, "", ""),
                "d": device("laptop", 5, true, "wg-v1", QUANTUM_SAFE),
            },
        }));
        assert_eq!((found.version.as_deref(), found.outdated), (Some("1.106.7"), false));
        assert_eq!(found.name.as_deref(), Some("home"));
        assert_eq!(found.full_name.as_deref(), Some("home.tail1.ts.net"));
        assert_eq!(
            (found.address, found.certificates),
            (Some([100, 64, 0, 1].into()), true)
        );
        for bad in ["home", "home.x/#", ""] {
            assert_eq!(read(&json!({ "Self": { "DNSName": bad } })).full_name, None, "{bad}");
        }
        assert_eq!(found.account.as_deref(), Some("me@example.com"));
        let devices: Vec<_> = found
            .devices
            .iter()
            .map(|one| (one.name.as_str(), one.safety))
            .collect();
        assert_eq!(
            devices,
            [
                ("laptop", Safety::Ordinary),
                ("phone", Safety::QuantumSafe),
                ("tablet", Safety::Unknown)
            ]
        );
    }

    #[test]
    fn old_versions_are_noticed() {
        let old = ["1.102.5", "1.106.4", "0.9", ""].map(is_old);
        let new = ["1.106.5", "1.107.0", "2.0.0"].map(is_old);
        assert_eq!((old, new), ([true; 4], [false; 3]));
    }
}
