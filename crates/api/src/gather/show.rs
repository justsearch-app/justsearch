//! What an assistant found, laid out for the person: which files, in which order, under which
//! headings. It names files by their codes; days, headings and order are worked out here, so that
//! it writes little and forgets nothing.
use super::draft::{Draft, Key, Line, short};
use super::{At, Day, GatherRequest, Item, Place, find_code, gather, in_order, iso, opened};
use crate::{SearchError, SearchIndex, usage};
use jsr_engine::plant;
use jsr_settings::spaces::{Bytes, Form, Group, Kept, Made, Said, Sorted, Space, Spot, View};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Cards in one Space.
pub const CARDS: usize = jsr_settings::spaces::FILES;
/// So many headings are taken in at a glance; more make the periods longer.
const PARTS: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Periods {
    /// As long as leaves a few of them.
    #[default]
    Date,
    Month,
    Quarter,
    Year,
    None,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub item: Item,
    pub day: Option<Day>,
    pub note: String,
    pub page: Option<u32>,
    pub line: Option<u32>,
    /// It stays as it was, for the index has no such file. The assistant is not told which it is.
    pub(super) away: Option<Kept>,
    /// The card as it is saved already. What nobody says otherwise stays, such as how far the
    /// person read the file.
    pub(super) saved: Option<Kept>,
}

#[derive(Clone, Debug)]
pub struct Part {
    /// Empty where the files stand under no heading.
    pub name: String,
    pub(super) cards: Vec<Card>,
}

impl Part {
    /// Those whose files the index has.
    pub fn cards(&self) -> impl Iterator<Item = &Card> {
        self.cards.iter().filter(|card| card.away.is_none())
    }
}

#[derive(Clone, Debug)]
pub struct Shown {
    pub title: String,
    pub parts: Vec<Part>,
    /// What stood in place of a day and is none, each with the code of its file.
    pub odd: Vec<(String, String)>,
    /// The codes of the files whose note was too long and ends early.
    pub long: Vec<String>,
    /// The codes of the files that say no day anywhere and were given one.
    pub given: Vec<String>,
    /// Under a heading of its own the files were given in another order than that of their days.
    pub reordered: bool,
    /// The periods that were asked for.
    pub(super) sorted: Option<Sorted>,
}

impl Shown {
    pub fn cards(&self) -> impl Iterator<Item = &Card> {
        self.parts.iter().flat_map(Part::cards)
    }

    /// How many cards stay as they were because the index does not have their files.
    pub fn away(&self) -> usize {
        let cards = self.parts.iter().flat_map(|part| &part.cards);
        cards.filter(|card| card.away.is_some()).count()
    }
}

fn key(item: &Item) -> Key {
    (
        item.code.get(..6).unwrap_or(&item.code).to_owned(),
        item.mail,
    )
}

/// What the person is to see, or what the assistant has to correct. All or nothing: a Space with
/// something missing would look complete.
pub fn lay_out(index: &SearchIndex, asked: &Draft) -> Result<Shown, SearchError> {
    if !asked.says() {
        return Err(usage(
            "give files, or names to take everything gather lists for them",
        ));
    }
    let mut rows = Vec::new();
    if !asked.names.is_empty() || asked.narrowed() && (asked.lines.is_empty() || asked.also) {
        let found = gather(
            index,
            &GatherRequest {
                names: asked.names.clone(),
                inside: asked.inside.clone(),
                in_hex: asked.in_hex.clone(),
                kinds: asked.kinds.clone(),
                known: Vec::new(),
                day_from: asked.day_from.clone(),
                day_to: asked.day_to.clone(),
            },
        )?;
        if found.cut {
            return Err(usage(
                "these names stand in more files than gather lists. Name the files instead",
            ));
        }
        rows = found.items;
    }
    rows.retain(|item| {
        let (file, mail) = key(item);
        !asked.without.contains(&(file.clone(), mail)) && !asked.without.contains(&(file, None))
    });
    let have: BTreeSet<_> = rows.iter().map(key).collect();
    let extra: Vec<&Line> = asked
        .lines
        .iter()
        .filter(|line| !have.contains(&(line.file.clone(), line.mail)))
        .collect();
    rows.extend(named(index, &extra)?);
    arrange(asked, rows, true)
}

