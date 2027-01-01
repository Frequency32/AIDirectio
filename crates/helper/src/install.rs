//! Installs and removes AIDirectio's own Ollama, and the engines that can be added to it. Everything it touches is in the constants below.

use std::{
    fmt,
    fs::{self, DirBuilder, File, OpenOptions, Permissions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::unix::{
        fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
        net::UnixStream,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use rustix::fs::{FlockOperation, MemfdFlags, flock, memfd_create, statvfs};
use sha2::{Digest, Sha256};

use crate::{
    CHOICE, DEFAULT_FOLDER, REVISION, SHA256, SIZE, VERSION,
    engines::Extra,
    folder::{self, NAME},
    installed_below, installed_extra_below, models_folder_below,
    release::{self, Package},
    tailscale::{System, system},
};

/// Programs: Ollama, the gateway, and a copy of this helper as the bridge.
const PROGRAMS: &str = "opt/aidirectio";
/// Models.
const MODELS: &str = "var/lib/aidirectio/ollama";
const SOCKET_FILES: &str = "run/aidirectio";
const USERS_FILE: &str = "etc/sysusers.d/aidirectio.conf";
pub(crate) const UNITS: &str = "etc/systemd/system";
/// Tells systemd about the folder the user chose.
const FOLDER_UNIT: &str = "etc/systemd/system/aidirectio-ollama.service.d";
const OLLAMA_USER: &str = "aidirectio-ollama";

pub(crate) const OLLAMA: &str = "aidirectio-ollama.service";
pub(crate) const BRIDGE: &str = "aidirectio-ollama-bridge.service";
pub(crate) const SOCKET: &str = "aidirectio-ollama-bridge.socket";
pub(crate) const GATEWAY: &str = "aidirectio-gateway.service";
pub(crate) const GATEWAY_SOCKET: &str = "aidirectio-gateway.socket";
/// Only there while other devices may connect; see `door.rs`.
pub(crate) const PHONE_SOCKET: &str = "aidirectio-phone.socket";
const DEVICES: &str = "var/lib/aidirectio/gateway";
const UNIT_FILES: [(&str, &str); 5] = [
    (OLLAMA, include_str!("../units/aidirectio-ollama.service")),
    (BRIDGE, include_str!("../units/aidirectio-ollama-bridge.service")),
    (SOCKET, include_str!("../units/aidirectio-ollama-bridge.socket")),
    (GATEWAY, include_str!("../units/aidirectio-gateway.service")),
    (GATEWAY_SOCKET, include_str!("../units/aidirectio-gateway.socket")),
];
const USERS: &str = include_str!("../units/aidirectio.sysusers");
/// The service files of each added engine, with `ENGINE` in place of its name.
const EXTRA_SERVICE: &str = include_str!("../units/engine.service");
const EXTRA_SOCKET: &str = include_str!("../units/engine.socket");
/// What the graphics card's driver keeps for them.
const CACHES: &str = "var/cache/aidirectio";

/// Where a package puts this helper.
const PACKAGED: &str = "usr/libexec/aidirectio/aidirectio-helper";
/// A new package waits here while it is checked. In memory, and closed to others.
const UPDATE: &str = "run/aidirectio-update";

/// Room for the unpacked files (2.8 GB) and some to spare, besides the archive itself.
const ROOM: u64 = 3_500_000_000;

#[derive(Debug)]
pub enum Problem {
    NotGenuine,
    DiskFull,
    Busy,
    NotStarting(String),
    BadFolder,
    UnsuitableDrive,
    FolderTaken,
    NotSupported,
    Step(String),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Problem::NotGenuine => write!(f, "The file is not the expected release."),
            Problem::DiskFull => write!(f, "There is not enough free disk space."),
            Problem::Busy => write!(f, "Another installation is running."),
            Problem::NotStarting(why) => write!(f, "The engine did not start: {why}"),
            Problem::BadFolder => write!(f, "Models can't be kept in this folder."),
            Problem::UnsuitableDrive => write!(f, "This drive can't keep files closed to other users."),
            Problem::FolderTaken => write!(f, "There is already something called {NAME} in this folder."),
            Problem::NotSupported => write!(f, "This Linux system isn't supported."),
            Problem::Step(what) => write!(f, "{what}"),
        }
    }
}

impl From<io::Error> for Problem {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::StorageFull {
            Problem::DiskFull
        } else {
            Problem::Step(error.to_string())
        }
    }
}

/// What the program complained about, if it failed.
type Run = Box<dyn Fn(&str, &[&str]) -> Result<(), String>>;
type Ask = Box<dyn Fn(&Path, &str) -> io::Result<String>>;
/// The user and group, the action, and the folders.
type AsUser = Box<dyn Fn((u32, u32), &str, &[&Path]) -> Result<(), Problem>>;

pub struct Installer {
    pub(crate) root: PathBuf,
    /// The only user who may use the gateway.
    pub(crate) owner: u32,
    /// Where this helper and the gateway are now.
    built: PathBuf,
    size: u64,
    sha256: String,
    /// The files of the added engines, with size and fingerprint.
    files: fn(Extra) -> Vec<(u64, String)>,
    /// Finds this system's package in a signed list.
    package: fn(&[u8], &[u8], &Path) -> Option<Package>,
    /// Runs a system program. Use it through `must` or `attempt`.
    pub(crate) run: Run,
    /// What Tailscale says about the private network.
    pub(crate) network: Box<dyn Fn() -> String>,
    /// Asks a socket file for a path.
    ask: Ask,
    /// Runs `copy-models` or `delete-models` as Ollama's user.
    as_user: AsUser,
}

/// Held while something is changed. Released on purpose, because a program that is just being started still holds the
/// file for a moment.
pub(crate) struct Lock(File);

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = flock(&self.0, FlockOperation::Unlock);
    }
}

impl Installer {
    pub fn here(owner: u32) -> Self {
        let helper = fs::read_link("/proc/self/exe").unwrap_or_default();
        Installer {
            root: "/".into(),
            owner,
            built: helper.parent().unwrap_or(Path::new("/")).to_path_buf(),
            size: SIZE,
            sha256: SHA256.into(),
            files: |extra| {
                extra
                    .files()
                    .iter()
                    .map(|file| (file.size, file.sha256.into()))
                    .collect()
            },
            package: release::package,
            run: Box::new(run),
            network: Box::new(|| {
                let answer = Command::new("/usr/bin/tailscale")
                    .args(["status", "--json"])
                    .stdin(Stdio::null())
                    .output();
                answer.map_or(String::new(), |answer| String::from_utf8_lossy(&answer.stdout).into())
            }),
            ask: Box::new(ask),
            as_user: Box::new(|user, action, folders| folder::as_user(user, folders, action)),
        }
    }

    pub(crate) fn at(&self, path: impl AsRef<Path>) -> PathBuf {
        self.root.join(path)
    }

    pub fn install(&self, archive: impl Read) -> Result<(), Problem> {
        let _lock = self.lock()?;
        let new = self.new_folder(self.size + ROOM)?;
        let result = self
            .unpack(archive, &new)
            .and_then(|()| self.replace(&new, "ollama", None));
        delete(&new)?;
        if result.is_err() && installed_below(&self.root).is_none() {
            self.clear(false)?;
        }
        result
    }

