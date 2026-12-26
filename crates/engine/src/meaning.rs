use crate::{Error, Result, damage, json::Obj, usage, view::counts_json};
use jsr_meaning::{
    Closing, Coverage, ExchangeError, LaunchError, Launched, MODEL_SHA256, Report, SearchStart,
    Session, Start, TOKENIZER_SHA256, VectorLaunchError, VectorRunner,
};
use sha2::{Digest, Sha256};
use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io::{Read, copy},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const SEARCH_CLOSE: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeaningOptions {
    pub model: Option<PathBuf>,
    pub runtime: Option<PathBuf>,
    pub runner: Option<PathBuf>,
    pub threads: u32,
}

impl Default for MeaningOptions {
    fn default() -> Self {
        Self {
            model: None,
            runtime: None,
            runner: None,
            threads: 1,
        }
    }
}

pub enum MeaningUnavailable {
    NoModel,
    NoRuntime,
    Pins,
}

impl MeaningUnavailable {
    pub fn reason(&self, search: bool) -> &'static str {
        match (self, search) {
            (Self::NoModel, false) => "model not supplied",
            (Self::NoModel, true) => "no model given",
            (Self::NoRuntime, false) => "runtime not supplied",
            (Self::NoRuntime, true) => "no runtime given",
            (Self::Pins, _) => "model files differ from the pins",
        }
    }
}

impl MeaningOptions {
    pub fn set(&mut self, option: &OsStr, value: Option<&OsStr>) -> Result<()> {
        let value = value.ok_or_else(|| usage("missing meaning option value"))?;
        match option.to_str() {
            Some("--meaning-model") => self.model = Some(value.into()),
            Some("--runtime") => self.runtime = Some(value.into()),
            Some("--meaning-runner") => self.runner = Some(value.into()),
            Some("--meaning-threads") => {
                self.threads = value
                    .to_str()
                    .and_then(|n| n.parse().ok())
                    .filter(|n| {
                        (1..=jsr_meaning::MAX_THREADS).contains(n)
                            && !(crate::plant("meaning-threads-old-counts")
                                && !matches!(n, 1 | 4 | 6))
                    })
                    .ok_or_else(|| usage("meaning threads must be 1 to 8"))?;
            }
            _ => return Err(usage("unknown meaning option")),
        }
        Ok(())
    }

    /// Check the files again for each run. The runner repeats the check on the bytes it loads.
    pub fn model(&self) -> std::result::Result<MeaningModel, MeaningUnavailable> {
        let folder = self.model.as_ref().ok_or(MeaningUnavailable::NoModel)?;
        let runtime = self.runtime.as_ref().ok_or(MeaningUnavailable::NoRuntime)?;
        let model = folder.join("onnx/model.onnx");
        let tokenizer = folder.join("tokenizer.json");
        let pins = if cfg!(feature = "planted")
            && self.runner.is_some()
            && std::env::var("JSR_TEST_MEANING_FIXTURE").as_deref() == Ok("1")
        {
            (
                (
                    21,
                    "b3493f741edc4ac9a64efca453a2a78b70c0847e9b7790c5849122f0046b23a0",
                ),
                (
                    18,
                    "90fd929531870a92fc5566a084317f40d285b1c76b5e03bae01a3be0f880aa06",
                ),
            )
        } else {
            ((130_099_079, MODEL_SHA256), (34_363_442, TOKENIZER_SHA256))
        };
        if !pinned(&model, pins.0.0, pins.0.1) || !pinned(&tokenizer, pins.1.0, pins.1.1) {
            return Err(MeaningUnavailable::Pins);
        }
        Ok(MeaningModel {
            model,
            tokenizer,
            library: runtime.clone(),
            runner: self.runner.clone(),
            starting: None,
            index_bound: None,
            wait_for_search_start: true,
        })
    }
}

fn pinned(path: &Path, length: u64, hash: &str) -> bool {
    if !path
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() == length)
    {
        return false;
    }
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut digest = Sha256::new();
    copy(&mut file.take(length + 1), &mut digest).is_ok_and(|n| n == length)
        && format!("{:x}", digest.finalize()) == hash
}

pub struct MeaningModel {
    model: PathBuf,
    tokenizer: PathBuf,
    library: PathBuf,
    runner: Option<PathBuf>,
    starting: Option<(VectorRunner, Instant)>,
    index_bound: Option<Duration>,
    wait_for_search_start: bool,
}

impl MeaningModel {
    pub(crate) fn bound_index(&mut self, ms: u64) {
        self.index_bound = Some(Duration::from_millis(ms.max(1)));
    }

