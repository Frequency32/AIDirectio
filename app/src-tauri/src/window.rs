//! One window only: starting the app again, for example from the menu while its icon waits in the task bar, shows the
//! one that runs. Two at once would get in each other's way.

use std::{
    env,
    fs::{self, File, TryLockError},
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use gtk::prelude::GtkWindowExt;
use tauri::{AppHandle, Manager};

/// How the session starts this program: only its icon is then in the task bar.
pub const AT_LOGIN: &str = "--at-login";

/// The first one that runs. The lock ends with the program, however that ends.
pub struct First {
    _lock: File,
    door: UnixListener,
}

pub enum Start {
    First(First),
    /// Another one runs and was asked to show itself.
    Again,
    /// Without a folder for the session, nobody can tell.
    Unknown,
}

/// A folder of the session. Only this user can open it, and it is gone after logging out.
fn place() -> Option<PathBuf> {
    let session = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    session.is_absolute().then(|| session.join("aidirectio-window"))
}

/// What the app leaves when it starts itself anew: the user is waiting for the window.
fn restarting(place: &Path) -> PathBuf {
    place.join("restarting")
}

/// Whoever opens the app while it is stopping its services waits until it has ended, instead of being shown a window that
/// is about to go.
pub fn will_leave(yes: bool) {
    if let Some(place) = place() {
        let _ = match yes {
            true => File::create(leaving(&place)).map(drop),
            false => fs::remove_file(leaving(&place)),
        };
    }
}

fn leaving(place: &Path) -> PathBuf {
    place.join("leaving")
}

/// Call this just before the app starts itself anew.
pub fn will_restart() {
    if let Some(place) = place() {
        let _ = File::create(restarting(&place));
    }
}

/// Also says whether the window should wait.
pub fn start() -> (Start, bool) {
    let place = place().filter(|place| fs::create_dir_all(place).is_ok());
    let restarted = place
        .as_deref()
        .is_some_and(|place| fs::remove_file(restarting(place)).is_ok());
    // It is started anew with the same words, so those alone don't say that the session has just begun.
    let waits = !restarted && env::args().nth(1).as_deref() == Some(AT_LOGIN);
    let token = env::var("XDG_ACTIVATION_TOKEN").or_else(|_| env::var("DESKTOP_STARTUP_ID"));
    let start = place.and_then(|place| take(&place, restarted, &token.unwrap_or_default()));
    (start.unwrap_or(Start::Unknown), waits)
}

fn take(place: &Path, restarted: bool, token: &str) -> Option<Start> {
    let lock = File::create(place.join("lock")).ok()?;
    let door = place.join("door");
    let mut tries = 0;
    loop {
        // The one before needs a moment to end, and longer to stop its services.
        let most = if leaving(place).exists() {
            300
        } else {
            100 * usize::from(restarted)
        };
        match lock.try_lock() {
            Ok(()) => {
                let _ = fs::remove_file(leaving(place));
                let _ = fs::remove_file(&door);
                let door = UnixListener::bind(&door).ok()?;
                return Some(Start::First(First { _lock: lock, door }));
            }
            Err(TryLockError::WouldBlock) if tries >= most => break,
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(100)),
            Err(TryLockError::Error(_)) => return None,
        }
        tries += 1;
    }
    // The other one may have the lock but no door yet.
    for _ in 0..20 {
        if let Ok(mut other) = UnixStream::connect(&door) {
            other.write_all(token.as_bytes()).ok()?;
            return Some(Start::Again);
        }
        thread::sleep(Duration::from_millis(100));
    }
    None
}

impl First {
    /// Shows the window whenever somebody starts the app again. The desktop gave them a token that allows it to come to
    /// the front.
    pub fn listen(self, app: AppHandle) {
        thread::spawn(move || {
            while let Some(token) = self.next() {
                let here = app.clone();
                let _ = app.run_on_main_thread(move || show(&here, &token));
            }
        });
    }

    fn next(&self) -> Option<String> {
        let (other, _) = self.door.accept().ok()?;
        let mut token = String::new();
        let _ = other.set_read_timeout(Some(Duration::from_secs(1)));
        let _ = other.take(1024).read_to_string(&mut token);
        Some(token.chars().filter(char::is_ascii_graphic).collect())
    }
}

pub fn show(app: &AppHandle, token: &str) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let _ = window.unminimize();
    let _ = window.show();
    if let Ok(window) = window.gtk_window() {
        if !token.is_empty() {
            window.set_startup_id(token);
        }
        window.present();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_one_asks_the_first() {
        let place = env::temp_dir().join(format!("aidirectio-window-{}", std::process::id()));
        fs::create_dir_all(&place).unwrap();
        // What a crash left behind.
        drop(UnixListener::bind(place.join("door")).unwrap());
        let Some(Start::First(first)) = take(&place, false, "") else {
            panic!("the first one")
        };
        assert!(matches!(take(&place, false, "a token\n"), Some(Start::Again)));
        assert_eq!(first.next().as_deref(), Some("atoken"));
        // A new version waits until the old one has ended.
        let old = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            drop(first);
        });
        assert!(matches!(take(&place, true, ""), Some(Start::First(_))));
        old.join().unwrap();
        // The same while it stops its services.
        let Some(Start::First(first)) = take(&place, false, "") else {
            panic!("free again")
        };
        File::create(leaving(&place)).unwrap();
        let old = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            drop(first);
        });
        assert!(matches!(take(&place, false, ""), Some(Start::First(_))));
        assert!(!leaving(&place).exists());
        old.join().unwrap();
        fs::remove_dir_all(place).unwrap();
    }
}
