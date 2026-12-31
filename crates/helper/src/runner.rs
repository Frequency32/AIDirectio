//! Runs llama.cpp or KoboldCpp for the gateway. Both can hold only one model, so this program starts them with the
//! model that is asked for, and again when another one is wanted. It lives in the same closed network as the engine and
//! listens on a private file (a Unix socket, given by systemd as standard input).
//!
//! Every connection begins with one line. `use <fingerprint> <context> <name>`, with options such as `threads=4` behind it, answers `ready` once that model can be
//! asked, and from then on passes everything to the engine. `state` tells which model is in memory, `stop` frees the
//! memory, and `GET /check` tells the engine's version.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Shutdown, SocketAddr, TcpStream},
    os::{
        fd::AsFd,
        unix::net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use crate::{DEFAULT_FOLDER, bridge::pass, engines::Extra, gguf};

const PORT: u16 = 8080;
const MOST_CONNECTIONS: usize = 64;
/// Without a question for this long, this program ends, and the engine with it. The next question starts both.
const IDLE: Duration = Duration::from_secs(600);
/// A big model is read from the disk. KoboldCpp also prepares itself for a new graphics card, which takes minutes.
const START: Duration = Duration::from_secs(1200);

pub fn run(extra: Extra) -> io::Result<()> {
    let listener = UnixListener::from(io::stdin().as_fd().try_clone_to_owned()?);
    let engine = Engine {
        program: Path::new("/opt/aidirectio").join(extra.id()),
        extra,
        models: DEFAULT_FOLDER.into(),
        port: PORT,
        card: Path::new("/dev/nvidiactl").exists(),
    };
    serve(listener, engine, IDLE)
}

struct Engine {
    extra: Extra,
    program: PathBuf,
    models: PathBuf,
    port: u16,
    /// There is an NVIDIA card with a working driver.
    card: bool,
}

impl Engine {
    fn file(&self) -> PathBuf {
        self.program.join(match self.extra {
            Extra::LlamaCpp => "llama-server",
            Extra::KoboldCpp => "koboldcpp-launcher",
        })
    }

    fn command(&self) -> Command {
        let mut command = Command::new(self.file());
        command
            .current_dir("/")
            .env("LD_LIBRARY_PATH", &self.program)
            .stdin(Stdio::null());
        command
    }

    fn start(&self, model: &Path, context: u32, options: &[String]) -> io::Result<Child> {
        let (port, context) = (self.port.to_string(), context.to_string());
        let mut command = self.command();
        match self.extra {
            Extra::LlamaCpp => {
                command.arg("--model").arg(model).args(["--ctx-size", &context]);
                command.args([
                    "--parallel",
                    "1",
                    "--cache-ram",
                    "0",
                    "--no-ui",
                    "--no-slots",
                    "--offline",
                ]);
                // Tells how much memory it uses. All of what it says is only looked at here, and never kept.
                command.args(["--log-verbosity", "4"]);
            }
            Extra::KoboldCpp => {
                command.arg("--model").arg(model).args(["--contextsize", &context]);
                command.args(["--jinja", "--skiplauncher", "--quiet"]);
                command.args(if self.card {
                    &["--usecuda", "--gpulayers", "-1"][..]
                } else {
                    &["--usecpu"]
                });
            }
        }
        // Later ones win. The address comes last, so nothing can change it.
        command.args(options);
        command.args(["--host", "127.0.0.1", "--port", &port]);
        command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
    }

    /// What the engine calls an option. Only these exist, and only with these values.
    fn option(&self, word: &str) -> Option<Vec<String>> {
        let (name, value) = word.split_once('=')?;
        let number = |least: u32, most: u32| {
            let plain = value.len() <= 4 && value.bytes().all(|byte| byte.is_ascii_digit());
            plain && value.parse().is_ok_and(|number| (least..=most).contains(&number))
        };
        let good = match name {
            "gpu-layers" | "moe-layers" => number(0, 999),
            "threads" => number(1, 256),
            "batch" => ["128", "256", "512", "1024", "2048"].contains(&value),
            "precision" => ["f16", "q8_0", "q4_0"].contains(&value),
            "flash-attention" | "mmap" => ["on", "off"].contains(&value),
            _ => false,
        };
        if !good {
            return None;
        }
        let words: &[&str] = match (self.extra, name) {
            (Extra::LlamaCpp, "gpu-layers") => &["--n-gpu-layers", value],
            (Extra::LlamaCpp, "moe-layers") => &["--n-cpu-moe", value],
            (Extra::LlamaCpp, "batch") => &["--ubatch-size", value],
            (Extra::LlamaCpp, "precision") => &["--cache-type-k", value, "--cache-type-v", value],
            (Extra::LlamaCpp, "flash-attention") => &["--flash-attn", value],
            (Extra::LlamaCpp, "mmap") => &["--load-mode", if value == "on" { "mmap" } else { "none" }],
            (Extra::KoboldCpp, "gpu-layers") if self.card => &["--gpulayers", value],
            (Extra::KoboldCpp, "moe-layers") => &["--moecpu", value],
            (Extra::KoboldCpp, "batch") => &["--batchsize", value],
            (Extra::KoboldCpp, "precision") => &["--quantkv", value],
            (Extra::KoboldCpp, "flash-attention") if value == "off" => &["--noflashattention"],
            (Extra::KoboldCpp, "mmap") if value == "on" => &["--usemmap"],
            (_, "threads") => &["--threads", value],
            // It does so anyway.
            _ => &[],
        };
        Some(words.iter().map(|word| word.to_string()).collect())
    }

    /// Whether the model can be asked now.
    fn is_ready(&self) -> bool {
        let path = match self.extra {
            Extra::LlamaCpp => "/health",
            Extra::KoboldCpp => "/api/extra/version",
        };
        let ask = || -> io::Result<String> {
            let mut stream = TcpStream::connect(self.address())?;
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            write!(stream, "GET {path} HTTP/1.0\r\nHost: localhost\r\n\r\n")?;
            let mut answer = String::new();
            stream.take(12).read_to_string(&mut answer)?;
            Ok(answer)
        };
        ask().is_ok_and(|answer| answer.ends_with(" 200"))
    }

    fn address(&self) -> SocketAddr {
        ([127, 0, 0, 1], self.port).into()
    }

    fn version(&self) -> io::Result<String> {
        let output = self.command().arg("--version").output()?;
        Ok([output.stdout, output.stderr]
            .iter()
            .map(|text| String::from_utf8_lossy(text))
            .collect())
    }
}

/// How much memory a model takes, in MiB, as the engine says.
#[derive(Default)]
struct Memory {
    all: f64,
    on_card: f64,
    /// Every layer is on the card. Then the rest is only a small helper in the computer's memory, which Ollama doesn't
    /// count either.
    whole: bool,
}

impl Memory {
    fn hear(&mut self, line: &str) {
        // llama.cpp first tries out what fits, and only then loads the model.
        if line.contains("load_tensors: offloaded") {
            let layers = line.split_whitespace().find_map(|word| word.split_once('/'));
            *self = Memory {
                whole: layers.is_some_and(|(there, all)| there == all),
                ..Memory::default()
            };
        }
        let Some((before, after)) = line.split_once("buffer size =") else {
            return;
        };
        let size: f64 = after
            .split_whitespace()
            .next()
            .and_then(|size| size.parse().ok())
            .unwrap_or(0.0);
        self.all += size;
        if before.split_whitespace().any(is_card) {
            self.on_card += size;
        }
    }
}

/// `CUDA0` is a card, `CUDA_Host` is the computer's own memory.
fn is_card(word: &str) -> bool {
    word.strip_prefix("CUDA")
        .is_some_and(|rest| rest.starts_with(|first: char| first.is_ascii_digit()))
}

struct Running {
    child: Child,
    /// Fingerprint, context, name and options, as they were asked for.
    model: String,
    memory: Arc<Mutex<Memory>>,
}

impl Running {
    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Shared {
    engine: Engine,
    running: Mutex<Option<Running>>,
    /// Held while a model is loaded, so that nobody else changes it.
    changing: Mutex<()>,
    /// Questions that are being answered.
    asking: AtomicUsize,
    open: AtomicUsize,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// Counts something as long as it lives.
struct Count<'a>(&'a AtomicUsize);

impl<'a> Count<'a> {
    fn one(counter: &'a AtomicUsize) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Count(counter)
    }
}

impl Drop for Count<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn serve(listener: UnixListener, engine: Engine, idle: Duration) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    let shared = Arc::new(Shared {
        engine,
        running: Mutex::default(),
        changing: Mutex::default(),
        asking: AtomicUsize::new(0),
        open: AtomicUsize::new(0),
    });
    let mut last_used = Instant::now();
    loop {
        if shared.asking.load(Ordering::SeqCst) > 0 {
            last_used = Instant::now();
        }
        match listener.accept() {
            // Dropping the connection closes it.
            Ok(_) if shared.open.load(Ordering::SeqCst) >= MOST_CONNECTIONS => {}
            Ok((client, _)) => {
                let shared = Arc::clone(&shared);
                shared.open.fetch_add(1, Ordering::SeqCst);
                thread::spawn(move || {
                    let _ = shared.answer(client);
                    shared.open.fetch_sub(1, Ordering::SeqCst);
                });
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if last_used.elapsed() > idle {
                    lock(&shared.running).take();
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(error) => return Err(error),
        }
    }
}

impl Shared {
    fn answer(&self, mut client: UnixStream) -> io::Result<()> {
        client.set_nonblocking(false)?;
        client.set_read_timeout(Some(Duration::from_secs(10)))?;
        let line = first_line(&mut client)?;
        if let Some(wanted) = line.strip_prefix("use ") {
            client.set_read_timeout(None)?;
            let _asking = Count::one(&self.asking);
            return match self.make_ready(wanted) {
                Ok(()) => {
                    let engine = TcpStream::connect(self.engine.address())?;
                    client.write_all(b"ready\n")?;
                    pass(client, engine)
                }
                Err(problem) => writeln!(client, "{problem}"),
            };
        }
        let answer = match line.as_str() {
            "state" => self.state(),
            "stop" => self.stop().into(),
            _ if line.starts_with("GET /check ") => {
                // The rest of the request. Closing before it is read would look like a broken connection.
                while !first_line(&mut client)?.is_empty() {}
                self.engine.version()?
            }
            _ => "unknown".into(),
        };
        writeln!(client, "{answer}")?;
        client.shutdown(Shutdown::Both)
    }

    /// Whoever calls this is counted in `asking` already.
    fn make_ready(&self, wanted: &str) -> Result<(), &'static str> {
        let mut parts = wanted.split(' ');
        let (Some(model), Some(context), Some(name)) = (parts.next(), parts.next(), parts.next()) else {
            return Err("unknown");
        };
        let options: Option<Vec<_>> = parts.map(|word| self.engine.option(word)).collect();
        let options = options.ok_or("unknown")?.concat();
        let is_fingerprint = model.len() == 64 && model.bytes().all(|byte| byte.is_ascii_hexdigit());
        let context: u32 = context.parse().map_err(|_| "unknown")?;
        if !is_fingerprint || !(256..=1_048_576).contains(&context) || !name.bytes().all(|byte| byte.is_ascii_graphic())
        {
            return Err("unknown");
        }
        let _changing = lock(&self.changing);
        let there = lock(&self.running)
            .as_mut()
            .is_some_and(|one| one.model == wanted && one.is_alive());
        if there {
            return Ok(());
        }
        // First, so that a model that can't be used doesn't push out one that can.
        let file = self.engine.models.join("blobs").join(format!("sha256-{model}"));
        match gguf::has_chat_template(&file) {
            Ok(true) => {}
            Ok(false) => return Err("no-template"),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Err("missing"),
            Err(_) => return Err("not-starting"),
        }
        if lock(&self.running).is_some() && !self.is_quiet(1) {
            return Err("busy");
        }
        lock(&self.running).take();
        let mut child = self
            .engine
            .start(&file, context, &options)
            .map_err(|_| "not-starting")?;
        let memory = Arc::<Mutex<Memory>>::default();
        listen(child.stdout.take(), &memory);
        listen(child.stderr.take(), &memory);
        let mut running = Running {
            child,
            model: wanted.into(),
            memory,
        };
        let start = Instant::now();
        while !self.engine.is_ready() {
            if !running.is_alive() || start.elapsed() > START {
                return Err("not-starting");
            }
            thread::sleep(Duration::from_millis(100));
        }
        *lock(&self.running) = Some(running);
        Ok(())
    }

    fn state(&self) -> String {
        let mut running = lock(&self.running);
        let Some(one) = running.as_mut() else {
            return "empty".into();
        };
        if !one.is_alive() {
            return "empty".into();
        }
        let memory = lock(&one.memory);
        let bytes = |mib: f64| (mib * 1024.0 * 1024.0) as u64;
        let all = if memory.whole { memory.on_card } else { memory.all };
        // Without the options.
        let model: Vec<_> = one.model.split(' ').take(3).collect();
        format!("loaded {} {} {}", model.join(" "), bytes(all), bytes(memory.on_card))
    }

    fn stop(&self) -> &'static str {
        let Ok(_changing) = self.changing.try_lock() else {
            return "busy";
        };
        if !self.is_quiet(0) {
            return "busy";
        }
        lock(&self.running).take();
        "ok"
    }

    /// Whether at most `most` questions are open. The end of the last one may be noticed a moment later.
    fn is_quiet(&self, most: usize) -> bool {
        let start = Instant::now();
        while self.asking.load(Ordering::SeqCst) > most {
            if start.elapsed() > Duration::from_secs(1) {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
        true
    }
}

/// Reads what the engine says, so that it can go on, and keeps only the numbers about memory.
fn listen(output: Option<impl Read + Send + 'static>, memory: &Arc<Mutex<Memory>>) {
    let Some(output) = output else { return };
    let memory = Arc::clone(memory);
    thread::spawn(move || {
        let mut output = BufReader::new(output);
        let mut line = vec![];
        while (&mut output)
            .take(64 * 1024)
            .read_until(b'\n', &mut line)
            .is_ok_and(|count| count > 0)
        {
            lock(&memory).hear(&String::from_utf8_lossy(&line));
            line.clear();
        }
    });
}

/// Byte by byte, because what follows is for the engine.
fn first_line(client: &mut UnixStream) -> io::Result<String> {
    let mut line = vec![];
    let mut byte = [0];
    while line.len() < 800 {
        client.read_exact(&mut byte)?;
        if byte[0] == b'\n' {
            let line = String::from_utf8(line).map_err(|_| io::ErrorKind::InvalidData)?;
            return Ok(line.trim_end_matches('\r').into());
        }
        line.push(byte[0]);
    }
    Err(io::ErrorKind::InvalidData.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    const ONE: &str = "1111111111111111111111111111111111111111111111111111111111111111";
    const TWO: &str = "2222222222222222222222222222222222222222222222222222222222222222";
    const BARE: &str = "3333333333333333333333333333333333333333333333333333333333333333";

    /// A stand-in for llama-server. It answers every question with the number of its process.
    const STAND_IN: &str = r#"#!/usr/bin/env python3
import http.server, os, sys
if sys.argv[1:] == ["--version"]:
    print("version: 9 (build 13368)"); sys.exit()
print("load_tensors:        CUDA0 model buffer size =     9.00 MiB")
print("load_tensors: offloaded 30/33 layers to GPU")
print("load_tensors:        CUDA0 model buffer size =     3.00 MiB")
print("load_tensors:    CUDA_Host model buffer size =     1.00 MiB", flush=True)
class Answer(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200); self.end_headers(); self.wfile.write(str(os.getpid()).encode())
    def log_message(self, *_): pass
http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[sys.argv.index("--port") + 1])), Answer).serve_forever()
"#;

    struct Place(PathBuf);
    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn begin(name: &str, idle: Duration) -> (Place, thread::JoinHandle<io::Result<()>>) {
        let folder = std::env::temp_dir().join(format!("aidirectio-runner-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("blobs")).unwrap();
        fs::write(folder.join("llama-server"), STAND_IN).unwrap();
        fs::set_permissions(folder.join("llama-server"), fs::Permissions::from_mode(0o755)).unwrap();
        let start = b"GGUF\x03\0\0\0\0\0\0\0\0\0\0\0";
        let template = [
            &start[..],
            &1u64.to_le_bytes(),
            &23u64.to_le_bytes(),
            b"tokenizer.chat_template",
            &8u32.to_le_bytes(),
            &1u64.to_le_bytes(),
            b"x",
        ]
        .concat();
        for (model, content) in [
            (ONE, template.clone()),
            (TWO, template),
            (BARE, [&start[..], &0u64.to_le_bytes()].concat()),
        ] {
            fs::write(folder.join(format!("blobs/sha256-{model}")), content).unwrap();
        }
        let listener = UnixListener::bind(folder.join("sock")).unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let engine = Engine {
            extra: Extra::LlamaCpp,
            program: folder.clone(),
            models: folder.clone(),
            port,
            card: true,
        };
        (Place(folder), thread::spawn(move || serve(listener, engine, idle)))
    }

    fn open(place: &Place, line: &str) -> (UnixStream, String) {
        let mut stream = UnixStream::connect(place.0.join("sock")).unwrap();
        writeln!(stream, "{line}").unwrap();
        let answer = first_line(&mut stream).unwrap();
        (stream, answer)
    }

    fn say(place: &Place, line: &str) -> String {
        open(place, line).1
    }

    /// Asks a model and returns the number of the engine's process.
    fn ask(place: &Place, model: &str) -> String {
        let (mut stream, answer) = open(place, &format!("use {model} 4096 list/one"));
        assert_eq!(answer, "ready");
        write!(stream, "GET / HTTP/1.0\r\n\r\n").unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer.rsplit("\r\n").next().unwrap().into()
    }

    fn is_alive(process: &str) -> bool {
        Path::new("/proc").join(process).exists()
    }

    #[test]
    fn starts_changes_and_stops_models() {
        let (place, _) = begin("models", IDLE);
        assert_eq!(say(&place, "state"), "empty");
        let request = "GET /check HTTP/1.0\r\nHost: localhost\r\n\r";
        assert!(say(&place, request).contains(Extra::LlamaCpp.says()));
        let first = ask(&place, ONE);
        assert_eq!(ask(&place, ONE), first, "it stays loaded");
        assert_eq!(say(&place, &format!("use {BARE} 4096 a")), "no-template");
        assert_eq!(ask(&place, ONE), first, "a model that can't be used changes nothing");
        assert_eq!(
            say(&place, "state"),
            format!("loaded {ONE} 4096 list/one {} {}", 4 << 20, 3 << 20)
        );
        // Another option needs a new start, and isn't part of the state.
        let (_, answer) = open(&place, &format!("use {ONE} 4096 list/one threads=4 mmap=off"));
        assert_eq!(answer, "ready");
        assert!(!is_alive(&first));
        assert!(say(&place, "state").starts_with(&format!("loaded {ONE} 4096 list/one {}", 4 << 20)));
        let first = ask(&place, ONE);
        // Nobody can take the model away while it is asked.
        let (asking, answer) = open(&place, &format!("use {ONE} 4096 list/one"));
        assert_eq!(answer, "ready");
        assert_eq!(say(&place, "stop"), "busy");
        assert_eq!(say(&place, &format!("use {TWO} 4096 list/two")), "busy");
        drop(asking);
        assert_eq!(say(&place, "stop"), "ok");
        assert!(!is_alive(&first));
        assert_eq!(say(&place, "state"), "empty");
        let second = ask(&place, TWO);
        assert!(is_alive(&second));
        assert_eq!(say(&place, "stop"), "ok");
    }

    #[test]
    fn a_model_that_is_whole_on_the_card_is_counted_like_ollama_does() {
        let mut memory = Memory::default();
        for line in [
            "load_tensors: offloaded 33/33 layers to GPU",
            "load_tensors:        CUDA0 model buffer size =  2515.44 MiB",
            "load_tensors:    CUDA_Host model buffer size =   497.31 MiB",
            "sched_reserve: something else = 5 MiB",
        ] {
            memory.hear(line);
        }
        assert!(memory.whole);
        assert_eq!((memory.on_card.round(), memory.all.round()), (2515.0, 3013.0));
    }

    #[test]
    fn options_become_words_of_the_engine() {
        let words = |extra, card, word: &str| {
            let engine = Engine {
                extra,
                program: PathBuf::new(),
                models: PathBuf::new(),
                port: 0,
                card,
            };
            engine.option(word).map(|words| words.join(" "))
        };
        for (word, llama, kobold) in [
            ("gpu-layers=5", "--n-gpu-layers 5", "--gpulayers 5"),
            ("moe-layers=5", "--n-cpu-moe 5", "--moecpu 5"),
            ("batch=256", "--ubatch-size 256", "--batchsize 256"),
            (
                "precision=q8_0",
                "--cache-type-k q8_0 --cache-type-v q8_0",
                "--quantkv q8_0",
            ),
            ("flash-attention=off", "--flash-attn off", "--noflashattention"),
            ("flash-attention=on", "--flash-attn on", ""),
            ("mmap=on", "--load-mode mmap", "--usemmap"),
            ("mmap=off", "--load-mode none", ""),
            ("threads=4", "--threads 4", "--threads 4"),
        ] {
            assert_eq!(words(Extra::LlamaCpp, true, word).as_deref(), Some(llama));
            assert_eq!(words(Extra::KoboldCpp, true, word).as_deref(), Some(kobold));
        }
        assert_eq!(words(Extra::KoboldCpp, false, "gpu-layers=5").as_deref(), Some(""));
    }

    #[test]
    fn refuses_what_it_can_not_run() {
        let (place, _) = begin("refuses", IDLE);
        let missing = "4".repeat(64);
        for (line, answer) in [
            (format!("use {BARE} 4096 a"), "no-template"),
            (format!("use {missing} 4096 a"), "missing"),
            (format!("use ../../{} 4096 a", &ONE[6..]), "unknown"),
            (format!("use {ONE} 1 a"), "unknown"),
            (format!("use {ONE} 4096"), "unknown"),
            (format!("use {ONE} 4096 a --rpc"), "unknown"),
            (format!("use {ONE} 4096 a host=0.0.0.0"), "unknown"),
            (format!("use {ONE} 4096 a threads=0"), "unknown"),
            (format!("use {ONE} 4096 a threads=+4"), "unknown"),
            (format!("use {ONE} 4096 a precision=/etc/passwd"), "unknown"),
            (format!("use {ONE} 4096 a threads=4  mmap=on"), "unknown"),
            ("run something".into(), "unknown"),
        ] {
            assert_eq!(say(&place, &line), answer, "{line}");
        }
        fs::write(place.0.join("llama-server"), "#!/bin/sh\nexit 1\n").unwrap();
        assert_eq!(say(&place, &format!("use {ONE} 4096 a")), "not-starting");
    }

    #[test]
    fn ends_with_its_engine_when_idle() {
        let (place, runner) = begin("idle", Duration::from_millis(400));
        let process = ask(&place, ONE);
        // Looking at it is no use of it.
        while !runner.is_finished() {
            if let Ok(mut stream) = UnixStream::connect(place.0.join("sock")) {
                let _ = writeln!(stream, "state");
            }
            thread::sleep(Duration::from_millis(50));
        }
        runner.join().unwrap().unwrap();
        assert!(!is_alive(&process));
    }
}
