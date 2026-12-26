use std::{
    error::Error,
    fmt::Write as _,
    fs::File,
    io::{self, BufRead, BufWriter, Write as _},
    str,
};

use jsr_embed::{DIMENSIONS, Tokenizer, pool};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Request {
    Tokens(Vec<String>),
    Pool { mask: Vec<Vec<i64>>, hidden: String },
}

fn pool_batch(mask: &[Vec<i64>], hidden: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let width = mask.first().map_or(0, Vec::len);
    if mask.iter().any(|row| row.len() != width) {
        return Err("mask must be rectangular".into());
    }
    let row_len = width
        .checked_mul(DIMENSIONS * 8)
        .ok_or("hidden row is too long")?;
    if row_len.checked_mul(mask.len()) != Some(hidden.len())
        || !hidden.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("hidden data must be binary32 hex with one vector per mask entry".into());
    }
    let mut vectors = Vec::with_capacity(mask.len());
    for (index, weights) in mask.iter().enumerate() {
        let start = index * row_len;
        let mut values = Vec::with_capacity(width * DIMENSIONS);
        for word in hidden.as_bytes()[start..start + row_len].as_chunks::<8>().0 {
            let mut bytes = [0; 4];
            for (byte, pair) in bytes.iter_mut().zip(word.as_chunks::<2>().0) {
                *byte = u8::from_str_radix(str::from_utf8(pair)?, 16)?;
            }
            values.push(f32::from_le_bytes(bytes));
        }
        let mut vector = String::with_capacity(DIMENSIONS * 8);
        for value in pool(&values, weights)? {
            for byte in value.to_le_bytes() {
                write!(vector, "{byte:02x}")?;
            }
        }
        vectors.push(vector);
    }
    Ok(vectors)
}

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("usage: k2 TOKENIZER_JSON")?;
    let tokenizer = Tokenizer::from_reader(File::open(path)?)?;
    let mut output = BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        match serde_json::from_str(&line?)? {
            Request::Tokens(texts) => {
                let mut reply = Vec::with_capacity(texts.len());
                for text in texts {
                    let tokens = tokenizer.encode(text.as_bytes())?;
                    reply.push(json!({"ids": tokens.ids, "count": tokens.count}));
                }
                serde_json::to_writer(&mut output, &reply)?;
            }
            Request::Pool { mask, hidden } => {
                serde_json::to_writer(&mut output, &pool_batch(&mask, &hidden)?)?;
            }
        }
        writeln!(output)?;
        output.flush()?;
    }
    Ok(())
}
