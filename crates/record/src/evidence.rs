//! The optional `evidence` part of a `text` record (form 1): what a reader says about its text
//! beyond the text itself. See the README, "The evidence part".
use crate::{NotInForm, lower_hex as hex};

/// The version of an evidence part.
pub const EVIDENCE: &str = "5";
/// The most bytes of evidence one reading keeps (a guess: a quarter of the store's default
/// record bound). Hidden ranges past it are left out.
pub const MAX_EVIDENCE_BYTES: usize = 16 << 20;

/// Stored text that the file itself hides in its default view, and why (tokens,
/// comma-separated: README, "The evidence part").
#[derive(Clone, Debug, PartialEq)]
pub struct Hidden {
    pub start: usize,
    pub end: usize,
    pub tokens: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Evidence {
    /// Pages of a PDF, read to their end, whose own text holds no index word, ascending.
    pub bare: Vec<u64>,
    /// Hidden ranges, ascending and apart.
    pub hidden: Vec<Hidden>,
}

fn token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.,=".contains(&b))
}

impl Evidence {
    /// The part for the stored `text`, with ranges past its end cut; None when there is nothing
    /// to say about it.
    pub fn encode(&self, text: &str) -> Option<String> {
        self.encode_within(text, MAX_EVIDENCE_BYTES)
    }
    fn encode_within(&self, text: &str, max_bytes: usize) -> Option<String> {
        let mut s = format!(
            "evidence {EVIDENCE}\ntext {}\n",
            hex(&crate::checksum(text.as_bytes()))
        );
        let head = s.len();
        let bare = self.bare.iter().map(|page| format!("bare {page}\n"));
        let hidden = self
            .hidden
            .iter()
            .filter(|h| h.start < text.len())
            .map(|h| {
                let end = h.end.min(text.len());
                format!("hidden {} {end} {}\n", h.start, h.tokens)
            });
        for line in bare.chain(hidden) {
            if s.len() + line.len() > max_bytes {
                break;
            }
            s += &line;
        }
        (s.len() > head).then_some(s)
    }
    /// Read and check the part against the text it indexes. A part of another version is
    /// `Ok(None)`: it is not read.
    pub fn parse(part: &str, text: &str) -> Result<Option<Self>, NotInForm> {
        let bad = |what: &'static str| NotInForm(what);
        let Some(body) = part.strip_suffix('\n') else {
            return Err(bad("evidence not terminated"));
        };
        let mut lines = body.split('\n');
        match lines.next().and_then(|l| l.strip_prefix("evidence ")) {
            Some(EVIDENCE) => {}
            Some(v) if crate::version(v) => return Ok(None),
            _ => return Err(bad("evidence version line")),
        }
        let hash = lines.next().and_then(|l| l.strip_prefix("text "));
        if hash != Some(hex(&crate::checksum(text.as_bytes())).as_str()) {
            return Err(bad("evidence indexes another text"));
        }
        let offset = |s: Option<&str>| -> Result<usize, NotInForm> {
            s.and_then(decimal)
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| *n <= text.len() && text.is_char_boundary(*n))
                .ok_or(bad("evidence offset"))
        };
        let mut e = Evidence::default();
        for line in lines {
            let mut f = line.split(' ');
            match f.next() {
                Some("bare") if e.hidden.is_empty() => {
                    let page = f.next().and_then(decimal).ok_or(bad("evidence page"))?;
                    if page <= e.bare.last().copied().unwrap_or(0) {
                        return Err(bad("evidence page order"));
                    }
                    e.bare.push(page);
                }
                Some("hidden") => {
                    let (start, end) = (offset(f.next())?, offset(f.next())?);
                    let tokens = f
                        .next()
                        .filter(|s| token(s))
                        .ok_or(bad("evidence hidden tokens"))?;
                    // Planted: hidden ranges may overlap.
                    let overlap = e.hidden.last().is_some_and(|h| h.end > start)
                        && !crate::plant("record-hidden-overlap-unchecked");
                    if start >= end || overlap {
                        return Err(bad("evidence hidden range"));
                    }
                    e.hidden.push(Hidden {
                        start,
                        end,
                        tokens: tokens.into(),
                    });
                }
                _ => return Err(bad("evidence line")),
            }
            if f.next().is_some() {
                return Err(bad("evidence line has extra fields"));
            }
        }
        if e == Evidence::default() {
            return Err(bad("evidence says nothing"));
        }
        Ok(Some(e))
    }
}
fn decimal(s: &str) -> Option<u64> {
    (!s.is_empty()
        && s.bytes().all(|b| b.is_ascii_digit())
        && (s.len() == 1 || !s.starts_with('0')))
    .then(|| s.parse().ok())
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hidden(start: usize, end: usize, tokens: &str) -> Hidden {
        Hidden {
            start,
            end,
            tokens: tokens.into(),
        }
    }

    #[test]
    fn a_part_is_read_back_only_with_its_own_text() {
        let text = "Seen words, hidden words, more";
        let e = Evidence {
            bare: vec![2, 7],
            hidden: vec![hidden(12, 24, "vanish"), hidden(26, 30, "same-colour,tiny")],
        };
        let s = e.encode(text).unwrap();
        assert!(s.starts_with("evidence 5\ntext "), "{s}");
        assert!(
            s.ends_with("\nbare 2\nbare 7\nhidden 12 24 vanish\nhidden 26 30 same-colour,tiny\n"),
            "{s}"
        );
        assert_eq!(Evidence::parse(&s, text).unwrap(), Some(e.clone()));
        // Offsets of one text are never paired with another.
        assert!(Evidence::parse(&s, "Seen words, hidden words, MORE").is_err());
        // Another version is not read; nothing to say writes no part.
        for v in ["3", "4", "9"] {
            assert_eq!(
                Evidence::parse(&format!("evidence {v}\nwhatever\n"), text).unwrap(),
                None
            );
        }
        assert_eq!(Evidence::default().encode(text), None);
        // A cut text keeps the ranges within it; without text only the pages are left.
        let cut = e.encode(&text[..20]).unwrap();
        assert!(cut.ends_with("\nbare 7\nhidden 12 20 vanish\n"), "{cut}");
        assert!(Evidence::parse(&cut, &text[..20]).unwrap().is_some());
        assert!(e.encode("").unwrap().ends_with("\nbare 7\n"));
    }

    #[test]
    fn lines_out_of_form_are_refused() {
        let text = "Seen words, hidden wörds, more";
        let s = Evidence {
            bare: vec![2, 7],
            hidden: vec![hidden(12, 25, "vanish"), hidden(27, 31, "tiny")],
        }
        .encode(text)
        .unwrap();
        assert!(Evidence::parse(&s, text).is_ok());
        for bad in [
            // Pages out of order, repeated, or none.
            s.replace("bare 7", "bare 1"),
            s.replace("bare 7", "bare 2"),
            s.replace("bare 2", "bare 0"),
            // Overlapping, empty, past the end, inside a character, without tokens.
            s.replace("hidden 27 31", "hidden 20 31"),
            s.replace("hidden 27 31", "hidden 27 27"),
            s.replace("hidden 27 31", "hidden 27 32"),
            s.replace("hidden 12 25", "hidden 12 21"),
            s.replace(" tiny\n", "\n"),
            s.replace(" tiny\n", " tiny more\n"),
            // Pages come first; an unknown line; a part that says nothing; cut short.
            s.clone() + "bare 9\n",
            s.clone() + "run 1\n",
            s[..s.find("bare").unwrap()].to_owned(),
            s[..s.len() - 1].to_owned(),
        ] {
            assert_ne!(bad, s);
            assert!(Evidence::parse(&bad, text).is_err(), "{bad}");
        }
    }

    #[test]
    fn ranges_past_the_bound_are_left_out() {
        let text = "a b c d e f g h";
        let e = Evidence {
            bare: Vec::new(),
            hidden: (0..8).map(|i| hidden(2 * i, 2 * i + 1, "vanish")).collect(),
        };
        let whole = e.encode(text).unwrap();
        let s = e.encode_within(text, whole.len() - 1).unwrap();
        let got = Evidence::parse(&s, text).unwrap().unwrap();
        assert_eq!(got.hidden, e.hidden[..7]);
    }
}
