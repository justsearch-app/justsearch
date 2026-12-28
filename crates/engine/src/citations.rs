//! Select citable spans from the exact text of a serving record.

use crate::json::Obj;
use jsr_wordindex::Query;
use std::{
    cmp::{Ordering, Reverse},
    collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque},
    ops::{Range, RangeInclusive},
};

const MAX_HIT_BYTES: usize = 4096;
const MAX_CITATION_BYTES: usize = 1280;
const MAX_PREFERRED_LINES: usize = 5;
const MAX_CONTEXT_ANCHORS: usize = 2;
const MAX_SECONDARY_LINES: usize = 1;
const MAX_INCIDENTAL_LINES: usize = 5;
const MAX_INCIDENTAL_BYTES: usize = 320;
const MAX_HEADING_BYTES_WITH_CLIPS: usize = 256;
const MAX_TOTAL_HEADING_BYTES_WITH_CLIPS: usize = 384;

/// The citation budget of a hit whose size with empty citations is `least` with the index's
/// commit number written shortest and `most` with it written longest: the same at every commit,
/// so a hit cites the same lines however many commits its index has seen. Only a hit too large
/// at its shortest takes the separate allowance.
pub fn budget(least: usize, most: usize) -> usize {
    if least > MAX_HIT_BYTES {
        EXTRA_CITATION_BYTES - 2
    } else {
        MAX_HIT_BYTES.saturating_sub(most)
    }
}
// Even the shortest possible line entry takes more than 32 bytes with an offset.
// Keep enough candidates for the entire wire budget without retaining every match.
const MAX_ANCHORS: usize = 2 * MAX_HIT_BYTES / 32;
const CLUSTER_BYTES: usize = 160;
const EXTRA_CITATION_BYTES: usize = 512;
const MIN_TEXT_ENTRY_BYTES: usize = 22;
/// A paper short enough to be read whole for the line answering a question.
const ANSWER_TEXT_BYTES: usize = 8192;
/// A cited line of this many words or fewer brings its next `FOLLOWING_LINES` lines that hold
/// something, looked for among its next `FOLLOWING_LOOK`.
const SHORT_LINE_WORDS: usize = 3;
const FOLLOWING_LINES: usize = 2;
const FOLLOWING_LOOK: usize = 6;

pub struct CitedLine {
    /// Absolute start of this fragment in the served text.
    pub start: usize,
    /// An actual matched byte in the fragment, if this is more than context.
    pub focus: Option<usize>,
    pub sources: Vec<crate::SourceSpan>,
    pub line: usize,
    pub text: String,
    /// Zero-based byte offset within the line, present for fragments.
    pub offset: Option<usize>,
    /// What the original's normal view does not show of this fragment.
    pub unseen: Option<crate::Unseen>,
}

pub fn json(lines: &[CitedLine]) -> String {
    let entries: Vec<_> = lines
        .iter()
        .map(|line| entry(line.line, &line.text, line.offset))
        .collect();
    format!("[{}]", entries.join(","))
}

fn entry(line: usize, text: &str, offset: Option<usize>) -> String {
    let obj = Obj::new().int("line", line as u64).str("text", text);
    match offset {
        Some(offset) => obj.int("offset", offset as u64),
        None => obj,
    }
    .finish()
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct Line<'a> {
    number: usize,
    start: usize,
    next: usize,
    text: &'a str,
}

impl<'a> Line<'a> {
    fn at(text: &'a str, start: usize, number: usize) -> Option<Self> {
        let rest = text.get(start..).filter(|rest| !rest.is_empty())?;
        let (line, next) = if let Some((line, _)) = rest.split_once('\n') {
            (
                line.strip_suffix('\r').unwrap_or(line),
                start + line.len() + 1,
            )
        } else {
            (rest, text.len())
        };
        Some(Self {
            number,
            start,
            next,
            text: line,
        })
    }

    fn before(self, text: &'a str) -> Option<Self> {
        let before = text.get(..self.start.checked_sub(1)?)?;
        let start = before.rfind('\n').map_or(0, |at| at + 1);
        Self::at(text, start, self.number - 1)
    }

    fn after(self, text: &'a str) -> Option<Self> {
        Self::at(text, self.next, self.number + 1)
    }
}

#[derive(Clone)]
struct Span<'a> {
    line: Line<'a>,
    bytes: Range<usize>,
}

impl Span<'_> {
    fn whole(&self) -> bool {
        self.bytes.start == 0 && self.bytes.end == self.line.text.len()
    }

    fn nearby(&self, other: &Self) -> bool {
        self.line.number == other.line.number
            && self.bytes.start.abs_diff(other.bytes.start) <= CLUSTER_BYTES
    }

    fn size(&self) -> usize {
        let digits = |n: usize| n.checked_ilog10().unwrap_or(0) as usize + 1;
        let escaped_bytes: usize = self.line.text.as_bytes()[self.bytes.clone()]
            .iter()
            .map(|b| match b {
                b'"' | b'\\' | b'\n' | b'\r' | b'\t' => 2,
                0..=31 => 6,
                _ => 1,
            })
            .sum();
        // {"line":N,"text":"…"}, including its separating comma.
        let offset = if self.whole() {
            0
        } else {
            10 + digits(self.bytes.start)
        };
        20 + digits(self.line.number) + escaped_bytes + offset
    }

    fn citation(self) -> CitedLine {
        let offset = (!self.whole()).then_some(self.bytes.start);
        CitedLine {
            start: self.line.start + self.bytes.start,
            focus: None,
            sources: Vec::new(),
            line: self.line.number,
            offset,
            text: self.line.text[self.bytes].to_owned(),
            unseen: None,
        }
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Match {
    Word,
    Literal,
    IntegerRange,
    Phrase,
}

#[derive(Clone)]
struct Anchor<'a> {
    span: Span<'a>,
    seed: Range<usize>,
    parts: Vec<Range<usize>>,
    strength: f64,
    kind: Match,
    words: u32,
    distinctive: bool,
}

pub struct CitationQuery {
    pub words: Query,
    pub loose: BTreeSet<String>,
    pub integers: Vec<RangeInclusive<u64>>,
    /// Times the question names: a mail of such a day holds their words.
    pub times: Vec<AskedTime>,
    /// Of a mailbox only the mails of these days.
    pub mails: Option<crate::MailDays>,
    /// The kind of answer the question asks for ("wann": a day, "wie viel":
    /// a sum): the largest of that kind a line holds, if any (`WordList::answering`).
    pub answer: Option<fn(&str) -> Option<u64>>,
}

/// A time a question names, as the program reads times in questions (`read_times_with`):
/// a month with its year, a month alone, a year alone or a span of days ("gestern",
/// "letzte Woche"), and the question's words naming it. A mail written on such a day counts
/// as holding those words, beside any it holds in its text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AskedTime {
    pub words: Vec<String>,
    pub year: Option<u16>,
    pub month: Option<u8>,
    /// Days as `YYYYMMDD`, from the first up to the last, excluded.
    pub days: Option<(u32, u32)>,
}

impl AskedTime {
    /// Whether a day written `YYYY-MM-DD` lies in this time.
    pub(crate) fn holds(&self, day: &str) -> bool {
        if let Some((from, to)) = self.days {
            let digits: String = day.chars().filter(char::is_ascii_digit).collect();
            return digits.len() == 8
                && digits
                    .parse::<u32>()
                    .is_ok_and(|day| (from..to).contains(&day))
                && !crate::plant("mail-day-span-ignored");
        }
        let part = |range: Range<usize>| day.get(range).and_then(|s| s.parse::<u16>().ok());
        let (Some(year), Some(month)) = (part(0..4), part(5..7)) else {
            return false;
        };
        (self.year.is_some() || self.month.is_some())
            && self.year.is_none_or(|y| y == year)
            && self.month.is_none_or(|m| u16::from(m) == month)
    }
}

static TIMES: std::sync::OnceLock<fn(&str) -> Vec<AskedTime>> = std::sync::OnceLock::new();

/// How times are read in a question. The first call counts; without one, no question
/// names a time.
pub fn read_times_with(read: fn(&str) -> Vec<AskedTime>) {
    let _ = TIMES.set(read);
}

pub(crate) fn asked_times(question: &str) -> Vec<AskedTime> {
    TIMES.get().map_or_else(Vec::new, |read| read(question))
}

/// What a word of a question does in choosing a mailbox's mail (`read_words_with`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordRole {
    /// A word the mail should hold.
    Telling,
    /// A little word or one naming a mail ("von", "der", "mail"): it chooses no mail beside
    /// a telling one.
    Little,
    /// A word asking for the newest ("letzte", "latest"): among mails holding as many
    /// words, the newest comes first.
    Newest,
}

static ROLES: std::sync::OnceLock<fn(&str) -> WordRole> = std::sync::OnceLock::new();

/// How the words of a question choose a mail. The first call counts; without one, every
/// word is telling.
pub fn read_words_with(role: fn(&str) -> WordRole) {
    let _ = ROLES.set(role);
}

fn role(word: &str) -> WordRole {
    match ROLES.get() {
        Some(role) if !crate::plant("mail-little-words-choose") => role(word),
        _ => WordRole::Telling,
    }
}

pub struct CompiledQuery<'a> {
    ids: BTreeMap<&'a str, usize>,
    lengths: [u32; 256],
    terms: Vec<Term>,
    phrases: Vec<Phrase>,
    max_phrase: usize,
    integers: &'a [RangeInclusive<u64>],
    /// The asked times and the bits of the words naming each.
    times: Vec<(u32, &'a AskedTime)>,
    /// The bits of the words that choose no mail while a telling word is asked.
    little: u32,
    /// The question asks for the newest mail.
    newest: bool,
    pub(crate) mails: Option<&'a crate::MailDays>,
    answer: Option<fn(&str) -> Option<u64>>,
}

struct Term {
    standalone: bool,
    weight: f64,
    literal: bool,
    mixed: bool,
    long: bool,
}

impl CompiledQuery<'_> {
    // A word outside the query's initial-byte and length combinations
    // needs no string comparisons. Collisions still use the full spelling.
    fn word_id(&self, word: &str) -> Option<usize> {
        let first = *word.as_bytes().first()?;
        if self.lengths[usize::from(first)] & (1 << (word.len() % 32)) == 0 {
            return None;
        }
        self.ids.get(word).copied()
    }
}

impl CitationQuery {
    pub fn compile(&self) -> CompiledQuery<'_> {
        let ids: BTreeMap<_, _> = self
            .words
            .words
            .iter()
            .enumerate()
            .map(|(i, word)| (word.as_str(), i))
            .collect();
        let patterns: BTreeSet<Vec<_>> = self
            .words
            .phrases
            .iter()
            .map(|phrase| phrase.iter().map(|word| ids[word.as_str()]).collect())
            .collect();
        let max_phrase = patterns.iter().map(Vec::len).max().unwrap_or(0);
        let terms = self
            .words
            .words
            .iter()
            .map(|word| {
                let literal = word.chars().any(char::is_numeric);
                let length = word.chars().count();
                Term {
                    standalone: self.loose.contains(word),
                    weight: (1.0 + length.min(16) as f64 / 8.0) * if literal { 2.0 } else { 1.0 },
                    literal,
                    mixed: literal && word.chars().any(char::is_alphabetic),
                    long: length >= 6,
                }
            })
            .collect();
        let mut lengths = [0; 256];
        for word in ids.keys() {
            if let Some(&first) = word.as_bytes().first() {
                lengths[usize::from(first)] |= 1 << (word.len() % 32);
            }
        }
        let times: Vec<_> = self.time_bits().into_iter().zip(&self.times).collect();
        // A word naming an asked time is never little: its day chooses the mail.
        let timed = times.iter().fold(0, |bits, (b, _)| bits | b);
        let roles: Vec<WordRole> = self.words.words.iter().map(|w| role(w)).collect();
        let bit = |i: usize| 1u32.checked_shl(i as u32).unwrap_or(0);
        let mut little = roles
            .iter()
            .enumerate()
            .filter(|(i, r)| **r != WordRole::Telling && timed & bit(*i) == 0)
            .fold(0, |bits, (i, _)| bits | bit(i));
        let all = (0..self.words.words.len()).fold(0, |bits, i| bits | bit(i));
        if all & !little == 0 {
            little = 0;
        }
        CompiledQuery {
            ids,
            lengths,
            terms,
            phrases: patterns.into_iter().map(Phrase::new).collect(),
            max_phrase,
            integers: &self.integers,
            times,
            little,
            newest: roles.contains(&WordRole::Newest),
            mails: self.mails.as_ref(),
            answer: self.answer,
        }
    }

    /// For each asked time, the bits of the question words naming it.
    pub(crate) fn time_bits(&self) -> Vec<u32> {
        self.times
            .iter()
            .map(|time| {
                let mut bits = 0u32;
                for word in &time.words {
                    jsr_tokenize::for_each(word, |w, _| {
                        if let Some(id) = self.words.words.iter().position(|x| x == w)
                            && self.loose.contains(w)
                        {
                            bits |= 1u32.checked_shl(id as u32).unwrap_or(0);
                        }
                    });
                }
                bits
            })
            .collect()
    }
}

