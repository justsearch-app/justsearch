//! Passage cutting, searched codes, the meaning stage and exact search over a committed ledger.
pub mod code;
mod cut;
mod earlier;
mod ledger;
mod search;
mod stage;
mod vector_runner;
mod wire;

pub use cut::{CUT_VERSION, Cut, MAX_PASSAGE_BYTES, Passage, cut, cut_version};
pub use ledger::{
    CodeLedger, CodeRow, Coverage, GROUP_SIZE, Group, Hash, LastTry, Ledger, Portion, Records,
    SearchLedger, SearchPlace, State, Version, group_key, group_key_for, groups, inspect,
    inspect_groups, inspect_groups_and_next, prefix_cut, read_vectors,
};
pub use search::{
    CodeCounts, Hit, SearchFigures, code_search_limit, search, search_code,
    search_code_with_figures, search_parts, search_with_figures,
};
pub use stage::{MAX_ROWS, MAX_STARTS, Report, StageStatus, run};
pub use vector_runner::{VectorLaunchError, VectorRunner};
pub use wire::{
    ADMITTED_LIBRARIES, CLOSE_SECONDS, Closing, ExchangeError, LaunchError, Launched, MAX_BATCH,
    MAX_READY_PAYLOAD, MAX_REPLY_PAYLOAD, MAX_THREADS, QuestionError, REQUEST_SECONDS,
    STARTUP_SECONDS, SearchStart, Session, Start, StartupError, Transport, Vector,
};

use std::fmt;

pub const MODEL_SHA256: &str = "96d8cc6199e96357b21b2fb12f6d7ffd2d4abc7b182fe94b5468fbd6dc819af7";
pub const TOKENIZER_SHA256: &str =
    "8bd47075711f75a143d1b78e01a41cc65c1c591b00d3cfeffc23db07adce1392";
pub const MAKER: &str = concat!(
    "bekko-a8m;model=96d8cc6199e96357b21b2fb12f6d7ffd2d4abc7b182fe94b5468fbd6dc819af7",
    ";tokenizer=8bd47075711f75a143d1b78e01a41cc65c1c591b00d3cfeffc23db07adce1392",
    ";embed=1;setting-normalise=31;setting-pooling=6d65616e;setting-prefix=;setting-tokens=353132",
);
pub const DIMENSIONS: usize = 384;
pub const TOKEN_LIMIT: u32 = 512;
pub const MAX_TOKENS: u32 = 4099;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error<E> {
    Ledger(E),
    Damage(jsr_record::Damage),
    InvalidQuestion(&'static str),
}

impl<E: fmt::Display> fmt::Display for Error<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ledger(error) => error.fmt(f),
            Self::Damage(error) => error.fmt(f),
            Self::InvalidQuestion(message) => f.write_str(message),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for Error<E> {}

fn damage<E>(reason: &'static str) -> Error<E> {
    Error::Damage(jsr_record::Damage(reason))
}

fn norm_error(vector: &[f32]) -> f64 {
    let squared: f64 = vector
        .iter()
        .map(|&value| f64::from(value) * f64::from(value))
        .sum();
    (squared.sqrt() - 1.0).abs()
}

fn plant(name: &str) -> bool {
    #[cfg(feature = "planted")]
    {
        std::env::var("JSR_PLANT").as_deref() == Ok(name)
    }
    #[cfg(not(feature = "planted"))]
    {
        let _ = name;
        false
    }
}
