//! A relevance shortlist for a person looking for a file by any remembered clue.
use crate::{
    Hit, ListStatus, MAX_NAME_QUERY, Metadata, Mode, NameHit, NameSearch, Ranked, Request,
    SearchError, SearchIndex, SearchSession,
    names::{asked_key, normalized, separators, suffix},
    prepare, rank_using, usage, word_hits,
};
use jsr_engine::{SearchOrder, Typed, WordList, json::Obj, kind_words, plant};
use std::{
    borrow::Borrow,
    cell::OnceCell,
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

mod amounts;
mod dates;
pub(crate) use dates::{days_either, days_in, days_in_name, days_without_year, names_month};

/// The times a question names for the day of a mail (engine `AskedTime`).
pub(crate) fn mail_times(question: &str) -> Vec<jsr_engine::AskedTime> {
    dates::mail_times(question)
}
/// Whether a word asks for the newest or the oldest: "letzte", "first".
pub(crate) fn asks_latest(word: &str) -> bool {
    latest::asks(word)
}
/// What a question's word does in choosing a mailbox's mail: little words and words naming
/// a mail or any file ("von", "der", "mail") choose none beside a telling word; "letzte"
/// asks for the newest.
pub(crate) fn mail_word_role(word: &str) -> jsr_engine::WordRole {
    if latest::asks(word) {
        if latest::newest(word) {
            jsr_engine::WordRole::Newest
        } else {
            jsr_engine::WordRole::Little
        }
    } else if crate::kinds::little(word)
        || if plant("mail-other-kind-words-little") {
            kind_words::is_kind_word(word)
        } else {
            // "mail" or "datei" says nothing of which mail; "fotos" says what it holds.
            kind_words::holds(word, "mbox")
        }
    {
        jsr_engine::WordRole::Little
    } else {
        jsr_engine::WordRole::Telling
    }
}
mod compound;
mod dotless;
mod groups;
mod latest;
mod related;
pub(crate) mod telling;
pub use groups::{CopyLocation, FileGroup};
pub use telling::{little, little_words};

// Reserve extra places before collapsing copies. Even two disjoint pools
// still fit the existing 10,000-position continuation window.
const LIMIT: usize = 4096;
/// Puts a file lifted by its name but lacking a clue after every file the
/// same evidence lifts that holds them all.
const PARTIAL: usize = 8 * LIMIT;
/// Files of a folder that answers the question shown among the first papers.
const FOLDER_SHOWN: usize = 3;
/// The most letters of a first line read as a paper's title.
const TITLE: usize = 80;
/// The tier of pictures of a time the question names, and how many of
/// them come near the top.
const TIME_PICTURES: usize = 6;
const TIME_SHOWN: usize = 8;
/// The tier of photos found by where or when they were taken.
const TAKEN: usize = 7;
/// As many papers as the window shows without scrolling come before such photos, where none
/// are asked for; then a few photos together, so that they fill its line of images.
const PAPERS_FIRST: usize = 2 * 9;
/// How many: more than one line holds, so that its last place tells of the others.
const TAKEN_SHOWN: usize = 16;
/// Moves the first papers sharing no word of such a question past them.
const FOLDER_BEHIND: usize = 4 * FOLDER_SHOWN;
/// Files read for an asked month, in the order the question's words give.
const MONTH_READS: usize = 32;
// Files near the top whose equal evidence is ordered newest first.
const EQUALS: usize = 64;
// The model's closest files that a match on little words alone never passes.
const CLOSEST: usize = 3;

/// Keep this on the thread that owns the pinned index. The first unquoted
/// request prepares names. Ordinary content search never pays that cost.
pub struct Discovery<'a> {
    index: &'a SearchIndex,
    names: OnceCell<NameSearch<'a>>,
}

pub enum DiscoveryHit<'a> {
    Reading(Box<Hit>),
    Name(&'a NameHit<'a>),
}

pub struct DiscoveryPage<'a, M = Metadata> {
    pub hits: Vec<DiscoveryHit<'a>>,
    /// One group for each hit in page order.
    pub groups: Vec<FileGroup>,
    pub locations: usize,
    pub grouped: bool,
    pub content: M,
    pub names_searched: bool,
    pub name_matches: usize,
    pub word_matches: usize,
    pub meaning_eligible: usize,
    pub from: usize,
    pub total: usize,
    /// How many files have too little to do with the question; `Request::related` only.
    pub left_out: Option<usize>,
    /// Words of the question, as typed, that no file holds in its text or its name, and that were
    /// not searched otherwise either; `Request::apart` only.
    pub nowhere: Vec<String>,
    /// How many results stand behind the others; `Request::apart` only.
    pub less: usize,
    pub limited: bool,
    /// Interactive-only status; ordinary search/CLI JSON is unchanged.
    pub word_starts: Option<&'static str>,
    /// A word no file holds was searched as its other spellings or endings.
    pub word_forms: bool,
    /// A word no file holds and the one clear correction searched instead.
    /// Typing and `jsr search --all` take them; the window and the CLI say so,
    /// and the JSON names them in `searched_instead`. Literal searches take
    /// none; the assistants' search takes them through `Metadata`.
    pub word_corrections: Vec<(String, String)>,
    /// Other spellings and forms of typed words that were searched too, to
    /// mark as each file writes them; `other_spellings` in the JSON.
    pub word_spellings: Vec<String>,
}

impl SearchIndex {
    pub fn discovery(&self) -> Discovery<'_> {
        Discovery {
            index: self,
            names: OnceCell::new(),
        }
    }
}

impl<M: Borrow<Metadata>> DiscoveryPage<'_, M> {
    pub fn metadata(&self, obj: Obj) -> Obj {
        let content = self.content.borrow();
        let obj = obj
            .str("at", &content.at)
            .int("from", self.from as u64)
            .int("total", self.total as u64)
            .int("locations", self.locations as u64)
            .bool("grouped", self.grouped)
            .bool("names_searched", self.names_searched)
            .int("name_matches", self.name_matches as u64)
            .int("word_matches", self.word_matches as u64)
            .int("meaning_eligible", self.meaning_eligible as u64)
            .bool("limited", self.limited)
            .bool("more", self.from + self.hits.len() < self.total)
            .raw("content", &content.json_obj(Obj::new()).finish());
        let obj = match self.left_out {
            Some(files) => obj.int("left_out", files as u64),
            None => obj,
        };
        // Only present when a word was searched otherwise than typed.
        let obj = if self.word_corrections.is_empty() || plant("cli-hides-corrections") {
            obj
        } else {
            let pairs: Vec<_> = self
                .word_corrections
                .iter()
                .map(|(typed, searched)| {
                    Obj::new()
                        .str("typed", typed)
                        .str("searched", searched)
                        .finish()
                })
                .collect();
            obj.raw("searched_instead", &format!("[{}]", pairs.join(",")))
        };
        if self.word_spellings.is_empty() {
            obj
        } else {
            obj.strs(
                "other_spellings",
                self.word_spellings.iter().map(String::as_str),
            )
        }
    }

    /// For a person at the terminal: which words were searched instead of or
    /// beside the typed ones. None when every word was searched as typed.
    pub fn searched_note(&self) -> Option<String> {
        let mut lines: Vec<String> = self
            .word_corrections
            .iter()
            .filter(|_| !plant("cli-hides-corrections"))
            .map(|(typed, searched)| {
                format!("no file holds \"{typed}\"; searched \"{searched}\" instead")
            })
            .collect();
        if !self.word_spellings.is_empty() {
            let words: Vec<_> = self
                .word_spellings
                .iter()
                .map(|w| format!("\"{w}\""))
                .collect();
            lines.push(format!("also searched as {}", words.join(", ")));
        }
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    pub fn json(&self, query: &str) -> String {
        // A hit that looks like another on this page carries the line that tells it apart.
        let heads: Vec<&[String]> = self
            .hits
            .iter()
            .map(|hit| match hit {
                DiscoveryHit::Reading(hit) => hit.file.head.as_slice(),
                DiscoveryHit::Name(_) => &[],
            })
            .collect();
        let own = jsr_engine::own_lines(&heads);
        let hits: Vec<_> = self
            .hits
            .iter()
            .zip(&self.groups)
            .zip(&own)
            .map(|((hit, group), own)| {
                let obj = match hit {
                    DiscoveryHit::Reading(hit) => {
                        let obj = hit.json_obj().raw("sources", &sources(hit));
                        match own {
                            Some(own) => obj.str("own", own),
                            None => obj,
                        }
                    }
                    DiscoveryHit::Name(hit) => hit.json_obj().str("found_by", "name"),
                };
                group.describe(obj).finish()
            })
            .collect();
        self.metadata(Obj::new().str("query", query))
            .raw("hits", &format!("[{}]", hits.join(",")))
            .finish()
    }
}

fn sources(hit: &Hit) -> String {
    use jsr_engine::Location;
    let mut spans = Vec::new();
    for line in &hit.file.lines {
        for source in &line.sources {
            let obj = Obj::new()
                .int("line", line.line as u64)
                .int("from_byte", source.range.start as u64)
                .int("to_byte", source.range.end as u64)
                .str("jump", &source.jump(&hit.version));
            let obj = match &source.location {
                Location::Text => obj,
                Location::ScanLabel { label, page } => {
                    obj.str("scan_label", label).int("scan_page", *page as u64)
                }
                Location::Page(n) => obj.int("page", *n as u64),
                Location::Slide(n) => obj.int("slide", *n as u64),
                Location::Minute(n) => obj.int("minute", *n as u64),
                Location::Cell { sheet, cell, .. } => obj.str("sheet", sheet).str("cell", cell),
                Location::Member {
                    members,
                    member_line,
                } => {
                    let names: Vec<_> = members
                        .iter()
                        .map(|m| {
                            Obj::new()
                                .str("name", &m.name)
                                .int("entry", m.entry as u64)
                                .finish()
                        })
                        .collect();
                    obj.raw("members", &format!("[{}]", names.join(",")))
                        .int("member_line", *member_line as u64)
                }
                Location::Mail {
                    number,
                    subject,
                    from,
                    date,
                    attachment,
                    print: _,
                } => {
                    let obj = obj.raw(
                        "mail",
                        &Obj::new()
                            .int("number", *number as u64)
                            .str("subject", subject)
                            .str("from", from)
                            .opt_str("date", date.as_deref())
                            .finish(),
                    );
                    match attachment {
                        Some(name) => obj.str("attachment", name),
                        None => obj,
                    }
                }
                Location::Attachment { name } => obj.str("attachment", name),
            };
            spans.push(obj.finish());
        }
    }
    format!("[{}]", spans.join(","))
}

// Keep the original reading wherever both routes found the same native
// location. A normalized or displayed name is never a retrieval identity.
enum Pick<'a> {
    Word(usize),
    Scored(usize),
    Name(&'a NameHit<'a>),
}

/// A bounded slice of one completed desktop ranking, ready to cite in
/// order. The caller keeps it only for the same question and snapshot.
pub struct PreparedDiscovery<'a> {
    plan: SearchPlan<'a>,
    content: Arc<Metadata>,
}

impl<'a> PreparedDiscovery<'a> {
    /// The next retained position, or none after this portion is exhausted
    /// or was cancelled. Other result positions can be searched anew.
    pub fn next_from(&self) -> Option<usize> {
        self.plan
            .next
            .filter(|_| !self.plan.rows.as_slice().is_empty())
    }

    pub fn next_page(
        &mut self,
        n: usize,
        current: impl Fn() -> bool,
    ) -> Result<Option<DiscoveryPage<'a, Arc<Metadata>>>, SearchError> {
        if n > 1000 {
            return Err(usage("limit exceeds 1000"));
        }
        self.plan.page(n, Arc::clone(&self.content), current)
    }
}

enum Citation<'a> {
    Name(&'a NameHit<'a>),
    Word(usize),
    Ready(Box<Hit>),
}

struct SearchPlan<'a> {
    rows: std::vec::IntoIter<(Citation<'a>, FileGroup)>,
    words: Option<WordList<'a>>,
    next: Option<usize>,
    // These describe the ranked set, not the number of citations read yet.
    total: usize,
    grouped: bool,
    locations: usize,
    names_searched: bool,
    name_matches: usize,
    word_matches: usize,
    meaning_eligible: usize,
    limited: bool,
    left_out: Option<usize>,
    nowhere: Vec<String>,
    less: usize,
    word_starts: Option<&'static str>,
    word_forms: bool,
    word_corrections: Vec<(String, String)>,
    word_spellings: Vec<String>,
}

impl<'a> SearchPlan<'a> {
    fn page<M>(
        &mut self,
        n: usize,
        content: M,
        current: impl Fn() -> bool,
    ) -> Result<Option<DiscoveryPage<'a, M>>, SearchError> {
        // A failed or replaced portion may have consumed some material. It
        // must never be reused or exposed under a later continuation.
        let from = self
            .next
            .take()
            .ok_or_else(|| usage("Search portion was replaced."))?;
        let count = n.min(self.rows.len());
        let mut groups = Vec::with_capacity(count);
        let mut hits = Vec::with_capacity(count);
        for (citation, group) in self.rows.by_ref().take(count) {
            if !current() {
                return Ok(None);
            }
            let hit = match citation {
                Citation::Name(name) => DiscoveryHit::Name(name),
                Citation::Word(i) => {
                    let list = self
                        .words
                        .as_ref()
                        .ok_or_else(|| usage("word list unavailable"))?;
                    let hit = word_hits(list, i, 1)?
                        .pop()
                        .ok_or_else(|| usage("missing ranked file"))?;
                    DiscoveryHit::Reading(Box::new(hit))
                }
                Citation::Ready(hit) => DiscoveryHit::Reading(hit),
            };
            groups.push(group);
            hits.push(hit);
        }
        if !current() {
            return Ok(None);
        }
        self.next = Some(from + hits.len());
        Ok(Some(DiscoveryPage {
            hits,
            groups,
            grouped: self.grouped,
            locations: self.locations,
            from,
            total: self.total,
            names_searched: self.names_searched,
            name_matches: self.name_matches,
            word_matches: self.word_matches,
            meaning_eligible: self.meaning_eligible,
            limited: self.limited,
            left_out: self.left_out,
            nowhere: self.nowhere.clone(),
            less: self.less,
            word_starts: self.word_starts,
            word_forms: self.word_forms,
            word_corrections: self.word_corrections.clone(),
            word_spellings: self.word_spellings.clone(),
            content,
        }))
    }
}

