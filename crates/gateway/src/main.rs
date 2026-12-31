use std::{io, os::unix::net::UnixListener, path::Path, process::ExitCode};

use aidirectio_gateway::{OLLAMA, SOCKET, phones, routers};

/// Started by systemd, which hands over the socket files.
#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("The gateway could not run: {problem}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> io::Result<()> {
    let folder = std::env::var_os("STATE_DIRECTORY").map(Into::into);
    let (owner, devices) = routers(OLLAMA.into(), folder)?;
    let mut given = listenfd::ListenFd::from_env();
    let mut doors = tokio::task::JoinSet::new();
    for number in 0..given.len() {
        let Some(listener) = given.take_unix_listener(number)? else {
            continue;
        };
        // Which door it is depends only on where the file is, never on the order.
        let router = match listener.local_addr()?.as_pathname() {
            Some(path) if path == Path::new(SOCKET) => owner.clone(),
            Some(path) if path == Path::new(phones::SOCKET) => devices.clone(),
            _ => return Err(io::Error::other("an unknown socket file")),
        };
        doors.spawn(serve(listener, router));
    }
    match doors.join_next().await {
        Some(ended) => ended?,
        None => Err(io::Error::other("no socket file")),
    }
}

async fn serve(listener: UnixListener, router: axum::Router) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    axum::serve(tokio::net::UnixListener::from_std(listener)?, router).await
}
