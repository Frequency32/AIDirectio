//! What the user's devices may do with the chats. They ask the gateway, which passes it on to the app in the user's
//! session, because only there the key is. `crates/gateway/src/desk.rs` is the other side.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Chat, Message, Model, Problem, Role, Store, latest};

/// The longest single message, in bytes.
pub const LONGEST_MESSAGE: usize = 200_000;
/// How much of a chat goes to the model, in bytes. Models keep far less in mind. The gateway takes more, because some
/// signs need more room on the way.
pub const LONGEST_TALK: usize = 512 * 1024;
/// How much of a chat a device gets to see, for the same reason less than it can take.
const LONGEST_VIEW: usize = 640 * 1024;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Ask {
    List {},
    Open {
        id: String,
    },
    Search {
        words: String,
    },
    Rename {
        id: String,
        name: String,
    },
    Delete {
        id: String,
    },
    /// Before a question. Without `text`, the last message is asked again.
    Add {
        id: Option<String>,
        text: Option<String>,
    },
    /// After its answer.
    Keep {
        id: String,
        text: String,
        source: String,
        name: String,
    },
}

impl Ask {
    /// Whether the window has to look at its chats again.
    pub fn changes(&self) -> bool {
        !matches!(self, Ask::List {} | Ask::Open { .. } | Ask::Search { .. })
    }
}

/// Does what a device asked for. Problems are words that the device can explain.
pub fn answer(store: &Store, ask: Ask) -> Result<Value, &'static str> {
    match ask {
        Ask::List {} => {
            let (chats, unreadable) = store.list().map_err(word)?;
            let chats: Vec<Value> = chats.iter().map(listed).collect();
            Ok(json!({ "chats": chats, "unreadable": unreadable }))
        }
        Ask::Open { id } => {
            let chat = store.load(&id).map_err(word)?;
            let seen = latest(&chat.messages, LONGEST_VIEW);
            let mut found = listed(&chat);
            found["shortened"] = (seen.len() < chat.messages.len()).into();
            found["messages"] = json!(seen);
            Ok(found)
        }
        Ask::Search { words } => {
            let found = store.search(&words).map_err(word)?;
            let chats = found.iter().map(|(chat, place)| {
                let mut one = listed(chat);
                one["place"] = place.as_str().into();
                one
            });
            Ok(json!({ "chats": chats.collect::<Vec<_>>(), "unreadable": 0 }))
        }
        Ask::Rename { id, name } => {
            if !name.trim().is_empty() {
                store.rename(&id, &name).map_err(word)?;
            }
            Ok(json!({}))
        }
        Ask::Delete { id } => store.delete(&id).map(|()| json!({})).map_err(word),
        Ask::Add { id, text } => {
            let chat = match (id, text) {
                (id, Some(text)) => {
                    if text.trim().is_empty() || text.len() > LONGEST_MESSAGE {
                        return Err("message-too-long");
                    }
                    store.add(id.as_deref(), &text)
                }
                (Some(id), None) => store.load(&id),
                (None, None) => Err(Problem::NotFound),
            };
            let chat = chat.map_err(word)?;
            let messages = latest(&chat.messages, LONGEST_TALK);
            Ok(json!({
                "id": chat.id,
                "name": chat.name,
                "shortened": messages.len() < chat.messages.len(),
                "messages": messages.iter().map(said).collect::<Vec<_>>(),
            }))
        }
        Ask::Keep { id, text, source, name } => {
            store.keep(&id, text, Model { source, name }).map_err(word)?;
            Ok(json!({}))
        }
    }
}

fn listed(chat: &Chat) -> Value {
    json!({ "id": chat.id, "name": chat.name, "model": chat.model })
}

/// A message as the gateway takes it.
fn said(one: &Message) -> Value {
    let role = match one.role {
        Role::User => "user",
        Role::Assistant => "assistant",
    };
    json!({ "role": role, "content": one.text })
}

pub fn word(problem: Problem) -> &'static str {
    match problem {
        Problem::NoStore => "no-password-store",
        Problem::Locked => "password-store-locked",
        Problem::KeyMissing => "chat-key-missing",
        Problem::NotFound => "chat-gone",
        Problem::Unreadable => "chat-unreadable",
        Problem::Disk => "chat-disk",
    }
}
