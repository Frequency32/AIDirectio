use super::*;
use serde_json::json;

const FINGERPRINT: &str = "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9";

#[test]
fn understands_what_people_type() {
    let name = |typed| ollama_name(typed).map(|(person, name, tag)| format!("{person}/{name}:{tag}"));
    for typed in [
        "qwen3.5:9b",
        " ollama run qwen3.5:9b ",
        "https://ollama.com/library/qwen3.5:9b",
    ] {
        assert_eq!(name(typed).as_deref(), Some("library/qwen3.5:9b"));
    }
    assert_eq!(name("Someone/Model").as_deref(), Some("Someone/Model:latest"));
    for typed in [
        "",
        "a b",
        "../x",
        "a/b/c",
        "a:b:c",
        "a?x=1",
        "a#b",
        "http://evil.example/x",
        "a\r\nHost: b",
        "a/..",
    ] {
        assert_eq!(name(typed), None, "{typed:?}");
    }
    for typed in [
        "unsloth/Qwen-GGUF",
        "https://huggingface.co/unsloth/Qwen-GGUF/tree/main?x=1",
        "hf.co/unsloth/Qwen-GGUF:Q4",
    ] {
        assert_eq!(repo_name(typed).as_deref(), Some("unsloth/Qwen-GGUF"));
    }
    for typed in ["qwen 9b", "../../x", "https://evil.example/a/b", "a/.."] {
        assert_eq!(repo_name(typed), None, "{typed:?}");
    }
}

fn manifest(layers: Value) -> Vec<u8> {
    json!({"config": {"digest": "sha256:c", "size": 1}, "layers": layers})
        .to_string()
        .into_bytes()
}

fn layer(kind: &str) -> Value {
    json!({"mediaType": format!("application/vnd.ollama.image.{kind}"), "digest": format!("sha256:{FINGERPRINT}"), "size": 7})
}

