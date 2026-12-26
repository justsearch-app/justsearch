//! `jsr-embed look`: pictures and questions about pictures as vectors that can be compared
//! (EmbeddingGemma 2). The same frames as for text; a passage starts with its kind.
use crate::{
    CheckedFile, Kind, MAX_THREADS, Request, Row, answer, hex, ready, serve, spread, watch,
};
use jsr_embed::{
    MAX_TEXT_BYTES, MAX_TOKENIZER_BYTES, Tokenizer,
    look::{ANSWER_VALUES, MAX_PIXELS, PATCH_VALUES, PICTURE_TOKENS, TOKEN_VALUES, kept, patches},
};
use jsr_model_runtime::{Array, MAX_MODEL_BYTES, Model, Runtime, checked_bytes};
use serde::Deserialize;
use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

/// The steps around the networks: a change of them is a new maker.
const VERSION: &str = "1";
/// What the model's card puts before a question.
const QUESTION: &str = "task: search result | query: ";

#[derive(Deserialize)]
struct Config {
    library: PathBuf,
    /// Each network and its file of weights, which it knows by the name of that file.
    text: Network,
    picture: Network,
    tokenizer: CheckedFile,
    threads: u32,
}

#[derive(Deserialize)]
struct Network {
    network: CheckedFile,
    weights: CheckedFile,
}

pub enum Passage {
    /// Width, height and three bytes for each pixel.
    Picture(usize, usize, Vec<u8>),
    Question(String),
}

/// `p`, width and height (u32 each) and the pixels, or `q` and the text.
const PASSAGE: Kind<Passage> = Kind {
    limit: 9 + MAX_PIXELS * 3,
    passage: |mut bytes| match bytes.first() {
        Some(b'q') if bytes.len() <= 1 + MAX_TEXT_BYTES => {
            bytes.remove(0);
            String::from_utf8(bytes)
                .map(Passage::Question)
                .map_err(|e| format!("question UTF-8: {e}"))
        }
        Some(b'p') => {
            let side = |at: usize| {
                let bytes = bytes.get(at..at + 4)?.try_into().ok()?;
                Some(u32::from_le_bytes(bytes) as usize)
            };
            let (width, height) = side(1).zip(side(5)).ok_or("picture size")?;
            if width.checked_mul(height).and_then(|n| n.checked_mul(3)) != Some(bytes.len() - 9) {
                return Err("picture size and pixels disagree".into());
            }
            bytes.drain(..9);
            Ok(Passage::Picture(width, height, bytes))
        }
        _ => Err("neither a picture nor a question".into()),
    },
};

struct Look {
    runtime: Arc<Runtime>,
    text: Model,
    /// Loaded for the first picture: questions alone do without its memory.
    picture: OnceLock<Result<Model, String>>,
    picture_files: Network,
    tokenizer: Tokenizer,
}

/// A network with its weights, and the digests of both files.
fn network(runtime: &Arc<Runtime>, part: &Network) -> Result<(Model, [u8; 64]), String> {
    let (graph, graph_hash) = read(&part.network, MAX_MODEL_BYTES)?;
    let (weights, weights_hash) = read(&part.weights, MAX_MODEL_BYTES)?;
    let name = part
        .weights
        .path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("the weights have no file name")?;
    // Pictures differ in shape: working memory kept between runs would be that of the largest.
    let model = runtime
        .load_parts(&graph, &[(name, &weights)], 1, false)
        .map_err(|e| format!("model {}: {e}", part.network.path.display()))?;
    Ok((model, both(graph_hash, weights_hash)))
}

fn both(one: [u8; 32], other: [u8; 32]) -> [u8; 64] {
    let mut out = [0; 64];
    out[..32].copy_from_slice(&one);
    out[32..].copy_from_slice(&other);
    out
}

fn read(file: &CheckedFile, limit: usize) -> Result<(Vec<u8>, [u8; 32]), String> {
    checked_bytes(&file.path, &file.sha256, limit)
}

