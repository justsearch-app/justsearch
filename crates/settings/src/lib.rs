//! Saved choices and the rules they apply to the current working set.
pub mod assistant_files;
#[cfg(target_os = "linux")]
pub mod desktop_shortcut;
mod exclusions;
pub mod feedback;
pub mod spaces;
pub mod updates;
pub mod window;
pub use exclusions::{
    WorkingFolder, answer_set, chosen_for_answer, folders_in, follow_path, homes, in_place,
    is_keynote, name_fits, of_programs, reads, same_path, working_set, working_set_known,
};

use jsr_store::{Error, Kind, Result};
use jsr_sys::{PlaceKind, Places, absolute_choice, choice_bytes, names_equal, owned};
use serde::{Deserialize, Serialize};
use serde_json::value::{RawValue, to_raw_value};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const FORM: u64 = if cfg!(feature = "test-new-settings") {
    2
} else {
    1
};
/// Not "passwords": a note the person wrote themselves is read like any other.
const PASSWORDS: &str = "password files of programs";
const KEYS: &str = "keys";
const BROWSER_DATA: &str = "browser data";
/// What is left out until told otherwise, each name with what it guards.
/// The guard on key files, whose ending presentations of Keynote share.
pub(crate) const KEY_FILES: &str = "*.key";
const DEFAULT_LEFT_OUT: &[(&str, &str)] = &[
    (KEYS, ".ssh/"),
    (KEYS, ".gnupg/"),
    (KEYS, ".aws/"),
    (KEYS, ".azure/"),
    (KEYS, ".kube/"),
    (PASSWORDS, ".password-store/"),
    (BROWSER_DATA, ".mozilla/"),
    (BROWSER_DATA, "google-chrome/"),
    (BROWSER_DATA, "chromium/"),
    (BROWSER_DATA, "BraveSoftware/"),
    (BROWSER_DATA, "Chrome/"),
    (BROWSER_DATA, "Edge/"),
    (BROWSER_DATA, "Firefox/"),
    (PASSWORDS, ".env"),
    (PASSWORDS, ".netrc"),
    (PASSWORDS, ".pgpass"),
    (PASSWORDS, ".git-credentials"),
    (KEYS, "id_rsa"),
    (KEYS, "id_ed25519"),
    (PASSWORDS, "*.kdbx"),
    (PASSWORDS, "*.kdb"),
    (KEYS, "*.pem"),
    // Only what isn't a Keynote presentation (exclusions.rs, `is_keynote`).
    (KEYS, KEY_FILES),
    (KEYS, "*.p12"),
    (KEYS, "*.pfx"),
    (KEYS, "*.ppk"),
    // Saved passwords, their keys and sign-in cookies of Firefox, Thunderbird and browsers
    // built on Chromium (Chrome, Edge, Opera, Vivaldi), by exact file name: a folder of the
    // same name ("Cookies" with recipes) and other files ("logins.json.docx") are not touched.
    (PASSWORDS, "logins.json"),
    (PASSWORDS, "logins-backup.json"),
    (KEYS, "key3.db"),
    (KEYS, "key4.db"),
    (KEYS, "cert8.db"),
    (KEYS, "cert9.db"),
    (PASSWORDS, "signons.sqlite"),
    (BROWSER_DATA, "cookies.sqlite"),
    (BROWSER_DATA, "cookies.sqlite-wal"),
    (PASSWORDS, "Login Data"),
    (PASSWORDS, "Login Data-journal"),
    (PASSWORDS, "Login Data For Account"),
    (PASSWORDS, "Login Data For Account-journal"),
    (BROWSER_DATA, "Cookies"),
    (BROWSER_DATA, "Cookies-journal"),
    // Sign-in tokens of a Mozilla account, the passphrase of Thunderbird's own mail keys and
    // the key a Chromium browser seals its saved passwords with, in plain text files.
    (BROWSER_DATA, "signedInUser.json"),
    (PASSWORDS, "encrypted-openpgp-passphrase.txt"),
    (BROWSER_DATA, "Local State"),
    // More browsers by the folder only they use, and where the command lines of clouds and
    // assistants keep what they sign in with, in plain text files. Names too common for this list
    // are left out by their place (exclusions.rs, `program_place`).
    (BROWSER_DATA, "microsoft-edge/"),
    (BROWSER_DATA, "Opera Software/"),
    (BROWSER_DATA, "librewolf/"),
    (BROWSER_DATA, ".librewolf/"),
    (BROWSER_DATA, ".zen/"),
    (KEYS, "legacy_credentials/"),
    (KEYS, ".credentials.json"),
    (KEYS, ".claude.json"),
    (KEYS, "application_default_credentials.json"),
    (PASSWORDS, ".npmrc"),
    (PASSWORDS, ".pypirc"),
];
/// The first entry of the saved-password names in `DEFAULT_LEFT_OUT`.
const PASSWORDS_FROM: &str = "logins.json";
/// Set when the saved list was written by a program whose default leaves saved passwords out.
/// A list saved before is given the names it lacks once, so that also an earlier default (or an
/// own list) leaves them out; a name the person takes out later stays out of the list.
const PASSWORDS_LEFT_OUT: &str = "left_out_saved_passwords";
/// The same for the names added after them, and for the last ones of `DEFAULT_LEFT_OUT`.
const SIGN_INS_FROM: &str = "signedInUser.json";
const SIGN_INS_LEFT_OUT: &str = "left_out_sign_ins";
const ACCOUNTS_FROM: &str = "microsoft-edge/";
const ACCOUNTS_LEFT_OUT: &str = "left_out_accounts";
/// The names a list lacks that was saved without a mark, each group under its own mark.
fn names_since(marked: impl Fn(&str) -> bool) -> impl Iterator<Item = &'static str> {
    let at = |name| {
        DEFAULT_LEFT_OUT
            .iter()
            .position(|&(_, s)| s == name)
            .unwrap_or(DEFAULT_LEFT_OUT.len())
    };
    let (passwords, sign_ins) = (at(PASSWORDS_FROM), at(SIGN_INS_FROM));
    let accounts = at(ACCOUNTS_FROM);
    let group = |mark: &str, names: &'static [(&'static str, &'static str)]| {
        if marked(mark) { &[][..] } else { names }
    };
    let first = group(PASSWORDS_LEFT_OUT, &DEFAULT_LEFT_OUT[passwords..sign_ins]);
    let second = group(SIGN_INS_LEFT_OUT, &DEFAULT_LEFT_OUT[sign_ins..accounts]);
    let third = group(ACCOUNTS_LEFT_OUT, &DEFAULT_LEFT_OUT[accounts..]);
    first
        .iter()
        .chain(second)
        .chain(third)
        .map(|&(_, name)| name)
}
/// The names left out until told otherwise, by what they guard: for whoever shows the list.
pub fn left_out_by_default() -> [(&'static str, Vec<&'static str>); 3] {
    [PASSWORDS, KEYS, BROWSER_DATA].map(|what| {
        let guards = DEFAULT_LEFT_OUT
            .iter()
            .filter(|(guards, _)| *guards == what);
        (what, guards.map(|&(_, name)| name).collect())
    })
}

