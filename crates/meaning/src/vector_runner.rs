//! The vector protocol over the shared pipe transport.
use crate::{
    Closing, ExchangeError, MAX_READY_PAYLOAD, MAX_REPLY_PAYLOAD, StartupError, Transport, Vector,
    plant,
    wire::{MAX_VECTOR_PAYLOAD, parse_ready, request, response},
};
use jsr_runner_transport::{Closed, Error, Faults, FrameLimit, Process, Protocol};
use std::{
    ffi::OsString,
    time::{Duration, Instant},
};

pub struct VectorRunner {
    process: Process<Vec<u8>>,
    request_time: Duration,
    group_time: Option<Duration>,
    first_group_started: Option<Instant>,
    group_deadline: Option<Instant>,
}

pub struct VectorLaunchError {
    pub started: bool,
    pub error: ExchangeError,
    pub closing: Option<Closed>,
}

impl VectorRunner {
    /// Start a process and read syntactically valid readiness. Admission belongs to Session.
    pub fn start(
        argv: &[OsString],
        startup_time: Duration,
        request_time: Duration,
        close_time: Duration,
    ) -> Result<(Self, Vec<u8>), VectorLaunchError> {
        let startup_time = if plant("meaning-ready-unbounded") {
            startup_time * 4
        } else {
            startup_time
        };
        let now = Instant::now();
        let end = now
            .checked_add(startup_time)
            .filter(|_| {
                !startup_time.is_zero()
                    && !request_time.is_zero()
                    && !close_time.is_zero()
                    && now.checked_add(request_time).is_some()
            })
            .ok_or_else(|| VectorLaunchError {
                started: false,
                error: ExchangeError::Refused(
                    "runner deadlines must be positive and in range".into(),
                ),
                closing: None,
            })?;
        let runner = Self::spawn(argv, request_time, close_time)?;
        match runner.read_ready(end) {
            Ok(bytes) => Ok((runner, bytes)),
            Err(error) => Err(VectorLaunchError {
                started: true,
                error,
                closing: runner.close(true),
            }),
        }
    }

    pub fn spawn(
        argv: &[OsString],
        request_time: Duration,
        close_time: Duration,
    ) -> Result<Self, VectorLaunchError> {
        let startup = FrameLimit {
            total: MAX_READY_PAYLOAD,
            kind: None,
        };
        let answers = FrameLimit {
            total: MAX_REPLY_PAYLOAD,
            kind: Some((2, MAX_VECTOR_PAYLOAD)),
        };
        let protocol = Protocol {
            startup,
            answer: answers,
            decode: Ok,
            eager_reap: false,
        };
        let faults = Faults {
            allow_unexpected: plant("meaning-accept-bad-number"),
            leak_input: leak_input(),
            share_test_owner: plant("meaning-kill-affects-other-index")
                || plant("meaning-kill-affects-other-search"),
            ..Faults::default()
        };
        let process = Process::spawn(argv, protocol, close_time, faults).map_err(|error| {
            VectorLaunchError {
                started: error.closing.is_some(),
                error: ExchangeError::Refused(error.reason),
                closing: error.closing,
            }
        })?;
        Ok(Self {
            process,
            request_time,
            group_time: None,
            first_group_started: None,
            group_deadline: None,
        })
    }

    pub fn bound_groups(&mut self, time: Duration, started: Instant) {
        self.group_time = Some(time);
        self.first_group_started = Some(started);
    }

    pub fn read_ready(&self, end: Instant) -> Result<Vec<u8>, ExchangeError> {
        self.process
            .ready(end)
            .map_err(exchange_error)
            .and_then(|bytes| match parse_ready(&bytes) {
                Ok(_) | Err(StartupError::RuntimeNotLoadable(_)) => Ok(bytes),
                Err(_) => Err(ExchangeError::Wrong),
            })
    }

