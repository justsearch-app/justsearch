//! Every file that names someone or something, one row each, in the order of the days the files
//! are about. An assistant that is to collect all of a client, a journey or a project asks once
//! instead of guessing search after search, and learns what else ties further files to it.
mod again;
mod day;
pub mod days;
pub use day::{Said, dated, in_name, visible};
mod draft;
mod show;
mod ties;

pub use day::{Day, OwnDay};
pub use draft::{Draft, ShowRequest, codes};
pub use show::{CARDS, Card, Part, Periods, Shown, lay_out, written};

use crate::{Request, SearchError, SearchIndex, usage};
use jsr_engine::{
    MailEntry, MailList, MailsAsked, MailsFrom, SearchOrder, Served, mail_name, plant,
};
use jsr_settings::spaces::Mail;
use jsr_tokenize::display_key;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Names asked for at once, and letters in one.
pub const NAMES: usize = 16;
pub const NAME: usize = 120;
/// Names gathered before.
pub const KNOWN: usize = 64;
pub const KNOWN_CODES: usize = 1000;
/// So many files are looked at for one name. Far more than a person can arrange.
const MOST: usize = 2000;
/// So many files are opened to see of which day they are.
const OPENED: usize = 10_000;
/// Ties looked up in the index, and shown.
const LOOKED_UP: usize = 160;
const TIES: usize = 14;
/// Letters of a title and of the line that names it.
const HEAD: usize = 70;
const LINE: usize = 110;
/// Lines of the beginning of a file whose text names nobody asked for.
const OPENS: usize = 4;
/// A further name that alone brings more files than this is a word many use: a town, a trade.
const WIDE: usize = 25;
/// Folders said of those.
const FOLDERS: usize = 8;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GatherRequest {
    /// None of them, with days or kinds: everything of those.
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(rename = "in")]
    pub inside: Option<String>,
    pub in_hex: Option<String>,
    #[serde(default)]
    pub kinds: Vec<String>,
    /// Names already gathered, or codes: what was listed for them need not be told again.
    #[serde(default)]
    pub known: Vec<String>,
    /// Only what is of these days, by the file's own day: a year, a month or a day.
    pub day_from: Option<String>,
    pub day_to: Option<String>,
}

/// One file, or one mail of a mailbox.
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub code: String,
    pub folder: Vec<u8>,
    pub path: Vec<u8>,
    pub kind: String,
    pub size: u64,
    /// When the file was last changed, in nanoseconds since 1970.
    pub changed: i128,
    /// Of its bytes, as hex.
    pub fingerprint: String,
    pub mail: Option<u64>,
    /// It is a mailbox and stands for all of its mails.
    whole_box: bool,
    /// Of a mailbox too large to be read whole: from when on it was.
    pub cut: Option<MailsFrom>,
    /// The lines of that mail.
    pub lines: Option<(usize, usize)>,
    /// What tells that mail again, as a card keeps it.
    seen: Option<Mail>,
    pub day: OwnDay,
    pub head: String,
    /// The first lines that could say it, until all rows are known.
    begins: Vec<String>,
    /// The line that holds a name; empty where only the file's name or folder does.
    pub line: String,
    /// Then what it begins with, so that it can be told whether it lies there rightly.
    pub opens: String,
    /// And which of the ties found it holds.
    pub ties: Vec<usize>,
    /// Which of the names, or of the ties, it holds.
    pub holds: Vec<usize>,
    /// The same contents under other names.
    pub copies: Vec<(Vec<u8>, Vec<u8>)>,
}

/// Something that stands in the files found and in few others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tie {
    pub text: String,
    pub here: usize,
    pub more: usize,
    /// A line of a file that holds it beside a name asked for. Empty where none does.
    pub proof: String,
}

/// A name asked for beside others that alone brings too many files to list among theirs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wide {
    pub name: String,
    pub files: usize,
    /// Where most of them lie, and how many there.
    pub folders: Vec<(String, usize)>,
}

#[derive(Clone, Debug, Default)]
pub struct Gathered {
    pub names: Vec<String>,
    pub wide: Vec<Wide>,
    pub items: Vec<Item>,
    pub ties: Vec<Tie>,
    /// Files that hold a tie and none of the names.
    pub more: Vec<Item>,
    /// Files that are to be read yet, or a page of them, by their code and path.
    pub waiting: Vec<(String, Vec<u8>)>,
    /// Files whose text could not be read, or not all of it.
    pub unread: usize,
    /// How many files were looked through.
    pub all: usize,
    /// And how many of them are of a kind that is never read.
    pub no_kind: usize,
    /// Files that were read and hold no words, by their code and path, with their kind.
    pub wordless: Vec<(String, Vec<u8>, String)>,
    /// A name stood in more files than are looked at.
    pub cut: bool,
    /// The codes of what gathering for the known names lists.
    pub before: BTreeSet<String>,
    /// How many of all that hold a name are of each year.
    pub years: BTreeMap<u16, usize>,
    /// Where only some days were asked for: the codes of those whose day is not known.
    pub undated: Vec<String>,
    /// And how many of the others are of other days, by their years.
    pub elsewhere: BTreeMap<u16, usize>,
}

/// What an answer has to say of a file that cannot be found by all its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lacks {
    /// It is read later, or a page of it.
    Waits,
    /// It could not be read, or not all of it.
    Unread,
    /// Files of its kind are not read.
    Kind,
    /// It was read and holds no words.
    Words,
}

/// By what came of reading it, its pages that wait and that failed, and how much text it has.
fn lacks(outcome: &str, [waiting, failed]: [u64; 2], text: Option<u64>) -> Option<Lacks> {
    let bad = |word: &&str| outcome.starts_with(word);
    let bad = [
        "cut",
        "over ",
        "failed",
        "died",
        "unopened",
        "not on this machine",
    ]
    .iter()
    .any(bad);
    if outcome == "waiting" || waiting > 0 {
        let hidden = text == Some(0) && plant("gather-waiting-as-wordless");
        Some(if hidden { Lacks::Words } else { Lacks::Waits })
    } else if bad || failed > 0 {
        Some(Lacks::Unread)
    } else if let Some(length) = text {
        (length == 0).then_some(Lacks::Words)
    } else {
        Some(Lacks::Kind)
    }
}

const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";

/// A short word for a file, the same every time as long as it lies where it is.
pub fn code(folder: &[u8], path: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update((folder.len() as u64).to_le_bytes());
    hash.update(folder);
    hash.update(path);
    let sum = hash.finalize();
    let n = sum[..4].iter().fold(0u32, |n, b| n << 8 | u32::from(*b));
    (0..6)
        .map(|i| char::from(LETTERS[(n >> (i * 5) & 31) as usize]))
        .collect()
}

