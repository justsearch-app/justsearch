use crate::{
    CitedLine, Folder, Options, Place, Result, Summary,
    citations::{self, CitationQuery, CompiledQuery},
    damage,
    helper::Answer,
    json::Obj,
    model::{self, hex},
    pieces::{self, Marked, MarksCache, StoredPiece},
    run, word_error,
};
use jsr_meaning::{
    CodeCounts, CodeLedger, CodeRow, Error as MeaningError, Records, SearchFigures, SearchLedger,
    SearchPlace,
};
use jsr_store::{Reader, disk::RealDisk};
use jsr_wordindex::{Limits, Marks, Piece, Query, Totals, View};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    ops::Range,
    path::Path,
    sync::Arc,
};
mod best_mail;
pub(crate) mod chosen;
mod compound;
mod excluded_dir;
mod forms;
mod mail_days;
mod mail_from;
mod mail_scan_label;
pub(crate) mod mails;
mod other_language;
pub use chosen::{Chosen, ChosenFile};
pub use mail_scan_label::SavedMailScanLabels;
pub use mails::{
    MailEntry, MailList, MailNear, MailPlace, MailSeen, MailsAsked, mail_at, mail_name,
};
mod quotes;
pub use quotes::{has_query_quotes, without_phrase_quotes};
mod picture_pages;
mod ranked;
mod sheet;
pub use sheet::{SheetCell, SheetExcerpt, SheetFocus};
mod rebuild;
#[cfg(target_os = "linux")]
mod scan_language;
mod typo;
pub use mail_days::{MailDays, Within};
pub use other_language::whole_other;
pub use ranked::{OwnTime, OwnTimes, SearchFilter, SearchOrder, SearchScope, WordGroups, WordList};

/// Questions for a person typing.
#[derive(Default)]
pub struct Typed {
    /// The question. A word no file holds has its other spellings and endings beside it.
    pub base: String,
    /// The base and longer words that start like an unfinished last word.
    pub starts: Option<String>,
    /// Other spellings or endings are in one of these questions.
    pub forms: bool,
    /// Only these indexed places showed the proposed split with a real space.
    pub printed: Option<BTreeSet<Vec<u8>>>,
    /// Two separately typed words found joined, and any remaining clue.
    pub joined: Option<(String, Option<String>)>,
    /// A unique live correction, only after every earlier route ran out.
    pub corrections: Vec<(String, String)>,
    /// Other held spellings of a word some file holds as typed (marks taken
    /// off or put on, umlauts written out), each with the typed word. A file
    /// found only through them belongs after every file holding the typed word.
    pub below: Vec<(String, String)>,
    /// The other-language words among them (see `other_language`).
    pub foreign: Vec<String>,
    /// Every other spelling or form searched for a typed word, so that the
    /// window can mark it in each file as written there.
    pub shown: Vec<String>,
    /// Too many words start like the last one. None of them was taken.
    pub broad: bool,
    /// The typed words.
    pub asked: Vec<String>,
    /// Each other spelling, form or correction searched for a typed word,
    /// with that word: a file holding it holds the typed word. Longer words
    /// of an unfinished last word are not among them: while typing, a file
    /// holding one of them counts no more than before.
    pub alike: Vec<(String, String)>,
}

pub struct MatchedPassage {
    pub range: Range<usize>,
    pub over_limit: bool,
}

pub struct Hit {
    pub recognized_by: Option<String>,
    pub path: String,
    pub path_hex: Option<String>,
    pub folder: String,
    pub folder_hex: Option<String>,
    pub score: f64,
    pub title: Option<String>,
    pub fingerprint: String,
    pub record: String,
    pub commit: u64,
    pub kind: String,
    pub size: u64,
    pub changed: i128,
    pub path_bytes: Vec<u8>,
    pub folder_bytes: Vec<u8>,
    pub passage: Option<MatchedPassage>,
    pub lines: Vec<CitedLine>,
    /// A mailbox whose oldest mails were left out for the text bound: which ones it holds.
    pub mails_from: Option<MailsFrom>,
    /// The short lines (`HEAD_CHARS` or fewer) among the first `HEAD_LINES` of its text, to tell
    /// it from look-alike neighbours on a page (`own_lines`). Empty for a mailbox. Not serialized.
    pub head: Vec<String>,
}
/// How far into a file the lines that tell it from look-alikes are looked for.
pub const HEAD_LINES: usize = 12;
pub const HEAD_CHARS: usize = 90;

/// The short lines at the start of a text, for `Hit::head`.
pub fn head_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(HEAD_LINES)
        .filter(|l| l.chars().count() <= HEAD_CHARS)
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod own_tests {
    use super::own_lines;
    fn lines(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| (*s).to_owned()).collect()
    }
    #[test]
    fn a_look_alike_gets_the_line_that_differs_in_words_before_a_number() {
        let home = lines(&[
            "Lindenversicherung AG",
            "Vertragsnummer HR-55120",
            "Hausratversicherung",
        ]);
        let car = lines(&[
            "Lindenversicherung AG",
            "Vertragsnummer KF-90731",
            "Kfz-Haftpflicht",
        ]);
        let year = |y: &str| lines(&["Wartungsprotokoll", &format!("Wartung am 12.10.{y}")]);
        let (a, b) = (year("2023"), year("2024"));
        let other = lines(&["Einkaufsliste"]);
        let copy = home.clone();
        let own = own_lines(&[&home, &car, &a, &b, &other]);
        assert_eq!(own[0].as_deref(), Some("Hausratversicherung"));
        assert_eq!(own[1].as_deref(), Some("Kfz-Haftpflicht"));
        assert_eq!(own[2].as_deref(), Some("Wartung am 12.10.2023"));
        assert_eq!(own[4], None, "nothing looks like it");
        assert_eq!(
            own_lines(&[&home, &copy]),
            vec![None, None],
            "identical copies"
        );
    }
}