    pub fn session(self, threads: u32) -> Session<'static, Self> {
        Session::new(self, threads, jsr_meaning::ADMITTED_LIBRARIES)
    }

    /// Begin starting the search runner and let searches poll readiness without waiting.
    pub fn start_search_without_waiting(
        &mut self,
        threads: u32,
    ) -> std::result::Result<(), String> {
        self.wait_for_search_start = false;
        if self.starting.is_none() {
            self.starting = Some(self.spawn_search(threads).map_err(|error| error.reason)?);
        }
        Ok(())
    }

    fn spawn_search(
        &self,
        threads: u32,
    ) -> std::result::Result<(VectorRunner, Instant), LaunchError> {
        let expires = Instant::now() + Duration::from_secs(jsr_meaning::STARTUP_SECONDS);
        let argv = self.launch_args(threads)?;
        let runner = VectorRunner::spawn(
            &argv,
            Duration::from_secs(jsr_meaning::REQUEST_SECONDS),
            SEARCH_CLOSE,
        )
        .map_err(launch_error)?;
        Ok((runner, expires))
    }

    fn argv(&self, threads: u32) -> std::result::Result<Vec<OsString>, String> {
        let runner = match &self.runner {
            Some(path) => path.clone(),
            None => std::env::current_exe()
                .map_err(|e| e.to_string())?
                .with_file_name(format!("jsr-embed{}", std::env::consts::EXE_SUFFIX)),
        };
        fn name(path: &Path) -> std::result::Result<&str, String> {
            path.to_str()
                .ok_or_else(|| format!("path is not UTF-8: {}", path.display()))
        }
        fn checked(path: &Path, hash: &str) -> std::result::Result<String, String> {
            Ok(Obj::new()
                .str("path", name(path)?)
                .str("sha256", hash)
                .finish())
        }
        let config = Obj::new()
            .str("library", name(&self.library)?)
            .raw("model", &checked(&self.model, MODEL_SHA256)?)
            .raw("tokenizer", &checked(&self.tokenizer, TOKENIZER_SHA256)?)
            .int("threads", u64::from(threads))
            .str("maker", jsr_meaning::MAKER)
            .finish();
        Ok(vec![
            runner.into_os_string(),
            "production".into(),
            config.into(),
        ])
    }
}

impl Start for MeaningModel {
    type Runner = VectorRunner;

    fn start(&mut self, threads: u32) -> std::result::Result<(VectorRunner, Vec<u8>), LaunchError> {
        let argv = self.launch_args(threads)?;
        let timeout = |seconds| {
            let original = Duration::from_secs(seconds);
            original.min(self.index_bound.unwrap_or(original))
        };
        let started = Instant::now();
        let (mut runner, ready) = VectorRunner::start(
            &argv,
            timeout(jsr_meaning::STARTUP_SECONDS),
            timeout(jsr_meaning::REQUEST_SECONDS),
            timeout(jsr_meaning::CLOSE_SECONDS),
        )
        .map_err(launch_error)?;
        if let Some(bound) = self.index_bound {
            runner.bound_groups(bound, started);
        }
        Ok((runner, ready))
    }
}

impl SearchStart for MeaningModel {
    fn start_before(
        &mut self,
        threads: u32,
        deadline: Instant,
    ) -> std::result::Result<Option<Launched<VectorRunner>>, LaunchError> {
        if crate::plant("search-restarts-loading-model")
            && let Some((runner, _)) = self.starting.take()
        {
            let _ = runner.close(true);
        }
        let (runner, expires) = match self.starting.take() {
            Some(pending) => pending,
            None => self.spawn_search(threads)?,
        };
        let readiness = if self.wait_for_search_start {
            deadline
        } else {
            Instant::now()
        };
        match runner.read_ready(readiness.min(expires)) {
            Ok(ready) => Ok(Some(Launched { runner, ready })),
            Err(ExchangeError::Timeout) if readiness < expires => {
                self.starting = Some((runner, expires));
                Ok(None)
            }
            Err(error) => Err(launch_error(VectorLaunchError {
                started: true,
                error,
                closing: runner.close(true),
            })),
        }
    }

    fn exchange_before(
        runner: &mut VectorRunner,
        request: &[u8],
        deadline: Instant,
    ) -> std::result::Result<Vec<u8>, ExchangeError> {
        runner.exchange_before(request, deadline)
    }
}

impl MeaningModel {
    fn launch_args(&self, threads: u32) -> std::result::Result<Vec<OsString>, LaunchError> {
        self.argv(threads).map_err(|reason| LaunchError {
            started: false,
            reason,
            closing: Closing::Clean,
        })
    }
}

impl Drop for MeaningModel {
    fn drop(&mut self) {
        if let Some((runner, _)) = self.starting.take() {
            let _ = runner.close(true);
        }
    }
}