    /// An empty folder for unpacking, if there is room.
    fn new_folder(&self, room: u64) -> Result<PathBuf, Problem> {
        let programs = self.at(PROGRAMS);
        folder(&programs, 0o755)?;
        let space = statvfs(&programs).map_err(io::Error::from)?;
        if space.f_bavail * space.f_frsize < room {
            return Err(Problem::DiskFull);
        }
        let new = programs.join(".new");
        delete(&new)?;
        folder(&new, 0o700)?;
        Ok(new)
    }

    /// Adds another engine to Ollama. Its files arrive one after the other.
    pub fn install_extra(&self, extra: Extra, archive: impl Read) -> Result<(), Problem> {
        let _lock = self.lock()?;
        if installed_below(&self.root).is_none() {
            return Err(Problem::Step("Ollama has to be installed first.".into()));
        }
        let files = (self.files)(extra);
        let new = self.new_folder(files.iter().map(|(size, _)| size).sum::<u64>() + extra.room())?;
        let result = self
            .unpack_extra(extra, files, archive, &new)
            .and_then(|()| self.replace(&new, extra.id(), Some(extra)));
        delete(&new)?;
        if result.is_err() && installed_extra_below(&self.root, extra).is_none() {
            self.clear_extra(extra)?;
        }
        result
    }

    /// Every file is checked before anything looks inside it or runs it.
    fn unpack_extra(
        &self,
        extra: Extra,
        files: Vec<(u64, String)>,
        mut archive: impl Read,
        new: &Path,
    ) -> Result<(), Problem> {
        let mut checked = vec![];
        for (number, (size, sha256)) in files.into_iter().enumerate() {
            let path = new.join(format!("file-{number}"));
            checked.push(receive(&mut (&mut archive).take(size), &path, size, &sha256)?);
        }
        if archive.read(&mut [0])? != 0 {
            return Err(Problem::NotGenuine);
        }
        let target = new.join(extra.id());
        folder(&target, 0o755)?;
        match extra {
            Extra::LlamaCpp => {
                for file in checked {
                    unpack_llama_cpp(file, &target)?;
                }
                // Some systems lack this one too. Ollama brings it along.
                let own = self.at(PROGRAMS).join("ollama/lib/ollama/libgomp.so.1");
                if own.exists() {
                    fs::copy(own, target.join("libgomp.so.1"))?;
                }
            }
            Extra::KoboldCpp => {
                // Linux doesn't run a program that is still open for writing.
                drop(checked);
                self.unpack_koboldcpp(new, &target)?;
            }
        }
        Ok(fs::write(target.join("VERSION"), extra.version())?)
    }

    /// KoboldCpp is one program that can only unpack itself. It does so without admin rights, without a network, and
    /// with one folder to write to. What it leaves there is then given to the admin.
    fn unpack_koboldcpp(&self, new: &Path, target: &Path) -> Result<(), Problem> {
        // In a folder called "bin", SELinux lets it run.
        let bin = new.join("bin");
        folder(&bin, 0o755)?;
        let program = bin.join("koboldcpp");
        fs::rename(new.join("file-0"), &program)?;
        fs::set_permissions(&program, Permissions::from_mode(0o755))?;
        fs::set_permissions(new, Permissions::from_mode(0o755))?;
        let work = new.join("work");
        folder(&work, 0o700)?;
        let (user, group) = self.ollama_user()?;
        std::os::unix::fs::chown(&work, Some(user), Some(group))?;
        let (work_path, program) = (work.to_string_lossy(), program.to_string_lossy());
        self.attempt("restorecon", &["-RF", &new.to_string_lossy()]);
        let writable = format!("--property=ReadWritePaths={work_path}");
        let temporary = format!("--setenv=TMPDIR={work_path}");
        let home = format!("--setenv=HOME={work_path}");
        let inside = format!("{work_path}/unpacked");
        self.must(
            "systemd-run",
            &[
                "--wait",
                "--quiet",
                "--collect",
                "--uid=aidirectio-ollama",
                "--gid=aidirectio-ollama",
                "--property=PrivateNetwork=yes",
                "--property=ProtectSystem=strict",
                "--property=ProtectHome=yes",
                "--property=PrivateDevices=yes",
                "--property=PrivateTmp=yes",
                "--property=NoNewPrivileges=yes",
                "--property=CapabilityBoundingSet=",
                "--property=RuntimeMaxSec=300",
                &writable,
                &temporary,
                &home,
                "--",
                &program,
                "--unpack",
                &inside,
            ],
        )?;
        let unpacked = work.join("unpacked");
        take_over(&unpacked)?;
        fs::remove_dir(target)?;
        Ok(fs::rename(unpacked, target)?)
    }

    pub fn remove_extra(&self, extra: Extra) -> Result<(), Problem> {
        let _lock = self.lock()?;
        self.clear_extra(extra)
    }

    fn clear_extra(&self, extra: Extra) -> Result<(), Problem> {
        let (service, socket) = (extra.service(), extra.socket());
        self.attempt("systemctl", &["stop", &socket, &service]);
        self.attempt("systemctl", &["disable", &socket]);
        self.delete_extra_units(extra)?;
        delete(&self.at(PROGRAMS).join(extra.id()))?;
        delete(&self.at(CACHES).join(extra.id()))?;
        // Only if nothing else is in there.
        let _ = fs::remove_dir(self.at(CACHES));
        self.attempt("systemctl", &["daemon-reload"]);
        Ok(())
    }

    fn delete_extra_units(&self, extra: Extra) -> Result<(), Problem> {
        for name in [extra.service(), extra.socket(), format!("{}.d", extra.service())] {
            delete(&self.at(UNITS).join(name))?;
        }
        Ok(())
    }

    pub(crate) fn extras(&self) -> impl Iterator<Item = Extra> {
        Extra::ALL
            .into_iter()
            .filter(|extra| installed_extra_below(&self.root, *extra).is_some())
    }

    fn write_extra_units(&self) -> Result<(), Problem> {
        let choice = models_folder_below(&self.root);
        for extra in self.extras() {
            for (name, content) in [(extra.service(), EXTRA_SERVICE), (extra.socket(), EXTRA_SOCKET)] {
                let content = content.replace("ENGINE", extra.id());
                self.write(&format!("{UNITS}/{name}"), content.as_bytes(), 0o644)?;
            }
            let own = format!("{UNITS}/{}.d", extra.service());
            match &choice {
                Some(choice) => {
                    let unit = folder::read_only_unit(choice);
                    self.write(&format!("{own}/folder.conf"), unit.as_bytes(), 0o644)?;
                }
                None => delete(&self.at(own))?,
            }
        }
        Ok(())
    }

    /// Checks the archive before anything looks inside it.
    fn unpack(&self, archive: impl Read, new: &Path) -> Result<(), Problem> {
        let path = new.join("archive");
        let file = receive(&mut archive.take(self.size + 1), &path, self.size, &self.sha256)?;
        let target = new.join("ollama");
        folder(&target, 0o755)?;
        let unzipped = ruzstd::decoding::StreamingDecoder::new(io::BufReader::new(file))
            .map_err(|error| Problem::Step(format!("The archive can't be opened: {error}")))?;
        let mut files = tar::Archive::new(unzipped);
        // Only the admin may change the files, and none may give extra rights to whoever starts it.
        files.set_mask(0o7022);
        files.unpack(&target)?;
        fs::remove_file(path)?;
        Ok(fs::write(target.join("VERSION"), VERSION)?)
    }

