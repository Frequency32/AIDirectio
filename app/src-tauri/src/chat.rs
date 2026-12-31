//! Chats: this program opens and saves them, encrypted, and asks the gateway for answers. The page gets only the chat
//! it shows, never the key.

use std::{
    net::Shutdown,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use aidirectio_chats::{
    self as kept, Chat, Model, Problem, Role, Store,
    desk::{self, LONGEST_MESSAGE, LONGEST_TALK},
    latest,
};
use aidirectio_gateway::{
    SOCKET,
    chat::{self as gateway, Piece, Question},
    client,
    desk::Reply,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, ipc::Channel};

#[derive(Default)]
pub struct Talk {
    store: Mutex<Option<Arc<Store>>>,
    answering: AtomicBool,
    stopped: AtomicBool,
    connection: Mutex<Option<UnixStream>>,
    speed: Mutex<Option<Speed>>,
    /// Tells the page that a device changed something.
    page: Mutex<Option<Channel<()>>>,
}

/// How fast the last answer was written.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Speed {
    pub title: String,
    pub tokens_per_second: f64,
}

impl Talk {
    /// Opens the chats when they are first needed. The password store may ask for its password then.
    fn store(&self, app: &AppHandle) -> Result<Arc<Store>, String> {
        self.with_store(app, Arc::clone)
    }

    fn with_store<T>(&self, app: &AppHandle, work: impl FnOnce(&Arc<Store>) -> T) -> Result<T, String> {
        let mut store = self.store.lock().expect("no panics");
        if store.is_none() {
            *store = Some(Arc::new(kept::open(&folder(app)?).map_err(word)?));
        }
        Ok(work(store.as_ref().expect("just opened")))
    }

    /// Does what a device asked for. The gateway has checked that the owner allows it.
    fn answer_device(&self, app: &AppHandle, asked: serde_json::Value) -> Reply {
        let Ok(ask) = serde_json::from_value::<desk::Ask>(asked) else {
            return Reply::Problem("failed".into());
        };
        let changes = ask.changes();
        match self.with_store(app, |store| desk::answer(store, ask)) {
            Ok(Ok(found)) => {
                if changes && let Some(page) = &*self.page.lock().expect("no panics") {
                    let _ = page.send(());
                }
                Reply::Fine(found)
            }
            Ok(Err(word)) => Reply::Problem(word.into()),
            Err(word) => Reply::Problem(word),
        }
    }

    pub fn is_answering(&self) -> bool {
        self.connection.lock().expect("no panics").is_some()
    }

    pub fn speed(&self) -> Option<Speed> {
        self.speed.lock().expect("no panics").clone()
    }

    fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(connection) = &*self.connection.lock().expect("no panics") {
            let _ = connection.shutdown(Shutdown::Both);
        }
    }
}

/// Answers devices for as long as the app runs. Without a gateway it asks again now and then; that starts nothing but
/// the gateway itself.
pub fn sit_at_desk(app: &AppHandle) {
    let talk = app.state::<Talk>();
    loop {
        let _ = client::sit_at_desk(Path::new(SOCKET), |asked| talk.answer_device(app, asked));
        // Long enough for the helper to stop the gateway and give it another socket file.
        std::thread::sleep(Duration::from_secs(5));
    }
}

/// The page hears here that a device changed the chats.
#[tauri::command]
pub fn follow_chats(talk: State<Talk>, changed: Channel<()>) {
    *talk.page.lock().expect("no panics") = Some(changed);
}

/// While an answer is being written, chats can't be changed, or its end would undo that.
struct Answering<'a>(&'a Talk);

impl<'a> Answering<'a> {
    fn start(talk: &'a Talk) -> Result<Self, String> {
        if talk.answering.swap(true, Ordering::SeqCst) {
            return Err("chat-busy".into());
        }
        talk.stopped.store(false, Ordering::SeqCst);
        Ok(Answering(talk))
    }
}

impl Talk {
    /// Until this is dropped, no answer is written and no chat changed.
    pub fn quiet(&self) -> Result<impl Drop + '_, String> {
        Answering::start(self)
    }

    pub fn delete_all(&self, app: &AppHandle) -> Result<(), String> {
        // Held to the end, so that no device saves something with the old key meanwhile.
        let mut store = self.store.lock().expect("no panics");
        *store = None;
        kept::delete_all(&folder(app)?).map_err(word)
    }
}

impl Drop for Answering<'_> {
    fn drop(&mut self) {
        *self.0.connection.lock().expect("no panics") = None;
        self.0.answering.store(false, Ordering::SeqCst);
    }
}

/// The chats of the owner. When family members come, each gets a folder and a key.
fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    let data = app.path().app_data_dir().map_err(|_| "chat-disk")?;
    Ok(data.join("chats").join("owner"))
}

fn word(problem: Problem) -> String {
    desk::word(problem).into()
}

#[derive(Serialize)]
pub struct Listed {
    id: String,
    name: String,
    model: Option<Model>,
}

#[derive(Serialize)]
pub struct List {
    chats: Vec<Listed>,
    /// Files that are damaged or belong to another key.
    unreadable: usize,
}

#[tauri::command(async)]
pub fn chats(app: AppHandle, talk: State<Talk>) -> Result<List, String> {
    let (chats, unreadable) = talk.store(&app)?.list().map_err(word)?;
    let chats = chats.into_iter().map(|chat| Listed {
        id: chat.id,
        name: chat.name,
        model: chat.model,
    });
    Ok(List {
        chats: chats.collect(),
        unreadable,
    })
}

