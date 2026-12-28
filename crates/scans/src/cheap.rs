//! The cheap first reading (README, "Cheap first reading"): Tesseract run once per page as a
//! contained foreign program, its word table turned into lines. The stage asks it through
//! `Cheap`.
use crate::runner::Line;
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

/// The version of this reading's steps around the program: invocation and lines.
pub const VERSION: &str = "3";
/// Guesses: address space for the program with its language data, its word table's bytes.
pub const MEMORY_BYTES: u64 = 4 << 30;
pub const OUTPUT_BYTES: usize = 32 << 20;
const ERROR_BYTES: usize = 65_536;
/// Pages read at the same time slow each other down. Without more time a page that just fits
/// its limit alone would time out, and after three time-outs it is given up.
const SHARED: u32 = 2;
fn shared_time(usual: Duration) -> Duration {
    if crate::plant("ahead-no-more-time") {
        usual
    } else {
        usual * SHARED
    }
}

/// What a cheap reading gave for one page.
#[derive(Debug, PartialEq)]
pub enum Reading {
    /// Lines, possibly none.
    Read(Vec<Line>),
    Died,
    Timeout,
    Unavailable(String),
}
/// The stage's cheap reader.
pub trait Cheap {
    /// Its maker, or why it cannot run.
    fn maker(&self) -> Result<String, String>;
    fn read(&mut self, width: u32, height: u32, gray: &[u8], dpi: Option<u16>) -> Reading;
    /// As `read`, while other pages are read at the same time (README, "Reading ahead"): with
    /// `SHARED` times its usual time, of which `stopped` takes back what is above the usual.
    fn read_shared(
        &mut self,
        width: u32,
        height: u32,
        gray: &[u8],
        dpi: Option<u16>,
        _stopped: &dyn Fn() -> bool,
    ) -> Reading {
        self.read(width, height, gray, dpi)
    }
    /// The next page may take so many times the usual time.
    fn allow(&mut self, _times: u32) {}
    /// Asked while a page takes long: whether it is to end before its time is up.
    fn stop_when(&mut self, _stop: crate::runner::Stop) {}
    /// The same reader for another thread, with `SHARED` times its usual time. Its calls end
    /// early once `stop` is set. None when pages must be read one at a time.
    fn another(&self, _stop: &Arc<AtomicBool>) -> Option<Box<dyn Cheap + Send>> {
        None
    }
}

/// The settings a cheap reading is given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub program: PathBuf,
    pub tessdata: PathBuf,
    pub language: String,
}
/// An incomplete probe is not permission to replace a working reading.
/// Only a completed selection can install a different set (possibly empty).
pub enum Selection {
    Ready(Option<Settings>),
    Deferred,
}

/// Tesseract as the cheap reader: identity found once, then one contained call per page.
pub struct Tesseract {
    settings: Settings,
    program: Result<PathBuf, String>,
    maker: Result<String, String>,
    deadline: Duration,
    times: u32,
    stop: Option<Arc<AtomicBool>>,
    asked: Option<crate::runner::Stop>,
}
/// The program as an absolute path: as given, or found on PATH.
fn resolve(program: &Path) -> Result<PathBuf, String> {
    if program.components().count() > 1 || program.is_absolute() {
        return program
            .canonicalize()
            .map_err(|e| format!("{}: {e}", program.display()));
    }
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|dir| dir.join(program))
        .find(|p| p.is_file())
        .and_then(|p| p.canonicalize().ok())
        .ok_or_else(|| format!("{} not found on PATH", program.display()))
}
impl Tesseract {
    pub fn new(settings: Settings, deadline: Duration) -> Self {
        Self::open(settings, deadline, false)
    }
    pub(super) fn personal(settings: Settings, deadline: Duration) -> Self {
        Self::open(settings, deadline, true)
    }
    fn open(settings: Settings, deadline: Duration, personal: bool) -> Self {
        let program = resolve(&settings.program);
        let maker = program
            .clone()
            .and_then(|p| identity(&p, &settings, deadline, false, personal));
        Self {
            settings,
            program,
            maker,
            deadline,
            times: 1,
            stop: None,
            asked: None,
        }
    }
}
/// The default reading's reader and language (README, "The default reading"): the program
/// `--route cheap` would use (`resolve("tesseract")`, nothing past it), asked through
/// containment for `--list-langs` (both streams read) and its identity, both calls exiting 0
/// within one deadline for the two together; the language data is then read and hashed as
/// `--route cheap` does, outside that deadline. The data folder is the one `--list-langs`
/// names (TESSDATA_PREFIX is not followed: the environment is emptied); the language is
/// `default_language` of what it lists and the locale. Errors: no such program, it does not
/// run, exit 0 or answer, it names no folder or no version, neither language is listed, or
/// the deadline passed.
pub fn default_reader(deadline: Duration) -> Result<(Tesseract, String), String> {
    let end = Instant::now() + deadline;
    let left = || {
        if crate::plant("default-deadline-per-call") {
            return Ok(deadline);
        }
        Some(end.saturating_duration_since(Instant::now()))
            .filter(|d| !d.is_zero())
            .ok_or_else(|| "time-out".to_owned())
    };
    let program = if crate::plant("default-searches-past-first") {
        planted_search(deadline)?
    } else {
        resolve(Path::new("tesseract"))?
    };
    let (tessdata, listed) = probe_languages(&program, left()?)?;
    let language = if crate::plant("default-takes-every-language") {
        Some(listed.join("+")).filter(|l| !l.is_empty())
    } else {
        local_default_language(&listed)
    }
    .ok_or("neither eng nor the locale's language is installed")?;
    let settings = Settings {
        program: program.clone(),
        tessdata,
        language: language.clone(),
    };
    let exit_0 = !crate::plant("default-version-exit-ignored");
    let maker = identity(&program, &settings, left()?, exit_0, false)?;
    let reader = Tesseract {
        settings,
        program: Ok(program),
        maker: Ok(maker),
        deadline,
        times: 1,
        stop: None,
        asked: None,
    };
    Ok((reader, language))
}
/// Keep the executable and data folder from the same listing for an idle run.
pub struct Installation {
    pub program: PathBuf,
    pub tessdata: PathBuf,
    pub languages: Vec<String>,
}

