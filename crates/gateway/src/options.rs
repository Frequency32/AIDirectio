//! The advanced options of each engine. This table is the only place that says which exist and what they may be. Without
//! an entry, an option is automatic: the engine or the model decides.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Value, json};

use crate::engines::Engine;

/// What the user has set: a number for a range, one of the given words for a choice.
pub type Chosen = BTreeMap<String, Value>;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Values {
    Range { min: f64, max: f64, step: f64 },
    OneOf(&'static [&'static str]),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Setting {
    pub id: &'static str,
    pub values: Values,
    /// Ollama can set this only for its whole service, or not at all.
    #[serde(skip)]
    not_ollama: bool,
}

const fn whole(id: &'static str, min: f64, max: f64) -> Setting {
    let values = Values::Range { min, max, step: 1.0 };
    Setting {
        id,
        values,
        not_ollama: false,
    }
}

const fn part(id: &'static str, min: f64, max: f64) -> Setting {
    let values = Values::Range { min, max, step: 0.01 };
    Setting {
        id,
        values,
        not_ollama: false,
    }
}

const fn one_of(id: &'static str, words: &'static [&'static str]) -> Setting {
    let values = Values::OneOf(words);
    Setting {
        id,
        values,
        not_ollama: false,
    }
}

const fn not_ollama(setting: Setting) -> Setting {
    Setting {
        not_ollama: true,
        ..setting
    }
}

const ON_OFF: &[&str] = &["on", "off"];

const ALL: [Setting; 17] = [
    // How the model is loaded. Except for the context, the runner in the helper checks these again.
    one_of(
        "context",
        &["2048", "4096", "8192", "16384", "32768", "65536", "131072", "262144"],
    ),
    whole("gpu-layers", 0.0, 999.0),
    not_ollama(whole("moe-layers", 0.0, 999.0)),
    not_ollama(one_of("precision", &["f16", "q8_0", "q4_0"])),
    not_ollama(one_of("flash-attention", ON_OFF)),
    whole("threads", 1.0, 256.0),
    one_of("batch", &["128", "256", "512", "1024", "2048"]),
    one_of("mmap", ON_OFF),
    // How it writes. These go along with each question.
    part("temperature", 0.0, 2.0),
    whole("top-k", 0.0, 1000.0),
    part("top-p", 0.01, 1.0),
    part("min-p", 0.0, 1.0),
    part("repeat-penalty", 1.0, 2.0),
    not_ollama(part("dry", 0.0, 2.0)),
    not_ollama(part("xtc", 0.0, 1.0)),
    whole("answer-tokens", 64.0, 32768.0),
    whole("seed", 1.0, 2147483647.0),
];

/// The options this engine has.
pub fn of(engine: Engine) -> impl Iterator<Item = &'static Setting> {
    ALL.iter()
        .filter(move |one| engine != Engine::Ollama || !one.not_ollama)
}

/// Whether an engine may be started and asked with these.
pub fn check(engine: Engine, chosen: &Chosen) -> Result<(), &'static str> {
    for (id, value) in chosen {
        let setting = of(engine).find(|one| one.id == id).ok_or("bad-option")?;
        let fits = match setting.values {
            Values::OneOf(words) => value.as_str().is_some_and(|word| words.contains(&word)),
            Values::Range { min, max, step } => value
                .as_f64()
                .is_some_and(|number| (min..=max).contains(&number) && (step < 1.0 || value.is_u64())),
        };
        if !fits {
            return Err("bad-option");
        }
    }
    let is = |id: &str, word: &str| chosen.get(id).is_some_and(|value| value == word);
    if is("flash-attention", "off") && (is("precision", "q8_0") || is("precision", "q4_0")) {
        return Err("precision-needs-flash");
    }
    Ok(())
}

