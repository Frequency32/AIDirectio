use axum::body::to_bytes;
use p256::ecdsa::{SigningKey, signature::Signer};
use tower::ServiceExt;

use super::*;

struct Home {
    owner: Router,
    devices: Router,
    gateway: Arc<Gateway>,
}

fn home(folder: Option<PathBuf>) -> Home {
    home_with(folder, "/nowhere/ollama.sock".into())
}

fn home_with(folder: Option<PathBuf>, ollama: PathBuf) -> Home {
    let phones = Phones::new(folder).unwrap();
    let gateway = crate::gateway_for(ollama, "/nowhere".into(), &[], phones);
    Home {
        owner: crate::for_owner(Arc::clone(&gateway)),
        devices: for_devices(Arc::clone(&gateway)),
        gateway,
    }
}

async fn call(router: &Router, method: &str, path: &str, cookie: &str, body: Value) -> (StatusCode, Value, HeaderMap) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .header("x-aidirectio", "1")
        .header("cookie", cookie);
    let answer = router
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let (parts, body) = answer.into_parts();
    let body = to_bytes(body, 100_000).await.unwrap();
    (
        parts.status,
        serde_json::from_slice(&body).unwrap_or_default(),
        parts.headers,
    )
}

/// A browser, as far as the gateway can tell.
struct Phone {
    key: SigningKey,
    public: String,
    secret: Vec<u8>,
}

fn encode(bytes: &[u8]) -> String {
    Base64UrlUnpadded::encode_string(bytes)
}

impl Phone {
    fn new(secret: &str, seed: u8) -> Self {
        let key = SigningKey::from_slice(&[seed; 32]).unwrap();
        let public = encode(key.verifying_key().to_sec1_point(false).as_bytes());
        Phone {
            key,
            public,
            secret: Base64UrlUnpadded::decode_vec(secret).unwrap(),
        }
    }

    fn mac(&self, key: &[u8], text: &str) -> Vec<u8> {
        mac(key, text).finalize().into_bytes().to_vec()
    }

    fn asking(&self) -> Value {
        let text = format!("aidirectio pair\n{}\nPhone", self.public);
        json!({ "key": self.public, "name": "Phone", "proof": encode(&self.mac(&self.secret, &text)) })
    }

    fn second(&self) -> Vec<u8> {
        self.mac(&self.secret, &format!("aidirectio device\n{}", self.public))
    }

    fn answer(&self, id: &str, challenge: &str) -> Value {
        self.prove(id, challenge, &format!("aidirectio session\n{challenge}"))
    }

    fn prove(&self, id: &str, challenge: &str, text: &str) -> Value {
        let signature: Signature = self.key.sign(text.as_bytes());
        let second = self.second();
        json!({ "device": id, "challenge": challenge, "signature": encode(&signature.to_bytes()),
            "proof": encode(&self.mac(&second, text)) })
    }
}

async fn begin_at(home: &Home, seed: u8) -> Phone {
    let (_, code, _) = call(&home.owner, "POST", "/pairing", "", json!({})).await;
    Phone::new(code["secret"].as_str().unwrap(), seed)
}

async fn paired(home: &Home, seed: u8) -> (Phone, String) {
    let phone = begin_at(home, seed).await;
    assert_eq!(
        call(&home.devices, "POST", "/api/pair", "", phone.asking()).await.1["waiting"],
        true
    );
    let number = call(&home.owner, "GET", "/pairing", "", json!({})).await.1["number"].clone();
    let path = format!("/pairing/{}", number.as_str().unwrap());
    assert_eq!(call(&home.owner, "PUT", &path, "", json!({})).await.0, 204);
    let id = call(&home.devices, "POST", "/api/pair", "", phone.asking()).await.1["device"].clone();
    (phone, id.as_str().unwrap().into())
}

async fn challenge_from(home: &Home) -> String {
    let (_, one, _) = call(&home.devices, "POST", "/api/challenge", "", json!({})).await;
    one["challenge"].as_str().unwrap().into()
}

