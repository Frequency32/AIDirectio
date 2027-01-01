//! What happens when the user closes the window. Either AIDirectio goes on with an icon in the task bar, so that devices
//! can still chat and see saved chats, or it exits, and all its services stop with it until it is opened again.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use aidirectio_gateway::{SOCKET, client, engines::Engine};
use ksni::{
    MenuItem, Tray,
    blocking::{Handle, TrayMethods},
    menu::StandardItem,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::{
    chat::Talk,
    engines::{replace, service_state},
    language::say,
    ollama::{Work, switch},
    options,
    window::{self, show},
};

/// How long the desktop may take at the start of a session until it can show icons.
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct Closing {
    /// Whether the desktop shows our icon. GNOME doesn't without an extension.
    icon: AtomicBool,
    leaving: AtomicBool,
    /// Before that, `begin` decides what happens without an icon.
    begun: AtomicBool,
}

struct Icon(AppHandle);

impl Icon {
    fn is_there(&self, yes: bool) {
        let state = self.0.state::<Closing>();
        state.icon.store(yes, Ordering::SeqCst);
        // The way back to a window that was put away went with the icon.
        if !yes && state.begun.load(Ordering::SeqCst) && !state.leaving.load(Ordering::SeqCst) {
            bring_back(&self.0);
        }
    }

    fn open(&self, token: Option<String>) {
        let app = self.0.clone();
        let _ = self
            .0
            .run_on_main_thread(move || show(&app, &token.unwrap_or_default()));
    }
}

impl Tray for Icon {
    fn id(&self) -> String {
        "aidirectio".into()
    }

    fn title(&self) -> String {
        "AIDirectio".into()
    }

    fn icon_name(&self) -> String {
        "aidirectio".into()
    }

    /// For desktops that don't find it by its name.
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let Some(icon) = self.0.default_window_icon() else {
            return vec![];
        };
        vec![ksni::Icon {
            width: icon.width().cast_signed(),
            height: icon.height().cast_signed(),
            data: icon
                .rgba()
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|[r, g, b, a]| [*a, *r, *g, *b])
                .collect(),
        }]
    }

    fn activate(&mut self, _x: i32, _y: i32, token: Option<String>) {
        self.open(token);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let item = |label: String, activate: fn(&mut Icon, Option<String>)| {
            StandardItem {
                label,
                activate: Box::new(activate),
                ..Default::default()
            }
            .into()
        };
        vec![
            item(say("Open AIDirectio"), |icon, token| icon.open(token)),
            MenuItem::Separator,
            item(say("Exit the Program"), |icon, _| leave(&icon.0)),
        ]
    }

    fn tray_unavailable(&self, _why: ksni::Error) -> bool {
        self.is_there(false);
        // It may still come, for example right after the login.
        true
    }

    fn tray_available(&self) {
        self.is_there(true);
    }
}

/// Keeps the icon for as long as the app runs.
struct Shown(Handle<Icon>);

/// The language has changed, so the menu has to be read again.
pub fn rename(app: &AppHandle) {
    if let Some(icon) = app.try_state::<Shown>() {
        icon.0.update(|_| {});
    }
}

/// Puts the icon into the task bar and opens the window. `waits`: the session has just begun, so the user didn't ask for
/// a window.
pub fn begin(app: &AppHandle, waits: bool) {
    let app = app.clone();
    thread::spawn(move || {
        let state = app.state::<Closing>();
        state.icon.store(true, Ordering::SeqCst);
        match Icon(app.clone()).assume_sni_available(true).spawn() {
            Ok(icon) => {
                app.manage(Shown(icon));
            }
            Err(_) => state.icon.store(false, Ordering::SeqCst),
        }
        if waits && !soon(&state.icon) {
            bring_back(&app);
        }
        state.begun.store(true, Ordering::SeqCst);
    });
}

fn soon(yes: &AtomicBool) -> bool {
    let step = Duration::from_millis(250);
    (0..PATIENCE.as_millis() / step.as_millis()).any(|_| {
        yes.load(Ordering::SeqCst) || {
            thread::sleep(step);
            false
        }
    }) || yes.load(Ordering::SeqCst)
}

