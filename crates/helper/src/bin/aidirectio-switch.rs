//! `pkexec aidirectio-switch rest | wake`. A program of its own, because the system lets the user at the computer start
//! it without the password (see the policy in `packages`). So it can stop and start AIDirectio's services, and nothing
//! else.

use std::process::ExitCode;

use aidirectio_helper::{
    BUSY,
    install::{Installer, Problem},
};

fn main() -> ExitCode {
    let words: Vec<_> = std::env::args_os().skip(1).collect();
    let user = std::env::var("PKEXEC_UID").ok().and_then(|user| user.parse().ok());
    let (Some(user), [word]) = (user, &words[..]) else {
        eprintln!("Usage: pkexec aidirectio-switch rest | wake");
        return ExitCode::from(2);
    };
    let installer = Installer::here(user);
    let result = match word.to_str() {
        Some("rest") => installer.rest(),
        Some("wake") => installer.wake(),
        _ => return ExitCode::from(2),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            if matches!(problem, Problem::Busy) {
                BUSY.into()
            } else {
                ExitCode::FAILURE
            }
        }
    }
}
