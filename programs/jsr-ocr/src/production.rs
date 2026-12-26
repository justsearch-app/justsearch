//! Production transport; stdin is watched independently of all native work.
use crate::{OcrModel, field, load_model, runtime, size, verified_model};
use jsr_recognize::{Dictionary, GrayPage, MAX_PIXELS, Script, Second, read_page};
use serde_json::Value;
use std::{
    io::{Read, Write},
    path::Path,
    sync::mpsc,
    thread,
};
const MAX_ANSWER_BYTES: usize = 13 + 3000 * (40 + 800 * 64);
struct Page {
    number: u64,
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}
fn request(input: &mut impl Read, ceiling: usize) -> Result<Option<Page>, String> {
    let mut header = [0; 28];
    if input
        .read(&mut header[..1])
        .map_err(|e| format!("page header: {e}"))?
        == 0
    {
        return Ok(None);
    }
    input
        .read_exact(&mut header[1..])
        .map_err(|e| format!("page header: {e}"))?;
    if &header[..4] != b"P3RQ" {
        return Err("page header: expected P3RQ".into());
    }
    let number = u64::from_le_bytes(
        header[4..12]
            .try_into()
            .map_err(|_| "page request number field")?,
    );
    let width =
        u32::from_le_bytes(header[12..16].try_into().map_err(|_| "page width field")?) as usize;
    let height =
        u32::from_le_bytes(header[16..20].try_into().map_err(|_| "page height field")?) as usize;
    let len = u64::from_le_bytes(header[20..28].try_into().map_err(|_| "page length field")?);
    let count = width
        .checked_mul(height)
        .ok_or("page dimensions overflow")?;
    if (count > ceiling || width > ceiling || height > ceiling || count as u64 != len)
        && !crate::plant("runner-invalid-page")
    {
        return Err("page dimensions/buffer disagree or exceed pixel ceiling".into());
    }
    let mut pixels = vec![0; count];
    input
        .read_exact(&mut pixels)
        .map_err(|e| format!("page pixels: {e}"))?;
    Ok(Some(Page {
        number,
        width,
        height,
        pixels,
    }))
}
fn frame(kind: u8, data: &[u8]) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    out.write_all(&(data.len() as u64 + 1).to_le_bytes())
        .and_then(|_| out.write_all(&[kind]))
        .and_then(|_| out.write_all(data))
        .and_then(|_| out.flush())
        .map_err(|e| format!("runner output: {e}"))
}
fn lines(number: u64, lines: &[jsr_recognize::Line]) -> Result<Vec<u8>, String> {
    if lines.len() > 3000 {
        return Err("recognize exceeded 3000 detector boxes".into());
    }
    let mut result = number.to_le_bytes().to_vec();
    result.extend((lines.len() as u32).to_le_bytes());
    for line in lines {
        if line.text.len() > 800 * 64 {
            return Err("recognize exceeded PP-OCRv6 CTC text bound".into());
        }
        result.extend((line.text.len() as u32).to_le_bytes());
        result.extend(line.text.as_bytes());
        for value in line
            .corners
            .iter()
            .flatten()
            .chain(std::iter::once(&line.confidence))
        {
            if !value.is_finite() {
                return Err("recognize returned nonfinite line value".into());
            }
            result.extend(value.to_le_bytes());
        }
    }
    if result.len() + 1 > MAX_ANSWER_BYTES {
        return Err("recognize exceeded page answer bound".into());
    }
    Ok(result)
}
pub fn run(config: &str) -> Result<(), String> {
    // Parse configuration first; start the watcher before opening a library or any native session.
    // This thread never waits on the model worker: try_send rejects pipelined pages rather
    // than hiding EOF behind a full queue. EOF/partial EOF kills even a stuck native call.
    let (pages, requests) = mpsc::sync_channel(1);
    // Read the small CLI configuration first to get the ceiling; no native code can run yet.
    let config: Value =
        serde_json::from_str(config).map_err(|e| format!("runner configuration: {e}"))?;
    let ceiling = size(&config, "pixel_ceiling")?;
    if ceiling > MAX_PIXELS {
        return Err("runner pixel ceiling exceeds 50000000".into());
    }
    let (watching, watch_ready) = mpsc::channel();
    thread::Builder::new()
        .name("runner-input-watch".into())
        .spawn(move || {
            let mut input = std::io::stdin().lock();
            if watching.send(()).is_err() {
                // The main thread lost its startup receiver; no native work has started.
                runtime::input_closed(70);
            }
            loop {
                match request(&mut input, ceiling) {
                    Ok(Some(page)) => {
                        if pages.try_send(page).is_err() {
                            runtime::input_closed(65);
                        }
                    }
                    Ok(None) => runtime::input_closed(0),
                    // No diagnostic IO here: even stderr can be full or locked. Exit 65
                    // identifies invalid/partial input or excessive pipelining.
                    Err(_) => runtime::input_closed(65),
                }
            }
        })
        .map_err(|e| format!("starting runner input watcher: {e}"))?;
    watch_ready
        .recv()
        .map_err(|e| format!("input watcher ended before readiness: {e}"))?;
    let loaded = load(&config);
    let mut loaded = match loaded {
        Ok(loaded) => loaded,
        Err(e) => {
            // Startup diagnostics are bounded; a path/cause remains on stderr too.
            eprintln!("{e}");
            let diagnostic = if e.len() <= 65_536 {
                e.as_str()
            } else {
                "runner startup diagnostic exceeds 65536 bytes"
            };
            frame(1, diagnostic.as_bytes())?;
            return Err(e);
        }
    };
    frame(0, &[])?;
    for page in requests {
        let result = GrayPage::new(page.width, page.height, &page.pixels)
            .and_then(|p| {
                let mut seconds: Vec<_> = (loaded.seconds.iter_mut())
                    .map(|(script, reader, dictionary)| Second {
                        script: *script,
                        reader,
                        dictionary,
                    })
                    .collect();
                read_page(
                    p,
                    &mut loaded.det,
                    &mut loaded.ori,
                    &mut loaded.rec,
                    &loaded.dictionary,
                    &mut seconds,
                )
            })
            .and_then(|l| lines(page.number, &l));
        match result {
            Ok(answer) => frame(2, &answer)?,
            Err(e) => {
                let mut body = page.number.to_le_bytes().to_vec();
                body.extend_from_slice(e.as_bytes());
                frame(3, &body)?;
                return Err(e);
            }
        }
    }
    Err("runner page channel closed while input watcher should be live".into())
}
const DICTIONARY: &str = "ab078671bb49f06228eadccd34f1bb501e157f7a047095ffb943ba81512c77d1";
const CYRILLIC_DICTIONARY: &str =
    "37370895cba74f07da393c4f099a4f8967bb478b068cf541769ab083aae2b822";
