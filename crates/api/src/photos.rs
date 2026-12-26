//! Photos asked for by where and when they were taken: "fotos lissabon",
//! "gardasee sommer 2022", "sylt urlaub". The day and the town come from the
//! camera's notes, kept with each picture's reading (extract README, "The
//! day and town of a photo"); no file holds these words.
//!
//! A place name is matched as whole words, "rom" is not Romania. A photo
//! answers only when it holds every telling word of the question: by its
//! town, region, country, island, lake or sea, by its folders and name, or
//! by its day. So "rechnung hannover" finds no photos of Hanover.
use crate::when::{DAY, Window};
use jsr_engine::{kind_words, plant};
use jsr_places::Place;
use std::{
    collections::{BTreeMap, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, Mutex, OnceLock, PoisonError},
};

/// Farther from its nearest town than this, a photo is only in the region.
const TOWN_KM: u32 = 25;
/// Photos remembered between two states of an index; a guess, about 6 MB.
const KEPT: usize = 100_000;

/// What a photo's camera noted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Photo {
    /// Days since 1970 and the minute of that day, by the camera's clock.
    pub(crate) taken: Option<(i64, u16)>,
    pub(crate) place: Option<Arc<Place>>,
    km: u32,
}

impl Photo {
    pub(crate) fn day(&self) -> Option<i64> {
        self.taken.map(|(day, _)| day)
    }

    /// The day it was taken, "2023-10-14".
    pub fn taken(&self) -> Option<String> {
        self.day().map(|day| {
            let (y, m, d) = crate::when::civil(day);
            format!("{y:04}-{m:02}-{d:02}")
        })
    }

    /// Its town and country, "Lisbon, Portugal", or none far from any town.
    pub fn near(&self) -> Option<String> {
        self.place
            .as_ref()
            .filter(|_| self.km <= TOWN_KM)
            .map(|place| format!("{}, {}", place.shown, place.country))
    }

    fn town(&self) -> &[String] {
        match &self.place {
            Some(place) if self.km <= TOWN_KM || plant("photos-far-town") => &place.town,
            _ => &[],
        }
    }
}

/// Day and minute, and town and kilometres, as saved.
type Told = (Option<(i64, u16)>, Option<(u32, u32)>);

/// The saved lines `taken 2023-10-14T12:33` and `near 2267057 3`.
fn told(text: &str) -> Told {
    let mut taken = None;
    let mut near = None;
    for line in text.lines() {
        if let Some(moment) = line.strip_prefix("taken ") {
            let number = |from: usize, to: usize| moment.get(from..to)?.parse::<u32>().ok();
            taken = (|| {
                let day = crate::when::days(
                    i64::from(number(0, 4)?),
                    number(5, 7).filter(|m| (1..=12).contains(m))?,
                    number(8, 10).filter(|d| (1..=31).contains(d))?,
                );
                let minute = number(11, 13)? * 60 + number(14, 16)?;
                Some((day, u16::try_from(minute).ok()?))
            })();
        } else if let Some(place) = line.strip_prefix("near ") {
            near = place
                .split_once(' ')
                .and_then(|(id, km)| Some((id.parse().ok()?, km.parse().ok()?)));
        }
    }
    (taken, near)
}

/// A picture's content and reader: its reading's notes never change.
type Reading = ([u8; 32], u64);
#[derive(Default)]
struct Kept {
    photos: HashMap<Reading, Photo>,
    places: HashMap<u32, Arc<Place>>,
}
static KEEP: OnceLock<Mutex<Kept>> = OnceLock::new();

fn reading(record: &[u8]) -> Option<Reading> {
    let (content, rest) = record.split_first_chunk::<32>()?;
    let mut hash = DefaultHasher::new();
    rest.hash(&mut hash);
    Some((*content, hash.finish()))
}

