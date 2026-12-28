use crate::{Settings, plant};
use jsr_sys::{Places, name_ends_with, names_equal, path_within};
use std::{
    borrow::Cow,
    fs,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

pub fn same_path(a: &Path, b: &Path) -> bool {
    path_within(a, b) && path_within(b, a)
}

/// Look up the ancestors as well: a chosen path may be below one of JustSearch's own folders
/// reached by another name. A file named like a marker says nothing: anyone can make one.
pub fn in_place(places: &Places, typed: &Path, real: &Path) -> io::Result<bool> {
    if places.contains(typed) || places.contains(real) {
        return Ok(true);
    }
    if places.guide_files().is_some_and(|files| files == typed) {
        return Ok(false);
    }
    let own = places.own_folders();
    for ancestor in real.ancestors() {
        if jsr_sys::one_of(ancestor, &own)?
            || plant("chosen-folder-trusts-any-marker")
                && ancestor.join(jsr_sys::PLACE_MARKER).is_file()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn validate(entry: &str, relative: bool) -> Result<(), String> {
    let name = entry.strip_suffix('/').unwrap_or(entry);
    let valid_component = |p: &str| {
        !matches!(p, "" | "." | "..")
            && !p.contains('\0')
            && !(cfg!(windows) && p.contains(['\\', ':']))
    };
    let valid = if let Some(suffix) = entry.strip_prefix("*.") {
        valid_component(suffix) && !suffix.contains(['/', '*'])
    } else {
        !name.contains('*')
            && (relative || !name.contains('/'))
            && name.split('/').all(valid_component)
    };
    if valid {
        Ok(())
    } else {
        Err("expected a name, a directory name ending in /, *.extension, or a path within the chosen folder".into())
    }
}

#[derive(Debug)]
pub struct WorkingFolder<'a> {
    pub path: &'a Path,
    pub resolved: Option<PathBuf>,
    followed: PathBuf,
    everywhere: &'a [String],
    scopes: Vec<Scope<'a>>,
    private: Vec<Vec<Vec<u8>>>,
    /// Where the choice was before it was relocated (`ChosenFolder::moved_from`).
    moved_from: Vec<PathBuf>,
    /// Made for answering (`answer_set`): nothing on the disk may be looked at.
    answering: bool,
}

#[derive(Debug)]
struct Scope<'a> {
    first: bool,
    path: &'a Path,
    prefix: Vec<Vec<u8>>,
    entries: &'a [String],
    whole_exclusion: Option<&'a str>,
    /// The home folders in it whose program files stay out (`ChosenFolder::homes_without_programs`).
    homes: Vec<Vec<Vec<u8>>>,
}

fn starts_with(parts: &[&[u8]], wanted: &[Vec<u8>]) -> bool {
    parts.len() >= wanted.len()
        && parts
            .iter()
            .zip(wanted)
            .all(|(part, wanted)| names_equal(part, wanted))
}

/// Whether a folder standing directly in a home folder is one that programs keep for themselves.
pub fn of_programs(name: &[u8]) -> bool {
    name.starts_with(b".") && name != b".thunderbird" || names_equal(name, b"AppData")
}

/// The home folders a folder is or holds, by what programs keep in them: of one person, of
/// everybody (`C:\Users`), or of a whole disk.
pub fn homes(folder: &Path) -> Vec<PathBuf> {
    /// No more folders in it are looked at than this.
    const LOOKS: usize = 64;
    let is_home = |folder: &Path| {
        ["AppData", ".cache", ".config"]
            .iter()
            .any(|name| folder.join(name).is_dir())
            && !plant("program-files-unseen")
    };
    if is_home(folder) {
        return vec![folder.to_owned()];
    }
    let mut homes = Vec::new();
    for inner in folders_in(folder).take(LOOKS) {
        if is_home(&inner) {
            homes.push(inner);
        } else if inner.file_name().is_some_and(|name| {
            ["Users", "home"]
                .iter()
                .any(|all| name.eq_ignore_ascii_case(all))
        }) {
            homes.extend(
                folders_in(&inner)
                    .take(LOOKS)
                    .filter(|inner| is_home(inner)),
            );
        }
    }
    homes
}

/// The folders in it that are no links: a link would mean what lies elsewhere.
pub fn folders_in(folder: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
}

/// Whether what is chosen now has the folder at `path` read.
pub fn reads(settings: &Settings, path: &Path) -> bool {
    let path = follow_path(path).0;
    working_set(settings).iter().any(|chosen| {
        let inside: Vec<_> = path
            .components()
            .skip(chosen.followed.components().count())
            .map(|part| part.as_os_str().as_encoded_bytes())
            .collect();
        path_within(&path, &chosen.followed)
            && (inside.is_empty() || !chosen.excludes(&inside, true))
    })
}

/// Use the system's spelling of the longest reachable prefix. The next part
/// can still be a readable link, even when its target is absent.
pub fn follow_path(path: &Path) -> (PathBuf, bool) {
    let mut current = Cow::Borrowed(path);
    let mut fallback = None;
    // A readable link can grow the path on every pass without ever repeating it.
    const LINK_LIMIT: usize = 40;
    for links in 0..=LINK_LIMIT {
        #[cfg(windows)]
        if jsr_sys::path_has_unavailable_directory(&current) {
            return (unresolved_form(current.into_owned()), false);
        }
        let Some((real, tail)) = current.ancestors().find_map(|prefix| {
            let real = prefix.canonicalize().ok()?;
            Some((real, current.strip_prefix(prefix).ok()?))
        }) else {
            return (unresolved_form(current.into_owned()), false);
        };
        let mut parts = tail.components();
        let Some(first) = parts.next() else {
            let directory = real.is_dir();
            return (real, directory);
        };
        let text = real.join(tail);
        if links == LINK_LIMIT && !plant("path-following-keeps-cycling-link-target") {
            return (fallback.unwrap_or(text), false);
        }
        let Ok(target) = fs::read_link(real.join(first)) else {
            return (text, false);
        };
        if plant("path-following-stops-at-dangling-link") {
            return (text, false);
        }
        fallback.get_or_insert(text);
        let mut next = real.join(target);
        let rest = parts.as_path();
        if !rest.as_os_str().is_empty() {
            next.push(rest);
        }
        current = Cow::Owned(next);
    }
    (current.into_owned(), false)
}

fn unresolved_form(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    if let Some(std::path::Component::Prefix(prefix)) = path.components().next()
        && let std::path::Prefix::UNC(server, share) = prefix.kind()
    {
        let mut root = std::ffi::OsString::from(r"\\?\UNC\");
        root.push(server);
        root.push(r"\");
        root.push(share);
        let mut resolved = PathBuf::from(root);
        resolved.extend(path.components().skip(1));
        return resolved;
    }
    jsr_sys::canonical_form(path)
}

fn whole_exclusion<'a>(typed: &Path, followed: &Path, entries: &'a [String]) -> Option<&'a str> {
    if plant("personal-silences-whole-folder-exclusion") {
        return None;
    }
    entries.iter().find_map(|entry| {
        let name = entry.strip_suffix('/')?.as_bytes();
        [typed, followed]
            .into_iter()
            .any(|path| {
                path.components()
                    .any(|part| names_equal(part.as_os_str().as_encoded_bytes(), name))
            })
            .then_some(entry.as_str())
    })
}

pub fn working_set(settings: &Settings) -> Vec<WorkingFolder<'_>> {
    working_set_by(settings, follow_path, false)
}