impl Discovery<'_> {
    /// Reuse the recorded names of this exact pinned index, whether the
    /// caller combines clues or explicitly looks at names and paths alone.
    pub fn recorded_names(&self) -> Result<&NameSearch<'_>, crate::Error> {
        if let Some(names) = self.names.get() {
            return Ok(names);
        }
        let names = self.index.names()?;
        Ok(self.names.get_or_init(|| names))
    }

    /// What the camera of a recorded picture noted, once a search or
    /// `NameSearch::photos` read it.
    pub fn photo_of(&self, root: &[u8], path: &[u8]) -> Option<&crate::photos::Photo> {
        self.names.get()?.recorded(root, path)?.photo()
    }

    pub fn search(
        &self,
        request: &Request,
        session: &mut SearchSession,
    ) -> Result<DiscoveryPage<'_>, SearchError> {
        self.find(request, session, true, false)
    }

    /// The same candidates as search, with a separate hit for every location.
    pub fn locations(
        &self,
        request: &Request,
        session: &mut SearchSession,
    ) -> Result<DiscoveryPage<'_>, SearchError> {
        self.find(request, session, false, false)
    }

    /// Keep normal exact hits first, but also allow a bounded last-word prefix
    /// for an interactive caller, and other spellings and endings of a word no
    /// file holds. Names and meaning receive only the actual clue.
    pub fn typing(
        &self,
        request: &Request,
        session: &mut SearchSession,
        grouped: bool,
    ) -> Result<DiscoveryPage<'_>, SearchError> {
        self.find(request, session, grouped, true)
    }

    /// Like typing, but return no page if a newer interactive request has
    /// replaced this one. Only completed views and full pages are kept.
    pub fn typing_while(
        &self,
        request: &Request,
        session: &mut SearchSession,
        grouped: bool,
        current: impl Fn() -> bool,
    ) -> Result<Option<DiscoveryPage<'_>>, SearchError> {
        self.find_while(request, session, grouped, true, current)
    }

    /// Rank once, then keep at most `keep` selections for the interactive
    /// caller to cite in order. The literal APIs use the same rank and
    /// citation steps but still return their requested page in one call.
    pub fn prepare_typing(
        &self,
        request: &Request,
        session: &mut SearchSession,
        grouped: bool,
        keep: usize,
        current: impl Fn() -> bool,
    ) -> Result<Option<PreparedDiscovery<'_>>, SearchError> {
        if keep > 1000 {
            return Err(usage("limit exceeds 1000"));
        }
        let Some((plan, content)) =
            self.plan_while(request, session, grouped, true, keep, current)?
        else {
            return Ok(None);
        };
        Ok(Some(PreparedDiscovery {
            plan,
            content: Arc::new(content),
        }))
    }

    fn find(
        &self,
        request: &Request,
        session: &mut SearchSession,
        grouped: bool,
        typing: bool,
    ) -> Result<DiscoveryPage<'_>, SearchError> {
        self.find_while(request, session, grouped, typing, || true)?
            .ok_or_else(|| usage("Search did not finish."))
    }

    fn find_while(
        &self,
        request: &Request,
        session: &mut SearchSession,
        grouped: bool,
        typing: bool,
        current: impl Fn() -> bool,
    ) -> Result<Option<DiscoveryPage<'_>>, SearchError> {
        let Some((mut plan, content)) =
            self.plan_while(request, session, grouped, typing, request.n, &current)?
        else {
            return Ok(None);
        };
        plan.page(request.n, content, current)
    }

    fn plan_while(
        &self,
        request: &Request,
        session: &mut SearchSession,
        grouped: bool,
        typing: bool,
        keep: usize,
        current: impl Fn() -> bool,
    ) -> Result<Option<(SearchPlan<'_>, Metadata)>, SearchError> {
        // A replaced request is asked once; every later check answers for it.
        let replaced = std::cell::Cell::new(false);
        let current = || {
            let on = !replaced.get() && current();
            replaced.set(!on);
            on
        };
        if !current() {
            return Ok(None);
        }
        request.validate()?;
        let order = request.sort()?;
        if !typing && order != SearchOrder::Relevance || request.exact {
            return Err(usage("--all requires relevance order without --exact"));
        }
        let mut pool = request.clone();
        // Rank the same candidates (including word starts) before the optional display order.
        if order != SearchOrder::Relevance {
            pool.order = None;
        }
        pool.from = 0;
        pool.n = 1000;
        if pool.question.trim().is_empty() {
            pool.mode = Some(Mode::Words);
        }
        // "yilmaz" is read as Yılmaz when only that spelling is held.
        if (typing || request.spellings) && !jsr_engine::has_query_quotes(&pool.question) {
            pool.question = dotless::as_held(&pool.question, |words| {
                let mut held = self.index.index.held_spellings(words)?;
                // A name is looked for among a few spellings only: each
                // look reads every name.
                if words.len() <= 9 && held.iter().any(|h| !h) {
                    let names = self.recorded_names().map_err(|e| e.into_engine())?;
                    for (held, word) in held.iter_mut().zip(words) {
                        *held = *held || names.holds_word(word);
                    }
                }
                Ok::<_, SearchError>(held)
            })?;
        }
        // A sum of money named with its currency, or a day with its year,
        // is a fact a file holds or not, however either side wrote it.
        let facts =
            !jsr_engine::has_query_quotes(&pool.question) && pool.question.len() <= MAX_NAME_QUERY;
        let asked_amounts = if facts && !plant("discovery-ignores-amounts") {
            amounts::asked(&pool.question)
        } else {
            Vec::new()
        };
        let asked_dates = if facts && !plant("discovery-ignores-dates") {
            dates::dates(&pool.question)
        } else {
            Vec::new()
        };
        // A month with its year is such a fact too: "March 2024", "03/2024".
        let asked_months = if facts && !plant("discovery-ignores-months") {
            dates::months(&pool.question, true)
        } else {
            Vec::new()
        };
        // A file holds an asked sum, day or month in its text or its name;
        // a month either as asked (2) or only as a day in it (1).
        let facts_asked =
            !asked_amounts.is_empty() || !asked_dates.is_empty() || !asked_months.is_empty();
        // Given a file's path below its root, or just its name.
        // A sum typed without a currency, "412,80", is held best as typed.
        let typed_sums = amounts::typed_sums(&pool.question);
        let level = |path: &str, text: Option<&str>| {
            let name = path.rsplit('/').next().unwrap_or(path);
            // A whole sum typed without cents is held with any cents, below
            // a file holding it as typed.
            let held = amounts::holds_level(name, text, &asked_amounts);
            let exact = held == 2;
            if held > 0 && dates::holds(name, text, &asked_dates) {
                let level = |level: u8| if exact { level } else { level.min(1) };
                let level = level(dates::month_level(path, text, &asked_months));
                if typed_sums.iter().all(|sum| {
                    amounts::written_as(name, sum)
                        || text.is_some_and(|text| amounts::written_as(text, sum))
                }) || plant("discovery-sums-however-written")
                {
                    level
                } else {
                    level.min(1)
                }
            } else {
                0
            }
        };
        let holds = |path: &str, text: Option<&str>| level(path, text) > 0;
        // A finished question has no unfinished last word to complete.
        let finished = format!("{} ", pool.question);
        let typed = if (typing || request.spellings && !plant("all-skips-spellings"))
            && pool.mode != Some(Mode::Meaning)
        {
            let searched = telling::searched(if typing { &pool.question } else { &finished });
            self.index.index.typed(
                &searched,
                |word| {
                    self.recorded_names()
                        .map(|names| names.holds_word(word))
                        .map_err(|e| e.into_engine())
                },
                &current,
            )?
        } else {
            Typed::default()
        };
        let word_starts = match (typed.broad, &typed.starts) {
            (true, _) => Some("more"),
            (_, Some(_)) => Some("used"),
            _ => None,
        };
        if !current() {
            return Ok(None);
        }
        let (asked, meaning) = prepare(self.index, &pool, session)?;
        if !current() {
            return Ok(None);
        }
        let (
            Ranked {
                words,
                scored,
                filter,
                meaning_eligible,
            },
            content,
        ) = rank_using(
            self.index,
            &pool,
            asked,
            meaning,
            if plant("discovery-starves-distinct") {
                1000
            } else {
                LIMIT
            },
            (!typed.base.is_empty()).then_some(&typed),
        )?;
        if !current() {
            return Ok(None);
        }
        let clock = request.clock.unwrap_or_else(crate::when::now);
        // The time zone is read only for a question naming a time.
        let window = crate::when::asked(&pool.question, clock, 0).and_then(|_| {
            let offset = request
                .utc_offset
                .or_else(|| jsr_sys::local_offset(clock.div_euclid(1_000_000_000) as i64))
                .unwrap_or(0);
            crate::when::asked(&pool.question, clock, offset)
        });
        // What the cameras noted: when and where the pictures were taken.
        let named_question = !pool.question.trim().is_empty()
            && !jsr_engine::has_query_quotes(&pool.question)
            && pool.question.len() <= MAX_NAME_QUERY;
        if named_question {
            let records = self.recorded_names().map_err(|e| e.into_engine())?;
            records.photos().map_err(|e| e.into_engine())?;
        }
        // "screenshot from january": the latest january that holds a file of
        // the kind asked, within three years; else the latest january.
        let window = match window {
            Some(latest) if latest.bare_month && !plant("when-bare-month-this-year-only") => {
                let kinds: Vec<String> = jsr_tokenize::tokens(&pool.question)
                    .into_iter()
                    .filter(|word| kind_words::is_kind_word(word))
                    .collect();
                let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
                let mut chosen = None;
                if !kinds.is_empty() {
                    let records = self.recorded_names().map_err(|e| e.into_engine())?;
                    let mut candidate = Some(latest.clone());
                    for _ in 0..4 {
                        let Some(window) = candidate else { break };
                        if !records
                            .files_of_time(
                                &kinds,
                                |hit| window.picture_day(&hit.path, hit.taken(), hit.changed),
                                1,
                                &filter,
                            )
                            .is_empty()
                        {
                            chosen = Some(window);
                            break;
                        }
                        candidate = window.year_before();
                    }
                }
                Some(chosen.unwrap_or(latest))
            }
            other => other,
        };
        // "fotos von august 2025": a month with its year is a time as well,
        // for files of a kind.
        let month_window = if window.is_none() && !plant("discovery-kind-month-year-ignored") {
            let offset = request
                .utc_offset
                .or_else(|| jsr_sys::local_offset(clock.div_euclid(1_000_000_000) as i64))
                .unwrap_or(0);
            month_asked(pool.question.trim(), offset)
        } else {
            None
        };
        // "the latest payslip", "erste rechnung": the newest or the oldest
        // first among the files answering alike.
        let latest_asked = latest::asked(&pool.question, |word| {
            window.as_ref().is_some_and(|window| window.names(word))
        });
        // The model's list too, below its closest few.
        let scored = match &window {
            Some(window) if !scored.is_empty() => window.first_scored(
                &self.index.index,
                words.as_ref(),
                scored,
                crate::when::LOOKED_AT,
                CLOSEST,
            )?,
            _ => scored,
        };
        if request.from != 0 && request.mode != Some(content.mode) {
            return Err(SearchError::Restart(
                "search mode changed; restart search".into(),
            ));
        }
        let q = pool.question.trim();
        // Quotes are constraints on the content search. Never add a location
        // that bypasses them, or reinterpret a truncated question as a name.
        let use_names = !q.is_empty()
            && !jsr_engine::has_query_quotes(q)
            && pool.question.len() <= MAX_NAME_QUERY;
        let (locations, name_matches) = if use_names {
            let records = self.recorded_names().map_err(|e| e.into_engine())?;
            let found = records.ranked(q, LIMIT, &filter);
            // Never replace an actual spelling, a content hit or a model answer.
            if typing
                && asked != Mode::Meaning
                && found.1 == 0
                && scored.is_empty()
                && words.as_ref().is_none_or(|w| w.count == 0)
            {
                records.remembered_basename(q, LIMIT, &filter, &current)
            } else {
                found
            }
        } else {
            (Vec::new(), 0)
        };
        // Scans and photos are often named by their day and hold no text:
        // look for the asked sum or day in every recorded name.
        // A cheap first look at a name before reading facts in it.
        let needles: Vec<String> = asked_amounts
            .iter()
            .map(amounts::Amount::needle)
            .chain(asked_dates.iter().map(dates::Date::needle))
            .collect();
        // A month may be named by the folders, a sum or day only by the name.
        let near = |path: &[u8]| {
            let name = amounts::basename(path);
            needles
                .iter()
                .all(|needle| name.windows(needle.len()).any(|w| w == needle.as_bytes()))
                && asked_months.iter().all(|month| month.near(path))
        };
        let named = |path: &[u8]| {
            if near(path) {
                level(&String::from_utf8_lossy(path), None)
            } else {
                0
            }
        };
        let mut locations = locations;
        // Photos taken where or when the question asks, newest first.
        let mut taken: BTreeMap<(&[u8], &[u8]), usize> = BTreeMap::new();
        if use_names && !plant("discovery-photos-unasked") {
            let key = asked_key(q);
            let day = match asked_dates[..] {
                [ref date] if asked_months.is_empty() && asked_amounts.is_empty() => {
                    let (y, m, d) = date.key();
                    Some(crate::when::days(i64::from(y), m.into(), d.into()))
                }
                _ => None,
            };
            let today = clock.div_euclid(crate::when::DAY) as i64;
            if (asked_dates.is_empty() || day.is_some())
                && asked_amounts.is_empty()
                && asked_months.len() <= 1
                && crate::photos::may_ask(&key)
                && let Some(mut asked) = crate::photos::Asked::read(
                    &key,
                    window.as_ref().or(month_window.as_ref()),
                    day,
                    crate::when::civil(today).0,
                )
            {
                asked.unanswered = name_matches == 0
                    && words.as_ref().is_none_or(|list| list.count == 0)
                    && !plant("photos-time-alone-unanswered");
                let records = self.recorded_names().map_err(|e| e.into_engine())?;
                let found = records
                    .photos_asked(&asked, &filter)
                    .map_err(|e| e.into_engine())?;
                for hit in found.into_iter().take(LIMIT) {
                    taken.insert(
                        (hit.folder.path.as_slice(), hit.path.as_slice()),
                        taken.len(),
                    );
                    if !locations.iter().any(|(_, held)| std::ptr::eq(*held, hit)) {
                        locations.push((TAKEN, hit));
                    }
                }
            }
        }
        // Mailboxes listed for the day a question names: cited, to quote that day's mail.
        let mut dated_mailboxes: Vec<&NameHit<'_>> = Vec::new();
        if use_names && facts_asked && !plant("discovery-facts-skip-names") {
            let records = self.recorded_names().map_err(|e| e.into_engine())?;
            for hit in records.holding(near, |name| holds(name, None), &filter, LIMIT) {
                if !locations.iter().any(|(_, held)| std::ptr::eq(*held, hit)) {
                    locations.push((4, hit));
                }
            }
        }

        if !current() {
            return Ok(None);
        }
        // Pictures a folder names for all but one word, such as "urlaub".
        if use_names {
            let records = self.recorded_names().map_err(|e| e.into_engine())?;
            // Little words, "von" in "bilder von pauls geburtstag", need
            // no folder of their own.
            let spaced = separators(q);
            let told: Vec<&str> = spaced
                .split_whitespace()
                .filter(|word| !telling::little(word) || plant("names-little-folder-words"))
                .collect();
            let asked = if told.is_empty() { q } else { &told.join(" ") };
            for hit in records.folder_pictures(asked, LIMIT, &filter) {
                if !locations.iter().any(|(_, held)| std::ptr::eq(*held, hit)) {
                    locations.push((5, hit));
                }
            }
        }
        // A folder or file named by every telling word but no year answers
        // the question with a year, "einschulung tom fotos 2025", before the
        // papers holding only the year; one naming another year does not.
        let mut year_named = BTreeSet::new();
        if use_names && !plant("discovery-year-names-need-the-year") {
            let spaced = separators(q);
            let words: Vec<&str> = spaced.split_whitespace().collect();
            let years: Vec<&str> = words.iter().copied().filter(|w| year(w)).collect();
            let rest: Vec<&str> = words.iter().copied().filter(|w| !year(w)).collect();
            if let [asked_year] = years[..]
                && rest.iter().any(|clue| {
                    !suffix(clue)
                        && !telling::little(clue)
                        && !fact_word(clue)
                        && !kind_words::is_kind_word(clue)
                })
            {
                let records = self.recorded_names().map_err(|e| e.into_engine())?;
                let (found, _) = records.ranked(&rest.join(" "), LIMIT, &filter);
                for (_, hit) in found {
                    if names_other_year(&hit.path, asked_year)
                        && !plant("discovery-year-names-any-year")
                    {
                        continue;
                    }
                    year_named.insert((hit.folder.path.as_slice(), hit.path.as_slice()));
                    if !locations.iter().any(|(_, held)| std::ptr::eq(*held, hit)) {
                        locations.push((2, hit));
                    }
                }
            }
        }
        // Pictures of a time the question names, by the date in their name
        // or their change time: "fotos von letzter woche".
        if use_names
            && let Some(window) = window.as_ref().or(month_window.as_ref())
            && !plant("discovery-time-skips-pictures")
        {
            let spaced = asked_key(q);
            let words: Vec<&str> = spaced.split_whitespace().collect();
            let pictures = words.iter().any(|word| crate::names::picture_word(word));
            let clues: Vec<&str> = words
                .iter()
                .copied()
                .filter(|word| {
                    !window.names(&word.to_lowercase())
                        && !crate::names::picture_word(word)
                        && crate::kinds::held_without_writing(word).is_none()
                })
                .collect();
            if pictures {
                let records = self.recorded_names().map_err(|e| e.into_engine())?;
                for hit in records.pictures_of_time(
                    &clues,
                    |hit| window.picture_day(&hit.path, hit.taken(), hit.changed),
                    LIMIT,
                    &filter,
                ) {
                    if !locations.iter().any(|(_, held)| std::ptr::eq(*held, hit)) {
                        locations.push((TIME_PICTURES, hit));
                    }
                }
            }
        }
        // What changed since a day, where nothing else is asked for.
        let mut since: BTreeMap<(&[u8], &[u8]), usize> = BTreeMap::new();
        // "gestern", "mail von gestern": a question naming a time beside
        // little and kind words only lists the files of that time, newest
        // first, of the kind asked.
        if use_names
            && let Some(window) = &window
            && !plant("discovery-time-alone-finds-nothing")
        {
            let searched = telling::searched(q);
            let spaced = asked_key(&searched);
            let words: Vec<String> = spaced.split_whitespace().map(str::to_lowercase).collect();
            let pictures = words.iter().any(|word| crate::names::picture_word(word));
            let only_time = words.iter().all(|word| {
                window.names(word) || telling::little(word) || kind_words::is_kind_word(word)
            });
            if only_time && !pictures {
                let kinds: Vec<&str> = words
                    .iter()
                    .map(String::as_str)
                    .filter(|word| kind_words::is_kind_word(word))
                    .collect();
                let records = self.recorded_names().map_err(|e| e.into_engine())?;
                for hit in records.files_of_time(
                    &kinds,
                    |hit| window.picture_day(&hit.path, hit.taken(), hit.changed),
                    LIMIT,
                    &filter,
                ) {
                    if window.since() {
                        let place = (hit.folder.path.as_slice(), hit.path.as_slice());
                        since.insert(place, since.len());
                    }
                    if !locations.iter().any(|(_, held)| std::ptr::eq(*held, hit)) {
                        locations.push((TIME_PICTURES, hit));
                    }
                }
                // A mailbox changes whenever mail arrives, or when copied: "mail
                // von gestern" asks for one changed since yesterday; below, only
                // one holding a mail of that day stays, its row quoting it.
                if kinds.iter().any(|word| kind_words::holds(word, "mbox"))
                    && !plant("discovery-mailboxes-by-change-day")
                {
                    let since = |hit: &NameHit<'_>| {
                        let local = hit.changed + window.offset;
                        (local >= window.from).then_some(local.div_euclid(crate::when::DAY) as i64)
                    };
                    for hit in records
                        .files_of_time(&kinds, since, LIMIT, &filter)
                        .into_iter()
                        .filter(|hit| jsr_engine::is_mailbox(&hit.kind))
                    {
                        if !locations.iter().any(|(_, held)| std::ptr::eq(*held, hit)) {
                            locations.push((TIME_PICTURES, hit));
                        }
                        dated_mailboxes.push(hit);
                    }
                }
            }
        }
        // Asked in whole words, "fotos von mamas 80. geburtstag" or "photos
        // of mum's 70th birthday", a question no name answers finds the names
        // its short form finds: "fotos von mama 80 geburtstag".
        if use_names && name_matches == 0 && !plant("discovery-whole-words-short-form") {
            let spaced = separators(q);
            let mut owners = Vec::new();
            let short: Vec<String> = spaced
                .split_whitespace()
                .map(|w| {
                    if crate::kinds::little(w) || kind_words::is_kind_word(w) {
                        w.to_owned()
                    } else {
                        short_word(w, &mut owners)
                    }
                })
                .collect();
            let asked: Vec<&str> = spaced.split_whitespace().collect();
            if !short.is_empty()
                && short != asked
                && short.iter().any(|w| w.chars().any(char::is_alphabetic))
            {
                let records = self.recorded_names().map_err(|e| e.into_engine())?;
                let (found, _) = records.ranked(&short.join(" "), LIMIT, &filter);
                for (tier, hit) in found {
                    // "mamas" asks for "Mama", not "Mamaladen".
                    let path = hit.below_root();
                    if !owners.iter().all(|owner| {
                        path.split(|c: char| !c.is_alphanumeric())
                            .any(|word| word == owner)
                    }) {
                        continue;
                    }
                    if !locations.iter().any(|(_, held)| std::ptr::eq(*held, hit)) {
                        locations.push((tier, hit));
                    }
                }
            }
        }
        let mut names = BTreeMap::new();
        for (i, &(tier, name)) in locations.iter().enumerate() {
            names.insert(
                (name.folder.path.as_slice(), name.path.as_slice()),
                (i, tier),
            );
        }
        let key = if use_names {
            asked_key(q)
        } else {
            String::new()
        };
        let clues: Vec<_> = key.split_whitespace().collect();
        // "3/2024" or "03/03/2026" is a month or a day, not a folder, unless
        // some folder is named so ("2024/03").
        let folder_named = |clue: &str| {
            locations.iter().any(|(_, hit)| {
                let path = normalized(&String::from_utf8_lossy(&hit.path));
                path.rsplit_once('/').is_some_and(|(folder, _)| {
                    folder == clue
                        || folder.starts_with(&format!("{clue}/"))
                        || folder.ends_with(&format!("/{clue}"))
                        || folder.contains(&format!("/{clue}/"))
                })
            })
        };
        let path_query = clues.iter().any(|s| {
            (s.contains('/')
                && (plant("discovery-slashed-month-is-path")
                    || dates::months(s, true).is_empty() && dates::dates(s).is_empty()
                    || (folder_named(s) && !plant("discovery-month-folder-not-path"))))
                || (plant("discovery-suffix-lifts-parent") && suffix(s))
        });
        let folder_clues = missing_clues(&clues, words.as_ref())?;
        // Like the words, names are read in other spellings only where asked.
        let folds = typing || request.spellings;
        let mut filename_clues = FilenameClues::new(&clues);
        filename_clues.folds = folds;
        let all_little = clues.iter().all(|clue| telling::little(clue));
        let kinds_ignored = plant("discovery-names-ignore-kinds");
        // The telling words of a question that asks a month, beside it.
        let months_only =
            !asked_months.is_empty() && asked_amounts.is_empty() && asked_dates.is_empty();
        let topic: Vec<&str> = if months_only {
            clues
                .iter()
                .copied()
                .filter(|clue| !suffix(clue) && !telling::little(clue) && !fact_word(clue))
                .collect()
        } else {
            Vec::new()
        };
        let (words, fact_holders) = match words {
            // A month alone: look among the files the other words found.
            Some(list) if facts_asked && asked_amounts.is_empty() && asked_dates.is_empty() => {
                let years: Vec<String> = asked_months.iter().map(dates::Month::needle).collect();
                let held = amounts::holders_among(&list, MONTH_READS, &years, level, &current)?;
                (Some(list), held)
            }
            Some(list) if facts_asked => {
                let spellings = asked_amounts
                    .iter()
                    .flat_map(amounts::Amount::spellings)
                    .chain(asked_dates.iter().flat_map(dates::Date::spellings))
                    .collect();
                let (list, held) =
                    amounts::holders(&self.index.index, list, spellings, level, &filter, &current)?;
                (Some(list), held)
            }
            words => (words, BTreeMap::new()),
        };
        let mut bare_held = amounts::Holders::new();
        // "maler 1428": files writing the number grouped as a sum, "1.428,00"
        // or "1 428", come after every file holding it as typed.
        let words = match words {
            Some(list) if facts && !plant("discovery-bare-sums-as-typed-only") => {
                let spellings: Vec<Vec<String>> = amounts::bare(&pool.question)
                    .into_iter()
                    .filter(|sum| !asked_amounts.iter().any(|a| a.cents() == sum.cents()))
                    .flat_map(|sum| sum.spellings().into_iter().skip(1))
                    .collect();
                if spellings.is_empty() {
                    Some(list)
                } else {
                    let sums = amounts::bare(&pool.question);
                    // 2 as typed, 1 with other cents: never for a number that
                    // can be a year, "strom 2024", unless the question names
                    // a sum ("betrag 2024").
                    let named_sum = amounts::names_a_sum(&pool.question);
                    let holds = |name: &str, text: Option<&str>| {
                        sums.iter()
                            .map(|sum| match amounts::holds_level(name, text, &[*sum]) {
                                1 if sum.year_like() && !named_sum => 0,
                                level => level,
                            })
                            .max()
                            .unwrap_or(0)
                    };
                    let (list, held) = amounts::holders(
                        &self.index.index,
                        list,
                        spellings,
                        holds,
                        &filter,
                        &current,
                    )?;
                    bare_held = held;
                    Some(list)
                }
            }
            words => words,
        };
        let refiled = if scored.is_empty() {
            refiled_witness(&clues, words.as_ref())
        } else {
            None
        };
        // Combined hits carry the model's order. Attach corroboration only
        // from the very same indexed location in the lexical result.
        let word_positions: BTreeMap<_, _> =
            if !scored.is_empty() && !filename_clues.supporting.is_empty() {
                words
                    .as_ref()
                    .into_iter()
                    .flat_map(|w| w.locations().enumerate())
                    .map(|(i, key)| (key, i))
                    .collect()
            } else {
                BTreeMap::new()
            };
        // The words of the question beyond numbers, little words and words
        // asking for pictures. An ordinal, "80." or "70th", names a thing as
        // a word does, "80." as "80". A word that may be a possessive, "mum's"
        // or "mamas", is held as typed by a word's beginning, or by its owner
        // standing as a whole word: "kurs" is not held by "Kurt".
        let short_forms = !plant("discovery-named-words-as-typed");
        let named_owned: Vec<String> = clues
            .iter()
            .copied()
            .filter(|clue| {
                !suffix(clue)
                    && !(telling::little(clue) || short_forms && crate::kinds::little(clue))
                    && (!fact_word(clue) || short_forms && ordinal(clue))
                    && if kinds_ignored {
                        !crate::names::picture_word(clue)
                    } else {
                        !kind_words::is_kind_word(clue)
                    }
            })
            .map(|clue| {
                if short_forms && ordinal(clue) {
                    short_word(clue, &mut Vec::new())
                } else {
                    clue.to_owned()
                }
            })
            .collect();
        let named_words: Vec<&str> = named_owned.iter().map(String::as_str).collect();
        let owners: BTreeMap<&str, String> = if short_forms {
            named_words
                .iter()
                .filter_map(|&clue| {
                    let mut owner = Vec::new();
                    short_word(clue, &mut owner);
                    owner.pop().map(|owner| (clue, owner))
                })
                .collect()
        } else {
            BTreeMap::new()
        };
        // The owner a possessive clue names, as a whole word of `text`.
        let owner_in = |text: &str, clue: &str| {
            owners.get(clue).is_some_and(|owner| {
                text.split(|c: char| !c.is_alphanumeric())
                    .any(|word| word == owner)
            })
        };
        let begins =
            |path: &str, clue: &str| begins_word(path, clue, folds) || owner_in(path, clue);
        // The kinds a question asks for, "spreadsheet" or "pdf"; a file of
        // another kind answers it less.
        let asked_kinds: Vec<&[&str]> = if kinds_ignored {
            Vec::new()
        } else {
            clues
                .iter()
                .filter_map(|clue| kind_words::kinds(clue))
                .filter(|kinds| !kinds.is_empty())
                .collect()
        };
        let of_asked_kind = |kind: &str| asked_kinds.iter().all(|kinds| kinds.contains(&kind));
        let folder_answers = !named_words.is_empty()
            && locations
                .iter()
                .any(|&(tier, hit)| tier == 5 || tier == 4 && hit.named_by_folder(&clues));
        // A file whose folders and name begin words with every telling word
        // of a question of two or more answers it, with or without text:
        // "cleaner invoice" in "Cleaner invoices/2024-05.txt". Files holding
        // fewer of them, in name or text, follow the files that hold them all.
        // Asked for a kind, "hollow oak spreadsheet", the file is of it.
        let named_whole = |below_root: &str, kind: &str| {
            named_words.len() > 1
                && of_asked_kind(kind)
                && named_words.iter().all(|clue| begins(below_root, clue))
        };
        let named_answer = !year_named.is_empty()
            || !facts_asked
                && !plant("discovery-names-hold-fewer-alike")
                && locations
                    .iter()
                    .any(|(_, hit)| named_whole(hit.below_root(), &hit.kind));
        // "lecture 6": a word of the question followed by a small number.
        let numbered: Vec<(&str, &str)> = if plant("discovery-numbers-anywhere") {
            Vec::new()
        } else {
            clues
                .windows(2)
                .filter_map(|pair| {
                    let [word, number] = *pair else { return None };
                    (word.chars().count() >= 3
                        && word.chars().all(char::is_alphabetic)
                        && !telling::little(word)
                        && (1..=3).contains(&number.len())
                        && number.bytes().all(|b| b.is_ascii_digit()))
                    .then_some((word, number))
                })
                .collect()
        };
        let mut picks = Vec::new();
        let mut matched = vec![false; locations.len()];
        let mut complete_before = 0;
        // With the model, a file found only by words like "the", "die" or
        // "la" of a question that has telling words is no better evidence
        // than the model's closest files.
        let telling = if jsr_engine::has_query_quotes(q) || plant("discovery-counts-little-words") {
            Vec::new()
        } else {
            telling::words(q)
        };
        let weak = |rank: Option<usize>| {
            !telling.is_empty()
                && rank.zip(words.as_ref()).is_some_and(|(rank, list)| {
                    !list
                        .matching_words(rank)
                        .any(|w| telling.iter().any(|t| t == w))
                })
        };
        let mut add = |pick,
                       i: usize,
                       root: &[u8],
                       path: &[u8],
                       word: Option<usize>,
                       weak: Option<(usize, usize)>| {
            if lock_file(path) {
                return;
            }
            let (mut priority, mut second) = weak.unwrap_or((3, i * 2 + 1));
            let in_folder = !folder_clues.is_empty() && {
                let full = groups::full_path(root, path);
                folder_clues
                    .iter()
                    .any(|&(s, count)| parent_matches(&full, s) > count)
            };
            if word.is_some() && word == refiled {
                priority = 2;
            }
            let body = word
                .zip(words.as_ref())
                .into_iter()
                .flat_map(|(i, list)| list.matching_body_words(i));
            let full = || normalized(&groups::full_path(root, path));
            // A clue stands in the path or among the file's words.
            let has = |full: &str, clue: &str| {
                suffix(clue)
                    || named_as(full, clue, folds)
                    || word.zip(words.as_ref()).is_some_and(|(i, list)| {
                        clue.split(|c: char| !c.is_alphanumeric())
                            .filter(|piece| !piece.is_empty())
                            .all(|piece| {
                                list.matching_words(i).any(|w| {
                                    if plant("discovery-body-words-as-indexed") {
                                        w == piece
                                    } else {
                                        normalized(w) == piece
                                    }
                                })
                            })
                    })
            };
            // Filename evidence lifts only a file that holds every telling
            // clue in its path or text. One sharing a single word of a
            // remembered sentence, or "note" for "not", keeps its place, as
            // do a client's papers of other years than the one asked for.
            let complete = || {
                let full = full();
                plant("discovery-lifts-partial-holders")
                    || clues.iter().all(|&clue| {
                        (!all_little
                            && telling::little(clue)
                            && !plant("discovery-little-words-complete"))
                            // The asked month's name belongs to the month: a
                            // paper named with its year may lack it.
                            || (months_only
                                && dates::names_month(clue)
                                && !plant("discovery-month-name-required"))
                            || has(&full, clue)
                    })
            };
            // The asked sum, day or month outweighs a word shared with the
            // file's name. A month is held by many papers: it lifts only a
            // file holding some other telling word of the question, and one
            // holding more of them first. "November 2024" alone does not
            // answer "boiler service november 2024". A file naming the asked
            // month comes before one holding a day in it.
            let mut missing = 0;
            let mut close = false;
            let held = if facts_asked {
                let held = fact_holders
                    .get(&(root.to_vec(), path.to_vec()))
                    .copied()
                    .unwrap_or(0)
                    .max(named(path));
                if held > 0 && months_only && !plant("discovery-dates-outweigh-topic") {
                    let full = full();
                    missing = topic.iter().filter(|clue| !has(&full, clue)).count();
                    if missing == topic.len() {
                        // The model's closest files may hold the topic in other
                        // words, "Vet visit" for "tierarzt": the model orders them.
                        close = match pick {
                            Pick::Scored(at) => scored[at].ranks.meaning.is_some_and(|m| {
                                m <= CLOSEST && !plant("discovery-month-ignores-meaning")
                            }),
                            _ => false,
                        };
                    }
                    if missing > 0 && missing == topic.len() && !close {
                        0
                    } else {
                        held
                    }
                } else {
                    held
                }
            } else {
                0
            };
            if held > 0 {
                priority = 1;
            }
            if held == 1 && !close && !plant("discovery-month-days-alike") {
                second += PARTIAL;
            }
            if held > 0 {
                second += missing * 4 * PARTIAL;
            }
            // A word the file holds in another form, "schule" or "invoices"
            // for "schul" or "invoice", counts as held.
            let holds = |full: &str, clue: &str| {
                has(full, clue)
                    || owner_in(full, clue)
                    || owners
                        .get(clue)
                        .is_some_and(|owner| body.clone().any(|word| normalized(word) == *owner))
                    || !plant("discovery-holds-words-as-typed")
                        && body.clone().any(|word| {
                            let word = normalized(word);
                            word.chars().count() >= 4
                                && (word.starts_with(clue) || clue.starts_with(word.as_str()))
                        })
            };
            // A name numbering the asked word, "GWH_L06" or "Exercise 06" for
            // "lecture 6" or "exercise 6", holds both; with the other words
            // held it comes before files holding the number elsewhere.
            let numbering = numbered.iter().find(|&&(word, number)| {
                numbers_word(&normalized(&String::from_utf8_lossy(path)), word, number)
            });
            if priority > 2
                && let Some(&(word, number)) = numbering
            {
                let full = full();
                if clues.iter().all(|&clue| {
                    clue == word || clue == number || telling::little(clue) || holds(&full, clue)
                }) {
                    priority = 2;
                }
            }
            // A paper sharing only the year, or a word asking for pictures,
            // follows the first files of a folder that answers the question.
            if folder_answers
                && priority == 3
                && second < FOLDER_BEHIND
                && !plant("discovery-year-papers-before-folders")
                && {
                    let full = full();
                    !named_words.iter().any(|clue| holds(&full, clue))
                }
            {
                second += FOLDER_BEHIND;
            }
            // The first papers holding every word come before the pictures of
            // a folder missing one of them.
            if priority == 3
                && second < FOLDER_BEHIND
                && named_words.len() > 1
                && !plant("discovery-folders-before-complete-papers")
                && {
                    let full = full();
                    named_words.iter().all(|clue| holds(&full, clue))
                }
            {
                complete_before = complete_before.max(second + 1);
            }
            // The model's closest files may hold the words in other words.
            let kind = path_kind(path);
            let fewer = named_answer
                && !matches!(pick, Pick::Scored(at)
                    if scored[at].ranks.meaning.is_some_and(|m| m <= CLOSEST))
                && !year_named.contains(&(root, path))
                && (!of_asked_kind(kind) || {
                    let full = full();
                    !named_words.iter().all(|clue| holds(&full, clue))
                });
            // Lifted by other words, a file numbering nothing follows those
            // numbering the asked word.
            let unnumbered = !numbered.is_empty()
                && numbering.is_none()
                && !plant("discovery-numbers-anywhere-lifted");
            // Of another kind than asked, a file lifted by its name and text
            // follows the files named by every word that are of it.
            let other_kind =
                fewer && !of_asked_kind(kind) && !plant("discovery-other-kinds-lifted");
            let behind = |(level, second): (usize, usize)| {
                if other_kind && level == 2 {
                    (3, PARTIAL + second)
                } else if fewer && level >= 3 || unnumbered && level == 2 {
                    (level, PARTIAL + second)
                } else {
                    (level, second)
                }
            };
            let place = |lifted: usize, before: usize| {
                if lifted < before && !complete() {
                    if plant("discovery-lifts-on-one-name-word") {
                        (lifted, PARTIAL + second)
                    } else {
                        (before, second)
                    }
                } else if lifted < before
                    && facts_asked
                    && held == 0
                    && !plant("discovery-name-words-reach-facts")
                {
                    // The words of an asked sum, day or month in a name and a
                    // text come after the fact itself, even a day in a month.
                    let after = if plant("discovery-named-year-before-day") {
                        PARTIAL
                    } else {
                        2 * PARTIAL
                    };
                    (lifted, after + second)
                } else {
                    (lifted, second)
                }
            };
            // A folder named with a clue lifts only a file holding the
            // others, not every paper of the year beside a rare word.
            if in_folder && (plant("discovery-folder-lifts-partial-holders") || complete()) {
                priority = priority.min(2);
            }
            if let Some(&(at, tier)) = names.get(&(root, path)) {
                matched[at] = true;
                // Every clue is in this path: it corroborates a number or
                // word in the name as a reading's text would.
                let order = if plant("discovery-names-skip-filename-clues") {
                    (priority, second)
                } else {
                    let full = full();
                    let held = clues.iter().copied().filter(|c| named_as(&full, c, folds));
                    let lifted = filename_clues
                        .adjust(path, priority, body.chain(held))
                        .unwrap_or(priority);
                    place(lifted, priority)
                };
                picks.push((behind(name_order(at, tier, path_query).min(order)), pick));
                return;
            }
            // The joined word explains both parts. A third clue must also
            // be present to lift a reading over the ordinary word order.
            if let Some((joined, other)) = &typed.joined
                && body.clone().any(|w| w == joined)
                && other.as_ref().is_none_or(|s| body.clone().any(|w| w == s))
            {
                priority = 2;
            }
            if let Some(lifted) = filename_clues.adjust(path, priority, body) {
                picks.push((behind(place(lifted, priority)), pick));
            }
        };
        // A ready model combines only the leading word and meaning hits.
        // Keep the remaining word candidates for filename clues, skipping
        // places already included by meaning. Defer word citations to the page.
        // The model's closest few files come before them.
        let closest = scored
            .iter()
            .rposition(|hit| hit.ranks.meaning.is_some_and(|m| m <= CLOSEST));
        let mut combined = BTreeSet::new();
        let mut meaning_count = 0;
        for (i, hit) in scored.iter().enumerate() {
            let key = (
                hit.file.folder_bytes.as_slice(),
                hit.file.path_bytes.as_slice(),
            );
            combined.insert(key);
            meaning_count += usize::from(hit.ranks.meaning.is_some());
            add(
                Pick::Scored(i),
                i,
                key.0,
                key.1,
                word_positions.get(&key).copied(),
                closest
                    .filter(|&c| {
                        c > i
                            && hit.ranks.meaning.is_none()
                            && weak(hit.ranks.words.and_then(|r| r.checked_sub(1)))
                    })
                    .map(|c| (3, c * 2 + 2)),
            );
        }
        let mut word_matches = words.as_ref().map_or(0, |list| list.count);
        let mut limited =
            name_matches > LIMIT || meaning_eligible > meaning_count || word_matches > LIMIT;
        if let Some(list) = &words {
            // Files that hold the question's words alike come newest first.
            let mut place = Vec::new();
            if scored.is_empty() && !plant("discovery-ignores-equal-evidence") {
                let mut order = list.newest_among_equals(EQUALS)?;
                // A time the question names in words ("im märz", "last
                // week") puts the files of that time first among equals.
                if let Some(window) = &window {
                    // While typing only the files already ordered by time.
                    let looked = if typing {
                        EQUALS
                    } else {
                        crate::when::LOOKED_AT
                    };
                    let rows = list.locations().count().min(looked);
                    order.extend(order.len()..rows);
                    order = window.first(list, order, rows)?;
                }
                place = vec![0; order.len()];
                for (at, rank) in order.into_iter().enumerate() {
                    place[rank] = at;
                }
            }
            let mut slot = scored.len();
            for (i, key) in list.locations().enumerate() {
                if combined.contains(&key) {
                    continue;
                }
                if slot >= LIMIT
                    || (slot >= crate::COMBINED_LIST
                        && !scored.is_empty()
                        && plant("discovery-drops-word-tail"))
                {
                    limited = true;
                    // A file holding the asked sum or day was added after the list.
                    if fact_holders.is_empty() {
                        break;
                    }
                    if !fact_holders.contains_key(&(key.0.to_vec(), key.1.to_vec())) {
                        continue;
                    }
                }
                let at = if scored.is_empty() {
                    place.get(i).copied().unwrap_or(slot)
                } else {
                    slot
                };
                add(Pick::Word(i), at, key.0, key.1, Some(i), None);
                slot += 1;
            }
        }
        // A folder that answers the question shows a few of its files near
        // the top, between the papers holding the words, even when none of
        // them has text; the rest follow at the end.
        let mut shown: BTreeMap<(&[u8], &[u8]), usize> = BTreeMap::new();
        let mut partial_folders = 0;
        // Pictures of the time were added newest first, one after another.
        let first_of_time = locations
            .iter()
            .position(|&(tier, _)| tier == TIME_PICTURES)
            .unwrap_or(0);
        // "photos de lisbonne", "bilder rom": pictures whose folders name every
        // other telling word come before the papers holding those words.
        let pictures_asked = clues.iter().any(|clue| crate::names::picture_word(clue));
        let telling_clues: Vec<&str> = clues
            .iter()
            .copied()
            .filter(|clue| !telling::little(clue) && !crate::kinds::little(clue))
            .collect();
        let mut pictured = taken.len().min(TIME_SHOWN);
        for (&(root, path), &(at, tier)) in &names {
            if !matched[at] && !plant("discovery-requires-reading") && !lock_file(path) {
                // A file known only by its name, such as a scan nobody read,
                // can still hold the asked day in it.
                let mut order = name_order(at, tier, path_query);
                let hit = locations[at].1;
                let whole = tier == 4 && hit.named_by_folder(&clues);
                if let Some(&at) = taken.get(&(root, path)) {
                    // Asked for pictures, before the papers. Else a few after
                    // the first papers holding the words.
                    if pictures_asked && at < TIME_SHOWN {
                        order = (if facts_asked { 1 } else { 3 }, 0);
                    } else if at < TAKEN_SHOWN {
                        let papers = if plant("photos-between-papers") {
                            0
                        } else if named_words.len() > 1 {
                            complete_before.min(PAPERS_FIRST)
                        } else {
                            PAPERS_FIRST
                        };
                        order = order.min((3, papers));
                    }
                } else if pictures_asked
                    && hit.kind == "picture"
                    && pictured < TIME_SHOWN
                    && !plant("discovery-asked-pictures-after-papers")
                    && hit.named_by_folder(&telling_clues)
                {
                    order = (3, 2 * pictured);
                    pictured += 1;
                } else if tier == TIME_PICTURES {
                    // Pictures of the time asked, newest first: the first
                    // few after the first papers holding every word.
                    let newer = at - first_of_time;
                    if newer < TIME_SHOWN {
                        order = (3, complete_before + 2 * newer + 2);
                    }
                // A picture whose path begins no word with a word of the
                // question, "Einschulung" for "schul", follows every paper.
                } else if hit.kind == "picture"
                    && !named_words.is_empty()
                    && !plant("discovery-pictures-inside-words")
                    && !named_words
                        .iter()
                        .any(|clue| begins(hit.below_root(), clue))
                {
                    order = order.max((4, at));
                } else if (tier == 5 || whole) && !plant("discovery-folders-at-the-end") {
                    let within = path
                        .iter()
                        .rposition(|&b| b == b'/')
                        .map_or(&[][..], |end| &path[..end]);
                    // A few folders missing a word, after the first papers
                    // holding every word.
                    let room = whole
                        || shown.contains_key(&(root, within))
                        || partial_folders < FOLDER_SHOWN
                        || plant("discovery-every-folder-shown");
                    if room {
                        let after = if whole { 0 } else { complete_before };
                        let count = shown.entry((root, within)).or_default();
                        if *count == 0 && !whole {
                            partial_folders += 1;
                        }
                        if *count < FOLDER_SHOWN {
                            order = order.min((3, after + 2 * *count + 2));
                            *count += 1;
                        }
                    }
                }
                let held = if facts_asked
                    && (topic.is_empty() || plant("discovery-dates-outweigh-topic") || {
                        let full = normalized(&String::from_utf8_lossy(path));
                        topic.iter().any(|clue| named_as(&full, clue, folds))
                    }) {
                    named(path)
                } else {
                    0
                };
                let order = match held {
                    0 => order,
                    1 => order.min((1, PARTIAL + 2 * LIMIT + at)),
                    _ => order.min((1, 2 * LIMIT + at)),
                };
                let order = if !named_answer || order.0 < 3 {
                    order
                } else if named_whole(locations[at].1.below_root(), &locations[at].1.kind)
                    || year_named.contains(&(
                        locations[at].1.folder.path.as_slice(),
                        locations[at].1.path.as_slice(),
                    ))
                {
                    order.min((3, 2 * LIMIT + at))
                } else {
                    (order.0, PARTIAL + order.1)
                };
                picks.push((order, Pick::Name(locations[at].1)));
            }
        }
        picks.sort_by_key(|(order, pick)| {
            let newest = match pick {
                Pick::Name(hit) => taken.get(&(hit.folder.path.as_slice(), hit.path.as_slice())),
                _ => None,
            };
            (*order, newest.copied())
        });
        // "since" stands in countless papers, which say nothing of what is new.
        if !since.is_empty() {
            let held: Vec<(&[u8], &[u8])> = words
                .as_ref()
                .map(|list| list.locations().collect())
                .unwrap_or_default();
            // The newest first, whether or not it holds a word of the question, too.
            picks.sort_by_key(|(_, pick)| {
                let place = match pick {
                    Pick::Name(hit) => Some((hit.folder.path.as_slice(), hit.path.as_slice())),
                    Pick::Word(i) => held.get(*i).copied(),
                    Pick::Scored(_) => None,
                };
                let nth = place.and_then(|place| since.get(&place).copied());
                nth.map_or(usize::MAX, |nth| {
                    if plant("since-in-any-order") { 0 } else { nth }
                })
            });
        }
        // "mail von gestern von der kita": a file holding only little words,
        // kind words or the words naming the time holds nothing of a
        // question that has another word: it follows the files that do.
        let filler = |word: &str| {
            telling::little(word)
                || crate::kinds::little(word)
                || kind_words::is_kind_word(word)
                || window
                    .as_ref()
                    .is_some_and(|window| window.names(&word.to_lowercase()))
        };
        let told: Vec<&str> = clues
            .iter()
            .copied()
            .filter(|clue| !suffix(clue) && !filler(clue))
            .collect();
        // A file holds a clue in its folders and name as well as in its text:
        // "arbeit zum" is answered by "Arbeit/Vertrag.txt" holding "zum".
        let places: Vec<(&[u8], &[u8])> = if told.is_empty() {
            Vec::new()
        } else {
            words
                .as_ref()
                .map(|list| list.locations().collect())
                .unwrap_or_default()
        };
        let path_of = |pick: &Pick<'_>| match pick {
            Pick::Word(_) if plant("discovery-filler-ignores-folders") => String::new(),
            Pick::Word(i) => places
                .get(*i)
                .map(|(root, path)| normalized(&groups::full_path(root, path)))
                .unwrap_or_default(),
            Pick::Name(hit) => normalized(&groups::full_path(&hit.folder.path, &hit.path)),
            Pick::Scored(_) => String::new(),
        };
        // Only once some file holds every telling word: a question put in
        // other words than its paper's may share only little words with it.
        let photographed = |pick: &Pick<'_>| match pick {
            Pick::Name(hit) => {
                taken.contains_key(&(hit.folder.path.as_slice(), hit.path.as_slice()))
            }
            _ => false,
        };
        let answered = !told.is_empty()
            && (!taken.is_empty()
                || picks.iter().any(|(_, pick)| {
                    let held: Vec<String> = match pick {
                        Pick::Word(i) => words
                            .as_ref()
                            .map(|list| list.matching_words(*i).map(normalized).collect())
                            .unwrap_or_default(),
                        _ => Vec::new(),
                    };
                    let mut full = None;
                    told.iter().all(|clue| {
                        held.iter().any(|w| w == clue || w.starts_with(clue))
                            || named_as(full.get_or_insert_with(|| path_of(pick)), clue, folds)
                    })
                }));
        if !jsr_engine::has_query_quotes(q) && answered && !plant("discovery-filler-words-carry") {
            let carried = |pick: &Pick<'_>| match pick {
                Pick::Word(i) => {
                    words.as_ref().is_none_or(|list| {
                        let mut held = list.matching_words(*i).peekable();
                        held.peek().is_none() || held.any(|word| !filler(word))
                    }) || {
                        let full = path_of(pick);
                        told.iter().any(|clue| named_as(&full, clue, folds))
                    }
                }
                Pick::Name(_) if photographed(pick) => true,
                Pick::Name(_) => {
                    let full = path_of(pick);
                    let held: Vec<&str> = clues
                        .iter()
                        .copied()
                        .filter(|clue| named_as(&full, clue, folds))
                        .collect();
                    held.is_empty() || held.iter().any(|clue| !filler(clue))
                }
                Pick::Scored(_) => true,
            };
            let (kept, filled): (Vec<_>, Vec<_>) =
                picks.into_iter().partition(|(_, pick)| carried(pick));
            picks = kept;
            picks.extend(filled);
        }
        // "fotos von august", "mail von gestern": a kind and a time and no
        // telling word ask for files of that kind of that time. A file of
        // another kind stays after them when its folders or name hold the
        // kind and the time ("Fotos von August.docx": August is a person
        // too); one only writing the little words somewhere goes.
        let kinds_asked: Vec<&str> = clues
            .iter()
            .copied()
            .filter(|clue| kind_words::kinds(clue).is_some_and(|kinds| !kinds.is_empty()))
            .collect();
        let month_window = month_window.filter(|_| !kinds_asked.is_empty());
        let asked_time = window.as_ref().or(month_window.as_ref());
        // Nothing telling beside the kind and the time.
        let only_kind_and_time = asked_time.is_some_and(|window| {
            clues.iter().all(|clue| {
                let lower = clue.to_lowercase();
                filler(clue) || window.names(&lower)
            })
        });
        if only_kind_and_time
            && let Some(window) = asked_time
            && !kinds_asked.is_empty()
            && !jsr_engine::has_query_quotes(q)
            && !plant("discovery-kind-time-keeps-others")
        {
            let records = self.recorded_names().map_err(|e| e.into_engine())?;
            let located: Vec<(&[u8], &[u8])> = words
                .as_ref()
                .map(|list| list.locations().collect())
                .unwrap_or_default();
            let time_words: Vec<&str> = clues
                .iter()
                .copied()
                .filter(|clue| {
                    let lower = clue.to_lowercase();
                    window.names(&lower)
                        && !telling::little(&lower)
                        && !crate::kinds::little(&lower)
                })
                .collect();
            let place_of = |pick: &Pick<'_>| -> (Vec<u8>, Vec<u8>) {
                match pick {
                    Pick::Name(hit) => (hit.folder.path.clone(), hit.path.clone()),
                    Pick::Word(i) => located
                        .get(*i)
                        .map(|(root, path)| (root.to_vec(), path.to_vec()))
                        .unwrap_or_default(),
                    Pick::Scored(i) => (
                        scored[*i].file.folder_bytes.clone(),
                        scored[*i].file.path_bytes.clone(),
                    ),
                }
            };
            // 0: of the kind and named for it; 1: of the kind; 2: another kind named
            // for the kind and the time; 3: neither.
            let class = |pick: &Pick<'_>| -> u8 {
                let (root, path) = place_of(pick);
                let kind = match pick {
                    Pick::Name(hit) => hit.kind.clone(),
                    _ => records
                        .recorded(&root, &path)
                        .map_or_else(|| path_kind(&path).to_owned(), |hit| hit.kind.clone()),
                };
                // Of the kind and of the time: a mailbox by a mail of those days,
                // a picture by the date in its name or its change day.
                let of_time = || {
                    if plant("discovery-kind-any-time") {
                        return true;
                    }
                    if jsr_engine::is_mailbox(&kind) {
                        return plant("discovery-mailboxes-any-day")
                            || self
                                .index
                                .index
                                .mailbox_holds_days(&root, &path, ymd(window.from), ymd(window.to))
                                .unwrap_or(false);
                    }
                    // A mail or paper knows its own day: only a picture's
                    // is the date in its name or its change day.
                    if kind != "picture" {
                        return true;
                    }
                    let hit = match pick {
                        Pick::Name(hit) => Some(*hit),
                        _ => records.recorded(&root, &path),
                    };
                    hit.is_some_and(|hit| {
                        window
                            .picture_day(&path, hit.taken(), hit.changed)
                            .is_some()
                    })
                };
                let full = normalized(&groups::full_path(&root, &path));
                if kinds_asked
                    .iter()
                    .all(|word| kind_words::holds(word, &kind))
                    && of_time()
                {
                    // "screenshots von dezember 2025": among the pictures of
                    // the time, those named for the kind asked come first.
                    let named_kind = kinds_asked.iter().all(|word| {
                        std::iter::once(*word)
                            .chain(
                                ["S", "ES", "N", "EN", "E"]
                                    .iter()
                                    .filter_map(|end| word.strip_suffix(end))
                                    .filter(|stem| kind_words::is_kind_word(stem)),
                            )
                            .any(|form| named_as(&full, form, folds))
                    });
                    return if named_kind || plant("discovery-kind-time-named-kind-alike") {
                        0
                    } else {
                        1
                    };
                }
                let named = kinds_asked
                    .iter()
                    .chain(&time_words)
                    .all(|clue| named_as(&full, clue, folds));
                if named && !plant("discovery-kind-time-drops-named") {
                    2
                } else {
                    3
                }
            };
            // A month with its year lists its pictures newest first, as a phrase does.
            let newest = |pick: &Pick<'_>| -> i64 {
                if month_window.is_none() {
                    return 0;
                }
                let (root, path) = place_of(pick);
                let hit = match pick {
                    Pick::Name(hit) => Some(*hit),
                    _ => records.recorded(&root, &path),
                };
                hit.and_then(|hit| window.picture_day(&path, hit.taken(), hit.changed))
                    .unwrap_or(i64::MIN)
            };
            let mut classed: Vec<_> = picks
                .into_iter()
                .map(|(order, pick)| (class(&pick), newest(&pick), order, pick))
                .filter(|(class, ..)| *class < 3)
                .collect();
            classed.sort_by_key(|(class, day, ..)| (*class, std::cmp::Reverse(*day)));
            picks = classed
                .into_iter()
                .map(|(_, _, order, pick)| (order, pick))
                .collect();
        }
        // "1428" alone: a photo named IMG_20240105_214280 merely contains it;
        // it follows the files holding the number, as typed or as a sum.
        let numbers: Vec<&str> = clues
            .iter()
            .copied()
            .filter(|clue| clue.len() >= 2 && clue.bytes().all(|b| b.is_ascii_digit()))
            .collect();
        if !numbers.is_empty()
            && clues.len() == numbers.len()
            && !plant("discovery-numbers-inside-names-first")
        {
            let inside = |pick: &Pick<'_>| match pick {
                Pick::Name(hit) => numbers
                    .iter()
                    .all(|number| only_inside(amounts::basename(&hit.path), number)),
                _ => false,
            };
            let (kept, moved): (Vec<_>, Vec<_>) = picks.into_iter().partition(|(_, p)| !inside(p));
            picks = kept;
            picks.extend(moved);
        }
        // "the latest payslip", "ältester mietvertrag": among the first
        // results at one level holding as many of the words, the newest (or
        // oldest) by the date in the name, the paper's own date, else the
        // day it was changed.
        if let Some(asked) = latest_asked {
            let n = picks.len().min(if typing {
                EQUALS
            } else {
                crate::when::LOOKED_AT
            });
            let asked_words: Vec<&str> = clues
                .iter()
                .copied()
                .filter(|clue| crate::kinds::telling(clue) || latest::asks(clue))
                .collect();
            let rank_of = |pick: &Pick<'_>| match pick {
                Pick::Word(i) => Some(*i),
                Pick::Scored(i) => scored[*i].ranks.words.and_then(|r| r.checked_sub(1)),
                Pick::Name(_) => None,
            };
            let place_of = |pick: &Pick<'_>| -> (Vec<u8>, Vec<u8>) {
                match pick {
                    Pick::Word(i) => words
                        .as_ref()
                        .and_then(|list| list.locations().nth(*i))
                        .map(|(root, path)| (root.to_vec(), path.to_vec()))
                        .unwrap_or_default(),
                    Pick::Scored(i) => (
                        scored[*i].file.folder_bytes.clone(),
                        scored[*i].file.path_bytes.clone(),
                    ),
                    Pick::Name(hit) => (hit.folder.path.clone(), hit.path.clone()),
                }
            };
            // A paper's first line is its title: "Rechnung RE-2026-0412" is an
            // invoice as much as one named "Stromrechnung".
            let mut titles = Vec::with_capacity(n);
            for (_, pick) in &picks[..n] {
                let title = match rank_of(pick).zip(words.as_ref()) {
                    Some((rank, list)) if !plant("latest-title-unread") => list
                        .served_text(rank, |text| {
                            let line = text.trim_start().lines().next().unwrap_or_default();
                            // A paper written in one long line has no title.
                            if line.chars().count() > TITLE {
                                String::new()
                            } else {
                                normalized(line)
                            }
                        })?
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                titles.push(title);
            }
            let counts: Vec<usize> = picks[..n]
                .iter()
                .zip(&titles)
                .map(|((_, pick), title)| {
                    let (root, path) = place_of(pick);
                    // i, ı and İ are one letter: Yılmaz holds "yilmaz".
                    let full =
                        dotless::key(&normalized(&groups::full_path(&root, &path))).into_owned();
                    let title = dotless::key(title);
                    let held: Vec<String> = rank_of(pick)
                        .zip(words.as_ref())
                        .map(|(rank, list)| {
                            list.matching_words(rank)
                                .map(|w| dotless::key(&normalized(w)).into_owned())
                                .collect()
                        })
                        .unwrap_or_default();
                    // The asking word counts as a word, below the others:
                    // "Erste Hilfe" holds less of "erste gehaltsabrechnung"
                    // than a payslip does. A word the name or folder holds
                    // counts above one only the paper holds: the letter
                    // named "Widerspruch" answers "the latest widerspruch
                    // letter" better than a notice that mentions one.
                    asked_words
                        .iter()
                        .map(|clue| {
                            let folded = dotless::key(clue);
                            let named =
                                named_as(&full, &folded, folds) || named_as(&title, &folded, folds);
                            if !named && !held.iter().any(|w| *w == folded) {
                                0
                            } else if latest::asks(clue) || plant("latest-asking-word-counts-alike")
                            {
                                1
                            } else if named && !plant("latest-name-and-text-alike") {
                                3
                            } else {
                                2
                            }
                        })
                        .sum()
                })
                .collect();
            let date_of = |i: usize| -> Result<Option<(u16, u8, u8)>, SearchError> {
                let pick = &picks[i].1;
                let (_, path) = place_of(pick);
                let path = String::from_utf8_lossy(&path).into_owned();
                let name = path.rsplit('/').next().unwrap_or(&path);
                if !plant("latest-by-file-date") {
                    let named = latest::written(name);
                    // A year alone in a name, "RE-2026-0412", gives way to the
                    // paper's own day in that year.
                    let year_only = named.filter(|&(_, month, _)| {
                        month == 0 && !plant("latest-name-year-only-kept")
                    });
                    if named.is_some() && year_only.is_none() {
                        return Ok(named);
                    }
                    if let Some(list) = words.as_ref()
                        && let Some(rank) = rank_of(pick)
                        && let Some(Some(day)) = list.served_text(rank, |text| {
                            let end = text.floor_char_boundary(latest::HEAD.min(text.len()));
                            latest::written(&text[..end])
                        })?
                        && year_only.is_none_or(|(year, ..)| day.0 == year)
                    {
                        return Ok(Some(day));
                    }
                    if named.is_some() {
                        return Ok(named);
                    }
                }
                let time = match pick {
                    Pick::Scored(i) => Some(scored[*i].file.changed),
                    Pick::Name(hit) => Some(hit.changed),
                    _ => rank_of(pick)
                        .zip(words.as_ref())
                        .map(|(rank, list)| list.served_time(rank))
                        .transpose()?
                        .flatten(),
                };
                Ok(time.map(|t| latest::civil(t.div_euclid(latest::DAY) as i64)))
            };
            let mut placed = latest::reorder(n, |i| picks[i].0.0, |i| counts[i], date_of, asked)?;
            // Files that are what is asked, by their name, title or kind
            // ("Stromrechnung", "Rechnung RE-2026-0412"), come first by their
            // dates, however their words were found.
            let telling_words: Vec<&str> = asked_words
                .iter()
                .copied()
                .filter(|clue| !latest::asks(clue))
                .collect();
            if !telling_words.is_empty() && !plant("latest-answering-by-level") {
                let mut answering = Vec::new();
                for &i in &placed {
                    let (root, path) = place_of(&picks[i].1);
                    let full =
                        dotless::key(&normalized(&groups::full_path(&root, &path))).into_owned();
                    let title = dotless::key(&titles[i]);
                    let kind = path_kind(&path);
                    let is = |word: &str| {
                        let word = dotless::key(word);
                        named_as(&full, &word, folds) || named_as(&title, &word, folds)
                    };
                    let of_kind = |clue: &str| {
                        kind_words::kinds(clue).is_some_and(|kinds| kinds.contains(&kind))
                    };
                    let typed_words = telling_words.iter().all(|clue| is(clue) || of_kind(clue));
                    // In other words for one ("Rechnung" for "latest bill"):
                    // after every file that is one in the words typed.
                    let other_words = || {
                        telling_words.iter().all(|clue| {
                            is(clue)
                                || of_kind(clue)
                                || typed.alike.iter().any(|(word, other)| {
                                    normalized(word) == *clue
                                        && jsr_engine::whole_other(word, other)
                                        && is(&normalized(other))
                                })
                        })
                    };
                    if typed_words {
                        answering.push((0, date_of(i)?, i));
                    } else if !plant("latest-other-words-unanswering") && other_words() {
                        answering.push((1, date_of(i)?, i));
                    }
                }
                // Holding more of the question first ("Das letzte Einhorn",
                // "Letzte Mahnung"), then by date; undated ones keep their
                // places after the dated.
                answering.sort_by(|(tier, a, i), (other, b, j)| {
                    let more = if plant("latest-fewer-words-kept") {
                        std::cmp::Ordering::Equal
                    } else {
                        counts[*j].cmp(&counts[*i])
                    };
                    tier.cmp(other)
                        .then(more)
                        .then(b.is_some().cmp(&a.is_some()))
                        .then_with(|| match asked {
                            latest::Wanted::Newest => b.cmp(a),
                            latest::Wanted::Oldest => a.cmp(b),
                        })
                });
                let first: Vec<usize> = answering.iter().map(|(.., i)| *i).collect();
                placed.retain(|i| !first.contains(i));
                placed.splice(0..0, first);
            }
            let mut slots: Vec<Option<_>> = picks.drain(..n).map(Some).collect();
            let head: Vec<_> = placed.iter().filter_map(|&i| slots[i].take()).collect();
            picks.splice(0..0, head);
        }
        // "gehaltsabrechnung november": a paper writing "Entgeltabrechnung"
        // and November holds more of the question than a "Gehaltsabrechnung
        // Oktober" or photos of November: it comes before files holding fewer.
        if !jsr_engine::has_query_quotes(&pool.question) {
            let asked: Vec<&str> = clues
                .iter()
                .copied()
                .filter(|clue| crate::kinds::telling(clue))
                .collect();
            let n = picks.len().min(if typing {
                EQUALS
            } else {
                crate::when::LOOKED_AT
            });
            if asked.iter().any(|clue| compound::long(clue)) && n > 1 {
                let rank_of = |pick: &Pick<'_>| match pick {
                    Pick::Word(i) => Some(*i),
                    Pick::Scored(i) => scored[*i].ranks.words.and_then(|r| r.checked_sub(1)),
                    Pick::Name(_) => None,
                };
                // Each file's place and the asked words it holds as asked.
                let mut whole: Vec<(String, Vec<bool>)> = Vec::with_capacity(n);
                for (_, pick) in &picks[..n] {
                    let (root, path) = match pick {
                        Pick::Word(i) => words
                            .as_ref()
                            .and_then(|list| list.locations().nth(*i))
                            .map(|(root, path)| (root.to_vec(), path.to_vec()))
                            .unwrap_or_default(),
                        Pick::Scored(i) => (
                            scored[*i].file.folder_bytes.clone(),
                            scored[*i].file.path_bytes.clone(),
                        ),
                        Pick::Name(hit) => (hit.folder.path.clone(), hit.path.clone()),
                    };
                    let full = normalized(&groups::full_path(&root, &path));
                    let held: Vec<String> = rank_of(pick)
                        .zip(words.as_ref())
                        .map(|(rank, list)| list.matching_words(rank).map(normalized).collect())
                        .unwrap_or_default();
                    let has = asked
                        .iter()
                        .map(|clue| named_as(&full, clue, folds) || held.iter().any(|w| w == clue))
                        .collect();
                    whole.push((full, has));
                }
                // Only while no file holds every asked word as asked: then
                // "Stromrechnung 2023" keeps the other Stromrechnungen next.
                if !whole.iter().any(|(_, has)| has.iter().all(|h| *h))
                    || plant("compound-past-whole-holders")
                {
                    let mut counts = Vec::with_capacity(n);
                    let mut parts = Vec::with_capacity(n);
                    for ((_, pick), (full, has)) in picks[..n].iter().zip(&whole) {
                        let missing: Vec<&str> = asked
                            .iter()
                            .zip(has)
                            .filter(|(clue, held)| !**held && compound::long(clue))
                            .map(|(clue, _)| *clue)
                            .collect();
                        let mut found = vec![false; missing.len()];
                        let look = |text: &str, found: &mut Vec<bool>| {
                            jsr_tokenize::for_each(text, |word, _| {
                                let word = normalized(word);
                                for (k, clue) in missing.iter().enumerate() {
                                    found[k] |= compound::shares_end(clue, &word);
                                }
                            });
                        };
                        if !missing.is_empty() {
                            look(full, &mut found);
                        }
                        if let Some(list) = words.as_ref()
                            && let Some(rank) = rank_of(pick)
                            && found.iter().any(|f| !f)
                        {
                            list.served_text(rank, |text| {
                                let end = text.floor_char_boundary(compound::HEAD.min(text.len()));
                                look(&text[..end], &mut found);
                            })?;
                        }
                        let in_part = found.iter().filter(|f| **f).count();
                        counts.push(2 * has.iter().filter(|h| **h).count() + in_part);
                        parts.push(in_part > 0);
                    }
                    let placed = compound::reorder(n, |i| counts[i], |i| parts[i]);
                    let mut slots: Vec<Option<_>> = picks.drain(..n).map(Some).collect();
                    let head: Vec<_> = placed.iter().filter_map(|&i| slots[i].take()).collect();
                    picks.splice(0..0, head);
                }
            }
        }
        // "die versicherung vom auto": beside a word that carries meaning, a
        // file holding only little words ("die", "vom") in its text is no
        // answer. A question of little words alone keeps its order.
        // Only words of four letters or more typed standing alone carry
        // meaning here: not "war" in "was war gestern", not the letters of a
        // code ("FP-48733") nor a currency beside a sum.
        let standing: Vec<String> = pool
            .question
            .split_whitespace()
            .map(|word| normalized(word.trim_matches(|c: char| !c.is_alphanumeric())))
            .collect();
        let meaning: Vec<&str> = clues
            .iter()
            .copied()
            .filter(|clue| {
                let lower = clue.to_lowercase();
                crate::kinds::telling(clue)
                    && clue.chars().all(char::is_alphabetic)
                    && clue.chars().count() >= 4
                    && standing.iter().any(|word| word == clue)
                    && !amounts::names_currency(&lower)
                    && dates::month(&lower).is_none()
                    && crate::when::month(&lower).is_none()
                    && !latest::asks(clue)
                    && !window.as_ref().is_some_and(|window| window.names(&lower))
            })
            .collect();
        if (!meaning.is_empty() || plant("discovery-little-questions-filtered"))
            && !jsr_engine::has_query_quotes(&pool.question)
            && !plant("discovery-meaning-words-alike")
        {
            let forms: Vec<(String, String)> = typed
                .alike
                .iter()
                .map(|(word, other)| (normalized(word), normalized(other)))
                .collect();
            let located: Vec<(&[u8], &[u8])> = words
                .as_ref()
                .map(|list| list.locations().collect())
                .unwrap_or_default();
            // For each pick: whether it holds any asked word that is not a
            // little word, in any form it was found by, or the model found it;
            // whether its own name holds a little word asked; the words
            // carrying meaning it holds; and how many asked words that are no
            // little words it holds in any form.
            struct Judged {
                tells: bool,
                named_little: bool,
                told: Vec<bool>,
                asked: usize,
                typed_as: Vec<bool>,
                model: bool,
            }
            let judge = |pick: &Pick<'_>| -> Judged {
                let (root, path, rank, model) = match pick {
                    Pick::Word(i) => located
                        .get(*i)
                        .map(|(root, path)| (root.to_vec(), path.to_vec(), Some(*i), false))
                        .unwrap_or_default(),
                    Pick::Scored(i) => (
                        scored[*i].file.folder_bytes.clone(),
                        scored[*i].file.path_bytes.clone(),
                        scored[*i].ranks.words.and_then(|r| r.checked_sub(1)),
                        scored[*i].ranks.meaning.is_some(),
                    ),
                    Pick::Name(hit) => (hit.folder.path.clone(), hit.path.clone(), None, false),
                };
                let full = normalized(&groups::full_path(&root, &path));
                let own = normalized(
                    String::from_utf8_lossy(&path)
                        .rsplit('/')
                        .next()
                        .unwrap_or_default(),
                );
                let held: Vec<String> = rank
                    .zip(words.as_ref())
                    .map(|(rank, list)| list.matching_words(rank).map(normalized).collect())
                    .unwrap_or_default();
                let kind = path_kind(&path);
                let holds = |clue: &str| {
                    named_as(&full, clue, folds)
                        || forms
                            .iter()
                            .any(|(w, o)| w == clue && named_as(&full, o, folds))
                        || kind_words::kinds(clue).is_some_and(|kinds| kinds.contains(&kind))
                        || held.iter().any(|word| {
                            word == clue
                                || clue.chars().count() >= 4 && word.starts_with(clue)
                                || forms.iter().any(|(w, o)| w == clue && o == word)
                        })
                };
                // Only a file known to hold little words alone can go: one
                // found by them in its text.
                let little_only = !held.is_empty()
                    && held.iter().all(|word| crate::kinds::little(word))
                    || matches!(pick, Pick::Name(_))
                        && clues
                            .iter()
                            .any(|clue| crate::kinds::little(clue) && named_as(&full, clue, folds));
                let tells = model
                    || !little_only
                    || clues
                        .iter()
                        .any(|clue| !crate::kinds::little(clue) && holds(clue));
                let named_little = !plant("discovery-little-words-in-names-go")
                    && clues
                        .iter()
                        .any(|clue| crate::kinds::little(clue) && named_as(&own, clue, folds));
                let told = meaning.iter().map(|clue| holds(clue)).collect();
                let asked = clues
                    .iter()
                    .filter(|clue| !crate::kinds::little(clue) && holds(clue))
                    .count();
                // A photo holds the town or the time asked in its camera's notes.
                let noted = photographed(pick) && !plant("photos-notes-hold-no-word");
                let typed_as: Vec<bool> = meaning
                    .iter()
                    .map(|clue| {
                        noted || named_as(&full, clue, folds) || held.iter().any(|w| w == clue)
                    })
                    .collect();
                Judged {
                    tells,
                    named_little,
                    told,
                    asked,
                    typed_as,
                    model,
                }
            };
            let judged: Vec<Judged> = picks.iter().map(|(_, pick)| judge(pick)).collect();
            // "nebenkosten 2024": when a word carrying meaning is in no file
            // as typed, the files holding it in another form come before
            // those holding fewer of the asked words, a year or another
            // common word. Files the model found keep their places.
            let missing: Vec<usize> = (0..meaning.len())
                .filter(|&k| !judged.iter().any(|j| j.typed_as[k]))
                .collect();
            let absent = !plant("discovery-forms-wait") && !missing.is_empty();
            // Each file with whether it holds a missing word in another form
            // and how many asked words it holds in any form.
            let mut slots = Vec::new();
            let mut answers: Vec<(_, bool, usize)> = Vec::new();
            let mut behind = Vec::new();
            for (pick, j) in picks.drain(..).zip(judged) {
                if j.model {
                    slots.push(Some(pick));
                } else if j.tells || plant("discovery-little-words-answer") {
                    slots.push(None);
                    let form = absent && missing.iter().any(|&k| j.told[k]);
                    answers.push((pick, form, j.asked));
                } else if j.named_little {
                    // A file whose own name holds the little word ("IT
                    // Übergabe") stays, behind the others.
                    behind.push(pick);
                }
            }
            // A file holding the missing word in another form passes the
            // files before it that hold no such form and fewer or as many of
            // the asked words; never one holding more.
            let mut ordered: Vec<(_, bool, usize)> = Vec::with_capacity(answers.len());
            for (pick, form, asked) in answers {
                let mut at = ordered.len();
                if form {
                    while at > 0 && {
                        let (_, before_form, before_asked) = &ordered[at - 1];
                        !before_form
                            && (*before_asked <= asked || plant("discovery-forms-pass-more"))
                    } {
                        at -= 1;
                    }
                }
                ordered.insert(at, (pick, form, asked));
            }
            let mut others = ordered.into_iter().map(|(pick, ..)| pick);
            picks = slots
                .into_iter()
                .filter_map(|slot| slot.or_else(|| others.next()))
                .collect();
            picks.extend(others);
            picks.extend(behind);
        }
        // "rechnung 4105": the files holding the number as typed come first,
        // then those holding it as the sum typed ("4.105,00"), then those
        // holding it with other cents ("4.105,50"), then the rest.
        if !bare_held.is_empty() && !plant("discovery-bare-sums-stay") {
            let typed: Vec<&str> = pool
                .question
                .split_whitespace()
                .filter(|word| !amounts::bare(word).is_empty())
                .collect();
            let located: Vec<(&[u8], &[u8])> = words
                .as_ref()
                .map(|list| list.locations().collect())
                .unwrap_or_default();
            let plain: Vec<&str> = clues
                .iter()
                .copied()
                .filter(|clue| {
                    !crate::kinds::little(clue)
                        && !typed.iter().any(|t| t.eq_ignore_ascii_case(clue))
                })
                .collect();
            // Each pick's level with the number, and how many of the other
            // words it holds.
            let level = |pick: &Pick<'_>| -> (u8, usize) {
                let (key, rank) = match pick {
                    Pick::Word(i) => (
                        located
                            .get(*i)
                            .map(|(root, path)| (root.to_vec(), path.to_vec())),
                        Some(*i),
                    ),
                    Pick::Scored(i) => (
                        Some((
                            scored[*i].file.folder_bytes.clone(),
                            scored[*i].file.path_bytes.clone(),
                        )),
                        scored[*i].ranks.words.and_then(|r| r.checked_sub(1)),
                    ),
                    Pick::Name(hit) => (Some((hit.folder.path.clone(), hit.path.clone())), None),
                };
                let full = key
                    .as_ref()
                    .map(|(root, path)| normalized(&groups::full_path(root, path)))
                    .unwrap_or_default();
                let held: Vec<String> = rank
                    .zip(words.as_ref())
                    .map(|(rank, list)| list.matching_words(rank).map(normalized).collect())
                    .unwrap_or_default();
                let as_typed = typed
                    .iter()
                    .any(|t| held.iter().any(|w| w == t) || named_as(&full, t, folds));
                let others = plain
                    .iter()
                    .filter(|clue| held.iter().any(|w| w == *clue) || named_as(&full, clue, folds))
                    .count();
                let level = if as_typed {
                    3
                } else {
                    key.and_then(|key| bare_held.get(&key).copied())
                        .unwrap_or(0)
                };
                (level, others)
            };
            // Only when a file holds it with other cents does the order
            // change, and only among files holding as many of the other words.
            let levels: Vec<(u8, usize)> = picks.iter().map(|(_, pick)| level(pick)).collect();
            if levels.iter().any(|(level, _)| *level == 1) {
                let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
                for (i, (_, others)) in levels.iter().enumerate() {
                    let others = if plant("discovery-sums-over-words") {
                        0
                    } else {
                        *others
                    };
                    groups.entry(others).or_default().push(i);
                }
                let mut slots: Vec<Option<_>> = picks.drain(..).map(Some).collect();
                let mut placed: Vec<Option<_>> = (0..slots.len()).map(|_| None).collect();
                for members in groups.values() {
                    let mut order = members.clone();
                    order.sort_by_key(|&i| std::cmp::Reverse(levels[i].0));
                    for (&slot, &from) in members.iter().zip(&order) {
                        placed[slot] = slots[from].take();
                    }
                }
                picks = placed.into_iter().flatten().collect();
            }
        }
        // Hundreds of papers can name "mai 2025", each lifted before what is only near it: also
        // then the photos of that time follow the first papers.
        if !pictures_asked && !plant("photos-behind-every-paper") {
            let first = PAPERS_FIRST / 2;
            let late: Vec<usize> = picks
                .iter()
                .enumerate()
                .filter(|(_, (_, pick))| photographed(pick))
                .map(|(at, _)| at)
                .take(TAKEN_SHOWN)
                .collect();
            for (n, at) in late
                .into_iter()
                .enumerate()
                .filter(|(n, at)| *at > first + n)
            {
                let one = picks.remove(at);
                picks.insert(first + n, one);
            }
        }
        let named: BTreeSet<(&[u8], &[u8])> = locations
            .iter()
            .filter(|(_, hit)| hit.kind == "picture" && !plant("discovery-forgets-the-name"))
            .map(|(_, hit)| (hit.folder.path.as_slice(), hit.path.as_slice()))
            .collect();
        let mut locations = picks.len();
        let picks = picks.into_iter().map(|((tier, _), pick)| (tier, pick));
        let mut picks = if grouped {
            let Some(selected) = groups::organize(
                self.index,
                self.names.get(),
                picks.collect(),
                words.as_ref(),
                &scored,
                groups::Asked {
                    clues: &clues,
                    oldest: latest_asked == Some(latest::Wanted::Oldest),
                },
                &current,
            )?
            else {
                return Ok(None);
            };
            selected
        } else {
            picks
                .map(|(_, pick)| groups::Selected::ungrouped(pick))
                .collect()
        };
        // "im so annoyed": a file holding few of the words that matter and not close to the
        // question in meaning is no answer. Words alone can't tell that: until the search by
        // meaning has answered every file found stays. So it does for a quoted question and one
        // naming a sum or a day. A question whose words no file holds is answered by meaning
        // alone and its next page asked so: that is judged alike.
        let telling_asked = (((request.related || request.apart)
            && !plant("related-lists-everything"))
            && !jsr_engine::has_query_quotes(&pool.question)
            && !(asked == Mode::Meaning && plant("related-forgets-the-next-page"))
            && (content.meaning == ListStatus::Ran || plant("related-without-meaning"))
            && asked_amounts.is_empty()
            && asked_dates.is_empty())
        .then(|| related::telling(&pool.question, window.as_ref()))
        .flatten();
        let nowhere = if request.apart && !plant("missing-word-untold") {
            self.nowhere(&pool.question, &typed, words.as_ref(), folds)?
        } else {
            Vec::new()
        };
        let mut left_out = 0;
        if let Some(asked) = telling_asked {
            let forms: Vec<(String, String)> = typed
                .alike
                .iter()
                .map(|(word, other)| (normalized(word), normalized(other)))
                .collect();
            let places: Vec<(&[u8], &[u8])> = words
                .as_ref()
                .map(|list| list.locations().collect())
                .unwrap_or_default();
            let ranks: BTreeMap<(&[u8], &[u8]), usize> = places
                .iter()
                .enumerate()
                .map(|(rank, &at)| (at, rank))
                .collect();
            // While files wait for the meaning model, one that isn't among the close ones may
            // just not be read by it yet.
            let waiting = content.meaning_coverage.waiting() > 0;
            let unread = |at: (&[u8], &[u8])| {
                waiting
                    && !plant("related-hides-the-unread")
                    && self
                        .index
                        .index
                        .ranked_place(at.0, at.1)
                        .is_ok_and(|(_, place)| {
                            place.served.is_some_and(|served| {
                                !served.meaning.is_some_and(|state| state.complete())
                            })
                        })
            };
            let belongs = |place: usize, pick: &Pick<'_>| {
                let (at, near) = match pick {
                    // Found by its name, or by its camera's time and place.
                    Pick::Name(_) => return true,
                    Pick::Word(i) => match places.get(*i) {
                        Some(&at) => (at, None),
                        None => return true,
                    },
                    Pick::Scored(i) => {
                        let hit = &scored[*i];
                        (
                            (&hit.file.folder_bytes[..], &hit.file.path_bytes[..]),
                            hit.near,
                        )
                    }
                };
                // Found by its name too, as by a pasted path or link.
                if names.contains_key(&at) && !plant("related-forgets-the-name") {
                    return true;
                }
                // The number asked, written as a sum.
                if bare_held.contains_key(&(at.0.to_vec(), at.1.to_vec())) {
                    return true;
                }
                // Also past the first files of the word list, which alone were mixed.
                let in_text: Vec<String> = ranks
                    .get(&at)
                    .zip(words.as_ref())
                    .map(|(&rank, list)| list.matching_words(rank).map(normalized).collect())
                    .unwrap_or_default();
                let full = normalized(&groups::full_path(at.0, at.1));
                let kind = path_kind(at.1);
                let written = |word: &str| {
                    named_as(&full, word, folds) || in_text.iter().any(|w| related::same(word, w))
                };
                let own = at.1.rsplit(|&b| b == b'/').next().unwrap_or(at.1);
                let own = normalized(&String::from_utf8_lossy(own));
                let named = asked.iter().any(|clue| {
                    named_as(&own, clue, folds)
                        || forms
                            .iter()
                            .any(|(w, other)| w == clue && named_as(&own, other, folds))
                });
                let held = asked
                    .iter()
                    .filter(|clue| {
                        written(clue)
                            || forms.iter().any(|(w, other)| w == *clue && written(other))
                            || kind_words::kinds(clue).is_some_and(|kinds| kinds.contains(&kind))
                    })
                    .count();
                related::belongs(place, held, named, asked.len(), near) || unread(at)
            };
            let stays: Vec<bool> = picks
                .iter()
                .enumerate()
                .map(|(i, selected)| {
                    belongs(i + 1, &selected.pick)
                        || selected
                            .group
                            .copies
                            .iter()
                            .any(|copy| names.contains_key(&(&copy.folder[..], &copy.path[..])))
                })
                .collect();
            if request.related {
                for (selected, _) in picks.iter().zip(&stays).filter(|(_, stays)| !**stays) {
                    left_out += 1 + selected.group.copies.len();
                }
                locations -= left_out;
                groups::keep(&mut picks, &stays);
            } else {
                groups::set_apart(&mut picks, &stays);
            }
            // Only files still listed: neither those left out here nor those that hold
            // nothing but little words.
            if request.related && !plant("left-out-still-counted") {
                word_matches = picks
                    .iter()
                    .flat_map(|selected| {
                        let copies = selected.group.copies.iter();
                        groups::location(&selected.pick, words.as_ref(), &scored)
                            .into_iter()
                            .chain(copies.map(|copy| (&copy.folder[..], &copy.path[..])))
                    })
                    .filter(|at| ranks.contains_key(at))
                    .count();
            }
        }
        if !current() {
            return Ok(None);
        }
        let picks = if order != SearchOrder::Relevance {
            groups::by_date(
                self.index,
                picks,
                (words.as_ref(), &scored),
                (order, &filter),
            )?
        } else {
            picks
        };
        let total = picks.len();
        let less = picks.iter().filter(|selected| selected.group.less).count();
        let take = keep.min(total.saturating_sub(request.from));
        let mut rows = Vec::with_capacity(take);
        let mut scored: Vec<_> = scored.into_iter().map(Some).collect();
        let mut need_words = false;
        // The ranked reserve is used for order and copies above. Do not
        // retain its row allocation or unselected readings while awaiting a page.
        for groups::Selected {
            pick, mut group, ..
        } in picks.into_iter().skip(request.from).take(take)
        {
            if !current() {
                return Ok(None);
            }
            let citation = match pick {
                Pick::Name(name)
                    if dated_mailboxes.iter().any(|m| std::ptr::eq(*m, name))
                        && !plant("discovery-dated-mailbox-uncited") =>
                {
                    match &words {
                        Some(list) => Citation::Ready(Box::new(Hit::new(
                            list.cite(&name.folder.path, &name.path)
                                .map_err(SearchError::from)?,
                            Mode::Words,
                            crate::Ranks {
                                words: None,
                                meaning: None,
                            },
                        ))),
                        None => Citation::Name(name),
                    }
                }
                Pick::Name(name) => Citation::Name(name),
                Pick::Word(i) => {
                    need_words = true;
                    Citation::Word(i)
                }
                Pick::Scored(i) => {
                    let hit = scored[i]
                        .take()
                        .ok_or_else(|| usage("missing ranked file"))?;
                    let place = (&hit.file.folder_bytes[..], &hit.file.path_bytes[..]);
                    group.named = named.contains(&place)
                        || group
                            .copies
                            .iter()
                            .any(|copy| named.contains(&(&copy.folder[..], &copy.path[..])));
                    Citation::Ready(Box::new(hit))
                }
            };
            rows.push((citation, group));
        }
        Ok(Some((
            SearchPlan {
                rows: rows.into_iter(),
                words: words.filter(|_| need_words),
                next: Some(request.from),
                grouped,
                locations,
                total,
                names_searched: use_names,
                name_matches,
                word_matches,
                meaning_eligible,
                limited,
                left_out: request.related.then_some(left_out),
                nowhere,
                less,
                word_starts,
                word_forms: typed.forms,
                word_corrections: typed.corrections,
                word_spellings: typed.shown,
            },
            content,
        )))
    }

    /// The words of the question that no file holds. A word searched in another spelling or
    /// form, one that begins a longer word and one that names a kind of file say enough
    /// themselves, and so do little words.
    fn nowhere(
        &self,
        question: &str,
        typed: &Typed,
        words: Option<&WordList<'_>>,
        folds: bool,
    ) -> Result<Vec<String>, SearchError> {
        if jsr_engine::has_query_quotes(question) || typed.broad {
            return Ok(Vec::new());
        }
        let mut asked: Vec<(String, String)> = Vec::new();
        for word in question.split_whitespace() {
            let word = word.trim_matches(|c: char| !c.is_alphanumeric());
            if let Some([one]) = related::telling(word, None).as_deref()
                && kind_words::kinds(one).is_none()
                && !asked.iter().any(|(_, had)| had == one)
            {
                asked.push((word.to_owned(), one.clone()));
            }
        }
        if asked.is_empty() {
            return Ok(Vec::new());
        }
        let spelled: Vec<String> = asked.iter().map(|(word, _)| word.clone()).collect();
        let held = self.index.index.held_spellings(&spelled)?;
        let found: BTreeSet<String> = words
            .map(|list| {
                let ranks = 0..list.locations().count();
                let each = ranks.flat_map(|rank| list.matching_words(rank));
                each.map(normalized).collect()
            })
            .unwrap_or_default();
        let otherwise = typed.alike.iter().chain(&typed.corrections);
        let otherwise: BTreeSet<String> = otherwise.map(|(word, _)| normalized(word)).collect();
        let names = self.recorded_names().map_err(|e| e.into_engine())?;
        let mut nowhere = Vec::new();
        for ((word, one), held) in asked.into_iter().zip(held) {
            let there = held
                || otherwise.contains(&one)
                || found.iter().any(|found| related::same(&one, found))
                || names.holds_word(&word)
                || names.any_path(|path| named_as(path, &one, folds));
            if !there {
                nowhere.push(word);
            }
        }
        Ok(nowhere)
    }
}

