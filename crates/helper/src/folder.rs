//! Keeps the models in a folder the user has chosen.
//!
//! The user can change what is around that folder at any moment, for example swap it for a link. So the admin's part
//! only creates one folder in it, by handle and never through a link. Copying and deleting is done by a second process
//! that runs as Ollama's user and has no rights anywhere else.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::AsFd,
        unix::{
            fs::{DirBuilderExt, OpenOptionsExt, symlink},
            process::CommandExt,
        },
    },
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
};

use rustix::fs::{AtFlags, CWD, Gid, Mode, OFlags, ResolveFlags, Uid};
use sha2::{Digest, Sha256};

use crate::{BAD_FOLDER, DISK_FULL, install::Problem};

/// What the helper creates inside the chosen folder.
pub const NAME: &str = "aidirectio-models";

/// Places that belong to the system, are emptied by it, or are closed to Ollama.
const SYSTEM: [&str; 24] = [
    "afs",
    "bin",
    "boot",
    "dev",
    "efi",
    "etc",
    "home",
    "lib",
    "lib32",
    "lib64",
    "lost+found",
    "nix",
    "opt",
    "ostree",
    "proc",
    "root",
    "run",
    "sbin",
    "snap",
    "sys",
    "sysroot",
    "tmp",
    "usr",
    "var",
];

/// Whether models may go into this folder at all. Looks only at the text.
pub fn is_allowed(path: &str) -> bool {
    let mut parts = Path::new(path).components();
    let first = (parts.next(), parts.next());
    let (Some(Component::RootDir), Some(Component::Normal(first))) = first else {
        return false;
    };
    // These letters have a meaning in systemd's files.
    let odd = |letter: char| letter.is_control() || "\"'\\%:$".contains(letter);
    !SYSTEM.iter().any(|name| first == *name)
        && parts.all(|part| matches!(part, Component::Normal(_)))
        && path.len() <= 1000
        && !path.contains(odd)
        && !path.contains("//")
        && !path.contains("/./")
        && !path.ends_with(['/', '.', ' '])
}

/// Creates `NAME` in `parent` for the given user alone. True if it is new, false if it was there and is already theirs.
pub fn create(parent: &Path, name: &str, (user, group): (u32, u32)) -> Result<bool, Problem> {
    let flags = OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::RDONLY;
    // The user could have put a link anywhere on the way since it was checked, not only at its end.
    let parent = rustix::fs::openat2(CWD, parent, flags, Mode::empty(), ResolveFlags::NO_SYMLINKS)
        .map_err(|_| Problem::BadFolder)?;
    let new = match rustix::fs::mkdirat(&parent, name, Mode::RWXU) {
        Ok(()) => true,
        Err(rustix::io::Errno::EXIST) => false,
        Err(rustix::io::Errno::NOSPC) => return Err(Problem::DiskFull),
        Err(_) => return Err(Problem::UnsuitableDrive),
    };
    let folder = rustix::fs::openat(&parent, name, flags, Mode::empty()).map_err(|_| Problem::FolderTaken)?;
    let is_theirs = || rustix::fs::fstat(&folder).is_ok_and(|about| about.st_uid == user && about.st_mode & 0o077 == 0);
    if !new {
        return if is_theirs() {
            Ok(false)
        } else {
            Err(Problem::FolderTaken)
        };
    }
    // Drives from Windows and many network drives can't keep files closed to others.
    let given = rustix::fs::fchown(folder.as_fd(), Some(Uid::from_raw(user)), Some(Gid::from_raw(group)));
    if given.is_err() || !is_theirs() {
        let _ = rustix::fs::unlinkat(&parent, name, AtFlags::REMOVEDIR);
        return Err(Problem::UnsuitableDrive);
    }
    Ok(true)
}

/// The settings that show the folder to Ollama in the usual place. The quotes go around the first path only: older
/// versions of systemd read a colon inside quotes as part of the name.
pub fn unit(folder: &str) -> String {
    format!(
        "# Written by AIDirectio. The models are in a folder the user chose.\n[Unit]\nRequiresMountsFor=\"{folder}\"\n\n\
         [Service]\nBindPaths=\"{folder}\":/var/lib/aidirectio/ollama/models\n"
    )
}

/// The same for another engine, which may only read the models.
pub fn read_only_unit(folder: &str) -> String {
    unit(folder).replace("\nBindPaths=", "\nBindReadOnlyPaths=")
}

/// Runs this program again as Ollama's user, for `copy-models` or `delete-models`.
pub fn as_user((user, group): (u32, u32), arguments: &[&Path], action: &str) -> Result<(), Problem> {
    let status = Command::new("/opt/aidirectio/bin/aidirectio-helper")
        .arg(action)
        .args(arguments)
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::null())
        .gid(group)
        .uid(user)
        .status()?;
    match status.code().and_then(|code| u8::try_from(code).ok()) {
        Some(0) => Ok(()),
        Some(DISK_FULL) => Err(Problem::DiskFull),
        Some(BAD_FOLDER) => Err(Problem::BadFolder),
        _ => Err(Problem::Step(format!("{action} didn't work."))),
    }
}

// ---- As Ollama's user

