//! What this computer is and whether its NVIDIA card can run AI. It only reads: no admin rights, no internet, no
//! changes. `probe` collects facts and `diagnose` decides what they mean, so every fault can be tested without having it.

mod diagnose;
pub mod live;
mod probe;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub system: System,
    /// The NVIDIA card AI would use, if there is one.
    pub card: Option<Card>,
    pub driver: Driver,
    /// The official page for fixing the driver on this Linux version.
    pub guide: Option<Guide>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct System {
    /// For example "Fedora Linux 45".
    pub name: String,
    pub family: Family,
    pub processor: Option<String>,
    pub threads: usize,
    pub memory_mib: Option<u64>,
    /// Free space where models will be stored.
    pub disk_free_mib: Option<u64>,
    pub secure_boot: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Family {
    Fedora,
    Debian,
    Ubuntu,
    Arch,
    /// Not supported yet. This includes read-only systems such as Silverblue, where the usual steps don't work.
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Card {
    pub name: Option<String>,
    pub memory_mib: Option<u64>,
    pub driver_version: Option<String>,
    pub generation: Generation,
    /// Laptop cards switch off when idle. That is normal.
    pub asleep: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Generation {
    /// Kepler and older: AI engines no longer support them.
    TooOld,
    /// Maxwell, Pascal and Volta: these need NVIDIA's older 580 driver series.
    Older,
    /// Turing (2018) and newer.
    Current,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Driver {
    Ready,
    /// No NVIDIA card was found.
    NoCard,
    CardTooOld,
    /// NVIDIA's driver isn't installed.
    Missing,
    /// Installed or updated since the computer started.
    Restart,
    /// Installed, but only for another kernel than the running one.
    OtherKernel,
    /// Installed, but Secure Boot most likely refuses it.
    Blocked,
    /// Installed and allowed, but not running.
    NotRunning,
    /// Running, but without the part that AI engines use.
    Incomplete,
    /// Running, but older than AI engines need.
    Outdated,
    /// Running, but the card doesn't answer.
    Silent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Guide {
    FedoraDriver,
    FedoraSecureBoot,
    DebianDriver,
    DebianSecureBoot,
    UbuntuDriver,
    ArchDriver,
}

impl Guide {
    /// The only addresses the app ever opens for a guide.
    pub fn url(self) -> &'static str {
        match self {
            Guide::FedoraDriver => "https://rpmfusion.org/Howto/NVIDIA",
            Guide::FedoraSecureBoot => "https://rpmfusion.org/Howto/Secure%20Boot",
            Guide::DebianDriver => "https://wiki.debian.org/NvidiaGraphicsDrivers",
            Guide::DebianSecureBoot => "https://wiki.debian.org/SecureBoot",
            Guide::UbuntuDriver => "https://ubuntu.com/server/docs/how-to/graphics/install-nvidia-drivers/",
            Guide::ArchDriver => "https://wiki.archlinux.org/title/NVIDIA",
        }
    }
}

/// Looks at this computer. A sleeping laptop card wakes up for a moment. Takes up to 10 seconds per question if the
/// driver hangs, so don't call it from a thread that draws the window.
pub fn check() -> Report {
    diagnose::report(probe::Probe::here().facts())
}
