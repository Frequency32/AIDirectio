//! The gateway: the only door to the AI engines. It has no network port. It listens on a socket file that only the
//! computer's owner may open, and refuses by default: every route has to be added on purpose.

pub mod chat;
pub mod client;
pub mod desk;
pub mod engines;
mod ollama;
pub mod options;
pub mod phones;

use std::{
    io,
    path::PathBuf,
    pin::pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use aidirectio_models::{
    MODELS, Model,
    own::{Own, Source, is_fingerprint, is_name},
};
use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use engines::Engine;
use futures_util::{Stream, StreamExt, stream};
use hyper::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// Where the app finds the gateway, and the gateway finds Ollama. The helper's unit files name the same places.
pub const SOCKET: &str = "/run/aidirectio/gateway.sock";
pub const OLLAMA: &str = "/run/aidirectio/ollama.sock";

struct Gateway {
    ollama: PathBuf,
    /// The folder with the socket files of the other engines.
    engines: PathBuf,
    /// The engine that answered last, and so the only one with a model in the memory.
    last: tokio::sync::Mutex<Option<Engine>>,
    offered: &'static [Model],
    /// One model at a time, so that two can't fill the disk together.
    adding: tokio::sync::Mutex<()>,
    answering: Arc<tokio::sync::Semaphore>,
    phones: phones::Phones,
    desk: desk::Desk,
}

impl Gateway {
    fn find(&self, id: &str) -> Result<&'static Model, Refusal> {
        self.offered.iter().find(|model| model.id == id).ok_or(UNKNOWN)
    }

    /// The other way round: source and name of a model in one of Ollama's lists. `None` if it isn't one of ours.
    fn our_name_of(&self, listed: &Value) -> Option<(String, String)> {
        let (person, name) = listed["name"].as_str()?.strip_suffix(":latest")?.split_once('/')?;
        let source = match person {
            "aidirectio" => self.find(name).ok().map(|_| "list")?,
            _ => Source::ALL.iter().find(|source| own_person(**source) == person)?.word(),
        };
        Some((source.into(), name.into()))
    }

    /// The name inside Ollama of a model as `Installed` names it.
    fn engine_name_of(&self, source: &str, name: &str) -> Option<String> {
        if source == "list" {
            return self.find(name).ok().map(engine_name);
        }
        let source = Source::ALL.into_iter().find(|one| one.word() == source)?;
        is_name(name).then(|| format!("{}/{name}:latest", own_person(source)))
    }
}

type Shared = State<Arc<Gateway>>;

/// The owner's door, and the one for other devices. `folder` is where the devices are kept.
pub fn routers(ollama: PathBuf, folder: Option<PathBuf>) -> io::Result<(Router, Router)> {
    let engines = ollama.parent().map(Into::into).unwrap_or_default();
    let gateway = gateway_for(ollama, engines, MODELS, phones::Phones::new(folder)?);
    Ok((for_owner(Arc::clone(&gateway)), phones::for_devices(gateway)))
}

fn gateway_for(ollama: PathBuf, engines: PathBuf, offered: &'static [Model], phones: phones::Phones) -> Arc<Gateway> {
    Arc::new(Gateway {
        ollama,
        engines,
        last: Default::default(),
        offered,
        adding: Default::default(),
        answering: Arc::new(tokio::sync::Semaphore::new(chat::TOGETHER)),
        phones,
        desk: Default::default(),
    })
}

fn for_owner(gateway: Arc<Gateway>) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/models", get(models))
        .route("/models/{id}", put(add_model).delete(remove_model))
        .route("/files/{sha256}", put(add_file))
        .route("/own", post(add_own).layer(DefaultBodyLimit::max(256 * 1024)))
        .route("/own/{source}/{name}", delete(remove_own))
        .route("/loaded", delete(unload))
        .route("/loaded/{engine}", get(loaded))
        .route("/chat", post(chat::chat).layer(DefaultBodyLimit::max(chat::LONGEST)))
        .merge(phones::for_owner())
        .merge(desk::for_owner())
        .fallback(|| async { StatusCode::NOT_FOUND })
        // Model files are gigabytes.
        .layer(DefaultBodyLimit::disable())
        .with_state(gateway)
}

/// A refusal the app can explain: a short name, never a detail from inside.
struct Refusal(StatusCode, &'static str);

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "problem": self.1 }))).into_response()
    }
}

impl From<ollama::Problem> for Refusal {
    fn from(problem: ollama::Problem) -> Self {
        match problem {
            ollama::Problem::Away => Refusal(StatusCode::BAD_GATEWAY, "engine-away"),
            ollama::Problem::Refused(_) => Refusal(StatusCode::BAD_GATEWAY, "engine-refused"),
        }
    }
}

