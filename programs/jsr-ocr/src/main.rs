//! Standalone model runner, with the preserved P4 check mode.
#![deny(unsafe_code)]
mod production;
use jsr_model_runtime as runtime;

use jsr_recognize::{Array, Dictionary, GrayPage, MAX_PIXELS, Network, Script, Second, read_page};
use serde_json::{Value, json};
#[cfg(test)]
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::time::Instant;

fn bytes(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut buffer = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut buffer)
        .map_err(|e| format!("reading {}: {e}", path.display()))?;
    if buffer.len() > limit {
        return Err(format!("{} exceeds {limit} bytes", path.display()));
    }
    Ok(buffer)
}
fn verified_model(path: &Path, expected: &str) -> Result<Vec<u8>, String> {
    runtime::checked_bytes(path, expected, runtime::MAX_MODEL_BYTES)
        .map(|(bytes, _)| bytes)
        .map_err(|e| format!("model {e}"))
}

struct OcrModel(runtime::Model);

impl Network for OcrModel {
    fn run(&mut self, input: Array) -> Result<Array, String> {
        let (shape, mut values) = input.into_parts();
        let (shape, values) = self.0.run_float(&shape, &mut values)?;
        Array::new(shape, values)
    }
}

fn load_model(
    runtime: &std::sync::Arc<runtime::Runtime>,
    path: &Path,
    sha256: &str,
    threads: usize,
) -> Result<OcrModel, String> {
    let bytes = verified_model(path, sha256)?;
    runtime
        .load(&bytes, threads, 1, false)
        .map(OcrModel)
        .map_err(|e| format!("model {}: {e}", path.display()))
}

fn field<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing string field {key}"))
}
fn size(value: &Value, key: &str) -> Result<usize, String> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| format!("missing nonnegative dimension {key}"))
}

fn image(request: &Value) -> Result<(usize, usize, Vec<u8>), String> {
    let image = &request["image"];
    if let Some(path) = image.get("gray8").and_then(Value::as_str) {
        let (w, h) = (size(image, "width")?, size(image, "height")?);
        let data = bytes(Path::new(path), MAX_PIXELS)?;
        GrayPage::new(w, h, &data)?;
        return Ok((w, h, data));
    }
    let path = Path::new(field(image, "png")?);
    let file = std::fs::File::open(path).map_err(|e| format!("PNG {}: {e}", path.display()))?;
    let mut decoder = png::Decoder::new(BufReader::new(file.take(256_000_000)));
    decoder.set_limits(png::Limits {
        bytes: MAX_PIXELS * 2,
    });
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("PNG {}: {e}", path.display()))?;
    let info = reader.info();
    let (w, h) = (info.width as usize, info.height as usize);
    if w.checked_mul(h).is_none_or(|n| n > MAX_PIXELS) {
        return Err(format!(
            "PNG {} exceeds {MAX_PIXELS} pixels",
            path.display()
        ));
    }
    if info.bit_depth != png::BitDepth::Eight || info.color_type != png::ColorType::Grayscale {
        return Err(format!("PNG {}: expected grey8 pixels", path.display()));
    }
    let mut data = vec![0; reader.output_buffer_size()];
    let output = reader
        .next_frame(&mut data)
        .map_err(|e| format!("PNG {}: {e}", path.display()))?;
    data.truncate(output.buffer_size());
    GrayPage::new(w, h, &data)?;
    Ok((w, h, data))
}