pub fn installation(deadline: Duration) -> Result<Installation, String> {
    let program = installed_program()?;
    let (tessdata, languages) = language_listing(
        &program,
        query_installation(&program, &["--list-langs".into()], &[], deadline)?,
    )?;
    Ok(Installation {
        program,
        tessdata,
        languages,
    })
}

impl Installation {
    /// Identify the default reader without a user page or a second listing.
    pub fn default_identity(&self, deadline: Duration) -> Result<(String, String), String> {
        let language = local_default_language(&self.languages)
            .ok_or("neither eng nor the locale's language is installed")?;
        let args = version_args(&self.tessdata, &language);
        let result = query_installation(&self.program, &args, BLANK, deadline)?;
        Ok((program_version(&self.program, result, true)?, language))
    }
}

/// The installed names, without loading or hashing a language file.
pub fn installed_languages(deadline: Duration) -> Result<Vec<String>, String> {
    Ok(installation(deadline)?.languages)
}

/// Only personal runs use this rule. An explicit command may still name
/// any tested reader, but Windows never discovers Tesseract for the user.
pub fn on_path() -> bool {
    !cfg!(windows) && installed_program().is_ok()
}

fn installed_program() -> Result<PathBuf, String> {
    resolve(Path::new(if cfg!(windows) {
        "tesseract.exe"
    } else {
        "tesseract"
    }))
}

/// Ask the installed recogniser to read an image with one supplied language pack.
#[cfg(not(windows))]
pub fn probe_language(tessdata: &Path, language: &str, picture: &[u8]) -> Result<(), String> {
    probe_language_before(tessdata, language, picture, Duration::from_secs(30))
}

#[cfg(not(windows))]
pub fn probe_language_before(
    tessdata: &Path,
    language: &str,
    picture: &[u8],
    deadline: Duration,
) -> Result<(), String> {
    let program = installed_program()?;
    let mut args = vec!["stdin".into(), "stdout".into(), "--tessdata-dir".into()];
    args.push(tessdata.as_os_str().to_owned());
    args.extend(["-l", language, "--oem", "1", "--psm", "3", "--dpi", "300"].map(OsString::from));
    let (text, error, success) = contained_both(&program, &args, picture, deadline)
        .map_err(|why| format!("tesseract: {why}"))?;
    if !success {
        let error = String::from_utf8_lossy(&error);
        return Err(format!("tesseract: probe failed {}", error.trim()));
    }
    let text = std::str::from_utf8(&text).map_err(|e| format!("tesseract probe text: {e}"))?;
    if text.trim().is_empty() {
        return Err("tesseract: the probe returned no text".into());
    }
    Ok(())
}

fn query_installation(
    program: &Path,
    args: &[OsString],
    input: &[u8],
    deadline: Duration,
) -> Result<(Vec<u8>, Vec<u8>, bool), String> {
    if cfg!(windows) {
        // This is a query to the user's installed program with no input file.
        let mut command = std::process::Command::new(program);
        command.args(args);
        run_both(command, program, input, deadline, &|_| false)
    } else {
        contained_both(program, args, input, deadline)
    }
}

fn probe_languages(program: &Path, deadline: Duration) -> Result<(PathBuf, Vec<String>), String> {
    language_listing(
        program,
        contained_both(program, &[OsString::from("--list-langs")], &[], deadline)?,
    )
}

fn language_listing(
    program: &Path,
    result: (Vec<u8>, Vec<u8>, bool),
) -> Result<(PathBuf, Vec<String>), String> {
    // A program may write its header to one stream and the list to the other.
    let (out, err, success) = result;
    if !success {
        return Err(format!("{} --list-langs failed", program.display()));
    }
    let listing = format!(
        "{}\n\n{}",
        String::from_utf8_lossy(&out),
        String::from_utf8_lossy(&err)
    );
    listed_languages(&listing).ok_or_else(|| "--list-langs named no language data folder".into())
}

/// Planted: the first `tesseract` file on PATH that names a version, past `resolve`'s choice.
fn planted_search(deadline: Duration) -> Result<PathBuf, String> {
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|dir| dir.join("tesseract"))
        .filter(|p| p.is_file())
        .find(|p| {
            probe_languages(p, deadline).is_ok_and(|(data, names)| {
                local_default_language(&names)
                    .is_some_and(|lang| probe_version(p, &data, &lang, deadline, true).is_ok())
            })
        })
        .and_then(|p| p.canonicalize().ok())
        .ok_or_else(|| "no tesseract on PATH names its version".to_owned())
}
/// The folder `--list-langs` names (absolute) and the languages listed: every other line that
/// is a language name, whichever stream it came on.
pub fn listed_languages(text: &str) -> Option<(PathBuf, Vec<String>)> {
    let header = |l: &str| {
        l.strip_prefix("List of available languages in \"")
            .and_then(|rest| rest.rsplit_once('"'))
            .map(|(folder, _)| PathBuf::from(folder))
    };
    let folder = text.lines().find_map(header)?;
    if !folder.is_absolute() {
        return None;
    }
    let listed = text
        .lines()
        .map(str::trim)
        .filter(|l| {
            header(l).is_none()
                && !l.is_empty()
                && l.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-/.".contains(&b))
        })
        .map(str::to_owned)
        .collect();
    Some((folder, listed))
}
/// The default reading's language: the locale's language if listed and not `eng`, then `eng`
/// if listed, joined by `+`; None when neither is. No other listed language is taken. The
/// locale's language goes first: with `eng` first Tesseract drops the marks of words its
/// English model also knows ("Uber" for "über", "Brotchen" for "Brötchen"), while English pages
/// read the same either way.
pub fn default_language(listed: &[String], locale: Option<&str>) -> Option<String> {
    let has = |l: &str| listed.iter().any(|x| x == l);
    let mut chosen = Vec::new();
    if let Some(l) = locale.and_then(locale_language)
        && l != "eng"
        && has(l)
    {
        chosen.push(l);
    }
    if has("eng") && !crate::plant("default-language-english-first") {
        chosen.push("eng");
    } else if has("eng") {
        chosen.insert(0, "eng");
    }
    (!chosen.is_empty()).then(|| chosen.join("+"))
}

