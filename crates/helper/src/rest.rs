//! Stops all of AIDirectio's services when the user exits the app, and starts them again when they open it. Neither
//! asks for a password, so this can do nothing else. Tailscale goes on, because the user may need it for other things.

use std::fs;

use crate::install::{BRIDGE, GATEWAY, GATEWAY_SOCKET, Installer, OLLAMA, PHONE_SOCKET, Problem, SOCKET, UNITS};

impl Installer {
    /// Other people with an account on this computer may not decide about it.
    fn only_owner(&self) -> Result<(), Problem> {
        let unit = fs::read_to_string(self.at(UNITS).join(GATEWAY_SOCKET)).unwrap_or_default();
        let owner = unit.lines().find_map(|line| line.strip_prefix("SocketUser="));
        match owner.is_some_and(|owner| owner == self.owner.to_string()) {
            true => Ok(()),
            false => Err(Problem::Step("This AIDirectio belongs to somebody else.".into())),
        }
    }

    /// Nothing starts by itself any more, not even after a restart of the computer.
    pub fn rest(&self) -> Result<(), Problem> {
        let _lock = self.lock()?;
        self.only_owner()?;
        // The sockets first, or the next question would start a service again.
        if self.is_open() {
            self.must("systemctl", &["disable", "--now", PHONE_SOCKET])?;
        }
        self.must("systemctl", &["disable", "--now", GATEWAY_SOCKET, SOCKET])?;
        for extra in self.extras() {
            self.must("systemctl", &["disable", "--now", &extra.socket()])?;
            self.must("systemctl", &["stop", &extra.service()])?;
        }
        self.must("systemctl", &["stop", GATEWAY, BRIDGE, OLLAMA])
    }

    pub fn wake(&self) -> Result<(), Problem> {
        let _lock = self.lock()?;
        self.only_owner()?;
        self.open_sockets()
    }

    /// The services start when somebody asks at their sockets.
    pub(crate) fn open_sockets(&self) -> Result<(), Problem> {
        // After some failures in a row, systemd refuses to start a service for a while.
        (self.run)(
            "systemctl",
            &["reset-failed", GATEWAY_SOCKET, GATEWAY, SOCKET, BRIDGE, OLLAMA],
        );
        if self.is_open() {
            // Before the gateway starts, which gets its socket files only then.
            self.must("systemctl", &["enable", "--now", PHONE_SOCKET])?;
        }
        self.must("systemctl", &["enable", "--now", SOCKET, GATEWAY_SOCKET])?;
        for extra in self.extras() {
            (self.run)("systemctl", &["reset-failed", &extra.socket(), &extra.service()]);
            self.must("systemctl", &["enable", "--now", &extra.socket()])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::tests::Computer;

    fn computer(name: &str, owner: u32) -> Computer {
        let computer = Computer::new(&format!("rest-{name}"));
        let units = computer.root.join(UNITS);
        fs::create_dir_all(&units).unwrap();
        fs::write(units.join(GATEWAY_SOCKET), format!("[Socket]\nSocketUser={owner}\n")).unwrap();
        for place in ["opt/aidirectio/koboldcpp", "etc/systemd/system/tailscaled.service.d"] {
            fs::create_dir_all(computer.root.join(place)).unwrap();
        }
        fs::write(computer.root.join("opt/aidirectio/koboldcpp/VERSION"), "1").unwrap();
        fs::write(
            computer
                .root
                .join("etc/systemd/system/tailscaled.service.d/aidirectio-door.conf"),
            "",
        )
        .unwrap();
        computer
    }

    #[test]
    fn everything_stops_and_starts_again() {
        let computer = computer("both", 1234);
        let installer = computer.installer("");
        installer.rest().unwrap();
        let ran = computer.ran.take();
        let at = |words: &str| ran.iter().position(|one| one == words).expect(words);
        assert!(at("systemctl disable --now aidirectio-phone.socket") < ran.len() - 1);
        assert!(
            at("systemctl disable --now aidirectio-koboldcpp.socket")
                < at("systemctl stop aidirectio-koboldcpp.service")
        );
        assert_eq!(
            at("systemctl stop aidirectio-gateway.service aidirectio-ollama-bridge.service aidirectio-ollama.service"),
            ran.len() - 1
        );
        assert!(!ran.iter().any(|one| one.contains("tailscale")));
        installer.wake().unwrap();
        let ran = computer.ran.take();
        let at = |words: &str| ran.iter().position(|one| one == words).expect(words);
        assert!(
            at("systemctl enable --now aidirectio-phone.socket")
                < at("systemctl enable --now aidirectio-ollama-bridge.socket aidirectio-gateway.socket")
        );
        at("systemctl enable --now aidirectio-koboldcpp.socket");
    }

    #[test]
    fn nobody_else_decides() {
        for computer in [computer("other", 4321), Computer::new("rest-nothing")] {
            let installer = computer.installer("");
            assert!(installer.rest().is_err() && installer.wake().is_err());
            assert!(computer.ran.borrow().is_empty());
        }
    }
}