/// Decide once which filename evidence could change a body match. A
/// one-word clue without an ending needs no per-result name conversion.
#[derive(Default)]
struct FilenameClues<'a> {
    endings: Vec<&'a str>,
    supporting: Vec<(&'a str, usize)>,
    words: Vec<&'a str>,
    /// Umlauts in names also match written out or without dots.
    folds: bool,
}

impl<'a> FilenameClues<'a> {
    fn new(clues: &[&'a str]) -> Self {
        let mut result = Self::default();
        let can_support = clues.len() > 1;
        let numbers_count = !plant("discovery-ignores-number");
        for &clue in clues {
            if suffix(clue) {
                result.endings.push(clue);
            } else if can_support {
                result.words.push(clue);
                if clue.chars().count() < 3 {
                    continue;
                }
                // Partial numbers carry more independent evidence than words
                // shared by, for example, a whole folder of renewal letters.
                let priority = if numbers_count && clue.bytes().any(|b| b.is_ascii_digit()) {
                    1
                } else {
                    2
                };
                result.supporting.push((clue, priority));
            }
        }
        result
    }

    fn adjust<'w>(
        &self,
        path: &[u8],
        mut priority: usize,
        body: impl Iterator<Item = &'w str> + Clone,
    ) -> Option<usize> {
        if self.endings.is_empty() && self.supporting.is_empty() {
            return Some(priority);
        }
        let file = path.rsplit(|&b| b == b'/').next().unwrap_or(path);
        let file = normalized(&String::from_utf8_lossy(file));
        if self.endings.iter().any(|&s| !file.ends_with(s)) {
            return None;
        }
        for &(clue, level) in &self.supporting {
            if level < priority
                && named_as(&file, clue, self.folds)
                && body.clone().any(|token| {
                    let token = normalized(token);
                    token != clue && self.words.contains(&token.as_str())
                })
            {
                priority = level;
                if priority == 1 {
                    break;
                }
            }
        }
        Some(priority)
    }
}

