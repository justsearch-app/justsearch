//! Only a served content fingerprint can collapse rows. Similar text is a
//! separate ranking hint, never a readback identity.
use super::{Pick, separators};
use crate::{Hit, SearchError, SearchIndex, read};
use jsr_engine::{
    Kind, OwnTime, OwnTimes, Place, SearchFilter, SearchOrder, WordList, hex, json::Obj,
    path_fields, plant,
};
use std::collections::{BTreeMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

pub struct CopyLocation {
    pub folder: Vec<u8>,
    pub path: Vec<u8>,
    pub version: String,
    pub kind: String,
    pub seen: bool,
    pub folder_seen: bool,
    pub folder_complete: bool,
    pub outcome: String,
}

impl CopyLocation {
    fn preference(&self, pick: &Pick<'_>, clues: &[&str]) -> Preference {
        (
            path_support(&self.folder, &self.path, clues),
            self.seen && self.folder_seen,
            !matches!(pick, Pick::Name(_)),
        )
    }

    fn json(&self) -> String {
        path_fields(
            path_fields(Obj::new(), "folder", &self.folder),
            "path",
            &self.path,
        )
        .str("version", &self.version)
        .str("kind", &self.kind)
        .bool("seen", self.seen)
        .bool("folder_seen", self.folder_seen)
        .bool("folder_complete", self.folder_complete)
        .str("outcome", &self.outcome)
        .finish()
    }
}

#[derive(Default)]
pub struct FileGroup {
    /// Listing information for the displayed member of an exact-copy group.
    pub representative: Option<CopyLocation>,
    pub copies: Vec<CopyLocation>,
    /// One-based rank in this same result list, independent of the page.
    pub similar_to: Option<usize>,
    /// A picture found by its meaning that its name, folder, place or day finds as well.
    pub named: bool,
    /// It has little to do with the question and stands after all that have more; only with
    /// `Request::apart`.
    pub less: bool,
}

impl FileGroup {
    pub(super) fn describe(&self, mut obj: Obj) -> Obj {
        if let Some(main) = &self.representative {
            let copies = self
                .copies
                .iter()
                .map(CopyLocation::json)
                .collect::<Vec<_>>()
                .join(",");
            obj = obj
                .raw("representative", &main.json())
                .raw("copies", &format!("[{copies}]"));
        }
        if let Some(rank) = self.similar_to {
            obj = obj.int("similar_to", rank as u64);
        }
        obj
    }
}

pub(super) struct Selected<'a> {
    pub(super) pick: Pick<'a>,
    pub(super) group: FileGroup,
    // If grouping already read this place, keep its served mtime with the
    // representative. An ungrouped word hit only loads it for date order.
    served_time: Option<i128>,
}

impl<'a> Selected<'a> {
    pub(super) fn ungrouped(pick: Pick<'a>) -> Self {
        Self {
            pick,
            group: FileGroup::default(),
            served_time: None,
        }
    }
}

type Preference = (usize, bool, bool);

struct Family<'a> {
    selected: Selected<'a>,
    priority: usize,
    preference: Option<Preference>,
    place: Option<Place>,
}

pub(super) fn location<'a>(
    pick: &'a Pick<'_>,
    words: Option<&'a WordList<'_>>,
    scored: &'a [Hit],
) -> Option<(&'a [u8], &'a [u8])> {
    match pick {
        Pick::Name(name) => Some((&name.folder.path, &name.path)),
        Pick::Word(i) => words?.locations().nth(*i),
        Pick::Scored(i) => scored
            .get(*i)
            .map(|h| (h.file.folder_bytes.as_slice(), h.file.path_bytes.as_slice())),
    }
}

/// A file's path as its words count: below the chosen folder, with that
/// folder's own name (`names::chosen_name`).
pub(super) fn full_path(root: &[u8], path: &[u8]) -> String {
    format!(
        "{}/{}",
        crate::names::chosen_name(root),
        separators(&String::from_utf8_lossy(path))
    )
}