/// The default reading's choice for this process's locale.
pub fn local_default_language(listed: &[String]) -> Option<String> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
    default_language(listed, locale.as_deref())
}

/// Tesseract's name for a locale's language (`de_DE.UTF-8` is `deu`); None for C, POSIX and
/// languages outside the table.
pub fn locale_language(locale: &str) -> Option<&'static str> {
    let base = locale.split(['.', '@']).next().unwrap_or("");
    let (language, region) = base.split_once('_').unwrap_or((base, ""));
    Some(match language {
        "zh" => match region {
            "CN" | "SG" => "chi_sim",
            "TW" | "HK" | "MO" => "chi_tra",
            _ => return None,
        },
        "af" => "afr",
        "am" => "amh",
        "ar" => "ara",
        "az" => "aze",
        "be" => "bel",
        "bg" => "bul",
        "bn" => "ben",
        "bs" => "bos",
        "ca" => "cat",
        "cs" => "ces",
        "cy" => "cym",
        "da" => "dan",
        "de" => "deu",
        "el" => "ell",
        "en" => "eng",
        "eo" => "epo",
        "es" => "spa",
        "et" => "est",
        "eu" => "eus",
        "fa" => "fas",
        "fi" => "fin",
        "fr" => "fra",
        "ga" => "gle",
        "gl" => "glg",
        "gu" => "guj",
        "he" => "heb",
        "hi" => "hin",
        "hr" => "hrv",
        "hu" => "hun",
        "hy" => "hye",
        "id" => "ind",
        "is" => "isl",
        "it" => "ita",
        "ja" => "jpn",
        "ka" => "kat",
        "kk" => "kaz",
        "km" => "khm",
        "kn" => "kan",
        "ko" => "kor",
        "lo" => "lao",
        "lt" => "lit",
        "lv" => "lav",
        "mk" => "mkd",
        "ml" => "mal",
        "mr" => "mar",
        "ms" => "msa",
        "my" => "mya",
        "nb" | "nn" | "no" => "nor",
        "ne" => "nep",
        "nl" => "nld",
        "pa" => "pan",
        "pl" => "pol",
        "pt" => "por",
        "ro" => "ron",
        "ru" => "rus",
        "si" => "sin",
        "sk" => "slk",
        "sl" => "slv",
        "sq" => "sqi",
        "sr" => "srp",
        "sv" => "swe",
        "sw" => "swa",
        "ta" => "tam",
        "te" => "tel",
        "th" => "tha",
        "tl" => "tgl",
        "tr" => "tur",
        "uk" => "ukr",
        "ur" => "urd",
        "uz" => "uzb",
        "vi" => "vie",
        _ => return None,
    })
}
// Existing form 2 only accepts a-z and _ per name. For a setting that also
// uses capitals or digits, use reader version `<VERSION>-x` and represent each byte by
// two letters (a..p, high nibble first). Keep the language separators and
// every unextended maker unchanged. Actual filenames and calls use the
// original spelling. -rN may follow the version on a repeat reading.
fn encode_names(names: &str) -> String {
    let mut out = String::new();
    for b in names.bytes() {
        if b == b'+' {
            out.push('+');
        } else {
            out.push(char::from(b'a' + (b >> 4)));
            out.push(char::from(b'a' + (b & 15)));
        }
    }
    out
}

pub fn extended(maker: &str) -> bool {
    maker
        .strip_prefix("tesseract ")
        .map(|v| v.trim_start_matches(|c: char| c.is_ascii_digit()))
        .and_then(|v| v.strip_prefix("-x"))
        .is_some_and(|rest| rest.starts_with(';') || rest.starts_with("-r"))
}

pub fn recorded_language<'a>(maker: &str, names: &'a str) -> std::borrow::Cow<'a, str> {
    if extended(maker) {
        encode_names(names).into()
    } else {
        names.into()
    }
}