/// For each hit of a page, given its head lines, the line that tells it from the hits that look
/// like it: those sharing a head line with it. The first head line no look-alike holds, a line
/// that differs in words before one that differs only in numbers or codes ("Kfz-Haftpflicht"
/// before "Vertragsnummer KF-90731"). `None` when nothing looks like it, or nothing differs.
pub fn own_lines(heads: &[&[String]]) -> Vec<Option<String>> {
    fn masked(line: &str) -> String {
        line.split_whitespace()
            .map(|w| {
                if w.chars().any(|c| c.is_ascii_digit()) {
                    "#"
                } else {
                    w
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
    let masks: Vec<Vec<String>> = heads
        .iter()
        .map(|h| h.iter().map(|l| masked(l)).collect())
        .collect();
    (0..heads.len())
        .map(|i| {
            if crate::plant("own-line-unsaid") {
                return None;
            }
            let alike: Vec<usize> = (0..heads.len())
                .filter(|&j| j != i && heads[i].iter().any(|l| heads[j].contains(l)))
                .collect();
            if alike.is_empty() {
                return None;
            }
            let held = |l: &String| alike.iter().any(|&j| heads[j].contains(l));
            let held_masked = |m: &String| alike.iter().any(|&j| masks[j].contains(m));
            let words = heads[i]
                .iter()
                .zip(&masks[i])
                .find(|(l, m)| !held(l) && !held_masked(m))
                .map(|(l, _)| l);
            words
                .or_else(|| heads[i].iter().find(|l| !held(l)))
                .cloned()
        })
        .collect()
}
/// A file's served text and the ranges of it that the original's normal view does not show.
pub type ServedText = (Vec<u8>, Vec<jsr_record::Hidden>);
/// A bounded file property, not an assertion about the author of the passage.
#[derive(Debug, PartialEq, Eq)]
pub enum SavedPropertyValue {
    Value(String),
    Unavailable,
    TooLong,
}
/// The saved Word creator remains the same bounded literal value.
pub type SavedCreator = SavedPropertyValue;
/// Optional observations about the same served record, never inferred from the filename.
#[derive(Default)]
pub struct DisplayContext {
    pub picture_pages: Option<u32>,
    pub sheet: Option<SheetExcerpt>,
    pub read_as_mailbox: bool,
    pub creator: Option<SavedCreator>,
    pub mail_from: Option<SavedPropertyValue>,
    pub mail_subject: Option<SavedPropertyValue>,
    pub mail_scans: Option<SavedMailScanLabels>,
    /// A mailbox whose oldest mails were left out for the text bound: the first mail read.
    pub mails_from: Option<MailsFrom>,
    pub event_location: Option<String>,
    /// Where the saved text's headings begin (byte offsets) and their levels, as its reader
    /// marked them. A Word heading's text starts with `#` marks the window need not show.
    pub headings: Vec<(usize, u8)>,
}
/// The mails a cut mailbox reading holds: how many, the first and last by place in the
/// mailbox, and the earliest day when every one of them is dated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailsFrom {
    pub count: u64,
    pub first: u64,
    pub last: u64,
    pub since: Option<String>,
}
pub type DisplayText = (ServedText, DisplayContext);

/// The first mail of a mailbox reading that left out older mails for the text bound.
fn mails_from(record: &jsr_record::Record<'_>, text: &str) -> Option<MailsFrom> {
    let part = |name: &str| {
        record
            .parts
            .iter()
            .find(|p| p.name == name)
            .and_then(|p| std::str::from_utf8(p.bytes).ok())
    };
    if !record.maker.starts_with(b"mbox ")
        || part("outcome") != Some("cut chars")
        || crate::plant("cut-mailbox-unsaid")
    {
        return None;
    }
    let mails = crate::messages::parse(part(crate::messages::PART)?, text)?;
    // A mailbox read in order (its measuring gave up) keeps its first mails, not its newest.
    let newest = part("field-mails-kept") == Some("newest") || crate::plant("mails-kept-unread");
    let since = newest
        .then(|| mails.iter().map(|m| m.date).collect::<Option<Vec<_>>>())
        .flatten()
        .and_then(|days| days.into_iter().min().map(str::to_owned));
    Some(MailsFrom {
        count: mails.len() as u64,
        first: mails.first()?.number as u64,
        last: mails.last()?.number as u64,
        since,
    })
}
fn property_value(bytes: Option<&[u8]>) -> SavedPropertyValue {
    let Some(bytes) = bytes else {
        return SavedPropertyValue::Unavailable;
    };
    if bytes.len() > 4096 {
        return SavedPropertyValue::TooLong;
    }
    match std::str::from_utf8(bytes) {
        Ok(s) if !s.trim().is_empty() => SavedPropertyValue::Value(s.to_owned()),
        _ => SavedPropertyValue::Unavailable,
    }
}

/// The same optional stored part has a different meaning for each source kind.
/// Do not even look it up for another kind or a non-display read.
fn source_properties(
    kind: &str,
    requested: bool,
    value: impl FnOnce() -> SavedPropertyValue,
) -> (Option<SavedCreator>, Option<SavedPropertyValue>) {
    match (requested, kind) {
        (true, "docx") => (Some(value()), None),
        (true, "mail") => (None, Some(value())),
        _ => (None, None),
    }
}

fn field(bytes: Option<&[u8]>) -> Result<Option<&str>> {
    bytes
        .map(|b| std::str::from_utf8(b).map_err(|_| damage("helper text is not UTF-8")))
        .transpose()
}

impl Hit {
    pub fn json(&self) -> String {
        self.hit_obj(false).finish()
    }

    pub fn json_obj(&self) -> Obj {
        self.hit_obj(true)
    }

    fn hit_obj(&self, compact_score: bool) -> Obj {
        self.citation_obj(compact_score)
            .raw("lines", &citations::json(&self.lines))
    }
    fn cite(
        &mut self,
        marks: Option<&[u8]>,
        // The source map, whether the reading is complete, a mailbox's message map, and which
        // of its mails are asked for.
        (locations, full_reading, messages, mails): (
            Option<&str>,
            bool,
            Option<&str>,
            Option<mail_days::Asked>,
        ),
        notes: &str,
        text: &str,
        maker: &str,
        query: Option<&CompiledQuery<'_>>,
    ) -> Result<()> {
        // Measured with the commit number at its shortest and longest (citations::budget).
        let commit = self.commit;
        let mut empty = |c: u64| {
            self.commit = c;
            self.citation_obj(false).raw("lines", "[]").finish().len() + 1
        };
        let (least, most) = (empty(0), empty(u64::MAX));
        self.commit = commit;
        let reader_kind = maker.split([' ', ':']).next();
        let headings = matches!(
            reader_kind,
            Some("csv" | "tsv" | "mail" | "mbox" | "pst" | "zip" | "msg")
        );
        let marks =
            if headings || matches!(reader_kind, Some("pdf" | "pptx" | "ppt" | "odp" | "sound")) {
                match field(marks)? {
                    Some(raw) => {
                        jsr_record::parse_marks(raw, text).map_err(|e| damage(e.to_string()))?
                    }
                    None => Vec::new(),
                }
            } else if reader_kind == Some("picture") {
                crate::locations::direct_picture_marks(maker, marks, text)
            } else {
                Vec::new()
            };
        let headings = (headings && !marks.is_empty()).then_some(citations::HeadingContext {
            marks: &marks,
            container: matches!(reader_kind, Some("mail" | "mbox" | "pst" | "zip" | "msg")),
        });
        let (breaks, mut heads) = crate::messages::mailbox(messages, text);
        let mut seen = std::borrow::Cow::Borrowed(text);
        if let Some(asked) = mails.filter(|_| !heads.is_empty()) {
            seen = mail_days::Asked::only(text, &asked.parts(text, &breaks, &heads)).into();
            for (mail, head) in heads.iter_mut().enumerate() {
                head.date = (head.date).filter(|date| asked.holds(Some(mail), Some(date)));
            }
        }
        self.lines = citations::select_in_mailbox(
            &seen,
            &breaks,
            &heads,
            query,
            self.passage.as_ref().map(|p| p.range.clone()),
            citations::budget(least, most),
            headings,
        );
        crate::locations::locate(
            &mut self.lines,
            text,
            maker,
            &marks,
            locations,
            notes,
            full_reading,
        );
        let mailbox = if crate::plant("pst-mails-unnamed") {
            reader_kind == Some("mbox")
        } else {
            matches!(reader_kind, Some("mbox" | "pst"))
        };
        if let Some(map) = messages.filter(|_| mailbox) {
            crate::locations::mails(&mut self.lines, text, map, &marks);
        }
        Ok(())
    }

    fn citation_obj(&self, compact_score: bool) -> Obj {
        let obj = Obj::new()
            .str("path", &self.path)
            .str("folder", &self.folder);
        let obj = if compact_score && self.score.is_finite() && !crate::plant("search-long-score") {
            // A tiny combined share can have a long decimal expansion. Use a short
            // round-tripping form while keeping the original score format for budgeting.
            let score = self.score.to_string();
            let score = if score.len() > 25 {
                format!("{:e}", self.score)
            } else {
                score
            };
            obj.raw("score", &score)
        } else {
            obj.num("score", self.score)
        };
        let obj = obj
            .opt_str("title", self.title.as_deref())
            .str("fingerprint", &self.fingerprint)
            .str("record", &self.record)
            .int("commit", self.commit)
            .raw(
                "passage",
                &self.passage.as_ref().map_or_else(
                    || "null".to_owned(),
                    |p| {
                        Obj::new()
                            .int("start", p.range.start as u64)
                            .int("end", p.range.end as u64)
                            .bool("over_limit", p.over_limit)
                            .finish()
                    },
                ),
            );
        let obj = if let Some(hex) = &self.folder_hex {
            obj.str("folder_hex", hex)
        } else {
            obj
        };
        let obj = if let Some(hex) = &self.path_hex {
            obj.str("path_hex", hex)
        } else {
            obj
        };
        if let Some(maker) = &self.recognized_by {
            obj.str("recognized_by", maker)
        } else {
            obj
        }
    }
}
/// How many bytes of listings `ranked_place` keeps before it starts over.
const PLACES_BYTES: usize = 16 << 20;

/// Listings read for ranking, kept while an index is open: at most `PLACES_BYTES`,
/// as `KeptPlaces::size` counts them.
#[derive(Default)]
struct KeptPlaces {
    places: std::collections::HashMap<Vec<u8>, Place>,
    bytes: usize,
}

impl KeptPlaces {
    /// What a listing read from `read` bytes under `key` takes when kept: its decoded
    /// parts are copies of parts of the read bytes.
    fn size(key: &[u8], read: usize) -> usize {
        key.len() + read + size_of::<(Vec<u8>, Place)>() + 16
    }

    fn keep(&mut self, key: Vec<u8>, place: Place, read: usize, limit: usize) {
        let size = Self::size(&key, read);
        if size > limit {
            return;
        }
        if self.bytes + size > limit && !crate::plant("places-kept-unbounded") {
            self.places = Default::default();
            self.bytes = 0;
        }
        if self.places.insert(key, place).is_none() {
            self.bytes += size;
        }
    }
}

pub struct Index {
    pub reader: Reader,
    pub folders: Vec<Folder>,
    pub summary: Summary,
    /// Text-only output can omit cell and ZIP addresses. Keep validating
    /// the record and preserving the exact stored passage in either case.
    pub resolve_source_maps: bool,
    /// The marks of the few pieces read last; see `MarksCache`.
    marks: MarksCache,
    spellings: typo::Recent,
    probes: std::cell::OnceCell<pieces::Probes>,
    /// The word stretches of mailboxes read for ranking, by served record (best_mail.rs).
    mail_words: best_mail::Cache,
    mail_prints: chosen::Prints,
    /// The listings read for ranking, by key (`ranked_place`): each keystroke reads
    /// most of the last one's again, and an open index never changes them.
    places: std::cell::RefCell<KeptPlaces>,
    #[cfg(test)]
    pub(crate) code_walks: std::cell::Cell<usize>,
}
/// One listing as it is recorded, for `Index::find_left_out`.
pub struct Listed<'a>(&'a [u8]);
impl Listed<'_> {
    /// Whether this kind of reader has read it.
    pub fn read_as(&self, kind: &str) -> bool {
        Place::decode(self.0).is_ok_and(|place| place.kind == kind && place.served.is_some())
    }
}

impl Index {
    pub fn open(path: &Path) -> Result<Self> {
        Self::reader(Reader::open(
            Arc::new(RealDisk::new(path)),
            Options::default().store(),
        )?)
    }
    /// A person's index: refuses the rows of an index made by path.
    pub fn open_personal(path: &Path) -> Result<Self> {
        let reader = Reader::open(Arc::new(RealDisk::new(path)), Options::default().store())?;
        run::check_form_for(&reader, true)?;
        Self::reader(reader)
    }
    pub fn reader(reader: Reader) -> Result<Self> {
        // Engine rows first: an index older than the row marker names them.
        run::check_form(&reader)?;
        run::check_word_forms(&reader)?;
        let folders = run::folders(&reader)?;
        let summary = run::summary(&reader)?;
        Ok(Self {
            probes: Default::default(),
            mail_words: Default::default(),
            mail_prints: Default::default(),
            places: Default::default(),
            reader,
            folders,
            summary,
            resolve_source_maps: true,
            marks: MarksCache::new(),
            spellings: typo::Recent::default(),
            #[cfg(test)]
            code_walks: std::cell::Cell::new(0),
        })
    }
    /// The listings `left_out` names: files the person's current choices leave out, recorded
    /// under earlier ones and not yet removed by a run. Reads every listing's key once.
    pub fn find_left_out(
        &self,
        mut left_out: impl FnMut(&Folder, &[u8], &Listed<'_>) -> bool,
    ) -> Result<BTreeSet<Vec<u8>>> {
        let mut keys = BTreeSet::new();
        let mut page = crate::run::Page::new(b"p".to_vec(), model::end(b"p"));
        while let Some((key, row)) = page.next(&self.reader)? {
            if left_out(self.folder(&key)?, &model::path_bytes(&key)?, &Listed(&row)) {
                keys.insert(key);
            }
        }
        Ok(keys)
    }

    /// Answer as if these listings were not in this index; the index itself stays as it is.
    pub fn leave_out(&mut self, keys: Arc<BTreeSet<Vec<u8>>>) {
        if !keys.is_empty() {
            self.reader.leave_out(keys);
            self.places = Default::default();
        }
    }

    /// Meaning hits without the places left out (`leave_out`): `search` asks for as many
    /// more as are left out when nothing else limits it.
    fn meaning_shown<T>(
        &self,
        allowed: Option<&BTreeSet<Vec<u8>>>,
        limit: usize,
        search: impl FnOnce(usize) -> Result<(Vec<jsr_meaning::Hit>, T)>,
    ) -> Result<(Vec<jsr_meaning::Hit>, T)> {
        if allowed.is_some() || !self.reader.leaves_out_any() {
            return search(limit);
        }
        let (mut hits, rest) = search(limit.saturating_add(self.reader.left_out_count()))?;
        hits.retain(|hit| !self.reader.leaves_out(&hit.place));
        hits.truncate(limit);
        Ok((hits, rest))
    }

    #[cfg(test)]
    pub(crate) fn marks_held(&self) -> usize {
        self.marks.held()
    }
    pub fn was_looked_at(&self, folder: &Folder) -> bool {
        self.reader
            .get(&crate::identity::key(folder.id))
            .ok()
            .flatten()
            .and_then(|bytes| crate::identity::Observation::decode(&bytes).ok())
            .is_some_and(|observation| jsr_sys::choice_bytes(&observation.chosen) == folder.path)
    }
    pub fn coverage(&self) -> String {
        let mut counts = self.summary.outcomes.clone();
        counts.remove("full");
        if crate::plant("coverage-omits-waiting") {
            counts.remove("waiting");
        }
        let mut obj = Obj::new();
        for (k, n) in counts {
            obj = obj.int(&k, n);
        }
        // A folder seen with an incomplete walk may lack files that no place speaks of.
        let incomplete = self
            .folders
            .iter()
            .filter(|f| f.seen && !f.complete && !crate::plant("incomplete-walk-unreported"))
            .count();
        if self.summary.recognition.recognized
            + self.summary.recognition.waiting
            + self.summary.recognition.failed
            != 0
        {
            obj = obj.raw("recognition", &self.summary.recognition.json());
        }
        obj.int(
            "folders_not_seen",
            self.folders.iter().filter(|f| !f.seen).count() as u64,
        )
        .int("folders_incomplete", incomplete as u64)
        .bool("exact", true)
        .finish()
    }
    pub fn metadata(&self) -> String {
        Obj::new()
            .int("commit", self.reader.commit_number())
            .strs("searched", ["words"])
            .raw("not_covered", &self.coverage())
            .finish()
    }
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Hit>> {
        Ok(self.search_question(query, limit)?.0)
    }
    /// Like [`Self::search`], also saying whether the question was cut: a run of a script
    /// written without spaces that could not be held whole among the 32 words searched
    /// was left out.
    pub fn search_question(&self, query: &str, limit: usize) -> Result<(Vec<Hit>, bool)> {
        self.with_words(query, |views, query, cut, totals| {
            let compiled = query.compile();
            // Ask for as many more as are left out, then pass over those.
            let wanted = limit.saturating_add(self.reader.left_out_count());
            let found = jsr_wordindex::search_by(views, &query.words, totals, wanted, |a, b| {
                self.compare_identities(a, b)
            })
            .map_err(word_error)?;
            let hits = found
                .into_iter()
                .map(|hit| model::identity_key(&hit.identity).map(|key| (key, hit.score)))
                .filter(|found| {
                    found
                        .as_ref()
                        .map_or(true, |(key, _)| !self.reader.leaves_out(key))
                })
                .take(limit)
                .map(|found| {
                    let (key, score) = found?;
                    self.hit(&key, score, None, Some(&compiled))
                })
                .collect::<Result<_>>()?;
            Ok((hits, cut))
        })
    }

    /// For each spelling, whether every word of it is held by a file that
    /// still exists, all checked at once, so that spellings no file can hold
    /// need no search of their own.
    pub fn held_spellings(&self, spellings: &[String]) -> Result<Vec<bool>> {
        let split: Vec<Vec<String>> = spellings
            .iter()
            .map(|spelling| {
                let mut words = Vec::new();
                jsr_tokenize::for_each(spelling, |word, _| words.push(word.to_owned()));
                words
            })
            .collect();
        let mut distinct: Vec<&str> = split.iter().flatten().map(String::as_str).collect();
        distinct.sort_unstable();
        distinct.dedup();
        let present = self.with_words("", |views, _, _, _| {
            jsr_wordindex::live_word_presence(views, &distinct).map_err(word_error)
        })?;
        Ok(split
            .iter()
            .map(|words| {
                !words.is_empty()
                    && words.iter().all(|word| {
                        distinct
                            .binary_search(&word.as_str())
                            .is_ok_and(|at| present[at])
                    })
            })
            .collect())
    }

    /// What a person typing may have meant. Quoted and long questions keep their
    /// exact meaning, and so does every word that some file holds. No question made
    /// here has more than 32 words, so none is cut by the parser.
    pub fn typed(
        &self,
        text: &str,
        in_recorded_names: impl Fn(&str) -> Result<bool>,
        current: &impl Fn() -> bool,
    ) -> Result<Typed> {
        let mut typed = Typed {
            base: text.to_owned(),
            ..Typed::default()
        };
        if text.len() > 1024 || has_query_quotes(text) {
            return Ok(typed);
        }
        let mut words = Vec::new();
        let mut open = None;
        let mut length = 0;
        // Numbers typed alone, not within a day or a sum such as "3/2024".
        let mut alone = BTreeSet::new();
        // The last word with letters, while only numbers typed alone follow it.
        let mut before_numbers: Option<String> = None;
        jsr_tokenize::for_each_spanned(text, |word, _, span| {
            length += 1;
            let before = text[..span.start].chars().next_back();
            let after = text[span.end..].chars().next();
            let stands =
                before.is_none_or(char::is_whitespace) && after.is_none_or(char::is_whitespace);
            if stands {
                alone.insert(word.to_owned());
            }
            if !(stands && word.bytes().all(|b| b.is_ascii_digit())) {
                before_numbers = word
                    .chars()
                    .any(char::is_alphabetic)
                    .then(|| word.to_owned());
            }
            if !words.iter().any(|w| w == word) {
                words.push(word.to_owned());
            }
            open = (span.end == text.len()).then(|| word.to_owned());
        });
        if words.is_empty() || length > 12 {
            return Ok(typed);
        }
        typed.asked.clone_from(&words);
        if !crate::plant("typing-discards-word-probes") {
            self.probes
                .get_or_init(|| pieces::Probes::new(&self.reader, self.summary.documents));
        }
        self.with_words("", |views, _, _, totals| {
            // At most 16 longer words, or none of them.
            let begun = |prefix: &str| -> Result<Option<BTreeSet<String>>> {
                let mut found = BTreeSet::new();
                for view in views {
                    found.extend(view.piece.starting_terms(prefix).map_err(word_error)?);
                    if found.len() > 16 {
                        return Ok(None);
                    }
                }
                Ok(Some(found))
            };
            let present = |words: &[&str]| {
                jsr_wordindex::live_word_presence(views, words).map_err(word_error)
            };
            // Three letters begin a longer word, and two Korean syllables: a syllable is two or
            // three letters, and most nouns are two of them with an ending written on ("예산을").
            let begins_word = |w: &String| {
                w.chars().count() >= 3 && w.chars().any(char::is_alphabetic)
                    || w.chars().count() == 2
                        && w.chars().all(|c| matches!(c, '가'..='힣'))
                        && !crate::plant("typed-korean-needs-three")
            };
            let mut last = open.clone().filter(begins_word);
            // "maler 1428": a word no file holds whole keeps its longer words
            // ("Malerbetrieb") when only numbers were typed after it.
            if last.is_none()
                && open.as_ref().is_some_and(|w| alone.contains(w))
                && let Some(word) = before_numbers.clone().filter(begins_word)
                && !crate::plant("typed-numbers-end-word-starts")
                && !present(&[word.as_str()])?[0]
            {
                last = Some(word);
            }
            let mut starts = match &last {
                Some(last) => begun(last)?,
                None => Some(BTreeSet::new()),
            };
            // In how many files that still exist. The vocabulary also has words only
            // removed files held.
            let counts = |words: &[&str]| -> Result<Vec<u64>> {
                let counts = jsr_wordindex::document_frequencies(views, words);
                let larger = |[names, texts]: [u64; 2]| names.max(texts);
                Ok(counts
                    .map_err(word_error)?
                    .into_iter()
                    .map(larger)
                    .collect())
            };
            // Longer words, even too many of them, already answer an unfinished one.
            let answered = match &starts {
                Some(all) => {
                    let all: Vec<_> = all.iter().map(String::as_str).collect();
                    present(&all)?.into_iter().any(|held| held)
                        || crate::plant("typed-counts-removed")
                }
                None => true,
            };
            let common = (totals.documents / 20).max(20);
            let mut free = 32 - words.len() - starts.as_ref().map_or(0, BTreeSet::len);
            // A replaced question is not asked again after it said so once.
            let stopped = std::cell::Cell::new(false);
            let live = || {
                let on = !stopped.get() && current();
                stopped.set(!on);
                on
            };
            // The held words that differ from a plain word only by marks. None
            // when the lookup was interrupted or too broad.
            let marked = |word: &str| -> Result<Option<Vec<String>>> {
                // "كتاب" and "کتاب" both find كِتَابٌ: reading marks and the two kafs and
                // yehs are no part of what a person typing means.
                if let Some(plain) = jsr_tokenize::unpointed(word)
                    && (3..=32).contains(&plain.letters.len())
                    && !crate::plant("typed-keeps-vowel-marks")
                {
                    let columns: Vec<&[char]> = plain.letters.iter().map(Vec::as_slice).collect();
                    return jsr_wordindex::live_marked_spellings_while(
                        views,
                        &columns,
                        plain.marks,
                        word,
                        live,
                    )
                    .map_err(word_error);
                }
                let Some(plain) =
                    jsr_tokenize::unmarked(word).filter(|p| (3..=32).contains(&p.len()))
                else {
                    return Ok(Some(Vec::new()));
                };
                let columns: Vec<_> = plain
                    .bytes()
                    .filter_map(jsr_tokenize::unmarked_latin_letter)
                    .collect();
                let mut found = jsr_wordindex::live_spellings_while(views, &columns, word, live)
                    .map_err(word_error)?;
                if found.as_ref().is_some_and(Vec::is_empty) && !crate::plant("typed-skips-dj") {
                    let variants = if crate::plant("typed-reads-only-initial-dj") {
                        jsr_tokenize::initial_dj(&plain).into_iter().collect()
                    } else {
                        jsr_tokenize::dj_spellings(&plain)
                    };
                    let mut all = BTreeSet::new();
                    for dj in variants {
                        match jsr_wordindex::live_spellings_while(views, &dj, word, live)
                            .map_err(word_error)?
                        {
                            Some(more) => all.extend(more),
                            None => return Ok(None),
                        }
                    }
                    found = Some(all.into_iter().collect());
                }
                Ok(found)
            };
            // "electricity bill" also finds a Stromrechnung and "kündigung" a
            // notice of termination, below every file holding the typed word.
            let mut translated = BTreeSet::new();
            if !crate::plant("other-language-skipped") {
                let found = other_language::of(&words);
                let forms: Vec<&str> = found
                    .iter()
                    .flat_map(|(_, f)| f)
                    .map(String::as_str)
                    .collect();
                let mut held = present(&forms)?.into_iter();
                for (word, forms) in &found {
                    let kept: Vec<&String> =
                        forms.iter().filter(|_| held.next() == Some(true)).collect();
                    for other in kept.into_iter().take(3) {
                        if typed.below.iter().any(|(w, o)| w == word && o == other) {
                            continue;
                        }
                        if !typed.shown.contains(other) {
                            if free == 0 {
                                break;
                            }
                            free -= 1;
                            typed.shown.push(other.clone());
                        }
                        typed.alike.push((word.clone(), other.clone()));
                        typed.below.push((word.clone(), other.clone()));
                        typed.foreign.push(other.clone());
                        translated.insert(word.clone());
                    }
                }
            }
            let asked: Vec<_> = words.iter().map(String::as_str).collect();
            for (word, held) in words.iter().zip(present(&asked)?) {
                if !current() {
                    return Ok(typed);
                }
                let unfinished = last.as_ref() == Some(word);
                // "3" also finds "03" and "003", the way lectures, sheets and
                // invoices are numbered, as the typed word itself; never 30.
                if !crate::plant("typed-numbers-as-typed") && alone.contains(word) {
                    let padded: Vec<String> = zero_paddings(word)
                        .into_iter()
                        .filter(|form| !words.contains(form))
                        .collect();
                    let asked: Vec<_> = padded.iter().map(String::as_str).collect();
                    for (form, held) in padded.iter().zip(present(&asked)?) {
                        if held && free > 0 {
                            free -= 1;
                            typed.base.push(' ');
                            typed.base.push_str(form);
                            typed.shown.push(form.clone());
                            typed.alike.push((word.clone(), form.clone()));
                        }
                    }
                }
                // "malaga" also finds Málaga and "mueller" Müller, below every
                // file that holds the word as typed (see `Typed::below`).
                if held
                    && free > 0
                    && word.chars().count() >= 3
                    && word.chars().all(char::is_alphabetic)
                    && !crate::plant("typed-folds-only-absent")
                {
                    let mut spellings = forms::spellings(word);
                    // "kraemer" also finds "Kramer", as a scan may read "Krämer".
                    if !crate::plant("typed-folds-umlauts-once") {
                        let plain: Vec<String> = spellings
                            .iter()
                            .filter_map(|form| jsr_tokenize::unmarked(form))
                            .filter(|plain| plain != word && !spellings.contains(plain))
                            .collect();
                        spellings.extend(plain);
                    }
                    let asked: Vec<_> = spellings.iter().map(String::as_str).collect();
                    let mut others: Vec<String> = spellings
                        .iter()
                        .zip(present(&asked)?)
                        .filter(|(_, held)| *held)
                        .map(|(form, _)| form.clone())
                        .collect();
                    others.extend(marked(word)?.unwrap_or_default());
                    if stopped.get() {
                        return Ok(typed);
                    }
                    for other in others {
                        if free > 0
                            && !words.contains(&other)
                            && !typed.below.iter().any(|(_, o)| *o == other)
                        {
                            free -= 1;
                            typed.shown.push(other.clone());
                            typed.alike.push((word.clone(), other.clone()));
                            typed.below.push((word.clone(), other));
                        }
                    }
                }
                if held && !crate::plant("typed-widens-held-words")
                    || unfinished && answered
                    || word.chars().count() < 3
                    || !word.chars().all(char::is_alphabetic)
                    || crate::plant("typed-ignores-forms")
                    || !crate::plant("typo-ignores-recorded-path") && in_recorded_names(word)?
                {
                    continue;
                }
                let found = forms::of(word);
                let forms: Vec<_> = found
                    .spellings
                    .iter()
                    .chain(&found.endings)
                    .filter(|form| !words.contains(form))
                    .map(String::as_str)
                    .collect();
                let form_counts = counts(&forms)?;
                let mut other_spelling = form_counts.iter().any(|n| *n > 0);
                for (form, files) in forms.iter().zip(form_counts) {
                    // "notes" must not bring every file with "not".
                    let many = files > common && form.chars().count() == 3;
                    if files == 0 || many || free == 0 {
                        continue;
                    }
                    free -= 1;
                    typed.forms = true;
                    typed.base.push(' ');
                    typed.base.push_str(form);
                    typed.shown.push((*form).to_owned());
                    typed.alike.push((word.clone(), (*form).to_owned()));
                }
                // "fotos vom kindergeburtstag", "nebenkosten 2024": a word no
                // file holds, typed beside other words and not the unfinished
                // last one, also finds its longer words
                // ("Nebenkostenabrechnung"), else the held end of its compound
                // ("Geburtstag"), as its forms. A finished word typed alone
                // keeps to what it finds. The unfinished last word has its
                // longer words already: with none, the end of its compound.
                let ends_only = unfinished && starts.as_ref().is_some_and(BTreeSet::is_empty);
                // "maler 1428" gives the word before the numbers its longer
                // words already.
                let before_trailing = open
                    .as_ref()
                    .is_some_and(|w| alone.contains(w) && w.bytes().all(|b| b.is_ascii_digit()))
                    && before_numbers.as_ref() == Some(word);
                if (!unfinished
                    && !before_trailing
                    && (words.len() > 1 || crate::plant("typed-alone-word-grows"))
                    || ends_only)
                    && !other_spelling
                    && free > 0
                    && word.chars().count() >= 4
                    && !crate::plant("typed-absent-word-alone")
                {
                    let longer: Vec<String> = if ends_only {
                        Vec::new()
                    } else {
                        begun(word)?.unwrap_or_default().into_iter().collect()
                    };
                    let longer: Vec<String> = longer
                        .into_iter()
                        .filter(|w| w != word && !words.contains(w))
                        .collect();
                    let mut held_forms = Vec::new();
                    if !longer.is_empty() && longer.len() <= free.min(8) {
                        held_forms = longer;
                    } else if longer.is_empty() {
                        let chars: Vec<char> = word.chars().collect();
                        for cut in 1..chars.len() {
                            let tail: String = chars[cut..].iter().collect();
                            let size = chars.len() - cut;
                            if size < 6 || 2 * size < chars.len() {
                                break;
                            }
                            if present(&[tail.as_str()])?[0] || in_recorded_names(&tail)? {
                                held_forms.push(tail);
                                break;
                            }
                        }
                    }
                    for form in held_forms {
                        if free == 0 {
                            break;
                        }
                        free -= 1;
                        other_spelling = true;
                        typed.forms = true;
                        typed.base.push(' ');
                        typed.base.push_str(&form);
                        typed.shown.push(form.clone());
                        typed.alike.push((word.clone(), form));
                    }
                }
                if unfinished {
                    for prefix in &found.spellings {
                        let more = begun(prefix)?;
                        starts = starts.zip(more).map(|(mut all, more)| {
                            all.extend(more);
                            all
                        });
                    }
                    starts = starts.filter(|all| all.len() <= free.min(16));
                    typed.forms |= starts.as_ref().is_some_and(|all| !all.is_empty());
                }
                // Missing marks are a reading alternative, not a rewrite of a
                // person's name. Existing spellings, exact recorded paths,
                // quoted searches and ordinary identifier queries stay literal.
                if free > 0
                    && !other_spelling
                    && (word.bytes().all(|c| c.is_ascii_lowercase())
                        || !crate::plant("typed-keeps-marked-words"))
                {
                    let alternatives = marked(word)?;
                    if stopped.get() {
                        return Ok(typed);
                    }
                    if let Some(alts) = alternatives
                        && !alts.is_empty()
                        && alts.len() <= free
                    {
                        other_spelling = true;
                        for alt in alts {
                            if !words.contains(&alt) {
                                free -= 1;
                                typed.forms = true;
                                typed.base.push(' ');
                                typed.base.push_str(&alt);
                                typed.alike.push((word.clone(), alt.clone()));
                                typed.shown.push(alt);
                            }
                        }
                    }
                }
                if free > 0
                    && (!other_spelling || crate::plant("typed-guesses-over-other-form"))
                    && (!unfinished || starts.as_ref().is_some_and(BTreeSet::is_empty))
                    && !translated.contains(word)
                    && let Some(other) = self.spellings.unique(word, views, current)?
                {
                    free -= 1;
                    typed.base.push(' ');
                    typed.base.push_str(&other);
                    typed.alike.push((word.clone(), other.clone()));
                    typed.corrections.push((word.to_owned(), other));
                }
                if length == 1
                    && !typed.forms
                    && typed.corrections.is_empty()
                    && starts.as_ref().is_some_and(BTreeSet::is_empty)
                    && text.trim().eq_ignore_ascii_case(word)
                    && let Some((phrase, places)) = self.printed_pair(word, views, current)?
                {
                    typed.base = phrase;
                    typed.printed = Some(places);
                    typed.forms = true;
                }
            }
            if free > 0
                && length == words.len()
                && !crate::plant("typed-skips-joined")
                && let Some(joined) = self.joined_word(text, &words, views, current)?
            {
                typed.forms = true;
                typed.base.push(' ');
                typed.base.push_str(&joined);
                for word in &words[..2] {
                    typed.alike.push((word.clone(), joined.clone()));
                }
                typed.joined = Some((joined, words.get(2).cloned()));
            }
            typed.broad = starts.is_none();
            typed.starts = starts
                .filter(|all| !all.is_empty())
                .map(|all| all.iter().fold(typed.base.clone(), |q, w| q + " " + w));
            Ok(typed)
        })
    }

    fn with_words<T>(
        &self,
        query: &str,
        search: impl FnOnce(&[View<'_>], CitationQuery, bool, Totals) -> Result<T>,
    ) -> Result<T> {
        let names = self.reader.pieces()?;
        let probes = self
            .probes
            .get()
            .filter(|cache| cache.valid_for(&self.reader));
        let sources: Vec<_> = names
            .iter()
            .enumerate()
            .map(|(i, (n, l))| {
                let mut source = StoredPiece::new(&self.reader, n.clone(), *l);
                source.probes = probes.zip(u16::try_from(i).ok());
                source
            })
            .collect();
        let pieces: Vec<_> = sources
            .iter()
            .map(|s| Piece::open(s, Limits::default()).map_err(word_error))
            .collect::<Result<_>>()?;
        let deaths: Vec<_> = names
            .iter()
            .map(|(n, _)| Marked::new(&self.reader, n, &self.marks))
            .collect::<Result<_>>()?;
        let views: Vec<_> = pieces
            .iter()
            .zip(&deaths)
            .map(|(piece, dead)| View { piece, dead })
            .collect();
        let (query, cut) = parse(query, Some((&views, self.summary.documents)))?;
        search(
            &views,
            query,
            cut,
            Totals {
                documents: self.summary.documents,
                field_lengths: self.summary.lengths,
            },
        )
    }
    /// Search the pinned commit with a supplied vector and maker. Allowed IDs are the place
    /// keys of the commit, independent of word piece membership.
    pub fn search_meaning(
        &self,
        question: &[f32],
        maker: &str,
        allowed: Option<&BTreeSet<Vec<u8>>>,
        limit: usize,
    ) -> Result<Vec<Hit>> {
        let (hits, ()) = self.meaning_shown(allowed, limit, |limit| {
            jsr_meaning::search(self, question, maker, allowed, limit)
                .map(|hits| (hits, ()))
                .map_err(crate::meaning::engine_error)
        })?;
        self.meaning_hits(hits, None)
    }

    pub fn search_meaning_code(
        &self,
        question: &[f32],
        maker: &str,
        allowed: Option<&BTreeSet<Vec<u8>>>,
        limit: usize,
    ) -> Result<(Vec<Hit>, CodeCounts)> {
        let (hits, counts) = self.meaning_shown(allowed, limit, |limit| {
            jsr_meaning::search_code(self, question, maker, allowed, limit)
                .map_err(crate::meaning::engine_error)
        })?;
        Ok((self.meaning_hits(hits, None)?, counts))
    }

    /// Search by meaning, using the question's words too when choosing cited lines.
    pub fn search_meaning_query(
        &self,
        question: &[f32],
        maker: &str,
        query: &str,
        limit: usize,
        exact: bool,
    ) -> Result<(Vec<Hit>, Option<CodeCounts>)> {
        self.search_meaning_filtered(question, maker, query, limit, exact, Within::default())
    }

    pub fn search_meaning_filtered(
        &self,
        question: &[f32],
        maker: &str,
        query: &str,
        limit: usize,
        exact: bool,
        within: Within<'_>,
    ) -> Result<(Vec<Hit>, Option<CodeCounts>)> {
        let allowed = within.allowed;
        let (mut hits, counts) = self.meaning_shown(allowed, limit, |limit| {
            if exact {
                jsr_meaning::search(self, question, maker, allowed, limit).map(|hits| (hits, None))
            } else {
                jsr_meaning::search_code(self, question, maker, allowed, limit)
                    .map(|(hits, counts)| (hits, Some(counts)))
            }
            .map_err(crate::meaning::engine_error)
        })?;
        if let Some(mails) = within
            .mails
            .filter(|_| !crate::plant("meaning-by-any-mail-of-the-box"))
        {
            hits = self.of_these_mails(question, maker, hits, mails)?;
        }
        let (mut query, _) = parse(query, None)?;
        query.mails = within.mails.cloned();
        Ok((self.meaning_hits(hits, Some(&query.compile()))?, counts))
    }

    /// Measure one meaning search over every folder using a supplied question vector.
    pub fn measure_meaning(
        &self,
        question: &[f32],
        limit: usize,
        exact: bool,
    ) -> Result<(SearchFigures, CodeCounts)> {
        let mut figures = SearchFigures::default();
        let maker = jsr_meaning::MAKER;
        let result = if exact {
            jsr_meaning::search_with_figures::<true, _>(
                self,
                question,
                maker,
                None,
                limit,
                &mut figures,
            )
            .map(|hits| (hits, CodeCounts::default()))
        } else {
            jsr_meaning::search_code_with_figures::<true, _>(
                self,
                question,
                maker,
                None,
                limit,
                &mut figures,
            )
        };
        let (hits, counts) = result.map_err(crate::meaning::engine_error)?;
        let _hits = self.meaning_hits(hits, None)?;
        figures.finish_hits();
        Ok((figures, counts))
    }

    /// The hits, a mailbox by the nearest passage of its mails of the days asked for: another one
    /// was nearer over all of it. Without such a passage it is no hit.
    fn of_these_mails(
        &self,
        question: &[f32],
        maker: &str,
        mut hits: Vec<jsr_meaning::Hit>,
        mails: &MailDays,
    ) -> Result<Vec<jsr_meaning::Hit>> {
        let mut again = BTreeMap::new();
        for hit in &hits {
            let Some(asked) = mails.of(&hit.place) else {
                continue;
            };
            let bytes = self.reader.get(&hit.place)?;
            let Some(served) = bytes
                .map(|b| Place::decode(&b))
                .transpose()?
                .and_then(|p| p.served)
            else {
                continue;
            };
            let answer = run::stored_answer(&self.reader, &served.record)?;
            let text = answer.text()?;
            let map = answer.string(crate::messages::PART)?;
            let (breaks, heads) = crate::messages::mailbox(map, text);
            if heads.is_empty() {
                continue;
            }
            let parts = asked.parts(text, &breaks, &heads);
            if !mail_days::Asked::speaks(&parts, &hit.range) {
                again.insert(hit.place.clone(), parts);
            }
        }
        if again.is_empty() {
            return Ok(hits);
        }
        let limit = hits.len();
        hits.retain(|hit| !again.contains_key(&hit.place));
        let wanted = |place: &[u8], passage: &std::ops::Range<usize>| {
            again
                .get(place)
                .is_some_and(|parts| mail_days::Asked::speaks(parts, passage))
        };
        let places = again.keys().cloned().collect();
        hits.extend(
            jsr_meaning::search_parts(self, question, maker, &places, wanted)
                .map_err(crate::meaning::engine_error)?,
        );
        hits.sort_by(|a, b| b.score.total_cmp(&a.score));
        hits.truncate(limit);
        Ok(hits)
    }

    fn meaning_hits(
        &self,
        hits: Vec<jsr_meaning::Hit>,
        query: Option<&CompiledQuery<'_>>,
    ) -> Result<Vec<Hit>> {
        hits.into_iter()
            .map(|hit| {
                self.hit(
                    &hit.place,
                    hit.score,
                    Some(MatchedPassage {
                        range: hit.range,
                        over_limit: hit.over_limit,
                    }),
                    query,
                )
            })
            .collect()
    }

    fn hit(
        &self,
        key: &[u8],
        score: f64,
        passage: Option<MatchedPassage>,
        query: Option<&CompiledQuery<'_>>,
    ) -> Result<Hit> {
        let p = self
            .reader
            .get(key)?
            .ok_or_else(|| damage("live hit has no place"))
            .and_then(|b| Place::decode(&b))?;
        let served = p
            .served
            .as_ref()
            .ok_or_else(|| damage("hit has no served version"))?;
        run::with_answer(&self.reader, &served.record, |record, maker| {
            let parts = record.as_ref().map_or(&[][..], |r| r.parts.as_slice());
            let part = |name: &str| parts.iter().find(|p| p.name == name).map(|p| p.bytes);
            let (title, body, marks) = (part("field-title"), part("text"), part("marks"));
            let locations = field(part("field-locations"))?.filter(|_| self.resolve_source_maps);
            // A saved range at a reader cutoff can end midway through the original cell.
            let full_reading = locations.is_some() && part("outcome") == Some(b"full");
            let messages = field(part(crate::messages::PART))?;
            let notes = field(part("notes"))?.unwrap_or_default();
            let evidence = part("evidence");

            let path = model::path_bytes(key)?;
            let folder = self.folder(key)?;
            let mut hit = Hit {
                recognized_by: if p.reader_record.is_empty() {
                    None
                } else {
                    run::ledger::served_model(&self.reader, &served.record)?
                },
                path: String::from_utf8_lossy(&path).into_owned(),
                path_hex: std::str::from_utf8(&path).is_err().then(|| hex(&path)),
                folder: String::from_utf8_lossy(&folder.path).into_owned(),
                folder_hex: std::str::from_utf8(&folder.path)
                    .is_err()
                    .then(|| hex(&folder.path)),
                score,
                title: field(title)?.map(str::to_owned),
                fingerprint: hex(&served.fingerprint),
                record: hex(&served.record),
                commit: self.reader.commit_number(),
                kind: p.kind,
                size: p.size,
                changed: served.mtime,
                path_bytes: path,
                folder_bytes: folder.path.clone(),
                passage,
                lines: Vec::new(),
                mails_from: None,
                head: Vec::new(),
            };
            let text = field(body)?.unwrap_or("");
            if !maker.starts_with("mbox ") {
                hit.head = head_lines(text);
            }
            hit.mails_from = record.as_ref().and_then(|r| mails_from(r, text));
            let mails = query.and_then(|query| query.mails?.of(key));
            hit.cite(
                marks,
                (locations, full_reading, messages, mails),
                notes,
                text,
                maker,
                query,
            )?;
            if self.resolve_source_maps
                && let Some(record) = record.as_ref()
            {
                crate::locations::scan::locate(
                    &self.reader,
                    &p.reader_record,
                    record,
                    text,
                    &mut hit.lines,
                )?;
            }
            let hidden = crate::unseen::ranges(evidence, text);
            for line in &mut hit.lines {
                let span = line.start..line.start + line.text.len();
                line.unseen = crate::unseen(text, span, &hidden);
            }
            Ok(hit)
        })
    }
    /// Order of answers with equal scores and of the dump: path inside the folder, then the
    /// folder's path. A piece identity is a big-endian folder number, '/', and that path.
    fn compare_identities(&self, a: &[u8], b: &[u8]) -> std::cmp::Ordering {
        if crate::plant("folder-number-order") {
            return a.cmp(b);
        }
        let folder_path = |identity: &[u8]| {
            identity
                .get(..8)
                .and_then(|bytes| <[u8; 8]>::try_from(bytes).ok())
                .and_then(|bytes| {
                    self.folders
                        .iter()
                        .find(|f| f.id == u64::from_be_bytes(bytes))
                })
                .map(|f| f.path.as_slice())
        };
        a.get(9..)
            .cmp(&b.get(9..))
            .then_with(|| folder_path(a).cmp(&folder_path(b)))
    }
    fn folder(&self, key: &[u8]) -> Result<&Folder> {
        let b = key.get(1..9).ok_or_else(|| damage("place folder"))?;
        let id = u64::from_be_bytes(b.try_into().map_err(|_| damage("place folder"))?);
        self.folders
            .iter()
            .find(|f| f.id == id)
            .ok_or_else(|| damage("place folder is missing"))
    }
    fn each(&self, ordered: bool, mut f: impl FnMut(&[u8], Place) -> Result<()>) -> Result<()> {
        let prefixes = if ordered {
            self.folders
                .iter()
                .map(|folder| model::place_prefix(folder.id))
                .collect()
        } else {
            vec![b"p".to_vec()]
        };
        for prefix in prefixes {
            let end = model::end(&prefix);
            self.each_range(prefix, end, &mut f)?;
        }
        Ok(())
    }
    fn each_range(
        &self,
        first: Vec<u8>,
        after: Vec<u8>,
        mut f: impl FnMut(&[u8], Place) -> Result<()>,
    ) -> Result<()> {
        let mut page = crate::run::Page::new(first, after);
        while let Some((k, b)) = page.next(&self.reader)? {
            f(&k, Place::decode(&b)?)?;
        }
        Ok(())
    }
    /// All recorded places in list order, including ones with no served text.
    /// Whether a recorded mailbox holds a mail sent on a day in `from..to` (`YYYYMMDD`):
    /// a mailbox copied today, or changed by a newer mail, is not a mail of every day.
    pub fn mailbox_holds_days(&self, root: &[u8], path: &[u8], from: u32, to: u32) -> Result<bool> {
        let Ok((_, place)) = self.ranked_place(root, path) else {
            return Ok(false);
        };
        let Some(served) = place.served else {
            return Ok(false);
        };
        let Some(stretches) = self.mail_words.get(&self.reader, &served.record)? else {
            return Ok(false);
        };
        Ok(stretches.mails.iter().any(|mail| {
            mail.date.as_deref().is_some_and(|date| {
                let digits: String = date.chars().filter(char::is_ascii_digit).collect();
                digits.len() == 8
                    && digits
                        .parse::<u32>()
                        .is_ok_and(|day| (from..to).contains(&day))
            })
        }))
    }

    /// The folder and path a place's key stands for.
    pub fn place_of(&self, key: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
        Ok((self.folder(key)?.path.clone(), model::path_bytes(key)?))
    }

    pub fn visit_places<'a>(
        &'a self,
        mut visit: impl FnMut(&'a Folder, Vec<u8>, Place),
    ) -> Result<()> {
        self.each(true, |key, mut place| {
            let folder = self.folder(key)?;
            // A root may be known away before individual saved places have been updated.
            place.seen &= folder.seen;
            visit(folder, model::path_bytes(key)?, place);
            Ok(())
        })
    }

    /// One saved field of each of these reader records, as text: none where
    /// the record or the field is not there.
    pub fn saved_fields(&self, records: &[Vec<u8>], name: &str) -> Result<Vec<Option<String>>> {
        let mut out = vec![None; records.len()];
        self.reader.inspect_records(records, |i, record| {
            out[i] = record
                .parts
                .iter()
                .find(|part| part.name == name)
                .and_then(|part| std::str::from_utf8(part.bytes).ok())
                .map(str::to_owned);
        })?;
        Ok(out)
    }

    /// The directions of pictures by content, where the picture model made one: of its first
    /// page, or of a frame of a video.
    pub fn looks(&self, wanted: &[([u8; 32], u32)]) -> Result<Vec<Option<Vec<u8>>>> {
        let keys = wanted
            .iter()
            .map(|(content, page)| jsr_record::Look::key(*content, *page, jsr_look::MAKER))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| damage(e.0))?;
        let mut out = vec![None; keys.len()];
        self.reader.inspect_records(&keys, |i, record| {
            if let Ok(Some(jsr_record::Look::Values(values))) = record.look() {
                out[i] = Some(values.to_vec());
            }
        })?;
        Ok(out)
    }

    /// At which second of the video with this reader record its frame `n` stands.
    pub fn frame_second(&self, record: &[u8], n: u32) -> Result<Option<f64>> {
        let seconds = self.video_seconds(&[record.to_vec()])?;
        let seconds = seconds.into_iter().next().flatten();
        Ok(seconds.map(|seconds| jsr_scans::film::moment(seconds, n)))
    }

    /// How long the videos with these reader records are.
    pub fn video_seconds(&self, records: &[Vec<u8>]) -> Result<Vec<Option<f64>>> {
        let saved = self.saved_fields(records, "field-video")?.into_iter();
        let seconds = |text: String| text.strip_prefix("seconds ")?.parse::<f64>().ok();
        Ok(saved.map(|text| text.and_then(seconds)).collect())
    }

    pub fn list(&self, out: &mut dyn Write) -> Result<()> {
        for f in &self.folders {
            let mut json = folder_json(f)?;
            if self.summary.recognition.recognized
                + self.summary.recognition.waiting
                + self.summary.recognition.failed
                != 0
            {
                json.pop();
                json.push_str(&format!(
                    ",\"recognition\":{}}}",
                    self.summary.recognition.json()
                ));
            }
            writeln!(out, "{json}")?;
        }
        self.each(true, |key, p| {
            writeln!(out, "{}", self.place_obj(key, &p)?.finish())?;
            Ok(())
        })
    }
    /// One place as `list` shows it: the folder and path, with hex for non-text bytes.
    fn place_obj(&self, key: &[u8], p: &Place) -> Result<Obj> {
        let path = model::path_bytes(key)?;
        let folder = self.folder(key)?;
        let fp = p.served.as_ref().map(|s| hex(&s.fingerprint));
        let record = p.served.as_ref().map(|s| hex(&s.record));
        let state = p.served.as_ref().and_then(|s| s.meaning.as_ref());
        let last_try = p.served.as_ref().and_then(|s| s.meaning_last_try.as_ref());
        Ok(path_fields(
            path_fields(Obj::new().str("type", "place"), "folder", &folder.path),
            "path",
            &path,
        )
        .int("size", p.size)
        .raw("mtime", &p.mtime.to_string())
        .str("kind", &p.kind)
        .opt_str("fingerprint", fp.as_deref())
        .str("outcome", &p.outcome)
        .opt_str("record", record.as_deref())
        .bool("seen", p.seen && folder.seen)
        .raw("recognition", &p.recognition.json())
        .raw(
            "meaning",
            &state.filter(|s| s.current()).map_or_else(
                || "null".to_owned(),
                |s| {
                    let groups: Vec<_> = s.groups.iter().map(|g| hex(g)).collect();
                    let label = if s.prefix() && !crate::plant("meaning-list-hides-partial") {
                        Obj::new().bool("partial", true)
                    } else {
                        Obj::new()
                    };
                    label
                        .str("maker", &s.maker)
                        .int("cut", u64::from(s.cut))
                        .int("passages", s.passages)
                        .int("over_limit", s.over_limit)
                        .strs("groups", groups.iter().map(String::as_str))
                        .finish()
                },
            ),
        )
        .bool(
            "meaning_parked",
            state.is_some_and(|s| s.cut != jsr_meaning::cut_version() && !s.prefix()),
        )
        .raw(
            "meaning_last_try",
            &last_try.map_or_else(
                || "null".to_owned(),
                |t| {
                    Obj::new()
                        .str("maker", &t.maker)
                        .int("cut", u64::from(t.cut))
                        .str("reason", &t.reason)
                        .finish()
                },
            ),
        ))
    }
    /// The text a place serves, as search reads it: the stored text of its serving record,
    /// empty for a `no-text` reading. None when no record serves, the serving record is of a
    /// kind or form this program does not use, or the reading gave no text (a failure).
    fn served_text(&self, p: &Place) -> Result<Option<Vec<u8>>> {
        self.read_served_text(p, |text, _| text.as_bytes().to_vec())
    }

    fn read_served_text<T: Default>(
        &self,
        p: &Place,
        read: impl FnOnce(&str, &jsr_record::Record) -> T,
    ) -> Result<Option<T>> {
        let Some(served) = &p.served else {
            return Ok(None);
        };
        let bytes = self
            .reader
            .record(&served.record)?
            .ok_or_else(|| damage("serving record is missing"))?;
        let r = jsr_record::Record::read(&bytes, bytes.len(), Some(&served.record))?;
        if !r.known() {
            return Ok(None);
        }
        if let Some(text) = r.text().map_err(|e| damage(e.to_string()))? {
            return Ok(Some(read(text, &r)));
        }
        let no_text = r
            .parts
            .iter()
            .any(|part| part.name == "outcome" && part.bytes == b"no-text");
        // Preserve the saved page evidence even when a direct picture has no words.
        if no_text && p.kind == "picture" {
            return Ok(Some(read("", &r)));
        }
        Ok(no_text.then(T::default))
    }

    /// The recorded folders' paths, in native path byte order.
    pub fn recorded_paths(&self) -> Result<Vec<std::path::PathBuf>> {
        self.folders
            .iter()
            .map(|f| Ok(jsr_sys::os_string(&f.path)?.into()))
            .collect()
    }
    /// The recorded folder with exactly these path bytes.
    pub fn recorded_folder(&self, path: &[u8]) -> Option<&Folder> {
        self.folders.iter().find(|f| f.path == path)
    }
    /// Look up the listing behind a ranked identity, without reading its text.
    pub fn ranked_place(&self, root: &[u8], path: &[u8]) -> Result<(&Folder, Place)> {
        let folder = self
            .recorded_folder(root)
            .ok_or_else(|| damage("ranked folder missing"))?;
        let key = model::place_key(folder.id, path);
        if model::path_bytes(&key)? != path {
            return Err(damage("invalid ranked path"));
        }
        let kept = self.places.borrow().places.get(&key).cloned();
        let mut place = match kept {
            Some(place) => place,
            None => {
                let bytes = self
                    .reader
                    .get(&key)?
                    .ok_or_else(|| damage("ranked place missing"))?;
                let place = Place::decode(&bytes)?;
                self.places
                    .borrow_mut()
                    .keep(key, place.clone(), bytes.len(), PLACES_BYTES);
                place
            }
        };
        place.seen &= folder.seen;
        Ok((folder, place))
    }

    /// Skip large records before reading any body for similarity comparison.
    pub fn comparison_text(&self, place: &Place, max_bytes: u64) -> Result<Option<String>> {
        let Some(served) = &place.served else {
            return Ok(None);
        };
        if run::record_size(&self.reader, &served.record)? > max_bytes {
            return Ok(None);
        }
        self.read_served_text(place, |text, _| text.to_owned())
    }

    /// One place by its folder and its path inside it (parts joined by `/`), read with one
    /// table lookup and no access to the source: its `list` row with the commit, and its
    /// served text with the ranges of it that the original's normal view does not show. None
    /// when the folder holds no such place.
    pub fn text_of(
        &self,
        folder: &Folder,
        path: &[u8],
    ) -> Result<Option<(String, Option<ServedText>)>> {
        Ok(self
            .text_for_reading(folder, path, None)?
            .map(|(row, item)| (row, item.map(|(served, _)| served))))
    }

    /// The same pinned record read once, optionally including a bounded sheet view.
    pub fn text_for_reading(
        &self,
        folder: &Folder,
        path: &[u8],
        focus: Option<SheetFocus>,
    ) -> Result<Option<(String, Option<DisplayText>)>> {
        self.display_file(folder, path, focus, false)
    }

    /// The reading view may request properties from the same served record.
    pub fn display_file(
        &self,
        folder: &Folder,
        path: &[u8],
        focus: Option<SheetFocus>,
        with_properties: bool,
    ) -> Result<Option<(String, Option<DisplayText>)>> {
        self.text_place(folder, path, |p| {
            self.read_served_text(p, |text, record| {
                let evidence = record.parts.iter().find(|part| part.name == "evidence");
                let hidden = crate::unseen::ranges(evidence.map(|part| part.bytes), text);
                let excerpt = focus.and_then(|f| sheet::excerpt(record, text, &hidden, f));
                let saved_field = |name| {
                    property_value(
                        record
                            .parts
                            .iter()
                            .find(|part| part.name == name)
                            .map(|p| p.bytes),
                    )
                };
                let (creator, mail_from) =
                    source_properties(&p.kind, with_properties, || saved_field("field-author"));
                // Only this standalone reader saves its outer Subject here; a missing
                // field must never be filled from the first line or an attached message.
                let mail_subject = mail_from.is_some().then(|| saved_field("field-title"));
                // A scheduled recency recheck does not change the pinned saved reading.
                let mail = record.maker.starts_with(b"mbox ") || record.maker.starts_with(b"pst ");
                let calendar = record.maker.starts_with(b"calendar ");
                let checked_source = (mail || calendar)
                    && folder.seen
                    && p.seen
                    && p.outcome == "full"
                    && p.served
                        .as_ref()
                        .is_some_and(|s| s.size == p.size && s.mtime == p.mtime)
                    && record.kind == "text"
                    && record.form == 1
                    && record
                        .parts
                        .iter()
                        .any(|part| part.name == "outcome" && part.bytes == b"full");
                let mails_from = mails_from(record, text);
                let read_as_mailbox = checked_source
                    && mail
                    && [jsr_extract::Kind::Mbox, jsr_extract::Kind::Pst]
                        .iter()
                        .any(|k| record.maker == k.maker().as_bytes());
                let event_location = (checked_source
                    && calendar
                    && record.maker == jsr_extract::Kind::Calendar.maker().as_bytes())
                .then(|| {
                    record
                        .parts
                        .iter()
                        .find(|p| p.name == "field-event-location")
                })
                .flatten()
                .and_then(|part| std::str::from_utf8(part.bytes).ok())
                .filter(|s| !s.is_empty() && s.len() <= 512)
                .map(str::to_owned);
                (
                    (text.as_bytes().to_vec(), hidden),
                    DisplayContext {
                        mails_from,
                        sheet: excerpt,
                        read_as_mailbox,
                        picture_pages: if with_properties
                            && p.kind == "picture"
                            && p.recognition
                                .recognized
                                .saturating_add(p.recognition.waiting)
                                .saturating_add(p.recognition.failed)
                                > 1
                        {
                            picture_pages::saved_picture_pages(record)
                        } else {
                            None
                        },
                        creator,
                        mail_subject,
                        mail_scans: if mail_from.is_some() {
                            mail_scan_label::selected(record)
                        } else {
                            None
                        },
                        mail_from,
                        event_location,
                        headings: record
                            .parts
                            .iter()
                            .find(|part| part.name == "marks")
                            .and_then(|part| std::str::from_utf8(part.bytes).ok())
                            .and_then(|marks| jsr_record::parse_marks(marks, text).ok())
                            .unwrap_or_default()
                            .into_iter()
                            .filter_map(|m| match m.kind {
                                jsr_record::MarkKind::Heading(level) => Some((m.offset, level)),
                                _ => None,
                            })
                            .collect(),
                    },
                )
            })
        })
    }

    fn text_place<T>(
        &self,
        folder: &Folder,
        path: &[u8],
        read: impl FnOnce(&Place) -> Result<Option<T>>,
    ) -> Result<Option<(String, Option<T>)>> {
        let key = model::place_key(folder.id, path);
        let Some(b) = self.reader.get(&key)? else {
            return Ok(None);
        };
        let p = Place::decode(&b)?;
        let text = read(&p)?;
        let row = self
            .place_obj(&key, &p)?
            .int("commit", self.reader.commit_number())
            .finish();
        Ok(Some((row, text)))
    }
    /// Every place of the pinned commit in `list` order, each with its served text.
    pub fn texts(&self, out: &mut dyn Write) -> Result<()> {
        let commit = self.reader.commit_number();
        self.each(true, |key, p| {
            let text = self.served_text(&p)?;
            let text = text
                .as_deref()
                .map(std::str::from_utf8)
                .transpose()
                .map_err(|_| damage("served text is not UTF-8"))?;
            let row = self
                .place_obj(key, &p)?
                .opt_str("text", text)
                .int("commit", commit)
                .finish();
            writeln!(out, "{row}")?;
            Ok(())
        })
    }
    pub fn dump(&self, out: &mut dyn Write) -> Result<()> {
        // The table is ordered by path parts; dump promises displayed-path order. Read through
        // piece documents, whose identities use '/', and merge one head per immutable piece.
        let names = self.reader.pieces()?;
        let sources: Vec<_> = names
            .iter()
            .map(|(n, l)| StoredPiece::new(&self.reader, n.clone(), *l))
            .collect();
        let pieces: Vec<_> = sources
            .iter()
            .map(|s| Piece::open(s, Limits::default()).map_err(word_error))
            .collect::<Result<_>>()?;
        let deaths: Vec<_> = names
            .iter()
            .map(|(n, _)| Marked::new(&self.reader, n, &self.marks))
            .collect::<Result<_>>()?;
        // Inside a piece documents are ordered by folder number, then path. One source per piece
        // and folder is therefore in path order; the heap merges them by path, then by the
        // folder's place in path order, whatever numbers the folders were given.
        let mut heads = std::collections::BinaryHeap::new();
        for (rank, folder) in self.folders.iter().enumerate() {
            let mut prefix = folder.id.to_be_bytes().to_vec();
            prefix.push(b'/');
            for (i, piece) in pieces.iter().enumerate() {
                let (mut lo, mut hi) = (0, piece.document_count());
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    if piece.document(mid).map_err(word_error)?.identity < prefix {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                if let Some((path, next)) = next_live(piece, &deaths[i], lo, &prefix)? {
                    heads.push(std::cmp::Reverse((path, rank, i, next)));
                }
            }
        }
        while let Some(std::cmp::Reverse((path, rank, i, next))) = heads.pop() {
            let folder = self
                .folders
                .get(rank)
                .ok_or_else(|| damage("dump folder"))?;
            let mut identity = folder.id.to_be_bytes().to_vec();
            identity.push(b'/');
            if let Some((path, next)) = next_live(&pieces[i], &deaths[i], next, &identity)? {
                heads.push(std::cmp::Reverse((path, rank, i, next)));
            }
            identity.extend(&path);
            let key = model::identity_key(&identity)?;
            if self.reader.leaves_out(&key) {
                continue;
            }
            let b = self.reader.get(&key)?.ok_or_else(|| damage("dump place"))?;
            let p = Place::decode(&b)?;
            let s = p
                .served
                .as_ref()
                .ok_or_else(|| damage("dump served version"))?;
            let answer = run::stored_answer(&self.reader, &s.record)?;
            let path = model::path_bytes(&key)?;
            let path = String::from_utf8_lossy(&path);
            let record_bytes = self
                .reader
                .record(&s.record)?
                .ok_or_else(|| damage("dump record"))?;
            let record =
                jsr_record::Record::read(&record_bytes, record_bytes.len(), Some(&s.record))?;
            let outcome = answer.outcome()?;
            let failure = outcome
                .strip_prefix("failed ")
                .or_else(|| {
                    if outcome.starts_with("over ") || outcome == "died" {
                        Some(outcome)
                    } else {
                        None
                    }
                })
                .filter(|_| !crate::plant("meaning-hostile-status-concealed"));
            // Every part of the record by name, length and checksum: two indexes with the same
            // dump hold the same records for their files.
            let parts: Vec<String> = answer
                .parts
                .iter()
                .filter(|_| !crate::plant("dump-omits-parts"))
                .map(|(name, bytes)| {
                    Obj::new()
                        .str("name", name)
                        .int("bytes", bytes.len() as u64)
                        .str("sha256", &hex(&Sha256::digest(bytes)))
                        .finish()
                })
                .collect();
            let meaning = self.dump_meaning(s)?;
            let mut obj = Obj::new()
                .str("path", &path)
                .int("size", s.size)
                .raw("mtime_ns", &s.mtime.to_string())
                .opt_str("title", answer.title()?)
                .opt_str("failed", failure)
                .str("status", outcome)
                .str(
                    "maker",
                    std::str::from_utf8(record.maker).map_err(|_| damage("maker UTF-8"))?,
                )
                .str(
                    "bounds",
                    std::str::from_utf8(record.bounds).map_err(|_| damage("bounds UTF-8"))?,
                )
                .str("fingerprint", &hex(record.fingerprint))
                .str("marks", answer.string("marks")?.unwrap_or(""))
                .raw("parts", &format!("[{}]", parts.join(",")))
                .raw("meaning", &meaning);
            if s.meaning.as_ref().is_some_and(|state| state.prefix())
                && !crate::plant("meaning-omits-dump-partial-label")
            {
                obj = obj.bool("meaning_partial", true);
            }
            if meaning != "null"
                && let Some(state) = &s.meaning
            {
                obj = obj.raw("codes", &self.dump_codes(&key, state)?);
            }
            let map = answer.string(crate::messages::PART)?;
            for (field, (name, text)) in
                [("name", run::name_words(&path)), ("body", answer.text()?)]
                    .into_iter()
                    .enumerate()
            {
                let mut words = Vec::new();
                run::body_words(field, text, map, &mut |text, position| {
                    words.push(jsr_wordindex::Word {
                        text: text.to_owned(),
                        position,
                    });
                });
                obj = obj.strs(name, words.iter().map(|w| w.text.as_str())).ints(
                    &format!("{name}_pos"),
                    words.iter().map(|w| u64::from(w.position)),
                );
            }
            writeln!(out, "{}", obj.finish())?;
        }
        Ok(())
    }
    /// Checks the index; the count of compositions of another form or composing version, or of
    /// an earlier program's two readers, which are counted and not judged.
    pub fn check(&self) -> Result<u64> {
        self.reader.check()?;
        let mut not_judged = 0;
        for key in self.reader.record_keys(b"")? {
            let bytes = self
                .reader
                .record(&key)?
                .ok_or_else(|| damage("record missing"))?;
            let record = jsr_record::Record::read(&bytes, bytes.len(), Some(&key))?;
            crate::meaning::check_record(&record)?;
            // A reading's evidence indexes exactly its text (record README).
            if record.kind == "text"
                && record.form == 1
                && let Some(part) = record.parts.iter().find(|p| p.name == "evidence")
            {
                let text = record.text().map_err(|e| damage(e.to_string()))?;
                let evidence =
                    std::str::from_utf8(part.bytes).map_err(|_| damage("evidence is not UTF-8"))?;
                jsr_record::Evidence::parse(evidence, text.unwrap_or(""))
                    .map_err(|e| damage(format!("evidence: {e}")))?;
            }
            not_judged += u64::from(!run::ledger::check_composition(&self.reader, &record)?);
        }
        let mut held = std::collections::BTreeSet::new();
        for (name, length) in self.reader.pieces()? {
            let source = StoredPiece::new(&self.reader, name.clone(), length);
            let piece = Piece::open(&source, Limits::default()).map_err(word_error)?;
            piece.check().map_err(word_error)?;
            // The marks of a piece: bits of its documents only, counted by its count row.
            let marks = pieces::PieceMarks::load(&self.reader, &name)?;
            if marks.count != pieces::marked(&self.reader, &name)?
                || marks.outside(piece.document_count()).map_err(word_error)?
                || marks.rows.values().any(|row| row.iter().all(|b| *b == 0))
            {
                return Err(damage("marks of a word piece disagree with it"));
            }
            held.insert(name);
        }
        // Rows of marks exist only for pieces the commit holds.
        for (prefix, tail) in [(b'd', 5), (b'n', 0)] {
            let mut page = crate::run::Page::new(vec![prefix], vec![prefix + 1]);
            while let Some((k, _)) = page.next(&self.reader)? {
                let name = k
                    .get(1..k.len().saturating_sub(tail))
                    .and_then(|b| std::str::from_utf8(b).ok())
                    .ok_or_else(|| damage("mark row key"))?;
                if !held.contains(name) {
                    return Err(damage("marks of a word piece that is not held"));
                }
            }
        }
        let mut actual = Summary::default();
        self.each(false, |key, p| {
            // A place has a pages row exactly when its reader record key is not empty.
            let row = self.reader.get(&model::pages_key(key))?;
            if row.is_some() == p.reader_record.is_empty() || row.is_some_and(|v| !v.is_empty()) {
                return Err(damage("a place's pages row disagrees with it"));
            }
            actual.change(None, Some(&p))?;
            if let Some(s) = &p.served {
                let _: Answer = run::stored_answer(&self.reader, &s.record)?;
                self.check_meaning(key, s)?;
            }
            Ok(())
        })?;
        let mut rows = crate::run::Page::new(b"g".to_vec(), b"h".to_vec());
        while let Some((row, _)) = rows.next(&self.reader)? {
            let place = self.reader.get(&row[1..])?;
            if !place.is_some_and(|b| Place::decode(&b).is_ok_and(|p| !p.reader_record.is_empty()))
            {
                return Err(damage("a pages row without its place"));
            }
        }
        let mut codes = run::Page::codes(b"m".to_vec(), b"n".to_vec());
        while let Some((row, value)) = codes.next(&self.reader)? {
            jsr_meaning::code::split_group(&value)?;
            let (key, group) = model::code_place(&row)?;
            let place = self
                .reader
                .get(&key)?
                .ok_or_else(|| damage("code row has no place"))?;
            let state = Place::decode(&place)?
                .served
                .and_then(|s| s.meaning)
                .ok_or_else(|| damage("code row has no served state"))?;
            if !row.starts_with(&model::code_prefix(&state.maker, state.cut))
                || group as usize >= state.groups.len()
            {
                return Err(damage("code row has no served group of its maker and cut"));
            }
        }
        if actual.places != self.summary.places
            || actual.documents != self.summary.documents
            || actual.lengths != self.summary.lengths
            || actual.outcomes != self.summary.outcomes
            || actual.recognition != self.summary.recognition
            || (!crate::plant("meaning-check-summary-unchecked")
                && actual.meaning != self.summary.meaning)
        {
            return Err(damage("summary differs from listing"));
        }
        Ok(not_judged)
    }

    fn dump_meaning(&self, served: &crate::Served) -> Result<String> {
        if crate::plant("meaning-vectors-as-text")
            && jsr_record::key_kind(&served.record)?.0 == "vectors"
        {
            return Ok("null".to_owned());
        }
        let Some(state) = served.meaning.as_ref().filter(|s| s.current()) else {
            return Ok("null".to_owned());
        };
        let mut passages = Vec::new();
        jsr_meaning::inspect(
            self,
            &served.meaning_version()?,
            state,
            |passage, tokens, vector| {
                let vector: Vec<u8> = vector.iter().flat_map(|n| n.to_le_bytes()).collect();
                passages.push(
                    Obj::new()
                        .int("start", passage.range.start as u64)
                        .int("end", passage.range.end as u64)
                        .str("sha256", &hex(&passage.hash))
                        .int("tokens", u64::from(tokens))
                        .str("vector", &hex(&vector))
                        .finish(),
                );
                Ok(())
            },
        )
        .map_err(crate::meaning::engine_error)?;
        Ok(format!("[{}]", passages.join(",")))
    }

    fn dump_codes(&self, place: &[u8], state: &jsr_meaning::State) -> Result<String> {
        let prefix = model::code_prefix(&state.maker, state.cut);
        let mut rows = Vec::new();
        for group in 0..state.groups.len() {
            let value = self.code_value(&prefix, place, group)?;
            let (record, codes) = jsr_meaning::code::split_group(&value)?;
            rows.push(
                Obj::new()
                    .int("group", group as u64)
                    .str("record", &hex(record))
                    .str("codes", &hex(codes.as_flattened()))
                    .finish(),
            );
        }
        Ok(format!("[{}]", rows.join(",")))
    }

    fn code_value(&self, prefix: &[u8], place: &[u8], group: usize) -> Result<Vec<u8>> {
        let key = model::code_key(prefix, place, group)?;
        if key.len() >= self.reader.max_item_bytes() {
            return Err(damage(
                "served meaning group has an inadmissible code row key",
            ));
        }
        self.reader
            .get(&key)?
            .ok_or_else(|| damage("served meaning group has no code row"))
    }

    fn check_code(
        &self,
        prefix: &[u8],
        place: &[u8],
        group: usize,
        key: &[u8],
        vectors: &jsr_record::Vectors<'_>,
    ) -> Result<()> {
        let value = self.code_value(prefix, place, group)?;
        let (record, codes) = jsr_meaning::code::split_group(&value)?;
        let (passages, rest) = vectors.vectors.as_chunks::<{ jsr_meaning::DIMENSIONS }>();
        if *record != jsr_record::checksum(key) || !rest.is_empty() || codes.len() != passages.len()
        {
            return Err(damage(
                "code row disagrees with its record key or passage count",
            ));
        }
        if !crate::plant("code-check-lengths-only")
            && value != jsr_meaning::code::group_value(key, passages)?
        {
            return Err(damage("code bytes disagree with the kept vectors"));
        }
        Ok(())
    }

    fn check_meaning(&self, place: &[u8], served: &crate::Served) -> Result<()> {
        let Some(state) = &served.meaning else {
            return Ok(());
        };
        let version = served.meaning_version()?;
        let prefix = model::code_prefix(&state.maker, state.cut);
        if state.current() && !crate::plant("meaning-check-wrong-maker-unchecked") {
            let next = jsr_meaning::inspect_groups_and_next(
                self,
                &version,
                state,
                |i, _, key, vectors| self.check_code(&prefix, place, i, key, vectors),
            )
            .map_err(crate::meaning::engine_error)?;
            if let Some(given) = crate::meaning::continuation(&self.reader, place, served)?
                && next != Some(given)
            {
                return Err(damage(
                    "meaning continuation disagrees with the served text",
                ));
            }
            return Ok(());
        }
        // The program only has the current cut. Parked states still have to name complete
        // records under their own maker, with the stated passage and over-limit counts.
        let mut counts = (0, 0);
        for (i, given) in state.groups.iter().enumerate() {
            let key = jsr_meaning::group_key_for(version.fingerprint, *given, &state.maker)?;
            let bytes = match self.reader.record(&key)? {
                None if crate::plant("meaning-check-wrong-maker-unchecked") => {
                    let given_end = key.len() - state.maker.len() - 8;
                    let alternate = self
                        .reader
                        .record_keys(&key[..given_end])?
                        .into_iter()
                        .next()
                        .ok_or_else(|| damage("meaning record is missing"))?;
                    self.reader.record(&alternate)?
                }
                bytes => bytes,
            }
            .ok_or_else(|| damage("meaning record is missing"))?;
            let record = jsr_record::Record::read(&bytes, bytes.len(), None)?;
            let vectors = record
                .vectors()
                .map_err(|e| damage(e.to_string()))?
                .ok_or_else(|| damage("meaning record is not vectors form 1"))?;
            let remaining = state.passages - counts.0;
            if vectors.sources.len() as u64 != remaining.min(jsr_meaning::GROUP_SIZE as u64)
                || (vectors.maker != state.maker
                    && !crate::plant("meaning-check-wrong-maker-unchecked"))
            {
                return Err(damage(format!(
                    "meaning group {} disagrees with its state",
                    i + 1
                )));
            }
            counts.0 += vectors.sources.len() as u64;
            counts.1 += vectors
                .tokens
                .iter()
                .filter(|&&n| n > jsr_meaning::TOKEN_LIMIT)
                .count() as u64;
            self.check_code(&prefix, place, i, &key, &vectors)?;
        }
        if counts != (state.passages, state.over_limit) {
            return Err(damage("meaning state counts disagree with its passages"));
        }
        Ok(())
    }
}

impl CodeLedger for Index {
    fn each_code<'a>(
        &'a self,
        maker: &str,
        cut: u32,
        allowed: Option<&BTreeSet<Vec<u8>>>,
        mut visit: impl FnMut(CodeRow<'a>) -> std::result::Result<(), MeaningError<Self::Error>>,
    ) -> std::result::Result<(), MeaningError<Self::Error>> {
        #[cfg(test)]
        self.code_walks.set(self.code_walks.get() + 1);
        let prefix = model::code_prefix(maker, cut);
        let prefixes = if let Some(allowed) = allowed {
            allowed
                .iter()
                .filter_map(|key| {
                    let folder = key.get(..10)?;
                    (folder[0] == b'p' && folder[9] == 0).then(|| {
                        let mut start = prefix.clone();
                        start.extend(&folder[1..]);
                        start
                    })
                })
                .collect::<BTreeSet<_>>()
        } else {
            BTreeSet::from([prefix])
        };
        let folders: BTreeMap<_, _> = self
            .folders
            .iter()
            .map(|folder| (folder.id.to_be_bytes(), folder.path.as_slice()))
            .collect();
        for prefix in prefixes {
            let end = model::end(&prefix);
            let mut page = run::Page::codes(prefix, end);
            while let Some((key, value)) = page.next(&self.reader).map_err(MeaningError::Ledger)? {
                let (place, group) = model::code_place(&key).map_err(MeaningError::Ledger)?;
                if allowed.is_some_and(|set| !set.contains(&place)) {
                    continue;
                }
                let folder_key: &[u8; 8] = place[1..9]
                    .try_into()
                    .map_err(|_| MeaningError::Ledger(damage("code row folder")))?;
                let folder = folders
                    .get(folder_key)
                    .ok_or_else(|| MeaningError::Ledger(damage("code row folder is missing")))?;
                let path = model::path_bytes(&place).map_err(MeaningError::Ledger)?;
                visit(CodeRow {
                    place,
                    path,
                    folder,
                    group,
                    value,
                })?;
            }
        }
        Ok(())
    }

    fn code_place(&self, key: &[u8]) -> Result<SearchPlace> {
        let place = self
            .reader
            .get(key)?
            .ok_or_else(|| damage("code candidate has no place"))?;
        let served = Place::decode(&place)?
            .served
            .ok_or_else(|| damage("code candidate has no served version"))?;
        let version = served.meaning_version()?;
        let state = served
            .meaning
            .ok_or_else(|| damage("code candidate has no meaning state"))?;
        Ok(SearchPlace {
            id: key.to_vec(),
            path: model::path_bytes(key)?,
            folder: self.folder(key)?.path.clone(),
            version,
            state,
        })
    }

    fn has_prefix_codes(&self) -> bool {
        self.summary
            .meaning
            .get(&(jsr_meaning::MAKER.to_owned(), jsr_meaning::prefix_cut()))
            .is_some_and(|coverage| coverage.served != 0)
    }

    fn current_passages(&self) -> u64 {
        self.summary.meaning_coverage().passages
    }
}

impl Records for Index {
    type Error = crate::Error;

    fn bytes(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        self.reader.record(key)
    }
}

impl SearchLedger for Index {
    fn each_place(
        &self,
        mut visit: impl FnMut(SearchPlace) -> std::result::Result<(), MeaningError<Self::Error>>,
    ) -> std::result::Result<(), MeaningError<Self::Error>> {
        self.each(false, |key, place| {
            if let Some(served) = place.served
                && let Some(state) = &served.meaning
            {
                visit(SearchPlace {
                    id: key.to_vec(),
                    path: model::path_bytes(key)?,
                    folder: self.folder(key)?.path.clone(),
                    version: served.meaning_version()?,
                    state: state.clone(),
                })
                .map_err(crate::meaning::engine_error)?;
            }
            Ok(())
        })
        .map_err(MeaningError::Ledger)
    }
}
/// The next live document at or after `next` whose identity begins with `prefix`: its path
/// (the identity after the prefix) and the document number after it.
fn next_live(
    piece: &Piece<'_>,
    dead: &dyn Marks,
    mut next: u32,
    prefix: &[u8],
) -> Result<Option<(Vec<u8>, u32)>> {
    while next < piece.document_count() {
        let identity = piece.document(next).map_err(word_error)?.identity;
        let Some(path) = identity.strip_prefix(prefix) else {
            return Ok(None);
        };
        next += 1;
        if !dead.contains(next - 1).map_err(word_error)? {
            return Ok(Some((path.to_vec(), next)));
        }
    }
    Ok(None)
}
pub fn counts_json(counts: &BTreeMap<String, u64>) -> String {
    let mut o = Obj::new();
    for (k, n) in counts {
        o = o.int(k, *n);
    }
    o.finish()
}
pub fn folder_json(f: &Folder) -> Result<String> {
    Ok(
        path_fields(Obj::new().str("type", "folder"), "folder", &f.path)
            .bool("seen", f.seen)
            .str("walk", if f.complete { "complete" } else { "incomplete" })
            .finish(),
    )
}
pub fn path_fields(obj: Obj, name: &str, bytes: &[u8]) -> Obj {
    let obj = obj.str(name, &String::from_utf8_lossy(bytes));
    if std::str::from_utf8(bytes).is_err() {
        obj.str(&format!("{name}_hex"), &hex(bytes))
    } else {
        obj
    }
}
/// Select at most 32 words, preserving query order and unmatched-quote behavior. An unquoted
/// run of two or more letters and marks of a script written without spaces (Thai, Lao, Khmer,
/// Myanmar) is a phrase; one that cannot be held whole is left out, and the bool says so.
fn parse(q: &str, words_index: Option<(&[View<'_>], u64)>) -> Result<(CitationQuery, bool)> {
    use jsr_tokenize::Joined;
    /// What selection takes first, in question order: a quoted word, or a run's phrase.
    enum First {
        Quoted(usize),
        Run(usize),
    }
    let mut words: Vec<String> = Vec::new();
    let mut counts = Vec::new();
    // The word's index, or None beyond the first 256 distinct words.
    let mut intern = |t: &str| {
        let index = match words.iter().position(|w| w == t) {
            Some(index) => index,
            None if words.len() == 256 => return None,
            None => {
                words.push(t.to_owned());
                counts.push(0u64);
                words.len() - 1
            }
        };
        counts[index] += 1;
        Some(index)
    };
    let mut first = Vec::new();
    let mut quoted_words = Vec::new();
    // Words met outside quotes and outside runs: the candidates after the first.
    let mut free = BTreeSet::new();
    let mut loose = BTreeSet::new();
    let mut phrases: Vec<Vec<String>> = Vec::new();
    // For each run's phrase, whether all its words are among the first 256.
    let mut runs: BTreeMap<usize, bool> = BTreeMap::new();
    let parts: Vec<_> = quotes::parts(q).collect();
    for (i, part) in parts.iter().enumerate() {
        let quoted = i % 2 == 1 && i + 1 < parts.len();
        let mut tokens: Vec<(String, Joined)> = Vec::new();
        jsr_tokenize::for_each_joined(part, |t, joined| tokens.push((t.to_owned(), joined)));
        if quoted {
            let mut phrase = Vec::new();
            let mut cut = false;
            for (t, _) in tokens {
                let Some(index) = intern(&t) else {
                    cut = true;
                    continue;
                };
                if !quoted_words.contains(&index) {
                    quoted_words.push(index);
                    first.push(First::Quoted(index));
                }
                if !cut {
                    phrase.push(t);
                }
            }
            if phrase.len() >= 2 {
                phrases.push(phrase);
            } else {
                loose.extend(phrase);
            }
            continue;
        }
        // Unquoted: each run, then each other word, apart.
        let mut tokens = tokens.into_iter().peekable();
        while let Some((t, joined)) = tokens.next() {
            let mut run = vec![t];
            if joined == Joined::Starts {
                while let Some((t, _)) = tokens.next_if(|(_, j)| *j == Joined::Continues) {
                    run.push(t);
                }
            }
            if run.len() == 1 {
                let t = run.remove(0);
                if let Some(index) = intern(&t) {
                    free.insert(index);
                }
                loose.insert(t);
            } else {
                // Every word is counted, also after one beyond the first 256.
                let whole = run.iter().filter(|t| intern(t).is_none()).count() == 0;
                first.push(First::Run(phrases.len()));
                runs.insert(phrases.len(), whole);
                phrases.push(run);
            }
        }
    }
    let mut omitted = BTreeSet::new();
    if words.len() > 32 {
        let mut chosen: Vec<usize> = Vec::new();
        for unit in first {
            match unit {
                First::Quoted(index) => {
                    if chosen.len() < 32 && !chosen.contains(&index) {
                        chosen.push(index);
                    }
                }
                First::Run(k) => {
                    let mut new = Vec::new();
                    for word in &phrases[k] {
                        if let Some(index) = words.iter().position(|w| w == word)
                            && !chosen.contains(&index)
                            && !new.contains(&index)
                        {
                            new.push(index);
                        }
                    }
                    if runs[&k] && chosen.len() + new.len() <= 32 {
                        chosen.extend(new);
                    } else if crate::plant("unspaced-phrase-prefix") {
                        chosen.extend(new.into_iter().take(32 - chosen.len()));
                    } else {
                        omitted.insert(k);
                    }
                }
            }
        }
        let mut rest: Vec<_> = (0..words.len())
            .filter(|i| !chosen.contains(i) && free.contains(i))
            .collect();
        if crate::plant("query-first-32") {
            chosen = (0..32).collect();
        } else if let Some((views, documents)) = words_index {
            let df = jsr_wordindex::document_frequencies(views, &words).map_err(word_error)?;
            let weights: Vec<_> = df
                .iter()
                .zip(counts)
                .map(|(df, count)| {
                    if df[1] == 0 {
                        -1.0
                    } else {
                        count as f64
                            * (1.0 + (documents as f64 - df[1] as f64 + 0.5) / (df[1] as f64 + 0.5))
                                .ln()
                    }
                })
                .collect();
            rest.sort_by(|a, b| weights[*b].total_cmp(&weights[*a]));
            chosen.extend(rest);
        } else {
            chosen.extend(rest);
        }
        chosen.truncate(32);
        words = words
            .into_iter()
            .enumerate()
            .filter_map(|(i, w)| chosen.contains(&i).then_some(w))
            .collect();
    }
    let cut = !omitted.is_empty();
    let mut k = 0;
    phrases.retain_mut(|phrase| {
        k += 1;
        if omitted.contains(&(k - 1)) {
            return false;
        }
        phrase.truncate(phrase.iter().take_while(|w| words.contains(w)).count());
        phrase.len() >= 2
    });
    loose.extend(
        words
            .iter()
            .filter(|word| !phrases.iter().any(|phrase| phrase.contains(word)))
            .cloned(),
    );
    Ok((
        CitationQuery {
            words: Query { words, phrases },
            loose,
            integers: citations::integer_ranges(q),
            times: citations::asked_times(q),
            mails: None,
            answer: None,
        },
        cut,
    ))
}

/// The same small number written with other leading zeros: "3", "03" and
/// "003". Longer numbers, such as years, have none.
fn zero_paddings(word: &str) -> Vec<String> {
    if word.is_empty() || word.len() > 3 || !word.bytes().all(|b| b.is_ascii_digit()) {
        return Vec::new();
    }
    let plain = word.trim_start_matches('0');
    let plain = if plain.is_empty() { "0" } else { plain };
    (plain.len()..=3)
        .map(|width| format!("{plain:0>width$}"))
        .filter(|form| form != word)
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn kept_listings_stay_within_their_bytes() {
        let limit = 64 * 1024;
        let mut kept = super::KeptPlaces::default();
        for n in 0..400usize {
            let place = crate::model::Place {
                reader_record: Vec::new(),
                recognition: Default::default(),
                size: 12,
                mtime: 0,
                kind: "text".into(),
                outcome: "full".into(),
                seen: true,
                again: false,
                tries: 0,
                deaths: 0,
                attempt: "x".repeat(n),
                attempted_fingerprint: Vec::new(),
                served: None,
                waiting_since: 0,
            };
            let read = place.encode();
            let key = crate::model::place_key(1, format!("{}/{n}", "d".repeat(n)).as_bytes());
            let decoded = crate::model::Place::decode(&read).unwrap();
            assert_eq!(decoded, place);
            // What the kept listing holds besides its own struct: its key and texts.
            assert!(
                key.len() + place.attempt.len() + place.kind.len() + place.outcome.len()
                    <= super::KeptPlaces::size(&key, read.len())
            );
            kept.keep(key.clone(), decoded, read.len(), limit);
            assert!(
                kept.bytes <= limit,
                "{} bytes kept, at most {limit}",
                kept.bytes
            );
            assert_eq!(kept.places.get(&key), Some(&place));
        }
    }

    #[test]
    fn a_cut_mailbox_names_a_first_day_only_when_it_chose_its_newest_mails() {
        let text = "One\nTwo\n";
        let map = "0 4 0 3 0 0 7 2019-03-03 0 1 1\n4 8 4 7 4 4 8 2019-04-01 2 3 1\n";
        let record = |kept: Option<&'static [u8]>| jsr_record::Record {
            bytes: b"",
            key: b"",
            fingerprint: b"",
            kind: "text",
            form: 1,
            given: b"",
            maker: b"mbox 14",
            bounds: b"",
            parts: [
                Some(("outcome", b"cut chars".as_slice())),
                kept.map(|k| ("field-mails-kept", k)),
                Some(("field-messages", map.as_bytes())),
            ]
            .into_iter()
            .flatten()
            .map(|(name, bytes)| jsr_record::Part { name, bytes })
            .collect(),
        };
        let newest = super::mails_from(&record(Some(b"newest")), text).unwrap();
        assert_eq!(newest.since.as_deref(), Some("2019-03-03"));
        assert_eq!((newest.count, newest.first, newest.last), (2, 7, 8));
        // Read in order after the measuring gave up: by place only, never "from 2019 on".
        let in_order = super::mails_from(&record(None), text).unwrap();
        assert_eq!(in_order.since, None);
        assert_eq!((in_order.count, in_order.first, in_order.last), (2, 7, 8));
    }
    #[test]
    fn only_a_selected_standalone_mail_exposes_the_saved_from_label() {
        let v = || SavedPropertyValue::Value("Two desks".into());
        assert_eq!(source_properties("mail", true, v), (None, Some(v())));
        assert_eq!(source_properties("docx", true, v), (Some(v()), None));
        for (kind, asked) in [
            ("mail", false),
            ("docx", false),
            ("mbox", true),
            ("msg", true),
            ("text", true),
        ] {
            let fetched = std::cell::Cell::new(false);
            assert_eq!(
                source_properties(kind, asked, || {
                    fetched.set(true);
                    v()
                }),
                (None, None)
            );
            assert!(!fetched.get());
        }
    }

    #[test]
    fn saved_creator_is_a_bounded_literal_property_not_a_body_guess() {
        use super::{SavedCreator, property_value as creator_value};
        let original = "Míra & Co.\nWorkshop";
        assert_eq!(
            creator_value(Some(original.as_bytes())),
            SavedCreator::Value(original.into())
        );
        assert_eq!(creator_value(None), SavedCreator::Unavailable);
        assert_eq!(creator_value(Some(b"  ")), SavedCreator::Unavailable);
        assert_eq!(creator_value(Some(&[b'a'; 4097])), SavedCreator::TooLong);
    }

    use super::*;
    use crate::{Engine, GeneratedSource, Kind};
    use jsr_store::{disk::Disk, memory::MemoryDisk};
    use std::path::PathBuf;

    fn one_file() -> Result<(Engine, Arc<MemoryDisk>)> {
        let disk = Arc::new(MemoryDisk::new());
        let options = Options {
            now: Some(10_000_000_000),
            ..Options::default()
        };
        let mut e = Engine::on_disk(disk.clone(), options)?;
        let source = GeneratedSource {
            files: 1,
            changed: 0,
        };
        e.run(&[PathBuf::from("root")], &source, &mut std::io::sink())?;
        Ok((e, disk))
    }
    fn read(disk: &Arc<MemoryDisk>) -> Result<Index> {
        Index::reader(Reader::open(disk.clone(), Options::default().store())?)
    }
    /// A place that points at a record of a form this program does not know, as an index
    /// written by a later program could hold it.
    #[test]
    fn a_record_of_an_unknown_form_is_never_used() -> Result<()> {
        let (mut e, disk) = one_file()?;
        let (key, row) = e
            .writer
            .reader()
            .range(Some(b"p"), Some(b"q"), 2)?
            .remove(0);
        let mut place = Place::decode(&row)?;
        let served = place
            .served
            .as_mut()
            .ok_or_else(|| damage("no served version"))?;
        let fingerprint: [u8; 32] = served
            .fingerprint
            .as_slice()
            .try_into()
            .map_err(|_| damage("fingerprint"))?;
        let parts = [
            ("field-title", b"a title from elsewhere".as_slice()),
            ("outcome", b"full"),
            ("text", b"words from elsewhere"),
        ]
        .map(|(name, bytes)| jsr_record::Part { name, bytes });
        let bytes = jsr_record::encode(
            &jsr_record::Key {
                fingerprint,
                kind: "text",
                form: 2,
                given: b"",
                maker: b"later program",
                bounds: b"",
            },
            &parts,
        )?;
        let unknown = jsr_record::Record::read(&bytes, bytes.len(), None)?
            .key
            .to_vec();
        served.record = unknown.clone();
        e.writer.add_record(&bytes)?;
        e.writer.put(&key, &place.encode())?;
        e.writer.commit()?;
        let ix = read(&disk)?;
        // The file is still found by its words in the word piece; nothing of the record shows.
        let hits = ix.search("generated", 10)?;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, None);
        let mut dump = Vec::new();
        ix.dump(&mut dump)?;
        let dump = String::from_utf8_lossy(&dump).into_owned();
        assert!(dump.contains("\"status\":\"unknown-record\""), "{dump}");
        assert!(dump.contains("\"body\":[]"), "{dump}");
        assert!(!dump.contains("elsewhere"), "{dump}");
        // Its bytes stay.
        assert_eq!(ix.reader.record(&unknown)?, Some(bytes));
        Ok(())
    }
    #[test]
    fn a_failure_of_the_store_keeps_its_kind_through_a_word_piece() -> Result<()> {
        for kind in [Kind::Damaged, Kind::Gone, Kind::Locked] {
            let inner = crate::Error::new(kind, "from the store");
            let through = jsr_wordindex::Error::Io(std::io::Error::other(inner));
            assert_eq!(word_error(through).kind, kind);
        }
        // A changed byte in a word piece is damage, also where a search meets it.
        let (e, disk) = one_file()?;
        let name = disk
            .list()?
            .into_iter()
            .find(|f| f.name.starts_with("piece-"))
            .ok_or_else(|| damage("no word piece"))?
            .name;
        drop(e);
        let length = disk.length(&name)?;
        let mut bytes = disk.read(&name, 0, length as usize)?;
        for byte in bytes.iter_mut().skip(64).step_by(7) {
            *byte ^= 0x40;
        }
        disk.fixture().replace_bytes(&name, bytes)?;
        let failure = match Index::reader(Reader::open(disk.clone(), Options::default().store())?) {
            Ok(ix) => ix.search("generated", 10).err(),
            Err(e) => Some(e),
        };
        assert_eq!(failure.map(|e| e.kind), Some(Kind::Damaged));
        Ok(())
    }
}
