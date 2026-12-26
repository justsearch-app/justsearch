use jsr_engine::{MeaningModel, MeaningOptions, Result, plant};
use jsr_meaning::{QuestionError, Session, Vector};
use std::{
    ffi::OsStr,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const MAX_FAILURES: u8 = 3;
const STARTING: &str = "meaning is starting";

#[derive(Default)]
pub struct SearchSession {
    options: MeaningOptions,
    supplied: bool,
    session: Option<Session<'static, MeaningModel>>,
    failure: Option<String>,
    failures: u8,
    /// The model program to start where the options name none (W1b).
    runner: Option<std::path::PathBuf>,
    lazy: bool,
    preparing: Option<JoinHandle<std::result::Result<MeaningModel, String>>>,
}

impl SearchSession {
    pub fn with_model(options: MeaningOptions) -> Self {
        Self {
            options,
            supplied: true,
            ..Self::default()
        }
    }

    /// Verify the supplied inputs in the background and answer by words while meaning starts.
    pub fn with_starting_model(options: MeaningOptions) -> Self {
        Self {
            lazy: true,
            ..Self::with_model(options)
        }
    }

    pub fn set_meaning(&mut self, option: &OsStr, value: Option<&OsStr>) -> Result<()> {
        self.options.set(option, value)?;
        self.supplied = true;
        self.session = None;
        self.preparing = None;
        self.failure = None;
        self.failures = 0;
        Ok(())
    }

    /// The folder that holds the model programs: the model program is started from there,
    /// unless the options name one. Without it, meaning is not available (W1b).
    pub fn set_programs(&mut self, folder: &std::path::Path) {
        self.runner = Some(folder.join(format!("jsr-embed{}", std::env::consts::EXE_SUFFIX)));
    }

    pub fn meaning_options(&self) -> &MeaningOptions {
        &self.options
    }

    pub(crate) fn follow(&mut self, mine: &crate::Mine) {
        let selected = mine.meaning_options();
        let supplied = selected.is_some();
        let mut options = selected.unwrap_or_default();
        options.threads = self.options.threads;
        if options != self.options || supplied != self.supplied {
            // Drop old failures and a warming model as well as an active runner.
            *self = Self {
                options,
                supplied,
                lazy: self.lazy,
                ..Self::default()
            };
        }
    }

    pub(crate) fn supplied(&self) -> bool {
        self.supplied
    }

    pub(crate) fn starts_in_background(&self) -> bool {
        self.lazy
    }

    pub(crate) fn prepare(&mut self) -> std::result::Result<(), String> {
        if let Some(reason) = &self.failure {
            return Err(reason.clone());
        }
        if self.session.is_none() {
            if self.options.runner.is_none() {
                self.options.runner.clone_from(&self.runner);
            }
            if self.lazy {
                let model = self.prepare_in_background()?;
                self.session = Some(model.session(self.options.threads));
                return Ok(());
            }
            let model = self.options.model();
            match model {
                // The engine would look beside the calling program; the library never does.
                Ok(_) if self.options.runner.is_none() => {
                    let reason = "no folder of model programs given".to_owned();
                    self.failure = Some(reason.clone());
                    return Err(reason);
                }
                Ok(model) => self.session = Some(model.session(self.options.threads)),
                Err(error) => {
                    let reason = error.reason(true).to_owned();
                    self.failure = Some(reason.clone());
                    return Err(reason);
                }
            }
        }
        Ok(())
    }

    fn prepare_in_background(&mut self) -> std::result::Result<MeaningModel, String> {
        match self.preparing.take() {
            Some(check) if check.is_finished() => {
                let model = check.join().unwrap_or_else(|_| {
                    Err("checking the meaning model stopped unexpectedly".into())
                });
                if let Err(reason) = &model {
                    self.failure = Some(reason.clone());
                }
                model
            }
            Some(check) => {
                self.preparing = Some(check);
                Err(STARTING.into())
            }
            None => {
                if self.options.runner.is_none() {
                    return Err("no folder of model programs given".into());
                }
                let options = self.options.clone();
                self.preparing = Some(
                    thread::Builder::new()
                        .name("check-meaning-model".into())
                        .spawn(move || {
                            let mut model = options
                                .model()
                                .map_err(|error| error.reason(true).to_owned())?;
                            model.start_search_without_waiting(options.threads)?;
                            Ok(model)
                        })
                        .map_err(|error| format!("could not check meaning model: {error}"))?,
                );
                Err(STARTING.into())
            }
        }
    }

    pub(crate) fn question(
        &mut self,
        question: &str,
        started: Instant,
    ) -> std::result::Result<Vector, String> {
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| "no model given".to_owned())?;
        match session.question_before(question, started + Duration::from_secs(3)) {
            Ok(vector) => Ok(vector),
            Err(error) => {
                let reason = if self.lazy && error == QuestionError::StillStarting {
                    STARTING.into()
                } else {
                    error.to_string().replace(['\r', '\n'], " ")
                };
                if error != QuestionError::StillStarting {
                    self.failures += 1;
                    if matches!(error, QuestionError::Startup(_))
                        || session.survived()
                        || self.failures >= MAX_FAILURES
                    {
                        self.failure = Some(reason.clone());
                    }
                }
                Err(reason)
            }
        }
    }

    pub fn take_diagnostics(&mut self) -> Vec<String> {
        self.session
            .as_mut()
            .map_or_else(Vec::new, Session::take_diagnostics)
    }

    pub fn close(&mut self) -> Vec<String> {
        if let Some(mut session) = self.session.take() {
            session.close();
            return session.take_diagnostics();
        }
        Vec::new()
    }

    pub(crate) fn plant_start_in_words(&mut self) {
        if plant("meaning-word-starts-runner") && self.prepare().is_ok() {
            let _ = self.question("", Instant::now());
        }
    }
}