/// The maker: our steps' version, the program's own version, each language's data hash and
/// the fixed engine and segmentation modes.
/// `exit_0`: the identity call must also exit 0 (the default reading's probe; `--route cheap` takes
/// any exit that names a version).
fn identity(
    program: &Path,
    s: &Settings,
    deadline: Duration,
    exit_0: bool,
    personal: bool,
) -> Result<String, String> {
    if s.language.is_empty()
        || !s.language.split('+').all(|l| {
            !l.is_empty()
                && l.bytes().all(|b| {
                    b.is_ascii_lowercase() || b == b'_' || personal && b.is_ascii_alphanumeric()
                })
        })
    {
        return Err(format!(
            "language {:?} is not lower-case letters joined by +",
            s.language
        ));
    }
    let version = probe_version(program, &s.tessdata, &s.language, deadline, exit_0)?;
    let mut hashes = Vec::new();
    for l in s.language.split('+') {
        let path = s.tessdata.join(format!("{l}.traineddata"));
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        hashes.push(jsr_record::lower_hex(&Sha256::digest(&bytes)));
    }
    let special = s
        .language
        .bytes()
        .any(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    let (steps, names) = if special {
        (format!("{VERSION}-x"), encode_names(&s.language))
    } else {
        (VERSION.to_owned(), s.language.clone())
    };
    Ok(format!(
        "tesseract {steps};program={version};language={};data={};oem=1;psm=3",
        names,
        hashes.join("+")
    ))
}

// The feature report can resolve the local hostname through libcurl. Ask for
// Tesseract's own hOCR header instead. No user image, path or text goes on stdin.
const BLANK: &[u8] = b"P5\n1 1\n255\n\xff";

fn version_args(tessdata: &Path, language: &str) -> Vec<OsString> {
    let first = language
        .split_once('+')
        .map_or(language, |(first, _)| first);
    let mut args = vec![
        "-".into(),
        "stdout".into(),
        "--tessdata-dir".into(),
        tessdata.as_os_str().to_owned(),
    ];
    args.extend(
        [
            "-l",
            first,
            "--oem",
            "1",
            "--psm",
            "6",
            "-c",
            "tessedit_create_hocr=1",
            "-c",
            "tessedit_create_txt=0",
        ]
        .map(OsString::from),
    );
    args
}

fn probe_version(
    program: &Path,
    tessdata: &Path,
    language: &str,
    deadline: Duration,
    exit_0: bool,
) -> Result<String, String> {
    let args = version_args(tessdata, language);
    program_version(
        program,
        contained_both(program, &args, BLANK, deadline)?,
        exit_0,
    )
}

fn program_version(
    program: &Path,
    (out, err, ok): (Vec<u8>, Vec<u8>, bool),
    exit_0: bool,
) -> Result<String, String> {
    if exit_0 && !ok {
        return Err(format!("{} identity probe failed", program.display()));
    }
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out),
        String::from_utf8_lossy(&err)
    );
    text.lines()
        .find_map(|l| {
            l.trim()
                .strip_prefix("<meta name='ocr-system' content='tesseract ")?
                .strip_suffix("' />")
        })
        .filter(|v| {
            !v.is_empty()
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
        .map(str::to_owned)
        .ok_or_else(|| "the program did not name a Tesseract version".into())
}
/// Run a contained program with input, within the deadline; its output and whether it
/// ended on its own with success. Errors: it could not be started, or it was not contained.
/// `stop`, asked with the time passed, ends it like a passed deadline.
fn contained_run(
    program: &Path,
    args: &[OsString],
    input: &[u8],
    deadline: Duration,
    stop: &dyn Fn(Duration) -> bool,
) -> Result<(Vec<u8>, bool), String> {
    let started = Instant::now();
    let command = page_command(program, args, deadline)?;
    let left = deadline.saturating_sub(started.elapsed());
    if left.is_zero() {
        return Err("time-out".into());
    }
    run_both(command, program, input, left, stop).map(|(out, _, ok)| (out, ok))
}

fn page_command(
    program: &Path,
    args: &[OsString],
    deadline: Duration,
) -> Result<std::process::Command, String> {
    // prlimit and setpriv both exec in place. Keep the limits, pipes
    // and PID, including for a stopped page reader.
    #[cfg(target_os = "linux")]
    if !crate::plant("page-helpers-outlive-owner")
        && let Some(setpriv) = parent_death_tool(deadline)
    {
        let mut wrapped = vec!["--pdeathsig=KILL".into(), "--".into(), program.into()];
        wrapped.extend_from_slice(args);
        return contained(setpriv, &wrapped, deadline);
    }
    contained(program, args, deadline)
}

// Older util-linux installations may lack setpriv or its parent-death
// option. Check once without exposing a page or changing the OCR command.
#[cfg(target_os = "linux")]
fn parent_death_tool(deadline: Duration) -> Option<&'static Path> {
    static TOOL: std::sync::OnceLock<Option<&Path>> = std::sync::OnceLock::new();
    if let Some(result) = TOOL.get() {
        return *result;
    }
    let tool = ["/usr/bin/setpriv", "/bin/setpriv"]
        .into_iter()
        .map(Path::new)
        .find(|path| path.is_file())?;
    let limit = deadline.min(Duration::from_millis(100));
    let args = ["--pdeathsig=KILL", "--", "/bin/true"].map(OsString::from);
    let probe = contained(tool, &args, limit)
        .and_then(|command| run_both(command, tool, &[], limit, &|_| false));
    // A timeout or launch failure says nothing about support. Keep the
    // wrapper for this page and try the probe again on a later page.
    let Ok((_, _, ok)) = probe else {
        return Some(tool);
    };
    *TOOL.get_or_init(|| ok.then_some(tool))
}

fn contained(
    program: &Path,
    args: &[OsString],
    deadline: Duration,
) -> Result<std::process::Command, String> {
    let cpu = deadline.as_secs() + 1;
    let env = [("OMP_THREAD_LIMIT", "1")];
    jsr_sys::contained(program, args, MEMORY_BYTES, cpu, &env)
}
/// As `contained_run`, with what the program wrote to its error stream (bounded).
fn contained_both(
    program: &Path,
    args: &[OsString],
    input: &[u8],
    deadline: Duration,
) -> Result<(Vec<u8>, Vec<u8>, bool), String> {
    let command = contained(program, args, deadline)?;
    run_both(command, program, input, deadline, &|_| false)
}

