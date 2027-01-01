mod chat;
mod closing;
mod connection;
mod dashboard;
mod devices;
mod engines;
mod language;
mod log;
mod models;
mod news;
mod ollama;
mod options;
mod security;
mod settings;
mod tailscale;
mod window;

use std::process::{Command, Stdio};

use aidirectio_hardware::{Guide, Report};
use tauri::Manager;
use window::Start;

/// Looks at the computer. It only reads. `async` keeps the window responsive meanwhile.
#[tauri::command(async)]
fn check_computer() -> Report {
    aidirectio_hardware::check()
}

/// Opens an official guide in the web browser. The page can only name a guide from the fixed list, never an address.
#[tauri::command(async)]
fn open_guide(guide: Guide) -> bool {
    browse(guide.url())
}

/// Opens a page in the user's web browser. Never call this with an address that hasn't been checked.
fn browse(page: &str) -> bool {
    Command::new("/usr/bin/xdg-open")
        .arg(page)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn main() {
    let (start, waits) = window::start();
    if matches!(start, Start::Again) {
        return;
    }
    closing::wake();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(ollama::Work::default())
        .manage(models::Seen::default())
        .manage(chat::Talk::default())
        .manage(closing::Closing::default())
        .manage(log::Shown::default())
        .manage(std::sync::Mutex::new(aidirectio_hardware::live::Meter::default()))
        .setup(move |app| {
            let app = app.handle().clone();
            language::begin(&app);
            log::begin(&app);
            if !waits && let Some(window) = app.get_webview_window("main") {
                window.show()?;
            }
            closing::begin(&app, waits);
            if let Start::First(first) = start {
                first.listen(app.clone());
            }
            std::thread::spawn(move || {
                // The user may have chosen another engine with an earlier version. Without a gateway, nobody asks it.
                let _ = devices::tell_way(&app);
                chat::sit_at_desk(&app);
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    closing::closed(window.app_handle());
                }
                tauri::WindowEvent::Destroyed => options::close_all(window.app_handle()),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            check_computer,
            open_guide,
            connection::check_connection,
            connection::compare_addresses,
            tailscale::tailscale,
            tailscale::set_up_tailscale,
            tailscale::open_tailscale_sign_in,
            tailscale::remove_tailscale,
            tailscale::open_tailscale_certificates,
            tailscale::open_tailscale_console,
            devices::devices,
            devices::remove_device,
            devices::share_chats,
            devices::allow_incognito,
            devices::open_door,
            devices::check_door,
            devices::close_door,
            devices::web_page,
            devices::open_web_page,
            devices::begin_pairing,
            devices::pairing,
            devices::allow_device,
            devices::cancel_pairing,
            ollama::ollama_version,
            ollama::install_ollama,
            ollama::cancel_install,
            ollama::remove_ollama,
            ollama::ollama_outdated,
            ollama::update_ollama_parts,
            engines::engines,
            engines::install_engine,
            engines::remove_engine,
            engines::choose_engine,
            options::open_engine_options,
            options::engine_options,
            options::save_engine_options,
            models::models,
            models::models_folder,
            models::add_model,
            models::remove_model,
            models::remove_own_model,
            models::look_up_ollama,
            models::search_hugging_face,
            models::hugging_face_versions,
            models::choose_model_file,
            models::add_found_model,
            models::choose_models_folder,
            models::use_default_folder,
            chat::chats,
            chat::open_chat,
            chat::chat_models,
            chat::add_message,
            chat::answer,
            chat::answer_incognito,
            chat::stop_answer,
            chat::delete_chat,
            chat::delete_all_chats,
            chat::rename_chat,
            chat::search_chats,
            chat::follow_chats,
            dashboard::dashboard,
            dashboard::unload_models,
            security::closed_off,
            settings::starts_at_login,
            settings::start_at_login,
            settings::delete_everything,
            language::language,
            language::choose_language,
            closing::after_closing,
            closing::exit_after_closing,
            closing::exit_program,
            log::read_log,
            log::copy_log,
            log::save_log,
            log::note_problem,
            news::news,
            news::app_version,
            news::looks_for_updates,
            news::look_for_updates,
            news::update_app,
            news::restart_app,
        ])
        .run(tauri::generate_context!())
        .expect("AIDirectio could not open its window");
}
