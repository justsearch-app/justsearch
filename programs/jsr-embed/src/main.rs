//! Production B8 runner. Only the shared executor knows the native runtime API.
#![forbid(unsafe_code)]

mod listen;
mod look;

use jsr_embed::{
    DIMENSIONS, MAX_TEXT_BYTES, MAX_TOKENIZER_BYTES, MAX_TOKENS, Tokenizer, VERSION, pool,
};
use jsr_model_runtime::{MAX_MODEL_BYTES, Model, Runtime, checked_bytes, input_closed};
use serde::Deserialize;
use std::{
    io::{self, Read, Write},
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering::Relaxed},
        mpsc,
    },
    thread,
    time::Duration,
};

const MAX_BATCH: usize = 16;
/// The most workers for one request. They share the model, so more cost little memory.
const MAX_THREADS: u32 = 8;
const MAX_REASON: usize = 65_536;

#[derive(Deserialize)]
struct Config {
    library: PathBuf,
    model: CheckedFile,
    tokenizer: CheckedFile,
    threads: u32,
}

#[derive(Deserialize)]
struct CheckedFile {
    path: PathBuf,
    sha256: String,
}

struct Request<P> {
    number: u64,
    passages: Vec<P>,
}

/// What a request carries: at most `limit` bytes for each passage, read by `passage`.
struct Kind<P> {
    limit: usize,
    passage: fn(Vec<u8>) -> Result<P, String>,
}
const TEXT: Kind<String> = Kind {
    limit: MAX_TEXT_BYTES,
    passage: |bytes| String::from_utf8(bytes).map_err(|e| format!("passage UTF-8: {e}")),
};