type Object = BTreeMap<String, Box<RawValue>>;

/// A chosen folder's earlier places (`ChosenFolder::moved_from`).
const MOVED_FROM: &str = "moved_from";
/// The home folders in a choice whose program files stay out
/// (`ChosenFolder::homes_without_programs`). An earlier program reads them.
const WITHOUT_PROGRAMS: &str = "without_programs_in";
type InputObject<'a> = BTreeMap<String, &'a RawValue>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Work {
    #[default]
    On,
    Paused,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Pace {
    #[default]
    Gentle,
    Full,
}

/// Whether something that has a model of its own is done, once the model is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Switch {
    #[default]
    On,
    Off,
}

#[derive(Debug)]
pub struct ChosenFolder {
    pub path: PathBuf,
    pub left_out: Vec<String>,
    raw: Object,
}

impl ChosenFolder {
    /// Where this choice was before `folders relocate` moved it, oldest first: an index made
    /// there answers for it until a walk has looked at the new place.
    pub fn moved_from(&self) -> Vec<PathBuf> {
        #[derive(Deserialize)]
        struct Earlier {
            path: Option<String>,
            path_hex: Option<String>,
        }
        self.raw
            .get(MOVED_FROM)
            .and_then(|field| serde_json::from_str::<Vec<Earlier>>(field.get()).ok())
            .into_iter()
            .flatten()
            .filter_map(|earlier| decode_path(earlier.path, earlier.path_hex).ok())
            .collect()
    }

    /// Below it, the home folders whose program files stay out, `/` between names and empty for
    /// itself. Which folders of programs those are goes by their names (`exclusions::of_programs`)
    /// and not by a list, so one that appears later stays out as well.
    pub fn homes_without_programs(&self) -> Vec<String> {
        self.raw
            .get(WITHOUT_PROGRAMS)
            .and_then(|field| serde_json::from_str(field.get()).ok())
            .unwrap_or_default()
    }

    fn leave_programs_out(&mut self, homes: &[PathBuf]) -> Result<()> {
        let inside: Vec<_> = homes
            .iter()
            .filter_map(|home| {
                let parts = home.strip_prefix(&self.path).ok()?.components();
                let names: Option<Vec<_>> = parts.map(|part| part.as_os_str().to_str()).collect();
                Some(names?.join("/"))
            })
            .collect();
        put(&mut self.raw, WITHOUT_PROGRAMS, &inside)
    }

