//! "Delete all JustSearch data": settings, index, Spaces, models and run
//! files of one profile.
//!
//! Only a real folder with our own marker of the right kind is worked on, and inside it only
//! names this program gives. Everything else stays and is named. A note is written first; while
//! it stands, no run, window or assistant uses the profile. The marker goes last and stays
//! beside anything that stays, so the program can start as new.
use super::*;
use jsr_engine::plant;
use std::{fs, path::Path, rc::Rc, time::Instant};

/// Stands in the data place from the first removal to the last.
const NOTE: &str = "deleting";
pub const UNFINISHED: &str = "Deleting JustSearch's data was cut short. Run jsr data delete to finish it, or open JustSearch, which finishes it.";
/// A closing web view, a reader that has just ended and a virus scanner let go of files soon.
const SETTLE: Duration = Duration::from_secs(10);

pub struct Erased {
    /// Not ours, so still there.
    pub kept: Vec<PathBuf>,
    /// Ours, but the system refused to delete it.
    pub failed: Vec<(PathBuf, String)>,
}

pub struct Place {
    pub kind: PlaceKind,
    pub path: PathBuf,
    pub bytes: u64,
}

pub fn unfinished(places: &Places) -> bool {
    jsr_sys::met::noted(fs::symlink_metadata(places.data.join(NOTE)))
        .is_ok_and(|meta| meta.is_file())
        && !plant("erase-cut-short-unseen")
}

/// What this profile holds. Refuses as a whole when one place is not provably ours.
pub fn look(places: &Places) -> Result<Vec<Place>> {
    let mut found = Vec::new();
    for (kind, path) in [
        (PlaceKind::Settings, &places.settings),
        (PlaceKind::Data, &places.data),
        (PlaceKind::Models, &places.models),
        (PlaceKind::Run, &places.run),
    ] {
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        if jsr_sys::linked(&meta) {
            return Err(Error::new(
                Kind::Refused,
                format!(
                    "{} is a link to another folder. Nothing was deleted. Delete what it leads to yourself if it is JustSearch's",
                    jsr_settings::display_path(path)
                ),
            ));
        }
        if !plant("erase-unmarked-place") {
            match owned::check(path, kind) {
                // Another deletion has just taken it.
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                checked => checked
                    .map_err(|e| Error::new(Kind::Refused, format!("{e}. Nothing was deleted")))?,
            }
        }
        found.push(Place {
            kind,
            path: path.clone(),
            bytes: size(path),
        });
    }
    if let Some(chosen) = chosen_inside(places)
        && !plant("erase-ignores-chosen-folder")
    {
        return Err(Error::new(
            Kind::Refused,
            format!(
                "{} is chosen for search, but stands inside JustSearch's own folder. Move it somewhere else, then delete again. Nothing was deleted",
                jsr_settings::display_path(&chosen)
            ),
        ));
    }
    // On most systems a place lies inside another; count its bytes once.
    for inner in 0..found.len() {
        for outer in 0..found.len() {
            if inner != outer && found[inner].path.starts_with(&found[outer].path) {
                found[outer].bytes = found[outer].bytes.saturating_sub(found[inner].bytes);
            }
        }
    }
    Ok(found)
}

fn size(folder: &Path) -> u64 {
    let mut sum = 0u64;
    let mut open = vec![folder.to_owned()];
    while let Some(folder) = open.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if jsr_sys::linked(&meta) {
            } else if meta.is_dir() {
                open.push(entry.path());
            } else {
                sum = sum.saturating_add(meta.len());
            }
        }
    }
    sum
}

/// Whether a model or language download or its check is under way, also without a window.
pub fn downloading(places: &Places) -> bool {
    fs::read_dir(&places.models).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            entry.path().extension().is_some_and(|e| e == "lock")
                && owned::lock_held(&entry.path()).unwrap_or(false)
        })
    })
}

/// The note stands: no window, run, download or assistant begins to use the profile now.
pub struct Begun<'a> {
    places: &'a Places,
    made: bool,
}