/// A number, also where the user chose from a list.
pub(crate) fn number(chosen: &Chosen, id: &str) -> Option<u64> {
    let value = chosen.get(id)?;
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

/// How it writes, in the words that all engines understand.
pub(crate) fn writing(chosen: &Chosen) -> impl Iterator<Item = (&'static str, Value)> {
    const NAMES: [(&str, &str); 8] = [
        ("temperature", "temperature"),
        ("top-k", "top_k"),
        ("top-p", "top_p"),
        ("min-p", "min_p"),
        ("repeat-penalty", "repeat_penalty"),
        ("dry", "dry_multiplier"),
        ("xtc", "xtc_probability"),
        ("seed", "seed"),
    ];
    NAMES
        .into_iter()
        .filter_map(|(id, name)| Some((name, chosen.get(id)?.clone())))
}

/// Everything, as Ollama wants it. `most` is the length of an answer if the user didn't choose one.
pub(crate) fn for_ollama(chosen: &Chosen, most: u32) -> Value {
    let mut all = json!({ "num_predict": number(chosen, "answer-tokens").unwrap_or(most.into()) });
    for (id, name) in [
        ("context", "num_ctx"),
        ("gpu-layers", "num_gpu"),
        ("threads", "num_thread"),
        ("batch", "num_batch"),
    ] {
        if let Some(number) = number(chosen, id) {
            all[name] = number.into();
        }
    }
    if let Some(mmap) = chosen.get("mmap") {
        all["use_mmap"] = (mmap == "on").into();
    }
    for (name, value) in writing(chosen) {
        all[name] = value;
    }
    all
}

/// What the runner has to know, as words behind the line that loads a model.
pub(crate) fn for_runner(chosen: &Chosen) -> String {
    [
        "gpu-layers",
        "moe-layers",
        "precision",
        "flash-attention",
        "threads",
        "batch",
        "mmap",
    ]
    .into_iter()
    .filter_map(|id| {
        let value = chosen.get(id)?;
        let value = value.as_str().map_or_else(|| value.to_string(), Into::into);
        Some(format!(" {id}={value}"))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(value: Value) -> Chosen {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn only_known_options_within_their_limits_are_accepted() {
        let all = [Engine::LlamaCpp, Engine::KoboldCpp];
        for engine in all {
            for good in [
                json!({}),
                json!({ "context": "4096", "gpu-layers": 0, "temperature": 0.7, "top-p": 1 }),
                json!({ "precision": "q8_0", "flash-attention": "on" }),
                json!({ "precision": "f16", "flash-attention": "off" }),
            ] {
                assert_eq!(check(engine, &chosen(good.clone())), Ok(()), "{good}");
            }
            for bad in [
                json!({ "context": "5000" }),
                json!({ "context": 4096 }),
                json!({ "gpu-layers": -1 }),
                json!({ "gpu-layers": 1.5 }),
                json!({ "gpu-layers": "5 --rpc" }),
                json!({ "temperature": 2.01 }),
                json!({ "temperature": null }),
                json!({ "host": "0.0.0.0" }),
            ] {
                assert_eq!(check(engine, &chosen(bad.clone())), Err("bad-option"), "{bad}");
            }
            let clash = json!({ "precision": "q4_0", "flash-attention": "off" });
            assert_eq!(check(engine, &chosen(clash)), Err("precision-needs-flash"));
        }
        assert_eq!(check(Engine::Ollama, &chosen(json!({ "dry": 1 }))), Err("bad-option"));
    }

    #[test]
    fn every_engine_gets_them_in_its_own_words() {
        let some = chosen(json!({ "context": "4096", "gpu-layers": 5, "mmap": "off", "top-k": 9, "seed": 3 }));
        assert_eq!(
            for_ollama(&some, 100),
            json!({ "num_predict": 100, "num_ctx": 4096, "num_gpu": 5, "use_mmap": false, "top_k": 9, "seed": 3 })
        );
        assert_eq!(for_runner(&some), " gpu-layers=5 mmap=off");
        assert_eq!(for_runner(&Chosen::new()), "");
    }
}
