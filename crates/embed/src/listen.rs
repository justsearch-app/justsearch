//! The steps around the speech model (Granite Speech 5, TurboCTC): sound in the parts its network
//! takes, and its answer as words with their times (README, "Speech").
use crate::Error;
use serde::Deserialize;
use std::{collections::HashMap, ops::Range};

/// Samples of one second of sound: 16 kHz, one channel.
pub const RATE: usize = 16_000;
/// Samples of the longest sound taken at once: a minute.
pub const MAX_SAMPLES: usize = 60 * RATE;
/// The tokenizer's file is 1.7 MB.
pub const MAX_WORDS_BYTES: usize = 4 << 20;

/// The network hears 15 seconds at a time, as in the trials that chose it.
const PART: usize = 15 * RATE;
/// It cannot take much less than this. A shorter end goes with the part before it.
const LEAST: usize = 2 * RATE;
/// One answer for each 80 milliseconds.
const FRAME: usize = RATE * 80 / 1000;
const TOKENS: usize = 16_384;

/// One word and when it is said, in samples from the beginning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// The parts of a sound with this many samples, each for one run of the network.
pub fn parts(samples: usize) -> Vec<Range<usize>> {
    let mut starts: Vec<_> = (0..samples).step_by(PART).collect();
    if starts.len() > 1 && starts.last().is_some_and(|last| samples - last < LEAST) {
        starts.pop();
    }
    let ends = starts.iter().skip(1).copied().chain([samples]);
    starts
        .iter()
        .copied()
        .zip(ends)
        .map(|(a, b)| a..b)
        .collect()
}

/// A part as the network takes it.
pub fn waveform(part: &[i16]) -> Vec<f32> {
    let mut out: Vec<f32> = part.iter().map(|&v| f32::from(v) / 32_768.0).collect();
    if out.len() < LEAST {
        out.resize(LEAST, 0.0);
    }
    // The network's own steps need an even number of 10 ms or a rest.
    if out.len().is_multiple_of(160) && !(out.len() / 160).is_multiple_of(2) {
        out.push(0.0);
    }
    out
}

enum Piece {
    /// Says something about the sound and is no part of a word.
    Mark,
    Byte(u8),
    /// Whether a new word begins, and the letters.
    Letters(bool, String),
}

/// What each number of the network's answer stands for.
pub struct Words(Vec<Piece>);

#[derive(Deserialize)]
struct Table {
    added_tokens: Vec<Added>,
    model: Model,
}
#[derive(Deserialize)]
struct Added {
    id: usize,
    special: bool,
}
#[derive(Deserialize)]
struct Model {
    vocab: HashMap<String, usize>,
}

impl Words {
    /// From the model's `tokenizer.json`.
    pub fn from_json(bytes: &[u8]) -> Result<Self, Error> {
        let table: Table = serde_json::from_slice(bytes).map_err(Error::TokenizerJson)?;
        if table.model.vocab.len() != TOKENS {
            return Err(Error::Speech("another number of tokens"));
        }
        Self::from_table(table)
    }

    fn from_table(table: Table) -> Result<Self, Error> {
        let mut pieces: Vec<Option<Piece>> = Vec::new();
        pieces.resize_with(table.model.vocab.len(), || None);
        for (token, id) in table.model.vocab {
            let place = pieces
                .get_mut(id)
                .filter(|place| place.is_none())
                .ok_or(Error::Speech("a token number twice or out of range"))?;
            let byte = token
                .strip_prefix("<0x")
                .and_then(|hex| hex.strip_suffix('>'))
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            let word = token.strip_prefix('▁');
            *place = Some(match byte {
                Some(byte) => Piece::Byte(byte),
                None => Piece::Letters(word.is_some(), word.unwrap_or(&token).replace('▁', " ")),
            });
        }
        for added in table.added_tokens.iter().filter(|added| added.special) {
            *pieces
                .get_mut(added.id)
                .ok_or(Error::Speech("a mark out of range"))? = Some(Piece::Mark);
        }
        pieces
            .into_iter()
            .collect::<Option<_>>()
            .map(Self)
            .ok_or(Error::Speech("a token number is missing"))
    }

