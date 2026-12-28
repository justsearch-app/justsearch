use super::{CitationQuery, Hit, Index, MailDays, Result, Within, damage, model, run, word_error};
use super::{
    best_mail::{BestMail, Found},
    mail_days::Asked,
};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, VecDeque},
    io,
    sync::Arc,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum SearchOrder {
    #[default]
    Relevance,
    Newest,
    Oldest,
}

impl SearchOrder {
    pub fn compare_times(self, a: i128, b: i128) -> Ordering {
        match self {
            Self::Relevance => Ordering::Equal,
            Self::Newest => b.cmp(&a),
            Self::Oldest => a.cmp(&b),
        }
    }

    /// The same as a key to sort by, where a moment costs more than a look.
    pub fn key(self, time: i128) -> i128 {
        match self {
            Self::Relevance => 0,
            Self::Newest => time.saturating_neg(),
            Self::Oldest => time,
        }
    }
}

/// The first and the last moment a file is of by its own word, in nanoseconds since 1970. Two only
/// where it holds many mails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnTime {
    pub first: i128,
    pub last: i128,
    /// Of mails: when one was sent is all that counts, for the file only says when it was fetched.
    pub alone: bool,
}

/// Those of all files that say one, by the key of their place.
pub type OwnTimes = HashMap<Vec<u8>, OwnTime>;

/// A path identifies a recorded folder and a slash-separated prefix inside it.
#[derive(Default)]
pub struct SearchFilter {
    pub path: Option<(u64, Vec<u8>)>,
    pub kinds: BTreeSet<String>,
    pub without: Option<ExcludedWord>,
    pub without_folder: Option<super::excluded_dir::ExcludedFolder>,
    /// Only these files, chosen one by one.
    pub only: Option<Arc<super::chosen::Chosen>>,
    pub changed_from: Option<i128>,
    pub changed_to: Option<i128>,
    /// Beside the moment a file was changed, those it is of by its own word.
    pub own: Option<Arc<OwnTimes>>,
    /// With a date order, files holding every asked word in their text come
    /// first, each part in date order (see `WordList::leading`).
    pub all_first: Option<WordGroups>,
}

/// The asked words, each with the other spellings searched for it. Empty,
/// every searched word stands for itself.
#[derive(Default, Clone)]
pub struct WordGroups {
    pub asked: Vec<String>,
    pub alike: Vec<(String, String)>,
}

impl WordGroups {
    /// For each asked word, the searched words standing for it.
    fn masks(&self, words: &[String]) -> Vec<u32> {
        if self.asked.is_empty() {
            return (0..words.len().min(32)).map(|i| 1 << i).collect();
        }
        self.asked
            .iter()
            .map(|word| {
                words.iter().enumerate().fold(0, |mask, (i, w)| {
                    let stands = w == word || self.alike.iter().any(|(a, o)| a == word && o == w);
                    mask | (u32::from(stands) << i)
                })
            })
            .filter(|&mask| mask != 0)
            .collect()
    }
}

/// An explicit whole-word absence constraint. The live posting set uses the
/// same word normalization as positive body and name matches, never a guess.
pub struct ExcludedWord {
    token: String,
    places: BTreeSet<Vec<u8>>,
}
impl ExcludedWord {
    pub fn excludes(&self, root: u64, path: &[u8]) -> bool {
        self.places.contains(&model::place_key(root, path)) || self.in_name(path)
    }
    fn in_name(&self, path: &[u8]) -> bool {
        if crate::plant("exclusion-ignores-filename") {
            return false;
        }
        let name = path.rsplit(|c| *c == b'/').next().unwrap_or(path);
        let mut matched = false;
        jsr_tokenize::for_each(&String::from_utf8_lossy(name), |w, _| {
            matched |= w == self.token
        });
        matched
    }
}
impl Index {
    pub fn excluded_word(&self, text: &str) -> Result<ExcludedWord> {
        let text = text.trim();
        if text.len() > 128 {
            return Err(crate::usage("Enter one whole word to leave out."));
        }
        let mut words = Vec::new();
        jsr_tokenize::for_each_spanned(text, |w, _, span| {
            words.push((w.to_owned(), span));
        });
        let [(token, span)] = words.as_slice() else {
            return Err(crate::usage("Enter one whole word to leave out."));
        };
        if span.start != 0 || span.end != text.len() {
            return Err(crate::usage("Enter one whole word to leave out."));
        }
        let places = self.with_words(token, |views, q, _, totals| {
            let mut found = BTreeSet::new();
            jsr_wordindex::each_match(views, &q.words, totals, |h| {
                let key = model::identity_key(&h.identity).map_err(io::Error::other)?;
                found.insert(key);
                Ok(())
            })
            .map_err(word_error)?;
            Ok(found)
        })?;
        Ok(ExcludedWord {
            token: token.to_owned(),
            places,
        })
    }
}

pub struct SearchScope {
    pub allowed: Option<BTreeSet<Vec<u8>>>,
    pub passages: u64,
    /// Vector-bearing places in a restricted scope. An unrestricted scope uses the index count.
    pub vectors: Option<usize>,
    pub quoted: bool,
    /// Of a mailbox only the mails of these days are asked for.
    pub mails: Option<MailDays>,
    /// The recorded spelling of the limit's path, where a place carries it. Windows
    /// admits another one, and a list beside the ranked ones compares stored bytes.
    pub path: Option<Vec<u8>>,
}

type Times = BTreeMap<Vec<u8>, i128>;

impl SearchScope {
    pub fn within(&self) -> Within<'_> {
        Within {
            allowed: self.allowed.as_ref(),
            mails: self.mails.as_ref(),
        }
    }
}

impl SearchFilter {
    /// Whether the file lies in the days asked for: by the moment it was changed or by the days it
    /// says itself. Either is enough, so that nobody misses the file they saved yesterday because
    /// it is a letter of last year. A mail counts only by the day it was sent.
    pub fn in_time(&self, changed: i128, key: impl FnOnce() -> Vec<u8>) -> bool {
        let (from, to) = (self.changed_from, self.changed_to);
        if from.is_none() && to.is_none() {
            return true;
        }
        let within = |first: i128, last: i128| {
            from.is_none_or(|from| last >= from) && to.is_none_or(|to| first <= to)
        };
        let own = || {
            let own = self.own.as_ref()?;
            own.get(&key())
                .filter(|_| !crate::plant("days-filter-by-change-alone"))
        };
        match own() {
            Some(own) => {
                within(own.first, own.last)
                    || (!own.alone || crate::plant("days-filter-by-the-fetched-mail"))
                        && within(changed, changed)
            }
            None => within(changed, changed),
        }
    }

    /// The moment a file stands by in a list by days: its own day, or the one it was changed where that
    /// is what brings it into the days asked for. A mail is there by its own day alone.
    pub fn stands_by(&self, own: Option<&OwnTime>, changed: i128) -> i128 {
        let asked = |own: &&OwnTime| {
            own.alone
                || self.changed_from.is_none_or(|from| own.last >= from)
                    && self.changed_to.is_none_or(|to| own.last <= to)
                || crate::plant("newest-by-a-day-not-asked-for")
        };
        own.filter(asked).map_or(changed, |own| own.last)
    }

    pub fn is_empty(&self) -> bool {
        self.path.is_none()
            && self.without.is_none()
            && self.without_folder.is_none()
            && self.only.is_none()
            && self.kinds.is_empty()
            && self.changed_from.is_none()
            && self.changed_to.is_none()
    }
}