/// None when there is nothing to delete. The caller holds the run lock, and asks once more
/// whether a window is open before it goes on: whoever came first has read no note.
pub fn begin(places: &Places) -> Result<Option<Begun<'_>>> {
    if look(places)?.is_empty() {
        return Ok(None);
    }
    owned::ensure(&places.data, PlaceKind::Data)?;
    let note = places.data.join(NOTE);
    let made = !unfinished(places);
    if made {
        let file = owned::create(&note).map_err(|e| {
            // Windows only says "access denied" where a folder has that name.
            if e.kind() == io::ErrorKind::AlreadyExists || note.symlink_metadata().is_ok() {
                let path = jsr_settings::display_path(&note);
                let why = format!("{path} is in the way. Move it somewhere else, then delete again. Nothing was deleted");
                Error::new(Kind::Refused, why)
            } else {
                e.into()
            }
        })?;
        file.sync_all()?;
        jsr_sys::flush_directory(&places.data)?;
    }
    stop("erase-note");
    Ok(Some(Begun { places, made }))
}

impl Begun<'_> {
    /// Nothing is deleted after all. A note of an earlier deletion stays.
    pub fn leave(self) -> io::Result<()> {
        if self.made {
            owned::remove_entry(&self.places.data.join(NOTE))?;
        }
        Ok(())
    }

    /// The schedule is off and no window is open.
    pub fn finish(self) -> Erased {
        let places = self.places;
        let mut work = Work {
            done: Erased {
                kept: Vec::new(),
                failed: Vec::new(),
            },
            step: 0,
            until: None,
        };
        let note = places.data.join(NOTE);
        let copied = Rc::new(models::copied(&places.models));
        work.inside(&places.settings, &|name, _| settings_name(name));
        work.close(&places.settings, &[]);
        work.inside(&places.models, &|name, _| {
            model_name(&copied, base(name).to_owned())
        });
        work.close(&places.models, &[]);
        let nested = [&places.run, &places.models];
        work.inside(&places.data, &|name, path| {
            if name == NOTE || nested.iter().any(|place| *place == path) {
                // Whatever is still in it is named by its own turn.
                Own::Later
            } else {
                data_name(name, path)
            }
        });
        // The held lock goes late, so that nobody else takes a new one before the end.
        work.inside(&places.run, &|name, _| run_name(name));
        work.close(&places.run, &["run-lock"]);
        // A registry that could not be deleted names an index that is gone.
        if fs::symlink_metadata(places.data.join("indexes.json")).is_err() {
            work.remove(&note, owned::remove_entry);
            work.close(&places.data, &[]);
        }
        work.done
    }
}

/// An index another one replaced. Its marker goes first, and only names an index gives; what is
/// somebody else's stays, and then the folder too.
pub(super) fn remove_index(path: &Path) -> Erased {
    let mut work = Work {
        done: Erased {
            kept: Vec::new(),
            failed: Vec::new(),
        },
        step: 0,
        until: None,
    };
    work.store(path);
    work.done
}

/// What a name means inside a place.
enum Own {
    /// Somebody else's.
    No,
    File,
    /// A folder the web view fills under names of its own, with everything in it.
    Tree,
    /// A folder whose own names are known too.
    Folder(Box<dyn Fn(&str) -> Own>),
    /// An index.
    Store,
    Later,
}

struct Work {
    done: Erased,
    step: usize,
    until: Option<Instant>,
}