const KOREAN_DICTIONARY: &str = "a494b6cdf5e864473644c54903bc56ceeb197486476230f361393704b5cab635";
struct Loaded {
    det: OcrModel,
    ori: OcrModel,
    rec: OcrModel,
    dictionary: Dictionary,
    seconds: [(Script, OcrModel, Dictionary); 2],
}
fn dictionary(path: &Path, sha256: &str) -> Result<Dictionary, String> {
    let raw = if crate::plant("runner-dictionary-unchecked") {
        crate::bytes(path, 10_000_000)?
    } else {
        verified_model(path, sha256)?
    };
    std::str::from_utf8(&raw)
        .map_err(|e| format!("dictionary {}: {e}", path.display()))
        .and_then(|s| {
            Dictionary::from_inference_yml(s)
                .map_err(|e| format!("dictionary {}: {e}", path.display()))
        })
}
fn load(config: &Value) -> Result<Loaded, String> {
    let threads = size(config, "threads")?;
    if threads == 0 || threads > i32::MAX as usize {
        return Err("threads must be in 1..=2147483647".into());
    }
    let path = Path::new(field(config, "dictionary_yml")?);
    // Parse the single checked snapshot; later pages never reopen its path.
    let labels = dictionary(path, DICTIONARY)?;
    let path = Path::new(field(config, "cyrillic_yml")?);
    let cyrillic = dictionary(path, CYRILLIC_DICTIONARY)?;
    let path = Path::new(field(config, "korean_yml")?);
    let korean = dictionary(path, KOREAN_DICTIONARY)?;
    let runtime = runtime::Runtime::open(Path::new(field(config, "library")?), c"jsr-ocr")?;
    let model = |name: &str| {
        let m = &config["models"][name];
        load_model(
            &runtime,
            Path::new(field(m, "path")?),
            field(m, "sha256")?,
            threads,
        )
    };
    Ok(Loaded {
        det: model("det")?,
        ori: model("ori")?,
        rec: model("rec")?,
        dictionary: labels,
        seconds: [
            (Script::Cyrillic, model("cyr")?, cyrillic),
            (Script::Korean, model("kor")?, korean),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dictionary_hash_precedes_parsing_and_loading() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let error = dictionary(&path, DICTIONARY).err().unwrap_or_default();
        assert!(error.contains("SHA-256 mismatch"), "{error}");
    }
    #[test]
    fn invalid_dimensions_are_rejected_before_pixels_are_read() {
        let mut b = b"P3RQ".to_vec();
        b.extend(1u64.to_le_bytes());
        b.extend(8u32.to_le_bytes());
        b.extend(8u32.to_le_bytes());
        b.extend(3u64.to_le_bytes());
        b.extend([1; 64]);
        assert!(request(&mut b.as_slice(), MAX_PIXELS).is_err());
    }
}