fn launch_error(error: VectorLaunchError) -> LaunchError {
    LaunchError {
        started: error.started,
        reason: if error.error == jsr_meaning::ExchangeError::Timeout {
            format!(
                "runner did not become ready within {} s",
                jsr_meaning::STARTUP_SECONDS
            )
        } else {
            match error.error {
                jsr_meaning::ExchangeError::Refused(reason) => reason,
                error => error.to_string(),
            }
        },
        closing: error
            .closing
            .and_then(|close| {
                close.error.map(|reason| {
                    if close.status.is_none() {
                        Closing::Survived(reason)
                    } else {
                        Closing::Ended(reason)
                    }
                })
            })
            .unwrap_or(Closing::Clean),
    }
}

pub(crate) fn engine_error(error: jsr_meaning::Error<Error>) -> Error {
    match error {
        jsr_meaning::Error::Ledger(error) => error,
        jsr_meaning::Error::Damage(error) => error.into(),
        jsr_meaning::Error::InvalidQuestion(reason) => usage(reason),
    }
}

// Optional table evidence, not a new text or place form. An older reader
// ignores these rows. There is at most one current witness per place, and the
// key and value do not duplicate any source path or text.
pub(crate) fn continuation_key(place: &[u8]) -> [u8; 34] {
    let mut key = [0; 34];
    key[..2].copy_from_slice(b"v1");
    key[2..].copy_from_slice(&jsr_record::checksum(place));
    key
}

fn continuation_binding(record: &[u8], state: &jsr_meaning::State) -> jsr_meaning::Hash {
    let mut digest = Sha256::new();
    digest.update((record.len() as u64).to_le_bytes());
    digest.update(record);
    digest.update(state.cut.to_le_bytes());
    digest.update(state.groups.as_flattened());
    digest.finalize().into()
}

pub(crate) fn continuation_value(
    record: &[u8],
    state: &jsr_meaning::State,
    next: jsr_meaning::Hash,
) -> [u8; 64] {
    let mut value = [0; 64];
    value[..32].copy_from_slice(&continuation_binding(record, state));
    value[32..].copy_from_slice(&next);
    value
}

pub(crate) fn continuation(
    reader: &jsr_store::Reader,
    place: &[u8],
    served: &crate::Served,
) -> Result<Option<jsr_meaning::Hash>> {
    let Some(state) = served.meaning.as_ref().filter(|state| state.prefix()) else {
        return Ok(None);
    };
    let Some(raw) = reader.get(&continuation_key(place))? else {
        return Ok(None);
    };
    let ([binding, next], []) = raw.as_chunks::<32>() else {
        return Err(damage("meaning continuation witness size"));
    };
    // A previous program may have changed the place without knowing about
    // this evidence. That is a cache miss, not proof about its new text.
    Ok((*binding == continuation_binding(&served.record, state)).then_some(*next))
}

pub(crate) fn check_record(record: &jsr_record::Record<'_>) -> Result<()> {
    if let Some(vectors) = record.vectors().map_err(|e| damage(e.to_string()))? {
        if vectors.maker == jsr_meaning::MAKER
            && ((vectors.numbers != jsr_meaning::DIMENSIONS as u32
                && !crate::plant("meaning-check-number-count-unchecked"))
                || vectors.tokens.iter().any(|&n| n > jsr_meaning::MAX_TOKENS))
        {
            return Err(damage("record disagrees with the meaning maker"));
        }
    } else {
        record.validate().map_err(|e| damage(e.to_string()))?;
    }
    Ok(())
}

pub fn meaning_coverage_json(coverage: &Coverage) -> String {
    let report = Obj::new().int("served", coverage.served);
    let report = if coverage.partial != 0 {
        report.int("partially_served", coverage.partial)
    } else {
        report
    };
    report
        .int("waiting", coverage.waiting())
        .raw("failed_last_try", &counts_json(&coverage.failed_last_try))
        .int("over_limit_passages", coverage.over_limit_passages)
        .finish()
}

pub(crate) fn report_json(
    report: &Report,
    no_model: bool,
    code_rows_written: u64,
    code_rows_deleted: u64,
) -> String {
    let stage = report.stage.to_string();
    let counts = Obj::new();
    let counts = if report.coverage.partial != 0 {
        counts.int("places_partially_served", report.coverage.partial)
    } else {
        counts
    };
    counts
        .str(
            "stage",
            if no_model {
                "off: no model"
            } else if lost_index_reason(&stage) {
                "ran"
            } else {
                &stage
            },
        )
        .int("places_served", report.coverage.served)
        .int("places_waiting", report.coverage.waiting())
        .raw("waiting_reasons", &counts_json(&report.waiting_reasons))
        .int("groups_found", report.groups_found)
        .int("groups_made", report.groups_made)
        .int("code_rows_written", code_rows_written)
        .int("code_rows_deleted", code_rows_deleted)
        .int("requests", report.requests)
        .int("runner_starts", report.runner_starts)
        .int("not_reached", report.not_reached)
        .strs("diagnostics", report.diagnostics.iter().map(String::as_str))
        .finish()
}