/// The same where it is known already what `follow_path` says of each chosen folder.
pub fn working_set_known(
    settings: &Settings,
    follow: impl Fn(&Path) -> (PathBuf, bool),
) -> Vec<WorkingFolder<'_>> {
    working_set_by(settings, follow, false)
}

/// The working set as the folders are spelled in the settings, for answering from an index:
/// no link is followed and nothing on the disk is looked at.
pub fn answer_set(settings: &Settings) -> Vec<WorkingFolder<'_>> {
    working_set_by(
        settings,
        |path| (jsr_sys::canonical_form(path.to_path_buf()), true),
        true,
    )
}

/// The choice in `answer_set` behind the recorded folder `folder`, with where the folder
/// stands inside it (empty, or its path below the choice and a `/`): a folder chosen once and
/// now inside a wider choice keeps what it holds; a folder relocated elsewhere answers as its
/// choice until `walked` says a walk has looked at the choice's new place. None when no choice
/// holds it any more, so that everything it holds is left out of answers.
pub fn chosen_for_answer<'w, 'a>(
    working: &'w [WorkingFolder<'a>],
    folder: &[u8],
    walked: impl Fn(&Path) -> bool,
) -> Option<(&'w WorkingFolder<'a>, Vec<u8>)> {
    let recorded = PathBuf::from(jsr_sys::os_string(folder).ok()?);
    let same = |path: &Path| jsr_sys::choice_bytes(path) == jsr_sys::choice_bytes(&recorded);
    if let Some(choice) = working.iter().find(|w| same(w.path)) {
        return Some((choice, Vec::new()));
    }
    if let Some(choice) = working
        .iter()
        .find(|w| w.moved_from.iter().any(|earlier| same(earlier)) && !walked(w.path))
    {
        return Some((choice, Vec::new()));
    }
    if let Some(choice) = working.iter().find(|w| path_within(&recorded, w.path)) {
        let mut inside = Vec::new();
        for part in recorded.components().skip(choice.path.components().count()) {
            inside.extend_from_slice(part.as_os_str().as_encoded_bytes());
            inside.push(b'/');
        }
        return Some((choice, inside));
    }
    plant("answers-keep-dropped-folders")
        .then(|| working.first().map(|choice| (choice, Vec::new())))
        .flatten()
}

