//! The binary64 arithmetic and byte layout of the searched passage code.

use crate::{DIMENSIONS, GROUP_SIZE, Hash};
use jsr_record::{Damage, checksum};
use std::{fmt, sync::LazyLock};

const BIT_BYTES: usize = DIMENSIONS / 8;
const BIT_WORDS: usize = BIT_BYTES / 8;
const ROTATION_LEN: usize = DIMENSIONS * DIMENSIONS;
pub const CODE_BYTES: usize = BIT_BYTES + 8 + 8 + 2;

pub static B8_CENTRE_BYTES: &[u8; DIMENSIONS * 8] = include_bytes!("../constants/b8-centre.f64");
pub static B8_ROTATION_BYTES: &[u8; ROTATION_LEN * 8] =
    include_bytes!("../constants/b8-rotation.f64");
pub const B8_CENTRE_SHA256: &str =
    "8e2136f1ccd1b0ed952b58d952ff45915a843a96e061560a0bc53c257887cecb";
pub const B8_ROTATION_SHA256: &str =
    "234764305b7970d05b4aa424e1ac755c372ce8b7157bf1b7901d20e89f9cdf3f";

pub(crate) fn b8() -> Result<&'static Constants, Damage> {
    static B8: LazyLock<Result<Constants, InvalidInput>> =
        LazyLock::new(|| Constants::decode(B8_CENTRE_BYTES, B8_ROTATION_BYTES, Rotation::File));
    B8.as_ref().map_err(|e| Damage(e.0))
}

pub fn group_value(key: &[u8], vectors: &[[f32; DIMENSIONS]]) -> Result<Vec<u8>, Damage> {
    let mut value = Vec::with_capacity(32 + vectors.len() * CODE_BYTES);
    value.extend(checksum(key));
    let constants = b8()?;
    for vector in vectors {
        value.extend(encode(vector, constants).map_err(|e| Damage(e.0))?);
    }
    Ok(value)
}

