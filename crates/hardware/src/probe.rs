//! Collects the facts, from files below `root` and from two read-only programs.

use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

use crate::{
    Family, System,
    diagnose::{Answer, Answers, CardFacts, Facts},
};

const NVIDIA: &str = "0x10de";
const PATIENCE: Duration = Duration::from_secs(10);

/// What a program printed (its errors too, if it failed) and whether it succeeded.
pub struct Output {
    pub success: bool,
    pub text: String,
}

type Run = Box<dyn Fn(&str, &[&str]) -> Option<Output> + Send>;

pub struct Probe {
    pub(crate) root: PathBuf,
    /// Runs a program; `None` if it isn't installed.
    pub(crate) run: Run,
}

impl Probe {
    pub fn here() -> Self {
        Probe {
            root: "/".into(),
            run: Box::new(run),
        }
    }

    pub fn facts(&self) -> Facts {
        let kernel = self.read("proc/sys/kernel/osrelease").unwrap_or_default();
        let secure_boot = self.secure_boot();
        let cards = self.cards();
        let running = self.read("sys/module/nvidia/version");
        // Nothing to ask without a card or a running driver.
        let answers = if cards.is_empty() || running.is_none() {
            Answers::Failed
        } else {
            self.answers()
        };
        Facts {
            system: self.system(secure_boot),
            running,
            installed: self.module("version", &kernel),
            installed_since_start: self.installed_since_start(&kernel).unwrap_or(false),
            installed_for_other_kernel: self.installed_for_other_kernel(&kernel),
            signatures_required: secure_boot && !self.lockdown_off(),
            cuda_library: ["usr/lib64", "usr/lib/x86_64-linux-gnu", "usr/lib"]
                .iter()
                .any(|folder| self.root.join(folder).join("libcuda.so.1").exists()),
            answers,
            cards,
        }
    }

    pub(crate) fn read(&self, path: impl AsRef<Path>) -> Option<String> {
        fs::read_to_string(self.root.join(path))
            .ok()
            .map(|text| text.trim().to_string())
    }

    fn folder(&self, path: &str) -> Vec<PathBuf> {
        let entries = fs::read_dir(self.root.join(path)).into_iter().flatten().flatten();
        let mut paths: Vec<_> = entries.map(|entry| entry.path()).collect();
        paths.sort();
        paths
    }