#[cfg(feature = "planted")]
fn lost_index_reason(stage: &str) -> bool {
    let Some(reason) = stage.strip_prefix("not run: ") else {
        return false;
    };
    let case = match reason {
        "model not supplied" => {
            return crate::plant("meaning-index-neither-reason-lost")
                || crate::plant("meaning-index-runtime-only-reason-lost");
        }
        "runtime not supplied" => "model-only",
        "model files differ from the pins" => {
            return crate::plant("meaning-index-wrong-model-reason-lost")
                || crate::plant("meaning-index-replaced-model-reason-lost");
        }
        r if r.starts_with("runtime not loadable:") => "load-error",
        r if r.starts_with("runtime not admitted for") => "unadmitted",
        r if r.starts_with("runner not started:") => "missing-runner",
        _ => return false,
    };
    crate::plant(&format!("meaning-index-{case}-reason-lost"))
}

#[cfg(not(feature = "planted"))]
fn lost_index_reason(_: &str) -> bool {
    false
}

#[cfg(test)]
mod option_tests {
    use super::*;

    #[test]
    fn meaning_threads_are_one_to_eight() {
        let set = |n: &str| {
            let mut options = MeaningOptions::default();
            options
                .set("--meaning-threads".as_ref(), Some(n.as_ref()))
                .map(|()| options.threads)
        };
        for n in 1..=8 {
            assert_eq!(set(&n.to_string()).ok(), Some(n));
        }
        for n in ["0", "9", "-1", "all"] {
            assert!(
                set(n).is_err_and(|e| e.to_string().contains("1 to 8")),
                "{n}"
            );
        }
    }
}

#[cfg(all(test, unix))]
mod search_tests {
    use super::*;
    use std::fs;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new(case: &str) -> std::io::Result<Self> {
            let path =
                std::env::temp_dir().join(format!("jsr-question-{case}-{}", std::process::id()));
            fs::create_dir(&path)?;
            Ok(Self(path))
        }

        fn model(&self, case: &str) -> std::io::Result<MeaningModel> {
            let runner = self.0.join("runner");
            fs::write(
                &runner,
                format!(
                    "#!/usr/bin/env python3\nCASE = {case:?}\n{}",
                    include_str!("test_vector_runner.py")
                ),
            )?;
            // A process another test forks could still have a file written here open, and Linux
            // would then refuse to start it (error 26). A process of its own puts a copy in place.
            let made = std::process::Command::new("/bin/sh")
                .args([
                    "-ec",
                    r#"cp "$1" "$1.new"; chmod 700 "$1.new"; mv -f "$1.new" "$1""#,
                    "sh",
                ])
                .arg(&runner)
                .status()?;
            assert!(made.success());
            Ok(MeaningModel {
                model: self.0.join("model"),
                tokenizer: self.0.join("tokenizer"),
                library: self.0.join("runtime"),
                runner: Some(runner),
                starting: None,
                index_bound: None,
                wait_for_search_start: true,
            })
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn search_keeps_a_starting_runner_for_the_next_line()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let fixture = Fixture::new("waiting")?;
        let model = fixture.model("waiting")?;
        let mut batch = Session::new(model, 1, &[[42; 32]]);
        let now = Instant::now();
        assert_eq!(
            batch.question_before("first", now + Duration::from_millis(250)),
            Err(jsr_meaning::QuestionError::StillStarting)
        );
        assert!(now.elapsed() < Duration::from_secs(2));
        fs::write(fixture.0.join("ready"), [])?;
        let answer = batch.question_before("second", Instant::now() + Duration::from_secs(2))?;
        assert_eq!(answer.numbers[0], 1.0);
        batch.close();
        assert_eq!(
            fs::read_to_string(fixture.0.join("starts"))?
                .lines()
                .count(),
            1
        );
        Ok(())
    }

    #[test]
    fn search_restarts_a_ready_runner_that_misses_the_deadline()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let fixture = Fixture::new("silent")?;
        let model = fixture.model("silent")?;
        let mut batch = Session::new(model, 1, &[[42; 32]]);
        let now = Instant::now();
        assert_eq!(
            batch.question_before("first", now + Duration::from_millis(500)),
            Err(jsr_meaning::QuestionError::Deadline)
        );
        assert!(now.elapsed() < Duration::from_secs(2));
        let answer = batch.question_before("second", Instant::now() + Duration::from_secs(2))?;
        assert_eq!(answer.numbers[0], 1.0);
        batch.close();
        assert_eq!(
            fs::read_to_string(fixture.0.join("starts"))?
                .lines()
                .count(),
            2
        );
        Ok(())
    }
}
