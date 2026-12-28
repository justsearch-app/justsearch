//! The admission probes use the ordinary model protocol and the same runtime pins as meaning.
use super::{Entry, Mine, open_regular, shown};
use jsr_engine::{MeaningOptions, Options, plant};
use jsr_look::Passage;
use jsr_meaning::{ADMITTED_LIBRARIES, DIMENSIONS};
use jsr_scans::runner::{PageResult, Runner};
use sha2::{Digest, Sha256};
use std::{
    io::{self, Read},
    path::Path,
    time::{Duration, Instant},
};

const SENTENCE: &str = "The railway bridge reopened after the winter repairs.";
const VECTOR: &[u8; DIMENSIONS * 4] = include_bytes!("railway-bridge.f32le");
const MIN_COSINE: f64 = 0.99999;
/// The same sentence as a question and the picture below, as the picture model has them.
const LOOK: &[u8; 2 * jsr_look::DIMENSIONS * 4] = include_bytes!("look.f32le");
/// Processors round the four-bit numbers differently.
const MIN_LOOK_COSINE: f32 = 0.99;
/// `SENTENCE` spoken by the free Flite voice "kal16": 16,000 bytes a second, silence is 128.
const SPOKEN: &[u8; 45_065] = include_bytes!("railway-bridge.u8");
const ARCHIVE: &[u8; 300 * 112] = include_bytes!("archive.gray");
const OCR_DEADLINE: Duration = Duration::from_secs(60);
pub(super) const RUNTIME: &str = if cfg!(windows) {
    "onnxruntime.dll"
} else {
    "libonnxruntime.so.1.31.1"
};
const MAX_RUNTIME_BYTES: u64 = 512_000_000;

pub(super) fn run(mine: &Mine, entry: &Entry, folder: &Path) -> Result<(), String> {
    match entry.name.as_str() {
        super::MEANING_ENTRY => meaning(mine, folder),
        super::READER_ENTRY => recognition(mine, folder),
        super::LOOK_ENTRY => looks(mine, folder),
        super::LISTEN_ENTRY => listens(mine, folder),
        #[cfg(not(windows))]
        language => {
            let language = independent(language);
            jsr_scans::cheap::probe_language(folder, language, include_bytes!("language.png"))
        }
        #[cfg(windows)]
        _ => Err("no model probe for this entry".into()),
    }
}

// Some packs request another pack implicitly. Never admit one on the other's answer.
#[cfg(not(windows))]
pub(super) fn independent(language: &str) -> &str {
    match language {
        "aze" => "aze+~aze_cyrl",
        "aze_cyrl" => "aze_cyrl+~aze",
        "uzb" => "uzb+~uzb_cyrl",
        "uzb_cyrl" => "uzb_cyrl+~uzb",
        name => name,
    }
}

pub(super) fn admitted_runtime(path: &Path) -> Result<(), String> {
    let file = open_regular(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let read = io::copy(&mut file.take(MAX_RUNTIME_BYTES + 1), &mut hash)
        .map_err(|e| format!("runtime {}: {e}", shown(path)))?;
    if read <= MAX_RUNTIME_BYTES && ADMITTED_LIBRARIES.contains(&hash.finalize().into()) {
        Ok(())
    } else {
        Err(format!("runtime {}: SHA-256 not admitted", shown(path)))
    }
}

fn meaning(mine: &Mine, folder: &Path) -> Result<(), String> {
    let runtime = mine.programs().join(RUNTIME);
    admitted_runtime(&runtime)?;
    let mut session = MeaningOptions {
        model: Some(folder.to_owned()),
        runtime: Some(runtime),
        runner: Some(mine.program("jsr-embed")),
        threads: 1,
    }
    .model()
    .map_err(|e| e.reason(false))?
    .session(1);
    let answer = session.question(SENTENCE);
    session.close();
    let diagnostics = session.take_diagnostics();
    let vector = answer.map_err(|e| format!("jsr-embed: {e}"))?;
    if !diagnostics.is_empty() {
        return Err(diagnostics.join("; "));
    }
    require_cosine(&vector.numbers)
}

fn looks(mine: &Mine, folder: &Path) -> Result<(), String> {
    let runtime = mine.programs().join(RUNTIME);
    admitted_runtime(&runtime)?;
    let options = jsr_engine::LookOptions {
        model: folder.to_owned(),
        runtime,
        runner: mine.program("jsr-embed"),
        threads: 1,
    };
    let rgb: Vec<u8> = ARCHIVE.iter().flat_map(|&v| [v; 3]).collect();
    let mut runner = options.start().map_err(|e| e.to_string())?;
    let end = Instant::now() + OCR_DEADLINE;
    runner
        .ready(end, ADMITTED_LIBRARIES)
        .map_err(|e| e.to_string())?;
    let rows = runner
        .ask(
            &[
                Passage::Question(SENTENCE),
                Passage::Picture(300, 112, &rgb),
            ],
            end,
        )
        .map_err(|e| e.to_string())?;
    require_looks(&rows)
}

fn listens(mine: &Mine, folder: &Path) -> Result<(), String> {
    let runtime = mine.programs().join(RUNTIME);
    admitted_runtime(&runtime)?;
    let options = jsr_engine::ListenOptions {
        model: folder.to_owned(),
        runtime,
        runner: mine.program("jsr-embed"),
        threads: 1,
    };
    let samples: Vec<i16> = SPOKEN.iter().map(|&v| (i16::from(v) - 128) * 256).collect();
    let mut runner = options.start().map_err(|e| e.to_string())?;
    let end = Instant::now() + OCR_DEADLINE;
    runner
        .ready(end, ADMITTED_LIBRARIES)
        .map_err(|e| e.to_string())?;
    let words = runner.ask(&samples, end).map_err(|e| e.to_string())?;
    require_sentence(words.iter().map(|word| word.text.as_str()))
}

fn require_sentence<'a>(words: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let heard = words.collect::<Vec<_>>().join(" ");
    if heard.eq_ignore_ascii_case(SENTENCE) || plant("models-listen-probe-any-answer") {
        Ok(())
    } else {
        Err("jsr-embed listen: the probe heard other words".into())
    }
}