/// The notes of the pictures whose reader records are given, in that order.
/// Each reading is looked at once while the program runs.
pub(crate) fn of(index: &jsr_engine::Index, records: &[Vec<u8>]) -> jsr_engine::Result<Vec<Photo>> {
    let mut keep = KEEP
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if keep.photos.len() > KEPT {
        keep.photos.clear();
    }
    let mut out = vec![Photo::default(); records.len()];
    let mut unread = Vec::new();
    for (i, record) in records.iter().enumerate() {
        let Some(key) = reading(record) else { continue };
        match keep.photos.get(&key) {
            Some(photo) => out[i] = photo.clone(),
            None => unread.push((i, key)),
        }
    }
    let keys: Vec<Vec<u8>> = unread.iter().map(|&(i, _)| records[i].clone()).collect();
    let mut unnamed = Vec::with_capacity(unread.len());
    for ((i, key), field) in unread
        .into_iter()
        .zip(index.saved_fields(&keys, "field-photo")?)
    {
        let (taken, near) = field.map(|text| told(&text)).unwrap_or_default();
        out[i] = Photo {
            taken,
            place: None,
            km: near.map_or(0, |(_, km)| km),
        };
        unnamed.push((i, key, near.map(|(id, _)| id)));
    }
    let new: Vec<u32> = unnamed
        .iter()
        .filter_map(|(.., id)| *id)
        .filter(|id| !keep.places.contains_key(id))
        .collect();
    if !new.is_empty() {
        for (id, place) in jsr_places::places(new) {
            keep.places.insert(id, Arc::new(place));
        }
    }
    for (i, key, id) in unnamed {
        out[i].place = id.and_then(|id| keep.places.get(&id).cloned());
        keep.photos.insert(key, out[i].clone());
    }
    Ok(out)
}

/// Words of a journey, which its photos show and no camera notes.
const JOURNEYS: &[&str] = &[
    "URLAUB",
    "REISE",
    "FERIEN",
    "AUSFLUG",
    "KURZTRIP",
    "STÄDTETRIP",
    "STÄDTEREISE",
    "ROADTRIP",
    "KLASSENFAHRT",
    "RUNDREISE",
    "SOMMERURLAUB",
    "WINTERURLAUB",
    "SKIURLAUB",
    "STRANDURLAUB",
    "TRIP",
    "HOLIDAY",
    "HOLIDAYS",
    "VACATION",
    "TRAVEL",
    "TRAVELS",
    "JOURNEY",
    "GETAWAY",
    "VISIT",
    "VACANCES",
    "VOYAGE",
    "SÉJOUR",
    "VACACIONES",
    "VIAJE",
    "VACANZE",
    "VACANZA",
    "VIAGGIO",
    "VAKANTIE",
    "REIS",
    "FÉRIAS",
    "VIAGEM",
    "WAKACJE",
    "WYCIECZKA",
];

/// First words shared by towns that have nothing else in common.
const OPENINGS: &[&str] = &[
    "SAINT", "SAINTE", "SANKT", "SANTA", "SANTO", "GREAT", "GROSS", "KLEIN", "LITTLE", "UPPER",
    "LOWER", "OBER", "UNTER", "NORTH", "SOUTH", "VILLA", "MONTE", "PORTO", "PUERTO", "CASTEL",
    "BEACH", "LAKE",
];

/// The time of a photo asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Time {
    /// First day, and the day after the last.
    Days(i64, i64),
    /// A month named without its year: of every year.
    Month(u32),
    /// A season by its first month in the north, of a year or of every year.
    /// "winter 2022" is the one that began in 2022 or the one that ended.
    Season(u32, Option<i64>),
    /// A feast named without its year.
    Feast(String),
}

impl Time {
    /// `south` is known of a photo with a place.
    fn holds(&self, day: i64, south: bool) -> bool {
        let (year, month, _) = crate::when::civil(day);
        match self {
            Self::Days(from, to) => (*from..*to).contains(&day),
            Self::Month(asked) => month == *asked,
            Self::Season(first, asked) => {
                let first = if south && !plant("photos-seasons-of-the-north") {
                    (first + 5) % 12 + 1
                } else {
                    *first
                };
                let since = (month + 12 - first) % 12;
                since < 3
                    && asked.is_none_or(|asked| {
                        year == asked || since > 0 && first == 12 && year == asked + 1
                    })
            }
            // New Year's Eve lasts into the next year.
            Self::Feast(word) => [year, year - 1]
                .into_iter()
                .filter_map(|year| feast(word, year))
                .any(|(from, to)| (from..to).contains(&day)),
        }
    }
}

struct Word {
    /// As names are compared, and as places are.
    display: String,
    place: String,
    /// It must be held by a photo that answers.
    telling: bool,
    journey: bool,
}

