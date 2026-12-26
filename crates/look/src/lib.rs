//! Pictures found by what they show: the model program that turns a picture or a question into a
//! direction, and how alike two of them are. No file, index or picture format is read here.
#![forbid(unsafe_code)]

mod runner;
pub use runner::{ANSWER_SECONDS, Failure, Passage, Runner};

/// Numbers of one direction.
pub const DIMENSIONS: usize = 256;
/// Pixels of the largest picture the model program takes.
pub const MAX_PIXELS: u64 = 1_000_000;
/// The longest question.
pub const MAX_QUESTION_BYTES: usize = 1024;
/// Pictures in one request.
pub const MAX_BATCH: usize = 8;

/// One file of the model, by its place in the model's folder.
#[derive(Clone, Copy, Debug)]
pub struct File {
    pub path: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// EmbeddingGemma 2 (Google, 6 October 2026, Apache 2.0) in four-bit numbers: the text network and
/// its weights, the picture network and its weights, the tokenizer.
pub const FILES: [File; 5] = [
    File {
        path: "onnx/model_q4.onnx",
        size: 490_742,
        sha256: "f9eeba97acddf139b8ee2ddf04bc30dceafa88de93fadf74d7644e0d61a477a9",
    },
    File {
        path: "onnx/model_q4.onnx_data",
        size: 174_028_800,
        sha256: "c3975f2d1ab7a1878ae31a7d7a9b7804a827aff3800b60dfceafce21cac3df49",
    },
    File {
        path: "onnx/vision_encoder_q4.onnx",
        size: 159_400,
        sha256: "7ea284226d4938f0ad921ab091f1d80a9ca699aa802984ef5cd5eec4f4761d96",
    },
    File {
        path: "onnx/vision_encoder_q4.onnx_data",
        size: 108_957_696,
        sha256: "0a9d6c927334f152a33dd90874f65d6ea5228999abe6a450d3f7813677fa704c",
    },
    File {
        path: "tokenizer.json",
        size: 32_170_510,
        sha256: "4d777ef5bdc1aa36227abdfb77c3e49e7b9c892d16e1b6bda41c393504828be4",
    },
];

/// The program's name for its work: the files above, the steps around them and the tokens for a
/// picture. Directions of different makers are never compared.
pub const MAKER: &str = "embeddinggemma-2-q4;model=4492ad07f18f258cb1ab1c02509ee05c7851b0ebc856cc7f2d579ef17be7a84d;tokenizer=4d777ef5bdc1aa36227abdfb77c3e49e7b9c892d16e1b6bda41c393504828be4;embed=1;setting-tokens=3730";

/// A direction in small numbers, as it is kept: the largest becomes 127.
pub fn small(direction: &[f32; DIMENSIONS]) -> Option<[u8; DIMENSIONS]> {
    let most = direction.iter().fold(0f32, |most, v| most.max(v.abs()));
    if !most.is_finite() || most == 0.0 || direction.iter().any(|v| !v.is_finite()) {
        return None;
    }
    Some(direction.map(|v| ((v / most * 127.0).round() as i8).cast_unsigned()))
}

/// How alike a question and a kept picture are, from -1 to 1. None for a direction of another width.
pub fn alike(question: &[f32; DIMENSIONS], kept: &[u8]) -> Option<f32> {
    let kept: &[u8; DIMENSIONS] = kept.try_into().ok()?;
    let (mut product, mut own, mut length) = (0f32, 0f32, 0f32);
    for (&q, &v) in question.iter().zip(kept) {
        let v = f32::from(v.cast_signed());
        product += q * v;
        own += q * q;
        length += v * v;
    }
    let both = (own * length).sqrt();
    (both > 0.0 && both.is_finite()).then(|| product / both)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_numbers_keep_the_angle() {
        let mut one = [0f32; DIMENSIONS];
        let mut other = [0f32; DIMENSIONS];
        for n in 0..DIMENSIONS {
            one[n] = (n as f32 * 0.7).sin();
            other[n] = (n as f32 * 0.7 + 0.4).sin();
        }
        let exact = |a: &[f32; DIMENSIONS], b: &[f32; DIMENSIONS]| {
            let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
            dot(a, b) / (dot(a, a) * dot(b, b)).sqrt()
        };
        for (a, b) in [(&one, &other), (&one, &one), (&other, &one)] {
            let kept = small(b).unwrap();
            assert!((alike(a, &kept).unwrap() - exact(a, b)).abs() < 0.005);
        }
        // The length of a direction says nothing.
        assert_eq!(small(&one), small(&one.map(|v| v * 9.0)));
        assert_eq!(small(&[0.0; DIMENSIONS]), None);
        assert_eq!(small(&[f32::NAN; DIMENSIONS]), None);
        assert_eq!(alike(&one, &[1; 12]), None);
        assert_eq!(alike(&one, &[0; DIMENSIONS]), None);
    }
}
