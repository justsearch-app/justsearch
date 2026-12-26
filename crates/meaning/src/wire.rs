use crate::{DIMENSIONS, Hash, MAKER, MAX_PASSAGE_BYTES, MAX_TOKENS, norm_error, plant};
use std::{fmt, time::Instant};

pub const MAX_BATCH: usize = 16;
/// The most workers one model program may compute with (`threads`).
pub const MAX_THREADS: u32 = 8;
const MAX_REASON: usize = 65_536;
pub(crate) const MAX_VECTOR_PAYLOAD: usize = 1 + 8 + 4 + MAX_BATCH * (8 + DIMENSIONS * 4);
pub const MAX_REPLY_PAYLOAD: usize = 1 + 8 + MAX_REASON;
pub const MAX_READY_PAYLOAD: usize = 1 + MAX_REASON;
pub const STARTUP_SECONDS: u64 = 60;
pub const REQUEST_SECONDS: u64 = 30;
pub const CLOSE_SECONDS: u64 = 5;

// ONNX Runtime 1.31.1 CPU, admitted by the B8 sameness check on Linux x86-64.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub const ADMITTED_LIBRARIES: &[Hash] = &[[
    0xfc, 0x44, 0x11, 0x2f, 0xbe, 0x06, 0xd7, 0xd6, 0x89, 0xc5, 0x7e, 0x11, 0xd3, 0x86, 0x20, 0x31,
    0xf6, 0x47, 0x11, 0x00, 0x7e, 0x4e, 0xe0, 0x20, 0xf8, 0xee, 0xd5, 0x18, 0x5f, 0xd2, 0xc1, 0xd3,
]];
// ONNX Runtime 1.31.1 CPU (Microsoft's release onnxruntime-win-x64-1.31.1, onnxruntime.dll),
// admitted by the B8 sameness check on Windows x86-64 (the step's Windows run, K15).
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub const ADMITTED_LIBRARIES: &[Hash] = &[[
    0xcb, 0x2f, 0xa5, 0x18, 0xb1, 0x83, 0x56, 0x61, 0x7f, 0x6f, 0x9f, 0x46, 0x0c, 0x01, 0x25, 0x01,
    0xda, 0x28, 0x19, 0xec, 0x7e, 0x5c, 0x1d, 0x80, 0xbd, 0x8f, 0x5d, 0xe2, 0x04, 0x92, 0xdb, 0x0c,
]];
#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "windows", target_arch = "x86_64")
)))]
pub const ADMITTED_LIBRARIES: &[Hash] = &[];

pub trait Start {
    type Runner: Transport;

    /// Start one runner and obtain its first framed payload within STARTUP_SECONDS.
    /// Apply MAX_READY_PAYLOAD before reading a frame body. On error the implementation
    /// has already ended the process, or reports its survival via Closing.
    fn start(&mut self, threads: u32) -> Result<(Self::Runner, Vec<u8>), LaunchError>;
}

/// A search can give up waiting for readiness without ending an in-progress launch.
pub trait SearchStart: Start {
    fn start_before(
        &mut self,
        threads: u32,
        deadline: Instant,
    ) -> Result<Option<Launched<Self::Runner>>, LaunchError>;

    fn exchange_before(
        runner: &mut Self::Runner,
        request: &[u8],
        deadline: Instant,
    ) -> Result<Vec<u8>, ExchangeError>;
}

pub struct Launched<R> {
    pub runner: R,
    pub ready: Vec<u8>,
}

pub trait Transport {
    fn begin_group(&mut self) {}

    /// Send the raw EMRQ frame and read exactly one output payload within REQUEST_SECONDS,
    /// bounded by MAX_REPLY_PAYLOAD before allocation. Detect unsolicited output, including
    /// bytes pending from an earlier exchange. Classify incomplete and excessive frames.
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, ExchangeError>;

