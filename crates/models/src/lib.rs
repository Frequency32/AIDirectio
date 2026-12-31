//! The models AIDirectio suggests, and how well any model suits a computer.
//!
//! Each entry names one exact file by size and fingerprint. The files, templates and settings are the ones Ollama's
//! library publishes for the same model (`https://registry.ollama.ai/v2/library/<name>/manifests/<tag>`); only pictures
//! and helper ("draft") models are left out for now.

pub mod own;

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub maker: &'static str,
    pub license: &'static str,
    pub good_for: &'static str,
    /// Its name in Ollama's library.
    #[serde(skip)]
    pub library: &'static str,
    pub size: u64,
    #[serde(skip)]
    pub sha256: &'static str,
    /// Ollama's names for how this model's questions and answers are written, if it has them.
    #[serde(skip)]
    pub renderer: Option<&'static str>,
    #[serde(skip)]
    pub parser: Option<&'static str>,
    /// Without one, Ollama uses the template inside the file.
    #[serde(skip)]
    pub template: Option<&'static str>,
    /// The maker's settings, and how much of a conversation the model keeps in mind (`num_ctx`).
    #[serde(skip)]
    pub parameters: &'static str,
    /// What it needs to run completely on the card, if that was measured.
    #[serde(skip)]
    pub card_mib: Option<u64>,
    /// Uses only a small part of itself for each word ("mixture of experts"), so it stays usable when most of it is in
    /// the computer's ordinary memory.
    #[serde(skip)]
    pub shares_well: bool,
}

impl Model {
    pub fn url(&self) -> String {
        format!(
            "https://registry.ollama.ai/v2/library/{}/blobs/sha256:{}",
            self.library, self.sha256
        )
    }
}

