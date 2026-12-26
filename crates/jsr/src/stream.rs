//! The long-lived plain-text helper receives only framed bytes.
use super::{ALLOCATOR, extract_limits, reading_answer, text, usage};
use jsr_engine::{Bounds, Result, helper::stream::write_reply};
use jsr_scans::drawing::read_u64;
use std::{
    ffi::OsString,
    io::{self, Read, Seek, SeekFrom, Write},
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};

static DEADLINE: Mutex<Option<Instant>> = Mutex::new(None);
static RESET: Condvar = Condvar::new();

fn watch() {
    let Ok(mut deadline) = DEADLINE.lock() else {
        return;
    };
    loop {
        let next = match *deadline {
            Some(at) => {
                let Some(left) = at.checked_duration_since(Instant::now()) else {
                    #[cfg(feature = "planted")]
                    log_end("timeout");
                    std::process::exit(124);
                };
                RESET.wait_timeout(deadline, left).ok().map(|(at, _)| at)
            }
            None => RESET.wait(deadline).ok(),
        };
        let Some(next) = next else {
            return;
        };
        deadline = next;
    }
}

fn set_deadline(at: Option<Instant>) -> Result<()> {
    *DEADLINE.lock().map_err(|_| usage("text timer ended"))? = at;
    RESET.notify_one();
    Ok(())
}

pub(super) fn helper(args: &[OsString]) -> Result<u8> {
    let result = serve(args);
    #[cfg(feature = "planted")]
    {
        let _ = ALLOCATOR.set_limit(usize::MAX);
        log_end(match result {
            Ok(0) => "eof",
            _ => "failed",
        });
    }
    result
}

fn serve(args: &[OsString]) -> Result<u8> {
    let mut bounds = Bounds::default();
    for arg in args {
        bounds.set(text(arg)?)?;
    }
    let mut input = jsr_sys::stdin_file()?;
    let mut output = io::stdout().lock();
    let limits = extract_limits(&bounds);
    super::reader_rights::spawn_watchdog(watch)?;
    #[cfg(feature = "planted")]
    let fault = Fault::configured();
    super::reader_rights::enter(Some(&input))?;
    let mut requests = 0;
    loop {
        #[cfg(feature = "planted")]
        let fault = fault
            .as_ref()
            .filter(|f| f.at == requests + 1)
            .map(|f| f.kind);

        // An idle helper exits on EOF. Arm the clock as soon as a request begins, including
        // an incomplete header or body, so a lost parent cannot strand a reading.
        let mut size = [0; 8];
        let n = input.read(&mut size)?;
        if n == 0 {
            return Ok(0);
        }
        let deadline = Instant::now()
            .checked_add(Duration::from_millis(bounds.ms))
            .ok_or_else(|| usage("time bound too large"))?;
        set_deadline(Some(deadline))?;
        input.read_exact(&mut size[n..])?;
        let size = u64::from_le_bytes(size);
        if size > bounds.file_bytes {
            return Err(usage("over file-bytes"));
        }
        requests += 1;
        #[cfg(feature = "planted")]
        {
            before_read(fault, requests, size)?;
            if fault == Some("early") {
                let body = jsr_engine::helper::Answer::failed("failed early response").wire()?;
                write_reply(&mut output, 0, 0, &body)?;
            }
        }
        if requests == 1 || !jsr_engine::plant("lane-memory-not-reset") {
            ALLOCATOR
                .set_limit(bounds.memory_bytes)
                .map_err(|_| usage("memory bound below current use"))?;
        }

        // Drop both the reader's allocations and the reply before admitting another file.
        // The counter charges the same reader and wire conversion as the one-file role.
        {
            let mut frame = Frame((&mut input).take(size));
            let result =
                jsr_extract::extract_stream(&mut frame, jsr_extract::Kind::Text, &limits, deadline);
            if frame.0.limit() != 0 {
                return Err(usage("partial text input"));
            }
            let token = read_u64(&mut input)?;
            let answer = reading_answer(result);
            let wire;
            let (status, body) = match &answer {
                Ok(answer) => {
                    wire = answer.wire()?;
                    (0, wire.as_slice())
                }
                Err(reason) => (
                    jsr_engine::helper::UNREAD,
                    reason.trim_start_matches("io: ").as_bytes(),
                ),
            };
            #[cfg(feature = "planted")]
            if !fault_reply(fault, token, status, body, &bounds, &mut output)? {
                return Ok(70);
            }
            #[cfg(not(feature = "planted"))]
            write_reply(&mut output, token, status, body)?;
            let confirm = read_u64(&mut input)?;
            output.write_all(&confirm.to_le_bytes())?;
            output.flush()?;
        }
        set_deadline(None)?;
        ALLOCATOR
            .set_limit(usize::MAX)
            .map_err(|_| usage("cannot clear text memory counter"))?;
    }
}