fn run_both(
    mut command: std::process::Command,
    program: &Path,
    input: &[u8],
    deadline: Duration,
    stop: &dyn Fn(Duration) -> bool,
) -> Result<(Vec<u8>, Vec<u8>, bool), String> {
    command.stdin(std::process::Stdio::piped());
    let (out, err, status) = run_bounded(command, program, input, OUTPUT_BYTES, deadline, stop)?;
    Ok((out, err, status.is_some_and(|s| s.success())))
}
/// Output, error output and how the program ended.
type Ended = (Vec<u8>, Vec<u8>, Option<std::process::ExitStatus>);
/// Run a command within the deadline; what it wrote and how it ended, none when it wrote more
/// than `most`. `input` goes to its standard input if that is a pipe.
pub(crate) fn run_bounded(
    mut command: std::process::Command,
    program: &Path,
    input: &[u8],
    most: usize,
    deadline: Duration,
    stop: &dyn Fn(Duration) -> bool,
) -> Result<Ended, String> {
    let mut child = jsr_sys::no_window(&mut command)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: {e}", program.display()))?;
    let start = Instant::now();
    let end = start + deadline;
    let mut stdin = child.stdin.take();
    let data = input.to_vec();
    // Neither the writer nor the readers are waited for past the deadline: a child of the
    // program can keep the pipes open after the program itself ended or was killed.
    std::thread::spawn(move || {
        if let Some(mut s) = stdin.take() {
            let _ = s.write_all(&data);
        }
    });
    let capped = |stream: Option<Box<dyn Read + Send>>, limit: usize| {
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let mut over = false;
            if let Some(mut s) = stream {
                let mut buf = [0u8; 65_536];
                loop {
                    match s.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) if out.len() + n <= limit => out.extend_from_slice(&buf[..n]),
                        Ok(_) => over = true,
                    }
                }
            }
            let _ = send.send((out, over));
        });
        receive
    };
    let stdout = capped(
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
        most,
    );
    let stderr = capped(
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
        ERROR_BYTES,
    );
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= end || stop(start.elapsed()) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let Some(status) = status else {
        return Err("time-out".into());
    };
    let left = || end.saturating_duration_since(Instant::now());
    let (Ok((out, over)), Ok((err, _))) =
        (stdout.recv_timeout(left()), stderr.recv_timeout(left()))
    else {
        return Err("time-out".into());
    };
    Ok((out, err, (!over).then_some(status)))
}
impl Tesseract {
    fn ended(&self) -> bool {
        self.asked.as_ref().is_some_and(|stop| stop())
    }
    fn time(&self) -> Duration {
        self.deadline.saturating_mul(self.times)
    }
    fn page(
        &self,
        width: u32,
        height: u32,
        gray: &[u8],
        dpi: Option<u16>,
        deadline: Duration,
        stop: &dyn Fn(Duration) -> bool,
    ) -> Reading {
        let program = match (&self.program, &self.maker) {
            (Ok(p), Ok(_)) => p.clone(),
            (Err(e), _) | (_, Err(e)) => return Reading::Unavailable(e.clone()),
        };
        if (width as usize).checked_mul(height as usize) != Some(gray.len()) {
            return Reading::Died;
        }
        let pgm = |width: u32, height: u32, gray: &[u8]| {
            let mut input = format!("P5\n{width} {height}\n255\n").into_bytes();
            input.extend_from_slice(gray);
            input
        };
        let mut input = pgm(width, height, gray);
        let args = |psm: &str| {
            let mut args: Vec<OsString> =
                vec!["stdin".into(), "stdout".into(), "--tessdata-dir".into()];
            args.push(self.settings.tessdata.clone().into_os_string());
            for a in ["-l", &self.settings.language, "--oem", "1", "--psm", psm] {
                args.push(a.into());
            }
            if let Some(dpi) = dpi {
                args.push("--dpi".into());
                args.push(dpi.to_string().into());
            }
            for a in ["-c", "tessedit_create_tsv=1", "-c", "tessedit_create_txt=0"] {
                args.push(a.into());
            }
            args
        };
        let start = Instant::now();
        let mut first = match contained_run(&program, &args("3"), &input, deadline, stop) {
            Err(e) if e == "time-out" => return Reading::Timeout,
            Err(e) => return Reading::Unavailable(e),
            Ok((_, false)) => return Reading::Died,
            Ok((out, true)) => match words(&out) {
                Some(words) => words,
                None => return Reading::Died,
            },
        };
        // The turn: a page photographed sideways or upside down, read as nonsense, is read
        // turned by each quarter within what is left of the page's time; the turn with the
        // most sure words stands when it has at least two and twice the first look's.
        let (mut width, mut height) = (width, height);
        let mut gray = std::borrow::Cow::Borrowed(gray);
        if turn_wanted(&first) {
            let mut best: Option<(usize, Turned, Vec<Word>)> = None;
            for quarter in [1, 2, 3] {
                let (w, h, g) = turned(width, height, &gray, quarter);
                let elapsed = start.elapsed();
                let later = |passed: Duration| stop(passed + elapsed);
                let rest = deadline.saturating_sub(elapsed);
                let Ok((out, true)) =
                    contained_run(&program, &args("3"), &pgm(w, h, &g), rest, &later)
                else {
                    break;
                };
                let Some(read) = words(&out) else { continue };
                let n = read.iter().filter(|w| sure(w)).count();
                if best.as_ref().is_none_or(|b| n > b.0) {
                    best = Some((n, (w, h, g), read));
                }
            }
            let had = first.iter().filter(|w| sure(w)).count();
            if let Some((n, (w, h, g), read)) = best
                && (n >= 2.max(2 * had) || crate::plant("turn-takes-any-turn"))
            {
                (width, height, first) = (w, h, read);
                input = pgm(w, h, &g);
                gray = std::borrow::Cow::Owned(g);
            }
        }
        let gray: &[u8] = &gray;
        // Both further looks (README, "Cheap first reading") run within what is left of the
        // page's time; failing, the first reading stands.
        let sparse = |extra: &[&str]| {
            let elapsed = start.elapsed();
            let rest = deadline.saturating_sub(elapsed);
            let later = |passed: Duration| stop(passed + elapsed);
            let mut a = args("11");
            a.extend(extra.iter().map(OsString::from));
            match contained_run(&program, &a, &input, rest, &later) {
                Ok((out, true)) => words(&out).unwrap_or_default(),
                _ => Vec::new(),
            }
        };
        // The look again: a PDF page read (nearly) empty, with a local threshold.
        if look_again_wanted(dpi, &first) {
            let threshold: &[&str] = if crate::plant("look-again-global-threshold") {
                &[]
            } else {
                &["-c", "thresholding_method=2"]
            };
            let again = sparse(threshold);
            let mut all = first;
            let added = sure_again(&all, again);
            all.extend(added);
            return Reading::Read(lines(&all));
        }
        // The second look: only where the first left text unread.
        let Some(height) = second_look_wanted(width, height, gray, &first) else {
            return Reading::Read(lines(&first));
        };
        let second = sparse(&[]);
        let mut all = first;
        let added = unread_words(&all, second, height);
        all.extend(added);
        Reading::Read(lines(&all))
    }
}
impl Cheap for Tesseract {
    fn maker(&self) -> Result<String, String> {
        self.maker.clone()
    }
    fn read(&mut self, width: u32, height: u32, gray: &[u8], dpi: Option<u16>) -> Reading {
        let stop = |_| self.stop.as_ref().is_some_and(|s| s.load(Relaxed)) || self.ended();
        self.page(width, height, gray, dpi, self.time(), &stop)
    }
    fn read_shared(
        &mut self,
        width: u32,
        height: u32,
        gray: &[u8],
        dpi: Option<u16>,
        stopped: &dyn Fn() -> bool,
    ) -> Reading {
        let stop = |passed| passed >= self.time() && stopped() || self.ended();
        self.page(width, height, gray, dpi, shared_time(self.time()), &stop)
    }
    fn allow(&mut self, times: u32) {
        self.times = times.max(1);
    }
    fn stop_when(&mut self, stop: crate::runner::Stop) {
        self.asked = Some(stop);
    }
    fn another(&self, stop: &Arc<AtomicBool>) -> Option<Box<dyn Cheap + Send>> {
        Some(Box::new(Self {
            settings: self.settings.clone(),
            program: self.program.clone(),
            maker: self.maker.clone(),
            deadline: shared_time(self.deadline),
            times: 1,
            stop: Some(Arc::clone(stop)),
            asked: None,
        }))
    }
}