fn main(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

/// A window that was never shown isn't in the task bar yet.
fn minimize(window: &WebviewWindow) {
    let _ = window.minimize();
    let _ = window.show();
    let _ = window.minimize();
}

/// Without an icon, a window that is hidden couldn't be found again.
fn bring_back(app: &AppHandle) {
    let here = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = main(&here).filter(|window| !window.is_visible().unwrap_or(true)) {
            minimize(&window);
        }
    });
}

/// The user closed the window.
pub fn closed(app: &AppHandle) {
    if exits(app) {
        return leave(app);
    }
    let Some(window) = main(app) else { return };
    options::close_all(app);
    if app.state::<Closing>().icon.load(Ordering::SeqCst) {
        let _ = window.hide();
    } else {
        minimize(&window);
    }
}

fn setting(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("after-closing"))
}

fn exits(app: &AppHandle) -> bool {
    setting(app).is_some_and(|path| fs::read_to_string(path).is_ok_and(|text| text.trim() == "exit"))
}

#[derive(Serialize)]
pub struct AfterClosing {
    exits: bool,
    icon: bool,
}

#[tauri::command]
pub fn after_closing(app: AppHandle, closing: State<Closing>) -> AfterClosing {
    AfterClosing {
        exits: exits(&app),
        icon: closing.icon.load(Ordering::SeqCst),
    }
}

#[tauri::command(async)]
pub fn exit_after_closing(app: AppHandle, yes: bool) -> Result<(), &'static str> {
    let path = setting(&app).ok_or("disk")?;
    replace(&path, if yes { b"exit" } else { b"stay" }).map_err(|_| "disk")
}

#[tauri::command]
pub fn exit_program(app: AppHandle) {
    leave(&app);
}

/// Stops every service and ends the program. What is still going on isn't cut off without asking.
fn leave(app: &AppHandle) {
    if app.state::<Closing>().leaving.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        if let Some((title, text)) = going_on(&app)
            && !ask(&app, &title, &text)
        {
            return stay(&app);
        }
        window::will_leave(true);
        options::close_all(&app);
        if let Some(window) = main(&app) {
            let _ = window.hide();
        }
        let problem = match rest() {
            Ok(()) => None,
            // The helper may not be cut off: it would leave things half done.
            Err("busy") => {
                app.dialog()
                    .message(say("Wait until the installation is finished, then exit again."))
                    .title(say("AIDirectio Is Still Installing"))
                    .kind(MessageDialogKind::Warning)
                    .blocking_show();
                return stay(&app);
            }
            Err(_) => Some((
                say("The Services Couldn't Be Stopped"),
                say("If you exit anyway, AIDirectio's services go on in the background."),
            )),
        };
        if let Some((title, text)) = problem
            && !ask(&app, &title, &text)
        {
            return stay(&app);
        }
        crate::log::note("AIDirectio exited");
        app.exit(0);
    });
}

fn stay(app: &AppHandle) {
    window::will_leave(false);
    app.state::<Closing>().leaving.store(false, Ordering::SeqCst);
    let here = app.clone();
    let _ = app.run_on_main_thread(move || show(&here, ""));
}

fn ask(app: &AppHandle, title: &str, text: &str) -> bool {
    app.dialog()
        .message(text)
        .title(title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            say("Exit Anyway"),
            say("Keep Running"),
        ))
        .blocking_show()
}

fn going_on(app: &AppHandle) -> Option<(String, String)> {
    if app.state::<Work>().is_busy() {
        return Some((
            say("Something Is Still Being Installed"),
            say("A download goes on where it stopped when you start it again."),
        ));
    }
    // Models can only be taken out of the memory while nobody is waiting for an answer, on any device. An engine that
    // rests isn't asked, because that would start it.
    let runs = Engine::ALL.into_iter().any(|engine| service_state(engine) == "active");
    let answering = app.state::<Talk>().is_answering()
        || runs && client::unload(Path::new(SOCKET)).is_err_and(|problem| problem == "chat-busy");
    answering.then_some((
        say("An Answer Is Still Being Written"),
        say("You or one of your devices is waiting for it. If you exit now, it stays unfinished."),
    ))
}

fn are_installed() -> bool {
    Path::new("/opt/aidirectio/REVISION").exists()
}

fn rest() -> Result<(), &'static str> {
    if are_installed() { switch("rest") } else { Ok(()) }
}

/// Starts the services again if they were stopped. Without them, the window opens anyway and says what is missing.
pub fn wake() {
    if are_installed() && !Path::new(SOCKET).exists() {
        let _ = switch("wake");
    }
}
