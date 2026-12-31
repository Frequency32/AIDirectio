//! Looks for one thing in a model file: whether it says how a chat is written for this model. Files may come from
//! anywhere, so nothing in them is trusted: every length is checked, and nothing big is kept.

use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
};

const WANTED: &[u8] = b"tokenizer.chat_template";
const LONGEST_KEY: u64 = 64 * 1024;
const TEXT: u32 = 8;
const LIST: u32 = 9;

pub fn has_chat_template(path: &Path) -> io::Result<bool> {
    look(BufReader::new(File::open(path)?))
}

fn look(mut file: impl Read + Seek) -> io::Result<bool> {
    let mut start = [0; 4];
    file.read_exact(&mut start)?;
    if &start != b"GGUF" || !(2..=3).contains(&number(&mut file)?) {
        return Err(wrong());
    }
    let _tensors = long(&mut file)?;
    for _ in 0..long(&mut file)? {
        let length = long(&mut file)?;
        if length > LONGEST_KEY {
            return Err(wrong());
        }
        let mut key = vec![0; length as usize];
        file.read_exact(&mut key)?;
        let kind = number(&mut file)?;
        if key == WANTED {
            return Ok(kind == TEXT && long(&mut file)? > 0);
        }
        match kind {
            TEXT => skip_text(&mut file)?,
            LIST => {
                let (kind, count) = (number(&mut file)?, long(&mut file)?);
                if kind == TEXT {
                    for _ in 0..count {
                        skip_text(&mut file)?;
                    }
                } else {
                    skip(&mut file, size(kind)?.checked_mul(count).ok_or_else(wrong)?)?;
                }
            }
            _ => skip(&mut file, size(kind)?)?,
        }
    }
    Ok(false)
}

fn size(kind: u32) -> io::Result<u64> {
    match kind {
        0 | 1 | 7 => Ok(1),
        2 | 3 => Ok(2),
        4..=6 => Ok(4),
        10..=12 => Ok(8),
        _ => Err(wrong()),
    }
}

fn wrong() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn number(file: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    file.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn long(file: &mut impl Read) -> io::Result<u64> {
    let mut bytes = [0; 8];
    file.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

fn skip_text(file: &mut (impl Read + Seek)) -> io::Result<()> {
    let length = long(file)?;
    skip(file, length)
}

/// Going past the end is no error yet, but the next read is.
fn skip(file: &mut (impl Read + Seek), count: u64) -> io::Result<()> {
    if count < 4096 {
        let skipped = io::copy(&mut file.take(count), &mut io::sink())?;
        return if skipped == count { Ok(()) } else { Err(wrong()) };
    }
    file.seek(SeekFrom::Current(i64::try_from(count).map_err(|_| wrong())?))
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Vec<u8> {
        [&(text.len() as u64).to_le_bytes(), text.as_bytes()].concat()
    }

    fn model(entries: &[Vec<u8>]) -> Vec<u8> {
        let mut file = b"GGUF\x03\0\0\0".to_vec();
        file.extend(0u64.to_le_bytes());
        file.extend((entries.len() as u64).to_le_bytes());
        file.extend(entries.concat());
        file
    }

    fn entry(key: &str, kind: u32, value: &[u8]) -> Vec<u8> {
        [&text(key)[..], &kind.to_le_bytes(), value].concat()
    }

    #[test]
    fn finds_the_template_behind_other_things() {
        let words = [&8u32.to_le_bytes()[..], &2u64.to_le_bytes(), &text("a"), &text("bc")].concat();
        let numbers = [&4u32.to_le_bytes()[..], &2000u64.to_le_bytes(), &[7; 8000]].concat();
        let before = [
            entry("general.name", 8, &text("x")),
            entry("one", 7, &[1]),
            entry("words", 9, &words),
            entry("numbers", 9, &numbers),
        ];
        let template = entry("tokenizer.chat_template", 8, &text("{{ x }}"));
        let look = |file: Vec<u8>| look(io::Cursor::new(file));
        assert!(!look(model(&before)).unwrap());
        assert!(look(model(&[&before[..], &[template]].concat())).unwrap());
        assert!(!look(model(&[entry("tokenizer.chat_template", 8, &text(""))])).unwrap());
    }

    #[test]
    fn a_broken_file_is_an_error_and_never_a_crash() {
        let huge = u64::MAX.to_le_bytes();
        let list = |kind: u32, count: u64| [&kind.to_le_bytes()[..], &count.to_le_bytes()].concat();
        let bad = [
            vec![],
            b"GGUF".to_vec(),
            b"PK\x03\x04 something else".to_vec(),
            [&b"GGUF\x03\0\0\0"[..], &[0xff; 16]].concat(),
            model(&[entry("a", 8, &huge)]),
            model(&[entry("a", 9, &list(4, u64::MAX)), entry("b", 7, &[1])]),
            model(&[entry("a", 9, &list(8, u64::MAX))]),
            model(&[entry("a", 9, &list(9, 1))]),
            model(&[entry("a", 77, &[])]),
        ];
        for file in bad {
            assert!(look(io::Cursor::new(file)).is_err());
        }
    }
}
