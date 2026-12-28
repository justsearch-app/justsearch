//! A few questions the person could type, shown on the start screen. Each is first asked
//! of this person's own index the way the window asks it, and is offered only when what
//! comes first is what it promises: the asked kind of paper, pictures of the asked month,
//! a German paper for an English word. Nothing is read beyond what the search returns.
//!
//! Every text shown is one of ours: fixed phrases, and for pictures a month name and a year
//! made from a date. No word of the person's files ever reaches the start screen, so a
//! window seen by others shows nothing private before anything is typed.
//!
//! Examples are asked by words only, so working them out never starts the meaning model
//! beside the window's own.
use crate::{
    desk::post,
    identity::{Result, allowed_path, settings_for},
};
use jsr_api::{Discovery, DiscoveryHit, Mine, Mode, Request, SearchSession};
use jsr_sys::window::Port;
use serde_json::json;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

/// What the first results of an example must be.
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    /// The first result, and one more of the first four, name or quote one of these words.
    Kind(&'static [&'static str]),
    /// The first result's file name holds one of these words.
    Named(&'static [&'static str]),
    /// The first two results are pictures whose path holds this year and month (`202508`).
    Pictures(String),
}

/// One result as far as judging needs it, all lower case.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub name: String,
    pub path: String,
    pub picture: bool,
    pub lines: Vec<String>,
}

/// One example and what its first results must be.
#[derive(Clone, Debug, PartialEq)]
pub struct Example {
    pub text: String,
    want: Want,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Language {
    German,
    English,
}

/// Kinds of paper by their name alone. The search puts what fits best first, not reliably the
/// newest, so no example asks for the "latest" one.
const KIND_DE: &[(&str, &[&str])] = &[
    ("rechnung", &["rechnung"]),
    ("kontoauszug", &["kontoauszug"]),
    ("gehaltsabrechnung", &["gehaltsabrechnung"]),
    ("lohnabrechnung", &["lohnabrechnung"]),
    ("nebenkostenabrechnung", &["nebenkostenabrechnung"]),
    ("steuerbescheid", &["steuerbescheid"]),
];
const KIND_EN: &[(&str, &[&str])] = &[
    ("invoice", &["invoice"]),
    ("energy bill", &["energy", "electricity"]),
    ("bank statement", &["bank statement"]),
    ("payslip", &["payslip"]),
    ("bill", &["bill"]),
];
const QUESTION_DE: &[(&str, &[&str])] = &[
    ("wann läuft mein reisepass ab", &["reisepass"]),
    ("wann läuft mein personalausweis ab", &["personalausweis"]),
];
const QUESTION_EN: &[(&str, &[&str])] = &[("when does my passport expire", &["passport"])];
/// English words that find German papers.
const OTHER_LANGUAGE: &[(&str, &[&str])] = &[
    ("insurance", &["versicherung"]),
    ("invoice", &["rechnung"]),
    ("tenancy agreement", &["mietvertrag"]),
    ("payslip", &["gehaltsabrechnung", "lohnabrechnung"]),
    ("passport", &["reisepass"]),
];
const MONTHS_DE: [&str; 12] = [
    "januar",
    "februar",
    "märz",
    "april",
    "mai",
    "juni",
    "juli",
    "august",
    "september",
    "oktober",
    "november",
    "dezember",
];
const MONTHS_EN: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
/// At most this many are shown.
pub const SHOWN: usize = 3;

fn holds(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}

/// Whether these first results keep the example's promise.
pub fn judge(want: &Want, seen: &[Seen]) -> bool {
    if jsr_engine::plant("desktop-example-unverified") {
        return true;
    }
    let Some(first) = seen.first() else {
        return false;
    };
    match want {
        Want::Kind(words) => {
            let says = |s: &Seen| holds(&s.name, words) || s.lines.iter().any(|l| holds(l, words));
            says(first) && seen.iter().take(4).filter(|s| says(s)).count() >= 2
        }
        Want::Named(words) => holds(&first.name, words),
        Want::Pictures(month) => {
            seen.len() >= 2
                && seen
                    .iter()
                    .take(2)
                    .all(|s| s.picture && s.path.contains(month.as_str()))
        }
    }
}

/// The year and month of the newest dated picture among these results, from the date in its
/// name: `IMG_20250804_111503.jpg` is `202508`.
fn picture_month(seen: &[Seen], year: i32) -> Option<String> {
    let year = year.to_string();
    seen.iter().filter(|s| s.picture).find_map(|s| {
        let digits: Vec<char> = s.name.chars().collect();
        digits.windows(8).find_map(|w| {
            let d: String = w.iter().collect();
            let month = d.get(4..6)?.parse::<u8>().ok()?;
            (d.bytes().all(|b| b.is_ascii_digit())
                && d.starts_with(&year)
                && (1..=12).contains(&month))
            .then(|| d[..6].to_owned())
        })
    })
}

/// The candidates of `list` whose first results keep their promise.
fn passes(
    list: &[(&str, &'static [&'static str])],
    kind: bool,
    search: &mut impl FnMut(&str) -> Vec<Seen>,
) -> Vec<Example> {
    list.iter()
        .map(|(text, words)| Example {
            text: (*text).to_owned(),
            want: if kind {
                Want::Kind(words)
            } else {
                Want::Named(words)
            },
        })
        .filter(|example| judge(&example.want, &search(&example.text)))
        .collect()
}

