//! What an assistant wrote for a Space, read line by line, and what it corrects later.
use super::{Day, Found, find_code, iso, show::Periods};
use crate::{SearchError, SearchIndex, usage};
use jsr_engine::plant;
use jsr_settings::spaces::Kept;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShowRequest {
    pub title: String,
    /// Everything `gather` lists for these, asked the same way.
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(rename = "in")]
    pub inside: Option<String>,
    pub in_hex: Option<String>,
    #[serde(default)]
    pub kinds: Vec<String>,
    /// Of those only what is of these days.
    pub day_from: Option<String>,
    pub day_to: Option<String>,
    /// Codes of rows that don't belong.
    #[serde(default)]
    pub without: Vec<String>,
    /// `code | day | note`, or `# heading` before the files that belong under it.
    #[serde(default)]
    pub files: Vec<String>,
    pub by: Option<Periods>,
    /// Only what differs from the Space of this title made before.
    #[serde(default)]
    pub change: bool,
}

/// One line about a file, as the assistant wrote it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Line {
    /// A code, or a path until its code is known.
    pub(super) file: String,
    pub(super) path: bool,
    pub(super) mail: Option<u64>,
    pub(super) page: Option<u32>,
    pub(super) line: Option<u32>,
    pub(super) day: Option<Day>,
    /// It is said to have none, whatever the file seems to say.
    pub(super) dayless: bool,
    /// What stood where the day belongs and is none.
    pub(super) odd: String,
    pub(super) note: String,
    /// The note was longer than a card holds.
    pub(super) long: bool,
    pub(super) heading: Option<String>,
    /// It says what a saved card says, also where that is nothing.
    pub(super) saved: bool,
}

fn part_of(code: &str) -> Option<(String, Option<u64>)> {
    let code = code.trim().trim_matches('`');
    let (file, mail) = match code.split_once('#') {
        Some((file, mail)) => (file, Some(mail.parse().ok()?)),
        None => (code, None),
    };
    let plain = file.len() == 6 && file.bytes().all(|b| b.is_ascii_alphanumeric());
    plain.then(|| (file.to_ascii_lowercase(), mail))
}

/// A path in place of a code, as search and other tools give it; `#3` behind it is a mail.
fn pathed(first: &str) -> Option<(String, Option<u64>)> {
    let path = first.trim().trim_matches('`');
    let (path, mail) = match path.rsplit_once('#') {
        Some((path, mail)) if mail.parse::<u64>().is_ok() => (path, mail.parse().ok()),
        _ => (path, None),
    };
    path.contains(['/', '.']).then(|| (path.to_owned(), mail))
}

/// The codes of files given by their code or their path.
pub fn codes(index: &SearchIndex, files: &[String]) -> Result<Vec<String>, SearchError> {
    let lines = files.iter().map(|file| line(file, None));
    let mut lines = lines.collect::<Result<Vec<_>, _>>().map_err(usage)?;
    if let Some(bad) = coded(index, &mut lines)?.into_iter().next() {
        return Err(usage(bad));
    }
    let whole = |line: Line| match line.mail {
        Some(mail) => format!("{}#{mail}", line.file),
        None => line.file,
    };
    Ok(lines.into_iter().map(whole).collect())
}

/// Puts the code in place of each path. Those of no file go, and are said.
fn coded(index: &SearchIndex, lines: &mut Vec<Line>) -> Result<Vec<String>, SearchError> {
    let wanted: BTreeSet<String> = lines
        .iter()
        .filter(|line| line.path)
        .map(|line| line.file.clone())
        .collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut found: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    index.index().visit_places(|folder, path, _| {
        let whole = [folder.path.as_slice(), path.as_slice()].join(&b'/');
        for asked in &wanted {
            if asked.as_bytes() == path || asked.as_bytes() == whole {
                let of = found.entry(asked).or_default();
                of.insert(super::code(&folder.path, &path));
            }
        }
    })?;
    let mut bad = Vec::new();
    lines.retain_mut(|line| {
        if !line.path {
            return true;
        }
        let codes = found.get(line.file.as_str());
        let Some(code) = codes.and_then(|codes| codes.first().filter(|_| codes.len() == 1)) else {
            bad.push(format!(
                "{:?} is no indexed file. Give its code from gather, or its whole path",
                line.file
            ));
            return false;
        };
        line.file.clone_from(code);
        line.path = false;
        true
    });
    Ok(bad)
}