/// `name` holds `number` only inside longer runs of digits: "214280" for
/// "1428". Zeros before it, "01428", and a year heading a date,
/// "20231302", leave it standing.
fn only_inside(name: &[u8], number: &str) -> bool {
    let number = number.as_bytes();
    let year = number.len() == 4 && (b"19"[..] == number[..2] || b"20"[..] == number[..2]);
    let mut found = false;
    for at in 0..name.len().saturating_sub(number.len() - 1) {
        if &name[at..at + number.len()] != number {
            continue;
        }
        let start = name[..at]
            .iter()
            .rposition(|b| !b.is_ascii_digit())
            .map_or(0, |i| i + 1);
        let end = name[at..]
            .iter()
            .position(|b| !b.is_ascii_digit())
            .map_or(name.len(), |i| at + i);
        // "01120" numbers 1120 as the typed word does.
        let padded = name[start..at].iter().all(|b| *b == b'0') && end == at + number.len();
        if padded || year && at == start && end - start >= 8 {
            return false;
        }
        found = true;
    }
    found
}

/// A name holds a clue as typed, or typed with its umlauts written out or
/// without their dots: "gebuehren" and "gebuhren" are in "Gebührenbescheid".
/// Both are display keys, in capitals.
/// A local time in nanoseconds as its day, `YYYYMMDD`.
/// The month a question names with its year, "august 2025", as a time window.
fn month_asked(q: &str, offset: i32) -> Option<crate::when::Window> {
    let [month] = dates::months(q, true)[..] else {
        return None;
    };
    let (year, month, _) = month.key();
    let (year, month) = (i64::from(year), u32::from(month));
    let next = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let words = asked_key(q)
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|word| crate::when::month(word) == Some(month) || *word == year.to_string())
        .collect();
    Some(crate::when::Window {
        from: i128::from(crate::when::days(year, month, 1)) * crate::when::DAY,
        to: i128::from(crate::when::days(next.0, next.1, 1)) * crate::when::DAY,
        offset: i128::from(offset) * 1_000_000_000,
        words,
        bare_month: false,
    })
}