/// Choose up to `SHOWN` examples, asking `search` for the first results of each candidate.
/// `year` is the current year. A window in German begins with the German ones, as soon as one of
/// them is answered. In another it is the language whose candidates this person's files answer more
/// often: German papers get German examples and an English word for them.
pub fn choose(
    year: i32,
    german_window: bool,
    mut search: impl FnMut(&str) -> Vec<Seen>,
) -> Vec<Example> {
    let kind_de = passes(KIND_DE, true, &mut search);
    let question_de = passes(QUESTION_DE, false, &mut search);
    let kind_en = passes(KIND_EN, true, &mut search);
    let question_en = passes(QUESTION_EN, false, &mut search);
    let (de, en) = (
        kind_de.len() + question_de.len(),
        kind_en.len() + question_en.len(),
    );
    let first = german_window && !jsr_engine::plant("language-examples-as-in-english");
    let language = if de > en || first && (de > 0 || en == 0) {
        Language::German
    } else {
        Language::English
    };
    let (kind, question) = match language {
        Language::German => (kind_de, question_de),
        Language::English => (kind_en, question_en),
    };
    let pictures = pictures(language, year, &mut search);
    let other = if language == Language::German {
        passes(OTHER_LANGUAGE, false, &mut search)
    } else {
        Vec::new()
    };
    let mut shown = Vec::new();
    let mut rest = Vec::new();
    for (i, group) in [kind, pictures, other, question].into_iter().enumerate() {
        let mut group = group.into_iter();
        if let Some(first) = group.next() {
            shown.push((i, first));
        }
        rest.extend(group.map(|t| (i, t)));
    }
    shown.extend(rest);
    let mut out: Vec<Example> = Vec::new();
    for (_, example) in shown {
        // "bill" beside "energy bill" teaches nothing new.
        let said = |e: &Example| {
            let words: Vec<&str> = e.text.split(' ').collect();
            example.text.split(' ').all(|w| words.contains(&w))
                || words
                    .iter()
                    .all(|w| example.text.split(' ').any(|x| x == *w))
        };
        if out.len() < SHOWN && !out.iter().any(said) {
            out.push(example)
        }
    }
    out
}

/// The examples to show after the index changed. While all of those shown before still
/// keep their promise only they are asked again; otherwise all candidates are.
pub fn refresh(
    year: i32,
    german_window: bool,
    shown: &[Example],
    mut search: impl FnMut(&str) -> Vec<Seen>,
) -> Vec<Example> {
    if shown.len() == SHOWN
        && !jsr_engine::plant("desktop-examples-chosen-anew")
        && shown.iter().all(|e| judge(&e.want, &search(&e.text)))
    {
        return shown.to_vec();
    }
    choose(year, german_window, search)
}

