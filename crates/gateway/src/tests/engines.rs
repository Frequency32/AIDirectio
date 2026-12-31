use std::time::Duration;

use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
};

use super::{
    chat::{done, question, say, serve, talker},
    *,
};
use crate::chat::{Message, Piece, Question, Role};

type Heard = Arc<Mutex<Vec<String>>>;

/// A stand-in for an engine with its runner. Every byte of a text counts as one token.
fn engine(folder: &std::path::Path, engine: Engine) -> Heard {
    std::fs::create_dir_all(folder).unwrap();
    let path = folder.join(format!("{}.sock", engine.id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(path).unwrap();
    let heard = Heard::default();
    let all = Arc::clone(&heard);
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let heard = Arc::clone(&all);
            tokio::spawn(async move { answer(stream, heard).await });
        }
    });
    heard
}

async fn answer(stream: UnixStream, heard: Heard) -> Option<()> {
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    stream.read_line(&mut line).await.ok()?;
    heard.lock().unwrap().push(line.trim().into());
    let reply = match line.trim().split(' ').next()? {
        "state" => "loaded aaa 1000 file/mine 9 7\n",
        "stop" => "ok\n",
        "use" if line.contains(&"b".repeat(64)) => "no-template\n",
        _ => "ready\n",
    };
    stream.get_mut().write_all(reply.as_bytes()).await.ok()?;
    if reply != "ready\n" {
        return None;
    }
    let (mut path, mut length) = (String::new(), 0);
    stream.read_line(&mut path).await.ok()?;
    loop {
        let mut line = String::new();
        stream.read_line(&mut line).await.ok()?;
        if let Some(size) = line.to_lowercase().strip_prefix("content-length:") {
            length = size.trim().parse().ok()?;
        }
        if line.trim().is_empty() {
            break;
        }
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).await.ok()?;
    let body: Value = serde_json::from_slice(&body).ok()?;
    let path = path.split(' ').nth(1)?.to_string();
    let reply = match path.as_str() {
        "/tokenize" => json!({ "tokens": vec![1; body["content"].as_str()?.len()] }).to_string(),
        "/api/extra/tokencount" => json!({ "value": body["prompt"].as_str()?.len() }).to_string(),
        _ => {
            heard.lock().unwrap().push(body.to_string());
            let piece = |name: &str, text: &str| {
                let data = json!({"choices": [{"finish_reason": null, "delta": {name: text}}]});
                format!("event: message\ndata: {data}\n\n")
            };
            let end = |reason: &str| {
                let last = json!({"choices": [{"finish_reason": reason, "delta": {}}]});
                let usage = json!({"choices": [], "usage": {"completion_tokens": 20}});
                format!("data: {last}\n\ndata: {usage}\n\ndata: [DONE]\n\n")
            };
            match body["messages"].as_array()?.last()?["content"].as_str()? {
                "break" => piece("content", "Hel"),
                "error" => piece("content", "Hel") + "data: {\"error\": \"secret details\"}\n\n",
                "long" => piece("content", "Hel") + &end("length"),
                _ => {
                    piece("reasoning_content", "Hm")
                        + &piece("content", "\n\n")
                        + &piece("content", "\nHello")
                        + &piece("content", "\n<b>")
                        + &end("stop")
                }
            }
        }
    };
    let head = "HTTP/1.1 200 OK\r\nconnection: close\r\n";
    let reply = format!("{head}content-length: {}\r\n\r\n{reply}", reply.len());
    stream.get_mut().write_all(reply.as_bytes()).await.ok()
}

fn with(engine: Engine, question: Question) -> Question {
    Question { engine, ..question }
}

fn place(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("aidirectio-engines-{}-{name}", std::process::id()))
}