/// Digits that are not the start of the sum written around them, a number
/// with cents such as "3.412,80": its thousands or its cents.
fn inside_sum(text: &str, bytes: Range<usize>) -> bool {
    let joins = |c: Option<char>, d: Option<char>| {
        matches!(c, Some('.' | ',' | '\'')) && d.is_some_and(|d| d.is_ascii_digit())
    };
    let mut before = text[..bytes.start].chars().rev();
    if !joins(before.next(), before.next()) {
        return false;
    }
    // The whole written number: digits joined by separators.
    let mut end = bytes.end;
    loop {
        let mut after = text[end..].chars();
        let (c, d) = (after.next(), after.next());
        if joins(c, d) {
            end += 1;
            end += text[end..]
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(text.len() - end);
        } else {
            break;
        }
    }
    let written = &text[bytes.start..end];
    let cents = written.rfind(['.', ',']).map(|at| &written[at + 1..]);
    // Within the sum, or its cents themselves.
    cents.is_some_and(|c| c.len() == 2)
        || written.len() == 2 && end == bytes.end && {
            let head = &text[..bytes.start - 1];
            head.ends_with(|c: char| c.is_ascii_digit())
        }
}

/// Digits written from `start` to `end` that continue a longer number: a
/// digit and a separator right before them, or a separator and a digit
/// right after.
fn within_number(text: &str, start: usize, end: usize) -> bool {
    let (Some(head), Some(tail)) = (text.get(..start), text.get(end..)) else {
        return false;
    };
    let starts_digit = text[start..].starts_with(|c: char| c.is_ascii_digit());
    let ends_digit = text[..end].ends_with(|c: char| c.is_ascii_digit());
    let mut before = head.chars().rev();
    let mut after = tail.chars();
    let joined_left = starts_digit
        && matches!(before.next(), Some('.' | ',' | '\''))
        && before.next().is_some_and(|c| c.is_ascii_digit());
    let joined_right = ends_digit
        && matches!(after.next(), Some('.' | ',' | '\''))
        && after.next().is_some_and(|c| c.is_ascii_digit());
    joined_left || joined_right
}

fn standalone_integer(text: &str, bytes: Range<usize>) -> bool {
    let mut previous = text[..bytes.start].chars().rev();
    let before = previous.next();
    let before_before = previous.next();
    let mut following = text[bytes.end..].chars();
    let after = following.next();
    let after_after = following.next();
    // Dotted and comma-separated fractional parts are treated as part of
    // their number. A leading minus remains part of the written token.
    let signed = matches!(before, Some('-' | '−' | '－' | '﹣'));
    let decimal_left = matches!(before, Some('.' | ',' | '．' | '，'))
        && (before_before.is_some_and(char::is_numeric)
            || matches!(before, Some('.' | '．'))
                && before_before.is_none_or(|c| !c.is_alphanumeric()));
    let decimal_right =
        matches!(after, Some('.' | ',' | '．' | '，')) && after_after.is_some_and(char::is_numeric);
    !signed && !decimal_left && !decimal_right
}

pub fn integer_ranges(question: &str) -> Vec<RangeInclusive<u64>> {
    #[derive(Clone, Copy)]
    enum Word {
        Other,
        Number(u64),
        Between,
        And,
        Through,
    }
    let mut prior = [Word::Other; 3];
    let mut expected = 0;
    let mut ranges = Vec::new();
    jsr_tokenize::for_each_spanned(question, |word, position, bytes| {
        if position != expected {
            prior = [Word::Other; 3];
        }
        expected = position.saturating_add(1);
        let current = match word {
            "between" => Word::Between,
            "and" => Word::And,
            "to" | "through" => Word::Through,
            _ => word
                .parse()
                .ok()
                .filter(|_| standalone_integer(question, bytes))
                .map_or(Word::Other, Word::Number),
        };
        match (prior, current) {
            ([_, Word::Number(start), Word::Through], Word::Number(end))
            | ([Word::Between, Word::Number(start), Word::And], Word::Number(end))
                if start <= end =>
            {
                ranges.push(start..=end)
            }
            _ => {}
        }
        prior.rotate_left(1);
        prior[2] = current;
    });
    ranges.sort_unstable_by_key(|range| (*range.start(), *range.end()));
    ranges.dedup();
    ranges
}

impl Ord for Anchor<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.kind
            .cmp(&other.kind)
            .then_with(|| self.strength.total_cmp(&other.strength))
            .then_with(|| other.span.line.number.cmp(&self.span.line.number))
            .then_with(|| other.span.bytes.start.cmp(&self.span.bytes.start))
    }
}

impl PartialOrd for Anchor<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Anchor<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Anchor<'_> {}

#[derive(Default)]
struct Candidates<'a> {
    primary: BTreeSet<Anchor<'a>>,
    by_line: BTreeMap<usize, Anchor<'a>>,
    extra: BinaryHeap<Reverse<Anchor<'a>>>,
    /// For a mailbox: the byte ranges of the mails that hold the asked words best over the
    /// whole text (`mail_order`), by start. Their anchors are kept apart from the cap, so a
    /// later mail is not lost to earlier ones that are as strong.
    favoured: Vec<Range<usize>>,
    kept: BTreeMap<usize, Vec<Anchor<'a>>>,
}

/// Anchors kept for each favoured mail: its two cited first, and a few to choose them from.
const FAVOURED_ANCHORS: usize = 4;
/// Mails whose anchors are kept apart from the cap: the reader's list of matching mails.
pub const FAVOURED_MAILS: usize = 20;

impl<'a> Candidates<'a> {
    fn favoured_at(&self, anchor: &Anchor<'a>) -> Option<usize> {
        let at = anchor.span.line.start;
        let i = self
            .favoured
            .partition_point(|r| r.start <= at)
            .checked_sub(1)?;
        self.favoured[i].contains(&at).then_some(i)
    }

    fn might_keep(&self, anchor: &Anchor<'a>) -> bool {
        if self.favoured_at(anchor).is_some() {
            return true;
        }
        let line = anchor.span.line.number;
        let primary = self.by_line.get(&line).or_else(|| {
            (self.primary.len() == MAX_ANCHORS)
                .then(|| self.primary.first())
                .flatten()
        });
        primary.is_none_or(|old| anchor > old)
            || self.extra.len() < MAX_ANCHORS
            || self.extra.peek().is_some_and(|old| anchor > &old.0)
    }

    fn might_keep_from(&self, anchor: &Anchor<'a>) -> bool {
        self.favoured_at(anchor).is_some()
            || self.primary.len() < MAX_ANCHORS
            || self.primary.first().is_some_and(|old| anchor > old)
            || self.extra.len() < MAX_ANCHORS
            || self.extra.peek().is_some_and(|old| anchor > &old.0)
    }

    fn keep(&mut self, anchor: Anchor<'a>) {
        if let Some(i) = self.favoured_at(&anchor) {
            let list = self.kept.entry(i).or_default();
            if list.len() < FAVOURED_ANCHORS {
                list.push(anchor);
            } else if let Some(least) = list.iter_mut().min()
                && anchor > *least
            {
                *least = anchor;
            }
            return;
        }
        let line = anchor.span.line.number;
        let previous = if let Some(old) = self.by_line.get(&line) {
            (anchor > *old).then_some(old)
        } else if self.primary.len() < MAX_ANCHORS {
            self.by_line.insert(line, anchor.clone());
            self.primary.insert(anchor);
            return;
        } else {
            self.primary.first().filter(|old| anchor > **old)
        };
        let extra = if let Some(old) = previous.cloned() {
            self.by_line.remove(&old.span.line.number);
            self.primary.remove(&old);
            self.by_line.insert(line, anchor.clone());
            self.primary.insert(anchor);
            old
        } else {
            anchor
        };
        if self.extra.len() < MAX_ANCHORS {
            self.extra.push(Reverse(extra));
        } else if let Some(mut least) = self.extra.peek_mut()
            && extra > least.0
        {
            *least = Reverse(extra);
        }
    }

    fn ranked(self) -> (Vec<Anchor<'a>>, Vec<Anchor<'a>>) {
        let mut primary: Vec<_> = self
            .primary
            .into_iter()
            .chain(self.kept.into_values().flatten())
            .collect();
        primary.sort_by(|a, b| b.cmp(a));
        (
            primary,
            self.extra
                .into_sorted_vec()
                .into_iter()
                .map(|a| a.0)
                .collect(),
        )
    }
}

struct Phrase {
    ids: Vec<usize>,
    prefix: Vec<usize>,
}

impl Phrase {
    fn new(ids: Vec<usize>) -> Self {
        let mut prefix = vec![0; ids.len()];
        for i in 1..ids.len() {
            prefix[i] = Self::advance(&ids, &prefix, prefix[i - 1], ids[i]);
        }
        Self { ids, prefix }
    }

    fn advance(ids: &[usize], prefix: &[usize], mut matched: usize, id: usize) -> usize {
        while matched != 0 && ids[matched] != id {
            matched = prefix[matched - 1];
        }
        matched + usize::from(ids[matched] == id)
    }

    fn push(&self, matched: &mut usize, id: usize) -> bool {
        *matched = Self::advance(&self.ids, &self.prefix, *matched, id);
        if *matched == self.ids.len() {
            *matched = self.prefix[*matched - 1];
            true
        } else {
            false
        }
    }
}

fn phrase_spans<'a>(anchors: &mut Candidates<'a>, recent: &VecDeque<(u32, Span<'a>)>, len: usize) {
    let strength = len as f64;
    let Some(start) = recent.len().checked_sub(len) else {
        return;
    };
    let Some((_, first)) = recent.get(start) else {
        return;
    };
    // "412,80" inside "3.412,80" is another, larger number.
    if let Some((_, last)) = recent.back()
        && first.line.number == last.line.number
        && within_number(first.line.text, first.bytes.start, last.bytes.end)
        && !crate::plant("citations-phrases-inside-numbers")
    {
        return;
    }
    let anchor = |span: Span<'a>| Anchor {
        seed: span.bytes.clone(),
        span,
        parts: Vec::new(),
        strength,
        kind: Match::Phrase,
        words: 0,
        distinctive: true,
    };
    let parts = |from: usize, to: usize| recent.range(from..to).map(|(_, span)| span);
    let keep_line = |anchors: &mut Candidates<'a>, from, to| {
        if let (Some((_, first)), Some((_, last))) = (recent.get(from), recent.get(to - 1)) {
            let mut span = first.clone();
            span.bytes.end = span.bytes.end.max(last.bytes.end);
            let mut hit = anchor(span);
            hit.seed = first.bytes.clone();
            if !anchors.might_keep(&hit) {
                return;
            }
            // Keep the end as well as a small prefix of matched words for a phrase
            // separated by too much text to fit a complete hull in the hit.
            if to - from > 1 {
                hit.parts
                    .extend(parts(from, to - 1).take(7).map(|part| part.bytes.clone()));
                hit.parts.push(last.bytes.clone());
            }
            anchors.keep(hit);
        }
    };
    if recent
        .back()
        .is_some_and(|(_, last)| last.line.number == first.line.number)
    {
        keep_line(anchors, start, recent.len());
        return;
    }
    let mut from = start;
    while from < recent.len() {
        let Some((_, first)) = recent.get(from) else {
            break;
        };
        let to = from
            + parts(from, recent.len())
                .take_while(|p| p.line.number == first.line.number)
                .count();
        if !anchors.might_keep_from(&anchor(first.clone())) {
            break;
        }
        keep_line(anchors, from, to);
        from = to;
    }
}

/// A short list of real matching positions lets the frequency pass also serve the
/// second pass. Keep at most 256 KiB for the current document. Common words in a
/// long book, integer ranges and unusually large text take the same streaming
/// route as before; neither route drops occurrences or changes their order.
const RETAINED_MATCHES: usize = 16_384;

struct FoundWord {
    id: u8,
    pos: u32,
    start: u32,
    end: u32,
}

/// A text this long (a mailbox, a book) asked again is read into `Spelled` and kept
/// for the next questions: each keystroke cites the same mailbox again, some twice.
const SPELLED_FROM: usize = 256 * 1024;
/// All kept texts together take at most this many bytes, as `Spelled::bytes` counts
/// them; so does a text while it is read in.
const SPELLED_BYTES: usize = 64 << 20;
/// A kept text gives way to another only once this many other long texts were asked
/// since it last was: texts that one page cites on every keystroke are not traded
/// against each other, which would read each of them anew every time.
const SPELLED_STALE: u64 = 128;
/// How many long texts asked once are remembered, so that a second ask keeps one.
const SPELLED_SEEN: usize = 256;

