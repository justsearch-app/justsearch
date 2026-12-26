//! The words of the picture model (EmbeddingGemma 2): the same ranked merges as B8 with a table of
//! its own, no marker before the first word, and no cut at spaces.
use super::{BOS, EOS, MAX_TOKENIZER_BYTES, Tokenizer};
use crate::{Error, MAX_TEXT_BYTES};
use serde::Deserialize;
use std::{collections::HashMap, io::Read, str};

#[derive(Deserialize)]
struct Spec {
    model: Tables,
}

#[derive(Deserialize)]
struct Tables {
    vocab: HashMap<String, u32>,
    merges: Vec<[String; 2]>,
}

impl Tokenizer {
    /// Load the picture model's tokenizer. The caller has checked the file against its known
    /// fingerprint, which stands for its settings; the tables are checked as B8's are.
    pub fn picture_model(reader: impl Read) -> Result<Self, Error> {
        let mut bytes = Vec::new();
        reader
            .take(MAX_TOKENIZER_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(Error::TokenizerIo)?;
        if bytes.len() > MAX_TOKENIZER_BYTES {
            return Err(Error::TokenizerTooLarge);
        }
        let Tables { vocab, merges } = serde_json::from_slice::<Spec>(&bytes)
            .map_err(Error::TokenizerJson)?
            .model;
        for (token, id) in [("<bos>", BOS), ("<eos>", EOS)] {
            if vocab.get(token) != Some(&id) {
                return Err(Error::Tokenizer("unexpected reserved token ID"));
            }
        }
        Self::from_tables(vocab, merges)
    }

    /// The tokens of one question to the picture model, with both ends. What looks like one of its
    /// special tokens is ordinary text.
    pub fn encode_whole(&self, text: &str) -> Result<Vec<u32>, Error> {
        if text.len() > MAX_TEXT_BYTES {
            return Err(Error::TextTooLong);
        }
        let mut ids = vec![BOS];
        self.encode_piece(&text.replace(' ', "▁"), &mut ids)?;
        ids.push(EOS);
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_is_one_piece_without_a_marker_in_front() -> Result<(), Error> {
        let mut vocab: HashMap<String, u32> = [
            "<pad>", "<eos>", "<bos>", "<unk>", "▁", "a", "b", "a▁", "a▁b", "\t",
        ]
        .into_iter()
        .zip(0..)
        .map(|(token, id)| (token.to_owned(), id))
        .collect();
        for byte in 0..=255u8 {
            vocab.insert(format!("<0x{byte:02X}>"), 10 + u32::from(byte));
        }
        let json =
            serde_json::json!({"model": {"vocab": vocab, "merges": [["a", "▁"], ["a▁", "b"]]}});
        let words = Tokenizer::picture_model(json.to_string().as_bytes())?;
        // Merges cross the space; the marker of B8 before "a" would add a token.
        assert_eq!(words.encode_whole("a b")?, [2, 8, 1]);
        assert_eq!(words.encode_whole("")?, [2, 1]);
        assert_eq!(words.encode_whole("é")?, [2, 10 + 0xC3, 10 + 0xA9, 1]);
        assert_eq!(words.encode_whole("<bos>")?.len(), 2 + 5);
        assert!(matches!(
            words.encode_whole(&"a".repeat(MAX_TEXT_BYTES + 1)),
            Err(Error::TextTooLong)
        ));
        Ok(())
    }
}
