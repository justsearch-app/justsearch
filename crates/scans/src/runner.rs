//! A lazy, run-owned recognition runner. Page exchanges use the shared process transport.
use jsr_runner_transport::{Error, Faults, FrameLimit, Message, Process, Protocol, Reply};
#[cfg(all(test, target_os = "linux"))]
use std::io::Write;
use std::{
    ffi::OsString,
    sync::mpsc::{Receiver, Sender},
    time::{Duration, Instant},
};
#[cfg(test)]
use std::{io::Read, sync::mpsc};

pub const MAX_PIXELS: usize = 50_000_000;
/// See this part's README, "Model runner": PP-OCRv6's 3000 boxes and 800 CTC steps.
pub const MAX_ANSWER_BYTES: usize = 13 + 3000 * (40 + 800 * 64);
const MAX_ERROR_BYTES: usize = 65_536;
const CLOSE_TIME: Duration = Duration::from_secs(1);
const ANSWER_LIMIT: FrameLimit = FrameLimit {
    total: MAX_ANSWER_BYTES,
    kind: None,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    pub corners: [[f32; 2]; 4],
    pub confidence: f32,
}
#[derive(Debug, PartialEq)]
pub enum PageResult {
    Lines(Vec<Line>),
    Timeout,
    Died,
    Unavailable(String),
}

/// Recognition's page protocol and reuse rules, over one process at a time.
pub struct Runner {
    command: Vec<OsString>,
    deadline: Duration,
    ceiling: usize,
    running: Option<Process<Vec<Line>>>,
    previous_failure: bool,
    cleanup_error: Option<String>,
}
impl Runner {
    pub fn new(command: Vec<OsString>, deadline: Duration, ceiling: usize) -> Result<Self, String> {
        if command.is_empty() || deadline.is_zero() || ceiling > MAX_PIXELS {
            return Err(
                "runner requires a command, positive deadline and pixel ceiling <= 50000000".into(),
            );
        }
        Ok(Self {
            command,
            deadline,
            ceiling,
            running: None,
            previous_failure: false,
            cleanup_error: None,
        })
    }