    /// End the process and its readers within CLOSE_SECONDS, killing it on a failed exchange
    /// (abort) or if closing input fails to end it in time. Report any closing anomaly.
    fn end(self, abort: bool) -> Closing;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Closing {
    Clean,
    /// A diagnostic for an anomaly when the runner is confirmed gone.
    Ended(String),
    /// A diagnostic including the executable and PID when the runner may still be alive.
    Survived(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchError {
    /// Whether a child process was started before readiness failed.
    pub started: bool,
    pub reason: String,
    pub closing: Closing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartupError {
    NotStarted(String),
    RuntimeNotLoadable(String),
    RuntimeNotAdmitted,
}

impl fmt::Display for StartupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotStarted(reason) => write!(f, "runner not started: {reason}"),
            Self::RuntimeNotLoadable(reason) => write!(f, "runtime not loadable: {reason}"),
            Self::RuntimeNotAdmitted => write!(f, "runtime not admitted for {MAKER}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExchangeError {
    Died,
    Timeout,
    Partial,
    Oversize,
    Extra,
    Wrong,
    Refused(String),
}

impl fmt::Display for ExchangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Died | Self::Partial => f.write_str("model died"),
            Self::Timeout => write!(f, "model did not answer within {REQUEST_SECONDS} s"),
            Self::Wrong | Self::Oversize | Self::Extra | Self::Refused(_) => {
                f.write_str("model answered wrongly")
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuestionError {
    Startup(StartupError),
    Exchange(ExchangeError),
    StillStarting,
    Deadline,
}

impl fmt::Display for QuestionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Startup(error) => error.fmt(f),
            Self::Exchange(ExchangeError::Timeout) => ExchangeError::Timeout.fmt(f),
            Self::Exchange(ExchangeError::Refused(reason)) => write!(f, "model failed: {reason}"),
            Self::Exchange(error) => write!(f, "model failed: {error}"),
            Self::StillStarting | Self::Deadline => f.write_str("model did not answer within 3 s"),
        }
    }
}

impl std::error::Error for QuestionError {}

#[derive(Clone, Debug, PartialEq)]
pub struct Vector {
    pub tokens: u32,
    pub numbers: [f32; DIMENSIONS],
}

struct Active<T> {
    runner: T,
    runtime: String,
    number: u64,
}

/// Owner of at most one transport. A command can reuse it across confirmed questions.
pub struct Session<'a, F: Start> {
    factory: F,
    active: Option<Active<F::Runner>>,
    threads: u32,
    admitted: &'a [Hash],
    survived: bool,
    diagnostics: Vec<String>,
    pub(crate) starts: u64,
    pub(crate) requests: u64,
}

impl<'a, F: Start> Session<'a, F> {
    pub fn new(factory: F, threads: u32, admitted: &'a [Hash]) -> Self {
        Self {
            factory,
            active: None,
            threads,
            admitted,
            survived: false,
            diagnostics: Vec::new(),
            starts: 0,
            requests: 0,
        }
    }

    pub fn survived(&self) -> bool {
        self.survived
    }

    pub fn take_diagnostics(&mut self) -> Vec<String> {
        std::mem::take(&mut self.diagnostics)
    }

    /// Return a vector after its empty confirmation exchange. The caller provides the
    /// bounded question as typed, and owns command-wide fallback and restart limits.
    pub fn question(&mut self, text: &str) -> Result<Vector, QuestionError> {
        if text.len() > MAX_PASSAGE_BYTES {
            return Err(QuestionError::Exchange(ExchangeError::Wrong));
        }
        self.ready().map_err(QuestionError::Startup)?;
        let mut vectors = self.confirmed(&[text]).map_err(QuestionError::Exchange)?;
        vectors
            .pop()
            .ok_or(QuestionError::Exchange(ExchangeError::Wrong))
    }

