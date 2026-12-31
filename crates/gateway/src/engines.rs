//! llama.cpp and KoboldCpp. Each has a runner (`crates/helper/src/runner.rs`) that loads the wanted model and then
//! passes requests on. Ollama says which file belongs to a model, because it looks after all of them.

use std::{path::PathBuf, time::Duration};

use aidirectio_models::own::is_fingerprint;
use axum::{body::Body, http::StatusCode};
use hyper::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    time::{Instant, sleep, timeout},
};

use crate::{
    Gateway, Loaded, Refusal, UNKNOWN,
    chat::{CHAT_BUSY, FIRST_WORD, MOST_WORDS, Message, NOT_STARTING, Piece, Question, Role, TOGETHER},
    ollama::{self, Lines},
    options,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Engine {
    #[default]
    #[serde(rename = "ollama")]
    Ollama,
    #[serde(rename = "llama-cpp")]
    LlamaCpp,
    #[serde(rename = "koboldcpp")]
    KoboldCpp,
}

impl Engine {
    pub const ALL: [Engine; 3] = [Engine::Ollama, Engine::LlamaCpp, Engine::KoboldCpp];

    /// The same names as in the helper.
    pub fn id(self) -> &'static str {
        match self {
            Engine::Ollama => "ollama",
            Engine::LlamaCpp => "llama-cpp",
            Engine::KoboldCpp => "koboldcpp",
        }
    }

    pub fn find(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.id() == id)
    }
}

const TOO_LONG: Refusal = Refusal(StatusCode::BAD_REQUEST, "message-too-long");
const AWAY: Refusal = Refusal(StatusCode::BAD_GATEWAY, "engine-away");
/// How much a model keeps in mind if nothing else was set.
const CONTEXT: u64 = 8192;
/// What the marks around each message need, at most.
const MARKS: u64 = 16;

/// What an engine has to know about a model.
struct Plan {
    engine: Engine,
    /// The line that makes the runner load it.
    line: String,
    context: u64,
    parameters: Vec<(String, Value)>,
}

impl Gateway {
    fn socket(&self, engine: Engine) -> PathBuf {
        match engine {
            Engine::Ollama => self.ollama.clone(),
            _ => self.engines.join(format!("{}.sock", engine.id())),
        }
    }

    /// Takes the models of every other engine out of the memory first; two would rarely fit. Whoever calls this holds
    /// one place in `answering`.
    pub(crate) async fn make_room_for(&self, engine: Engine) -> Result<(), Refusal> {
        let mut last = self.last.lock().await;
        if *last == Some(engine) {
            return Ok(());
        }
        // Another question is being answered, by the engine that would have to go.
        if self.answering.available_permits() + 1 < TOGETHER {
            return Err(CHAT_BUSY);
        }
        *last = None;
        self.free(Engine::ALL.into_iter().filter(|one| *one != engine)).await?;
        *last = Some(engine);
        Ok(())
    }

    pub(crate) async fn free(&self, engines: impl Iterator<Item = Engine>) -> Result<(), Refusal> {
        for engine in engines {
            if engine == Engine::Ollama {
                self.free_ollama().await?;
            } else if let Ok(stream) = UnixStream::connect(self.socket(engine)).await
                && say(stream, "stop").await.is_ok_and(|(answer, _)| answer == "busy")
            {
                return Err(CHAT_BUSY);
            }
        }
        Ok(())
    }

    async fn free_ollama(&self) -> Result<(), Refusal> {
        let start = Instant::now();
        let mut told = false;
        loop {
            let loaded = self.loaded_in_ollama().await?;
            // It takes Ollama a moment to do it.
            if loaded.is_empty() || start.elapsed() > Duration::from_secs(5) {
                return Ok(());
            }
            for one in loaded.iter().filter(|_| !told) {
                let name = self.engine_name_of(&one.source, &one.name).ok_or(UNKNOWN)?;
                let body = json!({ "model": name, "keep_alive": 0, "stream": false }).to_string();
                ollama::ask(&self.ollama, Method::POST, "/api/generate", Body::from(body)).await?;
            }
            told = true;
            sleep(Duration::from_millis(100)).await;
        }
    }