async fn signed_in(home: &Home, phone: &Phone, id: &str) -> String {
    let answer = phone.answer(id, &challenge_from(home).await);
    let (status, _, headers) = call(&home.devices, "POST", "/api/session", "", answer).await;
    assert_eq!(status, 204);
    let cookie = headers["set-cookie"].to_str().unwrap();
    assert!(cookie.contains("; Secure; HttpOnly; SameSite=Strict"));
    cookie.split(';').next().unwrap().into()
}

#[tokio::test]
async fn a_device_gets_in_only_after_the_owner_allows_it() {
    let home = home(None);
    assert_eq!(call(&home.devices, "GET", "/api/models", "", json!({})).await.0, 401);
    let phone = begin_at(&home, 7).await;
    let first = phone.asking();
    assert_eq!(
        call(&home.devices, "POST", "/api/pair", "", first.clone()).await.1["waiting"],
        true
    );
    // Not allowed yet, whatever it claims.
    let id = "0011223344556677";
    let answer = phone.answer(id, &challenge_from(&home).await);
    assert_eq!(
        call(&home.devices, "POST", "/api/session", "", answer).await.1["problem"],
        "not-paired"
    );
    // Someone who photographed the code is too late, and a wrong number allows nobody.
    let thief = Phone::new(&encode(&phone.secret), 8);
    assert_eq!(
        call(&home.devices, "POST", "/api/pair", "", thief.asking()).await.1["problem"],
        "code-used"
    );
    let (_, stage, _) = call(&home.owner, "GET", "/pairing", "", json!({})).await;
    let number = stage["number"].as_str().unwrap();
    let wrong = if number == "000000" { "000001" } else { "000000" };
    assert_eq!(
        call(&home.owner, "PUT", &format!("/pairing/{wrong}"), "", json!({}))
            .await
            .0,
        403
    );
    assert_eq!(call(&home.owner, "GET", "/devices", "", json!({})).await.1, json!([]));

    assert_eq!(
        call(&home.owner, "PUT", &format!("/pairing/{number}"), "", json!({}))
            .await
            .0,
        204
    );
    let id = call(&home.devices, "POST", "/api/pair", "", first).await.1["device"].clone();
    let cookie = signed_in(&home, &phone, id.as_str().unwrap()).await;
    // In, as far as an engine that isn't there.
    let (status, answer, _) = call(&home.devices, "GET", "/api/models", &cookie, json!({})).await;
    assert_eq!(
        (status.as_u16(), answer["problem"].as_str()),
        (502, Some("engine-away"))
    );
}

#[tokio::test]
async fn codes_end_and_a_refused_device_hears_it() {
    let home = home(None);
    let old = begin_at(&home, 7).await;
    let new = begin_at(&home, 7).await;
    assert_eq!(
        call(&home.devices, "POST", "/api/pair", "", old.asking()).await.1["problem"],
        "code-over"
    );
    let mut forged = new.asking();
    forged["name"] = "Other".into();
    assert_eq!(
        call(&home.devices, "POST", "/api/pair", "", forged).await.1["problem"],
        "code-over"
    );
    call(&home.devices, "POST", "/api/pair", "", new.asking()).await;
    call(&home.owner, "DELETE", "/pairing", "", json!({})).await;
    assert_eq!(
        call(&home.devices, "POST", "/api/pair", "", new.asking()).await.1["problem"],
        "refused"
    );
    assert_eq!(
        call(&home.owner, "GET", "/pairing", "", json!({})).await.1["stage"],
        "none"
    );

    let late = begin_at(&home, 7).await;
    home.gateway.phones.inside().pairing.as_mut().unwrap().2 = Instant::now();
    assert_eq!(
        call(&home.devices, "POST", "/api/pair", "", late.asking()).await.1["problem"],
        "code-over"
    );
}