fn working_set_by(
    settings: &Settings,
    follow: impl Fn(&Path) -> (PathBuf, bool),
    answering: bool,
) -> Vec<WorkingFolder<'_>> {
    let resolved: Vec<_> = settings
        .folders
        .iter()
        .map(|f| {
            let (path, reachable) = follow(&f.path);
            let exclusion = whole_exclusion(&f.path, &path, &settings.left_out_everywhere);
            (path, reachable, exclusion)
        })
        .collect();
    settings
        .folders
        .iter()
        .enumerate()
        .filter_map(|(i, folder)| {
            let (root, reachable, _) = &resolved[i];
            if !plant("working-set-not-reduced")
                && resolved.iter().enumerate().any(|(j, (other, _, _))| {
                    j != i && path_within(root, other) && (!same_path(root, other) || j < i)
                })
            {
                return None;
            }
            let scopes = settings
                .folders
                .iter()
                .enumerate()
                .filter_map(|(j, nested)| {
                    let (inner, _, whole_exclusion) = &resolved[j];
                    if !path_within(inner, root) {
                        return None;
                    }
                    Some(Scope {
                        first: nested.first(),
                        path: &nested.path,
                        prefix: inner
                            .components()
                            .skip(root.components().count())
                            .map(|part| part.as_os_str().as_encoded_bytes().to_vec())
                            .collect(),
                        entries: &nested.left_out,
                        whole_exclusion: *whole_exclusion,
                        homes: nested
                            .homes_without_programs()
                            .iter()
                            .map(|home| {
                                home.split('/')
                                    .filter(|part| !part.is_empty())
                                    .map(|part| part.as_bytes().to_vec())
                                    .collect()
                            })
                            .collect(),
                    })
                })
                .collect();
            let private = jsr_sys::installed::private_folders()
                .iter()
                .filter(|_| !plant("installed-forgets-private-folders"))
                .filter(|p| path_within(p, root))
                .map(|p| {
                    p.components()
                        .skip(root.components().count())
                        .map(|part| part.as_os_str().as_encoded_bytes().to_vec())
                        .collect()
                })
                .collect();
            Some(WorkingFolder {
                private,
                path: &folder.path,
                resolved: reachable.then(|| root.clone()),
                followed: root.clone(),
                everywhere: &settings.left_out_everywhere,
                scopes,
                answering,
                moved_from: folder.moved_from(),
            })
        })
        .collect()
}

