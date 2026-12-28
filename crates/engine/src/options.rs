use crate::{Error, Result, RunBounds, usage};
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    path::PathBuf,
};

/// How many files the table's level 0 holds before the store merges them into level 1 (a
/// guess). A commit of the engine is a few hundred rows, far below a table file: at the
/// store's own 4 every fourth commit wrote level 1 again (2.3 GB written for 100,000 files
/// against 0.7 GB with 32; engine README, figures).
pub const TABLE_LEVEL0_FILES: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub file_bytes: u64,
    pub chars: usize,
    pub memory_bytes: usize,
    pub ms: u64,
    pub depth: usize,
    pub entries: u64,
    pub pixels: u64,
}
impl Default for Bounds {
    fn default() -> Self {
        Self {
            file_bytes: 104_857_600,
            chars: 10_485_760,
            memory_bytes: 536_870_912,
            ms: 60_000,
            depth: 64,
            entries: 10_000_000,
            pixels: 50_000_000,
        }
    }
}
impl Bounds {
    pub fn set(&mut self, pair: &str) -> Result<()> {
        let (name, value) = pair
            .split_once('=')
            .ok_or_else(|| usage("expected bound=value"))?;
        let n: u64 = value.parse().map_err(|_| usage("invalid bound"))?;
        let size = || usize::try_from(n).map_err(|_| usage("bound too large"));
        match name {
            "file-bytes" => self.file_bytes = n,
            "chars" => self.chars = size()?,
            "memory-bytes" => self.memory_bytes = size()?,
            "ms" => self.ms = n,
            "depth" => self.depth = size()?,
            "entries" => self.entries = n,
            // The recognizer's own limit (crates/recognize); a larger ceiling would promise
            // pages it cannot take, so it is refused rather than clamped.
            "pixels"
                if n > jsr_scans::runner::MAX_PIXELS as u64
                    && !crate::plant("scan-pixel-limit-accepted") =>
            {
                return Err(usage("pixels bound above 50000000, the recognizer's limit"));
            }
            "pixels" => self.pixels = n,
            _ => return Err(usage("unknown bound")),
        }
        Ok(())
    }
    pub fn key(&self) -> String {
        format!(
            "chars={};file-bytes={};memory-bytes={}",
            self.chars, self.file_bytes, self.memory_bytes
        )
    }
    pub fn arguments(&self) -> Vec<String> {
        self.scans().arguments()
    }
    /// The bounds the scans part uses.
    pub fn scans(&self) -> jsr_scans::Bounds {
        jsr_scans::Bounds {
            file_bytes: self.file_bytes,
            chars: self.chars,
            memory_bytes: self.memory_bytes,
            ms: self.ms,
            pixels: self.pixels,
        }
    }
    pub fn marks_bytes(&self) -> Result<usize> {
        self.chars
            .checked_mul(8)
            .and_then(|n| n.checked_add(8 * 1024 * 1024))
            .ok_or_else(|| usage("helper marks bound overflow"))
    }
    pub fn output_bytes(&self) -> Result<usize> {
        self.chars
            .checked_mul(4)
            .and_then(|n| n.checked_add(1_048_576))
            .and_then(|n| n.checked_add(self.marks_bytes().ok()?))
            .and_then(|n| n.checked_add(jsr_record::MAX_EVIDENCE_BYTES))
            .ok_or_else(|| usage("helper output bound overflow"))
    }
}
/// Where the program's own reader is, when Tesseract is the reader of the run.
#[derive(Clone, Debug)]
pub struct SecondReader {
    pub models: PathBuf,
    pub runtime: PathBuf,
    pub runner: PathBuf,
}
#[derive(Clone, Debug)]
pub struct Options {
    pub models: Option<PathBuf>,
    pub runtime: Option<PathBuf>,
    pub runner: Option<PathBuf>,
    pub recognize_threads: usize,
    /// How many helpers read scanned pages ahead of the run; 0 for none.
    pub scan_helpers: usize,
    /// The own reader beside Tesseract, for photographed pages; none without both.
    pub second: Option<SecondReader>,
    pub meaning: crate::MeaningOptions,
    /// The picture model, where the person has it.
    pub look: Option<crate::LookOptions>,
    /// The speech model, where the person has it.
    pub listen: Option<crate::ListenOptions>,
    pub commit_every: usize,
    pub walk_batch: usize,
    pub commit_bytes: usize,
    pub helpers: usize,
    /// The most that the word pieces of one merge may be long together.
    pub piece_merge_bytes: u64,
    pub fingerprint_all: bool,
    pub bounds: Bounds,
    pub helper: Vec<OsString>,
    /// The folders of JustSearch itself: the index being written and the program's places.
    pub own: Vec<PathBuf>,
    pub reader_makers: BTreeMap<String, String>,
    pub maker: Option<String>,
    pub maker_for: BTreeMap<String, String>,
    pub now: Option<i128>,
    pub small: bool,
    pub stop: Option<u64>,
    /// The recognition route and the cheap reader's program, language data and language.
    pub route: jsr_scans::Route,
    pub tesseract: Option<PathBuf>,
    pub tessdata: Option<PathBuf>,
    pub language: Option<String>,
    /// No recognition option was given (`parse` sets it): the default reading may read PDF
    /// pages without native words (jsr_scans::Options::default).
    pub default_reading: bool,
    /// `--help` stood as an option (not as an option's value) where `parse_with_help` allows
    /// it: nothing more is checked.
    pub help: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            models: None,
            runtime: None,
            runner: None,
            recognize_threads: 1,
            scan_helpers: 0,
            second: None,
            meaning: crate::MeaningOptions::default(),
            look: None,
            listen: None,
            commit_every: 5_000,
            walk_batch: 50_000,
            commit_bytes: 8 << 20,
            helpers: 4,
            piece_merge_bytes: 268_435_456,
            fingerprint_all: false,
            bounds: Bounds::default(),
            helper: Vec::new(),
            own: Vec::new(),
            reader_makers: BTreeMap::new(),
            maker: None,
            maker_for: BTreeMap::new(),
            now: None,
            small: false,
            stop: None,
            route: jsr_scans::Route::Heavy,
            tesseract: None,
            tessdata: None,
            language: None,
            default_reading: false,
            help: false,
        }
    }
}
impl Options {
    pub fn maker(&self, kind: &str) -> String {
        let maker = self
            .maker_for
            .get(kind)
            .or(self.maker.as_ref())
            .map(|s| {
                if s.strip_prefix(kind)
                    .is_some_and(|rest| rest.starts_with([' ', ':']))
                {
                    s.clone()
                } else {
                    format!("{kind}:{s}")
                }
            })
            .unwrap_or_else(|| {
                self.reader_makers
                    .get(kind)
                    .cloned()
                    .unwrap_or_else(|| format!("{kind} 1"))
            });
        if kind == "pdf" && cfg!(feature = "scan-pdf") {
            format!("{maker}-check")
        } else {
            maker
        }
    }
    /// The model's runtime belongs to the vector runner, not to the OCR route.
    pub fn select_meaning(&mut self, model: Option<crate::MeaningOptions>) {
        self.meaning = model.unwrap_or_default();
        if crate::plant("personal-meaning-disables-ocr") && self.meaning.model.is_some() {
            self.default_reading = false;
        }
    }