fn require_looks(rows: &[[f32; jsr_look::DIMENSIONS]]) -> Result<(), String> {
    let known = LOOK.as_chunks::<4>().0.chunks(jsr_look::DIMENSIONS);
    let alike = rows.iter().zip(known).filter(|(row, known)| {
        let cosine: f32 = row
            .iter()
            .zip(*known)
            .map(|(v, k)| v * f32::from_le_bytes(*k))
            .sum();
        cosine >= MIN_LOOK_COSINE || plant("models-look-probe-any-answer")
    });
    if alike.count() == 2 {
        Ok(())
    } else {
        Err("jsr-embed look: the probe answered with other numbers".into())
    }
}

pub(super) fn require_cosine(vector: &[f32; DIMENSIONS]) -> Result<(), String> {
    let (mut dot, mut left, mut right) = (0.0, 0.0, 0.0);
    for (&actual, &reference) in vector.iter().zip(VECTOR.as_chunks::<4>().0) {
        let actual = f64::from(actual);
        let reference = f64::from(f32::from_le_bytes(reference));
        dot += actual * reference;
        left += actual * actual;
        right += reference * reference;
    }
    let cosine = dot / (left * right).sqrt();
    let minimum = if plant("models-probe-low-cosine") {
        0.999
    } else {
        MIN_COSINE
    };
    if cosine.is_finite() && cosine >= minimum {
        Ok(())
    } else {
        Err(format!(
            "jsr-embed: probe cosine {cosine:.8} is below {MIN_COSINE}"
        ))
    }
}

fn recognition(mine: &Mine, folder: &Path) -> Result<(), String> {
    let runtime = mine.programs().join(RUNTIME);
    admitted_runtime(&runtime)?;
    let mut options = Options::default().scans();
    options.models = Some(folder.to_owned());
    options.runtime = Some(runtime);
    options.runner = Some(mine.program("jsr-ocr"));
    options.threads = 1;
    let command = jsr_scans::scan_model::command(&options)?;
    let mut runner = Runner::new(command, OCR_DEADLINE, options.bounds.pixels as usize)?;
    let result = runner.recognize(300, 112, ARCHIVE)?;
    let clean = runner.finish()?;
    match result {
        PageResult::Lines(lines)
            if clean
                && lines.iter().any(|line| {
                    line.text
                        .split(|ch: char| !ch.is_alphabetic())
                        .any(|word| word.eq_ignore_ascii_case("Archive"))
                }) =>
        {
            Ok(())
        }
        PageResult::Lines(_) if !clean => Err("jsr-ocr: the probe answer was not confirmed".into()),
        PageResult::Lines(_) => Err("jsr-ocr: the probe did not read Archive".into()),
        PageResult::Timeout | PageResult::Stopped => Err("jsr-ocr: probe timed out".into()),
        PageResult::Died => Err("jsr-ocr: runner died during the probe".into()),
        PageResult::Unavailable(why) => Err(format!("jsr-ocr: {why}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_near_but_different_passage_vector_is_refused() {
        let mut vector = [0.0; DIMENSIONS];
        for (value, &reference) in vector.iter_mut().zip(VECTOR.as_chunks::<4>().0) {
            *value = f32::from_le_bytes(reference);
        }
        assert!(require_cosine(&vector).is_ok());
        // A rotation of 0.01 radians produces a cosine of about 0.99995.
        vector[0] += 0.01;
        assert!(require_cosine(&vector).is_err());
    }

    #[test]
    fn the_speech_probe_wants_the_known_sentence() {
        assert_eq!(require_sentence(SENTENCE.split(' ')), Ok(()));
        let other = "The railway bridge reopened after the winter".split(' ');
        assert!(require_sentence(other).is_err());
        assert!(require_sentence(std::iter::empty()).is_err());
    }

    #[test]
    fn the_picture_probe_wants_both_known_answers() {
        let known = LOOK.as_chunks::<4>().0.chunks(jsr_look::DIMENSIONS);
        let mut rows: Vec<[f32; jsr_look::DIMENSIONS]> = known
            .map(|row| std::array::from_fn(|n| f32::from_le_bytes(row[n])))
            .collect();
        assert_eq!(require_looks(&rows), Ok(()));
        assert!(require_looks(&rows[..1]).is_err());
        rows.swap(0, 1);
        assert!(require_looks(&rows).is_err());
    }
}
