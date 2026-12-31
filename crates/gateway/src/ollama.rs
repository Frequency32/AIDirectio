//! Talks to Ollama through its private socket file, and to the other engines once their runner has made way.

use std::path::Path;

use axum::body::{Body, Bytes};
use http_body_util::{BodyExt, Limited};
use hyper::{Method, Request, StatusCode, body::Incoming, client::conn::http1};
use hyper_util::rt::TokioIo;
use serde_json::Value;
use tokio::{net::UnixStream, task::JoinHandle};

/// Answers are short here; anything longer is a mistake.
const LONGEST_ANSWER: usize = 4 * 1024 * 1024;

#[derive(Debug)]
pub enum Problem {
    /// Ollama can't be reached or stopped answering.
    Away,
    /// Ollama refused.
    Refused(StatusCode),
}

/// Sends one request and returns the answer as JSON (`null` if it is empty).
pub async fn ask(socket: &Path, method: Method, path: &str, body: Body) -> Result<Value, Problem> {
    let stream = UnixStream::connect(socket).await.map_err(|_| Problem::Away)?;
    ask_on(stream, method, path, body).await
}

pub async fn ask_on(stream: UnixStream, method: Method, path: &str, body: Body) -> Result<Value, Problem> {
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream))
        .await
        .map_err(|_| Problem::Away)?;
    let connection = tokio::spawn(connection);
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("host", "localhost")
        .header("content-type", "application/json")
        .body(body);
    let result = async {
        let response = sender
            .send_request(request.expect("a valid request"))
            .await
            .map_err(|_| Problem::Away)?;
        let status = response.status();
        let bytes: Bytes = Limited::new(response.into_body(), LONGEST_ANSWER)
            .collect()
            .await
            .map_err(|_| Problem::Away)?
            .to_bytes();
        if !status.is_success() {
            return Err(Problem::Refused(status));
        }
        Ok(serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }
    .await;
    connection.abort();
    result
}

/// Ends the connection when the answer is no longer wanted; Ollama then stops working on it.
struct Connected(JoinHandle<hyper::Result<()>>);

impl Drop for Connected {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// An answer that arrives line by line, each line in JSON.
pub struct Lines {
    body: Incoming,
    waiting: Vec<u8>,
    _connected: Connected,
}

impl Lines {
    /// `None` at the end, and if the connection breaks or a line makes no sense.
    pub async fn next(&mut self) -> Option<Value> {
        serde_json::from_slice(&self.next_line().await?).ok()
    }

    pub async fn next_line(&mut self) -> Option<Vec<u8>> {
        loop {
            if let Some(end) = self.waiting.iter().position(|byte| *byte == b'\n') {
                return Some(self.waiting.drain(..=end).collect());
            }
            if self.waiting.len() > LONGEST_ANSWER {
                return None;
            }
            if let Ok(data) = self.body.frame().await?.ok()?.into_data() {
                self.waiting.extend_from_slice(&data);
            }
        }
    }
}

/// Sends one request and returns once the answer begins.
pub async fn lines(socket: &Path, path: &str, body: Body) -> Result<Lines, Problem> {
    let stream = UnixStream::connect(socket).await.map_err(|_| Problem::Away)?;
    lines_on(stream, path, body).await
}

pub async fn lines_on(stream: UnixStream, path: &str, body: Body) -> Result<Lines, Problem> {
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream))
        .await
        .map_err(|_| Problem::Away)?;
    let connected = Connected(tokio::spawn(connection));
    let request = Request::post(path)
        .header("host", "localhost")
        .header("content-type", "application/json")
        .body(body);
    let response = sender
        .send_request(request.expect("a valid request"))
        .await
        .map_err(|_| Problem::Away)?;
    if !response.status().is_success() {
        return Err(Problem::Refused(response.status()));
    }
    Ok(Lines {
        body: response.into_body(),
        waiting: vec![],
        _connected: connected,
    })
}