// Only the relative names may change case. Folder IDs and the keys used by
// the rankers are binary identities, not part of the name supplied by the user.
enum PathLimit<'a> {
    Exact {
        prefix: Vec<u8>,
        root: bool,
    },
    Alternate {
        folder: Vec<u8>,
        path: &'a [u8],
        spelling: Option<Vec<u8>>,
    },
}

impl<'a> PathLimit<'a> {
    fn new(index: &Index, id: u64, path: &'a [u8]) -> Result<Self> {
        if cfg!(windows) && !path.is_empty() {
            return Self::windows(&index.reader, id, path, jsr_sys::names_equal);
        }
        Ok(Self::Exact {
            prefix: model::place_key(id, path),
            root: path.is_empty(),
        })
    }

    fn windows(
        reader: &jsr_store::Reader,
        id: u64,
        path: &'a [u8],
        same: fn(&[u8], &[u8]) -> bool,
    ) -> Result<Self> {
        // A file and all its descendants (separator 0) sort before prefix + 1.
        let exists = |prefix: &[u8]| -> Result<bool> {
            // The typed spelling may be longer in bytes than the stored one.
            if prefix.len() >= reader.max_item_bytes() {
                return Ok(false);
            }
            if prefix.len() + 1 == reader.max_item_bytes() {
                return Ok(reader.get(prefix)?.is_some());
            }
            let mut end = prefix.to_vec();
            end.push(1);
            Ok(!reader.range(Some(prefix), Some(&end), 1)?.is_empty())
        };
        let prefix = model::place_key(id, path);
        if exists(&prefix)? {
            return Ok(Self::Exact {
                prefix,
                root: false,
            });
        }
        // Resolve parents first. A missing leaf must never choose between
        // differently spelled directories or override an exact ancestor.
        let mut folder = model::place_prefix(id);
        if !path.contains(&b'/') || crate::plant("search-path-lets-leaf-choose") {
            return Ok(Self::Alternate {
                folder,
                path,
                spelling: None,
            });
        }
        let mut names = path.split(|&b| b == b'/').peekable();
        while let Some(name) = names.next() {
            let start = folder.len();
            folder.extend_from_slice(name);
            if !exists(&folder)? {
                folder.truncate(start);
                if names.peek().is_none() {
                    return Ok(Self::Alternate {
                        folder,
                        path: name,
                        spelling: None,
                    });
                }
                let mut page = run::Page::codes(folder.clone(), model::end(&folder));
                let mut limit = Self::Alternate {
                    folder,
                    path: name,
                    spelling: None,
                };
                while let Some((key, _)) = page.next(reader)? {
                    limit.includes(&key, 0, same)?;
                }
                let Self::Alternate {
                    folder: parent,
                    spelling: Some(found),
                    ..
                } = limit
                else {
                    // The original full prefix was already proved absent.
                    return Ok(Self::Exact {
                        prefix,
                        root: false,
                    });
                };
                folder = parent;
                folder.extend(found);
            }
            if names.peek().is_some() {
                if folder.len() + 1 >= reader.max_item_bytes() {
                    return Ok(Self::Exact {
                        prefix,
                        root: false,
                    });
                }
                folder.push(0);
            }
        }
        Ok(Self::Exact {
            prefix: folder,
            root: false,
        })
    }

    /// The path as its places store it, once every candidate has been compared.
    fn recorded(&self) -> Result<Option<Vec<u8>>> {
        match self {
            Self::Exact { root: true, .. } | Self::Alternate { spelling: None, .. } => Ok(None),
            Self::Exact { prefix, .. } => model::path_bytes(prefix).map(Some),
            Self::Alternate {
                folder,
                path,
                spelling: Some(_),
            } if crate::plant("search-path-keeps-typed-name") => {
                model::path_bytes(&[folder.as_slice(), path].concat()).map(Some)
            }
            Self::Alternate {
                folder,
                spelling: Some(found),
                ..
            } => model::path_bytes(&[folder.as_slice(), found].concat()).map(Some),
        }
    }

    fn includes(
        &mut self,
        key: &[u8],
        separator: u8,
        same: fn(&[u8], &[u8]) -> bool,
    ) -> Result<bool> {
        match self {
            Self::Exact { prefix, root } => Ok(key
                .strip_prefix(prefix.as_slice())
                .is_some_and(|rest| *root || rest.is_empty() || rest[0] == separator)),
            Self::Alternate {
                folder,
                path,
                spelling,
            } => {
                let Some(relative) = key.strip_prefix(folder.as_slice()) else {
                    return Ok(false);
                };
                let mut names = relative.split(|&b| b == separator);
                let mut end = 0;
                for (i, wanted) in path.split(|&b| b == b'/').enumerate() {
                    let Some(name) = names.next().filter(|name| same(name, wanted)) else {
                        return Ok(false);
                    };
                    end += usize::from(i != 0) + name.len();
                }
                // Compare actual stored bytes, not the length of the typed name.
                let found = &relative[..end];
                if let Some(previous) = spelling {
                    if previous != found && !crate::plant("search-path-combines-spellings") {
                        return Err(crate::usage(
                            "ambiguous path; use its exact recorded spelling",
                        ));
                    }
                } else {
                    *spelling = Some(found.to_vec());
                }
                Ok(true)
            }
        }
    }
}

// Scores this close, from the same counts, differ only by file length.
const NEARLY_EQUAL: f64 = 0.95;

struct Match<'a> {
    key: Vec<u8>,
    path: Vec<u8>,
    folder: &'a [u8],
    score: f64,
    time: i128,
    order: SearchOrder,
    // At most 32 distinct words survive query parsing, in posting order.
    body_bits: u32,
    // The same words found in the name or the body.
    any_bits: u32,
    // How often each word occurs in each field, folded together.
    evidence: u64,
    vocabulary: usize,
    // With `SearchFilter::all_first`, the file lacks an asked word in its text.
    lacks: bool,
}

impl PartialEq for Match<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Match<'_> {}
impl PartialOrd for Match<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Match<'_> {
    fn by_path(&self, other: &Self) -> Ordering {
        self.path
            .cmp(&other.path)
            .then_with(|| self.folder.cmp(other.folder))
    }

    fn by_relevance(&self, other: &Self) -> Ordering {
        other
            .score
            .total_cmp(&self.score)
            .then_with(|| self.by_path(other))
    }
}
impl Ord for Match<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.order == SearchOrder::Relevance {
            self.by_relevance(other)
        } else {
            self.lacks
                .cmp(&other.lacks)
                .then_with(|| self.order.compare_times(self.time, other.time))
                .then_with(|| self.by_path(other))
        }
    }
}

/// The order `WordList::alike_first` gives rows with these (typed, all)
/// counts: in turn, a row holding more with its alikes goes before the first
/// row placed so far that holds fewer than it, any other row after them all.
/// A list linked by index keeps, for each count, that first row, so each row
/// takes a step per count rather than one per row placed.
fn alike_order(covers: &[(usize, usize)]) -> Vec<usize> {
    const END: usize = usize::MAX;
    let most = covers.iter().map(|&(_, all)| all).max().unwrap_or(0);
    // first[c]: the first row placed so far that holds fewer than c words.
    let mut first = vec![END; most + 2];
    let mut next = vec![END; covers.len()];
    let mut prev = vec![END; covers.len()];
    let (mut head, mut tail) = (END, END);
    for (i, &(typed, all)) in covers.iter().enumerate() {
        let before = if all > typed { first[all] } else { END };
        if before == END {
            prev[i] = tail;
            if tail == END {
                head = i;
            } else {
                next[tail] = i;
            }
            tail = i;
        } else {
            next[i] = before;
            prev[i] = prev[before];
            if prev[before] == END {
                head = i;
            } else {
                next[prev[before]] = i;
            }
            prev[before] = i;
        }
        // Rows before `before` hold at least `all`, so only counts whose
        // first row was `before` (or none) can now start at this row.
        for start in first.iter_mut().skip(all + 1) {
            if *start == before {
                *start = i;
            }
        }
    }
    let mut order = Vec::with_capacity(covers.len());
    while head != END {
        order.push(head);
        head = next[head];
    }
    order
}