    /// The words of the network's answer for `part`: each number that differs from the one
    /// before it is one token, 0 is none.
    pub fn of(&self, answer: &[i64], part: &Range<usize>) -> Result<Vec<Word>, Error> {
        // Behind the sound the network was given silence.
        let frames = part.len().div_ceil(FRAME).min(answer.len());
        let mut words: Vec<(usize, usize, Vec<u8>)> = Vec::new();
        let mut before = 0;
        let mut fresh = true;
        for (frame, &id) in answer[..frames].iter().enumerate() {
            let same = id == before;
            before = id;
            if same || id == 0 {
                continue;
            }
            let piece = usize::try_from(id)
                .ok()
                .and_then(|id| self.0.get(id))
                .ok_or(Error::Speech("an unknown token"))?;
            let (begins, letters) = match piece {
                Piece::Mark => continue,
                Piece::Byte(byte) => (false, std::slice::from_ref(byte)),
                Piece::Letters(begins, letters) => (*begins, letters.as_bytes()),
            };
            fresh |= begins;
            if letters.is_empty() {
                continue;
            }
            let start = part.start + frame * FRAME;
            let end = (start + FRAME).min(part.end);
            match words.last_mut() {
                Some(word) if !fresh => {
                    word.1 = end;
                    word.2.extend(letters);
                }
                _ => words.push((start, end, letters.to_vec())),
            }
            fresh = false;
        }
        Ok(words
            .into_iter()
            .map(|(start, end, bytes)| Word {
                start,
                end,
                text: String::from_utf8_lossy(&bytes).trim().to_owned(),
            })
            .filter(|word| !word.text.is_empty())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_is_cut_into_parts_the_network_can_take() {
        let cut = |samples| {
            let parts = parts(samples).into_iter();
            parts.map(|part| (part.start, part.end)).collect::<Vec<_>>()
        };
        assert_eq!(cut(0), []);
        assert_eq!(cut(100), [(0, 100)]);
        assert_eq!(cut(PART), [(0, PART)]);
        assert_eq!(cut(PART + LEAST - 1), [(0, PART + LEAST - 1)]);
        assert_eq!(cut(PART + LEAST), [(0, PART), (PART, PART + LEAST)]);
        let minute = parts(MAX_SAMPLES);
        assert_eq!(minute.len(), 4);
        assert_eq!(minute[3], 3 * PART..MAX_SAMPLES);
    }

    #[test]
    fn a_waveform_is_long_enough_and_never_an_odd_number_of_steps() {
        assert_eq!(waveform(&[16_384, -32_768])[..3], [0.5, -1.0, 0.0]);
        assert_eq!(waveform(&[1; 5]).len(), LEAST);
        assert_eq!(waveform(&vec![1; 160 * 201]).len(), 160 * 201 + 1);
        assert_eq!(waveform(&vec![1; 160 * 202]).len(), 160 * 202);
        assert_eq!(waveform(&vec![1; 160 * 201 + 7]).len(), 160 * 201 + 7);
    }

    fn table() -> Table {
        let vocab = [
            "<unk>", "<|x|>", "▁Gu", "ten", "▁", "Tag", ".", "<0xC3>", "<0xBC>", "▁a▁b",
        ];
        Table {
            added_tokens: [0, 1].map(|id| Added { id, special: true }).into(),
            model: Model {
                vocab: vocab
                    .iter()
                    .enumerate()
                    .map(|(id, token)| ((*token).to_owned(), id))
                    .collect(),
            },
        }
    }

    #[test]
    fn numbers_become_words_with_their_times() -> Result<(), Error> {
        let words = Words::from_table(table())?;
        let say = |ids: &[i64], part: Range<usize>| -> Result<Vec<(usize, usize, String)>, Error> {
            Ok(words
                .of(ids, &part)?
                .into_iter()
                .map(|w| (w.start / FRAME, w.end.div_ceil(FRAME), w.text))
                .collect())
        };
        let part = 10 * FRAME..30 * FRAME;
        assert_eq!(
            say(&[0, 2, 2, 0, 3, 4, 5, 5, 6, 0], part.clone())?,
            [(11, 15, "Guten".into()), (16, 19, "Tag.".into())]
        );
        // The same token twice needs something between; marks are no words, bytes join to letters.
        assert_eq!(
            say(&[3, 3, 0, 3, 1, 1, 4, 7, 8, 2], part.clone())?,
            [
                (10, 14, "tenten".into()),
                (17, 19, "ü".into()),
                (19, 20, "Gu".into())
            ]
        );
        // Nothing counts behind the end of the sound.
        assert_eq!(say(&[0, 0, 2], 0..FRAME + 1)?, []);
        assert_eq!(say(&[0, 2, 2], 0..FRAME + 1)?, [(1, 2, "Gu".into())]);
        assert!(say(&[10], part.clone()).is_err());
        assert!(say(&[-1], part).is_err());
        Ok(())
    }

    #[test]
    fn a_table_that_is_not_the_models_is_refused() {
        assert!(Words::from_json(br#"{"added_tokens":[],"model":{"vocab":{"a":0}}}"#).is_err());
        assert!(Words::from_json(b"{}").is_err());
        let mut twice = table();
        twice.model.vocab.insert("other".into(), 3);
        assert!(Words::from_table(twice).is_err());
        let mut far = table();
        far.added_tokens.push(Added {
            id: 99,
            special: true,
        });
        assert!(Words::from_table(far).is_err());
    }
}