    fn first(&self) -> bool {
        self.raw
            .get("prepare_first")
            .is_some_and(|field| field.get().trim() == "true")
    }
}

#[derive(Debug)]
pub struct Settings {
    pub change: Option<u64>,
    pub folders: Vec<ChosenFolder>,
    pub left_out_everywhere: Vec<String>,
    pub ocr_languages: Vec<String>,
    pub work: Work,
    pub pace: Pace,
    /// Pictures are looked at and offered by what they show.
    pub pictures: Switch,
    /// Recordings are listened to.
    pub recordings: Switch,
    raw: Object,
    work_raw: Object,
}

impl Default for Settings {
    fn default() -> Self {
        Self::with_default_languages(default_languages())
    }
}

impl Settings {
    fn with_default_languages(ocr_languages: Vec<String>) -> Self {
        Self {
            change: None,
            folders: Vec::new(),
            left_out_everywhere: DEFAULT_LEFT_OUT
                .iter()
                .map(|&(_, s)| s.to_owned())
                .collect(),
            ocr_languages,
            work: Work::default(),
            pace: Pace::default(),
            pictures: Switch::default(),
            recordings: Switch::default(),
            raw: Object::new(),
            work_raw: Object::new(),
        }
    }
}

/// The system's language first, then English: with English first Tesseract drops the marks of
/// words its English model also knows ("Uber" for "über"); English pages read the same.
fn default_languages() -> Vec<String> {
    let mut languages = Vec::new();
    if let Some(name) = locale_language() {
        languages.push(name.into());
    }
    if plant("settings-english-first") {
        languages.insert(0, "eng".into());
    } else {
        languages.push("eng".into());
    }
    languages
}

fn locale_language() -> Option<&'static str> {
    jsr_sys::user_locale()
        .as_deref()
        .and_then(jsr_scans::cheap::locale_language)
        .filter(|name| *name != "eng")
}

/// Set when the saved list was written by a program whose default reads the system's language
/// first. Earlier programs saved their default, English then the system's language, like a
/// choice; the form keeps no other mark of which it was.
const LOCAL_FIRST: &str = "ocr_languages_local_first";

/// An earlier default, English then the system's language, read as today's default.
fn earlier_default(languages: Vec<String>) -> Vec<String> {
    match (locale_language(), languages.as_slice()) {
        (Some(local), [first, second]) if first == "eng" && second == local => {
            vec![local.into(), "eng".into()]
        }
        _ => languages,
    }
}

fn unreadable(path: &Path, detail: impl std::fmt::Display) -> Error {
    Error::new(
        Kind::Refused,
        format!("{}: could not read settings: {detail}", display_path(path)),
    )
}

pub fn display_path(path: &Path) -> String {
    path.display().to_string().replace(['\n', '\r'], " ")
}

struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn line(&self, raw: &'a RawValue) -> usize {
        // Borrowed RawValues point into the original file, including inside arrays and objects.
        let start = raw.get().as_ptr().addr() - self.0.as_ptr().addr();
        if plant("settings-relative-error-line") {
            return 1;
        }
        line_at(self.0, start)
    }

    fn invalid(&self, raw: &'a RawValue, name: &str, detail: &str) -> String {
        format!("line {}: {name}: {detail}", self.line(raw))
    }

    fn parse<T: Deserialize<'a>>(
        &self,
        raw: &'a RawValue,
        name: &str,
    ) -> std::result::Result<T, String> {
        serde_json::from_str(raw.get()).map_err(|error| {
            let line = self.line(raw) + error.line().saturating_sub(1);
            let detail = error.to_string();
            let suffix = format!(" at line {} column {}", error.line(), error.column());
            format!(
                "line {line}: {name}: {}",
                detail.strip_suffix(&suffix).unwrap_or(&detail)
            )
        })
    }

    fn field<T: Deserialize<'a>>(
        &self,
        obj: &InputObject<'a>,
        name: &str,
    ) -> std::result::Result<Option<T>, String> {
        obj.get(name).map(|raw| self.parse(raw, name)).transpose()
    }

    fn required(
        &self,
        obj: &InputObject<'a>,
        parent: &'a RawValue,
        name: &str,
    ) -> std::result::Result<&'a RawValue, String> {
        obj.get(name)
            .copied()
            .ok_or_else(|| self.invalid(parent, name, "missing entry"))
    }

    fn strings(
        &self,
        obj: &InputObject<'a>,
        name: &str,
        validate: impl Fn(&str) -> std::result::Result<(), String>,
    ) -> std::result::Result<Option<Vec<String>>, String> {
        let Some(items) = self.field::<Vec<&RawValue>>(obj, name)? else {
            return Ok(None);
        };
        items
            .into_iter()
            .map(|raw| {
                let entry: String = self.parse(raw, name)?;
                validate(&entry).map_err(|detail| self.invalid(raw, name, &detail))?;
                Ok(entry)
            })
            .collect::<std::result::Result<_, _>>()
            .map(Some)
    }
}