impl Shown {
    /// The window already holds the chosen rows. Looking up their short codes again could
    /// bring a different file from a later reading.
    pub fn collected(title: String, rows: Vec<Item>) -> Result<Self, SearchError> {
        arrange(
            &Draft {
                title,
                ..Default::default()
            },
            rows,
            false,
        )
    }
}

fn arrange(asked: &Draft, mut rows: Vec<Item>, for_assistant: bool) -> Result<Shown, SearchError> {
    in_order(&mut rows);

    let mut said: HashMap<Key, Line> = HashMap::new();
    let mut order: Vec<Option<String>> = asked.headings.iter().cloned().map(Some).collect();
    for line in asked.lines.iter().cloned() {
        if !order.contains(&line.heading) {
            order.push(line.heading.clone());
        }
        // The person can have put a file there twice.
        said.entry(line.key()).or_insert(line);
    }
    let mut cards: Vec<(Option<String>, Card)> = Vec::new();
    let mut had = BTreeSet::new();
    let mut given = Vec::new();
    for item in rows {
        if for_assistant && !had.insert(key(&item)) {
            continue;
        }
        let line = said.remove(&key(&item)).unwrap_or_default();
        let saved = asked.saved.get(&key(&item)).cloned();
        let guess = item.day.day.filter(|_| !plant("show-without-days"));
        if line.day.is_some() && item.day.day.is_none() {
            given.push(line.file.clone());
        }
        cards.push((
            line.heading,
            Card {
                day: line.day.or(guess.filter(|_| !line.dayless)),
                // The person collected it themselves: a note there would pass for their own words.
                note: if line.note.is_empty()
                    && !line.saved
                    && (for_assistant || plant("collect-writes-notes"))
                {
                    own_words(&item)
                } else {
                    line.note
                },
                page: line.page,
                line: line.line.or_else(|| {
                    let first = item.lines.filter(|_| saved.is_none());
                    let first = first.map(|(from, _)| from);
                    first.and_then(|from| u32::try_from(from).ok())
                }),
                item,
                away: None,
                saved,
            },
        ));
    }
    let left = asked.left.iter().map(|(heading, kept)| {
        let card = Card {
            item: Item::default(),
            day: day_of(kept),
            note: String::new(),
            page: None,
            line: None,
            away: Some(kept.clone()),
            saved: None,
        };
        let lost = plant("show-heading-lost-while-away");
        (heading.clone().filter(|_| !lost), card)
    });
    cards.extend(left);
    if cards.is_empty() {
        return Err(usage("nothing is left to show"));
    }
    let many = cards.len();
    if many > CARDS {
        return Err(usage(format!(
            "these are {many} files and a Space holds {CARDS}. Make one for each part, such as each year with day_from and day_to"
        )));
    }
    cards.sort_by_key(|(_, card)| in_day_order(card.day));
    // Asked for by date, the days decide, also where the assistant gave headings.
    let own = !asked.timed
        && asked.by.is_none_or(|by| by == Periods::None)
        && order.iter().any(Option::is_some);
    let by = asked.by.or(asked.rest).unwrap_or_default();
    let sorted = match by {
        _ if own => None,
        Periods::Month => Some(Sorted::Month),
        Periods::Quarter => Some(Sorted::Quarter),
        Periods::Year => Some(Sorted::Year),
        Periods::Date | Periods::None => None,
    };
    let mut last = HashMap::new();
    let reordered = own
        && asked.lines.iter().any(|line| {
            let is = |(_, card): &&(_, Card)| {
                card.away.is_none() && key(&card.item) == (line.file.clone(), line.mail)
            };
            let Some((_, card)) = cards.iter().find(is) else {
                return false;
            };
            let day = in_day_order(card.day);
            let before = last.insert(&line.heading, day);
            line.heading.is_some() && before.is_some_and(|before| before > day)
        });
    let all = |cards: Vec<Card>| periods(cards, by);
    let parts = if own {
        // Its headings in its order; what stands under none comes after them, by its days.
        order.retain(Option::is_some);
        let mut parts: Vec<Part> = order
            .into_iter()
            .map(|heading| {
                let of = cards.iter().filter(|(own, _)| *own == heading);
                Part {
                    cards: of.map(|(_, card)| card.clone()).collect(),
                    name: heading.unwrap_or_default(),
                }
            })
            .filter(|part| !part.cards.is_empty())
            .collect();
        let rest = cards.into_iter().filter(|(own, _)| own.is_none());
        for part in all(rest.map(|(_, card)| card).collect()) {
            match parts.iter_mut().find(|had| had.name == part.name) {
                Some(had) => {
                    had.cards.extend(part.cards);
                    had.cards.sort_by_key(|card| in_day_order(card.day));
                }
                None => parts.push(part),
            }
        }
        parts
    } else {
        all(cards.into_iter().map(|(_, card)| card).collect())
    };
    Ok(Shown {
        title: asked.title.clone(),
        parts,
        odd: asked.odd(),
        long: asked.long(),
        given,
        reordered,
        sorted,
    })
}

