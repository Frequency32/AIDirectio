//! Questions to a model. The answer goes back word by word. Nothing of it is kept or written to a log here.

use std::{convert::Infallible, sync::Arc, time::Duration};

use axum::{
    Json,
    body::{Body, Bytes},
    extract::State,
    http::StatusCode,
    response::Response,
};
use futures_util::stream;
use hyper::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::time::{Instant, timeout, timeout_at};

use crate::{
    Gateway, Refusal, Shared, UNKNOWN,
    engines::{Engine, Reader},
    ollama,
    options::{self, Chosen},
};

/// The longest question, with everything said before.
pub const LONGEST: usize = 2 * 1024 * 1024;
/// How many answers may be written at the same time.
pub const TOGETHER: usize = 2;
/// Words (tokens) in one answer, thinking included. Keeps a model that repeats itself from running forever.
pub(crate) const MOST_WORDS: u32 = 8192;
/// A big model is read from the disk first.
pub(crate) const FIRST_WORD: Duration = Duration::from_secs(1200);
const MAKE_ROOM: Duration = Duration::from_secs(2);
const NEXT_WORD: Duration = Duration::from_secs(180);
const WHOLE_ANSWER: Duration = Duration::from_secs(2 * 3600);

pub(crate) const CHAT_BUSY: Refusal = Refusal(StatusCode::TOO_MANY_REQUESTS, "chat-busy");
pub(crate) const NOT_STARTING: Refusal = Refusal(StatusCode::BAD_GATEWAY, "model-not-starting");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub engine: Engine,
    /// As in `Installed`.
    pub source: String,
    pub name: String,
    /// Let the model think before it answers, if it can.
    pub think: bool,
    /// The advanced options of this engine that aren't automatic.
    #[serde(default)]
    pub options: Chosen,
    pub messages: Vec<Message>,
}

/// One line of an answer. Every complete answer ends with `Done` or `Problem`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Piece {
    Thinking(String),
    Text(String),
    Done {
        /// The answer got too long.
        cut_off: bool,
        /// The model no longer saw the oldest messages, because it can't keep so much in mind.
        shortened: bool,
        /// How many tokens it wrote, thinking included, and how long that took.
        tokens: u64,
        millis: u64,
    },
    Problem(String),
}

pub(crate) async fn chat(State(gateway): Shared, Json(question): Json<Question>) -> Result<Response, Refusal> {
    answer(gateway, question).await
}

pub(crate) async fn answer(gateway: Arc<Gateway>, question: Question) -> Result<Response, Refusal> {
    let model = gateway
        .engine_name_of(&question.source, &question.name)
        .ok_or(UNKNOWN)?;
    if question.messages.last().is_none_or(|last| last.role != Role::User) {
        return Err(Refusal(StatusCode::BAD_REQUEST, "nothing-to-answer"));
    }
    options::check(question.engine, &question.options).map_err(|word| Refusal(StatusCode::BAD_REQUEST, word))?;
    // An answer that was just stopped needs a moment to make room.
    let place = timeout(MAKE_ROOM, Arc::clone(&gateway.answering).acquire_owned()).await;
    let place = place.ok().and_then(Result::ok).ok_or(CHAT_BUSY)?;
    let answer = if question.engine == Engine::Ollama {
        gateway.make_room_for(Engine::Ollama).await?;
        let (lines, shortened) = ask(&gateway, &model, &question).await?;
        Answer::Ollama(lines, model, shortened)
    } else {
        Answer::Other(gateway.ask_engine(&question).await?)
    };
    // If the app goes away, this is dropped, and the engine stops.
    let start = Some((answer, place, Instant::now() + WHOLE_ANSWER));
    let answer = stream::unfold(start, move |state| {
        let gateway = Arc::clone(&gateway);
        async move {
            let (mut answer, place, end) = state?;
            loop {
                let next = timeout(NEXT_WORD, timeout_at(end, answer.next(&gateway))).await;
                let pieces = match next {
                    Ok(Ok(Some(pieces))) => pieces,
                    // The engine fell silent, or ended without saying so.
                    _ => vec![Piece::Problem("answer-broke".into())],
                };
                if pieces.is_empty() {
                    continue;
                }
                let last = matches!(pieces.last(), Some(Piece::Done { .. } | Piece::Problem(_)));
                let text: String = pieces
                    .iter()
                    .map(|piece| serde_json::to_string(piece).expect("plain text") + "\n")
                    .collect();
                let state = (!last).then_some((answer, place, end));
                return Some((Ok::<_, Infallible>(Bytes::from(text)), state));
            }
        }
    });
    let response = Response::builder().header("content-type", "application/x-ndjson");
    Ok(response.body(Body::from_stream(answer)).expect("a valid response"))
}

