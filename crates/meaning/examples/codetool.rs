//! Line-oriented access to the meaning code for independent checks.

use jsr_meaning::DIMENSIONS;
use jsr_meaning::code::{self, B8_CENTRE_BYTES, B8_ROTATION_BYTES, CODE_BYTES, Constants};
use std::error::Error;
use std::ffi::OsStr;
use std::fs::File;
use std::hint::black_box;
use std::io::{self, BufRead, Read, Write};
use std::time::Instant;

fn read_constant(path: &OsStr, length: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(length + 1);
    File::open(path)?
        .take((length + 1) as u64)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn constants() -> Result<Constants, Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => Ok(Constants::from_le_bytes(
            B8_CENTRE_BYTES,
            B8_ROTATION_BYTES,
        )?),
        [option, centre, rotation] if option == "--constants" => {
            let centre = read_constant(centre, B8_CENTRE_BYTES.len())?;
            let rotation = read_constant(rotation, B8_ROTATION_BYTES.len())?;
            Ok(Constants::from_le_bytes(&centre, &rotation)?)
        }
        _ => Err("usage: codetool [--constants <centre file> <rotation file>]".into()),
    }
}

fn unhex<const N: usize>(text: &str) -> Result<[u8; N], &'static str> {
    if text.len() != N * 2 {
        return Err("wrong hexadecimal field length");
    }
    let mut decoded = [0; N];
    for (output, &[high, low]) in decoded.iter_mut().zip(text.as_bytes().as_chunks::<2>().0) {
        let high = char::from(high).to_digit(16).ok_or("invalid hex digit")?;
        let low = char::from(low).to_digit(16).ok_or("invalid hex digit")?;
        *output = (high * 16 + low) as u8;
    }
    Ok(decoded)
}

fn hex_digit(value: u8) -> char {
    char::from(b"0123456789abcdef"[usize::from(value)])
}

fn hex(bytes: impl IntoIterator<Item = u8>) -> String {
    bytes
        .into_iter()
        .flat_map(|byte| [hex_digit(byte >> 4), hex_digit(byte & 15)])
        .collect()
}

fn vector(text: &str) -> Result<[f32; DIMENSIONS], &'static str> {
    let bytes = unhex::<{ DIMENSIONS * 4 }>(text)?;
    let values = bytes.as_chunks::<4>().0;
    Ok(std::array::from_fn(|i| f32::from_le_bytes(values[i])))
}

fn answer(line: &[u8], constants: &Constants) -> Result<String, Box<dyn Error>> {
    let mut fields = std::str::from_utf8(line)?.split_ascii_whitespace();
    match (fields.next(), fields.next(), fields.next(), fields.next()) {
        (Some("code"), Some(input), None, None) => Ok(format!(
            "code {}",
            hex(code::encode(&vector(input)?, constants)?)
        )),
        (Some("question"), Some(input), None, None) => {
            let question = code::question(&vector(input)?, constants)?;
            let coefficients = hex(question
                .coefficients()
                .into_iter()
                .flat_map(f64::to_le_bytes));
            let levels: String = question.levels().iter().copied().map(hex_digit).collect();
            Ok(format!("question {coefficients} {levels}"))
        }
        (Some("estimate"), Some(input), Some(bytes), None) => {
            let input = vector(input)?;
            let bytes = unhex::<CODE_BYTES>(bytes)?;
            let question = code::question(&input, constants)?;
            Ok(match code::estimate(&question, &bytes, constants) {
                Ok(value) => format!("estimate {:016x}", value.to_bits()),
                Err(error) => format!("damage {error}"),
            })
        }
        (Some("time"), Some(n), None, None) => {
            let n: usize = n.parse()?;
            let mut vector = [0.0; DIMENSIONS];
            vector[0] = 1.0;
            let start = Instant::now();
            for _ in 0..n {
                black_box(code::encode(black_box(&vector), constants)?);
            }
            Ok(format!("time {n} codes {}", start.elapsed().as_nanos()))
        }
        _ => Err("unknown command or wrong number of fields".into()),
    }
}

fn main() -> io::Result<()> {
    let mut output = io::stdout().lock();
    let constants = match constants() {
        Ok(constants) => constants,
        Err(error) => {
            writeln!(output, "refused {error}")?;
            return output.flush();
        }
    };
    let mut input = io::stdin().lock();
    let mut line = Vec::new();
    while input.read_until(b'\n', &mut line)? != 0 {
        match answer(&line, &constants) {
            Ok(reply) => writeln!(output, "{reply}")?,
            Err(error) => writeln!(output, "refused {error}")?,
        }
        output.flush()?;
        line.clear();
    }
    Ok(())
}
