//! The only way to Ollama. It passes bytes between a private file (a Unix socket, given by systemd as standard input)
//! and Ollama, which lives in a network of its own that only this program shares.

use std::{
    io,
    net::{Shutdown, SocketAddr, TcpStream},
    os::{
        fd::AsFd,
        unix::net::{UnixListener, UnixStream},
    },
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const OLLAMA: ([u8; 4], u16) = ([127, 0, 0, 1], 11434);
const MOST_CONNECTIONS: usize = 64;
/// Without a connection for this long, the bridge ends and systemd stops Ollama too. The next request starts both.
const IDLE: Duration = Duration::from_secs(600);

pub fn run() -> io::Result<()> {
    let listener = UnixListener::from(io::stdin().as_fd().try_clone_to_owned()?);
    serve(listener, OLLAMA.into(), IDLE)
}

fn serve(listener: UnixListener, to: SocketAddr, idle: Duration) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    let open = Arc::new(AtomicUsize::new(0));
    let mut last_used = Instant::now();
    loop {
        if open.load(Ordering::SeqCst) > 0 {
            last_used = Instant::now();
        }
        match listener.accept() {
            // Dropping the connection closes it.
            Ok(_) if open.load(Ordering::SeqCst) >= MOST_CONNECTIONS => {}
            Ok((client, _)) => {
                // Ollama isn't there. The request is turned away, and the next one starts both again.
                let Ok(ollama) = TcpStream::connect(to) else {
                    return Ok(());
                };
                last_used = Instant::now();
                open.fetch_add(1, Ordering::SeqCst);
                let open = Arc::clone(&open);
                thread::spawn(move || {
                    let _ = pass(client, ollama);
                    open.fetch_sub(1, Ordering::SeqCst);
                });
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if last_used.elapsed() > idle {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(error) => return Err(error),
        }
    }
}

pub(crate) fn pass(client: UnixStream, ollama: TcpStream) -> io::Result<()> {
    client.set_nonblocking(false)?;
    ollama.set_nodelay(true)?;
    let (mut from_client, mut to_ollama) = (client.try_clone()?, ollama.try_clone()?);
    let asking = thread::spawn(move || {
        let _ = io::copy(&mut from_client, &mut to_ollama);
        let _ = to_ollama.shutdown(Shutdown::Write);
    });
    let _ = io::copy(&mut &ollama, &mut &client);
    // Also ends the other direction, so an answer nobody waits for stops.
    let _ = client.shutdown(Shutdown::Both);
    let _ = ollama.shutdown(Shutdown::Both);
    let _ = asking.join();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    #[test]
    fn turns_requests_away_when_ollama_is_missing() {
        let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let path = std::env::temp_dir().join(format!("aidirectio-bridge-away-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let bridge = thread::spawn(move || serve(listener, nobody, IDLE));
        let mut answer = String::new();
        UnixStream::connect(&path).unwrap().read_to_string(&mut answer).unwrap();
        assert_eq!(answer, "");
        bridge.join().unwrap().unwrap();
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn passes_both_ways_and_ends_when_idle() {
        let ollama = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = ollama.local_addr().unwrap();
        thread::spawn(move || {
            for stream in ollama.incoming().flatten() {
                thread::spawn(move || {
                    let mut question = String::new();
                    (&stream).read_to_string(&mut question).unwrap();
                    (&stream).write_all(question.to_uppercase().as_bytes()).unwrap();
                });
            }
        });
        let path = std::env::temp_dir().join(format!("aidirectio-bridge-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let bridge = thread::spawn(move || serve(listener, address, Duration::from_millis(300)));
        let asking: Vec<_> = (0..20)
            .map(|number| {
                let path = path.clone();
                thread::spawn(move || {
                    let mut stream = UnixStream::connect(path).unwrap();
                    write!(stream, "hello {number}").unwrap();
                    stream.shutdown(Shutdown::Write).unwrap();
                    let mut answer = String::new();
                    stream.read_to_string(&mut answer).unwrap();
                    assert_eq!(answer, format!("HELLO {number}"));
                })
            })
            .collect();
        asking.into_iter().for_each(|one| one.join().unwrap());
        bridge.join().unwrap().unwrap();
        std::fs::remove_file(&path).unwrap();
    }
}
