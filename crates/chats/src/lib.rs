//! Chats on the disk. Each is one file, encrypted with XChaCha20-Poly1305 and a random 256-bit key. The key is in the
//! system's password store and never in a file of ours. Names, times and models are inside the encryption too; from
//! outside one can see only how many chats there are, roughly how long they are, and when they were last saved.

pub mod desk;
mod key;

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub type Key = Zeroizing<[u8; 32]>;

/// Every file starts with this. A new format gets a new one.
const FORMAT: &[u8] = b"AIDirectio chat 1\n";
const NONCE: usize = 24;
/// Chats are filled up to a multiple of this, so that a file's size doesn't tell the length of a short message.
const BLOCK: usize = 4096;
/// Longer than any chat; keeps a strange file from filling the memory.
const LONGEST: u64 = 64 * 1024 * 1024;
/// In letters.
const LONGEST_NAME: usize = 80;
const ENDING: &str = "chat";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// This system has no password store, or it doesn't answer.
    NoStore,
    /// The user didn't unlock it.
    Locked,
    /// There are chats, but their key is gone.
    KeyMissing,
    NotFound,
    /// The file was damaged or changed, or belongs to another key.
    Unreadable,
    Disk,
}

impl From<io::Error> for Problem {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Problem::NotFound,
            _ => Problem::Disk,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub source: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chat {
    pub id: String,
    pub name: String,
    /// Milliseconds since 1970.
    pub changed: u64,
    /// The one that answered last.
    pub model: Option<Model>,
    pub messages: Vec<Message>,
}

impl Chat {
    pub fn new(first: &str) -> Result<Self, Problem> {
        let mut id = [0; 16];
        getrandom::fill(&mut id).map_err(|_| Problem::Disk)?;
        let line = first.trim().lines().next().unwrap_or_default();
        let mut name: String = line.chars().take(40).collect();
        if name.len() < line.len() {
            name.push('…');
        }
        Ok(Chat {
            id: id.iter().map(|byte| format!("{byte:02x}")).collect(),
            name,
            changed: 0,
            model: None,
            messages: vec![],
        })
    }
}

/// One person's chats.
pub struct Store {
    folder: PathBuf,
    cipher: XChaCha20Poly1305,
    /// The window and the user's devices may change the same chat. Each change reads it anew while it holds this.
    changing: Mutex<()>,
}

/// Gets the key from the password store and opens the chats in `folder`. The first time, it makes the key; if there
/// are chats already, it never does, because a new key can't open them.
pub fn open(folder: &Path) -> Result<Store, Problem> {
    let key = key::get(files(folder)?.is_empty())?;
    Store::new(folder, &key)
}

/// Deletes every chat and the key. Works without the key too, so that a lost one doesn't stand in the way.
pub fn delete_all(folder: &Path) -> Result<(), Problem> {
    for file in files(folder)? {
        fs::remove_file(file)?;
    }
    match key::forget() {
        // Without a password store there is no key to delete.
        Err(Problem::NoStore) => Ok(()),
        result => result,
    }
}

fn files(folder: &Path) -> Result<Vec<PathBuf>, Problem> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        entries => entries?,
    };
    let mut found = vec![];
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_some_and(|ending| ending == ENDING) {
            found.push(path);
        }
    }
    Ok(found)
}

/// The end of a chat that fits into `most` bytes, beginning with a message from the user. The last one always counts.
pub fn latest(messages: &[Message], most: usize) -> &[Message] {
    let mut size = 0;
    let fitting = messages.iter().rev().take_while(|one| {
        size += one.text.len();
        size <= most || size == one.text.len()
    });
    let end = &messages[messages.len() - fitting.count()..];
    let start = end.iter().position(|one| one.role == Role::User).unwrap_or(end.len());
    &end[start..]
}

impl Store {
    /// Opens the chats with a key from elsewhere than the password store.
    pub fn new(folder: &Path, key: &Key) -> Result<Self, Problem> {
        DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        let cipher = XChaCha20Poly1305::new_from_slice(&key[..]).map_err(|_| Problem::KeyMissing)?;
        Ok(Store {
            folder: folder.into(),
            cipher,
            changing: Mutex::new(()),
        })
    }

    /// All chats, newest first, and how many files couldn't be read.
    pub fn list(&self) -> Result<(Vec<Chat>, usize), Problem> {
        let files = files(&self.folder)?;
        let all = files.len();
        let mut chats: Vec<Chat> = files
            .iter()
            .filter_map(|path| self.load(path.file_stem()?.to_str()?).ok())
            .collect();
        chats.sort_by_key(|chat| std::cmp::Reverse(chat.changed));
        let unreadable = all - chats.len();
        Ok((chats, unreadable))
    }

    pub fn load(&self, id: &str) -> Result<Chat, Problem> {
        let path = self.path(id)?;
        if fs::metadata(&path)?.len() > LONGEST {
            return Err(Problem::Unreadable);
        }
        let file = fs::read(path)?;
        let sealed = file.strip_prefix(FORMAT).ok_or(Problem::Unreadable)?;
        let (nonce, sealed) = sealed.split_at_checked(NONCE).ok_or(Problem::Unreadable)?;
        let nonce = XNonce::try_from(nonce).map_err(|_| Problem::Unreadable)?;
        let bound = bound(id);
        let payload = Payload {
            msg: sealed,
            aad: &bound,
        };
        let open = self.cipher.decrypt(&nonce, payload).map_err(|_| Problem::Unreadable)?;
        serde_json::from_slice(&Zeroizing::new(open)).map_err(|_| Problem::Unreadable)
    }