#[test]
fn reads_ollamas_description() {
    let short = |config: &'static str| {
        move |layer: &Layer| {
            Ok(match layer.kind.rsplit('.').next() {
                Some("params") => br#"{"temperature":0.5,"num_gpu":9}"#.to_vec(),
                Some("template") => b"hello".to_vec(),
                _ => config.as_bytes().to_vec(),
            })
        }
    };
    let good = r#"{"model_format":"gguf","renderer":"qwen3.5","requires":"0.30.0"}"#;
    let all = manifest(json!([
        layer("model"),
        layer("projector"),
        layer("template"),
        layer("params")
    ]));
    let found = from_manifest(&all, "qwen3.5:9b", "0.40.26", short(good)).unwrap();
    assert_eq!((found.own.name.as_str(), found.size), ("qwen3.5-9b", 7));
    assert_eq!(
        (found.own.renderer.as_deref(), found.own.template.as_deref()),
        (Some("qwen3.5"), Some("hello"))
    );
    assert_eq!(
        Value::from(found.own.parameters),
        json!({"temperature": 0.5, "num_ctx": 8192})
    );

    let read = |layers, config| from_manifest(&manifest(layers), "x", "0.40.26", short(config)).unwrap_err();
    assert_eq!(read(json!([]), good), Problem::NotSupported, "a cloud model");
    assert_eq!(
        read(json!([layer("model"), layer("model")]), good),
        Problem::NotSupported
    );
    assert_eq!(
        read(json!([layer("model"), layer("adapter")]), good),
        Problem::NotSupported
    );
    assert_eq!(
        read(json!([layer("model")]), r#"{"requires":"0.41.0"}"#),
        Problem::TooNew
    );
    assert_eq!(
        read(json!([layer("model")]), r#"{"renderer":"../x"}"#),
        Problem::NotSupported
    );
}

#[test]
fn reads_hugging_faces_description() {
    let file = |path: &str, size: u64| json!({"rfilename": path, "size": size, "lfs": {"sha256": FINGERPRINT}});
    let answer = |gated: Value| {
        json!({"sha": "abc123", "gated": gated, "cardData": {"license": "apache-2.0"}, "siblings": [
            file("Model-Q8.gguf", 9), file("sub dir/Model-Q4.gguf", 5), file("mmproj-F16.gguf", 1), file("README.md", 1),
            file("Big-00001-of-00002.gguf", 3), file("../../evil.gguf", 2), {"rfilename": "no-fingerprint.gguf", "size": 1},
        ]})
        .to_string()
    };
    let found = read_versions("Someone/Repo", answer(json!(false)).as_bytes()).unwrap();
    assert_eq!(
        found.iter().map(|one| one.title.as_str()).collect::<Vec<_>>(),
        ["Model-Q4", "Model-Q8"]
    );
    assert_eq!(
        found[0].url,
        "https://huggingface.co/Someone/Repo/resolve/abc123/sub%20dir/Model-Q4.gguf"
    );
    assert_eq!(
        (found[0].own.name.as_str(), found[0].license.as_deref()),
        ("someone-model-q4", Some("apache-2.0"))
    );
    assert_eq!(
        read_versions("a/b", answer(json!("manual")).as_bytes()),
        Err(Problem::NotSupported),
        "needs an account"
    );

    let repos = read_repos(br#"[{"id":"a/b","downloads":5},{"id":"a/../b"},{"id":"a/b?x"},{}]"#).unwrap();
    assert_eq!(
        repos,
        [Repo {
            id: "a/b".into(),
            downloads: 5
        }]
    );
}

#[test]
fn accepts_only_model_files() {
    let folder = std::env::temp_dir().join(format!("aidirectio-sources-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let make = |name: &str, content: &[u8]| {
        let path = folder.join(name);
        std::fs::write(&path, content).unwrap();
        path
    };
    let good = make("My Model.gguf", b"GGUF and more");
    let (file, size) = open_file(&good).unwrap();
    let own = own_file(&good, &file, |_| true).unwrap();
    assert_eq!((own.name.as_str(), size), ("my-model", 13));
    assert_eq!(own.sha256, hex(&Sha256::digest(b"GGUF and more")));
    assert!(own.is_sound());
    let mut again = String::new();
    (&file).read_to_string(&mut again).unwrap();
    assert_eq!(again, "GGUF and more", "ready to be read again");
    assert_eq!(
        own_file(&good, &open_file(&good).unwrap().0, |_| false),
        Err(Problem::Cancelled)
    );
    assert_eq!(open_file(&make("text.gguf", b"hello")).unwrap_err(), Problem::NotAModel);
    assert_eq!(open_file(&make("empty.gguf", b"")).unwrap_err(), Problem::NotAModel);
    assert_eq!(open_file(&folder).unwrap_err(), Problem::NotAModel);
    assert_eq!(
        open_file(&make("a-00001-of-00002.gguf", b"GGUF")).unwrap_err(),
        Problem::NotSupported
    );
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
#[ignore = "needs the internet"]
fn the_real_servers_are_understood() {
    let found = ollama("qwen3.5:9b", "0.40.26").unwrap();
    let ours = aidirectio_models::find("qwen3.5-9b").unwrap();
    assert_eq!(
        (found.own.sha256.as_str(), found.size, found.url),
        (ours.sha256, ours.size, ours.url())
    );
    assert_eq!(ollama("llama3.2:1b", "0.40.26").unwrap().own.renderer, None);
    assert_eq!(ollama("no-such-model-here", "0.40.26"), Err(Problem::NotFound));
    let repos = search_hugging_face("qwen3.5 9b").unwrap();
    assert!(!repos.is_empty());
    assert!(hugging_face("unsloth/Qwen3.5-9B-GGUF").unwrap().len() > 10);
    assert_eq!(hugging_face("no-such-person/no-such-model"), Err(Problem::NotFound));
}

#[test]
#[ignore = "needs the internet"]
fn a_small_model_really_comes_from_hugging_face() {
    let found = hugging_face("https://huggingface.co/ggml-org/models").unwrap();
    let small = found.iter().find(|one| one.title == "stories260K").unwrap();
    let path = std::env::temp_dir().join(format!("aidirectio-small-{}.gguf", std::process::id()));
    let known = aidirectio_download::Known {
        url: &small.url,
        size: small.size,
        sha256: &small.own.sha256,
    };
    aidirectio_download::download(known, &path, |_| true).unwrap();
    let (file, size) = open_file(&path).unwrap();
    assert_eq!(size, small.size);
    assert_eq!(own_file(&path, &file, |_| true).unwrap().sha256, small.own.sha256);
    std::fs::remove_file(path).unwrap();
}