    pub fn exchange_before(
        &mut self,
        request: &[u8],
        end: Instant,
    ) -> Result<Vec<u8>, ExchangeError> {
        if Instant::now() >= end {
            return Err(ExchangeError::Timeout);
        }
        let bytes = self
            .process
            .exchange(request.to_vec(), end, |_, _, _| Error::Timeout)
            .map_err(exchange_error)?;
        if Instant::now() >= end {
            return Err(ExchangeError::Timeout);
        }
        Ok(bytes)
    }

    /// One exchange. The caller decides when to send a separate confirmation request.
    pub fn vectors(&mut self, passages: &[&str]) -> Result<Vec<Vector>, ExchangeError> {
        let number = self.process.next_number().map_err(exchange_error)?;
        let bytes = self.exchange(&request(number, passages)?)?;
        response(&bytes, number, passages.len())
    }

    pub fn close(mut self, abort: bool) -> Option<Closed> {
        self.process.close(abort)
    }
}

impl Transport for VectorRunner {
    fn begin_group(&mut self) {
        if let Some(time) = self.group_time {
            let started = self.first_group_started.take().unwrap_or_else(Instant::now);
            self.group_deadline = started.checked_add(time);
        }
    }

    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, ExchangeError> {
        let time = if plant("meaning-answer-unbounded")
            || (request.len() > 4096 && plant("meaning-write-unbounded"))
        {
            self.request_time * 4
        } else if request.get(12..16) == Some(&[0; 4]) && plant("meaning-late-confirms-answer") {
            self.request_time + Duration::from_secs(6)
        } else {
            self.request_time
        };
        let end = Instant::now()
            .checked_add(time)
            .ok_or(ExchangeError::Wrong)?;
        if let Some(group) = self.group_deadline {
            return self.exchange_before(request, group.min(end));
        }
        self.process
            .exchange(request.to_vec(), end, |_, _, _| Error::Timeout)
            .map_err(exchange_error)
    }

    fn end(self, abort: bool) -> Closing {
        let Some(closed) = self.close(abort) else {
            return Closing::Clean;
        };
        if let Some(reason) = closed.error {
            if closed.status.is_none() {
                if plant("meaning-surviving-runner-unreported") {
                    return Closing::Survived("runner survived".into());
                }
                return Closing::Survived(reason);
            }
            return Closing::Ended(reason);
        }
        if closed.violation
            || (!abort && (closed.killed || closed.status.is_some_and(|s| !s.success())))
        {
            if (closed.violation && plant("meaning-close-extra-unreported"))
                || (closed.killed && plant("meaning-close-hang-unreported"))
                || (!closed.killed && !closed.violation && plant("meaning-close-exit-unreported"))
            {
                return Closing::Clean;
            }
            return Closing::Ended(format!(
                "runner {} (PID {}) {}",
                closed.command,
                closed.pid,
                if closed.violation {
                    "sent unsolicited or invalid output"
                } else if closed.killed {
                    "was killed at the closing deadline"
                } else {
                    "exited unsuccessfully at closing"
                }
            ));
        }
        Closing::Clean
    }
}

fn exchange_error(error: Error) -> ExchangeError {
    match error {
        Error::Died | Error::Resource(_) => ExchangeError::Died,
        Error::Timeout | Error::Stopped => ExchangeError::Timeout,
        Error::Partial => ExchangeError::Partial,
        Error::Oversize => ExchangeError::Oversize,
        Error::Extra => ExchangeError::Extra,
        Error::Wrong => ExchangeError::Wrong,
    }
}

#[cfg(feature = "planted")]
fn leak_input() -> bool {
    let Some(role) = std::env::args().nth(1) else {
        return false;
    };
    ["loading", "idle", "request"]
        .iter()
        .any(|phase| plant(&format!("meaning-leak-input-{role}-{phase}")))
}

#[cfg(not(feature = "planted"))]
fn leak_input() -> bool {
    false
}
