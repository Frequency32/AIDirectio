//! What the helper installs. The app uses this to download the same version and to show what is there.

use std::{
    fs,
    path::{Path, PathBuf},
};

use engines::Extra;

/// The Ollama version AIDirectio is tested with. The helper refuses every other file, so changing the version means
/// changing these four lines and running `tests/vm/run.sh` again. Fingerprint: `sha256sum.txt` of the release.
pub const VERSION: &str = "0.40.26";
pub const URL: &str = "https://github.com/ollama/ollama/releases/download/v0.40.26/ollama-linux-amd64.tar.zst";
pub const SIZE: u64 = 1_757_318_934;
pub const SHA256: &str = "af4d3fd9162092b20626fcf1c28903d45fffe4b32a58a10343121467122a802d";

/// Grows with every change to the programs or service files the helper installs, so the app can offer an update.
pub const REVISION: &str = "18";

/// How the helper ended. The app turns these into words.
pub const NOT_GENUINE: u8 = 10;
pub const DISK_FULL: u8 = 11;
pub const NOT_ADMIN: u8 = 12;
pub const BUSY: u8 = 13;
/// Installed, but Ollama didn't start, so everything was put back.
pub const NOT_STARTING: u8 = 14;
/// Models can't go there: a system folder, a link, or closed to Ollama.
pub const BAD_FOLDER: u8 = 15;
/// The drive can't keep files closed to other users.
pub const UNSUITABLE_DRIVE: u8 = 16;
/// Something else with our folder's name is there.
pub const FOLDER_TAKEN: u8 = 17;
/// Tailscale can't be installed by us on this Linux system.
pub const NOT_SUPPORTED: u8 = 18;

const DEFAULT_FOLDER: &str = "/var/lib/aidirectio/ollama/models";
/// Holds the folder the user chose. Stays when only Ollama is removed, so that its models are found again.
const CHOICE: &str = "var/lib/aidirectio/models-folder";

/// Where the models are, and whether the user chose the place.
pub fn models_folder() -> (PathBuf, bool) {
    let choice = models_folder_below(Path::new("/"));
    (
        PathBuf::from(choice.as_deref().unwrap_or(DEFAULT_FOLDER)),
        choice.is_some(),
    )
}

pub(crate) fn models_folder_below(root: &Path) -> Option<String> {
    fs::read_to_string(root.join(CHOICE)).ok()
}

/// The version of AIDirectio's own Ollama on this computer.
pub fn installed() -> Option<String> {
    installed_below(Path::new("/"))
}

pub(crate) fn installed_below(root: &Path) -> Option<String> {
    fs::read_to_string(root.join("opt/aidirectio/ollama/VERSION"))
        .ok()
        .map(|text| text.trim().to_string())
}

/// The version of an engine that was added to Ollama.
pub fn installed_extra(extra: Extra) -> Option<String> {
    installed_extra_below(Path::new("/"), extra)
}

pub(crate) fn installed_extra_below(root: &Path, extra: Extra) -> Option<String> {
    let version = root.join("opt/aidirectio").join(extra.id()).join("VERSION");
    fs::read_to_string(version).ok().map(|text| text.trim().to_string())
}

/// Whether everything besides Ollama itself is from this version of AIDirectio.
pub fn up_to_date() -> bool {
    fs::read_to_string("/opt/aidirectio/REVISION").is_ok_and(|text| text.trim() == REVISION)
}

pub mod bridge;
mod door;
pub mod engines;
pub mod folder;
mod gguf;
pub mod install;
pub mod release;
pub mod rest;
pub mod runner;
mod tailscale;