const UNKNOWN: Refusal = Refusal(StatusCode::NOT_FOUND, "unknown-model");
const BUSY: Refusal = Refusal(StatusCode::CONFLICT, "busy");
const UNUSABLE: Refusal = Refusal(StatusCode::BAD_REQUEST, "unusable-model");
const NOT_GENUINE: Refusal = Refusal(StatusCode::BAD_REQUEST, "not-genuine");

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

/// An installed model. `source` is `list` for one from our list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Installed {
    pub source: String,
    pub name: String,
    pub size: u64,
}

async fn models(State(gateway): Shared) -> Result<Json<Vec<Installed>>, Refusal> {
    Ok(Json(gateway.installed().await?))
}

/// A model that is in memory, ready to answer at once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Loaded {
    pub engine: Engine,
    pub source: String,
    pub name: String,
    /// What it needs in all, and how much of that is on the graphics card.
    pub size: u64,
    pub on_card: u64,
    /// How many tokens it keeps in mind.
    pub context: u64,
}

/// Asking a resting engine would wake it, so the app says which one it means.
async fn loaded(State(gateway): Shared, Path(engine): Path<Engine>) -> Result<Json<Vec<Loaded>>, Refusal> {
    let loaded = match engine {
        Engine::Ollama => gateway.loaded_in_ollama().await?,
        _ => gateway.loaded_in(engine).await?,
    };
    Ok(Json(loaded))
}

impl Gateway {
    async fn installed(&self) -> Result<Vec<Installed>, Refusal> {
        let answer = ollama::ask(&self.ollama, Method::GET, "/api/tags", Body::empty()).await?;
        let installed = answer["models"].as_array().into_iter().flatten().filter_map(|one| {
            let (source, name) = self.our_name_of(one)?;
            Some(Installed {
                source,
                name,
                size: one["size"].as_u64().unwrap_or(0),
            })
        });
        Ok(installed.collect())
    }

    async fn loaded_in_ollama(&self) -> Result<Vec<Loaded>, Refusal> {
        let answer = ollama::ask(&self.ollama, Method::GET, "/api/ps", Body::empty()).await?;
        let loaded = answer["models"].as_array().into_iter().flatten().filter_map(|one| {
            let (source, name) = self.our_name_of(one)?;
            let number = |name: &str| one[name].as_u64().unwrap_or(0);
            Some(Loaded {
                engine: Engine::Ollama,
                source,
                name,
                size: number("size"),
                on_card: number("size_vram"),
                context: number("context_length"),
            })
        });
        Ok(loaded.collect())
    }
}

