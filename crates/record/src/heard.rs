//! Kind `heard`, form 1: what a speech model heard in one minute of a recording, as described in README.md.
use crate::{Key, NotInForm, Part, Record, encode};
use std::fmt::Write;

/// One minute of a recording, or why nothing is kept of it.
#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    /// Each word with the millisecond of this minute in which it begins.
    Words(Vec<(u32, String)>),
    /// Nothing was said that can be kept: `silent`, `no speech`, or the recording is over.
    None(String),
}

const MAX_WORDS: usize = 2_000;
pub const MAX_WORD_BYTES: usize = 200;

/// The key of `minute` (from 0) of the recording with this fingerprint.
fn key<'a>(fingerprint: [u8; 32], given: &'a [u8; 4], maker: &'a str) -> Key<'a> {
    Key {
        fingerprint,
        kind: "heard",
        form: 1,
        given,
        maker: maker.as_bytes(),
        bounds: b"",
    }
}

fn reason(why: &str) -> Result<(), NotInForm> {
    if why.is_empty() || why.len() > 200 || why.contains(char::is_control) {
        return Err(NotInForm("heard reason"));
    }
    Ok(())
}

fn words(text: &str) -> Result<Vec<(u32, String)>, NotInForm> {
    let mut words = Vec::new();
    let mut before = 0;
    for line in text.split_terminator('\n') {
        let (at, word) = line.split_once(' ').ok_or(NotInForm("heard word"))?;
        let start: u32 = at.parse().map_err(|_| NotInForm("heard word time"))?;
        let plain = |c: char| !c.is_whitespace() && !c.is_control();
        if start.to_string() != at || start < before || start >= 60_000 {
            return Err(NotInForm("heard word time"));
        }
        if word.is_empty() || word.len() > MAX_WORD_BYTES || !word.chars().all(plain) {
            return Err(NotInForm("heard word"));
        }
        before = start;
        words.push((start, word.to_owned()));
    }
    if words.is_empty() || words.len() > MAX_WORDS || !text.ends_with('\n') {
        return Err(NotInForm("heard words outside 1..=2000"));
    }
    Ok(words)
}

impl Heard {
    pub fn encode(
        &self,
        fingerprint: [u8; 32],
        minute: u32,
        maker: &str,
    ) -> Result<Vec<u8>, NotInForm> {
        let mut text = String::new();
        let part = match self {
            Self::Words(list) => {
                for (start, word) in list {
                    let _ = writeln!(text, "{start} {word}");
                }
                words(&text)?;
                Part {
                    name: "words",
                    bytes: text.as_bytes(),
                }
            }
            Self::None(why) => {
                reason(why)?;
                Part {
                    name: "none",
                    bytes: why.as_bytes(),
                }
            }
        };
        encode(&key(fingerprint, &minute.to_le_bytes(), maker), &[part]).map_err(|e| NotInForm(e.0))
    }

    /// The lasting key, without the record.
    pub fn key(fingerprint: [u8; 32], minute: u32, maker: &str) -> Result<Vec<u8>, NotInForm> {
        let bare = encode(&key(fingerprint, &minute.to_le_bytes(), maker), &[]);
        // With no parts, the key spans the bytes between the length and checksum.
        bare.map(|b| b[8..b.len() - 32].to_vec())
            .map_err(|e| NotInForm(e.0))
    }
}

impl Record<'_> {
    /// The validated `heard` record of form 1; None for another kind or form.
    pub fn heard(&self) -> Result<Option<Heard>, NotInForm> {
        if self.kind != "heard" || self.form != 1 {
            return Ok(None);
        }
        if self.given.len() != 4 {
            return Err(NotInForm("heard minute"));
        }
        if !self.bounds.is_empty() {
            return Err(NotInForm("heard bounds must be empty"));
        }
        let text = |bytes| std::str::from_utf8(bytes).map_err(|_| NotInForm("heard UTF-8"));
        match self.parts.as_slice() {
            [part] if part.name == "words" => Ok(Some(Heard::Words(words(text(part.bytes)?)?))),
            [part] if part.name == "none" => {
                let why = text(part.bytes)?;
                reason(why)?;
                Ok(Some(Heard::None(why.to_owned())))
            }
            _ => Err(NotInForm("heard needs words or a reason")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minute_comes_back_and_everything_else_is_refused() {
        let say = |list: &[(u32, &str)]| {
            Heard::Words(list.iter().map(|(at, w)| (*at, (*w).to_owned())).collect())
        };
        for heard in [
            say(&[(0, "Guten"), (400, "Tag,"), (400, "日本"), (59_999, "x")]),
            Heard::None("silent".into()),
        ] {
            let bytes = heard.encode([7; 32], 0, "maker").unwrap();
            let key = Heard::key([7; 32], 0, "maker").unwrap();
            let record = Record::read(&bytes, bytes.len(), Some(&key)).unwrap();
            assert_eq!(record.heard(), Ok(Some(heard)));
            assert_eq!(record.validate(), Ok(true));
            assert!(!record.known(), "never text of its own");
        }
        let long = "a".repeat(MAX_WORD_BYTES + 1);
        for heard in [
            say(&[]),
            say(&[(5, "a"), (4, "b")]),
            say(&[(60_000, "a")]),
            say(&[(1, "")]),
            say(&[(1, "a b")]),
            say(&[(1, "a\nb")]),
            say(&[(1, &long)]),
            say(&vec![(1, "a"); MAX_WORDS + 1]),
            Heard::None(String::new()),
            Heard::None("a\nb".into()),
        ] {
            assert!(heard.encode([7; 32], 1, "maker").is_err(), "{heard:?}");
        }
        let read = |given: &[u8], parts: &[Part<'_>]| {
            let key = Key {
                fingerprint: [7; 32],
                kind: "heard",
                form: 1,
                given,
                maker: b"m",
                bounds: b"",
            };
            let bytes = encode(&key, parts).unwrap();
            let record = Record::read(&bytes, bytes.len(), None).unwrap();
            assert_eq!(record.heard().is_ok(), record.validate().is_ok());
            record.heard().is_ok()
        };
        let part = |name, bytes: &'static [u8]| Part { name, bytes };
        assert!(read(&[0; 4], &[part("words", b"1 a\n")]));
        for (given, parts) in [
            (&[0; 4][..], vec![]),
            (&[0; 4], vec![part("none", b"x"), part("words", b"1 a\n")]),
            (&[0; 4], vec![part("words", b"1 a")]),
            (&[0; 4], vec![part("words", b"01 a\n")]),
            (&[0; 4], vec![part("words", b"\xff")]),
            (&[0], vec![part("words", b"1 a\n")]),
        ] {
            assert!(!read(given, &parts));
        }
    }
}
