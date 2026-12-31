//! Downloads one known file and accepts it only if it is exactly the expected one. An interrupted download goes on
//! where it stopped.

use std::{
    cell::RefCell,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    net::{IpAddr, SocketAddr},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::Arc,
    time::Duration,
};

use rustls::crypto::{CryptoProvider, aws_lc_rs};
use sha2::{Digest, Sha256};
use ureq::{
    config::Config,
    http::Uri,
    tls::TlsConfig,
    unversioned::{
        resolver::{ResolvedSocketAddrs, Resolver},
        transport::{DefaultConnector, NextTimeout},
    },
};

/// A file we know in advance: where it is, how long it is, and its fingerprint.
#[derive(Debug, Clone, Copy)]
pub struct Known<'a> {
    pub url: &'a str,
    pub size: u64,
    pub sha256: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// The server can't be reached, or the connection broke.
    Offline,
    /// The server has no such page, or doesn't show it to everyone.
    NotFound,
    /// The file isn't the expected one. It has been deleted.
    NotGenuine,
    DiskFull,
    /// The disk can't be read or written.
    Disk,
    Cancelled,
}

/// Downloads `known` to `target`. `progress` gets the number of bytes that are there, and returns false to stop.
pub fn download(known: Known, target: &Path, progress: impl FnMut(u64) -> bool) -> Result<(), Problem> {
    let agent = agent(aws_lc_rs::default_provider());
    let open = |start: u64| -> Result<(bool, Box<dyn Read>), Problem> {
        let mut request = agent.get(known.url);
        if start > 0 {
            request = request.header("Range", format!("bytes={start}-"));
        }
        let response = request.call().map_err(|_| Problem::Offline)?;
        let continued = response.status() == 206;
        Ok((
            continued,
            Box::new(response.into_body().into_with_config().limit(known.size + 1).reader()),
        ))
    };
    fetch(known, target, open, progress)
}

/// Its first offer is a quantum-safe key exchange (X25519 with ML-KEM-768), so a recording made today stays closed to
/// a quantum computer later. Servers without it get the ordinary one. What the file is, SHA-256 decides either way.
fn agent(encryption: CryptoProvider) -> ureq::Agent {
    let tls = TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(encryption))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        // Only a build for tests asks a server on the same computer.
        .https_only(option_env!("AIDIRECTIO_TEST_RELEASES").is_none())
        .user_agent("AIDirectio")
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .build()
        .new_agent()
}

/// Gets a short text, such as a list of files. Anything longer than `limit` is refused.
pub fn text(url: &str, limit: u64) -> Result<Vec<u8>, Problem> {
    let response = agent(aws_lc_rs::default_provider())
        .get(url)
        .call()
        .map_err(|error| match error {
            // Hugging Face answers 401 for things that don't exist.
            ureq::Error::StatusCode(400..=499) => Problem::NotFound,
            _ => Problem::Offline,
        })?;
    let body = response.into_body().into_with_config().limit(limit).read_to_vec();
    body.map_err(|_| Problem::Offline)
}

/// Downloads a file whose length isn't known before, only its fingerprint. `progress` gets the bytes that are there and
/// all there will be, and returns false to stop. It always begins anew.
pub fn download_new(
    url: &str,
    sha256: &str,
    limit: u64,
    target: &Path,
    mut progress: impl FnMut(u64, u64) -> bool,
) -> Result<(), Problem> {
    let response = agent(aws_lc_rs::default_provider())
        .get(url)
        .call()
        .map_err(|error| match error {
            ureq::Error::StatusCode(400..=499) => Problem::NotFound,
            _ => Problem::Offline,
        })?;
    let size = response.body().content_length().filter(|size| *size <= limit);
    let size = size.ok_or(Problem::NotGenuine)?;
    match fs::remove_file(target) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(disk(error)),
        _ => {}
    }
    let body = RefCell::new(Some(response.into_body().into_with_config().limit(size + 1).reader()));
    let open = |_| {
        let body = body.borrow_mut().take().ok_or(Problem::Offline)?;
        Ok((false, Box::new(body) as Box<dyn Read>))
    };
    fetch(Known { url, size, sha256 }, target, open, |bytes| progress(bytes, size))
}

