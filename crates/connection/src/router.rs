//! Asks the router which internet address it has, in the two ways that home routers know: UPnP and NAT-PMP. These could
//! also open ports. This program only ever sends the questions below. Whatever comes back is treated as untrusted.

use std::{
    io,
    net::{Ipv4Addr, SocketAddrV4, UdpSocket},
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Router {
    Has(Ipv4Addr),
    /// It answers, but has none that is worth telling. Common router software does this if its address isn't public.
    HasNone,
    Silent,
}

const SEARCH: Duration = Duration::from_millis(2500);
/// Longer than any router's description of itself.
const LONGEST: u64 = 256 * 1024;

/// What the router says, and whether it knows UPnP.
pub fn ask(gateway: Ipv4Addr, source: Ipv4Addr) -> (Router, bool) {
    let pmp = thread::spawn(move || nat_pmp(SocketAddrV4::new(gateway, 5351)));
    let everyone = SocketAddrV4::new(Ipv4Addr::new(239, 255, 255, 250), 1900);
    let place = search(source, gateway, &[SocketAddrV4::new(gateway, 1900), everyone]);
    let upnp = place.as_deref().map(|place| upnp(gateway, place));
    let pmp = pmp.join().unwrap_or(Router::Silent);
    let first = upnp.unwrap_or(Router::Silent);
    let best = match (first, pmp) {
        (Router::Has(_), _) => first,
        (_, Router::Has(_)) => pmp,
        (Router::HasNone, _) | (_, Router::HasNone) => Router::HasNone,
        _ => Router::Silent,
    };
    (best, upnp.is_some())
}

fn told(address: Ipv4Addr) -> Router {
    if address.is_unspecified() {
        Router::HasNone
    } else {
        Router::Has(address)
    }
}

/// NAT-PMP, RFC 6886: two zero bytes ask for the address.
fn nat_pmp(router: SocketAddrV4) -> Router {
    let ask = |wait: u64| -> io::Result<Router> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.connect(router)?;
        socket.set_read_timeout(Some(Duration::from_millis(wait)))?;
        socket.send(&[0, 0])?;
        let mut answer = [0; 64];
        let length = socket.recv(&mut answer)?;
        Ok(match answer[..length] {
            // 3 means that the router has no address yet, or no public one.
            [0, 128, 0, 3, ..] => Router::HasNone,
            [0, 128, 0, 0, _, _, _, _, a, b, c, d] => told(Ipv4Addr::new(a, b, c, d)),
            _ => Router::Silent,
        })
    };
    [300, 600, 1200]
        .into_iter()
        .find_map(|wait| ask(wait).ok())
        .unwrap_or(Router::Silent)
}

/// Finds where the router describes itself. It is asked directly too, because firewalls let only that answer in.
fn search(source: Ipv4Addr, gateway: Ipv4Addr, to: &[SocketAddrV4]) -> Option<String> {
    let socket = UdpSocket::bind((source, 0)).ok()?;
    for to in to {
        for version in [1, 2] {
            let question = format!(
                "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\n\
                 ST: urn:schemas-upnp-org:device:InternetGatewayDevice:{version}\r\n\r\n"
            );
            let _ = socket.send_to(question.as_bytes(), to);
        }
    }
    let start = Instant::now();
    let mut answer = [0; 2048];
    while let Some(left) = SEARCH.checked_sub(start.elapsed()).filter(|left| !left.is_zero()) {
        socket.set_read_timeout(Some(left)).ok()?;
        let Ok((length, from)) = socket.recv_from(&mut answer) else {
            break;
        };
        // Anything in the home could answer. Only the router counts.
        if from.ip() == gateway
            && let Some(place) = location(&String::from_utf8_lossy(&answer[..length]))
        {
            return Some(place);
        }
    }
    None
}

fn location(answer: &str) -> Option<String> {
    let mut lines = answer.lines().filter_map(|line| line.split_once(':'));
    let (_, place) = lines.find(|(name, _)| name.trim().eq_ignore_ascii_case("location"))?;
    Some(place.trim().into())
}