/// A question read as one for photos.
pub(crate) struct Asked {
    words: Vec<Word>,
    time: Option<Time>,
    /// A season or a feast with its year, "sommer 2022": photos answer it
    /// even where no word asks for pictures.
    seasonal: bool,
    /// A word such as "fotos" asks for pictures.
    pub(crate) pictures: bool,
    /// No file holds the words. Then photos of a mere year or month answer
    /// it by themselves, "2021", which else asks for papers.
    pub(crate) unanswered: bool,
}

/// The days around a feast of a year.
fn feast(word: &str, year: i64) -> Option<(i64, i64)> {
    let days = crate::when::days;
    Some(match word {
        "christmas" | "xmas" | "weihnachten" | "noël" | "noel" | "navidad" | "natale" | "natal"
        | "kerst" | "kerstmis" => (days(year, 12, 20), days(year, 12, 29)),
        "silvester" | "sylvester" => (days(year, 12, 30), days(year + 1, 1, 2)),
        "halloween" => (days(year, 10, 30), days(year, 11, 2)),
        "easter" | "ostern" | "pâques" | "pasqua" | "pascua" | "páscoa" | "pasen" => {
            // Gauss's rule for the Sunday, in Lichtenberg's form.
            let k = year / 100;
            let m = 15 + (3 * k + 3) / 4 - (8 * k + 13) / 25;
            let s = 2 - (3 * k + 3) / 4;
            let a = year % 19;
            let d = (19 * a + m) % 30;
            let r = (d + a / 11) / 29;
            let og = 21 + d - r;
            let sz = 7 - (year + year / 4 + s) % 7;
            let oe = 7 - (og - sz) % 7;
            let sunday = days(year, 3, 1) + og + oe - 1;
            (sunday - 3, sunday + 2)
        }
        _ => return None,
    })
}

/// The season a word names, by its first month.
fn season(word: &str) -> Option<u32> {
    Some(match word {
        "spring" | "frühling" | "fruehling" | "frühjahr" | "fruehjahr" | "printemps"
        | "primavera" | "lente" | "wiosna" => 3,
        "summer" | "sommer" | "été" | "verano" | "estate" | "zomer" | "lato" | "verão" => 6,
        "autumn" | "fall" | "herbst" | "automne" | "otoño" | "autunno" | "herfst" | "jesień"
        | "outono" => 9,
        "winter" | "hiver" | "invierno" | "inverno" | "zima" => 12,
        _ => return None,
    })
}

