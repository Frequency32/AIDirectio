//! The language of the window and of what the system shows for us: the icon's menu, questions, and windows for choosing
//! a file. The words are in `app/src/languages`, and `app/src/lib/language.svelte.ts` has the same rules for the page.

use std::{collections::HashMap, env, fs, path::PathBuf, sync::RwLock};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{closing, engines::replace, options};

const ENGLISH: &str = "en";
const LATIN_AMERICA: &str = "es-419";
const FILES: [(&str, &str); 8] = [
    ("de", include_str!("../../src/languages/de.json")),
    ("es-ES", include_str!("../../src/languages/es-ES.json")),
    (LATIN_AMERICA, include_str!("../../src/languages/es-419.json")),
    ("fr", include_str!("../../src/languages/fr.json")),
    ("pt-BR", include_str!("../../src/languages/pt-BR.json")),
    ("pt-PT", include_str!("../../src/languages/pt-PT.json")),
    ("zh-Hans", include_str!("../../src/languages/zh-Hans.json")),
    ("zh-Hant", include_str!("../../src/languages/zh-Hant.json")),
];

type Words = HashMap<String, String>;
/// The words in use. Empty for English.
static WORDS: RwLock<Option<Words>> = RwLock::new(None);

fn known(id: &str) -> Option<&'static str> {
    let mut all = FILES.iter().map(|(id, _)| *id).chain([ENGLISH]);
    all.find(|one| *one == id)
}

fn words(language: &str) -> Words {
    let file = |id: &str| -> Words {
        let text = FILES.iter().find(|(one, _)| *one == id).map_or("{}", |(_, text)| text);
        serde_json::from_str(text).unwrap_or_default()
    };
    if language == LATIN_AMERICA {
        // It has only what differs from Spain's.
        let mut all = file("es-ES");
        all.extend(file(language));
        return all;
    }
    file(language)
}

/// A text in the chosen language, or in English if it has none.
pub fn say(text: &str) -> String {
    let words = WORDS.read().expect("no panics");
    let found = words.as_ref().and_then(|words| words.get(text));
    found.cloned().unwrap_or_else(|| text.into())
}

/// The language here for a name such as `pt_BR.UTF-8`.
fn matching(tag: &str) -> Option<&'static str> {
    let tag = tag.to_lowercase();
    let mut parts = tag.split(['.', '@']).next()?.split(['-', '_']);
    let base = parts.next()?;
    let rest: Vec<&str> = parts.collect();
    let has = |one: &str| rest.contains(&one);
    Some(match base {
        "en" => ENGLISH,
        "de" => "de",
        "fr" => "fr",
        "pt" if has("br") => "pt-BR",
        "pt" => "pt-PT",
        "es" if rest.is_empty() || has("es") => "es-ES",
        "es" => LATIN_AMERICA,
        "zh" if !has("hans") && ["hant", "tw", "hk", "mo"].into_iter().any(has) => "zh-Hant",
        "zh" => "zh-Hans",
        _ => return None,
    })
}

/// The system's language. If it isn't here, the next one the user wants, and English in the end.
fn system(variable: impl Fn(&str) -> Option<String>) -> &'static str {
    let set = |name: &str| variable(name).filter(|value| !value.is_empty());
    let Some(main) = set("LC_ALL").or_else(|| set("LC_MESSAGES")).or_else(|| set("LANG")) else {
        return ENGLISH;
    };
    // Then the list of wishes doesn't count either.
    if main == "C" || main == "POSIX" || main.starts_with("C.") {
        return ENGLISH;
    }
    let wishes = set("LANGUAGE").unwrap_or_default();
    let mut all = wishes.split(':').chain([main.as_str()]);
    all.find_map(matching).unwrap_or(ENGLISH)
}

fn setting(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("language"))
}

/// What the user chose. Nothing: as the system has it.
fn chosen(app: &AppHandle) -> Option<&'static str> {
    known(fs::read_to_string(setting(app)?).ok()?.trim())
}

#[derive(Serialize)]
pub struct Language {
    chosen: &'static str,
    system: &'static str,
}

#[tauri::command]
pub fn language(app: AppHandle) -> Language {
    Language {
        chosen: chosen(&app).unwrap_or_default(),
        system: system(|name| env::var(name).ok()),
    }
}

/// Reads the words. Before anything is shown.
pub fn begin(app: &AppHandle) {
    let now = chosen(app).unwrap_or_else(|| system(|name| env::var(name).ok()));
    *WORDS.write().expect("no panics") = (now != ENGLISH).then(|| words(now));
}

/// Remembers the language. Empty: as the system has it.
#[tauri::command(async)]
pub fn choose_language(app: AppHandle, language: &str) -> Result<(), &'static str> {
    let language = if language.is_empty() {
        ""
    } else {
        known(language).ok_or("failed")?
    };
    replace(&setting(&app).ok_or("disk")?, language.as_bytes()).map_err(|_| "disk")?;
    begin(&app);
    closing::rename(&app);
    options::rename(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_of_the_system_is_found() {
        let of = |list: &[(&str, &str)]| {
            let list: HashMap<String, String> = list.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect();
            system(|name| list.get(name).cloned())
        };
        for (locale, id) in [
            ("pt_PT.UTF-8", "pt-PT"),
            ("pt_AO.UTF-8", "pt-PT"),
            ("pt_BR.UTF-8", "pt-BR"),
            ("es_ES.UTF-8@euro", "es-ES"),
            ("es_MX.UTF-8", "es-419"),
            ("de_AT.UTF-8", "de"),
            ("fr_CA.UTF-8", "fr"),
            ("zh_CN.UTF-8", "zh-Hans"),
            ("zh_SG.UTF-8", "zh-Hans"),
            ("zh_TW.UTF-8", "zh-Hant"),
            ("zh_HK.UTF-8", "zh-Hant"),
            ("zh_Hant_TW", "zh-Hant"),
            ("en_AU.UTF-8", "en"),
            ("it_IT.UTF-8", "en"),
            ("C.UTF-8", "en"),
        ] {
            assert_eq!(of(&[("LANG", locale)]), id, "{locale}");
        }
        assert_eq!(of(&[]), "en");
        // The first wish that is here.
        assert_eq!(of(&[("LANG", "it_IT.UTF-8"), ("LANGUAGE", "it:pt_BR:de")]), "pt-BR");
        assert_eq!(of(&[("LANG", "C"), ("LANGUAGE", "de")]), "en");
        assert_eq!(of(&[("LANG", "de_DE.UTF-8"), ("LC_ALL", "fr_FR.UTF-8")]), "fr");
    }

    #[test]
    fn every_language_has_the_words_of_the_system_windows() {
        let sources = [
            include_str!("closing.rs"),
            include_str!("models.rs"),
            include_str!("log.rs"),
            include_str!("options.rs"),
        ];
        let mut texts = 0;
        for text in sources.iter().flat_map(|source| source.split("say(\"").skip(1)) {
            let text = text.split('"').next().unwrap();
            texts += 1;
            for (id, _) in FILES {
                assert!(words(id).contains_key(text), "{id}: {text}");
            }
        }
        assert!(texts > 12, "{texts}");
    }

    #[test]
    fn only_languages_that_are_here_count() {
        assert_eq!(known("de"), Some("de"));
        assert_eq!(known("en"), Some("en"));
        assert_eq!((known(""), known("../de"), known("it")), (None, None, None));
        for (id, text) in FILES {
            assert!(serde_json::from_str::<Words>(text).is_ok(), "{id}");
        }
    }
}