// Use folder clues even if the remaining clues occur only in the body.
// A component match is stronger than an incidental substring.
fn path_support(root: &[u8], path: &[u8], clues: &[&str]) -> usize {
    if clues.is_empty() {
        return 0;
    }
    let full = full_path(root, path);
    let file = full.rsplit('/').next().unwrap_or(&full);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    clues
        .iter()
        .map(|&s| {
            if file == s || stem == s {
                3
            } else if full.split('/').any(|part| part == s) {
                2
            } else {
                usize::from(full.contains(s))
            }
        })
        .sum()
}

/// What the question asks of the groups: its clues, and whether it asked
/// for the oldest ("erste rechnung") rather than the newest.
pub(super) struct Asked<'c> {
    pub(super) clues: &'c [&'c str],
    pub(super) oldest: bool,
}

pub(super) fn organize<'a>(
    index: &SearchIndex,
    names: Option<&crate::NameSearch<'_>>,
    picks: Vec<(usize, Pick<'a>)>,
    words: Option<&WordList<'_>>,
    scored: &[Hit],
    asked: Asked<'_>,
    current: &impl Fn() -> bool,
) -> Result<Option<Vec<Selected<'a>>>, SearchError> {
    let Asked { clues, oldest } = asked;
    let mut families: Vec<Family<'a>> = Vec::new();
    let mut by_content = BTreeMap::new();
    // A singleton beyond the similarity window needs only its served
    // time. The name walk already decoded every place in this snapshot.
    // Count short fingerprint prefixes in this result, including repeats.
    // An unknown identity disables the shortcut, never copy detection.
    let mut buckets = Vec::new();
    let mut listing = Vec::new();
    if let Some(names) = names.filter(|_| picks.len() > WINDOW) {
        buckets.resize(1 << 16, 0u8);
        for (_, pick) in &picks {
            if !current() {
                return Ok(None);
            }
            let row =
                location(pick, words, scored).and_then(|(root, path)| names.recorded(root, path));
            let bucket = row.and_then(|r| r.copy_bucket);
            if let Some(key) = bucket {
                let count = &mut buckets[usize::from(key)];
                *count = count.saturating_add(1);
            } else if !matches!(pick, Pick::Name(name) if !name.has_record) {
                listing.clear();
                break;
            }
            listing.push(row);
        }
    }
    for (i, (priority, mut pick)) in picks.into_iter().enumerate() {
        if !current() {
            return Ok(None);
        }
        let missing =
            || jsr_engine::Error::new(Kind::Damaged, "ranked file has no served identity");
        let mut current = None;
        let mut place = None;
        let mut served_time = None;
        if families.len() >= WINDOW
            && let Some(Some(row)) = listing.get(i)
            && row.copy_bucket.and_then(|b| buckets.get(usize::from(b))) == Some(&1)
        {
            served_time = Some(row.changed);
        } else if !matches!(&pick, Pick::Name(name) if !name.has_record) {
            let (root, path) = location(&pick, words, scored).ok_or_else(missing)?;
            let (folder, mut entry) = index.index.ranked_place(root, path)?;
            let served = entry.served.as_mut().ok_or_else(missing)?;
            let fingerprint: [u8; 32] = served
                .fingerprint
                .as_slice()
                .try_into()
                .map_err(|_| missing())?;
            if !served.record.starts_with(&fingerprint) {
                return Err(missing().into());
            }
            served.meaning = None;
            served_time = Some(served.mtime);
            let mut member = CopyLocation {
                folder: root.to_vec(),
                path: path.to_vec(),
                kind: entry.kind.clone(),
                version: read::version_of(&hex(&served.record)),
                seen: entry.seen,
                folder_seen: folder.seen,
                folder_complete: folder.complete,
                outcome: entry.outcome.clone(),
            };
            let at = *by_content.entry(fingerprint).or_insert(families.len());
            if let Some(family) = families.get_mut(at)
                && !(plant("discovery-per-directory") && path.contains(&b'/'))
            {
                let representative = family
                    .selected
                    .group
                    .representative
                    .as_mut()
                    .ok_or_else(missing)?;
                // Path normalization chooses between identical copies. A
                // singleton needs no preference calculation at all.
                let previous = family
                    .preference
                    .unwrap_or_else(|| representative.preference(&family.selected.pick, clues));
                let preference = member.preference(&pick, clues);
                if preference > previous {
                    family.preference = Some(preference);
                    std::mem::swap(&mut pick, &mut family.selected.pick);
                    std::mem::swap(&mut member, representative);
                    family.selected.served_time = served_time;
                    if at < WINDOW {
                        family.place = Some(entry);
                    }
                } else {
                    family.preference = Some(previous);
                }
                family.selected.group.copies.push(member);
                continue;
            }
            current = Some(member);
            if families.len() < WINDOW {
                place = Some(entry);
            }
        }
        families.push(Family {
            selected: Selected {
                pick,
                group: FileGroup {
                    representative: current,
                    ..FileGroup::default()
                },
                served_time,
            },
            priority,
            preference: None,
            place,
        });
    }
    if !diversify(index, &mut families, words, scored, oldest, current)? {
        return Ok(None);
    }
    Ok(Some(
        families
            .into_iter()
            .map(|mut family| {
                // Internally keep the chosen member once; singleton rows never
                // expose copy metadata in the public listing.
                if family.selected.group.copies.is_empty() {
                    family.selected.group.representative = None;
                }
                family.selected
            })
            .collect(),
    ))
}