impl Asked {
    /// `window` is the time a phrase or a month with its year names;
    /// `day` a single date, and `this_year` the latest year that can be one.
    pub(crate) fn read(
        key: &str,
        window: Option<&Window>,
        day: Option<i64>,
        this_year: i64,
    ) -> Option<Self> {
        let parts: Vec<&str> = key
            .split(|c: char| !c.is_alphanumeric())
            .filter(|part| !part.is_empty())
            .collect();
        if parts.is_empty() || parts.len() > 64 {
            return None;
        }
        let lower: Vec<String> = parts.iter().map(|part| part.to_lowercase()).collect();
        let number = |word: &str| word.bytes().all(|b| b.is_ascii_digit());
        let named_month =
            |word: &str| crate::when::month(word).is_some() || crate::discovery::names_month(word);
        let mut said = vec![false; parts.len()];
        let mut time = None;
        let mut seasonal = false;
        if let Some(day) = day {
            time = Some(Time::Days(day, day + 1));
            for (said, word) in said.iter_mut().zip(&lower) {
                *said = number(word) || named_month(word);
            }
        } else if let Some(window) = window {
            let first = window.from.div_euclid(DAY) as i64;
            time = Some(if window.bare_month {
                Time::Month(crate::when::civil(first).1)
            } else {
                Time::Days(first, window.to.div_euclid(DAY) as i64)
            });
            for (said, word) in said.iter_mut().zip(&lower) {
                // "10/2023" is one word of the window and two here.
                *said = window.names(word)
                    || !window.bare_month
                        && window
                            .words
                            .iter()
                            .any(|w| w.contains(word.as_str()) && number(word));
            }
        } else {
            let years: Vec<(usize, i64)> = lower
                .iter()
                .enumerate()
                .filter(|(_, word)| word.len() == 4 && number(word))
                .filter_map(|(i, word)| Some((i, word.parse().ok()?)))
                .filter(|(_, year)| (1990..=this_year).contains(year))
                .collect();
            if let [(at, year)] = years[..] {
                let days = crate::when::days;
                said[at] = true;
                time = Some(Time::Days(days(year, 1, 1), days(year + 1, 1, 1)));
                let beside = [at.checked_sub(1), Some(at + 1)];
                for i in beside.into_iter().flatten().filter(|&i| i < parts.len()) {
                    if let Some((from, to)) = feast(&lower[i], year) {
                        said[i] = true;
                        seasonal = true;
                        time = Some(Time::Days(from, to));
                        break;
                    }
                    let Some(first) = season(&lower[i]) else {
                        continue;
                    };
                    said[i] = true;
                    seasonal = true;
                    time = Some(Time::Season(first, Some(year)));
                    break;
                }
            }
        }
        // "fotos winter madrid": of every year. Only where pictures are asked,
        // as "fall" is another word too.
        if time.is_none()
            && parts.iter().any(|part| crate::names::picture_word(part))
            && !plant("photos-seasons-need-a-year")
        {
            for (i, word) in lower.iter().enumerate() {
                // A Dutch spring is a Spanish lens, an Italian summer an English estate.
                if matches!(word.as_str(), "lente" | "estate" | "natal") {
                    continue;
                }
                time = match season(word) {
                    Some(first) => Some(Time::Season(first, None)),
                    None => feast(word, this_year).map(|_| Time::Feast(word.clone())),
                };
                if time.is_some() {
                    said[i] = true;
                    break;
                }
            }
        }
        let mut pictures = false;
        let words = parts
            .iter()
            .zip(said)
            .map(|(part, said)| {
                let picture = crate::names::picture_word(part);
                pictures |= picture;
                Word {
                    display: (*part).to_owned(),
                    place: jsr_places::key(part),
                    telling: !said && !picture && !crate::kinds::little(part),
                    journey: JOURNEYS.contains(part) && !plant("photos-journeys-required"),
                }
            })
            .collect();
        Some(Self {
            words,
            time,
            seasonal,
            pictures,
            unanswered: false,
        })
    }

    /// The words of the question that `names` hold, as bits: the words of
    /// each whole name standing together in it.
    fn held(&self, names: &[String], town: bool) -> u64 {
        let mut held = 0u64;
        for from in 0..self.words.len() {
            let mut phrase = String::new();
            for to in from..self.words.len().min(from + 6) {
                if to > from {
                    phrase.push(' ');
                }
                phrase.push_str(&self.words[to].place);
                let at = names.partition_point(|name| name < &phrase);
                let next = names.get(at);
                let whole = next == Some(&phrase);
                // "garmisch" for Garmisch-Partenkirchen, "freiburg".
                let opens = town
                    && phrase.len() >= 5
                    && !OPENINGS.contains(&phrase.as_str())
                    && names[at..]
                        .iter()
                        .take_while(|name| name.starts_with(&phrase))
                        .any(|name| name.as_bytes().get(phrase.len()) == Some(&b' '));
                if whole
                    || opens
                    || plant("photos-inside-names") && next.is_some_and(|n| n.starts_with(&phrase))
                {
                    for bit in from..=to {
                        held |= 1 << bit;
                    }
                }
            }
        }
        held
    }

