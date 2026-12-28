//! The journal of runs.
use super::utc_now;
use jsr_engine::{PriorStop, Result, WorkStage, plant};
use jsr_sys::owned;
use std::{
    collections::{BTreeMap, VecDeque},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const TRIM_AT: usize = 6_000;
const KEEP: usize = 5_000;
const MAX_LINE: u64 = 65_536;
// Journal numbers also appear as JSON numbers in both notes. Numbers outside
// the exact integer range of those readers are malformed journal input.
const MAX_RUN: u64 = (1 << 53) - 1;

pub struct Journal {
    path: PathBuf,
}

#[derive(Default)]
pub struct History {
    highest: u64,
    open: BTreeMap<u64, (bool, Option<u64>)>,
    stopped: BTreeMap<WorkStage, PriorStop>,
    last_skip: Option<String>,
    pub events: Vec<Event>,
    pub waiting: Option<LanguageWait>,
    pub(crate) wait_settings: Option<u64>,
    pub reader: Option<ReaderWait>,
    /// The choices (`personal::choices_mark`) each open run started with.
    open_choices: BTreeMap<u64, String>,
    /// The last run whose walk looked at every chosen folder and ended normally: the choices
    /// it started with, and when it ended (seconds).
    pub(crate) walked: Option<(String, i64)>,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
pub struct ReaderWait {
    pub pages: u64,
    pub entry: &'static str,
}

impl ReaderWait {
    pub(crate) fn reported(&self, current: Option<u64>) -> String {
        if let Some(n) = current.filter(|n| *n < self.pages) {
            let current = match n {
                0 => "No pages in the current index are waiting for recognition.".into(),
                1 => "The current index has one page waiting for recognition.".into(),
                n => format!("The current index has {n} pages waiting for recognition."),
            };
            return format!(
                "Last full check: {}. {current} Check folders again for a current reader report.",
                self.label()
            );
        }
        format!("Last full check: {self}")
    }

    fn label(&self) -> String {
        format!(
            "{} scanned page{} waiting for a reader",
            self.pages,
            if self.pages == 1 { "" } else { "s" }
        )
    }

    pub fn new(pages: u64) -> Option<Self> {
        (pages > 0).then_some(Self {
            pages,
            entry: super::models::READER_ENTRY,
        })
    }
    fn from_end(fields: &BTreeMap<&str, String>) -> Option<Self> {
        let pages = fields.get("waiting_reader_pages")?.parse().ok()?;
        let total = fields.get("waiting_pages")?.parse::<u64>().ok()?;
        Self::new(pages).filter(|r| r.pages <= total)
    }
}

impl std::fmt::Display for ReaderWait {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            out,
            "{}. If you have the model: jsr models check {entry}; \
             if not: jsr models fetch {entry}",
            self.label(),
            entry = self.entry
        )
    }
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
pub struct LanguageWait {
    pub pages: u64,
    pub languages: Vec<String>,
}

/// Compare a historical language report with a later saved choice, never with
/// guesses about what is installed. A one-off run can differ from its settings.
#[derive(Default)]
pub(crate) enum LanguageChoice {
    #[default]
    AsChecked,
    Unconfirmed,
    Remaining(Vec<String>),
}

impl LanguageChoice {
    pub(crate) fn for_wait(
        wait: &LanguageWait,
        stamp: Option<u64>,
        settings: Option<&jsr_settings::Settings>,
    ) -> Self {
        let Some((then, (now, settings))) =
            stamp.zip(settings.and_then(|s| s.change.map(|n| (n, s))))
        else {
            return Self::Unconfirmed;
        };
        if now == then {
            return Self::AsChecked;
        }
        if now < then {
            return Self::Unconfirmed;
        }
        let remaining: Vec<_> = wait
            .languages
            .iter()
            .filter(|code| settings.ocr_languages.contains(code))
            .cloned()
            .collect();
        if remaining.len() == wait.languages.len() {
            Self::AsChecked
        } else {
            Self::Remaining(remaining)
        }
    }

    pub(crate) fn superseded(&self) -> bool {
        matches!(self, Self::Remaining(languages) if languages.is_empty())
    }
}

impl LanguageWait {
    /// A light run cannot test languages, but it can remove the pages that
    /// motivated the last full report. Bound that report by this snapshot.
    pub(crate) fn retained_pages(&self, summary: &jsr_engine::Summary) -> u64 {
        let r = &summary.recognition;
        // A re-reading can keep a previously served page while work is pending.
        // Match the full report's two alternatives, not their sum.
        let served = r.served.values().copied().fold(0u64, u64::saturating_add);
        self.pages
            .min(r.recognized.saturating_add(r.waiting).max(served))
    }

    pub(crate) fn reported(&self, retained: Option<u64>, choice: &LanguageChoice) -> String {
        match choice {
            LanguageChoice::Unconfirmed => {
                return format!(
                    "Last full check: {}. Check the current language settings before adding a language.",
                    self.label()
                );
            }
            LanguageChoice::Remaining(codes) => {
                let mut note = format!("Last full check: {}. ", self.label());
                if codes.is_empty() {
                    note.push_str("None of those languages is selected now.");
                } else {
                    note.push_str(&format!(
                        "Still selected: {}. Check folders again for a current count.",
                        codes.join(", ")
                    ));
                    if retained.is_some_and(|n| n >= self.pages) {
                        for code in codes.iter().filter(|l| super::models::language_entry(l)) {
                            note.push_str(&format!(" If missing: jsr models fetch {code}."));
                        }
                    }
                }
                return note;
            }
            LanguageChoice::AsChecked => {}
        }
        match retained {
            Some(n) if n < self.pages => {
                let current = if n == 0 {
                    "No scanned pages in the current index can still need those languages.".into()
                } else {
                    format!(
                        "At most {n} of those pages could still need recognition here. Check folders again for a current count."
                    )
                };
                format!("Last full check: {}. {current}", self.label())
            }
            _ => format!("Last full check: {self}"),
        }
    }

    fn label(&self) -> String {
        format!(
            "{} scanned page{} waiting for languages: {}",
            self.pages,
            if self.pages == 1 { "" } else { "s" },
            self.languages.join(", ")
        )
    }

    fn from_end(fields: &BTreeMap<&str, String>) -> Option<Self> {
        let pages = fields.get("waiting_language_pages")?.parse::<u64>().ok()?;
        if pages == 0 || pages > fields.get("waiting_pages")?.parse::<u64>().ok()? {
            return None;
        }
        let languages = fields
            .get("waiting_languages")?
            .split(',')
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if languages.iter().any(|name| {
            name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        }) {
            return None;
        }
        Some(Self { pages, languages })
    }
}

impl std::fmt::Display for LanguageWait {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.label())?;
        for code in self
            .languages
            .iter()
            .filter(|l| super::models::language_entry(l))
        {
            write!(out, "; if missing: jsr models fetch {code}")?;
        }
        Ok(())
    }
}

