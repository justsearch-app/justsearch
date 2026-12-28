//! Bounded ownership of a framed pipe exchange with one local child process.
use std::{
    ffi::OsString,
    fmt,
    io::{self, BufRead, BufReader, Read, Write},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub struct FrameLimit {
    pub total: usize,
    /// An additional, smaller limit for one message kind.
    pub kind: Option<(u8, usize)>,
}

pub struct Protocol<T> {
    pub startup: FrameLimit,
    pub answer: FrameLimit,
    pub decode: fn(Vec<u8>) -> Result<T, Error>,
    /// End a failed runner even when the owner has no call in progress.
    pub eager_reap: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Died,
    Timeout,
    Partial,
    Oversize,
    Extra,
    Wrong,
    /// Ended before its time was up (`Patience`): this says nothing about the request.
    Stopped,
    Resource(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Died => f.write_str("runner pipe closed"),
            Self::Timeout => f.write_str("runner deadline expired"),
            Self::Partial => f.write_str("runner output ended within a frame"),
            Self::Oversize => f.write_str("runner frame exceeds its bound"),
            Self::Extra => f.write_str("runner sent unsolicited output"),
            Self::Wrong => f.write_str("invalid runner frame or request number"),
            Self::Stopped => f.write_str("runner ended before its time was up"),
            Self::Resource(reason) => write!(f, "owner resource: {reason}"),
        }
    }
}

pub fn read_frame(
    reader: &mut impl Read,
    limit: FrameLimit,
    allow_oversize: bool,
) -> Result<Vec<u8>, Error> {
    let mut prefix = [0; 8];
    reader.read_exact(&mut prefix).map_err(|_| Error::Partial)?;
    let size = usize::try_from(u64::from_le_bytes(prefix)).map_err(|_| Error::Oversize)?;
    if size == 0 {
        return Err(Error::Wrong);
    }
    if size > limit.total && !allow_oversize {
        return Err(Error::Oversize);
    }
    let mut kind = [0];
    reader.read_exact(&mut kind).map_err(|_| Error::Partial)?;
    if let Some((bounded, max)) = limit.kind
        && kind[0] == bounded
        && size > max
        && !allow_oversize
    {
        return Err(Error::Oversize);
    }
    let mut bytes = Vec::new();
    bytes.try_reserve(1).map_err(reserve_error)?;
    bytes.push(kind[0]);
    let mut input = reader.take(size as u64 - 1);
    let mut chunk = [0; 65536];
    loop {
        let n = match input.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Error::Partial),
        };
        bytes.try_reserve(n).map_err(reserve_error)?;
        bytes.extend_from_slice(&chunk[..n]);
    }
    if bytes.len() != size {
        return Err(Error::Partial);
    }
    Ok(bytes)
}

fn reserve_error(_: std::collections::TryReserveError) -> Error {
    Error::Resource("cannot allocate runner answer".into())
}

pub enum Message {
    Request(Vec<u8>),
    Probe,
}

pub enum Reply<T> {
    Ready(Vec<u8>),
    Written,
    Answer(Result<T, Error>),
    ProbeClosed(bool),
}

/// Deliberate fault switches for the runner owners' planted checks.
#[derive(Clone, Copy, Default)]
pub struct Faults {
    pub allow_unexpected: bool,
    pub allow_oversize: bool,
    pub answer_before_write: bool,
    pub leak_input: bool,
    pub share_test_owner: bool,
}

/// Time by what the runner works, not by the clock: on a slow or busy computer the same work
/// takes many times as long. Asked for once the caller's deadline has passed.
#[derive(Clone)]
pub struct Patience {
    /// The processor time one exchange may take.
    pub work: Duration,
    /// Longest by the clock, however little of the processor the runner got.
    pub most: Duration,
    /// A runner that does nothing at all for so long is given up.
    pub idle: Duration,
    /// The processor time of a process so far, by its number.
    pub worked: fn(u32) -> Option<Duration>,
    /// Whether the person wants the work to end.
    pub stopped: Arc<dyn Fn() -> bool + Send + Sync>,
}
/// How often a waiting owner looks whether the runner still works.
const LOOK: Duration = Duration::from_secs(2);