/// The time an answer took is measured, so it is left out here.
fn plain(result: Result<Piece, String>) -> Result<Piece, String> {
    result.map(|piece| match piece {
        Piece::Done {
            cut_off,
            shortened,
            tokens,
            ..
        } => Piece::Done {
            cut_off,
            shortened,
            tokens,
            millis: 500,
        },
        other => other,
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_other_engines_answer_the_same_way() {
    for one in [Engine::LlamaCpp, Engine::KoboldCpp] {
        let folder = place(one.id());
        let heard = engine(&folder, one);
        let (ollama, _, _) = talker(&format!("with-{}", one.id()));
        let door = serve(&format!("door-{}", one.id()), router_for(ollama, folder.clone(), TINY));
        let work = move || {
            let ask = |text: &str| {
                let (pieces, result) = say(&door, &with(one, question("file", "mine", text)));
                (pieces, plain(result))
            };
            let whole = ["Hello", "\n<b>"].map(|text| Piece::Text(text.into()));
            let whole = [vec![Piece::Thinking("Hm".into())], whole.to_vec()].concat();
            assert_eq!(ask("hi"), (whole, done(false, false)));
            let heard = heard.lock().unwrap().clone();
            assert_eq!(heard[0], format!("use {} 1000 file/mine", "a".repeat(64)));
            let asked: Value = serde_json::from_str(heard.last().unwrap()).unwrap();
            assert_eq!(asked["messages"], json!([{"role": "user", "content": "hi"}]));
            assert_eq!(asked["chat_template_kwargs"]["enable_thinking"], true);
            assert_eq!(
                (&asked["temperature"], &asked["rep_pen"], &asked["num_ctx"]),
                (&json!(0.5), &json!(1.1), &Value::Null)
            );
            assert_eq!(asked["max_tokens"], 1000 - 2 - 48, "no more than fits");
            let half = vec![Piece::Text("Hel".into())];
            assert_eq!(ask("long"), (half.clone(), done(true, false)));
            assert_eq!(ask("break"), (half.clone(), Err("answer-broke".into())));
            assert_eq!(ask("error"), (half, Err("answer-broke".into())));
            for (name, problem) in [
                ("bare", "only-ollama"),
                ("gone", "unknown-model"),
                ("../x", "unknown-model"),
            ] {
                let result = say(&door, &with(one, question("file", name, "hi")));
                assert_eq!(result, (vec![], Err(problem.into())));
            }
        };
        tokio::task::spawn_blocking(work).await.unwrap();
        std::fs::remove_dir_all(folder).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_chat_loses_its_start_and_says_so() {
    let folder = place("long");
    let heard = engine(&folder, Engine::KoboldCpp);
    let (ollama, _, _) = talker("long");
    let door = serve("door-long", router_for(ollama, folder.clone(), TINY));
    let work = move || {
        let mut long = with(Engine::KoboldCpp, question("file", "mine", "hi"));
        let message = |role, size| Message {
            role,
            content: "x".repeat(size),
        };
        long.messages = vec![
            message(Role::User, 400),
            message(Role::Assistant, 300),
            message(Role::User, 200),
            message(Role::Assistant, 100),
            message(Role::User, 50),
        ];
        assert_eq!(plain(say(&door, &long).1), done(false, true));
        let asked: Value = serde_json::from_str(heard.lock().unwrap().last().unwrap()).unwrap();
        let sizes = asked["messages"].as_array().unwrap().iter();
        let sizes: Vec<_> = sizes.map(|one| one["content"].as_str().unwrap().len()).collect();
        assert_eq!(sizes, [200, 100, 50], "it begins with a question");
        // One long question may use more of the room, but not all of it.
        long.messages = vec![message(Role::User, 690)];
        assert_eq!(plain(say(&door, &long).1), done(false, false));
        long.messages = vec![message(Role::User, 900)];
        assert_eq!(say(&door, &long).1, Err("message-too-long".into()));
    };
    tokio::task::spawn_blocking(work).await.unwrap();
    std::fs::remove_dir_all(folder).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn only_one_engine_has_a_model_in_memory() {
    let folder = place("switch");
    let (llama, kobold) = (engine(&folder, Engine::LlamaCpp), engine(&folder, Engine::KoboldCpp));
    let (ollama, writing, asked) = talker("switch");
    let door = serve("door-switch", router_for(ollama, folder.clone(), TINY));
    let work = move || {
        let count = |heard: &Heard| heard.lock().unwrap().iter().filter(|one| *one == "stop").count();
        let ask = |engine, text| say(&door, &with(engine, question("file", "mine", text))).1.is_ok();
        assert!(ask(Engine::LlamaCpp, "hi"));
        assert_eq!((count(&llama), count(&kobold)), (0, 1));
        let freed = asked.lock().unwrap().iter().any(|one| one["keep_alive"] == 0);
        assert!(freed, "Ollama had to make room");
        assert!(ask(Engine::LlamaCpp, "hi"));
        assert_eq!((count(&llama), count(&kobold)), (0, 1), "nothing to change");
        assert!(ask(Engine::Ollama, "hi"));
        assert_eq!((count(&llama), count(&kobold)), (1, 2));

        // While Ollama writes, no other engine may push it out.
        let (send, receive) = std::sync::mpsc::channel();
        let forever = question("file", "mine", "forever");
        let far = door.clone();
        let talk = std::thread::spawn(move || client::chat(&far, &forever, |one| send.send(one).unwrap(), |_| {}));
        let connection = receive.recv().unwrap();
        while writing.load(Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        let other = with(Engine::KoboldCpp, question("file", "mine", "hi"));
        assert_eq!(say(&door, &other).1, Err("chat-busy".into()));
        connection.shutdown(std::net::Shutdown::Both).unwrap();
        let _ = talk.join();

        let loaded = client::loaded(&door, Engine::KoboldCpp).unwrap();
        let one = &loaded[0];
        assert_eq!(
            (one.engine, one.source.as_str(), one.name.as_str()),
            (Engine::KoboldCpp, "file", "mine")
        );
        assert_eq!((one.size, one.on_card, one.context), (9, 7, 1000));
    };
    tokio::task::spawn_blocking(work).await.unwrap();
    std::fs::remove_dir_all(folder).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_options_reach_the_engine() {
    let folder = place("options");
    let heard = engine(&folder, Engine::KoboldCpp);
    let (ollama, _, asked) = talker("options");
    let door = serve("door-options", router_for(ollama, folder, TINY));
    let work = move || {
        let ask = |engine, options: Value| {
            let options = serde_json::from_value(options).unwrap();
            let one = question("file", "mine", "hi");
            say(&door, &Question { engine, options, ..one }).1
        };
        let some = json!({ "context": "2048", "gpu-layers": 7, "temperature": 0.2, "repeat-penalty": 1.2, "answer-tokens": 99 });
        assert!(ask(Engine::KoboldCpp, some.clone()).is_ok());
        let heard = heard.lock().unwrap().clone();
        assert_eq!(heard[0], format!("use {} 2048 file/mine gpu-layers=7", "a".repeat(64)));
        let body: Value = serde_json::from_str(heard.last().unwrap()).unwrap();
        assert_eq!((&body["temperature"], &body["max_tokens"]), (&json!(0.2), &json!(99)));
        assert_eq!(body["rep_pen"], 1.2);
        assert!(ask(Engine::Ollama, some).is_ok());
        let last = asked.lock().unwrap().last().unwrap()["options"].clone();
        assert_eq!(
            (&last["num_gpu"], &last["num_ctx"], &last["num_predict"]),
            (&json!(7), &json!(2048), &json!(99))
        );
        assert_eq!(ask(Engine::Ollama, json!({ "host": "x" })), Err("bad-option".into()));
    };
    tokio::task::spawn_blocking(work).await.unwrap();
}