#[tokio::test]
async fn signing_in_needs_both_keys_and_a_fresh_challenge() {
    let home = home(None);
    let (phone, id) = paired(&home, 7).await;
    let challenge = challenge_from(&home).await;
    let good = phone.answer(&id, &challenge);
    let other = Phone::new(&encode(&phone.secret), 9);
    let mut only_second = good.clone();
    only_second["signature"] = other.answer(&id, &challenge)["signature"].clone();
    let mut only_first = good.clone();
    only_first["proof"] = Phone::new(&encode(&[1; 32]), 7).answer(&id, &challenge)["proof"].clone();
    for bad in [only_second, only_first] {
        // Every try uses up its challenge.
        home.gateway.phones.inside().challenges = [(challenge.clone(), Instant::now() + CHALLENGE)].into();
        assert_eq!(
            call(&home.devices, "POST", "/api/session", "", bad).await.1["problem"],
            "not-paired"
        );
        assert_eq!(
            call(&home.devices, "POST", "/api/session", "", good.clone()).await.1["problem"],
            "sign-in"
        );
    }
    let cookie = signed_in(&home, &phone, &id).await;
    for session in home.gateway.phones.inside().sessions.values_mut() {
        session.until = Instant::now();
    }
    assert_eq!(
        call(&home.devices, "GET", "/api/models", &cookie, json!({})).await.0,
        401
    );
}