/// One exchange's use of its `Patience`.
struct Waited {
    began: Instant,
    /// The runner's processor time at the beginning, and when last seen, with when it moved.
    first: Duration,
    last: Duration,
    moved: Instant,
}

struct State {
    pending: Mutex<Option<u64>>,
    violation: AtomicBool,
    previous_failed: AtomicBool,
    closing: AtomicBool,
}

struct Running<T> {
    child: Arc<Mutex<Child>>,
    pid: u32,
    command: String,
    state: Arc<State>,
    requests: Sender<Message>,
    replies: Receiver<Reply<T>>,
    io: Vec<JoinHandle<()>>,
}

pub struct Process<T: Send + 'static> {
    running: Option<Running<T>>,
    number: u64,
    close_time: Duration,
    /// How long a killed runner is waited for: see `reap_for`.
    reap: Duration,
    patience: Option<Patience>,
    faults: Faults,
}

pub struct StartError {
    pub reason: String,
    pub closing: Option<Closed>,
}

pub struct Closed {
    pub command: String,
    pub pid: u32,
    /// The child is confirmed gone only when it has been reaped.
    pub status: Option<ExitStatus>,
    pub killed: bool,
    pub violation: bool,
    pub previous_failed: bool,
    pub error: Option<String>,
}

impl<T: Send + 'static> Process<T> {
    pub fn spawn(
        argv: &[OsString],
        protocol: Protocol<T>,
        close_time: Duration,
        faults: Faults,
    ) -> Result<Self, StartError> {
        let Protocol {
            startup,
            answer,
            decode,
            eager_reap,
        } = protocol;
        let unavailable = |reason| StartError {
            reason,
            closing: None,
        };
        let (program, args) = argv
            .split_first()
            .ok_or_else(|| unavailable("runner command is empty".into()))?;
        let mut command = Command::new(program);
        // A model program started by a run without a console opens no terminal window (the
        // standard library's flag for the child's creation; jsr_sys::no_window, which this
        // part does not depend on).
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        let mut child = command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| {
                unavailable(format!(
                    "starting runner {}: {e}",
                    program.to_string_lossy()
                ))
            })?;
        let state = Arc::new(State {
            pending: Mutex::new(None),
            violation: AtomicBool::new(false),
            previous_failed: AtomicBool::new(false),
            closing: AtomicBool::new(false),
        });
        let (requests, write_requests) = mpsc::channel();
        let (read_replies, replies) = mpsc::channel();
        let pipes = child.stdin.take().zip(child.stdout.take());
        let mut running = Running {
            pid: child.id(),
            child: Arc::new(Mutex::new(child)),
            command: program.to_string_lossy().into_owned(),
            state,
            requests,
            replies,
            io: Vec::new(),
        };
        let started = (|| {
            let (mut input, output) = pipes.ok_or("runner missing piped stdin or stdout")?;
            #[cfg(target_os = "linux")]
            if faults.leak_input {
                use std::os::fd::AsFd;
                let leaked = input
                    .as_fd()
                    .try_clone_to_owned()
                    .map_err(|e| e.to_string())?;
                let mut holder = Command::new("/bin/sleep")
                    .arg("8")
                    .env_clear()
                    .stdin(Stdio::from(leaked))
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| e.to_string())?;
                thread::spawn(move || {
                    let _ = holder.wait();
                });
            }
            #[cfg(target_os = "linux")]
            if faults.share_test_owner
                && let Some(worker) = share_test_owner(&running)?
            {
                running.io.push(worker);
            }
            let mut output = BufReader::new(output);
            let state = Arc::clone(&running.state);
            let child = Arc::clone(&running.child);
            let reader_replies = read_replies.clone();
            let reader = thread::Builder::new()
                .name("model-runner-output".into())
                .spawn(move || {
                    let abort = match read_frame(&mut output, startup, faults.allow_oversize) {
                        Ok(ready) => {
                            let buffered = !output.buffer().is_empty();
                            reader_replies.send(Reply::Ready(ready)).is_ok()
                                && read_answers(
                                    &mut output,
                                    &state,
                                    &reader_replies,
                                    answer,
                                    faults,
                                    buffered,
                                    decode,
                                )
                        }
                        Err(error) => {
                            let _ = reader_replies.send(Reply::Answer(Err(error)));
                            true
                        }
                    };
                    if abort && eager_reap {
                        // Idle protocol failures end the runner without another owner call.
                        wait_exit(&child, Instant::now(), close_time, Duration::ZERO);
                    }
                })
                .map_err(|e| format!("starting runner output thread: {e}"))?;
            running.io.push(reader);
            let state = Arc::clone(&running.state);
            let writer = thread::Builder::new()
                .name("model-runner-input".into())
                .spawn(move || {
                    for message in write_requests {
                        match message {
                            Message::Probe => {
                                let closed = input.write(&[0]).is_err();
                                let _ = read_replies.send(Reply::ProbeClosed(closed));
                            }
                            Message::Request(bytes) => {
                                let Ok(number) = number_at(&bytes, 4) else {
                                    let _ = read_replies.send(Reply::Answer(Err(Error::Wrong)));
                                    break;
                                };
                                let Ok(mut pending) = state.pending.lock() else {
                                    let _ = read_replies.send(Reply::Answer(Err(Error::Resource(
                                        "runner request lock poisoned".into(),
                                    ))));
                                    break;
                                };
                                *pending = Some(number);
                                drop(pending);
                                if input.write_all(&bytes).and_then(|_| input.flush()).is_err() {
                                    let _ = read_replies.send(Reply::Answer(Err(Error::Died)));
                                    break;
                                }
                                if read_replies.send(Reply::Written).is_err() {
                                    break;
                                }
                            }
                        }
                    }
                })
                .map_err(|e| format!("starting runner input thread: {e}"))?;
            running.io.push(writer);
            Ok::<_, String>(())
        })();
        if let Err(reason) = started {
            let closing = close(running, close_time, close_time, true);
            return Err(StartError {
                reason,
                closing: Some(closing),
            });
        }
        Ok(Self {
            running: Some(running),
            number: 0,
            close_time,
            reap: close_time,
            patience: None,
            faults,
        })
    }

    /// From here on a deadline that passes ends an exchange only as `patience` says.
    pub fn patient(&mut self, patience: Patience) {
        self.patience = Some(patience);
    }

    /// A killed process ends once it gets the processor again, which on a busy computer can take
    /// longer than the closing time meant for a runner that ends by itself.
    pub fn reap_for(&mut self, reap: Duration) {
        self.reap = reap;
    }

    fn waited(&self) -> Option<Waited> {
        let worked = (self.patience.as_ref()?.worked)(self.running.as_ref()?.pid)?;
        let now = Instant::now();
        Some(Waited {
            began: now,
            first: worked,
            last: worked,
            moved: now,
        })
    }

    /// The deadline has passed: how much longer to wait before looking again.
    fn longer(&self, waited: &mut Option<Waited>) -> Result<Instant, Error> {
        let (Some(patience), Some(waited), Some(running)) = (&self.patience, waited, &self.running)
        else {
            return Err(Error::Timeout);
        };
        let now = Instant::now();
        let worked = (patience.worked)(running.pid).ok_or(Error::Timeout)?;
        if worked > waited.last {
            (waited.last, waited.moved) = (worked, now);
        }
        let left = patience
            .work
            .saturating_sub(worked.saturating_sub(waited.first));
        if (patience.stopped)() {
            return Err(Error::Stopped);
        }
        if left.is_zero()
            || now.duration_since(waited.moved) >= patience.idle
            || now.duration_since(waited.began) >= patience.most
        {
            return Err(Error::Timeout);
        }
        Ok(now + left.clamp(Duration::from_millis(10), LOOK))
    }

    fn receive(&self, end: &mut Instant, waited: &mut Option<Waited>) -> Result<Reply<T>, Error> {
        let running = self.running.as_ref().ok_or(Error::Died)?;
        loop {
            let look = match &self.patience {
                Some(patience) if (patience.stopped)() => return Err(Error::Stopped),
                Some(_) => (*end).min(Instant::now() + LOOK),
                None => *end,
            };
            match receive(&running.replies, look) {
                Err(Error::Timeout) if look < *end => {}
                Err(Error::Timeout) => *end = self.longer(waited)?,
                other => return other,
            }
        }
    }

    pub fn ready(&self, mut end: Instant) -> Result<Vec<u8>, Error> {
        match self.receive(&mut end, &mut self.waited())? {
            Reply::Ready(ready) => Ok(ready),
            Reply::Answer(Err(error)) => Err(error),
            _ => Err(Error::Wrong),
        }
    }

    pub fn next_number(&self) -> Result<u64, Error> {
        self.number.checked_add(1).ok_or(Error::Wrong)
    }

    pub fn exchange(
        &mut self,
        bytes: Vec<u8>,
        mut end: Instant,
        on_timeout: impl FnOnce(bool, &Sender<Message>, &Receiver<Reply<T>>) -> Error,
    ) -> Result<T, Error> {
        let number = self.next_number()?;
        if number_at(&bytes, 4)? != number {
            return Err(Error::Wrong);
        }
        let running = self.running.as_ref().ok_or(Error::Died)?;
        if running.state.violation.load(Ordering::Acquire) {
            return Err(Error::Extra);
        }
        self.number = number;
        let mut waited = self.waited();
        running
            .requests
            .send(Message::Request(bytes))
            .map_err(|_| Error::Died)?;
        let mut written = false;
        let mut answer = None;
        loop {
            match self.receive(&mut end, &mut waited) {
                Ok(Reply::Written) => written = true,
                Ok(Reply::Answer(result)) => answer = Some(result?),
                Ok(_) => return Err(Error::Wrong),
                Err(Error::Timeout) => {
                    return Err(on_timeout(written, &running.requests, &running.replies));
                }
                Err(error) => return Err(error),
            }
            if (written || self.faults.answer_before_write)
                && let Some(answer) = answer
            {
                return Ok(answer);
            }
        }
    }

    pub fn previous_answer_failed(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|r| r.state.previous_failed.load(Ordering::Acquire))
    }

    pub fn close(&mut self, abort: bool) -> Option<Closed> {
        self.running
            .take()
            .map(|running| close(running, self.close_time, self.reap, abort))
    }
}