impl<'a> WorkingFolder<'a> {
    pub fn followed(&self) -> &Path {
        &self.followed
    }

    /// A chosen priority inside this working root, in exactly the same resolved native
    /// components as the exclusion walk. No extra path is opened to interpret the choice.
    pub fn priority_components(&self) -> Option<&[Vec<u8>]> {
        self.scopes
            .iter()
            .find(|s| s.first && s.whole_exclusion.is_none())
            .map(|s| s.prefix.as_slice())
    }

    /// Where this choice was before it was moved, oldest first.
    pub fn earlier_places(&self) -> &[PathBuf] {
        &self.moved_from
    }

    pub fn choices(&self) -> impl Iterator<Item = &'a Path> {
        self.scopes.iter().map(|scope| scope.path)
    }

    pub fn entire_excluded(&self) -> bool {
        self.scopes
            .iter()
            .any(|scope| scope.prefix.is_empty() && scope.whole_exclusion.is_some())
    }

    pub fn whole_exclusions(&self) -> impl Iterator<Item = (&'a Path, &'a str)> {
        self.scopes
            .iter()
            .filter_map(|scope| Some((scope.path, scope.whole_exclusion?)))
    }

    /// Whether the current choices leave out the file at this path below the folder, as
    /// far as can be told without looking at the disk (an `answer_set` folder).
    /// `inside` is where the recorded folder stands in this one (`chosen_for_answer`).
    /// `presentation`: a file named like a key is known to be one of Keynote.
    pub fn leaves_out_at_answer(
        &self,
        inside: &[u8],
        path: &[u8],
        presentation: impl Fn() -> bool,
    ) -> bool {
        let parts: Vec<&[u8]> = inside
            .split(|b| *b == b'/')
            .filter(|part| !part.is_empty())
            .chain(path.split(|b| *b == b'/'))
            .collect();
        !plant("answers-ignore-left-out")
            && (self.entire_excluded() || self.excludes_by(&parts, false, &presentation))
    }

    /// Whether a walk passes by the file or folder at this path below the folder. A file named
    /// like a key is let in only where its content says that it is a presentation.
    pub fn excludes(&self, parts: &[&[u8]], directory: bool) -> bool {
        self.excludes_by(parts, directory, &|| {
            self.on_disk(parts).and_then(|at| is_keynote(&at)) == Some(true)
        })
    }

    /// The same for a file a walk took in earlier: one that can't be looked at now (a drive that
    /// is away) isn't left out for it. Its content was never read as anything but a presentation.
    pub fn excludes_recorded(&self, parts: &[&[u8]]) -> bool {
        self.excludes_by(parts, false, &|| {
            self.on_disk(parts).and_then(|at| is_keynote(&at)) != Some(false)
        })
    }

    fn on_disk(&self, parts: &[&[u8]]) -> Option<PathBuf> {
        let mut path = self.followed.clone();
        for part in parts {
            path.push(jsr_sys::os_string(part).ok()?);
        }
        Some(path)
    }

    fn excludes_by(
        &self,
        parts: &[&[u8]],
        directory: bool,
        presentation: &dyn Fn() -> bool,
    ) -> bool {
        self.mozilla_settings(parts, directory)
            || self.program_place(parts)
            || self.private.iter().any(|prefix| {
                parts.len() >= prefix.len()
                    && parts
                        .iter()
                        .zip(prefix)
                        .all(|(part, wanted)| names_equal(part, wanted))
            })
            || self.everywhere.iter().any(|entry| {
                matched(entry, parts, directory)
                    && (entry.as_str() != crate::KEY_FILES
                        || plant("keynote-left-out-as-a-key")
                        || !presentation())
            })
            || self.scopes.iter().any(|scope| {
                starts_with(parts, &scope.prefix)
                    && (scope.whole_exclusion.is_some()
                        || scope
                            .entries
                            .iter()
                            .any(|entry| matched(entry, &parts[scope.prefix.len()..], directory)))
            })
            || self.stored_by_programs(parts, directory)
    }

    /// What programs keep in a home folder that was chosen without it: only what stands directly
    /// in that home, so a folder of the person's own never goes by its name. Of a folder chosen
    /// for itself in there, or anywhere below, that choice alone decides.
    fn stored_by_programs(&self, parts: &[&[u8]], directory: bool) -> bool {
        self.scopes.iter().any(|scope| {
            starts_with(parts, &scope.prefix)
                && scope.homes.iter().any(|home| {
                    let inside = &parts[scope.prefix.len()..];
                    if plant("program-files-below-a-home-left-out") {
                        return inside.iter().any(|name| of_programs(name));
                    }
                    starts_with(inside, home)
                        && inside.get(home.len()).is_some_and(|name| of_programs(name))
                        && (directory || inside.len() > home.len() + 1)
                })
                && !self.scopes.iter().any(|inner| {
                    let same = |(part, wanted): (&&[u8], &Vec<u8>)| names_equal(part, wanted);
                    inner.prefix.len() > scope.prefix.len()
                        && (parts.len() >= inner.prefix.len() || directory)
                        // It is there, or on the way there, which is walked.
                        && parts.iter().zip(&inner.prefix).all(same)
                        && !plant("chosen-folder-lost-to-its-home")
                })
        })
    }
}