/// `k3f9ab | 2025-03-14 | first offer`; day and note may be missing, and `p7` or `l120` after the
/// code opens the file there.
fn line(text: &str, heading: Option<&String>) -> Result<Line, String> {
    let mut parts = text.splitn(3, '|').map(str::trim);
    let first = parts.next().unwrap_or_default();
    let mut words = first.trim_start_matches(['-', '*', ' ']).split_whitespace();
    let shown: String = text.chars().take(60).collect();
    let coded = words.next().and_then(part_of);
    // "Budget 2025.xlsx" begins like a code and is a path.
    let marks = words.clone().all(|word| {
        word.starts_with(['p', 'P', 'l', 'L']) && word[1..].bytes().all(|b| b.is_ascii_digit())
    });
    let by_path = pathed(first).filter(|_| !marks && !plant("show-path-as-code"));
    let Some((file, mail)) = by_path.or(coded).or_else(|| pathed(first)) else {
        return Err(format!("{shown:?} does not begin with a file's code"));
    };
    let path = file.contains(['/', '.']);
    if path {
        words = "".split_whitespace();
    }
    let mut out = Line {
        file,
        path,
        mail,
        heading: heading.cloned(),
        ..Line::default()
    };
    for word in words {
        let number = |rest: &str| rest.parse().ok().filter(|n| *n > 0);
        match (word.as_bytes().first(), number(word.get(1..).unwrap_or(""))) {
            (Some(b'p' | b'P'), Some(n)) => out.page = Some(n),
            (Some(b'l' | b'L'), Some(n)) => out.line = Some(n),
            _ => return Err(format!("{shown:?} has more than a code before the first |")),
        }
    }
    let rest: Vec<&str> = parts.collect();
    let mut note = rest.last().copied().unwrap_or_default();
    if let Some(day) = rest.first() {
        let day = day.trim_end_matches(['?', '(', ')', ' ']);
        let whole = month_or_day(day).filter(|(year, month, n)| *n <= last(*year, *month));
        if whole.is_some() || dayless(day) {
            out.day = whole;
            out.dayless = whole.is_none();
            if rest.len() == 1 {
                note = "";
            }
        } else if rest.len() > 1 && !matches!(day, "" | "-" | "–") {
            // No reason to have it all written again: the file's own day stands, and it is said.
            out.odd = super::cut(&short(day), 40);
        }
    }
    out.note = clean(note);
    Ok(out)
}

/// The ways an assistant says that a file has no day.
fn dayless(text: &str) -> bool {
    const WAYS: &[&str] = &[
        "no day",
        "no date",
        "undated",
        "unknown",
        "none",
        "n/a",
        "ohne datum",
        "kein datum",
        "undatiert",
        "unbekannt",
        "sans date",
        "sin fecha",
        "senza data",
        "zonder datum",
    ];
    WAYS.contains(&text.to_lowercase().as_str())
}

/// The last day of a month.
fn last(year: u16, month: u8) -> u8 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn month_or_day(text: &str) -> Option<Day> {
    if text.len() == 7 {
        return iso(&format!("{text}-01")).map(|(y, m, _)| (y, m, 0));
    }
    (text.len() == 10).then(|| iso(text)).flatten()
}

fn without_path(note: &str, path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let mut parts = note.split('|').map(str::trim).peekable();
    let is_path = |part: &&str| *part == file || *part == path;
    while parts.next_if(is_path).is_some() {}
    parts.collect::<Vec<_>>().join(" | ")
}

