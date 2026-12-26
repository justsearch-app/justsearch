//! The exchange with `jsr-embed listen` over the shared pipe transport.
use crate::{MAKER, MINUTE, RATE, plant};
use jsr_runner_transport::{Error, Faults, FrameLimit, Process, Protocol};
use std::{
    ffi::OsString,
    fmt,
    time::{Duration, Instant},
};

const MAX_REASON: usize = 65_536;
/// A minute of quick speech has some 250 words, 2 kB; each comes with 12 bytes of numbers.
const MAX_ANSWER: usize = 1 << 20;
const CLOSE: Duration = Duration::from_secs(2);
/// For one minute of sound. It took 8 s on one core.
pub const ANSWER_SECONDS: u64 = 120;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The program did not start or is not the one expected; the reason is for the details.
    NotStarted(String),
    /// It did not answer in time, or not yet.
    Timeout,
    /// It ended, refused or answered with something else.
    Broken(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotStarted(why) => write!(f, "speech model not started: {why}"),
            Self::Timeout => f.write_str("speech model did not answer in time"),
            Self::Broken(why) => write!(f, "speech model failed: {why}"),
        }
    }
}
impl std::error::Error for Failure {}

fn failure(error: Error) -> Failure {
    match error {
        Error::Timeout => Failure::Timeout,
        error => Failure::Broken(error.to_string()),
    }
}

/// One word and the millisecond of the piece in which it begins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub start: u32,
    pub text: String,
}

/// One running model program. Any failed exchange ends it.
pub struct Runner {
    process: Process<Vec<u8>>,
    admitted: bool,
}

impl Runner {
    pub fn start(argv: &[OsString]) -> Result<Self, Failure> {
        let limit = |total| FrameLimit { total, kind: None };
        let protocol = Protocol {
            startup: limit(1 + MAX_REASON),
            answer: limit(MAX_ANSWER),
            decode: Ok,
            eager_reap: true,
        };
        Process::spawn(argv, protocol, CLOSE, Faults::default())
            .map(|process| Self {
                process,
                admitted: false,
            })
            .map_err(|error| Failure::NotStarted(error.reason))
    }

    /// Wait until the model is loaded: `Timeout` leaves it loading. `libraries` are the runtimes
    /// known to compute the same numbers.
    pub fn ready(&mut self, end: Instant, libraries: &[[u8; 32]]) -> Result<(), Failure> {
        if self.admitted {
            return Ok(());
        }
        let bytes = self.process.ready(end).map_err(|error| match error {
            Error::Timeout => Failure::Timeout,
            error => Failure::NotStarted(error.to_string()),
        })?;
        admitted(&bytes, libraries).map_err(Failure::NotStarted)?;
        self.admitted = true;
        Ok(())
    }

    /// The words said in up to a minute of sound, confirmed by an empty exchange after them.
    pub fn ask(&mut self, samples: &[i16], end: Instant) -> Result<Vec<Word>, Failure> {
        let result = (|| {
            if !self.admitted || samples.len() > MINUTE {
                return Err(Failure::Broken("not ready for this request".into()));
            }
            let words = self.exchange(&[samples], end)?;
            if !plant("listen-unconfirmed-answer-kept") {
                self.exchange(&[], end)?;
            }
            Ok(words)
        })();
        if result.is_err() {
            self.process.close(true);
        }
        result
    }

    fn exchange(&mut self, pieces: &[&[i16]], end: Instant) -> Result<Vec<Word>, Failure> {
        let number = self.process.next_number().map_err(failure)?;
        let mut out = b"EMRQ".to_vec();
        out.extend(number.to_le_bytes());
        out.extend((pieces.len() as u32).to_le_bytes());
        for samples in pieces {
            out.extend((samples.len() as u32 * 2).to_le_bytes());
            out.extend(samples.iter().flat_map(|v| v.to_le_bytes()));
        }
        let bytes = self
            .process
            .exchange(out, end, |_, _, _| Error::Timeout)
            .map_err(failure)?;
        answer(&bytes, number, pieces)
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.process.close(false);
    }
}

struct Body<'a>(&'a [u8]);
impl<'a> Body<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (value, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(value)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn text(&mut self) -> Option<&'a str> {
        let n = self.u32()? as usize;
        std::str::from_utf8(self.take(n)?).ok()
    }
}

fn admitted(bytes: &[u8], libraries: &[[u8; 32]]) -> Result<(), String> {
    let (kind, rest) = bytes.split_first().ok_or("empty answer")?;
    if *kind == 1 {
        return Err(String::from_utf8_lossy(rest).into_owned());
    }
    let mut body = Body(rest);
    let (maker, _runtime) = body.text().zip(body.text()).ok_or("another answer")?;
    let (before, after) = body.take(32).zip(body.take(32)).ok_or("another answer")?;
    if *kind != 0 || (maker != MAKER && !plant("listen-other-model-admitted")) {
        return Err("another program or model answered".into());
    }
    if before != after || !libraries.iter().any(|known| known == before) {
        return Err("the runtime library is not one of the known ones".into());
    }
    Ok(())
}

