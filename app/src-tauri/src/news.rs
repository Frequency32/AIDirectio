//! New versions of AIDirectio itself. Once a day it gets the signed list of the newest release from GitHub, which
//! learns this computer's internet address and nothing else. The user can switch that off. Nothing is installed without
//! a click, and the helper checks everything once more.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    time::Duration,
};

use aidirectio_download::{Problem, download_new, text};
use aidirectio_helper::release::{BIGGEST, LONGEST, Package, pack, package, unpack};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, ipc::Channel};

use crate::{
    engines::replace,
    ollama::{Busy, Progress, Work, cache, help_with, percent},
};

/// Always leads to the newest release. Only a build for tests asks somewhere else.
const RELEASES: &str = match option_env!("AIDIRECTIO_TEST_RELEASES") {
    Some(test) => test,
    None => "https://github.com/Frequency32/AIDirectio/releases/latest/download",
};
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Where the package puts this program. A version that was built by hand isn't replaced.
const PACKAGED: &str = "/usr/bin/aidirectio";

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum News {
    /// The user doesn't want it to ask.
    Off,
    /// Not installed from a package.
    ByHand,
    /// Nothing is published yet.
    Nothing,
    Current,
    New {
        version: String,
    },
}

fn setting(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("look-for-updates"))
}

fn wanted(path: &Path) -> bool {
    !fs::read_to_string(path).is_ok_and(|text| text.trim() == "no")
}

#[tauri::command]
pub fn looks_for_updates(app: AppHandle) -> bool {
    setting(&app).is_none_or(|path| wanted(&path))
}

#[tauri::command(async)]
pub fn look_for_updates(app: AppHandle, yes: bool) -> Result<(), &'static str> {
    let path = setting(&app).ok_or("disk")?;
    replace(&path, if yes { b"yes" } else { b"no" }).map_err(|_| "disk")
}

#[tauri::command]
pub fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// `now`: ask even if it was asked less than a day ago. `wanted`: even if the daily look is switched off.
#[tauri::command(async)]
pub fn news(app: AppHandle, now: bool, wanted: bool) -> Result<News, &'static str> {
    if std::env::current_exe().ok().as_deref() != Some(Path::new(PACKAGED)) {
        return Ok(News::ByHand);
    }
    if !wanted && !looks_for_updates(app.clone()) {
        return Ok(News::Off);
    }
    let kept = cache(&app)?.join("newest-release");
    if now || !is_fresh(&kept) {
        ask(&kept)?;
    }
    read(&kept)
}

fn is_fresh(kept: &Path) -> bool {
    let age = fs::metadata(kept)
        .and_then(|about| about.modified())
        .map(|time| time.elapsed());
    // A time in the future is as good as none.
    matches!(age, Ok(Ok(age)) if age < DAY)
}

fn ask(kept: &Path) -> Result<(), &'static str> {
    let get = |name: &str| text(&format!("{RELEASES}/{name}"), LONGEST);
    let answer = match get("SHA256SUMS").and_then(|list| Ok(pack(&list, &get("SHA256SUMS.sig")?))) {
        Ok(both) => both,
        Err(Problem::NotFound) => vec![],
        Err(_) => {
            crate::log::note("Looking for a new version failed: no answer from GitHub");
            return Err("search-offline");
        }
    };
    replace(kept, &answer).map_err(|_| "disk")
}

fn newest(kept: &Path) -> Result<Option<Package>, &'static str> {
    let content = fs::read(kept).map_err(|_| "disk")?;
    if content.is_empty() {
        return Ok(None);
    }
    let both = unpack(&mut &content[..]).ok_or("not-genuine")?;
    package(&both.0, &both.1, Path::new("/")).map(Some).ok_or("not-genuine")
}

fn read(kept: &Path) -> Result<News, &'static str> {
    Ok(match newest(kept)? {
        None => News::Nothing,
        Some(package) if package.is_newer() => News::New {
            version: package.version,
        },
        Some(_) => News::Current,
    })
}

/// Downloads the new version and has it installed. The window then has to start anew.
#[tauri::command(async)]
pub fn update_app(app: AppHandle, work: State<Work>, progress: Channel<Progress>) -> Result<(), &'static str> {
    let _busy = Busy::start(&work)?;
    let folder = cache(&app)?;
    let kept = folder.join("newest-release");
    // What is kept may be a day old, and the newest package may have another name by now.
    ask(&kept)?;
    let package = newest(&kept)?.filter(Package::is_newer).ok_or("no-newer-version")?;
    let target = folder.join("new-version");
    let mut tell = None;
    let url = format!("{RELEASES}/{}", package.name);
    let result = download_new(&url, &package.sha256, BIGGEST, &target, |bytes, total| {
        tell.get_or_insert_with(|| percent(&progress, total, |bytes, total| Progress::Downloading { bytes, total }))(
            bytes,
        );
        !work.is_cancelled()
    });
    result.map_err(|problem| match problem {
        Problem::Offline | Problem::NotFound => "offline",
        Problem::NotGenuine => "not-genuine",
        Problem::DiskFull => "disk-full",
        Problem::Disk => "disk",
        Problem::Cancelled => "cancelled",
    })?;
    let _ = progress.send(Progress::Installing);
    let files = vec![
        File::open(&kept).map_err(|_| "disk")?,
        File::open(&target).map_err(|_| "disk")?,
    ];
    let result = help_with(&["install-update"], files, |_| {}).map_err(|problem| match problem {
        "failed" => "update-failed",
        other => other,
    });
    let _ = fs::remove_file(target);
    result
}

#[tauri::command]
pub fn restart_app(app: AppHandle) {
    crate::window::will_restart();
    app.request_restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_once_a_day_unless_it_is_switched_off() {
        let folder = std::env::temp_dir().join(format!("aidirectio-news-{}", std::process::id()));
        let path = folder.join("setting");
        assert!(wanted(&path) && !is_fresh(&path));
        replace(&path, b"no").unwrap();
        assert!(!wanted(&path) && is_fresh(&path));
        replace(&path, b"yes").unwrap();
        assert!(wanted(&path));
        for days in [-2, 2i64] {
            let time = std::time::SystemTime::now();
            let time = if days < 0 { time - DAY * 2 } else { time + DAY * 2 };
            File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(time)
                .unwrap();
            assert!(!is_fresh(&path), "{days}");
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn nothing_that_isnt_signed_is_news() {
        let path = std::env::temp_dir().join(format!("aidirectio-newest-{}", std::process::id()));
        fs::write(&path, "").unwrap();
        assert_eq!(read(&path), Ok(News::Nothing));
        for bad in [b"nonsense".to_vec(), pack(b"00  aidirectio-9.0.0-1.x86_64.rpm\n", b"")] {
            fs::write(&path, bad).unwrap();
            assert_eq!(read(&path), Err("not-genuine"));
        }
        fs::remove_file(path).unwrap();
    }
}