/// Whether this is how a code looks.
fn is_code(text: &str) -> bool {
    let file = text.split_once('#').map_or(text, |(file, _)| file);
    !plant("gather-code-as-name") && file.len() == 6 && file.bytes().all(|b| LETTERS.contains(&b))
}

/// A place in the index by its code. Several, where two files happen to share one.
pub fn find_code(index: &SearchIndex, wanted: &BTreeSet<String>) -> Result<Found, SearchError> {
    let mut found = Found::new();
    index.index().visit_places(|folder, path, _| {
        let code = code(&folder.path, &path);
        if wanted.contains(&code) {
            found
                .entry(code)
                .or_default()
                .push((folder.path.clone(), path));
        }
    })?;
    Ok(found)
}
pub type Found = BTreeMap<String, Vec<(Vec<u8>, Vec<u8>)>>;

struct Place {
    kind: String,
    served: Served,
}
type At = (Vec<u8>, Vec<u8>);

type Included<'a> = dyn Fn(&[u8], &[u8]) -> bool + 'a;

struct Looker<'a> {
    index: &'a SearchIndex,
    included: &'a Included<'a>,
    /// The keys of the files that may be found, where the request names a folder or kinds.
    allowed: Option<BTreeSet<Vec<u8>>>,
    /// Every file that may be found, with its path as words are compared.
    paths: Vec<(At, String)>,
}

impl Looker<'_> {
    /// The files that hold these words one after the other in their text.
    fn written(&self, name: &str) -> Result<BTreeSet<At>, SearchError> {
        let asked = format!("\"{}\"", name.replace(['"', '“', '”', '„', '«', '»'], " "));
        let list = self.index.index().rank_words(
            &asked,
            self.allowed.as_ref(),
            SearchOrder::Relevance,
            MOST,
        )?;
        Ok(list
            .locations()
            .filter(|(folder, path)| (self.included)(folder, path))
            .map(|(folder, path)| (folder.to_vec(), path.to_vec()))
            .collect())
    }

    /// Those whose path holds them.
    fn filed(&self, name: &str) -> impl Iterator<Item = &At> {
        let key = plain(name);
        let own = self.paths.iter();
        own.filter(move |(_, path)| holds(path, &key))
            .map(|(at, _)| at)
    }

    fn holding(&self, name: &str) -> Result<BTreeSet<At>, SearchError> {
        let mut all = self.written(name)?;
        all.extend(self.filed(name).cloned());
        Ok(all)
    }
}