    fn system(&self, secure_boot: bool) -> System {
        let release = self
            .read("etc/os-release")
            .or_else(|| self.read("usr/lib/os-release"))
            .unwrap_or_default();
        let value = |key: &str| {
            let line = release
                .lines()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))?;
            Some(line.trim_matches(['"', '\'']).to_string()).filter(|value| !value.is_empty())
        };
        let name = value("NAME").unwrap_or_else(|| "Linux".into());
        let processors = self.read("proc/cpuinfo").unwrap_or_default();
        let processor = processors
            .lines()
            .find(|line| line.starts_with("model name"))
            .and_then(|line| line.split_once(':'));
        System {
            name: value("VERSION_ID").map_or(name.clone(), |version| format!("{name} {version}")),
            family: if self.root.join("run/ostree-booted").exists() {
                Family::Other
            } else {
                family(&value("ID").unwrap_or_default(), &value("ID_LIKE").unwrap_or_default())
            },
            processor: processor.map(|(_, name)| name.replace("(R)", "").replace("(TM)", "").trim().to_string()),
            threads: processors.lines().filter(|line| line.starts_with("processor")).count(),
            memory_mib: self.read("proc/meminfo").and_then(|text| {
                let line = text
                    .lines()
                    .find_map(|line| line.strip_prefix("MemTotal:"))?
                    .trim()
                    .strip_suffix("kB")?;
                Some(line.trim().parse::<u64>().ok()? / 1024)
            }),
            disk_free_mib: rustix::fs::statvfs(self.root.join("var/lib"))
                .ok()
                .map(|disk| disk.f_bavail * disk.f_frsize / 1024 / 1024),
            secure_boot,
        }
    }

    fn secure_boot(&self) -> bool {
        self.folder("sys/firmware/efi/efivars")
            .iter()
            .find(|path| {
                path.file_name()
                    .and_then(OsStr::to_str)
                    .is_some_and(|name| name.starts_with("SecureBoot-"))
            })
            // Four bytes of attributes, then the value.
            .and_then(|path| fs::read(path).ok())
            .is_some_and(|bytes| bytes.get(4) == Some(&1))
    }

    /// Some systems (Arch, for example) load unsigned drivers even with Secure Boot on. If unsure, assume they don't.
    fn lockdown_off(&self) -> bool {
        self.read("sys/kernel/security/lockdown")
            .is_some_and(|text| text.contains("[none]"))
    }

    pub(crate) fn cards(&self) -> Vec<CardFacts> {
        let names = ["usr/share/hwdata/pci.ids", "usr/share/misc/pci.ids"]
            .iter()
            .find_map(|path| {
                fs::read(self.root.join(path))
                    .ok()
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            });
        let mut cards = vec![];
        for path in self.folder("sys/bus/pci/devices") {
            // These files are remembered by Linux; reading them doesn't wake a sleeping card.
            let is_display = self
                .read(path.join("class"))
                .is_some_and(|class| class.starts_with("0x03"));
            if !is_display || self.read(path.join("vendor")).as_deref() != Some(NVIDIA) {
                continue;
            }
            let device = self
                .read(path.join("device"))
                .and_then(|id| u16::from_str_radix(id.strip_prefix("0x")?, 16).ok());
            let (Some(device), Some(address)) = (device, path.file_name().and_then(OsStr::to_str)) else {
                continue;
            };
            cards.push(CardFacts {
                address: address.to_lowercase(),
                device,
                name: names.as_deref().and_then(|names| listed_name(names, device)),
                asleep: self.read(path.join("power/runtime_status")).as_deref() == Some("suspended"),
            });
        }
        cards
    }

    /// A field of NVIDIA's driver as installed for `kernel`, even when it isn't running.
    fn module(&self, field: &str, kernel: &str) -> Option<String> {
        let output = (self.run)("modinfo", &["-k", kernel, "-F", field, "nvidia"])?;
        output
            .text
            .lines()
            .next()
            .filter(|line| output.success && !line.is_empty())
            .map(str::to_string)
    }

    fn installed_since_start(&self, kernel: &str) -> Option<bool> {
        let file = self.module("filename", kernel)?;
        let changed = fs::metadata(self.root.join(file.trim_start_matches('/')))
            .ok()?
            .modified()
            .ok()?;
        let started: u64 = self
            .read("proc/stat")?
            .lines()
            .find_map(|line| line.strip_prefix("btime "))?
            .parse()
            .ok()?;
        Some(changed.duration_since(UNIX_EPOCH).ok()?.as_secs() > started)
    }

    fn installed_for_other_kernel(&self, running: &str) -> bool {
        self.folder("lib/modules")
            .iter()
            .filter_map(|path| path.file_name()?.to_str())
            .any(|kernel| kernel != running && self.module("version", kernel).is_some())
    }

    fn answers(&self) -> Answers {
        let query = [
            "--query-gpu=pci.bus_id,name,memory.total,compute_cap",
            "--format=csv,noheader,nounits",
        ];
        match (self.run)("nvidia-smi", &query) {
            None => Answers::NotInstalled,
            Some(output) if output.success => Answers::Cards(output.text.lines().filter_map(answer).collect()),
            Some(output) if output.text.contains("version mismatch") => Answers::Mismatch,
            Some(_) => Answers::Failed,
        }
    }
}

fn family(id: &str, like: &str) -> Family {
    // The system's own name first, then the ones it says it is based on. Ubuntu's relatives also name Debian.
    let names: Vec<_> = std::iter::once(id).chain(like.split_whitespace()).collect();
    let known = [
        ("fedora", Family::Fedora),
        ("ubuntu", Family::Ubuntu),
        ("debian", Family::Debian),
        ("arch", Family::Arch),
    ];
    // Red Hat Enterprise Linux and its copies also name Fedora, but their steps differ.
    if names.contains(&"rhel") {
        return Family::Other;
    }
    known
        .iter()
        .find(|(name, _)| names.contains(name))
        .map_or(Family::Other, |(_, family)| *family)
}

/// `00000000:01:00.0, NVIDIA GeForce RTX 4060 Laptop GPU, 8188, 8.9`
fn answer(line: &str) -> Option<Answer> {
    let fields: Vec<_> = line.split(',').map(str::trim).collect();
    let [address, name, memory, capability] = fields[..] else {
        return None;
    };
    let (domain, rest) = address.split_once(':')?;
    Some(Answer {
        address: format!("{:04x}:{}", u32::from_str_radix(domain, 16).ok()?, rest.to_lowercase()),
        name: name.to_string(),
        memory_mib: memory.parse().ok(),
        capability: capability
            .split_once('.')
            .and_then(|(major, minor)| Some((major.parse().ok()?, minor.parse().ok()?))),
    })
}

