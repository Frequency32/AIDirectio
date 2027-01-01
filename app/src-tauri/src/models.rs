//! Finds, downloads and checks models as the normal user, and hands them to the gateway.

use std::{
    fs::{self, File},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Mutex,
};

use aidirectio_download::{Known, free_space};
use aidirectio_gateway::{SOCKET, client};
use aidirectio_hardware::Driver;
use aidirectio_models::{Computer, Fit, MODELS, Model, Offer, own::Source};
use aidirectio_sources::{self as sources, Found, Problem};
use serde::Serialize;
use tauri::{AppHandle, State, ipc::Channel};
use tauri_plugin_dialog::DialogExt;

use crate::{
    language::say,
    ollama::{Busy, Progress, Work, cache, fetch, help, percent},
};

/// Beside a chosen folder for models.
const DOWNLOADS: &str = "aidirectio-downloads";
/// Left free after a model is in place.
const SPARE: u64 = 1_000_000_000;

/// What the last search found. The page names an entry by its number and never sends an address or a path.
#[derive(Default)]
pub struct Seen {
    computer: Mutex<Option<Computer>>,
    entries: Mutex<Entries>,
}

#[derive(Default)]
struct Entries {
    next: u32,
    all: Vec<(u32, Entry)>,
}

#[derive(Clone)]
enum Entry {
    Download(Box<Found>),
    File(PathBuf),
}

/// An entry as the page sees it.
#[derive(Serialize)]
pub struct Shown {
    number: u32,
    source: Source,
    title: String,
    license: Option<String>,
    size: u64,
    fit: Fit,
    /// It is one of the models from our own list.
    listed: Option<&'static str>,
}

impl Seen {
    fn computer(&self) -> Computer {
        let known = *self.computer.lock().expect("no panics");
        known.unwrap_or_else(|| self.look_at_computer())
    }

    fn look_at_computer(&self) -> Computer {
        let report = aidirectio_hardware::check();
        let card = report.card.filter(|_| report.driver == Driver::Ready);
        let computer = Computer {
            card_mib: card.and_then(|card| card.memory_mib),
            memory_mib: report.system.memory_mib,
        };
        *self.computer.lock().expect("no panics") = Some(computer);
        computer
    }

    /// Replaces what was found before.
    fn show(&self, found: Vec<(Entry, String, u64)>) -> Vec<Shown> {
        let computer = self.computer();
        let mut entries = self.entries.lock().expect("no panics");
        entries.all.clear();
        let shown = found.into_iter().map(|(entry, title, size)| {
            entries.next += 1;
            let number = entries.next;
            let (source, license, listed) = match &entry {
                Entry::Download(found) => (found.own.source, found.license.clone(), listed(&found.own.sha256)),
                Entry::File(_) => (Source::File, None, None),
            };
            entries.all.push((number, entry));
            Shown {
                number,
                source,
                title,
                license,
                size,
                fit: listed.map_or(computer.fit_of_file(size), |model| fit(computer, model)),
                listed: listed.map(|model| model.name),
            }
        });
        shown.collect()
    }

    fn entry(&self, number: u32) -> Option<Entry> {
        let entries = self.entries.lock().expect("no panics");
        entries
            .all
            .iter()
            .find(|(one, _)| *one == number)
            .map(|(_, entry)| entry.clone())
    }
}

fn listed(sha256: &str) -> Option<&'static Model> {
    MODELS.iter().find(|model| model.sha256 == sha256)
}

fn fit(computer: Computer, model: &Model) -> Fit {
    let mut offers = computer.offers().into_iter();
    offers
        .find(|offer| offer.model.id == model.id)
        .map_or(Fit::Slow, |offer| offer.fit)
}

#[derive(Serialize)]
pub struct Overview {
    computer: Computer,
    offers: Vec<Listed>,
    own: Vec<Mine>,
    folder: Folder,
}

#[derive(Serialize)]
pub struct Listed {
    #[serde(flatten)]
    offer: Offer,
    installed: bool,
}

#[derive(Serialize)]
pub struct Mine {
    source: String,
    name: String,
    size: u64,
    fit: Fit,
}

#[derive(Serialize)]
pub struct Folder {
    path: PathBuf,
    chosen: bool,
    /// False if the drive isn't connected.
    here: bool,
    free: Option<u64>,
}

fn folder() -> Folder {
    let (path, chosen) = aidirectio_helper::models_folder();
    Folder {
        here: !chosen || path.is_dir(),
        // Only Ollama can look inside, but any folder above is on the same drive.
        free: path.ancestors().find_map(free_space),
        path,
        chosen,
    }
}