/// A bounded set of ranked identities and the exact number of matches. Citations are
/// read only for the portion selected by the caller.
pub struct WordList<'a> {
    index: &'a Index,
    rows: Vec<Match<'a>>,
    query: CitationQuery,
    // Once per ranking, not once per file. Whole and prefix rankings can
    // have different term orders even when a file occurs in both.
    body_vocabularies: Vec<Vec<String>>,
    // Across every matching place inside the filter, before the heap limit.
    body_union: u32,
    pub all_in_body: usize,
    /// With `SearchFilter::all_first`: how many files hold every asked word
    /// in their text, and so come first.
    pub leading: Option<usize>,
    relevance_ranks: Option<Vec<usize>>,
    pub cut: bool,
    pub count: usize,
    /// A hit given back (`give_back`) with its file's key and score: `hits` gives it
    /// again rather than cite the file anew, as the question is unchanged.
    given_back: std::cell::RefCell<Option<(Vec<u8>, u64, Hit)>>,
}

impl<'a> WordList<'a> {
    /// The interactive word-start list is a superset of the normal relevance
    /// list on the same snapshot. Preserve the exact list's original order,
    /// then append distinct extra matches; citation words come from the superset.
    /// A file of the exact list holds the longer words the superset found in
    /// it too ("Zahnarztpraxis" for "mail zahnarzt"), at its own place.
    pub fn whole_matches_first(mut self, mut whole: Self, keep: usize) -> Result<Self> {
        if !std::ptr::eq(self.index, whole.index)
            || self.relevance_ranks.is_some()
            || whole.relevance_ranks.is_some()
            || self.count < whole.count
        {
            return Err(crate::usage("incompatible word-start rankings"));
        }
        let wider: BTreeMap<&[u8], (u32, u32, usize)> =
            if crate::plant("starts-rows-keep-typed-words") {
                BTreeMap::new()
            } else {
                self.rows
                    .iter()
                    .map(|row| {
                        (
                            row.key.as_slice(),
                            (row.body_bits, row.any_bits, row.vocabulary),
                        )
                    })
                    .collect()
            };
        let offset = self.body_vocabularies.len();
        self.body_vocabularies.append(&mut whole.body_vocabularies);
        for row in &mut whole.rows {
            if let Some(&(body, any, vocabulary)) = wider.get(row.key.as_slice()) {
                (row.body_bits, row.any_bits, row.vocabulary) = (body, any, vocabulary);
            } else {
                row.vocabulary += offset;
            }
        }
        let mut seen = BTreeSet::new();
        self.rows = whole
            .rows
            .into_iter()
            .chain(self.rows)
            .filter(|row| seen.insert(row.key.clone()))
            .take(keep)
            .collect();
        self.cut |= whole.cut;
        Ok(self)
    }