/// Each word of a text as the tokenizer writes it, with its position and its bytes in
/// the text, in text order: what `jsr_tokenize::for_each_spanned_between` gives for it.
struct Spelled {
    text: Box<str>,
    breaks: Box<[usize]>,
    words: std::collections::HashMap<Box<str>, Vec<[u32; 3]>>,
    /// The bytes all this takes, its text included.
    bytes: usize,
}

/// The kept texts, at most `budget` bytes of them, each of at least `from` bytes.
struct Kept {
    budget: usize,
    from: usize,
    state: std::sync::Mutex<KeptState>,
}

#[derive(Default)]
struct KeptState {
    /// Each kept text, with the ask it last answered.
    texts: Vec<(std::sync::Arc<Spelled>, u64)>,
    /// Long texts asked once and not kept, by `mark`, with the bytes a text needs
    /// at least to be kept (0 while not known).
    seen: std::collections::VecDeque<(u64, usize)>,
    /// Asks of long texts so far.
    asks: u64,
    /// Texts read in so far.
    reads: u64,
}

static SPELLED: Kept = Kept::new(SPELLED_BYTES, SPELLED_FROM);

/// One map entry's own bytes, besides its word and its places.
const SPELLED_ENTRY: usize = size_of::<(Box<str>, Vec<[u32; 3]>)>() + 1;