/// Whether a first look read a turned page: at least three words, fewer than 20 sure ones and
/// fewer than a quarter of them sure (text read sideways comes out as many unsure words; a
/// photograph without text as almost none, a short page read upright mostly sure).
fn turn_wanted(first: &[Word]) -> bool {
    let n = first.len();
    let had = first.iter().filter(|w| sure(w)).count();
    !crate::plant("turn-never") && n >= 3 && had < 20 && had * 4 < n
}

/// A grey page's width, height and pixels.
type Turned = (u32, u32, Vec<u8>);

/// A grey page turned clockwise by `quarter` quarters.
fn turned(width: u32, height: u32, gray: &[u8], quarter: u8) -> Turned {
    let (w, h) = (width as usize, height as usize);
    let mut out = vec![0u8; w * h];
    match quarter {
        1 => {
            for y in 0..h {
                for x in 0..w {
                    out[x * h + (h - 1 - y)] = gray[y * w + x];
                }
            }
            (height, width, out)
        }
        2 => {
            for (i, &g) in gray.iter().enumerate() {
                out[w * h - 1 - i] = g;
            }
            (width, height, out)
        }
        _ => {
            for y in 0..h {
                for x in 0..w {
                    out[(w - 1 - x) * h + y] = gray[y * w + x];
                }
            }
            (height, width, out)
        }
    }
}

/// A word the first look reads surely: three letters or digits, confidence 80 or more.
fn sure(w: &Word) -> bool {
    w.confidence >= 80.0 && w.text.chars().filter(|c| c.is_alphanumeric()).count() >= 3
}

/// The first look's median height of sure words, when the page is worth a second look: the
/// first look read at least three sure words (a page of text, not a photograph of a beach),
/// and text-like ink lies outside its words (`unread_cells`).
fn second_look_wanted(width: u32, height: u32, gray: &[u8], first: &[Word]) -> Option<u32> {
    let mut heights: Vec<u32> = first
        .iter()
        .filter(|w| sure(w))
        .map(|w| w.bbox[3].saturating_sub(w.bbox[1]))
        .collect();
    if heights.len() < 3 || crate::plant("second-look-never") {
        return None;
    }
    heights.sort_unstable();
    let h = heights[heights.len() / 2].clamp(12, 200);
    (unread_cells(width, height, gray, first, h) >= 1 || crate::plant("second-look-always"))
        .then_some(h)
}

/// Whether a page gets the look again: a PDF page (it has a drawing dpi; a picture, a
/// photograph of a beach among them, never does) whose first look read fewer than three sure
/// words. Tesseract's one threshold for the page then often took the paper for ink (grey paper
/// in a white border) or the page's text for part of a picture (a slide's title, a cover's).
fn look_again_wanted(dpi: Option<u16>, first: &[Word]) -> bool {
    !crate::plant("look-again-never")
        && (dpi.is_some() || crate::plant("look-again-on-pictures"))
        && (first.iter().filter(|w| sure(w)).count() < 3
            || crate::plant("look-again-on-read-pages"))
}

/// The look again's sure words where the first look has none, in their own lines after the
/// first look's.
fn sure_again(first: &[Word], again: Vec<Word>) -> Vec<Word> {
    let keep_unsure = crate::plant("look-again-keeps-unsure");
    after_first(first, again, |w| keep_unsure || sure(w))
}

/// Otsu's threshold of a grey page: the level that best splits ink from paper.
fn otsu(gray: &[u8]) -> u8 {
    let mut hist = [0u64; 256];
    for &g in gray {
        hist[usize::from(g)] += 1;
    }
    let total = gray.len() as f64;
    let sum_all: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, &n)| i as f64 * n as f64)
        .sum();
    let (mut wb, mut sb, mut best, mut level) = (0f64, 0f64, -1f64, 0u8);
    for (i, &n) in hist.iter().enumerate() {
        wb += n as f64;
        sb += i as f64 * n as f64;
        let wf = total - wb;
        if wb == 0.0 || wf == 0.0 {
            continue;
        }
        let between = wb * wf * (sb / wb - (sum_all - sb) / wf).powi(2);
        if between > best {
            best = between;
            level = i as u8;
        }
    }
    level
}

/// Squares of twice the text height whose ink, outside the first look's words grown by a
/// third of that height, looks like text: 4 to 45 % ink, in at least 30 % of the square's
/// rows and 20 % of its columns (a ruled line fills few rows, a dark surface too much), not
/// `hollow`.
fn unread_cells(width: u32, height: u32, gray: &[u8], first: &[Word], h: u32) -> usize {
    let (w, ht) = (width as usize, height as usize);
    let level = otsu(gray);
    let mut ink: Vec<bool> = gray.iter().map(|&g| g <= level).collect();
    let grow = (h / 3) as usize;
    for word in first {
        let [x0, y0, x1, y1] = word.bbox.map(|v| v as usize);
        let (x0, y0) = (x0.saturating_sub(grow), y0.saturating_sub(grow));
        let (x1, y1) = ((x1 + grow).min(w), (y1 + grow).min(ht));
        for y in y0..y1 {
            if x0 < x1 {
                ink[y * w + x0..y * w + x1].fill(false);
            }
        }
    }
    let c = 2 * h as usize;
    let mut found = 0;
    for top in (0..ht.saturating_sub(c - 1)).step_by(c) {
        for left in (0..w.saturating_sub(c - 1)).step_by(c) {
            let (mut n, mut rows) = (0usize, 0usize);
            let mut cols = vec![false; c];
            for y in top..top + c {
                let row = &ink[y * w + left..y * w + left + c];
                let k = row.iter().filter(|&&b| b).count();
                n += k;
                if k > 0 {
                    rows += 1;
                    for (col, &b) in cols.iter_mut().zip(row) {
                        *col |= b;
                    }
                }
            }
            let share = n as f64 / (c * c) as f64;
            let columns = cols.iter().filter(|&&b| b).count();
            if (0.04..=0.45).contains(&share)
                && rows * 10 >= c * 3
                && columns * 5 >= c
                && !hollow(&ink, w, left, top, c)
            {
                found += 1;
            }
        }
    }
    found
}

