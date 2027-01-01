//! The user's other devices: opens and closes the door for them, pairs and removes them. The page gets the QR code as a
//! picture only, never the secret in it.

use std::{path::Path, process::Stdio, time::Duration};

use aidirectio_gateway::{
    SOCKET, client,
    phones::{Known, Stage, Way},
};
use qrcodegen::{QrCode, QrCodeEcc};
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::{
    ollama::{Busy, Work, help},
    tailscale::{tailscale, word},
};

fn gateway() -> &'static Path {
    Path::new(SOCKET)
}

/// Devices are answered by the same engine, with the same options, as this app.
pub fn tell_way(app: &AppHandle) -> Result<(), String> {
    let engine = crate::engines::chosen(app);
    let options = crate::options::chosen(app, engine);
    client::set_way(gateway(), &Way { engine, options })
}

#[tauri::command(async)]
pub fn devices() -> Result<Vec<Known>, String> {
    client::devices(gateway())
}

#[tauri::command(async)]
pub fn remove_device(id: &str) -> Result<(), String> {
    client::remove_device(gateway(), id)
}

/// Whether a device may see, change and delete the saved chats.
#[tauri::command(async)]
pub fn share_chats(id: &str, yes: bool) -> Result<(), String> {
    client::share_chats(gateway(), id, yes)
}

/// Whether a device that may see the saved chats may also chat without saving.
#[tauri::command(async)]
pub fn allow_incognito(id: &str, yes: bool) -> Result<(), String> {
    client::allow_incognito(gateway(), id, yes)
}

/// Lets devices reach the gateway's second door, then opens the page once, as a device would. That also makes
/// Tailscale fetch the certificate, which can take a minute.
#[tauri::command(async)]
pub fn open_door(work: State<Work>, name: &str) -> Result<(), &'static str> {
    let _busy = Busy::start(&work)?;
    help(&["open-door", name], Stdio::null(), |_| {}).map_err(|problem| match word(problem) {
        "tailscale-failed" => "door-failed",
        other => other,
    })?;
    if page_opens(Duration::from_secs(100)) {
        Ok(())
    } else {
        Err("no-certificate")
    }
}

#[tauri::command(async)]
pub fn check_door() -> bool {
    page_opens(Duration::from_secs(60))
}

fn page_opens(patience: Duration) -> bool {
    let found = tailscale();
    let place = found.full_name.zip(found.address);
    place.is_some_and(|(name, address)| aidirectio_download::opens(&name, address, patience))
}

#[tauri::command(async)]
pub fn close_door(work: State<Work>) -> Result<(), &'static str> {
    let _busy = Busy::start(&work)?;
    help(&["close-door"], Stdio::null(), |_| {}).map_err(word)
}

/// A QR code: the dark squares as an SVG path, one unit each, and how many units a side has.
#[derive(Serialize)]
pub struct Picture {
    path: String,
    side: i32,
}

#[derive(Serialize)]
pub struct Code {
    #[serde(flatten)]
    picture: Picture,
    /// For devices without a camera: where to go, and what to type there.
    address: String,
    typed: String,
}

#[tauri::command(async)]
pub fn begin_pairing(app: AppHandle) -> Result<Code, String> {
    let found = tailscale();
    let name = found.full_name.filter(|_| found.open).ok_or("door-closed")?;
    tell_way(&app)?;
    let (secret, typed) = client::begin_pairing(gateway())?;
    let address = format!("https://{name}");
    let picture = draw(&format!("{address}/#p={secret}")).ok_or("failed")?;
    Ok(Code {
        picture,
        address,
        typed,
    })
}

/// The page for devices, with a QR code that only leads there. It holds no secret and adds nobody.
#[derive(Serialize)]
pub struct WebPage {
    #[serde(flatten)]
    picture: Picture,
    address: String,
}

fn address() -> Option<String> {
    let found = tailscale();
    found
        .full_name
        .filter(|_| found.open)
        .map(|name| format!("https://{name}"))
}

#[tauri::command(async)]
pub fn web_page() -> Result<WebPage, &'static str> {
    let address = address().ok_or("door-closed")?;
    let picture = draw(&address).ok_or("failed")?;
    Ok(WebPage { picture, address })
}

/// Opens it in the user's browser. The address is found here, never taken from the window.
#[tauri::command(async)]
pub fn open_web_page() -> bool {
    address().is_some_and(|address| crate::browse(&address))
}

fn draw(text: &str) -> Option<Picture> {
    let code = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let side = code.size();
    let mut path = String::new();
    for y in 0..side {
        for x in (0..side).filter(|x| code.get_module(*x, y)) {
            path += &format!("M{x} {y}h1v1h-1z");
        }
    }
    Some(Picture { path, side })
}

#[tauri::command(async)]
pub fn pairing() -> Result<Stage, String> {
    client::pairing(gateway())
}

#[tauri::command(async)]
pub fn allow_device(number: &str) -> Result<(), String> {
    client::allow(gateway(), number)
}

#[tauri::command(async)]
pub fn cancel_pairing() -> Result<(), String> {
    client::cancel_pairing(gateway())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_code_is_a_picture() {
        let code = super::draw(&format!("https://home.example.ts.net/#p={}", "a".repeat(43))).unwrap();
        assert!(code.side < 50 && code.path.starts_with("M0 0h1v1h-1z"));
    }
}
