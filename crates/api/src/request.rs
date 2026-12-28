use crate::{SearchError, SearchIndex, time, usage};
use jsr_engine::{SearchFilter, SearchOrder, format_path, plant, typed_path};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub const PAGE_END: usize = 10_000;
pub const DEFAULT_N: usize = 10;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Words,
    Meaning,
    Both,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Words => "words",
            Self::Meaning => "meaning",
            Self::Both => "both",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub question: String,
    pub mode: Option<Mode>,
    #[serde(default)]
    pub exact: bool,
    #[serde(rename = "in")]
    pub inside: Option<String>,
    pub in_hex: Option<String>,
    #[serde(default)]
    pub kinds: Vec<String>,
    pub changed_from: Option<String>,
    pub changed_to: Option<String>,
    /// Native desktop date controls use local midnight boundaries (inclusive
    /// start, exclusive end) from the same clock that formats each result.
    /// The CLI and JSON interfaces retain their explicit UTC calendar.
    #[serde(skip)]
    pub window_calendar: Option<(Option<i64>, Option<i64>)>,
    /// A separately supplied exclusion, never inferred from ordinary query text.
    pub without_word: Option<String>,
    /// An explicit local search refinement, never read from JSON or saved settings.
    #[serde(skip)]
    pub without_folder: Option<PathBuf>,
    /// Only these files, chosen one by one: the window's search in one Space.
    #[serde(skip)]
    pub only: Option<std::sync::Arc<Vec<jsr_engine::ChosenFile>>>,
    pub order: Option<String>,
    #[serde(default = "default_n")]
    pub n: usize,
    #[serde(default)]
    pub from: usize,
    pub at: Option<String>,
    /// A finished question whose words are also searched as the window
    /// searches them: other held spellings below the typed ones, and a word
    /// no file holds as its one clear correction (`jsr search --all` and the
    /// assistants' search).
    #[serde(skip)]
    pub spellings: bool,
    /// In a date order, files holding every word of the question in their
    /// text first, then the rest, each part in that order (the assistants).
    #[serde(skip)]
    pub all_words_first: bool,
    /// Leave out files that hold few of the question's words and aren't close to it in
    /// meaning, once the search by meaning has answered (`--related`). The answer says how
    /// many. Without it every file found is listed.
    #[serde(skip)]
    pub related: bool,
    /// For the window: those files stand after all others instead of being left out, each marked
    /// (`FileGroup::less`), and the words no file holds are told (`DiscoveryPage::nowhere`).
    #[serde(skip)]
    pub apart: bool,
    /// The time "yesterday" or "im märz" in the question is counted from,
    /// in nanoseconds since 1970; the system clock when unset.
    #[serde(skip)]
    pub clock: Option<i128>,
    /// The person's offset from UTC in seconds east, for the days of those
    /// phrases; the system's time zone when unset, else UTC.
    #[serde(skip)]
    pub utc_offset: Option<i32>,
    /// The days files are of by their own word (`gather::days`), for the window's order and its
    /// days: a file changed on one of them counts as before.
    #[serde(skip)]
    pub own: Option<std::sync::Arc<jsr_engine::OwnTimes>>,
}

fn default_n() -> usize {
    DEFAULT_N
}

impl Request {
    pub fn new(question: impl Into<String>) -> Self {
        Self {
            question: question.into(),
            mode: None,
            exact: false,
            inside: None,
            in_hex: None,
            kinds: Vec::new(),
            changed_from: None,
            changed_to: None,
            window_calendar: None,
            without_word: None,
            without_folder: None,
            only: None,
            order: None,
            n: DEFAULT_N,
            from: 0,
            at: None,
            spellings: false,
            all_words_first: false,
            related: false,
            apart: false,
            clock: None,
            utc_offset: None,
            own: None,
        }
    }

    pub fn validate(&self) -> Result<(), SearchError> {
        if self.exact && self.mode != Some(Mode::Meaning) {
            return Err(usage("--exact requires --meaning"));
        }
        if self.n > 1000 {
            return Err(usage("invalid limit"));
        }
        if self.from > PAGE_END {
            return Err(usage("invalid --from"));
        }
        if self.from != 0 && (self.at.is_none() || self.mode.is_none()) {
            return Err(usage("--from above 0 requires --at and an explicit mode"));
        }
        if self.inside.is_some() && self.in_hex.is_some() {
            return Err(usage("use --in or --in-hex"));
        }
        self.sort()?;
        self.times()?;
        self.kinds()?;
        Ok(())
    }

    pub(crate) fn sort(&self) -> Result<SearchOrder, SearchError> {
        match self.order.as_deref().unwrap_or("relevance") {
            "relevance" => Ok(SearchOrder::Relevance),
            "newest" => Ok(SearchOrder::Newest),
            "oldest" => Ok(SearchOrder::Oldest),
            _ => Err(usage("--order takes relevance, newest or oldest")),
        }
    }