fn request<P>(
    input: &mut impl Read,
    previous: u64,
    kind: &Kind<P>,
) -> Result<Option<Request<P>>, (Option<u64>, String)> {
    fn u32(input: &mut impl Read) -> io::Result<u32> {
        let mut bytes = [0; 4];
        input.read_exact(&mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    let header_error = |e| (None, format!("request header: {e}"));
    let mut magic = [0; 4];
    loop {
        match input.read(&mut magic[..1]) {
            Ok(0) => return Ok(None),
            Ok(_) => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(header_error(e)),
        }
    }
    input.read_exact(&mut magic[1..]).map_err(header_error)?;
    if &magic != b"EMRQ" {
        return Err((None, "request header: expected EMRQ".into()));
    }
    let mut bytes = [0; 8];
    input.read_exact(&mut bytes).map_err(header_error)?;
    let number = u64::from_le_bytes(bytes);
    let invalid = |reason| (Some(number), reason);
    if previous.checked_add(1) != Some(number) {
        return Err(invalid(format!(
            "request number {number} does not follow {previous}"
        )));
    }
    let count = u32(input).map_err(|e| invalid(format!("request count: {e}")))? as usize;
    if count > MAX_BATCH {
        return Err(invalid(format!("request exceeds {MAX_BATCH} passages")));
    }
    let mut passages = Vec::with_capacity(count);
    for _ in 0..count {
        let length = u32(input).map_err(|e| invalid(format!("passage length: {e}")))? as usize;
        if length > kind.limit {
            return Err(invalid(format!("passage exceeds {} bytes", kind.limit)));
        }
        let mut bytes = vec![0; length];
        input
            .read_exact(&mut bytes)
            .map_err(|e| invalid(format!("passage: {e}")))?;
        passages.push((kind.passage)(bytes).map_err(invalid)?);
    }
    Ok(Some(Request { number, passages }))
}

fn frame(kind: u8, parts: &[&[u8]]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    let length = 1 + parts.iter().map(|part| part.len() as u64).sum::<u64>();
    out.write_all(&length.to_le_bytes())?;
    out.write_all(&[kind])?;
    for part in parts {
        out.write_all(part)?;
    }
    out.flush()
}

fn reason(text: &str) -> &[u8] {
    &text.as_bytes()[..text.floor_char_boundary(MAX_REASON.min(text.len()))]
}

fn bad_input(input: &mut impl Read, number: Option<u64>, error: String) -> ! {
    if let Some(number) = number
        && thread::Builder::new()
            .name("runner-input-failure".into())
            .spawn(move || {
                let _ = frame(3, &[&number.to_le_bytes(), reason(&error)]);
                input_closed(65)
            })
            .is_ok()
    {
        // Keep watching stdin while the failure writer may be stuck on stdout.
        let _ = io::copy(input, &mut io::sink());
        // EOF can itself truncate a request. Give its failure frame a chance
        // to reach a reader, then exit even if stdout is still blocked.
        thread::sleep(Duration::from_millis(50));
    }
    input_closed(65)
}

fn watch<P: Send + 'static>(kind: &'static Kind<P>) -> Result<mpsc::Receiver<Request<P>>, String> {
    let (send, requests) = mpsc::sync_channel(1);
    let (watching, ready) = mpsc::channel();
    thread::Builder::new()
        .name("runner-input-watch".into())
        .spawn(move || {
            let mut input = io::stdin().lock();
            if watching.send(()).is_err() {
                input_closed(70);
            }
            let mut previous = 0;
            loop {
                match request(&mut input, previous, kind) {
                    Ok(Some(request)) => {
                        previous = request.number;
                        if send.try_send(request).is_err() {
                            bad_input(
                                &mut input,
                                Some(previous),
                                "excess request pipelining".into(),
                            );
                        }
                    }
                    Ok(None) => input_closed(0),
                    Err((number, error)) => bad_input(&mut input, number, error),
                }
            }
        })
        .map_err(|e| format!("starting runner input watcher: {e}"))?;
    ready
        .recv()
        .map_err(|e| format!("starting runner input watcher: {e}"))?;
    Ok(requests)
}

fn append_string(frame: &mut Vec<u8>, text: &str) -> Result<(), String> {
    let length = u32::try_from(text.len()).map_err(|_| "ready string length overflow")?;
    frame.extend(length.to_le_bytes());
    frame.extend(text.as_bytes());
    Ok(())
}

fn load(config: Config) -> Result<(Model, Tokenizer, Vec<u8>), String> {
    let (model_bytes, model_hash) =
        checked_bytes(&config.model.path, &config.model.sha256, MAX_MODEL_BYTES)
            .map_err(|e| format!("model {e}"))?;
    let (tokenizer_bytes, tokenizer_hash) = checked_bytes(
        &config.tokenizer.path,
        &config.tokenizer.sha256,
        MAX_TOKENIZER_BYTES,
    )
    .map_err(|e| format!("tokenizer {e}"))?;
    let tokenizer = Tokenizer::from_reader(tokenizer_bytes.as_slice())
        .map_err(|e| format!("tokenizer {}: {e}", config.tokenizer.path.display()))?;
    drop(tokenizer_bytes);
    let (runtime, hashes) = Runtime::open_checked(&config.library, c"jsr-embed")?;
    let model = runtime
        .load(&model_bytes, 1, 2, true)
        .map_err(|e| format!("model {}: {e}", config.model.path.display()))?;

    let maker = format!(
        "bekko-a8m;model={};tokenizer={};embed={VERSION};setting-normalise={};setting-pooling={};setting-prefix=;setting-tokens={}",
        hex(&model_hash),
        hex(&tokenizer_hash),
        hex(b"1"),
        hex(b"mean"),
        hex(MAX_TOKENS.to_string().as_bytes()),
    );
    let ready = ready(&maker, runtime.version(), hashes, config.threads)?;
    Ok((model, tokenizer, ready))
}

fn ready(
    maker: &str,
    version: &str,
    library: [[u8; 32]; 2],
    threads: u32,
) -> Result<Vec<u8>, String> {
    let mut ready = Vec::new();
    append_string(&mut ready, maker)?;
    append_string(&mut ready, &format!("onnxruntime {version}"))?;
    ready.extend(library.into_iter().flatten());
    ready.extend(threads.to_le_bytes());
    if ready.len() > MAX_REASON {
        return Err("ready body exceeds 65536 bytes".into());
    }
    Ok(ready)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

type Row = (usize, Vec<f32>);

/// One passage alone, so its answer never depends on its neighbours.
fn row(model: &Model, tokenizer: &Tokenizer, text: &str) -> Result<Row, String> {
    let tokens = tokenizer
        .encode(text.as_bytes())
        .map_err(|e| e.to_string())?;
    let width = tokens.ids.len();
    let mut ids: Vec<_> = tokens.ids.iter().map(|&id| i64::from(id)).collect();
    let mut mask = vec![1i64; width];
    let (_, hidden) = model.run_integers(
        [1, width],
        [(c"input_ids", &mut ids), (c"attention_mask", &mut mask)],
        [1, width, DIMENSIONS],
    )?;
    let vector = pool(&hidden, &mask).map_err(|e| e.to_string())?;
    Ok((tokens.count, vector.to_vec()))
}

/// The answers to `0..count`, in order, by up to `workers` threads. One failure fails all.
/// The last numbers go first: the caller sorts by length, so short passages even out the ends.
fn spread<T: Send>(
    count: usize,
    workers: usize,
    answer: impl Fn(usize) -> Result<T, String> + Sync,
) -> Result<Vec<T>, String> {
    let left = AtomicUsize::new(count);
    let work = || {
        let mut done = Vec::new();
        while let Ok(n) = left.try_update(Relaxed, Relaxed, |n| n.checked_sub(1)) {
            done.push((n - 1, answer(n - 1)?));
        }
        Ok::<_, String>(done)
    };
    let mut all = thread::scope(|scope| {
        let helpers = (1..workers.min(count))
            .map(|_| thread::Builder::new().spawn_scoped(scope, work))
            .collect::<io::Result<Vec<_>>>()
            .map_err(|e| format!("starting a worker: {e}"))?;
        let mut all = work()?;
        for helper in helpers {
            all.extend(helper.join().map_err(|_| "a worker ended unexpectedly")??);
        }
        Ok::<_, String>(all)
    })?;
    all.sort_unstable_by_key(|&(n, _)| n);
    Ok(all.into_iter().map(|(_, answer)| answer).collect())
}

fn vectors(
    model: &Model,
    tokenizer: &Tokenizer,
    request: &Request<String>,
    workers: usize,
) -> Result<Vec<u8>, String> {
    let rows = spread(request.passages.len(), workers, |n| {
        row(model, tokenizer, &request.passages[n])
    })?;
    Ok(answer(request.number, rows))
}

fn answer(number: u64, rows: Vec<Row>) -> Vec<u8> {
    let mut answer = Vec::new();
    answer.extend(number.to_le_bytes());
    answer.extend((rows.len() as u32).to_le_bytes());
    for (count, vector) in rows {
        answer.extend((count as u32).to_le_bytes());
        answer.extend((vector.len() as u32).to_le_bytes());
        for value in vector {
            answer.extend(value.to_le_bytes());
        }
    }
    answer
}

/// Readiness, then one reply for each request until the input ends.
fn serve<P>(
    started: Result<(mpsc::Receiver<Request<P>>, Vec<u8>), String>,
    mut vectors: impl FnMut(&Request<P>) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    let (requests, ready) = match started {
        Ok(started) => started,
        Err(error) => {
            let _ = frame(1, &[reason(&error)]);
            return Err(error);
        }
    };
    frame(0, &[&ready]).map_err(|e| format!("writing ready: {e}"))?;
    for request in requests {
        let number = request.number.to_le_bytes();
        match vectors(&request) {
            Ok(reply) => frame(2, &[&reply]).map_err(|e| format!("writing vectors: {e}"))?,
            Err(error) => {
                frame(3, &[&number, reason(&error)])
                    .map_err(|e| format!("writing request refusal: {e}"))?;
                return Err(error);
            }
        }
    }
    Err("runner input watcher ended unexpectedly".into())
}

fn production(config: &str) -> Result<(), String> {
    let mut loaded = None;
    let started = (|| {
        // The caller's maker is an expectation, even when omitted. The reply comes from checked bytes.
        let config: Config =
            serde_json::from_str(config).map_err(|e| format!("configuration: {e}"))?;
        if !(1..=MAX_THREADS).contains(&config.threads) {
            return Err("threads must be 1 to 8".into());
        }
        let workers = config.threads as usize;
        let requests = watch(&TEXT)?;
        let (model, tokenizer, ready) = load(config)?;
        loaded = Some((model, tokenizer, workers));
        Ok((requests, ready))
    })();
    serve(started, |request| {
        let (model, tokenizer, workers) = loaded.as_ref().ok_or("no model")?;
        vectors(model, tokenizer, request, *workers)
    })
}

const USAGE: &str = "usage: jsr-embed production|look|listen CONFIG_JSON";

fn main() {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let result = match args.as_slice() {
        [mode, config] => config
            .to_str()
            .ok_or_else(|| "configuration is not UTF-8".into())
            .and_then(|config| match mode.to_str() {
                Some("production") => production(config),
                Some("look") => look::production(config),
                Some("listen") => listen::production(config),
                _ => Err(USAGE.into()),
            }),
        _ => Err(USAGE.into()),
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    #[test]
    fn malformed_request_followed_by_eof_exits_with_stdout_blocked()
    -> Result<(), Box<dyn std::error::Error>> {
        const FIXTURE: &str = "JSR_EMBED_TEST_BLOCK_STDOUT";
        if std::env::var_os(FIXTURE).is_some() {
            let requests = watch(&TEXT)?;
            requests.recv()?;
            frame(2, &[&vec![0; 1024 * 1024]])?;
            return Err("fixture unexpectedly finished writing its reply".into());
        }

        let mut child = Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "tests::malformed_request_followed_by_eof_exits_with_stdout_blocked",
                "--nocapture",
            ])
            .env(FIXTURE, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;

        let outcome = (|| -> Result<_, Box<dyn std::error::Error>> {
            let mut input = child.stdin.take().ok_or("missing child stdin")?;
            let mut output = child.stdout.take().ok_or("missing child stdout")?;
            let (started, ready) = mpsc::channel();
            thread::spawn(move || {
                let mut prefix = Vec::new();
                let result = BufReader::new((&mut output).take(128)).read_until(2, &mut prefix);
                let _ = started.send((result, prefix, output));
            });

            input.write_all(b"EMRQ\x01\0\0\0\0\0\0\0\0\0\0\0")?;
            let (result, prefix, _unread_output) = ready.recv_timeout(Duration::from_secs(2))?;
            result?;
            if prefix.last() != Some(&2) {
                return Err("fixture reply did not begin".into());
            }
            input.write_all(b"EMRQ\x02\0\0\0\0\0\0\0\x11\0\0\0")?;
            drop(input);

            let end = Instant::now() + Duration::from_secs(2);
            loop {
                if let Some(status) = child.try_wait()? {
                    return Ok(status.code());
                }
                if Instant::now() >= end {
                    return Err("runner survived EOF with stdout backed up".into());
                }
                thread::sleep(Duration::from_millis(5));
            }
        })();
        if child.try_wait()?.is_none() {
            let _ = child.kill();
            child.wait()?;
        }
        assert_eq!(outcome?, Some(65));
        Ok(())
    }

    #[test]
    fn workers_answer_in_order_and_at_the_same_time() -> Result<(), String> {
        for (count, workers) in [(0, 8), (1, 8), (3, 8), (16, 1), (16, 3), (16, 8)] {
            let meeting = std::sync::Barrier::new(workers.min(count).max(1));
            let threads = std::sync::Mutex::new(std::collections::BTreeSet::new());
            let answers = spread(count, workers, |n| {
                // Only the first answer of every worker waits for the others.
                let id = format!("{:?}", thread::current().id());
                if threads.lock().map_err(|e| e.to_string())?.insert(id) {
                    meeting.wait();
                }
                Ok(n * 10)
            })?;
            assert_eq!(answers, (0..count).map(|n| n * 10).collect::<Vec<_>>());
            let threads = threads.into_inner().map_err(|e| e.to_string())?;
            assert_eq!(threads.len(), workers.min(count));
            if workers == 1 {
                let own = format!("{:?}", thread::current().id());
                assert!(threads.contains(&own), "one worker needs no second thread");
            }
        }
        Ok(())
    }

    #[test]
    fn one_failed_passage_refuses_the_whole_request() {
        for bad in [0, 7, 15] {
            let answer = spread(16, 4, |n| if n == bad { Err("bad".into()) } else { Ok(n) });
            assert_eq!(answer, Err("bad".into()));
        }
    }

    #[test]
    fn request_accepts_empty_passage_and_correlates_partial_body() -> Result<(), String> {
        let wire = [
            b"EMRQ".as_slice(),
            &1u64.to_le_bytes(),
            &1u32.to_le_bytes(),
            &0u32.to_le_bytes(),
        ]
        .concat();
        let decoded = request(&mut wire.as_slice(), 0, &TEXT)
            .map_err(|(_, e)| e)?
            .ok_or("missing request")?;
        assert_eq!(decoded.passages, [""]);
        assert!(matches!(
            request(&mut &wire[..wire.len() - 1], 0, &TEXT),
            Err((Some(1), _))
        ));
        assert!(matches!(
            request(&mut wire.as_slice(), 1, &TEXT),
            Err((Some(1), _))
        ));
        Ok(())
    }
}
