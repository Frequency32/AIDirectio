//! What the Security Check asks the system itself. It only reads, and needs no admin rights. `None` means that there was
//! no answer; the page then says so and never calls it safe.

use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::Path,
    process::{Command, Stdio},
};

use aidirectio_gateway::{SOCKET, engines::Engine};
use serde::Serialize;

use crate::engines::installed;

/// Ollama's usual door. AIDirectio's own Ollama isn't there, because it has no network.
const OLLAMA_PORT: u16 = 11434;

#[derive(Serialize)]
pub struct Closed {
    /// Every service of ours runs without a network and can't see home folders, as systemd really runs them.
    services: Option<bool>,
    /// Other people with an account on this computer can't use the gateway.
    only_owner: Option<bool>,
    /// An Ollama that isn't ours takes connections from other devices, unless a firewall stops them.
    other_ollama: Option<bool>,
}

#[tauri::command(async)]
pub fn closed_off() -> Closed {
    let mut services = vec![
        ("aidirectio-gateway.service".to_string(), "aidirectio"),
        ("aidirectio-ollama-bridge.service".to_string(), "aidirectio-ollama"),
    ];
    let engines = Engine::ALL.into_iter().filter(|engine| installed(*engine).is_some());
    services.extend(engines.map(|engine| (format!("aidirectio-{}.service", engine.id()), "aidirectio-ollama")));
    let own = fs::metadata("/proc/self").ok().map(|own| own.uid());
    let socket = fs::metadata(Path::new(SOCKET)).ok();
    Closed {
        services: services
            .iter()
            .map(|(service, user)| ask(service).and_then(|answer| is_closed(&answer, user)))
            .try_fold(true, |all, one| Some(all && one?)),
        only_owner: own
            .zip(socket)
            .map(|(own, socket)| socket.uid() == own && socket.mode() & 0o077 == 0),
        other_ollama: ["/proc/net/tcp", "/proc/net/tcp6"]
            .iter()
            // Without IPv6 the second one doesn't exist.
            .filter(|path| Path::new(path).exists())
            .map(|path| Some(is_open(&fs::read_to_string(path).ok()?, OLLAMA_PORT)))
            .try_fold(false, |any, one| Some(any | one?)),
    }
}

fn ask(service: &str) -> Option<String> {
    let answer = Command::new("/usr/bin/systemctl")
        .args(["show", "--property=LoadState,User,PrivateNetwork,ProtectHome", service])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    answer
        .status
        .success()
        .then(|| String::from_utf8_lossy(&answer.stdout).into())
}

fn is_closed(answer: &str, user: &str) -> Option<bool> {
    let has = |line: &str| answer.lines().any(|one| one == line);
    has("LoadState=loaded").then(|| has("PrivateNetwork=yes") && has("ProtectHome=yes") && has(&format!("User={user}")))
}

/// Whether something listens on this port for more than this computer itself. `table` is Linux's list of connections.
fn is_open(table: &str, port: u16) -> bool {
    let port = format!("{port:04X}");
    table.lines().skip(1).any(|line| {
        let mut parts = line.split_whitespace().skip(1);
        let (Some(own), Some(_), Some(state)) = (parts.next(), parts.next(), parts.next()) else {
            return false;
        };
        let Some((address, on)) = own.split_once(':') else {
            return false;
        };
        // The last byte comes first: 127.0.0.1 is 0100007F.
        let here = match address.len() {
            8 => address.ends_with("7F"),
            _ => {
                address == "00000000000000000000000001000000"
                    || address.starts_with("0000000000000000FFFF0000") && address.ends_with("7F")
            }
        };
        state == "0A" && on == port && !here
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_service_is_noticed() {
        let good = "User=aidirectio\nPrivateNetwork=yes\nProtectHome=yes\nLoadState=loaded\n";
        assert_eq!(is_closed(good, "aidirectio"), Some(true));
        assert_eq!(is_closed(good, "aidirectio-ollama"), Some(false));
        for line in ["PrivateNetwork=yes", "ProtectHome=yes", "User=aidirectio"] {
            assert_eq!(is_closed(&good.replace(line, ""), "aidirectio"), Some(false));
        }
        assert_eq!(is_closed(&good.replace("loaded", "not-found"), "aidirectio"), None);
        assert_eq!(is_closed("", "aidirectio"), None);
    }

    #[test]
    fn only_open_doors_count() {
        let open = |address: &str, state: &str| {
            is_open(
                &format!("  sl  local_address rem_address   st\n   0: {address} 00000000:0000 {state} 0:0\n"),
                11434,
            )
        };
        for address in [
            "00000000:2CAA",
            "0501A8C0:2CAA",
            "00000000000000000000000000000000:2CAA",
        ] {
            assert!(open(address, "0A"), "{address}");
            // A connection that goes out.
            assert!(!open(address, "01"));
        }
        for address in [
            "0100007F:2CAA",
            "0101007F:2CAA",
            "00000000000000000000000001000000:2CAA",
            "0000000000000000FFFF00000100007F:2CAA",
            "00000000:2CAB",
        ] {
            assert!(!open(address, "0A"), "{address}");
        }
        assert!(!is_open("", 11434));
    }
}