    fn changing(&self) -> MutexGuard<'_, ()> {
        self.changing.lock().expect("no panics")
    }

    /// Adds what the user wrote, to a new chat if there is no `id`.
    pub fn add(&self, id: Option<&str>, text: &str) -> Result<Chat, Problem> {
        let _changing = self.changing();
        let mut chat = match id {
            Some(id) => self.load(id)?,
            None => Chat::new(text)?,
        };
        chat.messages.push(Message {
            role: Role::User,
            text: text.into(),
        });
        self.save(&mut chat)?;
        Ok(chat)
    }

    /// Adds an answer. The chat may have got another name since the question, or be gone.
    pub fn keep(&self, id: &str, text: String, model: Model) -> Result<Chat, Problem> {
        let _changing = self.changing();
        let mut chat = self.load(id)?;
        chat.messages.push(Message {
            role: Role::Assistant,
            text,
        });
        chat.model = Some(model);
        self.save(&mut chat)?;
        Ok(chat)
    }

    /// Gives a chat another name. It keeps its place in the list.
    pub fn rename(&self, id: &str, name: &str) -> Result<(), Problem> {
        let _changing = self.changing();
        let mut chat = self.load(id)?;
        chat.name = name
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(LONGEST_NAME)
            .collect();
        self.write(&chat)
    }

    /// The chats that contain every one of the `words`, newest first, with the place where the first was found.
    pub fn search(&self, words: &str) -> Result<Vec<(Chat, String)>, Problem> {
        let words: Vec<String> = words.split_whitespace().map(str::to_lowercase).collect();
        let (chats, _) = self.list()?;
        Ok(chats
            .into_iter()
            .filter_map(|chat| found(&chat, &words).map(|place| (chat, place)))
            .collect())
    }

    pub fn save(&self, chat: &mut Chat) -> Result<(), Problem> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        chat.changed = now.as_millis() as u64;
        self.write(chat)
    }

    /// Writes the chat to a new file first, so that a power cut leaves the old one or the new one.
    fn write(&self, chat: &Chat) -> Result<(), Problem> {
        let path = self.path(&chat.id)?;
        let mut open = Zeroizing::new(serde_json::to_vec(chat).map_err(|_| Problem::Disk)?);
        let full = open.len().next_multiple_of(BLOCK);
        open.resize(full, b' ');
        // 192 random bits never repeat in practice, which this cipher needs.
        let mut nonce = [0; NONCE];
        getrandom::fill(&mut nonce).map_err(|_| Problem::Disk)?;
        let bound = bound(&chat.id);
        let payload = Payload {
            msg: &open,
            aad: &bound,
        };
        let sealed = self
            .cipher
            .encrypt(&XNonce::from(nonce), payload)
            .map_err(|_| Problem::Disk)?;

        let new = path.with_extension("new");
        let _ = fs::remove_file(&new);
        let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?;
        for part in [FORMAT, &nonce, &sealed] {
            file.write_all(part)?;
        }
        file.sync_all()?;
        fs::rename(&new, &path)?;
        Ok(File::open(&self.folder)?.sync_all()?)
    }

    pub fn delete(&self, id: &str) -> Result<(), Problem> {
        let _changing = self.changing();
        match fs::remove_file(self.path(id)?) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    /// The page sends ids, so only what `Chat::new` makes becomes part of a path.
    fn path(&self, id: &str) -> Result<PathBuf, Problem> {
        let sound = id.len() == 32 && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        if !sound {
            return Err(Problem::NotFound);
        }
        Ok(self.folder.join(id).with_extension(ENDING))
    }
}

/// The place in a message where one of the words is, or nothing to show if they are only in the name. `None` if one of
/// them is missing.
fn found(chat: &Chat, words: &[String]) -> Option<String> {
    let texts: Vec<String> = chat.messages.iter().map(|one| one.text.to_lowercase()).collect();
    let name = chat.name.to_lowercase();
    if !words
        .iter()
        .all(|word| name.contains(word) || texts.iter().any(|text| text.contains(word)))
    {
        return None;
    }
    let place = words.iter().find_map(|word| {
        let (at, text) = texts.iter().enumerate().find(|(_, text)| text.contains(word))?;
        // Small and capital letters can differ in length, so count letters from the start. A little off is fine.
        let letters = text[..text.find(word)?].chars().count();
        Some(around(&chat.messages[at].text, letters))
    });
    Some(place.unwrap_or_default())
}

/// A short piece of the text, on one line.
fn around(text: &str, letter: usize) -> String {
    let start = letter.saturating_sub(20);
    let piece: String = text.chars().skip(start).take(80).collect();
    let line = piece.split_whitespace().collect::<Vec<_>>().join(" ");
    let more = text.chars().count() > start + 80;
    format!(
        "{}{line}{}",
        if start > 0 { "…" } else { "" },
        if more { "…" } else { "" }
    )
}

/// Sealed together with the chat, so that one file can't be passed off as another.
fn bound(id: &str) -> Vec<u8> {
    [FORMAT, id.as_bytes()].concat()
}

#[cfg(test)]
mod tests;
