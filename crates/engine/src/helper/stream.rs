//! Indexed plain text, over one bounded request and reply at a time.
use super::{Answer, HelperResult, Readers, output_limit, run};
use crate::{Bounds, Result, damage, plant, usage};
use jsr_scans::drawing::read_u64;
use std::{
    collections::hash_map::RandomState,
    ffi::OsString,
    fs::File,
    hash::BuildHasher,
    io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    sync::{Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const REQUESTS_PER_HELPER: u64 = 100;

/// The index CLI's reader. Each active reading can take any idle text helper.
pub struct TwoLanes {
    command: Vec<OsString>,
    idle: Mutex<Vec<Session>>,
    share_deadline: bool,
}

impl TwoLanes {
    pub fn new(command: Vec<OsString>) -> Self {
        Self {
            command,
            idle: Mutex::new(Vec::new()),
            share_deadline: false,
        }
    }

    pub fn for_slice(command: Vec<OsString>) -> Self {
        let mut readers = Self::new(command);
        readers.share_deadline = true;
        readers
    }

    fn text(&self, file: &mut File, bounds: &Bounds) -> Option<Answer> {
        let idle = self.idle.lock().ok()?.pop();
        let mut session = idle
            .filter(|s| s.bounds == *bounds)
            .or_else(|| Session::start(&self.command, bounds).ok())?;
        let answer = session.read(file)?;
        if session.requests < REQUESTS_PER_HELPER || plant("lane-no-restart") {
            self.idle.lock().ok()?.push(session);
        } else {
            session.end = "limit";
        }
        Some(answer)
    }
}

impl Readers for TwoLanes {
    fn read(&self, _: &[u8], file: &mut File, kind: &str, bounds: &Bounds) -> Result<HelperResult> {
        if matches!(kind, "text" | "code") {
            let started = Instant::now();
            if let Some(answer) = self.text(file, bounds) {
                return Ok(HelperResult::Answer(answer));
            }
            if self.share_deadline {
                let elapsed = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                let remaining = bounds.ms.saturating_sub(elapsed);
                if remaining == 0 {
                    return Ok(HelperResult::Timeout);
                }
                let remaining = Bounds {
                    ms: remaining,
                    ..bounds.clone()
                };
                return run(file, kind, &self.command, &remaining);
            }
        }
        run(file, kind, &self.command, bounds)
    }
}

impl Drop for TwoLanes {
    fn drop(&mut self) {
        if plant("lane-helper-left")
            && let Ok(idle) = self.idle.get_mut()
        {
            std::mem::forget(std::mem::take(idle));
        }
    }
}

struct Session {
    child: jsr_sys::ReaderChild,
    files: Option<mpsc::SyncSender<File>>,
    answers: mpsc::Receiver<io::Result<(u8, Vec<u8>)>>,
    worker: Option<JoinHandle<()>>,
    bounds: Bounds,
    started: Instant,
    requests: u64,
    end: &'static str,
}

impl Session {
    fn start(command: &[OsString], bounds: &Bounds) -> Result<Self> {
        let (program, args) = command
            .split_first()
            .ok_or_else(|| usage("no helper command"))?;
        let limit = output_limit(bounds)? as u64;
        let (tx, files) = mpsc::sync_channel(1);
        let (answers, rx) = mpsc::sync_channel(1);
        let started = Instant::now();
        let child = jsr_sys::spawn_reader(
            jsr_sys::document_helper_command(program, args)
                .arg("stream")
                .args(bounds.arguments()),
            None,
        )?;
        let mut session = Self {
            child,
            files: Some(tx),
            answers: rx,
            worker: None,
            bounds: bounds.clone(),
            started,
            requests: 0,
            end: "idle",
        };
        let input = session
            .child
            .stdin
            .take()
            .ok_or_else(|| damage("text helper stdin missing"))?;
        let output = session
            .child
            .stdout
            .take()
            .ok_or_else(|| damage("text helper stdout missing"))?;
        let file_bytes = bounds.file_bytes;
        session.worker = Some(thread::Builder::new().spawn(move || {
            let mut input = BufWriter::new(input);
            let mut output = BufReader::new(output);
            let tokens = RandomState::new();
            let unpaired = plant("lane-reply-unpaired");
            for (number, mut file) in (1u64..).zip(files) {
                let token = tokens.hash_one((number, 0u8));
                let result = (|| {
                    send(&mut input, &mut file, file_bytes, token)?;
                    let reply = read_reply(&mut output, limit, token)?;

                    // Complete the exchange before keeping the answer. An extra reply
                    // ahead of this acknowledgement cannot be mistaken for the next file.
                    let confirm = tokens.hash_one((number, 1u8));
                    input.write_all(&confirm.to_le_bytes())?;
                    input.flush()?;
                    let returned = read_u64(&mut output)?;
                    if !unpaired && (returned != confirm || !output.buffer().is_empty()) {
                        return Err(invalid("text helper acknowledgement"));
                    }
                    Ok(reply)
                })();
                let failed = result.is_err();
                if answers.send(result).is_err() || failed {
                    break;
                }
            }
            // Discard any incomplete request when leaving on an I/O error.
            let _ = input.into_parts();
        })?);
        Ok(session)
    }

    fn read(&mut self, file: &File) -> Option<Answer> {
        self.end = "failed";
        let file = file.try_clone().ok()?;
        let started = if plant("lane-time-from-start") {
            self.started
        } else {
            Instant::now()
        };
        let deadline = started.checked_add(Duration::from_millis(self.bounds.ms))?;
        self.files.as_ref()?.try_send(file).ok()?;
        let (status, bytes) = self
            .answers
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()?
            .ok()?;
        if status != 0 || self.child.try_wait().ok()?.is_some() {
            return None;
        }
        let answer = Answer::parse("text", &bytes, &self.bounds).ok()?;
        if !plant("lane-parts-unchecked")
            && answer
                .parts
                .iter()
                .any(|(name, _)| !matches!(name.as_str(), "notes" | "outcome" | "text"))
        {
            return None;
        }
        if answer.outcome().ok()? == "over memory-bytes" && !plant("lane-keeps-failed-answer") {
            return None;
        }
        self.requests += 1;
        self.end = "idle";
        Some(answer)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Kill before joining: the worker may be blocked on either pipe.
        #[cfg(feature = "planted")]
        let pid = self.child.id();
        let _ = self.child.kill();
        self.files.take();
        let _status = self.child.wait();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        #[cfg(feature = "planted")]
        if !_status.is_ok_and(|s| matches!(s.code(), Some(0 | 70 | 124))) {
            super::log_helper(format_args!("end {pid} {}", self.end));
        }
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn send(out: &mut impl Write, file: &mut File, bound: u64, token: u64) -> io::Result<()> {
    let size = file.metadata()?.len();
    if size > bound {
        return Err(invalid("text helper input bound"));
    }
    file.seek(SeekFrom::Start(0))?;
    out.write_all(&size.to_le_bytes())?;
    let mut remaining = size;
    let mut buf = [0; 65_536];
    while remaining != 0 {
        let n = remaining.min(buf.len() as u64) as usize;
        file.read_exact(&mut buf[..n])?;
        out.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    if file.read(&mut buf[..1])? != 0 {
        return Err(invalid("text helper input grew"));
    }
    // Like drawing's confirmation, this follows the bounded bytes. A reply before the
    // helper has taken the entire request cannot carry its token.
    out.write_all(&token.to_le_bytes())?;
    out.flush()
}

fn read_reply(input: &mut impl Read, limit: u64, token: u64) -> io::Result<(u8, Vec<u8>)> {
    if read_u64(input)? != token {
        return Err(invalid("text helper reply token"));
    }
    let mut status = [0];
    input.read_exact(&mut status)?;
    let len = read_u64(input)?;
    if len > limit {
        return Err(invalid("text helper reply bound"));
    }
    let mut bytes = Vec::new();
    input.take(len).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != len {
        return Err(invalid("partial text helper reply"));
    }
    Ok((status[0], bytes))
}

/// The stream role's response to a fully received file.
pub fn write_reply(
    output: &mut impl Write,
    token: u64,
    status: u8,
    bytes: &[u8],
) -> io::Result<()> {
    output.write_all(&token.to_le_bytes())?;
    output.write_all(&[status])?;
    output.write_all(&(bytes.len() as u64).to_le_bytes())?;
    output.write_all(bytes)?;
    output.flush()
}