pub(super) fn short(note: &str) -> String {
    super::cut(&clean(note), jsr_settings::spaces::NOTE - 1)
}

fn clean(note: &str) -> String {
    let clean: String = note
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The lines with their headings, and what is wrong with the others. A single text with line
/// breaks is read like a list.
fn lines(files: &[String]) -> (Vec<Line>, Vec<String>) {
    let mut heading: Option<String> = None;
    let (mut out, mut bad) = (Vec::new(), Vec::new());
    for text in files.iter().flat_map(|text| text.lines()).map(str::trim) {
        if text.is_empty() {
            continue;
        }
        if let Some(name) = text.strip_prefix('#') {
            let name = short(name.trim_start_matches('#'));
            heading =
                (!name.is_empty()).then(|| super::cut(&name, jsr_settings::spaces::TITLE - 1));
            continue;
        }
        match line(text, heading.as_ref()) {
            Ok(line) => out.push(line),
            Err(why) => bad.push(why),
        }
    }
    (out, bad)
}

/// A file, or one mail of it.
pub(super) type Key = (String, Option<u64>);

impl Line {
    pub(super) fn key(&self) -> Key {
        (self.file.clone(), self.mail)
    }

    /// Takes over what a later line about the same file says; of the rest it says nothing.
    fn corrected(&mut self, by: Self) {
        if by.day.is_some() || by.dayless {
            (self.day, self.dayless) = (by.day, by.dayless);
            self.odd.clear();
        }
        if !by.odd.is_empty() {
            self.odd = by.odd;
        }
        if !by.note.is_empty() {
            (self.note, self.long) = (by.note, by.long);
        }
        self.page = by.page.or(self.page);
        self.line = by.line.or(self.line);
        self.heading = by.heading.or(self.heading.take());
    }
}

/// What a Space is to hold, each file by its code. Kept while an assistant corrects it, so that
/// it writes only what differs.
#[derive(Clone, Debug, Default)]
pub struct Draft {
    pub title: String,
    pub(super) names: Vec<String>,
    pub(super) inside: Option<String>,
    pub(super) in_hex: Option<String>,
    pub(super) kinds: Vec<String>,
    pub(super) day_from: Option<String>,
    pub(super) day_to: Option<String>,
    pub(super) without: BTreeSet<Key>,
    pub(super) lines: Vec<Line>,
    pub(super) by: Option<Periods>,
    /// The headings only say the time, by these periods: they are worked out anew.
    pub(super) timed: bool,
    /// The periods of what stands under no heading of its own.
    pub(super) rest: Option<Periods>,
    /// Also everything of its days, kinds or folder, beside the files it names.
    pub(super) also: bool,
    /// Headings a Space made before has, in their order.
    pub(super) headings: Vec<String>,
    /// Cards of a Space made before whose files the index does not have, with their headings.
    pub(super) left: Vec<(Option<String>, Kept)>,
    /// The other cards of a Space made before, as they are saved.
    pub(super) saved: BTreeMap<Key, Kept>,
}

impl Draft {
    /// What the request says, and which of its lines stand for no file.
    pub fn read(
        index: &SearchIndex,
        asked: &ShowRequest,
    ) -> Result<(Self, Vec<String>), SearchError> {
        let title = short(&asked.title);
        if title.is_empty() || title.chars().count() > jsr_settings::spaces::TITLE {
            return Err(usage("title takes 1 to 80 characters"));
        }
        let (mut wanted, mut bad) = lines(&asked.files);
        bad.append(&mut coded(index, &mut wanted)?);
        let (mut without, mut none) = lines(&asked.without);
        bad.append(&mut none);
        bad.append(&mut coded(index, &mut without)?);
        // A code that is none is a slip, and the Space would lack what was meant, or hold what
        // the assistant meant to drop. What is left out of Search has the same words.
        let both = wanted.iter().chain(&without);
        let codes: BTreeSet<String> = both.map(|line| line.file.clone()).collect();
        let found = if codes.is_empty() {
            Found::new()
        } else {
            find_code(index, &codes)?
        };
        // A row of gather copied whole says the path where the note belongs.
        for line in &mut wanted {
            if let Some([(_, path)]) = found.get(&line.file).map(Vec::as_slice)
                && !plant("show-path-as-note")
            {
                line.note = without_path(&line.note, &String::from_utf8_lossy(path));
            }
            let note = short(&line.note);
            line.long = note != line.note;
            line.note = note;
        }
        let mut unknown = BTreeSet::new();
        wanted.retain(|line| match found.get(&line.file).map(Vec::len) {
            Some(1) => true,
            Some(_) => {
                bad.push(format!(
                    "two files share the code {}. Leave it out and tell the person its path",
                    line.file
                ));
                false
            }
            None => {
                unknown.insert(line.file.clone());
                false
            }
        });
        if !unknown.is_empty() {
            bad.push(format!(
                "no file has the code {}. Codes come from gather and search",
                unknown.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
        let of_none = |line: &Line| !found.contains_key(&line.file);
        let slips: Vec<_> = without.iter().filter(|line| of_none(line)).collect();
        if !slips.is_empty() && !plant("show-ignores-wrong-codes") {
            let slips: Vec<_> = slips.iter().map(|line| line.file.as_str()).collect();
            bad.push(format!(
                "without names codes of no file: {}",
                slips.join(", ")
            ));
        }
        without.retain(|line| !of_none(line));
        let mut draft = Self {
            title,
            names: asked.names.clone(),
            inside: asked.inside.clone(),
            in_hex: asked.in_hex.clone(),
            kinds: asked.kinds.clone(),
            day_from: asked.day_from.clone(),
            day_to: asked.day_to.clone(),
            without: without.iter().map(Line::key).collect(),
            by: asked.by,
            ..Self::default()
        };
        for line in wanted {
            draft.put(line);
        }
        Ok((draft, bad))
    }

    fn put(&mut self, line: Line) {
        let key = line.key();
        match self.lines.iter_mut().find(|had| had.key() == key) {
            Some(had) => had.corrected(line),
            None => self.lines.push(line),
        }
    }

    /// Takes over what `by` says otherwise. What it leaves out stays.
    pub fn change(&mut self, by: Self) {
        let out = |line: &Line| {
            by.without.contains(&line.key()) || by.without.contains(&(line.file.clone(), None))
        };
        if !plant("show-change-keeps-what-goes") {
            self.lines.retain(|line| !out(line));
        }
        self.left.retain(|(_, kept)| {
            let file = super::code(&kept.folder.0, &kept.path.0);
            !by.without.contains(&(file, None))
        });
        self.also |= self.names.is_empty() && by.names.is_empty() && by.narrowed();
        // One card under a heading of its own leaves the others where they stand.
        let headed = by.lines.iter().any(|line| line.heading.is_some());
        if headed && by.by.is_none_or(|by| by == Periods::None) {
            if !plant("show-heading-breaks-the-others") {
                self.rest = self.by.or(self.rest);
            }
            (self.by, self.timed) = (None, false);
        }
        self.without.extend(by.without);
        for line in by.lines {
            self.without.remove(&line.key());
            self.put(line);
        }
        for name in by.names {
            if !self.names.contains(&name) {
                self.names.push(name);
            }
        }
        if by.inside.is_some() || by.in_hex.is_some() {
            (self.inside, self.in_hex) = (by.inside, by.in_hex);
        }
        if !by.kinds.is_empty() {
            self.kinds = by.kinds;
        }
        self.day_from = by.day_from.or(self.day_from.take());
        self.day_to = by.day_to.or(self.day_to.take());
        if let Some(by) = by.by.filter(|by| !headed || *by != Periods::None) {
            self.timed |= by != Periods::None;
            self.by = Some(by);
        }
    }

    /// What was taken out before and stays out, unless it is asked for again. The number of a mail
    /// only holds for its mailbox as it was `then`. Whether one was dropped for that.
    pub fn still_without(
        &mut self,
        before: Self,
        then: &BTreeMap<String, String>,
        now: &BTreeMap<String, String>,
    ) -> bool {
        let all = before.without.len();
        let holds = |(file, mail): &Key| {
            mail.is_none() || then.get(file) == now.get(file) || plant("show-out-by-old-number")
        };
        let still: Vec<Key> = before.without.into_iter().filter(holds).collect();
        let dropped = still.len() < all;
        self.without.extend(still);
        dropped
    }

    /// Given whole, it takes the place of `before`: a file that is in both goes on as that card.
    pub fn instead_of(&mut self, before: Self) {
        self.saved = before.saved;
    }

    /// Whether it says anything to show.
    pub fn says(&self) -> bool {
        !self.lines.is_empty() || !self.names.is_empty() || !self.left.is_empty() || self.narrowed()
    }

    /// Whether, as a correction, it says nothing that differs.
    pub fn is_same(&self) -> bool {
        !self.says() && self.without.is_empty() && self.by.is_none()
    }

    /// Whether, as a correction, all it says is what to show as well.
    pub fn only_adds(&self) -> bool {
        self.says() && self.without.is_empty()
    }

    /// Whether it says something of the files it names.
    pub fn corrects(&self) -> bool {
        let says = |line: &Line| {
            line.day.is_some() || line.dayless || !line.note.is_empty() || line.heading.is_some()
        };
        self.lines.iter().any(says)
    }

    /// As what is added to a Space: under one heading, unless it gives headings or periods.
    pub fn added(&self) -> Self {
        Self {
            by: self.by.or(Some(Periods::None)),
            ..self.clone()
        }
    }

    /// Whether everything of some days, kinds or a folder is asked for.
    pub(super) fn narrowed(&self) -> bool {
        self.day_from.is_some()
            || self.day_to.is_some()
            || !self.kinds.is_empty()
            || self.inside.is_some()
            || self.in_hex.is_some()
    }

    /// The files whose note was longer than a card holds.
    pub(super) fn long(&self) -> Vec<String> {
        let long = self.lines.iter().filter(|line| line.long);
        long.map(|line| line.file.clone()).collect()
    }

    /// What stood in place of a day and is none, each with its file.
    pub(super) fn odd(&self) -> Vec<(String, String)> {
        let odd = self.lines.iter().filter(|line| !line.odd.is_empty());
        odd.map(|line| (line.odd.clone(), line.file.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_its_file_its_day_and_what_it_is() {
        let read = |text| line(text, None);
        assert_eq!(
            read("k3f9ab | 2025-03-14 | First  offer"),
            Ok(Line {
                file: "k3f9ab".into(),
                day: Some((2025, 3, 14)),
                note: "First offer".into(),
                ..Line::default()
            })
        );
        for text in [
            "k3f9ab",
            " - K3F9AB",
            "`k3f9ab`",
            "k3f9ab |",
            "k3f9ab | |",
            "k3f9ab | - |",
        ] {
            let own = Line {
                file: "k3f9ab".into(),
                ..Line::default()
            };
            assert_eq!(read(text), Ok(own), "{text}");
        }
        // Said to have none, or one that is none: the first counts, the second is told.
        for text in [
            "k3f9ab | no date | x",
            "k3f9ab | Undated",
            "k3f9ab | ohne Datum | x",
        ] {
            assert_eq!(
                read(text).map(|l| (l.dayless, l.odd)),
                Ok((true, String::new()))
            );
        }
        for (day, whole) in [
            ("14.3.2025", None),
            ("2025-13-01", None),
            ("2025-02-30", None),
            ("in early spring", None),
            ("2025-07 (?)", Some((2025, 7, 0))),
            ("2025-07-03?", Some((2025, 7, 3))),
        ] {
            let text = format!("k3f9ab | {day} | x");
            let l = line(&text, None).unwrap();
            assert_eq!((l.day, l.note.as_str()), (whole, "x"), "{day}");
            assert_eq!(l.odd, if whole.is_some() { "" } else { day }, "{day}");
        }
        assert_eq!(
            read("k3f9ab | only words").map(|l| l.note),
            Ok("only words".into())
        );
        assert_eq!(
            read("k3f9ab | 2025-03 | a | b").map(|l| (l.day, l.note)),
            Ok((Some((2025, 3, 0)), "a | b".into()))
        );
        assert_eq!(
            read("k3f9ab#12 p7").map(|l| (l.mail, l.page)),
            Ok((Some(12), Some(7)))
        );
        for text in ["", "k3f9ab and more"] {
            assert!(read(text).is_err(), "{text}");
        }
        for text in ["Budget 2025.xlsx", "Backup laptop 2025/Call.jpg", "a/p7"] {
            let whole = format!("{text} | 2025-03-14 | x");
            assert_eq!(
                line(&whole, None).map(|l| (l.file, l.path)),
                Ok((text.into(), true))
            );
        }
    }

    #[test]
    fn a_heading_holds_until_the_next_and_one_text_is_read_like_a_list() {
        let (read, bad) = lines(&[
            "# Offers\nk3f9ab\n\n## Site\nk3f9ac".into(),
            "k3f9ad".into(),
            "the last one".into(),
        ]);
        assert_eq!(bad.len(), 1);
        let heads: Vec<_> = read
            .iter()
            .map(|l| l.heading.as_deref().unwrap_or(""))
            .collect();
        assert_eq!(heads, ["Offers", "Site", "Site"]);
    }

    #[test]
    fn a_path_stands_for_a_code() {
        let read = |text| line(text, None).map(|line| (line.file, line.path, line.mail, line.day));
        assert_eq!(
            read("Clients/Harbour/Offer p2.pdf | 2025-03-14"),
            Ok((
                "Clients/Harbour/Offer p2.pdf".into(),
                true,
                None,
                Some((2025, 3, 14))
            ))
        );
        assert_eq!(
            read("old/sent.mbox#12"),
            Ok(("old/sent.mbox".into(), true, Some(12), None))
        );
    }

    #[test]
    fn a_correction_changes_only_what_it_says() {
        let of = |files: &[&str], without: &[&str], names: &[&str]| {
            let all = |list: &[&str]| -> Vec<String> { list.iter().map(|s| (*s).into()).collect() };
            let mut draft = Draft {
                names: all(names),
                without: lines(&all(without)).0.iter().map(Line::key).collect(),
                ..Draft::default()
            };
            for line in lines(&all(files)).0 {
                draft.put(line);
            }
            draft
        };
        let mut draft = of(
            &[
                "# Offers",
                "aaaaaa | 2025-03-01 | first",
                "bbbbbb",
                "# Site",
                "cccccc#2 | 2025-04 | hall",
                "cccccc#3",
            ],
            &["dddddd"],
            &["Harbour"],
        );
        draft.change(of(
            &["aaaaaa | 2025-03-02", "dddddd | | back", "eeeeee"],
            &["cccccc"],
            &["HC-204", "Harbour"],
        ));
        let told: Vec<_> = draft
            .lines
            .iter()
            .map(|l| {
                (
                    l.file.as_str(),
                    l.day,
                    l.note.as_str(),
                    l.heading.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            told,
            [
                ("aaaaaa", Some((2025, 3, 2)), "first", Some("Offers")),
                ("bbbbbb", None, "", Some("Offers")),
                ("dddddd", None, "back", None),
                ("eeeeee", None, "", None),
            ]
        );
        assert_eq!(draft.names, ["Harbour", "HC-204"]);
        assert_eq!(draft.without, BTreeSet::from([("cccccc".into(), None)]));
        // Another heading for one that has one.
        draft.change(of(&["# Later", "bbbbbb"], &[], &[]));
        assert_eq!(draft.lines[1].heading.as_deref(), Some("Later"));
    }
}
