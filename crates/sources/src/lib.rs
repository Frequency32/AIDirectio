//! Finds models at Ollama and Hugging Face, and looks at model files on this computer. Runs as the normal user, and
//! contacts a server only when the user has asked for it. What the servers answer is checked before it is used.

use std::{
    fs::File,
    io::{self, Read, Seek},
    path::Path,
};

use aidirectio_download::{Problem as Net, text};
use aidirectio_models::own::{Own, Source, is_fingerprint, is_name, name_from, parameters};
use serde::Deserialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Offline,
    NotFound,
    /// What was typed can't be a model's name.
    NotAName,
    /// Exists, but isn't one `.gguf` file, or needs an account.
    NotSupported,
    /// Needs a newer Ollama than ours.
    TooNew,
    /// Not a model file.
    NotAModel,
    Disk,
    Cancelled,
}

impl From<Net> for Problem {
    fn from(problem: Net) -> Self {
        match problem {
            Net::NotFound => Problem::NotFound,
            _ => Problem::Offline,
        }
    }
}

/// A model that can be downloaded.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub own: Own,
    /// The name as its source writes it.
    pub title: String,
    pub license: Option<String>,
    pub url: String,
    pub size: u64,
}

const PAGE: u64 = 4 * 1024 * 1024;

// ---- Ollama

/// `[person/]model[:version]`, also as copied from the website or after `ollama run`.
fn ollama_name(typed: &str) -> Option<(String, String, String)> {
    let typed = typed.trim();
    let typed = ["ollama run ", "ollama pull ", "https://ollama.com/", "ollama.com/"]
        .iter()
        .find_map(|start| typed.strip_prefix(start))
        .unwrap_or(typed)
        .trim_matches('/');
    let (path, tag) = typed.split_once(':').unwrap_or((typed, "latest"));
    let (person, name) = path.split_once('/').unwrap_or(("library", path));
    [person, name, tag]
        .iter()
        .all(|part| is_part(part))
        .then(|| (person.into(), name.into(), tag.into()))
}

/// Can't change the meaning of a web address.
fn is_part(text: &str) -> bool {
    is_name(&text.to_ascii_lowercase())
}

#[derive(Deserialize)]
struct Manifest {
    config: Layer,
    layers: Vec<Layer>,
}

#[derive(Deserialize)]
struct Layer {
    #[serde(rename = "mediaType", default)]
    kind: String,
    digest: String,
    size: u64,
}

/// Looks up one model in Ollama's library. `engine` is the version of our Ollama.
pub fn ollama(typed: &str, engine: &str) -> Result<Found, Problem> {
    let (person, name, tag) = ollama_name(typed).ok_or(Problem::NotAName)?;
    let base = format!("https://registry.ollama.ai/v2/{person}/{name}");
    let manifest = text(&format!("{base}/manifests/{tag}"), PAGE)?;
    let short = |layer: &Layer| -> Result<Vec<u8>, Problem> {
        let fingerprint = fingerprint(layer).ok_or(Problem::NotSupported)?;
        let bytes = text(&format!("{base}/blobs/sha256:{fingerprint}"), 256 * 1024)?;
        (hex(&Sha256::digest(&bytes)) == fingerprint)
            .then_some(bytes)
            .ok_or(Problem::Offline)
    };
    let title = match person.as_str() {
        "library" => format!("{name}:{tag}"),
        _ => format!("{person}/{name}:{tag}"),
    };
    let mut found = from_manifest(&manifest, &title, engine, short)?;
    found.url = format!("{base}/blobs/sha256:{}", found.own.sha256);
    Ok(found)
}