fn pictures(
    language: Language,
    year: i32,
    search: &mut impl FnMut(&str) -> Vec<Seen>,
) -> Vec<Example> {
    let (probe, months, asks): (&str, _, &[&str]) = match language {
        Language::German => ("bilder", MONTHS_DE, &["fotos vom", "bilder vom"]),
        Language::English => ("photos", MONTHS_EN, &["photos from", "pictures from"]),
    };
    for y in [year, year - 1, year - 2] {
        let Some(month) = picture_month(&search(&format!("{probe} {y}")), y) else {
            continue;
        };
        let name = months[month[4..6].parse::<usize>().unwrap_or(1).clamp(1, 12) - 1];
        for ask in asks {
            let example = Example {
                text: format!("{ask} {name} {y}"),
                want: Want::Pictures(month.clone()),
            };
            if judge(&example.want, &search(&example.text)) {
                return vec![example];
            }
        }
        return Vec::new();
    }
    Vec::new()
}

const PICTURES: &[&str] = &[
    "jpg", "jpeg", "png", "heic", "heif", "webp", "gif", "tif", "tiff", "bmp",
];

fn seen(path: &[u8], kind: &str, lines: Vec<String>) -> Seen {
    let path = String::from_utf8_lossy(path).to_lowercase();
    let name = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_owned();
    let extension = name.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    Seen {
        picture: kind == "picture" || PICTURES.contains(&extension),
        lines,
        name,
        path,
    }
}

/// An example's search: by words only, so the meaning model is never started for it.
fn request(question: &str) -> Request {
    let mut request = Request::new(question);
    request.n = 32;
    if !jsr_engine::plant("desktop-examples-start-model") {
        request.mode = Some(Mode::Words);
    }
    request
}

/// The first results of `question` on the pinned index, as the window's search ranks them
/// for an unfiltered question, leaving out places the chosen folders no longer allow.
fn first_results(
    mixed: &Discovery<'_>,
    session: &mut SearchSession,
    settings: Option<&jsr_settings::Settings>,
    question: &str,
) -> Vec<Seen> {
    first_results_of(mixed, session, settings, request(question))
}

fn first_results_of(
    mixed: &Discovery<'_>,
    session: &mut SearchSession,
    settings: Option<&jsr_settings::Settings>,
    mut request: Request,
) -> Vec<Seen> {
    let roots = settings.map(jsr_settings::working_set);
    let allowed = |folder: &[u8], path: &[u8]| {
        roots
            .as_ref()
            .is_none_or(|roots| allowed_path(folder, path, roots))
    };
    if let Some(settings) = settings
        && crate::clues::Clues::default()
            .apply(&mut request, settings)
            .is_err()
    {
        return Vec::new();
    }
    let Ok(Some(mut prepared)) = mixed.prepare_typing(&request, session, true, 8, || true) else {
        return Vec::new();
    };
    let Ok(Some(page)) = prepared.next_page(8, || true) else {
        return Vec::new();
    };
    page.hits
        .iter()
        .filter_map(|hit| match hit {
            DiscoveryHit::Reading(h) => {
                allowed(&h.file.folder_bytes, &h.file.path_bytes).then(|| {
                    let lines = h.file.lines.iter().map(|l| l.text.to_lowercase()).collect();
                    seen(&h.file.path_bytes, &h.file.kind, lines)
                })
            }
            DiscoveryHit::Name(h) => {
                allowed(&h.folder.path, &h.path).then(|| seen(&h.path, &h.kind, Vec::new()))
            }
        })
        .take(4)
        .collect()
}

fn current_year() -> i32 {
    let now = jsr_settings::utc_time(std::time::SystemTime::now());
    now[..4].parse().unwrap_or_default()
}