/// An answer that is being written.
enum Answer {
    /// With the model's name inside Ollama, and whether the oldest messages were left out.
    Ollama(ollama::Lines, String, bool),
    Other(Reader),
}

impl Answer {
    async fn next(&mut self, gateway: &Gateway) -> Option<Vec<Piece>> {
        let (lines, model, shortened) = match self {
            Answer::Ollama(lines, model, shortened) => (lines, model, shortened),
            Answer::Other(reader) => return reader.next().await,
        };
        let line = lines.next().await?;
        let mut pieces = pieces(&line);
        if let Some(Piece::Done {
            shortened: left_out, ..
        }) = pieces.last_mut()
        {
            *left_out = *shortened || overflowed(gateway, model, &line).await;
        }
        Some(pieces)
    }
}

/// Asks, and says whether the oldest messages had to be left out. Ollama would do that without a word, so it is first
/// asked to refuse instead.
async fn ask(gateway: &Gateway, model: &str, question: &Question) -> Result<(ollama::Lines, bool), Refusal> {
    let mut body = json!({
        "model": model,
        "messages": question.messages,
        "options": options::for_ollama(&question.options, MOST_WORDS),
    });
    // Some models can't think, and some can't be told not to. Then they do as they like.
    for think in [Some(question.think), None] {
        match think {
            Some(think) => body["think"] = think.into(),
            None => drop(body.as_object_mut().expect("made above").remove("think")),
        }
        for shorten in [false, true] {
            body["truncate"] = shorten.into();
            match open(gateway, &body).await {
                Ok(lines) => return Ok((lines, shorten)),
                // Too long, or no thinking. Ollama says so before it does any work.
                Err(ollama::Problem::Refused(StatusCode::BAD_REQUEST)) => {}
                Err(ollama::Problem::Refused(StatusCode::NOT_FOUND)) => return Err(UNKNOWN),
                Err(ollama::Problem::Refused(_)) => return Err(NOT_STARTING),
                Err(problem) => return Err(problem.into()),
            }
        }
    }
    Err(NOT_STARTING)
}

/// Whether question and answer together were more than the model keeps in mind. Then it forgot the start on the way.
async fn overflowed(gateway: &Gateway, model: &str, last: &Value) -> bool {
    let count = |name: &str| last[name].as_u64().unwrap_or(0);
    let used = count("prompt_eval_count") + count("eval_count");
    let loaded = ollama::ask(&gateway.ollama, Method::GET, "/api/ps", Body::empty()).await;
    loaded.is_ok_and(|loaded| {
        let mut models = loaded["models"].as_array().into_iter().flatten();
        models
            .find(|one| one["name"] == model)
            .and_then(|one| one["context_length"].as_u64())
            .is_some_and(|most| most > 0 && used > most)
    })
}

async fn open(gateway: &Gateway, body: &Value) -> Result<ollama::Lines, ollama::Problem> {
    let asking = ollama::lines(&gateway.ollama, "/api/chat", Body::from(body.to_string()));
    timeout(FIRST_WORD, asking).await.unwrap_or(Err(ollama::Problem::Away))
}

/// What one line of Ollama's answer says. Anything we don't know is left out.
fn pieces(line: &Value) -> Vec<Piece> {
    if line.get("error").is_some() {
        return vec![Piece::Problem("answer-broke".into())];
    }
    let text = |name: &str| {
        let text = line["message"][name].as_str().unwrap_or_default();
        (!text.is_empty()).then(|| text.to_string())
    };
    let mut pieces = vec![];
    pieces.extend(text("thinking").map(Piece::Thinking));
    pieces.extend(text("content").map(Piece::Text));
    if line["done"] == true {
        pieces.push(Piece::Done {
            cut_off: line["done_reason"] == "length",
            shortened: false,
            tokens: line["eval_count"].as_u64().unwrap_or(0),
            millis: line["eval_duration"].as_u64().unwrap_or(0) / 1_000_000,
        });
    }
    pieces
}