/// Where the models are. Works even if Ollama doesn't answer, for example because the drive is missing.
#[tauri::command(async)]
pub fn models_folder() -> Folder {
    folder()
}

/// Every model AIDirectio suggests and how it suits this computer, and the models from elsewhere that are here.
#[tauri::command(async)]
pub fn models(seen: State<Seen>) -> Result<Overview, String> {
    let folder = folder();
    if !folder.here {
        return Err("folder-missing".into());
    }
    let installed = client::installed(Path::new(SOCKET))?;
    let computer = seen.look_at_computer();
    let offers = computer.offers().into_iter().map(|offer| Listed {
        installed: installed
            .iter()
            .any(|one| one.source == "list" && one.name == offer.model.id),
        offer,
    });
    let own = installed.iter().filter(|one| one.source != "list").map(|one| Mine {
        source: one.source.clone(),
        name: one.name.clone(),
        size: one.size,
        fit: computer.fit_of_file(one.size),
    });
    Ok(Overview {
        computer,
        offers: offers.collect(),
        own: own.collect(),
        folder,
    })
}

#[tauri::command(async)]
pub fn add_model(app: AppHandle, work: State<Work>, id: &str, progress: Channel<Progress>) -> Result<(), String> {
    let _busy = Busy::start(&work)?;
    add_listed(
        &app,
        &work,
        aidirectio_models::find(id).ok_or("unknown-model")?,
        &progress,
    )
}

fn add_listed(app: &AppHandle, work: &Work, model: &Model, progress: &Channel<Progress>) -> Result<(), String> {
    let path = get(app, work, &model.url(), model.size, model.sha256, progress)?;
    let file = File::open(&path).map_err(|_| "disk")?;
    let tell = percent(progress, model.size, |bytes, total| Progress::Copying { bytes, total });
    client::add(Path::new(SOCKET), model.id, model.size, file, tell)?;
    tidy(&path);
    Ok(())
}

/// Removes a download that is no longer needed, and its folder if we made that and nothing else is in it.
fn tidy(path: &Path) {
    let _ = fs::remove_file(path);
    if let Some(folder) = path.parent().filter(|folder| folder.ends_with(DOWNLOADS)) {
        let _ = fs::remove_dir(folder);
    }
}

/// The folder for unfinished downloads: beside the models if the user chose a folder, so that the system drive needs no
/// room for them. Only Ollama can write into the models' own folder.
fn downloads(folder: &Folder) -> Option<PathBuf> {
    let place = folder.path.parent().filter(|_| folder.chosen && folder.here)?;
    private_folder(&place.join(DOWNLOADS))
}

/// The folder for unfinished downloads, if it is beside the models. Otherwise they are in the cache.
pub fn unfinished() -> Option<PathBuf> {
    downloads(&folder())
}

/// Makes a folder only this user can open. `None` if that isn't possible, or if something else has this name.
fn private_folder(path: &Path) -> Option<PathBuf> {
    let _ = fs::DirBuilder::new().mode(0o700).create(path);
    let found = fs::symlink_metadata(path).ok()?;
    let me = fs::metadata("/proc/self").ok()?.uid();
    (found.is_dir() && found.uid() == me && found.mode() & 0o077 == 0).then(|| path.into())
}

/// Downloads a model, if there is room for it.
fn get(
    app: &AppHandle,
    work: &Work,
    url: &str,
    size: u64,
    sha256: &str,
    progress: &Channel<Progress>,
) -> Result<PathBuf, String> {
    let name = format!("{sha256}.gguf");
    let models = folder();
    let place = match downloads(&models) {
        Some(place) => place,
        None => cache(app)?,
    };
    let target = place.join(name);
    let have = fs::metadata(&target).map_or(0, |file| file.len());
    if !has_room(free_space(&place), models.free, size, have) {
        return Err("model-disk-full".into());
    }
    Ok(fetch(work, Known { url, size, sha256 }, &target, progress, (0, size))?)
}

#[tauri::command(async)]
pub fn remove_model(work: State<Work>, id: &str) -> Result<(), String> {
    let _busy = Busy::start(&work)?;
    client::remove(Path::new(SOCKET), id)
}

#[tauri::command(async)]
pub fn remove_own_model(work: State<Work>, source: Source, name: &str) -> Result<(), String> {
    let _busy = Busy::start(&work)?;
    client::remove_own(Path::new(SOCKET), source, name)
}

// ---- Models from elsewhere