    /// Which of `photos` answer: those holding every telling word, one of
    /// them by the camera's notes. Newest first.
    pub(crate) fn answers<'p, T>(
        &self,
        photos: impl Iterator<Item = (T, Option<&'p Photo>, &'p str, Option<i64>, i128)>,
    ) -> Vec<T> {
        let bits = |wanted: &dyn Fn(&Word) -> bool| {
            self.words
                .iter()
                .enumerate()
                .filter(|(_, word)| wanted(word))
                .fold(0u64, |all, (i, _)| all | 1 << i)
        };
        let telling = bits(&|word| word.telling);
        // "april 2021" or a day is precise enough to bring its photos behind
        // the papers, which nearly always hold a month's name somewhere.
        let precise = matches!(self.time, Some(Time::Days(from, to)) if to - from <= 31)
            && !plant("photos-month-only-unanswered");
        let alone = (self.unanswered || precise) && telling == 0;
        let time_asks = self.time.is_some() && (self.pictures || alone) || self.seasonal;
        let journeys = bits(&|word| word.journey);
        // One word of a place's name, "la" or "am", is no place.
        let tells = |held: u64| {
            held & telling != 0
                && self.words.iter().enumerate().any(|(i, word)| {
                    held & telling & (1 << i) != 0
                        // Two signs can be a town: 香港.
                        && word.place.len() >= if self.pictures { 2 } else { 3 }
                        && !word.place.bytes().all(|b| b.is_ascii_digit())
                })
        };
        let mut places: BTreeMap<(*const Place, bool), u64> = BTreeMap::new();
        let mut found = Vec::new();
        let mut most = 0;
        for (item, photo, path, named_day, changed) in photos {
            let day = photo.and_then(Photo::day).or(named_day);
            let south = photo
                .and_then(|photo| photo.place.as_ref())
                .is_some_and(|place| place.south);
            if let Some(time) = &self.time
                && !day.is_some_and(|day| time.holds(day, south))
            {
                continue;
            }
            let placed = photo.map_or(0, |photo| {
                let Some(place) = &photo.place else { return 0 };
                let town = photo.town();
                *places
                    .entry((Arc::as_ptr(place), town.is_empty()))
                    .or_insert_with(|| self.held(town, true) | self.held(&place.around, false))
            });
            let by_place = tells(placed);
            if !by_place && !time_asks {
                continue;
            }
            let placed = if by_place { placed } else { 0 };
            let missing = telling & !placed;
            let missing = self
                .words
                .iter()
                .enumerate()
                .filter(|(i, _)| missing & (1 << i) != 0)
                .filter(|(_, word)| !crate::names::holds_word(path, &word.display))
                .fold(0u64, |all, (i, _)| all | 1 << i);
            if missing & !journeys != 0 && !plant("photos-share-a-word") {
                continue;
            }
            // "la palma" is the island before Palma de Mallorca.
            let words = placed.count_ones();
            most = most.max(words);
            let minute = photo.and_then(|p| p.taken).map_or(0, |(_, minute)| minute);
            found.push((words, (day, minute, changed), item));
        }
        found.retain(|(words, ..)| *words == most);
        found.sort_by_key(|(_, when, _)| std::cmp::Reverse(*when));
        found.into_iter().map(|(.., item)| item).collect()
    }
}