impl WorkingFolder<'_> {
    /// Browsers and sign-ins with too common a name to leave out everywhere: only where programs
    /// keep their settings. Whoever chose such a folder itself has it read.
    fn program_place(&self, parts: &[&[u8]]) -> bool {
        const SIGN_INS: &[(&[u8], &[&[u8]])] = &[
            (b".docker", &[b"config.json"]),
            (b".codex", &[b"auth.json", b"config.toml"]),
            (
                b".gemini",
                &[
                    b"oauth_creds.json",
                    b"mcp-oauth-tokens.json",
                    b"settings.json",
                ],
            ),
            (b".cargo", &[b"credentials", b"credentials.toml"]),
        ];
        #[cfg(not(windows))]
        const PROGRAMS: &[(&[u8], &[&[u8]])] = &[(
            b".config",
            &[
                b"mozilla",
                b"zen",
                b"vivaldi",
                b"vivaldi-snapshot",
                b"opera",
                b"opera-beta",
                b"opera-developer",
                b"google-chrome-beta",
                b"google-chrome-unstable",
                b"google-chrome-canary",
                b"microsoft-edge-beta",
                b"microsoft-edge-dev",
                b"microsoft-edge-canary",
                b"gh",
                b"github-copilot",
            ],
        )];
        #[cfg(windows)]
        const PROGRAMS: &[(&[u8], &[&[u8]])] = &[
            (b"Local", &[b"Vivaldi", b"github-copilot"]),
            (b"Roaming", &[b"zen", b"GitHub CLI"]),
            (b"Google", &[b"Chrome Beta", b"Chrome Dev", b"Chrome SxS"]),
            (b"Microsoft", &[b"Edge Beta", b"Edge Dev", b"Edge SxS"]),
        ];
        if plant("program-folders-read") {
            return false;
        }
        parts.iter().enumerate().any(|(at, name)| {
            // The name so many folders above this one, also above the chosen folder.
            let above = |up: usize| match at.checked_sub(up) {
                Some(at) => Some(parts[at]),
                None => (self.path.components().rev())
                    .filter_map(|part| match part {
                        std::path::Component::Normal(name) => Some(name.as_encoded_bytes()),
                        _ => None,
                    })
                    .nth(up - at - 1),
            };
            let is = |up, wanted: &[u8]| above(up).is_some_and(|name| names_equal(name, wanted));
            SIGN_INS.iter().chain(PROGRAMS).any(|(settings, names)| {
                names.iter().any(|wanted| names_equal(name, wanted))
                    && (is(1, settings)
                        // A program from Flatpak has its `.config` in `.var/app/<program>/config`.
                        || *settings == b".config" && is(1, b"config") && is(3, b"app") && is(4, b".var"))
            })
        })
    }

    /// The settings file of a Firefox or Thunderbird profile (`prefs.js`), which names the
    /// person's accounts and servers, is always left out; any other `prefs.js` is not. A profile
    /// has `times.json` beside it, or `profiles.ini` one folder above it (Linux) or two
    /// (Windows, `Profiles\<name>`). Only whether those files exist is looked at.
    fn mozilla_settings(&self, parts: &[&[u8]], directory: bool) -> bool {
        let Some((name, folders)) = parts.split_last() else {
            return false;
        };
        if self.answering
            || directory
            || !names_equal(name, b"prefs.js")
            || plant("profile-settings-kept")
        {
            return false;
        }
        let mut profile = self.followed.clone();
        for part in folders {
            let Ok(part) = jsr_sys::os_string(part) else {
                return false;
            };
            profile.push(part);
        }
        profile.join("times.json").is_file()
            || profile
                .ancestors()
                .skip(1)
                .take(2)
                .any(|above| above.join("profiles.ini").is_file())
    }
}