pub struct Event {
    pub name: String,
    pub time: String,
    pub run: u64,
    pub fields: BTreeMap<String, String>,
}

impl Event {
    pub fn text(&self, key: &str) -> Option<&str> {
        self.fields.get(key).map(String::as_str)
    }

    pub fn number(&self, key: &str) -> Option<u64> {
        self.text(key)?.parse().ok()
    }
}

/// A journal timestamp is a Gregorian UTC second. The conversion also supplies
/// the interval check in state, without a locale, child process or a time zone.
pub fn seconds(time: &str) -> Option<i64> {
    let time = time.as_bytes();
    if time.len() != 20 || [time[4], time[7], time[10], time[13], time[16], time[19]] != *b"--T::Z"
    {
        return None;
    }
    let digits = |part: &[u8]| {
        part.iter().try_fold(0i64, |n, &digit| {
            digit
                .is_ascii_digit()
                .then(|| n * 10 + i64::from(digit - b'0'))
        })
    };
    let year = digits(&time[..4])?;
    let month = digits(&time[5..7])?;
    let day = digits(&time[8..10])?;
    let hour = digits(&time[11..13])?;
    let minute = digits(&time[14..16])?;
    let second = digits(&time[17..19])?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        28 + i64::from(leap),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=12).contains(&month)
        || !(1..=days[month as usize - 1]).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let year = year - i64::from(month < 3);
    let cycle = year.div_euclid(400);
    let year = year.rem_euclid(400);
    let month = if month < 3 { month + 9 } else { month - 3 };
    let day = cycle * 146_097 + year * 365 + year / 4 - year / 100 + (153 * month + 2) / 5 + day
        - 1
        - 719_468;
    Some(((day * 24 + hour) * 60 + minute) * 60 + second)
}

