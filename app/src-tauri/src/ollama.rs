//! Downloads Ollama as the normal user, then hands it to the helper, the only part with admin rights.

use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{ChildStdin, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

use aidirectio_download::{Known, Problem, download};
use aidirectio_helper::{
    BAD_FOLDER, BUSY, DISK_FULL, FOLDER_TAKEN, NOT_GENUINE, NOT_STARTING, NOT_SUPPORTED, SHA256, SIZE,
    UNSUITABLE_DRIVE, URL,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, ipc::Channel};

use crate::log::note;

#[derive(Default)]
pub struct Work {
    busy: AtomicBool,
    cancelled: AtomicBool,
}

impl Work {
    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// Marks the work as busy until it is dropped, however the work ends.
pub struct Busy<'a>(&'a Work);

impl<'a> Busy<'a> {
    pub fn start(work: &'a Work) -> Result<Self, &'static str> {
        if work.busy.swap(true, Ordering::SeqCst) {
            return Err("busy");
        }
        work.cancelled.store(false, Ordering::SeqCst);
        Ok(Busy(work))
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::SeqCst);
    }
}

#[derive(Clone, Serialize)]
#[serde(tag = "stage", rename_all = "kebab-case")]
pub enum Progress {
    Downloading {
        bytes: u64,
        total: u64,
    },
    /// A file on this computer is read for its fingerprint.
    Checking {
        bytes: u64,
        total: u64,
    },
    /// A model goes to its place.
    Copying {
        bytes: u64,
        total: u64,
    },
    /// The system asks for the password, then the helper installs.
    Installing,
}

#[tauri::command]
pub fn ollama_version() -> Option<String> {
    aidirectio_helper::installed()
}

/// Errors are short names; `app/src/lib/ollama.ts` turns them into words.
#[tauri::command(async)]
pub fn install_ollama(app: AppHandle, work: State<Work>, progress: Channel<Progress>) -> Result<(), &'static str> {
    let _busy = Busy::start(&work)?;
    let known = Known {
        url: URL,
        size: SIZE,
        sha256: SHA256,
    };
    let archive = fetch(&work, known, &cache(&app)?.join("ollama.tar.zst"), &progress, (0, SIZE))?;
    let _ = progress.send(Progress::Installing);
    help(
        &["install-ollama"],
        File::open(&archive).map_err(|_| "disk")?.into(),
        |_| {},
    )?;
    let _ = fs::remove_file(archive);
    Ok(())
}

/// Tells the window a new number once per percent, not a thousand times a second.
pub fn percent(progress: &Channel<Progress>, total: u64, stage: fn(u64, u64) -> Progress) -> impl FnMut(u64) {
    let mut told = None;
    move |bytes| {
        let now = Some(bytes * 100 / total.max(1));
        if told != now {
            told = now;
            let _ = progress.send(stage(bytes, total));
        }
    }
}

/// Downloads a known file to `target`. It may be a part of something bigger: `(before, total)` in bytes.
pub fn fetch(
    work: &Work,
    known: Known,
    target: &Path,
    progress: &Channel<Progress>,
    (before, total): (u64, u64),
) -> Result<PathBuf, &'static str> {
    let mut tell = percent(progress, total, |bytes, total| Progress::Downloading { bytes, total });
    let tell = |bytes| {
        tell(before + bytes);
        !work.is_cancelled()
    };
    download(known, target, tell).map_err(|problem| match problem {
        Problem::Offline => "offline",
        Problem::NotFound => "not-found",
        Problem::NotGenuine => "not-genuine",
        Problem::DiskFull => "disk-full",
        Problem::Disk => "disk",
        Problem::Cancelled => "cancelled",
    })?;
    if work.is_cancelled() {
        return Err("cancelled");
    }
    Ok(target.into())
}

/// The app's cache folder, which only this user can open.
pub fn cache(app: &AppHandle) -> Result<PathBuf, &'static str> {
    let folder = app.path().app_cache_dir().map_err(|_| "disk")?;
    let made = fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder);
    made.map(|()| folder).map_err(|_| "disk")
}

/// Whether AIDirectio's own parts on this computer are from an earlier version.
#[tauri::command]
pub fn ollama_outdated() -> bool {
    aidirectio_helper::installed().is_some() && !aidirectio_helper::up_to_date()
}