    /// The model in the memory of llama.cpp or KoboldCpp.
    pub(crate) async fn loaded_in(&self, engine: Engine) -> Result<Vec<Loaded>, Refusal> {
        let stream = UnixStream::connect(self.socket(engine)).await.map_err(|_| AWAY)?;
        let (answer, _) = say(stream, "state").await?;
        let parts: Vec<_> = answer.split(' ').collect();
        let ["loaded", _, context, name, size, on_card] = parts[..] else {
            return Ok(vec![]);
        };
        let number = |text: &str| text.parse().unwrap_or(0);
        let (source, name) = name.split_once('/').ok_or(AWAY)?;
        Ok(vec![Loaded {
            engine,
            source: source.into(),
            name: name.into(),
            size: number(size),
            on_card: number(on_card),
            context: number(context),
        }])
    }

    async fn plan(&self, engine: Engine, question: &Question) -> Result<Plan, Refusal> {
        let (source, name) = (&question.source, &question.name);
        let inside = self.engine_name_of(source, name).ok_or(UNKNOWN)?;
        let body = Body::from(json!({ "model": inside }).to_string());
        let about = match ollama::ask(&self.ollama, Method::POST, "/api/show", body).await {
            Err(ollama::Problem::Refused(StatusCode::NOT_FOUND)) => return Err(UNKNOWN),
            result => result?,
        };
        let text = |name: &str| about[name].as_str().unwrap_or_default().to_string();
        let sha256 = file_of(&text("modelfile")).ok_or(NOT_STARTING)?;
        let mut parameters = parameters(&text("parameters"));
        let context = parameters.iter().find(|(name, _)| name == "num_ctx");
        let mut context = context.and_then(|(_, value)| value.as_u64()).unwrap_or(CONTEXT);
        if let Some(chosen) = options::number(&question.options, "context") {
            // More than it was made for only takes memory.
            context = chosen.min(made_for(&about["model_info"]).unwrap_or(chosen)).max(256);
        }
        // Later ones win.
        let own = options::writing(&question.options).map(|(name, value)| (name.to_string(), value));
        parameters.extend(own);
        let options = options::for_runner(&question.options);
        Ok(Plan {
            engine,
            line: format!("use {sha256} {context} {source}/{name}{options}"),
            context,
            parameters,
        })
    }

    /// A connection to the engine, with the model loaded.
    async fn open(&self, plan: &Plan) -> Result<UnixStream, Refusal> {
        let stream = UnixStream::connect(self.socket(plan.engine)).await.map_err(|_| AWAY)?;
        let (answer, stream) = timeout(FIRST_WORD, say(stream, &plan.line)).await.map_err(|_| AWAY)??;
        match answer.as_str() {
            "ready" => Ok(stream),
            "busy" => Err(CHAT_BUSY),
            "missing" => Err(UNKNOWN),
            "no-template" => Err(Refusal(StatusCode::BAD_REQUEST, "only-ollama")),
            _ => Err(NOT_STARTING),
        }
    }

    /// How many tokens a text has for this model.
    async fn count(&self, plan: &Plan, text: &str) -> Result<u64, Refusal> {
        let (path, body) = match plan.engine {
            Engine::KoboldCpp => ("/api/extra/tokencount", json!({ "prompt": text })),
            _ => ("/tokenize", json!({ "content": text })),
        };
        let stream = self.open(plan).await?;
        let answer = ollama::ask_on(stream, Method::POST, path, Body::from(body.to_string())).await?;
        let count = match &answer["tokens"] {
            Value::Array(all) => Some(all.len() as u64),
            _ => answer["value"].as_u64(),
        };
        count.ok_or(NOT_STARTING)
    }

