//! The advanced options of an engine, in a window of their own. That window may only read and save them, nothing else.

use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    thread,
};

use crate::language::say;
use aidirectio_gateway::{
    engines::Engine,
    options::{self, Chosen, Setting},
};
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// The capability `options` is for windows that begin with this.
const WINDOW: &str = "options-";

fn place(app: &AppHandle, engine: Engine) -> Option<PathBuf> {
    let folder = app.path().app_config_dir().ok()?;
    Some(folder.join(format!("options-{}.json", engine.id())))
}

/// What the user set. Everything is automatic if the file is missing or not good.
pub fn chosen(app: &AppHandle, engine: Engine) -> Chosen {
    place(app, engine).map_or_else(Chosen::new, |path| read(&path, engine))
}

fn read(path: &Path, engine: Engine) -> Chosen {
    let read = || -> Option<Chosen> {
        let mut text = String::new();
        File::open(path).ok()?.take(10_000).read_to_string(&mut text).ok()?;
        serde_json::from_str(&text).ok()
    };
    read()
        .filter(|chosen| options::check(engine, chosen).is_ok())
        .unwrap_or_default()
}

fn write(path: &Path, chosen: &Chosen) -> io::Result<()> {
    crate::engines::replace(path, serde_json::to_string(chosen)?.as_bytes())
}

#[derive(Serialize)]
pub struct Options {
    settings: Vec<Setting>,
    chosen: Chosen,
    /// How many threads this computer's processor has.
    threads: usize,
}

/// The engine this window is for. The window can't choose another one.
fn engine_of(window: &WebviewWindow) -> Result<Engine, &'static str> {
    let id = window.label().strip_prefix(WINDOW);
    id.and_then(Engine::find).ok_or("failed")
}

#[tauri::command(async)]
pub fn engine_options(app: AppHandle, window: WebviewWindow) -> Result<Options, &'static str> {
    let engine = engine_of(&window)?;
    Ok(Options {
        settings: options::of(engine).copied().collect(),
        chosen: chosen(&app, engine),
        threads: thread::available_parallelism().map_or(1, usize::from),
    })
}

#[tauri::command(async)]
pub fn save_engine_options(app: AppHandle, window: WebviewWindow, chosen: Chosen) -> Result<(), &'static str> {
    let engine = engine_of(&window)?;
    options::check(engine, &chosen)?;
    let path = place(&app, engine).ok_or("disk")?;
    write(&path, &chosen).map_err(|_| "disk")?;
    let _ = crate::devices::tell_way(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn open_engine_options(app: AppHandle, id: Engine) -> Result<(), &'static str> {
    let label = format!("{WINDOW}{}", id.id());
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.unminimize();
        return window.set_focus().map_err(|_| "failed");
    }
    let page = WebviewUrl::App(format!("index.html#/options/{}", id.id()).into());
    WebviewWindowBuilder::new(&app, label, page)
        .title(title(id))
        .inner_size(720.0, 800.0)
        .min_inner_size(480.0, 400.0)
        .build()
        .map_err(|_| "failed")?;
    Ok(())
}

fn title(engine: Engine) -> String {
    let name = match engine {
        Engine::Ollama => "Ollama",
        Engine::LlamaCpp => "llama.cpp",
        Engine::KoboldCpp => "KoboldCpp",
    };
    say("{name}: Advanced Options").replace("{name}", name)
}

/// The language has changed.
pub fn rename(app: &AppHandle) {
    for (_, window) in app.webview_windows() {
        if let Ok(engine) = engine_of(&window) {
            let _ = window.set_title(&title(engine));
        }
    }
}

/// Without the main window, the others have no use.
pub fn close_all(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if label.starts_with(WINDOW) {
            let _ = window.destroy();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_kept_and_bad_files_change_nothing() {
        let folder = std::env::temp_dir().join(format!("aidirectio-options-{}", std::process::id()));
        let path = folder.join("options-llama-cpp.json");
        let read = || read(&path, Engine::LlamaCpp);
        assert_eq!(read(), Chosen::new());
        let some = Chosen::from([("threads".into(), 4.into()), ("mmap".into(), "off".into())]);
        write(&path, &some).unwrap();
        assert_eq!(read(), some);
        for bad in ["{", "[]", r#"{"host":"0.0.0.0"}"#, r#"{"threads":100000}"#] {
            std::fs::write(&path, bad).unwrap();
            assert_eq!(read(), Chosen::new(), "{bad}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