impl Look {
    fn row(&self, passage: &Passage) -> Result<Row, String> {
        match passage {
            Passage::Question(text) => {
                let ids = self
                    .tokenizer
                    .encode_whole(&format!("{QUESTION}{text}"))
                    .map_err(|e| e.to_string())?;
                self.vector(ids.into_iter().map(i64::from).collect(), &mut [])
            }
            Passage::Picture(width, height, rgb) => {
                let mut patches = patches(*width, *height, rgb).map_err(|e| e.to_string())?;
                let count = patches.count();
                let picture = self
                    .picture
                    .get_or_init(|| Ok(network(&self.runtime, &self.picture_files)?.0))
                    .as_ref()
                    .map_err(Clone::clone)?;
                let (_, mut seen) = picture.run_named(
                    &mut [
                        (
                            c"pixel_values",
                            &[1, count, PATCH_VALUES],
                            Array::Float(&mut patches.values),
                        ),
                        (
                            c"pixel_position_ids",
                            &[1, count, 2],
                            Array::Integer(&mut patches.places),
                        ),
                    ],
                    c"image_features",
                )?;
                if seen.len() != patches.tokens * TOKEN_VALUES {
                    return Err("the picture network answered with another size".into());
                }
                self.vector(patches.text(), &mut seen)
            }
        }
    }

    fn vector(&self, mut ids: Vec<i64>, seen: &mut [f32]) -> Result<Row, String> {
        let width = ids.len();
        let mut mask = vec![1i64; width];
        let pictures = [seen.len() / TOKEN_VALUES, TOKEN_VALUES];
        let (shape, values) = self.text.run_named(
            &mut [
                (c"input_ids", &[1, width], Array::Integer(&mut ids)),
                (c"attention_mask", &[1, width], Array::Integer(&mut mask)),
                (c"image_features", &pictures, Array::Float(seen)),
                (c"audio_features", &[0, TOKEN_VALUES], Array::Float(&mut [])),
                (c"video_features", &[0, TOKEN_VALUES], Array::Float(&mut [])),
            ],
            c"sentence_embedding",
        )?;
        if shape != [1, ANSWER_VALUES] {
            return Err(format!("unexpected network output shape {shape:?}"));
        }
        Ok((width, kept(&values).map_err(|e| e.to_string())?))
    }
}

fn load(config: Config) -> Result<(Look, Vec<u8>), String> {
    let (runtime, library) = Runtime::open_checked(&config.library, c"jsr-look")?;
    // The maker names all files, so all are read and checked before the first answer.
    let seen = both(
        read(&config.picture.network, MAX_MODEL_BYTES)?.1,
        read(&config.picture.weights, MAX_MODEL_BYTES)?.1,
    );
    let (text, told) = network(&runtime, &config.text)?;
    let hashes = [told, seen].concat();
    let (bytes, tokenizer_hash) = read(&config.tokenizer, MAX_TOKENIZER_BYTES)?;
    let tokenizer = Tokenizer::picture_model(bytes.as_slice())
        .map_err(|e| format!("tokenizer {}: {e}", config.tokenizer.path.display()))?;
    let maker = format!(
        "embeddinggemma-2-q4;model={};tokenizer={};embed={VERSION};setting-tokens={}",
        hex(&jsr_model_runtime::digest(&hashes)),
        hex(&tokenizer_hash),
        hex(PICTURE_TOKENS.to_string().as_bytes()),
    );
    let ready = ready(&maker, runtime.version(), library, config.threads)?;
    Ok((
        Look {
            runtime,
            text,
            picture: OnceLock::new(),
            picture_files: config.picture,
            tokenizer,
        },
        ready,
    ))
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
        let (look, ready) = load(config)?;
        loaded = Some((look, workers));
        Ok((requests, ready))
    })();
    serve(started, |request: &Request<Passage>| {
        let (look, workers) = loaded.as_ref().ok_or("no model")?;
        let rows = spread(request.passages.len(), *workers, |n| {
            look.row(&request.passages[n])
        })?;
        Ok(answer(request.number, rows))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passage_is_a_picture_of_its_size_or_a_question() {
        let read = PASSAGE.passage;
        let picture = |w: u32, h: u32, pixels: usize| {
            let mut bytes = vec![b'p'];
            bytes.extend(w.to_le_bytes());
            bytes.extend(h.to_le_bytes());
            bytes.extend(vec![7; pixels]);
            bytes
        };
        assert!(matches!(read(picture(2, 1, 6)), Ok(Passage::Picture(2, 1, rgb)) if rgb == [7; 6]));
        assert!(read(picture(2, 1, 5)).is_err());
        assert!(read(picture(u32::MAX, u32::MAX, 6)).is_err());
        assert!(read(b"p\0\0".to_vec()).is_err());
        assert!(matches!(read(b"qBoot".to_vec()), Ok(Passage::Question(q)) if q == "Boot"));
        assert!(read(b"q\xff".to_vec()).is_err());
        assert!(read(vec![b'q'; MAX_TEXT_BYTES + 2]).is_err());
        assert!(read(Vec::new()).is_err());
        assert!(read(b"x".to_vec()).is_err());
    }
}