/// Reads the router's description and asks each of its internet connections.
fn upnp(gateway: Ipv4Addr, place: &str) -> Router {
    let Some((port, path)) = on(gateway, place) else {
        return Router::Silent;
    };
    let agent = agent();
    let url = |path: &str| format!("http://{gateway}:{port}{path}");
    let Some(about) = agent.get(url(&path)).call().ok().and_then(text) else {
        return Router::Silent;
    };
    let mut result = Router::Silent;
    // A router has one or two of them.
    for (kind, control) in connections(&about).into_iter().take(8) {
        let path = if control.starts_with("http://") {
            match on(gateway, &control) {
                Some((other, path)) if other == port => path,
                _ => continue,
            }
        } else {
            format!("/{}", control.trim_start_matches('/'))
        };
        let question = format!(
            "<?xml version=\"1.0\"?>\r\n<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
             s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body>\
             <u:GetExternalIPAddress xmlns:u=\"{kind}\"></u:GetExternalIPAddress></s:Body></s:Envelope>\r\n"
        );
        let asked = agent
            .post(url(&path))
            .header("Content-Type", "text/xml; charset=\"utf-8\"")
            .header("SOAPAction", format!("\"{kind}#GetExternalIPAddress\""))
            .send(question);
        let Some(answer) = asked.ok().and_then(text) else {
            continue;
        };
        match inside(&answer, "NewExternalIPAddress").map(str::trim) {
            Some("") => result = Router::HasNone,
            Some(address) => match address.parse().map(told) {
                Ok(Router::Has(address)) => return Router::Has(address),
                Ok(other) => result = other,
                Err(_) => {}
            },
            // Some send an empty one as a single mark.
            None if answer.contains("<NewExternalIPAddress") => result = Router::HasNone,
            None => {}
        }
    }
    result
}

/// Port and path of a web address, if it is on the router. Nothing else is ever opened.
fn on(gateway: Ipv4Addr, url: &str) -> Option<(u16, String)> {
    let rest = url.strip_prefix("http://")?;
    let (host, path) = rest.split_once('/')?;
    let (address, port) = host.split_once(':').unwrap_or((host, "80"));
    let right = address.parse() == Ok(gateway) && is_plain(path);
    right.then_some((port.parse().ok()?, format!("/{path}")))
}

fn is_plain(path: &str) -> bool {
    path.len() < 500 && path.bytes().all(|byte| byte.is_ascii_graphic())
}

/// Kind and control address of every connection to the internet.
fn connections(about: &str) -> Vec<(&str, String)> {
    let kinds = ["WANIPConnection:1", "WANIPConnection:2", "WANPPPConnection:1"];
    let services = about.split("<service>").skip(1);
    services
        .filter_map(|service| {
            let kind = inside(service, "serviceType")?.trim();
            let known = kind.strip_prefix("urn:schemas-upnp-org:service:")?;
            let control = inside(service, "controlURL")?.trim();
            (kinds.contains(&known) && is_plain(control)).then(|| (kind, control.into()))
        })
        .collect()
}

fn inside<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<{name}>"))?;
    Some(rest.split_once(&format!("</{name}>"))?.0)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(3)))
        .build()
        .new_agent()
}