    /// Puts the unpacked version in place and tries it. If it doesn't answer, the earlier one comes back.
    fn replace(&self, new: &Path, name: &str, extra: Option<Extra>) -> Result<(), Problem> {
        let programs = self.at(PROGRAMS);
        let (new, current, old) = (
            new.join(name),
            programs.join(name),
            programs.join(format!(".old-{name}")),
        );
        // Left over if the computer went off in the middle of an earlier update.
        if current.exists() {
            delete(&old)?;
        }
        self.write_ours()?;
        self.stop();
        if current.exists() {
            fs::rename(&current, &old)?;
        }
        fs::rename(new, &current)?;
        let result = self
            .start()
            .and_then(|()| extra.map_or(Ok(()), |extra| self.check(extra)));
        if result.is_err() && old.exists() {
            self.stop();
            delete(&current)?;
            fs::rename(&old, &current)?;
            let _ = self.start();
        } else if result.is_err() {
            delete(&current)?;
        }
        delete(&old)?;
        result?;
        // Last, so that an interrupted installation is offered an update.
        self.write(&format!("{PROGRAMS}/REVISION"), REVISION.as_bytes(), 0o644)
    }

    /// Brings everything except Ollama itself to this version.
    pub fn update(&self) -> Result<(), Problem> {
        let _lock = self.lock()?;
        if installed_below(&self.root).is_none() {
            return Err(Problem::Step("Ollama isn't installed.".into()));
        }
        self.write_ours()?;
        self.stop();
        self.start()?;
        if self.is_open() {
            self.know_own_name(true)?;
        }
        self.write(&format!("{PROGRAMS}/REVISION"), REVISION.as_bytes(), 0o644)
    }

    /// Installs a newer version of the whole package with the system's own package manager. What arrives is the signed
    /// list, its signature and the package. Everything is checked here, on a copy that only the admin can change.
    pub fn install_update(&self, mut from: impl Read) -> Result<(), Problem> {
        let lock = self.lock()?;
        let system = system(&self.root).ok_or(Problem::NotSupported)?;
        // Not while developing, where no package is installed.
        if !self.at(PACKAGED).exists() {
            return Err(Problem::NotSupported);
        }
        let (list, signature) = release::unpack(&mut from).ok_or(Problem::NotGenuine)?;
        let package = (self.package)(&list, &signature, &self.root).ok_or(Problem::NotGenuine)?;
        if !package.is_newer() {
            return Err(Problem::Step("This version isn't newer than the installed one.".into()));
        }
        let folder = self.at(UPDATE);
        delete(&folder)?;
        self::folder(&folder, 0o700)?;
        let path = folder.join(&package.name);
        let result = self.install_package(&mut from.take(release::BIGGEST), &path, &package.sha256, &system);
        delete(&folder)?;
        result?;
        // The new helper brings the services to its version too, so that the password is needed only once. If that
        // fails, the window offers it again.
        drop(lock);
        if installed_below(&self.root).is_some() {
            self.attempt(
                "env",
                &[&format!("SUDO_UID={}", self.owner), &format!("/{PACKAGED}"), "update"],
            );
        }
        Ok(())
    }

    fn install_package(&self, from: &mut impl Read, path: &Path, sha256: &str, system: &System) -> Result<(), Problem> {
        let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
        if copy_and_hash(from, &mut file)?.1 != sha256 {
            return Err(Problem::NotGenuine);
        }
        drop(file);
        let path = path.to_string_lossy();
        match system {
            System::Fedora => self.must("dnf", &["-y", "install", &path]),
            System::Apt(..) => self.apt(&["install", &path]),
            System::Arch => self.must("pacman", &["-U", "--noconfirm", &path]),
        }
    }

    /// The users, our two programs and the service files.
    fn write_ours(&self) -> Result<(), Problem> {
        self.write(USERS_FILE, USERS.as_bytes(), 0o644)?;
        self.must("systemd-sysusers", &[&self.at(USERS_FILE).to_string_lossy()])?;
        for name in ["aidirectio-helper", "aidirectio-gateway"] {
            self.write_program(name)?;
        }
        for (name, content) in UNIT_FILES {
            let content = content.replace("OWNER", &self.owner.to_string());
            self.write(&format!("{UNITS}/{name}"), content.as_bytes(), 0o644)?;
        }
        self.write_choice(models_folder_below(&self.root).as_deref())
    }

    /// Moves the models to a folder the user chose, or back to the usual place.
    pub fn use_folder(&self, chosen: Option<&str>) -> Result<(), Problem> {
        let _lock = self.lock()?;
        if installed_below(&self.root).is_none() {
            return Err(Problem::Step("Ollama isn't installed.".into()));
        }
        let before = models_folder_below(&self.root);
        let after = chosen.map(|chosen| format!("{chosen}/{NAME}"));
        if before == after {
            return Ok(());
        }
        let user = self.ollama_user()?;
        let mut new = false;
        if let Some(chosen) = chosen {
            let parent = self.at(chosen.get(1..).unwrap_or_default());
            // A link anywhere on the way could lead to another place later.
            if !folder::is_allowed(chosen) || fs::canonicalize(&parent).ok() != Some(parent.clone()) {
                return Err(Problem::BadFolder);
            }
            new = folder::create(&parent, NAME, user)?;
        }
        let place = |choice: &Option<String>| self.at(&choice.as_deref().unwrap_or(DEFAULT_FOLDER)[1..]);
        let (from, to) = (place(&before), place(&after));
        let known = self.count_models();
        self.stop();
        // If the earlier drive is gone, there is nothing to move, and its models stay on it.
        let moved = from.is_dir();
        let result = if moved {
            (self.as_user)(user, "copy-models", &[&from, &to])
        } else {
            Ok(())
        };
        let result = result
            .and_then(|()| self.write_choice(after.as_deref()))
            .and_then(|()| self.start())
            // Only then may the originals go.
            .and_then(|()| match (moved, known, self.count_models()) {
                (true, Some(known), now) if now < Some(known) => Err(Problem::Step(
                    "Not all models arrived, so everything was put back.".into(),
                )),
                _ => Ok(()),
            });
        let left = if result.is_ok() {
            moved.then_some((from, before.is_some()))
        } else {
            self.stop();
            self.write_choice(before.as_deref())?;
            let _ = self.start();
            (new || after.is_none()).then_some((to, after.is_some()))
        };
        if let Some((folder, ours)) = left {
            self.discard(user, &folder, ours);
        }
        result
    }

    fn count_models(&self) -> Option<usize> {
        let answer = (self.ask)(&self.at(SOCKET_FILES).join("ollama.sock"), "/api/tags").ok()?;
        Some(answer.matches("\"digest\":").count())
    }

    /// Deletes the models in a folder, and the folder if it is one we made.
    fn discard(&self, user: (u32, u32), folder: &Path, ours: bool) {
        if (self.as_user)(user, "delete-models", &[folder]).is_ok() && ours {
            let _ = fs::remove_dir(folder);
        }
    }

    fn ollama_user(&self) -> Result<(u32, u32), Problem> {
        let users = fs::read_to_string(self.at("etc/passwd"))?;
        let numbers = users.lines().find_map(|line| {
            let mut parts = line.strip_prefix(OLLAMA_USER)?.strip_prefix(":")?.split(':').skip(1);
            Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
        });
        numbers.ok_or(Problem::Step("Ollama's user is missing.".into()))
    }

    fn write_program(&self, name: &str) -> Result<(), Problem> {
        self.write(
            &format!("{PROGRAMS}/bin/{name}"),
            &fs::read(self.built.join(name))?,
            0o755,
        )
    }