/// Couple only the two owners launched in the process-boundary fixture's private directory.
#[cfg(target_os = "linux")]
fn share_test_owner<T>(running: &Running<T>) -> Result<Option<JoinHandle<()>>, String> {
    let Some(config) = std::env::var_os("P5B_RUNNER_CONFIG") else {
        return Ok(None);
    };
    let config = std::path::Path::new(&config);
    let Some(dir) = config.parent() else {
        return Ok(None);
    };
    let role = std::env::args().nth(1).unwrap_or_default();
    let other = if role == "index" { "search" } else { "index" };
    std::fs::write(
        dir.join(format!("owner-{role}")),
        std::process::id().to_string(),
    )
    .map_err(|e| e.to_string())?;
    let other = dir.join(format!("owner-{other}"));
    let state = Arc::clone(&running.state);
    let child = Arc::clone(&running.child);
    let worker = thread::spawn(move || {
        while !state.closing.load(Ordering::Acquire) {
            if let Some(pid) = std::fs::read_to_string(&other)
                .ok()
                .and_then(|s| s.parse::<u32>().ok())
                && owner_gone(pid)
            {
                if let Ok(mut child) = child.lock() {
                    let _ = child.kill();
                }
                return;
            }
            thread::sleep(Duration::from_millis(1));
        }
    });
    Ok(Some(worker))
}