fn from_manifest(
    manifest: &[u8],
    title: &str,
    engine: &str,
    short: impl Fn(&Layer) -> Result<Vec<u8>, Problem>,
) -> Result<Found, Problem> {
    let manifest: Manifest = serde_json::from_slice(manifest).map_err(|_| Problem::NotSupported)?;
    let layer = |kind: &str| {
        let mut all = manifest
            .layers
            .iter()
            .filter(|layer| layer.kind == format!("application/vnd.ollama.image.{kind}"));
        (all.next(), all.next().is_some())
    };
    // Cloud models have no file, some are in many parts, and an adapter is only a change to another model.
    let ((Some(model), false), (None, _)) = (layer("model"), layer("adapter")) else {
        return Err(Problem::NotSupported);
    };
    let sha256 = fingerprint(model).ok_or(Problem::NotSupported)?.to_string();
    let config: Value = serde_json::from_slice(&short(&manifest.config)?).map_err(|_| Problem::NotSupported)?;
    if config["model_format"].as_str().is_some_and(|format| format != "gguf") {
        return Err(Problem::NotSupported);
    }
    if config["requires"]
        .as_str()
        .is_some_and(|needs| version(needs) > version(engine))
    {
        return Err(Problem::TooNew);
    }
    let template = match layer("template").0 {
        Some(layer) => Some(String::from_utf8(short(layer)?).map_err(|_| Problem::NotSupported)?),
        None => None,
    };
    let published: Map<_, _> = match layer("params").0 {
        Some(layer) => serde_json::from_slice(&short(layer)?).map_err(|_| Problem::NotSupported)?,
        None => Map::new(),
    };
    let word = |name: &str| config[name].as_str().filter(|word| !word.is_empty()).map(String::from);
    let own = Own {
        source: Source::Ollama,
        name: name_from(title),
        sha256,
        renderer: word("renderer"),
        parser: word("parser"),
        template,
        parameters: parameters(&published),
    };
    if !own.is_sound() {
        return Err(Problem::NotSupported);
    }
    Ok(Found {
        own,
        title: title.into(),
        license: None,
        url: String::new(),
        size: model.size,
    })
}

fn fingerprint(layer: &Layer) -> Option<&str> {
    layer.digest.strip_prefix("sha256:").filter(|text| is_fingerprint(text))
}