    /// `self` ranks the question with other spellings of typed words added,
    /// `whole` the question as typed; `below` pairs each typed word with an
    /// other spelling. Keep `whole`'s order. A file only the other spellings
    /// found comes after every file that holds one of its typed words as
    /// typed and matches as many words of the question; among the rest it
    /// takes its place by score, and ties keep `whole` first. A file `whole`
    /// holds keeps its place there and shows the other spellings it holds.
    ///
    /// `foreign` names the other spellings that are words of the other
    /// language. A file found through one does not count a year, number or
    /// month it holds (see `other_language::dating`) against one holding the
    /// typed word.
    pub fn below_typed(
        mut self,
        mut whole: Self,
        below: &[(String, String)],
        foreign: &[String],
        keep: usize,
    ) -> Result<Self> {
        if !std::ptr::eq(self.index, whole.index)
            || self.relevance_ranks.is_some()
            || whole.relevance_ranks.is_some()
            || self.count < whole.count
        {
            return Err(crate::usage("incompatible spelling rankings"));
        }
        let offset = self.body_vocabularies.len();
        self.body_vocabularies.append(&mut whole.body_vocabularies);
        let vocabularies = &self.body_vocabularies;
        // The question's words a file holds, an other spelling standing for its typed word.
        let typed = |row: &Match<'_>| -> BTreeSet<&str> {
            vocabularies[row.vocabulary]
                .iter()
                .enumerate()
                .filter(|(i, _)| row.any_bits & (1 << i) != 0)
                .map(|(_, w)| {
                    below
                        .iter()
                        .find(|(_, other)| other == w)
                        .map_or(w.as_str(), |(word, _)| word.as_str())
                })
                .collect()
        };
        let literal = |row: &Match<'_>| -> BTreeSet<&str> {
            vocabularies[row.vocabulary]
                .iter()
                .enumerate()
                .filter(|(i, _)| row.any_bits & (1 << i) != 0)
                .map(|(_, w)| w.as_str())
                .collect()
        };
        let held: BTreeSet<Vec<u8>> = whole.rows.iter().map(|row| row.key.clone()).collect();
        // A file holding as typed only some words, and others only in an
        // other spelling, keeps its place but shows all it holds.
        let mut wider = BTreeMap::new();
        let mut extra = Vec::new();
        for row in std::mem::take(&mut self.rows) {
            if !held.contains(&row.key) {
                extra.push(row);
            } else if !crate::plant("spelling-counts-only-typed") {
                wider.insert(row.key.clone(), row);
            }
        }
        let first: Vec<Match<'a>> = whole
            .rows
            .into_iter()
            .map(|mut row| {
                row.vocabulary += offset;
                match wider.remove(&row.key) {
                    Some(more) if typed(&more).len() > literal(&row).len() => Match {
                        score: row.score,
                        ..more
                    },
                    _ => row,
                }
            })
            .collect();
        let first_words: Vec<BTreeSet<&str>> = first.iter().map(&literal).collect();
        // Where each new file goes: before the file of `first` at that place.
        let mut placed: Vec<(usize, Match<'a>)> = Vec::new();
        for row in extra {
            let mut words = typed(&row);
            let abroad = literal(&row).iter().any(|w| foreign.iter().any(|f| f == w));
            if abroad && !crate::plant("other-language-counts-dates") {
                words.retain(|w| !super::other_language::dating(w));
            }
            let through: Vec<&str> = literal(&row)
                .into_iter()
                .filter_map(|w| below.iter().find(|(_, o)| o == w).map(|(t, _)| t.as_str()))
                .collect();
            let after = if crate::plant("spelling-above-typed") {
                0
            } else {
                first_words
                    .iter()
                    .rposition(|has| {
                        let held = if abroad {
                            has.iter()
                                .filter(|w| !super::other_language::dating(w))
                                .count()
                        } else {
                            has.len()
                        };
                        held >= words.len() && through.iter().any(|t| has.contains(t))
                    })
                    .map_or(0, |i| i + 1)
            };
            let at = (after..first.len())
                .find(|&j| first[j].score < row.score)
                .unwrap_or(first.len());
            placed.push((at, row));
        }
        placed.sort_by_key(|(at, _)| *at);
        let mut placed = placed.into_iter().peekable();
        let mut rows = Vec::with_capacity(keep);
        for (j, row) in first.into_iter().enumerate() {
            while let Some((_, new)) = placed.next_if(|(at, _)| *at == j) {
                rows.push(new);
            }
            rows.push(row);
        }
        rows.extend(placed.map(|(_, row)| row));
        rows.truncate(keep);
        self.rows = rows;
        self.cut |= whole.cut;
        Ok(self)
    }

    /// Cite in each file the line holding the largest of the kind of answer
    /// the question asks for, as `value` reads a line (`CitationQuery::answer`).
    pub fn answering(mut self, value: fn(&str) -> Option<u64>) -> Self {
        self.query.answer = Some(value);
        self.given_back = Default::default();
        self
    }

    /// `alike` pairs each of the `asked` words with an other spelling, form or
    /// correction searched for it. An asked word naming a kind of file
    /// ("pdf", "fotos", "spreadsheet", see `kind_words`) is held by every file
    /// of that kind. A file that holds more of the asked words once those
    /// count comes before every file above it that holds fewer; among files
    /// holding as many, the order stays, so the typed spelling keeps its lead.
    /// A file holding an asked word only through a word of the other
    /// language (`foreign`) does not count the years, numbers and months it
    /// holds, so it never passes one holding the typed word for those.
    pub fn alike_first(
        mut self,
        asked: &[String],
        alike: &[(String, String)],
        foreign: &[String],
    ) -> Self {
        let alike = if crate::plant("spelling-counts-only-typed") {
            &[][..]
        } else {
            alike
        };
        let kinds: Vec<(u64, &String)> = asked
            .iter()
            .enumerate()
            .filter(|(_, word)| crate::kind_words::is_kind_word(word))
            .map(|(i, word)| (1u64 << i.min(63), word))
            .collect();
        if alike.is_empty() && kinds.is_empty() || self.relevance_ranks.is_some() {
            return self;
        }
        // For each searched word of each ranking, the asked words it is as
        // typed, and those it stands for: worked out once, not per file.
        let index = |word: &String| asked.iter().position(|w| w == word);
        let dating = asked
            .iter()
            .enumerate()
            .filter(|(_, word)| super::other_language::dating(word))
            .fold(0u64, |mask, (i, _)| mask | 1 << i.min(63));
        let masks: Vec<Vec<(u64, u64, bool)>> = self
            .body_vocabularies
            .iter()
            .map(|words| {
                words
                    .iter()
                    .map(|word| {
                        let typed = index(word).map_or(0, |i| 1u64 << i.min(63));
                        let all = alike
                            .iter()
                            .filter(|(_, o)| o == word)
                            .filter_map(|(w, _)| index(w))
                            .fold(typed, |mask, i| mask | 1 << i.min(63));
                        let abroad = typed == 0 && foreign.contains(word);
                        (typed, all, abroad)
                    })
                    .collect()
            })
            .collect();
        // The asked kind words a file holds by its kind. A file's kind
        // follows from its name as the place recorded it (`run::kind`); a
        // note without a suffix is not told from other unread kinds here.
        let by_kind = |row: &Match<'_>| -> u64 {
            if kinds.is_empty() {
                return 0;
            }
            let mut kind = crate::run::kind(&row.path, u64::MAX);
            // A file without an extension is told by its first bytes (a Thunderbird folder
            // is a mailbox): the kind its place recorded, read only for such a file.
            if kind == "unread-kind"
                && !crate::plant("kind-word-by-name-only")
                && let Ok(Some(bytes)) = self.index.reader.get(&row.key)
                && let Ok(place) = crate::Place::decode(&bytes)
            {
                kind = place.kind;
            }
            kinds
                .iter()
                .filter(|(_, word)| crate::kind_words::holds(word, &kind))
                .fold(0, |mask, (bit, _)| mask | bit)
        };
        // How many asked words a file holds as typed, and with their alikes.
        let cover = |row: &Match<'_>| {
            let (mut typed, all, abroad) = masks[row.vocabulary]
                .iter()
                .enumerate()
                .filter(|(i, _)| row.any_bits & (1 << i) != 0)
                .fold((0, 0, false), |(t, a, f), (_, (typed, all, abroad))| {
                    (t | typed, a | all, f | abroad)
                });
            let mut all = all | by_kind(row);
            if abroad && !crate::plant("other-language-counts-dates") {
                typed &= !dating;
                all &= !dating;
            }
            (typed.count_ones() as usize, all.count_ones() as usize)
        };
        let covers: Vec<(usize, usize)> = self.rows.iter().map(cover).collect();
        let mut rows: Vec<Option<Match<'a>>> = std::mem::take(&mut self.rows)
            .into_iter()
            .map(Some)
            .collect();
        self.rows = alike_order(&covers)
            .into_iter()
            .filter_map(|i| rows[i].take())
            .collect();
        self
    }

    /// Add the files of another ranking of the same snapshot that this one
    /// lacks, after all of its own, in their order there. The count grows by
    /// those added.
    pub fn append_missing(mut self, mut more: Self) -> Result<Self> {
        if !std::ptr::eq(self.index, more.index)
            || self.relevance_ranks.is_some()
            || more.relevance_ranks.is_some()
        {
            return Err(crate::usage("incompatible rankings"));
        }
        let offset = self.body_vocabularies.len();
        self.body_vocabularies.append(&mut more.body_vocabularies);
        let held: BTreeSet<Vec<u8>> = self.rows.iter().map(|row| row.key.clone()).collect();
        for mut row in more.rows {
            if !held.contains(&row.key) {
                row.vocabulary += offset;
                self.count += 1;
                self.rows.push(row);
            }
        }
        self.cut |= more.cut;
        Ok(self)
    }

    /// Move the files for which `first` holds before the others, each
    /// group in its own order.
    pub fn lift(&mut self, first: impl Fn(&[u8], &[u8]) -> bool) {
        let (mut lifted, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.rows)
            .into_iter()
            .partition(|row| first(row.folder, &row.path));
        lifted.extend(rest);
        self.rows = lifted;
    }

    /// The place of one retained file, to limit another ranking to it.
    pub fn place_key(&self, rank: usize) -> &[u8] {
        &self.rows[rank].key
    }

    /// Distinct indexed query terms and whether each occurs in the body
    /// of any word hit, including those outside the requested page.
    pub fn body_terms(&self) -> impl ExactSizeIterator<Item = (&str, bool)> {
        self.query
            .words
            .words
            .iter()
            .enumerate()
            .map(|(i, word)| (word.as_str(), self.body_union & (1 << i) != 0))
    }

    /// Complete query tokens actually witnessed in this file's indexed body.
    /// No name-only match, text snippet or original-file read is used as proof.
    pub fn matching_body_words(&self, rank: usize) -> impl Iterator<Item = &str> + Clone {
        let row = &self.rows[rank];
        self.body_vocabularies[row.vocabulary]
            .iter()
            .enumerate()
            .filter_map(move |(i, word)| (row.body_bits & (1 << i) != 0).then_some(word.as_str()))
    }

    /// Complete query tokens found in this file's indexed name or body.
    pub fn matching_words(&self, rank: usize) -> impl Iterator<Item = &str> + Clone {
        let row = &self.rows[rank];
        self.body_vocabularies[row.vocabulary]
            .iter()
            .enumerate()
            .filter_map(move |(i, word)| (row.any_bits & (1 << i) != 0).then_some(word.as_str()))
    }

    pub(super) fn cited_places(&self) -> impl Iterator<Item = Result<(&[u8], Hit)>> {
        let compiled = self.query.compile();
        self.rows.iter().map(move |row| {
            let hit = self.index.hit(&row.key, row.score, None, Some(&compiled))?;
            Ok((row.key.as_slice(), hit))
        })
    }

    /// Rank order of the first `first` files, except that files holding each
    /// word as often in each field, with scores apart only by their length,
    /// come newest first. Ties in time keep their rank order.
    pub fn newest_among_equals(&self, first: usize) -> Result<Vec<usize>> {
        let first = first.min(self.rows.len());
        let mut order: Vec<usize> = (0..first).collect();
        let mut start = 0;
        while start < first {
            let lead = &self.rows[start];
            let end = (start + 1..first)
                .find(|&i| {
                    let row = &self.rows[i];
                    row.vocabulary != lead.vocabulary
                        || row.evidence != lead.evidence
                        || row.score < lead.score * NEARLY_EQUAL
                })
                .unwrap_or(first);
            if end - start > 1 {
                let mut times = Vec::with_capacity(end - start);
                for i in start..end {
                    let bytes = self
                        .index
                        .reader
                        .get(&self.rows[i].key)?
                        .ok_or_else(|| damage("live hit has no place"))?;
                    let served = crate::Place::decode(&bytes)?.served;
                    times.push(served.map_or(i128::MIN, |served| served.mtime));
                }
                order[start..end].sort_by_key(|&i| std::cmp::Reverse(times[i - start]));
            }
            start = end;
        }
        Ok(order)
    }

    /// Test the served text of one retained file without citing it. None for
    /// a file with no readable text.
    pub fn served_text<T: Default>(
        &self,
        rank: usize,
        test: impl FnOnce(&str) -> T,
    ) -> Result<Option<T>> {
        let row = &self.rows[rank];
        let bytes = self
            .index
            .reader
            .get(&row.key)?
            .ok_or_else(|| damage("live hit has no place"))?;
        let place = crate::Place::decode(&bytes)?;
        self.index.read_served_text(&place, |text, _| test(text))
    }

    /// The kind of one retained file, read from its path.
    pub fn kind(&self, rank: usize) -> String {
        crate::run::kind(&self.rows[rank].path, u64::MAX)
    }

    /// When the served file of one retained file was last changed
    /// (nanoseconds since 1970).
    pub fn served_time(&self, rank: usize) -> Result<Option<i128>> {
        let bytes = self
            .index
            .reader
            .get(&self.rows[rank].key)?
            .ok_or_else(|| damage("live hit has no place"))?;
        Ok(crate::Place::decode(&bytes)?
            .served
            .map(|served| served.mtime))
    }

    /// Retained candidates in rank order, before fetching any stored texts.
    pub fn locations(&self) -> impl Iterator<Item = (&[u8], &[u8])> {
        self.rows
            .iter()
            .map(|row| (row.folder, row.path.as_slice()))
    }

    /// One recorded file cited for this question though the words did not rank it: a
    /// mailbox listed for the day a question names, quoting the mail of that day.
    pub fn cite(&self, root: &[u8], path: &[u8]) -> Result<Hit> {
        let folder = self
            .index
            .recorded_folder(root)
            .ok_or_else(|| damage("cited folder missing"))?;
        let key = model::place_key(folder.id, path);
        self.index.hit(&key, 0.0, None, Some(&self.query.compile()))
    }

    pub fn hits(&self, from: usize, n: usize) -> Result<Vec<(Hit, usize)>> {
        if n == 0 || from >= self.rows.len() {
            return Ok(Vec::new());
        }
        let compiled = self.query.compile();
        self.rows
            .iter()
            .enumerate()
            .skip(from)
            .take(n)
            .map(|(i, row)| {
                let rank = self
                    .relevance_ranks
                    .as_ref()
                    .map_or(i + 1, |ranks| ranks[i]);
                let mut given = self.given_back.borrow_mut();
                let hit = match given.take() {
                    Some((key, score, hit))
                        if (key == row.key && score == row.score.to_bits())
                            || crate::plant("given-back-hit-for-any-file") =>
                    {
                        hit
                    }
                    other => {
                        *given = other;
                        self.index.hit(&row.key, row.score, None, Some(&compiled))?
                    }
                };
                Ok((hit, rank))
            })
            .collect()
    }

    /// Hand back the hit `hits` gave for the file at `at`, so that the next page citing
    /// that file again takes it as it is: a long file is cited once per keystroke.
    pub fn give_back(&self, at: usize, hit: Hit) {
        if let Some(row) = self.rows.get(at) {
            *self.given_back.borrow_mut() = Some((row.key.clone(), row.score.to_bits(), hit));
        }
    }
}