fn ymd(at: i128) -> u32 {
    let (y, m, d) = crate::when::civil(at.div_euclid(crate::when::DAY) as i64);
    u32::try_from(y).unwrap_or(0) * 10_000 + m * 100 + d
}

fn named_as(name: &str, clue: &str, folds: bool) -> bool {
    name.contains(clue)
        || folds
            && clue.is_ascii()
            && name.contains(['Ä', 'Ö', 'Ü'])
            && !plant("names-hold-only-typed-umlauts")
            && [["AE", "OE", "UE"], ["A", "O", "U"]].iter().any(|letters| {
                let mut plain = String::with_capacity(name.len() + 4);
                for c in name.chars() {
                    match "ÄÖÜ".chars().position(|u| u == c) {
                        Some(i) => plain.push_str(letters[i]),
                        None => plain.push(c),
                    }
                }
                plain.contains(clue)
            })
}

// A file named for a folder can lead on that clue alone. Prefer a single
// corroborated location, not arbitrary years shared by a whole drawer.
fn refiled_witness(clues: &[&str], list: Option<&WordList<'_>>) -> Option<usize> {
    let [a, b] = *clues else { return None };
    let digits = |s: &str| s.len() >= 4 && s.bytes().all(|c| c.is_ascii_digit());
    let (number, folder) = if digits(a) {
        (a, b)
    } else if digits(b) {
        (b, a)
    } else {
        return None;
    };
    if folder.chars().count() < 3 || !folder.chars().all(char::is_alphabetic) {
        return None;
    }
    let list = list?;
    if list.all_in_body != 0 || list.count > LIMIT || list.locations().count() != list.count {
        return None;
    }
    let (root, path) = list.locations().next()?;
    let full = groups::full_path(root, path);
    let mut parts = full.rsplit('/');
    let name = parts.next()?;
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    if stem != folder
        || parts.next() == Some(folder)
        || list.matching_body_words(0).any(|w| w == number)
    {
        return None;
    }
    let mut matches = list.locations().enumerate().filter(|(rank, (root, path))| {
        list.matching_body_words(*rank).any(|w| w == number)
            && groups::full_path(root, path).rsplit('/').nth(1) == Some(folder)
    });
    let (rank, _) = matches.next()?;
    matches.next().is_none().then_some(rank)
}