/// Date is an explicit view of the same selected mixed matches. Look at
/// every retained group before slicing a page; never sort one screenful.
/// On a clipped pool the window labels the limit instead of promising the
/// newest match in the entire library. Keep similarity references attached.
pub(super) fn by_date<'a>(
    index: &SearchIndex,
    items: Vec<Selected<'a>>,
    (words, scored): (Option<&WordList<'_>>, &[Hit]),
    (order, filter): (SearchOrder, &SearchFilter),
) -> Result<Vec<Selected<'a>>, SearchError> {
    let own = filter.own.as_deref();
    let mut dated = Vec::with_capacity(items.len());
    for (old, item) in items.into_iter().enumerate() {
        let changed = match &item.pick {
            Pick::Scored(i) => scored[*i].file.changed,
            Pick::Name(h) => h.changed,
            Pick::Word(_) => match item.served_time {
                Some(time) => time,
                None => {
                    let (root, path) = location(&item.pick, words, scored)
                        .ok_or_else(|| crate::usage("missing sorted match"))?;
                    let (_, p) = index.index.ranked_place(root, path)?;
                    p.served.map_or(p.mtime, |s| s.mtime)
                }
            },
        };
        let said = match own.filter(|_| !plant("newest-by-change-alone")) {
            Some(own) => location(&item.pick, words, scored)
                .map(|at| {
                    own_time(
                        index,
                        (own, filter, changed),
                        at,
                        words,
                        (&item.pick, scored),
                    )
                })
                .transpose()?
                .flatten(),
            None => None,
        };
        dated.push((said.unwrap_or(changed), old, item));
    }
    // What has little to do with the question stays behind the rest: a page holds only the first.
    let less = |item: &Selected<'_>| item.group.less && !plant("less-related-by-days");
    dated.sort_by(|a, b| {
        let near = less(&a.2).cmp(&less(&b.2));
        near.then_with(|| order.compare_times(a.0, b.0))
    });
    let mut order_map = vec![0; dated.len()];
    for (new, (_, old, _)) in dated.iter().enumerate() {
        order_map[*old] = new + 1
    }
    Ok(dated
        .into_iter()
        .map(|(_, _, mut item)| {
            if let Some(r) = item.group.similar_to {
                item.group.similar_to = r.checked_sub(1).and_then(|i| order_map.get(i)).copied();
            }
            item
        })
        .collect())
}