    /// The deadline covers readiness, the question exchange and its confirmation.
    pub fn question_before(
        &mut self,
        text: &str,
        deadline: Instant,
    ) -> Result<Vector, QuestionError>
    where
        F: SearchStart,
    {
        if text.len() > MAX_PASSAGE_BYTES {
            return Err(QuestionError::Exchange(ExchangeError::Wrong));
        }
        if !self.active() {
            self.can_start().map_err(QuestionError::Startup)?;
            let launch = self.factory.start_before(self.threads, deadline);
            match launch {
                Ok(None) => return Err(QuestionError::StillStarting),
                Ok(Some(launched)) => self.admit(launched.runner, &launched.ready),
                Err(error) => Err(self.launch_failed(error)),
            }
            .map_err(QuestionError::Startup)?;
        }
        let result = self.confirm(&[text], |runner, request| {
            F::exchange_before(runner, request, deadline)
        });
        if result.is_err()
            && !(result == Err(ExchangeError::Timeout)
                && plant("search-silent-model-keeps-running"))
        {
            self.end(true);
        }
        let mut vectors = result.map_err(|error| {
            if error == ExchangeError::Timeout {
                QuestionError::Deadline
            } else {
                QuestionError::Exchange(error)
            }
        })?;
        vectors
            .pop()
            .ok_or(QuestionError::Exchange(ExchangeError::Wrong))
    }

    pub fn close(&mut self) {
        self.end(false);
    }

    pub(crate) fn active(&self) -> bool {
        self.active.is_some()
    }

    pub(crate) fn ready(&mut self) -> Result<(), StartupError> {
        if self.active() {
            return Ok(());
        }
        self.can_start()?;
        match self.factory.start(self.threads) {
            Ok((runner, bytes)) => self.admit(runner, &bytes),
            Err(error) => Err(self.launch_failed(error)),
        }
    }

    fn can_start(&self) -> Result<(), StartupError> {
        if self.survived {
            return Err(StartupError::NotStarted("previous runner survived".into()));
        }
        if !(1..=MAX_THREADS).contains(&self.threads) {
            return Err(StartupError::NotStarted(format!(
                "threads must be 1 to {MAX_THREADS}"
            )));
        }
        Ok(())
    }

    fn launch_failed(&mut self, error: LaunchError) -> StartupError {
        self.starts += u64::from(error.started);
        self.closing(error.closing);
        StartupError::NotStarted(error.reason)
    }

    fn admit(&mut self, runner: F::Runner, bytes: &[u8]) -> Result<(), StartupError> {
        self.starts += 1;
        match ready(bytes, self.threads, self.admitted) {
            Ok(runtime) => {
                self.active = Some(Active {
                    runner,
                    runtime,
                    number: 0,
                });
                Ok(())
            }
            Err(e) => {
                self.closing(runner.end(true));
                Err(e)
            }
        }
    }

    pub(crate) fn notes(&self) -> String {
        self.active.as_ref().map_or_else(String::new, |active| {
            format!("{}; threads={}; device=cpu", active.runtime, self.threads)
        })
    }

    pub(crate) fn confirmed(&mut self, texts: &[&str]) -> Result<Vec<Vector>, ExchangeError> {
        if let Some(active) = &mut self.active {
            active.runner.begin_group();
        }
        let result = self.confirm(texts, Transport::exchange);
        if result.is_err() {
            self.end(true);
        }
        result
    }

    fn confirm(
        &mut self,
        texts: &[&str],
        mut exchange: impl FnMut(&mut F::Runner, &[u8]) -> Result<Vec<u8>, ExchangeError>,
    ) -> Result<Vec<Vector>, ExchangeError> {
        let mut vectors = Vec::with_capacity(texts.len());
        for batch in texts.chunks(MAX_BATCH) {
            match self.send(batch, &mut exchange) {
                Ok(rows) => vectors.extend(rows),
                Err(error) if accepts_unframed(&error) => {
                    vectors.resize_with(texts.len(), substitute);
                    self.end(true);
                    return Ok(vectors);
                }
                Err(error) => return Err(error),
            }
        }
        if let Err(e) = self.send(&[], &mut exchange) {
            let accept = match e {
                ExchangeError::Died => plant("meaning-eof-confirms-answer"),
                ExchangeError::Timeout => plant("meaning-timeout-confirms-answer"),
                ExchangeError::Extra => {
                    plant("meaning-unconfirmed-answer-kept") || accepts_unframed(&e)
                }
                _ => plant("meaning-unconfirmed-answer-kept"),
            };
            if !accept {
                return Err(e);
            }
            self.end(true);
        } else if plant("meaning-late-output-revokes-previous") {
            self.send(&[], &mut exchange)?;
        }
        Ok(vectors)
    }

