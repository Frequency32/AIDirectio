//! The door for the user's other devices. It is a second socket file that only Tailscale may open, with far fewer
//! routes than the owner's: a device can list models and chat, and see the saved chats if the owner allows that too.
//! Before that it has to be paired.
//!
//! **Pairing.** The owner's screen shows a QR code with a random 256-bit secret, good for one device and five minutes.
//! Where there is no camera, a shorter code (140 bits) can be typed instead. Whichever is used first ends the other.
//! The device makes a key pair, whose private half never leaves its browser, and proves that it knows the secret. Both
//! screens then show the same number, and the owner allows the device. The secret itself is never sent.
//!
//! **Signing in.** The device answers a fresh challenge twice: with its key (ECDSA P-256), and with a second key made
//! from the secret of the QR code (HMAC-SHA256). A quantum computer could forge the first, but not the second.
//!
//! **New keys.** A device can replace both, for example because its owner no longer wants to unlock them with a finger.
//! It proves that it has the old ones. The new second key is made on both sides from the old one and is never sent.

use std::{
    collections::{HashMap, VecDeque},
    convert::Infallible,
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use base64ct::{Base64UrlUnpadded, Encoding};
use futures_util::{StreamExt, stream};
use hmac::{Hmac, KeyInit, Mac};
use p256::ecdsa::{Signature, VerifyingKey, signature::Verifier};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::{Semaphore, mpsc, watch};

use crate::{
    Gateway, Refusal, Shared,
    chat::{self, Message, Piece, Question},
    engines::Engine,
    options::{self, Chosen},
};

/// Only the admin, and so Tailscale, may open it.
pub const SOCKET: &str = "/run/aidirectio/phone.sock";
/// How long a QR code is good, and then how long the owner has to compare the numbers.
const CODE: Duration = Duration::from_secs(300);
const DECIDE: Duration = Duration::from_secs(180);
const CHALLENGE: Duration = Duration::from_secs(60);
const SESSION: Duration = Duration::from_secs(12 * 3600);
const MOST_DEVICES: usize = 20;
/// Anybody in the private network can ask for one, so there have to be more than somebody can use up in a moment.
const MOST_CHALLENGES: usize = 4096;
/// For one device. A new one takes the place of its oldest.
const MOST_SESSIONS: usize = 4;
/// Requests of all devices that are being read or looked up at the same time.
const MOST_REQUESTS: usize = 16;
const COOKIE: &str = "__Host-aidirectio";

const NOT_PAIRED: Refusal = Refusal(StatusCode::UNAUTHORIZED, "not-paired");
const SIGN_IN: Refusal = Refusal(StatusCode::UNAUTHORIZED, "sign-in");
const CODE_OVER: Refusal = Refusal(StatusCode::FORBIDDEN, "code-over");
/// Every chat of this device has to be saved.
const MUST_SAVE: Refusal = Refusal(StatusCode::FORBIDDEN, "must-save");
const DISK: Refusal = Refusal(StatusCode::INTERNAL_SERVER_ERROR, "disk");

/// A device as it is kept on the disk.
#[derive(Clone, Serialize, Deserialize)]
struct Device {
    id: String,
    name: String,
    /// Its public key, and the second key that both sides made from the QR code.
    key: String,
    second: String,
    added: u64,
    seen: u64,
    /// May see, change and delete the saved chats.
    #[serde(default)]
    chats: bool,
    /// May also chat without anything being saved. Means nothing without `chats`: then nothing is ever saved.
    #[serde(default = "yes")]
    incognito: bool,
}

/// What devices from earlier versions may do.
fn yes() -> bool {
    true
}

impl Device {
    /// Whether it gets answers in chats that are saved, or in those that aren't.
    fn may_ask(&self, saved: bool) -> bool {
        if saved {
            self.chats
        } else {
            !self.chats || self.incognito
        }
    }
}

/// What devices are answered with. They can't choose it themselves.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Way {
    pub engine: Engine,
    #[serde(default)]
    pub options: Chosen,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Kept {
    devices: Vec<Device>,
    way: Way,
}

/// What a device says when it wants to be paired.
#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Asking {
    key: String,
    name: String,
    proof: String,
}

enum Pairing {
    /// The codes are on the screen. The secret beside this is the QR code's, and this is that of the code to type.
    Shown([u8; 32]),
    Asked(Asking),
    /// With the id of the new device, which it still has to hear.
    Allowed(Asking, String),
    Refused(Asking),
}

struct Session {
    device: String,
    until: Instant,
}

