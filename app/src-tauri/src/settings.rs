//! Starting with the user's session, and deleting everything.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Stdio,
};

use tauri::{AppHandle, Manager, State};

use crate::{
    chat::Talk,
    engines::replace,
    models,
    ollama::{Busy, Work, help},
};

/// `TryExec`: nothing is started, and nobody sees an error, once the package is gone.
const ENTRY: &str = "[Desktop Entry]
Type=Application
Name=AIDirectio
Comment=Private AI at home, reachable from anywhere
TryExec=/usr/bin/aidirectio
Exec=/usr/bin/aidirectio --at-login
Icon=aidirectio
";

/// Every common desktop starts what is in this folder.
fn entry(app: &AppHandle) -> Option<PathBuf> {
    let folder = app.path().config_dir().ok()?.join("autostart");
    Some(folder.join("io.github.frequency32.aidirectio.desktop"))
}

/// Some desktops switch an entry off with a line instead of deleting it.
fn is_on(entry: &Path) -> bool {
    fs::read_to_string(entry).is_ok_and(|text| {
        text.lines().any(|line| line.starts_with("Exec="))
            && !text.lines().any(|line| {
                let line = line.replace(' ', "").to_lowercase();
                line == "hidden=true" || line == "x-gnome-autostart-enabled=false"
            })
    })
}

#[tauri::command]
pub fn starts_at_login(app: AppHandle) -> bool {
    entry(&app).is_some_and(|entry| is_on(&entry))
}

#[tauri::command(async)]
pub fn start_at_login(app: AppHandle, yes: bool) -> Result<(), &'static str> {
    let entry = entry(&app).ok_or("disk")?;
    if yes {
        replace(&entry, ENTRY.as_bytes()).map_err(|_| "disk")
    } else {
        gone(fs::remove_file(entry))
    }
}

fn gone(result: io::Result<()>) -> Result<(), &'static str> {
    match result {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err("disk"),
        _ => Ok(()),
    }
}

/// Deletes the engines, the models, which devices were allowed, the chats with their key, and the settings. Afterwards
/// the app has to start anew. Tailscale and the package stay.
///
/// What needs the password comes first: whoever closes that window has lost nothing.
#[tauri::command(async)]
pub fn delete_everything(app: AppHandle, work: State<Work>, talk: State<Talk>) -> Result<(), String> {
    let _busy = Busy::start(&work)?;
    let _quiet = talk.quiet()?;
    // Where it is can't be found out any more once the choice of a folder is deleted.
    let unfinished = models::unfinished();
    if ["/opt/aidirectio", "/var/lib/aidirectio"]
        .iter()
        .any(|one| Path::new(one).exists())
    {
        help(&["remove-ollama-and-models"], Stdio::null(), |_| {})?;
    }
    if let Some(unfinished) = unfinished {
        gone(fs::remove_dir_all(unfinished))?;
    }
    talk.delete_all(&app)?;
    if let Some(entry) = entry(&app) {
        gone(fs::remove_file(entry))?;
    }
    for folder in [app.path().app_config_dir(), app.path().app_cache_dir()] {
        gone(fs::remove_dir_all(folder.map_err(|_| "disk")?))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::AT_LOGIN;

    #[test]
    fn the_entry_counts_only_while_it_is_switched_on() {
        let path = std::env::temp_dir().join(format!("aidirectio-entry-{}", std::process::id()));
        assert!(!is_on(&path));
        fs::write(&path, ENTRY).unwrap();
        assert!(is_on(&path) && ENTRY.contains(AT_LOGIN));
        for off in ["Hidden=true", "Hidden = true", "X-GNOME-Autostart-enabled=false"] {
            fs::write(&path, format!("{ENTRY}{off}\n")).unwrap();
            assert!(!is_on(&path), "{off}");
        }
        gone(fs::remove_file(&path)).unwrap();
        assert_eq!(gone(fs::remove_file(&path)), Ok(()));
    }
}