/// Whether a file named like a key is a presentation of Keynote, None if it can't be looked at.
/// Only the list of names at the end of a ZIP file is read. A key is never a ZIP file, and
/// whatever holds no presentation stays a key.
pub fn is_keynote(path: &Path) -> Option<bool> {
    let meta = fs::symlink_metadata(path).ok()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Looking into a file that isn't on this machine would fetch it.
        if jsr_sys::windows_file_unavailable(meta.file_attributes()) {
            return None;
        }
    }
    if !meta.is_file() {
        return Some(false);
    }
    holds_presentation(&mut jsr_sys::open_listed(path).ok()?).ok()
}

fn holds_presentation(file: &mut (impl Read + Seek)) -> io::Result<bool> {
    /// Its longest comment, and what stands before it.
    const END: u64 = 65_535 + 22;
    /// The names of a hundred thousand parts.
    const NAMES: u64 = 16 * 1024 * 1024;
    let mut start = [0; 4];
    let size = file.seek(SeekFrom::End(0))?;
    if size < 26 {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut start)?;
    if start != *b"PK\x03\x04" && !plant("a-key-is-taken-for-a-presentation") {
        return Ok(false);
    }
    let mut end = Vec::new();
    file.seek(SeekFrom::Start(size.saturating_sub(END)))?;
    file.take(END).read_to_end(&mut end)?;
    let Some(at) = end.windows(4).rposition(|four| four == b"PK\x05\x06") else {
        return Ok(plant("a-key-is-taken-for-a-presentation"));
    };
    let four = |bytes: &[u8], at: usize| {
        let four = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u64::from(u32::from_le_bytes(four)))
    };
    let (Some(long), Some(from)) = (four(&end, at + 12), four(&end, at + 16)) else {
        return Ok(false);
    };
    if long > NAMES || from + long > size {
        return Ok(false);
    }
    let mut names = Vec::new();
    file.seek(SeekFrom::Start(from))?;
    file.take(long).read_to_end(&mut names)?;
    let mut rest = names.as_slice();
    while rest.starts_with(b"PK\x01\x02") && rest.len() >= 46 {
        let two = |at: usize| usize::from(u16::from_le_bytes([rest[at], rest[at + 1]]));
        let (name, all) = (two(28), 46 + two(28) + two(30) + two(32));
        let Some(name) = rest.get(46..46 + name) else {
            break;
        };
        // 2013 and later, then iWork '09 and before.
        if [&b"Index/Document.iwa"[..], b"index.apxl", b"index.apxl.gz"].contains(&name) {
            return Ok(true);
        }
        rest = rest.get(all..).unwrap_or_default();
    }
    Ok(false)
}