/// No more searches once the person typed: theirs goes first.
fn unless_typed<'a>(
    typed: &'a AtomicBool,
    mut search: impl FnMut(&str) -> Vec<Seen> + 'a,
) -> impl FnMut(&str) -> Vec<Seen> + 'a {
    move |q| {
        if typed.load(Ordering::Acquire) && !jsr_engine::plant("desktop-examples-beside-typing") {
            Vec::new()
        } else {
            search(q)
        }
    }
}

/// `None` when the person began to type: their search goes first.
fn examples(
    programs: &PathBuf,
    scope: &str,
    german: bool,
    kept: &mut Kept,
    typed: &AtomicBool,
) -> Result<Option<Vec<Example>>> {
    let mine = Mine::new(programs).map_err(|e| e.to_string())?;
    let settings = settings_for(&mine, scope)?;
    let index = mine.open_recorded().map_err(|e| e.to_string())?;
    let summary = &index.index().summary;
    let files = (settings.change, summary.places, summary.documents);
    let mixed = index.discovery();
    let mut session = mine.session(SearchSession::default());
    let chosen = {
        let mut search = unless_typed(
            typed,
            rested(typed, |q| {
                first_results(&mixed, &mut session, Some(&settings), q)
            }),
        );
        if kept.still(files) {
            // Too few fitted these very files a while ago: only what is shown is asked again.
            let mut shown = kept.shown.clone();
            shown.retain(|e| judge(&e.want, &search(&e.text)));
            shown
        } else {
            refresh(current_year(), german, &kept.shown, search)
        }
    };
    let _ = session.close();
    if typed.load(Ordering::Acquire) {
        return Ok(None);
    }
    if !kept.still(files) {
        kept.chosen = Some((files, Instant::now()));
    }
    kept.shown = chosen.clone();
    Ok(Some(chosen))
}

/// The settings, the files listed and those with text.
type Files = (Option<u64>, u64, u64);

/// The examples shown, and for which files they were chosen.
#[derive(Default)]
struct Kept {
    shown: Vec<Example>,
    chosen: Option<(Files, Instant)>,
}

impl Kept {
    /// How long a choice that found too few examples stands while the files stay as many. Every
    /// check commits, also one that found nothing new, and each time all candidates were asked.
    const STANDS: Duration = Duration::from_secs(3600);

    fn still(&self, files: Files) -> bool {
        self.chosen
            .is_some_and(|(of, at)| of == files && at.elapsed() < Self::STANDS)
            && !jsr_engine::plant("desktop-examples-chosen-every-commit")
    }
}

/// After a slow search a rest of three times its length, so that examples never take more than
/// about a quarter of one core. Typing ends the rest.
fn rested<'a>(
    typed: &'a AtomicBool,
    mut search: impl FnMut(&str) -> Vec<Seen> + 'a,
) -> impl FnMut(&str) -> Vec<Seen> + 'a {
    let mut rest = Duration::ZERO;
    move |q| {
        let until = Instant::now() + rest;
        while !typed.load(Ordering::Acquire)
            && let left = until.saturating_duration_since(Instant::now())
            && !left.is_zero()
        {
            thread::sleep(left.min(Duration::from_millis(50)));
        }
        let began = Instant::now();
        let found = search(q);
        let took = began.elapsed();
        rest = if took < Duration::from_millis(20) || jsr_engine::plant("desktop-examples-no-rest")
        {
            Duration::ZERO
        } else {
            took * 3
        };
        found
    }
}

