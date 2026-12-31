//! The chats are in the user's session, encrypted with a key that this program never gets. So the app there opens a
//! line, on which it hears what the user's devices want to know about them, and answers. Without the app, a device can
//! still chat, only without saving.

use std::{
    collections::HashMap,
    convert::Infallible,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path, State},
    http::StatusCode,
    response::Response,
    routing::{get, put},
};
use futures_util::stream;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};

use crate::{Gateway, Refusal, Shared};

/// The password store may have to ask the user first, but nobody waits longer for that.
const PATIENCE: Duration = Duration::from_secs(20);
/// An empty line so often shows the app that the gateway is still there.
pub(crate) const BEAT: Duration = Duration::from_secs(30);
const LONGEST: usize = 8 * 1024 * 1024;

const AWAY: Refusal = Refusal(StatusCode::SERVICE_UNAVAILABLE, "chats-away");
/// The only words that a device gets to hear.
const WORDS: [&str; 7] = [
    "no-password-store",
    "password-store-locked",
    "chat-key-missing",
    "chat-gone",
    "chat-unreadable",
    "chat-disk",
    "message-too-long",
];

/// What the app answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reply {
    Fine(Value),
    Problem(String),
}

#[derive(Default)]
struct Inside {
    line: Option<mpsc::Sender<Bytes>>,
    waiting: HashMap<u64, oneshot::Sender<Reply>>,
    last: u64,
}

#[derive(Default)]
pub(crate) struct Desk(Mutex<Inside>);

impl Desk {
    fn inside(&self) -> MutexGuard<'_, Inside> {
        self.0.lock().expect("no panics")
    }

    pub(crate) async fn ask(&self, ask: Value) -> Result<Value, Refusal> {
        let (tell, hear) = oneshot::channel();
        let (line, number) = {
            let mut inside = self.inside();
            let line = inside.line.clone().ok_or(AWAY)?;
            inside.last += 1;
            let number = inside.last;
            // Whoever gave up waiting is forgotten here.
            inside.waiting.retain(|_, one| !one.is_closed());
            inside.waiting.insert(number, tell);
            (line, number)
        };
        let text = json!({ "number": number, "ask": ask }).to_string() + "\n";
        line.try_send(text.into()).map_err(|_| AWAY)?;
        match timeout(PATIENCE, hear).await {
            Ok(Ok(Reply::Fine(found))) => Ok(found),
            Ok(Ok(Reply::Problem(word))) => {
                let known = WORDS.into_iter().find(|one| *one == word);
                Err(known.map_or(AWAY, |word| Refusal(StatusCode::CONFLICT, word)))
            }
            _ => Err(AWAY),
        }
    }
}

pub(crate) fn for_owner() -> Router<Arc<Gateway>> {
    Router::new()
        .route("/desk", get(open))
        .route("/desk/{number}", put(answer).layer(DefaultBodyLimit::max(LONGEST)))
}

/// The app's line. A new one takes the place of an earlier one.
async fn open(State(gateway): Shared) -> Response {
    let (tell, hear) = mpsc::channel::<Bytes>(64);
    gateway.desk.inside().line = Some(tell);
    // An empty line at once, so that the app knows it was heard.
    let lines = stream::unfold((hear, true), |(mut hear, first)| async move {
        let next = if first {
            Ok(Some(Bytes::from("\n")))
        } else {
            timeout(BEAT, hear.recv()).await
        };
        let line = next.unwrap_or(Some(Bytes::from("\n")))?;
        Some((Ok::<_, Infallible>(line), (hear, false)))
    });
    Response::new(Body::from_stream(lines))
}

async fn answer(State(gateway): Shared, Path(number): Path<u64>, Json(reply): Json<Reply>) -> StatusCode {
    let waiting = gateway.desk.inside().waiting.remove(&number);
    match waiting.map(|one| one.send(reply)) {
        Some(Ok(())) => StatusCode::NO_CONTENT,
        _ => StatusCode::NOT_FOUND,
    }
}
