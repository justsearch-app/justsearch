//! Where the picture model and its program are.
use crate::json::Obj;
use jsr_look::{FILES, Failure, Runner};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookOptions {
    /// The folder of the model's files, checked when they were put there. The program checks
    /// the bytes it loads again.
    pub model: PathBuf,
    pub runtime: PathBuf,
    pub runner: PathBuf,
    pub threads: u32,
}

impl LookOptions {
    /// Start the program. It loads the model; `Runner::ready` says when it can be asked.
    pub fn start(&self) -> Result<Runner, Failure> {
        let config = self.config().map_err(Failure::NotStarted)?;
        Runner::start(&[
            self.runner.clone().into_os_string(),
            OsString::from("look"),
            config.into(),
        ])
    }

    fn config(&self) -> Result<String, String> {
        fn name(path: &Path) -> Result<&str, String> {
            path.to_str()
                .ok_or_else(|| format!("path is not UTF-8: {}", path.display()))
        }
        let file = |n: usize| -> Result<String, String> {
            Ok(Obj::new()
                .str("path", name(&self.model.join(FILES[n].path))?)
                .str("sha256", FILES[n].sha256)
                .finish())
        };
        let network = |n: usize| -> Result<String, String> {
            Ok(Obj::new()
                .raw("network", &file(n)?)
                .raw("weights", &file(n + 1)?)
                .finish())
        };
        Ok(Obj::new()
            .str("library", name(&self.runtime)?)
            .raw("text", &network(0)?)
            .raw("picture", &network(2)?)
            .raw("tokenizer", &file(4)?)
            .int("threads", u64::from(self.threads))
            .finish())
    }
}
