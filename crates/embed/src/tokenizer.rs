mod gemma;
mod spec;

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet},
    io::Read,
    iter::once,
    str,
};

use crate::{Error, MAX_TEXT_BYTES, MAX_TOKENS, PAD_ID, plant};
use spec::{Model, Spec};

const BOS: u32 = 2;
const EOS: u32 = 1;
const METASPACE: char = '▁';
pub const MAX_TOKENIZER_BYTES: usize = 33 * 1024 * 1024;

pub struct Tokenizer {
    vocab: HashMap<String, u32>,
    merges: HashMap<(u32, u32), Merge>,
    byte_ids: [Option<u32>; 256],
}

#[derive(Debug, PartialEq, Eq)]
pub struct Tokens {
    pub ids: Vec<u32>,
    pub count: usize,
}

#[derive(Clone, Copy)]
struct Merge {
    rank: usize,
    id: u32,
}

struct Symbol {
    id: u32,
    previous: Option<usize>,
    next: Option<usize>,
}

impl Tokenizer {
    /// Load a B8 tokenizer from a stream of JSON bytes.
    pub fn from_reader(reader: impl Read) -> Result<Self, Error> {
        let mut bytes = Vec::new();
        reader
            .take(MAX_TOKENIZER_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(Error::TokenizerIo)?;
        if bytes.len() > MAX_TOKENIZER_BYTES && !plant("embed-tokenizer-bound-ignored") {
            return Err(Error::TokenizerTooLarge);
        }
        let spec: Spec = serde_json::from_slice(&bytes).map_err(Error::TokenizerJson)?;
        drop(bytes);
        for (actual, expected, problem) in [
            (
                spec.added_tokens.len(),
                249,
                "unexpected added_tokens table size",
            ),
            (
                spec.model.vocab.len(),
                256_000,
                "unexpected model.vocab table size",
            ),
            (
                spec.model.merges.len(),
                580_604,
                "unexpected model.merges table size",
            ),
        ] {
            if actual != expected {
                return Err(Error::Tokenizer(problem));
            }
        }
        Self::from_spec(spec)
    }

    fn from_spec(spec: Spec) -> Result<Self, Error> {
        let Model { vocab, merges, .. } = spec.model;

        let mut seen = vec![false; vocab.len()];
        for (token, &id) in &vocab {
            let slot = seen
                .get_mut(id as usize)
                .ok_or(Error::Tokenizer("vocabulary ID out of range"))?;
            if token.is_empty() || *slot {
                return Err(Error::Tokenizer("empty vocabulary token or repeated ID"));
            }
            *slot = true;
        }
        for (token, id) in [
            ("<pad>", PAD_ID),
            ("<bos>", BOS),
            ("<eos>", EOS),
            ("<unk>", 3),
        ] {
            if vocab.get(token) != Some(&id) {
                return Err(Error::Tokenizer("unexpected reserved token ID"));
            }
        }
        let mut added_ids = HashSet::with_capacity(spec.added_tokens.len());
        for token in spec.added_tokens {
            if vocab.get(&token.content) != Some(&token.id) || !added_ids.insert(token.id) {
                return Err(Error::Tokenizer("incorrect or repeated added token ID"));
            }
        }
        Self::from_tables(vocab, merges)
    }

    fn from_tables(vocab: HashMap<String, u32>, merges: Vec<[String; 2]>) -> Result<Self, Error> {
        if !vocab.contains_key("▁") {
            return Err(Error::Tokenizer("missing Metaspace token"));
        }
        let byte_ids = std::array::from_fn(|byte| vocab.get(&format!("<0x{byte:02X}>")).copied());
        // B8 has a literal tab in its vocabulary in place of a fallback entry for byte 09.
        if !vocab.contains_key("\t")
            || byte_ids
                .iter()
                .enumerate()
                .any(|(byte, id)| byte != 9 && id.is_none())
        {
            return Err(Error::Tokenizer("missing byte-fallback token"));
        }

        let mut ranked = HashMap::with_capacity(merges.len());
        let mut joined = String::new();
        for (rank, [left, right]) in merges.into_iter().enumerate() {
            let left_id = vocab
                .get(&left)
                .ok_or(Error::Tokenizer("missing left merge token"))?;
            let right_id = vocab
                .get(&right)
                .ok_or(Error::Tokenizer("missing right merge token"))?;
            joined.clear();
            joined.push_str(&left);
            joined.push_str(&right);
            let &id = vocab
                .get(&joined)
                .ok_or(Error::Tokenizer("missing merged token"))?;
            if ranked
                .insert((*left_id, *right_id), Merge { rank, id })
                .is_some()
            {
                return Err(Error::Tokenizer("repeated merge pair"));
            }
        }
        Ok(Self {
            vocab,
            merges: ranked,
            byte_ids,
        })
    }

    /// Tokenize one passage or question. The count includes BOS and EOS before truncation.
    pub fn encode(&self, text: &[u8]) -> Result<Tokens, Error> {
        if text.len() > MAX_TEXT_BYTES && !plant("embed-text-bound-ignored") {
            return Err(Error::TextTooLong);
        }
        let text = str::from_utf8(text).map_err(Error::TextUtf8)?;
        if plant("embed-matches-whole-vocabulary-token")
            && let Some(&id) = self.vocab.get(text)
        {
            return Ok(Tokens {
                ids: vec![BOS, id, EOS],
                count: 3,
            });
        }
        let mut normalized = text.replace(' ', "▁");
        if !normalized.is_empty() && !normalized.starts_with(METASPACE) {
            normalized.insert(0, METASPACE);
        }
        // The marker starts each piece, including markers that form a piece by themselves.
        let ends = normalized
            .match_indices(METASPACE)
            .skip(1)
            .map(|(index, _)| index)
            .chain(once(normalized.len()));
        let mut ids = vec![BOS];
        let mut start = 0;
        for end in ends {
            self.encode_piece(&normalized[start..end], &mut ids)?;
            start = end;
        }
        let count = ids.len() + 1;
        ids.truncate(MAX_TOKENS - 1);
        let count = if plant("embed-count-truncated") {
            ids.len() + 1
        } else {
            count
        };
        ids.push(EOS);
        Ok(Tokens { ids, count })
    }

    fn encode_piece(&self, piece: &str, ids: &mut Vec<u32>) -> Result<(), Error> {
        let mut symbols = Vec::new();
        for (start, ch) in piece.char_indices() {
            let letter = &piece[start..start + ch.len_utf8()];
            if let Some(&id) = self.vocab.get(letter) {
                push_symbol(&mut symbols, id);
            } else {
                for &byte in letter.as_bytes() {
                    let id = self.byte_ids[usize::from(byte)]
                        .ok_or(Error::Tokenizer("missing byte-fallback token"))?;
                    push_symbol(&mut symbols, id);
                }
            }
        }
        if let Some(last) = symbols.last_mut() {
            last.next = None;
        }

        let mut pending = BinaryHeap::new();
        if !plant("embed-skips-merges") {
            for left in 0..symbols.len() {
                self.queue(&symbols, left, &mut pending);
            }
        }
        while let Some(Reverse((rank, left))) = pending.pop() {
            let Some(right) = symbols[left].next else {
                continue;
            };
            let pair = (symbols[left].id, symbols[right].id);
            // An earlier merge can invalidate an entry. Recheck the current adjacent pair.
            let Some(merge) = self.merges.get(&pair).filter(|merge| merge.rank == rank) else {
                continue;
            };
            let after = symbols[right].next.take();
            symbols[left].id = merge.id;
            symbols[left].next = after;
            if let Some(after) = after {
                symbols[after].previous = Some(left);
            }
            if let Some(previous) = symbols[left].previous {
                self.queue(&symbols, previous, &mut pending);
            }
            self.queue(&symbols, left, &mut pending);
        }
        let mut next = (!symbols.is_empty()).then_some(0);
        while let Some(index) = next {
            ids.push(symbols[index].id);
            next = symbols[index].next;
        }
        Ok(())
    }

    fn queue(
        &self,
        symbols: &[Symbol],
        left: usize,
        pending: &mut BinaryHeap<Reverse<(usize, usize)>>,
    ) {
        if let Some(right) = symbols[left].next
            && let Some(merge) = self.merges.get(&(symbols[left].id, symbols[right].id))
        {
            // Equal ranks merge from left to right.
            pending.push(Reverse((merge.rank, left)));
        }
    }
}

fn push_symbol(symbols: &mut Vec<Symbol>, id: u32) {
    let index = symbols.len();
    symbols.push(Symbol {
        id,
        previous: index.checked_sub(1),
        next: Some(index + 1),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use serde_json::Value;
    use std::io;

    const FIXTURE: &[u8] = include_bytes!("../tests/data/tokenizer.json");

    fn fixture() -> Result<Tokenizer, Error> {
        let mut spec: Spec = serde_json::from_slice(FIXTURE).map_err(Error::TokenizerJson)?;
        for byte in (0..256).filter(|&byte| byte != 9) {
            let id = spec.model.vocab.len() as u32;
            spec.model.vocab.insert(format!("<0x{byte:02X}>"), id);
        }
        Tokenizer::from_spec(spec)
    }

    #[test]
    fn ranked_merges_and_metaspace() -> Result<(), Error> {
        let tokenizer = fixture()?;
        assert_eq!(
            tokenizer.encode(b"abc aaa a  b")?,
            Tokens {
                ids: vec![2, 4, 10, 4, 12, 13, 4, 4, 6, 1],
                count: 10
            }
        );
        assert_eq!(
            tokenizer.encode("a▁▁b".as_bytes())?,
            tokenizer.encode(b"a  b")?
        );
        assert_eq!(
            tokenizer.encode(b"")?,
            Tokens {
                ids: vec![2, 1],
                count: 2
            }
        );
        Ok(())
    }

    #[test]
    fn literal_added_tokens_and_byte_fallback() -> Result<(), Error> {
        let tokenizer = fixture()?;
        assert_eq!(
            tokenizer.encode(b"<bos>")?,
            Tokens {
                ids: vec![2, 4, 16, 6, 17, 18, 19, 1],
                count: 8
            }
        );
        assert_eq!(
            tokenizer.encode("<bos>\n\n🦀".as_bytes())?,
            Tokens {
                ids: vec![2, 4, 16, 6, 17, 18, 19, 15, 260, 179, 186, 148, 1],
                count: 13
            }
        );
        Ok(())
    }

    #[test]
    fn truncation_keeps_ends_and_full_count() -> Result<(), Error> {
        let tokenizer = fixture()?;
        let text = "🦀".repeat(MAX_TEXT_BYTES / 4);
        let result = tokenizer.encode(text.as_bytes())?;
        assert_eq!(result.count, MAX_TEXT_BYTES + 3);
        assert_eq!(result.ids.len(), MAX_TOKENS);
        assert_eq!(result.ids.first(), Some(&BOS));
        assert_eq!(result.ids.last(), Some(&EOS));
        let expected: Vec<_> = [260, 179, 186, 148]
            .into_iter()
            .cycle()
            .take(MAX_TOKENS - 3)
            .collect();
        assert_eq!(result.ids[2..MAX_TOKENS - 1], expected);
        Ok(())
    }

    #[test]
    fn text_errors_name_the_bound_and_utf8() -> Result<(), Error> {
        let tokenizer = fixture()?;
        assert!(matches!(
            tokenizer.encode(&[b'a'; MAX_TEXT_BYTES + 1]),
            Err(Error::TextTooLong)
        ));
        assert!(matches!(
            tokenizer.encode(&[0xed, 0xa0, 0x80]),
            Err(Error::TextUtf8(_))
        ));
        Ok(())
    }

    #[test]
    fn tokenizer_read_is_bounded_and_validates_its_input() {
        let mut bytes = io::repeat(b' ').take(MAX_TOKENIZER_BYTES as u64 + 2);
        assert!(matches!(
            Tokenizer::from_reader(&mut bytes),
            Err(Error::TokenizerTooLarge)
        ));
        assert_eq!(bytes.limit(), 1);
        assert!(matches!(
            Tokenizer::from_reader(&b"{"[..]),
            Err(Error::TokenizerJson(_))
        ));
        assert!(matches!(
            Tokenizer::from_reader(FIXTURE),
            Err(Error::Tokenizer(_))
        ));
    }

    #[test]
    fn tokenizer_refuses_malformed_component_fields() -> Result<(), Error> {
        #[derive(Deserialize)]
        struct Case {
            path: String,
            value: Option<Value>,
            field: String,
        }

        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../tests/data/tokenizer-malformed.json"))
                .map_err(Error::TokenizerJson)?;
        let fixture: Value = serde_json::from_slice(FIXTURE).map_err(Error::TokenizerJson)?;
        for case in cases {
            let mut malformed = fixture.clone();
            let (parent, key) = case
                .path
                .rsplit_once('/')
                .ok_or(Error::Tokenizer("test fixture needs a field path"))?;
            if let Some(value) = case.value {
                *malformed
                    .pointer_mut(&case.path)
                    .ok_or(Error::Tokenizer("test fixture field does not exist"))? = value;
            } else {
                malformed
                    .pointer_mut(parent)
                    .and_then(Value::as_object_mut)
                    .and_then(|object| object.remove(key))
                    .ok_or(Error::Tokenizer("test fixture field does not exist"))?;
            }
            let bytes = serde_json::to_vec(&malformed).map_err(Error::TokenizerJson)?;
            let error = Tokenizer::from_reader(bytes.as_slice())
                .err()
                .ok_or(Error::Tokenizer("accepted malformed tokenizer"))?;
            assert!(
                error.to_string().contains(&case.field),
                "{}: {error}",
                case.path
            );
        }
        Ok(())
    }
}