fn line_at(bytes: &[u8], offset: usize) -> usize {
    1 + bytes[..offset]
        .iter()
        .filter(|&&byte| byte == b'\n')
        .count()
}

fn own_object(raw: InputObject<'_>) -> Object {
    raw.into_iter()
        .map(|(key, value)| (key, value.to_owned()))
        .collect()
}

fn put(obj: &mut Object, field: &str, value: &impl Serialize) -> Result<()> {
    obj.insert(field.into(), to_raw_value(value).map_err(io::Error::other)?);
    Ok(())
}

pub fn path_fields(path: &Path) -> (&'static str, String) {
    match path.to_str() {
        Some(text) => ("path", text.to_owned()),
        None => {
            use std::fmt::Write;
            let mut hex = String::new();
            for byte in path.as_os_str().as_encoded_bytes() {
                let _ = write!(hex, "{byte:02x}");
            }
            ("path_hex", hex)
        }
    }
}

pub fn decode_path(
    path: Option<String>,
    hex: Option<String>,
) -> std::result::Result<PathBuf, String> {
    let path = match (path, hex) {
        (Some(text), None) => PathBuf::from(text),
        (None, Some(hex)) => {
            let (pairs, remainder) = hex.as_bytes().as_chunks::<2>();
            if !remainder.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("invalid path_hex".into());
            }
            let bytes = pairs
                .iter()
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap_or_default(), 16))
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            PathBuf::from(jsr_sys::os_string(&bytes).map_err(|e| e.to_string())?)
        }
        _ => return Err("expected exactly one of path or path_hex".into()),
    };
    if !path.is_absolute() || path.as_os_str().as_encoded_bytes().contains(&0) {
        return Err("expected an absolute path".into());
    }
    Ok(path)
}

fn parse_folder(
    input: &Input<'_>,
    item: &RawValue,
    existing: &[ChosenFolder],
) -> std::result::Result<ChosenFolder, String> {
    let raw = input.parse::<InputObject<'_>>(item, "folders")?;
    let path_value = raw
        .get("path")
        .or_else(|| raw.get("path_hex"))
        .copied()
        .unwrap_or(item);
    let typed = decode_path(input.field(&raw, "path")?, input.field(&raw, "path_hex")?)
        .map_err(|detail| input.invalid(path_value, "folders", &detail))?;
    let path = absolute_choice(&typed)
        .map_err(|e| input.invalid(path_value, "folders", &e.to_string()))?;
    if existing
        .iter()
        .any(|folder| chosen_spelling(&folder.path, &path))
    {
        return Err(input.invalid(path_value, "folders", "duplicate chosen path"));
    }
    if input.field::<bool>(&raw, "prepare_first")?.unwrap_or(false)
        && existing.iter().any(ChosenFolder::first)
    {
        return Err(input.invalid(
            path_value,
            "folders",
            "only one folder can be prepared first",
        ));
    }
    let left_out = input
        .strings(&raw, "left_out", |entry| exclusions::validate(entry, true))?
        .unwrap_or_default();
    input.strings(&raw, WITHOUT_PROGRAMS, |home| match home {
        "" => Ok(()),
        home => exclusions::validate(home, true),
    })?;
    let mut raw = own_object(raw);
    if path.as_os_str() != typed.as_os_str() {
        raw.remove("path");
        raw.remove("path_hex");
    }
    Ok(ChosenFolder {
        path,
        left_out,
        raw,
    })
}

fn chosen_spelling(a: &Path, b: &Path) -> bool {
    names_equal(choice_bytes(a), choice_bytes(b))
}

impl Settings {
    pub fn read(places: &Places) -> Result<Self> {
        Self::read_with_defaults(places, Self::default)
    }

    /// Runs validate saved OCR choices but leave language detection to recognition.
    pub fn read_for_run(places: &Places) -> Result<Self> {
        Self::read_with_defaults(places, || Self::with_default_languages(vec!["eng".into()]))
    }