fn parent_matches(full: &str, clue: &str) -> usize {
    full.rsplit('/')
        .skip(1)
        .filter(|part| part.contains(clue))
        .count()
}

// Only give a folder credit for evidence it adds to the lexical leader.
// A shared ancestor cannot help. "March" in the citation does not account
// for the clue "arch", which can still point to a folder named "Archive".
fn missing_clues<'a>(
    clues: &[&'a str],
    words: Option<&WordList<'_>>,
) -> Result<Vec<(&'a str, usize)>, SearchError> {
    let Some(list) = words else {
        return Ok(Vec::new());
    };
    if clues.iter().filter(|s| !suffix(s)).nth(1).is_none() || plant("discovery-ignores-folder") {
        return Ok(Vec::new());
    }
    let Some((hit, _)) = list.hits(0, 1)?.pop() else {
        return Ok(Vec::new());
    };
    let mut text = hit.path.rsplit('/').next().unwrap_or_default().to_owned();
    for part in hit
        .title
        .iter()
        .chain(hit.lines.iter().map(|line| &line.text))
    {
        text.push(' ');
        text.push_str(part);
    }
    let covered = normalized(&text);
    let full = groups::full_path(&hit.folder_bytes, &hit.path_bytes);
    // The page cites this file again on the same keystroke.
    list.give_back(0, hit);
    let explains = |s: &str| {
        covered.match_indices(s).any(|(i, _)| {
            plant("discovery-inside-word")
                || (!covered[..i].ends_with(char::is_alphanumeric)
                    && !covered[i + s.len()..].starts_with(char::is_alphanumeric))
        })
    };
    Ok(clues
        .iter()
        .copied()
        .filter(|s| {
            !suffix(s)
                && s.chars().count() >= 3
                && (!explains(s) || plant("discovery-repeats-subject"))
        })
        .map(|s| (s, parent_matches(&full, s)))
        .collect())
}

