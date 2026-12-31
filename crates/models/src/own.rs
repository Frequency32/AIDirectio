//! Models the user brings from elsewhere. Nobody at AIDirectio has looked at them, so everything that comes with one
//! is checked here, by the app and again by the gateway.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    Ollama,
    HuggingFace,
    File,
}

impl Source {
    pub const ALL: [Source; 3] = [Source::Ollama, Source::HuggingFace, Source::File];

    pub fn word(self) -> &'static str {
        match self {
            Source::Ollama => "ollama",
            Source::HuggingFace => "hugging-face",
            Source::File => "file",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Own {
    pub source: Source,
    pub name: String,
    pub sha256: String,
    pub renderer: Option<String>,
    pub parser: Option<String>,
    pub template: Option<String>,
    pub parameters: Map<String, Value>,
}

/// Settings that only change how words are chosen, or how much is kept in mind.
const PARAMETERS: [&str; 10] = [
    "frequency_penalty",
    "min_p",
    "num_ctx",
    "presence_penalty",
    "repeat_last_n",
    "repeat_penalty",
    "stop",
    "temperature",
    "top_k",
    "top_p",
];

impl Own {
    pub fn is_sound(&self) -> bool {
        let word = |word: &Option<String>| word.as_deref().is_none_or(is_name);
        is_name(&self.name)
            && is_fingerprint(&self.sha256)
            && word(&self.renderer)
            && word(&self.parser)
            && self.template.as_ref().is_none_or(|text| text.len() <= 64 * 1024)
            && self.parameters.iter().all(|(name, value)| allowed(name, value))
    }
}

/// Keeps the settings we know, and adds how much of a conversation the model keeps in mind.
pub fn parameters(published: &Map<String, Value>) -> Map<String, Value> {
    let known = published.iter().filter(|(name, value)| allowed(name, value));
    let mut parameters: Map<_, _> = known.map(|(name, value)| (name.clone(), value.clone())).collect();
    parameters.insert("num_ctx".into(), 8192.into());
    parameters
}

fn allowed(name: &str, value: &Value) -> bool {
    let words = |value: &Value| value.as_str().is_some_and(|text| text.len() <= 200);
    PARAMETERS.contains(&name)
        && match value {
            Value::Number(_) => name != "stop",
            Value::Array(all) => name == "stop" && all.len() <= 20 && all.iter().all(words),
            _ => name == "stop" && words(value),
        }
}

pub fn is_fingerprint(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Small letters, digits and `.-_`, beginning with a letter or digit.
pub fn is_name(text: &str) -> bool {
    text.len() <= 80
        && text.starts_with(|first: char| first.is_ascii_lowercase() || first.is_ascii_digit())
        && text
            .bytes()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_'))
}

/// Makes a name out of any text.
pub fn name_from(text: &str) -> String {
    let mut name = String::new();
    for letter in text.chars().map(|letter| letter.to_ascii_lowercase()) {
        match letter {
            'a'..='z' | '0'..='9' | '.' | '_' => name.push(letter),
            _ if name.ends_with('-') => {}
            _ => name.push('-'),
        }
    }
    let name = name.trim_start_matches(['.', '-', '_']);
    // The end tells versions apart, so a long name loses its beginning.
    let name = name[name.len().saturating_sub(80)..].trim_matches(['.', '-', '_']);
    if name.is_empty() { "model".into() } else { name.into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_are_always_harmless() {
        assert_eq!(name_from("Qwen3.5-9B-Q4_K_M"), "qwen3.5-9b-q4_k_m");
        assert_eq!(name_from("../../etc/passwd"), "etc-passwd");
        assert_eq!(name_from("Mein Modell (neu)\n"), "mein-modell-neu");
        for text in ["", "日本語", "...", &"x-".repeat(100), "a\0b", "-rf", &"é".repeat(90)] {
            assert!(is_name(&name_from(text)), "{text:?}");
        }
        for bad in ["", "a/b", "A", "a:b", "../a", ".a", "a b", "a\n", &"a".repeat(81)] {
            assert!(!is_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn only_known_settings_are_kept() {
        let published = json!({"temperature": 0.5, "stop": ["<end>"], "num_ctx": 999999, "num_gpu": 99, "top_k": "x", "path": "/etc"});
        let kept = parameters(published.as_object().unwrap());
        assert_eq!(
            Value::from(kept),
            json!({"temperature": 0.5, "stop": ["<end>"], "num_ctx": 8192})
        );
    }
}