/// When a file is of by its own word: of a mailbox the mail its row shows, for the row is sorted by
/// the day that stands on it.
fn own_time(
    index: &SearchIndex,
    (own, filter, changed): (&OwnTimes, &SearchFilter, i128),
    (root, path): (&[u8], &[u8]),
    words: Option<&WordList<'_>>,
    (pick, scored): (&Pick<'_>, &[Hit]),
) -> Result<Option<i128>, SearchError> {
    let Some(folder) = index.index.recorded_folder(root) else {
        return Ok(None);
    };
    let Some(own) = own.get(&jsr_engine::place_key(folder.id, path)) else {
        return Ok(None);
    };
    let &OwnTime { first, last, .. } = own;
    if first == last || plant("newest-by-the-last-mail") {
        return Ok(Some(filter.stands_by(Some(own), changed)));
    }
    let shown = match (pick, words) {
        (Pick::Scored(i), _) => mail_time(&scored[*i].file, first),
        (Pick::Word(_), Some(words)) => mail_time(&words.cite(root, path)?, first),
        _ => None,
    };
    Ok(Some(shown.unwrap_or(last)))
}

/// The moment of the mail this file was found by. `like`: a moment of the same person's days.
fn mail_time(hit: &jsr_engine::Hit, like: i128) -> Option<i128> {
    let day = hit
        .lines
        .iter()
        .flat_map(|line| &line.sources)
        .find_map(|source| match &source.location {
            jsr_engine::Location::Mail { date, .. } => date.as_deref(),
            _ => None,
        })?;
    let day = crate::gather::days::number_of(day)?;
    Some(i128::from(day) * crate::when::DAY + like.rem_euclid(crate::when::DAY))
}

const WINDOW: usize = 128;
const ANCHORS: usize = 24;
const MAX_RECORD: u64 = 128 * 1024;

struct Evidence {
    triples: HashSet<u64>,
    passages: HashSet<u64>,
}

fn spans(words: &[&str], size: usize) -> HashSet<u64> {
    words
        .windows(size)
        .map(|span| {
            let mut hash = DefaultHasher::new();
            span.hash(&mut hash);
            hash.finish()
        })
        .collect()
}

impl Evidence {
    fn from_text(text: &str) -> Option<Self> {
        let text = text.to_lowercase();
        let words: Vec<_> = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .take(512)
            .collect();
        if words.len() < 8 {
            return None;
        }
        Some(Self {
            triples: spans(&words, 3),
            passages: spans(&words, 16),
        })
    }

    fn related(&self, other: &Self) -> bool {
        if !self.passages.is_disjoint(&other.passages) {
            return true;
        }
        let shared = self.triples.intersection(&other.triples).count();
        shared >= 4 && shared * 3 >= self.triples.len() + other.triples.len()
    }
}

/// The question's words a reading holds in its name or text. Files that
/// differ in them, such as yearly statements when one year is asked for,
/// are not the same evidence for this question however alike they read.
fn held<'w>(
    pick: &Pick<'_>,
    words: Option<&'w WordList<'_>>,
    scored: &[Hit],
) -> Option<Vec<&'w str>> {
    let words = words?;
    let rank = match pick {
        Pick::Word(i) => *i,
        Pick::Scored(i) => {
            let hit = scored.get(*i)?;
            let rank = hit.ranks.words?.checked_sub(1)?;
            // Only the very same place's reading counts.
            let (root, path) = words.locations().nth(rank)?;
            if root != hit.file.folder_bytes || path != hit.file.path_bytes {
                return None;
            }
            rank
        }
        Pick::Name(_) => return None,
    };
    let mut held: Vec<_> = words.matching_words(rank).collect();
    held.sort_unstable();
    Some(held)
}