/// The extractor's generic entry also serves formats that seek. Plain text only reads.
struct Frame<R>(io::Take<R>);

impl<R: Read> Read for Frame<R> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.0.read(bytes)
    }
}

impl<R> Seek for Frame<R> {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(feature = "planted")]
struct Fault {
    kind: &'static str,
    at: u64,
}

#[cfg(feature = "planted")]
impl Fault {
    fn configured() -> Option<Self> {
        let value = std::env::var("JSR_STREAM_FAULT").ok()?;
        let (kind, at) = value.split_once(':')?;
        let kind = [
            "crash",
            "hang",
            "slow",
            "memory",
            "unread",
            "junk",
            "extra",
            "early",
            "partial",
            "oversized",
            "recognize",
            "malformed",
        ]
        .into_iter()
        .find(|&name| name == kind)?;
        Some(Self {
            kind,
            at: at.parse().ok()?,
        })
    }
}

#[cfg(feature = "planted")]
fn log_end(reason: &str) {
    jsr_engine::helper::log_helper(format_args!("end {} {reason}", std::process::id()));
}

#[cfg(feature = "planted")]
fn before_read(fault: Option<&str>, number: u64, size: u64) -> Result<()> {
    if let Some(ms) = std::env::var("JSR_TEST_HELPER_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    if fault == Some("hang") {
        set_deadline(None)?;
    }
    let pid = std::process::id();
    jsr_engine::helper::log_helper(format_args!("request {pid} {number} {size}"));
    if let Some(fault) = fault {
        jsr_engine::helper::log_helper(format_args!("fault {pid} {number} {fault}"));
    }
    match fault {
        Some("crash") => {
            log_end("crash");
            std::process::exit(70);
        }
        Some("hang" | "slow") => super::stall(),
        _ => Ok(()),
    }
}

#[cfg(feature = "planted")]
fn fault_reply(
    fault: Option<&str>,
    token: u64,
    status: u8,
    body: &[u8],
    bounds: &Bounds,
    output: &mut impl Write,
) -> Result<bool> {
    use jsr_engine::helper::{Answer, UNREAD};

    match fault {
        Some("memory") => {
            if Vec::<u8>::new()
                .try_reserve_exact(bounds.memory_bytes.saturating_add(1))
                .is_err()
            {
                write_reply(
                    output,
                    token,
                    0,
                    &Answer::failed("over memory-bytes").wire()?,
                )?;
            } else {
                write_reply(output, token, status, body)?;
            }
        }
        Some("unread") => write_reply(output, token, UNREAD, b"planted unread")?,
        Some("junk") => {
            output.write_all(b"junk junk")?;
            output.flush()?;
            return Ok(false);
        }
        Some("partial" | "oversized") => {
            output.write_all(&token.to_le_bytes())?;
            output.write_all(&[status])?;
            if fault == Some("partial") {
                output.write_all(&(body.len() as u64).to_le_bytes())?;
                output.write_all(&body[..body.len() / 2])?;
            } else {
                output.write_all(&(bounds.output_bytes()? as u64 + 1).to_le_bytes())?;
            }
            output.flush()?;
            return Ok(false);
        }
        Some("recognize") => {
            let mut answer = Answer::parse("text", body, bounds)?;
            answer.parts.push(("to-recognize".into(), b"1\n".to_vec()));
            write_reply(output, token, 0, &answer.wire()?)?;
        }
        Some("malformed") => {
            let answer = Answer {
                parts: vec![
                    ("outcome".into(), b"full".to_vec()),
                    ("text".into(), vec![0xff]),
                ],
            };
            write_reply(output, token, 0, &answer.wire()?)?;
        }
        Some("extra") => {
            write_reply(output, token, status, body)?;
            write_reply(output, token, status, body)?;
        }
        Some("early") => return Ok(false),
        _ => write_reply(output, token, status, body)?,
    }
    Ok(true)
}