#[derive(Default)]
struct Inside {
    kept: Kept,
    pairing: Option<(Pairing, [u8; 32], Instant)>,
    challenges: VecDeque<(String, Instant)>,
    /// By the SHA-256 of the cookie.
    sessions: HashMap<[u8; 32], Session>,
    /// The number of each device's newest question. Only that one is answered.
    questions: HashMap<String, u64>,
}

pub(crate) struct Phones {
    file: Option<PathBuf>,
    inside: Mutex<Inside>,
    /// Told whenever an answer may have to stop: a device was removed, asked something new, or may no longer see chats.
    changed: watch::Sender<()>,
    requests: Semaphore,
}

impl Phones {
    /// Without a folder, nothing is kept.
    pub(crate) fn new(folder: Option<PathBuf>) -> io::Result<Self> {
        let file = folder.map(|folder| folder.join("devices.json"));
        let kept = match file.as_ref().map(fs::read) {
            // A damaged file must not be taken for an empty one and written over.
            Some(Ok(text)) => serde_json::from_slice(&text)?,
            Some(Err(error)) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => Kept::default(),
        };
        let inside = Inside {
            kept,
            ..Default::default()
        };
        Ok(Phones {
            file,
            inside: inside.into(),
            changed: watch::Sender::new(()),
            requests: Semaphore::new(MOST_REQUESTS),
        })
    }

    fn inside(&self) -> MutexGuard<'_, Inside> {
        self.inside.lock().expect("no panics")
    }

    /// Changes what is kept, on the disk first. If that fails, nothing has changed.
    fn change(&self, inside: &mut Inside, change: impl FnOnce(&mut Kept)) -> Result<(), Refusal> {
        let mut new = inside.kept.clone();
        change(&mut new);
        if let Some(file) = &self.file {
            write(file, &new).map_err(|_| DISK)?;
        }
        inside.kept = new;
        Ok(())
    }

    /// The device this request comes from.
    fn who(&self, headers: &HeaderMap) -> Option<String> {
        let cookies = headers.get(header::COOKIE)?.to_str().ok()?;
        let token = cookies
            .split(';')
            .find_map(|one| one.trim().strip_prefix(COOKIE)?.strip_prefix('='))?;
        let inside = self.inside();
        let session = inside.sessions.get(&fingerprint(token))?;
        let known = inside.kept.devices.iter().any(|one| one.id == session.device);
        (known && session.until > Instant::now()).then(|| session.device.clone())
    }

    fn sees_chats(&self, id: &str) -> Result<(), Refusal> {
        let inside = self.inside();
        let sees = inside.kept.devices.iter().any(|one| one.id == id && one.chats);
        sees.then_some(())
            .ok_or(Refusal(StatusCode::FORBIDDEN, "chats-not-allowed"))
    }

    /// What a device hears whose unsaved question isn't answered any more.
    fn why_not(&self, id: &str) -> Refusal {
        match self.inside().kept.devices.iter().find(|one| one.id == id) {
            // A device forgets its keys when it hears this.
            None => NOT_PAIRED,
            Some(one) if !one.may_ask(false) => MUST_SAVE,
            Some(_) => chat::CHAT_BUSY,
        }
    }

    fn may_be_incognito(&self, id: &str) -> bool {
        self.inside()
            .kept
            .devices
            .iter()
            .any(|one| one.id == id && one.incognito)
    }

    /// Ends the answer that this device is still getting, so that it can never take the place of somebody else. A phone
    /// that lost its connection doesn't have to wait for its old answer either.
    fn new_question(&self, id: &str) -> u64 {
        let mut inside = self.inside();
        let number = inside.questions.entry(id.into()).or_default();
        *number += 1;
        let number = *number;
        drop(inside);
        self.changed.send_replace(());
        number
    }

    fn remove(&self, id: &str) -> Result<(), Refusal> {
        let mut inside = self.inside();
        self.change(&mut inside, |kept| kept.devices.retain(|one| one.id != id))?;
        inside.sessions.retain(|_, session| session.device != id);
        inside.questions.remove(id);
        drop(inside);
        self.changed.send_replace(());
        Ok(())
    }

    fn goes_on(&self, id: &str, number: u64, saved: bool) -> bool {
        let inside = self.inside();
        inside.questions.get(id) == Some(&number)
            && inside.kept.devices.iter().any(|one| one.id == id && one.may_ask(saved))
    }
}