    fn write_choice(&self, choice: Option<&str>) -> Result<(), Problem> {
        let Some(choice) = choice else {
            delete(&self.at(CHOICE))?;
            return Ok(delete(&self.at(FOLDER_UNIT))?);
        };
        // The place where the folder is shown to Ollama has to exist, and to be Ollama's.
        let user = self.ollama_user()?;
        folder(&self.at("var/lib/aidirectio"), 0o755)?;
        for place in [MODELS, &DEFAULT_FOLDER[1..]] {
            let place = self.at(place);
            if place.is_dir() {
                continue;
            }
            // Only the admin and Ollama can change this way, so a link in it is the admin's wish.
            folder::create(
                &fs::canonicalize(place.parent().expect("not the root"))?,
                place.file_name().and_then(|name| name.to_str()).expect("a name"),
                user,
            )?;
        }
        self.write(CHOICE, choice.as_bytes(), 0o644)?;
        self.write(
            &format!("{FOLDER_UNIT}/folder.conf"),
            folder::unit(choice).as_bytes(),
            0o644,
        )
    }

    /// Whether the engine's program runs on this system.
    fn check(&self, extra: Extra) -> Result<(), Problem> {
        let socket = self.at(SOCKET_FILES).join(format!("{}.sock", extra.id()));
        match (self.ask)(&socket, "/check") {
            Ok(answer) if answer.contains(extra.says()) => Ok(()),
            Ok(answer) => {
                let why = answer.lines().rfind(|line| !line.trim().is_empty()).unwrap_or_default();
                Err(Problem::NotStarting(why.chars().take(300).collect()))
            }
            Err(error) => Err(Problem::NotStarting(error.to_string())),
        }
    }

    fn start(&self) -> Result<(), Problem> {
        self.write_extra_units()?;
        let extras: Vec<_> = self.extras().map(|extra| (extra.service(), extra.socket())).collect();
        // On systems with SELinux (Fedora), each file needs the label for its place.
        let names = UNIT_FILES.iter().map(|(name, _)| *name);
        let names = names.chain(
            extras
                .iter()
                .flat_map(|(service, socket)| [service.as_str(), socket.as_str()]),
        );
        let units: Vec<_> = names
            .map(|name| self.at(UNITS).join(name).to_string_lossy().into_owned())
            .collect();
        let (programs, users) = (self.at(PROGRAMS), self.at(USERS_FILE));
        let mut labels = vec!["-RF".into(), programs.to_string_lossy(), users.to_string_lossy()];
        labels.extend(units.iter().map(Into::into));
        self.attempt("restorecon", &labels.iter().map(AsRef::as_ref).collect::<Vec<_>>());

        self.must("systemctl", &["daemon-reload"])?;
        self.open_sockets()?;
        let sockets = self.at(SOCKET_FILES);
        match (self.ask)(&sockets.join("gateway.sock"), "/health") {
            Ok(answer) if answer.contains("\"ok\"") => {}
            _ => return Err(Problem::NotStarting("the gateway didn't answer".into())),
        }
        match (self.ask)(&sockets.join("ollama.sock"), "/api/version") {
            Ok(answer) if answer.contains(&format!("\"{VERSION}\"")) => Ok(()),
            Ok(_) => Err(Problem::NotStarting("another version answered".into())),
            Err(error) => Err(Problem::NotStarting(error.to_string())),
        }
    }

    fn stop(&self) {
        // Fails if they aren't there, which is fine.
        for extra in Extra::ALL {
            self.attempt("systemctl", &["stop", &extra.socket(), &extra.service()]);
        }
        self.attempt("systemctl", &["stop", PHONE_SOCKET]);
        self.attempt("systemctl", &["stop", GATEWAY_SOCKET, GATEWAY, SOCKET, BRIDGE, OLLAMA]);
    }

    pub fn remove(&self, models_too: bool) -> Result<(), Problem> {
        let _lock = self.lock()?;
        self.clear(models_too)
    }

    fn clear(&self, models_too: bool) -> Result<(), Problem> {
        // If Tailscale doesn't answer, only its rule stays, which closes this computer.
        let _ = self.shut();
        self.stop();
        // Which devices were allowed.
        delete(&self.at(DEVICES))?;
        self.attempt("systemctl", &["disable", SOCKET, GATEWAY_SOCKET]);
        // Without Ollama, nobody looks after the models of the other engines.
        for extra in Extra::ALL {
            self.attempt("systemctl", &["disable", &extra.socket()]);
            self.delete_extra_units(extra)?;
        }
        delete(&self.at(CACHES))?;
        for (name, _) in UNIT_FILES {
            delete(&self.at(UNITS).join(name))?;
        }
        delete(&self.at(FOLDER_UNIT))?;
        if models_too && let (Some(choice), Ok(user)) = (models_folder_below(&self.root), self.ollama_user()) {
            // Ollama's user deletes them with this program, which may have been removed earlier.
            self.write_program("aidirectio-helper")?;
            self.discard(user, &self.at(&choice[1..]), true);
        }
        delete(&self.at(USERS_FILE))?;
        delete(&self.at(PROGRAMS))?;
        delete(&self.at(SOCKET_FILES))?;
        self.attempt("systemctl", &["daemon-reload"]);
        if models_too {
            delete(&self.at(MODELS))?;
            delete(&self.at(CHOICE))?;
            // Only if nothing else is in there.
            let _ = fs::remove_dir(self.at("var/lib/aidirectio"));
            for user in ["aidirectio-ollama", "aidirectio"] {
                self.attempt("userdel", &[user]);
            }
        }
        Ok(())
    }

    pub(crate) fn lock(&self) -> Result<Lock, Problem> {
        folder(&self.at("run"), 0o755)?;
        let path = self.at("run/aidirectio-helper.lock");
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)?;
        flock(&file, FlockOperation::NonBlockingLockExclusive).map_err(|_| Problem::Busy)?;
        Ok(Lock(file))
    }

    /// Writes a file completely or not at all.
    pub(crate) fn write(&self, path: &str, content: &[u8], mode: u32) -> Result<(), Problem> {
        let path = self.at(path);
        folder(path.parent().expect("every path here has a folder"), 0o755)?;
        let mut name = path.file_name().expect("every path here has a name").to_os_string();
        name.push(".new");
        let new = path.with_file_name(name);
        delete(&new)?;
        let mut file = OpenOptions::new().write(true).create_new(true).mode(mode).open(&new)?;
        file.write_all(content)?;
        file.set_permissions(Permissions::from_mode(mode))?;
        Ok(fs::rename(new, path)?)
    }

    /// Runs a program that has to succeed. If it doesn't, its own words are part of the problem.
    pub(crate) fn must(&self, program: &str, arguments: &[&str]) -> Result<(), Problem> {
        (self.run)(program, arguments).map_err(|why| {
            let what = format!("This didn't work: {program} {}\n{why}", arguments.join(" "));
            Problem::Step(what.trim_end().into())
        })
    }

    /// Runs a program that may fail, such as stopping a service that isn't there. Its complaints would only worry
    /// whoever reads along while the package is installed, so nobody sees them.
    pub(crate) fn attempt(&self, program: &str, arguments: &[&str]) -> bool {
        (self.run)(program, arguments).is_ok()
    }
}

/// Writes what arrives to a new file, and refuses it if it isn't exactly the expected one.
fn receive(from: &mut impl Read, path: &Path, size: u64, sha256: &str) -> Result<File, Problem> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    if copy_and_hash(from, &mut file)? != (size, sha256.to_string()) {
        return Err(Problem::NotGenuine);
    }
    file.rewind()?;
    Ok(file)
}