/// Gets a short text over IPv4 without naming this program. The server learns the address it is asked from, and nothing
/// else.
pub fn quiet_text(url: &str, limit: u64) -> Result<Vec<u8>, Problem> {
    let asking = agent(aws_lc_rs::default_provider())
        .get(url)
        .config()
        .user_agent("")
        .ip_family(ureq::config::IpFamily::Ipv4Only)
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(10)))
        .build();
    let body = asking.call().map_err(|_| Problem::Offline)?.into_body();
    let body = body.into_with_config().limit(limit).read_to_vec();
    body.map_err(|_| Problem::Offline)
}

/// Always gives the one address it was made with.
#[derive(Debug)]
struct Fixed(SocketAddr);

impl Resolver for Fixed {
    fn resolve(&self, _: &Uri, _: &Config, _: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut found = self.empty();
        found.push(self.0);
        Ok(found)
    }
}

/// Whether the page of `name` can be opened at `address`, with a certificate that browsers accept.
pub fn opens(name: &str, address: IpAddr, patience: Duration) -> bool {
    let settings = agent(aws_lc_rs::default_provider()).config().clone();
    let agent = ureq::Agent::with_parts(settings, DefaultConnector::default(), Fixed((address, 443).into()));
    let asking = agent.get(format!("https://{name}/")).config();
    let asking = asking
        .proxy(None)
        .max_redirects(0)
        .timeout_recv_response(Some(patience));
    let asking = asking.timeout_connect(Some(patience)).timeout_global(Some(patience));
    asking.build().call().is_ok_and(|answer| answer.status() == 200)
}

/// Free space, in bytes, where `path` is.
pub fn free_space(path: &Path) -> Option<u64> {
    let space = rustix::fs::statvfs(path).ok()?;
    Some(space.f_bavail * space.f_frsize)
}

/// `open` gives the bytes from a position, and whether the server really began there.
fn fetch(
    known: Known,
    target: &Path,
    open: impl Fn(u64) -> Result<(bool, Box<dyn Read>), Problem>,
    mut progress: impl FnMut(u64) -> bool,
) -> Result<(), Problem> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        // Never through a link that someone put there.
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(target)
        .map_err(disk)?;
    let mut have = file.seek(SeekFrom::End(0)).map_err(disk)?;
    if have > known.size {
        file.set_len(0).map_err(disk)?;
        have = 0;
    }
    if have < known.size {
        let space = rustix::fs::fstatvfs(&file).map_err(|error| disk(error.into()))?;
        if space.f_bavail * space.f_frsize < known.size - have {
            return Err(Problem::DiskFull);
        }
        let (continued, mut body) = open(have)?;
        if !continued {
            file.set_len(0).map_err(disk)?;
            have = 0;
        }
        file.seek(SeekFrom::Start(have)).map_err(disk)?;
        let mut buffer = vec![0; 256 * 1024];
        while have < known.size {
            if !progress(have) {
                return Err(Problem::Cancelled);
            }
            let count = body.read(&mut buffer).map_err(|_| Problem::Offline)?;
            if count == 0 {
                return Err(Problem::Offline);
            }
            have += count as u64;
            file.write_all(&buffer[..count]).map_err(disk)?;
        }
    }
    progress(have.min(known.size));
    if have == known.size && fingerprint(&mut file).map_err(disk)? == known.sha256 {
        return Ok(());
    }
    fs::remove_file(target).map_err(disk)?;
    Err(Problem::NotGenuine)
}

fn fingerprint(file: &mut File) -> io::Result<String> {
    file.seek(SeekFrom::Start(0))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect()),
            count => hash.update(&buffer[..count]),
        }
    }
}