/// A word of the name or a folder begins with the clue, both display keys:
/// "INVOICE" in "CLEANER INVOICES", not "ID" in "PAID".
fn begins_word(path: &str, clue: &str, folds: bool) -> bool {
    path.split(|c: char| !c.is_alphanumeric()).any(|word| {
        word.starts_with(clue)
            || folds
                && named_as(word, clue, folds)
                && word.chars().next().map(|c| match c {
                    'Ä' => 'A',
                    'Ö' => 'O',
                    'Ü' => 'U',
                    c => c,
                }) == clue.chars().next()
    })
}

/// A word of the path numbers the word: "LECTURE 06", "EXERCISE_06",
/// "LECTURE06" or its initial, "L06", with the same number in any leading
/// zeros, never 60 or 2006. Both display keys.
fn numbers_word(path: &str, word: &str, number: &str) -> bool {
    let same = |digits: &str| {
        !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit())
            && digits.trim_start_matches('0') == number.trim_start_matches('0')
    };
    let parts: Vec<&str> = path
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect();
    let initial = word.chars().next().map(|c| c.len_utf8()).unwrap_or(0);
    parts.iter().enumerate().any(|(i, part)| {
        (*part == word && parts.get(i + 1).is_some_and(|next| same(next)))
            || part.strip_prefix(word).is_some_and(same)
            || part
                .strip_prefix(&word[..initial])
                .is_some_and(|rest| rest.len() >= 2 && same(rest))
    })
}