fn word(problem: Problem) -> &'static str {
    match problem {
        Problem::Offline => "search-offline",
        Problem::NotFound => "not-found",
        Problem::NotAName => "not-a-name",
        Problem::NotSupported => "not-supported",
        Problem::TooNew => "too-new",
        Problem::NotAModel => "not-a-model",
        Problem::Disk => "file-unreadable",
        Problem::Cancelled => "cancelled",
    }
}

#[tauri::command(async)]
pub fn look_up_ollama(seen: State<Seen>, name: &str) -> Result<Vec<Shown>, &'static str> {
    let found = sources::ollama(name, aidirectio_helper::VERSION).map_err(word)?;
    let (title, size) = (found.title.clone(), found.size);
    Ok(seen.show(vec![(Entry::Download(found.into()), title, size)]))
}

#[derive(Serialize)]
pub struct Repo {
    id: String,
    downloads: u64,
}

#[tauri::command(async)]
pub fn search_hugging_face(words: &str) -> Result<Vec<Repo>, &'static str> {
    let repos = sources::search_hugging_face(words).map_err(word)?.into_iter();
    Ok(repos
        .map(|repo| Repo {
            id: repo.id,
            downloads: repo.downloads,
        })
        .collect())
}

#[tauri::command(async)]
pub fn hugging_face_versions(seen: State<Seen>, repo: &str) -> Result<Vec<Shown>, &'static str> {
    let found = sources::hugging_face(repo).map_err(word)?.into_iter().map(|found| {
        let (title, size) = (found.title.clone(), found.size);
        (Entry::Download(found.into()), title, size)
    });
    Ok(seen.show(found.collect()))
}

/// Opens the system's window for choosing a file. Nothing is returned if the user closes it.
#[tauri::command(async)]
pub fn choose_model_file(app: AppHandle, seen: State<Seen>) -> Result<Vec<Shown>, &'static str> {
    let dialog = app
        .dialog()
        .file()
        .set_title(say("Choose a Model File"))
        .add_filter(say("Models (.gguf)"), &["gguf"]);
    let Some(path) = dialog.blocking_pick_file().and_then(|path| path.into_path().ok()) else {
        return Ok(vec![]);
    };
    let (_, size) = sources::open_file(&path).map_err(word)?;
    let title = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    Ok(seen.show(vec![(Entry::File(path), title, size)]))
}

/// Adds what a search found. The page has asked the user first, unless the model is on our list.
#[tauri::command(async)]
pub fn add_found_model(
    app: AppHandle,
    work: State<Work>,
    seen: State<Seen>,
    number: u32,
    progress: Channel<Progress>,
) -> Result<(), String> {
    let _busy = Busy::start(&work)?;
    let copying = |size| percent(&progress, size, |bytes, total| Progress::Copying { bytes, total });
    let socket = Path::new(SOCKET);
    match seen.entry(number).ok_or("unknown-model")? {
        Entry::Download(found) => {
            if let Some(model) = listed(&found.own.sha256) {
                return add_listed(&app, &work, model, &progress);
            }
            let path = get(&app, &work, &found.url, found.size, &found.own.sha256, &progress)?;
            let file = File::open(&path).map_err(|_| "disk")?;
            let result = client::add_own(socket, &found.own, found.size, file, copying(found.size));
            // Keep it for another try, unless it will never work.
            if result.is_ok() || result == Err("unusable-model".into()) {
                tidy(&path);
            }
            result
        }
        Entry::File(path) => {
            let (file, size) = sources::open_file(&path).map_err(word)?;
            if folder().free.is_some_and(|free| free < size + SPARE) {
                return Err("file-disk-full".into());
            }
            let mut tell = percent(&progress, size, |bytes, total| Progress::Checking { bytes, total });
            let own = sources::own_file(&path, &file, |bytes| {
                tell(bytes);
                !work.is_cancelled()
            })
            .map_err(word)?;
            match listed(&own.sha256) {
                Some(model) if model.size == size => client::add(socket, model.id, size, file, copying(size)),
                _ => client::add_own(socket, &own, size, file, copying(size)),
            }
        }
    }
}

// ---- The folder

/// Opens the system's window for choosing a folder, then moves the models there. False if the user closes it.
#[tauri::command(async)]
pub fn choose_models_folder(
    app: AppHandle,
    work: State<Work>,
    progress: Channel<Progress>,
) -> Result<bool, &'static str> {
    let _busy = Busy::start(&work)?;
    let dialog = app
        .dialog()
        .file()
        .set_title(say("Choose a Folder for Models"))
        .set_directory("/mnt");
    let Some(path) = dialog.blocking_pick_folder().and_then(|path| path.into_path().ok()) else {
        return Ok(false);
    };
    let path = path.to_str().ok_or("bad-folder")?;
    // The helper checks again; this only saves the user from typing a password for nothing.
    if !aidirectio_helper::folder::is_allowed(path) {
        return Err("bad-folder");
    }
    move_models(&["use-folder", path], &progress).map(|()| true)
}

