//! Where the speech model and its program are.
use crate::json::Obj;
use jsr_listen::{FILES, Failure, Runner};
use std::{ffi::OsString, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListenOptions {
    /// The folder of the model's files, checked when they were put there. The program checks
    /// the bytes it loads again.
    pub model: PathBuf,
    pub runtime: PathBuf,
    pub runner: PathBuf,
    pub threads: u32,
}

impl ListenOptions {
    /// Start the program. It loads the model; `Runner::ready` says when it can be asked.
    pub fn start(&self) -> Result<Runner, Failure> {
        let config = self.config().map_err(Failure::NotStarted)?;
        Runner::start(&[
            self.runner.clone().into_os_string(),
            OsString::from("listen"),
            config.into(),
        ])
    }

    fn config(&self) -> Result<String, String> {
        let name = |path: PathBuf| {
            path.to_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("path is not UTF-8: {}", path.display()))
        };
        let file = |n: usize| -> Result<String, String> {
            Ok(Obj::new()
                .str("path", &name(self.model.join(FILES[n].path))?)
                .str("sha256", FILES[n].sha256)
                .finish())
        };
        Ok(Obj::new()
            .str("library", &name(self.runtime.clone())?)
            .raw("model", &file(0)?)
            .raw("tokenizer", &file(1)?)
            .int("threads", u64::from(self.threads))
            .finish())
    }
}