pub fn split_group(value: &[u8]) -> Result<(&Hash, &[[u8; CODE_BYTES]]), Damage> {
    let (record, bytes) = value
        .split_first_chunk::<32>()
        .ok_or(Damage("code row is missing its record hash"))?;
    let (codes, rest) = bytes.as_chunks::<CODE_BYTES>();
    if !rest.is_empty() || !(1..=GROUP_SIZE).contains(&codes.len()) {
        return Err(Damage("code row has an invalid passage count"));
    }
    Ok((record, codes))
}

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidInput(&'static str);

impl fmt::Display for InvalidInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for InvalidInput {}

/// A centre and a row-major rotation, validated once for any number of vectors.
pub struct Constants {
    centre: [f64; DIMENSIONS],
    rotation: Rotation,
}

// Read bundled coefficients in place without alignment assumptions.
enum Rotation {
    File(&'static [[u8; 8]]),
    Values(Box<[f64]>),
}

impl Constants {
    pub fn new(centre: [f64; DIMENSIONS], rotation: Box<[f64]>) -> Result<Self, InvalidInput> {
        if rotation.len() != ROTATION_LEN {
            return Err(InvalidInput("rotation must have 384 rows of 384 numbers"));
        }
        Self::checked(centre, Rotation::Values(rotation))
    }
    fn checked(centre: [f64; DIMENSIONS], rotation: Rotation) -> Result<Self, InvalidInput> {
        if !centre.iter().copied().all(admitted) {
            return Err(InvalidInput(
                "centre numbers must be finite and between -1024 and 1024",
            ));
        }
        let valid = match &rotation {
            Rotation::File(bytes) => bytes.iter().copied().map(f64::from_le_bytes).all(admitted),
            Rotation::Values(values) => values.iter().copied().all(admitted),
        };
        if !valid {
            return Err(InvalidInput(
                "rotation numbers must be finite and between -1024 and 1024",
            ));
        }
        Ok(Self { centre, rotation })
    }

    /// Decode the constants' little-endian binary64 files.
    pub fn from_le_bytes(centre: &[u8], rotation: &[u8]) -> Result<Self, InvalidInput> {
        Self::decode(centre, rotation, |bytes| {
            Rotation::Values(bytes.iter().copied().map(f64::from_le_bytes).collect())
        })
    }
    fn decode<'a>(
        centre: &[u8],
        rotation: &'a [u8],
        load: impl FnOnce(&'a [[u8; 8]]) -> Rotation,
    ) -> Result<Self, InvalidInput> {
        if centre.len() != DIMENSIONS * 8 {
            return Err(InvalidInput("centre must have 3,072 bytes"));
        }
        let centre = centre.as_chunks::<8>().0;
        let (rotation, remainder) = rotation.as_chunks::<8>();
        if rotation.len() != ROTATION_LEN || !remainder.is_empty() {
            return Err(InvalidInput("rotation must have 1,179,648 bytes"));
        }
        Self::checked(
            std::array::from_fn(|i| f64::from_le_bytes(centre[i])),
            load(rotation),
        )
    }
}

/// The coefficients and quantized levels of a question, with its bit planes ready for scoring.
pub struct Question {
    coefficients: [f64; 4],
    levels: [u8; DIMENSIONS],
    planes: [[u64; BIT_WORDS]; 4],
}

impl Question {
    /// `qc`, `alpha`, `beta`, `gamma`, in that order.
    pub fn coefficients(&self) -> [f64; 4] {
        self.coefficients
    }

    pub fn levels(&self) -> &[u8; DIMENSIONS] {
        &self.levels
    }
}

fn admitted(value: f64) -> bool {
    (-1024.0..=1024.0).contains(&value)
}

fn difference(
    vector: &[f32; DIMENSIONS],
    centre: &[f64; DIMENSIONS],
) -> Result<[f64; DIMENSIONS], InvalidInput> {
    let mut result = [0.0; DIMENSIONS];
    for ((out, &value), &centre) in result.iter_mut().zip(vector).zip(centre) {
        let value = f64::from(value);
        if !admitted(value) {
            return Err(InvalidInput(
                "vector numbers must be finite and between -1024 and 1024",
            ));
        }
        *out = value - centre;
    }
    Ok(result)
}

fn project(values: &[f64; DIMENSIONS], rotation: &Rotation) -> [f64; DIMENSIONS] {
    match rotation {
        Rotation::File(bytes) => multiply(values, bytes, f64::from_le_bytes),
        Rotation::Values(values_in) => multiply(values, values_in, std::convert::identity),
    }
}
fn multiply<T: Copy>(
    values: &[f64; DIMENSIONS],
    rotation: &[T],
    decode: impl Fn(T) -> f64,
) -> [f64; DIMENSIONS] {
    let mut projected = [0.0; DIMENSIONS];
    let rows = rotation.as_chunks::<DIMENSIONS>().0;
    #[cfg(all(test, feature = "planted"))]
    let fused = crate::plant("code-fused");
    // The coefficients are stored in rows. Walk each row contiguously, while
    // each separate column still sums in increasing row order without fusion.
    for (&value, row) in values.iter().zip(rows) {
        for (result, &coefficient) in projected.iter_mut().zip(row) {
            #[cfg(all(test, feature = "planted"))]
            if fused {
                *result = value.mul_add(decode(coefficient), *result);
                continue;
            }
            let product = value * decode(coefficient);
            *result += product;
        }
    }
    projected
}

fn abs(value: f64) -> f64 {
    f64::from_bits(value.to_bits() & (u64::MAX >> 1))
}

fn extrema(values: &[f64]) -> (f64, f64) {
    let mut low = values[0];
    let mut high = low;
    for &value in &values[1..] {
        if value < low {
            low = value;
        }
        if value > high {
            high = value;
        }
    }
    (low, high)
}

/// Make a passage's 66-byte code.
pub fn encode(
    vector: &[f32; DIMENSIONS],
    constants: &Constants,
) -> Result<[u8; CODE_BYTES], InvalidInput> {
    let mut unit = difference(vector, &constants.centre)?;
    let mut squared_radius = 0.0;
    for &value in &unit {
        squared_radius += value * value;
    }
    let radius = squared_radius.sqrt();
    if radius == 0.0 {
        unit.fill(0.0);
    } else {
        for value in &mut unit {
            *value /= radius;
        }
    }

    let projected = project(&unit, &constants.rotation);
    let mut code = [0; CODE_BYTES];
    let mut count = 0u16;
    let mut magnitude = 0.0;
    let inclusive = cfg!(all(test, feature = "planted")) && crate::plant("code-sign-inclusive");
    for (j, value) in projected.into_iter().enumerate() {
        let positive = if inclusive { value >= 0.0 } else { value > 0.0 };
        if positive {
            code[j / 8] |= 1 << (j % 8);
            count += 1;
        }
        magnitude += abs(value);
    }
    let scale = magnitude / (DIMENSIONS as f64).sqrt();
    let a = if scale != 0.0 {
        radius / scale
    } else if cfg!(all(test, feature = "planted")) && crate::plant("code-scale-radius") {
        radius
    } else {
        0.0
    };

    let mut s = 0.0;
    let falling = cfg!(all(test, feature = "planted")) && crate::plant("code-sum-falling");
    for i in 0..DIMENSIONS {
        let i = if falling { DIMENSIONS - 1 - i } else { i };
        s += f64::from(vector[i]) * constants.centre[i];
    }
    if cfg!(all(test, feature = "planted")) && crate::plant("code-count-off") {
        count += 1;
    }
    code[BIT_BYTES..BIT_BYTES + 8].copy_from_slice(&s.to_le_bytes());
    code[BIT_BYTES + 8..BIT_BYTES + 16].copy_from_slice(&a.to_le_bytes());
    code[BIT_BYTES + 16..].copy_from_slice(&count.to_le_bytes());
    Ok(code)
}

/// Prepare one question for scoring any number of passage codes.
pub fn question(
    vector: &[f32; DIMENSIONS],
    constants: &Constants,
) -> Result<Question, InvalidInput> {
    let difference = difference(vector, &constants.centre)?;
    let mut qc = 0.0;
    for (&centre, &value) in constants.centre.iter().zip(&difference) {
        qc += centre * value;
    }
    let projected = project(&difference, &constants.rotation);
    let (low, high) = extrema(&projected);
    let step = (high - low) / 15.0;
    let mut levels = [0; DIMENSIONS];
    let mut planes = [[0; BIT_WORDS]; 4];
    let mut sum = 0.0;
    for (j, value) in projected.into_iter().enumerate() {
        sum += value;
        if step != 0.0 {
            let level = ((value - low) / step + 0.5).floor().clamp(0.0, 15.0) as u8;
            levels[j] = level;
            for (bit, plane) in planes.iter_mut().enumerate() {
                plane[j / 64] |= u64::from((level >> bit) & 1) << (j % 64);
            }
        }
    }
    let root = (DIMENSIONS as f64).sqrt();
    Ok(Question {
        coefficients: [qc, (2.0 * low) / root, (2.0 * step) / root, sum / root],
        levels,
        planes,
    })
}

/// Score a code using a question prepared with the same constants.
pub fn estimate(
    question: &Question,
    code: &[u8; CODE_BYTES],
    _: &Constants,
) -> Result<f64, Damage> {
    let (words, count_bytes) = code.as_chunks::<8>();
    let s = f64::from_le_bytes(words[BIT_WORDS]);
    let a = f64::from_le_bytes(words[BIT_WORDS + 1]);
    if !s.is_finite() || !a.is_finite() {
        return Err(Damage("non-finite code scalar or factor"));
    }
    let count = u32::from(u16::from_le_bytes([count_bytes[0], count_bytes[1]]));
    let mut ones = 0;
    let mut weight = 0;
    for (word, &bytes) in words[..BIT_WORDS].iter().enumerate() {
        let bits = u64::from_le_bytes(bytes);
        ones += bits.count_ones();
        for (bit, plane) in question.planes.iter().enumerate() {
            if cfg!(all(test, feature = "planted"))
                && bit == 3
                && crate::plant("code-plane-dropped")
            {
                continue;
            }
            weight += (bits & plane[word]).count_ones() << bit;
        }
    }
    if count != ones {
        return Err(Damage("code count disagrees with its sign bits"));
    }
    let [qc, alpha, beta, gamma] = question.coefficients;
    let score = (s + qc) + a * ((alpha * f64::from(count) + beta * f64::from(weight)) - gamma);
    if !score.is_finite() {
        return Err(Damage("non-finite estimate"));
    }
    Ok(score)
}

#[cfg(test)]
#[path = "../tests/code/mod.rs"]
mod tests;