impl Kept {
    const fn new(budget: usize, from: usize) -> Self {
        Self {
            budget,
            from,
            state: std::sync::Mutex::new(KeptState {
                texts: Vec::new(),
                seen: std::collections::VecDeque::new(),
                asks: 0,
                reads: 0,
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, KeptState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The words of `text` between `breaks`, if it is kept or now asked a second time
    /// and fits. None for a text read plainly: asked first, too large for the room left,
    /// or with byte offsets that do not fit 32 bits.
    fn spelled(&self, text: &str, breaks: &[usize]) -> Option<std::sync::Arc<Spelled>> {
        u32::try_from(text.len()).ok()?;
        let mut state = self.lock();
        state.asks += 1;
        let ask = state.asks;
        if let Some((found, last)) = state
            .texts
            .iter_mut()
            .find(|(s, _)| s.text.len() == text.len() && *s.breaks == *breaks && *s.text == *text)
        {
            *last = ask;
            return Some(found.clone());
        }
        // A mark only decides whether to read a text in; what is kept is found by its
        // whole text above.
        let mark = mark(text, breaks);
        let Some(need) = state
            .seen
            .iter()
            .find_map(|&(m, need)| (m == mark).then_some(need))
        else {
            if state.seen.len() >= SPELLED_SEEN {
                state.seen.pop_front();
            }
            state.seen.push_back((mark, 0));
            return None;
        };
        let unbounded = crate::plant("citations-spelled-unbounded");
        let churn = crate::plant("citations-spelled-churn");
        let stale = |last: u64| churn || ask - last > SPELLED_STALE;
        let wanted = need.max(text.len());
        let in_use: usize = state
            .texts
            .iter()
            .filter(|(_, last)| !stale(*last))
            .map(|(s, _)| s.bytes)
            .sum();
        if !unbounded && in_use + wanted > self.budget {
            return None;
        }
        // Stale texts give way, least lately asked first, before this one is read in:
        // what is kept and what is being read stay within the bytes together.
        let room = if unbounded {
            usize::MAX
        } else {
            loop {
                let used: usize = state.texts.iter().map(|(s, _)| s.bytes).sum();
                let oldest = state
                    .texts
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, last))| stale(*last))
                    .min_by_key(|(_, (_, last))| *last)
                    .map(|(at, _)| at);
                match oldest {
                    Some(at) if used + wanted > self.budget => {
                        state.texts.swap_remove(at);
                    }
                    _ => break self.budget.saturating_sub(used),
                }
            }
        };
        if wanted > room {
            return None;
        }
        state.reads += 1;
        drop(state);
        let read = read_in(text, breaks, room);
        let mut state = self.lock();
        let Some(read) = read else {
            if let Some(seen) = state.seen.iter_mut().find(|(m, _)| *m == mark) {
                seen.1 = room.saturating_add(1);
            }
            return None;
        };
        let read = std::sync::Arc::new(read);
        state.seen.retain(|(m, _)| *m != mark);
        // Texts kept meanwhile by another ask may leave no room: then this one serves
        // this ask only.
        let used: usize = state.texts.iter().map(|(s, _)| s.bytes).sum();
        if unbounded || used + read.bytes <= self.budget {
            state.texts.push((read.clone(), ask));
        }
        Some(read)
    }
}

/// A short sign of a text and its breaks: its length, its breaks and bytes from
/// along it.
fn mark(text: &str, breaks: &[usize]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let bytes = text.as_bytes();
    bytes.len().hash(&mut h);
    breaks.hash(&mut h);
    for at in (0..bytes.len()).step_by((bytes.len() / 64).max(1)) {
        bytes[at..(at + 32).min(bytes.len())].hash(&mut h);
    }
    bytes[bytes.len().saturating_sub(256)..].hash(&mut h);
    h.finish()
}

/// `text` read into `Spelled`, or None as soon as that takes more than `room` bytes.
fn read_in(text: &str, breaks: &[usize], room: usize) -> Option<Spelled> {
    let mut words: std::collections::HashMap<Box<str>, Vec<[u32; 3]>> =
        std::collections::HashMap::new();
    let mut bytes = text.len() + size_of_val(breaks);
    let mut over = bytes > room;
    jsr_tokenize::for_each_spanned_between(text, breaks, |word, pos, span| {
        if over {
            return;
        }
        let at = [pos, span.start as u32, span.end as u32];
        match words.get_mut(word) {
            Some(places) => {
                if places.len() == places.capacity() {
                    bytes += places.capacity() * size_of::<[u32; 3]>();
                }
                places.push(at);
            }
            None => {
                let held = words.capacity();
                words.insert(word.into(), vec![at]);
                bytes +=
                    word.len() + size_of::<[u32; 3]>() + (words.capacity() - held) * SPELLED_ENTRY;
            }
        }
        if bytes > room {
            over = true;
            words = std::collections::HashMap::new();
        }
    });
    if over {
        return None;
    }
    words.shrink_to_fit();
    let mut bytes = text.len() + size_of_val(breaks) + words.capacity() * SPELLED_ENTRY;
    for (word, places) in &mut words {
        places.shrink_to_fit();
        bytes += word.len() + places.capacity() * size_of::<[u32; 3]>();
    }
    (bytes <= room).then(|| Spelled {
        text: text.into(),
        breaks: breaks.into(),
        words,
        bytes,
    })
}

/// `held` gets, for a mailbox, the asked words each mail holds, and those of them in its
/// subject or sender (bits by word id, mails numbered as `by_mail` numbers them: the first
/// mail is 1, as `heads[0]`).
fn count_words(
    text: &str,
    breaks: &[usize],
    heads: &[MailHead<'_>],
    query: &CompiledQuery<'_>,
    cap: usize,
    held: &mut Vec<Held>,
) -> (Vec<usize>, Option<Vec<FoundWord>>) {
    count_words_from(text, breaks, heads, query, cap, held, &SPELLED)
}

/// As `count_words`, with `kept` keeping long texts.
fn count_words_from(
    text: &str,
    breaks: &[usize],
    heads: &[MailHead<'_>],
    query: &CompiledQuery<'_>,
    cap: usize,
    held: &mut Vec<Held>,
    kept: &Kept,
) -> (Vec<usize>, Option<Vec<FoundWord>>) {
    let mut counts = vec![0; query.ids.len()];
    // One word needs no frequencies, but a mailbox still needs to know where it stands.
    if query.ids.len() <= usize::from(breaks.is_empty())
        || !query.terms.iter().any(|term| term.standalone)
    {
        return (counts, None);
    }
    if !breaks.is_empty() {
        *held = vec![Held::default(); breaks.len() + 1];
    }
    let mut mail = 0;
    // A month asked with its year is written as one when the year follows the month's
    // name closely ("Oktober 2024", "Mar. 2024"): for each such time, the bits of its month
    // word and year, and where its month word last ended.
    let pairs: Vec<(usize, u32, u32)> = query
        .times
        .iter()
        .enumerate()
        .filter(|(_, (_, time))| time.year.is_some() && time.month.is_some())
        .map(|(t, (bits, time))| {
            let year = time.words.iter().fold(0u32, |mask, word| {
                if word.bytes().all(|b| b.is_ascii_digit()) {
                    query
                        .ids
                        .get(word.as_str())
                        .map_or(mask, |&id| mask | 1u32.checked_shl(id as u32).unwrap_or(0))
                } else {
                    mask
                }
            });
            (t, bits & !year, *bits & year)
        })
        .collect();
    let mut month_ends: Vec<Option<(usize, usize)>> = vec![None; pairs.len()];
    let mut found = (query.integers.is_empty()
        && query.ids.len() <= u8::MAX as usize
        && u32::try_from(text.len()).is_ok())
    .then(Vec::new);
    let mut each = |word: &str, pos: u32, span: Range<usize>| {
        if let Some(id) = query.word_id(word) {
            counts[id] += 1;
            if !held.is_empty() && query.terms[id].standalone {
                while breaks.get(mail).is_some_and(|&b| b <= span.start) {
                    mail += 1;
                }
                let bit = 1u32.checked_shl(id as u32).unwrap_or(0);
                held[mail].text |= bit;
                for ((t, month, year), end) in pairs.iter().zip(&mut month_ends) {
                    if bit & month != 0 {
                        *end = Some((mail, span.end));
                    } else if bit & year != 0
                        && end.is_some_and(|(m, e)| {
                            m == mail && span.start >= e && span.start - e <= 12
                        })
                    {
                        held[mail].units |= 1u32.checked_shl(*t as u32).unwrap_or(0);
                    }
                }
                if let Some(head) = mail.checked_sub(1).and_then(|m| heads.get(m)) {
                    if head.subject.contains(&span.start) || head.from.contains(&span.start) {
                        held[mail].head |= bit;
                    }
                    // The sender's name, not a role address such as "invoice@…".
                    let name_end = text
                        .get(head.from.clone())
                        .and_then(|from| from.find('<'))
                        .filter(|&at| at > 0)
                        .map_or(head.from.end, |at| head.from.start + at);
                    if (head.from.start..name_end).contains(&span.start) {
                        held[mail].sender |= bit;
                    }
                }
            }
            if let Some(words) = &mut found {
                if words.len() == cap {
                    found = None;
                } else {
                    words.push(FoundWord {
                        id: id as u8,
                        pos,
                        start: span.start as u32,
                        end: span.end as u32,
                    });
                }
            }
        }
    };
    if let Some(spelled) = (text.len() >= kept.from)
        .then(|| kept.spelled(text, breaks))
        .flatten()
    {
        // Only the asked words matter here: their places, in text order.
        let mut places: Vec<([u32; 3], &str)> = query
            .ids
            .keys()
            .filter_map(|word| spelled.words.get_key_value(*word))
            .flat_map(|(word, at)| {
                at.iter()
                    .map(move |&[pos, start, end]| ([start, pos, end], &**word))
            })
            .collect();
        if !crate::plant("citations-spelled-unsorted") {
            places.sort_unstable();
        }
        for ([start, pos, end], word) in places {
            each(word, pos, start as usize..end as usize);
        }
    } else {
        jsr_tokenize::for_each_spanned_between(text, breaks, each);
    }
    // A mail written on an asked day holds the words naming it.
    if !held.is_empty() && !crate::plant("mail-day-not-a-word") {
        for (m, head) in heads.iter().enumerate() {
            let Some(day) = head.date else { continue };
            for (t, (bits, time)) in query.times.iter().enumerate() {
                if time.holds(day) {
                    held[m + 1].dated |= bits;
                    held[m + 1].units |= 1u32.checked_shl(t as u32).unwrap_or(0);
                }
            }
        }
        // A month or year asked alone is held as written as well; a mail writing
        // "gestern" is not of yesterday.
        for (t, (bits, time)) in query.times.iter().enumerate() {
            if time.days.is_none() && (time.year.is_none() || time.month.is_none()) {
                for h in held.iter_mut().filter(|h| h.text & bits != 0) {
                    h.units |= 1u32.checked_shl(t as u32).unwrap_or(0);
                }
            }
        }
    }
    (counts, found)
}

/// The asked words a mail holds: in its text, in its subject or sender, and by its day.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Held {
    text: u32,
    head: u32,
    /// The asked words its sender holds.
    sender: u32,
    dated: u32,
    /// The asked times held as times (bits by time): by the mail's day, or written as one.
    units: u32,
}

impl Held {
    fn all(self) -> u32 {
        self.text | self.dated
    }
}

/// Standalone terms and phrase terms share the query tokenizer and the selected
/// words used in ranking. Phrase terms alone only cite complete occurrences.
/// For a mailbox the third part is its best mails, best first (`mail_order`).
fn lexical<'a>(
    text: &'a str,
    breaks: &[usize],
    heads: &[MailHead<'_>],
    query: &CompiledQuery<'_>,
    first: Line<'a>,
) -> (Vec<Anchor<'a>>, Vec<Anchor<'a>>, Vec<usize>) {
    let ids = &query.ids;
    if ids.is_empty() && query.integers.is_empty() {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let mut matched = vec![0; query.phrases.len()];
    // Only standalone words use frequency to choose citations. Phrase
    // spans are selected by position, so a phrase-only query needs one pass.
    let mut held = Vec::new();
    let (counts, found) = count_words(text, breaks, heads, query, RETAINED_MATCHES, &mut held);
    let weights: Vec<_> = query
        .terms
        .iter()
        .zip(counts)
        .enumerate()
        .map(|(id, (term, count))| {
            // In a mailbox a little word ("der", "von") lifts no line over the asked mail's.
            let little = !breaks.is_empty()
                && query.little >> id & 1 == 1
                && !crate::plant("mail-little-words-lift-lines");
            (
                if little {
                    0.0
                } else {
                    term.weight / (count.max(1) as f64).sqrt()
                },
                term.mixed || (term.long && count <= 3),
            )
        })
        .collect();
    let favoured = if crate::plant("mail-chosen-from-kept-anchors") {
        Vec::new()
    } else {
        mail_order(&held, heads, &weights, query)
    };

    let mut line = first;
    let mut anchors = Candidates {
        favoured: favoured
            .iter()
            .map(|&m| {
                m.checked_sub(1).map_or(0, |b| breaks[b])
                    ..breaks.get(m).copied().unwrap_or(usize::MAX)
            })
            .collect(),
        ..Candidates::default()
    };
    anchors.favoured.sort_by_key(|r| r.start);
    let mut cluster: Option<Anchor<'a>> = None;
    let mut integer_cluster: Option<Anchor<'a>> = None;
    let mut recent: VecDeque<(u32, Span<'a>)> = VecDeque::new();
    let mut consider = |id: Option<usize>, number: Option<u64>, pos: u32, span: Range<usize>| {
        let standalone = number.filter(|_| standalone_integer(text, span.clone()));
        let integer =
            standalone.is_some_and(|n| query.integers.iter().any(|range| range.contains(&n)));
        // "412" and "80" of "3.412,80" belong to a larger sum.
        let fractional_or_negative = number.is_some() && standalone.is_none()
            || id.is_some_and(|id| query.terms[id].literal)
                && inside_sum(text, span.clone())
                && !crate::plant("citations-numbers-inside-numbers");
        if id.is_none() && !integer {
            return;
        }
        while span.start >= line.next {
            let Some(next) = line.after(text) else {
                return;
            };
            line = next;
        }
        let within = span.start - line.start..span.end - line.start;
        let span = Span {
            line,
            bytes: within,
        };
        if integer {
            if let Some(anchor) = &mut integer_cluster
                && anchor.span.nearby(&span)
            {
                anchor.span.bytes.end = anchor.span.bytes.end.max(span.bytes.end);
                if anchor.parts.len() < 8 {
                    anchor.parts.push(span.bytes.clone());
                }
            } else {
                let next = Anchor {
                    span: span.clone(),
                    seed: span.bytes.clone(),
                    parts: Vec::new(),
                    strength: 0.0,
                    kind: Match::IntegerRange,
                    words: 0,
                    distinctive: true,
                };
                if let Some(anchor) = integer_cluster.replace(next) {
                    anchors.keep(anchor);
                }
            }
        }
        let Some(id) = id else {
            return;
        };
        let term = &query.terms[id];
        let (weight, distinctive) = weights[id];
        if term.standalone && !fractional_or_negative {
            let kind = if term.literal && query.integers.is_empty() {
                Match::Literal
            } else {
                Match::Word
            };
            let bit = 1u32 << id;
            if let Some(anchor) = &mut cluster
                && anchor.span.nearby(&span)
            {
                anchor.span.bytes.end = anchor.span.bytes.end.max(span.bytes.end);
                if anchor.words & bit == 0 {
                    let stronger = kind > anchor.kind || distinctive && !anchor.distinctive;
                    if stronger {
                        anchor
                            .parts
                            .push(std::mem::replace(&mut anchor.seed, span.bytes.clone()));
                    } else {
                        anchor.parts.push(span.bytes.clone());
                    }
                    anchor.strength += weight;
                    anchor.words |= bit;
                    anchor.distinctive |= distinctive;
                    anchor.kind = anchor.kind.max(kind);
                }
            } else {
                if let Some(anchor) = cluster.take() {
                    anchors.keep(anchor);
                }
                cluster = Some(Anchor {
                    span: span.clone(),
                    seed: span.bytes.clone(),
                    parts: Vec::new(),
                    strength: weight,
                    kind,
                    words: bit,
                    distinctive,
                });
            }
        }
        if query.max_phrase == 0 {
            return;
        }
        if recent
            .back()
            .is_some_and(|(prev, _)| prev.checked_add(1) != Some(pos))
        {
            recent.clear();
            matched.fill(0);
        }
        if recent.len() == query.max_phrase {
            recent.pop_front();
        }
        recent.push_back((pos, span));
        for (phrase, matched) in query.phrases.iter().zip(&mut matched) {
            if phrase.push(matched, id) {
                phrase_spans(&mut anchors, &recent, phrase.ids.len());
            }
        }
    };
    if let Some(found) = found {
        for hit in found {
            consider(
                Some(usize::from(hit.id)),
                None,
                hit.pos,
                hit.start as usize..hit.end as usize,
            );
        }
    } else {
        jsr_tokenize::for_each_spanned_between(text, breaks, |word, pos, span| {
            let id = query.word_id(word);
            let number = if query.integers.is_empty() {
                None
            } else {
                word.parse::<u64>().ok()
            };
            consider(id, number, pos, span);
        });
    }
    for anchor in [cluster, integer_cluster].into_iter().flatten() {
        anchors.keep(anchor);
    }
    // "mail von gestern": the best mail may hold the question only by its day; its
    // subject line is cited then, as no word of it is.
    if let Some(&m) = favoured.first()
        && !crate::plant("mail-day-only-uncited")
    {
        let start = m.checked_sub(1).map_or(0, |b| breaks[b]);
        let unanchored = anchors
            .favoured
            .iter()
            .position(|r| r.start == start)
            .is_some_and(|i| anchors.kept.get(&i).is_none_or(Vec::is_empty));
        let number = 1 + text
            .get(..start)
            .map_or(0, |before| before.matches('\n').count());
        if unanchored && let Some(line) = Line::at(text, start, number) {
            let words = held.get(m).map_or(0, |h| h.dated);
            let bytes = 0..line.text.len();
            anchors.keep(Anchor {
                span: Span {
                    line,
                    bytes: bytes.clone(),
                },
                seed: bytes,
                parts: Vec::new(),
                strength: rarity_of(&weights, words),
                kind: Match::Word,
                words,
                distinctive: true,
            });
        }
    }
    let (primary, secondary) = anchors.ranked();
    (primary, secondary, favoured)
}

/// A mailbox's best mails for a question, chosen as its row's mail is (`mail_order`).
pub(crate) struct Matching {
    /// Each mail's place among the heads (from 0) and how many asked words it holds.
    pub best: Vec<(usize, u32)>,
    /// How many mails hold every asked word, and how many hold any.
    pub all: usize,
    pub any: usize,
    /// How many different words were asked.
    pub words: u32,
}

pub(crate) fn matching_mails(
    text: &str,
    breaks: &[usize],
    heads: &[MailHead<'_>],
    query: &CompiledQuery<'_>,
) -> Matching {
    let mut held = Vec::new();
    let (counts, _) = count_words(text, breaks, heads, query, 0, &mut held);
    let weights: Vec<_> = query
        .terms
        .iter()
        .zip(counts)
        .map(|(term, count)| (term.weight / (count.max(1) as f64).sqrt(), false))
        .collect();
    let asked = query
        .terms
        .iter()
        .enumerate()
        .filter(|(_, term)| term.standalone)
        .fold(0u32, |bits, (id, _)| {
            bits | 1u32.checked_shl(id as u32).unwrap_or(0)
        });
    // Only mails: not text before the first, nor attachments' recognised text after the last.
    for (m, h) in held.iter_mut().enumerate() {
        if m == 0 || m > heads.len() {
            *h = Held::default();
        }
    }
    Matching {
        best: mail_order(&held, heads, &weights, query)
            .into_iter()
            .map(|m| (m - 1, held[m].all().count_ones()))
            .collect(),
        all: held
            .iter()
            .filter(|h| h.all() != 0 && h.all() & asked == asked)
            .count(),
        any: held.iter().filter(|h| h.all() != 0).count(),
        words: asked.count_ones(),
    }
}

/// A mailbox's best mails over its whole text, best first: those holding the most different
/// asked words (by its text or its day), then the most of them in its sender (whom a mail
/// is remembered by: "mail von oma gisela"), then in subject or sender, then
/// the most asked times held as times (by its day, or a month written with its year), then
/// the most in its text, then the rarer ones, then the newest (by its day, then by place, as
/// mail programs add new mail at the end). Words standing together in one mail decide, not
/// how early it stands; a word written keeps its worth over a day that names it.
///
/// Little words and words naming a mail count for nothing while a telling word is asked
/// (`WordRole`); a
/// question asking for the newest puts the newest first among mails holding as many words.
fn mail_order(
    held: &[Held],
    heads: &[MailHead<'_>],
    weights: &[(f64, bool)],
    query: &CompiledQuery<'_>,
) -> Vec<usize> {
    let told = !query.little;
    let rarity = |bits: u32| rarity_of(weights, bits);
    let day = |m: usize| m.checked_sub(1).and_then(|m| heads.get(m)?.date);
    let mut mails: Vec<_> = held
        .iter()
        .enumerate()
        .filter(|(_, h)| h.all() & told != 0)
        .map(|(m, &h)| {
            (
                m,
                (h.all() & told).count_ones(),
                if crate::plant("mail-sender-as-subject") {
                    0
                } else {
                    (h.sender & told).count_ones()
                },
                (h.head & told).count_ones(),
                h.units.count_ones(),
                (h.text & told).count_ones(),
                rarity(h.all() & told),
                day(m),
            )
        })
        .collect();
    let newest = query.newest && !crate::plant("mail-newest-asked-ignored");
    mails.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then(if newest {
                b.7.cmp(&a.7)
            } else {
                std::cmp::Ordering::Equal
            })
            .then(b.2.cmp(&a.2))
            .then(b.3.cmp(&a.3))
            .then(b.4.cmp(&a.4))
            .then(b.5.cmp(&a.5))
            .then(b.6.total_cmp(&a.6))
            .then(b.7.cmp(&a.7))
            .then(b.0.cmp(&a.0))
    });
    mails.truncate(FAVOURED_MAILS);
    mails.into_iter().map(|(m, ..)| m).collect()
}

/// The summed weight of the asked words in `bits`.
fn rarity_of(weights: &[(f64, bool)], bits: u32) -> f64 {
    weights
        .iter()
        .enumerate()
        .filter(|(id, _)| {
            1u32.checked_shl(*id as u32)
                .is_some_and(|bit| bits & bit != 0)
        })
        .map(|(_, (weight, _))| weight)
        .sum()
}

/// Order a mailbox's anchors by mail: the best mails over the whole text (`favoured`, from
/// `mail_order`) first, then the mail holding the most different query words among the
/// kept anchors (then the strongest); the first mail with up to two of its anchors, then one
/// anchor of each other mail in that order, then the rest. Returns the rank of every mail
/// with an anchor.
fn by_mail<'a>(
    anchors: Vec<Anchor<'a>>,
    breaks: &[usize],
    favoured: &[usize],
) -> (Vec<Anchor<'a>>, BTreeMap<usize, usize>) {
    let mail = |a: &Anchor<'_>| breaks.partition_point(|&b| b <= a.span.line.start);
    let mut mails: BTreeMap<usize, (u32, f64, usize)> = BTreeMap::new();
    for (i, a) in anchors.iter().enumerate() {
        let entry = mails.entry(mail(a)).or_insert((0, 0.0, i));
        entry.0 |= a.words;
        entry.1 += a.strength;
    }
    let mut order: Vec<_> = mails.into_iter().collect();
    let place = |m: &usize| favoured.iter().position(|f| f == m).unwrap_or(usize::MAX);
    order.sort_by(|(m, a), (n, b)| {
        place(m).cmp(&place(n)).then(
            b.0.count_ones()
                .cmp(&a.0.count_ones())
                .then(b.1.total_cmp(&a.1))
                .then(a.2.cmp(&b.2)),
        )
    });
    let ranks: BTreeMap<usize, usize> = order
        .iter()
        .enumerate()
        .map(|(rank, (m, _))| (*m, rank))
        .collect();
    let mut seen: BTreeMap<usize, usize> = BTreeMap::new();
    let mut keyed: Vec<_> = anchors
        .into_iter()
        .map(|a| {
            let m = mail(&a);
            let rank = ranks[&m];
            let k = seen.entry(m).or_default();
            *k += 1;
            let round = if rank == 0 {
                k.saturating_sub(2)
            } else {
                *k - 1
            };
            ((round, rank), a)
        })
        .collect();
    keyed.sort_by_key(|(key, _)| *key);
    (keyed.into_iter().map(|(_, a)| a).collect(), ranks)
}

fn passage_spans<'a>(
    text: &'a str,
    first: Line<'a>,
    passage: Range<usize>,
) -> impl Iterator<Item = Span<'a>> {
    std::iter::successors(Some(first), move |line| line.after(text))
        .skip_while(move |line| line.next <= passage.start)
        .take_while(move |line| line.start < passage.end)
        .filter_map(move |line| {
            let start = passage
                .start
                .saturating_sub(line.start)
                .min(line.text.len());
            let end = passage.end.saturating_sub(line.start).min(line.text.len());
            let raw = &line.text[start..end];
            let without_indent = raw.trim_start();
            let content = without_indent.trim_end();
            if content.is_empty() {
                return None;
            }
            let start = start + raw.len() - without_indent.len();
            Some(Span {
                line,
                bytes: start..start + content.len(),
            })
        })
}

struct Selection<'a> {
    remaining: usize,
    spans: Vec<Span<'a>>,
    bounded_headings: Vec<usize>,
    /// For a mailbox: the starts of its mails and their order, best first (`by_mail`).
    mails: Option<(Vec<usize>, BTreeMap<usize, usize>)>,
}