fn diversify(
    index: &SearchIndex,
    families: &mut [Family<'_>],
    words: Option<&WordList<'_>>,
    scored: &[Hit],
    oldest: bool,
    current: &impl Fn() -> bool,
) -> Result<bool, SearchError> {
    let mut n = families.len().min(if plant("discovery-short-window") {
        64
    } else {
        WINDOW
    });
    if n < 2 || (plant("discovery-ignores-overlap") && n < 100) {
        return Ok(true);
    }
    let mut anchors: Vec<(usize, Evidence, Option<Vec<&str>>)> = Vec::new();
    // Compare against earlier anchors directly. A~B and B~C do not imply A~C.
    for (i, family) in families[..n].iter_mut().enumerate() {
        if !current() {
            return Ok(false);
        }
        let Some(place) = &family.place else {
            continue;
        };
        let Some(sample) = index
            .index
            .comparison_text(place, MAX_RECORD)?
            .as_deref()
            .and_then(Evidence::from_text)
        else {
            continue;
        };
        let asked = if plant("discovery-groups-ignore-asked") {
            None
        } else {
            held(&family.selected.pick, words, scored)
        };
        if let Some((rank, ..)) = anchors.iter().find(|(_, a, held)| {
            a.related(&sample) && (held.is_none() || asked.is_none() || *held == asked)
        }) {
            family.selected.group.similar_to = Some(*rank);
        } else {
            anchors.push((i + 1, sample, asked));
            if anchors.len() >= ANCHORS {
                n = i + 1;
                break;
            }
        }
    }
    // Alternate repeated evidence with fresh results in the same relevance
    // tier. Leave exact names, paths, mixed clues and the first hit in place.
    let mut original: Vec<_> = (1..=n).collect();
    for i in 1..n {
        let Some(anchor) = families[i].selected.group.similar_to else {
            continue;
        };
        let prior = families[i - 1]
            .selected
            .group
            .similar_to
            .unwrap_or(original[i - 1]);
        if families[i].priority != 3 || prior != anchor {
            continue;
        }
        if let Some(j) = (i + 1..n).find(|&j| {
            let f = &families[j];
            f.priority == 3 && f.selected.group.similar_to.is_none()
        }) {
            families[i..=j].rotate_right(1);
            original[i..=j].rotate_right(1);
        }
    }
    for family in &mut families[..n] {
        if let Some(rank) = &mut family.selected.group.similar_to
            && let Some(i) = original.iter().position(|v| v == rank)
        {
            *rank = i + 1;
        }
    }
    if !plant("discovery-versions-by-rank") {
        newest_versions_first(&mut families[..n], words, scored, oldest);
    }
    if !plant("discovery-versions-stand-together") {
        versions_take_one_place(&mut families[..n], words, scored);
    }
    Ok(true)
}

/// Takes out the files that don't stay, keeping each `similar_to` pointing at the same file.
pub(super) fn keep(picks: &mut Vec<Selected<'_>>, stays: &[bool]) {
    let mut kept = 0;
    let places: Vec<Option<usize>> = stays
        .iter()
        .map(|&stays| {
            kept += usize::from(stays);
            stays.then_some(kept)
        })
        .collect();
    let mut at = 0;
    picks.retain_mut(|selected| {
        let similar = &mut selected.group.similar_to;
        if !plant("related-similar-to-shifts") {
            *similar = similar.and_then(|rank| places.get(rank - 1).copied().flatten());
        }
        at += 1;
        places[at - 1].is_some()
    });
}

/// Puts the files that have little to do with the question after the others, each part in its order.
pub(super) fn set_apart(picks: &mut Vec<Selected<'_>>, stays: &[bool]) {
    if plant("less-related-among-the-others") {
        return;
    }
    let first = stays.iter().filter(|&&stays| stays).count();
    let (mut near, mut far) = (0, first);
    let places: Vec<usize> = stays
        .iter()
        .map(|&stays| {
            let place = if stays { &mut near } else { &mut far };
            *place += 1;
            *place
        })
        .collect();
    for (selected, stays) in picks.iter_mut().zip(stays) {
        let similar = &mut selected.group.similar_to;
        *similar = similar.and_then(|rank| places.get(rank - 1).copied());
        selected.group.less = !stays;
    }
    picks.sort_by_key(|selected| selected.group.less);
}

/// How many different papers the older versions of one document follow.
const VERSIONS_BEHIND: usize = 4;

/// Versions of one document take one place: the newest stands at its rank,
/// the older ones after the next few different papers holding every telling
/// word of the question the versions hold. Never hidden; and where only the
/// versions hold those words, they stay together.
fn versions_take_one_place(
    families: &mut [Family<'_>],
    words: Option<&WordList<'_>>,
    scored: &[Hit],
) {
    let telling = |pick: &Pick<'_>| {
        held(pick, words, scored).map(|held| {
            held.into_iter()
                .filter(|word| !crate::kinds::little(word))
                .collect::<Vec<_>>()
        })
    };
    let mut anchor = 0;
    while anchor < families.len() {
        let priority = families[anchor].priority;
        let name = (families[anchor].selected.group.similar_to.is_none() && priority >= 2)
            .then(|| version_name(&families[anchor].selected.pick, words, scored))
            .flatten();
        let asked = telling(&families[anchor].selected.pick);
        let (Some(name), Some(asked)) = (name, asked) else {
            anchor += 1;
            continue;
        };
        let member = |family: &Family<'_>| {
            family.selected.group.similar_to == Some(anchor + 1)
                && family.priority == priority
                && version_name(&family.selected.pick, words, scored).as_ref() == Some(&name)
        };
        let members: Vec<usize> = (anchor + 1..families.len())
            .filter(|&i| member(&families[i]))
            .collect();
        let others: Vec<usize> = (anchor + 1..families.len())
            .filter(|&i| {
                !member(&families[i])
                    && telling(&families[i].selected.pick)
                        .is_some_and(|held| asked.iter().all(|word| held.contains(word)))
            })
            .take(VERSIONS_BEHIND)
            .collect();
        let (Some(&first), Some(&last)) = (members.first(), others.last()) else {
            anchor += 1;
            continue;
        };
        if first > last {
            anchor += 1;
            continue;
        }
        // Between the anchor and the last of those papers, the papers keep
        // their order and the versions follow them.
        let span: Vec<usize> = (anchor + 1..=last).collect();
        let order: Vec<usize> = (0..=anchor)
            .chain(span.iter().copied().filter(|&i| !members.contains(&i)))
            .chain(span.iter().copied().filter(|&i| members.contains(&i)))
            .chain(last + 1..families.len())
            .collect();
        permute(families, &order);
        anchor += 1;
    }
}

