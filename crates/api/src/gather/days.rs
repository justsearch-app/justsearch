//! The day every file is of, so that a list can be sorted and narrowed by the day a person sees
//! on the paper and not only by the day it was last copied. Worked out once for each text
//! under each name, and kept beside the index: it can be thrown away at any time.
use super::{At, Day, Opened, Place, day, iso, mail_day, opened};
use crate::{SearchError, SearchIndex};
use jsr_engine::{OwnTime, OwnTimes, Served, plant};
use jsr_sys::owned;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

/// The first and the last day a file is of, in days since 1970: two only where it holds many mails.
pub type Span = [i32; 2];

/// Kinds a person writes and dates. A program's text says days that are not its own.
const WRITTEN: &[&str] = &[
    "pdf",
    "doc",
    "docx",
    "odt",
    "rtf",
    "pages",
    "ppt",
    "pptx",
    "odp",
    "keynote",
    "text",
    "plain-note",
    "mail",
    "msg",
    "mbox",
    "pst",
];
const MAILS: &[&str] = &["mail", "msg", "mbox", "pst"];
/// Tables and web pages: only the name or a line that says "Date:" counts, never a day among the rest.
const LISTS: &[&str] = &["xls", "xlsx", "ods", "numbers", "html", "mhtml"];

fn number((year, month, day): Day) -> Option<i32> {
    if day == 0 {
        return None;
    }
    i32::try_from(crate::when::days(year.into(), month.into(), day.into())).ok()
}

/// Of `YYYY-MM-DD`.
pub(crate) fn number_of(day: &str) -> Option<i32> {
    iso(day).and_then(number)
}

/// Whether a file of this kind says a day of its own at all, and then whether it is a list.
pub fn list_of_days(kind: &str) -> Option<bool> {
    let list = LISTS.contains(&kind);
    (list || WRITTEN.contains(&kind)).then_some(list)
}

/// The day this one file is of, where it says one without doubt.
fn of(index: &SearchIndex, at: &At, place: &Place) -> Result<Option<Span>, SearchError> {
    let list = list_of_days(&place.kind).unwrap_or(true);
    let Some(one) = opened(index, at, place)? else {
        return Ok(None);
    };
    Ok(one.span(list))
}

impl Opened {
    fn span(&self, list: bool) -> Option<Span> {
        if !self.mails.is_empty() {
            let days = self.mails.iter().filter_map(|mail| mail.date.as_deref());
            let days = days.filter_map(iso).filter_map(number);
            let (first, last) = days.fold((i32::MAX, i32::MIN), |(a, b), n| (a.min(n), b.max(n)));
            return (first <= last).then_some([first, last]);
        }
        let mail = self.head().and_then(|(_, line)| mail_day(line));
        let day = mail.or_else(|| {
            let (text, changed) = (self.seen(), self.item.changed);
            if plant("days-by-a-guess") {
                return day::own_day(&self.name, &text, None, changed).day;
            }
            // Of two days it can mean neither is the one to sort it by.
            match day::dated(&self.name, &text, list, changed)?.days[..] {
                [day] => Some(day),
                _ => None,
            }
        })?;
        number(day).map(|day| [day, day])
    }
}

type Key = [u8; 16];

fn key(served: &Served, path: &[u8]) -> Key {
    let mut hash = Sha256::new();
    hash.update(&served.fingerprint);
    // A scan is held before its pages are read, and a photographed page may be read once more.
    if !plant("days-from-before-the-reading") {
        hash.update(&served.record);
    }
    // The year it was saved in tells a misread day from a real one.
    hash.update((served.mtime / 31_556_952_000_000_000).to_le_bytes());
    hash.update(
        path.rsplit(|b| matches!(b, b'/' | b'\\'))
            .next()
            .unwrap_or(path),
    );
    let mut key = [0; 16];
    key.copy_from_slice(&hash.finalize()[..16]);
    key
}

/// Its name in the data place.
pub const FILE: &str = "days.bin";
const FORM: &[u8; 8] = b"jsrdays1";
/// Of a file that says no day.
const NONE: i32 = i32::MIN;
const ROW: usize = 24;
/// As long as `Days::fill` looks at pictures it asks for so many at once.
const PICTURES: usize = 500;

#[derive(Default)]
pub struct Days {
    known: HashMap<Key, Option<Span>>,
}

