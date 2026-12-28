//! The library part through which programs use the person's index: search (step 2), read,
//! state (step 4), settings (step 3), the schedule (step 5) and "look now". Nothing in it
//! prints, reads the command line or ends the process. See README.md.
mod discovery;
mod error;
pub mod gather;
mod kinds;
pub mod looks;
mod names;
pub mod photos;
pub use discovery::{
    CopyLocation, Discovery, DiscoveryHit, DiscoveryPage, FileGroup, PreparedDiscovery, little,
    little_words,
};
pub use names::{
    MAX_NAME_QUERY, Moment, NameHit, NamePage, NameSearch, Named, NamedFile, NamedGroup,
};
pub mod personal;
mod read;
mod request;
#[cfg(target_os = "linux")]
mod scan_hint;
mod session;
mod time;
mod when;

pub use error::{Error, ErrorKind};
pub use jsr_settings::{Edit, Pace, Settings, Switch, Work};
pub use personal::{
    Look, Mine, ModelCheck, ModelEntry, ModelFile, ModelListing, ModelStatus, ScheduleView,
    Scheduled, SettingsView, StateView,
};
pub use read::{
    FOLDER_NOT_RECORDED, MAX_TEXT_BYTES, Name, Piece, ReadRequest, Reading, Window, find_folder,
    inside_path, jump, listed_as_before, listed_time, mails, opened_as_listed, piece, read,
    read_for_display, resolve_folder,
};
pub use request::{DEFAULT_N, Mode, Request};
pub use session::SearchSession;

use jsr_engine::{
    Hit as EngineHit, Index, SearchOrder, Typed, WordList, json::Obj, meaning_coverage_json, plant,
};
use jsr_meaning::{CodeCounts, MAKER, MAX_PASSAGE_BYTES, TOKEN_LIMIT, Vector};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fmt, path::Path, sync::OnceLock, time::Instant};

const COMBINED_LIST: usize = 100;
const PAGE_END: usize = request::PAGE_END;

#[derive(Debug)]
pub enum SearchError {
    Index(jsr_engine::Error),
    Restart(String),
}

impl From<jsr_engine::Error> for SearchError {
    fn from(error: jsr_engine::Error) -> Self {
        Self::Index(error)
    }
}

impl fmt::Display for SearchError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Index(error) => error.fmt(out),
            Self::Restart(message) => out.write_str(message),
        }
    }
}

impl std::error::Error for SearchError {}

fn usage(message: impl Into<String>) -> SearchError {
    jsr_engine::Error::new(jsr_engine::Kind::Usage, message).into()
}

/// An index pinned for the caller's whole command or batch.
pub struct SearchIndex {
    index: Index,
    at: String,
    /// Opened as the person's index: folders are also found as the person chose them.
    mine: Option<Mine>,
    /// Resolve tool arguments against the index without following their paths on disk.
    recorded_names: bool,
    /// Whether a newer program wrote here was asked when it was opened, and is not asked again.
    one_round: bool,
    vectors: OnceLock<usize>,
    #[cfg(feature = "planted")]
    path: std::path::PathBuf,
}

impl SearchIndex {
    pub fn open(path: &Path) -> Result<Self, SearchError> {
        // A mail's day holds the month or year a question names (discovery's reading).
        jsr_engine::read_times_with(discovery::mail_times);
        jsr_engine::read_words_with(discovery::mail_word_role);
        let index = Index::open(path)?;
        let name = path
            .canonicalize()
            .or_else(|_| jsr_engine::typed_path(path))
            .map_err(jsr_engine::Error::from)?;
        let mut state = Sha256::new();
        state.update(name.as_os_str().as_encoded_bytes());
        state.update(index.reader.commit_number().to_le_bytes());
        // The marker is created with the index and retained across its commits.
        // Its file identity also distinguishes identical rebuilds at the same path.
        match jsr_store::disk::RealDisk::new(&name).marker_stamp()? {
            Some(marker) => state.update(marker),
            None if index.reader.commit_number() == 0 => {}
            None => {
                return Err(
                    jsr_engine::Error::new(jsr_engine::Kind::Gone, "index marker gone").into(),
                );
            }
        }
        let at = jsr_engine::hex(&state.finalize()[..16]);
        Ok(Self {
            index,
            at,
            mine: None,
            recorded_names: false,
            one_round: false,
            vectors: OnceLock::new(),
            #[cfg(feature = "planted")]
            path: name,
        })
    }

    /// Answer as the person's current choices say (`personal::leave_out`); answers kept under
    /// the old identity must not come back with what is left out.
    fn leave_out(&mut self, places: &jsr_sys::Places) -> Result<(), SearchError> {
        if let Some((change, left)) = personal::leave_out(&mut self.index, places, &self.at)? {
            let mut state = Sha256::new();
            state.update(self.at.as_bytes());
            state.update(change.unwrap_or(0).to_le_bytes());
            state.update(left.to_le_bytes());
            self.at = jsr_engine::hex(&state.finalize()[..16]);
        }
        Ok(())
    }

    /// The engine's index, pinned at the commit it was opened at.
    pub fn index(&self) -> &Index {
        &self.index
    }