/// Copies all models. `tell` gets the bytes done and the bytes in all.
pub fn copy(from: &Path, to: &Path, mut tell: impl FnMut(u64, u64)) -> Result<(), Problem> {
    // Can this user get there at all?
    fs::read_dir(to)
        .map(drop)
        .or_else(|_| fs::DirBuilder::new().recursive(true).mode(0o700).create(to))
        .map_err(|_| Problem::BadFolder)?;
    let files = files_in(from)?;
    let total = files.iter().map(|(_, size)| size).sum();
    let mut done = 0;
    for (name, size) in files {
        let target = to.join(&name);
        let folder = target.parent().expect("inside `to`");
        fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
        copy_file(&from.join(&name), &target, |bytes| tell(done + bytes, total))?;
        done += size;
    }
    Ok(())
}

/// Everything below a folder that isn't a folder, with its size.
fn files_in(folder: &Path) -> io::Result<Vec<(PathBuf, u64)>> {
    let mut found = vec![];
    let mut open = vec![PathBuf::new()];
    while let Some(below) = open.pop() {
        for entry in fs::read_dir(folder.join(&below))? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = below.join(entry.file_name());
            if kind.is_dir() {
                open.push(name);
            } else {
                found.push((name, entry.metadata()?.len()));
            }
        }
    }
    Ok(found)
}

fn copy_file(from: &Path, to: &Path, mut tell: impl FnMut(u64)) -> Result<(), Problem> {
    let _ = fs::remove_file(to);
    let kind = fs::symlink_metadata(from)?.file_type();
    // Ollama names its models with links. They are copied as they are and never followed.
    if kind.is_symlink() {
        return Ok(symlink(fs::read_link(from)?, to)?);
    }
    // The original is deleted later, so nothing may be left out quietly.
    if !kind.is_file() {
        return Err(Problem::Step(format!(
            "{} is neither a file nor a link.",
            from.display()
        )));
    }
    // On the same drive a second name for the same file is enough.
    if fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    let mut source = File::open(from)?;
    let mut target = OpenOptions::new().write(true).create_new(true).mode(0o600).open(to)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    let mut done = 0;
    loop {
        let count = source.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
        target.write_all(&buffer[..count])?;
        done += count as u64;
        tell(done);
    }
    // The original is deleted later, so the copy has to be on the disk and right.
    target.sync_all()?;
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    let found: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    match name.strip_prefix("sha256-") {
        // Ollama also keeps notes there, such as `sha256-….json`.
        Some(expected) if expected.len() == 64 && expected != found => {
            Err(Problem::Step(format!("{name} is damaged.")))
        }
        _ => Ok(()),
    }
}

/// Deletes everything in a folder, but not the folder.
pub fn empty(folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_are_checked_against_their_names() {
        let folder = std::env::temp_dir().join(format!("aidirectio-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let (from, to) = (folder.join("from/blobs"), folder.join("to"));
        fs::create_dir_all(&from).unwrap();
        let good = format!(
            "sha256-{}",
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
        // `copy_file` prefers a second name on the same drive, so this uses another one if there is one.
        let shared = Path::new("/dev/shm").join(format!("aidirectio-copy-{}", std::process::id()));
        let to = if fs::create_dir_all(&shared).is_ok() {
            shared.clone()
        } else {
            to
        };
        symlink("../blobs/plain", from.join("link")).unwrap();
        for (name, content) in [
            (good.as_str(), "hello world"),
            (&format!("{good}.json"), "{}"),
            ("plain", "x"),
        ] {
            fs::write(from.join(name), content).unwrap();
            copy(&folder.join("from"), &to, |_, _| {}).unwrap();
            assert_eq!(fs::read_to_string(to.join("blobs").join(name)).unwrap(), content);
        }
        assert_eq!(
            fs::read_link(to.join("blobs/link")).unwrap(),
            Path::new("../blobs/plain")
        );
        // Something that can't be copied stops everything.
        let _socket = std::os::unix::net::UnixListener::bind(from.join("odd")).unwrap();
        assert!(copy(&folder.join("from"), &to, |_, _| {}).is_err());
        let _ = fs::remove_dir_all(&shared);
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_link_on_the_way_is_never_followed() {
        let root = std::env::temp_dir().join(format!("aidirectio-links-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("real/inside")).unwrap();
        symlink(root.join("real"), root.join("link")).unwrap();
        let me = (rustix::process::getuid().as_raw(), rustix::process::getgid().as_raw());
        for path in ["link", "link/inside"] {
            assert!(
                matches!(create(&root.join(path), NAME, me), Err(Problem::BadFolder)),
                "{path}"
            );
        }
        assert!(!root.join("real/inside").join(NAME).exists());
        assert!(create(&root.join("real/inside"), NAME, me).unwrap());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_places_for_data_are_allowed() {
        for good in [
            "/mnt/files",
            "/mnt/files/AI Models",
            "/data",
            "/srv/ai",
            "/media/me/Größe",
        ] {
            assert!(is_allowed(good), "{good}");
        }
        for bad in [
            "",
            "/",
            "relative",
            "/etc",
            "/home/me/models",
            "/usr/share/x",
            "/var/lib",
            "/run/media/me/stick",
            "/tmp/x",
            "/mnt/../etc",
            "/mnt/./x",
            "/mnt//x",
            "/mnt/x/",
            "/mnt/a:b",
            "/mnt/%h",
            "/mnt/a\"b",
            "/mnt/a\nb",
            "/mnt/a\\b",
            "/mnt/$x",
            "/mnt/x ",
            "//etc",
            "/./etc",
        ] {
            assert!(!is_allowed(bad), "{bad:?}");
        }
    }
}