fn version(text: &str) -> Vec<u32> {
    text.split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

// ---- Hugging Face

#[derive(Debug, Clone, PartialEq)]
pub struct Repo {
    /// `person/name`
    pub id: String,
    pub downloads: u64,
}

/// `person/name`, also as copied from the website.
fn repo_name(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let typed = ["https://huggingface.co/", "huggingface.co/", "https://hf.co/", "hf.co/"]
        .iter()
        .find_map(|start| typed.strip_prefix(start))
        .unwrap_or(typed);
    let mut parts = typed.split(['/', '?', '#', ':']);
    let (person, name) = (parts.next()?, parts.next()?);
    (is_part(person) && is_part(name)).then(|| format!("{person}/{name}"))
}

/// Searches for models with `.gguf` files that need no account, the most downloaded first. A link or `person/name`
/// finds exactly that one.
pub fn search_hugging_face(typed: &str) -> Result<Vec<Repo>, Problem> {
    if let Some(id) = repo_name(typed) {
        return Ok(vec![Repo { id, downloads: 0 }]);
    }
    let words = in_address(typed.trim());
    if words.is_empty() || typed.len() > 200 {
        return Err(Problem::NotAName);
    }
    let address = format!(
        "https://huggingface.co/api/models?search={words}&filter=gguf&gated=false&sort=downloads&direction=-1&limit=12"
    );
    read_repos(&text(&address, PAGE)?)
}

fn read_repos(answer: &[u8]) -> Result<Vec<Repo>, Problem> {
    let answer: Vec<Value> = serde_json::from_slice(answer).map_err(|_| Problem::Offline)?;
    let repos = answer.iter().filter_map(|one| {
        let id = one["id"].as_str()?;
        (repo_name(id)? == id).then(|| Repo {
            id: id.into(),
            downloads: one["downloads"].as_u64().unwrap_or(0),
        })
    });
    Ok(repos.collect())
}

/// The versions of one model, from small to big.
pub fn hugging_face(repo: &str) -> Result<Vec<Found>, Problem> {
    let repo = repo_name(repo).ok_or(Problem::NotAName)?;
    read_versions(
        &repo,
        &text(&format!("https://huggingface.co/api/models/{repo}?blobs=true"), PAGE)?,
    )
}

fn read_versions(repo: &str, answer: &[u8]) -> Result<Vec<Found>, Problem> {
    let answer: Value = serde_json::from_slice(answer).map_err(|_| Problem::Offline)?;
    let commit = answer["sha"]
        .as_str()
        .filter(|text| is_part(text))
        .ok_or(Problem::NotSupported)?;
    if answer["gated"] != Value::Bool(false) {
        return Err(Problem::NotSupported);
    }
    let license = answer["cardData"]["license"]
        .as_str()
        .map(|text| text.chars().take(60).collect::<String>());
    let person = repo.split('/').next().unwrap_or_default();
    let mut found: Vec<_> = answer["siblings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|file| {
            let path = file["rfilename"].as_str()?;
            let stem = path.strip_suffix(".gguf")?.rsplit('/').next()?;
            let small = stem.to_ascii_lowercase();
            // Parts of a split model, picture readers and measuring data can't chat by themselves.
            if small.contains("-of-0") || small.contains("mmproj") || small.contains("imatrix") {
                return None;
            }
            let own = Own {
                source: Source::HuggingFace,
                name: name_from(&format!("{person}-{stem}")),
                sha256: file["lfs"]["sha256"].as_str()?.into(),
                renderer: None,
                parser: None,
                template: None,
                parameters: parameters(&Map::new()),
            };
            let address: Vec<_> = path.split('/').map(in_address).collect();
            // `.` and `..` would lead elsewhere.
            if !own.is_sound() || address.iter().any(|part| part.chars().all(|letter| letter == '.')) {
                return None;
            }
            Some(Found {
                own,
                title: stem.into(),
                license: license.clone(),
                url: format!("https://huggingface.co/{repo}/resolve/{commit}/{}", address.join("/")),
                size: file["size"].as_u64()?,
            })
        })
        .collect();
    found.sort_by_key(|one| one.size);
    if found.is_empty() {
        Err(Problem::NotSupported)
    } else {
        Ok(found)
    }
}

fn in_address(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

// ---- A file on this computer

/// Whether a file looks like a model. Returns it open, with its size.
pub fn open_file(path: &Path) -> Result<(File, u64), Problem> {
    let mut file = File::open(path).map_err(|_| Problem::Disk)?;
    let about = file.metadata().map_err(|_| Problem::Disk)?;
    let mut start = [0; 4];
    if !about.is_file() || file.read_exact(&mut start).is_err() || &start != b"GGUF" {
        return Err(Problem::NotAModel);
    }
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if name.contains("-of-0") || name.contains("mmproj") {
        return Err(Problem::NotSupported);
    }
    file.rewind().map_err(|_| Problem::Disk)?;
    Ok((file, about.len()))
}

/// Reads the whole file for its fingerprint. `progress` gets the bytes read, and returns false to stop.
pub fn own_file(path: &Path, mut file: &File, mut progress: impl FnMut(u64) -> bool) -> Result<Own, Problem> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    let mut read = 0;
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                hash.update(&buffer[..count]);
                read += count as u64;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Problem::Disk),
        }
        if !progress(read) {
            return Err(Problem::Cancelled);
        }
    }
    file.rewind().map_err(|_| Problem::Disk)?;
    Ok(Own {
        source: Source::File,
        name: name_from(&path.file_stem().unwrap_or_default().to_string_lossy()),
        sha256: hex(&hash.finalize()),
        renderer: None,
        parser: None,
        template: None,
        parameters: parameters(&Map::new()),
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests;
