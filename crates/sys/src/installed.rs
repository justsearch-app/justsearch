//! An installed invocation selects its places once, before any worker starts.
//! Only JustSearch children receive the option. Editors and other applications
//! inherit the user's normal environment.
use crate::{PlaceKind, Places, owned, path_within};
use std::{
    env, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

pub const OPTION: &str = "--installed";

/// The list of files an installer put beside the programs. Programs beside it use the
/// installed profile without being told, so a pinned window or a typed command never
/// starts a second, separate index.
pub const PROGRAM_LIST: &str = "programs.txt";

pub fn beside_list() -> bool {
    !planted("installed-ignores-list")
        && env::current_exe().is_ok_and(|exe| exe.with_file_name(PROGRAM_LIST).is_file())
}

struct Layout {
    places: Places,
    private: Vec<PathBuf>,
    previous_aliases: Vec<(PathBuf, PathBuf)>,
}

static LAYOUT: OnceLock<Layout> = OnceLock::new();

pub fn active() -> bool {
    LAYOUT.get().is_some()
}

pub fn arguments() -> Option<&'static str> {
    active().then_some(OPTION)
}

pub(crate) fn places() -> Option<Places> {
    LAYOUT.get().map(|layout| layout.places.clone())
}

/// The personal search must skip these trees even if they have no Rust marker.
pub fn private_folders() -> &'static [PathBuf] {
    LAYOUT.get().map_or(&[], |layout| layout.private.as_slice())
}

/// For an exact folder choice, explain a protected target of an earlier desktop
/// location rather than implying it contains the current profile.
pub fn previous_folder_pointing_to(path: &Path) -> Option<&'static Path> {
    LAYOUT
        .get()?
        .previous_aliases
        .iter()
        .find_map(|(source, target)| {
            (path_within(path, target) && path_within(target, path)).then_some(source.as_path())
        })
}

/// Where the installed places would be, without looking at them: for taking the programs and
/// their schedule away when the places themselves cannot be used.
pub fn enter_unchecked() -> io::Result<()> {
    let places = beside(&Places::find()?);
    LAYOUT
        .set(Layout {
            places,
            private: Vec::new(),
            previous_aliases: Vec::new(),
        })
        .map_err(|_| io::Error::other("Installed profile already selected"))
}

pub(crate) fn beside(old: &Places) -> Places {
    let name = if cfg!(windows) {
        "JustSearch Desktop"
    } else {
        "justsearch-desktop"
    };
    let data = old.data.with_file_name(name);
    Places {
        settings: old.settings.with_file_name(name),
        run: if cfg!(windows) {
            data.join("run")
        } else {
            old.run.with_file_name(name)
        },
        models: data.join("models"),
        data,
    }
}

pub fn enter() -> io::Result<()> {
    let old = Places::find()?;
    let places = beside(&old);
    let exe = env::current_exe()?;
    let programs = exe
        .parent()
        .ok_or_else(|| io::Error::other("Missing program folder"))?;
    let mut private = vec![
        programs.to_owned(),
        old.data.with_file_name("io.justsearch.shell"),
        old.settings.with_file_name("io.justsearch.shell"),
        old.settings,
        old.data,
        old.run,
    ];
    // The earlier desktop kept its webview storage under the Linux cache root.
    #[cfg(not(windows))]
    if !planted("installed-forgets-shell-cache") {
        private.extend(shell_caches());
    }
    // A previous folder may itself be an alias to the proposed new place.
    let mut previous_aliases = Vec::new();
    for i in 0..private.len() {
        let path = resolve(&private[i])?;
        if path != private[i] && !planted("installed-ignores-alias") {
            if i > 0 {
                previous_aliases.push((private[i].clone(), path.clone()));
            }
            private.push(path);
        }
    }
    let mut roots = vec![&places.settings, &places.data];
    if !cfg!(windows) {
        roots.push(&places.run);
    }
    for root in &roots {
        if !root.is_absolute()
            || root
                .components()
                .any(|c| c == std::path::Component::ParentDir)
        {
            return Err(io::Error::other(
                "Expected an absolute user folder without ..",
            ));
        }
        let resolved = resolve(root)?;
        if private
            .iter()
            .any(|p| path_within(&resolved, p) || path_within(p, &resolved))
        {
            return Err(io::Error::other(
                "Choose separate folders for settings, data, state and programs",
            ));
        }
        private.push(resolved);
    }
    // Check the outer data place before inspecting children. No creation by
    // readers and no fallback when a place is foreign or damaged.
    for (path, kind) in [
        (&places.settings, PlaceKind::Settings),
        (&places.data, PlaceKind::Data),
        (&places.run, PlaceKind::Run),
        (&places.models, PlaceKind::Models),
    ] {
        if path.symlink_metadata().is_ok_and(|m| crate::linked(&m)) {
            return Err(io::Error::other(format!(
                "Installed places must not be links: {}",
                owned::shown(path)
            )));
        }
        owned::check(path, kind)?;
    }
    private.extend([
        places.settings.clone(),
        places.data.clone(),
        places.run.clone(),
    ]);
    LAYOUT
        .set(Layout {
            places,
            private,
            previous_aliases,
        })
        .map_err(|_| io::Error::other("Installed profile already selected"))
}

#[cfg(not(windows))]
fn shell_caches() -> Vec<PathBuf> {
    let absolute = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    [
        absolute("XDG_CACHE_HOME"),
        absolute("HOME").map(|home| home.join(".cache")),
    ]
    .into_iter()
    .flatten()
    .map(|root| root.join("io.justsearch.shell"))
    .collect()
}

// Resolve an existing prefix even on the first launch, when the final folders
// may not exist yet. Keep native names and honor errors other than absence.
// A dangling link is followed to where it would lead once its target exists.
fn resolve(path: &Path) -> io::Result<PathBuf> {
    let mut path = path.to_owned();
    for _ in 0..40 {
        match resolve_once(&path)? {
            Ok(real) => return Ok(real),
            Err(next) => path = next,
        }
    }
    Err(io::Error::other("Cannot resolve a linked profile folder"))
}

fn resolve_once(path: &Path) -> io::Result<Result<PathBuf, PathBuf>> {
    for parent in path.ancestors() {
        match parent.canonicalize() {
            Ok(real) => {
                let real = crate::canonical_form(real);
                let mut rest = path.components().skip(parent.components().count());
                let Some(first) = rest.next() else {
                    return Ok(Ok(real));
                };
                let link = real.join(first);
                if link.symlink_metadata().is_ok_and(|m| crate::linked(&m)) {
                    let mut next = real.join(std::fs::read_link(&link)?);
                    next.extend(rest);
                    return Ok(Err(next));
                }
                let mut result = link;
                for part in rest {
                    if !matches!(part, std::path::Component::Normal(_)) {
                        return Err(io::Error::other("Cannot resolve the installed profile"));
                    }
                    result.push(part);
                }
                return Ok(Ok(result));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("Cannot resolve the installed profile"))
}

pub(crate) fn planted(name: &str) -> bool {
    cfg!(feature = "planted") && env::var("JSR_PLANT").as_deref() == Ok(name)
}