/// As words are compared: without case, and with one space for whatever stands between them.
fn plain(text: &str) -> String {
    let key = display_key(text);
    let mut out = String::with_capacity(key.len());
    for word in key
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Whether plain `text` holds plain `name` as whole words.
fn holds(text: &str, name: &str) -> bool {
    !name.is_empty()
        && text.match_indices(name).any(|(at, _)| {
            (at == 0 || text.as_bytes()[at - 1] == b' ')
                && text
                    .as_bytes()
                    .get(at + name.len())
                    .is_none_or(|b| *b == b' ')
        })
}

pub fn gather(index: &SearchIndex, asked: &GatherRequest) -> Result<Gathered, SearchError> {
    gather_with(index, asked, None, &|_, _| true)
}

/// The names of one matter from the window, with one scope and one set of copies. Its folder
/// choices apply also to the lines that suggest other names, before copies are put together. A
/// folder may be left out just for this search.
pub fn collect_in(
    index: &SearchIndex,
    request: &Request,
    others: &[String],
    included: impl Fn(&[u8], &[u8]) -> bool,
) -> Result<Gathered, SearchError> {
    let asked = GatherRequest {
        names: std::iter::once(&request.question)
            .chain(others)
            .cloned()
            .collect(),
        ..Default::default()
    };
    gather_with(index, &asked, Some(request), &included)
}

fn gather_with(
    index: &SearchIndex,
    asked: &GatherRequest,
    within: Option<&Request>,
    included: &Included<'_>,
) -> Result<Gathered, SearchError> {
    let span = Span::of(asked).map_err(usage)?;
    // Codes of rows say themselves what was told.
    let (codes, known): (Vec<_>, Vec<_>) = asked.known.iter().cloned().partition(|k| is_code(k));
    // "sample" looks like a code too: it is one where a file has it.
    let like: BTreeSet<String> = codes
        .iter()
        .filter(|code| !code.bytes().any(|b| b.is_ascii_digit()))
        .cloned()
        .collect();
    let real = if like.is_empty() {
        Found::new()
    } else {
        find_code(index, &like)?
    };
    let (words, codes): (Vec<_>, Vec<_>) = codes
        .into_iter()
        .partition(|code| like.contains(code) && !real.contains_key(code));
    let known = [known, words].concat();
    if known.len() > KNOWN || codes.len() > KNOWN_CODES {
        return Err(usage(format!(
            "known takes up to {KNOWN} names and {KNOWN_CODES} codes"
        )));
    }
    let mut before: BTreeSet<String> = codes.into_iter().collect();
    for known in known.chunks(NAMES) {
        let listed = gather(
            index,
            &GatherRequest {
                names: known.to_vec(),
                known: Vec::new(),
                ..asked.clone()
            },
        )?;
        let rows = listed.items.into_iter().chain(listed.more);
        before.extend(rows.map(|item| item.code));
    }
    let names: Vec<String> = asked
        .names
        .iter()
        .map(|name| name.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let narrowed = span.is_some()
        || !asked.kinds.is_empty()
        || asked.inside.is_some()
        || asked.in_hex.is_some();
    let every = names.is_empty() && narrowed;
    if names.is_empty() && !every || names.len() > NAMES {
        return Err(usage(format!(
            "names takes 1 to {NAMES} names. Leave it out only with day_from, day_to, kinds or in, for everything there"
        )));
    }
    if names
        .iter()
        .any(|name| plain(name).is_empty() || name.chars().count() > NAME)
    {
        return Err(usage(format!(
            "a name has 1 to {NAME} characters, with a letter or digit"
        )));
    }
    let mut request = Request::new("");
    request.inside.clone_from(&asked.inside);
    request.in_hex.clone_from(&asked.in_hex);
    request.kinds.clone_from(&asked.kinds);
    let request = within.unwrap_or(&request);
    request.validate()?;
    let filter = request.filter(index)?;
    let (mut waiting, mut unread, mut wordless) = (Vec::new(), 0, Vec::new());
    let (mut no_kind, mut places) = (0, HashMap::new());
    let mut looker = Looker {
        index,
        included,
        allowed: None,
        paths: Vec::new(),
    };
    let inside: Option<BTreeSet<At>> = if filter.is_empty() {
        None
    } else {
        let scope = index.index().search_scope(&filter, None)?;
        let keys = scope.allowed.unwrap_or_default();
        let at = keys.iter().map(|key| index.index().place_of(key));
        let at = at.collect::<Result<_, _>>()?;
        looker.allowed = Some(keys);
        Some(at)
    };
    index.index().visit_places(|folder, path, place| {
        let at = (folder.path.clone(), path);
        if !included(&at.0, &at.1) || inside.as_ref().is_some_and(|inside| !inside.contains(&at)) {
            return;
        }
        let pages = [place.recognition.waiting, place.recognition.failed];
        let text = place.served.as_ref().map(|served| served.lengths[1]);
        let lacks = lacks(&place.outcome, pages, text);
        match lacks {
            Some(Lacks::Waits) => waiting.push((code(&at.0, &at.1), at.1.clone())),
            Some(Lacks::Unread) => unread += 1,
            Some(Lacks::Kind) => no_kind += 1,
            Some(Lacks::Words) | None => {}
        }
        let shown = plain(&String::from_utf8_lossy(&at.1));
        looker.paths.push((at.clone(), shown));
        if let Some(served) = place.served {
            let kind = place.kind;
            if lacks == Some(Lacks::Words) && !every {
                wordless.push((code(&at.0, &at.1), at.1.clone(), kind.clone()));
            }
            places.insert(at, Place { kind, served });
        }
    })?;
    let mut held: BTreeMap<At, BTreeSet<usize>> = BTreeMap::new();
    let mut cut = false;
    for (n, name) in names.iter().enumerate() {
        let found = looker.holding(name)?;
        cut |= found.len() >= MOST;
        for at in found {
            held.entry(at).or_default().insert(n);
        }
    }
    let wide = wide(asked, &names, &before, &mut held);
    if every {
        if places.len() > OPENED {
            return Err(usage(format!(
                "{} files lie here, too many to look through without a name. Give a folder with in, or kinds",
                places.len()
            )));
        }
        held.extend(places.keys().map(|at| (at.clone(), BTreeSet::new())));
    }
    let (mut items, texts) = self::items(index, &held, &places, &names, true)?;
    // A name that found nothing should not change which links the window offers.
    // Keep the original indices in items, including gaps for those names.
    let matched;
    let links = if within.is_some() && names.len() > 1 {
        let used: BTreeSet<_> = items.iter().flat_map(|i| i.holds.iter().copied()).collect();
        matched = used
            .into_iter()
            .map(|n| names[n].clone())
            .collect::<Vec<_>>();
        &matched
    } else {
        &names
    };
    let mut ties = if every || plant("gather-without-ties") {
        Vec::new()
    } else {
        tied(
            &looker,
            links,
            &held,
            &places,
            &texts,
            within.is_some() && !plant("collect-chance") || plant("collect-mcp"),
        )?
    };
    // It was gathered for before.
    ties.retain(|(tie, ..)| asked.known.iter().all(|name| plain(name) != plain(tie)));
    let part = |tie: &str| names.iter().any(|name| holds(&plain(name), &plain(tie)));
    for item in items.iter_mut().filter(|item| item.line.is_empty()) {
        let at = (item.folder.clone(), item.path.clone());
        // A word of the name says no more than the name does.
        item.ties = (0..ties.len())
            .filter(|n| ties[*n].1.contains(&at) && !part(&ties[*n].0))
            .collect();
    }
    let words: Vec<String> = ties.iter().map(|(text, ..)| text.clone()).collect();
    let proofs = ties::proofs(links, words.iter(), &texts);
    let mut others: BTreeMap<At, BTreeSet<usize>> = BTreeMap::new();
    for (n, (_, _, more)) in ties.iter().enumerate() {
        for at in more {
            others.entry(at.clone()).or_default().insert(n);
        }
    }
    let (mut more, _) = self::items(index, &others, &places, &words, false)?;
    // One found by its name is in the list already.
    let listed: BTreeSet<&str> = items.iter().chain(&more).map(|i| i.code.as_str()).collect();
    wordless.retain(|(code, ..)| !listed.contains(code.as_str()));
    let mut years = BTreeMap::new();
    for (year, ..) in items.iter().filter_map(|item| item.day.day) {
        *years.entry(year).or_default() += 1;
    }
    let (mut undated, mut elsewhere) = (Vec::new(), BTreeMap::new());
    if let Some(span) = span {
        for item in items.iter().filter(|item| !span.takes(item)) {
            let day = item.day.day.filter(|_| !plant("gather-other-days-unsaid"));
            if let Some((year, ..)) = day {
                *elsewhere.entry(year).or_default() += 1;
            }
        }
        let none = items.iter().filter(|item| item.day.day.is_none());
        undated.extend(none.map(|item| item.code.clone()));
        for list in [&mut items, &mut more] {
            list.retain(|item| span.takes(item));
        }
    }
    Ok(Gathered {
        names,
        wide,
        items,
        ties: ties
            .into_iter()
            .zip(proofs)
            .map(|((text, here, more), proof)| Tie {
                text,
                here: here.len(),
                more: more.len(),
                proof,
            })
            .collect(),
        more,
        waiting,
        unread,
        no_kind,
        all: looker.paths.len(),
        wordless,
        cut,
        before,
        years,
        undated,
        elsewhere,
    })
}

/// Takes out what only one of several further names brings, where that is very much: beside a
/// client already gathered their town is in the letters of everybody who lives there. Asked for
/// alone, each name brings all of its files.
fn wide(
    asked: &GatherRequest,
    names: &[String],
    before: &BTreeSet<String>,
    held: &mut BTreeMap<At, BTreeSet<usize>>,
) -> Vec<Wide> {
    if asked.known.is_empty() || names.len() < 2 || plant("gather-common-word-listed") {
        return Vec::new();
    }
    let told: BTreeSet<&str> = before
        .iter()
        .map(|code| code.split('#').next().unwrap_or(code))
        .collect();
    let mut alone: Vec<Vec<At>> = vec![Vec::new(); names.len()];
    let mut had = alone.clone();
    for (at, by) in &*held {
        if let (1, Some(n)) = (by.len(), by.first()) {
            let told = told.contains(code(&at.0, &at.1).as_str());
            let list = if told { &mut had } else { &mut alone };
            list[*n].push(at.clone());
        }
    }
    let mut out = Vec::new();
    for ((name, files), had) in names.iter().zip(alone).zip(had) {
        if files.len() <= WIDE {
            continue;
        }
        // Those told before hold it too, and none of the other names either.
        for at in had.iter().filter(|_| !plant("gather-counts-for-another")) {
            held.remove(at);
        }
        let mut folders: BTreeMap<String, usize> = BTreeMap::new();
        for at in &files {
            held.remove(at);
            let path = String::from_utf8_lossy(&at.1);
            let mut parts: Vec<_> = path.split('/').collect();
            parts.pop();
            parts.truncate(2);
            *folders.entry(parts.join("/")).or_default() += 1;
        }
        let mut folders: Vec<_> = folders.into_iter().collect();
        folders.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        folders.truncate(FOLDERS);
        out.push(Wide {
            name: name.clone(),
            files: files.len(),
            folders,
        });
    }
    out
}

/// The first and the last day asked for.
struct Span(Day, Day);

impl Span {
    fn of(asked: &GatherRequest) -> Result<Option<Self>, String> {
        let end = |name: &str, day: &Option<String>, month: u8, last: u8| -> Result<Day, String> {
            let Some(day) = day.as_deref() else {
                return Ok(if last == 1 {
                    (0, 1, 1)
                } else {
                    (u16::MAX, 12, 31)
                });
            };
            let whole = match day.len() {
                4 => format!("{day}-{month:02}-{last:02}"),
                7 => format!("{day}-{last:02}"),
                _ => day.to_owned(),
            };
            iso(&whole)
                .filter(|_| matches!(day.len(), 4 | 7 | 10))
                .ok_or(format!("{name} takes a year, YYYY-MM or YYYY-MM-DD"))
        };
        if asked.day_from.is_none() && asked.day_to.is_none() {
            return Ok(None);
        }
        let from = end("day_from", &asked.day_from, 1, 1)?;
        let to = end("day_to", &asked.day_to, 12, 31)?;
        if from > to {
            return Err("day_from is after day_to".into());
        }
        Ok(Some(Self(from, to)))
    }

    /// A mailbox as a whole is of all days from its first mail to its last.
    fn takes(&self, item: &Item) -> bool {
        let first = item.day.others.first().filter(|_| item.whole_box);
        match (item.day.day, first) {
            (Some(last), Some(first)) => {
                self.holds(last) || self.holds(*first) || *first < self.0 && last > self.1
            }
            (Some(day), None) => self.holds(day),
            (None, _) => false,
        }
    }

    /// A month whose day is not known is in it when any of its days is.
    fn holds(&self, (year, month, day): Day) -> bool {
        let (first, last) = if day == 0 { (1, 31) } else { (day, day) };
        if plant("gather-days-ignored") {
            return true;
        }
        (year, month, last) >= self.0 && (year, month, first) <= self.1
    }
}

/// From so many files on they are known well enough by themselves.
const MANY: usize = 40;

/// Its text, the files with a name that hold it, and the others.
type Bound = (String, BTreeSet<At>, BTreeSet<At>);

/// What stands in the files that hold a name and in few others, each with those others. Looked
/// for twice: what the first round brings often holds the number or address the rest goes by.
fn tied(
    looker: &Looker<'_>,
    names: &[String],
    held: &BTreeMap<At, BTreeSet<usize>>,
    places: &HashMap<At, Place>,
    texts: &[String],
    window: bool,
) -> Result<Vec<Bound>, SearchError> {
    let read = texts.len();
    let mut texts = texts.to_vec();
    let own: BTreeSet<At> = held.keys().cloned().collect();
    let mut known = own.clone();
    let mut looked: HashMap<String, BTreeSet<At>> = HashMap::new();
    let mut bound: Vec<ties::Candidate> = Vec::new();
    for round in 0..2 {
        let found = ties::candidates(names, &texts);
        // Who else is named in what a tie brought is a step too far from the names asked for.
        let near = |one: &ties::Candidate| round == 0 || one.sort != ties::Sort::Person;
        let mut found: Vec<_> = found.into_iter().filter(near).take(LOOKED_UP).collect();
        for one in &found {
            if !looked.contains_key(&one.text) {
                looked.insert(one.text.clone(), looker.holding(&one.text)?);
            }
        }
        // Of the words of a name the rarest leads to those who are called by it alone.
        let few = (looker.paths.len() / 10).max(20);
        let rarest = found
            .iter_mut()
            .filter(|one| one.sort == ties::Sort::Part)
            .filter(|one| looked[&one.text].iter().any(|at| !known.contains(at)))
            .min_by_key(|one| looked[&one.text].len());
        if let Some(one) = rarest {
            one.telling = looked[&one.text].len() <= few;
        }
        // A file that holds a number or host of theirs backs the word it was found by. What
        // stands in very many files backs nothing.
        let many = (looker.paths.len() / 10).max(12);
        let mut backing: HashMap<&At, usize> = HashMap::new();
        for one in &found {
            let at = &looked[&one.text];
            if matches!(
                one.sort,
                ties::Sort::Code | ties::Sort::Host | ties::Sort::Called
            ) && at.len() <= many
            {
                for at in at {
                    *backing.entry(at).or_default() += 1;
                }
            }
        }
        let mut new = Vec::new();
        for one in found {
            let at = &looked[&one.text];
            let had = at.iter().filter(|at| known.contains(*at)).count();
            // A list of all jobs is among the files found and speaks for none of them.
            let here = had.min(one.seen);
            let itself = usize::from(
                matches!(
                    one.sort,
                    ties::Sort::Code | ties::Sort::Host | ties::Sort::Called
                ) && at.len() <= many,
            );
            let backed = at
                .iter()
                .filter(|at| !known.contains(*at))
                .filter(|at| backing.get(at).is_some_and(|n| *n > itself))
                .count();
            // So short a word can be anybody's.
            let common =
                one.sort == ties::Sort::Alias && at.len() > (looker.paths.len() / 4).max(40);
            // Somebody with many files has each tie of theirs in one that names them.
            let far = round > 0 && own.len() > MANY && at.is_disjoint(&own);
            if !common
                && (!far || plant("gather-ties-of-ties"))
                && one.binds(here, at.len() - had, backed)
                && !bound.iter().any(|had| had.text == one.text)
            {
                new.push(one);
            }
        }
        for one in &new {
            known.extend(looked[&one.text].iter().cloned());
        }
        bound.append(&mut new);
        if round == 0 {
            let more: BTreeMap<At, BTreeSet<usize>> = known
                .difference(&own)
                .map(|at| (at.clone(), BTreeSet::from([0])))
                .collect();
            if more.is_empty() {
                break;
            }
            let read = self::items(looker.index, &more, places, &[String::new()], true)?;
            texts.extend(read.1);
        }
    }
    if window {
        // Only offer the person links with independent evidence. The assistant still
        // gets the full list below, including partial names and people's surnames.
        let codes = || bound.iter().filter(|one| one.sort == ties::Sort::Code);
        let lines = ties::proofs(names, codes().map(|one| &one.text), &texts[..read]);
        let beside = codes()
            .zip(lines)
            .filter(|(_, line)| !line.is_empty())
            .map(|(one, _)| one.text.as_str())
            .collect();
        let offer = suggestions(&bound, &looked, &own, &beside);
        bound.retain(|one| offer.contains(&one.text));
    }
    // Someone whose whole name ties is often called by the surname alone.
    let mut surnames = Vec::new();
    for person in bound.iter().filter(|one| one.sort == ties::Sort::Person) {
        if let Some(name) = ties::surname(&person.text)
            && !surnames.iter().any(|(had, _)| *had == name)
        {
            let at = looker.holding(&name)?;
            let here = at.iter().filter(|at| known.contains(*at)).count();
            if here * 2 >= at.len() {
                surnames.push((name, at));
            }
        }
    }
    bound.retain(|one| {
        let last = ties::surname(&one.text);
        one.sort != ties::Sort::Person
            || !surnames.iter().any(|(had, _)| Some(had) == last.as_ref())
    });
    bound.sort_by_key(|one| (one.sort, std::cmp::Reverse(one.seen)));
    let mut out: Vec<Bound> = Vec::new();
    let all = bound
        .into_iter()
        .map(|one| (looked.remove(&one.text).unwrap_or_default(), one.text))
        .map(|(at, text)| (text, at))
        .chain(surnames);
    for (text, at) in all {
        let more: BTreeSet<At> = at.difference(&own).cloned().collect();
        let here: BTreeSet<At> = at.intersection(&own).cloned().collect();
        // What brings no file that the ones before have not brought says nothing new.
        if out.len() < TIES
            && !more
                .iter()
                .all(|at| out.iter().any(|(_, _, had)| had.contains(at)))
        {
            out.push((text, here, more));
        }
    }
    Ok(out)
}

fn suggestions(
    bound: &[ties::Candidate],
    looked: &HashMap<String, BTreeSet<At>>,
    own: &BTreeSet<At>,
    beside: &BTreeSet<&str>,
) -> BTreeSet<String> {
    use ties::Sort;
    let mut offer = BTreeSet::new();
    let mut numbered: BTreeSet<&At> = BTreeSet::new();
    for one in bound
        .iter()
        .filter(|c| c.sort == Sort::Code && reference(&c.text, beside.contains(c.text.as_str())))
    {
        let at = &looked[&one.text];
        let here = at.intersection(own).count();
        if here >= 2 && here * 2 >= at.len() - here {
            offer.insert(one.text.clone());
            numbered.extend(at.difference(own));
        }
    }
    // Even an abbreviation written next to a name can mean something else.
    // Ask for one of the further files to confirm it with a project number.
    for one in bound
        .iter()
        .filter(|c| matches!(c.sort, Sort::Alias | Sort::Host) && c.telling)
    {
        let at = &looked[&one.text];
        if one.text.chars().count() >= 3
            && at.intersection(own).take(2).count() == 2
            && (plant("collect-unbacked") || at.iter().any(|file| numbered.contains(file)))
        {
            offer.insert(one.text.clone());
        }
    }
    offer
}

/// Whether it looks like the number of a project. What could be something else as well, such as
/// "24K03", "HC-2041" or "123/25", has to stand beside the name; a day, a time of day, a short
/// version number and a span of years are none.
fn reference(text: &str, beside: bool) -> bool {
    let runs: Vec<&str> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|run| !run.is_empty())
        .collect();
    let year = |run: &str| {
        run.len() == 4 && (run.starts_with("19") || run.starts_with("20")) && !plant("collect-year")
    };
    let joined = text.contains(['-', '/', '_']);
    let dated = runs.iter().any(|run| year(run));
    // The digits that number something.
    let serial: usize = runs
        .iter()
        .filter(|run| !year(run))
        .map(|run| run.len())
        .sum();
    let beside = beside || plant("collect-not-beside");
    if text.chars().any(char::is_alphabetic) {
        let time = matches!(text.split(['h', 'H', 'u', 'U']).collect::<Vec<_>>()[..], [hour, minute]
            if hour.parse().is_ok_and(|n: u8| n < 24) && minute.parse().is_ok_and(|n: u8| n < 60));
        // Not "04-Mar-2024" or "Summer-2016".
        let short = joined
            && dated
            && text.starts_with(char::is_alphabetic)
            && !text.chars().any(char::is_lowercase)
            && (serial >= 2 || runs.last().is_some_and(|run| year(run)));
        !time && (serial >= 3 && (joined || beside) || short && beside)
    } else {
        let long = runs.iter().any(|run| run.len() >= 3 && !year(run));
        // "292-318" are pages.
        let span = matches!(runs[..], [from, to] if from.len() == to.len() && from < to);
        joined && long && (dated || beside && serial >= 5 && !span)
    }
}

/// The rows of these files, copies together, in the order of their days; and their texts.
fn items(
    index: &SearchIndex,
    held: &BTreeMap<At, BTreeSet<usize>>,
    places: &HashMap<At, Place>,
    names: &[String],
    texts: bool,
) -> Result<(Vec<Item>, Vec<String>), SearchError> {
    let keys: Vec<String> = names.iter().map(|name| plain(name)).collect();
    // The same contents once, under the name that says most of where it belongs.
    let mut same: BTreeMap<&[u8], Vec<&At>> = BTreeMap::new();
    for at in held.keys() {
        if let Some(place) = places.get(at) {
            same.entry(&place.served.record).or_default().push(at);
        }
    }
    let (mut out, mut all) = (Vec::new(), Vec::new());
    for (_, mut group) in same {
        group.sort_by_key(|at| (aside(&at.1), at.1.len(), (*at).clone()));
        let at = group[0];
        let copies: Vec<At> = group[1..].iter().map(|at| (*at).clone()).collect();
        let hold: BTreeSet<usize> = group
            .iter()
            .flat_map(|at| held[*at].iter().copied())
            .collect();
        let Some(one) = opened(index, at, &places[at])? else {
            continue;
        };
        if one.mails.is_empty() {
            let mut item = one.whole(&keys);
            item.holds = hold.into_iter().collect();
            item.copies = copies;
            all.push(one.text);
            out.push(item);
            continue;
        }
        let lines = one.lines();
        let mut of_box = Vec::new();
        for mail in &one.mails {
            let own = one.own(&lines, mail);
            let whole = plain(&own);
            let holding: Vec<usize> = (0..keys.len())
                .filter(|&n| holds(&whole, &keys[n]))
                .collect();
            if !holding.is_empty() || keys.is_empty() {
                let mut item = one.mail(mail, &own, holding, &keys);
                item.copies.clone_from(&copies);
                of_box.push(item);
                all.push(own);
            }
        }
        // It can lie in their folder, with mails that don't say whose they are; and what was read
        // from the pictures in its mails stands behind them all.
        let named = keys.iter().any(|key| !key.is_empty());
        let placed = group.iter().any(|at| {
            let path = plain(&String::from_utf8_lossy(&at.1));
            keys.iter().any(|key| holds(&path, key))
        });
        let others = one.mails.len() - of_box.len();
        if named
            && (of_box.is_empty() || placed && others > 0)
            && !plant("gather-mailbox-by-its-place-dropped")
        {
            let mut item = one.mailbox(others);
            let last = one.mails.iter().map(|mail| mail.lines.1).max();
            let behind = lines.get(last.unwrap_or(0)..).unwrap_or_default();
            item.line = naming(&behind.join("\n"), &keys);
            item.holds = hold.into_iter().collect();
            item.copies = copies;
            out.push(item);
        }
        if plant("gather-mailbox-cut-short") {
            of_box.truncate(60);
        }
        out.append(&mut of_box);
    }
    titled(&mut out, &keys);
    in_order(&mut out);
    if !texts {
        all.clear();
    }
    Ok((out, all))
}

fn in_order(items: &mut [Item]) {
    items.sort_by_key(|item| {
        // A month whose day is not known comes after the days that are.
        let day = item
            .day
            .day
            .map(|(y, m, d)| (y, m, if d == 0 { 32 } else { d }));
        (day.is_none(), day, item.path.clone(), item.mail)
    });
}

/// A file as the index holds it.
struct Opened {
    item: Item,
    name: String,
    text: String,
    /// Its reader says that the first line is a heading: of a mail, its subject.
    headed: bool,
    hidden: Vec<jsr_engine::Hidden>,
    mails: Vec<MailEntry>,
    /// Which reader made the text of the mails.
    reader: String,
}

fn opened(index: &SearchIndex, at: &At, place: &Place) -> Result<Option<Opened>, SearchError> {
    let Some(folder) = index.index().recorded_folder(&at.0) else {
        return Ok(None);
    };
    let shown = index.index().display_file(folder, &at.1, None, false)?;
    let (text, hidden, headed, cut) = match shown {
        Some((_, Some(((text, hidden), about)))) => (
            String::from_utf8(text).unwrap_or_default(),
            hidden,
            about.headings.first().is_some_and(|(at, _)| *at == 0),
            about.mails_from,
        ),
        _ => (String::new(), Vec::new(), false, None),
    };
    let list = match index.index().mails(folder, &at.1, MailsAsked::Every)? {
        Some((_, Some(list))) => list,
        _ => MailList::default(),
    };
    let name = String::from_utf8_lossy(&at.1);
    Ok(Some(Opened {
        name: name.rsplit('/').next().unwrap_or_default().to_owned(),
        text,
        hidden,
        headed,
        mails: list.mails,
        reader: list.reader,
        item: Item {
            code: code(&at.0, &at.1),
            folder: at.0.clone(),
            path: at.1.clone(),
            kind: place.kind.clone(),
            size: place.served.size,
            changed: place.served.mtime,
            fingerprint: jsr_engine::hex(&place.served.fingerprint),
            cut,
            ..Item::default()
        },
    }))
}

impl Opened {
    /// What a person sees of its text.
    fn seen(&self) -> String {
        visible(&self.text, &self.hidden)
    }

    fn whole(&self, keys: &[String]) -> Item {
        let mail = self.head().and_then(|(_, line)| mail_day(line));
        let letter = mail.is_some().then(|| self.letter()).flatten();
        Item {
            day: day::own_day(&self.name, &self.seen(), mail, self.item.changed),
            begins: if letter.is_some() {
                self.body()
            } else {
                begins(&self.text, &self.name)
            },
            head: letter.unwrap_or_default(),
            line: naming(&self.text, keys),
            ..self.item.clone()
        }
    }

    /// The subject of a mail, and the line under it that its reader wrote: "From: … · YYYY-MM-DD".
    /// A subject can say the same, so the reader's own mark tells which line is which.
    fn head(&self) -> Option<(&str, &str)> {
        let mut lines = self.text.lines().map(str::trim);
        let mut next = || lines.find(|line| !line.is_empty());
        let headed = self.headed && !plant("gather-subject-as-day");
        let subject = if headed { next()? } else { "" };
        let line = next()?;
        let own = line.starts_with("From: ") || line.starts_with("Date: ");
        (self.item.kind == "mail" && own).then_some((subject, line))
    }

    /// A mail's subject and who wrote it.
    fn letter(&self) -> Option<String> {
        let (subject, line) = self.head()?;
        let from = line.strip_prefix("From: ")?;
        Some(told(
            subject,
            from.rsplit_once(" · ").map_or(from, |(from, _)| from),
        ))
    }

    /// What a mail says, without its head and who it greets.
    fn body(&self) -> Vec<String> {
        let lines = self.text.lines().map(str::trim);
        lines
            .filter(|line| !line.is_empty())
            .skip(1 + usize::from(self.headed))
            .filter(|line| !line.ends_with(','))
            .take(OPENS)
            .map(|line| cut(line, LINE))
            .collect()
    }

    fn lines(&self) -> Vec<&str> {
        self.text.lines().collect()
    }

    /// Of all `lines` those of one mail of a mailbox.
    fn own(&self, lines: &[&str], mail: &MailEntry) -> String {
        let from = mail.lines.0.saturating_sub(1).min(lines.len());
        let to = mail.lines.1.clamp(from, lines.len());
        lines[from..to].join("\n")
    }

    /// A mailbox as one file, for `others` of its mails that name nobody asked for.
    fn mailbox(&self, others: usize) -> Item {
        let days = self.mails.iter().filter_map(|mail| mail.date.as_deref());
        let mut days: Vec<Day> = days.filter_map(iso).collect();
        days.sort_unstable();
        let all = self.mails.len();
        Item {
            whole_box: true,
            // As a whole it is of the day of its last mail, which is not to say of one day.
            day: OwnDay {
                day: days.last().copied(),
                sure: false,
                others: days.first().copied().into_iter().collect(),
                line: String::new(),
                either: None,
            },
            head: if others == all {
                format!("a mailbox with {all} mails")
            } else {
                format!("a mailbox with {all} mails, {others} of them not in rows of their own")
            },
            ..self.item.clone()
        }
    }

    fn mail(&self, mail: &MailEntry, own: &str, holds: Vec<usize>, keys: &[String]) -> Item {
        let day = mail.date.as_deref().and_then(iso);
        Item {
            code: format!("{}#{}", self.item.code, mail.number),
            mail: Some(mail.number),
            lines: Some(mail.lines),
            seen: Some(Mail {
                number: mail.number,
                subject: mail_name(&mail.subject),
                from: mail_name(&mail.from),
                date: mail.date.clone(),
                print: mail.print.clone(),
                reader: self.reader.clone(),
            })
            .filter(Mail::valid),
            day: OwnDay {
                day,
                sure: day.is_some(),
                others: Vec::new(),
                line: String::new(),
                either: None,
            },
            head: told(&mail.subject, &mail.from),
            line: naming(own, keys),
            holds,
            copies: Vec::new(),
            ..self.item.clone()
        }
    }
}

fn told(subject: &str, from: &str) -> String {
    let from = sender(from);
    let subject = subject.trim_start_matches("Subject: ");
    match (subject.is_empty(), from.is_empty()) {
        (true, _) => format!("from {from}"),
        (_, true) => cut(subject, HEAD),
        _ => format!("{} (from {from})", cut(subject, HEAD)),
    }
}

/// Who a mail is from: the name without the address, or the address where there is only that.
fn sender(from: &str) -> &str {
    let name = from.split('<').next().unwrap_or_default();
    let name = name.trim().trim_matches('"');
    if name.is_empty() { from } else { name }
}

/// A place whose folder says that something else is the original.
fn aside(path: &[u8]) -> bool {
    let path = plain(&String::from_utf8_lossy(path));
    [
        "COPY",
        "KOPIE",
        "OLD",
        "ALT",
        "DOWNLOADS",
        "DOWNLOAD",
        "INBOX",
        "DESKTOP",
        "BACKUP",
        "TEMP",
        "TMP",
    ]
    .iter()
    .any(|word| holds(&path, word))
}

/// `YYYY-MM-DD`, whatever follows it.
fn iso(day: &str) -> Option<Day> {
    let day = day.trim().get(..10)?;
    let parts: Vec<&str> = day.split('-').collect();
    let [year, month, day] = parts[..] else {
        return None;
    };
    let digits = [year, month, day].concat();
    if (year.len(), month.len(), digits.len()) != (4, 2, 8)
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let (year, month, day) = (year.parse().ok()?, month.parse().ok()?, day.parse().ok()?);
    ((year > 0 || plant("gather-day-of-year-none"))
        && (1..=12).contains(&month)
        && (1..=31).contains(&day))
    .then_some((year, month, day))
}

/// The day in the line that stands under a mail's subject.
fn mail_day(line: &str) -> Option<Day> {
    let day = line.strip_prefix("Date: ");
    iso(day.or_else(|| line.rsplit_once(" · ").map(|(_, day)| day))?)
}

/// So many lines are looked at for what a paper is; a letterhead and an address come first.
const BEGIN: usize = 40;
/// What papers call themselves. Such a line is the title wherever it stands.
const PAPERS: &[&str] = &[
    "OFFER",
    "ANGEBOT",
    "QUOTE",
    "QUOTATION",
    "ORDER",
    "AUFTRAG",
    "AUFTRAGSBESTATIGUNG",
    "BESTELLUNG",
    "INVOICE",
    "RECHNUNG",
    "SCHLUSSRECHNUNG",
    "ABSCHLAGSRECHNUNG",
    "RECEIPT",
    "QUITTUNG",
    "DELIVERY",
    "LIEFERSCHEIN",
    "MINUTES",
    "PROTOKOLL",
    "CONTRACT",
    "VERTRAG",
    "WERKVERTRAG",
    "REPORT",
    "BERICHT",
    "REMINDER",
    "MAHNUNG",
    "ZAHLUNGSERINNERUNG",
    "SURVEY",
    "SCHEDULE",
    "HANDOVER",
    "ABNAHMEPROTOKOLL",
    "UBERGABEPROTOKOLL",
    "CERTIFICATE",
    "PROPOSAL",
    "STATEMENT",
    "CONFIRMATION",
    "AGENDA",
    "WARRANTY",
    "PERMIT",
    "NOTE",
    "NOTES",
    "NOTIZ",
];

/// The short lines a file begins with, without what its name says already.
fn begins(text: &str, name: &str) -> Vec<String> {
    let named = plain(name);
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(BEGIN)
        .filter(|line| line.chars().count() <= 90)
        .filter(|line| {
            let key = plain(line);
            !key.is_empty() && !holds(&named, &key) && line.chars().any(char::is_alphabetic)
        })
        .map(str::to_owned)
        .collect()
}

/// What each paper is: the line that says so, not the letterhead, which many of them share, and
/// not the name that was asked for.
fn titled(items: &mut [Item], names: &[String]) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for item in items.iter() {
        let lines: BTreeSet<String> = item.begins.iter().flat_map(|line| words_of(line)).collect();
        for word in lines {
            *seen.entry(word).or_default() += 1;
        }
    }
    let many = (items.len() / 6).max(4);
    for item in items {
        let mut best: Vec<(i32, String)> = Vec::new();
        let mut opens: Vec<String> = Vec::new();
        for (at, line) in std::mem::take(&mut item.begins).iter().enumerate() {
            let words = words_of(line);
            let first = words
                .iter()
                .take(3)
                .any(|word| PAPERS.contains(&word.as_str()));
            let paper = first && words.len() <= 8;
            let shared = words.iter().filter(|word| seen[*word] > many).count();
            let asked = plain(line);
            if !paper && (shared * 2 > words.len() || names.iter().any(|name| holds(&asked, name)))
            {
                continue;
            }
            opens.push(tidy(line));
            // A greeting or a cell of a table says something of the file, but not what it is.
            let title = !line.ends_with(',') && !line.contains(" = ");
            if !title && !plant("gather-greeting-as-title") {
                continue;
            }
            let heading = line.starts_with('#');
            let score =
                i32::from(paper) * 40 + i32::from(heading) * 25 - i32::try_from(at).unwrap_or(0);
            best.push((score, tidy(line)));
        }
        best.sort_by_key(|(score, _)| -score);
        if item.head.is_empty()
            && let Some((_, line)) = best.first()
        {
            item.head = cut(line, HEAD);
        }
        if item.line.is_empty() {
            opens.retain(|line| !item.head.contains(line.as_str()));
            opens.truncate(OPENS);
            item.opens = cut(&opens.join(" / "), LINE);
        }
    }
}