    /// What starting a recognition runner needs.
    pub fn scans(&self) -> jsr_scans::Options {
        jsr_scans::Options {
            bounds: self.bounds.scans(),
            models: self.models.clone(),
            runtime: self.runtime.clone(),
            runner: if crate::plant("meaning-overrides-ocr-runner") {
                self.meaning.runner.clone()
            } else {
                self.runner.clone()
            },
            threads: self.recognize_threads,
            helper: self.helper.clone(),
            max_item_bytes: self.store().max_item_bytes,
            upkeep_bytes: self.store().upkeep_bytes,
            route: self.route,
            cheap: match (&self.tessdata, &self.language) {
                (Some(tessdata), Some(language)) => Some(jsr_scans::cheap::Settings {
                    program: self
                        .tesseract
                        .clone()
                        .unwrap_or_else(|| PathBuf::from("tesseract")),
                    tessdata: tessdata.clone(),
                    language: language.clone(),
                }),
                _ => None,
            },
            default: self.default_reading,
            second: self.second.is_some()
                && self.route == jsr_scans::Route::Cheap
                && self
                    .language
                    .as_deref()
                    .is_some_and(jsr_scans::scan_model::writes),
        }
    }
    /// The own reader for photographed pages, with the bounds of every other scan.
    pub(crate) fn second_reader(&self) -> jsr_scans::Options {
        let mut options = self.scans();
        options.route = jsr_scans::Route::Heavy;
        options.cheap = None;
        options.second = false;
        if let Some(second) = &self.second {
            options.models = Some(second.models.clone());
            options.runtime = Some(second.runtime.clone());
            options.runner = Some(second.runner.clone());
        }
        options
    }
    /// What one merged word piece may hold. A merge is planned within it, so none fails on
    /// it; the small driver's ceilings are low enough for a check to reach them.
    pub fn merge_limits(&self) -> jsr_wordindex::Limits {
        let limits = jsr_wordindex::Limits::default();
        if self.small {
            jsr_wordindex::Limits {
                documents: 1_000,
                terms: 20_000,
                ..limits
            }
        } else {
            limits
        }
    }
    pub fn store(&self) -> jsr_store::Options {
        if self.small {
            jsr_store::Options::small()
        } else if crate::plant("level0-as-the-store-says") {
            jsr_store::Options::default()
        } else {
            jsr_store::Options {
                level0_files: TABLE_LEVEL0_FILES,
                ..jsr_store::Options::default()
            }
        }
    }
    pub fn parse(args: &[impl AsRef<OsStr>]) -> Result<(Self, Vec<PathBuf>)> {
        Self::parse_as(args, false, None)
    }
    /// As `parse`, with `--help` an option of its own (jsr's index and update ask for it).
    pub fn parse_with_help(args: &[impl AsRef<OsStr>]) -> Result<(Self, Vec<PathBuf>)> {
        Self::parse_as(args, true, None)
    }
    pub fn parse_run(args: &[impl AsRef<OsStr>]) -> Result<(Self, Vec<PathBuf>, RunBounds, bool)> {
        let mut run = (RunBounds::default(), false);
        let (mut options, paths) = Self::parse_as(args, true, Some(&mut run))?;
        if cfg!(feature = "planted") && std::env::var_os("JSR_TEST_GONE_SMALL_BATCH").is_some() {
            options.walk_batch = 32;
        }
        Ok((options, paths, run.0, run.1))
    }
    fn parse_as(
        args: &[impl AsRef<OsStr>],
        help: bool,
        mut run: Option<&mut (RunBounds, bool)>,
    ) -> Result<(Self, Vec<PathBuf>)> {
        let mut o = Self::default();
        let mut paths = Vec::new();
        let mut route_given = false;
        let mut args = args.iter().map(AsRef::as_ref);
        while let Some(arg) = args.next() {
            let mut next = || {
                args.next()
                    .ok_or_else(|| usage("missing option value"))?
                    .to_str()
                    .ok_or_else(|| usage("option value is not text"))
            };
            let mut number = || {
                next()?
                    .parse::<usize>()
                    .map_err(|_| usage("invalid option number"))
            };
            match arg.to_str().unwrap_or("") {
                "--models" | "--runtime" | "--runner" => {
                    let path = PathBuf::from(
                        args.next()
                            .ok_or_else(|| usage("missing recognition path"))?,
                    );
                    match arg.to_str() {
                        Some("--models") => o.models = Some(path),
                        Some("--runtime") => o.runtime = Some(path),
                        _ => o.runner = Some(path),
                    }
                }
                "--recognize-threads" => o.recognize_threads = number()?,
                "--route" => {
                    route_given = true;
                    o.route = match next()? {
                        "heavy" => jsr_scans::Route::Heavy,
                        "cheap" => jsr_scans::Route::Cheap,
                        _ => return Err(usage("--route is heavy or cheap")),
                    }
                }
                "--tesseract" | "--tessdata" => {
                    let path = PathBuf::from(
                        args.next()
                            .ok_or_else(|| usage("missing cheap reader path"))?,
                    );
                    if arg.to_str() == Some("--tesseract") {
                        o.tesseract = Some(path);
                    } else {
                        o.tessdata = Some(path);
                    }
                }
                "--language" => o.language = Some(next()?.to_owned()),
                "--meaning-model" | "--meaning-runner" | "--meaning-threads" => {
                    o.meaning.set(arg, args.next())?;
                }
                "--small" => {
                    o.small = true;
                    o.walk_batch = 7;
                    o.commit_every = 3;
                    o.commit_bytes = 16_384;
                }
                "--commit-every" => o.commit_every = number()?,
                "--helpers" => o.helpers = number()?,
                "--piece-merge-bytes" => {
                    o.piece_merge_bytes = next()?
                        .parse()
                        .map_err(|_| usage("invalid option number"))?
                }
                "--bound" => {
                    let pair = next()?;
                    if let Some(run) = &mut run
                        && run.0.set(pair)?
                    {
                        continue;
                    }
                    o.bounds.set(pair)?;
                }
                "--light" if run.is_some() => {
                    if let Some(run) = &mut run {
                        run.1 = true;
                    }
                }
                "--helper-cmd" => {
                    o.helper = next()?.split_whitespace().map(OsString::from).collect()
                }
                "--maker" => o.maker = Some(next()?.to_owned()),
                "--maker-for" => {
                    let (kind, maker) = next()?
                        .split_once('=')
                        .ok_or_else(|| usage("expected kind=maker"))?;
                    if ![
                        "text", "code", "csv", "tsv", "json", "pdf", "doc", "xls", "ppt", "docx",
                        "xlsx", "pptx", "html", "epub", "rtf", "odt", "ods", "odp",
                    ]
                    .contains(&kind)
                    {
                        return Err(usage("unknown reader kind"));
                    }
                    o.maker_for.insert(kind.to_owned(), maker.to_owned());
                }
                "--now" => o.now = Some(next()?.parse().map_err(|_| usage("invalid time"))?),
                "--stop-after-disk-ops" => {
                    o.stop = Some(next()?.parse().map_err(|_| usage("invalid stop"))?)
                }
                "--fingerprint-all" => o.fingerprint_all = true,
                "--help" if help || crate::plant("help-in-every-parser") => o.help = true,
                "-h" if help => o.help = true,
                s if s.starts_with('-') => return Err(usage("unknown option")),
                _ => paths.push(PathBuf::from(arg)),
            }
        }
        if o.help {
            return Ok((o, paths));
        }
        if o.commit_every == 0
            || o.helpers == 0
            || o.recognize_threads == 0
            || o.recognize_threads > i32::MAX as usize
        {
            return Err(Error::new(jsr_store::Kind::Usage, "zero batch or helpers"));
        }
        o.bounds.output_bytes()?;
        // Any recognition option is a request of its own: the default reading is for none.
        o.default_reading = !(route_given && !crate::plant("default-ignores-explicit-heavy")
            || o.models.is_some()
            || o.runtime.is_some()
            || o.runner.is_some()
            || o.tesseract.is_some()
            || o.tessdata.is_some()
            || o.language.is_some());
        // The cheap reader's settings come with the cheap route, whole.
        let cheap_given = o.tesseract.is_some() || o.tessdata.is_some() || o.language.is_some();
        match o.route {
            jsr_scans::Route::Heavy if cheap_given => {
                return Err(usage(
                    "--tesseract, --tessdata and --language need --route cheap",
                ));
            }
            jsr_scans::Route::Cheap if o.tessdata.is_none() || o.language.is_none() => {
                return Err(usage("--route cheap needs --tessdata and --language"));
            }
            _ => {}
        }
        Ok((o, paths))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn using_meaning_does_not_replace_the_default_reader() -> crate::Result<()> {
        let (mut options, _, _, _) = super::Options::parse_run(&[] as &[&str])?;
        assert!(options.scans().default);
        options.select_meaning(Some(crate::MeaningOptions {
            model: Some("model".into()),
            runtime: Some("library".into()),
            runner: Some("jsr-embed".into()),
            threads: 1,
        }));
        assert!(options.meaning.model.is_some());
        assert!(options.scans().default);
        assert!(options.scans().runtime.is_none());
        Ok(())
    }

    #[test]
    fn pixels_bound_above_the_recognizer_limit_is_refused() {
        let mut b = super::Bounds::default();
        assert!(b.set("pixels=50000001").is_err());
        assert_eq!(b.pixels, 50_000_000);
        assert!(b.set("pixels=1000").is_ok());
        assert!(b.set("pixels=50000000").is_ok());
        assert_eq!(b.pixels, 50_000_000);
    }
    #[test]
    fn the_shared_parser_rejects_help_as_an_unknown_option() {
        // enginetool's run, forget and upkeep parse with it; jsr's index and update alone use
        // `parse_with_help` (crates/jsr/tests/default_reading.rs).
        for args in [
            &["INDEX", "--help"][..],
            &["--help"],
            &["--help", "--helpers", "0"],
        ] {
            assert!(
                matches!(super::Options::parse(args),
                    Err(e) if e.kind == jsr_store::Kind::Usage && e.message == "unknown option"),
                "{args:?}"
            );
        }
    }
}
