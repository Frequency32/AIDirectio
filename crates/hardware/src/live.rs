//! How busy the computer is right now. Like the rest of this crate it only reads.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use serde::Serialize;

use crate::probe::{Output, Probe};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Readings {
    /// Since the last look; nothing the first time.
    pub processor_percent: Option<u32>,
    pub memory_used_mib: Option<u64>,
    pub memory_mib: Option<u64>,
    /// `None` without an NVIDIA card or a running driver.
    pub card: Option<CardReadings>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CardReadings {
    /// Switched off to save power. Then there are no numbers, because asking would wake it.
    pub asleep: bool,
    pub name: Option<String>,
    pub percent: Option<f32>,
    pub used_mib: Option<f32>,
    pub memory_mib: Option<f32>,
    pub celsius: Option<f32>,
    pub watts: Option<f32>,
}

/// Every question keeps a laptop card from falling asleep, so an unused one is asked only this often.
const QUIET: Duration = Duration::from_secs(30);

pub struct Meter {
    probe: Probe,
    /// Busy and total time of the processor at the last look.
    processor: Option<(u64, u64)>,
    card: Option<(Instant, CardReadings)>,
}

impl Default for Meter {
    fn default() -> Self {
        Meter::new(Probe::here())
    }
}

impl Meter {
    pub(crate) fn new(probe: Probe) -> Self {
        Meter {
            probe,
            processor: None,
            card: None,
        }
    }

    /// `in_use`: a model is loaded, so the card is awake anyway.
    pub fn look(&mut self, in_use: bool) -> Readings {
        let before = self.processor;
        self.processor = self.probe.read("proc/stat").and_then(|text| processor(&text));
        let memory = self.probe.read("proc/meminfo").unwrap_or_default();
        let total = kib(&memory, "MemTotal:");
        Readings {
            processor_percent: before.zip(self.processor).and_then(|(before, now)| {
                let total = now.1.checked_sub(before.1).filter(|total| *total > 0)?;
                Some((now.0.saturating_sub(before.0) * 100 / total).min(100) as u32)
            }),
            memory_used_mib: total
                .zip(kib(&memory, "MemAvailable:"))
                .map(|(total, free)| total.saturating_sub(free) / 1024),
            memory_mib: total.map(|total| total / 1024),
            card: self.card(in_use),
        }
    }

    fn card(&mut self, in_use: bool) -> Option<CardReadings> {
        self.probe.read("sys/module/nvidia/version")?;
        let cards = self.probe.cards();
        if cards.is_empty() {
            return None;
        }
        if cards.iter().all(|card| card.asleep) {
            self.card = None;
            return Some(CardReadings {
                asleep: true,
                name: cards[0].name.clone(),
                ..Default::default()
            });
        }
        if let Some((when, known)) = &self.card
            && !in_use
            && known.percent == Some(0.0)
            && when.elapsed() < QUIET
        {
            return Some(known.clone());
        }
        let query = [
            "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw",
            "--format=csv,noheader,nounits",
        ];
        let answer = (self.probe.run)("nvidia-smi", &query).filter(|output: &Output| output.success)?;
        // The one with the most memory, which is the one Ollama prefers.
        let card = answer
            .text
            .lines()
            .filter_map(readings)
            .max_by(|one, two| one.memory_mib.unwrap_or(0.0).total_cmp(&two.memory_mib.unwrap_or(0.0)))?;
        self.card = Some((Instant::now(), card.clone()));
        Some(card)
    }
}

/// Free and total space, in bytes, where `path` is.
pub fn disk(path: &Path) -> Option<(u64, u64)> {
    let space = rustix::fs::statvfs(path).ok()?;
    Some((space.f_bavail * space.f_frsize, space.f_blocks * space.f_frsize))
}

/// `NVIDIA GeForce RTX 4060 Laptop GPU, 0, 5538, 8188, 53, 3.57`. What a card doesn't know is `[N/A]`.
fn readings(line: &str) -> Option<CardReadings> {
    let fields: Vec<_> = line.split(',').map(str::trim).collect();
    let [name, ref numbers @ ..] = fields[..] else {
        return None;
    };
    let number = |at: usize| numbers.get(at)?.parse::<f32>().ok().filter(|number| number.is_finite());
    (numbers.len() == 5).then(|| CardReadings {
        asleep: false,
        name: Some(name.into()),
        percent: number(0),
        used_mib: number(1),
        memory_mib: number(2),
        celsius: number(3),
        watts: number(4),
    })
}

/// Busy and total time from `cpu  user nice system idle iowait irq softirq steal guest guest_nice`. The last two are
/// already part of the first two.
fn processor(stat: &str) -> Option<(u64, u64)> {
    let line = stat.lines().find_map(|line| line.strip_prefix("cpu "))?;
    let times: Vec<u64> = line
        .split_whitespace()
        .take(8)
        .filter_map(|time| time.parse().ok())
        .collect();
    let total: u64 = times.iter().sum();
    let idle = times.get(3)? + times.get(4)?;
    Some((total - idle, total))
}

fn kib(memory: &str, name: &str) -> Option<u64> {
    let line = memory.lines().find_map(|line| line.strip_prefix(name))?;
    line.trim().strip_suffix("kB")?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::{
            Arc,
            atomic::{AtomicU32, Ordering::SeqCst},
        },
    };

    #[test]
    fn reads_a_busy_laptop_and_leaves_a_quiet_card_alone() {
        let root = std::env::temp_dir().join(format!("aidirectio-live-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let file = |path: &str, text: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        file("proc/stat", "cpu  100 0 100 700 100 0 0 0 50 0\ncpu0 1 1 1 1\n");
        file(
            "proc/meminfo",
            "MemTotal:       16777216 kB\nMemFree: 1 kB\nMemAvailable:   12582912 kB\n",
        );
        file("sys/module/nvidia/version", "620.85.02\n");
        let card = "sys/bus/pci/devices/0000:01:00.0";
        file(&format!("{card}/class"), "0x030000\n");
        file(&format!("{card}/vendor"), "0x10de\n");
        file(&format!("{card}/device"), "0x28e0\n");
        file(&format!("{card}/power/runtime_status"), "active\n");
        let asked = Arc::new(AtomicU32::new(0));
        let counting = Arc::clone(&asked);
        let mut meter = Meter::new(Probe {
            root: root.clone(),
            run: Box::new(move |program, _| {
                assert_eq!(program, "nvidia-smi");
                counting.fetch_add(1, SeqCst);
                Some(Output {
                    success: true,
                    text: "Small, 5, 1, 2048, 40, [N/A]\nBig, 0, 5538, 8188, 53.24, 3.57\n".into(),
                })
            }),
        });

        let first = meter.look(false);
        assert_eq!(first.processor_percent, None);
        assert_eq!((first.memory_used_mib, first.memory_mib), (Some(4096), Some(16384)));
        let big = first.card.unwrap();
        assert_eq!(
            (big.name.as_deref(), big.celsius, big.watts),
            (Some("Big"), Some(53.24), Some(3.57))
        );

        file("proc/stat", "cpu  130 0 120 850 100 0 0 0 80 0\n");
        assert_eq!(meter.look(false).processor_percent, Some(25));
        assert_eq!(asked.load(SeqCst), 1, "a quiet card is left alone");
        meter.look(true);
        assert_eq!(asked.load(SeqCst), 2, "but not while a model is loaded");

        file(&format!("{card}/power/runtime_status"), "suspended\n");
        assert!(meter.look(true).card.unwrap().asleep);
        assert_eq!(asked.load(SeqCst), 2, "and a sleeping one is never woken");
        fs::remove_dir_all(&root).unwrap();
        let nothing = meter.look(true);
        assert_eq!((nothing.card, nothing.memory_mib), (None, None));
    }

    #[test]
    fn unknown_numbers_stay_unknown() {
        let card = readings("Tesla, [N/A], 1, 2, [Not Supported], nan").unwrap();
        assert_eq!(
            (card.percent, card.used_mib, card.celsius, card.watts),
            (None, Some(1.0), None, None)
        );
        assert_eq!(readings("No devices were found"), None);
    }
}