impl<'a> Selection<'a> {
    fn add(&mut self, mut span: Span<'a>, clip: bool) -> bool {
        let mut released = 0;
        let mut same_range = Vec::new();
        for (i, old) in self.spans.iter().enumerate() {
            if old.line.number != span.line.number
                || old.bytes.end < span.bytes.start
                || old.bytes.start > span.bytes.end
            {
                continue;
            }
            if old.bytes.start <= span.bytes.start && old.bytes.end >= span.bytes.end {
                return true;
            }
            span.bytes.start = span.bytes.start.min(old.bytes.start);
            span.bytes.end = span.bytes.end.max(old.bytes.end);
            released += old.size();
            same_range.push(i);
        }

        if span.bytes.len() <= self.remaining + released && span.size() <= self.remaining + released
        {
            for i in same_range.into_iter().rev() {
                self.spans.remove(i);
            }
            self.remaining = self.remaining + released - span.size();
            self.spans.push(span);
            return true;
        }
        if !clip || released != 0 {
            return false;
        }
        // A passage can be too large even without context.
        let minimum = span.bytes.start
            + span.line.text[span.bytes.clone()]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        let smallest = Span {
            line: span.line,
            bytes: span.bytes.start..minimum,
        };
        if smallest.size() <= self.remaining {
            let best = grow(smallest, span.bytes, self.remaining);
            self.remaining -= best.size();
            self.spans.push(best);
            return true;
        }
        false
    }

    fn seed(&mut self, anchor: &Anchor<'a>) {
        self.add(
            Span {
                line: anchor.span.line,
                bytes: anchor.seed.clone(),
            },
            false,
        );
    }

    fn anchor(&mut self, anchor: &Anchor<'a>) {
        if !self.add(anchor.span.clone(), false) {
            for bytes in &anchor.parts {
                self.add(
                    Span {
                        line: anchor.span.line,
                        bytes: bytes.clone(),
                    },
                    false,
                );
            }
        }
    }

    fn passage(&mut self, parts: &mut impl Iterator<Item = Span<'a>>) {
        while self.remaining >= MIN_TEXT_ENTRY_BYTES {
            let Some(span) = parts.next() else { break };
            self.add(span, true);
        }
    }

    /// The line holding the largest of the asked kind, unless a cited line
    /// already holds as large a one: the total of a receipt, not an item; the
    /// day a passport runs out, not the day it was made.
    fn answer(&mut self, text: &'a str, first: Line<'a>, value: fn(&str) -> Option<u64>) {
        let mut best: Option<(u64, Line<'a>)> = None;
        let mut line = Some(first);
        while let Some(at) = line {
            if let Some(v) = value(at.text)
                && best.is_none_or(|(b, _)| v > b)
            {
                best = Some((v, at));
            }
            line = at.after(text);
        }
        let Some((most, line)) = best else { return };
        if self
            .spans
            .iter()
            .any(|span| value(span.line.text).is_some_and(|v| v >= most))
        {
            return;
        }
        self.add(
            Span {
                line,
                bytes: 0..line.text.len(),
            },
            false,
        );
    }

    fn complete_lines(&mut self) {
        let mut i = 0;
        while i < self.spans.len() {
            let span = &self.spans[i];
            let line = span.line;
            if !span.whole() && line.text.len() <= MAX_HIT_BYTES {
                let on_line = |span: &Span<'_>| span.line.number == line.number;
                let whole = Span {
                    line,
                    bytes: 0..line.text.len(),
                };
                let before: usize = self.spans[i..]
                    .iter()
                    .filter(|span| on_line(span))
                    .map(Span::size)
                    .sum();
                let after = whole.size();
                if after <= self.remaining + before {
                    self.remaining = self.remaining + before - after;
                    let mut rest = self.spans.split_off(i + 1);
                    rest.retain(|span| !on_line(span));
                    self.spans[i] = whole;
                    self.spans.append(&mut rest);
                }
            }
            i += 1;
        }
    }

    fn headings(&mut self, text: &'a str, ctx: HeadingContext<'_>, compact: bool) {
        if crate::plant("citation-omits-heading-context")
            || self.spans.is_empty()
            || ctx.marks.is_empty()
        {
            return;
        }
        let mut primary_starts: Vec<usize> = self.spans.iter().map(|s| s.line.start).collect();
        primary_starts.sort_unstable();
        primary_starts.dedup();

        let mut h1_offsets = Vec::new();
        let mut h2_offsets = Vec::new();
        for m in ctx.marks {
            match m.kind {
                jsr_record::MarkKind::Heading(1) if ctx.container => h1_offsets.push(m.offset),
                jsr_record::MarkKind::Heading(2) => h2_offsets.push(m.offset),
                _ => {}
            }
        }
        if h1_offsets.is_empty() && h2_offsets.is_empty() {
            return;
        }

        let mut wanted: Vec<usize> = Vec::new();
        for &span_start in &primary_starts {
            let h1 = if ctx.container {
                let pos = h1_offsets.partition_point(|&off| off <= span_start);
                pos.checked_sub(1).and_then(|i| h1_offsets.get(i).copied())
            } else {
                None
            };
            let h2 = {
                let pos = h2_offsets.partition_point(|&off| off < span_start);
                pos.checked_sub(1)
                    .and_then(|i| h2_offsets.get(i).copied())
                    .filter(|&off| h1.is_none_or(|h1_off| off > h1_off))
            };
            if let Some(off) = h1
                && !wanted.contains(&off)
            {
                wanted.push(off);
            }
            if let Some(off) = h2
                && !wanted.contains(&off)
            {
                wanted.push(off);
            }
        }
        if wanted.is_empty() {
            return;
        }

        let mut unique_starts: Vec<usize> = Vec::with_capacity(wanted.len());
        for off in wanted {
            let clamped = off.min(text.len());
            let line_start = text
                .get(..clamped)
                .and_then(|s| s.rfind('\n'))
                .map_or(0, |at| at + 1);
            if !unique_starts.contains(&line_start) {
                unique_starts.push(line_start);
            }
        }

        let mut sorted_starts = unique_starts.clone();
        sorted_starts.sort_unstable();
        let mut line_nums: Vec<(usize, usize)> = Vec::with_capacity(sorted_starts.len());
        let mut scan_pos = 0usize;
        let mut cur_line = 1usize;
        let bytes = text.as_bytes();
        for start in sorted_starts {
            if let Some(slice) = bytes.get(scan_pos..start) {
                cur_line += slice.iter().filter(|&&b| b == b'\n').count();
                scan_pos = start;
            }
            line_nums.push((start, cur_line));
        }

        let headings: Vec<_> = unique_starts
            .into_iter()
            .filter_map(|start| {
                let i = line_nums.binary_search_by_key(&start, |&(s, _)| s).ok()?;
                let number = line_nums[i].1;
                let line = Line::at(text, start, number)?;
                (!line.text.is_empty() && !self.spans.iter().any(|old| old.line.number == number))
                    .then_some(line)
            })
            .collect();
        let bound = compact && self.spans.iter().any(|span| !span.whole());
        let mut allowance = (self.remaining / 2).min(MAX_TOTAL_HEADING_BYTES_WITH_CLIPS);
        let mut headings_left = headings.len();
        for line in headings {
            let reserved = if bound {
                self.remaining - (allowance / headings_left).min(MAX_HEADING_BYTES_WITH_CLIPS)
            } else {
                0
            };
            self.remaining -= reserved;
            let before = self.remaining;
            if self.add(
                Span {
                    line,
                    bytes: 0..line.text.len(),
                },
                true,
            ) && bound
            {
                self.bounded_headings.push(line.number);
            }
            if bound {
                allowance -= before - self.remaining;
            }
            self.remaining += reserved;
            headings_left -= 1;
        }
    }

    fn context(&mut self, text: &'a str, matches: usize, breaks: &[usize]) {
        for i in 0..matches {
            let line = self.spans[i].line;
            let mut neighbors = vec![line.before(text), line.after(text)];
            // A line of a few words ("Rechnung", "Lebenslauf") says little more than the asked
            // words: what follows it in the paper comes along, its next two lines that hold
            // something, past blank ones.
            if line.text.split_whitespace().count() <= SHORT_LINE_WORDS
                && !crate::plant("short-line-alone")
            {
                neighbors.pop();
                let mut next = line.after(text);
                let mut found = 0;
                for _ in 0..FOLLOWING_LOOK {
                    let Some(n) = next else { break };
                    if !n.text.trim().is_empty() {
                        neighbors.push(Some(n));
                        found += 1;
                        if found == FOLLOWING_LINES {
                            break;
                        }
                    }
                    next = n.after(text);
                }
            }
            for neighbor in neighbors.into_iter().flatten() {
                // A neighbouring line of another mail is no context for this one.
                let (from, to) = (
                    line.start.min(neighbor.start),
                    line.start.max(neighbor.start),
                );
                if self
                    .spans
                    .iter()
                    .any(|old| old.line.number == neighbor.number)
                    || breaks.iter().any(|&b| from < b && b <= to)
                {
                    continue;
                }
                let whole = Span {
                    line: neighbor,
                    bytes: 0..neighbor.text.len(),
                };
                if neighbor.text.len() <= self.remaining && whole.size() <= self.remaining {
                    self.remaining -= whole.size();
                    self.spans.push(whole);
                }
            }
        }
    }

    fn grow_clips(&mut self) {
        let can_grow =
            |span: &Span<'_>| !span.whole() && !self.bounded_headings.contains(&span.line.number);
        let mut clips = self.spans.iter().filter(|span| can_grow(span)).count();
        if clips == 0 {
            return;
        }
        self.spans
            .sort_unstable_by_key(|span| (span.line.number, span.bytes.start));
        for i in 0..self.spans.len() {
            let span = &self.spans[i];
            if !can_grow(span) {
                continue;
            }
            let line = span.line;
            let left = i
                .checked_sub(1)
                .and_then(|i| self.spans.get(i))
                .filter(|p| p.line.number == line.number)
                .map_or(0, |p| p.bytes.end);
            let right = self
                .spans
                .get(i + 1)
                .filter(|p| p.line.number == line.number)
                .map_or(line.text.len(), |p| p.bytes.start);
            let before = span.size();
            let larger = grow(span.clone(), left..right, before + self.remaining / clips);
            self.remaining = self.remaining + before - larger.size();
            self.spans[i] = larger;
            clips -= 1;
        }
    }

    fn finish(mut self) -> Vec<CitedLine> {
        self.grow_clips();
        self.spans
            .sort_unstable_by_key(|span| (span.line.number, span.bytes.start));
        if let Some((breaks, ranks)) = &self.mails {
            // The best mail's lines first, each mail's lines together and in order.
            let mail = |at: usize| breaks.partition_point(|&b| b <= at);
            self.spans.sort_by_key(|span| {
                let m = mail(span.line.start);
                (ranks.get(&m).copied().unwrap_or(usize::MAX), m)
            });
        }
        self.spans.into_iter().map(Span::citation).collect()
    }
}

/// Expand around an already affordable span to the largest UTF-8 fragment that fits.
fn grow(seed: Span<'_>, bounds: Range<usize>, budget: usize) -> Span<'_> {
    let line = seed.line;
    let mut best = seed.clone();
    let mut min = 0;
    let mut max = (bounds.len().saturating_sub(seed.bytes.len())).min(budget);
    while min <= max {
        let extra = (min + max) / 2;
        let left = (seed.bytes.start - bounds.start).min(extra / 2);
        let right = (seed.bytes.end + extra - left).min(bounds.end);
        let start = seed
            .bytes
            .start
            .saturating_sub(extra - (right - seed.bytes.end))
            .max(bounds.start);
        let span = Span {
            line,
            bytes: line.text.ceil_char_boundary(start)..line.text.floor_char_boundary(right),
        };
        if span.size() <= budget {
            best = span;
            min = extra + 1;
        } else if extra > 0 {
            max = extra - 1;
        } else {
            break;
        }
    }
    best
}

#[derive(Clone, Copy)]
pub struct HeadingContext<'a> {
    pub marks: &'a [jsr_record::Mark],
    pub container: bool,
}

#[cfg(test)]
fn select(
    text: &str,
    query: Option<&CompiledQuery<'_>>,
    passage: Option<Range<usize>>,
    budget: usize,
) -> Vec<CitedLine> {
    select_with_headings(text, &[], query, passage, budget, None)
}

/// `breaks` are the byte offsets where a mailbox's messages begin and end: no phrase
/// and no cluster of words is cited across one.
#[cfg(test)]
pub fn select_with_headings(
    text: &str,
    breaks: &[usize],
    query: Option<&CompiledQuery<'_>>,
    passage: Option<Range<usize>>,
    budget: usize,
    headings: Option<HeadingContext<'_>>,
) -> Vec<CitedLine> {
    select_in_mailbox(text, breaks, &[], query, passage, budget, headings)
}

/// A mail's subject and sender in the served text and the day it was sent, for each mail
/// of a mailbox in order (`messages::mailbox`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MailHead<'a> {
    pub subject: Range<usize>,
    pub from: Range<usize>,
    /// `YYYY-MM-DD`
    pub date: Option<&'a str>,
}