/// From simple to clever. The suggestions depend on this order.
pub static MODELS: &[Model] = &[
    Model {
        id: "qwen3.5-0.8b",
        name: "Qwen 3.5 0.8B",
        maker: "Alibaba",
        license: "Apache 2.0",
        good_for: "Simple questions, on almost any computer.",
        library: "qwen3.5",
        size: 811_843_520,
        sha256: "889ea3b9143cdc32146c7d530ce5f3d452ec18069086f6f4167ce9ae72a9691f",
        renderer: Some("qwen3.5"),
        parser: Some("qwen3.5"),
        template: Some("{{ .Prompt }}"),
        parameters: r#"{"num_ctx":8192,"presence_penalty":1.5,"temperature":1,"top_k":20,"top_p":0.95}"#,
        card_mib: Some(1104),
        shares_well: false,
    },
    Model {
        id: "qwen3.5-2b",
        name: "Qwen 3.5 2B",
        maker: "Alibaba",
        license: "Apache 2.0",
        good_for: "Short answers and simple rewriting.",
        library: "qwen3.5",
        size: 2_012_012_448,
        sha256: "e8bf47d40c5ba68baf8f3e503ee36710da6e8641cb0a670a508cff5b3f0cfbf7",
        renderer: Some("qwen3.5"),
        parser: Some("qwen3.5"),
        template: Some("{{ .Prompt }}"),
        parameters: r#"{"num_ctx":8192,"presence_penalty":1.5,"temperature":1,"top_k":20,"top_p":0.95}"#,
        card_mib: Some(2262),
        shares_well: false,
    },
    Model {
        id: "qwen3.5-4b",
        name: "Qwen 3.5 4B",
        maker: "Alibaba",
        license: "Apache 2.0",
        good_for: "Quick answers. Uses little memory.",
        library: "qwen3.5",
        size: 2_648_593_216,
        sha256: "a9d0a3e1d8c91732a3812becd31f8d4a8ff57414903f226306069f0437e2ac50",
        renderer: Some("qwen3.5"),
        parser: Some("qwen3.5"),
        template: Some("{{ .Prompt }}"),
        parameters: r#"{"num_ctx":8192,"presence_penalty":1.5,"temperature":1,"top_k":20,"top_p":0.95}"#,
        card_mib: Some(3104),
        shares_well: false,
    },
    Model {
        id: "gemma4-e2b",
        name: "Gemma 4 E2B",
        maker: "Google",
        license: "Apache 2.0",
        good_for: "Quick answers in many languages.",
        library: "gemma4",
        size: 3_502_493_472,
        sha256: "6dd7ac24fe13a238898e16e253ebc7a72fa27fb83f2658c2f6c241df3af5937d",
        renderer: Some("gemma4"),
        parser: Some("gemma4"),
        template: Some("{{ .Prompt }}"),
        parameters: r#"{"num_ctx":8192,"temperature":1,"top_k":64,"top_p":0.95}"#,
        card_mib: Some(1844),
        shares_well: false,
    },
    Model {
        id: "gemma4-e4b",
        name: "Gemma 4 E4B",
        maker: "Google",
        license: "Apache 2.0",
        good_for: "Friendly writing and many languages.",
        library: "gemma4",
        size: 5_493_439_296,
        sha256: "370c2879f17648d337b0ab4e208fdce348e24d1060064e93d7645daafd56d39c",
        renderer: Some("gemma4"),
        parser: Some("gemma4"),
        template: Some("{{ .Prompt }}"),
        parameters: r#"{"num_ctx":8192,"temperature":1,"top_k":64,"top_p":0.95}"#,
        card_mib: Some(3436),
        shares_well: false,
    },
    Model {
        id: "qwen3.5-9b",
        name: "Qwen 3.5 9B",
        maker: "Alibaba",
        license: "Apache 2.0",
        good_for: "Questions, writing and summaries.",
        library: "qwen3.5",
        size: 5_629_109_120,
        sha256: "02d45dc1cf451ba2475ac33b301c2dd8f985abe4c182ce04a1f2f5bf0260278d",
        renderer: Some("qwen3.5"),
        parser: Some("qwen3.5"),
        template: Some("{{ .Prompt }}"),
        parameters: r#"{"num_ctx":8192,"presence_penalty":1.5,"temperature":1,"top_k":20,"top_p":0.95}"#,
        card_mib: Some(5346),
        shares_well: false,
    },
    Model {
        id: "gemma4-12b",
        name: "Gemma 4 12B",
        maker: "Google",
        license: "Apache 2.0",
        good_for: "Longer texts and many languages.",
        library: "gemma4",
        size: 7_381_383_680,
        sha256: "bb722270d54346adc198f213851dbe0207e87c3ecf2a0aff4d92262726215391",
        renderer: Some("gemma4"),
        parser: Some("gemma4"),
        template: Some("{{ .Prompt }}"),
        parameters: r#"{"num_ctx":8192,"temperature":1,"top_k":64,"top_p":0.95}"#,
        card_mib: None,
        shares_well: false,
    },
    Model {
        id: "gpt-oss-20b",
        name: "gpt-oss 20B",
        maker: "OpenAI",
        license: "Apache 2.0",
        good_for: "Harder questions and longer reasoning.",
        library: "gpt-oss",
        size: 13_793_422_816,
        sha256: "8ecb5d4ad6172c63f9cbf1a07a04e525985a8a11a6e516da02b674c4010de716",
        renderer: None,
        parser: None,
        template: Some(include_str!("gpt-oss.template")),
        parameters: r#"{"num_ctx":8192,"temperature":1}"#,
        card_mib: None,
        shares_well: true,
    },
    Model {
        id: "gemma4-26b",
        name: "Gemma 4 26B",
        maker: "Google",
        license: "Apache 2.0",
        good_for: "Careful writing and many languages.",
        library: "gemma4",
        size: 17_074_419_072,
        sha256: "a8bdd07a49b895083bb1420bb895ad9ab3e3b8f7d5cc42c7582ca0fa765eede2",
        renderer: Some("gemma4"),
        parser: Some("gemma4"),
        template: Some("{{ .Prompt }}"),
        parameters: r#"{"num_ctx":8192,"temperature":1,"top_k":64,"top_p":0.95}"#,
        card_mib: None,
        shares_well: true,
    },
    Model {
        id: "qwen3.8-27b",
        name: "Qwen 3.8 27B",
        maker: "Alibaba",
        license: "Apache 2.0",
        good_for: "Hard questions, for big graphics cards.",
        library: "qwen3.8",
        size: 16_810_714_464,
        sha256: "f5f1dd8920d417aac2718b0bda3403da274301efdd6760b4f0f4b864ff2ad57d",
        renderer: Some("qwen3.8"),
        parser: Some("qwen3.5"),
        template: None,
        parameters: r#"{"num_ctx":8192,"min_p":0,"presence_penalty":0,"repeat_penalty":1,"temperature":1,"top_k":20,"top_p":0.95}"#,
        card_mib: None,
        shares_well: false,
    },
    Model {
        id: "gemma4-31b",
        name: "Gemma 4 31B",
        maker: "Google",
        license: "Apache 2.0",
        good_for: "Careful writing, for big graphics cards.",
        library: "gemma4",
        size: 18_670_033_120,
        sha256: "cd20f2b3f2e30239023189c04e65754b0cc7c38959665ac727461ee470df16cf",
        renderer: Some("gemma4"),
        parser: Some("gemma4"),
        template: Some("{{ .Prompt }}"),
        parameters: r#"{"num_ctx":8192,"temperature":1,"top_k":64,"top_p":0.95}"#,
        card_mib: None,
        shares_well: false,
    },
    Model {
        id: "glm-4.7-flash",
        name: "GLM 4.7 Flash",
        maker: "Z.ai",
        license: "MIT",
        good_for: "Programming and step-by-step tasks.",
        library: "glm-4.7-flash",
        size: 19_019_269_280,
        sha256: "9eba2761cf0b88b8bc11a065a7b5b47f1b13ce820e8e492cb1010b450f9ec950",
        renderer: Some("glm-4.7"),
        parser: Some("glm-4.7"),
        template: None,
        parameters: r#"{"num_ctx":8192,"min_p":0.01,"repeat_penalty":1,"temperature":1,"top_p":0.95}"#,
        card_mib: None,
        shares_well: true,
    },
    Model {
        id: "qwen3.6-35b",
        name: "Qwen 3.6 35B",
        maker: "Alibaba",
        license: "Apache 2.0",
        good_for: "Hard questions and programming.",
        library: "qwen3.6",
        size: 21_718_480_960,
        sha256: "d372de8e934898a59e6ccfabc3368474711384d8f1fd4d22d87a3f0a45400cdc",
        renderer: Some("qwen3.5"),
        parser: Some("qwen3.5"),
        template: None,
        parameters: r#"{"num_ctx":8192,"min_p":0,"presence_penalty":1.5,"repeat_penalty":1,"temperature":1,"top_k":20,"top_p":0.95}"#,
        card_mib: None,
        shares_well: true,
    },
    Model {
        id: "gpt-oss-120b",
        name: "gpt-oss 120B",
        maker: "OpenAI",
        license: "Apache 2.0",
        good_for: "Very hard questions. Needs a lot of memory.",
        library: "gpt-oss",
        size: 65_369_800_832,
        sha256: "a5b03e4c678e1671191c0115861445b61529f518e751ce38a2bb6030cca9b1d0",
        renderer: None,
        parser: None,
        template: Some(include_str!("gpt-oss.template")),
        parameters: r#"{"num_ctx":8192,"temperature":1}"#,
        card_mib: None,
        shares_well: true,
    },
    Model {
        id: "qwen3.5-122b",
        name: "Qwen 3.5 122B",
        maker: "Alibaba",
        license: "Apache 2.0",
        good_for: "The hardest questions. Needs a lot of memory.",
        library: "qwen3.5",
        size: 81_370_024_480,
        sha256: "93c83617a40560a61cda911ee327efdb5b5fbd39caa8b777a4ec565c0af1af3d",
        renderer: Some("qwen3.5"),
        parser: Some("qwen3.5"),
        template: None,
        parameters: r#"{"num_ctx":8192,"temperature":1,"top_k":20,"top_p":0.95}"#,
        card_mib: None,
        shares_well: true,
    },
];

