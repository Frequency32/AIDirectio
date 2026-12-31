//! Which version of AIDirectio is the newest. The list of a release names its files with their fingerprints, and is
//! signed with the owner's key. The window and the helper both check it here; the helper never trusts the window.

use std::{io::Read, path::Path};

use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha512};

use crate::tailscale::{System, system};

/// The public half of the owner's key, the same as in `release/linux.asc`. Only a build for tests has another.
const KEY: &str = match option_env!("AIDIRECTIO_TEST_KEY") {
    Some(test) => test,
    None => "a1e49f026b797cac3900997d5d1650f6d7f5a7c0057d73b3f1ab916faf5f18e6",
};
/// The version of this program. Program, window and package always have the same.
pub const OWN: &str = env!("CARGO_PKG_VERSION");
/// Longer than any list or signature of ours.
pub const LONGEST: u64 = 64 * 1024;
/// More than any package of ours, in bytes.
pub const BIGGEST: u64 = 200 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    pub version: String,
    pub name: String,
    pub sha256: String,
}

/// The package for this system in a genuine list, whatever its version. `None` if anything about it isn't right.
pub fn package(list: &[u8], signature: &[u8], root: &Path) -> Option<Package> {
    find(list, signature, &key(KEY)?, &system(root)?)
}

impl Package {
    /// An older one is genuine too, but may have a fault that is known by now.
    pub fn is_newer(&self) -> bool {
        numbers(&self.version) > numbers(OWN)
    }
}

/// How the window hands both over to the helper, in front of the package.
pub fn pack(list: &[u8], signature: &[u8]) -> Vec<u8> {
    let mut all = vec![];
    for part in [list, signature] {
        all.extend((part.len() as u32).to_be_bytes());
        all.extend(part);
    }
    all
}

pub fn unpack(from: &mut impl Read) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut part = || {
        let mut length = [0; 4];
        from.read_exact(&mut length).ok()?;
        let length = u32::from_be_bytes(length);
        let mut content = vec![0; (u64::from(length) <= LONGEST).then_some(length as usize)?];
        from.read_exact(&mut content).ok()?;
        Some(content)
    };
    Some((part()?, part()?))
}

fn key(text: &str) -> Option<VerifyingKey> {
    let bytes: Option<Vec<u8>> = (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect();
    VerifyingKey::from_bytes(&bytes?.try_into().ok()?).ok()
}

fn find(list: &[u8], signature: &[u8], key: &VerifyingKey, system: &System) -> Option<Package> {
    if !is_genuine(list, signature, key) {
        return None;
    }
    let (start, end) = match system {
        System::Fedora => ("aidirectio-", "-1.x86_64.rpm"),
        System::Apt(..) => ("aidirectio_", "_amd64.deb"),
        System::Arch => ("aidirectio-", "-1-x86_64.pkg.tar.zst"),
    };
    let mut found = std::str::from_utf8(list).ok()?.lines().filter_map(|line| {
        let (sha256, name) = line.split_once("  ")?;
        let version = name.strip_prefix(start)?.strip_suffix(end)?;
        numbers(version)?;
        let plain = sha256.len() == 64 && sha256.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        plain.then(|| Package {
            version: version.into(),
            name: name.into(),
            sha256: sha256.into(),
        })
    });
    // Two would leave open which one is meant.
    let one = found.next()?;
    found.next().is_none().then_some(one)
}

/// Such as 1.20.3, and nothing else: it becomes part of a path and of an address.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|part| {
        let plain = (1..=5).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit());
        plain.then(|| part.parse().ok())?
    });
    let all = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(all)
}

/// Checks a signature as GnuPG writes it (RFC 4880, version 4, over a file, Ed25519 with SHA-512). Every other kind is
/// refused. Which key it names doesn't matter: only ours is tried.
fn is_genuine(text: &[u8], signature: &[u8], key: &VerifyingKey) -> bool {
    signed(text, signature).is_some_and(|(hash, signature)| key.verify_strict(&hash, &signature).is_ok())
}