    fn read_with_defaults(places: &Places, defaults: impl Fn() -> Self) -> Result<Self> {
        let path = places.settings.join("settings.json");
        jsr_sys::owned::check(&places.settings, PlaceKind::Settings)?;
        let bytes = match owned::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(defaults()),
            Err(e) => return Err(unreadable(&path, format!("line 1: {e}"))),
        };
        let text = std::str::from_utf8(&bytes).map_err(|e| {
            unreadable(
                &path,
                format!("line {}: {e}", line_at(&bytes, e.valid_up_to())),
            )
        })?;
        let input = Input(&bytes);
        let root: &RawValue = serde_json::from_str(text).map_err(|e| unreadable(&path, e))?;
        let raw = input
            .parse::<InputObject<'_>>(root, "settings")
            .map_err(|e| unreadable(&path, e))?;
        let form_value = input
            .required(&raw, root, "form")
            .map_err(|e| unreadable(&path, e))?;
        let form: u64 = input
            .parse(form_value, "form")
            .map_err(|e| unreadable(&path, e))?;
        if form > FORM && !plant("settings-newer-accepted") {
            return Err(Error::new(
                Kind::AnotherForm,
                format!(
                    "{}: {} (settings-unreadable: a newer version wrote form {form})",
                    display_path(&path),
                    jsr_store::NEWER_DATA,
                ),
            ));
        }
        if form == 0 {
            return Err(unreadable(
                &path,
                input.invalid(form_value, "form", &format!("unknown form {form}")),
            ));
        }
        let parse = || -> std::result::Result<Self, String> {
            let mut settings = Self {
                change: Some(input.parse(input.required(&raw, root, "change")?, "change")?),
                ..defaults()
            };
            if let Some(folders) = input.field::<Vec<&RawValue>>(&raw, "folders")? {
                for item in folders {
                    let folder = parse_folder(&input, item, &settings.folders)?;
                    settings.folders.push(folder);
                }
            }
            if let Some(entries) = input.strings(&raw, "left_out_everywhere", |entry| {
                exclusions::validate(entry, false)
            })? {
                settings.left_out_everywhere = entries;
                let marked = |mark: &str| {
                    raw.contains_key(mark)
                        || mark == PASSWORDS_LEFT_OUT && plant("saved-list-keeps-passwords")
                        || mark == SIGN_INS_LEFT_OUT && plant("saved-list-keeps-sign-ins")
                        || mark == ACCOUNTS_LEFT_OUT && plant("saved-list-keeps-accounts")
                };
                for name in names_since(marked) {
                    if !settings.left_out_everywhere.iter().any(|e| e == name) {
                        settings.left_out_everywhere.push(name.to_owned());
                    }
                }
            }
            if let Some(languages) = input.strings(&raw, "ocr_languages", validate_language)? {
                settings.ocr_languages =
                    if raw.contains_key(LOCAL_FIRST) || plant("settings-earlier-default-kept") {
                        languages
                    } else {
                        earlier_default(languages)
                    };
            }
            if let Some(work) = input.field::<InputObject<'_>>(&raw, "work")? {
                settings.work = input.field(&work, "state")?.unwrap_or_default();
                settings.pace = input.field(&work, "pace")?.unwrap_or_default();
                settings.pictures = input.field(&work, "pictures")?.unwrap_or_default();
                settings.recordings = input.field(&work, "recordings")?.unwrap_or_default();
                settings.work_raw = own_object(work);
            }
            settings.raw = own_object(raw);
            Ok(settings)
        };
        parse().map_err(|e| unreadable(&path, e))
    }

    pub fn has_own(&self, field: &str) -> bool {
        if plant("settings-saved-defaults-are-own") {
            return match field.strip_prefix("work.") {
                Some(key) => self.work_raw.contains_key(key),
                None => self.raw.contains_key(field),
            };
        }
        // The form stores defaults alongside choices and carries no separate provenance.
        match field {
            "folders" => self.raw.contains_key("folders"),
            "left_out_everywhere" => self
                .left_out_everywhere
                .iter()
                .map(String::as_str)
                .ne(DEFAULT_LEFT_OUT.iter().map(|&(_, s)| s)),
            "ocr_languages" => self.ocr_languages != default_languages(),
            "work.state" => self.work != Work::default(),
            "work.pace" => self.pace != Pace::default(),
            "work.pictures" => self.pictures != Switch::default(),
            "work.recordings" => self.recordings != Switch::default(),
            _ => false,
        }
    }

    /// The chosen spelling, not a second source of roots. Removing this folder clears its priority.
    pub fn first_folder(&self) -> Option<&Path> {
        self.folders
            .iter()
            .find(|f| f.first())
            .map(|f| f.path.as_path())
    }

    fn chosen_index(&self, input: &Path) -> Result<usize> {
        let path = jsr_sys::absolute_choice(input)?;
        self.folders
            .iter()
            .position(|f| chosen_spelling(&f.path, &path))
            .ok_or_else(|| Error::new(Kind::Refused, "folder is not chosen by that spelling"))
    }

    /// One validation route for any newly selected location. Changing a choice
    /// does not grant a location ordinary Add would refuse.
    fn new_folder_path(&self, places: &Places, path: &Path) -> Result<PathBuf> {
        let path = jsr_sys::absolute_choice(path)
            .map_err(|e| usage(format!("{}: {e}", display_path(path))))?;
        let previous = |at: &Path| {
            jsr_sys::installed::previous_folder_pointing_to(at).map(|old| {
            usage(format!("An older JustSearch location ({}) points to this folder. Choose another folder; nothing was changed.",display_path(old)))
        })
        };
        if let Some(reason) = previous(&path) {
            return Err(reason);
        }
        let real = path
            .canonicalize()
            .map_err(|e| usage(format!("{}: {e}", display_path(&path))))?;
        if !real.is_dir() {
            return Err(usage("choose an existing folder"));
        }
        if let Some(reason) = previous(&real) {
            return Err(reason);
        }
        if exclusions::in_place(places, &path, &real)? {
            return Err(usage(format!(
                "{} is inside a JustSearch place",
                display_path(&path)
            )));
        }
        if self.folders.iter().any(|f| {
            chosen_spelling(&f.path, &path)
                || f.path
                    .canonicalize()
                    .is_ok_and(|other| exclusions::same_path(&real, &other))
        }) {
            return Err(usage("folder is already chosen"));
        }
        Ok(path)
    }

    fn add(&mut self, places: &Places, path: &Path, without_programs: bool) -> Result<()> {
        let path = self.new_folder_path(places, path)?;
        if self.folders.len() >= 4096 {
            return Err(usage("folder bound"));
        }
        let mut chosen = ChosenFolder {
            path,
            left_out: Vec::new(),
            raw: Object::new(),
        };
        // What a wider choice has read until now stays read.
        let at = follow_path(&chosen.path).0;
        let wider = |f: &&ChosenFolder| jsr_sys::path_within(&at, &follow_path(&f.path).0);
        let mut wider = self.folders.iter().filter(wider).peekable();
        let read_already =
            wider.peek().is_some() && wider.all(|f| f.homes_without_programs().is_empty());
        if without_programs && (!read_already || plant("home-in-a-choice-loses-files")) {
            let homes = homes(&chosen.path);
            if !homes.is_empty() {
                chosen.leave_programs_out(&homes)?;
            }
        }
        self.folders.push(chosen);
        Ok(())
    }

    fn apply(&mut self, places: &Places, edit: Edit) -> Result<Option<&'static str>> {
        Ok(match edit {
            Edit::Add(path) => {
                self.add(places, &path, false)?;
                Some("folders")
            }
            Edit::AddWithoutPrograms(path) => {
                self.add(places, &path, true)?;
                Some("folders")
            }
            Edit::Programs { folder, leave_out } => {
                let i = self.chosen_index(&folder)?;
                let chosen = &mut self.folders[i];
                if leave_out == !chosen.homes_without_programs().is_empty() {
                    return Ok(None);
                }
                if leave_out {
                    let homes = homes(&chosen.path);
                    if homes.is_empty() {
                        return Err(usage("no files of programs were found in this folder"));
                    }
                    chosen.leave_programs_out(&homes)?;
                } else {
                    chosen.raw.remove(WITHOUT_PROGRAMS);
                }
                Some("folders.left_out")
            }
            Edit::Relocate { from, to } => {
                let i = self.chosen_index(&from)?;
                let old = &self.folders[i].path;
                match std::fs::symlink_metadata(old) {
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Ok(_) => {
                        return Err(usage(
                            "the original location still exists; use add for a separate choice",
                        ));
                    }
                    Err(e) => {
                        return Err(usage(format!(
                            "could not confirm the original location is missing: {e}"
                        )));
                    }
                }
                let path = self.new_folder_path(places, &to)?;
                let old = follow_path(old).0;
                let new = follow_path(&path).0;
                let overlaps =
                    |a: &Path, b: &Path| jsr_sys::path_within(a, b) || jsr_sys::path_within(b, a);
                if overlaps(&old, &new)
                    || self.folders.iter().enumerate().any(|(j, f)| {
                        if j == i {
                            return false;
                        }
                        let other = follow_path(&f.path).0;
                        overlaps(&old, &other) || overlaps(&new, &other)
                    })
                {
                    return Err(usage(
                        "the locations overlap another choice or each other; review nested choices separately",
                    ));
                }
                let chosen = &mut self.folders[i];
                if !plant("relocate-forgets-earlier-place") {
                    let mut earlier: Vec<BTreeMap<&str, String>> = chosen
                        .moved_from()
                        .iter()
                        .chain([&chosen.path])
                        .map(|earlier| {
                            let (field, value) = path_fields(earlier);
                            BTreeMap::from([(field, value)])
                        })
                        .collect();
                    // Bounded: a choice moved again and again keeps its latest places.
                    let extra = earlier.len().saturating_sub(16);
                    earlier.drain(..extra);
                    put(&mut chosen.raw, MOVED_FROM, &earlier)?;
                }
                chosen.path = path;
                let homes = homes(&chosen.path);
                if !chosen.homes_without_programs().is_empty() && !homes.is_empty() {
                    chosen.leave_programs_out(&homes)?;
                }
                // Keep this entry, including future fields, ordering and priority.
                // encode supplies exactly one path representation for the new spelling.
                chosen.raw.remove("path");
                chosen.raw.remove("path_hex");
                Some("folders")
            }
            Edit::PrepareFirst(choice) => {
                let want = choice
                    .as_deref()
                    .map(|p| self.chosen_index(p))
                    .transpose()?;
                if self.folders.iter().position(ChosenFolder::first) == want {
                    return Ok(None);
                }
                for (i, f) in self.folders.iter_mut().enumerate() {
                    if Some(i) == want {
                        put(&mut f.raw, "prepare_first", &true)?;
                    } else {
                        f.raw.remove("prepare_first");
                    }
                }
                Some("folders")
            }
            Edit::Remove(path) => {
                let i = match self.chosen_index(&path) {
                    Err(_) if plant("settings-remove-unknown-is-silent") => return Ok(None),
                    result => result?,
                };
                self.folders.remove(i);
                Some("folders")
            }
            Edit::Exclusion {
                folder,
                entry,
                leave_out,
            } => {
                exclusions::validate(&entry, folder.is_some()).map_err(usage)?;
                let (entries, name) = match &folder {
                    Some(path) => {
                        let i = self.chosen_index(path)?;
                        (&mut self.folders[i].left_out, "folders.left_out")
                    }
                    None => (&mut self.left_out_everywhere, "left_out_everywhere"),
                };
                let existing = entries
                    .iter()
                    .position(|old| jsr_sys::names_equal(old.as_bytes(), entry.as_bytes()));
                match (leave_out, existing) {
                    (true, None) => {
                        entries.push(entry);
                        Some(name)
                    }
                    (false, Some(i)) => {
                        entries.remove(i);
                        Some(name)
                    }
                    (false, None) if !plant("settings-take-in-unknown-is-silent") => {
                        return Err(Error::new(Kind::Refused, "entry is not left out"));
                    }
                    _ => None,
                }
            }
            Edit::Languages(languages) => {
                for language in &languages {
                    validate_language(language).map_err(usage)?;
                }
                let changed = self.ocr_languages != languages;
                self.ocr_languages = languages;
                changed.then_some("ocr_languages")
            }
            Edit::Work(work) => {
                let changed = self.work != work;
                self.work = work;
                changed.then_some("work.state")
            }
            Edit::Pace(pace) => {
                let changed = self.pace != pace;
                self.pace = pace;
                changed.then_some("work.pace")
            }
            Edit::Pictures(pictures) => {
                let changed = self.pictures != pictures;
                self.pictures = pictures;
                changed.then_some("work.pictures")
            }
            Edit::Recordings(recordings) => {
                let changed = self.recordings != recordings;
                self.recordings = recordings;
                changed.then_some("work.recordings")
            }
        })
    }

    fn encode(&mut self, change: u64) -> Result<Vec<u8>> {
        let folders_chosen = self.has_own("folders") || !self.folders.is_empty();
        if plant("settings-unknown-lost") {
            self.raw.clear();
            self.work_raw.clear();
            for folder in &mut self.folders {
                folder.raw.clear();
            }
        }
        for folder in &mut self.folders {
            if !folder.raw.contains_key("path") && !folder.raw.contains_key("path_hex") {
                let (field, value) = path_fields(&folder.path);
                put(&mut folder.raw, field, &value)?;
            }
            put(&mut folder.raw, "left_out", &folder.left_out)?;
        }
        let folders: Vec<_> = self.folders.iter().map(|f| &f.raw).collect();
        put(&mut self.raw, "form", &FORM)?;
        put(&mut self.raw, "change", &change)?;
        if folders_chosen {
            put(&mut self.raw, "folders", &folders)?;
        }
        put(
            &mut self.raw,
            "left_out_everywhere",
            &self.left_out_everywhere,
        )?;
        put(&mut self.raw, "ocr_languages", &self.ocr_languages)?;
        put(&mut self.raw, LOCAL_FIRST, &true)?;
        put(&mut self.raw, PASSWORDS_LEFT_OUT, &true)?;
        put(&mut self.raw, SIGN_INS_LEFT_OUT, &true)?;
        put(&mut self.raw, ACCOUNTS_LEFT_OUT, &true)?;
        put(&mut self.work_raw, "state", &self.work)?;
        put(&mut self.work_raw, "pace", &self.pace)?;
        for (name, switch) in [("pictures", self.pictures), ("recordings", self.recordings)] {
            if switch != Switch::default() || self.work_raw.contains_key(name) {
                put(&mut self.work_raw, name, &switch)?;
            }
        }
        put(&mut self.raw, "work", &self.work_raw)?;
        let mut bytes = serde_json::to_vec_pretty(&self.raw).map_err(io::Error::other)?;
        bytes.push(b'\n');
        self.change = Some(change);
        Ok(bytes)
    }
}