#[cfg(target_os = "linux")]
fn owner_gone(pid: u32) -> bool {
    let status = std::fs::read_to_string(format!("/proc/{pid}/stat"));
    match status {
        Ok(status) => status
            .rsplit_once(") ")
            .is_some_and(|(_, rest)| rest.starts_with("Z ")),
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    }
}

impl<T: Send + 'static> Drop for Process<T> {
    fn drop(&mut self) {
        if let Some(report) = self.close(true)
            && let Some(reason) = report.error
        {
            eprintln!("{reason}");
        }
    }
}

fn receive<T>(replies: &Receiver<Reply<T>>, end: Instant) -> Result<Reply<T>, Error> {
    replies
        .recv_timeout(end.saturating_duration_since(Instant::now()))
        .map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => Error::Timeout,
            mpsc::RecvTimeoutError::Disconnected => Error::Died,
        })
}

fn number_at(bytes: &[u8], offset: usize) -> Result<u64, Error> {
    let field = bytes.get(offset..offset + 8).ok_or(Error::Wrong)?;
    Ok(u64::from_le_bytes(
        field.try_into().map_err(|_| Error::Wrong)?,
    ))
}

fn read_answers<T>(
    output: &mut BufReader<impl Read>,
    state: &State,
    send: &Sender<Reply<T>>,
    limit: FrameLimit,
    faults: Faults,
    mut buffered: bool,
    decode: fn(Vec<u8>) -> Result<T, Error>,
) -> bool {
    loop {
        let result = (|| {
            loop {
                match output.fill_buf() {
                    Ok([]) => return Err(Error::Died),
                    Ok(_) => break,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => return Err(Error::Died),
                }
            }
            let mut pending = state
                .pending
                .lock()
                .map_err(|_| Error::Resource("runner request lock poisoned".into()))?;
            let expected = *pending;
            if (expected.is_none() || buffered) && !faults.allow_unexpected {
                state.previous_failed.store(true, Ordering::Release);
                return Err(Error::Extra);
            }
            drop(pending);
            let bytes = read_frame(output, limit, faults.allow_oversize)?;
            let number = number_at(&bytes, 1)?;
            if expected != Some(number) && !faults.allow_unexpected {
                if expected.is_some_and(|expected| number < expected) {
                    state.previous_failed.store(true, Ordering::Release);
                }
                return Err(Error::Wrong);
            }
            let answer = decode(bytes)?;
            pending = state
                .pending
                .lock()
                .map_err(|_| Error::Resource("runner request lock poisoned".into()))?;
            *pending = None;
            Ok(answer)
        })();
        if let Err(error) = &result {
            if !matches!(error, Error::Died | Error::Resource(_)) {
                state.violation.store(true, Ordering::Release);
            }
            let abort = !matches!(error, Error::Died) || !state.closing.load(Ordering::Acquire);
            let _ = send.send(Reply::Answer(result));
            return abort;
        }
        // Detect bytes read ahead in the same pipe read before permitting another write.
        buffered = !output.buffer().is_empty();
        if send.send(Reply::Answer(result)).is_err() {
            return false;
        }
    }
}

