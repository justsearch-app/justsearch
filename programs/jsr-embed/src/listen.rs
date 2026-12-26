//! `jsr-embed listen`: sound as words with their times (Granite Speech 5, TurboCTC). The same
//! frames as for text; a passage is up to a minute of 16-bit samples, 16,000 a second.
use crate::{CheckedFile, Kind, MAX_THREADS, Request, hex, ready, serve, spread, watch};
use jsr_embed::listen::{MAX_SAMPLES, MAX_WORDS_BYTES, RATE, Word, Words, parts, waveform};
use jsr_model_runtime::{Model, Runtime, checked_bytes};
use serde::Deserialize;
use std::path::PathBuf;

/// The steps around the network: a change of them is a new maker.
const VERSION: &str = "1";
/// The network's one file has 552 MB.
const MAX_NETWORK_BYTES: usize = 640_000_000;

#[derive(Deserialize)]
struct Config {
    library: PathBuf,
    model: CheckedFile,
    tokenizer: CheckedFile,
    threads: u32,
}

const PASSAGE: Kind<Vec<i16>> = Kind {
    limit: MAX_SAMPLES * 2,
    passage: |bytes| match bytes.as_chunks::<2>() {
        (samples, []) => Ok(samples.iter().map(|&s| i16::from_le_bytes(s)).collect()),
        _ => Err("half a sample".into()),
    },
};

struct Listener {
    model: Model,
    words: Words,
}

impl Listener {
    fn words(&self, samples: &[i16], part: &std::ops::Range<usize>) -> Result<Vec<Word>, String> {
        let mut wave = waveform(&samples[part.clone()]);
        let (shape, answer) = self.model.run_tokens(&[1, wave.len()], &mut wave)?;
        if shape.len() != 2 || shape[0] != 1 {
            return Err(format!("unexpected network output shape {shape:?}"));
        }
        self.words.of(&answer, part).map_err(|e| e.to_string())
    }
}

fn load(config: Config) -> Result<(Listener, Vec<u8>), String> {
    let (bytes, words_hash) = checked_bytes(
        &config.tokenizer.path,
        &config.tokenizer.sha256,
        MAX_WORDS_BYTES,
    )?;
    let words = Words::from_json(&bytes)
        .map_err(|e| format!("tokenizer {}: {e}", config.tokenizer.path.display()))?;
    let (runtime, library) = Runtime::open_checked(&config.library, c"jsr-listen")?;
    let (bytes, model_hash) =
        checked_bytes(&config.model.path, &config.model.sha256, MAX_NETWORK_BYTES)?;
    // A sound of each length needs its own working memory: none is kept between runs.
    let model = runtime
        .load(&bytes, 1, 1, false)
        .map_err(|e| format!("model {}: {e}", config.model.path.display()))?;
    drop(bytes);
    let maker = format!(
        "granite-speech-5-int8;model={};tokenizer={};listen={VERSION}",
        hex(&model_hash),
        hex(&words_hash),
    );
    let ready = ready(&maker, runtime.version(), library, config.threads)?;
    Ok((Listener { model, words }, ready))
}

/// For each passage the number of its words, and each word as its beginning and end in
/// milliseconds and its letters.
fn answer(number: u64, passages: &[Vec<Word>]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(number.to_le_bytes());
    out.extend((passages.len() as u32).to_le_bytes());
    for words in passages {
        out.extend((words.len() as u32).to_le_bytes());
        for word in words {
            for samples in [word.start, word.end] {
                out.extend(((samples * 1000 / RATE) as u32).to_le_bytes());
            }
            out.extend((word.text.len() as u32).to_le_bytes());
            out.extend(word.text.as_bytes());
        }
    }
    out
}

pub fn production(config: &str) -> Result<(), String> {
    let mut loaded = None;
    let started = (|| {
        let config: Config =
            serde_json::from_str(config).map_err(|e| format!("configuration: {e}"))?;
        if !(1..=MAX_THREADS).contains(&config.threads) {
            return Err("threads must be 1 to 8".into());
        }
        let requests = watch(&PASSAGE)?;
        let workers = config.threads as usize;
        let (listener, ready) = load(config)?;
        loaded = Some((listener, workers));
        Ok((requests, ready))
    })();
    serve(started, |request: &Request<Vec<i16>>| {
        let (listener, workers) = loaded.as_ref().ok_or("no model")?;
        let all: Vec<_> = request
            .passages
            .iter()
            .enumerate()
            .flat_map(|(n, samples)| parts(samples.len()).into_iter().map(move |part| (n, part)))
            .collect();
        let heard = spread(all.len(), *workers, |at| {
            let (n, part) = &all[at];
            Ok((*n, listener.words(&request.passages[*n], part)?))
        })?;
        let mut passages = vec![Vec::new(); request.passages.len()];
        for (n, words) in heard {
            passages[n].extend(words);
        }
        Ok(answer(request.number, &passages))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passage_is_whole_samples_of_at_most_a_minute() {
        let read = PASSAGE.passage;
        assert_eq!(read(vec![1, 0, 0xff, 0xff]), Ok(vec![1, -1]));
        assert_eq!(read(Vec::new()), Ok(vec![]));
        assert!(read(vec![1, 0, 3]).is_err());
        assert_eq!(PASSAGE.limit, 1_920_000);
    }

    #[test]
    fn words_are_written_with_milliseconds() {
        let word = |start, end, text: &str| Word {
            start,
            end,
            text: text.into(),
        };
        let out = answer(7, &[vec![word(16_000, 17_280, "ü")], vec![]]);
        let mut expected = 7u64.to_le_bytes().to_vec();
        for n in [2u32, 1, 1000, 1080, 2] {
            expected.extend(n.to_le_bytes());
        }
        expected.extend("ü".as_bytes());
        expected.extend(0u32.to_le_bytes());
        assert_eq!(out, expected);
    }
}