struct Loaded {
    key: String,
    det: OcrModel,
    ori: OcrModel,
    rec: OcrModel,
    seconds: Vec<(Script, OcrModel)>,
}
fn answer(request: Value, loaded: &mut Option<Loaded>) -> Result<Value, String> {
    let library = field(&request, "library")?;
    let threads = size(&request, "threads")?;
    if threads == 0 || threads > i32::MAX as usize {
        return Err("threads must be in 1..=2147483647".into());
    }
    let models = &request["models"];
    // Validate every caller hash before any model session is created or reused. Loading each
    // model rechecks the exact bytes passed to ORT, closing path-replacement races.
    // Without the further readers the check answers as the first reader alone does.
    let further = || {
        [
            (Script::Cyrillic, "cyr", "cyrillic_yml"),
            (Script::Korean, "kor", "korean_yml"),
        ]
        .into_iter()
        .filter(|(_, name, _)| models.get(*name).is_some())
    };
    for name in ["det", "ori", "rec"]
        .into_iter()
        .chain(further().map(|(_, name, _)| name))
    {
        let m = &models[name];
        verified_model(Path::new(field(m, "path")?), field(m, "sha256")?)?;
    }
    let labels = |name: &str| {
        let path = Path::new(field(&request, name)?);
        let raw = bytes(path, 10_000_000)?;
        std::str::from_utf8(&raw)
            .map_err(|e| e.to_string())
            .and_then(Dictionary::from_inference_yml)
            .map_err(|e| format!("dictionary {}: {e}", path.display()))
    };
    let dictionary = labels("dictionary_yml")?;
    let dictionaries =
        (further().map(|(_, _, name)| labels(name))).collect::<Result<Vec<_>, _>>()?;
    let key = json!([library, threads, models]).to_string();
    if loaded.as_ref().is_none_or(|l| l.key != key) {
        let start = Instant::now();
        let runtime = runtime::Runtime::open(Path::new(library), c"jsr-ocr")?;
        let load = |name: &str| {
            let m = &models[name];
            load_model(
                &runtime,
                Path::new(field(m, "path")?),
                field(m, "sha256")?,
                threads,
            )
        };
        *loaded = Some(Loaded {
            key,
            det: load("det")?,
            ori: load("ori")?,
            rec: load("rec")?,
            seconds: (further().map(|(script, name, _)| Ok((script, load(name)?))))
                .collect::<Result<_, String>>()?,
        });
        eprintln!(
            "models loaded: {:.6} s; threads={threads}; cpu_arena=false",
            start.elapsed().as_secs_f64()
        );
    }
    let (width, height, pixels) = image(&request)?;
    let loaded = loaded.as_mut().ok_or("models missing after loading")?;
    let mut seconds: Vec<_> = (loaded.seconds.iter_mut().zip(&dictionaries))
        .map(|((script, reader), dictionary)| Second {
            script: *script,
            reader,
            dictionary,
        })
        .collect();
    let lines = read_page(
        GrayPage::new(width, height, &pixels)?,
        &mut loaded.det,
        &mut loaded.ori,
        &mut loaded.rec,
        &dictionary,
        &mut seconds,
    )?;
    eprintln!(
        "native {}",
        json!({"lines":lines.iter().map(|l|json!({"text":l.text,"corners":l.corners,"confidence":l.confidence})).collect::<Vec<_>>()})
    );
    Ok(
        json!({"lines":lines.iter().map(|l|json!({"text":l.text,"corners":l.corners})).collect::<Vec<_>>()}),
    )
}
fn run() -> Result<(), String> {
    let mut reader = BufReader::new(std::io::stdin().lock());
    let mut writer = std::io::BufWriter::new(std::io::stdout().lock());
    let mut loaded = None;
    loop {
        let mut line = Vec::new();
        let n = reader
            .by_ref()
            .take(65_537)
            .read_until(b'\n', &mut line)
            .map_err(|e| format!("reading check request: {e}"))?;
        if n == 0 {
            break;
        }
        if line.len() > 65_536 {
            return Err("check request exceeds 65536 bytes".into());
        }
        let response = match serde_json::from_slice(&line)
            .map_err(|e| format!("check JSON: {e}"))
            .and_then(|r| answer(r, &mut loaded))
        {
            Ok(r) => r,
            Err(e) => json!({"error":e}),
        };
        serde_json::to_writer(&mut writer, &response)
            .map_err(|e| format!("writing check response: {e}"))?;
        writer
            .write_all(b"\n")
            .and_then(|_| writer.flush())
            .map_err(|e| format!("writing check response: {e}"))?;
    }
    Ok(())
}
fn plant(name: &str) -> bool {
    cfg!(feature = "planted") && std::env::var("JSR_PLANT").ok().as_deref() == Some(name)
}
fn main() {
    let args: Result<Vec<_>, _> = std::env::args_os()
        .skip(1)
        .map(|a| {
            a.into_string()
                .map_err(|_| "runner command line is not UTF-8".to_string())
        })
        .collect();
    let result = args.and_then(|args| match args.as_slice() {
        [] => run(),
        [mode, config] if mode == "production" => production::run(config),
        _ => Err("usage: jsr-ocr [production CONFIG_JSON]".into()),
    });
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sha256_refuses_wrong_hash_before_loading() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let wrong = "0".repeat(64);
        let e = verified_model(&path, &wrong).err().unwrap_or_default();
        assert!(e.contains("SHA-256 mismatch") && e.contains("Cargo.toml"));
        let digest = format!(
            "{:x}",
            Sha256::digest(std::fs::read(&path).unwrap_or_default())
        );
        assert!(verified_model(&path, &digest).is_ok());
    }
    #[test]
    fn bad_library_is_a_path_bearing_error() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let error = runtime::Runtime::open(&path, c"jsr-ocr")
            .err()
            .unwrap_or_default();
        assert!(error.contains("runtime") && error.contains("Cargo.toml"));
    }
}
