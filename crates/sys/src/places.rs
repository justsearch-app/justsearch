use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

const PLACE_NAMES: (&str, &str) = ("justsearch", "JustSearch");
pub const PLACE_MARKER: &str = "justsearch-place";
/// In the data place: the files that say how JustSearch is used, and their own small index; in
/// English and in German. These names stay: the cards of a person know the files by them.
pub const GUIDE_FOLDERS: [&str; 2] = ["how-it-works", "so-funktioniert-es"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    Settings,
    Data,
    Models,
    Run,
}
impl PlaceKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::Data => "data",
            Self::Models => "models",
            Self::Run => "run",
        }
    }

    pub fn marker(self) -> String {
        format!("justsearch {} 1\n", self.name())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    pub settings: PathBuf,
    pub data: PathBuf,
    pub models: PathBuf,
    pub run: PathBuf,
}

impl Places {
    pub fn find() -> io::Result<Self> {
        if let Some(places) = crate::installed::places() {
            return Ok(places);
        }
        #[cfg(windows)]
        {
            windows_places(env::var_os("APPDATA"), env::var_os("LOCALAPPDATA"))
        }
        #[cfg(not(windows))]
        {
            let base = |variable, relative| {
                env::var_os(variable)
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .or_else(|| {
                        env::var_os("HOME")
                            .map(PathBuf::from)
                            .filter(|p| p.is_absolute())
                            .map(|p| p.join(relative))
                    })
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::NotFound,
                            format!("no absolute {variable} or HOME"),
                        )
                    })
            };
            let settings = base("XDG_CONFIG_HOME", ".config")?.join(PLACE_NAMES.0);
            let data = base("XDG_DATA_HOME", ".local/share")?.join(PLACE_NAMES.0);
            let run = base("XDG_STATE_HOME", ".local/state")?.join(PLACE_NAMES.0);
            let models = data.join("models");
            Ok(Self {
                settings,
                data,
                models,
                run,
            })
        }
    }

    /// The places of a JustSearch started like this one with `environment(root)`.
    pub fn below(&self, root: &Path) -> Self {
        let named = |inside: &str, place: &Path| {
            let folder = root.join(inside);
            place
                .file_name()
                .map_or_else(|| folder.clone(), |name| folder.join(name))
        };
        let data = named("data", &self.data);
        Self {
            settings: named("config", &self.settings),
            models: data.join("models"),
            run: if cfg!(windows) {
                data.join("run")
            } else {
                named("state", &self.run)
            },
            data,
        }
    }

    /// The one folder inside a JustSearch place that is searched, and only by these places:
    /// they are those of the guide itself, made with `environment` below its folder.
    pub fn guide_files(&self) -> Option<PathBuf> {
        let root = self.settings.parent()?.parent()?;
        let name = root.file_name()?;
        (GUIDE_FOLDERS.iter().any(|own| name == *own) && self.data.parent()?.parent()? == root)
            .then(|| root.join("files"))
    }

    /// The folders where JustSearch keeps its data on this machine: these places, those of the
    /// installed program or of the command beside them, what an installed program passes by, and
    /// for the places of a guide the data place it lies in.
    pub fn own_folders(&self) -> Vec<PathBuf> {
        let mut own = Vec::new();
        for places in [self.clone(), crate::installed::beside(self)] {
            // Each index by itself too: it can be reached without the data place around it.
            own.extend(
                fs::read_dir(&places.data)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|entry| {
                        let name = entry.file_name();
                        name.as_encoded_bytes().starts_with(b"index-")
                            && !crate::installed::planted("own-indexes-forgotten")
                    })
                    .map(|entry| entry.path()),
            );
            own.extend([places.settings, places.data, places.models, places.run]);
        }
        own.extend_from_slice(crate::installed::private_folders());
        if let Some(files) = self.guide_files() {
            own.extend(files.ancestors().nth(2).map(Path::to_owned));
        }
        own
    }

    /// The location of an index registered by a run.
    pub fn index(&self, number: u64) -> PathBuf {
        self.data.join(format!("index-{number}"))
    }

    pub fn contains(&self, path: &Path) -> bool {
        crate::installed::private_folders()
            .iter()
            .any(|p| path_within(path, p))
            || [&self.settings, &self.data, &self.run]
                .into_iter()
                .any(|place| {
                    path_within(path, place)
                        || place
                            .canonicalize()
                            .is_ok_and(|real| path_within(path, &real))
                })
    }
}