    fn send(
        &mut self,
        texts: &[&str],
        exchange: impl FnOnce(&mut F::Runner, &[u8]) -> Result<Vec<u8>, ExchangeError>,
    ) -> Result<Vec<Vector>, ExchangeError> {
        let active = self.active.as_mut().ok_or(ExchangeError::Died)?;
        let number = active.number.checked_add(1).ok_or(ExchangeError::Wrong)?;
        let request = request(number, texts)?;
        active.number = number;
        self.requests += 1;
        let answer = exchange(&mut active.runner, &request)?;
        response(&answer, number, texts.len())
    }

    fn end(&mut self, abort: bool) {
        if let Some(active) = self.active.take() {
            self.closing(active.runner.end(abort));
        }
    }

    fn closing(&mut self, result: Closing) {
        match result {
            Closing::Clean => {}
            Closing::Ended(reason) => self.diagnostics.push(reason),
            Closing::Survived(reason) => {
                self.survived = !plant("meaning-restart-after-surviving-runner");
                self.diagnostics.push(reason);
            }
        }
    }
}

impl<F: Start> Drop for Session<'_, F> {
    fn drop(&mut self) {
        self.close();
    }
}

pub(crate) fn request(number: u64, texts: &[&str]) -> Result<Vec<u8>, ExchangeError> {
    if texts.len() > MAX_BATCH || texts.iter().any(|s| s.len() > MAX_PASSAGE_BYTES) {
        return Err(ExchangeError::Wrong);
    }
    let mut out = Vec::with_capacity(16 + texts.iter().map(|s| s.len() + 4).sum::<usize>());
    out.extend(b"EMRQ");
    out.extend(number.to_le_bytes());
    out.extend((texts.len() as u32).to_le_bytes());
    for text in texts {
        out.extend((text.len() as u32).to_le_bytes());
        out.extend(text.as_bytes());
    }
    Ok(out)
}

struct Payload<'a>(&'a [u8]);

impl<'a> Payload<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (value, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(value)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn string(&mut self) -> Option<&'a str> {
        let n = self.u32()? as usize;
        std::str::from_utf8(self.take(n)?).ok()
    }
    fn reason(&self) -> Option<&'a str> {
        (self.0.len() <= MAX_REASON)
            .then(|| std::str::from_utf8(self.0).ok())
            .flatten()
    }
}

pub(crate) struct Ready<'a> {
    maker: &'a str,
    runtime: &'a str,
    before: &'a [u8],
    after: &'a [u8],
    threads: u32,
}

pub(crate) fn parse_ready(bytes: &[u8]) -> Result<Ready<'_>, StartupError> {
    let invalid = || StartupError::NotStarted("invalid ready frame".into());
    if bytes.len() > MAX_READY_PAYLOAD {
        return Err(invalid());
    }
    let (kind, rest) = bytes.split_first().ok_or_else(invalid)?;
    let mut body = Payload(rest);
    if *kind == 1 {
        return Err(StartupError::RuntimeNotLoadable(
            body.reason().ok_or_else(invalid)?.into(),
        ));
    }
    if *kind != 0 {
        return Err(invalid());
    }
    let maker = body
        .string()
        .filter(|s| !s.is_empty())
        .ok_or_else(invalid)?;
    let runtime = body
        .string()
        .filter(|s| !s.is_empty())
        .ok_or_else(invalid)?;
    let before = body.take(32).ok_or_else(invalid)?;
    let after = body.take(32).ok_or_else(invalid)?;
    let threads = body
        .u32()
        .filter(|n| (1..=MAX_THREADS).contains(n))
        .ok_or_else(invalid)?;
    if !body.0.is_empty() {
        return Err(invalid());
    }
    Ok(Ready {
        maker,
        runtime,
        before,
        after,
        threads,
    })
}