/// Takes only the server, its libraries and the license out of one of llama.cpp's archives. The other programs in it,
/// and the library for working over a network, stay out.
fn unpack_llama_cpp(mut file: File, target: &Path) -> Result<(), Problem> {
    let mut start = [0; 8];
    file.read_exact(&mut start)?;
    if &start == b"!<arch>\n" {
        let inside = package_content(io::BufReader::new(file))?;
        let unzipped = ruzstd::decoding::StreamingDecoder::new(inside)
            .map_err(|error| Problem::Step(format!("The package can't be opened: {error}")))?;
        return pick_libraries(unzipped, target);
    }
    file.rewind()?;
    pick_libraries(flate2::read::GzDecoder::new(io::BufReader::new(file)), target)
}

/// The part with the files of an Ubuntu package. A package is a row of parts, each with a head of 60 letters that says
/// its name and length.
fn package_content(mut package: impl Read) -> Result<impl Read, Problem> {
    loop {
        let mut head = [0; 60];
        package.read_exact(&mut head)?;
        let text = |from: usize, to: usize| {
            std::str::from_utf8(&head[from..to])
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        let size: u64 = text(48, 58)
            .parse()
            .map_err(|_| Problem::Step("The package is broken.".into()))?;
        if text(0, 16).trim_end_matches('/') == "data.tar.zst" {
            return Ok(package.take(size));
        }
        // Parts begin at even places.
        io::copy(&mut (&mut package).take(size + size % 2), &mut io::sink())?;
    }
}

fn pick_libraries(archive: impl Read, target: &Path) -> Result<(), Problem> {
    let mut files = tar::Archive::new(archive);
    files.set_mask(0o7022);
    for entry in files.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let wanted = name == "llama-server" || name == "LICENSE" || name.starts_with("lib") && name.contains(".so");
        let kind = entry.header().entry_type();
        let plain = kind.is_file()
            || kind.is_symlink()
                && entry
                    .link_name()?
                    .is_some_and(|to| to.components().count() == 1 && to.file_name().is_some());
        if wanted && plain && !name.contains("-rpc") {
            entry.unpack(target.join(name))?;
        }
    }
    Ok(())
}

/// Gives files that another user has made to whoever runs this, without any extra rights. Only plain files and
/// folders are allowed.
fn take_over(path: &Path) -> Result<(), Problem> {
    let about = fs::symlink_metadata(path)?;
    if !about.is_dir() && !about.is_file() {
        return Err(Problem::Step("There is something unexpected among the files.".into()));
    }
    let (user, group) = (rustix::process::geteuid().as_raw(), rustix::process::getegid().as_raw());
    std::os::unix::fs::lchown(path, Some(user), Some(group))?;
    let runs = about.is_dir() || about.permissions().mode() & 0o100 != 0;
    fs::set_permissions(path, Permissions::from_mode(if runs { 0o755 } else { 0o644 }))?;
    if about.is_dir() {
        for entry in fs::read_dir(path)? {
            take_over(&entry?.path())?;
        }
    }
    Ok(())
}

fn folder(path: &Path, mode: u32) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(mode).create(path)
}

/// Deletes a file, or a folder with everything in it. Links are deleted, not followed.
pub(crate) fn delete(path: &Path) -> io::Result<()> {
    let result = match fs::symlink_metadata(path) {
        Ok(kind) if kind.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };
    result.or_else(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            Ok(())
        } else {
            Err(error)
        }
    })
}

fn copy_and_hash(from: &mut impl Read, to: &mut impl Write) -> io::Result<(u64, String)> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    let mut size = 0;
    loop {
        match from.read(&mut buffer)? {
            0 => return Ok((size, hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect())),
            count => {
                hash.update(&buffer[..count]);
                to.write_all(&buffer[..count])?;
                size += count as u64;
            }
        }
    }
}

/// Runs a system program by its full path, with none of the caller's settings.
fn run(program: &str, arguments: &[&str]) -> Result<(), String> {
    let folders = ["/usr/bin", "/usr/sbin", "/bin", "/sbin"];
    let path = folders
        .iter()
        .map(|folder| Path::new(folder).join(program))
        .find(|path| path.exists())
        .ok_or("It isn't installed.")?;
    let try_it = || -> io::Result<Option<String>> {
        // Not a pipe: something that goes on in the background could hold that open, and this would wait for it.
        let mut said = File::from(memfd_create("said", MemfdFlags::CLOEXEC)?);
        let status = Command::new(path)
            .args(arguments)
            .env_clear()
            .env("LC_ALL", "C")
            .env("PATH", "/usr/bin:/usr/sbin")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(said.try_clone()?)
            .status()?;
        if status.success() {
            return Ok(None);
        }
        // The end says why.
        let start = said.metadata()?.len().saturating_sub(4096);
        said.seek(SeekFrom::Start(start))?;
        let mut words = Vec::new();
        said.read_to_end(&mut words)?;
        Ok(Some(String::from_utf8_lossy(&words).trim().into()))
    };
    match try_it() {
        Ok(None) => Ok(()),
        Ok(Some(why)) => Err(why),
        Err(error) => Err(error.to_string()),
    }
}