fn write(file: &std::path::Path, kept: &Kept) -> io::Result<()> {
    let new = file.with_extension("new");
    let mut open = OpenOptions::new();
    let mut to = open.write(true).create(true).truncate(true).mode(0o600).open(&new)?;
    to.write_all(&serde_json::to_vec(kept)?)?;
    to.sync_all()?;
    fs::rename(new, file)
}

fn random() -> [u8; 32] {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).expect("Linux always has random numbers");
    bytes
}

/// Without I, L, O and U, which look like others.
const SIGNS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// 28 signs of 5 random bits each.
fn code_to_type() -> String {
    random()[..28]
        .iter()
        .map(|byte| char::from(SIGNS[usize::from(byte % 32)]))
        .collect()
}

/// The secret of the code that can be typed.
fn secret_of(code: &str) -> [u8; 32] {
    fingerprint(&format!("aidirectio code\n{code}"))
}

fn fingerprint(text: &str) -> [u8; 32] {
    Sha256::digest(text).into()
}

fn mac(key: &[u8], text: &str) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("any length is fine");
    mac.update(text.as_bytes());
    mac
}

/// Compares without telling by the time it takes how much was right.
fn proves(key: &[u8], text: &str, proof: &str) -> bool {
    Base64UrlUnpadded::decode_vec(proof).is_ok_and(|proof| mac(key, text).verify_slice(&proof).is_ok())
}

fn public_key(text: &str) -> Option<VerifyingKey> {
    VerifyingKey::from_sec1_bytes(&Base64UrlUnpadded::decode_vec(text).ok()?).ok()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

impl Asking {
    fn is_sound(&self, secret: &[u8]) -> bool {
        // Signs that nobody sees could make a name look like another one.
        let odd = |sign: char| {
            let hidden = matches!(sign, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
            sign.is_control() || hidden
        };
        let named = !self.name.trim().is_empty() && self.name.len() <= 60 && !self.name.contains(odd);
        named
            && public_key(&self.key).is_some()
            && proves(
                secret,
                &format!("aidirectio pair\n{}\n{}", self.key, self.name),
                &self.proof,
            )
    }

    /// Six digits that both screens show. Another key or name leads to another number.
    fn number(&self, secret: &[u8]) -> String {
        let text = format!("aidirectio number\n{}\n{}", self.key, self.name);
        let bytes = mac(secret, &text).finalize().into_bytes();
        let number = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) % 1_000_000;
        format!("{number:06}")
    }

    fn device(&self, secret: &[u8]) -> Device {
        let second = mac(secret, &format!("aidirectio device\n{}", self.key));
        Device {
            id: fingerprint(&self.key)[..8]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
            name: self.name.trim().into(),
            key: self.key.clone(),
            second: Base64UrlUnpadded::encode_string(&second.finalize().into_bytes()),
            added: now(),
            seen: now(),
            chats: false,
            incognito: true,
        }
    }
}

// ---- The owner's side, on the owner's socket.

/// A device as the owner sees it. Times are in seconds since 1970.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub id: String,
    pub name: String,
    pub added: u64,
    pub seen: u64,
    #[serde(default)]
    pub chats: bool,
    #[serde(default = "yes")]
    pub incognito: bool,
}

/// How far pairing is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "stage")]
pub enum Stage {
    None,
    Shown { seconds: u64 },
    Asked { name: String, number: String },
    Allowed,
}

pub(crate) fn for_owner() -> Router<Arc<Gateway>> {
    Router::new()
        .route("/devices", get(devices))
        .route("/devices/{id}", delete(remove))
        .route("/devices/way", put(set_way))
        .route("/devices/{id}/chats", put(share_chats))
        .route("/devices/{id}/incognito", put(allow_incognito))
        .route("/pairing", get(stage).post(begin).delete(cancel))
        .route("/pairing/{number}", put(allow))
        .layer(DefaultBodyLimit::max(64 * 1024))
}

async fn devices(State(gateway): Shared) -> Json<Vec<Known>> {
    let inside = gateway.phones.inside();
    let known = inside.kept.devices.iter().map(|one| Known {
        id: one.id.clone(),
        name: one.name.clone(),
        added: one.added,
        seen: one.seen,
        chats: one.chats,
        incognito: one.incognito,
    });
    Json(known.collect())
}