/// The day a card was said to be of.
pub(super) fn day_of(kept: &Kept) -> Option<Day> {
    let day = kept.said.as_ref()?.day.as_deref()?;
    match day.len() {
        7 => iso(&format!("{day}-01")).map(|(y, m, _)| (y, m, 0)),
        _ => iso(day),
    }
}

/// What a card says where the assistant said nothing: a mail its subject, and a paper called
/// "print (2).pdf" or "773506.pdf" its own first line.
fn own_words(item: &Item) -> String {
    const EMPTY: &[&str] = &[
        "SCAN",
        "SCANS",
        "PRINT",
        "DOCUMENT",
        "DOKUMENT",
        "DOC",
        "IMAGE",
        "IMG",
        "BILD",
        "PICTURE",
        "PHOTO",
        "FOTO",
        "DOWNLOAD",
        "MESSAGE",
        "NACHRICHT",
        "MAIL",
        "UNTITLED",
        "UNBENANNT",
        "ARCHIVE",
        "ARCHIV",
        "FILE",
        "DATEI",
        "COPY",
        "KOPIE",
        "NEW",
        "NEU",
        "FINAL",
        "PAGE",
        "SEITE",
        "ATTACHMENT",
        "ANHANG",
        "MSG",
        "MFP",
        "DSC",
        "MICROSOFT",
        "WORD",
    ];
    let name = String::from_utf8_lossy(&item.path);
    let name = name.rsplit('/').next().unwrap_or_default();
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let telling = super::plain(stem)
        .split(|c: char| !c.is_alphabetic())
        .any(|word| word.chars().count() > 2 && !EMPTY.contains(&word));
    if telling && item.mail.is_none() {
        return String::new();
    }
    short(&item.head)
}

pub(super) fn in_day_order(day: Option<Day>) -> (bool, Option<Day>) {
    let day = day.map(|(y, m, d)| (y, m, if d == 0 { 32 } else { d }));
    (day.is_none(), day)
}

/// The files with these codes. What is not in the index is said, with the same words whether it
/// is not there or was left out of Search.
fn named(index: &SearchIndex, wanted: &[&Line]) -> Result<Vec<Item>, SearchError> {
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let codes: BTreeSet<String> = wanted.iter().map(|line| line.file.clone()).collect();
    let found = find_code(index, &codes)?;
    let (mut ats, mut unknown): (BTreeMap<At, Vec<&Line>>, Vec<&str>) = Default::default();
    for line in wanted {
        match found.get(&line.file).map(Vec::as_slice) {
            Some([at]) => ats.entry(at.clone()).or_default().push(line),
            Some([_, _, ..]) => {
                return Err(usage(format!(
                    "two files share the code {}. Leave it out and tell the person its path",
                    line.file
                )));
            }
            _ => unknown.push(&line.file),
        }
    }
    let mut places: HashMap<At, Place> = HashMap::new();
    index.index().visit_places(|folder, path, place| {
        let at = (folder.path.clone(), path);
        if ats.contains_key(&at)
            && let Some(served) = place.served
        {
            let kind = place.kind;
            places.insert(at, Place { kind, served });
        }
    })?;
    let mut out = Vec::new();
    for (at, lines) in &ats {
        let one = match places.get(at) {
            Some(place) => opened(index, at, place)?,
            None => None,
        };
        let Some(one) = one else {
            unknown.extend(lines.iter().map(|line| line.file.as_str()));
            continue;
        };
        let all = one.lines();
        for line in lines {
            let Some(number) = line.mail else {
                out.push(one.whole(&[]));
                continue;
            };
            match one.mails.iter().find(|mail| mail.number == number) {
                Some(mail) => {
                    out.push(one.mail(mail, &one.own(&all, mail), Vec::new(), &[]));
                }
                None => {
                    return Err(usage(format!("{} holds no mail {number}", line.file)));
                }
            }
        }
    }
    if !unknown.is_empty() {
        return Err(usage(format!(
            "no file has the code {}. Codes come from gather and search",
            unknown.join(", ")
        )));
    }
    Ok(out)
}