    /// The newest messages that leave enough room for an answer, and how many tokens they have. KoboldCpp would leave
    /// out the start without a word, and llama.cpp would refuse.
    async fn fitting<'a>(&self, plan: &Plan, all: &'a [Message]) -> Result<(&'a [Message], u64), Refusal> {
        let most = plan.context - plan.context / 4;
        let mut messages = all;
        loop {
            let text: Vec<_> = messages.iter().map(|one| one.content.as_str()).collect();
            let text = text.join("\n");
            let count = self.count(plan, &text).await? + MARKS * (messages.len() as u64 + 2);
            if count <= most {
                return Ok((messages, count));
            }
            // About as many bytes as fit, and at least one question less.
            let bytes = (text.len() as u64 * most / count) as usize;
            let mut size = 0;
            let kept = messages.iter().rev().take_while(|one| {
                size += one.content.len() + 1;
                size <= bytes
            });
            let start = (messages.len() - kept.count()).max(1);
            let next = messages.iter().skip(start).position(|one| one.role == Role::User);
            // A single question may use more of the room.
            messages = match next {
                Some(more) => &messages[start + more..],
                None if messages.len() > 1 => &messages[messages.len() - 1..],
                None if count + 256 <= plan.context => return Ok((messages, count)),
                None => return Err(TOO_LONG),
            };
        }
    }

    pub(crate) async fn ask_engine(&self, question: &Question) -> Result<Reader, Refusal> {
        let plan = self.plan(question.engine, question).await?;
        self.make_room_for(question.engine).await?;
        let (messages, count) = self.fitting(&plan, &question.messages).await?;
        let most = options::number(&question.options, "answer-tokens").unwrap_or(MOST_WORDS.into());
        let mut body = json!({
            "messages": messages,
            "stream": true,
            "stream_options": { "include_usage": true },
            "max_tokens": most.min(plan.context.saturating_sub(count)),
            "chat_template_kwargs": { "enable_thinking": question.think },
        });
        for (name, value) in plan.parameters.iter().filter(|(name, _)| name != "num_ctx") {
            body[name] = value.clone();
            // KoboldCpp's name for it.
            if name == "repeat_penalty" {
                body["rep_pen"] = value.clone();
            }
        }
        let stream = self.open(&plan).await?;
        let asking = ollama::lines_on(stream, "/v1/chat/completions", Body::from(body.to_string()));
        let lines = match timeout(FIRST_WORD, asking).await.unwrap_or(Err(ollama::Problem::Away)) {
            Err(ollama::Problem::Refused(_)) => return Err(NOT_STARTING),
            result => result?,
        };
        Ok(Reader {
            lines,
            shortened: messages.len() < question.messages.len(),
            cut_off: false,
            tokens: 0,
            began: None,
            writing: false,
            in_bursts: question.engine == Engine::KoboldCpp,
        })
    }

    /// A model that was deleted must not stay in the memory of another engine. If it is being asked, it goes later.
    pub(crate) async fn forget(&self) {
        if self.answering.available_permits() == TOGETHER {
            let _ = self.free([Engine::LlamaCpp, Engine::KoboldCpp].into_iter()).await;
        }
    }
}

/// Reads an answer in the form both engines share: lines that begin with `data:`.
pub(crate) struct Reader {
    lines: Lines,
    shortened: bool,
    cut_off: bool,
    tokens: u64,
    began: Option<Instant>,
    /// Some text has come, so blank lines now belong to it.
    writing: bool,
    /// Short answers arrive all at once, which says nothing about the speed.
    in_bursts: bool,
}