/// What was signed, and the signature itself.
fn signed(text: &[u8], packet: &[u8]) -> Option<([u8; 64], Signature)> {
    // A signature shorter than 256 bytes, and nothing after it.
    let [0x88, length, body @ ..] = packet else { return None };
    if body.len() != usize::from(*length) || body.get(..4)? != [4, 0, 22, 10] {
        return None;
    }
    let two = |at: usize| Some(usize::from(u16::from_be_bytes([*body.get(at)?, *body.get(at + 1)?])));
    let about = body.get(..6 + two(4)?)?;
    // Not signed, so it isn't read. Then two bytes of the hash.
    let mut at = about.len() + 2 + two(about.len())? + 2;
    let mut both = [0; 64];
    for half in both.chunks_mut(32) {
        let bits = two(at)?;
        let bytes = bits.div_ceil(8);
        let number = body.get(at + 2..at + 2 + bytes)?;
        // Its length has exactly one right way to be written.
        if bits + number.first()?.leading_zeros() as usize != bytes * 8 {
            return None;
        }
        half.get_mut(32usize.checked_sub(bytes)?..)?.copy_from_slice(number);
        at += 2 + bytes;
    }
    let mut hash = Sha512::new();
    hash.update(text);
    hash.update(about);
    hash.update([4, 0xff]);
    hash.update((about.len() as u32).to_be_bytes());
    (at == body.len()).then(|| (hash.finalize().into(), Signature::from_bytes(&both)))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    // Made with GnuPG and a key that was thrown away. The second one is signed too, but holds an odd name.
    const LIST: &[u8] = include_bytes!("../tests/release/SHA256SUMS");
    const SIGNATURE: &[u8] = include_bytes!("../tests/release/SHA256SUMS.sig");
    const ODD: &[u8] = include_bytes!("../tests/release/odd");
    const ODD_SIGNATURE: &[u8] = include_bytes!("../tests/release/odd.sig");
    const TEST_KEY: &str = include_str!("../tests/release/key");

    fn debian() -> System {
        System::Apt("debian", "trixie".into())
    }

    #[test]
    fn finds_the_package_of_each_system() {
        let key = key(TEST_KEY.trim()).unwrap();
        for (system, name) in [
            (System::Fedora, "aidirectio-9.10.0-1.x86_64.rpm"),
            (debian(), "aidirectio_9.10.0_amd64.deb"),
            (System::Arch, "aidirectio-9.10.0-1-x86_64.pkg.tar.zst"),
        ] {
            let found = find(LIST, SIGNATURE, &key, &system).unwrap();
            assert_eq!((found.name.as_str(), found.version.as_str()), (name, "9.10.0"));
            assert!(found.is_newer());
        }
    }

    #[test]
    fn a_change_anywhere_is_noticed() {
        let key = key(TEST_KEY.trim()).unwrap();
        for at in 0..LIST.len() {
            let mut list = LIST.to_vec();
            list[at] ^= 1;
            assert!(!is_genuine(&list, SIGNATURE, &key), "{at}");
        }
        let about = 6 + usize::from(u16::from_be_bytes([SIGNATURE[6], SIGNATURE[7]]));
        let free = u16::from_be_bytes([SIGNATURE[2 + about], SIGNATURE[3 + about]]);
        for at in 0..SIGNATURE.len() {
            let mut signature = SIGNATURE.to_vec();
            signature[at] ^= 1;
            // This part names the key for GnuPG and isn't signed; nor are the two bytes that only repeat the hash.
            let unsigned = 2 + about + 2..2 + about + 2 + usize::from(free) + 2;
            assert_eq!(is_genuine(LIST, &signature, &key), unsigned.contains(&at), "{at}");
        }
        for end in 0..SIGNATURE.len() {
            assert!(!is_genuine(LIST, &SIGNATURE[..end], &key));
        }
        assert!(!is_genuine(LIST, &[SIGNATURE, b"x"].concat(), &key));
        // The owner's key didn't sign this.
        let owner = super::key("a1e49f026b797cac3900997d5d1650f6d7f5a7c0057d73b3f1ab916faf5f18e6").unwrap();
        assert!(!is_genuine(LIST, SIGNATURE, &owner));
    }

    #[test]
    fn odd_names_are_refused_even_if_signed() {
        let key = key(TEST_KEY.trim()).unwrap();
        assert!(is_genuine(ODD, ODD_SIGNATURE, &key));
        for system in [System::Fedora, debian(), System::Arch] {
            assert_eq!(find(ODD, ODD_SIGNATURE, &key, &system), None);
        }
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "1.2.-3",
            "1..3",
            "1.2.3/..",
            "+1.2.3",
            "1.2.123456",
        ] {
            assert_eq!(numbers(bad), None, "{bad}");
        }
        assert!(numbers("0.10.0") > numbers("0.9.9") && numbers("1.0.0") > numbers("0.99.99"));
    }

    #[test]
    fn the_same_or_an_older_version_isnt_newer() {
        let of = |version: &str| Package {
            version: version.into(),
            name: String::new(),
            sha256: String::new(),
        };
        for old in [OWN, "0.0.9", "odd"] {
            assert!(!of(old).is_newer(), "{old}");
        }
    }

    /// The key as GnuPG writes it: 21 bytes about it, then the key.
    #[test]
    fn the_key_is_the_owners() {
        let text: String = include_str!("../../../release/linux.asc")
            .lines()
            .skip_while(|line| !line.is_empty())
            .take_while(|line| !line.starts_with('='))
            .collect();
        let sign = |byte| {
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
                .iter()
                .position(|one| *one == byte)
                .unwrap()
        };
        let bytes: Vec<u8> = text.as_bytes()[..80]
            .chunks(4)
            .flat_map(|four| {
                let all = four.iter().fold(0, |all, byte| all << 6 | sign(*byte) as u32);
                all.to_be_bytes()[1..].to_vec()
            })
            .collect();
        assert_eq!(bytes[7..21], [22, 9, 0x2b, 6, 1, 4, 1, 0xda, 0x47, 0x0f, 1, 1, 7, 0x40]);
        let own: String = bytes[21..53].iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(own, KEY);
    }

    #[test]
    fn list_and_signature_arrive_as_they_were() {
        let mut all = &[pack(LIST, SIGNATURE), b"package".to_vec()].concat()[..];
        assert_eq!(unpack(&mut all), Some((LIST.to_vec(), SIGNATURE.to_vec())));
        assert_eq!(all, b"package");
        assert_eq!(unpack(&mut &[0xff; 100][..]), None);
        assert_eq!(unpack(&mut &pack(LIST, SIGNATURE)[..50]), None);
    }
}
