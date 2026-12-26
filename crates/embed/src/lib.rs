//! The text and vector steps around B8's network.

pub mod listen;
pub mod look;
mod tokenizer;

use std::{fmt, io, str};

pub use tokenizer::{MAX_TOKENIZER_BYTES, Tokenizer, Tokens};

/// The version written as `embed=1` in a maker name.
pub const VERSION: &str = "1";
pub const MAX_TEXT_BYTES: usize = 4096;
pub const MAX_TOKENS: usize = 512;
pub const DIMENSIONS: usize = 384;
pub const PAD_ID: u32 = 0;

#[derive(Debug)]
pub enum Error {
    TokenizerIo(io::Error),
    TokenizerJson(serde_json::Error),
    Tokenizer(&'static str),
    TokenizerTooLarge,
    TextTooLong,
    TextUtf8(str::Utf8Error),
    Tensor(&'static str),
    Picture(&'static str),
    Speech(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TokenizerIo(error) => write!(f, "reading B8 tokenizer: {error}"),
            Self::TokenizerJson(error) => write!(f, "tokenizer JSON: {error}"),
            Self::Tokenizer(problem) => write!(f, "B8 tokenizer: {problem}"),
            Self::TokenizerTooLarge => write!(f, "B8 tokenizer exceeds 33 MiB"),
            Self::TextTooLong => write!(f, "B8 text exceeds {MAX_TEXT_BYTES} bytes"),
            Self::TextUtf8(error) => write!(f, "B8 text is not UTF-8: {error}"),
            Self::Tensor(problem) => write!(f, "B8 pooling: {problem}"),
            Self::Picture(problem) => write!(f, "picture for the picture model: {problem}"),
            Self::Speech(problem) => write!(f, "speech model: {problem}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::TokenizerIo(error) => Some(error),
            Self::TokenizerJson(error) => Some(error),
            Self::TextUtf8(error) => Some(error),
            _ => None,
        }
    }
}

/// Mean-pool one row of contiguous token vectors with a binary attention mask.
pub fn pool(hidden: &[f32], mask: &[i64]) -> Result<[f32; DIMENSIONS], Error> {
    if mask.len() > MAX_TOKENS || hidden.len() != mask.len() * DIMENSIONS {
        return Err(Error::Tensor(
            "expected up to 512 rows of 384 values, one per mask entry",
        ));
    }
    let mut mean = [0.0_f64; DIMENSIONS];
    let mut count = 0_u32;
    let include_padding = plant("embed-pools-padding");
    let accept_nonbinary = plant("embed-pools-nonbinary");
    for (row, &weight) in hidden.as_chunks::<DIMENSIONS>().0.iter().zip(mask) {
        match weight {
            0 if !include_padding => continue,
            0 | 1 => {}
            _ if accept_nonbinary => {}
            _ => return Err(Error::Tensor("attention mask must contain only 0 and 1")),
        }
        count += 1;
        for (sum, &value) in mean.iter_mut().zip(row) {
            *sum += f64::from(value);
        }
    }
    if count == 0 {
        return Err(Error::Tensor("attention mask selects no tokens"));
    }
    for value in &mut mean {
        *value /= f64::from(count);
    }
    let length = mean.iter().map(|value| value * value).sum::<f64>().sqrt();
    if !length.is_finite() || length == 0.0 {
        return Err(Error::Tensor(
            "pooled vector must have finite, nonzero length",
        ));
    }
    Ok(mean.map(|value| (value / length) as f32))
}

fn plant(name: &str) -> bool {
    #[cfg(feature = "planted")]
    {
        std::env::var("JSR_PLANT").ok().as_deref() == Some(name)
    }
    #[cfg(not(feature = "planted"))]
    {
        let _ = name;
        false
    }
}