impl Index {
    /// Collect allowed served identities, before either ranker applies any cutoff.
    /// Also count current vector passages in that set.
    pub fn search_scope(
        &self,
        filter: &SearchFilter,
        quoted_question: Option<&str>,
    ) -> Result<SearchScope> {
        self.collect_scope(filter, quoted_question, None)
    }

    fn collect_scope(
        &self,
        filter: &SearchFilter,
        quoted_question: Option<&str>,
        mut times: Option<&mut Times>,
    ) -> Result<SearchScope> {
        let mut phrases = Vec::new();
        if let Some(question) = quoted_question {
            let mut parts = super::quotes::parts(question);
            parts.next();
            while let (Some(quoted), Some(_)) = (parts.next(), parts.next()) {
                let mut phrase = Vec::new();
                jsr_tokenize::for_each(quoted, |word, _| phrase.push(word.to_owned()));
                if !phrase.is_empty() {
                    phrases.push(phrase);
                }
            }
        }
        if filter.is_empty() && phrases.is_empty() {
            return Ok(SearchScope {
                allowed: None,
                passages: self.summary.meaning_coverage().passages,
                vectors: None,
                quoted: false,
                mails: None,
                path: None,
            });
        }
        let mut path_limit = filter
            .path
            .as_ref()
            .map(|(id, path)| PathLimit::new(self, *id, path))
            .transpose()?;
        // The item limit is exclusive. No valid key can match a longer
        // prefix, not even as an exact file. Do not pass it to the store.
        let limit = self.reader.max_item_bytes();
        if let Some(PathLimit::Exact { prefix, .. }) = &path_limit
            && prefix.len() >= limit
        {
            return Ok(SearchScope {
                allowed: Some(BTreeSet::new()),
                passages: 0,
                vectors: Some(0),
                quoted: !phrases.is_empty(),
                mails: None,
                path: None,
            });
        }
        let separator = if crate::plant("search-path-slash-in-store-key") {
            b'/'
        } else {
            0
        };
        let mails = filter.mails();
        let mut allowed = BTreeSet::new();
        let mut quoted = Quoted::new(&phrases);
        let mut passages = 0;
        let mut vectors = 0;
        // A non-root path includes the exact key and every descendant
        // (next byte zero), but not, for example, "doc-copy" beside "doc".
        // A folder root already ends with the component separator, and so does
        // the parent within which another spelling of a name is looked for.
        let range = path_limit
            .as_ref()
            .filter(|_| !crate::plant("search-scope-full-walk"))
            .map(|limit| match limit {
                PathLimit::Exact { prefix, root } => (prefix, *root),
                PathLimit::Alternate { folder, .. } => (folder, true),
            });
        let first = range.map_or_else(|| b"p".to_vec(), |(prefix, _)| prefix.clone());
        let mut subtree = first.clone();
        // At the longest legal key there is no room for a descendant
        // or an extended endpoint. The exact prefix range suffices.
        if let Some((_, false)) = range
            && (subtree.len() + 1 < limit || crate::plant("search-end-exceeds-bound"))
        {
            subtree.push(0);
        }
        let skip = filter
            .without_folder
            .as_ref()
            .filter(|_| path_limit.is_none());
        self.each_search_range(first, model::end(&subtree), skip, |key, place| {
            // Resolve names before filtering by the served text or its kind.
            if let Some(limit) = &mut path_limit
                && !limit.includes(key, separator, jsr_sys::names_equal)?
            {
                return Ok(());
            }
            if filter
                .without_folder
                .as_ref()
                .is_some_and(|dir| dir.excludes_key(key))
            {
                return Ok(());
            }
            if filter.only.as_ref().is_some_and(|only| !only.holds(key)) {
                return Ok(());
            }
            if let Some(without) = &filter.without
                && (without.places.contains(key) || without.in_name(&model::path_bytes(key)?))
            {
                return Ok(());
            }
            let Some(served) = place.served else {
                return Ok(());
            };
            if (!filter.kinds.is_empty() && !filter.kinds.contains(&place.kind))
                || !filter.in_time(served.mtime, || key.to_vec())
            {
                return Ok(());
            }
            if !phrases.is_empty() {
                let answer = run::stored_answer(&self.reader, &served.record)?;
                let path = model::path_bytes(key)?;
                let name = path.rsplit(|&b| b == b'/').next().unwrap_or(&path);
                let text = answer.text()?;
                let map = answer.string(crate::messages::PART)?;
                let (breaks, heads) = crate::messages::mailbox(map, text);
                let asked = mails.as_ref().filter(|_| !heads.is_empty());
                let asked = asked.and_then(|mails| mails.of(key));
                let only =
                    asked.map(|asked| Asked::only(text, &asked.parts(text, &breaks, &heads)));
                if !quoted.matches(
                    only.as_deref().unwrap_or(text),
                    &breaks,
                    &String::from_utf8_lossy(name),
                ) {
                    return Ok(());
                }
            }
            if let Some(state) = served.meaning.filter(|state| state.current()) {
                passages += state.passages;
                vectors += usize::from(state.passages != 0);
            }
            allowed.insert(key.to_vec());
            if let Some(times) = &mut times {
                times.insert(key.to_vec(), served.mtime);
            }
            Ok(())
        })?;
        Ok(SearchScope {
            allowed: Some(allowed),
            passages,
            vectors: Some(vectors),
            quoted: !phrases.is_empty(),
            mails,
            path: path_limit
                .as_ref()
                .map(PathLimit::recorded)
                .transpose()?
                .flatten(),
        })
    }

