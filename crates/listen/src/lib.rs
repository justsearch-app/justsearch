//! Recordings found by what was said in them: sound from files, which minutes are heard, the
//! model program that turns a minute into words, and what of its answer is believed. No index
//! and no record is read here.
#![forbid(unsafe_code)]

mod decoder;
mod packed;
mod runner;
mod sound;
pub mod wav;
pub use decoder::available;
pub use runner::{ANSWER_SECONDS, Failure, Runner, Word};
pub use sound::{MAX_DECODED_BYTES, NAMES, Piece, Sound, answer, is_beyond, is_sound, unread};

/// Samples of one second of sound.
pub const RATE: u32 = 16_000;
/// Samples of one minute, the piece asked about at once.
pub const MINUTE: usize = 60 * RATE as usize;

/// One file of the model, by its place in the model's folder.
#[derive(Clone, Copy, Debug)]
pub struct File {
    pub path: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// Granite Speech 5.0 470M TurboCTC (IBM, Apache 2.0) in eight-bit numbers: the network and its
/// tokenizer.
pub const FILES: [File; 2] = [
    File {
        path: "model.int8.onnx",
        size: 552_434_296,
        sha256: "3db95700883af468c8b78c09131ede9302b273e8388c1467a778a02f1d00c632",
    },
    File {
        path: "tokenizer.json",
        size: 1_699_784,
        sha256: "a1c3ca763ce0690faf0df3456365358547acfdf766122c9e4a69be8e8708042e",
    },
];

/// The program's name for its work: the files above and the steps around them.
pub const MAKER: &str = "granite-speech-5-int8;model=3db95700883af468c8b78c09131ede9302b273e8388c1467a778a02f1d00c632;tokenizer=a1c3ca763ce0690faf0df3456365358547acfdf766122c9e4a69be8e8708042e;listen=1";

/// Recordings up to this many minutes are heard whole, and at least as many of a longer one.
pub const WHOLE: u32 = 5;
/// Of longer ones the first minute and then one of this many.
const EACH: u32 = 5;
/// The most minutes heard of one recording: one of 2 hours. On one slow core they take over four
/// minutes, and listening has five in a background run of a quarter of an hour: the window goes
/// on reading only after a run that finished something.
pub const MOST: u32 = 24;

/// The next minute to hear. `heard` are those already tried, `end` the first minute after the
/// recording, once one was tried that is not there.
pub fn next_minute(heard: impl Fn(u32) -> bool, end: Option<u32>) -> Option<u32> {
    let end = end.unwrap_or(u32::MAX);
    let last = (EACH * MOST).min(end);
    let next = |first: u32| {
        (first..last)
            .step_by(EACH as usize)
            .find(|&minute| !heard(minute))
    };
    next(0).or_else(|| {
        // Short of `WHOLE`, the minutes farthest from those heard come first.
        let count = (0..last).filter(|&minute| heard(minute)).count();
        (count < WHOLE as usize)
            .then(|| [2, 4, 1, 3].into_iter().find_map(next))
            .flatten()
    })
}

/// The loudest tenth of a second of a silent minute, as the root mean square of samples of up
/// to 32,768: 70 decibels below the loudest. A guess on the side of asking the model: from true
/// silence it once made "C. C.".
const SILENT: f64 = 10.0;

pub fn silent(samples: &[i16]) -> bool {
    !plant("listen-to-silence")
        && samples.chunks(RATE as usize / 10).all(|part| {
            let sum: f64 = part.iter().map(|&v| f64::from(v) * f64::from(v)).sum();
            (sum / part.len() as f64).sqrt() < SILENT
        })
}

/// Different words a minute must have. Clapping and closing music gave "Il.", "I." or "."
/// (12 of 1,703 minutes); a real minute never had fewer than "thank you very much".
const FEWEST: usize = 3;

/// Whether these are words somebody said, or the model's guess at a noise.
pub fn said(words: &[Word]) -> bool {
    let different: std::collections::BTreeSet<_> = words
        .iter()
        .filter(|word| word.text.chars().filter(|c| c.is_alphabetic()).count() >= 2)
        .map(|word| word.text.to_lowercase())
        .collect();
    different.len() >= FEWEST || plant("listen-keeps-guesses")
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
    use std::collections::BTreeSet;

    /// The minutes heard of a recording with this many, in their order.
    fn order(minutes: u32) -> Vec<u32> {
        let (mut heard, mut order, mut end) = (BTreeSet::new(), Vec::new(), None);
        while let Some(minute) = next_minute(|m| heard.contains(&m), end) {
            assert!(heard.insert(minute), "never twice");
            if minute < minutes {
                order.push(minute);
            } else {
                end = Some(minute.min(end.unwrap_or(minute)));
            }
        }
        order
    }

    #[test]
    fn short_recordings_are_heard_whole_and_long_ones_in_even_parts() {
        assert_eq!(order(0), []);
        assert_eq!(order(1), [0]);
        assert_eq!(order(5), [0, 2, 4, 1, 3]);
        assert_eq!(order(8), [0, 5, 2, 7, 4]);
        assert_eq!(order(21), [0, 5, 10, 15, 20]);
        assert_eq!(order(60).len(), 12);
        assert_eq!(order(10_000).len(), MOST as usize);
        assert_eq!(order(10_000).last(), Some(&115));
    }

    #[test]
    fn silence_is_known_and_a_quiet_voice_is_none() {
        assert!(silent(&[]));
        assert!(silent(&vec![0; MINUTE]));
        assert!(silent(&[9, -9].repeat(9_000)));
        let mut minute = vec![0; MINUTE];
        for (n, v) in minute[500_000..505_000].iter_mut().enumerate() {
            *v = if n % 40 < 20 { 40 } else { -40 };
        }
        assert!(!silent(&minute));
    }

    #[test]
    fn a_guess_at_a_noise_is_not_kept() {
        let said = |text: &str| {
            let word = |text: &str| Word {
                start: 0,
                text: text.into(),
            };
            said(&text.split(' ').map(word).collect::<Vec<_>>())
        };
        for guess in [
            "C. C.",
            "Il.",
            ".",
            "Il. il. Il. Il.",
            "I. a b c d",
            "Okay.",
        ] {
            assert!(!said(guess), "{guess}");
        }
        assert!(said("Thank you very much."));
        assert!(said("Bin gleich da"));
    }
}