/// What a program is told so that everything JustSearch keeps lies below `root`.
pub fn environment(root: &Path) -> [(&'static str, PathBuf); 6] {
    [
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_STATE_HOME", "state"),
        ("XDG_CACHE_HOME", "cache"),
        ("APPDATA", "config"),
        ("LOCALAPPDATA", "data"),
    ]
    .map(|(name, inside)| (name, root.join(inside)))
}

/// Also callable on Linux, where Windows path syntax remains Windows path syntax.
pub fn windows_places(appdata: Option<OsString>, local: Option<OsString>) -> io::Result<Places> {
    fn join(base: &OsStr, names: &[&str]) -> PathBuf {
        let mut path = base.to_owned();
        if !base.as_encoded_bytes().ends_with(b"\\") && !base.as_encoded_bytes().ends_with(b"/") {
            path.push("\\");
        }
        path.push(names.join("\\"));
        PathBuf::from(path)
    }

    let name = PLACE_NAMES.1;
    let required = |value: Option<OsString>, variable| {
        value.filter(|v| !v.is_empty()).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, format!("{variable} is not set"))
        })
    };
    let roaming = required(appdata, "APPDATA")?;
    let mut local = required(local, "LOCALAPPDATA")?;
    if cfg!(feature = "planted")
        && env::var("JSR_PLANT").as_deref() == Ok("windows-data-in-roaming")
    {
        local = roaming.clone();
    }
    Ok(Places {
        settings: join(&roaming, &[name]),
        data: join(&local, &[name]),
        models: join(&local, &[name, "models"]),
        run: join(&local, &[name, "run"]),
    })
}

pub fn absolute_choice(path: &Path) -> io::Result<PathBuf> {
    let path = if path.is_absolute() {
        path.to_owned()
    } else {
        std::path::absolute(path)?
    };
    if cfg!(feature = "planted")
        && env::var("JSR_PLANT").as_deref() == Ok("choice-keeps-trailing-separator")
    {
        return Ok(path);
    }
    let bytes = choice_bytes(&path);
    if bytes.len() == path.as_os_str().as_encoded_bytes().len() {
        return Ok(path);
    }
    Ok(crate::os_string(bytes)?.into())
}

/// Keep the spelling as chosen, trimming only separators at the end of a non-root path.
pub fn choice_bytes(path: &Path) -> &[u8] {
    let bytes = path.as_os_str().as_encoded_bytes();
    if path.parent().is_none() {
        return bytes;
    }
    let end = bytes
        .iter()
        .rposition(|&byte| !std::path::is_separator(char::from(byte)))
        .map_or(0, |i| i + 1);
    // The part removed consists only of ASCII separators, so the slice is on a character boundary.
    &bytes[..end]
}

/// Windows compares names without case. Linux compares the original path bytes.
pub fn names_equal(a: &[u8], b: &[u8]) -> bool {
    if !cfg!(windows) {
        a == b
    } else if a.is_ascii() && b.is_ascii() {
        a.eq_ignore_ascii_case(b)
    } else {
        folded(a) == folded(b)
    }
}

pub fn name_ends_with(name: &[u8], ending: &[u8]) -> bool {
    if cfg!(windows) {
        folded(name).ends_with(&folded(ending))
    } else {
        name.ends_with(ending)
    }
}

/// In-memory key with the same equality as `names_equal`.
pub fn name_key(name: Vec<u8>) -> Vec<u8> {
    if cfg!(windows) { folded(&name) } else { name }
}

