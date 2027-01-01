//! The app's side of the gateway: plain requests over the socket file. Problems are the gateway's short names.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::Path,
    time::Duration,
};

use aidirectio_models::own::{Own, Source};

use crate::{
    Installed, Loaded,
    chat::{Piece, Question},
    desk::{BEAT, Reply},
    engines::Engine,
    phones::{Known, Stage, Way},
};

pub type Answer<T> = Result<T, String>;

pub fn installed(socket: &Path) -> Answer<Vec<Installed>> {
    let answer = ask(socket, "GET", "/models", 0, io::empty(), |_| {})?;
    serde_json::from_slice(&answer).map_err(|_| "failed".into())
}

/// The models an engine has in memory. This wakes it if it rests.
pub fn loaded(socket: &Path, engine: Engine) -> Answer<Vec<Loaded>> {
    let soon = Duration::from_secs(5);
    let path = format!("/loaded/{}", engine.id());
    let answer = ask_within(soon, socket, "GET", &path, 0, io::empty(), |_| {})?;
    serde_json::from_slice(&answer).map_err(|_| "failed".into())
}

pub fn unload(socket: &Path) -> Answer<()> {
    ask(socket, "DELETE", "/loaded", 0, io::empty(), |_| {}).map(drop)
}

/// Hands over the file of a model from our list. `progress` gets the number of bytes sent.
pub fn add(socket: &Path, id: &str, size: u64, file: impl Read, progress: impl FnMut(u64)) -> Answer<()> {
    ask(socket, "PUT", &format!("/models/{id}"), size, file, progress).map(drop)
}

/// Hands over the file of any other model, then gives it its name and settings.
pub fn add_own(socket: &Path, own: &Own, size: u64, file: impl Read, progress: impl FnMut(u64)) -> Answer<()> {
    ask(socket, "PUT", &format!("/files/{}", own.sha256), size, file, progress)?;
    let own = serde_json::to_vec(own).map_err(|_| "failed")?;
    ask(socket, "POST", "/own", own.len() as u64, &own[..], |_| {}).map(drop)
}

pub fn remove_own(socket: &Path, source: Source, name: &str) -> Answer<()> {
    let path = format!("/own/{}/{name}", source.word());
    ask(socket, "DELETE", &path, 0, io::empty(), |_| {}).map(drop)
}

pub fn remove(socket: &Path, id: &str) -> Answer<()> {
    ask(socket, "DELETE", &format!("/models/{id}"), 0, io::empty(), |_| {}).map(drop)
}

/// The devices the owner allowed.
pub fn devices(socket: &Path) -> Answer<Vec<Known>> {
    let answer = ask_within(SOON, socket, "GET", "/devices", 0, io::empty(), |_| {})?;
    serde_json::from_slice(&answer).map_err(|_| "failed".into())
}

pub fn remove_device(socket: &Path, id: &str) -> Answer<()> {
    if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("failed".into());
    }
    ask_within(
        SOON,
        socket,
        "DELETE",
        &format!("/devices/{id}"),
        0,
        io::empty(),
        |_| {},
    )
    .map(drop)
}

/// Whether a device may see, change and delete the saved chats.
pub fn share_chats(socket: &Path, id: &str, yes: bool) -> Answer<()> {
    set_right(socket, id, "chats", yes)
}

/// Whether a device that may see the saved chats may also chat without saving.
pub fn allow_incognito(socket: &Path, id: &str, yes: bool) -> Answer<()> {
    set_right(socket, id, "incognito", yes)
}

fn set_right(socket: &Path, id: &str, right: &str, yes: bool) -> Answer<()> {
    if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("failed".into());
    }
    let body = if yes { "true" } else { "false" };
    let path = format!("/devices/{id}/{right}");
    ask_within(SOON, socket, "PUT", &path, body.len() as u64, body.as_bytes(), |_| {}).map(drop)
}

/// Answers what devices ask about the chats, until the gateway goes away.
pub fn sit_at_desk(socket: &Path, mut answer: impl FnMut(serde_json::Value) -> Reply) -> Answer<()> {
    let away = |_: io::Error| "engine-away".to_string();
    let mut stream = UnixStream::connect(socket).map_err(away)?;
    stream.set_read_timeout(Some(BEAT * 3)).map_err(away)?;
    write!(stream, "GET /desk HTTP/1.0\r\nHost: localhost\r\n\r\n").map_err(away)?;
    let mut lines = BufReader::new(stream);
    let mut line = String::new();
    if !head(&mut lines)? {
        return Err("engine-away".into());
    }
    loop {
        line.clear();
        if (&mut lines).take(4 * 1024 * 1024).read_line(&mut line).map_err(away)? == 0 {
            return Err("engine-away".into());
        }
        let Ok(mut asked) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        let reply = serde_json::to_vec(&answer(asked["ask"].take())).map_err(|_| "failed")?;
        let path = format!("/desk/{}", asked["number"].as_u64().unwrap_or(0));
        // Whoever asked may have gone meanwhile.
        let _ = ask_within(SOON, socket, "PUT", &path, reply.len() as u64, &reply[..], |_| {});
    }
}

/// Reads the head of an answer, and says whether it is a good one.
fn head(answer: &mut impl BufRead) -> Answer<bool> {
    let away = |_: io::Error| "engine-away".to_string();
    let mut line = String::new();
    let mut fine = None;
    // The head ends with an empty line.
    while line.trim_end() != "" || fine.is_none() {
        line.clear();
        if answer.take(64 * 1024).read_line(&mut line).map_err(away)? == 0 {
            return Err("engine-away".into());
        }
        fine = fine.or_else(|| Some(line.split(' ').nth(1)?.starts_with('2')));
    }
    Ok(fine == Some(true))
}