    /// One eligible place per remaining fingerprint, for a second, bounded
    /// meaning search when copies occupied the original shortlist.
    pub fn other_vector_places(
        &self,
        scope: &SearchScope,
        hits: &[Hit],
        bound: usize,
    ) -> Result<BTreeSet<Vec<u8>>> {
        let mut others = BTreeSet::new();
        if self.summary.places > bound as u64 {
            return Ok(others);
        }
        let mut seen: BTreeSet<_> = hits.iter().map(|h| h.fingerprint.clone()).collect();
        if seen.len() == hits.len() {
            return Ok(others);
        }
        self.each(false, |key, place| {
            if scope.allowed.as_ref().is_some_and(|set| !set.contains(key)) {
                return Ok(());
            }
            if let Some(served) = place.served
                && served
                    .meaning
                    .as_ref()
                    .is_some_and(|state| state.current() && state.passages > 0)
                && seen.insert(crate::hex(&served.fingerprint))
            {
                others.insert(key.to_vec());
            }
            Ok(())
        })?;
        Ok(others)
    }

    /// The summary counts even completed readings with no passages as served by the maker.
    pub fn vector_places(&self) -> Result<usize> {
        let coverage = self.summary.meaning_coverage();
        if coverage.passages == 0 {
            return Ok(0);
        }
        let mut vectors = 0;
        self.each(false, |_, place| {
            if place
                .served
                .and_then(|served| served.meaning)
                .is_some_and(|state| state.current() && state.passages != 0)
            {
                vectors += 1;
            }
            Ok(())
        })?;
        Ok(vectors)
    }

    /// Rank by words inside ordinary path, kind and date limits. If the scope
    /// already has to read places, reuse their served times for date ordering.
    pub fn rank_filtered_words(
        &self,
        query: &str,
        filter: &SearchFilter,
        order: SearchOrder,
        keep: usize,
    ) -> Result<(SearchScope, WordList<'_>)> {
        let mut times =
            (!filter.is_empty() && keep != 0 && order != SearchOrder::Relevance).then(Times::new);
        let scope = self.collect_scope(filter, None, times.as_mut())?;
        let words = self.rank_words_with_times(query, scope.within(), order, keep, times, {
            filter
                .all_first
                .as_ref()
                .filter(|_| order != SearchOrder::Relevance)
        })?;
        Ok((scope, words))
    }

    /// How many files in the filter hold in their text every asked word,
    /// each as typed or as one of its alikes (see `WordList::alike_first`).
    pub fn holding_all_alike(
        &self,
        query: &str,
        filter: &SearchFilter,
        asked: &[String],
        alike: &[(String, String)],
    ) -> Result<usize> {
        let scope = self.collect_scope(filter, None, None)?;
        let allowed = scope.allowed.as_ref();
        self.with_words(query, |views, query, _, totals| {
            let mails = match &scope.mails {
                Some(days) => {
                    let days = Some(days.clone());
                    BestMail::new(views, &query.words, Vec::new(), days, totals)?
                }
                None => None,
            };
            let words = &query.words.words;
            let groups: Vec<u32> = asked
                .iter()
                .map(|word| {
                    words.iter().enumerate().fold(0, |mask, (i, w)| {
                        let stands = w == word || alike.iter().any(|(a, o)| a == word && o == w);
                        mask | (u32::from(stands) << i)
                    })
                })
                .filter(|&mask| mask != 0)
                .collect();
            let mut all = 0;
            jsr_wordindex::each_match_with_counts(views, &query.words, totals, |hit, counts| {
                let mut body = counts.iter().enumerate().fold(0u32, |mask, (i, fields)| {
                    mask | (u32::from(fields[1] != 0) << i)
                });
                if groups.iter().all(|group| group & body != 0) {
                    let key = model::identity_key(&hit.identity).map_err(io::Error::other)?;
                    if allowed.is_none_or(|keys| keys.contains(&key))
                        && !self.reader.leaves_out(&key)
                    {
                        let found = self.mails_in(mails.as_ref(), views, &hit, &key);
                        if let Some(held) = found.map_err(io::Error::other)?.and_then(|m| m.held) {
                            body = held;
                        }
                        all += usize::from(groups.iter().all(|group| group & body != 0));
                    }
                }
                Ok(())
            })
            .map_err(word_error)?;
            Ok(all)
        })
    }