fn ready(bytes: &[u8], threads: u32, admitted: &[Hash]) -> Result<String, StartupError> {
    let metadata = parse_ready(bytes)?;
    if metadata.maker != MAKER || metadata.threads != threads {
        return Err(StartupError::NotStarted("invalid ready frame".into()));
    }
    let Ready {
        runtime,
        before,
        after,
        ..
    } = metadata;
    let before = if plant("meaning-search-ready-hash-before-fallback-lost") {
        after
    } else {
        before
    };
    let after = if plant("meaning-search-ready-hash-after-fallback-lost") {
        before
    } else {
        after
    };
    if before != after || !admitted.iter().any(|hash| hash == before) {
        return Err(StartupError::RuntimeNotAdmitted);
    }
    Ok(runtime.into())
}

pub(crate) fn response(
    bytes: &[u8],
    number: u64,
    count: usize,
) -> Result<Vec<Vector>, ExchangeError> {
    let (kind, rest) = bytes.split_first().ok_or(ExchangeError::Wrong)?;
    if bytes.len() > MAX_REPLY_PAYLOAD {
        return Err(ExchangeError::Oversize);
    }
    let mut body = Payload(rest);
    if *kind == 3 && body.u64() == Some(number) {
        return Err(ExchangeError::Refused(
            body.reason().ok_or(ExchangeError::Wrong)?.into(),
        ));
    }
    if *kind != 2 || bytes.len() > MAX_VECTOR_PAYLOAD {
        return Err(ExchangeError::Wrong);
    }
    match vector_body(body, number, count) {
        Ok(rows) => Ok(rows),
        Err(fault) if plant(fault) => Ok(vec![substitute(); count]),
        Err(_) => Err(ExchangeError::Wrong),
    }
}

fn vector_body(
    mut body: Payload<'_>,
    number: u64,
    count: usize,
) -> Result<Vec<Vector>, &'static str> {
    if body.u64() != Some(number) {
        return Err("meaning-accept-bad-number");
    }
    if body.u32() != Some(count as u32) {
        return Err("meaning-accept-bad-count");
    }
    let mut rows = Vec::with_capacity(count);
    for _ in 0..count {
        let tokens = body.u32().ok_or("meaning-accept-bad-length")?;
        if tokens < 2 {
            return Err("meaning-accept-bad-token-low");
        }
        if tokens > MAX_TOKENS {
            return Err("meaning-accept-bad-token-high");
        }
        if body.u32() != Some(DIMENSIONS as u32) {
            return Err("meaning-accept-bad-length");
        }
        let mut numbers = [0.0; DIMENSIONS];
        for value in &mut numbers {
            *value = f32::from_bits(body.u32().ok_or("meaning-accept-bad-length")?);
            if value.is_nan() {
                return Err("meaning-accept-bad-nan");
            }
            if !value.is_finite() {
                return Err("meaning-accept-bad-inf");
            }
        }
        if norm_error(&numbers) > 1e-3 {
            return Err("meaning-accept-bad-norm");
        }
        rows.push(Vector { tokens, numbers });
    }
    if !body.0.is_empty() {
        return Err("meaning-accept-bad-length");
    }
    Ok(rows)
}

fn accepts_unframed(error: &ExchangeError) -> bool {
    match error {
        ExchangeError::Partial => plant("meaning-accept-bad-partial"),
        ExchangeError::Oversize => plant("meaning-accept-bad-oversize"),
        ExchangeError::Extra => plant("meaning-accept-bad-extra"),
        _ => false,
    }
}

fn substitute() -> Vector {
    let mut numbers = [0.0; DIMENSIONS];
    numbers[0] = 1.0;
    Vector { tokens: 2, numbers }
}