#[tauri::command(async)]
pub fn use_default_folder(work: State<Work>, progress: Channel<Progress>) -> Result<(), &'static str> {
    let _busy = Busy::start(&work)?;
    move_models(&["use-default-folder"], &progress)
}

fn move_models(arguments: &[&str], progress: &Channel<Progress>) -> Result<(), &'static str> {
    let _ = progress.send(Progress::Installing);
    let result = help(arguments, Stdio::null(), |line| {
        if let Some((bytes, total)) = copied(&line) {
            let _ = progress.send(Progress::Copying { bytes, total });
        }
    });
    result.map_err(|problem| {
        if problem == "disk-full" {
            "folder-disk-full"
        } else {
            problem
        }
    })
}

/// Reads the helper's `copied <bytes> <total>`.
fn copied(line: &str) -> Option<(u64, u64)> {
    let (bytes, total) = line.strip_prefix("copied ")?.split_once(' ')?;
    Some((bytes.parse().ok()?, total.parse().ok()?))
}

/// The model is downloaded as the user and then copied to where Ollama reads it, so for a moment there are
/// two. Equal numbers mean that both places share one disk.
fn has_room(here: Option<u64>, there: Option<u64>, size: u64, have: u64) -> bool {
    let (Some(here), Some(there)) = (here, there) else {
        return true;
    };
    let missing = size.saturating_sub(have);
    let download = if here == there { missing } else { 0 };
    here >= missing && there >= size + download + SPARE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_can_name_only_what_was_found() {
        let seen = Seen::default();
        *seen.computer.lock().unwrap() = Some(Computer {
            card_mib: Some(8188),
            memory_mib: Some(32_000),
        });
        let first = seen.show(vec![(Entry::File("/a.gguf".into()), "a".into(), 5)]);
        assert!(seen.entry(first[0].number).is_some());
        let second = seen.show(vec![(Entry::File("/b.gguf".into()), "b".into(), 5)]);
        assert!(
            seen.entry(first[0].number).is_none(),
            "an old number never means something new"
        );
        assert!(matches!(seen.entry(second[0].number), Some(Entry::File(path)) if path.ends_with("b.gguf")));
        assert_eq!((copied("copied 5 10"), copied("hello")), (Some((5, 10)), None));
    }

    #[test]
    fn downloads_go_beside_a_chosen_folder_and_nowhere_unsafe() {
        let place = std::env::temp_dir().join(format!("aidirectio-downloads-{}", std::process::id()));
        let _ = fs::remove_dir_all(&place);
        fs::create_dir(&place).unwrap();
        let mut folder = Folder {
            path: place.join("aidirectio-models"),
            chosen: true,
            here: true,
            free: None,
        };
        let made = downloads(&folder).unwrap();
        assert_eq!(made, place.join(DOWNLOADS));
        assert_eq!(fs::metadata(&made).unwrap().mode() & 0o777, 0o700);

        // Another unfinished download keeps the folder.
        fs::write(made.join("a.gguf"), "").unwrap();
        fs::write(made.join("b.gguf"), "").unwrap();
        tidy(&made.join("a.gguf"));
        assert!(made.exists());
        tidy(&made.join("b.gguf"));
        assert!(!made.exists() && place.exists());

        // Something that others can open, or a link.
        fs::DirBuilder::new().mode(0o755).create(&made).unwrap();
        assert_eq!(downloads(&folder), None);
        fs::remove_dir(&made).unwrap();
        std::os::unix::fs::symlink("/tmp", &made).unwrap();
        assert_eq!(downloads(&folder), None);
        fs::remove_file(&made).unwrap();

        folder.chosen = false;
        assert_eq!(downloads(&folder), None);
        assert!(!made.exists());
        fs::remove_dir_all(&place).unwrap();
    }

    #[test]
    fn needs_room_for_two_copies_only_on_a_shared_disk() {
        const GB: u64 = 1_000_000_000;
        assert!(has_room(Some(11 * GB), Some(11 * GB), 5 * GB, 0));
        assert!(!has_room(Some(10 * GB), Some(10 * GB), 5 * GB, 0));
        assert!(has_room(Some(6 * GB), Some(6 * GB), 5 * GB, 5 * GB));
        assert!(has_room(Some(5 * GB), Some(7 * GB), 5 * GB, 0));
        assert!(!has_room(Some(4 * GB), Some(70 * GB), 5 * GB, 0));
    }
}