fn answer(bytes: &[u8], number: u64, pieces: &[&[i16]]) -> Result<Vec<Word>, Failure> {
    let broken = |why: &str| Failure::Broken(why.into());
    let mut body = Body(bytes);
    let kind = body.take(1).ok_or_else(|| broken("empty answer"))?[0];
    if body.take(8) != Some(&number.to_le_bytes()) {
        return Err(broken("an answer to another request"));
    }
    if kind == 3 {
        return Err(broken(&String::from_utf8_lossy(body.0)));
    }
    if kind != 2 || body.u32() != Some(pieces.len() as u32) {
        return Err(broken("another kind of answer"));
    }
    let mut words: Vec<Word> = Vec::new();
    for samples in pieces {
        let length = (samples.len() as u64 * 1000).div_ceil(u64::from(RATE));
        let count = body.u32().ok_or_else(|| broken("no number of words"))?;
        for _ in 0..count {
            let word = (|| {
                let (start, end) = (body.u32()?, body.u32()?);
                let text = body.text()?;
                let before = words.last().map_or(0, |word| word.start);
                let whole = !text.is_empty() && !text.contains(char::is_whitespace);
                (before <= start && start <= end && u64::from(end) <= length && whole
                    || plant("listen-times-unchecked"))
                .then(|| Word {
                    start,
                    text: text.into(),
                })
            })();
            words.push(word.ok_or_else(|| broken("a word out of form or outside the sound"))?);
        }
    }
    if !body.0.is_empty() {
        return Err(broken("more than the answer"));
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(number: u64, pieces: &[&[(u32, u32, &str)]]) -> Vec<u8> {
        let mut out = vec![2];
        out.extend(number.to_le_bytes());
        out.extend((pieces.len() as u32).to_le_bytes());
        for words in pieces {
            out.extend((words.len() as u32).to_le_bytes());
            for (start, end, text) in *words {
                for n in [*start, *end, text.len() as u32] {
                    out.extend(n.to_le_bytes());
                }
                out.extend(text.as_bytes());
            }
        }
        out
    }

    #[test]
    fn only_the_answer_to_this_request_in_full_counts() {
        let second: &[i16] = &[0; 16_000];
        let words = [(0, 80, "Guten"), (400, 1000, "Tag.")];
        let good = frame(4, &[&words]);
        let word = |start, text: &str| Word {
            start,
            text: text.into(),
        };
        assert_eq!(
            answer(&good, 4, &[second]),
            Ok(vec![word(0, "Guten"), word(400, "Tag.")])
        );
        assert!(answer(&good, 5, &[second]).is_err());
        assert!(answer(&good, 4, &[]).is_err());
        assert!(answer(&good[..good.len() - 1], 4, &[second]).is_err());
        assert!(answer(&[good.clone(), vec![0]].concat(), 4, &[second]).is_err());
        for bad in [
            &[(400, 480, "a"), (0, 80, "b")][..],
            &[(0, 1001, "a")],
            &[(80, 79, "a")],
            &[(0, 80, "")],
            &[(0, 80, "a b")],
        ] {
            assert!(answer(&frame(4, &[bad]), 4, &[second]).is_err(), "{bad:?}");
        }
        assert_eq!(answer(&frame(4, &[]), 4, &[]), Ok(vec![]));
        assert_eq!(
            answer(
                &[&[3][..], &4u64.to_le_bytes(), b"no"].concat(),
                4,
                &[second]
            ),
            Err(Failure::Broken("no".into()))
        );
    }

    fn ready(maker: &str, before: u8, after: u8) -> Vec<u8> {
        let mut out = vec![0];
        for text in [maker, "onnxruntime 1"] {
            out.extend((text.len() as u32).to_le_bytes());
            out.extend(text.as_bytes());
        }
        out.extend([before; 32]);
        out.extend([after; 32]);
        out.extend(1u32.to_le_bytes());
        out
    }

    #[test]
    fn only_the_known_model_and_runtime_are_admitted() {
        assert_eq!(admitted(&ready(MAKER, 7, 7), &[[7; 32]]), Ok(()));
        for (bytes, known) in [
            (ready("another", 7, 7), [7; 32]),
            (ready(MAKER, 7, 8), [7; 32]),
            (ready(MAKER, 7, 7), [9; 32]),
            (vec![1, b'x'], [7; 32]),
            (vec![], [7; 32]),
        ] {
            assert!(admitted(&bytes, &[known]).is_err());
        }
    }

    /// The program may have answered with its last breath: only one still answering counts.
    #[cfg(unix)]
    #[test]
    fn a_program_that_ends_after_its_answer_is_not_believed() {
        let framed = |body: Vec<u8>| [&(body.len() as u64).to_le_bytes()[..], &body].concat();
        let dir = std::env::temp_dir().join(format!("jsr-listen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, bytes) in [
            ("ready", ready(MAKER, 7, 7)),
            ("1", frame(1, &[&[(0, 1, "a")]])),
            ("2", frame(2, &[])),
        ] {
            std::fs::write(dir.join(name), framed(bytes)).unwrap();
        }
        // A request of 16 samples takes 52 bytes, an empty one 16.
        let ask = |rest: &str| {
            let script = format!("cat ready; head -c 52 >/dev/null; cat 1; {rest}");
            let mut runner = Runner::start(&[
                "/usr/bin/env".into(),
                "-C".into(),
                dir.clone().into(),
                "sh".into(),
                "-c".into(),
                script.into(),
            ])?;
            let end = Instant::now() + Duration::from_secs(20);
            runner.ready(end, &[[7; 32]])?;
            runner.ask(&[0; 16], end)
        };
        let alive = ask("head -c 16 >/dev/null; cat 2; cat >/dev/null");
        let gone = ask("exit 0");
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(alive.map(|words| words.len()), Ok(1));
        assert!(gone.is_err());
    }
}