fn disk(error: io::Error) -> Problem {
    if error.kind() == io::ErrorKind::StorageFull {
        Problem::DiskFull
    } else {
        Problem::Disk
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const TEXT: &[u8] = b"hello world";
    const HELLO: Known = Known {
        url: "https://example.invalid/hello",
        size: 11,
        sha256: "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9",
    };

    struct Target(PathBuf);
    impl Target {
        fn new(name: &str, content: Option<&[u8]>) -> Self {
            let path = std::env::temp_dir().join(format!("aidirectio-download-{}-{name}", std::process::id()));
            let _ = fs::remove_file(&path);
            if let Some(content) = content {
                fs::write(&path, content).unwrap();
            }
            Target(path)
        }
    }
    impl Drop for Target {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn serve(content: &'static [u8], ranges: bool) -> impl Fn(u64) -> Result<(bool, Box<dyn Read>), Problem> {
        move |start| {
            let from = if ranges { start as usize } else { 0 };
            Ok((ranges && start > 0, Box::new(&content[from..])))
        }
    }

    /// Asks a real server, so it only runs on request.
    #[test]
    #[ignore]
    fn a_page_opens_only_at_its_own_address() {
        use std::net::ToSocketAddrs;
        let address = |name: &str| {
            (name, 443)
                .to_socket_addrs()
                .unwrap()
                .find(|one| one.is_ipv4())
                .unwrap()
                .ip()
        };
        let soon = Duration::from_secs(10);
        assert!(opens("example.com", address("example.com"), soon));
        // Another server has no certificate for this name.
        assert!(!opens("home.tail1.ts.net", address("example.com"), soon));
    }

    #[test]
    fn downloads_a_new_file() {
        let target = Target::new("new", None);
        assert_eq!(fetch(HELLO, &target.0, serve(TEXT, true), |_| true), Ok(()));
        assert_eq!(fs::read(&target.0).unwrap(), TEXT);
    }

    #[test]
    fn goes_on_where_it_stopped() {
        let asked = RefCell::new(vec![]);
        for ranges in [true, false] {
            let target = Target::new(if ranges { "ranges" } else { "whole" }, Some(b"hello"));
            let open = |start| {
                asked.borrow_mut().push(start);
                serve(TEXT, ranges)(start)
            };
            assert_eq!(fetch(HELLO, &target.0, open, |_| true), Ok(()));
            assert_eq!(fs::read(&target.0).unwrap(), TEXT);
        }
        assert_eq!(*asked.borrow(), [5, 5]);
    }

    #[test]
    fn a_complete_file_is_not_downloaded_again() {
        let target = Target::new("complete", Some(TEXT));
        assert_eq!(
            fetch(HELLO, &target.0, |_| panic!("asked the server"), |_| true),
            Ok(())
        );
    }

    #[test]
    fn a_wrong_file_is_deleted() {
        for (name, content) in [("changed", &b"hello w0rld"[..]), ("longer", b"hello world and more")] {
            let target = Target::new(name, None);
            assert_eq!(
                fetch(HELLO, &target.0, serve(content, true), |_| true),
                Err(Problem::NotGenuine)
            );
            assert!(!target.0.exists());
        }
    }

    #[test]
    fn a_broken_or_cancelled_download_keeps_what_it_has() {
        let target = Target::new("broken", None);
        assert_eq!(
            fetch(HELLO, &target.0, serve(b"hello", true), |_| true),
            Err(Problem::Offline)
        );
        assert_eq!(fs::read(&target.0).unwrap(), b"hello");
        assert_eq!(
            fetch(HELLO, &target.0, serve(TEXT, true), |_| false),
            Err(Problem::Cancelled)
        );
        assert_eq!(fs::read(&target.0).unwrap(), b"hello");
    }

    #[test]
    fn only_https_is_used() {
        let target = Target::new("http", None);
        let known = Known {
            url: "http://127.0.0.1:9/hello",
            ..HELLO
        };
        assert_eq!(download(known, &target.0, |_| true), Err(Problem::Offline));
    }

    #[test]
    fn offers_the_quantum_safe_key_exchange_first() {
        let first = aws_lc_rs::default_provider().kx_groups[0].name();
        assert_eq!(first, rustls::NamedGroup::X25519MLKEM768);
    }

    #[test]
    #[ignore = "needs the internet"]
    fn the_model_server_uses_the_quantum_safe_key_exchange() {
        let mut only_safe = aws_lc_rs::default_provider();
        only_safe.kx_groups.truncate(1);
        let answer = agent(only_safe)
            .get("https://registry.ollama.ai/v2/library/qwen3.5/manifests/4b")
            .call();
        assert_eq!(answer.unwrap().status(), 200);
    }

    #[test]
    #[ignore = "needs the internet: cargo test -p aidirectio-download -- --ignored"]
    fn downloads_and_continues_from_the_real_server() {
        let known = Known {
            url: "https://github.com/ollama/ollama/releases/download/v0.40.26/sha256sum.txt",
            size: 1368,
            sha256: "928afe13c223427aa36579712357dbee608f74cde2bc6f8efd99624bf6b54cd8",
        };
        let target = Target::new("real", None);
        assert_eq!(download(known, &target.0, |_| true), Ok(()));
        let half = fs::read(&target.0).unwrap()[..700].to_vec();
        fs::write(&target.0, half).unwrap();
        assert_eq!(download(known, &target.0, |_| true), Ok(()));
    }
}