impl Journal {
    pub fn new(run: &Path) -> Self {
        Self {
            path: run.join("journal.log"),
        }
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub fn read(&self) -> io::Result<History> {
        self.patiently(true)
    }

    /// Read only the last completed full report; don't allocate the full event list.
    pub fn waits(&self) -> Option<(Option<LanguageWait>, Option<ReaderWait>)> {
        let history = self.last_reports()?;
        Some((history.waiting, history.reader))
    }

    /// The choices and end of the last run whose walk looked at everything.
    pub(crate) fn walked(&self) -> Option<(String, i64)> {
        self.last_reports()?.walked
    }

    pub(crate) fn last_reports(&self) -> Option<History> {
        self.patiently(false).ok()
    }

    /// A run holds the journal for the moment it writes a line. On Windows nobody reads it
    /// meanwhile, so half a second is waited for that.
    fn patiently(&self, events: bool) -> io::Result<History> {
        let mut looks = 26;
        loop {
            looks -= 1;
            let read = owned::open_read(&self.path)
                .and_then(|mut file| scan(&mut file, false, events).map(|(_, history)| history));
            match read {
                Err(e) if looks > 0 && jsr_sys::lock_violation(&e) => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                read => return read,
            }
        }
    }

    pub fn skip(&self, reason: &str) -> Result<()> {
        owned::journal_append(&self.path, |file| {
            let (_, history) = scan(file, false, false)?;
            Ok(
                (history.last_skip.as_deref() != Some(reason) || plant("journal-repeats-skip"))
                    .then(|| format!("skip {} reason={reason}\n", utc_now()).into_bytes()),
            )
        })?;
        Ok(())
    }

    pub fn start(
        &self,
        settings: Option<u64>,
        light: bool,
    ) -> Result<(u64, BTreeMap<WorkStage, PriorStop>)> {
        self.start_for(settings, light, false)
    }

    pub fn start_for(
        &self,
        settings: Option<u64>,
        light: bool,
        rebuild: bool,
    ) -> Result<(u64, BTreeMap<WorkStage, PriorStop>)> {
        self.start_with(settings, None, light, rebuild.then_some("rebuild"))
    }

    /// Start a run, naming the choices it walks by (`personal::choices_mark`) and its purpose if
    /// it isn't the usual reading: `rebuild`, or `forget` for one that reads nothing.
    pub fn start_with(
        &self,
        settings: Option<u64>,
        choices: Option<&str>,
        light: bool,
        purpose: Option<&str>,
    ) -> Result<(u64, BTreeMap<WorkStage, PriorStop>)> {
        let history = match owned::open_read(&self.path) {
            Ok(mut file) => {
                file.lock_shared()?;
                let (replacement, history) = scan(&mut file, true, false)?;
                drop(file);
                if let Some(replacement) = replacement
                    && !plant("journal-keeps-all-lines")
                {
                    owned::replace(&self.path, &replacement)?;
                }
                history
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => History::default(),
            Err(error) => return Err(error.into()),
        };
        let run = history.highest + 1;
        for earlier in history.open.into_keys() {
            if !plant("journal-forgets-died") {
                self.append(format!("died {} run={earlier}\n", utc_now()))?;
            }
        }
        let settings = settings.map_or_else(|| "none".into(), |n| n.to_string());
        let kind = if light { "light" } else { "full" };
        let purpose = purpose.map_or_else(String::new, |why| format!(" purpose={why}"));
        let choices = choices.map_or_else(String::new, |mark| format!(" choices={mark}"));
        self.append(format!(
            "start {} run={run} version={} settings={settings} kind={kind}{choices}{purpose}\n",
            utc_now(),
            env!("CARGO_PKG_VERSION")
        ))?;
        Ok((run, history.stopped))
    }

    pub fn append(&self, line: String) -> Result<()> {
        owned::journal_append(&self.path, |_| Ok(Some(line.into_bytes())))?;
        Ok(())
    }
}

fn scan(
    file: &mut std::fs::File,
    trim: bool,
    capture: bool,
) -> io::Result<(Option<Vec<u8>>, History)> {
    file.seek(SeekFrom::Start(0))?;
    let mut reader = BufReader::new(file);
    let mut line = Vec::new();
    let mut kept = VecDeque::new();
    let mut lines = 0usize;
    let mut history = History::default();
    loop {
        line.clear();
        if reader
            .by_ref()
            .take(MAX_LINE)
            .read_until(b'\n', &mut line)?
            == 0
        {
            break;
        }
        if line.last() != Some(&b'\n') {
            reader.skip_until(b'\n')?;
            lines += 1;
            if trim {
                keep(&mut kept, b"\n");
            }
            continue;
        }
        lines += 1;
        if let Ok(text) = std::str::from_utf8(&line) {
            history.read(text.trim_end_matches('\n'), capture);
        }
        if trim {
            keep(&mut kept, &line);
        }
    }
    let replacement = (trim && lines > TRIM_AT).then(|| kept.into_iter().flatten().collect());
    Ok((replacement, history))
}

fn keep(lines: &mut VecDeque<Vec<u8>>, line: &[u8]) {
    if lines.len() == KEEP {
        lines.pop_front();
    }
    lines.push_back(line.to_vec());
}

impl History {
    fn read(&mut self, line: &str, capture: bool) {
        let Some((event, body)) = line.split_once(' ') else {
            return;
        };
        let Some((time, body)) = body.trim_start().split_once(' ') else {
            return;
        };
        if seconds(time).is_none() && !plant("journal-accepts-impossible-time") {
            return;
        }
        let Some(fields) = fields(body) else { return };
        let reason = fields.get("reason").map(String::as_str);
        if event == "skip" {
            if let Some(reason @ ("paused" | "no-settings" | "settings-unreadable")) = reason {
                self.last_skip = Some(reason.to_owned());
            }
            return;
        }
        let Some(number) = fields
            .get("run")
            .and_then(|n| n.parse::<u64>().ok())
            .filter(|n| *n != 0 && (*n < MAX_RUN || plant("journal-accepts-exhausted-number")))
        else {
            return;
        };
        match event {
            "start"
                if fields.contains_key("version")
                    && fields
                        .get("settings")
                        .is_some_and(|s| s == "none" || s.parse::<u64>().is_ok())
                    && fields
                        .get("kind")
                        .is_some_and(|s| matches!(s.as_str(), "full" | "light")) =>
            {
                self.open.insert(
                    number,
                    (fields["kind"] == "light", fields["settings"].parse().ok()),
                );
                if let Some(choices) = fields.get("choices") {
                    self.open_choices.insert(number, choices.clone());
                }
            }
            "died" => {
                self.open.remove(&number);
                self.open_choices.remove(&number);
            }
            "end"
                if matches!(
                    reason,
                    Some(
                        "done"
                            | "nothing-to-do"
                            | "slice-over"
                            | "settings-changed"
                            | "index-refused"
                            | "failed"
                    )
                ) && ["listed", "read", "failed", "peak_mb"]
                    .iter()
                    .all(|key| fields.get(key).is_some_and(|n| n.parse::<u64>().is_ok()))
                    && fields
                        .get("complete")
                        .is_none_or(|s| matches!(s.as_str(), "yes" | "no"))
                    && [
                        "not_seen",
                        "waiting_pages",
                        "waiting_vectors",
                        "waiting_looks",
                        "waiting_sounds",
                        "waiting_photos",
                        "waiting_scenes",
                    ]
                    .iter()
                    .all(|key| fields.get(key).is_none_or(|n| n.parse::<u64>().is_ok()))
                    && (reason != Some("failed") || fields.contains_key("why")) =>
            {
                let started = self.open.remove(&number);
                let kind = started.map(|(light, _)| light);
                if let Some(choices) = self.open_choices.remove(&number)
                    && fields.get("complete").is_some_and(|c| c == "yes")
                    && matches!(
                        reason,
                        Some("done" | "nothing-to-do" | "slice-over" | "settings-changed")
                    )
                    && fields.get("rebuild").is_none_or(|v| v == "published")
                {
                    self.walked = seconds(time).map(|end| (choices, end));
                }
                // A half-built replacement does not describe the live index.
                if fields.get("rebuild").is_none_or(|v| v == "published") {
                    let light = kind == Some(true);
                    if kind == Some(false) || plant("language-wait-from-light") {
                        let wait = LanguageWait::from_end(&fields);
                        // A full slice can repeat the previous report without a new probe.
                        if wait != self.waiting {
                            self.wait_settings = started.and_then(|(_, settings)| settings);
                            self.waiting = wait;
                        }
                    }
                    if kind == Some(false) || plant("reader-wait-from-light") {
                        self.reader = ReaderWait::from_end(&fields);
                    }
                    let previous = std::mem::take(&mut self.stopped);
                    if let (Some(stages), Some(why)) =
                        (fields.get("stopped"), fields.get("stopped_why"))
                    {
                        let stages: Vec<_> = stages.split(',').collect();
                        let mut reasons = why.splitn(stages.len(), '\n');
                        self.stopped.extend(stages.into_iter().filter_map(|stage| {
                            let stage = WorkStage::named(stage)?;
                            let reason = reasons.next().unwrap_or(why).to_owned();
                            let runs = previous.get(&stage).map_or(1, |stop| {
                                stop.runs + usize::from(!light || stage == WorkStage::Reading)
                            });
                            Some((stage, PriorStop { reason, runs }))
                        }));
                    }
                }
            }
            _ => return,
        }
        self.last_skip = None;
        self.highest = self.highest.max(number);
        if capture {
            self.events.push(Event {
                name: event.to_owned(),
                time: time.to_owned(),
                run: number,
                fields: fields
                    .into_iter()
                    .map(|(key, value)| (key.to_owned(), value))
                    .collect(),
            });
        }
    }
}

fn fields(mut text: &str) -> Option<BTreeMap<&str, String>> {
    let mut fields = BTreeMap::new();
    while !text.is_empty() {
        let (key, value) = text.split_once('=')?;
        if key.is_empty() || key.bytes().any(|b| b.is_ascii_whitespace()) {
            return None;
        }
        let (value, rest) = if matches!(key, "why" | "stopped_why" | "rebuild_note")
            || key == "new_index" && value.starts_with('"')
        {
            if !value.starts_with('"') {
                return None;
            }
            let mut parser = serde_json::Deserializer::from_str(value).into_iter::<String>();
            let decoded = parser.next()?.ok()?;
            (decoded, &value[parser.byte_offset()..])
        } else {
            let (word, rest) = value.split_at(value.find(' ').unwrap_or(value.len()));
            if (word.is_empty() && key != "waiting_languages")
                || word.bytes().any(|b| b.is_ascii_whitespace())
            {
                return None;
            }
            (word.to_owned(), rest)
        };
        if fields.insert(key, value).is_some() || (!rest.is_empty() && !rest.starts_with(' ')) {
            return None;
        }
        text = rest.trim_start_matches(' ');
    }
    Some(fields)
}
