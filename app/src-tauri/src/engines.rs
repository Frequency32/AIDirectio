//! The engines to choose from: installs, removes and remembers which one answers.

use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use aidirectio_download::Known;
use aidirectio_gateway::engines::Engine;
use aidirectio_helper::engines::Extra;
use serde::Serialize;
use tauri::{AppHandle, Manager, State, ipc::Channel};

use crate::ollama::{Busy, Progress, Work, cache, fetch, help, help_with};

#[derive(Serialize)]
pub struct Listed {
    id: Engine,
    /// The installed version.
    version: Option<String>,
    /// AIDirectio has a newer one.
    outdated: bool,
    running: bool,
    /// Answers the next question.
    chosen: bool,
    /// What has to be downloaded, in bytes.
    download: u64,
}

fn extra(engine: Engine) -> Option<Extra> {
    Extra::find(engine.id())
}

/// The version this AIDirectio was tested with, and installs.
fn ours(engine: Engine) -> &'static str {
    extra(engine).map_or(aidirectio_helper::VERSION, Extra::version)
}

pub fn installed(engine: Engine) -> Option<String> {
    match extra(engine) {
        Some(extra) => aidirectio_helper::installed_extra(extra),
        None => aidirectio_helper::installed(),
    }
}

#[tauri::command(async)]
pub fn engines(app: AppHandle) -> Vec<Listed> {
    let chosen = chosen(&app);
    let list = Engine::ALL.into_iter().map(|id| {
        let version = installed(id);
        Listed {
            id,
            outdated: version.as_deref().is_some_and(|one| one != ours(id)),
            running: version.is_some() && service_state(id) == "active",
            version,
            chosen: id == chosen,
            download: extra(id).map_or(aidirectio_helper::SIZE, Extra::size),
        }
    });
    list.collect()
}

/// What systemd says about an engine. Anyone may ask this; it needs no admin rights.
pub fn service_state(engine: Engine) -> String {
    let service = format!("aidirectio-{}.service", engine.id());
    let answer = Command::new("/usr/bin/systemctl")
        .args(["show", "--property=ActiveState", "--value", &service])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    answer.map_or(String::new(), |answer| {
        String::from_utf8_lossy(&answer.stdout).trim().into()
    })
}

fn choice(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("engine"))
}

/// The engine the user chose, or Ollama if that one isn't installed any more.
pub fn chosen(app: &AppHandle) -> Engine {
    choice(app)
        .and_then(|path| read(&path))
        .filter(|engine| installed(*engine).is_some())
        .unwrap_or_default()
}

fn read(path: &Path) -> Option<Engine> {
    let mut text = String::new();
    File::open(path).ok()?.take(100).read_to_string(&mut text).ok()?;
    Engine::find(text.trim())
}

#[tauri::command(async)]
pub fn choose_engine(app: AppHandle, id: Engine) -> Result<(), &'static str> {
    if installed(id).is_none() {
        return Err("engine-missing");
    }
    let path = choice(&app).ok_or("disk")?;
    replace(&path, id.id().as_bytes()).map_err(|_| "disk")?;
    let _ = crate::devices::tell_way(&app);
    Ok(())
}

/// Writes a small file in the app's settings folder, all of it or nothing.
pub fn replace(path: &Path, content: &[u8]) -> io::Result<()> {
    let folder = path.parent().expect("a file in a folder");
    fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    let new = path.with_extension("new");
    fs::write(&new, content)?;
    fs::rename(new, path)
}

/// Adds an engine to Ollama. The files go to the helper one after the other.
#[tauri::command(async)]
pub fn install_engine(
    app: AppHandle,
    work: State<Work>,
    id: Engine,
    progress: Channel<Progress>,
) -> Result<(), &'static str> {
    let _busy = Busy::start(&work)?;
    let extra = extra(id).ok_or("failed")?;
    let mut paths = vec![];
    for (number, file) in extra.files().iter().enumerate() {
        let known = Known {
            url: file.url,
            size: file.size,
            sha256: file.sha256,
        };
        let before = extra.files()[..number].iter().map(|file| file.size).sum();
        let target = cache(&app)?.join(format!("{}-{number}", extra.id()));
        paths.push(fetch(&work, known, &target, &progress, (before, extra.size()))?);
    }
    let _ = progress.send(Progress::Installing);
    let files: Result<Vec<_>, _> = paths.iter().map(File::open).collect();
    let files = files.map_err(|_| "disk")?;
    help_with(&[&format!("install-{}", extra.id())], files, |_| {})?;
    for path in paths {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

#[tauri::command(async)]
pub fn remove_engine(work: State<Work>, id: Engine) -> Result<(), &'static str> {
    let _busy = Busy::start(&work)?;
    let extra = extra(id).ok_or("failed")?;
    help(&[&format!("remove-{}", extra.id())], Stdio::null(), |_| {})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_engine_has_an_installer_and_the_choice_is_kept() {
        for engine in Engine::ALL {
            assert_eq!(extra(engine).is_none(), engine == Engine::Ollama);
        }
        let folder = std::env::temp_dir().join(format!("aidirectio-engine-{}", std::process::id()));
        let path = folder.join("engine");
        assert_eq!(read(&path), None);
        replace(&path, b"koboldcpp").unwrap();
        assert_eq!(read(&path), Some(Engine::KoboldCpp));
        fs::write(&path, "../something").unwrap();
        assert_eq!(read(&path), None);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    #[ignore = "needs the internet: cargo test -p aidirectio engines -- --ignored"]
    fn every_file_is_where_we_say() {
        let folder = std::env::temp_dir().join(format!("aidirectio-files-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        for file in Extra::ALL.iter().flat_map(|extra| extra.files()) {
            let known = Known {
                url: file.url,
                size: file.size,
                sha256: file.sha256,
            };
            // The big ones only begin.
            let small = file.size < 10_000_000;
            let result = aidirectio_download::download(known, &folder.join("file"), |bytes| small || bytes < 1_000_000);
            let expected = if small {
                Ok(())
            } else {
                Err(aidirectio_download::Problem::Cancelled)
            };
            assert_eq!(result, expected, "{}", file.url);
            fs::remove_file(folder.join("file")).unwrap();
        }
        fs::remove_dir(folder).unwrap();
    }
}