    /// One page, one attempt. The deadline includes startup, blocked writes and reads.
    pub fn recognize(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Result<PageResult, String> {
        let end = self.deadline()?;
        if (width as usize).checked_mul(height as usize) != Some(pixels.len())
            || pixels.len() > self.ceiling
            || width as usize > self.ceiling
            || height as usize > self.ceiling
        {
            return Err("runner page dimensions/buffer disagree or exceed pixel ceiling".into());
        }
        if let Some(result) = self.prepare_until(end)? {
            return Ok(result);
        }
        let running = self
            .running
            .as_mut()
            .ok_or("runner missing after successful start")?;
        let mut request = Vec::with_capacity(28 + pixels.len());
        request.extend(b"P3RQ");
        request.extend(
            running
                .next_number()
                .map_err(|e| e.to_string())?
                .to_le_bytes(),
        );
        request.extend(width.to_le_bytes());
        request.extend(height.to_le_bytes());
        request.extend((pixels.len() as u64).to_le_bytes());
        request.extend(pixels);
        let result = running.exchange(
            request,
            end,
            |written, pages, answers| match deadline_result(written, pages, answers) {
                PageResult::Died => Error::Died,
                _ => Error::Timeout,
            },
        );
        match result {
            Ok(lines) => Ok(PageResult::Lines(lines)),
            Err(error) => {
                self.close()?;
                page_error(error)
            }
        }
    }

    fn deadline(&self) -> Result<Instant, String> {
        Instant::now()
            .checked_add(self.deadline)
            .ok_or_else(|| "runner deadline overflow".into())
    }

    /// Load and confirm readiness before reopening a document for drawing.
    pub fn prepare(&mut self) -> Result<Option<PageResult>, String> {
        self.prepare_until(self.deadline()?)
    }

    fn prepare_until(&mut self, end: Instant) -> Result<Option<PageResult>, String> {
        if let Some(reason) = &self.cleanup_error {
            return Err(reason.clone());
        }
        if self.running.is_some() {
            return Ok(None);
        }
        let startup = FrameLimit {
            total: MAX_ERROR_BYTES + 1,
            kind: None,
        };
        let faults = Faults {
            allow_unexpected: crate::plant("runner-extra-answer")
                || crate::plant("meaning-scans-reply-number-unchecked"),
            allow_oversize: crate::plant("runner-answer-unbounded"),
            answer_before_write: crate::plant("runner-answer-before-write"),
            ..Faults::default()
        };
        self.previous_failure = false;
        let protocol = Protocol {
            startup,
            answer: ANSWER_LIMIT,
            decode: |mut bytes| {
                bytes.drain(1..9);
                decode(&bytes).map_err(|_| Error::Wrong)
            },
            eager_reap: true,
        };
        let close_time = if crate::plant("meaning-scans-close-unbounded") {
            CLOSE_TIME * 30
        } else {
            CLOSE_TIME
        };
        let running = match Process::spawn(&self.command, protocol, close_time, faults) {
            Ok(running) => running,
            Err(error) if error.closing.is_none() => {
                return Ok(Some(PageResult::Unavailable(error.reason)));
            }
            Err(error) => {
                if let Some(closing) = error.closing
                    && closing.status.is_none()
                {
                    self.cleanup_error = closing.error;
                }
                return Err(self.cleanup_error.clone().unwrap_or(error.reason));
            }
        };
        let ready = running.ready(end);
        self.running = Some(running);
        let result = match ready {
            Ok(bytes) if bytes == [0] && !crate::plant("meaning-scans-ready-misframed") => {
                return Ok(None);
            }
            Ok(bytes) if bytes.first() == Some(&1) => match std::str::from_utf8(&bytes[1..]) {
                Ok(reason) if !reason.is_empty() => Ok(PageResult::Unavailable(reason.into())),
                _ => Ok(PageResult::Died),
            },
            Ok(_) => Ok(PageResult::Died),
            Err(error) => page_error(error),
        };
        self.close()?;
        result.map(Some)
    }

    /// A duplicate belongs to the preceding answer, even if the next request was written.
    pub fn previous_answer_failed(&self) -> bool {
        self.previous_failure
            || self
                .running
                .as_ref()
                .is_some_and(Process::previous_answer_failed)
    }

    pub fn close(&mut self) -> Result<(), String> {
        self.end(true).map(|_| ())
    }

    /// Close input and look for unsolicited output before admitting the final page.
    pub fn finish(&mut self) -> Result<bool, String> {
        if self.running.is_none() {
            return Ok(false);
        }
        let clean_output = self.end(false)?;
        Ok(crate::plant("runner-final-extra-unchecked") || clean_output)
    }

    fn end(&mut self, abort: bool) -> Result<bool, String> {
        if let Some(mut runner) = self.running.take()
            && let Some(closed) = runner.close(abort)
        {
            self.previous_failure = closed.previous_failed;
            if let Some(reason) = closed.error {
                if closed.status.is_none() {
                    self.cleanup_error = Some(reason.clone());
                }
                return Err(reason);
            }
            return Ok(!closed.violation);
        }
        Ok(true)
    }
}

fn page_error(error: Error) -> Result<PageResult, String> {
    match error {
        Error::Timeout => Ok(PageResult::Timeout),
        Error::Resource(_) => Err(error.to_string()),
        _ => Ok(PageResult::Died),
    }
}

fn deadline_result(
    written: bool,
    pages: &Sender<Message>,
    answers: &Receiver<Reply<Vec<Line>>>,
) -> PageResult {
    // Recognition distinguishes a closed input from a live runner that did not answer.
    if written && pages.send(Message::Probe).is_ok() {
        match answers.recv_timeout(Duration::from_millis(20)) {
            Ok(Reply::ProbeClosed(true)) if !crate::plant("runner-closed-input-timeout") => {
                PageResult::Died
            }
            _ => PageResult::Timeout,
        }
    } else {
        PageResult::Timeout
    }
}

#[cfg(test)]
fn frame(reader: &mut impl Read, limit: usize) -> Result<Vec<u8>, Error> {
    jsr_runner_transport::read_frame(
        reader,
        FrameLimit {
            total: limit,
            kind: None,
        },
        crate::plant("runner-answer-unbounded"),
    )
}

fn decode(mut b: &[u8]) -> Result<Vec<Line>, String> {
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Result<&'a [u8], String> {
        if n > b.len() {
            return Err("short runner line".into());
        }
        let (head, tail) = b.split_at(n);
        *b = tail;
        Ok(head)
    }
    fn number(b: &mut &[u8]) -> Result<u32, String> {
        let bytes = take(b, 4)?;
        Ok(u32::from_le_bytes(std::array::from_fn(|i| bytes[i])))
    }
    if take(&mut b, 1)? != [2] {
        return Err("runner did not answer with lines".into());
    }
    let count = number(&mut b)? as usize;
    if count > 3000 {
        return Err("runner exceeds 3000 lines".into());
    }
    let mut lines = Vec::new();
    for _ in 0..count {
        let len = number(&mut b)? as usize;
        if len > 800 * 64 {
            return Err("runner line exceeds CTC text bound".into());
        }
        let text = std::str::from_utf8(take(&mut b, len)?)
            .map_err(|_| "runner text is not UTF-8")?
            .to_owned();
        let mut coords = [0.; 9];
        for f in &mut coords {
            *f = f32::from_bits(number(&mut b)?);
            if !f.is_finite() {
                return Err("runner returned nonfinite line value".into());
            }
        }
        lines.push(Line {
            text,
            corners: std::array::from_fn(|i| [coords[2 * i], coords[2 * i + 1]]),
            confidence: coords[8],
        });
    }
    if !b.is_empty() && !crate::plant("runner-trailing-answer") {
        return Err("runner answer has trailing bytes".into());
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// By its path: the part's tests also run with an empty `PATH`.
    #[cfg(target_os = "linux")]
    const PYTHON: &str = "/usr/bin/python3";
    #[test]
    fn runner_closed_input_after_a_written_page_is_a_death() {
        let (pages, requests) = mpsc::channel();
        let (replies, answers) = mpsc::channel();
        assert!(replies.send(Reply::ProbeClosed(true)).is_ok());
        assert_eq!(deadline_result(true, &pages, &answers), PageResult::Died);
        assert!(matches!(requests.try_recv(), Ok(Message::Probe)));
        assert_eq!(
            deadline_result(false, &pages, &answers),
            PageResult::Timeout
        );
        assert!(requests.try_recv().is_err());
    }
    #[test]
    #[cfg(target_os = "linux")]
    fn runner_final_extra_answer_is_drained_before_admission() -> Result<(), String> {
        let script = r#"
import struct,sys
def frame(b):
 sys.stdout.buffer.write(struct.pack('<Q',len(b))+b);sys.stdout.buffer.flush()
frame(bytes([0]))
h=sys.stdin.buffer.read(28)
number,w,height,n=struct.unpack('<QIIQ',h[4:])
sys.stdin.buffer.read(n)
answer=bytes([2])+struct.pack('<QI',number,0)
frame(answer)
sys.stdin.buffer.read()
frame(answer)
"#;
        let mut runner = Runner::new(
            vec![PYTHON.into(), "-c".into(), script.into()],
            Duration::from_secs(120),
            64,
        )?;
        assert_eq!(
            runner.recognize(8, 8, &[0; 64])?,
            PageResult::Lines(Vec::new())
        );
        assert!(!runner.finish()?);
        assert!(runner.running.is_none());
        Ok(())
    }
    #[cfg(target_os = "linux")]
    fn extra_answer(timing: &str) {
        let folder =
            std::env::temp_dir().join(format!("jsr-extra-{}-{timing}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let script = r#"
import os,pathlib,struct,sys
folder=pathlib.Path(sys.argv[1]); timing=sys.argv[2]
if timing=='idle':
    os.mkfifo(folder/'release'); os.mkfifo(folder/'sent')
(folder/'pid').write_text(str(os.getpid()))
def frame(b): return struct.pack('<Q',len(b))+b
def page():
    h=sys.stdin.buffer.read(20)
    if len(h)!=20: sys.exit(0)
    if h[:4]==b'P3RQ':
        h+=sys.stdin.buffer.read(8)
        number,w,hgt,n=struct.unpack('<QIIQ',h[4:])
    else:
        w,hgt,n=struct.unpack('<IIQ',h[4:]); number=None
    sys.stdin.buffer.read(n)
    return number
def answer(number):
    return frame(bytes([2])+(struct.pack('<Q',number) if number is not None else b'')+bytes(4))
sys.stdout.buffer.write(frame(bytes([0]))); sys.stdout.buffer.flush()
number=page(); sys.stdout.buffer.write(answer(number)); sys.stdout.buffer.flush()
number=page(); first=answer(number)
sys.stdout.buffer.write(first+(first if timing=='together' else b'')); sys.stdout.buffer.flush()
if timing=='idle':
    with (folder/'release').open('rb') as release: assert release.read(1)==b'R'
    with (folder/'sent').open('wb'):
        sys.stdout.buffer.write(first); sys.stdout.buffer.flush()
if timing=='late':
    page(); sys.stdout.buffer.write(first); sys.stdout.buffer.flush()
sys.stdin.buffer.read()
"#;
        let mut owner = Runner::new(
            vec![
                PYTHON.into(),
                "-c".into(),
                script.into(),
                folder.as_os_str().into(),
                timing.into(),
            ],
            Duration::from_secs(120), // Stall guard only; protocol order decides the result.
            64,
        )
        .unwrap();
        let warmup = owner.recognize(8, 8, &[0; 64]).unwrap();
        let first = owner.recognize(8, 8, &[1; 64]).unwrap();
        let pid = std::fs::read_to_string(folder.join("pid")).unwrap();
        let process = std::path::PathBuf::from(format!("/proc/{pid}"));
        if timing == "idle" {
            std::fs::File::create(folder.join("release"))
                .unwrap()
                .write_all(b"R")
                .unwrap();
            let mut sent = [0];
            // EOF means the duplicate was flushed, or the reader already killed it.
            assert_eq!(
                std::fs::File::open(folder.join("sent"))
                    .unwrap()
                    .read(&mut sent)
                    .unwrap(),
                0
            );
        }
        let result = if matches!(first, PageResult::Lines(_)) {
            owner.recognize(8, 8, &[2; 64]).unwrap()
        } else {
            assert_eq!(first, PageResult::Died);
            PageResult::Died
        };
        let reaped = !process.exists();
        owner.close().unwrap();
        std::fs::remove_dir_all(folder).unwrap();
        assert_eq!(warmup, PageResult::Lines(vec![]));
        if timing != "together" {
            assert_eq!(first, PageResult::Lines(vec![]));
        }
        assert_eq!(result, PageResult::Died, "extra answer {timing}");
        assert!(reaped, "failed child must be reaped before returning");
    }
    #[test]
    #[cfg(target_os = "linux")]
    fn runner_extra_answer_together() {
        extra_answer("together");
    }
    #[test]
    #[cfg(target_os = "linux")]
    fn runner_extra_answer_idle() {
        extra_answer("idle");
    }
    #[test]
    #[cfg(target_os = "linux")]
    fn runner_extra_answer_late() {
        extra_answer("late");
    }
    #[test]
    fn runner_rejects_oversized_frame_before_reading_body() {
        let mut prefix = ((MAX_ANSWER_BYTES + 1) as u64)
            .to_le_bytes()
            .as_slice()
            .to_vec();
        prefix.push(0);
        let mut input = std::io::Cursor::new(prefix);
        assert!(frame(&mut input, MAX_ANSWER_BYTES).is_err());
        assert_eq!(input.position(), 8);
    }
    #[test]
    fn runner_lines_keep_values_and_reject_malformed_values() {
        let mut b = vec![2];
        b.extend(1u32.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        b.extend(b"x");
        for f in [1f32, 2., 9., 2., 9., 8., 1., 8., 0.75] {
            b.extend(f.to_le_bytes());
        }
        let lines = decode(&b).unwrap();
        assert_eq!(
            lines,
            vec![Line {
                text: "x".into(),
                corners: [[1., 2.], [9., 2.], [9., 8.], [1., 8.]],
                confidence: 0.75
            }]
        );
        b.extend(b"trailing");
        assert!(decode(&b).is_err());
        assert!(decode(&[2, 0, 0, 0, 0]).unwrap().is_empty());
        assert!(decode(&[255]).is_err());
    }
}