    pub fn rank_words<'w>(
        &self,
        query: &str,
        within: impl Into<Within<'w>>,
        order: SearchOrder,
        keep: usize,
    ) -> Result<WordList<'_>> {
        self.rank_words_with_times(query, within.into(), order, keep, None, None)
    }

    /// Rare matches need just a few dates. Bound those point reads and
    /// switch once to the sequential pass if the question is broader.
    /// Filtered searches usually already supplied every required date.
    fn hit_time(
        &self,
        key: &[u8],
        matched: usize,
        allowed: Option<&BTreeSet<Vec<u8>>>,
        times: &mut Option<Times>,
    ) -> Result<i128> {
        let missing = || damage("hit has no served version");
        if let Some(all) = times {
            return all.get(key).copied().ok_or_else(missing);
        }
        let limit = self.summary.documents.div_ceil(128).min(32) as usize;
        if matched <= limit && !crate::plant("search-sort-full-walk") {
            let bytes = self.reader.get(key)?.ok_or_else(missing)?;
            return Ok(crate::Place::decode(&bytes)?
                .served
                .ok_or_else(missing)?
                .mtime);
        }
        let mut all = Times::new();
        self.each(false, |key, place| {
            if let Some(served) = place.served
                && allowed.is_none_or(|keys| keys.contains(key))
            {
                all.insert(key.to_vec(), served.mtime);
            }
            Ok(())
        })?;
        let time = all.get(key).copied().ok_or_else(missing)?;
        *times = Some(all);
        Ok(time)
    }

    fn rank_words_with_times(
        &self,
        query: &str,
        within: Within<'_>,
        order: SearchOrder,
        keep: usize,
        times: Option<Times>,
        all_first: Option<&WordGroups>,
    ) -> Result<WordList<'_>> {
        if crate::plant("search-words-read-codes") {
            use jsr_meaning::CodeLedger;
            self.each_code(
                jsr_meaning::MAKER,
                jsr_meaning::cut_version(),
                within.allowed,
                |_| Ok(()),
            )
            .map_err(crate::meaning::engine_error)?;
        }
        self.with_words(query, |views, query, cut, totals| {
            self.rank_in(
                views, query, cut, totals, within, order, keep, times, all_first,
            )
        })
    }

    /// Rank several word questions against one opening of the word index,
    /// inside ordinary path, kind and date limits worked out once. For many
    /// short questions, such as the spellings of one date.
    pub fn rank_filtered_questions(
        &self,
        questions: &[String],
        filter: &SearchFilter,
        keep: usize,
    ) -> Result<Vec<WordList<'_>>> {
        let scope = self.collect_scope(filter, None, None)?;
        self.with_words("", |views, _, _, totals| {
            questions
                .iter()
                .map(|question| {
                    let (query, cut) = super::parse(question, Some((views, totals.documents)))?;
                    self.rank_in(
                        views,
                        query,
                        cut,
                        totals,
                        scope.within(),
                        SearchOrder::Relevance,
                        keep,
                        None,
                        None,
                    )
                })
                .collect()
        })
    }

    /// What the mails of a mailbox have for the question; None for any other file.
    fn mails_in(
        &self,
        mails: Option<&BestMail<'_>>,
        views: &[jsr_wordindex::View<'_>],
        hit: &jsr_wordindex::Hit,
        key: &[u8],
    ) -> Result<Option<Found>> {
        let (Some(mails), Some(view)) = (mails, views.get(hit.piece)) else {
            return Ok(None);
        };
        mails.look(self, key, view, hit.document)
    }

    #[allow(clippy::too_many_arguments)]
    fn rank_in(
        &self,
        views: &[jsr_wordindex::View<'_>],
        mut query: CitationQuery,
        cut: bool,
        totals: jsr_wordindex::Totals,
        Within { allowed, mails }: Within<'_>,
        order: SearchOrder,
        keep: usize,
        times: Option<Times>,
        all_first: Option<&WordGroups>,
    ) -> Result<WordList<'_>> {
        query.mails = mails.cloned();
        let groups = all_first
            .filter(|_| !crate::plant("dates-ignore-all-words"))
            .map(|groups| groups.masks(&query.words.words));
        let mut leading = 0;
        let best_mail = BestMail::new(
            views,
            &query.words,
            query
                .time_bits()
                .into_iter()
                .zip(query.times.iter().cloned())
                .collect(),
            mails.cloned(),
            totals,
        )?;
        let mut count = 0;
        let mut rows = BinaryHeap::new();
        let include_names = crate::plant("mcp-counts-names-as-text");
        let mut body_union = 0;
        let mut all_in_body = 0;
        let folder_number_order = crate::plant("folder-number-order");
        let mut times = times;
        let row = |hit: jsr_wordindex::Hit,
                   key: Vec<u8>,
                   time,
                   found: Option<Found>,
                   (body_bits, any_bits, evidence, lacks)|
         -> Result<Match<'_>> {
            let path = if folder_number_order {
                hit.identity
            } else {
                model::path_bytes(&key)?
            };
            let folder = self.folder(&key)?.path.as_slice();
            // A mailbox counts as its best mail (best_mail.rs).
            let score = found.and_then(|mails| mails.score).unwrap_or(hit.score);
            Ok(Match {
                key,
                path,
                folder,
                score,
                time,
                order,
                body_bits,
                any_bits,
                evidence,
                vocabulary: 0,
                lacks,
            })
        };
        debug_assert!(query.words.words.len() <= u32::BITS as usize);
        jsr_wordindex::each_match_with_counts(views, &query.words, totals, |hit, counts| {
            let collect = || -> Result<Option<Match<'_>>> {
                let key = model::identity_key(&hit.identity)?;
                // Places the person's current choices leave out are not there (`leave_out`).
                if allowed.is_some_and(|keys| !keys.contains(&key)) || self.reader.leaves_out(&key)
                {
                    return Ok(None);
                }
                let found = if keep == 0 && mails.is_none() {
                    None
                } else {
                    self.mails_in(best_mail.as_ref(), views, &hit, &key)?
                };
                if found.is_some_and(|mails| mails.gone) {
                    return Ok(None);
                }
                count += 1;
                let bits = |field: usize| {
                    counts.iter().enumerate().fold(0, |mask, (i, fields)| {
                        mask | (u32::from(fields[field] != 0) << i)
                    })
                };
                let body = found.and_then(|mails| mails.held).unwrap_or(bits(1));
                body_union |= if include_names { u32::MAX } else { body };
                all_in_body += usize::from(body.count_ones() as usize == counts.len());
                let lacks = groups
                    .as_ref()
                    .is_some_and(|groups| !groups.iter().all(|group| group & body != 0));
                leading += usize::from(groups.is_some() && !lacks);
                if keep == 0 {
                    return Ok(None);
                }
                let time = if order == SearchOrder::Relevance {
                    0
                } else {
                    self.hit_time(&key, count, allowed, &mut times)?
                };
                let any = bits(0) | body;
                let evidence = counts
                    .iter()
                    .flatten()
                    .fold(0xcbf2_9ce4_8422_2325, |hash, &count| {
                        (hash ^ u64::from(count)).wrapping_mul(0x0100_0000_01b3)
                    });
                row(hit, key, time, found, (body, any, evidence, lacks)).map(Some)
            };
            let Some(row) = collect().map_err(io::Error::other)? else {
                return Ok(());
            };
            if rows.len() < keep {
                rows.push(row);
            } else if let Some(mut worst) = rows.peek_mut()
                && row < *worst
            {
                *worst = row;
            }
            Ok(())
        })
        .map_err(word_error)?;
        let rows = rows.into_sorted_vec();
        let relevance_ranks = if order == SearchOrder::Relevance || rows.is_empty() {
            None
        } else {
            let mut by_score: Vec<_> = (0..rows.len()).collect();
            by_score.sort_unstable_by(|&a, &b| rows[a].by_relevance(&rows[b]));
            let mut ranks = vec![0; rows.len()];
            if rows.len() == count {
                // The heap retained every match. Its score order already gives
                // each rank, with equal score and identity sharing a rank.
                let mut rank = 1;
                for (at, &i) in by_score.iter().enumerate() {
                    if at != 0 && !rows[i].by_relevance(&rows[by_score[at - 1]]).is_eq() {
                        rank = at + 1;
                    }
                    ranks[i] = rank;
                }
            } else {
                // Count files ahead of the retained results in score order. Bucket each
                // matching file by the first retained result it outranks, then sum prefixes.
                let mut before = vec![0; rows.len()];
                jsr_wordindex::each_match(views, &query.words, totals, |hit| {
                    let key = model::identity_key(&hit.identity).map_err(io::Error::other)?;
                    if allowed.is_none_or(|keys| keys.contains(&key))
                        && !self.reader.leaves_out(&key)
                        && let found = (self.mails_in(best_mail.as_ref(), views, &hit, &key))
                            .map_err(io::Error::other)?
                        && !found.is_some_and(|mails| mails.gone)
                    {
                        let hit = row(hit, key, 0, found, (0, 0, 0, false));
                        let hit = hit.map_err(io::Error::other)?;
                        let i = by_score.partition_point(|&i| rows[i].by_relevance(&hit).is_le());
                        if let Some(count) = before.get_mut(i) {
                            *count += 1;
                        }
                    }
                    Ok(())
                })
                .map_err(word_error)?;
                let mut total = 0;
                for (i, before) in by_score.into_iter().zip(before) {
                    total += before;
                    ranks[i] = total + 1;
                }
            }
            Some(ranks)
        };
        Ok(WordList {
            index: self,
            rows,
            body_vocabularies: vec![query.words.words.clone()],
            body_union,
            all_in_body,
            leading: groups.map(|_| leading),
            query,
            relevance_ranks,
            cut,
            count,
            given_back: Default::default(),
        })
    }
}