/// Takes every model out of the memory. They stay installed, and the next question loads one again.
async fn unload(State(gateway): Shared) -> Result<StatusCode, Refusal> {
    // Nobody may be waiting for an answer, or ask for one meanwhile.
    let _all = gateway
        .answering
        .try_acquire_many(chat::TOGETHER as u32)
        .map_err(|_| chat::CHAT_BUSY)?;
    gateway.free(Engine::ALL.into_iter()).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes the file of a model from our list and makes it ready. Every byte has to be right.
async fn add_model(
    State(gateway): Shared,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Result<StatusCode, Refusal> {
    let model = gateway.find(&id)?;
    if length(&headers) != Some(model.size) {
        return Err(NOT_GENUINE);
    }
    let _one = gateway.adding.try_lock().map_err(|_| BUSY)?;
    take_file(&gateway, model.sha256, body).await?;
    let settings = Body::from(settings(model).to_string());
    ollama::ask(&gateway.ollama, Method::POST, "/api/create", settings).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Takes the file of a model that isn't on our list. It has to be what its fingerprint says, and it does nothing until
/// `add_own` names it; Ollama throws unnamed files away when it starts, once they
/// are some hours old.
async fn add_file(
    State(gateway): Shared,
    Path(sha256): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Result<StatusCode, Refusal> {
    if !is_fingerprint(&sha256) || length(&headers).is_none() {
        return Err(NOT_GENUINE);
    }
    let _one = gateway.adding.try_lock().map_err(|_| BUSY)?;
    take_file(&gateway, &sha256, body).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Makes a model out of a file that is already here. The app has asked the user first, because nobody at AIDirectio
/// has looked at this model.
async fn add_own(State(gateway): Shared, Json(own): Json<Own>) -> Result<StatusCode, Refusal> {
    if !own.is_sound() {
        return Err(UNUSABLE);
    }
    let mut settings = json!({
        "model": format!("{}/{}:latest", own_person(own.source), own.name),
        "files": { "model.gguf": format!("sha256:{}", own.sha256) },
        "parameters": own.parameters,
        "stream": false,
    });
    for (name, value) in [
        ("renderer", own.renderer),
        ("parser", own.parser),
        ("template", own.template),
    ] {
        if let Some(value) = value {
            settings[name] = value.into();
        }
    }
    match ollama::ask(
        &gateway.ollama,
        Method::POST,
        "/api/create",
        Body::from(settings.to_string()),
    )
    .await
    {
        // Ollama reads the file now, and refuses if it isn't a model it knows.
        Err(ollama::Problem::Refused(_)) => Err(UNUSABLE),
        result => Ok(result.map(|_| StatusCode::NO_CONTENT)?),
    }
}

fn length(headers: &HeaderMap) -> Option<u64> {
    headers.get(header::CONTENT_LENGTH)?.to_str().ok()?.parse().ok()
}

/// Passes a file on to Ollama while we take its fingerprint. The last piece is held back until the fingerprint is
/// right. Otherwise the transfer breaks off, and Ollama throws away what it has; a complete wrong file it would keep.
async fn take_file(gateway: &Gateway, sha256: &str, body: Body) -> Result<(), Refusal> {
    let blob = format!("/api/blobs/sha256:{sha256}");
    // Left from an earlier try. Ollama checked it when it arrived.
    let known = ollama::ask(&gateway.ollama, Method::HEAD, &blob, Body::empty())
        .await
        .is_ok();
    let genuine = Arc::new(AtomicBool::new(false));
    let checked = checked(body, sha256.to_string(), Arc::clone(&genuine));
    let passed = if known {
        let mut parts = pin!(checked);
        while let Some(Ok(_)) = parts.next().await {}
        Ok(Value::Null)
    } else {
        ollama::ask(&gateway.ollama, Method::POST, &blob, Body::from_stream(checked)).await
    };
    if !genuine.load(Ordering::SeqCst) {
        return Err(NOT_GENUINE);
    }
    Ok(passed.map(drop)?)
}

/// The same pieces one step later, and an error instead of the last one if the whole isn't `sha256`.
fn checked(body: Body, sha256: String, genuine: Arc<AtomicBool>) -> impl Stream<Item = io::Result<Bytes>> {
    let start = Some((body.into_data_stream(), None::<Bytes>, Sha256::new()));
    stream::unfold(start, move |state| {
        let (sha256, genuine) = (sha256.clone(), Arc::clone(&genuine));
        async move {
            let (mut parts, mut held, mut hash) = state?;
            loop {
                match parts.next().await {
                    Some(Ok(part)) => {
                        hash.update(&part);
                        if let Some(earlier) = held.replace(part) {
                            return Some((Ok(earlier), Some((parts, held, hash))));
                        }
                    }
                    Some(Err(error)) => return Some((Err(io::Error::other(error)), None)),
                    None => {
                        let found: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
                        if found != sha256 {
                            return Some((Err(io::Error::other("not the expected file")), None));
                        }
                        genuine.store(true, Ordering::SeqCst);
                        return held.map(|last| (Ok(last), None));
                    }
                }
            }
        }
    })
}

async fn remove_model(State(gateway): Shared, Path(id): Path<String>) -> Result<StatusCode, Refusal> {
    remove(&gateway, engine_name(gateway.find(&id)?)).await
}

async fn remove_own(
    State(gateway): Shared,
    Path((source, name)): Path<(Source, String)>,
) -> Result<StatusCode, Refusal> {
    if !is_name(&name) {
        return Err(UNKNOWN);
    }
    remove(&gateway, format!("{}/{name}:latest", own_person(source))).await
}

async fn remove(gateway: &Gateway, name: String) -> Result<StatusCode, Refusal> {
    gateway.forget().await;
    let name = Body::from(json!({ "model": name }).to_string());
    match ollama::ask(&gateway.ollama, Method::DELETE, "/api/delete", name).await {
        // Gone already is as good.
        Ok(_) | Err(ollama::Problem::Refused(StatusCode::NOT_FOUND)) => Ok(StatusCode::NO_CONTENT),
        Err(problem) => Err(problem.into()),
    }
}

/// Models from elsewhere never share a name with one from our list.
fn own_person(source: Source) -> String {
    format!("own-{}", source.word())
}

/// The model's name inside Ollama.
fn engine_name(model: &Model) -> String {
    format!("aidirectio/{}:latest", model.id)
}

fn settings(model: &Model) -> Value {
    let mut settings = json!({
        "model": engine_name(model),
        "files": { "model.gguf": format!("sha256:{}", model.sha256) },
        "parameters": serde_json::from_str::<Value>(model.parameters).expect("tested in the models crate"),
        "stream": false,
    });
    for (name, value) in [
        ("renderer", model.renderer),
        ("parser", model.parser),
        ("template", model.template),
    ] {
        if let Some(value) = value {
            settings[name] = value.into();
        }
    }
    settings
}

#[cfg(test)]
mod tests;
