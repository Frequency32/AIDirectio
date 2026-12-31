//! `pkexec aidirectio-helper <action>`. The action is one of a fixed list. There are no
//! settings: the file to install arrives on standard input and has to be exactly the one built into this program. Only
//! `use-folder` takes a path, which is checked in `folder.rs`, and `open-door` a name, checked in `door.rs`.

use std::process::ExitCode;

use aidirectio_helper::{
    BAD_FOLDER, BUSY, DISK_FULL, FOLDER_TAKEN, NOT_ADMIN, NOT_GENUINE, NOT_STARTING, NOT_SUPPORTED, UNSUITABLE_DRIVE,
    bridge,
    engines::Extra,
    folder,
    install::{Installer, Problem},
    runner,
};

fn main() -> ExitCode {
    let Ok(arguments) = std::env::args_os()
        .skip(1)
        .map(|one| one.into_string())
        .collect::<Result<Vec<_>, _>>()
    else {
        return BAD_FOLDER.into();
    };
    let root = rustix::process::geteuid().is_root();
    let (action, path) = match &arguments[..] {
        // The helper starts itself for these two, without any admin rights.
        [action, from, to] if action == "copy-models" && !root => return end(copy(from.as_ref(), to.as_ref())),
        [action, path] if action == "delete-models" && !root => {
            return end(folder::empty(path.as_ref()).map_err(Problem::from));
        }
        [action, engine] if action == "run" && !root => {
            let Some(extra) = Extra::find(engine) else {
                return usage();
            };
            return end(runner::run(extra).map_err(Problem::from));
        }
        [action, path] if action == "use-folder" => (action, Some(path.as_str())),
        [action, name] if action == "open-door" => (action, Some(name.as_str())),
        [action] if action != "use-folder" && action != "open-door" => (action, None),
        _ => return usage(),
    };
    if action == "bridge" {
        return end(bridge::run().map_err(Problem::from));
    }
    let known = [
        "install-ollama",
        "update",
        "update-installed",
        "install-update",
        "remove-ollama",
        "remove-ollama-and-models",
        "use-folder",
        "use-default-folder",
        "install-tailscale",
        "connect-tailscale",
        "remove-tailscale",
        "open-door",
        "close-door",
    ];
    let extra = |start| action.strip_prefix(start).and_then(Extra::find);
    let (adding, removing) = (extra("install-"), extra("remove-"));
    if !known.contains(&action.as_str()) && adding.or(removing).is_none() {
        return usage();
    }
    if !root {
        eprintln!("This needs admin rights.");
        return NOT_ADMIN.into();
    }
    // New files can be changed by the admin only, whatever the caller had set.
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o022));
    // For the packages. The one who installs may be somebody else than the one whose AI this is.
    if action == "update-installed" {
        return match aidirectio_helper::rest::owner_below("/".as_ref()) {
            Some(owner) => end(Installer::here(owner).follow()),
            None => ExitCode::SUCCESS,
        };
    }
    // Removing asks for nobody's name. The system's package manager does it too, when the package goes.
    let removing_all = action == "remove-ollama";
    let Some(owner) = owner().or(removing_all.then_some(0)) else {
        eprintln!("Start this with pkexec or sudo, so that it knows whose AI this is.");
        return ExitCode::from(2);
    };
    let installer = Installer::here(owner);
    if let Some(extra) = adding {
        return end(installer.install_extra(extra, std::io::stdin().lock()));
    }
    if let Some(extra) = removing {
        return end(installer.remove_extra(extra));
    }
    end(match action.as_str() {
        "install-ollama" => installer.install(std::io::stdin().lock()),
        "update" => installer.update(),
        "install-update" => installer.install_update(std::io::stdin().lock()),
        "use-folder" | "use-default-folder" => installer.use_folder(path),
        "remove-ollama" => installer.remove(false),
        "install-tailscale" => installer.install_tailscale(),
        "connect-tailscale" => installer.connect_tailscale(),
        "remove-tailscale" => installer.remove_tailscale(),
        "open-door" => installer.open_door(path.unwrap_or_default()),
        "close-door" => installer.close_door(),
        "remove-ollama-and-models" => installer.remove(true),
        _ => return usage(),
    })
}

/// The user who asked. pkexec and sudo set these themselves, whatever the user had set.
fn owner() -> Option<u32> {
    let number = |name| std::env::var(name).ok()?.parse::<u32>().ok();
    number("PKEXEC_UID")
        .or_else(|| number("SUDO_UID"))
        .filter(|user| *user != 0)
}

/// Tells the app how far it is, once per percent.
fn copy(from: &std::path::Path, to: &std::path::Path) -> Result<(), Problem> {
    let mut told = None;
    folder::copy(from, to, |done, total| {
        let percent = done * 100 / total.max(1);
        if told.replace(percent) != Some(percent) {
            println!("copied {done} {total}");
        }
    })
}

fn usage() -> ExitCode {
    eprintln!(
        "Usage: aidirectio-helper install-ollama | update | update-installed | install-update | remove-ollama | remove-ollama-and-models | install-llama-cpp | remove-llama-cpp | install-koboldcpp | remove-koboldcpp | use-folder <folder> | use-default-folder | install-tailscale | connect-tailscale | remove-tailscale | open-door <name> | close-door"
    );
    ExitCode::from(2)
}

fn end(result: Result<(), Problem>) -> ExitCode {
    let Err(problem) = result else { return ExitCode::SUCCESS };
    eprintln!("{problem}");
    match problem {
        Problem::NotGenuine => NOT_GENUINE.into(),
        Problem::DiskFull => DISK_FULL.into(),
        Problem::Busy => BUSY.into(),
        Problem::NotStarting(_) => NOT_STARTING.into(),
        Problem::BadFolder => BAD_FOLDER.into(),
        Problem::UnsuitableDrive => UNSUITABLE_DRIVE.into(),
        Problem::FolderTaken => FOLDER_TAKEN.into(),
        Problem::NotSupported => NOT_SUPPORTED.into(),
        Problem::Step(_) => ExitCode::FAILURE,
    }
}