/// Whether a question may be one for a place or a time of photos at all:
/// it holds no word asking for files of another kind.
pub(crate) fn may_ask(key: &str) -> bool {
    key.split_whitespace().all(|word| {
        crate::names::picture_word(word)
            || crate::kinds::little(word)
            || !kind_words::is_kind_word(word)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(lat: f64, lon: f64, day: (i64, u32, u32)) -> Photo {
        let near = jsr_places::nearest(lat, lon).unwrap();
        Photo {
            taken: Some((crate::when::days(day.0, day.1, day.2), 600)),
            place: jsr_places::places([near.id]).remove(&near.id).map(Arc::new),
            km: near.km,
        }
    }

    fn found(question: &str, folders: &str) -> Vec<&'static str> {
        let photos = [
            ("lisbon", photo(38.7119, -9.1303, (2023, 10, 14))),
            ("garda", photo(45.7640, 10.8090, (2022, 7, 3))),
            ("rome", photo(41.8902, 12.4922, (2019, 12, 27))),
            ("bucharest", photo(44.4268, 26.1025, (2021, 5, 1))),
            ("la palma", photo(28.6835, -17.7642, (2020, 1, 5))),
            ("palma", photo(39.5696, 2.6502, (2024, 6, 1))),
            ("hanover", photo(52.3667, 9.7110, (2024, 6, 2))),
            ("sydney", photo(-33.8688, 151.2093, (2021, 7, 20))),
        ];
        let key = crate::names::asked_key(question);
        let folders = folders.to_uppercase();
        let clock = i128::from(crate::when::days(2026, 12, 22)) * DAY;
        let window = crate::when::asked(question, clock, 0);
        Asked::read(&key, window.as_ref(), None, 2026)
            .filter(|_| may_ask(&key))
            .map(|asked| {
                asked.answers(
                    photos
                        .iter()
                        .map(|(name, photo)| (*name, Some(photo), folders.as_str(), None, 0)),
                )
            })
            .unwrap_or_default()
    }

    #[test]
    fn a_place_is_found_by_its_names_as_whole_words() {
        for (question, wanted) in [
            ("fotos lissabon", &["lisbon"][..]),
            ("Lisbonne", &["lisbon"]),
            ("photos from portugal", &["lisbon"]),
            ("bilder vom gardasee", &["garda"]),
            ("lago di garda", &["garda"]),
            ("rom", &["rome"]),
            ("bilder italien", &["garda", "rome"]),
            ("la palma", &["la palma"]),
            ("mallorca urlaub", &["palma"]),
            ("lissabon-urlaub", &["lisbon"]),
            ("hannover linden", &["hanover"]),
            ("niedersachsen", &["hanover"]),
        ] {
            assert_eq!(found(question, ""), wanted, "{question}");
        }
    }

    #[test]
    fn every_other_word_must_be_held() {
        for question in [
            "rechnung hannover",
            "pdf lissabon",
            "lissabon rom",
            "fotos",
            "2023",
            "urlaub 2022",
            "sommer",
            "rechnung sommer 2022",
            "la",
            "fotos hund",
        ] {
            assert_eq!(found(question, ""), Vec::<&str>::new(), "{question}");
        }
        assert_eq!(found("anna lissabon", "Fotos/Anna"), ["lisbon"]);
    }

    #[test]
    fn a_time_narrows_the_photos() {
        for (question, wanted) in [
            ("fotos 2019", &["rome"][..]),
            ("bilder sommer 2022", &["garda"]),
            ("Sommer 2022", &["garda"]),
            ("weihnachten 2019", &["rome"]),
            ("winter 2019 rom", &["rome"]),
            ("fotos winter 2019", &["rome", "la palma"]),
            ("winter 2020", &["la palma"]),
            ("italien 2019", &["rome"]),
            ("italien 2018", &[]),
            ("fotos lissabon im oktober", &["lisbon"]),
            ("fotos lissabon im november", &[]),
            ("fotos winter rom", &["rome"]),
            ("fotos sommer rom", &[]),
            ("fotos winter", &["rome", "la palma", "sydney"]),
            ("fotos sydney winter 2021", &["sydney"]),
            ("fotos sydney sommer", &[]),
            ("bilder weihnachten", &["rome"]),
            ("winter rom", &[]),
            ("photos estate", &[]),
        ] {
            assert_eq!(
                found(question, "")
                    .into_iter()
                    .rev()
                    .take(wanted.len().max(1))
                    .collect::<Vec<_>>(),
                wanted,
                "{question}"
            );
        }
    }

    #[test]
    fn easter_moves() {
        for (year, month, day) in [(2019, 4, 21), (2023, 4, 9), (2024, 3, 31), (2025, 4, 20)] {
            let sunday = crate::when::days(year, month, day);
            assert_eq!(feast("ostern", year), Some((sunday - 3, sunday + 2)));
        }
    }

    #[test]
    fn a_photo_far_from_a_town_is_only_in_its_region() {
        let mut far = photo(45.7640, 10.8090, (2023, 10, 14));
        assert_eq!(far.near().as_deref(), Some("Malcesine, Italy"));
        far.km = 40;
        assert_eq!(far.near(), None);
        let asked = |question: &str| {
            Asked::read(&crate::names::asked_key(question), None, None, 2026)
                .unwrap()
                .answers([((), Some(&far), "", None, 0)].into_iter())
                .len()
        };
        assert_eq!((asked("malcesine"), asked("italien")), (0, 1));
    }

    #[test]
    fn saved_lines_are_read_and_damaged_ones_left_out() {
        assert_eq!(
            told("taken 2023-10-14T12:33\nnear 2267057 3\n"),
            (
                Some((crate::when::days(2023, 10, 14), 753)),
                Some((2_267_057, 3))
            )
        );
        for text in [
            "",
            "taken 2023",
            "near x 3",
            "taken 2023-13-14T12:33",
            "near 5",
        ] {
            assert_eq!(told(text), (None, None), "{text}");
        }
    }
}
