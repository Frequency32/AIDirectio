mod chat;
mod engines;

use std::sync::Mutex;

use super::*;
use axum::{body::to_bytes, extract::Request};
use tower::ServiceExt;

static TINY: &[Model] = &[Model {
    id: "tiny",
    name: "Tiny",
    maker: "",
    license: "",
    good_for: "",
    library: "",
    size: 11,
    sha256: "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9",
    renderer: Some("qwen3.5"),
    parser: None,
    template: Some("{{ .Prompt }}"),
    parameters: r#"{"num_ctx":8192}"#,
    card_mib: None,
    shares_well: false,
}];

fn router_for(ollama: PathBuf, engines: PathBuf, offered: &'static [Model]) -> Router {
    for_owner(gateway_for(
        ollama,
        engines,
        offered,
        phones::Phones::new(None).unwrap(),
    ))
}

type Seen = Arc<Mutex<Vec<(String, String)>>>;

/// A stand-in for Ollama that writes down what it is asked. `has_file`: it already has the model's file.
fn stand_in(name: &str, has_file: bool) -> (PathBuf, Seen) {
    let path = std::env::temp_dir().join(format!("aidirectio-gateway-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let seen = Seen::default();
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    let app = Router::new().fallback({
        let seen = Arc::clone(&seen);
        move |request: Request| async move {
            let what = format!("{} {}", request.method(), request.uri());
            let body = to_bytes(request.into_body(), 1000).await.unwrap_or_default();
            seen.lock()
                .unwrap()
                .push((what.clone(), String::from_utf8_lossy(&body).into_owned()));
            match what.as_str() {
                what if what.starts_with("HEAD") && !has_file => StatusCode::NOT_FOUND.into_response(),
                "GET /api/tags" => {
                    let names = [
                        "aidirectio/tiny:latest",
                        "aidirectio/old:latest",
                        "someone/else:latest",
                        "own-file/mine:latest",
                    ]
                    .map(|name| json!({ "name": name, "size": 7 }));
                    Json(json!({ "models": names })).into_response()
                }
                _ => StatusCode::OK.into_response(),
            }
        }
    });
    tokio::spawn(async move { axum::serve(listener, app).await });
    (path, seen)
}

async fn send(ollama: &std::path::Path, method: &str, path: &str, body: &'static str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .header("content-length", body.len());
    let app = router_for(ollama.into(), "/nonexistent".into(), TINY);
    let response = app.oneshot(request.body(Body::from(body)).unwrap()).await.unwrap();
    let status = response.status();
    (
        status,
        serde_json::from_slice(&to_bytes(response.into_body(), 1000).await.unwrap()).unwrap_or(Value::Null),
    )
}

fn asked(seen: &Seen) -> Vec<String> {
    seen.lock().unwrap().iter().map(|(what, _)| what.clone()).collect()
}

#[tokio::test]
async fn adds_a_genuine_model_with_our_settings() {
    let (ollama, seen) = stand_in("genuine", false);
    assert_eq!(
        send(&ollama, "PUT", "/models/tiny", "hello world").await.0,
        StatusCode::NO_CONTENT
    );
    let blob = format!("/api/blobs/sha256:{}", TINY[0].sha256);
    assert_eq!(
        asked(&seen),
        [
            format!("HEAD {blob}"),
            format!("POST {blob}"),
            "POST /api/create".into()
        ]
    );
    let seen = seen.lock().unwrap();
    assert_eq!(seen[1].1, "hello world");
    let settings: Value = serde_json::from_str(&seen[2].1).unwrap();
    assert_eq!(settings["model"], "aidirectio/tiny:latest");
    assert_eq!(
        (&settings["renderer"], &settings["parameters"]["num_ctx"]),
        (&json!("qwen3.5"), &json!(8192))
    );
}

#[tokio::test]
async fn a_changed_file_never_becomes_a_model() {
    // Even if Ollama itself would take it.
    for has_file in [false, true] {
        let (ollama, seen) = stand_in(&format!("changed-{has_file}"), has_file);
        let (status, answer) = send(&ollama, "PUT", "/models/tiny", "hello w0rld").await;
        assert_eq!(
            (status, &answer["problem"]),
            (StatusCode::BAD_REQUEST, &json!("not-genuine"))
        );
        assert!(!asked(&seen).contains(&"POST /api/create".into()));
        // Ollama never got it completely.
        assert!(seen.lock().unwrap().iter().all(|(_, body)| body.is_empty()));
    }
}

#[tokio::test]
async fn a_file_of_the_wrong_size_does_not_even_reach_ollama() {
    let (ollama, seen) = stand_in("size", false);
    for body in ["", "hello", "hello world and more"] {
        assert_eq!(
            send(&ollama, "PUT", "/models/tiny", body).await.1["problem"],
            "not-genuine"
        );
    }
    assert!(asked(&seen).is_empty());
}

#[tokio::test]
async fn lists_and_removes_only_our_models() {
    let (ollama, seen) = stand_in("list", false);
    assert_eq!(
        send(&ollama, "GET", "/models", "").await.1,
        json!([
            {"source": "list", "name": "tiny", "size": 7},
            {"source": "file", "name": "mine", "size": 7},
        ])
    );
    assert_eq!(
        send(&ollama, "DELETE", "/models/tiny", "").await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        seen.lock().unwrap().last().unwrap().1,
        r#"{"model":"aidirectio/tiny:latest"}"#
    );
    for method in ["PUT", "DELETE"] {
        assert_eq!(
            send(&ollama, method, "/models/other", "").await.1["problem"],
            "unknown-model"
        );
    }
}

#[tokio::test]
async fn ollamas_own_routes_are_not_passed_on() {
    let (ollama, seen) = stand_in("routes", false);
    for path in [
        "/",
        "/api/tags",
        "/api/generate",
        "/api/pull",
        "/v1/models",
        "/v1/chat/completions",
        "/models/../api/tags",
    ] {
        for method in ["GET", "POST"] {
            let status = send(&ollama, method, path, "").await.0;
            assert!(
                [StatusCode::NOT_FOUND, StatusCode::METHOD_NOT_ALLOWED].contains(&status),
                "{method} {path}: {status}"
            );
        }
    }
    assert!(asked(&seen).is_empty());
}

#[tokio::test]
async fn the_apps_side_and_ours_understand_each_other() {
    let (ollama, seen) = stand_in("client", false);
    let path = std::env::temp_dir().join(format!("aidirectio-gateway-{}-door", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    tokio::spawn(async move { axum::serve(listener, router_for(ollama, "/nonexistent".into(), TINY)).await });
    let door = path.clone();
    let work = move || {
        let mut told = 0;
        let mut add = |content: &[u8]| client::add(&door, "tiny", content.len() as u64, content, |sent| told = sent);
        assert_eq!(add(b"hello w0rld"), Err("not-genuine".into()));
        assert_eq!(add(b"hello"), Err("not-genuine".into()));
        assert_eq!(add(b"hello world"), Ok(()));
        assert_eq!(told, 11);
        assert_eq!(client::installed(&door).unwrap()[0].name, "tiny");
        assert_eq!(client::remove(&door, "tiny"), Ok(()));
        let own = Own {
            source: Source::HuggingFace,
            name: "mine".into(),
            sha256: TINY[0].sha256.into(),
            renderer: None,
            parser: None,
            template: None,
            parameters: aidirectio_models::own::parameters(&Default::default()),
        };
        assert_eq!(client::add_own(&door, &own, 11, &b"hello world"[..], |_| {}), Ok(()));
        assert_eq!(
            client::add_own(&door, &own, 11, &b"hello w0rld"[..], |_| {}),
            Err("not-genuine".into())
        );
        let odd = Own {
            name: "../x".into(),
            ..own
        };
        assert_eq!(
            client::add_own(&door, &odd, 11, &b"hello world"[..], |_| {}),
            Err("unusable-model".into())
        );
        assert_eq!(client::remove_own(&door, Source::File, "mine"), Ok(()));
        assert_eq!(client::remove(&door, "other"), Err("unknown-model".into()));
        assert_eq!(client::installed("/nonexistent".as_ref()), Err("engine-away".into()));
    };
    tokio::task::spawn_blocking(work).await.unwrap();
    assert!(asked(&seen).contains(&"POST /api/create".into()));
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn says_when_ollama_is_away() {
    let (status, answer) = send("/nonexistent".as_ref(), "GET", "/models", "").await;
    assert_eq!(
        (status, &answer["problem"]),
        (StatusCode::BAD_GATEWAY, &json!("engine-away"))
    );
}

#[tokio::test]
async fn models_from_elsewhere_get_only_harmless_settings() {
    let (ollama, seen) = stand_in("own", true);
    let good = r#"{"source":"file","name":"mine","sha256":"b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9","renderer":null,"parser":null,"template":null,"parameters":{"num_ctx":8192}}"#;
    assert_eq!(send(&ollama, "POST", "/own", good).await.0, StatusCode::NO_CONTENT);
    let created: Value = serde_json::from_str(&seen.lock().unwrap().last().unwrap().1).unwrap();
    assert_eq!(
        (&created["model"], &created["template"]),
        (&json!("own-file/mine:latest"), &Value::Null)
    );
    let before = asked(&seen).len();
    for (from, to) in [
        (r#""mine""#, r#""../aidirectio/tiny""#),
        ("b94d", "../x"),
        (r#""num_ctx""#, r#""num_gpu""#),
        (r#""renderer":null"#, r#""renderer":"a/b""#),
        (r#""source":"file""#, r#""source":"file","system":"x""#),
        (r#""source":"file""#, r#""source":"list""#),
    ] {
        let bad = good.replace(from, to).leak();
        assert!(send(&ollama, "POST", "/own", bad).await.0.is_client_error(), "{bad}");
    }
    let huge = good
        .replace(
            r#""template":null"#,
            &format!(r#""template":"{}""#, "x".repeat(300_000)),
        )
        .leak();
    assert_eq!(
        send(&ollama, "POST", "/own", huge).await.0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    for path in ["/own/list/tiny", "/own/file/A", "/own/file/a%2Fb"] {
        assert!(send(&ollama, "DELETE", path, "").await.0.is_client_error(), "{path}");
    }
    assert_eq!(
        send(&ollama, "PUT", "/files/abc", "hello world").await.1["problem"],
        "not-genuine"
    );
    assert_eq!(asked(&seen).len(), before, "none of these reached Ollama");
}