#[tauri::command(async)]
pub fn open_chat(app: AppHandle, talk: State<Talk>, id: &str) -> Result<Chat, String> {
    talk.store(&app)?.load(id).map_err(word)
}

/// What people call a model.
pub fn title(source: &str, name: &str) -> String {
    let listed = aidirectio_models::find(name).filter(|_| source == "list");
    listed.map_or(name.into(), |model| model.name.into())
}

#[derive(Serialize)]
pub struct ChatModel {
    source: String,
    name: String,
    title: String,
}

/// The installed models, to choose from.
#[tauri::command(async)]
pub fn chat_models() -> Result<Vec<ChatModel>, String> {
    let installed = client::installed(Path::new(SOCKET))?.into_iter();
    Ok(installed
        .map(|one| ChatModel {
            title: title(&one.source, &one.name),
            source: one.source,
            name: one.name,
        })
        .collect())
}

/// Saves what the user wrote, in a new chat if there is no `id`. `answer` comes next.
#[tauri::command(async)]
pub fn add_message(app: AppHandle, talk: State<Talk>, id: Option<&str>, text: &str) -> Result<Chat, String> {
    let _changing = Answering::start(&talk)?;
    if text.trim().is_empty() || text.len() > LONGEST_MESSAGE {
        return Err("message-too-long".into());
    }
    let store = talk.store(&app)?;
    store.add(id, text).map_err(word)
}

#[derive(Serialize)]
pub struct Answered {
    chat: Chat,
    cut_off: bool,
    /// The model no longer saw the oldest messages.
    shortened: bool,
}

/// Lets a model answer the last message, and saves the answer. What it thinks is shown but not kept. If the user stops
/// it or it breaks off, what is there already is kept.
#[tauri::command(async)]
pub fn answer(
    app: AppHandle,
    talk: State<Talk>,
    id: &str,
    source: String,
    model: String,
    think: bool,
    pieces: Channel<Piece>,
) -> Result<Answered, String> {
    let _answering = Answering::start(&talk)?;
    let store = talk.store(&app)?;
    let mut chat = store.load(id).map_err(word)?;
    let seen = latest(&chat.messages, LONGEST_TALK);
    let left_out = seen.len() < chat.messages.len();
    let messages = seen.iter().map(|one| gateway::Message {
        role: match one.role {
            Role::User => gateway::Role::User,
            Role::Assistant => gateway::Role::Assistant,
        },
        content: one.text.clone(),
    });
    let messages = messages.collect();
    let title = title(&source, &model);
    let engine = crate::engines::chosen(&app);
    let question = Question {
        engine,
        options: crate::options::chosen(&app, engine),
        source: source.clone(),
        name: model.clone(),
        think,
        messages,
    };
    let mut text = String::new();
    let result = client::chat(
        Path::new(SOCKET),
        &question,
        |connection| {
            *talk.connection.lock().expect("no panics") = Some(connection);
            // Stopped before there was a connection.
            if talk.stopped.load(Ordering::SeqCst) {
                talk.stop();
            }
        },
        |piece| {
            if let Piece::Text(more) = &piece {
                text += more;
            }
            let _ = pieces.send(piece);
        },
    );
    if !text.trim().is_empty() {
        chat = store.keep(id, text, Model { source, name: model }).map_err(word)?;
    }
    match result {
        Ok(Piece::Done {
            cut_off,
            shortened,
            tokens,
            millis,
        }) => {
            if tokens > 0 && millis > 0 {
                *talk.speed.lock().expect("no panics") = Some(Speed {
                    title,
                    tokens_per_second: tokens as f64 * 1000.0 / millis as f64,
                });
            }
            Ok(Answered {
                chat,
                cut_off,
                shortened: shortened || left_out,
            })
        }
        Err(problem) if !talk.stopped.load(Ordering::SeqCst) => Err(problem),
        _ => Ok(Answered {
            chat,
            cut_off: false,
            shortened: left_out,
        }),
    }
}

#[tauri::command]
pub fn stop_answer(talk: State<Talk>) {
    talk.stop();
}

#[tauri::command(async)]
pub fn delete_chat(app: AppHandle, talk: State<Talk>, id: &str) -> Result<(), String> {
    let _changing = Answering::start(&talk)?;
    talk.store(&app)?.delete(id).map_err(word)
}

#[tauri::command(async)]
pub fn rename_chat(app: AppHandle, talk: State<Talk>, id: &str, name: &str) -> Result<(), String> {
    let _changing = Answering::start(&talk)?;
    if name.trim().is_empty() {
        return Ok(());
    }
    talk.store(&app)?.rename(id, name).map_err(word)
}

#[derive(Serialize)]
pub struct Found {
    id: String,
    name: String,
    /// Where the words are. Empty if they are only in the name.
    place: String,
}

/// Looks through all chats, here and now. There is no index on the disk that could give something away.
#[tauri::command(async)]
pub fn search_chats(app: AppHandle, talk: State<Talk>, words: &str) -> Result<Vec<Found>, String> {
    let found = talk.store(&app)?.search(words).map_err(word)?.into_iter();
    Ok(found
        .map(|(chat, place)| Found {
            id: chat.id,
            name: chat.name,
            place,
        })
        .collect())
}

/// Deletes the chats and their key. Without the key, copies in old backups can't be opened either.
#[tauri::command(async)]
pub fn delete_all_chats(app: AppHandle, talk: State<Talk>) -> Result<(), String> {
    let _changing = Answering::start(&talk)?;
    talk.delete_all(&app)
}
