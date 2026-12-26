//! Kind `look`, form 1: what a picture model made of one page of a picture, as described in README.md.
use crate::{Key, NotInForm, Part, Record, encode};

/// How a picture looks, or why the model has nothing to say about it.
#[derive(Debug, PartialEq, Eq)]
pub enum Look<'a> {
    /// A direction; only its angle to another counts.
    Values(&'a [u8]),
    /// The picture gives no pixels, for good: `failed`, `over pixels`.
    None(&'a str),
}

/// The widest direction kept.
const MAX_VALUES: usize = 4096;

fn checked(look: Look<'_>) -> Result<Look<'_>, NotInForm> {
    match look {
        Look::Values(v) if v.is_empty() || v.len() > MAX_VALUES => {
            Err(NotInForm("look values outside 1..=4096"))
        }
        Look::Values(v) if v.iter().all(|&v| v == 0) => Err(NotInForm("look without a direction")),
        Look::None(why) if why.is_empty() || why.len() > 200 || why.contains(char::is_control) => {
            Err(NotInForm("look reason"))
        }
        look => Ok(look),
    }
}

/// The key of the look of `page` (from 1) of the picture with this fingerprint.
fn key<'a>(fingerprint: [u8; 32], given: &'a [u8; 4], maker: &'a str) -> Key<'a> {
    Key {
        fingerprint,
        kind: "look",
        form: 1,
        given,
        maker: maker.as_bytes(),
        bounds: b"",
    }
}

impl<'a> Look<'a> {
    pub fn encode(
        self,
        fingerprint: [u8; 32],
        page: u32,
        maker: &str,
    ) -> Result<Vec<u8>, NotInForm> {
        if page == 0 {
            return Err(NotInForm("look page 0"));
        }
        let part = match checked(self)? {
            Look::Values(bytes) => Part {
                name: "values",
                bytes,
            },
            Look::None(why) => Part {
                name: "none",
                bytes: why.as_bytes(),
            },
        };
        encode(&key(fingerprint, &page.to_le_bytes(), maker), &[part]).map_err(|e| NotInForm(e.0))
    }

    /// The lasting key, without the record.
    pub fn key(fingerprint: [u8; 32], page: u32, maker: &str) -> Result<Vec<u8>, NotInForm> {
        let bare = encode(&key(fingerprint, &page.to_le_bytes(), maker), &[]);
        // With no parts, the key spans the bytes between the length and checksum.
        bare.map(|b| b[8..b.len() - 32].to_vec())
            .map_err(|e| NotInForm(e.0))
    }
}

impl<'a> Record<'a> {
    /// The validated `look` record of form 1; None for another kind or form.
    pub fn look(&self) -> Result<Option<Look<'a>>, NotInForm> {
        if self.kind != "look" || self.form != 1 {
            return Ok(None);
        }
        if self.given.len() != 4 || self.given == [0; 4] {
            return Err(NotInForm("look page"));
        }
        if !self.bounds.is_empty() {
            return Err(NotInForm("look bounds must be empty"));
        }
        let look = match self.parts.as_slice() {
            [part] if part.name == "values" => Look::Values(part.bytes),
            [part] if part.name == "none" => Look::None(
                std::str::from_utf8(part.bytes).map_err(|_| NotInForm("look reason UTF-8"))?,
            ),
            _ => return Err(NotInForm("look needs values or a reason")),
        };
        checked(look).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_comes_back_and_everything_else_is_refused() {
        for look in [|| Look::Values(&[0, 200, 3]), || Look::None("over pixels")] {
            let bytes = look().encode([7; 32], 1, "maker").unwrap();
            let key = Look::key([7; 32], 1, "maker").unwrap();
            let record = Record::read(&bytes, bytes.len(), Some(&key)).unwrap();
            assert_eq!(record.look(), Ok(Some(look())));
            assert!(!record.known(), "never text");
        }
        for look in [
            Look::Values(&[]),
            Look::Values(&[0; 9]),
            Look::None(""),
            Look::None("a\nb"),
        ] {
            assert!(look.encode([7; 32], 1, "maker").is_err());
        }
        assert!(Look::None("x").encode([7; 32], 0, "maker").is_err());
        // Another part beside it, a missing one or a wrong page.
        let part = |name, bytes| Part { name, bytes };
        for (given, parts) in [
            (
                &[1, 0, 0, 0][..],
                vec![part("none", &b"x"[..]), part("values", &[1])],
            ),
            (&[1, 0, 0, 0], vec![]),
            (&[0, 0, 0, 0], vec![part("values", &[1])]),
            (&[1], vec![part("values", &[1])]),
        ] {
            let key = Key {
                fingerprint: [7; 32],
                kind: "look",
                form: 1,
                given,
                maker: b"m",
                bounds: b"",
            };
            let bytes = encode(&key, &parts).unwrap();
            assert!(
                Record::read(&bytes, bytes.len(), None)
                    .unwrap()
                    .look()
                    .is_err()
            );
        }
    }
}
