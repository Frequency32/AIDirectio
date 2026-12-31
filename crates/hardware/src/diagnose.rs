//! What the facts mean. No file or program is touched here.

use crate::{Card, Driver, Family, Generation, Guide, Report, System};

#[derive(Debug, Clone)]
pub struct Facts {
    pub system: System,
    pub cards: Vec<CardFacts>,
    /// The version of NVIDIA's driver that is running now.
    pub running: Option<String>,
    /// The version installed for the running kernel, which is used from the next start.
    pub installed: Option<String>,
    /// The installed driver's file is newer than the last start of the computer.
    pub installed_since_start: bool,
    pub installed_for_other_kernel: bool,
    /// The kernel refuses drivers that aren't signed by someone it trusts.
    pub signatures_required: bool,
    pub cuda_library: bool,
    pub answers: Answers,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CardFacts {
    /// The PCI address, such as `0000:01:00.0`.
    pub address: String,
    pub device: u16,
    /// From the system's list of PCI names.
    pub name: Option<String>,
    pub asleep: bool,
}

/// What `nvidia-smi` said.
#[derive(Debug, Clone, PartialEq)]
pub enum Answers {
    Cards(Vec<Answer>),
    /// The running driver and its libraries are from different versions.
    Mismatch,
    Failed,
    NotInstalled,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub address: String,
    pub name: String,
    pub memory_mib: Option<u64>,
    /// The compute capability, such as (8, 9).
    pub capability: Option<(u32, u32)>,
}

pub fn report(facts: Facts) -> Report {
    // With several cards, the one with the most memory that answers; without an answer, the newest.
    let answers = if let Answers::Cards(answers) = &facts.answers {
        answers.as_slice()
    } else {
        &[]
    };
    let answer_of = |card: &CardFacts| answers.iter().find(|answer| answer.address == card.address);
    let card = facts
        .cards
        .iter()
        .max_by_key(|card| (answer_of(card).map(|answer| answer.memory_mib), card.device));
    let answer = card.and_then(answer_of);
    let driver = card.map_or(Driver::NoCard, |card| driver(&facts, card, answer));
    Report {
        guide: guide(facts.system.family, driver),
        card: card.map(|card| Card {
            name: answer.map(|answer| answer.name.clone()).or_else(|| card.name.clone()),
            memory_mib: answer.and_then(|answer| answer.memory_mib),
            driver_version: facts.running.clone(),
            generation: generation(card.device),
            asleep: card.asleep,
        }),
        driver,
        system: facts.system,
    }
}

fn driver(facts: &Facts, card: &CardFacts, answer: Option<&Answer>) -> Driver {
    let capability = answer.and_then(|answer| answer.capability);
    if generation(card.device) == Generation::TooOld || capability.is_some_and(|capability| capability < (5, 0)) {
        return Driver::CardTooOld;
    }
    let Some(running) = &facts.running else {
        return match &facts.installed {
            Some(_) if facts.installed_since_start => Driver::Restart,
            Some(_) if facts.signatures_required => Driver::Blocked,
            Some(_) => Driver::NotRunning,
            None if facts.installed_for_other_kernel => Driver::OtherKernel,
            None => Driver::Missing,
        };
    };
    let updated = facts.installed.as_ref().is_some_and(|installed| installed != running);
    if updated || facts.answers == Answers::Mismatch {
        return Driver::Restart;
    }
    if !facts.cuda_library || facts.answers == Answers::NotInstalled {
        return Driver::Incomplete;
    }
    if answer.is_none() {
        return Driver::Silent;
    }
    // https://docs.ollama.com/gpu: 550 or newer, and 570 or newer for compute capability 5.0 through 6.2.
    let needed = if capability.is_some_and(|capability| capability <= (6, 2)) {
        570
    } else {
        550
    };
    match running.split('.').next().and_then(|major| major.parse::<u32>().ok()) {
        Some(major) if major < needed => Driver::Outdated,
        _ => Driver::Ready,
    }
}

/// By PCI device number, which NVIDIA hands out in blocks: Maxwell begins at 1340 and Turing at 1e00.
fn generation(device: u16) -> Generation {
    match device {
        0x1e00.. => Generation::Current,
        // 15f0 to 15ff is the Pascal P100; it lies inside this block too.
        0x1340.. => Generation::Older,
        _ => Generation::TooOld,
    }
}

fn guide(family: Family, driver: Driver) -> Option<Guide> {
    match driver {
        Driver::Ready | Driver::NoCard | Driver::CardTooOld | Driver::Restart => None,
        Driver::Blocked => match family {
            Family::Fedora => Some(Guide::FedoraSecureBoot),
            Family::Debian => Some(Guide::DebianSecureBoot),
            Family::Ubuntu => Some(Guide::UbuntuDriver),
            Family::Arch => Some(Guide::ArchDriver),
            Family::Other => None,
        },
        _ => match family {
            Family::Fedora => Some(Guide::FedoraDriver),
            Family::Debian => Some(Guide::DebianDriver),
            Family::Ubuntu => Some(Guide::UbuntuDriver),
            Family::Arch => Some(Guide::ArchDriver),
            Family::Other => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDRESS: &str = "0000:01:00.0";

    /// A laptop with an RTX 4060 where everything works. Each test breaks one thing.
    fn healthy() -> Facts {
        Facts {
            system: System {
                name: "Fedora Linux 45".into(),
                family: Family::Fedora,
                processor: None,
                threads: 8,
                memory_mib: None,
                disk_free_mib: None,
                secure_boot: true,
            },
            cards: vec![CardFacts {
                address: ADDRESS.into(),
                device: 0x28e0,
                name: Some("From list".into()),
                asleep: false,
            }],
            running: Some("620.85.02".into()),
            installed: Some("620.85.02".into()),
            installed_since_start: false,
            installed_for_other_kernel: true,
            signatures_required: true,
            cuda_library: true,
            answers: Answers::Cards(vec![answer(ADDRESS, 8188, (8, 9))]),
        }
    }

    fn answer(address: &str, memory: u64, capability: (u32, u32)) -> Answer {
        Answer {
            address: address.into(),
            name: "From driver".into(),
            memory_mib: Some(memory),
            capability: Some(capability),
        }
    }

    fn stopped() -> Facts {
        Facts {
            running: None,
            answers: Answers::Failed,
            ..healthy()
        }
    }

    #[test]
    fn a_working_card_is_ready() {
        let report = report(healthy());
        assert_eq!((report.driver, report.guide), (Driver::Ready, None));
        let card = report.card.unwrap();
        assert_eq!(
            (card.name.as_deref(), card.memory_mib),
            (Some("From driver"), Some(8188))
        );
    }

    #[test]
    fn each_fault_gets_its_own_answer() {
        let cases = [
            (
                Driver::NoCard,
                Facts {
                    cards: vec![],
                    ..healthy()
                },
            ),
            (
                Driver::Missing,
                Facts {
                    installed: None,
                    installed_for_other_kernel: false,
                    ..stopped()
                },
            ),
            (
                Driver::OtherKernel,
                Facts {
                    installed: None,
                    ..stopped()
                },
            ),
            (Driver::Blocked, stopped()),
            (
                Driver::NotRunning,
                Facts {
                    signatures_required: false,
                    ..stopped()
                },
            ),
            // Just installed: a restart comes first, even with Secure Boot on.
            (
                Driver::Restart,
                Facts {
                    installed_since_start: true,
                    ..stopped()
                },
            ),
            (
                Driver::Restart,
                Facts {
                    installed: Some("625.10".into()),
                    ..healthy()
                },
            ),
            (
                Driver::Restart,
                Facts {
                    answers: Answers::Mismatch,
                    ..healthy()
                },
            ),
            (
                Driver::Incomplete,
                Facts {
                    cuda_library: false,
                    ..healthy()
                },
            ),
            (
                Driver::Incomplete,
                Facts {
                    answers: Answers::NotInstalled,
                    ..healthy()
                },
            ),
            (
                Driver::Silent,
                Facts {
                    answers: Answers::Failed,
                    ..healthy()
                },
            ),
            (
                Driver::Silent,
                Facts {
                    answers: Answers::Cards(vec![]),
                    ..healthy()
                },
            ),
        ];
        for (expected, facts) in cases {
            assert_eq!(report(facts.clone()).driver, expected, "{facts:?}");
        }
    }

    #[test]
    fn a_running_driver_without_its_file_still_works() {
        // Arch deletes the running kernel's drivers when the kernel is updated.
        assert_eq!(
            report(Facts {
                installed: None,
                ..healthy()
            })
            .driver,
            Driver::Ready
        );
    }

    #[test]
    fn older_cards_need_a_newer_driver() {
        let with = |version: &str, capability| {
            let version = Some(version.to_string());
            let answers = Answers::Cards(vec![answer(ADDRESS, 8000, capability)]);
            report(Facts {
                running: version.clone(),
                installed: version,
                answers,
                ..healthy()
            })
            .driver
        };
        assert_eq!(with("549.99", (8, 9)), Driver::Outdated);
        assert_eq!(with("550.10", (8, 9)), Driver::Ready);
        assert_eq!(with("569.10", (6, 1)), Driver::Outdated);
        assert_eq!(with("570.10", (6, 1)), Driver::Ready);
        assert_eq!(with("580.10", (3, 5)), Driver::CardTooOld);
    }

    #[test]
    fn card_generations() {
        for (device, expected) in [
            (0x1180, Generation::TooOld),  // GTX 680
            (0x1381, Generation::Older),   // GTX 750
            (0x15f8, Generation::Older),   // Tesla P100
            (0x1b80, Generation::Older),   // GTX 1080
            (0x1e04, Generation::Current), // RTX 2080 Ti
            (0x2184, Generation::Current), // GTX 1660
            (0x2c02, Generation::Current), // RTX 5080
        ] {
            assert_eq!(generation(device), expected, "{device:x}");
        }
        let card = CardFacts {
            device: 0x1180,
            ..healthy().cards.remove(0)
        };
        assert_eq!(
            report(Facts {
                cards: vec![card],
                ..stopped()
            })
            .driver,
            Driver::CardTooOld
        );
    }

    #[test]
    fn of_two_cards_the_one_with_more_memory_is_used() {
        let mut facts = healthy();
        facts.cards.push(CardFacts {
            address: "0000:02:00.0".into(),
            device: 0x2204,
            name: None,
            asleep: false,
        });
        facts.answers = Answers::Cards(vec![
            answer(ADDRESS, 8188, (8, 9)),
            answer("0000:02:00.0", 24576, (8, 6)),
        ]);
        assert_eq!(report(facts).card.unwrap().memory_mib, Some(24576));
    }

    #[test]
    fn unsupported_systems_get_no_guide() {
        let mut facts = stopped();
        facts.system.family = Family::Other;
        assert_eq!(report(facts).guide, None);
        assert_eq!(report(stopped()).guide, Some(Guide::FedoraSecureBoot));
    }
}