/// `duration` is what the runner has to end by itself and be joined, `reap` how long it is waited
/// for once it is killed.
fn close<T>(running: Running<T>, duration: Duration, reap: Duration, abort: bool) -> Closed {
    let Running {
        child,
        pid,
        command,
        state,
        requests,
        replies,
        mut io,
    } = running;
    let start = Instant::now();
    state.closing.store(true, Ordering::Release);
    drop(requests);
    drop(replies);
    let grace = if abort {
        Duration::ZERO
    } else {
        duration - (duration / 4).min(Duration::from_millis(50))
    };
    let (status, killed, problem) = wait_exit(&child, start, duration.max(reap), grace);
    // Whatever the wait for the process took, its workers get their time to see its end.
    let duration = duration.max(start.elapsed() + (duration / 4).min(Duration::from_millis(50)));
    while !io.iter().all(JoinHandle::is_finished) && pause_until(start, duration) {}
    let mut error = None;
    for worker in io.drain(..) {
        if worker.is_finished() {
            if worker.join().is_err() {
                error = Some(format!("runner {command} (PID {pid}) pipe worker panicked"));
            }
        } else {
            error = Some(format!(
                "runner {command} (PID {pid}) pipe workers did not end by the closing deadline"
            ));
        }
    }
    if status.is_none() {
        let detail = problem.map_or_else(String::new, |error| format!(" ({error})"));
        error = Some(format!(
            "runner {command} (PID {pid}) was not reaped by the closing deadline{detail}"
        ));
    }
    Closed {
        command,
        pid,
        status,
        killed: abort || killed,
        violation: state.violation.load(Ordering::Acquire),
        previous_failed: state.previous_failed.load(Ordering::Acquire),
        error,
    }
}

