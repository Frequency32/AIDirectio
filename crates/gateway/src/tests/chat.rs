use std::{os::unix::net::UnixStream, sync::atomic::AtomicUsize, time::Duration};

use super::*;
use crate::chat::{LONGEST, Message, Piece, Question, Role, TOGETHER};

/// Counts the answers that are being written.
struct Writing(Arc<AtomicUsize>);
impl Drop for Writing {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A stand-in for Ollama. What it does depends on the last message. It refuses "think" for the model "tiny".
pub(super) fn talker(name: &str) -> (PathBuf, Arc<AtomicUsize>, Arc<Mutex<Vec<Value>>>) {
    let writing = Arc::new(AtomicUsize::new(0));
    let asked = Arc::new(Mutex::new(vec![]));
    let app = Router::new().route(
        "/api/chat",
        post({
            let (writing, asked) = (Arc::clone(&writing), Arc::clone(&asked));
            move |Json(question): Json<Value>| async move {
                asked.lock().unwrap().push(question.clone());
                if question["model"] == "own-file/gone:latest" {
                    return StatusCode::NOT_FOUND.into_response();
                }
                if question["model"] == "aidirectio/tiny:latest" && question["think"] == true {
                    return StatusCode::BAD_REQUEST.into_response();
                }
                // "wide" fits only shortened, and "full" gets too long on the way.
                let last = question["messages"].as_array().unwrap().last().unwrap()["content"].clone();
                if last == "wide" && question["truncate"] == false {
                    return StatusCode::BAD_REQUEST.into_response();
                }
                let used = if last == "full" { 90 } else { 9 };
                let text = |text: &str| format!("{}\n", json!({"message": {"content": text}, "done": false}));
                let end = |reason: &str| {
                    format!(
                        "{}\n",
                        json!({"message": {"content": ""}, "done": true, "done_reason": reason, "prompt_eval_count": used, "eval_count": 20, "eval_duration": 500_000_000})
                    )
                };
                let parts = match question["messages"].as_array().unwrap().last().unwrap()["content"].as_str() {
                    Some("forever") => {
                        writing.fetch_add(1, Ordering::SeqCst);
                        let writing = Writing(writing);
                        let word = text("la ");
                        let words = stream::unfold(writing, move |writing| {
                            let word = word.clone();
                            async move {
                                tokio::time::sleep(Duration::from_millis(5)).await;
                                Some((Ok::<_, io::Error>(word), writing))
                            }
                        });
                        return Body::from_stream(words).into_response();
                    }
                    Some("crash") => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                    Some("break") => vec![text("Hel")],
                    Some("error") => vec![text("Hel"), "{\"error\":\"secret details\"}\n".into()],
                    Some("long") => vec![text("Hel"), end("length")],
                    _ => {
                        let thought = format!("{}\n", json!({"message": {"content": "", "thinking": "Hm"}}));
                        // Lines don't arrive neatly.
                        let all = thought + &text("Hello\n<b>") + &text("é") + &end("stop");
                        let (one, two) = all.as_bytes().split_at(all.len() / 2);
                        let two = [Ok::<_, io::Error>(one.to_vec()), Ok(two.to_vec())];
                        return Body::from_stream(stream::iter(two)).into_response();
                    }
                };
                parts.concat().into_response() } }), )
    .route(
        "/api/ps",
        get({
            let asked = Arc::clone(&asked);
            // Freed models are gone the next time.
            move || async move {
                let freed = asked.lock().unwrap().iter().any(|one| one["keep_alive"] == 0);
                let mine = json!({"name": "own-file/mine:latest", "size": 8, "size_vram": 6, "context_length": 100});
                let other = json!({"name": "someone/else:latest"});
                Json(json!({"models": if freed { vec![other] } else { vec![mine, other] }}))
            }
        }),
    )
    .route(
        "/api/show",
        post(|Json(question): Json<Value>| async move {
            if question["model"] == "own-file/gone:latest" {
                return StatusCode::NOT_FOUND.into_response();
            }
            let sha256 = if question["model"] == "own-file/bare:latest" { "b" } else { "a" }.repeat(64);
            Json(json!({
                "modelfile": format!("FROM /models/blobs/sha256-{sha256}\n"),
                "parameters": "num_ctx 1000\ntemperature 0.5\nrepeat_penalty 1.1",
            }))
            .into_response()
        }),
    )
    .route("/api/generate", post({
        let asked = Arc::clone(&asked);
        move |question: String| async move { asked.lock().unwrap().push(serde_json::from_str(&question).unwrap()); }
    }));
    (serve(&format!("talker-{name}"), app), writing, asked)
}

pub(super) fn serve(name: &str, app: Router) -> PathBuf {
    let path = std::env::temp_dir().join(format!("aidirectio-gateway-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });
    path
}

pub(super) fn done(cut_off: bool, shortened: bool) -> Result<Piece, String> {
    Ok(Piece::Done {
        cut_off,
        shortened,
        tokens: 20,
        millis: 500,
    })
}

pub(super) fn question(source: &str, name: &str, text: &str) -> Question {
    Question {
        engine: Engine::Ollama,
        source: source.into(),
        name: name.into(),
        think: true,
        options: Default::default(),
        messages: vec![Message {
            role: Role::User,
            content: text.into(),
        }],
    }
}

/// Asks the way the app does.
pub(super) fn say(door: &std::path::Path, question: &Question) -> (Vec<Piece>, Result<Piece, String>) {
    let mut pieces = vec![];
    let result = client::chat(door, question, |_| {}, |piece| pieces.push(piece));
    (pieces, result)
}

#[tokio::test]
async fn an_answer_comes_back_piece_by_piece() {
    let (ollama, _, asked) = talker("answer");
    let door = serve("answer-door", router_for(ollama, "/nonexistent".into(), TINY));
    let work = move || {
        let (pieces, result) = say(&door, &question("list", "tiny", "hi"));
        assert_eq!(result, done(false, false));
        assert_eq!(
            pieces,
            [
                Piece::Thinking("Hm".into()),
                Piece::Text("Hello\n<b>".into()),
                Piece::Text("é".into())
            ]
        );
        // This model can't think, so it was asked again without.
        let tries: Vec<Value> = std::mem::take(&mut *asked.lock().unwrap());
        let how = |one: &Value| (one["think"].clone(), one["truncate"].clone());
        assert_eq!(
            tries.iter().map(how).collect::<Vec<_>>(),
            [
                (json!(true), json!(false)),
                (json!(true), json!(true)),
                (Value::Null, json!(false))
            ]
        );
        assert_eq!(tries[2]["messages"], json!([{"role": "user", "content": "hi"}]));
        assert_eq!(tries[2]["options"]["num_predict"], 8192);
        // The app learns when the start of a chat is no longer seen.
        for (text, shortened) in [("wide", true), ("full", true), ("hi", false)] {
            assert_eq!(
                say(&door, &question("file", "mine", text)).1,
                done(false, shortened),
                "{text}"
            );
        }

        let half = vec![Piece::Text("Hel".into())];
        for (text, result) in [
            ("long", done(true, false)),
            ("break", Err("answer-broke".to_string())),
            ("error", Err("answer-broke".into())),
        ] {
            assert_eq!(
                say(&door, &question("file", "mine", text)),
                (half.clone(), result),
                "{text}"
            );
        }
        for (question, problem) in [
            (question("file", "mine", "crash"), "model-not-starting"),
            (question("file", "gone", "hi"), "unknown-model"),
            (question("list", "other", "hi"), "unknown-model"),
            (question("file", "../aidirectio/tiny", "hi"), "unknown-model"),
            (question("someone", "else", "hi"), "unknown-model"),
        ] {
            assert_eq!(say(&door, &question), (vec![], Err(problem.into())));
        }
        let mut answered = question("list", "tiny", "hi");
        answered.messages[0].role = Role::Assistant;
        assert_eq!(say(&door, &answered).1, Err("nothing-to-answer".into()));
        let far = "/nonexistent".as_ref();
        assert_eq!(say(far, &question("list", "tiny", "hi")).1, Err("engine-away".into()));
    };
    tokio::task::spawn_blocking(work).await.unwrap();
}

#[tokio::test]
async fn leaving_stops_the_model_and_frees_the_place() {
    let (ollama, writing, _) = talker("stop");
    let door = serve("stop-door", router_for(ollama, "/nonexistent".into(), TINY));
    let work = move || {
        let until = |wanted: usize| {
            for _ in 0..400 {
                if writing.load(Ordering::SeqCst) == wanted {
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("still {} answers, not {wanted}", writing.load(Ordering::SeqCst));
        };
        let forever = question("file", "mine", "forever");
        let mut connections: Vec<UnixStream> = vec![];
        let mut talks = vec![];
        for number in 1..=TOGETHER {
            let (send, receive) = std::sync::mpsc::channel();
            let (door, forever) = (door.clone(), forever.clone());
            talks.push(std::thread::spawn(move || {
                client::chat(&door, &forever, |stream| send.send(stream).unwrap(), |_| {})
            }));
            connections.push(receive.recv().unwrap());
            until(number);
        }
        assert_eq!(say(&door, &forever).1, Err("chat-busy".into()));
        assert_eq!(client::unload(&door), Err("chat-busy".into()));
        for connection in connections {
            connection.shutdown(std::net::Shutdown::Both).unwrap();
        }
        for talk in talks {
            assert_eq!(talk.join().unwrap(), Err("answer-broke".into()));
        }
        until(0);
        assert_eq!(say(&door, &question("file", "mine", "hi")).1, done(false, false));
    };
    tokio::task::spawn_blocking(work).await.unwrap();
}

#[tokio::test]
async fn shows_and_unloads_what_is_in_memory() {
    let (ollama, _, asked) = talker("memory");
    let door = serve("memory-door", router_for(ollama, "/nonexistent".into(), TINY));
    let work = move || {
        let loaded = client::loaded(&door, Engine::Ollama).unwrap();
        assert_eq!(loaded.len(), 1, "only ours");
        assert_eq!((loaded[0].source.as_str(), loaded[0].name.as_str()), ("file", "mine"));
        assert_eq!((loaded[0].size, loaded[0].on_card, loaded[0].context), (8, 6, 100));
        assert_eq!(client::unload(&door), Ok(()));
        let asked = asked.lock().unwrap();
        assert_eq!(
            *asked,
            [json!({"model": "own-file/mine:latest", "keep_alive": 0, "stream": false})]
        );
    };
    tokio::task::spawn_blocking(work).await.unwrap();
}

#[tokio::test]
async fn a_question_can_only_be_a_question() {
    let (ollama, _, asked) = talker("strict");
    let good = r#"{"engine":"ollama","source":"list","name":"tiny","think":false,"messages":[{"role":"user","content":"hi"}]}"#;
    assert_eq!(send(&ollama, "POST", "/chat", good).await.0, StatusCode::OK);
    let before = asked.lock().unwrap().len();
    for (from, to) in [
        (r#""role":"user""#, r#""role":"system""#),
        (r#""engine":"ollama""#, r#""engine":"../ollama""#),
        (r#""think":false"#, r#""think":false,"options":{"num_gpu":0}"#),
        (r#""content":"hi""#, r#""content":"hi","images":["x"]"#),
        (r#"[{"role":"user","content":"hi"}]"#, "[]"),
    ] {
        let bad = good.replace(from, to).leak();
        assert!(send(&ollama, "POST", "/chat", bad).await.0.is_client_error(), "{bad}");
    }
    let long = good.replace("hi", &"x".repeat(LONGEST)).leak();
    assert_eq!(
        send(&ollama, "POST", "/chat", long).await.0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert_eq!(asked.lock().unwrap().len(), before);
}