fn text(answer: ureq::http::Response<ureq::Body>) -> Option<String> {
    let body = answer
        .into_body()
        .into_with_config()
        .limit(LONGEST)
        .read_to_vec()
        .ok()?;
    Some(String::from_utf8_lossy(&body).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::{SocketAddr, TcpListener},
        sync::{Arc, Mutex},
    };

    const HERE: Ipv4Addr = Ipv4Addr::LOCALHOST;

    fn four(address: SocketAddr) -> SocketAddrV4 {
        match address {
            SocketAddr::V4(address) => address,
            SocketAddr::V6(_) => unreachable!(),
        }
    }

    /// A stand-in for a router's UPnP. Returns its port and everything it was asked.
    fn router(control: &'static str, address: &'static str) -> (u16, Arc<Mutex<String>>) {
        let listener = TcpListener::bind((HERE, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = Arc::<Mutex<String>>::default();
        let heard = Arc::clone(&asked);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                stream.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
                let mut question = vec![];
                let _ = stream.read_to_end(&mut question);
                let question = String::from_utf8(question).unwrap();
                let body = if question.starts_with("GET /about.xml ") {
                    let other = "<service><serviceType>urn:schemas-upnp-org:service:Layer3Forwarding:1</serviceType>\
                                 <controlURL>/no</controlURL></service>";
                    let kind = "urn:schemas-upnp-org:service:WANIPConnection:1";
                    let control = control.replace("PORT", &port.to_string());
                    format!(
                        "{other}<service><serviceType>{kind}</serviceType><controlURL>{control}</controlURL></service>"
                    )
                } else {
                    format!("<a>{address}</a>")
                };
                heard.lock().unwrap().push_str(&question);
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (port, asked)
    }

    #[test]
    fn upnp_answers_are_understood() {
        const GOOD: &str = "<NewExternalIPAddress>100.70.1.2</NewExternalIPAddress>";
        let good = Router::Has(Ipv4Addr::new(100, 70, 1, 2));
        for (control, answer, result) in [
            ("/ctl", GOOD, good),
            ("ctl", GOOD, good),
            ("http://127.0.0.1:PORT/ctl", GOOD, good),
            ("/ctl", "<NewExternalIPAddress></NewExternalIPAddress>", Router::HasNone),
            ("/ctl", "<NewExternalIPAddress/>", Router::HasNone),
            (
                "/ctl",
                "<NewExternalIPAddress>0.0.0.0</NewExternalIPAddress>",
                Router::HasNone,
            ),
            (
                "/ctl",
                "<NewExternalIPAddress>nonsense</NewExternalIPAddress>",
                Router::Silent,
            ),
            ("/ctl", "error", Router::Silent),
            // It must not send us to other computers.
            ("http://192.168.7.7:PORT/ctl", GOOD, Router::Silent),
        ] {
            let (port, asked) = router(control, answer);
            let found = upnp(HERE, &format!("http://127.0.0.1:{port}/about.xml"));
            assert_eq!(found, result, "{control} {answer}");
            let asked = asked.lock().unwrap();
            let actions = asked.to_lowercase().matches("soapaction:").count();
            assert_eq!(actions, asked.matches("#GetExternalIPAddress\"").count());
            assert!(!asked.contains("PortMapping"));
        }
    }

    #[test]
    fn only_the_router_is_opened() {
        assert_eq!(on(HERE, "http://127.0.0.1:5000/a.xml"), Some((5000, "/a.xml".into())));
        assert_eq!(on(HERE, "http://127.0.0.1/a"), Some((80, "/a".into())));
        for bad in [
            "http://127.0.0.2:5000/a",
            "https://127.0.0.1/a",
            "http://127.0.0.1@evil.example/a",
            "http://evil.example/a",
            "http://127.0.0.1:5000/a b",
            "file:///etc/passwd",
        ] {
            assert_eq!(on(HERE, bad), None, "{bad}");
        }
    }

    #[test]
    fn finds_the_router_and_ignores_others() {
        let socket = UdpSocket::bind((HERE, 0)).unwrap();
        let to = four(socket.local_addr().unwrap());
        thread::spawn(move || {
            let mut question = [0; 1000];
            while let Ok((length, from)) = socket.recv_from(&mut question) {
                assert!(question[..length].starts_with(b"M-SEARCH"));
                let answer = b"HTTP/1.1 200 OK\r\nST: x\r\nLocation: http://127.0.0.1:1/about.xml\r\n\r\n";
                socket.send_to(answer, from).unwrap();
            }
        });
        assert_eq!(
            search(HERE, HERE, &[to]).as_deref(),
            Some("http://127.0.0.1:1/about.xml")
        );
        assert_eq!(search(HERE, Ipv4Addr::new(192, 168, 7, 7), &[to]), None);
    }

    #[test]
    fn nat_pmp_answers_are_understood() {
        for (answer, result) in [
            (
                &[0, 128, 0, 0, 0, 0, 0, 1, 203, 0, 113, 7][..],
                Router::Has(Ipv4Addr::new(203, 0, 113, 7)),
            ),
            (&[0, 128, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0], Router::HasNone),
            (&[0, 128, 0, 3, 0, 0, 0, 1, 0, 0, 0, 0], Router::HasNone),
            (&[0, 128, 0, 2, 0, 0, 0, 1, 1, 1, 1, 1], Router::Silent),
            (&[0], Router::Silent),
        ] {
            let socket = UdpSocket::bind((HERE, 0)).unwrap();
            let address = four(socket.local_addr().unwrap());
            let router = thread::spawn(move || {
                let mut question = [9; 10];
                let (length, from) = socket.recv_from(&mut question).unwrap();
                assert_eq!(question[..length], [0, 0]);
                socket.send_to(answer, from).unwrap();
            });
            assert_eq!(nat_pmp(address), result, "{answer:?}");
            router.join().unwrap();
        }
    }
}