/// One worker; a newer ask replaces one still waiting. A search typed meanwhile stops it
/// before its next search, and the window asks again from the start screen.
pub struct Examples {
    asks: SyncSender<String>,
    typed: Arc<AtomicBool>,
}
impl Examples {
    pub fn start(port: Port, programs: PathBuf, typed: Arc<AtomicBool>) -> std::io::Result<Self> {
        let (asks, recv) = mpsc::sync_channel::<String>(1);
        let stop = typed.clone();
        thread::Builder::new()
            .name("letter-examples".into())
            .spawn(move || {
                let mut shown: ((String, bool), Kept) = Default::default();
                for scope in recv {
                    // Those of one language are not kept for the other.
                    let german = crate::view::german();
                    let now = (scope.clone(), german);
                    if shown.0 != now {
                        shown = (now, Kept::default());
                    }
                    let answer = match examples(&programs, &scope, german, &mut shown.1, &stop) {
                        Ok(Some(items)) => {
                            let texts: Vec<&str> = items.iter().map(|e| e.text.as_str()).collect();
                            json!({"kind":"examples","scope":scope,"items":texts})
                        }
                        Ok(None) => json!({"kind":"examples","scope":scope,"stopped":true}),
                        Err(_) => json!({"kind":"examples","scope":scope,"items":[]}),
                    };
                    post(&port, answer);
                }
            })?;
        Ok(Self { asks, typed })
    }
    /// Asked from the start screen, with nothing typed.
    pub fn ask(&self, scope: String) {
        self.typed.store(false, Ordering::Release);
        // A full queue already holds an ask that will answer for the newest index.
        let _ = self.asks.try_send(scope);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn file(path: &str, lines: &[&str]) -> Seen {
        seen(
            path.as_bytes(),
            "",
            lines.iter().map(|l| l.to_lowercase()).collect(),
        )
    }

    fn choose(year: i32, german: bool, search: impl FnMut(&str) -> Vec<Seen>) -> Vec<String> {
        super::choose(year, german, search)
            .into_iter()
            .map(|e| e.text)
            .collect()
    }

    fn library(answers: &[(&str, Vec<Seen>)]) -> impl FnMut(&str) -> Vec<Seen> {
        let map: HashMap<String, Vec<Seen>> = answers
            .iter()
            .map(|(q, s)| ((*q).to_owned(), s.clone()))
            .collect();
        move |q| map.get(q).cloned().unwrap_or_default()
    }

    #[test]
    fn a_choice_with_too_few_examples_stands_while_the_files_stay_as_many() {
        let mut kept = Kept::default();
        let files = (Some(7), 40_550, 24_000);
        assert!(!kept.still(files));
        kept.chosen = Some((files, Instant::now()));
        assert!(kept.still(files));
        for other in [
            (Some(8), 40_550, 24_000),
            (Some(7), 40_551, 24_000),
            (Some(7), 40_550, 23_999),
        ] {
            assert!(!kept.still(other), "{other:?}");
        }
        let earlier = Instant::now().checked_sub(Kept::STANDS);
        kept.chosen = earlier.map(|at| (files, at));
        assert!(!kept.still(files), "an hour later all are asked again");
    }

    #[test]
    fn slow_example_searches_rest_between_and_typing_ends_the_rest() {
        let slow = |_: &str| {
            thread::sleep(Duration::from_millis(40));
            Vec::new()
        };
        let typed = AtomicBool::new(false);
        let mut search = rested(&typed, slow);
        let began = Instant::now();
        search("a");
        search("b");
        assert!(began.elapsed() >= Duration::from_millis(200));
        typed.store(true, Ordering::Release);
        let began = Instant::now();
        search("c");
        assert!(began.elapsed() < Duration::from_millis(160));
        // Quick ones follow each other at once.
        typed.store(false, Ordering::Release);
        let mut search = rested(&typed, |_: &str| Vec::new());
        let began = Instant::now();
        (0..30).for_each(|_| drop(search("d")));
        assert!(began.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn an_example_appears_only_when_its_first_results_are_what_it_promises() {
        let bills = vec![
            file("Mail/2025-12-15 Rechnung 003.eml", &["Rechnung"]),
            file("Mail/2025-12-13 Rechnung 095.eml", &["Rechnung"]),
        ];
        let august = vec![
            file("Bilder/Handy/2025/IMG_20250804_111503.jpg", &[]),
            file("Bilder/Handy/2025/IMG_20250805_083041.jpg", &[]),
        ];
        let mails_first = vec![
            file(
                "Mail/2025-12-27 Fotos vom Wochenende 125.eml",
                &["Fotos vom Wochenende"],
            ),
            file("Bilder/Handy/2025/IMG_20250804_111503.jpg", &[]),
        ];
        let policy = vec![file(
            "Dokumente/Versicherungen/Kfz Versicherung 2025.pdf",
            &[],
        )];
        let wrong = vec![file("Dokumente/Verein/Protokoll.docx", &["Beitrag"])];
        let chosen = choose(
            2026,
            false,
            library(&[
                ("rechnung", bills.clone()),
                ("bilder 2026", vec![]),
                ("bilder 2025", august.clone()),
                ("fotos vom august 2025", mails_first),
                ("bilder vom august 2025", august),
                ("insurance", policy),
                ("invoice", bills),
                ("tenancy agreement", wrong.clone()),
                ("wann läuft mein reisepass ab", wrong),
            ]),
        );
        assert_eq!(chosen, ["rechnung", "bilder vom august 2025", "insurance"]);
    }

    #[test]
    fn english_papers_get_english_examples_and_a_library_without_answers_gets_none() {
        let energy = vec![
            file(
                "Documents/Energy/Severn Energy 2025-11.pdf",
                &["Your energy bill"],
            ),
            file(
                "Documents/Energy/Severn Energy 2025-10.pdf",
                &["Your energy bill"],
            ),
        ];
        let chosen = choose(
            2026,
            true,
            library(&[
                ("energy bill", energy.clone()),
                ("bill", energy),
                // One paper alone does not show that the word finds this kind.
                ("invoice", vec![file("scan0037.pdf", &["Invoice"])]),
                ("rechnung", vec![file("Council Tax 2025-26.pdf", &["bill"])]),
            ]),
        );
        assert_eq!(chosen, ["energy bill"], "no example inside another");
        assert!(choose(2026, true, |_| Vec::new()).is_empty());
        // Only names listed yet: the pictures speak the window's language.
        let december = vec![
            file("Bilder/Handy/2025/IMG_20251204_133452.jpg", &[]),
            file("Bilder/Handy/2025/IMG_20251205_104557.jpg", &[]),
        ];
        let early = |german| {
            choose(
                2026,
                german,
                library(&[
                    ("bilder 2025", december.clone()),
                    ("photos 2025", december.clone()),
                    ("bilder vom dezember 2025", december.clone()),
                    ("photos from december 2025", december.clone()),
                ]),
            )
        };
        assert_eq!(early(true), ["bilder vom dezember 2025"]);
        assert_eq!(early(false), ["photos from december 2025"]);
    }

    #[test]
    fn no_example_promises_the_newest_paper() {
        for german in [true, false] {
            choose(2026, german, |q| {
                for word in ["latest", "newest", "last", "letzt", "neuest", "aktuell"] {
                    assert!(!q.contains(word), "{q}");
                }
                vec![file("Dokumente/Reisepass Mietvertrag.pdf", &["rechnung"]); 4]
            });
        }
    }

    #[test]
    fn a_search_typed_meanwhile_stops_the_examples_before_their_next_search() {
        let typed = AtomicBool::new(false);
        let mut asked = Vec::new();
        let bills = vec![
            file("Mail/2025-12-15 Rechnung 003.eml", &["Rechnung"]),
            file("Mail/2025-12-13 Rechnung 095.eml", &["Rechnung"]),
        ];
        let chosen = choose(
            2026,
            true,
            unless_typed(&typed, |q| {
                asked.push(q.to_owned());
                typed.store(true, Ordering::Release);
                bills.clone()
            }),
        );
        assert_eq!(asked, ["rechnung"], "no search after the person typed");
        assert!(chosen.len() <= 1);
    }

    /// `JSR_EXAMPLES_INDEX=<index dir> cargo test ... measure_on_a_large_index -- --ignored`
    #[test]
    #[ignore = "measures on a large index named by JSR_EXAMPLES_INDEX"]
    fn measure_on_a_large_index() {
        use std::time::{Duration, Instant};
        let Ok(dir) = std::env::var("JSR_EXAMPLES_INDEX") else {
            return;
        };
        let index = jsr_api::SearchIndex::open(std::path::Path::new(&dir)).unwrap();
        for round in 0..2 {
            let mixed = index.discovery();
            let mut session = SearchSession::default();
            let (mut asked, mut slowest) = (0, (Duration::ZERO, String::new()));
            let start = Instant::now();
            let chosen = choose(current_year(), true, |q| {
                let t = Instant::now();
                let found = first_results(&mixed, &mut session, None, q);
                asked += 1;
                if t.elapsed() > slowest.0 {
                    slowest = (t.elapsed(), q.to_owned());
                }
                found
            });
            eprintln!(
                "round {round}: {asked} searches in {:?}, slowest {:?} for {:?}; chosen {chosen:?}",
                start.elapsed(),
                slowest.0,
                slowest.1
            );
        }
        let mixed = index.discovery();
        let mut session = SearchSession::default();
        let shown = super::choose(current_year(), true, |q| {
            first_results(&mixed, &mut session, None, q)
        });
        let (start, mut asked) = (Instant::now(), 0);
        let again = refresh(current_year(), true, &shown, |q| {
            asked += 1;
            first_results(&mixed, &mut session, None, q)
        });
        eprintln!(
            "again after a check: {asked} searches in {:?}, same {}",
            start.elapsed(),
            again == shown
        );
    }

    /// Keystroke times on a large index, alone and while the examples are worked out beside.
    #[test]
    #[ignore = "measures on a large index named by JSR_EXAMPLES_INDEX"]
    fn measure_typing_beside_the_examples() {
        use std::time::{Duration, Instant};
        let Ok(dir) = std::env::var("JSR_EXAMPLES_INDEX") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let typing = |index: &jsr_api::SearchIndex| -> Vec<Duration> {
            let mixed = index.discovery();
            let mut session = SearchSession::default();
            let mut times = Vec::new();
            for question in ["kontoauszug sparkasse", "rechnung telekom", "urlaub fotos"] {
                for end in 1..=question.len() {
                    let t = Instant::now();
                    let _ = first_results(&mixed, &mut session, None, &question[..end]);
                    times.push(t.elapsed());
                }
            }
            times
        };
        let summary = |mut t: Vec<Duration>| {
            t.sort();
            format!(
                "median {:?}, 90% {:?}, max {:?}",
                t[t.len() / 2],
                t[t.len() * 9 / 10],
                t[t.len() - 1]
            )
        };
        let index = jsr_api::SearchIndex::open(&dir).unwrap();
        let _ = typing(&index);
        eprintln!("alone:  {}", summary(typing(&index)));
        let busy = std::sync::Arc::new(AtomicBool::new(true));
        let worker = {
            let (dir, busy) = (dir.clone(), busy.clone());
            thread::spawn(move || {
                let index = jsr_api::SearchIndex::open(&dir).unwrap();
                let mut runs = 0;
                while busy.load(Ordering::Acquire) {
                    let mixed = index.discovery();
                    let mut session = SearchSession::default();
                    choose(2026, true, |q| first_results(&mixed, &mut session, None, q));
                    runs += 1;
                }
                runs
            })
        };
        eprintln!("beside: {}", summary(typing(&index)));
        busy.store(false, Ordering::Release);
        eprintln!(
            "examples worked out {} times meanwhile",
            worker.join().unwrap()
        );
    }

    #[test]
    fn the_examples_shown_are_asked_again_first_and_alone_while_they_hold() {
        let bills = vec![
            file("Mail/2025-12-15 Rechnung 003.eml", &["Rechnung"]),
            file("Mail/2025-12-13 Rechnung 095.eml", &["Rechnung"]),
        ];
        let august = vec![
            file("Bilder/Handy/2025/IMG_20250804_111503.jpg", &[]),
            file("Bilder/Handy/2025/IMG_20250805_083041.jpg", &[]),
        ];
        let policy = vec![file("Dokumente/Kfz Versicherung 2025.pdf", &[])];
        let answers = [
            ("rechnung", bills.clone()),
            ("bilder 2025", august.clone()),
            ("bilder vom august 2025", august.clone()),
            ("insurance", policy),
            ("invoice", bills),
        ];
        let first = super::choose(2026, true, library(&answers));
        assert_eq!(first.len(), SHOWN);
        let mut asked = Vec::new();
        let mut answer = library(&answers);
        let again = refresh(2026, true, &first, |q| {
            asked.push(q.to_owned());
            answer(q)
        });
        assert_eq!(again, first);
        assert_eq!(
            asked,
            ["rechnung", "bilder vom august 2025", "insurance"],
            "only the shown examples are asked again"
        );
        // One no longer holds: all candidates are asked, and another takes its place.
        let mut answer = library(&answers[..4]);
        let mut asked = 0;
        let changed = refresh(2026, true, &first, |q| {
            asked += 1;
            if q == "insurance" {
                Vec::new()
            } else {
                answer(q)
            }
        });
        assert!(asked > SHOWN);
        assert!(!changed.iter().any(|e| e.text == "insurance"));
    }

    #[test]
    fn an_example_is_searched_by_words_alone_so_no_meaning_model_starts_for_it() {
        assert_eq!(request("rechnung").mode, Some(Mode::Words));
    }

    #[test]
    fn a_windows_path_gives_its_file_name() {
        let seen = seen(
            br"C:\Users\Ruth\Pictures\2025\IMG_20250804_111503.JPG",
            "",
            Vec::new(),
        );
        assert_eq!(seen.name, "img_20250804_111503.jpg");
        assert!(seen.picture);
        assert_eq!(picture_month(&[seen], 2025).as_deref(), Some("202508"));
    }

    /// Each example chosen by words, asked again as a window with the meaning model asks it.
    /// `JSR_EXAMPLES_INDEX=<index> JSR_EXAMPLES_MODEL=<model folder> JSR_EXAMPLES_PROGRAMS=<folder
    /// with jsr-embed and the runtime> cargo test ... measure_promise_with_the_model -- --ignored`
    #[test]
    #[ignore = "needs an index with meaning, and the model"]
    fn measure_promise_with_the_model() {
        let (Ok(dir), Ok(model), Ok(programs)) = (
            std::env::var("JSR_EXAMPLES_INDEX"),
            std::env::var("JSR_EXAMPLES_MODEL"),
            std::env::var("JSR_EXAMPLES_PROGRAMS"),
        ) else {
            return;
        };
        let index = jsr_api::SearchIndex::open(std::path::Path::new(&dir)).unwrap();
        let mixed = index.discovery();
        let mut words = SearchSession::default();
        let chosen = super::choose(current_year(), true, |q| {
            first_results(&mixed, &mut words, None, q)
        });
        let programs = PathBuf::from(programs);
        let mut both = SearchSession::with_model(jsr_engine::MeaningOptions {
            model: Some(model.into()),
            runner: Some(programs.join("jsr-embed")),
            runtime: Some(programs.join("libonnxruntime.so.1.31.1")),
            threads: 2,
        });
        for example in &chosen {
            let mut request = request(&example.text);
            request.mode = Some(Mode::Both);
            let seen = first_results_of(&mixed, &mut both, None, request);
            eprintln!(
                "{:?} with meaning: kept {}; first {:?}",
                example.text,
                judge(&example.want, &seen),
                seen.iter().map(|s| s.name.as_str()).collect::<Vec<_>>()
            );
        }
        eprintln!("meaning diagnostics {:?}", both.close());
    }

    #[test]
    fn the_year_and_month_of_a_picture_come_from_the_date_in_its_name() {
        let seen = [
            file("Mail/2025-12-27 Fotos.eml", &[]),
            file("Bilder/2025 Harz/IMG_20251228_132823.jpg", &[]),
        ];
        assert_eq!(picture_month(&seen, 2025).as_deref(), Some("202512"));
        assert_eq!(picture_month(&seen, 2024), None);
        assert_eq!(picture_month(&[file("DSC_0001.jpg", &[])], 2025), None);
        assert!((2026..2100).contains(&current_year()));
    }
}