/// The kind of file a path names by its extension, as `Place::kind` writes it.
fn path_kind(path: &[u8]) -> &'static str {
    let path = String::from_utf8_lossy(path);
    let name = path.rsplit('/').next().unwrap_or(&path);
    jsr_extract::routing::whole_name(name)
        .or_else(|| {
            name.rsplit_once('.')
                .and_then(|(_, ext)| jsr_extract::routing::extension(ext))
        })
        .map_or("unread-kind", jsr_extract::Kind::name)
}

/// A word of a question as its short form writes it: "80." as "80", the
/// possessive "MUM'S" or "MAMAS" as the owner, whom `owners` gains.
fn short_word(word: &str, owners: &mut Vec<String>) -> String {
    if let Some(number) = word.strip_suffix('.')
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit())
    {
        return number.to_owned();
    }
    let owner = word
        .strip_suffix("'S")
        .or_else(|| word.strip_suffix("’S"))
        .or_else(|| {
            word.strip_suffix('S')
                .filter(|owner| owner.chars().count() >= 3 && word.chars().all(char::is_alphabetic))
        });
    match owner {
        Some(owner) if !owner.is_empty() => {
            owners.push(owner.to_owned());
            owner.to_owned()
        }
        _ => word.to_owned(),
    }
}

/// An ordinal of a question, "80." or "70TH", "1ST", "2ND", "3RD".
fn ordinal(word: &str) -> bool {
    let digits = word.bytes().take_while(u8::is_ascii_digit).count();
    digits > 0 && digits <= 3 && matches!(&word[digits..], "." | "TH" | "ST" | "ND" | "RD")
}

/// A year standing alone in a question: "2025".
fn year(word: &str) -> bool {
    word.len() == 4
        && word.bytes().all(|b| b.is_ascii_digit())
        && (1900..=2099).contains(&word.parse::<u32>().unwrap_or(0))
}

/// Whether a path names a year other than the asked one, as four digits
/// standing apart from other digits.
fn names_other_year(path: &[u8], asked: &str) -> bool {
    path.split(|b| !b.is_ascii_digit())
        .filter_map(|run| std::str::from_utf8(run).ok())
        .any(|run| year(run) && run != asked)
}

/// A word of the question that belongs to an asked sum, day or month:
/// a number, a month's name or a currency.
fn fact_word(clue: &str) -> bool {
    clue.chars().any(|c| c.is_ascii_digit())
        || !clue.chars().any(char::is_alphanumeric)
        || dates::names_month(clue)
        || amounts::names_currency(clue)
}

// Exact filenames and stems first. Interleave other basename matches with
// readings, and leave incidental parent-directory matches until last.
fn name_order(i: usize, tier: usize, path_query: bool) -> (usize, usize) {
    match tier {
        0 | 1 => (0, i),
        _ if path_query => (1, i * 2),
        2 | 3 => (3, i * 2),
        _ => (4, i),
    }
}

/// Files holding a sum or day the question names, by text or name, first;
/// the rest keep their order. For callers that list readings only.
pub(crate) fn facts_first<'a>(
    index: &'a jsr_engine::Index,
    question: &str,
    list: WordList<'a>,
    filter: &jsr_engine::SearchFilter,
) -> Result<(WordList<'a>, usize), SearchError> {
    if jsr_engine::has_query_quotes(question) || question.len() > MAX_NAME_QUERY {
        return Ok((list, 0));
    }
    let asked_amounts = amounts::asked(question);
    let asked_dates = dates::dates(question);
    let asked_months = dates::months(question, true);
    if asked_amounts.is_empty() && asked_dates.is_empty() && asked_months.is_empty() {
        return Ok((list, 0));
    }
    let level = |name: &str, text: Option<&str>| {
        if amounts::holds(name, text, &asked_amounts) && dates::holds(name, text, &asked_dates) {
            dates::month_level(name, text, &asked_months)
        } else {
            0
        }
    };
    let spellings = asked_amounts
        .iter()
        .flat_map(amounts::Amount::spellings)
        .chain(asked_dates.iter().flat_map(dates::Date::spellings))
        .collect();
    let before = list.count;
    let (mut list, held) = amounts::holders(index, list, spellings, level, filter, &|| true)?;
    let added = list.count - before;
    list.lift(|root, path| {
        held.contains_key(&(root.to_vec(), path.to_vec()))
            || level(&String::from_utf8_lossy(amounts::basename(path)), None) > 0
    });
    Ok((list, added))
}

/// Office keeps "~$name.docx" and ".~lock.name.odt#" beside an open
/// document. They only say who has it open; nobody looks for them.
fn lock_file(path: &[u8]) -> bool {
    if plant("discovery-shows-lock-files") {
        return false;
    }
    let name = path.rsplit(|&b| b == b'/').next().unwrap_or(path);
    name.starts_with(b"~$") || (name.starts_with(b".~lock.") && name.ends_with(b"#"))
}

#[cfg(test)]
mod filename_clues_tests {
    use super::FilenameClues;

    #[test]
    fn ordinary_words_skip_filename_work_and_only_independent_clues_promote() {
        assert_eq!(
            FilenameClues::new(&["ATLAS"]).adjust(b"atlas.pdf", 3, ["atlas"].into_iter()),
            Some(3)
        );
        let words = FilenameClues::new(&["ATLAS", "412", ".PDF"]);
        assert_eq!(
            words.adjust(b"412/atlas.pdf", 3, ["412"].into_iter()),
            Some(2)
        );
        assert_eq!(
            words.adjust(b"atlas-412.PdF", 3, ["atlas"].into_iter()),
            Some(1)
        );
        assert_eq!(
            words.adjust(b"atlas-412.txt", 3, ["atlas"].into_iter()),
            None
        );
        assert_eq!(
            words.adjust(b"atlas/notes.pdf", 3, ["412"].into_iter()),
            Some(3)
        );
        assert_eq!(words.adjust(b"atlas.pdf", 2, ["412"].into_iter()), Some(2));
        for path in [b"archive-54122.pdf".as_slice(), b"atlas/record-54122.pdf"] {
            for body in [vec![], vec!["412"], vec!["atlases"]] {
                assert_eq!(words.adjust(path, 3, body.into_iter()), Some(3));
            }
            assert_eq!(words.adjust(path, 3, ["atlas"].into_iter()), Some(1));
        }
        let short = FilenameClues::new(&["412", "A"]);
        assert_eq!(short.adjust(b"r54122.pdf", 3, ["a"].into_iter()), Some(1));
        let repeats = FilenameClues::new(&["ATLAS", "ATLAS"]);
        assert_eq!(
            repeats.adjust(b"atlasnotes", 3, ["atlas"].into_iter()),
            Some(3)
        );
        assert_eq!(
            FilenameClues::new(&["AB", "AT"]).adjust(b"ab12.txt", 3, ["at"].into_iter()),
            Some(3)
        );
        assert_eq!(
            FilenameClues::new(&["WEISS", "ATLAS"]).adjust(
                "weiß.txt".as_bytes(),
                3,
                ["atlas"].into_iter()
            ),
            Some(2)
        );
    }
}