impl Days {
    /// Those saved before. A file that isn't one, or of another form, is as good as none: all of it
    /// can be worked out again.
    pub fn read(path: &Path) -> Self {
        let bytes = owned::read(path).unwrap_or_default();
        let Some(rows) = bytes.strip_prefix(FORM).filter(|r| r.len() % ROW == 0) else {
            return Self::default();
        };
        let n = |b: &[u8]| i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let known = rows.as_chunks::<ROW>().0.iter().map(|row| {
            let mut key = Key::default();
            key.copy_from_slice(&row[..16]);
            let span = [n(&row[16..20]), n(&row[20..])];
            (key, (span[0] != NONE).then_some(span))
        });
        Self {
            known: known.collect(),
        }
    }

    /// What is to be saved: only what the index still holds, so the file never grows beyond it.
    pub fn saved(&self, index: &SearchIndex) -> jsr_engine::Result<Vec<u8>> {
        let mut out = FORM.to_vec();
        let mut had = HashSet::new();
        index.index().visit_places(|_, path, place| {
            let Some(served) = place.served else { return };
            let key = key(&served, &path);
            if let Some(span) = self.known.get(&key).filter(|_| had.insert(key)) {
                out.extend(key);
                for n in span.unwrap_or([NONE; 2]) {
                    out.extend(n.to_le_bytes());
                }
            }
        })?;
        Ok(out)
    }

    /// Lets go of what the index no longer holds. Whether there was any.
    pub fn forget(&mut self, index: &SearchIndex) -> jsr_engine::Result<bool> {
        let mut held = HashSet::new();
        index.index().visit_places(|_, path, place| {
            if let Some(served) = place.served {
                held.insert(key(&served, &path));
            }
        })?;
        let before = self.known.len();
        self.known.retain(|key, _| held.contains(key));
        Ok(self.known.len() < before && !plant("days-of-files-gone"))
    }

    /// Looks at every file that was not looked at yet, as long as `go` says so. How many were
    /// looked at, and whether that is all of them.
    pub fn fill(
        &mut self,
        index: &SearchIndex,
        go: impl Fn() -> bool,
    ) -> Result<(usize, bool), SearchError> {
        let (mut new, mut pictures) = (Vec::new(), Vec::new());
        index.index().visit_places(|folder, path, place| {
            let Some(served) = place.served else { return };
            let key = key(&served, &path);
            if self.known.contains_key(&key) {
                return;
            }
            if place.kind == "picture" {
                pictures.push((key, served.record));
            } else if list_of_days(&place.kind).is_some() {
                let kind = place.kind;
                new.push((key, (folder.path.clone(), path), Place { kind, served }));
            }
        })?;
        let mut done = 0;
        for some in pictures.chunks(PICTURES) {
            if !go() {
                return Ok((done, false));
            }
            let (keys, records): (Vec<_>, Vec<_>) = some.iter().cloned().unzip();
            for (key, photo) in keys
                .into_iter()
                .zip(crate::photos::of(index.index(), &records)?)
            {
                let day = photo.day().and_then(|day| i32::try_from(day).ok());
                self.known.insert(key, day.map(|day| [day, day]));
                done += 1;
            }
        }
        for (key, at, place) in new {
            if !go() {
                return Ok((done, false));
            }
            let day = of(index, &at, &place)?;
            self.known.insert(key, day);
            done += 1;
        }
        Ok((done, true))
    }

    /// The moments of all files that say a day, for a person `offset` seconds east of UTC. Noon: an
    /// hour more or less in summer stays in the day.
    pub fn times(&self, index: &SearchIndex, offset: i32) -> Result<OwnTimes, SearchError> {
        // Far east and far west of Greenwich still inside the same day there and in UTC.
        let noon = i128::from((43_200 - offset).clamp(3_600, 82_800)) * 1_000_000_000;
        let noon = |day: i32| i128::from(day) * crate::when::DAY + noon;
        let mut all = OwnTimes::new();
        index.index().visit_places(|folder, path, place| {
            let kind = place.kind;
            if let Some(served) = place.served
                && let Some(Some([first, last])) = self.known.get(&key(&served, &path))
            {
                let place = jsr_engine::place_key(folder.id, &path);
                let own = OwnTime {
                    first: noon(*first),
                    last: noon(*last),
                    alone: MAILS.contains(&kind.as_str()),
                };
                all.insert(place, own);
            }
        })?;
        Ok(all)
    }
}

/// The day such a moment is in, as `YYYY-MM-DD`.
pub fn day_of(time: i128) -> String {
    let day = i64::try_from(time.div_euclid(crate::when::DAY)).unwrap_or(0);
    let (year, month, day) = crate::when::civil(day);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Whether the name of a file says this day, `YYYY-MM-DD`.
pub fn in_name(name: &str, day: &str) -> bool {
    iso(day).is_some_and(|day| day::in_name(name, day))
}