fn folded(name: &[u8]) -> Vec<u8> {
    // Fold one character to one character. Windows ordinal filename comparison
    // does not expand one character into a sequence. Preserve non-text bytes.
    let mut result = Vec::new();
    for chunk in name.utf8_chunks() {
        for c in chunk.valid().chars() {
            let mut uppercase = c.to_uppercase();
            let first = uppercase.next().unwrap_or(c);
            let folded = if uppercase.next().is_none() { first } else { c };
            result.extend(folded.encode_utf8(&mut [0; 4]).as_bytes());
        }
        result.extend(chunk.invalid());
    }
    result
}

pub fn path_within(path: &Path, root: &Path) -> bool {
    if !cfg!(windows) {
        return path.starts_with(root);
    }
    let path = crate::canonical_form(path.to_owned());
    let root = crate::canonical_form(root.to_owned());
    let mut parts = path.components();
    root.components().all(|part| {
        parts.next().is_some_and(|p| {
            names_equal(
                p.as_os_str().as_encoded_bytes(),
                part.as_os_str().as_encoded_bytes(),
            )
        })
    })
}

/// Whether `path` is one of these folders, by whatever name it is reached (another mount of
/// the same disk, a link). A folder of the list that can't be looked at is none it could be.
pub fn one_of(path: &Path, folders: &[PathBuf]) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let same = fs::metadata(path)?;
        Ok(folders
            .iter()
            .filter_map(|folder| fs::metadata(folder).ok())
            .any(|own| own.dev() == same.dev() && own.ino() == same.ino()))
    }
    #[cfg(not(unix))]
    {
        let same = path.canonicalize()?;
        Ok(folders
            .iter()
            .filter_map(|folder| folder.canonicalize().ok())
            .any(|own| path_within(&own, &same) && path_within(&same, &own)))
    }
}

