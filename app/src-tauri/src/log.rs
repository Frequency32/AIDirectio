//! What happened, for finding out why something doesn't work. Two parts: a small file of our own with fixed words, and
//! what our services wrote into the system's log. It is only shown; the user decides whether somebody else gets it, so
//! names, addresses and everything that looks like a key are taken out before anybody sees it.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::Write,
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

use aidirectio_gateway::{SOCKET, client, engines::Engine};
use gtk::{gdk, glib};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::{
    engines::{installed, service_state},
    ollama::cache,
    tailscale,
};

/// Half of our own file goes when it gets bigger than this.
const BIGGEST: usize = 128 * 1024;
/// So many lines are read, and at most so many are shown.
const READ: &str = "6000";
const MOST: usize = 1500;
const LONGEST: usize = 400;

static FILE: OnceLock<Mutex<PathBuf>> = OnceLock::new();

/// From now on, `note` keeps what it is told.
pub fn begin(app: &AppHandle) {
    if let Ok(folder) = cache(app) {
        let _ = FILE.set(folder.join("log").into());
    }
    note(concat!("AIDirectio ", env!("CARGO_PKG_VERSION"), " started"));
}

/// Never pass anything here that comes from a chat, or a name, a path or a key.
pub fn note(what: &str) {
    if let Some(file) = FILE.get()
        && let Ok(file) = file.lock()
    {
        let _ = write(&file, now(), what);
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn write(file: &Path, time: u64, what: &str) -> std::io::Result<()> {
    if let Ok(old) = fs::read_to_string(file)
        && old.len() > BIGGEST
    {
        let half: usize = old.len() / 2;
        let from = old
            .bytes()
            .skip(half)
            .position(|byte| byte == b'\n')
            .map_or(old.len(), |at| half + at + 1);
        fs::write(file, &old.as_bytes()[from..])?;
    }
    let mut to = OpenOptions::new().append(true).create(true).open(file)?;
    writeln!(to, "{time}\t{what}")
}

/// The page showed this problem. It can only be one of its short names.
#[tauri::command(async)]
pub fn note_problem(word: &str) {
    let plain = (1..=40).contains(&word.len()) && word.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'-');
    note(&format!("Problem shown: {}", if plain { word } else { "unexpected" }));
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Line {
    /// Seconds since 1970.
    time: u64,
    from: String,
    text: String,
    problem: bool,
}

#[derive(Clone, Default, Serialize)]
pub struct Log {
    /// The computer and what is installed.
    about: Vec<(&'static str, String)>,
    /// The newest first.
    lines: Vec<Line>,
    /// This user may read what the services wrote.
    services: bool,
}

/// What is on the screen, so that exactly this is copied or saved.
#[derive(Default)]
pub struct Shown(Mutex<Log>);

#[tauri::command(async)]
pub fn read_log(shown: State<Shown>) -> Log {
    let names = Names::find();
    let mut lines = own();
    let services = services();
    let log = Log {
        about: about(),
        services: services.is_some(),
        lines: {
            lines.extend(services.unwrap_or_default());
            // Those of the same second stay in their order.
            lines.sort_by_key(|line| line.time);
            lines.reverse();
            lines.truncate(MOST);
            for line in &mut lines {
                line.text = names.clean(&line.text);
            }
            lines
        },
    };
    *shown.0.lock().expect("no panics") = log.clone();
    log
}

fn own() -> Vec<Line> {
    let text = FILE
        .get()
        .and_then(|file| fs::read_to_string(&*file.lock().ok()?).ok())
        .unwrap_or_default();
    let line = |line: &str| {
        let (time, text) = line.split_once('\t')?;
        Some(Line {
            time: time.parse().ok()?,
            from: "AIDirectio".into(),
            text: text.into(),
            problem: is_problem(text),
        })
    };
    text.lines().filter_map(line).collect()
}

/// `None` if this user may not read the system's log. Then it holds nothing of our services, although they are there.
fn services() -> Option<Vec<Line>> {
    if !Path::new("/opt/aidirectio/REVISION").exists() {
        return Some(vec![]);
    }
    let answer = Command::new("/usr/bin/journalctl")
        .args([
            "--unit=aidirectio-*",
            "--since=-7days",
            "--output=json",
            "--no-pager",
            "-q",
        ])
        .args(["--output-fields=MESSAGE,PRIORITY,_SYSTEMD_UNIT,UNIT", "-n", READ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&answer.stdout);
    (!text.trim().is_empty()).then(|| text.lines().filter_map(service_line).collect())
}

fn service_line(line: &str) -> Option<Line> {
    let entry: Value = serde_json::from_str(line).ok()?;
    let word = |name: &str| entry[name].as_str();
    // What systemd says about a service has its name in UNIT.
    let unit = [word("_SYSTEMD_UNIT"), word("UNIT")]
        .into_iter()
        .flatten()
        .find_map(|unit| unit.strip_prefix("aidirectio-"))?;
    let text = word("MESSAGE")?;
    let text = match text.strip_prefix("time=").and_then(|rest| rest.split_once(' ')) {
        // Ollama writes the time itself once more.
        Some((_, rest)) => rest,
        None => text,
    };
    let by_itself = word("_SYSTEMD_UNIT").is_some_and(|unit| unit.starts_with("aidirectio-"));
    if is_noise(text) || by_itself && !unit.starts_with("gateway") && !is_technical(text) {
        return None;
    }
    let level = word("PRIORITY").and_then(|level| level.parse::<u8>().ok());
    Some(Line {
        time: word("__REALTIME_TIMESTAMP")?.parse::<u64>().ok()? / 1_000_000,
        from: match unit.split('.').next()? {
            "gateway" => "Gateway".into(),
            "ollama" => "Ollama".into(),
            "ollama-bridge" => "Ollama's Door".into(),
            "llama-cpp" => "llama.cpp".into(),
            "koboldcpp" => "KoboldCpp".into(),
            other => other.into(),
        },
        text: text.into(),
        problem: level.is_some_and(|level| level <= 4) || is_problem(text),
    })
}

/// An engine's line that begins like a message to its makers. No engine writes chats into the log, and if one ever did,
/// they would end here. At its start, llama.cpp shows how a chat is written, with a made-up one.
fn is_technical(text: &str) -> bool {
    let first = text.split(' ').next().unwrap_or_default();
    let place = |word: &str| {
        !word.is_empty()
            && word
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    };
    ["level=", "[GIN]"].iter().any(|start| text.starts_with(start))
        || ["srv", "slot"].contains(&first) && text.contains(':') && !text.contains("example_format")
        || first.strip_suffix(':').is_some_and(place)
}

/// Comes all the time and says nothing about a problem.
fn is_noise(text: &str) -> bool {
    text.trim().is_empty()
        || text.starts_with("[GIN]") && text.contains(" | 200 |")
        || text.ends_with(": Deactivated successfully.")
        || text.contains(": Consumed ")
        || text.starts_with("Starting aidirectio-")
        || text.starts_with("Stopping aidirectio-")
}

fn is_problem(text: &str) -> bool {
    let small = text.to_lowercase();
    let words = [
        "level=warn",
        "level=error",
        "error:",
        "error=",
        " error ",
        "failed",
        "panic",
        "problem",
        "could not",
    ];
    small.starts_with("[gin]") || words.iter().any(|word| small.contains(word))
}

/// Words that would tell who the user is.
struct Names(Vec<(String, &'static str)>);

impl Names {
    fn find() -> Self {
        let mut all = vec![];
        let host = fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
        let host = host.trim();
        all.push((host.into(), "(computer)"));
        all.push((host.split('.').next().unwrap_or_default().into(), "(computer)"));
        if let Some(home) = std::env::home_dir().and_then(|home| home.to_str().map(String::from)) {
            all.push((home, "(home)"));
        }
        all.push((std::env::var("USER").unwrap_or_default(), "(user)"));
        for one in client::devices(Path::new(SOCKET)).unwrap_or_default() {
            all.push((one.name, "(device)"));
        }
        for name in tailscale::names() {
            all.push((name, "(device)"));
        }
        Names::new(all)
    }

    fn new(mut all: Vec<(String, &'static str)>) -> Self {
        // Names that everybody has would only make the log harder to read.
        let common = [
            "localhost",
            "fedora",
            "debian",
            "ubuntu",
            "arch",
            "archlinux",
            "root",
            "home",
            "ollama",
        ];
        all.retain(|(name, _)| name.len() > 1 && !common.contains(&name.to_lowercase().as_str()));
        // A name may hold a shorter one.
        all.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
        Names(all)
    }

    fn clean(&self, text: &str) -> String {
        let mut text: String = text
            .chars()
            .map(|sign| if sign.is_control() { ' ' } else { sign })
            .collect();
        for (name, instead) in &self.0 {
            text = replace_word(&text, name, instead);
        }
        let mut clean = String::new();
        let part = |sign: char| sign.is_alphanumeric() || ".:@_-+".contains(sign);
        let mut rest = text.as_str();
        while let Some(first) = rest.chars().next() {
            let end = rest.find(|sign| part(sign) != part(first)).unwrap_or(rest.len());
            let (word, next) = rest.split_at(end);
            clean.push_str(&if part(first) { clean_word(word) } else { word.into() });
            // Somebody else's home folder.
            if !next.is_empty()
                && ["/home/", "/run/media/", "/media/"]
                    .iter()
                    .any(|at| clean.ends_with(at))
            {
                clean.push_str("(user)");
                rest = next.find(['/', ' ']).map_or("", |end| &next[end..]);
                continue;
            }
            rest = next;
        }
        if clean.chars().count() > LONGEST {
            clean = clean.chars().take(LONGEST).collect::<String>() + "…";
        }
        clean
    }
}

/// Only whole words, so that a short name doesn't tear up others.
fn replace_word(text: &str, name: &str, instead: &str) -> String {
    let mut new = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(name) {
        let (before, after) = (&rest[..at], &rest[at + name.len()..]);
        let edge = |sign: Option<char>| !sign.is_some_and(char::is_alphanumeric);
        let last = before.chars().next_back().or_else(|| new.chars().next_back());
        let whole = edge(last) && edge(after.chars().next());
        new.push_str(before);
        new.push_str(if whole { instead } else { name });
        rest = after;
    }
    new + rest
}

fn clean_word(word: &str) -> String {
    let inner = word.trim_matches(|sign| ".:-_+".contains(sign));
    if inner.is_empty() {
        return word.into();
    }
    // An address in IPv6 may begin or end with colons.
    let address = [word.trim_matches('.'), inner].into_iter().find_map(|one| {
        let port = || one.parse::<SocketAddr>().map(|both| both.ip());
        Some((one, one.parse::<IpAddr>().or_else(|_| port()).ok()?))
    });
    if let Some((address, ip)) = address {
        // This computer itself is the same everywhere.
        let here = ip.is_loopback() || ip.is_unspecified();
        return if here {
            word.into()
        } else {
            word.replace(address, "(address)")
        };
    }
    let instead = if inner.split_once('@').is_some_and(|(_, after)| after.contains('.'))
        || inner.to_lowercase().contains(".ts.net")
    {
        "(address)"
    } else if is_id(inner) {
        "(long id)"
    } else {
        return word.into();
    };
    word.replace(inner, instead)
}

/// Keys, fingerprints and serial numbers: long, and mixed from letters and digits without any words.
fn is_id(word: &str) -> bool {
    let signs = word.bytes().filter(u8::is_ascii_alphanumeric).count();
    let digits = word.bytes().filter(u8::is_ascii_digit).count();
    signs >= 28 && digits >= 3 && !word.contains('.')
}

fn about() -> Vec<(&'static str, String)> {
    let report = aidirectio_hardware::check();
    let gb = |mib: Option<u64>| mib.map_or("Unknown".into(), |mib| format!("{:.1} GB", mib as f64 / 1024.0));
    let read = |path: &str| fs::read_to_string(path).unwrap_or_default().trim().to_string();
    let variable = |name: &str| std::env::var(name).unwrap_or_default();
    let system = &report.system;
    let parts = read("/opt/aidirectio/REVISION");
    let mut about = vec![
        ("AIDirectio", env!("CARGO_PKG_VERSION").to_string()),
        (
            "Its Services",
            if parts.is_empty() {
                "Not installed".into()
            } else {
                format!("Revision {parts}")
            },
        ),
        ("System", system.name.clone()),
        ("Kernel", read("/proc/sys/kernel/osrelease")),
        (
            "Desktop",
            format!("{} {}", variable("XDG_CURRENT_DESKTOP"), variable("XDG_SESSION_TYPE"))
                .trim()
                .into(),
        ),
        (
            "Processor",
            format!(
                "{}, {} threads",
                system.processor.as_deref().unwrap_or("Unknown"),
                system.threads
            ),
        ),
        ("Memory", gb(system.memory_mib)),
        ("Free Storage", gb(system.disk_free_mib)),
        ("Secure Boot", if system.secure_boot { "On" } else { "Off" }.into()),
    ];
    match &report.card {
        None => about.push(("NVIDIA Card", "None found".into())),
        Some(card) => {
            let mut name = card.name.clone().unwrap_or("Unknown".into());
            if card.memory_mib.is_some() {
                name += &format!(", {}", gb(card.memory_mib));
            }
            about.push(("NVIDIA Card", name));
            let version = card.driver_version.as_deref().unwrap_or("Unknown");
            about.push(("Driver", format!("{version} ({:?})", report.driver)));
        }
    }
    for (engine, name) in Engine::ALL.into_iter().zip(["Ollama", "llama.cpp", "KoboldCpp"]) {
        let state = installed(engine).map_or("Not installed".into(), |version| {
            format!(
                "{version} ({})",
                if service_state(engine) == "active" {
                    "running"
                } else {
                    "resting"
                }
            )
        });
        about.push((name, state));
    }
    about.push(("Tailscale", tailscale::in_short()));
    about.retain(|(_, value)| !value.is_empty());
    about
}

fn as_text(log: &Log, problems: bool) -> String {
    let mut text = String::from("AIDirectio Log\n\n");
    for (name, value) in &log.about {
        text += &format!("{name}: {value}\n");
    }
    if !log.services {
        text += "\nThis account may not read what the services wrote.\n";
    }
    text.push('\n');
    let mut days = HashMap::new();
    for line in log.lines.iter().filter(|line| line.problem || !problems) {
        let time = days.entry(line.time).or_insert_with(|| {
            let time = glib::DateTime::from_unix_local(line.time.cast_signed());
            time.and_then(|time| time.format("%Y-%m-%d %H:%M:%S"))
                .map_or(String::new(), Into::into)
        });
        text += &format!(
            "{time}  {}{}: {}\n",
            if line.problem { "! " } else { "" },
            line.from,
            line.text
        );
    }
    text
}

/// `problems`: only those lines.
#[tauri::command]
pub fn copy_log(shown: State<Shown>, problems: bool) {
    let text = as_text(&shown.0.lock().expect("no panics"), problems);
    gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text(&text);
}

/// Opens the system's window for saving. Gives false if the user closes it.
#[tauri::command(async)]
pub fn save_log(app: AppHandle, shown: State<Shown>, problems: bool) -> Result<bool, &'static str> {
    let text = as_text(&shown.0.lock().expect("no panics"), problems);
    let dialog = app
        .dialog()
        .file()
        .set_title(crate::language::say("Save the Log"))
        .set_file_name("aidirectio-log.txt");
    let Some(path) = dialog.blocking_save_file().and_then(|path| path.into_path().ok()) else {
        return Ok(false);
    };
    fs::write(path, text).map(|()| true).map_err(|_| "log-disk")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_tells_who_the_user_is() {
        let names = Names::new(vec![
            ("mia".into(), "(user)"),
            ("/home/mia".into(), "(home)"),
            ("mias-tower".into(), "(computer)"),
            ("Mia's Phone".into(), "(device)"),
            ("fedora".into(), "(computer)"),
        ]);
        for (before, after) in [
            (
                "mia opened /home/mia/x on mias-tower",
                "(user) opened (home)/x on (computer)",
            ),
            (
                "Mia's Phone, fedora, amiable, mia-x",
                "(device), fedora, amiable, (user)-x",
            ),
            (
                "from /home/tom/secret and /run/media/tom/disk",
                "from /home/(user)/secret and /run/media/(user)/disk",
            ),
            ("dial 192.168.1.20:443: refused", "dial (address): refused"),
            (
                "[fd7a:115c:a1e0::1]:80 and fe80::1, 100.64.0.7.",
                "[(address)]:80 and (address), (address).",
            ),
            (
                "listening on 127.0.0.1:11434, [::1]:80, 0.0.0.0",
                "listening on 127.0.0.1:11434, [::1]:80, 0.0.0.0",
            ),
            ("home.tail1234.ts.net mail me@example.org", "(address) mail (address)"),
            ("id=GPU-0a1b2c3d-1111-2222-3333-444455556666 ok", "id=(long id) ok"),
            (
                "sha256-9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "(long id)",
            ),
            (
                "driver=620.85.02 pci_id=0000:01:00.0 at 15:04:05 v1.2.3",
                "driver=620.85.02 pci_id=0000:01:00.0 at 15:04:05 v1.2.3",
            ),
            (
                "aidirectio-ollama-bridge.service: Failed",
                "aidirectio-ollama-bridge.service: Failed",
            ),
            ("a\nb\u{1b}[31m", "a b [31m"),
            ("", ""),
        ] {
            assert_eq!(names.clean(before), after);
        }
        assert_eq!(names.clean(&"ä ".repeat(900)).chars().count(), LONGEST + 1);
    }

    #[test]
    fn the_systems_log_is_read() {
        let line = |unit: &str, text: &str, level: &str| {
            service_line(&serde_json::json!({ "MESSAGE": text, "PRIORITY": level, "_SYSTEMD_UNIT": "init.scope", "UNIT": unit, "__REALTIME_TIMESTAMP": "1798691877596055" }).to_string())
        };
        let one = line(
            "aidirectio-ollama.service",
            "time=2026-12-31T15:00:00Z level=INFO msg=\"hello\"",
            "6",
        )
        .unwrap();
        assert_eq!(
            (one.time, &*one.from, &*one.text, one.problem),
            (1_798_691_877, "Ollama", "level=INFO msg=\"hello\"", false)
        );
        assert!(
            line("aidirectio-gateway.service", "Main process exited", "4")
                .unwrap()
                .problem
        );
        assert!(
            line("aidirectio-gateway.service", "The gateway could not run: x", "6")
                .unwrap()
                .problem
        );
        assert!(
            line(
                "aidirectio-ollama.service",
                "[GIN] 2026 | 500 | 1ms | 127.0.0.1 | POST",
                "6"
            )
            .unwrap()
            .problem
        );
        for noise in [
            "[GIN] 2026 | 200 | 1ms | 127.0.0.1 | GET",
            "x.service: Deactivated successfully.",
            "",
        ] {
            assert_eq!(line("aidirectio-ollama.service", noise, "6"), None);
        }
        let engine = |text: &str| {
            service_line(&serde_json::json!({ "MESSAGE": text, "PRIORITY": "6", "_SYSTEMD_UNIT": "aidirectio-ollama.service", "__REALTIME_TIMESTAMP": "1798691877596055" }).to_string()).is_some()
        };
        for good in [
            "time=2026 level=WARN msg=x",
            "slot  print_timing: id 1",
            "ggml_cuda_init: found 1",
            "panic: runtime error",
        ] {
            assert!(engine(good), "{good}");
        }
        for chat in [
            "<|im_start|>user",
            "Hello<|im_end|>",
            "How are you?",
            "My error: none",
            "srv init: chat template, example_format: 'x",
        ] {
            assert!(!engine(chat), "{chat}");
        }
        assert_eq!(line("other.service", "hello", "6"), None);
        assert_eq!(service_line("nonsense"), None);
    }

    #[test]
    fn our_own_file_stays_small() {
        let file = std::env::temp_dir().join(format!("aidirectio-log-{}", std::process::id()));
        let _ = fs::remove_file(&file);
        for time in 0..9000 {
            if time % 100 == 0 || time > 8990 {
                write(&file, time, &"x".repeat(2000)).unwrap();
            }
        }
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.len() < BIGGEST + 3000);
        assert!(
            text.lines()
                .all(|line| line.split_once('\t').is_some_and(|(_, text)| text.len() == 2000))
        );
        assert!(text.lines().last().unwrap().starts_with("8999\t"));
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn only_problems_are_saved_if_wanted() {
        let line = |text: &str, problem| Line {
            time: 1_798_691_877,
            from: "Gateway".into(),
            text: text.into(),
            problem,
        };
        let log = Log {
            about: vec![("System", "Linux".into())],
            lines: vec![line("good", false), line("bad", true)],
            services: false,
        };
        let (all, some) = (as_text(&log, false), as_text(&log, true));
        assert!(
            all.contains("Gateway: good")
                && all.contains("! Gateway: bad")
                && all.contains("System: Linux")
                && all.contains("may not read")
        );
        assert!(!some.contains("good") && some.contains("bad"));
    }
}