/// Puts `families` in `order` (old positions), keeping each `similar_to`
/// pointing at the same family.
fn permute(families: &mut [Family<'_>], order: &[usize]) {
    let mut moved: Vec<Option<Family<'_>>> = families
        .iter_mut()
        .map(|family| {
            Some(std::mem::replace(
                family,
                Family {
                    selected: Selected::ungrouped(Pick::Word(usize::MAX)),
                    priority: 0,
                    preference: None,
                    place: None,
                },
            ))
        })
        .collect();
    for (slot, &from) in order.iter().enumerate() {
        if let Some(mut family) = moved[from].take() {
            if let Some(rank) = &mut family.selected.group.similar_to
                && let Some(at) = order.iter().position(|&o| o + 1 == *rank)
            {
                *rank = at + 1;
            }
            families[slot] = family;
        }
    }
}

/// Versions of one document, alike in text and named alike in one folder
/// ("thesis_v2", "thesis_v7_final_FINAL"), take the places they hold newest
/// first: the one worked on last is the one to open. A version holding
/// another word of the question, such as "v2", is not alike to the others
/// (see `held`), and one found otherwise keeps its place, as do exact names
/// and asked sums or days.
fn newest_versions_first(
    families: &mut [Family<'_>],
    words: Option<&WordList<'_>>,
    scored: &[Hit],
    oldest: bool,
) {
    for anchor in 0..families.len() {
        let priority = families[anchor].priority;
        // Exact names and the asked sum or day keep their places.
        if families[anchor].selected.group.similar_to.is_some() || priority < 2 {
            continue;
        }
        let Some(name) = version_name(&families[anchor].selected.pick, words, scored) else {
            continue;
        };
        let members: Vec<usize> = std::iter::once(anchor)
            .chain((anchor + 1..families.len()).filter(|&i| {
                let family = &families[i];
                family.selected.group.similar_to == Some(anchor + 1)
                    && family.priority == priority
                    && (version_name(&family.selected.pick, words, scored).as_ref() == Some(&name)
                        || plant("discovery-versions-any-name"))
            }))
            .collect();
        if members.len() < 2
            || members
                .iter()
                .any(|&i| families[i].selected.served_time.is_none())
        {
            continue;
        }
        // A date in a version's name, "Lebenslauf_2024", before the day
        // it was last changed: an old version may be copied last.
        let keys: Vec<_> = members
            .iter()
            .map(|&i| {
                let named = (!plant("discovery-versions-by-file-date"))
                    .then(|| location(&families[i].selected.pick, words, scored))
                    .flatten()
                    .and_then(|(_, path)| {
                        let path = String::from_utf8_lossy(path);
                        super::latest::written(path.rsplit('/').next().unwrap_or(&path))
                    });
                (named, families[i].selected.served_time)
            })
            .collect();
        let mut order = members.clone();
        // Asked for the oldest ("erste rechnung"), the oldest first.
        order.sort_by_key(|&i| {
            let at = members.iter().position(|&m| m == i).unwrap_or(0);
            if oldest && !plant("discovery-versions-newest-when-oldest-asked") {
                (Some(keys[at]), None)
            } else {
                (None, Some(std::cmp::Reverse(keys[at])))
            }
        });
        if order == members {
            continue;
        }
        // Move the members into their places, newest first; the first place
        // stays the one the others are alike to.
        let mut moved: Vec<Option<Family<'_>>> = Vec::new();
        for &i in &members {
            let placeholder = Family {
                selected: Selected::ungrouped(Pick::Word(usize::MAX)),
                priority: 0,
                preference: None,
                place: None,
            };
            moved.push(Some(std::mem::replace(&mut families[i], placeholder)));
        }
        for (slot, &from) in members.iter().zip(&order) {
            let at = members.iter().position(|&m| m == from).unwrap_or(0);
            if let Some(mut family) = moved[at].take() {
                family.selected.group.similar_to = (*slot != anchor).then_some(anchor + 1);
                families[*slot] = family;
            }
        }
    }
}

/// A file's name without the marks of its versions, in its folder: numbers,
/// "v2", "final", "copy", "(1)", "neu", "korr".
fn version_name(
    pick: &Pick<'_>,
    words: Option<&WordList<'_>>,
    scored: &[Hit],
) -> Option<(Vec<u8>, String)> {
    const MARKS: &[&str] = &[
        "final",
        "copy",
        "kopie",
        "neu",
        "new",
        "alt",
        "old",
        "korr",
        "korrigiert",
        "latest",
        "rev",
        "version",
        "fassung",
    ];
    let (root, path) = location(pick, words, scored)?;
    let (folder, file) = match path.iter().rposition(|&b| b == b'/') {
        Some(end) => (&path[..end], &path[end + 1..]),
        None => (&path[..0], path),
    };
    let file = String::from_utf8_lossy(file).to_lowercase();
    let stem = file
        .rsplit_once('.')
        .map_or(file.as_str(), |(stem, _)| stem);
    let name: Vec<&str> = stem
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| {
            !part.is_empty()
                && !part.chars().all(|c| c.is_ascii_digit())
                && !(part.starts_with('v')
                    && part.len() > 1
                    && part[1..].chars().all(|c| c.is_ascii_digit()))
                && !MARKS.contains(part)
        })
        .collect();
    if name.is_empty() {
        return None;
    }
    let mut place = root.to_vec();
    place.push(b'/');
    place.extend_from_slice(folder);
    Some((place, name.join(" ")))
}