/// Whether a square's ink only rings its middle: a box to tick, a frame, a circle. The middle
/// half of the ink's bounds holds no ink.
fn hollow(ink: &[bool], w: usize, left: usize, top: usize, c: usize) -> bool {
    if crate::plant("second-look-counts-boxes") {
        return false;
    }
    let at = |x: usize, y: usize| ink[(top + y) * w + left + x];
    let (mut x0, mut y0, mut x1, mut y1) = (c, c, 0, 0);
    for y in 0..c {
        for x in 0..c {
            if at(x, y) {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return false;
    }
    let (dx, dy) = ((x1 - x0) / 4, (y1 - y0) / 4);
    !(y0 + dy..y1 - dy).any(|y| (x0 + dx..x1 - dx).any(|x| at(x, y)))
}

/// The second look's words where the first has none: confidence 80 or more, a letter or
/// digit, a height between half and two and a half times the first look's text, and no more
/// than a third of its box over a word of the first look. They keep their own lines, after
/// the first look's, so its text and order stay as they were.
fn unread_words(first: &[Word], second: Vec<Word>, h: u32) -> Vec<Word> {
    after_first(first, second, |w| {
        let tall = w.bbox[3].saturating_sub(w.bbox[1]);
        w.confidence >= 80.0
            && w.text.chars().any(char::is_alphanumeric)
            && 2 * tall >= h
            && 2 * tall <= 5 * h
    })
}

/// A later look's words that `keep` accepts and that lie at most a third over a word of the
/// first look, their lines numbered after the first look's.
fn after_first(first: &[Word], later: Vec<Word>, keep: impl Fn(&Word) -> bool) -> Vec<Word> {
    let area =
        |b: &[u32; 4]| u64::from(b[2].saturating_sub(b[0])) * u64::from(b[3].saturating_sub(b[1]));
    let overlap = |a: &[u32; 4], b: &[u32; 4]| {
        u64::from(a[2].min(b[2]).saturating_sub(a[0].max(b[0])))
            * u64::from(a[3].min(b[3]).saturating_sub(a[1].max(b[1])))
    };
    let after = first
        .iter()
        .map(|w| w.line.0)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    later
        .into_iter()
        .filter(|w| {
            let own = area(&w.bbox).max(1);
            keep(w)
                && (crate::plant("second-look-over-first")
                    || first.iter().all(|f| overlap(&w.bbox, &f.bbox) * 3 <= own))
        })
        .map(|mut w| {
            w.line.0 = w.line.0.saturating_add(after);
            w
        })
        .collect()
}

/// One word of the table: its line, its box (left, top, right, bottom) and confidence.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub line: (u32, u32, u32, u32),
    pub text: String,
    pub bbox: [u32; 4],
    pub confidence: f32,
}
/// The words of Tesseract's TSV (level 5, with text and a confidence of at least 0); None
/// when the table is not one.
pub fn words(tsv: &[u8]) -> Option<Vec<Word>> {
    let text = std::str::from_utf8(tsv).ok()?;
    let mut rows = text.lines();
    let header = rows.next()?;
    if !header.starts_with("level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext") {
        return None;
    }
    let mut out = Vec::new();
    for row in rows {
        let f: Vec<&str> = row.splitn(12, '\t').collect();
        if f.len() < 11 {
            return None;
        }
        if f[0] != "5" {
            continue;
        }
        let n = |i: usize| f[i].parse::<u32>().ok();
        let (Some(page), Some(block), Some(par), Some(line)) = (n(1), n(2), n(3), n(4)) else {
            return None;
        };
        let (Some(l), Some(t), Some(w), Some(h)) = (n(6), n(7), n(8), n(9)) else {
            return None;
        };
        let confidence = f[10].parse::<f32>().ok().filter(|c| c.is_finite())?;
        let word = f.get(11).map_or("", |s| s.trim());
        if word.is_empty() || confidence < 0.0 || word.contains(['\n', '\r']) {
            continue;
        }
        out.push(Word {
            line: (page, block, par, line),
            text: word.to_owned(),
            bbox: [l, t, l.saturating_add(w), t.saturating_add(h)],
            confidence: confidence.min(100.0),
        });
    }
    Some(out)
}
/// Lines in the table's order: their words joined by one space, the union of their boxes as
/// four corners, the character-weighted mean word confidence as a share.
pub fn lines(words: &[Word]) -> Vec<Line> {
    let mut out: Vec<(_, Vec<&Word>)> = Vec::new();
    for w in words {
        match out.last_mut() {
            Some((key, ws)) if *key == w.line => ws.push(w),
            _ => out.push((w.line, vec![w])),
        }
    }
    out.into_iter()
        .map(|(_, ws)| {
            let b = ws.iter().fold([u32::MAX, u32::MAX, 0, 0], |b, w| {
                [
                    b[0].min(w.bbox[0]),
                    b[1].min(w.bbox[1]),
                    b[2].max(w.bbox[2]),
                    b[3].max(w.bbox[3]),
                ]
            });
            let chars: f32 = ws.iter().map(|w| w.text.chars().count() as f32).sum();
            let conf: f32 = ws
                .iter()
                .map(|w| w.confidence * w.text.chars().count() as f32)
                .sum::<f32>()
                / chars.max(1.0);
            Line {
                text: ws
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                corners: [
                    [b[0] as f32, b[1] as f32],
                    [b[2] as f32, b[1] as f32],
                    [b[2] as f32, b[3] as f32],
                    [b[0] as f32, b[3] as f32],
                ],
                confidence: (conf / 100.0).clamp(0.0, 1.0),
            }
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;

    const TSV: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
        1\t1\t0\t0\t0\t0\t0\t0\t20\t10\t-1\t\n\
        5\t1\t1\t1\t1\t1\t1\t1\t4\t3\t90.5\tab\n\
        5\t1\t1\t1\t1\t2\t6\t1\t3\t3\t50\tc\n\
        5\t1\t1\t1\t2\t1\t1\t6\t8\t3\t95\tdefg\n\
        5\t1\t1\t1\t2\t2\t12\t6\t3\t3\t-1\t \n";

    #[test]
    fn a_page_turns_clockwise_by_quarters() {
        // a b c
        // d e f
        let page = b"abcdef";
        assert_eq!(turned(3, 2, page, 1), (2, 3, b"daebfc".to_vec()));
        assert_eq!(turned(3, 2, page, 2), (3, 2, b"fedcba".to_vec()));
        assert_eq!(turned(3, 2, page, 3), (2, 3, b"cfbead".to_vec()));
        let round = turned(2, 3, &turned(3, 2, page, 1).2, 3);
        assert_eq!(round, (3, 2, page.to_vec()));
    }

    #[test]
    fn identity_uses_a_fixed_white_pixel_and_the_first_selected_pack() {
        assert_eq!(BLANK, b"P5\n1 1\n255\n\xff");
        let args = version_args(Path::new("two words"), "deu+eng");
        assert_eq!(
            args,
            [
                "-",
                "stdout",
                "--tessdata-dir",
                "two words",
                "-l",
                "deu",
                "--oem",
                "1",
                "--psm",
                "6",
                "-c",
                "tessedit_create_hocr=1",
                "-c",
                "tessedit_create_txt=0"
            ]
            .map(OsString::from)
        );
    }

    #[test]
    fn identity_requires_the_programs_metadata_on_either_stream() {
        let program = Path::new("tesseract");
        let header = b"  <meta name='ocr-system' content='tesseract 5.5.0-rc_1' />\r\n";
        let result = |out: &[u8], err: &[u8], ok, require| {
            program_version(program, (out.to_vec(), err.to_vec(), ok), require)
        };
        assert_eq!(result(header, b"", true, true).unwrap(), "5.5.0-rc_1");
        assert_eq!(result(b"", header, true, true).unwrap(), "5.5.0-rc_1");
        assert!(result(header, b"", false, true).is_err());
        assert_eq!(result(header, b"", false, false).unwrap(), "5.5.0-rc_1");
        for bad in [
            "tesseract 5.5.0",
            "<meta name='ocr-system' content='tesseract ' />",
            "<meta name='ocr-system' content='tesseract bad;data' />",
            "<meta name='ocr-system' content='tesseract 5.5.0",
            "<meta name='other' content='tesseract 5' />",
        ] {
            assert!(result(bad.as_bytes(), b"", true, false).is_err());
        }
    }

    #[test]
    fn table_to_lines() {
        let ws = words(TSV.as_bytes()).unwrap();
        assert_eq!(ws.len(), 3);
        let lines = lines(&ws);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "ab c");
        assert_eq!(lines[0].corners[0], [1.0, 1.0]);
        assert_eq!(lines[0].corners[2], [9.0, 4.0]);
        assert!((lines[0].confidence - (90.5 * 2.0 + 50.0) / 3.0 / 100.0).abs() < 1e-6);
        assert!(words(b"not a table").is_none());
    }

    #[test]
    fn the_default_language_is_the_locale_s_then_eng_when_listed() {
        let listed = |ls: &[&str]| ls.iter().map(|l| (*l).to_owned()).collect::<Vec<_>>();
        let all = listed(&["deu", "eng", "osd", "fra", "chi_sim"]);
        assert_eq!(
            default_language(&all, Some("de_DE.UTF-8")).as_deref(),
            Some("deu+eng")
        );
        assert_eq!(
            default_language(&all, Some("en_US.UTF-8")).as_deref(),
            Some("eng")
        );
        assert_eq!(
            default_language(&all, Some("zh_SG")).as_deref(),
            Some("chi_sim+eng")
        );
        for none in ["C", "C.UTF-8", "POSIX", "zh_TW", "xx_YY"] {
            assert_eq!(
                default_language(&all, Some(none)).as_deref(),
                Some("eng"),
                "{none}"
            );
        }
        assert_eq!(default_language(&all, None).as_deref(), Some("eng"));
        let no_eng = listed(&["deu", "osd"]);
        assert_eq!(
            default_language(&no_eng, Some("de_AT@euro")).as_deref(),
            Some("deu")
        );
        assert_eq!(default_language(&no_eng, Some("fr_FR")), None);
        // A leading slash alone has no drive on Windows. Check both native
        // and non-native headers, with the list on either side of the header.
        for (folder, absolute) in [
            ("/usr/share/tessdata/", !cfg!(windows)),
            ("/t/", !cfg!(windows)),
            (r"C:\usr\share\tessdata\", cfg!(windows)),
            (r"D:\t\", cfg!(windows)),
            (r"C:tessdata\", false),
        ] {
            let header = format!("List of available languages in \"{folder}\" (2):");
            let expected = absolute.then(|| (PathBuf::from(folder), listed(&["eng", "osd"])));
            assert_eq!(
                listed_languages(&format!("{header}\neng\nosd\n\n")),
                expected
            );
            assert_eq!(
                listed_languages(&format!("eng\nosd\n\n\n{header}\n")),
                expected
            );
        }
        assert!(listed_languages("List of available languages (2):\neng\n").is_none());
        assert!(
            listed_languages("List of available languages in \"tessdata/\" (1):\neng\n").is_none()
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn an_expired_first_probe_cannot_disable_parent_death_on_later_pages() {
    // Exercise the first call in a fresh process, independent of other tests' probes.
    if std::env::var_os("JSR_TEST_FIRST_PROBE").is_none() {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .env("JSR_TEST_FIRST_PROBE", "1")
            .arg("an_expired_first_probe_cannot_disable_parent_death_on_later_pages")
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{}",
            String::from_utf8_lossy(&child.stdout)
        );
        return;
    }
    let tool = ["/usr/bin/setpriv", "/bin/setpriv"]
        .into_iter()
        .find(|p| Path::new(p).is_file());
    let Some(tool) = tool else { return };
    if !std::process::Command::new(tool)
        .args(["--pdeathsig=KILL", "--", "/bin/true"])
        .status()
        .unwrap()
        .success()
    {
        return;
    }
    for deadline in [Duration::ZERO, Duration::from_secs(2)] {
        let command = page_command(Path::new("/bin/true"), &[], deadline).unwrap();
        assert!(
            command.get_args().any(|a| a == "--pdeathsig=KILL"),
            "{command:?}"
        );
    }
}