fn wait_exit(
    child: &Mutex<Child>,
    start: Instant,
    duration: Duration,
    grace: Duration,
) -> (Option<ExitStatus>, bool, Option<String>) {
    let mut killed = false;
    let mut problem = None;
    loop {
        if let Ok(mut child) = child.try_lock() {
            match child.try_wait() {
                Ok(Some(status)) => return (Some(status), killed, problem),
                Ok(None) => {}
                Err(error) => problem = Some(format!("waiting for process: {error}")),
            }
            if !killed && start.elapsed() >= grace {
                killed = true;
                if let Err(error) = child.kill() {
                    problem = Some(format!("kill failed: {error}"));
                }
            }
        }
        if !pause_until(start, duration) {
            return (None, killed, problem);
        }
    }
}

fn pause_until(start: Instant, duration: Duration) -> bool {
    let remaining = duration.saturating_sub(start.elapsed());
    if remaining.is_zero() {
        return false;
    }
    thread::sleep(remaining.min(Duration::from_millis(1)));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// A killed process ends when it gets the processor again: the closing time says how long a
    /// runner may take by itself, not how long that is waited for.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_killed_runner_is_waited_for_longer_than_the_closing_time()
    -> std::result::Result<(), String> {
        let limit = FrameLimit {
            total: 16,
            kind: None,
        };
        for (reap, gone) in [(Duration::ZERO, false), (Duration::from_secs(60), true)] {
            let protocol = Protocol::<Vec<u8>> {
                startup: limit,
                answer: limit,
                decode: Ok,
                eager_reap: false,
            };
            let argv = ["/bin/sleep".into(), "600".into()];
            let short = Duration::from_millis(200);
            let mut process = Process::spawn(&argv, protocol, short, Faults::default())
                .map_err(|_| "not started")?;
            process.reap_for(reap);
            // Nobody can ask for its end before a second has passed.
            let child = process
                .running
                .as_ref()
                .map(|r| Arc::clone(&r.child))
                .ok_or("does not run")?;
            let (held, holds) = mpsc::channel();
            let busy = thread::spawn(move || {
                let child = child.lock();
                let _ = held.send(());
                thread::sleep(Duration::from_secs(1));
                child.is_ok_and(|mut child| child.kill().is_ok())
            });
            holds.recv().map_err(|e| e.to_string())?;
            let closed = process.close(true).ok_or("not closed")?;
            assert_eq!(closed.status.is_some(), gone, "{:?}", closed.error);
            assert_eq!(closed.error.is_none(), gone, "{:?}", closed.error);
            assert!(busy.join().is_ok_and(|killed| killed));
        }
        Ok(())
    }

    #[test]
    fn kind_bound_is_checked_before_reading_body() {
        let mut wire = Cursor::new([9, 0, 0, 0, 0, 0, 0, 0, 2, 42]);
        let limit = FrameLimit {
            total: 12,
            kind: Some((2, 8)),
        };
        assert_eq!(read_frame(&mut wire, limit, false), Err(Error::Oversize));
        assert_eq!(wire.position(), 9);
    }
}