impl Work {
    fn inside(&mut self, folder: &Path, own: &dyn Fn(&str, &Path) -> Own) {
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return,
            Err(e) => return self.done.failed.push((folder.to_owned(), e.to_string())),
        };
        let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
        // Files first, but the notes that say whose language data this is after the data.
        paths.sort_by_key(|path| {
            let late = path.to_string_lossy().ends_with(".system.json");
            (late, path.is_dir(), path.clone())
        });
        for path in paths {
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            let what = path
                .file_name()
                .and_then(|name| name.to_str())
                .map_or(Own::No, |name| match name {
                    jsr_sys::PLACE_MARKER => Own::Later,
                    _ => own(name, &path),
                });
            let linked = jsr_sys::linked(&meta);
            match what {
                Own::Later => {}
                // A link in our place goes; what it leads to is never looked at.
                Own::File | Own::Tree | Own::Folder(_) | Own::Store if linked => {
                    self.remove(&path, owned::remove_entry);
                }
                Own::File if meta.is_file() => self.remove(&path, owned::remove_entry),
                Own::Tree if meta.is_dir() => self.remove(&path, owned::remove_tree),
                Own::Folder(names) if meta.is_dir() => self.folder(&path, &names),
                Own::Store if meta.is_dir() => self.store(&path),
                _ if plant("erase-takes-foreign") => {
                    self.remove(
                        &path,
                        if meta.is_dir() {
                            owned::remove_tree
                        } else {
                            owned::remove_entry
                        },
                    );
                }
                _ => self.done.kept.push(path),
            }
        }
    }

    fn store(&mut self, path: &Path) {
        // Without its marker nothing takes what is left of an index for one.
        let marker = path.join(jsr_store::MARKER_NAME);
        if fs::symlink_metadata(&marker).is_ok_and(|meta| !meta.is_dir()) {
            self.remove(&marker, owned::remove_entry);
        }
        self.folder(path, &store_name);
    }

    fn folder(&mut self, folder: &Path, names: &dyn Fn(&str) -> Own) {
        let (kept, failed) = (self.done.kept.len(), self.done.failed.len());
        self.inside(folder, &|name, _| names(name));
        if (kept, failed) == (self.done.kept.len(), self.done.failed.len()) {
            self.remove(folder, owned::remove_empty_folder);
        }
    }

    /// A place itself, when nothing is left in it but its marker and `late`, our own last
    /// files. The marker says whose folder it is for as long as anything else is in it.
    fn close(&mut self, place: &Path, late: &[&str]) {
        let Ok(entries) = fs::read_dir(place) else {
            return;
        };
        let others = entries.flatten().any(|entry| {
            let name = entry.file_name();
            name != jsr_sys::PLACE_MARKER && !late.iter().any(|late| name == *late)
        });
        for name in late {
            self.remove(&place.join(name), owned::remove_entry);
        }
        if others && !plant("erase-marker-too-soon") {
            return;
        }
        self.remove(&place.join(jsr_sys::PLACE_MARKER), owned::remove_entry);
        if !others {
            self.remove(place, owned::remove_empty_folder);
        }
    }

    fn remove(&mut self, path: &Path, how: fn(&Path) -> io::Result<()>) {
        // One wait for all: a closing web view holds many files, and lets go of all at once.
        let until = *self.until.get_or_insert_with(|| Instant::now() + SETTLE);
        loop {
            match how(path) {
                Ok(()) => break,
                Err(e) if e.kind() == io::ErrorKind::NotFound => break,
                Err(_) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => {
                    self.done.failed.push((path.to_owned(), e.to_string()));
                    return;
                }
            }
        }
        self.step += 1;
        let step = self.step;
        self.gone(&step.to_string());
    }

    fn gone(&self, step: &str) {
        stop(&format!("erase-{step}"));
    }
}

/// `.<name>.<process>-<tick>.new`: a replacement that was cut short.
fn base(name: &str) -> &str {
    owned::pending_base(name).unwrap_or(name)
}

fn file(ours: bool) -> Own {
    if ours { Own::File } else { Own::No }
}

fn settings_name(name: &str) -> Own {
    match base(name) {
        "settings.json" | "settings-lock" | "changes.log" | "window.json" => Own::File,
        name if jsr_settings::updates::own_name(name) => Own::File,
        _ => Own::No,
    }
}

fn run_name(name: &str) -> Own {
    match base(name) {
        // Every run empties it; what is in it now is somebody else's.
        "scratch" => Own::Folder(Box::new(|_| Own::No)),
        super::update::FOLDER if !plant("erase-forgets-the-waiting-update") => {
            Own::Folder(Box::new(|name| file(super::update::own_name(name))))
        }
        super::update::WORK => Own::Folder(Box::new(|name| file(super::update::own_waiter(name)))),
        name if super::update::own_lock(name) => Own::File,
        "run-lock" => Own::Later,
        "journal.log"
        | "looks.json"
        | "progress.json"
        | "letter-events.log"
        | "letter-events-lock"
        | "window-lock"
        | "window-call"
        | super::forgetting::ASKED
        | super::forgetting::EARLIER
        | super::ahead::FILE
        | super::next::ASKED
        | super::next::ANSWER
        | "justsearch-light.xml"
        | "justsearch-full.xml" => Own::File,
        _ => Own::No,
    }
}

fn guide_of(name: &str) -> Option<super::guide::Guide> {
    use super::guide::Guide;
    let own = Guide::ALL.into_iter().find(|guide| guide.folder() == name);
    own.filter(|guide| {
        let german = *guide == Guide::German && plant("erase-forgets-the-german-guide");
        !german && !plant("erase-forgets-the-guide")
    })
}