/// The day as cards write it.
pub fn written(day: Day) -> String {
    match day {
        (y, m, 0) => format!("{y:04}-{m:02}"),
        (y, m, d) => format!("{y:04}-{m:02}-{d:02}"),
    }
}

impl Shown {
    /// As a Space of its own. The numbers in it hold only within it; `spaces::add` gives the
    /// lasting ones. `by` is the assistant's name for itself.
    pub fn space(&self, by: &str) -> Space {
        // A first place for each card, in rows below its heading. The window, which alone knows
        // how high a card is, lays them out when it shows them for the first time.
        const WIDE: i32 = 300;
        const ACROSS: i32 = 344;
        const DOWN: i32 = 260;
        const ROW: i32 = 4;
        const GAP: i32 = 90;
        let (mut files, mut groups) = (Vec::new(), Vec::new());
        let (mut id, mut top) = (0u64, 0);
        for part in &self.parts {
            let mut cards = Vec::new();
            for (n, card) in part.cards.iter().enumerate() {
                id += 1;
                cards.push(id);
                let n = i32::try_from(n).unwrap_or(0);
                let spot = Spot {
                    x: n % ROW * ACROSS,
                    y: top + n / ROW * DOWN,
                    w: WIDE,
                    h: 236,
                    own: false,
                };
                files.push(match &card.away {
                    Some(kept) => Kept {
                        id,
                        spot: Spot {
                            x: spot.x,
                            y: spot.y,
                            ..kept.spot
                        },
                        // What the person drew stays where they drew it.
                        drawn: Vec::new(),
                        ..kept.clone()
                    },
                    None => card.kept(id, spot),
                });
            }
            let rows = i32::try_from(part.cards.len().div_ceil(ROW as usize)).unwrap_or(1);
            top += rows * DOWN + GAP;
            id += 1;
            if !part.name.is_empty() {
                groups.push(Group {
                    id,
                    name: part.name.clone(),
                    cards,
                });
            }
        }
        let by: String = by.chars().filter(|c| !c.is_control()).take(40).collect();
        Space {
            id: 0,
            name: self.title.clone(),
            files,
            groups,
            links: Vec::new(),
            drawn: Vec::new(),
            made: Some(Made {
                by,
                new: true,
                theirs: false,
                turn: 0,
                sorted: self.sorted,
                beside: None,
            }),
        }
    }
}

impl Card {
    fn kept(&self, id: u64, spot: Spot) -> Kept {
        let said = Said {
            day: self.day.map(written),
            note: self.note.clone(),
        };
        let new = Kept {
            id,
            folder: Bytes(self.item.folder.clone()),
            path: Bytes(self.item.path.clone()),
            fingerprint: Some(self.item.fingerprint.clone()).filter(|print| print.len() == 64),
            size: self.item.size,
            mtime: i64::try_from(self.item.changed).unwrap_or(0),
            view: self.view(None),
            spot,
            passage: None,
            said: (said != Said::default()).then_some(said),
            mail: self
                .item
                .seen
                .clone()
                .filter(|_| !plant("show-mail-as-its-mailbox")),
            drawn: Vec::new(),
            face: None,
        };
        let had = (self.saved.as_ref()).filter(|_| !plant("show-saved-card-written-anew"));
        let Some(had) = had else { return new };
        // As in the window: a mail stands where it stands now, and is no other card for it.
        let file = if new.mail.is_some() { &new } else { had };
        Kept {
            id,
            fingerprint: file.fingerprint.clone(),
            size: file.size,
            mtime: file.mtime,
            mail: file.mail.clone(),
            said: new.said.clone(),
            view: self.view(had.view),
            // It is laid out anew, and only a person makes a card as high as it is.
            spot: Spot {
                x: spot.x,
                y: spot.y,
                own: false,
                ..had.spot
            },
            drawn: if plant("show-takes-the-drawings-along") {
                had.drawn.clone()
            } else {
                Vec::new()
            },
            ..had.clone()
        }
    }