impl Reader {
    /// `None` if it ended without saying so.
    pub(crate) async fn next(&mut self) -> Option<Vec<Piece>> {
        let line = self.lines.next_line().await?;
        let line = std::str::from_utf8(&line).ok()?.trim();
        let Some(data) = line.strip_prefix("data:") else {
            // Empty lines and comments. KoboldCpp also names each event.
            return if line.starts_with('{') { None } else { Some(vec![]) };
        };
        if data.trim() == "[DONE]" {
            let took = self.began.map_or(0, |began| began.elapsed().as_millis() as u64);
            let millis = if self.in_bursts && self.tokens < 100 { 0 } else { took };
            return Some(vec![Piece::Done {
                cut_off: self.cut_off,
                shortened: self.shortened,
                tokens: self.tokens,
                millis,
            }]);
        }
        let data: Value = serde_json::from_str(data).ok()?;
        if data.get("error").is_some() {
            return None;
        }
        if let Some(tokens) = data["usage"]["completion_tokens"].as_u64() {
            self.tokens = tokens;
        }
        let choice = &data["choices"][0];
        self.cut_off |= choice["finish_reason"] == "length";
        let text = |name: &str| choice["delta"][name].as_str().filter(|text| !text.is_empty());
        let mut pieces = vec![];
        pieces.extend(text("reasoning_content").map(|text| Piece::Thinking(text.into())));
        if let Some(text) = text("content") {
            let text = if self.writing { text } else { text.trim_start() };
            self.writing |= !text.is_empty();
            pieces.extend((!text.is_empty()).then(|| Piece::Text(text.into())));
        }
        if !pieces.is_empty() {
            self.began.get_or_insert_with(Instant::now);
        }
        Some(pieces)
    }
}

/// Sends the runner one line and reads its one line. The connection can then be used for the engine.
async fn say(mut stream: UnixStream, line: &str) -> Result<(String, UnixStream), Refusal> {
    stream
        .write_all(format!("{line}\n").as_bytes())
        .await
        .map_err(|_| AWAY)?;
    let mut answer = vec![];
    // Byte by byte, because what follows is for whoever uses the connection next.
    while answer.last() != Some(&b'\n') {
        if answer.len() > 400 {
            return Err(AWAY);
        }
        answer.push(stream.read_u8().await.map_err(|_| AWAY)?);
    }
    let answer = String::from_utf8_lossy(&answer).trim().to_string();
    Ok((answer, stream))
}

/// The fingerprint of a model's file, from Ollama's description.
fn file_of(description: &str) -> Option<String> {
    let line = description.lines().find_map(|line| line.strip_prefix("FROM "))?;
    let (_, sha256) = line.trim().trim_matches('"').rsplit_once("sha256-")?;
    is_fingerprint(sha256).then(|| sha256.into())
}

/// Ollama writes one setting per line, texts in quotes, and one line for each `stop`.
fn made_for(about: &Value) -> Option<u64> {
    let mut all = about.as_object()?.iter();
    all.find(|(name, _)| name.ends_with(".context_length"))?.1.as_u64()
}

fn parameters(text: &str) -> Vec<(String, Value)> {
    const KNOWN: [&str; 8] = [
        "frequency_penalty",
        "min_p",
        "num_ctx",
        "presence_penalty",
        "repeat_penalty",
        "temperature",
        "top_k",
        "top_p",
    ];
    let mut found = vec![];
    let mut stops = vec![];
    for line in text.lines() {
        let Some((name, value)) = line.trim().split_once(char::is_whitespace) else {
            continue;
        };
        let value = value.trim();
        if name == "stop" {
            let stop = serde_json::from_str::<String>(value).unwrap_or_else(|_| value.into());
            stops.push(Value::from(stop));
        } else if KNOWN.contains(&name)
            && let Ok(number @ Value::Number(_)) = serde_json::from_str(value)
        {
            found.push((name.into(), number));
        }
    }
    if !stops.is_empty() {
        found.push(("stop".into(), stops.into()));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_ollama_says_about_a_model() {
        let sha = "a".repeat(64);
        let description = format!("# Modelfile\n# FROM x\n\nFROM /models/blobs/sha256-{sha}\nTEMPLATE \"FROM y\"\n");
        assert_eq!(file_of(&description), Some(sha));
        assert_eq!(file_of("FROM /models/blobs/sha256-../../etc"), None);
        assert_eq!(file_of("FROM someone"), None);
        let text = "num_ctx                        8192\nstop                           \"<|end|>\"\nstop                           \"\\n\"\ntemperature                    0.6\nmirostat 2\ntop_k x";
        assert_eq!(
            parameters(text),
            [
                ("num_ctx".into(), json!(8192)),
                ("temperature".into(), json!(0.6)),
                ("stop".into(), json!(["<|end|>", "\n"]))
            ]
        );
    }
}