    /// For one round of reads right after it was opened: opening it asked whether a newer program
    /// wrote here, and none of the reads asks that again. Never for an index kept open for longer.
    pub fn for_one_round(mut self) -> Self {
        self.one_round = true;
        self
    }

    /// For clients returning text citations only. This snapshot skips
    /// spreadsheet and archive addresses on all queries, including discovery.
    pub fn without_source_maps(mut self) -> Self {
        self.index.resolve_source_maps = false;
        self
    }

    /// The value a further portion's `at` must carry.
    pub fn at(&self) -> &str {
        &self.at
    }

    fn vectors(&self) -> Result<usize, SearchError> {
        if let Some(&vectors) = self.vectors.get() {
            return Ok(vectors);
        }
        let vectors = self.index.vector_places()?;
        let _ = self.vectors.set(vectors);
        Ok(vectors)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListStatus {
    Ran,
    Off(String),
    Skipped(String),
    Failed(String),
}

impl ListStatus {
    fn label(&self) -> String {
        match self {
            Self::Ran => "ran".into(),
            Self::Off(why) => format!("off: {why}"),
            Self::Skipped(why) => format!("skipped: {why}"),
            Self::Failed(why) => format!("failed: {why}"),
        }
    }

    fn reason(&self) -> Option<&str> {
        match self {
            Self::Ran => None,
            Self::Off(why) | Self::Skipped(why) | Self::Failed(why) => Some(why),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ranks {
    pub words: Option<usize>,
    pub meaning: Option<usize>,
}

pub struct Hit {
    pub file: EngineHit,
    pub version: String,
    pub found_by: Mode,
    pub ranks: Ranks,
    /// How close the file's best passage is to the question in meaning, from
    /// -1 to 1; `None` for a file the meaning list doesn't hold.
    pub(crate) near: Option<f64>,
}

impl Hit {
    fn new(file: EngineHit, found_by: Mode, ranks: Ranks) -> Self {
        let version = read::version_of(&file.record);
        Self {
            file,
            version,
            found_by,
            ranks,
            near: None,
        }
    }

    pub fn changed_at(&self) -> String {
        time::format(self.file.changed)
    }

    pub fn json(&self) -> String {
        self.json_obj().finish()
    }

    fn json_obj(&self) -> Obj {
        self.file
            .json_obj()
            .str("version", &self.version)
            .str("kind", &self.file.kind)
            .int("size", self.file.size)
            .str("changed", &self.changed_at())
            .str("found_by", self.found_by.name())
            .raw(
                "ranks",
                &Obj::new()
                    .raw("words", &optional_rank(self.ranks.words))
                    .raw("meaning", &optional_rank(self.ranks.meaning))
                    .finish(),
            )
    }
}

fn optional_rank(rank: Option<usize>) -> String {
    rank.map_or_else(|| "null".into(), |n| n.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coverage {
    pub listed: u64,
    pub text: u64,
    pub vectors: u64,
}

pub struct Metadata {
    pub commit: u64,
    pub at: String,
    pub asked: Mode,
    pub mode: Mode,
    pub searched: Vec<Mode>,
    pub words: ListStatus,
    pub meaning: ListStatus,
    pub fallback: Option<String>,
    pub question_cut: bool,
    pub maker: Option<&'static str>,
    pub ranking: Option<&'static str>,
    pub code: Option<CodeCounts>,
    pub from: usize,
    pub n: usize,
    pub count: usize,
    pub more: bool,
    pub covers: Coverage,
    /// Available when a word list was searched. Not part of the CLI wire format.
    pub word_evidence: Option<WordEvidence>,
    pub not_covered: serde_json::Value,
    pub meaning_coverage: jsr_meaning::Coverage,
    pub waiting_for_languages: Option<personal::journal::LanguageWait>,
    pub waiting_for_reader: Option<personal::journal::ReaderWait>,
    /// For a request asking for other spellings (`Request::spellings`), as
    /// `DiscoveryPage::word_corrections` and `word_spellings`: a word no file
    /// holds with the correction searched instead, and the other spellings
    /// and forms searched beside typed words. Not part of the CLI wire format.
    pub word_corrections: Vec<(String, String)>,
    pub word_spellings: Vec<String>,
    /// For an assistant's first page: files found by name or folder alone.
    pub named: Option<Named>,
    /// In a date order for an assistant: how many files hold every asked word
    /// in their text and so come first (`Request::all_words_first`).
    pub leading: Option<usize>,
    personal: bool,
    retained_language_pages: Option<u64>,
    language_profile: Option<(jsr_sys::Places, Option<u64>)>,
    current_reader_pages: u64,
}

impl Metadata {
    pub fn reader_wait_note(&self) -> Option<String> {
        self.waiting_for_reader
            .as_ref()
            .map(|w| w.reported(Some(self.current_reader_pages)))
    }

    pub fn language_wait_note(&self) -> Option<String> {
        let wait = self.waiting_for_languages.as_ref()?;
        // Structured search preserves the observed report and doesn't need to read settings.
        let (places, revision) = self.language_profile.as_ref()?;
        let settings = jsr_settings::Settings::read_for_run(places).ok();
        let choice =
            personal::journal::LanguageChoice::for_wait(wait, *revision, settings.as_ref());
        Some(wait.reported(self.retained_language_pages, &choice))
    }

    pub fn json_obj(&self, obj: Obj) -> Obj {
        let obj = if self.personal {
            obj.raw(
                "waiting_for_languages",
                &serde_json::json!(self.waiting_for_languages).to_string(),
            )
            .raw(
                "waiting_for_reader",
                &serde_json::json!(self.waiting_for_reader).to_string(),
            )
        } else {
            obj
        };
        let mut covers = Obj::new()
            .int("listed", self.covers.listed)
            .int("text", self.covers.text)
            .int("vectors", self.covers.vectors);
        if self.meaning_coverage.partial != 0 {
            covers = covers.int("vectors_partial", self.meaning_coverage.partial);
        }
        obj.int("commit", self.commit)
            .str("at", &self.at)
            .strs("searched", self.searched.iter().map(|mode| mode.name()))
            .raw("not_covered", &self.not_covered.to_string())
            .str("asked", self.asked.name())
            .str("mode", self.mode.name())
            .raw(
                "lists",
                &Obj::new()
                    .str("words", &self.words.label())
                    .str("meaning", &self.meaning.label())
                    .finish(),
            )
            .opt_str("fallback", self.fallback.as_deref())
            .opt_str("maker", self.maker)
            .bool("question_cut", self.question_cut)
            .opt_str("ranking", self.ranking)
            .opt_str("ranking_reason", None)
            .raw(
                "code",
                &self.code.map_or_else(
                    || "null".into(),
                    |counts| {
                        Obj::new()
                            .int("rows", counts.rows)
                            .int("passages", counts.passages)
                            .int("groups_scored", counts.groups_scored)
                            .int("places_scored", counts.places_scored)
                            .finish()
                    },
                ),
            )
            .raw(
                "meaning_coverage",
                &meaning_coverage_json(&self.meaning_coverage),
            )
            .int("from", self.from as u64)
            .int("n", self.n as u64)
            .bool("more", self.more)
            .raw(
                "count",
                &Obj::new()
                    .int("value", self.count as u64)
                    .bool("exact", true)
                    .finish(),
            )
            .raw("covers", &covers.finish())
    }
}

pub struct Answer {
    pub hits: Vec<Hit>,
    pub metadata: Metadata,
}

/// Distinct words the index searched for, without counting filename matches.
/// The first three fields cover all hits. The last follows a word-only page's order.
pub struct WordEvidence {
    pub terms: usize,
    pub all_in_body: usize,
    pub missing: Vec<String>,
    pub matched: Vec<usize>,
}

impl WordEvidence {
    fn summary(list: &WordList<'_>) -> Self {
        Self {
            terms: list.body_terms().len(),
            all_in_body: list.all_in_body,
            missing: list
                .body_terms()
                .filter(|(_, seen)| !seen)
                .map(|(w, _)| w.to_owned())
                .collect(),
            matched: Vec::new(),
        }
    }
}

/// Include a lexical summary even on a meaning-only request. Ask for
/// counts on the same snapshot without loading citations or ranking rows.
pub fn search_with_word_evidence(
    index: &SearchIndex,
    request: &Request,
    session: &mut SearchSession,
) -> Result<Answer, SearchError> {
    // Assistants ask for sums and days as people do: files holding them come
    // first by words, as in the window. Plain `jsr search` keeps code order.
    let (asked, meaning) = prepare(index, request, session)?;
    // Asked for, a word is also searched in its other spellings and forms,
    // or corrected when no file holds it, as `jsr search --all` does.
    let discovery = index.discovery();
    let typed = if request.spellings && asked != Mode::Meaning {
        let names = discovery.recorded_names().map_err(|e| e.into_engine())?;
        Some(index.index.typed(
            &discovery::telling::searched(&format!("{} ", request.question)),
            |word| Ok(names.holds_word(word)),
            &|| true,
        )?)
    } else {
        None
    };
    let mut answer = search_using_facts(
        index,
        request,
        asked,
        meaning,
        !plant("assistants-ignore-facts"),
        typed.as_ref(),
    )?;
    if answer.metadata.word_evidence.is_none() {
        let filter = request.filter(index)?;
        let (_, words) = index.index.rank_filtered_words(
            &request.question,
            &filter,
            SearchOrder::Relevance,
            0,
        )?;
        answer.metadata.question_cut |= words.cut;
        answer.metadata.word_evidence = Some(WordEvidence::summary(&words));
    }
    // A folder named for the question, such as "2023 Gardasee" for its
    // photos, answers it even when no word inside does.
    if request.from == 0
        && !jsr_engine::has_query_quotes(&request.question)
        && request.question.len() <= MAX_NAME_QUERY
        && !plant("assistants-skip-names")
    {
        let names = discovery.recorded_names().map_err(|e| e.into_engine())?;
        let filter = request.filter(index)?;
        // Files the words found are hits, on this page or a later one.
        let words = typed
            .as_ref()
            .map_or(request.question.as_str(), |t| &t.base);
        let mails = filter.mails();
        answer.metadata.named = names.named(&request.question, &filter, |keys| {
            let among = jsr_engine::Within {
                allowed: Some(keys),
                mails: mails.as_ref(),
            };
            let found = index
                .index
                .rank_words(words, among, SearchOrder::Relevance, keys.len())?;
            Ok::<_, SearchError>(
                (0..found.locations().count())
                    .map(|rank| found.place_key(rank).to_vec())
                    .collect(),
            )
        })?;
    }
    // Ordinary 32-term selection does not set the engine's cut flag.
    // A summary about *all* selected words must make that limit visible.
    if !answer.metadata.question_cut
        && let Some(evidence) = &answer.metadata.word_evidence
        && evidence.terms == 32
    {
        let mut distinct = std::collections::BTreeSet::new();
        jsr_tokenize::for_each(&request.question, |word, _| {
            if distinct.len() <= evidence.terms {
                distinct.insert(word.to_owned());
            }
        });
        answer.metadata.question_cut = distinct.len() > evidence.terms;
    }
    Ok(answer)
}

impl Answer {
    pub fn batch_json(&self, question: &str, ms: Option<f64>) -> String {
        let obj = Obj::new().str("query", question);
        let obj = if let Some(ms) = ms {
            obj.num("ms", ms)
        } else {
            obj
        };
        let hits = self
            .hits
            .iter()
            .map(Hit::json)
            .collect::<Vec<_>>()
            .join(",");
        self.metadata
            .json_obj(obj.raw("hits", &format!("[{hits}]")))
            .finish()
    }
}

/// Search the pinned index using the supplied options and caller-owned model session.
pub fn search(
    index: &SearchIndex,
    request: &Request,
    session: &mut SearchSession,
) -> Result<Answer, SearchError> {
    let (asked, meaning) = prepare(index, request, session)?;
    search_using(index, request, asked, meaning)
}

type QuestionResult = Result<Vector, (ListStatus, bool)>;

fn prepare<'a>(
    index: &'a SearchIndex,
    request: &'a Request,
    session: &'a mut SearchSession,
) -> Result<(Mode, impl FnOnce(&str, u64) -> QuestionResult + 'a), SearchError> {
    if let Some(mine) = &index.mine {
        personal::refuse_newer(mine.places())?;
        session.follow(mine);
    }
    let asked = request.mode.unwrap_or_else(|| {
        if session.supplied() && !plant("meaning-opts-select-search-mode") {
            Mode::Both
        } else {
            Mode::Words
        }
    });
    let meaning = move |question: &str, passages: u64| {
        let started = Instant::now();
        if asked == Mode::Words {
            session.plant_start_in_words();
            let why = if request.mode.is_some() {
                "not asked"
            } else if index.mine.is_some() {
                "no model"
            } else {
                "no model at hand"
            };
            return Err((ListStatus::Off(why.into()), false));
        }
        #[cfg(test)]
        if let Some(vector) = tests::ASKED.with(std::cell::Cell::take) {
            return Ok(vector);
        }
        if !session.supplied() {
            let reason = if index.mine.is_some() && request.from == 0 {
                "no model"
            } else {
                "no model given"
            };
            return Err((ListStatus::Off(reason.into()), false));
        }
        if passages != 0 || !session.starts_in_background() {
            session
                .prepare()
                .map_err(|why| (ListStatus::Failed(why), false))?;
        }
        if passages == 0 {
            let where_ = if index.index.summary.meaning_coverage().passages == 0 {
                "in this index"
            } else {
                "inside the limits"
            };
            return Err((
                ListStatus::Skipped(format!("no passage served by {MAKER} {where_}")),
                false,
            ));
        }
        session
            .question(question, started)
            .map_err(|why| (ListStatus::Failed(why), true))
    };
    Ok((asked, meaning))
}

struct Ranked<'a> {
    words: Option<WordList<'a>>,
    scored: Vec<Hit>,
    filter: jsr_engine::SearchFilter,
    meaning_eligible: usize,
}

fn search_using(
    snapshot: &SearchIndex,
    request: &Request,
    asked: Mode,
    meaning: impl FnOnce(&str, u64) -> QuestionResult,
) -> Result<Answer, SearchError> {
    search_using_facts(snapshot, request, asked, meaning, false, None)
}

fn search_using_facts(
    snapshot: &SearchIndex,
    request: &Request,
    asked: Mode,
    meaning: impl FnOnce(&str, u64) -> QuestionResult,
    facts: bool,
    typed: Option<&Typed>,
) -> Result<Answer, SearchError> {
    let (mut ranked, mut metadata) = rank_using(snapshot, request, asked, meaning, 0, typed)?;
    if let Some(typed) = typed {
        metadata.word_corrections.clone_from(&typed.corrections);
        metadata.word_spellings.clone_from(&typed.shown);
    }
    if facts
        && metadata.mode == Mode::Words
        && request.sort()? == SearchOrder::Relevance
        && let Some(list) = ranked.words.take()
    {
        let (list, added) =
            discovery::facts_first(&snapshot.index, &request.question, list, &ranked.filter)?;
        metadata.count += added;
        metadata.more = request.from + request.n < metadata.count;
        ranked.words = Some(list);
    }
    let take = request.n.min(PAGE_END - request.from);
    let hits = if metadata.mode == Mode::Words {
        let list = ranked
            .words
            .as_ref()
            .ok_or_else(|| usage("word list unavailable"))?;
        word_hits(list, request.from, take)?
    } else {
        ranked
            .scored
            .into_iter()
            .skip(request.from)
            .take(take)
            .collect()
    };
    if let Some(list) = &ranked.words {
        let mut evidence = WordEvidence::summary(list);
        if metadata.mode == Mode::Words {
            evidence.matched = (request.from..request.from + hits.len())
                .map(|i| list.matching_body_words(i).count())
                .collect();
        }
        // Counted by the typed words, an other spelling standing for its word.
        if let Some(typed) = typed.filter(|typed| !typed.alike.is_empty()) {
            let stands = |word: &str, held: &str| {
                held == word || typed.alike.iter().any(|(a, o)| a == word && o == held)
            };
            let asked: Vec<&String> = typed
                .asked
                .iter()
                .filter(|word| list.body_terms().any(|(term, _)| stands(word, term)))
                .collect();
            evidence.terms = asked.len();
            evidence.missing = asked
                .iter()
                .filter(|word| {
                    !list
                        .body_terms()
                        .any(|(term, seen)| seen && stands(word, term))
                })
                .map(|word| (*word).clone())
                .collect();
            evidence.all_in_body = snapshot.index.holding_all_alike(
                &typed.base,
                &ranked.filter,
                &typed.asked,
                &typed.alike,
            )?;
            if metadata.mode == Mode::Words {
                evidence.matched = (request.from..request.from + hits.len())
                    .map(|i| {
                        asked
                            .iter()
                            .filter(|word| list.matching_body_words(i).any(|w| stands(word, w)))
                            .count()
                    })
                    .collect();
            }
        }
        metadata.word_evidence = Some(evidence);
        if metadata.mode == Mode::Words {
            metadata.leading = list.leading;
        }
    }
    Ok(Answer { hits, metadata })
}

fn rank_using<'a>(
    snapshot: &'a SearchIndex,
    request: &Request,
    asked: Mode,
    meaning: impl FnOnce(&str, u64) -> QuestionResult,
    reserve: usize,
    typed: Option<&Typed>,
) -> Result<(Ranked<'a>, Metadata), SearchError> {
    request.validate()?;
    if request.at.as_ref().is_some_and(|at| *at != snapshot.at) {
        return Err(SearchError::Restart(
            "index changed; ask again from the start".into(),
        ));
    }
    let index = &snapshot.index;
    let order = request.sort()?;
    let mut filter = request.filter(snapshot)?;
    if request.all_words_first && order != SearchOrder::Relevance {
        filter.all_first = Some(jsr_engine::WordGroups {
            asked: typed.map(|typed| typed.asked.clone()).unwrap_or_default(),
            alike: typed.map(|typed| typed.alike.clone()).unwrap_or_default(),
        });
    }
    let query = &request.question;
    let end = (request.from + request.n).min(PAGE_END);
    let keep = end.max(reserve);
    let bounded = &query[..query.floor_char_boundary(MAX_PASSAGE_BYTES)];
    // A plain search is literal; typing, Enter and `--all` take the question
    // as `typed` holds it (`discovery::telling::searched`).
    let literal = if plant("plain-search-takes-question-words-out") {
        discovery::telling::searched(query)
    } else {
        std::borrow::Cow::Borrowed(query.as_str())
    };
    let words_query = if asked != Mode::Words && plant("meaning-word-fallback-uses-cut-query") {
        bounded
    } else {
        typed.map_or(&*literal, |typed| &typed.base)
    };
    let (scope, mut words) = match (asked, typed.and_then(|t| t.printed.as_ref())) {
        (Mode::Words | Mode::Both, Some(printed)) => {
            // A proposed split limits only lexical matches. Keep the original
            // model scope and intersect the evidence with the user's filters.
            let scope = index.search_scope(&filter, None)?;
            let mut places = printed.clone();
            if let Some(allowed) = &scope.allowed {
                places.retain(|key| allowed.contains(key));
            }
            let words = index.rank_words(
                words_query,
                jsr_engine::Within {
                    allowed: Some(&places),
                    ..scope.within()
                },
                order,
                keep,
            )?;
            (scope, Some(words))
        }
        (Mode::Words, None) => {
            let (scope, words) = index.rank_filtered_words(words_query, &filter, order, keep)?;
            (scope, Some(words))
        }
        (Mode::Both, None) => {
            let scope = index.search_scope(&filter, Some(query))?;
            let words = index.rank_words(
                words_query,
                scope.within(),
                SearchOrder::Relevance,
                if order == SearchOrder::Relevance {
                    keep.max(COMBINED_LIST)
                } else {
                    COMBINED_LIST
                },
            )?;
            (scope, Some(words))
        }
        (Mode::Meaning, _) => (index.search_scope(&filter, None)?, None),
    };
    if let Some(wider) = typed.and_then(|typed| typed.starts.as_ref())
        && let Some(whole) = words.take_if(|_| order == SearchOrder::Relevance && !scope.quoted)
    {
        let keep = if asked == Mode::Both {
            keep.max(COMBINED_LIST)
        } else {
            keep
        };
        let expanded = index.rank_words(wider, scope.within(), order, keep)?;
        words = Some(expanded.whole_matches_first(whole, keep)?);
    }
    // Other spellings of a word some file holds as typed: their files come
    // after every file holding it as typed.
    if let Some(typed) = typed.filter(|typed| !typed.below.is_empty())
        && let Some(whole) = words.take_if(|_| order == SearchOrder::Relevance && !scope.quoted)
    {
        let keep = if asked == Mode::Both {
            keep.max(COMBINED_LIST)
        } else {
            keep
        };
        let question = typed.starts.as_deref().unwrap_or(&typed.base);
        let wider = typed
            .below
            .iter()
            .fold(question.to_owned(), |q, (_, other)| q + " " + other);
        let expanded = index.rank_words(&wider, scope.within(), order, keep)?;
        words = Some(expanded.below_typed(whole, &typed.below, &typed.foreign, keep)?);
    }
    // A word found through an other spelling, form or correction counts as
    // held, as does a word naming the file's kind ("pdf", "fotos"): such a
    // file comes before those above it holding fewer asked words. Beside a
    // kind word, little words ("the", "vom") are not counted.
    if let Some(typed) = typed
        && order == SearchOrder::Relevance
        && !scope.quoted
    {
        let asked = kinds::counted_words(&typed.asked);
        words = words.map(|list| list.alike_first(&asked, &typed.alike, &typed.foreign));
    }
    // "wann", "wie viel": each file cites the line holding the day or sum
    // asked for, as typed, on Enter and with `--all`.
    if typed.is_some()
        && let Some(value) = discovery::telling::answer(query)
    {
        words = words.map(|list| list.answering(value));
    }
    if let (Some((_, path)), Some(recorded)) = (&mut filter.path, &scope.path) {
        path.clone_from(recorded);
    }
    let allowed = scope.allowed.as_ref();
    let meaning_coverage = index.summary.meaning_coverage();
    let passages = if plant("meaning-rank-parked") && scope.passages == 0 {
        index.summary.meaning.values().map(|c| c.passages).sum()
    } else {
        scope.passages
    };
    let mut cut = words.as_ref().is_some_and(|list| list.cut);
    let mut extra = Vec::new();
    let (meaning_hits, meaning_status, maker, ranking, code) = match meaning(bounded, passages) {
        Ok(vector) => {
            #[cfg(feature = "planted")]
            let latest = if plant("search-meaning-repins") {
                Some(SearchIndex::open(&snapshot.path)?)
            } else {
                None
            };
            #[cfg(feature = "planted")]
            let index = latest.as_ref().map_or(index, |latest| &latest.index);
            cut |= bounded.len() != query.len()
                || (vector.tokens > TOKEN_LIMIT && !plant("meaning-question-token-cut-ignored"));
            let exact = request.exact
                || (request.n > COMBINED_LIST && plant("search-code-over-100-is-exact"));
            let limit = if exact && order == SearchOrder::Relevance {
                end.max(COMBINED_LIST)
            } else if exact {
                usize::MAX
            } else {
                jsr_meaning::code_search_limit()
            };
            let (hits, code) = index.search_meaning_filtered(
                &vector.numbers,
                MAKER,
                query,
                limit,
                exact,
                scope.within(),
            )?;
            if let Some(code) = code
                && allowed.is_some()
                && code.passages != passages
            {
                return Err(jsr_engine::Error::new(
                    jsr_engine::Kind::Damaged,
                    "code passage count disagrees with the meaning summary",
                )
                .into());
            }
            // Keep the original ranking and scores intact. Only discovery
            // can append candidates, using the same vector and scope.
            if reserve != 0
                && hits.len() == limit
                && scope.vectors.unwrap_or(snapshot.vectors()?) > limit
                && !plant("discovery-starves-meaning")
            {
                let others = index.other_vector_places(&scope, &hits, reserve)?;
                if !others.is_empty() {
                    extra = index
                        .search_meaning_filtered(
                            &vector.numbers,
                            MAKER,
                            query,
                            limit,
                            false,
                            jsr_engine::Within {
                                allowed: Some(&others),
                                ..scope.within()
                            },
                        )?
                        .0;
                }
            }
            // A reading with next to no words ("®" from a photo) is near
            // anything by meaning. Its name and words may still find it.
            if !plant("meaning-ranks-empty-readings") {
                extra = without_empty_readings(index, extra)?;
            }
            let hits = if plant("meaning-ranks-empty-readings") {
                hits
            } else {
                without_empty_readings(index, hits)?
            };
            (
                hits,
                ListStatus::Ran,
                Some(MAKER),
                Some(if exact { "exact" } else { "code" }),
                code,
            )
        }
        Err((status, tried)) => {
            cut |= tried && bounded.len() != query.len();
            (Vec::new(), status, None, None, None)
        }
    };
    let fallback = (asked != Mode::Words)
        .then(|| meaning_status.reason().map(str::to_owned))
        .flatten();
    let word_count = words.as_ref().map_or(0, |list| list.count);
    let mode = match (asked, word_count, meaning_hits.is_empty(), &meaning_status) {
        (Mode::Both, 1.., false, _) => Mode::Both,
        (Mode::Both, 0, false, _) if plant("search-combines-an-empty-list") => Mode::Both,
        (Mode::Both, 0, false, _) | (Mode::Meaning, _, _, ListStatus::Ran) => Mode::Meaning,
        _ => Mode::Words,
    };
    if request.from > 0 && mode != asked {
        let reason = fallback.as_deref().unwrap_or("a required list is empty");
        return Err(SearchError::Restart(format!(
            "{} not available: {reason}; ask again from the start",
            asked.name()
        )));
    }
    let (mut hits, count) = if mode == Mode::Words {
        if scope.quoted {
            words = Some(
                index
                    .rank_filtered_words(words_query, &filter, order, keep)?
                    .1,
            );
        } else if words.is_none() || (asked == Mode::Both && order != SearchOrder::Relevance) {
            words = Some(index.rank_words(words_query, scope.within(), order, keep)?);
        }
        let list = words
            .as_ref()
            .ok_or_else(|| usage("word list unavailable"))?;
        cut |= list.cut;
        (Vec::new(), list.count)
    } else {
        let mut hits = if mode == Mode::Both {
            let list = words
                .as_ref()
                .ok_or_else(|| usage("word list unavailable"))?;
            let lexical = list
                .hits(0, COMBINED_LIST)?
                .into_iter()
                .map(|(hit, _)| hit)
                .collect();
            combine(lexical, meaning_hits)
        } else {
            meaning_hits
                .into_iter()
                .enumerate()
                .map(|(i, file)| {
                    let near = Some(file.score);
                    let mut hit = Hit::new(
                        file,
                        Mode::Meaning,
                        Ranks {
                            words: None,
                            meaning: Some(i + 1),
                        },
                    );
                    hit.near = near;
                    hit
                })
                .collect()
        };
        if order != SearchOrder::Relevance {
            hits.sort_by(|a, b| {
                let (a, b) = (&a.file, &b.file);
                order
                    .compare_times(a.changed, b.changed)
                    .then_with(|| a.path_bytes.cmp(&b.path_bytes))
                    .then_with(|| a.folder_bytes.cmp(&b.folder_bytes))
            });
        }
        let count = if request.exact && order == SearchOrder::Relevance {
            match scope.vectors {
                Some(count) => count,
                None => snapshot.vectors()?,
            }
        } else {
            hits.len()
        };
        (hits, count)
    };
    if !extra.is_empty() {
        let lexical: std::collections::BTreeSet<_> =
            words.iter().flat_map(WordList::locations).collect();
        for (i, hit) in extra.into_iter().enumerate() {
            if !lexical.contains(&(hit.folder_bytes.as_slice(), hit.path_bytes.as_slice())) {
                hits.push(Hit::new(
                    hit,
                    Mode::Meaning,
                    Ranks {
                        words: None,
                        meaning: Some(COMBINED_LIST + i + 1),
                    },
                ));
            }
        }
    }
    let words_status = if words.is_some() {
        ListStatus::Ran
    } else {
        ListStatus::Off("not asked".into())
    };
    let searched = [
        (Mode::Words, &words_status),
        (Mode::Meaning, &meaning_status),
    ]
    .into_iter()
    .filter_map(|(mode, status)| (*status == ListStatus::Ran).then_some(mode))
    .collect();
    let not_covered = if plant("meaning-words-coverage-lost") && asked == Mode::Words {
        "{}".into()
    } else {
        index.coverage()
    };
    let not_covered = serde_json::from_str(&not_covered)
        .map_err(|error| jsr_engine::Error::new(jsr_engine::Kind::Damaged, error.to_string()))?;
    let reports = snapshot
        .mine
        .as_ref()
        .and_then(|mine| {
            let run = &mine.places().run;
            jsr_sys::owned::check(run, jsr_sys::PlaceKind::Run).ok()?;
            personal::journal::Journal::new(run).last_reports()
        })
        .unwrap_or_default();
    let language_profile = reports
        .waiting
        .as_ref()
        .and(snapshot.mine.as_ref())
        .map(|mine| (mine.places().clone(), reports.wait_settings));
    let waiting_for_languages = reports.waiting;
    let waiting_for_reader = reports.reader;
    let vectors = snapshot.vectors()?;
    let meaning_eligible = if meaning_status == ListStatus::Ran {
        scope.vectors.unwrap_or(vectors)
    } else {
        0
    };
    Ok((
        Ranked {
            words,
            scored: hits,
            filter,
            meaning_eligible,
        },
        Metadata {
            commit: index.reader.commit_number(),
            at: snapshot.at.clone(),
            asked,
            mode,
            searched,
            words: words_status,
            meaning: meaning_status,
            fallback,
            question_cut: cut,
            maker,
            ranking,
            code,
            from: request.from,
            n: request.n,
            count,
            more: end < count,
            covers: Coverage {
                listed: index.summary.places,
                text: index.summary.findable(),
                // Ranking can use a verified prefix, but it is not full coverage.
                vectors: if plant("meaning-counts-partial-as-complete") {
                    vectors as u64
                } else {
                    (vectors as u64).saturating_sub(meaning_coverage.partial)
                },
            },
            word_evidence: None,
            not_covered,
            meaning_coverage,
            personal: snapshot.mine.is_some(),
            current_reader_pages: index.summary.recognition.waiting,
            word_corrections: Vec::new(),
            word_spellings: Vec::new(),
            named: None,
            leading: None,
            retained_language_pages: waiting_for_languages
                .as_ref()
                .map(|w| w.retained_pages(&index.summary)),
            waiting_for_languages,
            language_profile,
            waiting_for_reader,
        },
    ))
}

fn word_hits(list: &WordList<'_>, from: usize, n: usize) -> Result<Vec<Hit>, SearchError> {
    Ok(list
        .hits(from, n)?
        .into_iter()
        .map(|(hit, rank)| {
            Hit::new(
                hit,
                Mode::Words,
                Ranks {
                    words: Some(rank),
                    meaning: None,
                },
            )
        })
        .collect())
}

/// Each file's part of its list, by how far it stands above the lowest score. The word list
/// comes in tiers (files holding a word as typed, then those with another spelling of it), so
/// its last file is not always the one with the lowest score. Measured from the last one, a
/// list ending on a high score turned over: "internet rechnung" put the bills behind a hundred
/// other files.
fn shares(list: &[EngineHit]) -> Vec<f64> {
    let mut scores = list.iter().map(|hit| hit.score);
    let lowest = if plant("search-measures-from-the-last") {
        scores.next_back()
    } else {
        scores.reduce(f64::min)
    };
    let Some(lowest) = lowest else {
        return Vec::new();
    };
    let floor = if list.len() == COMBINED_LIST {
        lowest
    } else {
        lowest.min(0.0)
    };
    let sum: f64 = list.iter().map(|hit| hit.score - floor).sum();
    list.iter()
        .map(|hit| {
            if sum == 0.0 {
                1.0 / list.len() as f64
            } else {
                (hit.score - floor) / sum
            }
        })
        .collect()
}

/// Fewer real words than this (two letters or more), and too few letters
/// for a line of script without spaces, is a reading with next to nothing
/// in it: "®" or "an |" from a photo. A short note ("call the plumber")
/// keeps its place.
const HANDFUL: usize = 3;
/// Only readings this small are looked at; anything larger holds words.
const SMALL_READING: u64 = 512;
/// Meaning hits looked at, in rank order; past these nobody looks.
const LOOKED_AT: usize = 64;

/// The meaning hits without readings that hold next to no words.
fn without_empty_readings(
    index: &jsr_engine::Index,
    hits: Vec<EngineHit>,
) -> Result<Vec<EngineHit>, SearchError> {
    let mut kept = Vec::with_capacity(hits.len());
    for (i, hit) in hits.into_iter().enumerate() {
        if i < LOOKED_AT {
            let (_, place) = index.ranked_place(&hit.folder_bytes, &hit.path_bytes)?;
            if let Some(text) = index.comparison_text(&place, SMALL_READING)?
                && next_to_nothing(&text)
            {
                continue;
            }
        }
        kept.push(hit);
    }
    Ok(kept)
}

fn next_to_nothing(text: &str) -> bool {
    let mut words = 0;
    let mut letters = 0;
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        let count = word.chars().filter(|c| c.is_alphabetic()).count();
        if count >= 2 {
            words += 1;
            letters += count;
        }
    }
    words < HANDFUL && letters < 4 * HANDFUL
}

fn combine(words: Vec<EngineHit>, meaning: Vec<EngineHit>) -> Vec<Hit> {
    let ws = shares(&words);
    let ms = shares(&meaning);
    let mut identities = BTreeMap::new();
    let mut hits = Vec::new();
    for (i, (mut file, share)) in words.into_iter().zip(ws).enumerate() {
        identities.insert((file.folder_bytes.clone(), file.path_bytes.clone()), i);
        file.score = if plant("search-no-word-shares") {
            0.0
        } else {
            share
        };
        hits.push(Hit::new(
            file,
            Mode::Words,
            Ranks {
                words: Some(i + 1),
                meaning: None,
            },
        ));
    }
    for (i, (mut file, share)) in meaning.into_iter().zip(ms).enumerate() {
        let near = Some(file.score);
        if let Some(&j) = identities.get(&(file.folder_bytes.clone(), file.path_bytes.clone())) {
            let hit = &mut hits[j];
            hit.file.score += share;
            hit.file.passage = file.passage;
            hit.found_by = Mode::Both;
            hit.ranks.meaning = Some(i + 1);
            hit.near = near;
        } else {
            file.score = share;
            let mut hit = Hit::new(
                file,
                Mode::Meaning,
                Ranks {
                    words: None,
                    meaning: Some(i + 1),
                },
            );
            hit.near = near;
            hits.push(hit);
        }
    }
    hits.sort_by(|a, b| b.file.score.total_cmp(&a.file.score));
    hits
}

#[cfg(test)]
mod tests;