/// The name in brackets if there is one: `AD107M [GeForce RTX 4060 Max-Q / Mobile]`.
fn listed_name(list: &str, device: u16) -> Option<String> {
    let mut lines = list.lines().skip_while(|line| !line.starts_with("10de ")).skip(1);
    let start = format!("\t{device:04x} ");
    let line = lines
        .by_ref()
        .take_while(|line| line.starts_with(['\t', '#']))
        .find_map(|line| line.strip_prefix(&start))?;
    let name = line
        .split_once('[')
        .map_or(line, |(_, name)| name.trim_end_matches(']'));
    Some(format!("NVIDIA {}", name.trim()))
}

/// Runs a system program by its full path, in English, and stops it if it hangs.
fn run(program: &str, arguments: &[&str]) -> Option<Output> {
    let folders = ["/usr/bin", "/usr/sbin", "/bin", "/sbin"];
    let path = folders
        .iter()
        .map(|folder| Path::new(folder).join(program))
        .find(|path| path.exists())?;
    let failed = Output {
        success: false,
        text: String::new(),
    };
    let spawned = Command::new(path)
        .args(arguments)
        .env_clear()
        .env("LC_ALL", "C")
        .env("PATH", "/usr/bin:/usr/sbin")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = spawned else { return Some(failed) };
    let start = Instant::now();
    // These programs print a few lines, far less than a pipe holds, so waiting before reading can't block them.
    while matches!(child.try_wait(), Ok(None)) {
        if start.elapsed() > PATIENCE {
            let _ = child.kill();
            // Not waiting here: a program stuck inside the driver may never end.
            return Some(failed);
        }
        thread::sleep(Duration::from_millis(10));
    }
    let Ok(output) = child.wait_with_output() else {
        return Some(failed);
    };
    let success = output.status.success();
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    if !success {
        text += &String::from_utf8_lossy(&output.stderr);
    }
    Some(Output { success, text })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    const KERNEL: &str = "7.3.11-300.fc45.x86_64";

    /// A made-up computer in a temporary folder, removed afterwards.
    struct Computer(PathBuf);

    impl Computer {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let name = format!(
                "aidirectio-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let computer = Computer(std::env::temp_dir().join(name));
            let release = "NAME=\"Fedora Linux\"\nID=fedora\nVERSION_ID=45\n";
            let card = "sys/bus/pci/devices/0000:01:00.0";
            computer
                .file("etc/os-release", release)
                .file("proc/sys/kernel/osrelease", KERNEL)
                .file("proc/cpuinfo", "processor : 0\nmodel name : 13th Gen Intel(R) Core(TM) i9-13980HX\nprocessor : 1\n")
                .file("proc/meminfo", "MemTotal:       16777216 kB\n")
                .file("proc/stat", "cpu 1\nbtime 4000000000\n")
                .file(&format!("{card}/class"), "0x030000\n")
                .file(&format!("{card}/vendor"), "0x10de\n")
                .file(&format!("{card}/device"), "0x28e0\n")
                .file(&format!("{card}/power/runtime_status"), "suspended\n")
                .file("sys/bus/pci/devices/0000:00:02.0/class", "0x030000\n")
                .file("sys/bus/pci/devices/0000:00:02.0/vendor", "0x8086\n")
                .file("usr/share/hwdata/pci.ids", "10dd  X\n\t28e0  Wrong\n10de  NVIDIA Corporation\n\t28e0  AD107M [GeForce RTX 4060 Max-Q / Mobile]\n\t\t1043 28e0  Sub\n10df  Y\n")
                .file("sys/firmware/efi/efivars/SecureBoot-8be4df61", "\u{6}\0\0\0\u{1}")
                .file("sys/kernel/security/lockdown", "none [integrity] confidentiality")
                .file("lib/modules/old/x", "")
                .file(&format!("lib/modules/{KERNEL}/nvidia.ko"), "")
                .file("usr/lib64/libcuda.so.1", "")
        }

        fn file(self, path: &str, text: &str) -> Self {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
            self
        }

        /// The facts when NVIDIA's driver is installed for `kernels` and `nvidia-smi` gives `answer`.
        fn facts(&self, kernels: &'static [&'static str], answer: Option<(bool, &'static str)>) -> Facts {
            let run = move |program: &str, arguments: &[&str]| match (program, arguments) {
                ("modinfo", ["-k", kernel, "-F", field, "nvidia"]) => {
                    let text = if *field == "version" {
                        "620.85.02\n".into()
                    } else {
                        format!("/lib/modules/{kernel}/nvidia.ko\n")
                    };
                    let success = kernels.contains(kernel);
                    Some(Output {
                        success,
                        text: if success { text } else { String::new() },
                    })
                }
                ("nvidia-smi", _) => answer.map(|(success, text)| Output {
                    success,
                    text: text.into(),
                }),
                _ => panic!("{program} is not on the list of programs"),
            };
            Probe {
                root: self.0.clone(),
                run: Box::new(run),
            }
            .facts()
        }
    }

    impl Drop for Computer {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reads_a_working_laptop() {
        let computer = Computer::new().file("sys/module/nvidia/version", "620.85.02\n");
        let line = "00000000:01:00.0, NVIDIA GeForce RTX 4060 Laptop GPU, 8188, 8.9\n";
        let facts = computer.facts(&[KERNEL], Some((true, line)));
        assert_eq!(facts.system.name, "Fedora Linux 45");
        assert_eq!(
            facts.system.processor.as_deref(),
            Some("13th Gen Intel Core i9-13980HX")
        );
        assert_eq!((facts.system.threads, facts.system.memory_mib), (2, Some(16384)));
        assert!(facts.system.secure_boot && facts.signatures_required && facts.cuda_library);
        assert_eq!(facts.cards.len(), 1, "the Intel card doesn't count");
        assert!(facts.cards[0].asleep);
        assert_eq!(
            facts.cards[0].name.as_deref(),
            Some("NVIDIA GeForce RTX 4060 Max-Q / Mobile")
        );
        assert_eq!(facts.installed.as_deref(), Some("620.85.02"));
        assert!(!facts.installed_since_start && !facts.installed_for_other_kernel);
        let Answers::Cards(answers) = facts.answers else {
            panic!("no answer")
        };
        assert_eq!(answers[0].address, facts.cards[0].address);
        assert_eq!(
            (answers[0].memory_mib, answers[0].capability),
            (Some(8188), Some((8, 9)))
        );
    }

    #[test]
    fn notices_a_driver_installed_since_the_start() {
        let computer = Computer::new().file("proc/stat", "btime 1000\n");
        assert!(computer.facts(&[KERNEL], None).installed_since_start);
    }

    #[test]
    fn notices_a_driver_for_another_kernel_only() {
        let facts = Computer::new().facts(&["old"], None);
        assert!(facts.installed.is_none() && facts.installed_for_other_kernel);
    }

    #[test]
    fn tells_failures_of_nvidia_smi_apart() {
        let computer = Computer::new().file("sys/module/nvidia/version", "620.85.02");
        let mismatch = "Failed to initialize NVML: Driver/library version mismatch\n";
        assert_eq!(computer.facts(&[], Some((false, mismatch))).answers, Answers::Mismatch);
        assert_eq!(
            computer
                .facts(&[], Some((false, "Unable to determine the device handle")))
                .answers,
            Answers::Failed
        );
        assert_eq!(computer.facts(&[], None).answers, Answers::NotInstalled);
    }

    #[test]
    fn secure_boot_matters_only_when_enforced() {
        let computer = Computer::new().file("sys/kernel/security/lockdown", "[none] integrity confidentiality");
        let facts = computer.facts(&[], None);
        assert!(facts.system.secure_boot && !facts.signatures_required);
    }

    #[test]
    fn an_empty_system_is_no_crash() {
        let probe = Probe {
            root: "/nonexistent-aidirectio".into(),
            run: Box::new(|_, _| None),
        };
        let facts = probe.facts();
        assert!(facts.cards.is_empty() && !facts.system.secure_boot);
        assert_eq!(
            (facts.system.name.as_str(), facts.system.family),
            ("Linux", Family::Other)
        );
    }

    #[test]
    fn knows_the_families() {
        for (id, like, expected) in [
            ("fedora", "", Family::Fedora),
            ("debian", "", Family::Debian),
            ("ubuntu", "debian", Family::Ubuntu),
            ("linuxmint", "ubuntu debian", Family::Ubuntu),
            ("arch", "", Family::Arch),
            ("endeavouros", "arch", Family::Arch),
            ("rocky", "rhel centos fedora", Family::Other),
            ("opensuse-tumbleweed", "opensuse suse", Family::Other),
        ] {
            assert_eq!(family(id, like), expected, "{id}");
        }
        assert_eq!(
            Computer::new()
                .file("run/ostree-booted", "")
                .facts(&[], None)
                .system
                .family,
            Family::Other
        );
    }
}