/// Check the same normalized positions as the word pieces, in either field individually.
struct Quoted<'a> {
    phrases: &'a [Vec<String>],
    /// Query words and the phrases ending with each. Document words never need copying.
    endings: BTreeMap<&'a str, Vec<usize>>,
    width: usize,
    found: Vec<bool>,
    window: VecDeque<(&'a str, u32)>,
}

impl<'a> Quoted<'a> {
    fn new(phrases: &'a [Vec<String>]) -> Self {
        let mut endings = BTreeMap::<&str, Vec<usize>>::new();
        for (i, phrase) in phrases.iter().enumerate() {
            if let Some((last, first)) = phrase.split_last() {
                for word in first {
                    endings.entry(word).or_default();
                }
                endings.entry(last).or_default().push(i);
            }
        }
        Self {
            phrases,
            endings,
            width: phrases.iter().map(Vec::len).max().unwrap_or(0),
            found: vec![false; phrases.len()],
            window: VecDeque::new(),
        }
    }

    fn matches(&mut self, text: &str, breaks: &[usize], name: &str) -> bool {
        self.found.fill(false);
        let mut remaining = self.phrases.len();
        for (field, breaks) in [(name, &[][..]), (text, breaks)] {
            if remaining == 0 {
                break;
            }
            self.window.clear();
            jsr_tokenize::for_each_between(field, breaks, |word, pos| {
                if remaining == 0 {
                    return;
                }
                let Some((&word, endings)) = self.endings.get_key_value(word) else {
                    // A word outside the query cannot be part of any match.
                    self.window.clear();
                    return;
                };
                self.window.push_front((word, pos));
                self.window.truncate(self.width);
                for &i in endings {
                    let phrase = &self.phrases[i];
                    if !self.found[i]
                        && self.window.len() >= phrase.len()
                        && phrase.iter().rev().zip(&self.window).enumerate().all(
                            |(offset, (expected, (word, at)))| {
                                expected == word && pos.checked_sub(offset as u32) == Some(*at)
                            },
                        )
                    {
                        self.found[i] = true;
                        remaining -= 1;
                    }
                }
            });
        }
        remaining == 0
    }
}

#[test]
fn alternate_spelling_never_combines_paths_or_folders() -> Result<()> {
    // IDs 65 and 97 differ by exactly the same bit as ASCII 'A' and 'a'.
    let mut limit = PathLimit::Alternate {
        folder: model::place_prefix(65),
        path: b"DOCS/Sub",
        spelling: None,
    };
    let mut accepts = |id, path: &[u8]| {
        limit.includes(&model::place_key(id, path), 0, <[u8]>::eq_ignore_ascii_case)
    };
    assert!(!accepts(97, b"docs/sub/one")?);
    assert!(!accepts(65, b"docs/subset/one")?);
    assert!(!accepts(65, b"docs")?);
    assert!(accepts(65, b"docs/sub/one")?);
    assert!(accepts(65, b"docs/sub/deeper/two")?);
    assert!(accepts(65, b"Docs/sub/three").is_err());
    Ok(())
}

#[test]
fn parent_spelling_precedes_the_leaf() -> Result<()> {
    use jsr_store::{Options, Writer, memory::MemoryDisk};
    let mut store = Writer::open(std::sync::Arc::new(MemoryDisk::new()), Options::small())?;
    let paths = [
        "Top/Docs/One.txt",
        "Top/docs/Two.txt",
        "Top/docs/ONE.TXT",
        "Top/docs-old/One.txt",
    ];
    for name in paths {
        store.put(&model::place_key(65, name.as_bytes()), b"")?;
    }
    store.commit()?;
    let matches = |path: &[u8]| -> Result<Vec<&str>> {
        let same = <[u8]>::eq_ignore_ascii_case;
        let mut limit = PathLimit::windows(store.reader(), 65, path, same)?;
        let mut hits = Vec::new();
        for name in paths {
            if limit.includes(&model::place_key(65, name.as_bytes()), 0, same)? {
                hits.push(name);
            }
        }
        Ok(hits)
    };
    assert!(matches(b"Top/Docs/Two.txt")?.is_empty());
    assert_eq!(matches(b"TOP/Docs/ONE.TXT")?, [paths[0]]);
    assert_eq!(matches(b"top/docs/one.txt")?, [paths[2]]);
    assert_eq!(matches(b"TOP/docs-OLD")?, [paths[3]]);
    assert!(matches(b"Top/DOCS/Two.txt").is_err());
    let recorded = |path: &[u8]| -> Result<Option<Vec<u8>>> {
        let same = <[u8]>::eq_ignore_ascii_case;
        let mut limit = PathLimit::windows(store.reader(), 65, path, same)?;
        for name in paths {
            limit.includes(&model::place_key(65, name.as_bytes()), 0, same)?;
        }
        limit.recorded()
    };
    for (typed, stored) in [
        (&b"TOP/Docs/ONE.TXT"[..], Some(&b"Top/Docs/One.txt"[..])),
        (b"TOP/docs-OLD", Some(b"Top/docs-old")),
        (b"TOP", Some(b"Top")),
        (b"Top/docs", Some(b"Top/docs")),
        (b"TOP/none", None),
    ] {
        assert_eq!(recorded(typed)?.as_deref(), stored);
    }
    Ok(())
}

#[test]
fn alike_order_matches_placing_each_row_one_by_one() {
    // The plain form: look for the place from the front for every row.
    let simple = |covers: &[(usize, usize)]| -> Vec<usize> {
        let mut rows: Vec<(usize, usize)> = Vec::new();
        for (i, &(typed, all)) in covers.iter().enumerate() {
            let at = if all > typed {
                rows.iter()
                    .position(|&(held, _)| held < all)
                    .unwrap_or(rows.len())
            } else {
                rows.len()
            };
            rows.insert(at, (all, i));
        }
        rows.into_iter().map(|(_, i)| i).collect()
    };
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = |below: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below) as usize
    };
    for round in 0..2000 {
        let words = 1 + random(6) as u64;
        let len = random(if round % 10 == 0 { 400 } else { 40 });
        let covers: Vec<(usize, usize)> = (0..len)
            .map(|_| {
                let all = random(words + 1);
                (all - random(all as u64 + 1).min(all) * random(2), all)
            })
            .collect();
        assert_eq!(alike_order(&covers), simple(&covers), "{covers:?}");
    }
}