#[derive(Clone)]
pub enum Edit {
    PrepareFirst(Option<PathBuf>),
    Add(PathBuf),
    /// A new folder, without what programs keep in it where it is or holds a home folder.
    AddWithoutPrograms(PathBuf),
    /// The same said of a folder chosen before, or taken back.
    Programs {
        folder: PathBuf,
        leave_out: bool,
    },
    Relocate {
        from: PathBuf,
        to: PathBuf,
    },
    Remove(PathBuf),
    Exclusion {
        folder: Option<PathBuf>,
        entry: String,
        leave_out: bool,
    },
    Languages(Vec<String>),
    Work(Work),
    Pace(Pace),
    Pictures(Switch),
    Recordings(Switch),
}

pub struct Saved {
    pub settings: Settings,
    pub warning: Option<&'static str>,
}

pub fn edit(places: &Places, expected: Option<u64>, edit: Edit) -> Result<Saved> {
    // Validate before creating a place or taking its lock, so bad files,
    // refused edits, and no-ops cannot create anything.
    let mut snapshot = read_for_edit(places, expected)?;
    if snapshot.apply(places, edit.clone())?.is_none() {
        return Ok(Saved {
            settings: snapshot,
            warning: None,
        });
    }

    owned::ensure(&places.settings, PlaceKind::Settings)?;
    let _hold = owned::lock(&places.settings.join("settings-lock"), true)?;
    let mut settings = read_for_edit(places, expected)?;
    let Some(field) = settings.apply(places, edit)? else {
        return Ok(Saved {
            settings,
            warning: None,
        });
    };
    let change = settings
        .change
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| Error::new(Kind::Refused, "settings change number exhausted"))?;
    owned::replace(
        &places.settings.join("settings.json"),
        &settings.encode(change)?,
    )?;
    let log = format!("{change} {} command {field}\n", utc_now());
    let warning = owned::append(&places.settings.join("changes.log"), log.as_bytes())
        .err()
        .map(|_| "saved; the record of changes could not be written");
    Ok(Saved { settings, warning })
}

