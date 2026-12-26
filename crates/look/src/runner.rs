//! The exchange with `jsr-embed look` over the shared pipe transport.
use crate::{DIMENSIONS, MAKER, MAX_BATCH, MAX_PIXELS, MAX_QUESTION_BYTES, plant};
use jsr_runner_transport::{Error, Faults, FrameLimit, Process, Protocol};
use std::{
    ffi::OsString,
    fmt,
    time::{Duration, Instant},
};

const MAX_REASON: usize = 65_536;
const CLOSE: Duration = Duration::from_secs(2);
/// For one request of pictures. One picture took 1.3 to 2.6 s on one core.
pub const ANSWER_SECONDS: u64 = 60;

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
            Self::NotStarted(why) => write!(f, "picture model not started: {why}"),
            Self::Timeout => f.write_str("picture model did not answer in time"),
            Self::Broken(why) => write!(f, "picture model failed: {why}"),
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

/// What the model is asked about.
pub enum Passage<'a> {
    /// Width, height and three bytes for each pixel, row by row.
    Picture(u32, u32, &'a [u8]),
    Question(&'a str),
}

impl Passage<'_> {
    fn write(&self, out: &mut Vec<u8>) -> Option<()> {
        let start = out.len();
        out.extend([0; 4]);
        match *self {
            Self::Picture(width, height, rgb) => {
                let pixels = u64::from(width) * u64::from(height);
                if pixels == 0 || pixels > MAX_PIXELS || pixels * 3 != rgb.len() as u64 {
                    return None;
                }
                out.push(b'p');
                out.extend(width.to_le_bytes());
                out.extend(height.to_le_bytes());
                out.extend(rgb);
            }
            Self::Question(text) => {
                if text.len() > MAX_QUESTION_BYTES {
                    return None;
                }
                out.push(b'q');
                out.extend(text.as_bytes());
            }
        }
        let length = u32::try_from(out.len() - start - 4).ok()?;
        out[start..start + 4].copy_from_slice(&length.to_le_bytes());
        Some(())
    }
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
            answer: limit(1 + 8 + MAX_REASON),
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

    /// The directions of up to `MAX_BATCH` passages, confirmed by an empty exchange after them.
    pub fn ask(
        &mut self,
        passages: &[Passage<'_>],
        end: Instant,
    ) -> Result<Vec<[f32; DIMENSIONS]>, Failure> {
        let result = (|| {
            if !self.admitted || passages.len() > MAX_BATCH {
                return Err(Failure::Broken("not ready for this request".into()));
            }
            let answer = self.exchange(passages, end)?;
            if !plant("look-unconfirmed-answer-kept") {
                self.exchange(&[], end)?;
            }
            Ok(answer)
        })();
        if result.is_err() {
            self.process.close(true);
        }
        result
    }

    fn exchange(
        &mut self,
        passages: &[Passage<'_>],
        end: Instant,
    ) -> Result<Vec<[f32; DIMENSIONS]>, Failure> {
        let number = self.process.next_number().map_err(failure)?;
        let mut out = b"EMRQ".to_vec();
        out.extend(number.to_le_bytes());
        out.extend((passages.len() as u32).to_le_bytes());
        for passage in passages {
            passage
                .write(&mut out)
                .ok_or_else(|| Failure::Broken("a passage outside the bounds".into()))?;
        }
        let bytes = self
            .process
            .exchange(out, end, |_, _, _| Error::Timeout)
            .map_err(failure)?;
        answer(&bytes, number, passages.len())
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
    if *kind != 0 || (maker != MAKER && !plant("look-other-model-admitted")) {
        return Err("another program or model answered".into());
    }
    if before != after || !libraries.iter().any(|known| known == before) {
        return Err("the runtime library is not one of the known ones".into());
    }
    Ok(())
}

fn answer(bytes: &[u8], number: u64, count: usize) -> Result<Vec<[f32; DIMENSIONS]>, Failure> {
    let broken = |why: &str| Failure::Broken(why.into());
    let mut body = Body(bytes);
    let kind = body.take(1).ok_or_else(|| broken("empty answer"))?[0];
    if body.take(8) != Some(&number.to_le_bytes()) {
        return Err(broken("an answer to another request"));
    }
    if kind == 3 {
        return Err(broken(&String::from_utf8_lossy(body.0)));
    }
    if kind != 2 || body.u32() != Some(count as u32) {
        return Err(broken("another kind of answer"));
    }
    let mut rows = Vec::with_capacity(count);
    for _ in 0..count {
        let _tokens = body.u32();
        let row = (body.u32() == Some(DIMENSIONS as u32))
            .then(|| body.take(DIMENSIONS * 4))
            .flatten()
            .ok_or_else(|| broken("a direction of another width"))?;
        let mut values = [0f32; DIMENSIONS];
        for (value, bytes) in values.iter_mut().zip(row.as_chunks::<4>().0) {
            *value = f32::from_le_bytes(*bytes);
        }
        let length = values.iter().map(|v| v * v).sum::<f32>().sqrt();
        let one = (0.999..=1.001).contains(&length);
        if !one && !plant("look-direction-unchecked") {
            return Err(broken("a direction without length one"));
        }
        rows.push(values);
    }
    if !body.0.is_empty() {
        return Err(broken("more than the answer"));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(number: u64, rows: &[[f32; DIMENSIONS]]) -> Vec<u8> {
        let mut out = vec![2];
        out.extend(number.to_le_bytes());
        out.extend((rows.len() as u32).to_le_bytes());
        for row in rows {
            out.extend(5u32.to_le_bytes());
            out.extend((DIMENSIONS as u32).to_le_bytes());
            out.extend(row.iter().flat_map(|v| v.to_le_bytes()));
        }
        out
    }

    #[test]
    fn only_the_answer_to_this_request_in_full_counts() {
        let mut row = [0f32; DIMENSIONS];
        row[3] = 1.0;
        let good = frame(4, &[row, row]);
        assert_eq!(answer(&good, 4, 2), Ok(vec![row, row]));
        assert!(answer(&good, 5, 2).is_err());
        assert!(answer(&good, 4, 1).is_err());
        assert!(answer(&good[..good.len() - 1], 4, 2).is_err());
        assert!(answer(&[good.clone(), vec![0]].concat(), 4, 2).is_err());
        row[3] = 0.5;
        assert!(answer(&frame(4, &[row]), 4, 1).is_err());
        row[3] = f32::NAN;
        assert!(answer(&frame(4, &[row]), 4, 1).is_err());
        assert_eq!(
            answer(&[&[3][..], &4u64.to_le_bytes(), b"no"].concat(), 4, 1),
            Err(Failure::Broken("no".into()))
        );
    }

    #[test]
    fn only_the_known_model_and_runtime_are_admitted() {
        let ready = |maker: &str, before: u8, after: u8| {
            let mut out = vec![0];
            for text in [maker, "onnxruntime 1"] {
                out.extend((text.len() as u32).to_le_bytes());
                out.extend(text.as_bytes());
            }
            out.extend([before; 32]);
            out.extend([after; 32]);
            out.extend(1u32.to_le_bytes());
            out
        };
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
        let mut row = [0f32; DIMENSIONS];
        row[3] = 1.0;
        let framed = |body: Vec<u8>| [&(body.len() as u64).to_le_bytes()[..], &body].concat();
        let mut ready = vec![0];
        for text in [MAKER, "runtime"] {
            ready.extend((text.len() as u32).to_le_bytes());
            ready.extend(text.as_bytes());
        }
        ready.extend([7; 64]);
        let dir = std::env::temp_dir().join(format!("jsr-look-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, bytes) in [
            ("ready", ready),
            ("1", frame(1, &[row])),
            ("2", frame(2, &[])),
        ] {
            std::fs::write(dir.join(name), framed(bytes)).unwrap();
        }
        // A request of one question of one letter takes 22 bytes, an empty one 16.
        let ask = |rest: &str| {
            let script = format!("cat ready; head -c 22 >/dev/null; cat 1; {rest}");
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
            runner.ask(&[Passage::Question("a")], end)
        };
        let alive = ask("head -c 16 >/dev/null; cat 2; cat >/dev/null");
        let gone = ask("exit 0");
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(alive, Ok(vec![row]));
        assert!(gone.is_err());
    }

    #[test]
    fn a_passage_outside_the_bounds_is_not_sent() {
        let written = |passage: Passage<'_>| {
            let mut out = Vec::new();
            passage.write(&mut out).map(|()| out)
        };
        assert_eq!(
            written(Passage::Picture(1, 1, &[1, 2, 3])).unwrap(),
            [12, 0, 0, 0, b'p', 1, 0, 0, 0, 1, 0, 0, 0, 1, 2, 3]
        );
        assert_eq!(
            written(Passage::Question("a")).unwrap(),
            [2, 0, 0, 0, b'q', b'a']
        );
        assert!(written(Passage::Picture(1, 1, &[1, 2])).is_none());
        assert!(written(Passage::Picture(0, 1, &[])).is_none());
        assert!(written(Passage::Picture(1001, 1000, &[0; 3_003_000])).is_none());
        assert!(written(Passage::Question(&"a".repeat(MAX_QUESTION_BYTES + 1))).is_none());
    }
}