fn ask(socket: &Path, path: &str) -> io::Result<String> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(Duration::from_secs(90)))?;
    write!(
        stream,
        "GET {path} HTTP/1.0\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )?;
    let mut answer = String::new();
    stream.take(64 * 1024).read_to_string(&mut answer)?;
    Ok(answer)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    // A tiny archive with bin/ollama (mode 6777) in it, made with tar and zstd.
    const ARCHIVE: &[u8] = include_bytes!("../tests/tiny.tar.zst");

    pub(crate) struct Computer {
        pub(crate) root: PathBuf,
        pub(crate) ran: Rc<RefCell<Vec<String>>>,
    }

    impl Computer {
        pub(crate) fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("aidirectio-helper-{}-{name}", std::process::id()));
            delete(&root).unwrap();
            fs::create_dir_all(root.join("built")).unwrap();
            for name in ["aidirectio-helper", "aidirectio-gateway"] {
                fs::write(root.join("built").join(name), name).unwrap();
            }
            // Ollama's user is whoever runs the tests.
            let (user, group) = (rustix::process::getuid().as_raw(), rustix::process::getgid().as_raw());
            fs::create_dir_all(root.join("etc")).unwrap();
            fs::write(
                root.join("etc/passwd"),
                format!("root:x:0:0::/:/bin/sh\naidirectio-ollama:x:{user}:{group}::/:/bin/no\n"),
            )
            .unwrap();
            Computer {
                root,
                ran: Rc::default(),
            }
        }

        pub(crate) fn installer(&self, answer: &'static str) -> Installer {
            let ran = Rc::clone(&self.ran);
            Installer {
                root: self.root.clone(),
                owner: 1234,
                built: self.root.join("built"),
                size: ARCHIVE.len() as u64,
                sha256: copy_and_hash(&mut &*ARCHIVE, &mut io::sink()).unwrap().1,
                files: |extra| files_of(extra).iter().map(|file| known(file)).collect(),
                as_user: Box::new(|_, action, folders| match action {
                    "copy-models" => folder::copy(folders[0], folders[1], |_, _| {}),
                    _ => Ok(folder::empty(folders[0])?),
                }),
                run: Box::new(move |program, arguments| {
                    ran.borrow_mut().push(format!("{program} {}", arguments.join(" ")));
                    // KoboldCpp unpacks itself, with odd rights.
                    if program == "systemd-run" {
                        let inside = Path::new(arguments.last().unwrap()).join("_internal");
                        fs::create_dir_all(&inside).unwrap();
                        let launcher = inside.with_file_name("koboldcpp-launcher");
                        fs::write(&launcher, "").unwrap();
                        fs::set_permissions(&launcher, Permissions::from_mode(0o6700)).unwrap();
                        fs::write(inside.join("lib.so"), "").unwrap();
                    }
                    Ok(())
                }),
                package: |list, _, _| {
                    let mut parts = std::str::from_utf8(list).ok()?.split(' ').map(String::from);
                    Some(Package {
                        version: parts.next()?,
                        name: parts.next()?,
                        sha256: parts.next()?,
                    })
                },
                network: Box::new(String::new),
                ask: Box::new(move |_, path| {
                    if path == "/health" {
                        return Ok("{\"status\":\"ok\"}".into());
                    }
                    Ok(answer.replace("VERSION", VERSION))
                }),
            }
        }

        pub(crate) fn files(&self) -> Vec<String> {
            fn walk(folder: &Path, root: &Path, found: &mut Vec<String>) {
                for entry in fs::read_dir(folder).unwrap().flatten() {
                    match entry.file_type().unwrap().is_dir() {
                        true => walk(&entry.path(), root, found),
                        false => found.push(entry.path().strip_prefix(root).unwrap().to_string_lossy().into_owned()),
                    }
                }
            }
            let mut found = vec![];
            walk(&self.root, &self.root, &mut found);
            found.retain(|path| !path.ends_with(".lock") && !path.starts_with("built/") && path != "etc/passwd");
            found.sort();
            found
        }
    }

    fn known(file: &[u8]) -> (u64, String) {
        copy_and_hash(&mut &*file, &mut io::sink()).unwrap()
    }

    /// Small stand-ins for the engines' files.
    fn files_of(extra: Extra) -> Vec<Vec<u8>> {
        let pack = |names: &[&str]| {
            let mut files = tar::Builder::new(flate2::write::GzEncoder::new(vec![], Default::default()));
            for name in names {
                let mut about = tar::Header::new_gnu();
                about.set_mode(0o6777);
                if let Some((name, to)) = name.split_once(" -> ") {
                    about.set_entry_type(tar::EntryType::Symlink);
                    about.set_size(0);
                    files.append_link(&mut about, name, to).unwrap();
                } else {
                    about.set_size(1);
                    files.append_data(&mut about, name, &b"x"[..]).unwrap();
                }
            }
            files.into_inner().unwrap().finish().unwrap()
        };
        match extra {
            Extra::LlamaCpp => vec![
                pack(&[
                    "b1/llama-server",
                    "b1/llama-cli",
                    "b1/LICENSE",
                    "b1/libggml.so.1",
                    "b1/libggml.so -> libggml.so.1",
                    "b1/libggml-rpc.so",
                    "b1/libbad.so -> /etc/passwd",
                    "b1/libworse.so -> ../../bin/aidirectio-helper",
                ]),
                pack(&["cudart/libcudart.so.12"]),
                PACKAGE.to_vec(),
            ],
            Extra::KoboldCpp => vec![b"a program".to_vec()],
        }
    }

    impl Drop for Computer {
        fn drop(&mut self) {
            let _ = delete(&self.root);
        }
    }

    const GOOD: &str = "{\"version\":\"VERSION\"}";
    const INSTALLED: [&str; 11] = [
        "etc/systemd/system/aidirectio-gateway.service",
        "etc/systemd/system/aidirectio-gateway.socket",
        "etc/systemd/system/aidirectio-ollama-bridge.service",
        "etc/systemd/system/aidirectio-ollama-bridge.socket",
        "etc/systemd/system/aidirectio-ollama.service",
        "etc/sysusers.d/aidirectio.conf",
        "opt/aidirectio/REVISION",
        "opt/aidirectio/bin/aidirectio-gateway",
        "opt/aidirectio/bin/aidirectio-helper",
        "opt/aidirectio/ollama/VERSION",
        "opt/aidirectio/ollama/bin/ollama",
    ];

    #[test]
    fn only_what_matters_is_said() {
        let computer = Computer::new("words");
        let mut installer = computer.installer("");
        installer.run = Box::new(run);
        assert!(installer.attempt("true", &[]) && !installer.attempt("ls", &["/not/there"]));
        assert!(installer.must("true", &[]).is_ok());
        let said = installer.must("ls", &["/not/there"]).unwrap_err().to_string();
        assert!(
            said.starts_with("This didn't work: ls /not/there\nls: ") && said.ends_with("No such file or directory"),
            "{said}"
        );
        let said = installer.must("not-a-program", &[]).unwrap_err().to_string();
        assert_eq!(said, "This didn't work: not-a-program \nIt isn't installed.");
        // Something left running in the background doesn't hold it up.
        let began = std::time::Instant::now();
        assert!(installer.attempt("sh", &["-c", "sleep 5 &"]) && began.elapsed().as_secs() < 3);
    }

    #[test]
    fn a_new_version_is_installed_only_if_it_is_genuine_and_newer() {
        let computer = Computer::new("new-version");
        let installer = computer.installer(GOOD);
        let send = |version: &str, sha256: &str| {
            let list = format!("{version} aidirectio.rpm {sha256}");
            installer.install_update(&[release::pack(list.as_bytes(), b""), b"package".to_vec()].concat()[..])
        };
        let right = known(b"package").1;
        fs::write(computer.root.join("etc/os-release"), "ID=fedora\n").unwrap();
        // Nothing was installed from a package.
        assert!(matches!(send("99.0.0", &right), Err(Problem::NotSupported)));
        installer.write(PACKAGED, b"", 0o755).unwrap();
        assert!(matches!(send("99.0.0", &known(b"other").1), Err(Problem::NotGenuine)));
        for old in [release::OWN, "0.0.1"] {
            assert!(matches!(send(old, &right), Err(Problem::Step(_))));
        }
        assert!(matches!(
            installer.install_update(&b"nonsense"[..]),
            Err(Problem::NotGenuine)
        ));
        assert!(computer.ran.borrow().is_empty());
        send("99.0.0", &right).unwrap();
        let path = computer.root.join(UPDATE).join("aidirectio.rpm");
        assert_eq!(*computer.ran.borrow(), [format!("dnf -y install {}", path.display())]);
        assert!(!computer.root.join(UPDATE).exists());
        // With engines, their services follow.
        installer.install(ARCHIVE).unwrap();
        computer.ran.borrow_mut().clear();
        send("99.0.0", &right).unwrap();
        assert_eq!(
            computer.ran.borrow()[1],
            format!("env SUDO_UID=1234 /{PACKAGED} update")
        );
    }

    #[test]
    fn installs_and_removes_exactly_its_own_files() {
        let computer = Computer::new("whole");
        let installer = computer.installer(GOOD);
        installer.install(ARCHIVE).unwrap();
        assert_eq!(computer.files(), INSTALLED);
        assert_eq!(installed_below(&computer.root).as_deref(), Some(VERSION));
        let mode = fs::metadata(computer.root.join("opt/aidirectio/ollama/bin/ollama"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o7777, 0o755, "no extra rights survive");

        let model = computer.root.join(MODELS).join("models/one");
        fs::create_dir_all(model.parent().unwrap()).unwrap();
        fs::write(&model, "").unwrap();
        installer.remove(false).unwrap();
        assert_eq!(computer.files(), ["var/lib/aidirectio/ollama/models/one"]);
        assert!(!computer.ran.borrow().iter().any(|one| one.starts_with("userdel")));
        installer.remove(true).unwrap();
        assert!(computer.files().is_empty());
    }

    // Made like an Ubuntu package, with ar, tar and zstd: libssl.so.3 and engines-3/afalg.so.
    const PACKAGE: &[u8] = include_bytes!("../tests/tiny.deb");
    const ALL_GOOD: &str = "\"VERSION\" build 13368 1.127.1";

    fn with(more: &[&str]) -> Vec<String> {
        let mut files: Vec<_> = INSTALLED.iter().chain(more).map(ToString::to_string).collect();
        files.sort();
        files
    }

    const LLAMA_CPP: [&str; 9] = [
        "etc/systemd/system/aidirectio-llama-cpp.service",
        "etc/systemd/system/aidirectio-llama-cpp.socket",
        "opt/aidirectio/llama-cpp/LICENSE",
        "opt/aidirectio/llama-cpp/VERSION",
        "opt/aidirectio/llama-cpp/libcudart.so.12",
        "opt/aidirectio/llama-cpp/libggml.so",
        "opt/aidirectio/llama-cpp/libggml.so.1",
        "opt/aidirectio/llama-cpp/libssl.so.3",
        "opt/aidirectio/llama-cpp/llama-server",
    ];

    #[test]
    fn adds_engines_to_ollama_and_removes_them() {
        let computer = Computer::new("extras");
        let installer = computer.installer(ALL_GOOD);
        let (llama, kobold) = (files_of(Extra::LlamaCpp).concat(), files_of(Extra::KoboldCpp).concat());
        assert!(
            installer.install_extra(Extra::LlamaCpp, &llama[..]).is_err(),
            "not without Ollama"
        );
        assert!(computer.files().is_empty());
        installer.install(ARCHIVE).unwrap();

        installer.install_extra(Extra::LlamaCpp, &llama[..]).unwrap();
        assert_eq!(computer.files(), with(&LLAMA_CPP));
        let programs = computer.root.join(PROGRAMS);
        let mode = |path: &str| fs::metadata(programs.join(path)).unwrap().permissions().mode() & 0o7777;
        assert_eq!(mode("llama-cpp/llama-server"), 0o755);

        installer.install_extra(Extra::KoboldCpp, &kobold[..]).unwrap();
        assert_eq!(mode("koboldcpp/koboldcpp-launcher"), 0o755, "no extra rights survive");
        assert_eq!(mode("koboldcpp/_internal/lib.so"), 0o644);
        assert_eq!(
            installed_extra_below(&computer.root, Extra::KoboldCpp).as_deref(),
            Some("1.127.1")
        );
        let ran = computer.ran.borrow().clone();
        let unpacking = ran.iter().find(|one| one.starts_with("systemd-run")).unwrap();
        for part in [
            "--uid=aidirectio-ollama",
            "PrivateNetwork=yes",
            "ProtectSystem=strict",
            "NoNewPrivileges=yes",
        ] {
            assert!(unpacking.contains(part), "{part}");
        }
        for extra in Extra::ALL {
            let unit = |name: String| fs::read_to_string(computer.root.join(UNITS).join(name)).unwrap();
            let (service, socket) = (unit(extra.service()), unit(extra.socket()));
            assert!(!service.contains("ENGINE") && !socket.contains("ENGINE"));
            for line in [
                "PrivateNetwork=yes",
                "ProtectSystem=strict",
                "ProtectHome=yes",
                "LimitCORE=0",
            ] {
                assert!(service.lines().any(|one| one == line), "{line}");
            }
            assert!(socket.contains("SocketUser=aidirectio\n") && socket.contains("SocketMode=0600\n"));
        }

        installer.remove_extra(Extra::KoboldCpp).unwrap();
        assert_eq!(computer.files(), with(&LLAMA_CPP));
        installer.remove(false).unwrap();
        assert!(computer.files().is_empty(), "they go with Ollama");
    }

    #[test]
    fn a_wrong_or_broken_engine_changes_nothing() {
        let computer = Computer::new("extras-bad");
        computer.installer(GOOD).install(ARCHIVE).unwrap();
        let files = files_of(Extra::LlamaCpp);
        let good = files.concat();
        let swapped = [&files[1][..], &files[0]].concat();
        let longer = [&good[..], b"x"].concat();
        for bad in [&swapped[..], &longer, &files[0], b""] {
            let result = computer.installer(ALL_GOOD).install_extra(Extra::LlamaCpp, bad);
            assert!(matches!(result, Err(Problem::NotGenuine)));
            assert_eq!(computer.files(), INSTALLED);
        }
        // It doesn't run on this system.
        let result = computer.installer(GOOD).install_extra(Extra::LlamaCpp, &good[..]);
        assert!(matches!(result, Err(Problem::NotStarting(_))));
        assert_eq!(computer.files(), INSTALLED);
        // A new version that doesn't run gives way to the one before.
        computer
            .installer(ALL_GOOD)
            .install_extra(Extra::LlamaCpp, &good[..])
            .unwrap();
        let marker = computer.root.join("opt/aidirectio/llama-cpp/marker");
        fs::write(&marker, "").unwrap();
        assert!(
            computer
                .installer(GOOD)
                .install_extra(Extra::LlamaCpp, &good[..])
                .is_err()
        );
        assert!(marker.exists());
        // Installing Ollama again leaves it alone.
        computer.installer(ALL_GOOD).install(ARCHIVE).unwrap();
        assert!(marker.exists());
    }

    #[test]
    fn engines_can_only_read_the_chosen_folder() {
        let computer = Computer::new("extras-folder");
        let installer = computer.installer(ALL_GOOD);
        installer.install(ARCHIVE).unwrap();
        fs::create_dir(computer.root.join("data")).unwrap();
        installer.use_folder(Some("/data")).unwrap();
        let llama = files_of(Extra::LlamaCpp).concat();
        installer.install_extra(Extra::LlamaCpp, &llama[..]).unwrap();
        let unit = computer
            .root
            .join("etc/systemd/system/aidirectio-llama-cpp.service.d/folder.conf");
        let text = fs::read_to_string(&unit).unwrap();
        assert!(text.contains("\nBindReadOnlyPaths=\"/data/aidirectio-models\":") && !text.contains("\nBindPaths"));
        installer.use_folder(None).unwrap();
        assert!(!unit.exists());
        installer.use_folder(Some("/data")).unwrap();
        installer.remove(true).unwrap();
        assert!(computer.files().is_empty());
    }

    #[test]
    fn only_plain_files_are_taken_over() {
        let computer = Computer::new("take-over");
        let folder = computer.root.join("unpacked");
        fs::create_dir(&folder).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", folder.join("link")).unwrap();
        assert!(take_over(&folder).is_err());
    }

    #[test]
    fn a_changed_archive_changes_nothing() {
        let computer = Computer::new("changed");
        let mut other = ARCHIVE.to_vec();
        other[20] ^= 1;
        let longer = [ARCHIVE, b"x"].concat();
        for bad in [&other[..], &longer, &ARCHIVE[1..], b""] {
            assert!(matches!(
                computer.installer(GOOD).install(bad),
                Err(Problem::NotGenuine)
            ));
            assert!(computer.files().is_empty());
        }
    }

    #[test]
    fn a_version_that_does_not_start_is_taken_back() {
        let computer = Computer::new("first");
        assert!(matches!(
            computer.installer("nothing").install(ARCHIVE),
            Err(Problem::NotStarting(_))
        ));
        assert!(computer.files().is_empty());

        computer.installer(GOOD).install(ARCHIVE).unwrap();
        let marker = computer.root.join("opt/aidirectio/ollama/marker");
        fs::write(&marker, "the version before").unwrap();
        assert!(matches!(
            computer.installer("nothing").install(ARCHIVE),
            Err(Problem::NotStarting(_))
        ));
        assert!(marker.exists());
        computer.installer(GOOD).install(ARCHIVE).unwrap();
        assert_eq!(computer.files(), INSTALLED);
    }

    #[test]
    fn an_update_replaces_only_our_part() {
        let computer = Computer::new("update");
        assert!(computer.installer(GOOD).update().is_err(), "nothing to update yet");
        assert!(computer.files().is_empty());
        computer.installer(GOOD).install(ARCHIVE).unwrap();
        let (gateway, unit) = (
            "opt/aidirectio/bin/aidirectio-gateway",
            "etc/systemd/system/aidirectio-gateway.socket",
        );
        for path in [gateway, unit] {
            fs::write(computer.root.join(path), "old").unwrap();
        }
        computer.installer(GOOD).update().unwrap();
        assert_eq!(
            fs::read_to_string(computer.root.join(gateway)).unwrap(),
            "aidirectio-gateway"
        );
        let socket = fs::read_to_string(computer.root.join(unit)).unwrap();
        assert!(socket.contains("\nSocketUser=1234\n") && socket.contains("\nSocketMode=0600\n"));
        assert_eq!(computer.files(), INSTALLED);
    }

    #[test]
    fn models_move_to_a_chosen_folder_and_back() {
        let computer = Computer::new("folder");
        let good = computer.installer(GOOD);
        good.install(ARCHIVE).unwrap();
        let usual = computer.root.join(&DEFAULT_FOLDER[1..]);
        fs::create_dir_all(usual.join("blobs")).unwrap();
        fs::write(usual.join("blobs/one"), "a model").unwrap();
        let drive = computer.root.join("data/My Drive");
        fs::create_dir_all(&drive).unwrap();
        let new = drive.join("aidirectio-models/blobs/one");
        let unit = computer
            .root
            .join("etc/systemd/system/aidirectio-ollama.service.d/folder.conf");

        // If Ollama doesn't start with it, everything is as before.
        assert!(
            computer
                .installer("nothing")
                .use_folder(Some("/data/My Drive"))
                .is_err()
        );
        assert!(usual.join("blobs/one").exists() && !drive.join("aidirectio-models").exists() && !unit.exists());

        good.use_folder(Some("/data/My Drive")).unwrap();
        assert_eq!(fs::read_to_string(&new).unwrap(), "a model");
        assert!(!usual.join("blobs").exists() && usual.exists());
        let text = fs::read_to_string(&unit).unwrap();
        assert!(text.contains("BindPaths=\"/data/My Drive/aidirectio-models\":/var/lib/aidirectio/ollama/models\n"));

        // If a model is missing afterwards, the originals stay.
        let count = RefCell::new(0);
        let mut forgetful = computer.installer(GOOD);
        forgetful.ask = Box::new(move |_, path| {
            if path != "/api/tags" {
                return Ok(format!("{{\"status\":\"ok\",\"version\":\"{VERSION}\"}}"));
            }
            *count.borrow_mut() += 1;
            Ok(if *count.borrow() == 1 {
                "\"digest\":\"digest\":"
            } else {
                "\"digest\":"
            }
            .into())
        });
        assert!(forgetful.use_folder(None).is_err());
        assert!(new.exists() && unit.exists() && !usual.join("blobs").exists());

        // Removing only Ollama keeps the models and the choice.
        good.remove(false).unwrap();
        assert!(new.exists() && !unit.exists());
        good.install(ARCHIVE).unwrap();
        assert!(unit.exists());

        good.use_folder(None).unwrap();
        assert!(usual.join("blobs/one").exists() && !drive.join("aidirectio-models").exists() && !unit.exists());

        good.use_folder(Some("/data/My Drive")).unwrap();
        good.remove(true).unwrap();
        assert!(computer.files().is_empty() && drive.exists() && !drive.join("aidirectio-models").exists());
    }

    #[test]
    fn a_missing_drive_can_be_given_up() {
        let computer = Computer::new("gone");
        let good = computer.installer(GOOD);
        good.install(ARCHIVE).unwrap();
        let drive = computer.root.join("data");
        fs::create_dir(&drive).unwrap();
        good.use_folder(Some("/data")).unwrap();
        fs::rename(&drive, computer.root.join("unplugged")).unwrap();
        good.use_folder(None).unwrap();
        assert_eq!(models_folder_below(&computer.root), None);
        assert!(computer.root.join("unplugged/aidirectio-models").exists());
    }

    #[test]
    fn a_wrong_folder_changes_nothing() {
        let computer = Computer::new("wrong");
        let good = computer.installer(GOOD);
        good.install(ARCHIVE).unwrap();
        let data = computer.root.join("data");
        fs::create_dir(&data).unwrap();
        std::os::unix::fs::symlink(computer.root.join("etc"), data.join("link")).unwrap();
        fs::write(data.join("file"), "").unwrap();
        for bad in [
            "/etc",
            "/data/link",
            "/data/link/systemd",
            "/data/file",
            "/data/none",
            "data",
            "",
            "é",
        ] {
            assert!(matches!(good.use_folder(Some(bad)), Err(Problem::BadFolder)), "{bad}");
        }
        // Something of the user's, or a trap, is already there.
        let taken = data.join("aidirectio-models");
        std::os::unix::fs::symlink(computer.root.join("etc"), &taken).unwrap();
        assert!(matches!(good.use_folder(Some("/data")), Err(Problem::FolderTaken)));
        fs::remove_file(&taken).unwrap();
        fs::create_dir(&taken).unwrap();
        fs::set_permissions(&taken, Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(good.use_folder(Some("/data")), Err(Problem::FolderTaken)));
        assert!(taken.exists() && models_folder_below(&computer.root).is_none());
    }

    #[test]
    fn one_at_a_time() {
        let computer = Computer::new("lock");
        let installer = computer.installer(GOOD);
        let _lock = installer.lock().unwrap();
        assert!(matches!(installer.install(ARCHIVE), Err(Problem::Busy)));
        assert!(matches!(installer.remove(true), Err(Problem::Busy)));
    }

    #[test]
    fn deleting_never_follows_links() {
        let computer = Computer::new("links");
        let precious = computer.root.join("precious");
        fs::create_dir(&precious).unwrap();
        fs::write(precious.join("file"), "").unwrap();
        let link = computer.root.join("link");
        std::os::unix::fs::symlink(&precious, &link).unwrap();
        delete(&link).unwrap();
        assert!(precious.join("file").exists() && !link.exists());
    }

    #[test]
    fn ollama_is_closed_off() {
        for (name, content) in &UNIT_FILES[..2] {
            for line in [
                "PrivateNetwork=yes",
                "User=aidirectio-ollama",
                "NoNewPrivileges=yes",
                "ProtectHome=yes",
            ] {
                assert!(content.lines().any(|one| one == line), "{name} lacks {line}");
            }
        }
        assert!(UNIT_FILES[2].1.contains("SocketUser=aidirectio\n") && UNIT_FILES[2].1.contains("SocketMode=0600\n"));
    }
}