    fn times(&self) -> Result<(Option<i128>, Option<i128>), SearchError> {
        if let Some((start, after)) = self.window_calendar {
            if self.changed_from.is_some() || self.changed_to.is_some() {
                return Err(usage("choose local dates or UTC timestamps, not both"));
            }
            let ns = |s: i64| i128::from(s) * 1_000_000_000;
            return Ok((start.map(ns), after.map(|s| ns(s) - 1)));
        }
        let parse = |value: Option<&str>, end, option| {
            value
                .map(|s| {
                    time::parse(s, end).ok_or_else(|| {
                        usage(format!(
                            "{option} takes a UTC day YYYY-MM-DD or time YYYY-MM-DDThh:mm:ssZ"
                        ))
                    })
                })
                .transpose()
        };
        Ok((
            parse(self.changed_from.as_deref(), false, "--changed-from")?,
            parse(self.changed_to.as_deref(), true, "--changed-to")?,
        ))
    }

    fn kinds(&self) -> Result<BTreeSet<String>, SearchError> {
        let kinds: BTreeSet<_> = self.kinds.iter().cloned().collect();
        if !kinds.is_empty() {
            let known: BTreeSet<_> = jsr_extract::routing::read_kinds()
                .map(jsr_extract::Kind::name)
                .chain(["unread-kind", jsr_engine::SOUND, jsr_engine::FILM])
                .collect();
            if let Some(unknown) = kinds.iter().find(|k| !known.contains(k.as_str())) {
                return Err(usage(format!(
                    "unknown kind {unknown:?}; kinds: {}",
                    known.into_iter().collect::<Vec<_>>().join(", ")
                )));
            }
        }
        Ok(kinds)
    }

    pub(crate) fn filter(&self, index: &SearchIndex) -> Result<SearchFilter, SearchError> {
        let path = match (self.inside.as_deref(), self.in_hex.as_deref()) {
            (Some(path), _) => Some(locate(index, Path::new(path))?),
            (_, Some(hex)) => {
                let bytes = unhex(hex)
                    .filter(|bytes| !bytes.contains(&0))
                    .ok_or_else(|| usage("--in-hex takes hexadecimal path bytes"))?;
                let path = jsr_sys::os_string(&bytes)
                    .map_err(|_| usage("--in-hex takes hexadecimal path bytes"))?;
                Some(locate(index, Path::new(&path))?)
            }
            _ => None,
        };
        let (changed_from, changed_to) = self.times()?;
        Ok(SearchFilter {
            path,
            kinds: self.kinds()?,
            without_folder: self
                .without_folder
                .as_deref()
                .map(|dir| {
                    let (root, path) = recorded_directory(index, dir)?;
                    Ok::<_, SearchError>(index.index.excluded_folder(root, &path)?)
                })
                .transpose()?,
            only: (self.only.as_ref())
                .map(|files| index.index.chosen(files).map(std::sync::Arc::new))
                .transpose()?,
            without: self
                .without_word
                .as_ref()
                .map(|w| index.index.excluded_word(w))
                .transpose()?,
            changed_from,
            changed_to,
            own: self.own.clone(),
            all_first: None,
        })
    }
}

// For omission, guess neither spelling nor aliases. The saved snapshot is
// sufficient even if the directory has since moved.
fn recorded_directory(open: &SearchIndex, dir: &Path) -> Result<(u64, Vec<u8>), SearchError> {
    let invalid =
        || usage("--without-folder needs an absolute recorded directory (exact spelling)");
    if !dir.is_absolute()
        || dir
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return Err(invalid());
    }
    let dir = typed_path(dir).map_err(jsr_engine::Error::from)?;
    for (folder, root) in open.index.folders.iter().zip(open.index.recorded_paths()?) {
        if let Ok(relative) = dir.strip_prefix(jsr_sys::canonical_form(root)) {
            let parts: Vec<_> = relative.iter().map(|p| p.as_encoded_bytes()).collect();
            return Ok((folder.id, parts.join(&b'/')));
        }
    }
    Err(invalid())
}

pub(crate) fn unhex(s: &str) -> Option<Vec<u8>> {
    let (pairs, rest) = s.as_bytes().as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    pairs
        .iter()
        .map(|&[a, b]| {
            let a = char::from(a).to_digit(16)? as u8;
            let b = char::from(b).to_digit(16)? as u8;
            Some((a << 4) | b)
        })
        .collect()
}