    /// Where it opens: at the page or the line that was given, else where it was read last. The
    /// window takes only what its reader of this kind of file writes itself.
    fn view(&self, had: Option<View>) -> Option<View> {
        /// Shown as tables, each with a sheet, a row and a column.
        const SHEETS: &[&str] = &["xlsx", "xls", "ods", "csv", "tsv"];
        if self.page.is_none() && self.line.is_none() {
            return had;
        }
        let sheet =
            SHEETS.contains(&self.item.kind.as_str()) && !plant("show-workbook-opens-as-pages");
        let form = match self.page {
            _ if sheet => Form::Sheet,
            Some(_) => Form::Pages,
            None => Form::Text,
        };
        let had = had.filter(|had| had.form == form);
        let first = sheet.then_some(1);
        Some(View {
            v: 1,
            form,
            // A row is one of the sheet that was looked at.
            page: self
                .page
                .or(had.and_then(|had| had.page).filter(|_| sheet))
                .or(first),
            line: self.line.or(first),
            column: first,
            top: 0.,
            zoom: had.map_or(0., |had| had.zoom),
        })
    }
}

/// Short, so that a heading fits over a single column of cards.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub(super) fn period(day: Option<Day>, by: Periods) -> String {
    if by == Periods::None {
        return String::new();
    }
    let Some((year, month, _)) = day else {
        return "No date".into();
    };
    let of = |month: u8| MONTHS[usize::from(month.clamp(1, 12)) - 1];
    match by {
        Periods::Year => year.to_string(),
        Periods::Quarter => {
            let first = (month.max(1) - 1) / 3 * 3 + 1;
            format!("{}–{} {year}", of(first), of(first + 2))
        }
        Periods::Month | Periods::Date => format!("{} {year}", of(month)),
        Periods::None => String::new(),
    }
}

/// `cards` in the order of their days, under one heading for each stretch of time.
pub(super) fn periods(cards: Vec<Card>, by: Periods) -> Vec<Part> {
    let count = |by| {
        let names: BTreeSet<String> = cards
            .iter()
            .filter(|card| card.day.is_some())
            .map(|card| period(card.day, by))
            .collect();
        names.len()
    };
    let by = match by {
        Periods::Date if cards.iter().all(|card| card.day.is_none()) => Periods::None,
        Periods::Date => [Periods::Month, Periods::Quarter]
            .into_iter()
            .find(|by| count(*by) <= PARTS)
            .unwrap_or(Periods::Year),
        own => own,
    };
    let mut parts: Vec<Part> = Vec::new();
    for card in cards {
        let name = period(card.day, by);
        match parts.last_mut().filter(|part| part.name == name) {
            Some(part) => part.cards.push(card),
            None => parts.push(Part {
                name,
                cards: vec![card],
            }),
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_are_as_long_as_leaves_a_few() {
        let card = |day| Card {
            item: Item::default(),
            day,
            note: String::new(),
            page: None,
            line: None,
            away: None,
            saved: None,
        };
        let names = |days: &[Option<Day>]| -> Vec<String> {
            let cards = days.iter().map(|day| card(*day)).collect();
            periods(cards, Periods::Date)
                .into_iter()
                .map(|part| part.name)
                .collect()
        };
        assert_eq!(
            names(&[
                Some((2025, 1, 3)),
                Some((2025, 1, 9)),
                Some((2025, 3, 0)),
                None
            ]),
            ["Jan 2025", "Mar 2025", "No date"]
        );
        let long: Vec<_> = (0..24)
            .map(|n| Some((2024 + n / 12, (n % 12) as u8 + 1, 5)))
            .collect();
        assert_eq!(names(&long)[..2], ["Jan–Mar 2024", "Apr–Jun 2024"]);
        assert_eq!(names(&long).len(), 8);
        let years: Vec<_> = (0..30).map(|n| Some((2010 + n, 5, 5))).collect();
        assert_eq!(names(&years).len(), 30);
        assert_eq!(names(&[None, None]), [""]);
    }
}