#[tauri::command(async)]
pub fn update_ollama_parts(work: State<Work>) -> Result<(), &'static str> {
    let _busy = Busy::start(&work)?;
    help(&["update"], Stdio::null(), |_| {})
}

/// Stops a download. What is there already is kept, so the next try goes on from it.
#[tauri::command]
pub fn cancel_install(work: State<Work>) {
    work.cancelled.store(true, Ordering::SeqCst);
}

#[tauri::command(async)]
pub fn remove_ollama(work: State<Work>, models: bool) -> Result<(), &'static str> {
    let _busy = Busy::start(&work)?;
    let action = if models {
        "remove-ollama-and-models"
    } else {
        "remove-ollama"
    };
    help(&[action], Stdio::null(), |_| {})
}

/// Runs the helper with admin rights, after the system has asked for the password. `tell` gets each line it writes.
pub fn help(arguments: &[&str], input: Stdio, tell: impl FnMut(String)) -> Result<(), &'static str> {
    run("aidirectio-helper", arguments, input, |_| {}, tell)
}

/// Stops or starts the services: `rest` or `wake`. The user at the computer isn't asked for the password.
pub fn switch(word: &str) -> Result<(), &'static str> {
    run("aidirectio-switch", &[word], Stdio::null(), |_| {}, |_| {})
}

/// The same, with some files handed over one after the other.
pub fn help_with(arguments: &[&str], files: Vec<File>, tell: impl FnMut(String)) -> Result<(), &'static str> {
    let hand_over = |input: Option<ChildStdin>| {
        thread::spawn(move || {
            let Some(mut input) = input else { return };
            for mut file in files {
                // If the helper has stopped listening, its answer says why.
                if io::copy(&mut file, &mut input).is_err() {
                    return;
                }
            }
        });
    };
    run("aidirectio-helper", arguments, Stdio::piped(), hand_over, tell)
}

fn run(
    program: &str,
    arguments: &[&str],
    input: Stdio,
    started: impl FnOnce(Option<ChildStdin>),
    tell: impl FnMut(String),
) -> Result<(), &'static str> {
    let result = run_quietly(program, arguments, input, started, tell);
    // Only the action, because the next word may be a path.
    let action = arguments.first().unwrap_or(&"");
    match result {
        Ok(()) => note(&format!("{program} {action}: done")),
        Err(word) => note(&format!("{program} {action} failed: {word}")),
    }
    result
}

fn run_quietly(
    program: &str,
    arguments: &[&str],
    input: Stdio,
    started: impl FnOnce(Option<ChildStdin>),
    tell: impl FnMut(String),
) -> Result<(), &'static str> {
    let helper = helper(program).ok_or("no-helper")?;
    let mut running = Command::new("/usr/bin/pkexec")
        .arg(helper)
        .args(arguments)
        .stdin(input)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| "no-helper")?;
    started(running.stdin.take());
    if let Some(output) = running.stdout.take() {
        BufReader::new(output).lines().map_while(Result::ok).for_each(tell);
    }
    let code = running.wait().map_err(|_| "no-helper")?.code().unwrap_or(1);
    match u8::try_from(code).unwrap_or(1) {
        0 => Ok(()),
        // pkexec's own answers: closed the password window, or not allowed.
        126 | 127 => Err("no-password"),
        NOT_GENUINE => Err("not-genuine"),
        DISK_FULL => Err("disk-full"),
        BUSY => Err("busy"),
        NOT_STARTING => Err("not-starting"),
        BAD_FOLDER => Err("bad-folder"),
        UNSUITABLE_DRIVE => Err("unsuitable-drive"),
        FOLDER_TAKEN => Err("folder-taken"),
        NOT_SUPPORTED => Err("system-not-supported"),
        _ => Err("failed"),
    }
}

fn helper(name: &str) -> Option<PathBuf> {
    // Installed by the package, where only the admin can change it.
    let installed = Path::new("/usr/libexec/aidirectio").join(name);
    if installed.exists() {
        return Some(installed);
    }
    // While developing, the one built beside the app.
    let beside = std::env::current_exe().ok()?.with_file_name(name);
    (cfg!(debug_assertions) && beside.exists()).then_some(beside)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_job_at_a_time() {
        let work = Work::default();
        let first = Busy::start(&work).unwrap();
        assert!(Busy::start(&work).is_err());
        drop(first);
        assert!(Busy::start(&work).is_ok());
    }
}