/// Read just enough of a regular marker to identify its first line. An inaccessible
/// marker is an error, so a walk cannot enter it on the assumption it is unmarked.
pub fn place_marker(path: &Path) -> io::Result<Option<PlaceKind>> {
    let marker = path.join(PLACE_MARKER);
    let meta = match fs::symlink_metadata(&marker) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !meta.is_file() {
        return Ok(None);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if crate::windows_file_unavailable(meta.file_attributes()) {
            return Err(io::Error::other("place marker is not on this machine"));
        }
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    let no_links = crate::no_follow(&mut options);
    let file = options.open(&marker)?;
    if !file.metadata()?.is_file() || (!no_links && !crate::same_file(&file, &marker)?) {
        return Err(io::Error::other("place marker changed while opening"));
    }
    let mut bytes = Vec::new();
    // On Windows nobody reads a marker while its place is being made, which takes an instant.
    let began = std::time::Instant::now();
    loop {
        match (&file).take(32).read_to_end(&mut bytes) {
            Err(e)
                if crate::lock_violation(&e)
                    && began.elapsed() < std::time::Duration::from_secs(1) =>
            {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            read => {
                read?;
                break;
            }
        }
    }
    let line = bytes.split(|b| *b == b'\n').next().unwrap_or_default();
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    Ok([
        PlaceKind::Settings,
        PlaceKind::Data,
        PlaceKind::Models,
        PlaceKind::Run,
    ]
    .into_iter()
    .find(|kind| line == kind.marker().trim_end().as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_index_of_both_programs_is_an_own_folder() -> io::Result<()> {
        let root = env::temp_dir().join(format!("jsr-own-indexes-{}", std::process::id()));
        let place = |name: &str| root.join(name).join(PLACE_NAMES.0);
        let data = place("data");
        let places = Places {
            settings: place("config"),
            models: data.join("models"),
            run: place("state"),
            data,
        };
        let installed = crate::installed::beside(&places);
        let indexes = [places.index(3), installed.index(1)];
        for index in &indexes {
            fs::create_dir_all(index)?;
        }
        let own = places.own_folders();
        fs::remove_dir_all(&root)?;
        assert!(indexes.iter().all(|index| own.contains(index)), "{own:?}");
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn an_own_folder_is_known_by_another_name_and_a_strangers_is_not() -> io::Result<()> {
        let root = env::temp_dir().join(format!("jsr-own-folders-{}", std::process::id()));
        let (own, other) = (root.join("own"), root.join("other"));
        fs::create_dir_all(&own)?;
        fs::create_dir_all(&other)?;
        std::os::unix::fs::symlink(&own, root.join("name"))?;
        let list = [root.join("absent"), own];
        let found = [root.join("name"), other].map(|path| one_of(&path, &list));
        fs::remove_dir_all(&root)?;
        let [name, other] = found;
        assert!(name? && !other?);
        Ok(())
    }

    #[test]
    fn windows_places_use_roaming_and_local() -> io::Result<()> {
        let places = windows_places(Some(r"Q:\Roaming".into()), Some(r"R:\Local\".into()))?;
        assert_eq!(places.settings, Path::new(r"Q:\Roaming\JustSearch"));
        assert_eq!(places.data, Path::new(r"R:\Local\JustSearch"));
        assert_eq!(places.models, Path::new(r"R:\Local\JustSearch\models"));
        assert_eq!(places.run, Path::new(r"R:\Local\JustSearch\run"));
        assert!(windows_places(None, Some(r"R:\Local".into())).is_err());
        Ok(())
    }
}

/// `thunderbird_folders` for a given home and (on Windows) roaming application data folder.
pub fn thunderbird_folders_in(
    home: Option<&Path>,
    roaming: Option<&Path>,
    chosen: &[PathBuf],
) -> Vec<PathBuf> {
    let mut places = Vec::new();
    if let Some(home) = home {
        places.push(home.join(".thunderbird"));
        places.push(home.join("snap/thunderbird/common/.thunderbird"));
        places.push(home.join(".var/app/org.mozilla.Thunderbird/.thunderbird"));
    }
    if let Some(roaming) = roaming {
        places.push(roaming.join("Thunderbird").join("Profiles"));
    }
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_owned());
    let covered = |p: &Path, c: &Path| {
        path_within(p, c) && !crate::installed::planted("thunderbird-offered-inside-choice")
    };
    let chosen: Vec<PathBuf> = chosen.iter().map(|c| real(c)).collect();
    places
        .into_iter()
        .filter(|p| p.is_dir())
        .map(|p| real(&p))
        .filter(|p| !chosen.iter().any(|c| covered(p, c)))
        .collect()
}

#[cfg(test)]
mod thunderbird_tests {
    use super::thunderbird_folders_in;
    use std::fs;

    #[test]
    fn thunderbird_folders_are_offered_only_when_they_exist_and_no_choice_holds_them() {
        let root = std::env::temp_dir().join(format!("jsr-thunderbird-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        let roaming = root.join("AppData/Roaming");
        for place in [
            home.join(".thunderbird"),
            home.join(".var/app/org.mozilla.Thunderbird/.thunderbird"),
            roaming.join("Thunderbird/Profiles"),
        ] {
            fs::create_dir_all(place).unwrap();
        }
        let home = home.canonicalize().unwrap();
        let roaming = roaming.canonicalize().unwrap();
        let offered = |chosen: &[std::path::PathBuf]| {
            thunderbird_folders_in(Some(&home), Some(&roaming), chosen)
        };
        // The snap home does not exist: it is not offered.
        assert_eq!(
            offered(&[]),
            [
                home.join(".thunderbird"),
                home.join(".var/app/org.mozilla.Thunderbird/.thunderbird"),
                roaming.join("Thunderbird/Profiles"),
            ]
        );
        // A chosen home holds the first two; a chosen Documents folder holds none.
        assert_eq!(
            offered(&[home.clone(), home.join("Documents")]),
            [roaming.join("Thunderbird/Profiles")]
        );
        assert_eq!(
            offered(&[home.join(".thunderbird"), roaming.clone()]),
            [home.join(".var/app/org.mozilla.Thunderbird/.thunderbird")]
        );
        assert!(thunderbird_folders_in(None, None, &[]).is_empty());
        fs::remove_dir_all(&root).unwrap();
    }
}