/// Tells the gateway which engine answers the devices, and how.
pub fn set_way(socket: &Path, way: &Way) -> Answer<()> {
    let way = serde_json::to_vec(way).map_err(|_| "failed")?;
    ask_within(SOON, socket, "PUT", "/devices/way", way.len() as u64, &way[..], |_| {}).map(drop)
}

/// Begins to pair a device. Gives the secret for its QR code, and the code to type instead.
pub fn begin_pairing(socket: &Path) -> Answer<(String, String)> {
    let answer = ask_within(SOON, socket, "POST", "/pairing", 0, io::empty(), |_| {})?;
    let answer: serde_json::Value = serde_json::from_slice(&answer).map_err(|_| "failed")?;
    let text = |name: &str| answer[name].as_str().map(String::from).ok_or("failed");
    Ok((text("secret")?, text("code")?))
}

pub fn pairing(socket: &Path) -> Answer<Stage> {
    let answer = ask_within(SOON, socket, "GET", "/pairing", 0, io::empty(), |_| {})?;
    serde_json::from_slice(&answer).map_err(|_| "failed".into())
}

pub fn cancel_pairing(socket: &Path) -> Answer<()> {
    ask_within(SOON, socket, "DELETE", "/pairing", 0, io::empty(), |_| {}).map(drop)
}

/// Allows the device whose number the owner compared.
pub fn allow(socket: &Path, number: &str) -> Answer<()> {
    if number.len() != 6 || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("failed".into());
    }
    ask_within(
        SOON,
        socket,
        "PUT",
        &format!("/pairing/{number}"),
        0,
        io::empty(),
        |_| {},
    )
    .map(drop)
}

/// Asks a model. `opened` gets the connection, so that the caller can shut it down, which stops the model. `tell` gets
/// the answer bit by bit. The result is the `Piece::Done` at its end.
pub fn chat(
    socket: &Path,
    question: &Question,
    opened: impl FnOnce(UnixStream),
    mut tell: impl FnMut(Piece),
) -> Answer<Piece> {
    let away = |_: io::Error| "engine-away".to_string();
    let question = serde_json::to_vec(question).map_err(|_| "failed")?;
    let mut stream = UnixStream::connect(socket).map_err(away)?;
    stream.set_read_timeout(Some(PATIENCE)).map_err(away)?;
    opened(stream.try_clone().map_err(away)?);
    // In this older version of HTTP the answer comes as it is, not in counted chunks.
    write!(
        stream,
        "POST /chat HTTP/1.0\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        question.len()
    )
    .map_err(away)?;
    // If the gateway has already refused, its answer says why.
    let _ = stream.write_all(&question);
    let mut answer = BufReader::new(stream);
    let mut line = String::new();
    if !head(&mut answer)? {
        let mut body = vec![];
        let _ = answer.take(64 * 1024).read_to_end(&mut body);
        return Err(problem(&body));
    }
    loop {
        line.clear();
        let count = (&mut answer).take(4 * 1024 * 1024).read_line(&mut line);
        match serde_json::from_str(&line) {
            _ if !matches!(count, Ok(1..)) => return Err("answer-broke".into()),
            Ok(done @ Piece::Done { .. }) => return Ok(done),
            Ok(Piece::Problem(problem)) => return Err(problem),
            Ok(piece) => tell(piece),
            Err(_) => return Err("answer-broke".into()),
        }
    }
}

/// The short name of what went wrong.
fn problem(body: &[u8]) -> String {
    let answer = serde_json::from_slice::<serde_json::Value>(body).ok();
    answer
        .and_then(|one| Some(one["problem"].as_str()?.to_string()))
        .unwrap_or("failed".into())
}

/// For what the gateway answers by itself.
const SOON: Duration = Duration::from_secs(10);
/// Ollama may have to start first. It reads a new model once more after the last byte, and a big one before it answers.
const PATIENCE: Duration = Duration::from_secs(1300);

fn ask(
    socket: &Path,
    method: &str,
    path: &str,
    size: u64,
    body: impl Read,
    progress: impl FnMut(u64),
) -> Answer<Vec<u8>> {
    ask_within(PATIENCE, socket, method, path, size, body, progress)
}

fn ask_within(
    patience: Duration,
    socket: &Path,
    method: &str,
    path: &str,
    size: u64,
    mut body: impl Read,
    mut progress: impl FnMut(u64),
) -> Answer<Vec<u8>> {
    // Every path is built from a known model's id, but a line break must never get into a request.
    if !path.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err("unknown-model".into());
    }
    let away = |_: io::Error| "engine-away".to_string();
    let mut stream = UnixStream::connect(socket).map_err(away)?;
    stream.set_read_timeout(Some(patience)).map_err(away)?;
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {size}\r\n\r\n"
    )
    .map_err(away)?;
    let mut buffer = vec![0; 256 * 1024];
    let mut sent = 0;
    loop {
        let count = body.read(&mut buffer).map_err(|_| "disk")?;
        // If the gateway has already refused, it stops listening; its answer says why.
        if count == 0 || stream.write_all(&buffer[..count]).is_err() {
            break;
        }
        sent += count as u64;
        progress(sent);
    }
    let mut answer = vec![];
    let read = stream.take(1024 * 1024).read_to_end(&mut answer);
    if answer.is_empty() {
        read.map_err(away)?;
    }
    let end = answer
        .windows(4)
        .position(|four| four == b"\r\n\r\n")
        .ok_or("engine-away")?;
    let status = answer
        .get(9..12)
        .and_then(|code| std::str::from_utf8(code).ok()?.parse::<u16>().ok());
    let body = answer.split_off(end + 4);
    if status.is_some_and(|code| (200..300).contains(&code)) {
        return Ok(body);
    }
    Err(problem(&body))
}