/// Whether a name to leave out means the file at this path below the folder it is said of.
pub fn name_fits(entry: &str, path: &[&[u8]]) -> bool {
    matched(entry, path, false)
}

fn matched(entry: &str, parts: &[&[u8]], directory: bool) -> bool {
    let Some(last) = parts.last() else {
        return false;
    };
    if let Some(folder) = entry.strip_suffix('/') {
        let directories = if directory {
            parts
        } else {
            &parts[..parts.len() - 1]
        };
        if folder.contains('/') {
            let wanted = folder.split('/');
            directories.len() >= wanted.clone().count()
                && directories
                    .iter()
                    .zip(wanted)
                    .all(|(part, wanted)| names_equal(part, wanted.as_bytes()))
        } else {
            directories
                .iter()
                .any(|part| names_equal(part, folder.as_bytes()))
        }
    } else if directory {
        false
    } else if let Some(ending) = entry.strip_prefix('*') {
        name_ends_with(last, ending.as_bytes())
    } else if entry.contains('/') {
        let wanted = entry.split('/');
        parts.len() == wanted.clone().count()
            && parts
                .iter()
                .zip(wanted)
                .all(|(part, wanted)| names_equal(part, wanted.as_bytes()))
    } else {
        names_equal(last, entry.as_bytes())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    struct Fixture(PathBuf);
    impl Fixture {
        fn new(case: &str) -> io::Result<Self> {
            let root = std::env::temp_dir()
                .canonicalize()?
                .join(format!("jsr-follow-{}-{case}", std::process::id()));
            fs::create_dir(&root)?;
            Ok(Self(root))
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn follows_reachable_prefixes_and_dangling_links() -> io::Result<()> {
        let fixture = Fixture::new("paths")?;
        let root = &fixture.0;
        fs::create_dir_all(root.join("base/closed/inside"))?;
        symlink("base", root.join("alias"))?;
        symlink(root.join("missing"), root.join("direct"))?;
        symlink("../missing", root.join("base/relative"))?;
        for (path, expected, reachable) in [
            ("alias/closed/inside", "base/closed/inside", true),
            ("alias/missing/end", "base/missing/end", false),
            ("direct/end", "missing/end", false),
            ("alias/relative/end", "missing/end", false),
        ] {
            assert_eq!(
                follow_path(&root.join(path)),
                (root.join(expected), reachable)
            );
        }

        let closed = root.join("base/closed");
        let original = fs::metadata(&closed)?.permissions();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000))?;
        let denied = fs::metadata(closed.join("inside")).is_err();
        let followed = follow_path(&root.join("alias/closed/inside"));
        fs::set_permissions(&closed, original)?;
        if denied {
            assert_eq!(followed, (closed.join("inside"), false));
        } else {
            eprintln!("closed-folder case needs an account that obeys mode 000");
        }
        Ok(())
    }

    #[test]
    fn a_link_chain_that_never_ends_falls_back_to_spelling() -> io::Result<()> {
        let fixture = Fixture::new("cycle")?;
        let root = &fixture.0;
        fs::create_dir(root.join("base"))?;
        symlink("base", root.join("alias"))?;
        symlink("cycle/grows", root.join("base/cycle"))?;
        assert_eq!(
            follow_path(&root.join("alias/cycle/end")),
            (root.join("base/cycle/end"), false)
        );
        Ok(())
    }
}