fn data_name(name: &str, path: &Path) -> Own {
    match base(name) {
        "indexes.json" | crate::gather::days::FILE => Own::File,
        name if jsr_settings::spaces::own_name(name) && !plant("erase-forgets-the-spaces") => {
            Own::File
        }
        name if jsr_settings::feedback::own_name(name) && !plant("erase-forgets-the-feedback") => {
            Own::File
        }
        name if name.starts_with("spaces.") && plant("erase-takes-the-like-of-spaces") => Own::File,
        name if let Some(guide) = guide_of(name) => {
            Own::Folder(Box::new(move |name| match base(name) {
                "files" => Own::Folder(Box::new(move |name| {
                    file(guide.names().contains(&base(name)))
                })),
                "config" | "data" | "state" | "cache" => Own::Tree,
                guide::MADE | guide::LOCK => Own::File,
                _ => Own::No,
            }))
        }
        "cache" => Own::Folder(Box::new(|name| match name {
            "view" => Own::Folder(Box::new(view_name)),
            _ => Own::No,
        })),
        _ if numbered_slot(name.as_ref()) || store_marker(path).is_ok_and(|yes| yes) => Own::Store,
        _ => Own::No,
    }
}

/// What the web view of either system puts into the folder the window gives it.
fn view_name(name: &str) -> Own {
    match name {
        "EBWebView" | "WebKitCache" | "CacheStorage" | "applications" | "databases"
        | "deviceidhashsalts" | "indexeddb" | "itp" | "localstorage" | "mediakeys"
        | "serviceworkers" | "storage" => Own::Tree,
        "cookies"
        | "hsts-storage.sqlite"
        | "hsts-storage.sqlite-shm"
        | "hsts-storage.sqlite-wal" => Own::File,
        _ => Own::No,
    }
}

fn store_name(name: &str) -> Own {
    let numbered = ["commit-", "pin-", "run-", "rec-", "piece-"]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))
        .is_some_and(|rest| rest.len() >= 20 && rest.bytes().take(20).all(|b| b.is_ascii_digit()));
    file(numbered || ["writer-lock", "justsearch-index.new"].contains(&name))
}

fn model_name(copied: &Rc<Vec<String>>, path: String) -> Own {
    match models::part(&path, copied) {
        models::Part::File => Own::File,
        models::Part::Folder => {
            let copied = copied.clone();
            Own::Folder(Box::new(move |name| {
                model_name(&copied, format!("{path}/{}", base(name)))
            }))
        }
        models::Part::No if plant("erase-any-model-folder") && !path.contains('/') => Own::Tree,
        models::Part::No => Own::No,
    }
}

/// A folder chosen for search that stands inside one of our places. The settings refuse such
/// a choice, but a file edited by hand, also a damaged or newer one, can hold it.
fn chosen_inside(places: &Places) -> Option<PathBuf> {
    fn paths(value: &Value, found: &mut Vec<PathBuf>) {
        match value {
            Value::Object(fields) => {
                let text = |name| fields.get(name).and_then(Value::as_str).map(str::to_owned);
                found.extend(jsr_settings::decode_path(text("path"), text("path_hex")).ok());
                fields.values().for_each(|value| paths(value, found));
            }
            Value::Array(values) => values.iter().for_each(|value| paths(value, found)),
            _ => {}
        }
    }
    let bytes = owned::read(&places.settings.join("settings.json")).ok()?;
    let mut found = Vec::new();
    paths(&serde_json::from_slice(&bytes).ok()?, &mut found);
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    found.into_iter().find(|chosen| {
        fs::metadata(chosen).is_ok()
            && [&places.settings, &places.data, &places.models, &places.run]
                .iter()
                .any(|place| jsr_sys::path_within(&real(chosen), &real(place)))
    })
}

/// Other folders with our marker that belong to another way of starting JustSearch. They stay.
pub fn elsewhere(programs: &Path, places: &Places) -> Vec<PathBuf> {
    // The same folder can be known by more than one name.
    let same = |a: &Path, b: &Path| {
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
        let (a, b) = (real(a), real(b));
        jsr_sys::path_within(&a, &b) && jsr_sys::path_within(&b, &a)
    };
    let own = [&places.settings, &places.data, &places.run];
    let mut found: Vec<PathBuf> = Vec::new();
    for path in jsr_sys::installed::private_folders() {
        let ours = if plant("erase-own-place-elsewhere") {
            own.contains(&path)
        } else {
            own.iter().any(|own| same(own, path))
        };
        if !ours
            && matches!(jsr_sys::place_marker(path), Ok(Some(_)))
            && !found.iter().any(|known| same(known, path))
        {
            found.push(path.clone());
        }
    }
    let portable = programs.join("Letter.profile");
    if portable.is_dir() {
        found.push(portable);
    }
    found.sort();
    found
}