// An explicit index may retain roots that differ only in case. Prefer the
// recorded spelling regardless of their order, and never guess between aliases.
fn scope_root(
    path: &Path,
    roots: &[PathBuf],
    within: fn(&Path, &Path) -> bool,
) -> Result<Option<usize>, SearchError> {
    if let Some(i) = roots.iter().position(|root| path.starts_with(root)) {
        return Ok(Some(i));
    }
    // A live alias is only a fallback when no recorded root could match.
    // Once a recorded spelling wins, never backtrack to another branch.
    if !roots.iter().any(|root| within(path, root)) {
        return Ok(None);
    }
    let mut choices: Vec<_> = roots
        .iter()
        .enumerate()
        .map(|(i, root)| (i, root.components()))
        .collect();
    for wanted in path.components() {
        let names = || choices.iter().filter_map(|(_, parts)| parts.clone().next());
        let chosen = if !plant("scope-ignores-exact-parent") && names().any(|name| name == wanted) {
            wanted
        } else {
            let mut matching = names()
                .filter(|name| within(Path::new(wanted.as_os_str()), Path::new(name.as_os_str())));
            let Some(first) = matching.next() else {
                break;
            };
            if matching.any(|name| name != first) && !plant("scope-first-alias") {
                return Err(usage("ambiguous folder; use its exact recorded spelling"));
            }
            first
        };
        choices.retain_mut(|(_, parts)| parts.next() == Some(chosen));
        if let Some((i, _)) = choices
            .iter()
            .find(|(_, parts)| parts.clone().next().is_none())
        {
            return Ok(Some(*i));
        }
    }
    Err(usage("path conflicts with a recorded folder spelling"))
}

#[test]
fn root_alias_must_be_unique_without_an_exact_spelling() -> Result<(), SearchError> {
    let roots = [PathBuf::from("Docs"), PathBuf::from("docs")];
    // Exercise both selection rules on any host with a single-component root.
    let choose = |path: &str, roots: &[PathBuf]| {
        scope_root(Path::new(path), roots, |path, root| {
            path.components().next().is_some_and(|part| {
                part.as_os_str()
                    .as_encoded_bytes()
                    .eq_ignore_ascii_case(root.as_os_str().as_encoded_bytes())
            })
        })
    };
    assert_eq!(choose("docs/file", &roots)?, Some(1));
    assert_eq!(choose("DOCS/file", &roots[..1])?, Some(0));
    assert_eq!(choose("DOCS-old/file", &roots)?, None);
    assert!(choose("DOCS/file", &roots).is_err());
    Ok(())
}

fn locate(open: &SearchIndex, path: &Path) -> Result<(u64, Vec<u8>), SearchError> {
    let index = &open.index;
    #[cfg(windows)]
    let native_path = {
        let mut bytes = path.as_os_str().as_encoded_bytes().to_vec();
        for byte in &mut bytes {
            if *byte == b'/' {
                *byte = b'\\';
            }
        }
        jsr_sys::os_string(&bytes).map_err(jsr_engine::Error::from)?
    };
    #[cfg(windows)]
    let path = Path::new(&native_path);
    let recorded = index.recorded_paths()?;
    // typed_path gives a Windows drive its verbatim prefix. Normalize the
    // recorded roots too, including ordinary drive names saved by folders add.
    #[cfg(windows)]
    let recorded: Vec<_> = recorded.into_iter().map(jsr_sys::canonical_form).collect();
    let find = |path: &Path| -> Result<_, SearchError> {
        if open.mine.is_some() && plant("personal-scope-refused") {
            return Ok(None);
        }
        let Some(i) = scope_root(path, &recorded, jsr_sys::path_within)? else {
            return Ok(None);
        };
        let mut relative = Vec::new();
        for component in path.components().skip(recorded[i].components().count()) {
            if !relative.is_empty() {
                relative.push(b'/');
            }
            relative.extend(component.as_os_str().as_encoded_bytes());
        }
        if plant("scope-drops-filename")
            && let Some(slash) = relative.iter().rposition(|&b| b == b'/')
        {
            relative.truncate(slash);
        }
        Ok(Some((index.folders[i].id, relative)))
    };
    if !path.as_os_str().is_empty() && !path.as_os_str().as_encoded_bytes().contains(&0) {
        if !path
            .components()
            .any(|c| c == std::path::Component::ParentDir)
            && !plant("scope-needs-live-path")
            && let Some(place) = find(&typed_path(path).map_err(jsr_engine::Error::from)?)?
        {
            return Ok(place);
        }
        if !open.recorded_names
            && let Ok(real) = path.canonicalize()
            && let Some(place) = find(&jsr_sys::canonical_form(real))?
        {
            return Ok(place);
        }
    }
    let names = index
        .folders
        .iter()
        .map(|folder| format_path(&folder.path))
        .collect::<Vec<_>>()
        .join(", ");
    Err(usage(format!(
        "path is inside no recorded folder; recorded folders: {names}"
    )))
}

#[test]
fn a_root_cannot_be_chosen_by_a_later_component() -> Result<(), SearchError> {
    let mut roots = [PathBuf::from("Docs/First"), PathBuf::from("docs/Second")];
    for _ in 0..2 {
        let choose = |path: &str| {
            scope_root(Path::new(path), &roots, |path, root| {
                let mut parts = path.components();
                root.components().all(|r| {
                    parts.next().is_some_and(|p| {
                        p.as_os_str()
                            .as_encoded_bytes()
                            .eq_ignore_ascii_case(r.as_os_str().as_encoded_bytes())
                    })
                })
            })
        };
        assert_eq!(
            choose("Docs/FIRST/a")?.map(|i| &roots[i]),
            Some(&PathBuf::from("Docs/First"))
        );
        assert!(choose("Docs/Second/a").is_err());
        assert!(choose("DOCS/First/a").is_err());
        roots.reverse();
    }
    Ok(())
}