pub fn find(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|model| model.id == id)
}

/// The memory a computer has for models. `card_mib` only for a card that is ready to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Computer {
    pub card_mib: Option<u64>,
    pub memory_mib: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fit {
    /// Runs completely on the graphics card.
    Card,
    /// Runs partly or completely in ordinary memory, but is made so that this works well.
    Shared,
    /// Works, but slowly: the processor does much or all of it.
    Slow,
    TooBig,
}

impl Computer {
    fn fit(self, size: u64, card_need: Option<u64>, shares_well: bool) -> Fit {
        let size = size >> 20;
        // Estimate: the file, the conversation and working room. The measured models needed less.
        let card_need = card_need.unwrap_or(size + size / 12 + 700);
        // The desktop and other programs need some of the card too.
        if self.card_mib.is_some_and(|card| card_need + 1024 <= card) {
            Fit::Card
        // The rest of the computer keeps an eighth of the memory, or 4 GB if that is more.
        } else if self
            .memory_mib
            .is_some_and(|memory| size + (memory / 8).max(4096) > memory)
        {
            Fit::TooBig
        } else if shares_well {
            Fit::Shared
        } else {
            Fit::Slow
        }
    }

    /// For a model that isn't on the list, where only the size of the file is known.
    pub fn fit_of_file(self, size: u64) -> Fit {
        self.fit(size, None, false)
    }