/// Save the same settings under a new change number. A working run stops at its next
/// commit, as after any change; nothing else differs, and later runs start as before.
/// Without settings there is no run to stop.
pub fn interrupt_run(places: &Places) -> Result<()> {
    if Settings::read_for_run(places)?.change.is_none() {
        return Ok(());
    }
    let _hold = owned::lock(&places.settings.join("settings-lock"), true)?;
    let mut settings = Settings::read(places)?;
    let change = settings
        .change
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| Error::new(Kind::Refused, "settings change number exhausted"))?;
    put(&mut settings.raw, "change", &change)?;
    let mut bytes = serde_json::to_vec_pretty(&settings.raw).map_err(io::Error::other)?;
    bytes.push(b'\n');
    owned::replace(&places.settings.join("settings.json"), &bytes)?;
    let log = format!("{change} {} installer none\n", utc_now());
    let _ = owned::append(&places.settings.join("changes.log"), log.as_bytes());
    Ok(())
}

fn read_for_edit(places: &Places, expected: Option<u64>) -> Result<Settings> {
    let settings = Settings::read(places).or_else(|e| {
        if plant("settings-unreadable-reset") && e.kind == Kind::Refused {
            Ok(Settings::default())
        } else {
            Err(e)
        }
    })?;
    if settings.change != expected && !plant("settings-stale-write") {
        return Err(stale());
    }
    Ok(settings)
}

/// Why a change is refused that was made on settings of a moment before.
pub const MEANWHILE: &str = "settings changed meanwhile";

fn stale() -> Error {
    Error::new(Kind::Refused, MEANWHILE)
}

fn usage(message: impl Into<String>) -> Error {
    Error::new(Kind::Usage, message)
}

fn validate_language(language: &str) -> std::result::Result<(), String> {
    if language.is_empty()
        || !language
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err("OCR language names use only letters, digits and _".into());
    }
    Ok(())
}

fn utc_now() -> String {
    utc_time(SystemTime::now())
}

pub fn utc_time(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // Gregorian calendar, in 400-year cycles starting in March.
    let days = seconds / 86_400 + 719_468;
    let cycle = days / 146_097;
    let day = days % 146_097;
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let year = cycle * 400 + year + u64::from(month >= 10);
    let month = (month + 2) % 12 + 1;
    let hour = seconds / 3_600 % 24;
    let minute = seconds / 60 % 60;
    let second = seconds % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn plant(name: &str) -> bool {
    cfg!(feature = "planted") && std::env::var("JSR_PLANT").as_deref() == Ok(name)
}
