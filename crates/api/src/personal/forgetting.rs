//! "Forget now", and the index a new one replaced.
//!
//! What the person asked for is a small file beside the run's notes: it outlives a run that ends
//! early, and whichever run comes next does it. The index before the one in use is written down
//! when they change places; what no program noted is taken in when a run finds it. Only these
//! folders are ever removed, and only once a week has passed and the new index has everything.
use super::*;
use jsr_engine::{Index, plant};
use jsr_store::disk::RealDisk;
use serde::{Deserialize, Serialize};

pub(super) const ASKED: &str = "forget-now";
pub(super) const EARLIER: &str = "earlier-indexes.json";
const WEEK: u64 = 7 * 24 * 60 * 60 * 1000;

/// The next run forgets everything that has no file any more, whatever it still had to wait.
pub fn ask(places: &Places) -> Result<()> {
    owned::ensure(&places.run, PlaceKind::Run)?;
    Ok(owned::replace(&places.run.join(ASKED), b"")?)
}

pub fn asked(places: &Places) -> bool {
    fs::symlink_metadata(places.run.join(ASKED)).is_ok_and(|meta| meta.is_file())
}

/// It is done.
pub fn answered(places: &Places) -> Result<()> {
    match owned::remove_entry(&places.run.join(ASKED)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Earlier {
    number: u64,
    /// Of its marker: another index under the same number is not this one.
    id: String,
    /// When another took its place, in milliseconds.
    since: u64,
    /// Its marker went first, so there is nothing left to compare.
    #[serde(default)]
    leaving: bool,
}

#[derive(Default, Deserialize, Serialize)]
struct Written {
    form: u8,
    indexes: Vec<Earlier>,
}

fn written(places: &Places) -> Vec<Earlier> {
    let bytes = owned::read(&places.run.join(EARLIER)).unwrap_or_default();
    serde_json::from_slice::<Written>(&bytes)
        .ok()
        .filter(|written| written.form == 1)
        .map_or_else(Vec::new, |written| written.indexes)
}

fn write(places: &Places, indexes: Vec<Earlier>) -> Result<()> {
    let written = Written { form: 1, indexes };
    let bytes = serde_json::to_vec(&written).map_err(io::Error::other)?;
    Ok(owned::replace(&places.run.join(EARLIER), &bytes)?)
}

fn id(path: &Path) -> Option<String> {
    let stamp = RealDisk::new(path).marker_stamp().ok()??;
    Some(jsr_engine::hex(&stamp))
}

/// Another index is about to take the place of this one. If that does not happen after all, the
/// note says nothing: the index in use is never removed.
pub fn replaced(places: &Places, number: u64) -> Result<()> {
    let path = places.index(number);
    let Some(id) = store_marker(&path)?.then(|| id(&path)).flatten() else {
        return Ok(());
    };
    let mut indexes = written(places);
    indexes.retain(|earlier| earlier.number != number);
    indexes.push(Earlier {
        number,
        id,
        since: jsr_engine::time_now(),
        leaving: false,
    });
    write(places, indexes)
}

/// Takes in what no program noted: the index before a rebuild by 0.9.0, and one a rebuild began
/// and nobody goes on with. The week begins now. An index of the person's own making in the same
/// place has another form, and one that can't be opened can't be told from it: both stay.
fn take_in(places: &Places, live: &Path, indexes: &mut Vec<Earlier>, now: u64) -> Result<bool> {
    let mut found = false;
    for path in unused_indexes(places, live) {
        let number = path
            .file_name()
            .and_then(|name| name.to_str()?.strip_prefix("index-")?.parse().ok());
        let Some(number) = number.filter(|number| places.index(*number) == path) else {
            continue;
        };
        if indexes.iter().any(|earlier| earlier.number == number)
            || plant("unnoted-index-stays-for-good")
        {
            continue;
        }
        let ours = Index::open_personal(&path).is_ok_and(|i| i.reader.commit_number() != 0);
        let filled = !plant("index-being-filled-is-taken-away");
        // Where that can't be told it stays, and the run goes on.
        let spoken_for = rebuild::being_filled(places).map_or(true, |to| to == Some(number));
        if !ours || filled && spoken_for {
            continue;
        }
        if let Some(id) = id(&path) {
            let (since, leaving) = (now, false);
            indexes.push(Earlier {
                number,
                id,
                since,
                leaving,
            });
            found = true;
        }
    }
    Ok(found)
}

/// At the end of a run, under its lock. Says how many are gone, and whether one stays only
/// because something is still in the way.
pub fn remove_replaced(
    places: &Places,
    live: &Path,
    working: &[WorkingFolder<'_>],
    asked: bool,
) -> Result<(usize, bool)> {
    let mut indexes = written(places);
    let now = jsr_engine::time_now();
    let found = take_in(places, live, &mut indexes, now)?;
    if indexes.is_empty() {
        return Ok((0, false));
    }
    if found {
        write(places, indexes.clone())?;
    }
    let (mut gone, mut stays) = (0, false);
    let mut at = 0;
    while at < indexes.len() {
        let path = places.index(indexes[at].number);
        let earlier = &mut indexes[at];
        // A clock that was ahead must not keep it for years.
        earlier.since = earlier.since.min(now);
        if fs::symlink_metadata(&path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
            indexes.remove(at);
            continue;
        }
        // Ended between the note and its marker, it still has one.
        let same = if store_marker(&path)? {
            id(&path).as_ref() == Some(&earlier.id)
        } else {
            earlier.leaving
                && fs::symlink_metadata(&path).is_ok_and(|meta| state::physical_directory(&meta))
        };
        if (path == live || !same) && !plant("another-index-taken-for-the-earlier") {
            indexes.remove(at);
            continue;
        }
        let due = asked || now - earlier.since >= WEEK || plant("earlier-index-goes-at-once");
        if !due {
            at += 1;
            continue;
        }
        if !earlier.leaving && !has_everything(live, &path, working)? {
            stays = true;
            at += 1;
            continue;
        }
        earlier.leaving = true;
        write(places, indexes.clone())?;
        super::stop("earlier-index-leaving");
        let left = erase::remove_index(&path);
        for (path, why) in &left.failed {
            eprintln!(
                "jsr: could not remove {}: {why}",
                jsr_settings::display_path(path)
            );
        }
        if left.failed.is_empty() {
            // What is not ours stays where it is, in a folder that is no index any more.
            gone += 1;
            indexes.remove(at);
        } else {
            stays = true;
            at += 1;
        }
    }
    write(places, indexes)?;
    Ok((gone, stays))
}

/// Whether nothing would be lost with the earlier index: all that could be found with it can be
/// found now. One that cannot be opened any more finds nothing.
fn has_everything(live: &Path, earlier: &Path, working: &[WorkingFolder<'_>]) -> Result<bool> {
    if plant("earlier-index-goes-before-the-new-one-is-ready") {
        return Ok(true);
    }
    let next = Index::open_personal(live)?;
    if next.reader.commit_number() == 0 {
        return Ok(false);
    }
    let before = match Index::open_personal(earlier) {
        Ok(before) => before,
        Err(error) if matches!(error.kind, Kind::AnotherForm | Kind::Damaged) => {
            return Ok(working.iter().filter(|w| !w.entire_excluded()).all(|w| {
                next.recorded_folder(w.path.as_os_str().as_encoded_bytes())
                    .is_some_and(|folder| folder.complete || !folder.seen)
            }) && next.summary.documents > 0);
        }
        Err(_) => return Ok(false),
    };
    match next.missing_readings_from(&before, working) {
        Ok(missing) => Ok(missing.is_none()),
        // Damage can show only while its files are gone through. A text of a drive that is away
        // may still be found in it.
        Err(error) if error.kind == Kind::Damaged => {
            if plant("damaged-earlier-index-fails-the-run") {
                return Err(error);
            }
            // Where even that can't be told nothing goes.
            let all = next.has_all_of_damaged(&before, working).unwrap_or(false);
            Ok(all || plant("damaged-earlier-index-takes-its-texts-along"))
        }
        Err(_) => Ok(false),
    }
}