/// As `select_with_headings`, where `heads` name the subject, sender and day of each mail
/// between the `breaks`, to choose the mail a mailbox is cited by (`mail_order`).
pub fn select_in_mailbox(
    text: &str,
    breaks: &[usize],
    heads: &[MailHead<'_>],
    query: Option<&CompiledQuery<'_>>,
    passage: Option<Range<usize>>,
    budget: usize,
    headings: Option<HeadingContext<'_>>,
) -> Vec<CitedLine> {
    let Some(first) = Line::at(text, 0, 1) else {
        return Vec::new();
    };
    let (primary, secondary, favoured) = query.map_or_else(
        || (Vec::new(), Vec::new(), Vec::new()),
        |query| lexical(text, breaks, heads, query, first),
    );
    // In a mail read on its own, words its attachment holds as well as its own text are cited
    // from the attachment first: the row names the mail already, the attachment tells where.
    let mut primary = primary;
    if breaks.is_empty()
        && let Some(ctx) = &headings
        && ctx.container
        && !crate::plant("attachment-cited-last")
    {
        let starts: Vec<usize> = ctx
            .marks
            .iter()
            .filter(|m| matches!(m.kind, jsr_record::MarkKind::Heading(_)) && m.offset > 0)
            .map(|m| m.offset)
            .collect();
        let inside = |a: &Anchor<'_>| {
            let at = a.span.line.start;
            starts.first().is_some_and(|&h| h <= at) && !starts.contains(&at)
        };
        primary.sort_by(|a, b| {
            b.kind
                .cmp(&a.kind)
                .then_with(|| b.strength.total_cmp(&a.strength))
                .then_with(|| inside(b).cmp(&inside(a)))
        });
    }
    let (primary, mails) = if breaks.is_empty() || crate::plant("mail-citations-in-file-order") {
        (primary, None)
    } else {
        let (primary, ranks) = by_mail(primary, breaks, &favoured);
        (primary, Some((breaks.to_vec(), ranks)))
    };
    let compact = !crate::plant("citations-unbounded-lines");
    let limit = |cap| if compact { cap } else { usize::MAX };
    let mut selection = Selection {
        remaining: budget.min(limit(MAX_CITATION_BYTES)),
        spans: Vec::new(),
        bounded_headings: Vec::new(),
        mails,
    };
    let minimum = primary
        .iter()
        .chain(&secondary)
        .filter(|a| a.kind == Match::Word)
        .map(|a| a.strength)
        .fold(0.0, f64::max)
        / 4.0;
    let meaning = passage.clone();
    let mut passage = passage.map(|range| passage_spans(text, first, range));
    let strong = |a: &Anchor<'_>| a.kind != Match::Word || a.distinctive;
    let has_passage = passage.is_some();
    let has_strong = primary.iter().any(strong);
    if !has_strong && let Some(parts) = &mut passage {
        selection.passage(parts);
    }
    let eligible = |a: &Anchor<'_>| {
        a.kind != Match::Word
            || (a.strength >= minimum && (!has_passage || strong(a) || a.words.count_ones() >= 2))
    };
    let priority = |a: &Anchor<'_>| eligible(a) && (!has_strong || strong(a));
    let preferred = primary
        .iter()
        .filter(|a| priority(a))
        .take(limit(MAX_PREFERRED_LINES));
    // Every preferred source line gets a try at an actual matched token
    // before a broad span on any line can take up the remaining budget.
    for a in preferred.clone() {
        selection.seed(a);
    }
    for a in preferred {
        selection.anchor(a);
    }
    if let Some(mut parts) = passage {
        selection.passage(&mut parts);
    }
    selection.complete_lines();
    let primary_matches = selection.spans.len();
    // "wann läuft mein reisepass ab": the line "Gültig bis 02.09.2027" holds
    // none of the words, but the day asked for.
    if let Some(value) = query.and_then(|query| query.answer)
        && breaks.is_empty()
        && text.len() <= ANSWER_TEXT_BYTES
        && !crate::plant("citations-answer-line-left-out")
    {
        selection.answer(text, first, value);
    }
    if let Some(ctx) = headings {
        selection.headings(text, ctx, compact);
    }
    selection.context(
        text,
        primary_matches.min(limit(MAX_CONTEXT_ANCHORS)),
        breaks,
    );
    for a in secondary
        .iter()
        .filter(|a| priority(a))
        .take(limit(MAX_SECONDARY_LINES))
    {
        selection.seed(a);
        selection.anchor(a);
    }
    if !crate::plant("citations-incidental-starves-fragment") {
        selection.grow_clips();
    }
    // Common incidental words can provide whole lines when there's space.
    // Fragments are reserved for the preferred evidence and its repetitions.
    let reserved = selection
        .remaining
        .saturating_sub(limit(MAX_INCIDENTAL_BYTES));
    selection.remaining -= reserved;
    let mut added = 0;
    for a in primary.iter().filter(|a| eligible(a) && !priority(a)) {
        if added == limit(MAX_INCIDENTAL_LINES) || selection.remaining < MIN_TEXT_ENTRY_BYTES {
            break;
        }
        let line = a.span.line;
        if selection
            .spans
            .iter()
            .any(|span| span.line.number == line.number)
        {
            continue;
        }
        added += usize::from(selection.add(
            Span {
                line,
                bytes: 0..line.text.len(),
            },
            false,
        ));
    }
    selection.remaining += reserved;
    let mut lines = selection.finish();
    for line in &mut lines {
        let quoted = line.start..line.start + line.text.len();
        line.focus = primary
            .iter()
            .chain(&secondary)
            .filter(|a| a.span.line.number == line.line)
            .flat_map(|a| {
                std::iter::once(&a.seed)
                    .chain(&a.parts)
                    .map(|p| a.span.line.start + p.start)
            })
            .find(|at| quoted.contains(at))
            .or_else(|| {
                meaning.as_ref().and_then(|p| {
                    let start = p.start.max(quoted.start);
                    (start < p.end.min(quoted.end)).then_some(start)
                })
            });
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(words: &[&str], phrase: bool) -> CitationQuery {
        let words: Vec<_> = words.iter().map(|word| (*word).to_owned()).collect();
        CitationQuery {
            answer: None,
            loose: if phrase {
                BTreeSet::new()
            } else {
                words.iter().cloned().collect()
            },
            words: Query {
                phrases: if phrase {
                    vec![words.clone()]
                } else {
                    Vec::new()
                },
                words,
            },
            integers: Vec::new(),
            times: Vec::new(),
            mails: None,
        }
    }

    type Read = (Vec<usize>, Option<Vec<(u8, u32, u32, u32)>>, String);

    /// What `count_words_from` gives for a question in `text`, through `kept`.
    fn read_through(text: &str, breaks: &[usize], q: &CompiledQuery<'_>, kept: &Kept) -> Read {
        let mut held = Vec::new();
        let (counts, found) = count_words_from(text, breaks, &[], q, 900, &mut held, kept);
        let found = found.map(|f| f.iter().map(|w| (w.id, w.pos, w.start, w.end)).collect());
        (counts, found, format!("{held:?}"))
    }

    /// A text of about `bytes` bytes of short lines, `n` making it differ from others.
    fn long_text(n: usize, bytes: usize) -> String {
        let mut text = String::new();
        let mut line = 0;
        while text.len() < bytes {
            text.push_str(&format!(
                "Book {n} line {line}: the keeper and his lantern.\n"
            ));
            line += 1;
        }
        text
    }

    #[test]
    fn a_long_text_kept_between_questions_counts_and_places_its_words_as_read() {
        let mut text = String::new();
        let mut breaks = Vec::new();
        for mail in 0..400 {
            if mail > 0 {
                breaks.push(text.len());
            }
            text.push_str(&format!(
                "Subject: Rechnung {mail}\nCafe\u{301} line {mail}, RECHNUNG and line again; "
            ));
        }
        let question = question(&["café", "line", "rechnung"], false);
        let q = question.compile();
        let plain = read_through(&text, &breaks, &q, &Kept::new(0, usize::MAX));
        let kept = Kept::new(SPELLED_BYTES, 0);
        // Read plainly, then read in and kept, then answered from what was kept.
        for _ in 0..3 {
            assert_eq!(read_through(&text, &breaks, &q, &kept), plain);
        }
        assert_eq!(kept.lock().texts.len(), 1);
        assert_eq!(plain.0[q.ids["rechnung"]], 800);
    }

    #[test]
    fn long_texts_are_kept_only_when_asked_again_and_not_traded_while_in_use() {
        let texts: Vec<String> = (0..6).map(|n| long_text(n, 300 * 1024)).collect();
        let question = question(&["keeper", "lantern"], false);
        let q = question.compile();
        let plain: Vec<_> = texts
            .iter()
            .map(|t| read_through(t, &[], &q, &Kept::new(0, usize::MAX)))
            .collect();
        // Room for about two of the six, which one page cites on every keystroke.
        let one = read_in(&texts[0], &[], usize::MAX).unwrap().bytes;
        let kept = Kept::new(one * 5 / 2, 0);
        for (text, plain) in texts.iter().zip(&plain) {
            assert_eq!(&read_through(text, &[], &q, &kept), plain);
        }
        assert_eq!(kept.lock().reads, 0, "a text asked once is read plainly");
        let mut reads = Vec::new();
        for _ in 0..5 {
            for (text, plain) in texts.iter().zip(&plain) {
                assert_eq!(&read_through(text, &[], &q, &kept), plain);
            }
            reads.push(kept.lock().reads);
        }
        // A text that did not fit is tried once and then known to need more room.
        assert_eq!(
            reads, [6; 5],
            "texts in use are not read in again and again"
        );
        assert_eq!(kept.lock().texts.len(), 2);
    }

    #[test]
    fn kept_long_texts_stay_within_their_bytes() {
        let question = question(&["keeper", "lantern"], false);
        let q = question.compile();
        let budget = 6 << 20;
        let kept = Kept::new(budget, 0);
        let mut largest = 0;
        for n in 0..12 {
            let text = long_text(n, (300 + 150 * n) * 1024);
            let plain = read_through(&text, &[], &q, &Kept::new(0, usize::MAX));
            for _ in 0..3 {
                assert_eq!(read_through(&text, &[], &q, &kept), plain);
                let state = kept.lock();
                let used: usize = state.texts.iter().map(|(s, _)| s.bytes).sum();
                assert!(used <= budget, "{used} bytes kept, at most {budget}");
                largest = largest.max(state.texts.len());
            }
        }
        assert!(largest >= 2, "texts that fit are kept");
        // The count is near what the process holds for a text.
        let text = long_text(0, 1 << 20);
        let read = read_in(&text, &[], usize::MAX).unwrap();
        let places: usize = read.words.values().map(Vec::len).sum();
        assert!(read.bytes >= text.len() + places * 12);
        assert!(read_in(&text, &[], read.bytes - 1).is_none());
    }

    #[test]
    fn bounded_replay_preserves_source_spans_position_gaps_and_all_frequencies() {
        let question = question(&["café", "line"], false);
        let q = question.compile();
        let text = "cafe\u{301} gap line, line";
        let (counts, hits) = count_words(text, &[], &[], &q, 3, &mut Vec::new());
        assert_eq!(counts[q.ids["line"]], 2);
        let stored: Vec<_> = hits
            .unwrap()
            .into_iter()
            .map(|h| {
                (
                    usize::from(h.id),
                    h.pos,
                    &text[h.start as usize..h.end as usize],
                )
            })
            .collect();
        assert_eq!(
            stored,
            [
                (q.ids["café"], 0, "cafe\u{301}"),
                (q.ids["line"], 2, "line"),
                (q.ids["line"], 3, "line")
            ]
        );
        let (all, too_many) = count_words(text, &[], &[], &q, 2, &mut Vec::new());
        assert!(too_many.is_none());
        assert_eq!(all, counts);
        let mut ranged = question;
        ranged.integers.push(22..=25);
        assert!(
            count_words(text, &[], &[], &ranged.compile(), 3, &mut Vec::new())
                .1
                .is_none()
        );
    }

    #[test]
    fn long_phrase_separators_keep_both_matched_words() {
        let q = question(&["alpha", "omega"], true);
        for separator in ["\u{1}".repeat(1000), " ".repeat(5000)] {
            let text = format!("alpha{separator}omega\n");
            let lines = select(&text, Some(&q.compile()), None, 3600);
            for word in ["alpha", "omega"] {
                assert!(lines.iter().any(|line| line.text.contains(word)), "{word}");
            }
        }
    }

    #[test]
    fn repetitions_on_one_line_leave_room_for_other_lines() {
        let q = question(&["needle"], false);
        let text = format!(
            "first {}\nquiet\nneedle on line three\n",
            "needle ".repeat(8000)
        );
        let lines = select(&text, Some(&q.compile()), None, 3600);
        assert!(
            lines
                .iter()
                .any(|line| line.line == 3 && line.text.contains("needle"))
        );
    }

    #[test]
    fn blank_passage_lines_leave_room_for_its_text() {
        let text = format!("the opening\n{}the closing\n", "\n".repeat(5000));
        let lines = select(&text, None, Some(0..text.len()), 500);
        assert!(lines.iter().any(|line| line.text == "the opening"));
        assert!(lines.iter().any(|line| line.text == "the closing"));
    }

    #[test]
    fn a_metadata_crowded_hit_still_cites_matches() {
        let q = question(&["needle"], false);
        let lines = select(
            "before\nfound a needle\nafter\n",
            Some(&q.compile()),
            None,
            budget(MAX_HIT_BYTES + 1, MAX_HIT_BYTES + 1),
        );
        assert!(lines.iter().any(|line| line.text.contains("needle")));
        assert!(json(&lines).len() <= 512);
    }

    #[test]
    fn a_sum_inside_a_larger_sum_is_not_the_match() {
        let text = "Hausverwaltung Kramer\nNebenkostenabrechnung 2023\n\n\n\n\
                    Kosten von 3.412,80 Euro.\nAbzüglich 3.000,00 Euro\n\
                    Es ergibt sich eine Nachzahlung von 412,80 Euro.\n";
        for phrase in [true, false] {
            let q = question(&["412", "80"], phrase);
            let lines = select(text, Some(&q.compile()), None, 3600);
            let matched = |n: usize| lines.iter().any(|l| l.line == n && l.focus.is_some());
            assert!(matched(8), "phrase {phrase}");
            assert!(!matched(6), "phrase {phrase}");
        }
    }

    #[test]
    fn integer_ranges_exclude_fractions_and_negative_numbers() {
        for query in [
            "from 10.1 to 2100",
            "between -2000 and 2100",
            "from 2000 to 2100.2",
        ] {
            assert!(integer_ranges(query).is_empty(), "{query}");
        }
        let mut q = question(&["2000", "2100"], false);
        q.integers = integer_ranges("from 2000 through 2100");
        let text = "-2000
2099.2
2080,5
2070x

valid ２０５０ code
";
        let lines = select(text, Some(&q.compile()), None, 3600);
        assert_eq!(
            lines.iter().map(|line| line.line).collect::<Vec<_>>(),
            [5, 6]
        );
    }

    #[test]
    fn span_size_matches_escaped_json_bytes() {
        let text = concat!("é \t", "\\", "\"", "\u{1}Ｘ");
        let line = Line {
            number: 35,
            start: 0,
            next: text.len(),
            text,
        };
        for bytes in [0..text.len(), 2..text.len(), 0..2] {
            let span = Span { line, bytes };
            let size = span.size();
            let cited = span.citation();
            assert_eq!(size, entry(cited.line, &cited.text, cited.offset).len() + 1);
        }
    }

    #[test]
    fn the_budget_is_the_same_at_every_commit_and_borrows_only_for_a_large_identity() {
        // A hit's size with empty citations at the shortest and longest commit number.
        assert_eq!(budget(100, 119), MAX_HIT_BYTES - 119);
        assert_eq!(budget(4080, 4099), 0);
        assert_eq!(budget(MAX_HIT_BYTES, MAX_HIT_BYTES + 19), 0);
        assert_eq!(
            budget(MAX_HIT_BYTES + 1, MAX_HIT_BYTES + 20),
            EXTRA_CITATION_BYTES - 2
        );
    }

    #[test]
    fn budget_smaller_than_escaped_cluster_keeps_an_exact_token() {
        let split = "\u{1}".repeat(150);
        for (word, range) in [("hi", None), ("105", Some("from 100 through 110"))] {
            let mut q = question(&[word], false);
            if let Some(range) = range {
                q.integers = integer_ranges(range);
            }
            let text = format!("{word}{split}{word}\n");
            for allowance in [budget(MAX_HIT_BYTES + 1, MAX_HIT_BYTES + 1), 205] {
                let lines = select(&text, Some(&q.compile()), None, allowance);
                assert!(
                    lines.iter().any(|line| line.text.contains(word)),
                    "{word}, {allowance}"
                );
            }
        }
    }

    #[test]
    fn primary_context_precedes_repeat_fragments_and_incidental_words() {
        let q = question(&["as", "41082"], false);
        let text = format!(
            "unrelated heading\nadjacent before\n{}\nadjacent after\n{}",
            "41082 ".repeat(2000),
            "as in a generic introductory sentence\n".repeat(300)
        );
        let lines = select(&text, Some(&q.compile()), None, 900);
        assert!(lines.iter().any(|line| line.text == "adjacent before"));
        assert!(lines.iter().any(|line| line.text == "adjacent after"));
        assert!(
            lines
                .iter()
                .any(|line| line.line == 3 && line.text.contains("41082"))
        );
        assert!(
            lines
                .iter()
                .skip_while(|line| line.line <= 4)
                .all(|line| line.offset.is_none())
        );
    }

    #[test]
    fn heading_context_cites_member_and_tabular_headers_within_budget() {
        use jsr_record::{Mark, MarkKind};

        // 1. Standalone CSV: cites header line 1 (Heading(2)) + matched row, without pulling line 2.
        let mut csv = String::from("id\tdepartment\tbudget\n");
        for i in 1..=20 {
            csv.push_str(&format!("{i}\tdept{i}\t{i}00\n"));
        }
        csv.push_str("99\tquantum\t77700\n");
        csv.push_str("100\tafterrow\t88800\n");
        let csv_marks = [Mark {
            offset: 0,
            kind: MarkKind::Heading(2),
        }];
        let q = question(&["quantum"], false);
        let lines = select_with_headings(
            &csv,
            &[],
            Some(&q.compile()),
            None,
            3600,
            Some(HeadingContext {
                marks: &csv_marks,
                container: false,
            }),
        );
        assert!(
            lines
                .iter()
                .any(|l| l.line == 1 && l.text == "id\tdepartment\tbudget"),
            "{}",
            json(&lines)
        );
        assert!(
            lines
                .iter()
                .any(|l| l.line == 22 && l.text.contains("quantum")),
            "{}",
            json(&lines)
        );
        // Line 2 is NOT a neighbor of the primary match on line 22 and must not be pulled in.
        assert!(!lines.iter().any(|l| l.line == 2), "{}", json(&lines));

        // 2. Container with CSV member + later TXT member:
        //    - Match in CSV cites member Heading(1) + CSV Heading(2) + matched row.
        //    - Match in later TXT cites ONLY TXT Heading(1) (NOT the earlier CSV's Heading(2)).
        let part1_name = "reports/q4.csv";
        let part1_hdr = "sku\tamount";
        let part1_rows = "A1\t10\nA2\t20\nA3\t30\nA4\t40\nZ9\tspecialcsv\nA5\t50";
        let part2_name = "notes/readme.txt";
        let part2_body = "intro line\nsecond line\nthird line\nfourth line\nspecialtxt finding";
        let text = format!("{part1_name}\n{part1_hdr}\n{part1_rows}\n{part2_name}\n{part2_body}");
        let off_h1_csv = 0;
        let off_h2_csv = part1_name.len() + 1;
        let off_h1_txt = off_h2_csv + part1_hdr.len() + 1 + part1_rows.len() + 1;
        let container_marks = [
            Mark {
                offset: off_h1_csv,
                kind: MarkKind::Heading(1),
            },
            Mark {
                offset: off_h2_csv,
                kind: MarkKind::Heading(2),
            },
            Mark {
                offset: off_h1_txt,
                kind: MarkKind::Heading(1),
            },
        ];

        let q_csv = question(&["specialcsv"], false);
        let lines_csv = select_with_headings(
            &text,
            &[],
            Some(&q_csv.compile()),
            None,
            3600,
            Some(HeadingContext {
                marks: &container_marks,
                container: true,
            }),
        );
        assert!(
            lines_csv.iter().any(|l| l.text == part1_name),
            "{}",
            json(&lines_csv)
        );
        assert!(
            lines_csv.iter().any(|l| l.text == part1_hdr),
            "{}",
            json(&lines_csv)
        );
        assert!(
            lines_csv.iter().any(|l| l.text.contains("specialcsv")),
            "{}",
            json(&lines_csv)
        );

        let q_txt = question(&["specialtxt"], false);
        let lines_txt = select_with_headings(
            &text,
            &[],
            Some(&q_txt.compile()),
            None,
            3600,
            Some(HeadingContext {
                marks: &container_marks,
                container: true,
            }),
        );
        assert!(
            lines_txt.iter().any(|l| l.text == part2_name),
            "{}",
            json(&lines_txt)
        );
        assert!(
            lines_txt.iter().any(|l| l.text.contains("specialtxt")),
            "{}",
            json(&lines_txt)
        );
        assert!(
            !lines_txt.iter().any(|l| l.text == part1_hdr),
            "stale CSV header leaked into later TXT member: {}",
            json(&lines_txt)
        );

        // 3. Abnormally long header line is clipped within the strict byte budget.
        let wide_hdr = (0..300)
            .map(|i| format!("column_{i:03}"))
            .collect::<Vec<_>>()
            .join("\t");
        let wide_csv = format!("{wide_hdr}\nrow1\nrow2\nrow3\ntargetneedle\n");
        let q_wide = question(&["targetneedle"], false);
        let allowance = 400;
        let lines_wide = select_with_headings(
            &wide_csv,
            &[],
            Some(&q_wide.compile()),
            None,
            allowance,
            Some(HeadingContext {
                marks: &csv_marks,
                container: false,
            }),
        );
        assert!(
            lines_wide
                .iter()
                .any(|l| l.line == 1 && l.offset == Some(0)),
            "{}",
            json(&lines_wide)
        );
        assert!(
            lines_wide
                .iter()
                .any(|l| l.line == 5 && l.text == "targetneedle"),
            "{}",
            json(&lines_wide)
        );
        assert!(json(&lines_wide).len() <= allowance + 2);
    }

    #[test]
    fn incidental_lines_do_not_starve_long_priority_fragment() {
        use jsr_record::{Mark, MarkKind};

        let mut text = String::new();
        let h1_off = text.len();
        text.push_str("incidents.sqlite3\n");
        let h2_off = text.len();
        text.push_str("incidents\tid\tref_code\tassignee\tnotes\n");
        for i in 1..=65 {
            text.push_str(&format!(
                "{i}\tSB-{:04}\tqueue\troutine prefix {i}\n",
                1000 + i
            ));
        }
        let padding = "x".repeat(5000);
        text.push_str(&format!(
            "99\tSB-7428\tHelena-Vance\tcritical escalation detail {padding}\n"
        ));

        let marks = vec![
            Mark {
                offset: h1_off,
                kind: MarkKind::Heading(1),
            },
            Mark {
                offset: h2_off,
                kind: MarkKind::Heading(2),
            },
        ];
        let q = question(&["sb", "7428"], false);
        let allowance = 3600;
        let lines = select_with_headings(
            &text,
            &[],
            Some(&q.compile()),
            None,
            allowance,
            Some(HeadingContext {
                marks: &marks,
                container: true,
            }),
        );
        assert!(json(&lines).len() <= allowance + 2);
        assert!(
            lines.iter().any(|l| l.text == "incidents.sqlite3"),
            "missing H1 heading: {}",
            json(&lines)
        );
        assert!(
            lines
                .iter()
                .any(|l| l.text == "incidents\tid\tref_code\tassignee\tnotes"),
            "missing H2 heading: {}",
            json(&lines)
        );
        let target = lines
            .iter()
            .find(|l| l.text.contains("SB-7428"))
            .unwrap_or_else(|| panic!("missing SB-7428 in {}", json(&lines)));
        assert!(
            target.text.contains("Helena-Vance"),
            "priority fragment was starved of adjacent field: {}",
            json(&lines)
        );
        assert!(
            target.text.contains("critical escalation detail"),
            "priority fragment was starved of note context: {}",
            json(&lines)
        );

        // A tight caller budget still leaves enough space to grow the priority row
        // before any of the five allowed incidental citations use that space.
        let tight = select_with_headings(
            &text,
            &[],
            Some(&q.compile()),
            None,
            450,
            Some(HeadingContext {
                marks: &marks,
                container: true,
            }),
        );
        assert!(json(&tight).len() <= 452);
        assert!(
            tight.iter().any(|line| {
                line.text
                    .contains("SB-7428\tHelena-Vance\tcritical escalation detail")
            }),
            "{}",
            json(&tight)
        );
    }

    #[test]
    fn wide_headings_leave_space_for_adjacent_columns_in_a_clipped_row() {
        use jsr_record::{Mark, MarkKind};

        let member = format!("incidents-{}.sqlite3", "x".repeat(1500));
        let header = format!(
            "incidents\tref_code\tassignee\tnotes\t{}",
            "column\t".repeat(300)
        );
        let row = format!(
            "{}\tleft column\tSB-7428\tHelena-Vance\tcritical escalation detail {}",
            "x".repeat(2000),
            "y".repeat(2000)
        );
        let text = format!("{member}\n{header}\n{row}\n");
        let marks = [
            Mark {
                offset: 0,
                kind: MarkKind::Heading(1),
            },
            Mark {
                offset: member.len() + 1,
                kind: MarkKind::Heading(2),
            },
        ];
        let q = question(&["sb", "7428"], false);
        let lines = select_with_headings(
            &text,
            &[],
            Some(&q.compile()),
            None,
            3600,
            Some(HeadingContext {
                marks: &marks,
                container: true,
            }),
        );
        assert!(json(&lines).len() <= MAX_CITATION_BYTES + 2);
        for (number, source) in [(1, &member), (2, &header)] {
            assert!(
                lines.iter().any(|line| line.line == number
                    && line.offset == Some(0)
                    && source.starts_with(&line.text)
                    && line.text.len() <= 256),
                "{}",
                json(&lines)
            );
        }
        let target = lines.iter().find(|line| line.line == 3).unwrap();
        let offset = target.offset.unwrap();
        assert_eq!(target.text, row[offset..offset + target.text.len()]);
        assert!(
            target
                .text
                .contains("left column\tSB-7428\tHelena-Vance\tcritical escalation detail")
        );
    }

    #[test]
    fn wide_headings_share_the_budget_across_competing_members() {
        use jsr_record::{Mark, MarkKind};

        let wide = "column,".repeat(500);
        let q = question(&["xq9907"], false);
        for members in [3, 5] {
            let mut text = String::new();
            let mut marks = Vec::new();
            for i in 0..members {
                marks.push(Mark {
                    offset: text.len(),
                    kind: MarkKind::Heading(1),
                });
                text.push_str(&format!("member-{i}-{wide}.csv\n"));
                marks.push(Mark {
                    offset: text.len(),
                    kind: MarkKind::Heading(2),
                });
                text.push_str(&format!("id,custodian,{wide}\n"));
                text.push_str(&format!("{wide}XQ9907,Custodian-{i},{wide}\n"));
            }
            let cited = select_with_headings(
                &text,
                &[],
                Some(&q.compile()),
                None,
                MAX_CITATION_BYTES,
                Some(HeadingContext {
                    marks: &marks,
                    container: true,
                }),
            );
            assert!(json(&cited).len() <= MAX_CITATION_BYTES + 2);
            for i in 0..members {
                let expected = format!("XQ9907,Custodian-{i},");
                assert!(
                    cited
                        .iter()
                        .any(|line| line.line == 3 * (i + 1) && line.text.contains(&expected)),
                    "{}",
                    json(&cited)
                );
            }
        }
    }

    #[test]
    fn a_short_line_brings_the_next_two_lines_that_hold_something() {
        let q = question(&["rechnung"], false);
        let text = "Netzwerk Nord GmbH\nRechnung\n\nLeistungsmonat Mai 2025\n\nGesamtbetrag 44,99 EUR\nKundennummer 3301\n";
        let lines = select(text, Some(&q.compile()), None, 3600);
        let said: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert!(said.contains(&"Leistungsmonat Mai 2025"), "{said:?}");
        assert!(said.contains(&"Gesamtbetrag 44,99 EUR"), "{said:?}");
        assert!(!said.contains(&"Kundennummer 3301"), "{said:?}");
        // A line that says more keeps its one neighbour each side.
        let text = "Kopf\nDie Rechnung kommt am Freitag mit der Post\n\nLeistungsmonat Mai 2025\n";
        let lines = select(text, Some(&q.compile()), None, 3600);
        assert!(
            !lines.iter().any(|l| l.text == "Leistungsmonat Mai 2025"),
            "{:?}",
            json(&lines)
        );
    }

    #[test]
    fn a_mail_cites_its_attachment_before_its_own_equal_lines() {
        let q = question(&["schulte"], false);
        let mut text = String::from("Ihr Angebot\nGuten Tag\n");
        for _ in 0..6 {
            text.push_str("Dachdeckerei Schulte\nGruß\n");
        }
        let heading = text.len();
        text.push_str("Angebot.pdf\nDachdeckerei Schulte im Anhang\n");
        let marks = [
            jsr_record::Mark {
                offset: 0,
                kind: jsr_record::MarkKind::Heading(1),
            },
            jsr_record::Mark {
                offset: heading,
                kind: jsr_record::MarkKind::Heading(1),
            },
        ];
        let context = || HeadingContext {
            marks: &marks,
            container: true,
        };
        let lines =
            select_with_headings(&text, &[], Some(&q.compile()), None, 3600, Some(context()));
        assert!(
            lines
                .iter()
                .any(|l| l.text == "Dachdeckerei Schulte im Anhang"),
            "{}",
            json(&lines)
        );
    }

    #[test]
    fn repeated_matches_have_compact_citations() {
        let text = "before\nneedle found in decoy text\nafter\n".repeat(80);
        let q = question(&["needle"], false);
        let lines = select(&text, Some(&q.compile()), None, 3600);
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.text.contains("needle"))
                .count(),
            5
        );
        assert_eq!(lines.len(), 9);

        let wide = format!("needle {}\n", "x".repeat(4000));
        let lines = select(&wide, Some(&q.compile()), None, 3600);
        assert!(json(&lines).len() <= 1282);
        assert!(lines.iter().any(|line| line.text.contains("needle")));

        let separated = ["needle"; 4].join(&" ".repeat(2000));
        let lines = select(&separated, Some(&q.compile()), None, 3600);
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|line| line.text.contains("needle")));

        let q = question(&["sb", "7428"], false);
        for (padding, expected) in [(0, 5), (100, 2)] {
            let filler = format!("SB filler {}\n", "x".repeat(padding));
            let text = filler.repeat(10) + "\nSB-7428 target\n";
            let lines = select(&text, Some(&q.compile()), None, 3600);
            let incidental: Vec<_> = lines.into_iter().filter(|line| line.line <= 10).collect();
            assert_eq!(incidental.len(), expected, "{}", json(&incidental));
            assert!(json(&incidental).len() <= 322);
        }
    }

    #[test]
    fn two_competing_long_priority_lines_expand_fairly() {
        let mut text = String::new();
        for i in 1..=65 {
            text.push_str(&format!(
                "{i}\tSB-{:04}\tqueue\troutine prefix {i}\n",
                1000 + i
            ));
        }
        let pad = "p".repeat(4800);
        text.push_str(&format!("101\tSB-7428\tOwnerAlpha\t{pad}\n"));
        text.push_str(&format!("102\tSB-9104\tOwnerBeta\t{pad}\n"));

        let q = question(&["sb", "7428", "9104"], false);
        let allowance = 3600;
        let lines = select(&text, Some(&q.compile()), None, allowance);
        assert!(json(&lines).len() <= allowance + 2);
        let first = lines
            .iter()
            .find(|l| l.text.contains("SB-7428"))
            .unwrap_or_else(|| panic!("missing SB-7428 in {}", json(&lines)));
        let second = lines
            .iter()
            .find(|l| l.text.contains("SB-9104"))
            .unwrap_or_else(|| panic!("missing SB-9104 in {}", json(&lines)));
        assert!(
            first.text.contains("OwnerAlpha"),
            "first long priority line starved: {}",
            json(&lines)
        );
        assert!(
            second.text.contains("OwnerBeta"),
            "second long priority line starved: {}",
            json(&lines)
        );
        assert!(
            first.text.len() > 500 && second.text.len() > 500,
            "expected fair expansion of both clips, got {} and {}",
            first.text.len(),
            second.text.len()
        );
    }

    #[test]
    fn long_multibyte_utf8_line_grows_near_start_and_end_with_exact_offsets() {
        let mut incidental = String::new();
        for i in 1..=65 {
            incidental.push_str(&format!("{i}\tSB-{:04}\tfiller prefix {i}\n", 1000 + i));
        }
        let multi_pad = "é中🚀".repeat(700); // > 5600 UTF-8 bytes

        // Case 1: match near the start of a >4096-byte multibyte line.
        let near_start_line = format!("🚀café\tSB-7428\tAdjStart東京\t{multi_pad}");
        assert!(near_start_line.len() > MAX_HIT_BYTES);
        let text_start = format!("{incidental}{near_start_line}\n");
        let q = question(&["sb", "7428"], false);
        let allowance = 3200;
        let lines_start = select(&text_start, Some(&q.compile()), None, allowance);
        assert!(json(&lines_start).len() <= allowance + 2);
        let cited_start = lines_start
            .iter()
            .find(|l| l.text.contains("SB-7428"))
            .unwrap_or_else(|| panic!("missing near-start match: {}", json(&lines_start)));
        let off_start = cited_start
            .offset
            .expect("clipped long line must carry exact byte offset");
        assert!(near_start_line.is_char_boundary(off_start));
        assert!(near_start_line.is_char_boundary(off_start + cited_start.text.len()));
        assert_eq!(
            &near_start_line[off_start..off_start + cited_start.text.len()],
            cited_start.text
        );
        assert!(
            cited_start.text.contains("AdjStart東京") && cited_start.text.contains("🚀café"),
            "near-start multibyte context starved: {}",
            json(&lines_start)
        );

        // Case 2: match near the end of a >4096-byte multibyte line.
        let near_end_line = format!("{multi_pad}\tAdjEnd京都\tSB-7428\t尾🚀");
        assert!(near_end_line.len() > MAX_HIT_BYTES);
        let text_end = format!("{incidental}{near_end_line}\n");
        let lines_end = select(&text_end, Some(&q.compile()), None, allowance);
        assert!(json(&lines_end).len() <= allowance + 2);
        let cited_end = lines_end
            .iter()
            .find(|l| l.text.contains("SB-7428"))
            .unwrap_or_else(|| panic!("missing near-end match: {}", json(&lines_end)));
        let off_end = cited_end
            .offset
            .expect("clipped long line must carry exact byte offset");
        assert!(near_end_line.is_char_boundary(off_end));
        assert!(near_end_line.is_char_boundary(off_end + cited_end.text.len()));
        assert_eq!(
            &near_end_line[off_end..off_end + cited_end.text.len()],
            cited_end.text
        );
        assert!(
            cited_end.text.contains("AdjEnd京都") && cited_end.text.contains("尾🚀"),
            "near-end multibyte context starved: {}",
            json(&lines_end)
        );
    }

    #[test]
    fn short_line_citations_keep_whole_lines_and_incidental_fill() {
        let mut text = String::new();
        for i in 1..=10 {
            text.push_str(&format!(
                "{i}\tSB-{:04}\tqueue\tshort filler {i}\n",
                1000 + i
            ));
        }
        text.push_str("99\tSB-7428\tHelena-Vance\tshort target row\n");
        let q = question(&["sb", "7428"], false);
        let lines = select(&text, Some(&q.compile()), None, 3600);
        assert!(lines.iter().all(|l| l.offset.is_none()));
        assert!(
            lines
                .iter()
                .any(|l| l.text.contains("SB-7428") && l.text.contains("Helena-Vance"))
        );
        assert!(
            lines
                .iter()
                .filter(|l| l.text.contains("short filler"))
                .count()
                >= 5
        );
    }

    #[test]
    fn a_regular_hit_with_no_room_does_not_borrow_exceptional_bytes() {
        let q = question(&["hi"], false);
        assert!(
            select(
                "hi",
                Some(&q.compile()),
                None,
                budget(MAX_HIT_BYTES - 4, MAX_HIT_BYTES - 4)
            )
            .is_empty()
        );
    }
}