    /// Every model on the list, how it suits this computer, and what it is suggested for.
    pub fn offers(self) -> Vec<Offer> {
        let mut offers: Vec<_> = MODELS
            .iter()
            .map(|model| Offer {
                fit: self.fit(model.size, model.card_mib, model.shares_well),
                model,
                suggested: None,
            })
            .collect();
        // The cleverest that runs completely on the card. Without one, a small model is the least slow.
        const SMALL: u64 = 3_000_000_000;
        let balanced = offers.iter().rposition(|one| one.fit == Fit::Card).or_else(|| {
            offers
                .iter()
                .rposition(|one| one.fit != Fit::TooBig && one.model.size <= SMALL)
        });
        let Some(balanced) = balanced else { return offers };
        // At most half as big, so about twice as fast.
        let half = offers[balanced].model.size / 2;
        let fastest = offers[..balanced].iter().rposition(|one| one.model.size <= half);
        let smartest = offers
            .iter()
            .rposition(|one| matches!(one.fit, Fit::Card | Fit::Shared));
        offers[balanced].suggested = Some(Purpose::Balanced);
        if let Some(fastest) = fastest {
            offers[fastest].suggested = Some(Purpose::Fastest);
        }
        if let Some(smartest) = smartest.filter(|smartest| *smartest > balanced) {
            offers[smartest].suggested = Some(Purpose::Smartest);
        }
        offers
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Purpose {
    Fastest,
    Balanced,
    Smartest,
}

#[derive(Debug, Clone, Serialize)]
pub struct Offer {
    #[serde(flatten)]
    pub model: &'static Model,
    pub fit: Fit,
    pub suggested: Option<Purpose>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fastest, balanced, smartest.
    fn suggested(card_mib: Option<u64>, memory_mib: u64) -> [&'static str; 3] {
        let memory_mib = Some(memory_mib);
        let offers = Computer { card_mib, memory_mib }.offers();
        [Purpose::Fastest, Purpose::Balanced, Purpose::Smartest].map(|purpose| {
            let mut found = offers.iter().filter(|one| one.suggested == Some(purpose));
            let first = found.next().map_or("", |one| one.model.id);
            assert!(found.next().is_none());
            first
        })
    }

    #[test]
    fn suggestions_grow_with_the_computer() {
        assert_eq!(
            suggested(Some(8188), 96_155),
            ["qwen3.5-4b", "qwen3.5-9b", "qwen3.5-122b"]
        );
        assert_eq!(
            suggested(Some(8188), 64_000),
            ["qwen3.5-4b", "qwen3.5-9b", "qwen3.6-35b"]
        );
        assert_eq!(
            suggested(Some(8188), 32_000),
            ["qwen3.5-4b", "qwen3.5-9b", "qwen3.6-35b"]
        );
        assert_eq!(suggested(Some(8188), 16_000), ["qwen3.5-4b", "qwen3.5-9b", ""]);
        assert_eq!(suggested(Some(4096), 16_000), ["qwen3.5-0.8b", "gemma4-e2b", ""]);
        assert_eq!(
            suggested(Some(12_288), 32_000),
            ["gemma4-e2b", "gemma4-12b", "qwen3.6-35b"]
        );
        assert_eq!(suggested(Some(24_564), 64_000), ["gemma4-12b", "qwen3.6-35b", ""]);
        assert_eq!(suggested(None, 32_000), ["qwen3.5-0.8b", "qwen3.5-4b", "qwen3.6-35b"]);
        assert_eq!(suggested(None, 8_000), ["qwen3.5-0.8b", "qwen3.5-4b", ""]);
        assert_eq!(suggested(None, 4_000), ["", "", ""]);
    }

    #[test]
    fn a_file_from_elsewhere_is_judged_by_its_size() {
        let computer = Computer {
            card_mib: Some(8188),
            memory_mib: Some(32_000),
        };
        assert_eq!(
            [4, 10, 40].map(|gb| computer.fit_of_file(gb << 30)),
            [Fit::Card, Fit::Slow, Fit::TooBig]
        );
        let unknown = Computer {
            card_mib: None,
            memory_mib: None,
        };
        assert_eq!(unknown.fit_of_file(4 << 30), Fit::Slow);
    }

    #[test]
    fn every_entry_is_complete() {
        for (index, model) in MODELS.iter().enumerate() {
            assert!(model.sha256.len() == 64 && model.size > 0, "{}", model.id);
            assert!(
                MODELS[..index]
                    .iter()
                    .all(|other| other.id != model.id && other.sha256 != model.sha256)
            );
            let parameters: serde_json::Value = serde_json::from_str(model.parameters).unwrap();
            assert!(parameters["num_ctx"].is_u64());
        }
    }
}