async fn remove(State(gateway): Shared, Path(id): Path<String>) -> Result<StatusCode, Refusal> {
    gateway.phones.remove(&id)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn share_chats(
    State(gateway): Shared,
    Path(id): Path<String>,
    Json(yes): Json<bool>,
) -> Result<StatusCode, Refusal> {
    set_right(&gateway.phones, &id, |one| one.chats = yes)
}

async fn allow_incognito(
    State(gateway): Shared,
    Path(id): Path<String>,
    Json(yes): Json<bool>,
) -> Result<StatusCode, Refusal> {
    set_right(&gateway.phones, &id, |one| one.incognito = yes)
}

/// Changes what a device may do. Answers that it may no longer get end at once.
fn set_right(phones: &Phones, id: &str, set: impl Fn(&mut Device)) -> Result<StatusCode, Refusal> {
    let mut inside = phones.inside();
    if !inside.kept.devices.iter().any(|one| one.id == id) {
        return Err(Refusal(StatusCode::NOT_FOUND, "not-paired"));
    }
    phones.change(&mut inside, |kept| {
        kept.devices.iter_mut().filter(|one| one.id == id).for_each(&set);
    })?;
    drop(inside);
    phones.changed.send_replace(());
    Ok(StatusCode::NO_CONTENT)
}

async fn set_way(State(gateway): Shared, Json(way): Json<Way>) -> Result<StatusCode, Refusal> {
    options::check(way.engine, &way.options).map_err(|word| Refusal(StatusCode::BAD_REQUEST, word))?;
    let phones = &gateway.phones;
    phones.change(&mut phones.inside(), |kept| kept.way = way)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Gives the owner's app a new secret for the QR code. An earlier one stops working.
async fn begin(State(gateway): Shared) -> Result<Json<Value>, Refusal> {
    let mut inside = gateway.phones.inside();
    if inside.kept.devices.len() >= MOST_DEVICES {
        return Err(Refusal(StatusCode::CONFLICT, "too-many-devices"));
    }
    let code = code_to_type();
    let secret = random();
    inside.pairing = Some((Pairing::Shown(secret_of(&code)), secret, Instant::now() + CODE));
    Ok(Json(
        json!({ "secret": Base64UrlUnpadded::encode_string(&secret), "code": code }),
    ))
}

async fn stage(State(gateway): Shared) -> Json<Stage> {
    let mut inside = gateway.phones.inside();
    Json(match inside.current() {
        Some((Pairing::Shown(_), _, until)) => Stage::Shown {
            seconds: until.saturating_duration_since(Instant::now()).as_secs(),
        },
        Some((Pairing::Asked(asking), secret, _)) => Stage::Asked {
            name: asking.name.trim().into(),
            number: asking.number(secret),
        },
        Some((Pairing::Allowed(..), ..)) => Stage::Allowed,
        Some((Pairing::Refused(_), ..)) | None => Stage::None,
    })
}

async fn cancel(State(gateway): Shared) -> StatusCode {
    let mut inside = gateway.phones.inside();
    // The device is told no. A device that has just been allowed stays.
    inside.pairing = match inside.pairing.take() {
        Some((Pairing::Asked(asking), secret, until)) => Some((Pairing::Refused(asking), secret, until)),
        allowed @ Some((Pairing::Allowed(..), ..)) => allowed,
        _ => None,
    };
    StatusCode::NO_CONTENT
}

/// The owner compared this number, so only the device it belongs to is allowed.
async fn allow(State(gateway): Shared, Path(number): Path<String>) -> Result<StatusCode, Refusal> {
    let phones = &gateway.phones;
    let mut inside = phones.inside();
    let Some((Pairing::Asked(asking), secret, _)) = inside.current() else {
        return Err(CODE_OVER);
    };
    if asking.number(secret) != number {
        return Err(CODE_OVER);
    }
    let (asking, secret) = (asking.clone(), *secret);
    let device = asking.device(&secret);
    let id = device.id.clone();
    phones.change(&mut inside, |kept| {
        kept.devices.retain(|one| one.id != device.id);
        kept.devices.push(device);
    })?;
    inside.pairing = Some((Pairing::Allowed(asking, id), secret, Instant::now() + CODE));
    Ok(StatusCode::NO_CONTENT)
}

impl Inside {
    /// The pairing, unless its time is over.
    fn current(&mut self) -> Option<&(Pairing, [u8; 32], Instant)> {
        if self
            .pairing
            .as_ref()
            .is_some_and(|(.., until)| *until <= Instant::now())
        {
            self.pairing = None;
        }
        self.pairing.as_ref()
    }
}

// ---- The devices' side.

const TEXT: &str = "text/plain; charset=utf-8";
const SCRIPT: &str = "text/javascript; charset=utf-8";
macro_rules! file {
    ($path:literal, $kind:expr) => {
        ($path, $kind, include_bytes!(concat!("../site", $path)).as_slice())
    };
}
/// The page for devices. All of it is in here, so nothing comes from anywhere else.
const SITE: [(&str, &str, &[u8]); 27] = [
    file!("/index.html", "text/html; charset=utf-8"),
    file!("/app.js", SCRIPT),
    file!("/home.js", SCRIPT),
    file!("/pair.js", SCRIPT),
    file!("/language.js", SCRIPT),
    file!("/languages.js", SCRIPT),
    file!("/languages/de.js", SCRIPT),
    file!("/languages/es-ES.js", SCRIPT),
    file!("/languages/es-419.js", SCRIPT),
    file!("/languages/fr.js", SCRIPT),
    file!("/languages/pt-BR.js", SCRIPT),
    file!("/languages/pt-PT.js", SCRIPT),
    file!("/languages/zh-Hans.js", SCRIPT),
    file!("/languages/zh-Hant.js", SCRIPT),
    file!("/parts.js", SCRIPT),
    file!("/cathedral.js", SCRIPT),
    file!("/qr/decode.js", SCRIPT),
    file!("/qr/index.js", SCRIPT),
    file!("/style.css", "text/css; charset=utf-8"),
    file!("/manifest.webmanifest", "application/manifest+json"),
    file!("/icon.svg", "image/svg+xml"),
    file!("/icon-180.png", "image/png"),
    file!("/icon-192.png", "image/png"),
    file!("/icon-512.png", "image/png"),
    file!("/marcellus.woff2", "font/woff2"),
    file!("/hanken.woff2", "font/woff2"),
    file!("/licenses.txt", TEXT),
];
/// Keeps the page's own files in the browser, so that it opens at once and also without a connection. It is the only
/// file that isn't handed out as it is: it gets the list of the others, and a name made from what is in all of them.
const WORKER: &str = include_str!("../site/worker.js");

fn worker() -> String {
    let mut all = Sha256::new();
    for (path, _, content) in SITE {
        all.update(path);
        all.update((content.len() as u64).to_be_bytes());
        all.update(content);
    }
    let name = Base64UrlUnpadded::encode_string(&all.finalize()[..12]);
    let files: Vec<&str> = SITE
        .iter()
        .map(|(path, ..)| if *path == "/index.html" { "/" } else { path })
        .collect();
    WORKER
        .replace("NAME", &name)
        .replace("[\"FILES\"]", &json!(files).to_string())
}

/// The page can load and reach only this gateway, and no other page can hold it in a frame.
const RULES: [(header::HeaderName, &str); 8] = [
    (
        header::CONTENT_SECURITY_POLICY,
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; \
         font-src 'self'; manifest-src 'self'; worker-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; require-trusted-types-for 'script'; \
         trusted-types aidirectio",
    ),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (header::REFERRER_POLICY, "no-referrer"),
    (header::CACHE_CONTROL, "no-store"),
    (header::STRICT_TRANSPORT_SECURITY, "max-age=31536000"),
    (
        header::HeaderName::from_static("cross-origin-opener-policy"),
        "same-origin",
    ),
    (
        header::HeaderName::from_static("cross-origin-resource-policy"),
        "same-origin",
    ),
    (
        // Only the camera, and only for reading the code.
        header::HeaderName::from_static("permissions-policy"),
        "camera=(self), microphone=(), geolocation=(), display-capture=(), usb=(), serial=(), payment=()",
    ),
];

pub(crate) fn for_devices(gateway: Arc<Gateway>) -> Router {
    let paired = Router::new()
        .route("/api/models", get(models))
        .route("/api/leave", post(leave))
        .route("/api/keys", post(new_keys).layer(DefaultBodyLimit::max(4096)))
        .route("/api/chat", post(ask).layer(DefaultBodyLimit::max(chat::LONGEST)))
        .route("/api/chats", post(chats).layer(DefaultBodyLimit::max(16 * 1024)))
        .route(
            "/api/chats/ask",
            post(ask_saved).layer(DefaultBodyLimit::max(chat::LONGEST)),
        )
        .layer(middleware::from_fn_with_state(Arc::clone(&gateway), only_paired));
    let open = Router::new()
        .route("/api/pair", post(pair))
        .route("/api/challenge", post(challenge))
        .route("/api/session", post(sign_in))
        .layer(DefaultBodyLimit::max(4096));
    let mut pages = Router::new()
        .merge(paired)
        .merge(open)
        .layer(middleware::from_fn(only_our_page));
    let file =
        |kind: &'static str, content: Bytes| get(move || async move { ([(header::CONTENT_TYPE, kind)], content) });
    for (path, kind, content) in SITE {
        let path = if path == "/index.html" { "/" } else { path };
        pages = pages.route(path, file(kind, Bytes::from_static(content)));
    }
    pages
        .route("/worker.js", file(SCRIPT, worker().into()))
        .fallback(|| async { StatusCode::NOT_FOUND })
        .layer(middleware::map_response(with_rules))
        .with_state(gateway)
}

async fn with_rules(mut response: Response) -> Response {
    for (name, value) in RULES {
        response.headers_mut().insert(name, HeaderValue::from_static(value));
    }
    response
}

/// Another website can't send this header without asking first, and nobody answers that here.
async fn only_our_page(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let elsewhere = headers.get("sec-fetch-site").is_some_and(|site| site != "same-origin");
    if elsewhere || headers.get("x-aidirectio").is_none_or(|value| value != "1") {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}

#[derive(Clone)]
struct Who(String);

async fn only_paired(State(gateway): Shared, mut request: Request, next: Next) -> Response {
    let Some(device) = gateway.phones.who(request.headers()) else {
        return SIGN_IN.into_response();
    };
    let Ok(_place) = gateway.phones.requests.try_acquire() else {
        return chat::CHAT_BUSY.into_response();
    };
    request.extensions_mut().insert(Who(device));
    next.run(request).await
}

/// The device asks this again and again until the owner has decided.
async fn pair(State(gateway): Shared, Json(asking): Json<Asking>) -> Result<Json<Value>, Refusal> {
    let mut inside = gateway.phones.inside();
    let Some((pairing, secret, _)) = inside.current() else {
        return Err(CODE_OVER);
    };
    let secret = match pairing {
        Pairing::Shown(typed) if asking.is_sound(typed) => *typed,
        _ if asking.is_sound(secret) => *secret,
        _ => return Err(CODE_OVER),
    };
    let waiting = json!({ "waiting": true });
    match pairing {
        Pairing::Shown(_) => {
            inside.pairing = Some((Pairing::Asked(asking), secret, Instant::now() + DECIDE));
            Ok(Json(waiting))
        }
        Pairing::Asked(first) if *first == asking => Ok(Json(waiting)),
        Pairing::Allowed(first, id) if *first == asking => Ok(Json(json!({ "device": id }))),
        Pairing::Refused(first) if *first == asking => Err(Refusal(StatusCode::FORBIDDEN, "refused")),
        // Somebody else was faster with this code.
        _ => Err(Refusal(StatusCode::FORBIDDEN, "code-used")),
    }
}

async fn challenge(State(gateway): Shared) -> Json<Value> {
    let challenge = Base64UrlUnpadded::encode_string(&random());
    let mut inside = gateway.phones.inside();
    if inside.challenges.len() >= MOST_CHALLENGES {
        inside.challenges.pop_front();
    }
    inside
        .challenges
        .push_back((challenge.clone(), Instant::now() + CHALLENGE));
    Json(json!({ "challenge": challenge }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignIn {
    device: String,
    challenge: String,
    signature: String,
    proof: String,
}

impl Inside {
    /// Which device signed this text with both of its keys. The text has to hold the challenge.
    fn proven(&mut self, answer: &SignIn, text: &str) -> Result<String, Refusal> {
        // Each challenge is good for one try.
        let place = self.challenges.iter().position(|(one, _)| *one == answer.challenge);
        let fresh = place.and_then(|place| self.challenges.remove(place));
        if fresh.is_none_or(|(_, until)| until <= Instant::now()) {
            return Err(SIGN_IN);
        }
        let device = self.kept.devices.iter().find(|one| one.id == answer.device);
        let device = device.ok_or(NOT_PAIRED)?;
        let signature = Base64UrlUnpadded::decode_vec(&answer.signature).unwrap_or_default();
        let signed = public_key(&device.key)
            .zip(Signature::from_slice(&signature).ok())
            .is_some_and(|(key, signature)| key.verify(text.as_bytes(), &signature).is_ok());
        let second = Base64UrlUnpadded::decode_vec(&device.second).unwrap_or_default();
        if !signed || second.is_empty() || !proves(&second, text, &answer.proof) {
            return Err(NOT_PAIRED);
        }
        Ok(device.id.clone())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewKeys {
    key: String,
    old: SignIn,
}

/// Gives a device a new pair of keys. It stays the same device, with the same rights, and its old keys are worth nothing
/// from now on.
async fn new_keys(
    State(gateway): Shared,
    Extension(Who(device)): Extension<Who>,
    Json(new): Json<NewKeys>,
) -> Result<StatusCode, Refusal> {
    let phones = &gateway.phones;
    let mut inside = phones.inside();
    let text = format!("aidirectio keys\n{}\n{}", new.old.challenge, new.key);
    if inside.proven(&new.old, &text)? != device || public_key(&new.key).is_none() {
        return Err(NOT_PAIRED);
    }
    phones.change(&mut inside, |kept| {
        for one in kept.devices.iter_mut().filter(|one| one.id == device) {
            let old = Base64UrlUnpadded::decode_vec(&one.second).unwrap_or_default();
            let second = mac(&old, &format!("aidirectio device\n{}", new.key));
            one.second = Base64UrlUnpadded::encode_string(&second.finalize().into_bytes());
            one.key.clone_from(&new.key);
        }
    })?;
    Ok(StatusCode::NO_CONTENT)
}

async fn sign_in(State(gateway): Shared, Json(answer): Json<SignIn>) -> Result<Response, Refusal> {
    let phones = &gateway.phones;
    let mut inside = phones.inside();
    let text = format!("aidirectio session\n{}", answer.challenge);
    let id = inside.proven(&answer, &text)?;
    // When a device was here last is nice to know, but no reason to turn it away.
    let _ = phones.change(&mut inside, |kept| {
        for one in kept.devices.iter_mut().filter(|one| one.id == id) {
            one.seen = now();
        }
    });
    let start = Instant::now();
    inside.sessions.retain(|_, session| session.until > start);
    let own = |inside: &Inside| -> Vec<_> {
        let all = inside.sessions.iter().filter(|(_, session)| session.device == id);
        all.map(|(token, session)| (session.until, *token)).collect()
    };
    let own = own(&inside);
    if own.len() >= MOST_SESSIONS
        && let Some((_, oldest)) = own.into_iter().min()
    {
        inside.sessions.remove(&oldest);
    }
    let token = Base64UrlUnpadded::encode_string(&random());
    let session = Session {
        device: id,
        until: start + SESSION,
    };
    inside.sessions.insert(fingerprint(&token), session);
    let cookie = format!(
        "{COOKIE}={token}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={}",
        SESSION.as_secs()
    );
    Ok(([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response())
}

/// A device gives up its own access.
async fn leave(State(gateway): Shared, Extension(Who(device)): Extension<Who>) -> Result<Response, Refusal> {
    gateway.phones.remove(&device)?;
    let gone = format!("{COOKIE}=; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=0");
    Ok(([(header::SET_COOKIE, gone)], StatusCode::NO_CONTENT).into_response())
}

async fn models(State(gateway): Shared) -> Result<Json<Value>, Refusal> {
    let installed = gateway.installed().await?.into_iter().map(|one| {
        let listed = gateway
            .offered
            .iter()
            .find(|model| one.source == "list" && model.id == one.name);
        let title = listed.map_or(one.name.clone(), |model| model.name.into());
        json!({ "source": one.source, "name": one.name, "title": title })
    });
    Ok(Json(installed.collect()))
}

/// What a device may say about a question. The engine and its options are the owner's choice.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asked {
    source: String,
    name: String,
    think: bool,
    messages: Vec<Message>,
}

fn question(gateway: &Gateway, asked: Asked) -> Question {
    let way = gateway.phones.inside().kept.way.clone();
    Question {
        engine: way.engine,
        options: way.options,
        source: asked.source,
        name: asked.name,
        think: asked.think,
        messages: asked.messages,
    }
}

/// Ends when the owner removes the device, when it asks something new, and when the owner no longer allows chats of this
/// kind, saved or not.
async fn over(gateway: Arc<Gateway>, device: String, number: u64, saved: bool) {
    let mut changed = gateway.phones.changed.subscribe();
    while gateway.phones.goes_on(&device, number, saved) {
        if changed.changed().await.is_err() {
            break;
        }
    }
}

/// What a device may do with the saved chats, besides asking a question in one.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
enum Wish {
    List {},
    Open { id: String },
    Search { words: String },
    Rename { id: String, name: String },
    Delete { id: String },
}

async fn chats(
    State(gateway): Shared,
    Extension(Who(device)): Extension<Who>,
    Json(wish): Json<Wish>,
) -> Result<Json<Value>, Refusal> {
    gateway.phones.sees_chats(&device)?;
    let listing = matches!(wish, Wish::List {});
    let mut answer = gateway.desk.ask(json!(wish)).await?;
    if listing && let Some(answer) = answer.as_object_mut() {
        // So that the device doesn't offer what it can't have.
        answer.insert("incognito".into(), gateway.phones.may_be_incognito(&device).into());
    }
    Ok(Json(answer))
}

/// A question in a saved chat, or in a new one if there is no `id`. Without `text` the last one is asked again.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    id: Option<String>,
    text: Option<String>,
    source: String,
    name: String,
    think: bool,
}

/// First the question is saved, then a model answers, and then the answer is saved. The first line names the chat, and
/// the last one says whether the answer was saved.
async fn ask_saved(
    State(gateway): Shared,
    Extension(Who(device)): Extension<Who>,
    Json(asked): Json<Saved>,
) -> Result<Response, Refusal> {
    gateway.phones.sees_chats(&device)?;
    let number = gateway.phones.new_question(&device);
    let wish = json!({ "add": { "id": asked.id, "text": asked.text } });
    let mut chat = gateway.desk.ask(wish).await?;
    let messages = serde_json::from_value(chat["messages"].take()).map_err(|_| DISK)?;
    let left_out = chat["shortened"] == true;
    let id = chat["id"].clone();
    let (source, name) = (asked.source.clone(), asked.name.clone());
    let question = question(
        &gateway,
        Asked {
            source: asked.source,
            name: asked.name,
            think: asked.think,
            messages,
        },
    );
    let (tell, mut hear) = mpsc::channel::<Bytes>(16);
    // On its own, because the end of an answer is saved even if the device has gone.
    tokio::spawn(async move {
        let line = |value: Value| Bytes::from(value.to_string() + "\n");
        let _ = tell
            .send(line(json!({ "chat": { "id": id, "name": chat["name"] } })))
            .await;
        let mut over = Box::pin(over(Arc::clone(&gateway), device, number, true));
        let answer = tokio::select! {
            _ = &mut over => return,
            _ = tell.closed() => return,
            answer = chat::answer(Arc::clone(&gateway), question) => answer,
        };
        let mut lines = match answer {
            Ok(answer) => answer.into_body().into_data_stream(),
            Err(Refusal(_, word)) => return drop(tell.send(line(json!({ "problem": word }))).await),
        };
        let mut text = String::new();
        loop {
            // Dropping the answer stops the model.
            let next = tokio::select! {
                _ = &mut over => break,
                _ = tell.closed() => break,
                next = lines.next() => next,
            };
            let Some(Ok(some)) = next else { break };
            // Every piece of an answer is made of whole lines.
            for one in some.split(|byte| *byte == b'\n').filter(|one| !one.is_empty()) {
                let mut piece = serde_json::from_slice(one).unwrap_or(Piece::Problem("answer-broke".into()));
                match &mut piece {
                    Piece::Text(more) => text += more,
                    Piece::Done { shortened, .. } => *shortened |= left_out,
                    _ => {}
                }
                let _ = tell.send(line(json!(piece))).await;
            }
        }
        drop(lines);
        let mut saved = true;
        if !text.trim().is_empty() {
            let wish = json!({ "keep": { "id": id, "text": text, "source": source, "name": name } });
            saved = gateway.desk.ask(wish).await.is_ok();
        }
        let _ = tell.send(line(json!({ "saved": saved }))).await;
    });
    let lines = stream::poll_fn(move |context| hear.poll_recv(context).map(|line| line.map(Ok::<_, Infallible>)));
    let response = Response::builder().header(header::CONTENT_TYPE, "application/x-ndjson");
    Ok(response.body(Body::from_stream(lines)).expect("a valid response"))
}

async fn ask(
    State(gateway): Shared,
    Extension(Who(device)): Extension<Who>,
    Json(asked): Json<Asked>,
) -> Result<Response, Refusal> {
    let number = gateway.phones.new_question(&device);
    let mut over = Box::pin(over(Arc::clone(&gateway), device.clone(), number, false));
    let question = question(&gateway, asked);
    // Loading a model takes a while, and the owner may remove the device meanwhile.
    let answer = tokio::select! {
        _ = &mut over => return Err(gateway.phones.why_not(&device)),
        answer = chat::answer(Arc::clone(&gateway), question) => answer?,
    };
    let (parts, body) = answer.into_parts();
    let body = Body::from_stream(body.into_data_stream().take_until(over));
    Ok(Response::from_parts(parts, body))
}

#[cfg(test)]
#[path = "phones_tests.rs"]
mod tests;