#[tokio::test]
async fn removing_a_device_works_at_once_and_is_kept() {
    let folder = std::env::temp_dir().join(format!("aidirectio-phones-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let first = home(Some(folder.clone()));
    let (phone, id) = paired(&first, 7).await;
    paired(&first, 8).await;
    drop(first);
    let again = home(Some(folder.clone()));
    let cookie = signed_in(&again, &phone, &id).await;
    assert_eq!(
        call(&again.devices, "GET", "/api/models", &cookie, json!({})).await.0,
        502
    );
    call(&again.owner, "DELETE", &format!("/devices/{id}"), "", json!({})).await;
    assert_eq!(
        call(&again.devices, "GET", "/api/models", &cookie, json!({})).await.0,
        401
    );
    drop(again);
    assert_eq!(home(Some(folder.clone())).gateway.phones.inside().kept.devices.len(), 1);
    fs::write(folder.join("devices.json"), "damaged").unwrap();
    assert!(Phones::new(Some(folder.clone())).is_err());
    fs::remove_dir_all(folder).unwrap();
}

#[tokio::test]
async fn devices_reach_nothing_of_the_owner_and_other_websites_reach_nothing() {
    let home = home(None);
    let (phone, id) = paired(&home, 7).await;
    let cookie = signed_in(&home, &phone, &id).await;
    for (method, path) in [
        ("GET", "/models"),
        ("PUT", "/models/x"),
        ("DELETE", "/loaded"),
        ("POST", "/chat"),
        ("GET", "/devices"),
        ("POST", "/pairing"),
        ("PUT", "/pairing/000000"),
        ("GET", "/health"),
        ("GET", "/desk"),
        ("PUT", "/desk/1"),
        ("PUT", &format!("/devices/{id}/chats")),
        ("PUT", &format!("/devices/{id}/incognito")),
        ("DELETE", "/api/models"),
    ] {
        let status = call(&home.devices, method, path, &cookie, json!({})).await.0;
        assert!(status == 404 || status == 405, "{method} {path}: {status}");
    }
    // Engine and options are the owner's.
    let choosing = json!({ "source": "list", "name": "a", "think": false, "messages": [], "engine": "koboldcpp" });
    assert_eq!(call(&home.devices, "POST", "/api/chat", &cookie, choosing).await.0, 422);
    for (name, value) in [("x-other", "1"), ("sec-fetch-site", "cross-site")] {
        let request = Request::builder()
            .method("POST")
            .uri("/api/challenge")
            .header(name, value);
        let request = if name == "x-other" {
            request
        } else {
            request.header("x-aidirectio", "1")
        };
        let answer = home
            .devices
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(answer.status(), 403);
    }
    let (_, _, headers) = call(&home.devices, "GET", "/", "", json!({})).await;
    assert!(
        headers["content-security-policy"]
            .to_str()
            .unwrap()
            .starts_with("default-src 'none'")
    );
}

/// A stand-in for Ollama. It says how many messages it saw, or goes on for long if it is asked something slow.
fn ollama(path: &std::path::Path) {
    let listener = tokio::net::UnixListener::bind(path).unwrap();
    let app = Router::new().fallback(|request: Request| async move {
        if request.uri().path() != "/api/chat" {
            return Json(json!({ "models": [] })).into_response();
        }
        let asked: Value = serde_json::from_slice(&to_bytes(request.into_body(), 1 << 20).await.unwrap()).unwrap();
        let asked = asked["messages"].as_array().unwrap().clone();
        let words = if asked.last().unwrap()["content"] == "slow" {
            vec!["word ".to_string(); 1000]
        } else {
            vec![format!("I heard {}.", asked.len())]
        };
        let end = json!({ "message": { "content": "" }, "done": true, "done_reason": "stop" });
        let lines = words
            .into_iter()
            .map(|word| json!({ "message": { "content": word }, "done": false }))
            .chain([end])
            .collect::<Vec<_>>();
        let lines = stream::iter(lines).then(|line| async move {
            tokio::time::sleep(Duration::from_millis(10)).await;
            Ok::<_, Infallible>(Bytes::from(line.to_string() + "\n"))
        });
        Body::from_stream(lines).into_response()
    });
    tokio::spawn(async move { axum::serve(listener, app).await });
}

/// The answer to a question, while it is being written.
async fn asking(home: &Home, path: &str, cookie: &str, body: Value) -> axum::body::BodyDataStream {
    let request = Request::post(path)
        .header("content-type", "application/json")
        .header("x-aidirectio", "1")
        .header("cookie", cookie)
        .body(Body::from(body.to_string()));
    let answer = home.devices.clone().oneshot(request.unwrap()).await.unwrap();
    assert_eq!(answer.status(), 200);
    answer.into_body().into_data_stream()
}

#[tokio::test]
async fn one_device_never_takes_every_place() {
    let place = std::env::temp_dir().join(format!("aidirectio-places-{}", std::process::id()));
    let _ = fs::remove_dir_all(&place);
    fs::create_dir_all(&place).unwrap();
    ollama(&place.join("ollama.sock"));
    let home = home_with(None, place.join("ollama.sock"));
    let (phone, id) = paired(&home, 7).await;
    let cookie = signed_in(&home, &phone, &id).await;
    let slow = json!({ "source": "file", "name": "mine", "think": false,
        "messages": [{ "role": "user", "content": "slow" }] });
    // Each new question ends the one before, however many there are.
    let mut earlier: Option<axum::body::BodyDataStream> = None;
    for _ in 0..4 {
        let mut lines = asking(&home, "/api/chat", &cookie, slow.clone()).await;
        lines.next().await.unwrap().unwrap();
        if let Some(earlier) = earlier.replace(lines) {
            let rest = tokio::time::timeout(Duration::from_secs(5), earlier.count()).await;
            assert!(rest.unwrap() < 1000);
        }
        assert!(home.gateway.answering.available_permits() >= 1);
    }
    drop(earlier);

    // Signing in again and again shuts out only the device itself.
    let (other, other_id) = paired(&home, 8).await;
    let others = signed_in(&home, &other, &other_id).await;
    for _ in 0..MOST_SESSIONS {
        signed_in(&home, &phone, &id).await;
    }
    assert_eq!(home.gateway.phones.inside().sessions.len(), MOST_SESSIONS + 1);
    let models = async |cookie: &str| call(&home.devices, "GET", "/api/models", cookie, json!({})).await.0;
    assert_eq!(
        (models(&cookie).await, models(&others).await),
        (StatusCode::UNAUTHORIZED, StatusCode::OK)
    );
    fs::remove_dir_all(place).unwrap();
}

#[test]
fn names_with_hidden_signs_are_refused() {
    let secret = encode(&[5; 32]);
    let phone = Phone::new(&secret, 7);
    for (name, good) in [
        ("My Phone 😀", true),
        ("Phone\u{202e}x", false),
        ("Phone\u{200b}", false),
        ("a\nb", false),
    ] {
        let text = format!("aidirectio pair\n{}\n{name}", phone.public);
        let asking = Asking {
            key: phone.public.clone(),
            name: name.into(),
            proof: encode(&phone.mac(&phone.secret, &text)),
        };
        assert_eq!(asking.is_sound(&phone.secret), good, "{name:?}");
    }
}

#[tokio::test]
async fn a_device_sees_the_saved_chats_only_if_the_owner_allows_it() {
    use aidirectio_chats::{Key, Store, desk};
    let place = std::env::temp_dir().join(format!("aidirectio-desk-{}", std::process::id()));
    let _ = fs::remove_dir_all(&place);
    fs::create_dir_all(&place).unwrap();
    ollama(&place.join("ollama.sock"));
    let home = home_with(None, place.join("ollama.sock"));
    let (phone, id) = paired(&home, 7).await;
    let cookie = signed_in(&home, &phone, &id).await;
    let ask = async |path: &str, body: Value| {
        let (status, answer, _) = call(&home.devices, "POST", path, &cookie, body).await;
        (status.as_u16(), answer)
    };
    let question =
        |id: Value, text: Value| json!({ "id": id, "text": text, "source": "file", "name": "mine", "think": false });

    // Off until the owner turns it on, for looking and for asking.
    let list = json!({ "list": {} });
    for (path, body) in [
        ("/api/chats", list.clone()),
        ("/api/chats/ask", question(Value::Null, "hi".into())),
    ] {
        assert_eq!(ask(path, body).await, (403, json!({ "problem": "chats-not-allowed" })));
    }
    let switch = format!("/devices/{id}/chats");
    assert_eq!(call(&home.owner, "PUT", &switch, "", json!(true)).await.0, 204);
    assert_eq!(
        call(&home.owner, "PUT", "/devices/00/chats", "", json!(true)).await.0,
        404
    );
    // Nobody is logged in at home.
    assert_eq!(
        ask("/api/chats", list.clone()).await,
        (503, json!({ "problem": "chats-away" }))
    );

    // The app's own side, over a real socket file.
    let door = place.join("gateway.sock");
    let listener = tokio::net::UnixListener::bind(&door).unwrap();
    let owner = home.owner.clone();
    tokio::spawn(async move { axum::serve(listener, owner).await });
    let store = Arc::new(Store::new(&place.join("chats"), &Key::new([7; 32])).unwrap());
    let desk_store = Arc::clone(&store);
    std::thread::spawn(move || {
        crate::client::sit_at_desk(&door, |asked| {
            let ask = serde_json::from_value(asked).unwrap();
            desk::answer(&desk_store, ask).map_or_else(
                |word| crate::desk::Reply::Problem(word.into()),
                crate::desk::Reply::Fine,
            )
        })
    });
    while ask("/api/chats", list.clone()).await.0 != 200 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // `call` reads one value, so the lines are looked at in the store.
    ask("/api/chats/ask", question(Value::Null, "first".into())).await;
    let chat = store.list().unwrap().0.remove(0);
    let texts = |id: &str| -> Vec<String> {
        store
            .load(id)
            .unwrap()
            .messages
            .into_iter()
            .map(|one| one.text)
            .collect()
    };
    assert_eq!(texts(&chat.id), ["first", "I heard 1."]);
    assert_eq!(chat.model.unwrap().name, "mine");
    ask("/api/chats/ask", question(json!(chat.id), "second".into())).await;
    assert_eq!(texts(&chat.id)[2..], ["second", "I heard 3."]);

    let wish = async |wish: Value| ask("/api/chats", wish).await;
    wish(json!({ "rename": { "id": chat.id, "name": "Garden" } })).await;
    assert_eq!(wish(list.clone()).await.1["chats"][0]["name"], "Garden");
    assert_eq!(
        wish(json!({ "search": { "words": "heard 3" } })).await.1["chats"][0]["place"],
        "I heard 1."
    );
    assert_eq!(
        wish(json!({ "open": { "id": chat.id } })).await.1["messages"][3]["text"],
        "I heard 3."
    );
    assert_eq!(
        wish(json!({ "open": { "id": "../../x" } })).await.1["problem"],
        "chat-gone"
    );
    // A device can't put words into an AI's mouth.
    let forged = json!({ "keep": { "id": chat.id, "text": "x", "source": "a", "name": "b" } });
    assert_eq!(wish(forged).await.0, 422);

    // If the phone goes away during an answer, what is there already is kept.
    let mut lines = asking(
        &home,
        "/api/chats/ask",
        &cookie,
        question(json!(chat.id), "slow".into()),
    )
    .await;
    for _ in 0..4 {
        lines.next().await.unwrap().unwrap();
    }
    drop(lines);
    let start = Instant::now();
    while texts(&chat.id).len() < 6 {
        assert!(start.elapsed() < Duration::from_secs(5));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let partly = texts(&chat.id).pop().unwrap();
    assert!(partly.starts_with("word ") && partly.len() < 1000);

    // If the owner switches it off meanwhile, the answer stops.
    let mut lines = asking(
        &home,
        "/api/chats/ask",
        &cookie,
        question(json!(chat.id), "slow".into()),
    )
    .await;
    lines.next().await.unwrap().unwrap();
    call(&home.owner, "PUT", &switch, "", json!(false)).await;
    let rest = tokio::time::timeout(Duration::from_secs(5), lines.count()).await;
    assert!(rest.unwrap() < 1000);
    call(&home.owner, "PUT", &switch, "", json!(true)).await;

    // Unsaved chats are fine until the owner says no. Then none is answered, and one that is being answered ends.
    let unsaved = |words: &str| json!({ "source": "file", "name": "mine", "think": false, "messages": [{ "role": "user", "content": words }] });
    assert_eq!(wish(list.clone()).await.1["incognito"], true);
    let secret = format!("/devices/{id}/incognito");
    let mut lines = asking(&home, "/api/chat", &cookie, unsaved("slow")).await;
    lines.next().await.unwrap().unwrap();
    assert_eq!(call(&home.owner, "PUT", &secret, "", json!(false)).await.0, 204);
    let rest = tokio::time::timeout(Duration::from_secs(5), lines.count()).await;
    assert!(rest.unwrap() < 1000);
    assert_eq!(wish(list.clone()).await.1["incognito"], false);
    assert_eq!(
        ask("/api/chat", unsaved("hi")).await,
        (403, json!({ "problem": "must-save" }))
    );
    // Without saved chats, nothing is saved anyway.
    call(&home.owner, "PUT", &switch, "", json!(false)).await;
    assert_eq!(ask("/api/chat", unsaved("hi")).await.0, 200);
    call(&home.owner, "PUT", &switch, "", json!(true)).await;
    assert_eq!(ask("/api/chat", unsaved("hi")).await.0, 403);
    call(&home.owner, "PUT", &secret, "", json!(true)).await;
    assert_eq!(ask("/api/chat", unsaved("hi")).await.0, 200);

    wish(json!({ "delete": { "id": chat.id } })).await;
    assert!(store.list().unwrap().0.is_empty());
    assert_eq!(
        ask("/api/chats/ask", question(json!(chat.id), "x".into())).await.1["problem"],
        "chat-gone"
    );
    // Switched off, it is shut out at once.
    call(&home.owner, "PUT", &switch, "", json!(false)).await;
    assert_eq!(wish(list).await.0, 403);
    fs::remove_dir_all(place).unwrap();
}

#[test]
fn devices_from_an_earlier_version_dont_see_the_saved_chats() {
    let old = json!({ "id": "a", "name": "Phone", "key": "", "second": "", "added": 1, "seen": 1 });
    let old = serde_json::from_value::<Device>(old).unwrap();
    assert!(!old.chats && old.incognito);
}

#[tokio::test]
async fn a_device_can_leave_but_not_send_others_away() {
    let home = home(None);
    let (one, one_id) = paired(&home, 7).await;
    let (_, other) = paired(&home, 8).await;
    assert_eq!(call(&home.devices, "POST", "/api/leave", "", json!({})).await.0, 401);
    let cookie = signed_in(&home, &one, &one_id).await;
    let (status, _, headers) = call(&home.devices, "POST", "/api/leave", &cookie, json!({})).await;
    assert_eq!(status, 204);
    assert!(headers["set-cookie"].to_str().unwrap().contains("Max-Age=0"));
    assert_eq!(
        call(&home.devices, "GET", "/api/models", &cookie, json!({})).await.0,
        401
    );
    let left = call(&home.owner, "GET", "/devices", "", json!({})).await.1;
    assert_eq!(left.as_array().unwrap().len(), 1);
    assert_eq!(left[0]["id"], other.as_str());
}

#[tokio::test]
async fn a_typed_code_is_as_good_as_the_picture() {
    let home = home(None);
    let (_, begun, _) = call(&home.owner, "POST", "/pairing", "", json!({})).await;
    let code = begun["code"].as_str().unwrap();
    assert!(code.len() == 28 && code.bytes().all(|sign| SIGNS.contains(&sign)));
    // The QR code is stronger than what can be typed, so it must not come from there.
    assert_ne!(begun["secret"], encode(&secret_of(code)));
    let typing = Phone::new(&encode(&secret_of(code)), 7).asking();
    let scanning = Phone::new(begun["secret"].as_str().unwrap(), 8).asking();
    assert_eq!(
        call(&home.devices, "POST", "/api/pair", "", typing.clone()).await.0,
        200
    );
    // One of the two is used, so the other is over.
    assert_eq!(call(&home.devices, "POST", "/api/pair", "", scanning).await.0, 403);
    assert_eq!(call(&home.devices, "POST", "/api/pair", "", typing).await.0, 200);
    let (_, again, _) = call(&home.owner, "POST", "/pairing", "", json!({})).await;
    assert_ne!(again["code"], code);
}

#[tokio::test]
async fn every_file_of_the_page_is_handed_out_with_the_rules() {
    let home = home(None);
    let worker = worker();
    assert!(!worker.contains("NAME") && !worker.contains("\"FILES\""));
    for (path, kind, content) in SITE {
        let path = if path == "/index.html" { "/" } else { path };
        assert!(worker.contains(&format!("\"{path}\"")), "{path}");
        let request = Request::builder().uri(path).body(Body::empty()).unwrap();
        let answer = home.devices.clone().oneshot(request).await.unwrap();
        assert_eq!(answer.status(), 200, "{path}");
        assert_eq!(answer.headers()["content-type"], kind);
        assert!(
            answer.headers()["content-security-policy"]
                .to_str()
                .unwrap()
                .starts_with("default-src 'none'")
        );
        assert_eq!(to_bytes(answer.into_body(), 1_000_000).await.unwrap(), content);
    }
}

#[tokio::test]
async fn a_device_replaces_its_keys_only_with_the_old_ones() {
    let home = home(None);
    let (phone, id) = paired(&home, 7).await;
    let (other, other_id) = paired(&home, 9).await;
    let cookie = signed_in(&home, &phone, &id).await;
    // The new second key is made from the old one, so it plays the part of the code's secret.
    let new = Phone::new(&encode(&phone.second()), 8);
    let ask = |old: Value, key: &str| json!({ "key": key, "old": old });
    let text = |challenge: &str, key: &str| format!("aidirectio keys\n{challenge}\n{key}");
    let send = |cookie: String, body: Value| {
        let devices = home.devices.clone();
        async move { call(&devices, "POST", "/api/keys", &cookie, body).await.0 }
    };
    let one = challenge_from(&home).await;
    let good = ask(phone.prove(&id, &one, &text(&one, &new.public)), &new.public);
    assert_eq!(send(String::new(), good.clone()).await, 401);
    // Signed for another key, as an answer for signing in, by another device, and for another device.
    let key = &new.public;
    for wrong in 0..4 {
        let one = challenge_from(&home).await;
        let old = match wrong {
            0 => phone.prove(&id, &one, &text(&one, &other.public)),
            1 => phone.answer(&id, &one),
            2 => other.prove(&id, &one, &text(&one, key)),
            _ => other.prove(&other_id, &one, &text(&one, key)),
        };
        assert_eq!(send(cookie.clone(), ask(old, key)).await, 401, "{wrong}");
    }
    let one = challenge_from(&home).await;
    let broken = ask(phone.prove(&id, &one, &text(&one, "AAAA")), "AAAA");
    assert_eq!(send(cookie.clone(), broken).await, 401);
    signed_in(&home, &phone, &id).await;

    assert_eq!(send(cookie.clone(), good.clone()).await, 204);
    assert_eq!(send(cookie, good).await, 401, "only once");
    signed_in(&home, &new, &id).await;
    signed_in(&home, &other, &other_id).await;
    let old = phone.answer(&id, &challenge_from(&home).await);
    assert_eq!(call(&home.devices, "POST", "/api/session", "", old).await.0, 401);
    let (_, all, _) = call(&home.owner, "GET", "/devices", "", json!({})).await;
    assert_eq!(all.as_array().unwrap().len(), 2);
}