fn words_of(line: &str) -> Vec<String> {
    plain(line).split(' ').map(str::to_owned).collect()
}

fn tidy(line: &str) -> String {
    let clean: String = line
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let clean = clean.trim_start_matches(['#', '>', '*', '-', ' ']);
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first line that holds a name.
fn naming(text: &str, keys: &[String]) -> String {
    let line = named_in(text, keys);
    // Who a mail is from stands before it already; its address says whose they are.
    if let Some(from) = line.strip_prefix("From: ") {
        let address = from
            .split_once('<')
            .and_then(|(_, rest)| rest.split_once('>'));
        return address.map_or(line.clone(), |(address, _)| address.to_owned());
    }
    line
}

/// The first line that holds a name, or the two it is broken over.
fn named_in(text: &str, keys: &[String]) -> String {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let found = |line: &str| {
        let line = plain(line);
        keys.iter().any(|key| holds(&line, key))
    };
    if let Some(line) = lines.iter().find(|line| found(line)) {
        return around(&tidy(line), keys);
    }
    lines
        .windows(2)
        .map(|two| two.join(" "))
        .find(|line| found(line))
        .map(|line| around(&tidy(&line), keys))
        .unwrap_or_default()
}

/// As much of a long line as shows the name with what stands about it.
fn around(line: &str, keys: &[String]) -> String {
    if line.chars().count() <= LINE {
        return line.to_owned();
    }
    let words: Vec<&str> = line.split(' ').collect();
    let at = (0..words.len())
        .find(|&i| {
            let rest = plain(&words[i..words.len().min(i + 8)].join(" "));
            keys.iter().any(|key| rest.starts_with(key.as_str()))
        })
        .unwrap_or(0);
    let from = at.saturating_sub(8);
    let part = cut(&words[from..].join(" "), LINE);
    if from > 0 {
        format!("… {part}")
    } else {
        part
    }
}

fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let short: String = text.chars().take(most).collect();
    let end = short.rfind(' ').filter(|at| *at > most / 2);
    format!("{}…", &short[..end.unwrap_or(short.len())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_names_and_hosts_need_a_reference_in_a_further_file() {
        use ties::{Candidate, Sort};
        let files = |ids: &[u8]| {
            ids.iter()
                .map(|n| (vec![], vec![*n]))
                .collect::<BTreeSet<At>>()
        };
        let mut bound = Vec::new();
        let mut looked = HashMap::new();
        for (sort, text, third) in [
            (Sort::Code, "PX-671", 3),
            (Sort::Code, "2010-2011", 5),
            (Sort::Alias, "AHC", 3),
            (Sort::Alias, "AHM", 4),
            (Sort::Host, "alpha.example", 4),
        ] {
            bound.push(Candidate {
                text: text.into(),
                sort,
                seen: 2,
                telling: true,
            });
            looked.insert(text.to_string(), files(&[1, 2, third]));
        }
        let offered = suggestions(&bound, &looked, &files(&[1, 2]), &BTreeSet::new());
        assert_eq!(offered, BTreeSet::from(["PX-671".into(), "AHC".into()]));
    }

    #[test]
    fn numbers_of_projects_are_told_from_days_times_and_pages() {
        for clear in [
            "KD-4711",
            "P1187-B",
            "2024-017",
            "2024-017-A",
            "123/25-K",
            "113/2025",
            "2024-R0692",
        ] {
            assert!(reference(clear, false), "{clear}");
        }
        for beside in ["24K03", "HC-2041", "PR-2025-17", "123/25", "10234-0012"] {
            assert!(reference(beside, true), "{beside}");
            assert!(!reference(beside, false), "{beside}");
        }
        for none in [
            "19h30",
            "14H05",
            "2010-2011",
            "2010/11",
            "2018-xx-xx",
            "04-Mar-2024",
            "Summer-2016",
            "639-2",
            "292-318",
            "WGS84",
            "COVID-19",
        ] {
            assert!(!reference(none, true), "{none}");
        }
    }

    #[test]
    fn what_waits_is_no_failure_and_none_of_both_is_a_file_without_words() {
        for (outcome, text, pages, wanted) in [
            ("full", Some(9), [0, 0], None),
            // A photo no page of which was looked at, one that was, and one that cannot be.
            ("no-text", Some(0), [1, 0], Some(Lacks::Waits)),
            ("no-text", Some(0), [0, 0], Some(Lacks::Words)),
            ("no-text", Some(0), [0, 1], Some(Lacks::Unread)),
            // Pages of a document that has words beside them.
            ("full", Some(9), [1, 1], Some(Lacks::Waits)),
            ("full", Some(9), [0, 1], Some(Lacks::Unread)),
            ("waiting", None, [0, 0], Some(Lacks::Waits)),
            ("waiting", Some(9), [0, 0], Some(Lacks::Waits)),
            ("failed zip", Some(0), [0, 0], Some(Lacks::Unread)),
            ("cut 5", Some(9), [0, 0], Some(Lacks::Unread)),
            ("not on this machine", None, [0, 0], Some(Lacks::Unread)),
            ("unread-kind", None, [0, 0], Some(Lacks::Kind)),
        ] {
            assert_eq!(lacks(outcome, pages, text), wanted, "{outcome}");
        }
    }

    #[test]
    fn a_name_is_held_as_whole_words_whatever_stands_between_them() {
        let text = plain("Offer for HARBOUR-Clinic, 3rd floor");
        assert!(holds(&text, &plain("Harbour Clinic")));
        assert!(!holds(&text, &plain("Harbour Clin")));
        assert!(!holds(&plain("New harbours"), &plain("harbour")));
    }

    #[test]
    fn a_code_is_short_and_the_same_again() {
        let one = code(b"/home/a/Documents", b"b/Offer.pdf");
        assert_eq!(one.len(), 6);
        assert_eq!(one, code(b"/home/a/Documents", b"b/Offer.pdf"));
        assert_ne!(one, code(b"/home/a/Documents/b", b"Offer.pdf"));
    }

    #[test]
    fn a_long_line_is_shown_around_the_name() {
        let line = format!("{} Harbour Clinic wants the desks", "word ".repeat(60));
        let shown = around(&line, &[plain("Harbour Clinic")]);
        assert!(shown.contains("Harbour Clinic wants"), "{shown}");
        assert!(shown.chars().count() <= LINE + 3);
    }

    #[test]
    fn a_name_broken_over_two_lines_is_found() {
        assert_eq!(
            named_in(
                "To the\nHarbour\nClinic Ltd\nDear",
                &[plain("harbour clinic")]
            ),
            "Harbour Clinic Ltd"
        );
    }
}
