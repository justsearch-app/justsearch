use jsr_api::{ListStatus, Mode, Request, SearchError, SearchIndex, SearchSession, search};
use jsr_engine::{
    Engine, Folder, Input, Kind, Options, Place, SearchFilter, Source, SourceEvent, SourceFile,
};
use jsr_store::{Writer, disk::RealDisk};
use std::{
    error::Error,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

const DAY: i128 = 86_400_000_000_000;
const FIRST: i128 = 1_672_531_200_000_000_000; // 2023-01-01 UTC
const FILES: &[(&str, &str, i128)] = &[
    (
        "amber.txt",
        "a different reading without the phrase",
        FIRST + 2 * DAY,
    ),
    ("docs/alpha.txt", "an amber vane station", FIRST + DAY),
    ("docs/beta.md", "an amber ledger station", FIRST + 2 * DAY),
    (
        "docs/nested/gamma.txt",
        "amber vane station station",
        FIRST + DAY,
    ),
    (
        "docs-old/lookalike.txt",
        "an amber vane station",
        FIRST + DAY,
    ),
    ("unrelated.txt", "paperwork for a separate subject", FIRST),
];

struct Fixture {
    directory: PathBuf,
    index: PathBuf,
    source: PathBuf,
}

impl Fixture {
    fn new(case: &str) -> Result<Self, Box<dyn Error>> {
        Self::with_files(case, FILES)
    }

    fn with_files(case: &str, files: &[(&str, &str, i128)]) -> Result<Self, Box<dyn Error>> {
        Self::with_files_in(case, "source", files)
    }

    /// As `with_files`, with the chosen folder at `chosen` below the test's folder.
    fn with_files_in(
        case: &str,
        chosen: &str,
        files: &[(&str, &str, i128)],
    ) -> Result<Self, Box<dyn Error>> {
        // Numbered too: tests side by side may use one case. In letters: a "25"
        // in the process number would answer "25 hochzeitstag".
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let own: String = format!(
            "{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        )
        .chars()
        .map(|c| match c.to_digit(10) {
            Some(digit) => char::from(digit as u8 + b'q'),
            None => c,
        })
        .collect();
        let directory = std::env::temp_dir().join(format!("jsr-api-no-model-search-{case}-{own}"));
        fs::create_dir(&directory)?;
        let fixture = Self {
            index: directory.join("index"),
            source: directory.join(chosen),
            directory,
        };
        fs::create_dir_all(&fixture.source)?;
        fs::create_dir(&fixture.index)?;
        let mut engine = Engine::on_disk(
            Arc::new(RealDisk::new(&fixture.index)),
            Options {
                now: Some(FIRST + 4 * DAY),
                ..Options::default()
            },
        )?;
        engine.run(
            std::slice::from_ref(&fixture.source),
            &Files(files),
            &mut io::sink(),
        )?;
        Ok(fixture)
    }

    fn run_again(&self, files: &[(&str, &str, i128)]) -> Result<(), Box<dyn Error>> {
        let options = Options {
            now: Some(FIRST + 5 * DAY),
            ..Options::default()
        };
        Engine::on_disk(Arc::new(RealDisk::new(&self.index)), options)?.run(
            std::slice::from_ref(&self.source),
            &Files(files),
            &mut io::sink(),
        )?;
        Ok(())
    }

    fn open(&self) -> Result<SearchIndex, SearchError> {
        SearchIndex::open(&self.index)
    }

    fn remove_serving_record(&self, name: &str) -> Result<(), Box<dyn Error>> {
        let mut writer = Writer::open(
            Arc::new(RealDisk::new(&self.index)),
            Options::default().store(),
        )?;
        let (key, bytes) = writer
            .reader()
            .range(Some(b"p"), Some(b"q"), 100)?
            .into_iter()
            .find(|(key, _)| key.ends_with(name.as_bytes()))
            .ok_or("missing fixture place")?;
        let mut place = Place::decode(&bytes)?;
        place.served.as_mut().ok_or("not served")?.record = b"no such fixture record".to_vec();
        writer.put(&key, &place.encode())?;
        writer.commit()?;
        Ok(())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

struct Files<'a>(&'a [(&'a str, &'a str, i128)]);

impl Source for Files<'_> {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> jsr_engine::Result<Box<dyn Iterator<Item = jsr_engine::Result<SourceEvent>> + '_>> {
        Ok(Box::new(self.0.iter().map(|(name, body, mtime)| {
            Ok(SourceEvent::File(SourceFile {
                path: name.as_bytes().to_vec(),
                size: body.len() as u64,
                mtime: *mtime,
            }))
        })))
    }

    fn open(&self, _: &Folder, path: &[u8]) -> io::Result<Input> {
        let body = self
            .0
            .iter()
            .find_map(|(name, body, _)| (path == name.as_bytes()).then_some(body))
            .ok_or(io::ErrorKind::NotFound)?;
        Ok(Input::Generated(body.as_bytes().to_vec()))
    }
}

#[test]
fn unavailable_both_first_page_preserves_the_whole_words_answer() -> Result<(), Box<dyn Error>> {
    let fixture = Fixture::new("equality")?;
    let snapshot = fixture.open()?;
    let mut session = SearchSession::default();
    let long = (0..270)
        .map(|n| format!("queryonly{n:010}"))
        .collect::<Vec<_>>()
        .join(" ");
    let long = format!("{long} \"amber\" station");
    for question in [
        "\"amber vane\"",
        "\"a missing word\" station",
        "\"missing\" station",
        "\"amber vane\" \"station\"",
        "\"amber vane",
        "\"!!\"",
        "station",
        long.as_str(),
    ] {
        for order in ["relevance", "newest", "oldest"] {
            for n in [0, 1, 1000] {
                for filtered in [false, true] {
                    let mut request = Request {
                        mode: Some(Mode::Words),
                        order: Some(order.into()),
                        n,
                        ..Request::new(question)
                    };
                    if filtered {
                        request.inside = Some(fixture.source.join("docs").display().to_string());
                        request.kinds = vec!["text".to_owned()];
                        request.changed_from = Some("2023-01-02T00:00:00Z".into());
                        request.changed_to = Some("2023-01-02".into());
                    }
                    let mut expected = search(&snapshot, &request, &mut session)?;
                    assert_eq!(expected.metadata.mode, Mode::Words);
                    assert_eq!(
                        expected.metadata.meaning,
                        ListStatus::Off("not asked".into())
                    );
                    expected.metadata.asked = Mode::Both;
                    expected.metadata.meaning = ListStatus::Off("no model given".into());
                    expected.metadata.fallback = Some("no model given".into());
                    request.mode = Some(Mode::Both);
                    let actual = search(&snapshot, &request, &mut session)?;
                    assert_eq!(
                        actual.batch_json(question, None),
                        expected.batch_json(question, None),
                        "question={question}, order={order}, n={n}, filtered={filtered}",
                    );
                    assert_eq!(
                        actual
                            .hits
                            .iter()
                            .map(|hit| hit.file.score.to_bits())
                            .collect::<Vec<_>>(),
                        expected
                            .hits
                            .iter()
                            .map(|hit| hit.file.score.to_bits())
                            .collect::<Vec<_>>(),
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn absent_model_continuation_does_not_change_effective_mode() -> Result<(), Box<dyn Error>> {
    let fixture = Fixture::new("continuation")?;
    let snapshot = fixture.open()?;
    let mut request = Request {
        mode: Some(Mode::Both),
        from: 1,
        n: 1,
        at: Some(snapshot.at().to_owned()),
        ..Request::new("\"amber vane\"")
    };
    let mut session = SearchSession::default();
    assert!(matches!(
        search(&snapshot, &request, &mut session),
        Err(SearchError::Restart(message))
            if message == "both not available: no model given; ask again from the start"
    ));
    request.mode = Some(Mode::Words);
    let next = search(&snapshot, &request, &mut session)?;
    assert_eq!(next.metadata.from, 1);
    assert_eq!(next.hits.len(), 1);
    assert_eq!(next.hits[0].ranks.words, Some(2));
    request.at = Some("stale".into());
    assert!(matches!(
        search(&snapshot, &request, &mut session),
        Err(SearchError::Restart(message)) if message == "index changed; ask again from the start"
    ));
    Ok(())
}

fn missing_record(answer: Result<jsr_api::Answer, SearchError>) {
    assert!(matches!(
        answer,
        Err(SearchError::Index(error))
            if error.kind == Kind::Damaged && error.message == "serving record is missing"
    ));
}

#[test]
fn quoted_combined_search_checks_later_hits_before_returning_page_one() -> Result<(), Box<dyn Error>>
{
    let fixture = Fixture::with_files(
        "damaged-selection",
        &[
            ("alpha.txt", "amber vane", FIRST + DAY),
            ("beta.txt", "amber vane", FIRST),
        ],
    )?;
    let old_snapshot = fixture.open()?;
    let mut request = Request {
        mode: Some(Mode::Both),
        order: Some("newest".into()),
        n: 1,
        ..Request::new("\"amber vane\"")
    };
    let mut absent = SearchSession::default();
    let result = search(&old_snapshot, &request, &mut absent)?;
    assert_eq!(result.hits.len(), 1);
    assert_eq!(result.metadata.fallback.as_deref(), Some("no model given"));

    fixture.remove_serving_record("beta.txt")?;
    let damaged = fixture.open()?;
    missing_record(search(&damaged, &request, &mut absent));
    request.n = 0;
    missing_record(search(&damaged, &request, &mut absent));
    request.n = 1;
    request.mode = Some(Mode::Words);
    assert_eq!(search(&damaged, &request, &mut absent)?.hits.len(), 1);
    request.mode = Some(Mode::Both);

    // Supplied-but-unusable is not the known-absent case. The attempted combined
    // search still checks the full quoted scope, and must not hide a read error.
    let mut supplied = SearchSession::default();
    supplied.set_meaning(
        "--meaning-model".as_ref(),
        Some(Path::new("no model").as_os_str()),
    )?;
    missing_record(search(&damaged, &request, &mut supplied));

    // The failed continuation keeps validation order as well; it never
    // returns a page under the wrong mode.
    request.from = 1;
    request.at = Some(damaged.at().to_owned());
    missing_record(search(&damaged, &request, &mut absent));
    request.from = 0;
    request.at = None;

    fixture.remove_serving_record("alpha.txt")?;
    let new_snapshot = fixture.open()?;
    assert_ne!(old_snapshot.at(), new_snapshot.at());
    missing_record(search(&new_snapshot, &request, &mut absent));
    let pinned = search(&old_snapshot, &request, &mut absent)?;
    assert_eq!(
        pinned.batch_json(&request.question, None),
        result.batch_json(&request.question, None)
    );
    Ok(())
}

#[test]
fn quoted_combined_scope_includes_nonmatching_records() -> Result<(), Box<dyn Error>> {
    let fixture = Fixture::new("damaged-scope")?;
    fixture.remove_serving_record("unrelated.txt")?;
    let snapshot = fixture.open()?;
    let mut request = Request {
        mode: Some(Mode::Both),
        n: 10,
        ..Request::new("\"amber vane\"")
    };
    let mut session = SearchSession::default();
    missing_record(search(&snapshot, &request, &mut session));
    request.mode = Some(Mode::Words);
    assert!(!search(&snapshot, &request, &mut session)?.hits.is_empty());
    Ok(())
}

#[test]
fn chronological_portions_keep_the_full_relevance_ranks() -> Result<(), Box<dyn Error>> {
    let fixture = Fixture::new("dated-ranks")?;
    let snapshot = fixture.open()?;
    let mut session = SearchSession::default();
    let mut request = Request {
        mode: Some(Mode::Words),
        inside: Some(fixture.source.join("docs").display().to_string()),
        changed_from: Some("2023-01-02T00:00:00Z".into()),
        kinds: vec!["text".into()],
        at: Some(snapshot.at().to_owned()),
        ..Request::new("station")
    };
    let reference = search(&snapshot, &request, &mut session)?;
    assert_eq!(reference.metadata.count, 3);
    for (order, expected) in [
        (
            "newest",
            ["docs/beta.md", "docs/alpha.txt", "docs/nested/gamma.txt"],
        ),
        (
            "oldest",
            ["docs/alpha.txt", "docs/nested/gamma.txt", "docs/beta.md"],
        ),
    ] {
        request.order = Some(order.into());
        // One retained match, a later portion, every match, and count only.
        for (from, n) in [(0, 1), (1, 1), (0, 3), (0, 0)] {
            request.from = from;
            request.n = n;
            let dated = search(&snapshot, &request, &mut session)?;
            assert_eq!(dated.metadata.count, 3);
            assert_eq!(dated.metadata.more, from + n < 3);
            assert_eq!(
                dated
                    .hits
                    .iter()
                    .map(|hit| hit.file.path.as_str())
                    .collect::<Vec<_>>(),
                expected[from..from + n],
            );
            for hit in &dated.hits {
                let (i, by_score) = reference
                    .hits
                    .iter()
                    .enumerate()
                    .find(|(_, ranked)| ranked.file.path == hit.file.path)
                    .ok_or("not in relevance list")?;
                assert_eq!(hit.ranks.words, Some(i + 1));
                assert_eq!(hit.file.score.to_bits(), by_score.file.score.to_bits());
                assert_eq!(hit.json(), by_score.json());
            }
        }
    }
    Ok(())
}

#[test]
fn combined_quote_scope_keeps_full_normalized_positions_and_individual_fields()
-> Result<(), Box<dyn Error>> {
    let prefix = (1..=32)
        .map(|i| format!("long{i}"))
        .collect::<Vec<_>>()
        .join(" ");
    let long = format!("{prefix} long33");
    let gap = format!("a {} b", "x".repeat(65));
    let fixture = Fixture::with_files(
        "quote-fields",
        &[
            ("alpha-beta-name.txt", "nothing to match", FIRST),
            ("gap.txt", &gap, FIRST),
            ("long-incomplete.txt", &prefix, FIRST),
            ("long.txt", &long, FIRST),
            ("normal.txt", "Ａlpha BeＴa gamma", FIRST),
            ("overlap.txt", "a a a b", FIRST),
            ("parent-alpha/plain.txt", "beta gamma", FIRST),
            ("part-alpha.txt", "beta gamma", FIRST),
            ("stem.txt", "unrelated", FIRST),
        ],
    )?;
    let snapshot = fixture.open()?;
    let engine = snapshot.index();
    for (query, expected) in [
        (r#""alpha beta""#, vec!["alpha-beta-name.txt", "normal.txt"]),
        (
            r#""alpha" "beta gamma""#,
            vec!["normal.txt", "part-alpha.txt"],
        ),
        (r#""a a b" "a b""#, vec!["overlap.txt"]),
        (r#""stem txt""#, vec!["stem.txt"]), // Basenames in this scope include the extension.
        (long.as_str(), Vec::new()),         // No enclosing quotes: unrestricted.
    ] {
        let scope = engine.search_scope(&SearchFilter::default(), Some(query))?;
        assert_eq!(scope.quoted, !expected.is_empty());
        if let Some(keys) = scope.allowed {
            let paths = keys
                .into_iter()
                .map(|key| String::from_utf8_lossy(&key[10..]).replace('\0', "/"))
                .collect::<Vec<_>>();
            assert_eq!(paths, expected, "query={query}");
        } else {
            assert!(expected.is_empty(), "query={query}");
        }
    }
    let long = format!(r#""{long}""#);
    let scope = engine.search_scope(&SearchFilter::default(), Some(&long))?;
    let keys = scope
        .allowed
        .ok_or("long quote unexpectedly unrestricted")?;
    assert_eq!(keys.len(), 1);
    assert!(keys.iter().all(|key| key.ends_with(b"long.txt")));
    for ignored in [r#""alpha beta"#, r#""!!""#, r#""? " ""#] {
        let scope = engine.search_scope(&SearchFilter::default(), Some(ignored))?;
        assert!(!scope.quoted);
        assert!(scope.allowed.is_none());
    }
    Ok(())
}

#[test]
fn desktop_word_starts_keep_whole_matches_first_and_plain_search_literal()
-> Result<(), Box<dyn Error>> {
    let files = [
        ("zz.txt", "die Induktion", FIRST),
        ("aa.txt", "der Induktionsschritt", FIRST),
        ("bb.txt", "der lange Induktionsbeweis", FIRST),
    ];
    let f = Fixture::with_files("desktop-word-starts", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut r = Request::new("induktio");
    r.mode = Some(Mode::Words);
    assert_eq!(app.search(&r, &mut session)?.word_matches, 0);
    let typed = app.typing(&r, &mut session, false)?;
    assert_eq!(typed.word_matches, 3);
    assert_eq!(typed.word_starts, Some("used"));
    r.question = "induktion".into();
    r.n = 1;
    let first = app.typing(&r, &mut session, false)?;
    let lines = match &first.hits[0] {
        jsr_api::DiscoveryHit::Reading(h) => (&h.file.path, &h.file.lines),
        _ => return Err("expected content".into()),
    };
    assert_eq!(lines.0, "zz.txt");
    assert!(lines.1.iter().any(|l| l.text.contains("Induktion")));
    r.from = 1;
    r.at = Some(first.content.at.clone());
    let next = app.typing(&r, &mut session, false)?;
    assert_eq!(next.total, 3);
    assert_eq!(next.from, 1);
    for q in ["in", "123", "\"induktio\"", "induktio "] {
        let mut one = Request::new(q);
        one.mode = Some(Mode::Words);
        let page = app.typing(&one, &mut session, false)?;
        assert_eq!(page.word_starts, None, "{q}");
        assert_eq!(
            page.word_matches,
            app.search(&one, &mut session)?.word_matches,
            "{q}"
        );
    }
    Ok(())
}

#[test]
fn excessive_word_starts_request_a_longer_clue_without_partial_results()
-> Result<(), Box<dyn Error>> {
    let words = (0..24)
        .map(|i| format!("prefix{i:02}"))
        .collect::<Vec<_>>()
        .join(" ");
    let f = Fixture::with_files("many-word-starts", &[("sample.txt", words.as_str(), FIRST)])?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut s = SearchSession::default();
    let r = Request::new("pref");
    let wide = app.typing(&r, &mut s, true)?;
    assert_eq!((wide.word_starts, wide.word_matches), (Some("more"), 0));
    let narrow = app.typing(&Request::new("prefix0"), &mut s, true)?;
    assert_eq!((narrow.word_starts, narrow.word_matches), (Some("used"), 1));
    Ok(())
}

#[test]
fn typed_spellings_and_endings_find_the_word_that_was_meant() -> Result<(), Box<dyn Error>> {
    let files = [
        ("breakfast.txt", "Das Frühstück auf dem Bauernmarkt", FIRST),
        (
            "other-breakfast.txt",
            "Das Mittagessen und ein Fruehstueck",
            FIRST,
        ),
        ("market.txt", "auf dem auf dem Teller auf dem Tisch", FIRST),
        ("street.txt", "Die Straße im März", FIRST),
        ("Pruefungsordnung.txt", "Regeln", FIRST),
        ("theory.txt", "one theory about raccoons", FIRST),
    ];
    let f = Fixture::with_files("typed-forms", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut paths = |q: &str, typing: bool| -> Result<Vec<String>, Box<dyn Error>> {
        let mut r = Request::new(q);
        r.mode = Some(Mode::Words);
        let page = if typing {
            app.typing(&r, &mut session, false)?
        } else {
            app.search(&r, &mut session)?
        };
        page.hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(h) => Ok(h.file.path.clone()),
                _ => Err("expected content".into()),
            })
            .collect()
    };
    // A spelling that some file holds comes first, the other one below it.
    assert_eq!(
        paths("Frühstück ", true)?,
        ["breakfast.txt", "other-breakfast.txt"]
    );
    assert_eq!(
        paths("fruehstueck ", true)?,
        ["other-breakfast.txt", "breakfast.txt"]
    );
    // A missing word ranks with the rest of the question, not after it; a
    // file holding only "auf dem" is no answer.
    assert_eq!(paths("auf dem Bauernmärkte ", true)?, ["breakfast.txt"]);
    for (q, wanted) in [
        ("Maerz ", "street.txt"),
        ("STRASSE ", "street.txt"),
        ("prüfungs", "Pruefungsordnung.txt"),
        ("raccoon ", "theory.txt"),
        ("theories ", "theory.txt"),
    ] {
        assert_eq!(paths(q, true)?, [wanted], "{q}");
        assert!(paths(q, false)?.is_empty(), "{q}");
    }
    for q in ["\"Bauernmärkte\"", "\"Maerz\""] {
        assert!(paths(q, true)?.is_empty(), "{q}");
    }
    Ok(())
}

#[test]
fn remembered_latin_marks_preserve_the_people_the_originals_really_name()
-> Result<(), Box<dyn Error>> {
    let source = [
        ("spring.txt", "Nevena Šarić", FIRST),
        ("summer.txt", "Ivan Đaković", FIRST),
        ("autumn.txt", "Petra Čačić", FIRST),
        ("market.txt", "Dvořáková", FIRST),
        ("tea.txt", "Żółć", FIRST),
        ("garden.txt", "Mireille Noël", FIRST),
        ("literal.txt", "Vera Markovic", FIRST),
        ("marked.txt", "Sara Marković", FIRST),
        ("birch.txt", "Ana Šimič", FIRST),
        ("cedar.txt", "Mira Šimić", FIRST),
        ("ticket.txt", "KT-48-971", FIRST),
        ("mirror.txt", "Астра", FIRST), // Cyrillic, not Latin.
    ];
    let f = Fixture::with_files("remembered-latin", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut get = |q: &str, typed: bool| -> Result<Vec<String>, Box<dyn Error>> {
        let r = Request::new(q);
        let page = if typed {
            app.typing(&r, &mut session, true)?
        } else {
            app.search(&r, &mut session)?
        };
        Ok(page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(h) => h.file.path.clone(),
                jsr_api::DiscoveryHit::Name(h) => String::from_utf8_lossy(&h.path).into_owned(),
            })
            .collect())
    };
    for (q, file) in [
        ("Saric", "spring.txt"),
        ("Dakovic", "summer.txt"),
        ("Cacic", "autumn.txt"),
        ("Dvorakova", "market.txt"),
        ("Zolc", "tea.txt"),
        ("Noel", "garden.txt"),
    ] {
        assert_eq!(get(q, true)?, [file], "{q}");
        assert!(get(q, false)?.is_empty(), "{q}");
    }
    // A precise name must not give its place to its neighbour: the exact
    // spelling first, the other one below it. Where neither person is an
    // exact spelling, the two distinct originals remain distinct.
    assert_eq!(get("Markovic", true)?, ["literal.txt", "marked.txt"]);
    assert_eq!(get("Marković", true)?, ["marked.txt", "literal.txt"]);
    let mut both = get("Simic", true)?;
    both.sort();
    assert_eq!(both, ["birch.txt", "cedar.txt"]);
    for q in ["\"Saric\"", "KT48972", "Astra"] {
        assert!(get(q, true)?.is_empty(), "{q}");
    }
    Ok(())
}

#[test]
fn an_unread_file_can_answer_by_its_marked_basename_but_never_by_guessed_text()
-> Result<(), Box<dyn Error>> {
    let source = [
        ("Pictures/Meet Šarić.wxyz", "no text", FIRST),
        ("Pictures/Agenda Šarić.wxyz", "other bytes", FIRST),
        ("Letters/Šarić/head.mov", "movie bytes", FIRST),
        ("Other/Marked Marković.wxyz", "other bytes", FIRST),
        ("Other/Plain Markovic.wxyz", "other bytes", FIRST),
    ];
    let f = Fixture::with_files("remembered-unread-names", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let r = Request::new("Saric");
    assert!(app.search(&r, &mut session)?.hits.is_empty());
    let p = app.typing(&r, &mut session, false)?;
    assert_eq!((p.name_matches, p.word_matches, p.total), (2, 0, 2));
    let mut files = Vec::new();
    for h in &p.hits {
        let jsr_api::DiscoveryHit::Name(h) = h else {
            panic!("invented a reading")
        };
        assert!(!h.has_record);
        files.push(String::from_utf8_lossy(&h.path).into_owned());
    }
    files.sort();
    assert_eq!(
        files,
        ["Pictures/Agenda Šarić.wxyz", "Pictures/Meet Šarić.wxyz"]
    );
    let p = app.typing(&Request::new("Markovic"), &mut session, false)?;
    assert_eq!(p.total, 1);
    let jsr_api::DiscoveryHit::Name(h) = &p.hits[0] else {
        panic!("expected literal location")
    };
    assert!(h.path.ends_with(b"Plain Markovic.wxyz"));
    for q in ["\"Saric\"", "aric", "Sa ric"] {
        assert!(
            app.typing(&Request::new(q), &mut session, false)?
                .hits
                .is_empty(),
            "{q}"
        );
    }
    Ok(())
}

#[test]
fn compact_clues_require_the_actual_adjacent_words_or_one_distinct_printed_identifier()
-> Result<(), Box<dyn Error>> {
    let source = [
        ("notice.txt", "Die Hafen Lampe leuchtet unten.", FIRST),
        ("other.txt", "Im Hafen brennt die rote Lampe.", FIRST),
        ("boundary.txt", "Am Fjord. Dunst kommt vom Wasser.", FIRST),
        ("literal.txt", "Ein Lindenpark blieb übrig.", FIRST),
        ("nearby.txt", "Der Linden Park ist neu.", FIRST),
        ("KT-48-971 notice.wxyz", "unknown", FIRST),
        ("KT-48-972 notice.wxyz", "unknown", FIRST),
        ("KT-04-8971 notice.wxyz", "unknown", FIRST),
        ("QT-12-349.wxyz", "one unique paper", FIRST),
        ("QT-123-49.wxyz", "second distinct paper", FIRST),
        ("LOG-2026-03-07.wxyz", "dated note", FIRST),
    ];
    let f = Fixture::with_files("whole-printed-clues", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut get = |q: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let p = app.typing(&Request::new(q), &mut session, false)?;
        Ok(p.hits
            .iter()
            .map(|h| match h {
                jsr_api::DiscoveryHit::Name(n) => String::from_utf8_lossy(&n.path).into_owned(),
                jsr_api::DiscoveryHit::Reading(r) => r.file.path.clone(),
            })
            .collect())
    };
    for (q, n) in [
        ("Hafenlampe", "notice.txt"),
        ("Lindenpark", "literal.txt"),
        ("KT48971", "KT-48-971 notice.wxyz"),
        ("KT048971", "KT-04-8971 notice.wxyz"),
        ("kt48972", "KT-48-972 notice.wxyz"),
    ] {
        assert_eq!(get(q)?, [n], "{q}");
    }
    for q in [
        "Fjorddunst",
        "KT48973",
        "QT12349",
        "LOG20260307",
        "\"Hafenlampe\"",
        "\"KT48971\"",
    ] {
        assert!(get(q)?.is_empty(), "{q}");
    }
    for q in ["Hafenlampe", "KT48971"] {
        assert!(
            app.search(&Request::new(q), &mut session)?.hits.is_empty(),
            "{q}"
        );
    }
    Ok(())
}

#[test]
fn words_some_file_holds_are_searched_exactly_as_typed() -> Result<(), Box<dyn Error>> {
    // Each name, folder, passage and copy here once changed an answer when other
    // forms of words that files hold were searched too.
    let filler = "Die Parteien reichen alle Unterlagen rechtzeitig vor dem Termin ein\n".repeat(4);
    let mut letter = String::new();
    for line in ["Versicherung", "Versicherung", "Versicherung", "Miete"] {
        letter += &format!("Hinweis zur {line} in diesem Schreiben\n{filler}");
    }
    for _ in 0..8 {
        letter += &format!("Versicherungen Mieten Versicherungen Mieten\n{filler}");
    }
    let mut files = vec![
        ("letter-1.txt".to_owned(), "Der Vertrag zur Miete im Haus"),
        ("letter-2.txt".to_owned(), "Miete und Vertrag, noch einmal"),
        ("Mietvertragsentwurf.txt".to_owned(), "Entwurf der Verträge"),
        ("start.txt".to_owned(), "Die Vertragspartner"),
        ("Briefe/brief.txt".to_owned(), letter.as_str()),
        ("Miete/notiz.txt".to_owned(), "Unterlagen zur Versicherung"),
        ("a-kaution.txt".to_owned(), "gleicher Inhalt"),
        ("Kaution/Kautionen.txt".to_owned(), "gleicher Inhalt"),
        ("calendar.txt".to_owned(), "Januar"),
        ("wholesale.txt".to_owned(), "Ein Grosshandel"),
        (
            "wholesale-2.txt".to_owned(),
            "Ein Großhandel, der große Saal",
        ),
    ];
    let many: Vec<String> = (b'a'..b'r')
        .map(|c| format!("Straßen{}bau", c as char))
        .collect();
    files.extend(
        many.iter()
            .enumerate()
            .map(|(i, text)| (format!("{i}.txt"), text.as_str())),
    );
    let files: Vec<_> = files
        .iter()
        .map(|(name, text)| (name.as_str(), *text, FIRST))
        .collect();
    let f = Fixture::with_files("typed-held", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    for q in [
        "Vertrag Miete ",
        "Versicherung Miete ",
        "Kaution Januar ",
        "Haus Vertragspartner ",
    ] {
        let request = Request::new(q);
        let literal = app.search(&request, &mut session)?.json(q);
        let typed = app.typing(&request, &mut session, true)?;
        assert_eq!((typed.word_forms, typed.word_starts), (false, None), "{q}");
        assert_eq!(typed.json(q), literal, "{q}");
    }
    // Another spelling of a held word only adds its file below.
    let page = app.typing(&Request::new("Grosshandel "), &mut session, true)?;
    assert!(!page.word_forms);
    assert_eq!(paths_of(&page), ["wholesale.txt", "wholesale-2.txt"]);
    // An unfinished word that longer ones begin with is not missing, however many.
    for (q, starts, first) in [
        ("gross", "used", "wholesale.txt"),
        ("Haus straß", "more", "letter-1.txt"),
    ] {
        let page = app.typing(&Request::new(q), &mut session, false)?;
        let paths: Vec<_> = page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(h) => h.file.path.as_str(),
                jsr_api::DiscoveryHit::Name(_) => "a name",
            })
            .collect();
        assert_eq!(
            (page.word_forms, page.word_starts),
            (false, Some(starts)),
            "{q}"
        );
        assert_eq!(paths, [first], "{q}");
    }
    // Too many longer words in the other spelling ask for another letter.
    let page = app.typing(&Request::new("strassen"), &mut session, false)?;
    assert_eq!((page.word_starts, page.word_matches), (Some("more"), 0));
    Ok(())
}

#[test]
fn a_missing_word_takes_common_forms_but_long_questions_stay_exact() -> Result<(), Box<dyn Error>> {
    let mut files: Vec<(String, &str)> = (0..30)
        .map(|i| (format!("{i}.txt"), "Karte not here"))
        .collect();
    files.push(("rare.txt".into(), "Karten"));
    let files: Vec<_> = files
        .iter()
        .map(|(name, text)| (name.as_str(), *text, FIRST))
        .collect();
    let f = Fixture::with_files("typed-common", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut s = SearchSession::default();
    for (q, forms, matches) in [
        ("Karte ", false, 30),
        ("Karten ", false, 1),
        ("Kartes ", true, 31),
        // "not" is in too many files to stand for "notes".
        ("notes ", false, 0),
        ("a b c d e f g h i j k l Kartes ", false, 0),
        // Repeated words count towards the length too.
        ("a b a b a b a b a b a b Kartes ", false, 0),
    ] {
        let page = app.typing(&Request::new(q), &mut s, false)?;
        assert_eq!(
            (page.word_forms, page.word_matches),
            (forms, matches),
            "{q}"
        );
    }
    Ok(())
}

#[test]
fn a_removed_file_does_not_hide_other_spellings() -> Result<(), Box<dyn Error>> {
    let kept = [
        ("kalender.txt", "Das Frühstück", FIRST),
        ("other.txt", "Mittag", FIRST),
    ];
    let mut files = kept.to_vec();
    files.push(("old.txt", "Der Fruehstueckstisch, die Maerkte", FIRST));
    let f = Fixture::with_files("typed-removed", &files)?;
    let mut s = SearchSession::default();
    let mut ask = |q: &str| -> Result<_, Box<dyn Error>> {
        let pin = f.open()?;
        let app = pin.discovery();
        let page = app.typing(&Request::new(q), &mut s, false)?;
        Ok((page.word_forms, page.word_matches))
    };
    assert_eq!(ask("Fruehstueck")?, (false, 1));
    f.run_again(&kept)?;
    assert_eq!(ask("Fruehstueck")?, (true, 1));
    // Nor does a form only the removed file had count as found.
    assert_eq!(ask("Markt ")?, (false, 0));
    Ok(())
}

#[test]
fn typing_recovers_only_a_unique_absent_word() -> Result<(), Box<dyn Error>> {
    let source = [
        (
            "slides.txt",
            "Titration curves from the chemistry lab",
            FIRST,
        ),
        ("notes.txt", "Die Prüfung beginnt am Morgen", FIRST),
        ("things.txt", "clamps clumps", FIRST),
        ("manusscript.txt", "Unrelated note", FIRST),
        ("work.txt", "The manuscript was ready", FIRST),
    ];
    let f = Fixture::with_files("typo-cues", &source)?;
    let ix = f.open()?;
    let discovery = ix.discovery();
    let mut s = SearchSession::default();
    for (q, file) in [
        ("titraton", "slides.txt"),
        ("titartion", "slides.txt"),
        ("titraation", "slides.txt"),
        ("titratipn", "slides.txt"),
        ("prüfugn", "notes.txt"),
    ] {
        let q = Request::new(q);
        assert!(discovery.search(&q, &mut s)?.hits.is_empty());
        let page = discovery.typing(&q, &mut s, true)?;
        assert_eq!(page.hits.len(), 1, "missed {}", q.question);
        let jsr_api::DiscoveryHit::Reading(h) = &page.hits[0] else {
            panic!("no reading")
        };
        assert_eq!(h.file.path, file);
    }
    for q in [
        "clmps ",
        "manusscript ",
        "\"titraton\"",
        "rto ",
        "titratio ",
    ] {
        let q = Request::new(q);
        let a = discovery.search(&q, &mut s)?.json(&q.question);
        let b = discovery.typing(&q, &mut s, true)?.json(&q.question);
        assert_eq!(a, b, "{}", q.question);
    }
    Ok(())
}

#[test]
fn recorded_folder_and_unread_filename_block_an_uninvited_guess() -> Result<(), Box<dyn Error>> {
    let source = [
        ("Kunden/Hofmann/ein.txt", "a different reading", FIRST),
        ("Kunden/Hofmann/zwei.txt", "unrelated second reading", FIRST),
        ("Archiv/Hofmann Hochzeit.mov", "image bytes only", FIRST),
        ("Archiv/Neumenn.mov", "movie bytes only", FIRST),
        ("Briefe/1.txt", "Hoffmann Neumann Hochzeit", FIRST),
        ("Briefe/2.txt", "Hoffmann Neumann Hochzeit again", FIRST),
        ("Briefe/3.txt", "Hoffmann Neumann Hochzeit once more", FIRST),
    ];
    let f = Fixture::with_files("folder-and-unread-veto", &source)?;
    let ix = f.open()?;
    let app = ix.discovery();
    let mut session = SearchSession::default();
    for q in ["kunden hofmann", "hofmann hochzeit", "neumenn "] {
        let q = Request::new(q);
        let literal = app.search(&q, &mut session)?;
        let typed = app.typing(&q, &mut session, true)?;
        assert!(!literal.hits.is_empty(), "invalid fixture: {}", q.question);
        assert!(
            typed.word_corrections.is_empty(),
            "{}: {:?}",
            q.question,
            typed.word_corrections
        );
        assert_eq!(
            typed.json(&q.question),
            literal.json(&q.question),
            "{}",
            q.question
        );
    }
    Ok(())
}

#[test]
fn a_live_word_form_wins_over_a_unique_typo() -> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "word-form-veto",
        &[
            ("report.txt", "A family gathered for breakfast", FIRST),
            (
                "other.txt",
                "Famillies is the invented name on this map",
                FIRST,
            ),
        ],
    )?;
    let ix = f.open()?;
    let app = ix.discovery();
    let q = Request::new("families ");
    let p = app.typing(&q, &mut SearchSession::default(), true)?;
    assert!(p.word_forms);
    assert!(p.word_corrections.is_empty());
    assert_eq!(p.total, 1);
    Ok(())
}

#[test]
fn desktop_local_calendar_keeps_both_midnights_and_the_final_nanosecond()
-> Result<(), Box<dyn Error>> {
    // Europe/Berlin spring 2026: 00:00 on March 1 is 23:00Z in February;
    // June 1 is 22:00Z in May. Neither offset can be reused for the other end.
    let start = 1_772_319_600i64;
    let after = 1_780_264_800i64;
    let ns = |s: i64| i128::from(s) * 1_000_000_000;
    let files = [
        ("February.txt", "calendar boundary", ns(start) - 1),
        ("March.txt", "calendar starting edge", ns(start)),
        ("May.txt", "calendar ending edge", ns(after) - 1),
        ("June.txt", "calendar next day", ns(after)),
    ];
    let f = Fixture::with_files("desktop-civil-calendar", &files)?;
    let ix = f.open()?;
    let app = ix.discovery();
    let mut session = SearchSession::default();
    let mut r = Request::new("calendar");
    r.window_calendar = Some((Some(start), Some(after)));
    let p = app.typing(&r, &mut session, true)?;
    let mut paths = p
        .hits
        .iter()
        .map(|h| match h {
            jsr_api::DiscoveryHit::Reading(h) => h.file.path.as_str(),
            jsr_api::DiscoveryHit::Name(_) => "unexpected name row",
        })
        .collect::<Vec<_>>();
    paths.sort();
    assert_eq!(paths, ["March.txt", "May.txt"]);
    let mut ordinary = Request::new("calendar");
    ordinary.changed_from = Some("2026-03-01".into());
    ordinary.changed_to = Some("2026-05-31".into());
    let p = app.search(&ordinary, &mut session)?;
    let mut paths = p
        .hits
        .iter()
        .map(|h| match h {
            jsr_api::DiscoveryHit::Reading(h) => h.file.path.as_str(),
            _ => "unexpected",
        })
        .collect::<Vec<_>>();
    paths.sort();
    assert_eq!(paths, ["June.txt", "May.txt"]);
    Ok(())
}

#[test]
fn excluding_a_word_checks_read_and_unread_filenames_in_both_lists() -> Result<(), Box<dyn Error>> {
    let source = [
        ("tide-draft.mov", "unread binary", FIRST),
        ("tide-keep.mov", "other image", FIRST),
        ("tide-draft.txt", "a calm tide", FIRST),
        ("tide-final.txt", "a different tide", FIRST),
        ("tide-copy.txt", "a draft was carried by the tide", FIRST),
    ];
    let f = Fixture::with_files("without-file-fields", &source)?;
    let ix = f.open()?;
    let app = ix.discovery();
    let mut session = SearchSession::default();
    let mut q = Request::new("tide");
    q.without_word = Some("draft".into());
    let p = app.typing(&q, &mut session, true)?;
    let mut mixed = p
        .hits
        .iter()
        .map(|h| match h {
            jsr_api::DiscoveryHit::Name(n) => String::from_utf8_lossy(&n.path).into_owned(),
            jsr_api::DiscoveryHit::Reading(h) => h.file.path.clone(),
        })
        .collect::<Vec<_>>();
    mixed.sort();
    assert_eq!(mixed, ["tide-final.txt", "tide-keep.mov"]);
    let p = app.recorded_names()?.filtered(&q)?;
    let mut names = p
        .hits
        .iter()
        .map(|n| String::from_utf8_lossy(&n.path).into_owned())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, mixed);
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn an_ocr_language_offer_respects_chosen_subfolders_and_languages() -> Result<(), Box<dyn Error>> {
    let files=(0..4).map(|i|(format!("research/paper-{i}.txt"),format!("Die Grafik wird für diese Aufgabe verwendet. Der Text und das Bild sind auch in einer anderen Sammlung, aber nicht mit anderen Werten. Nummer {i}."))).collect::<Vec<_>>();
    let source = files
        .iter()
        .map(|(n, t)| (n.as_str(), t.as_str(), FIRST))
        .collect::<Vec<_>>();
    let f = Fixture::with_files("selected-folder-and-lang", &source)?;
    let ix = f.open()?;
    let places = jsr_sys::Places {
        settings: f.directory.join("settings"),
        data: f.directory.join("data"),
        models: f.directory.join("models"),
        run: f.directory.join("run"),
    };
    let mut chosen =
        jsr_settings::edit(&places, None, jsr_settings::Edit::Add(f.source.clone()))?.settings;
    chosen.ocr_languages = vec!["eng".into()];
    assert_eq!(ix.scan_language_hint(&chosen)?, Some("deu"));
    chosen.ocr_languages.push("deu".into());
    assert_eq!(ix.scan_language_hint(&chosen)?, None);
    chosen.ocr_languages = vec!["eng".into()];
    chosen.folders[0].left_out.push("research/".into());
    assert_eq!(ix.scan_language_hint(&chosen)?, None);
    chosen.folders.clear();
    assert_eq!(ix.scan_language_hint(&chosen)?, None);
    Ok(())
}

#[test]
fn desktop_filters_then_sorts_the_same_mixed_matches_before_paging() -> Result<(), Box<dyn Error>> {
    let files = [
        ("set/old.txt", "titration titration titration", FIRST),
        ("set/new.txt", "titration endpoint", FIRST + 2 * DAY),
        ("set/later.md", "titration indicator", FIRST + 3 * DAY),
        ("other/decoy.txt", "titration unrelated", FIRST + 4 * DAY),
        ("set/before.txt", "titration earlier", FIRST - DAY),
    ];
    let f = Fixture::with_files("desk-clues", &files)?;
    let ix = f.open()?;
    let app = ix.discovery();
    let mut session = SearchSession::default();
    let mut q = Request::new("titrat");
    q.mode = Some(Mode::Words);
    q.inside = Some(f.source.join("set").to_string_lossy().into());
    q.kinds = vec!["text".into()];
    q.changed_from = Some("2023-01-01".into());
    q.order = Some("newest".into());
    q.n = 1;
    assert!(
        app.search(&q, &mut session).is_err(),
        "literal mixed protocol retained"
    );
    for (i, want) in ["set/later.md", "set/new.txt", "set/old.txt"]
        .iter()
        .enumerate()
    {
        q.from = i;
        q.at = Some(ix.at().to_owned());
        let p = app.typing(&q, &mut session, true)?;
        assert_eq!(p.total, 3);
        let jsr_api::DiscoveryHit::Reading(h) = &p.hits[0] else {
            panic!("expected a reading")
        };
        assert_eq!(&h.file.path, want);
    }
    Ok(())
}

#[test]
fn explicit_exclusion_applies_before_ranking_to_content_names_copies_and_pages()
-> Result<(), Box<dyn Error>> {
    let source = [
        ("one.txt", "amber safe", FIRST),
        ("two.txt", "amber draft", FIRST),
        ("draft.txt", "amber other", FIRST),
        ("copy-of-two.txt", "amber draft", FIRST),
        ("after.txt", "amber drafter", FIRST),
    ];
    let f = Fixture::with_files("without-word", &source)?;
    let ix = f.open()?;
    let app = ix.discovery();
    let mut s = SearchSession::default();
    let mut q: Request = serde_json::from_value(
        serde_json::json!({"question":"amber","mode":"words","without_word":"draft","n":1}),
    )?;
    q.at = Some(ix.at().to_owned());
    let mut paths = Vec::new();
    for i in [0, 1] {
        q.from = i;
        let result = app.typing(&q, &mut s, true)?;
        assert_eq!(result.total, 2);
        let jsr_api::DiscoveryHit::Reading(h) = &result.hits[0] else {
            panic!("expected a reading")
        };
        paths.push(h.file.path.clone());
    }
    paths.sort();
    assert_eq!(paths, ["after.txt", "one.txt"]);
    let q: Request = serde_json::from_value(
        serde_json::json!({"question":"txt","mode":"words","without_word":"draft"}),
    )?;
    let names = ix.names()?;
    let n = names.filtered(&q)?;
    assert_eq!(n.total, 2);
    Ok(())
}

#[test]
fn desktop_chronology_uses_the_chosen_copy_not_another_copy_date() -> Result<(), Box<dyn Error>> {
    let source = [
        ("a-other-copy.txt", "amber set discovery", FIRST + 2 * DAY),
        ("comparison.txt", "amber set measurement", FIRST + DAY),
        ("z/set/preferred.txt", "amber set discovery", FIRST),
    ];
    let f = Fixture::with_files("date-of-representative", &source)?;
    let ix = f.open()?;
    let app = ix.discovery();
    let mut session = SearchSession::default();
    let mut q = Request::new("amber set");
    q.mode = Some(Mode::Words);
    q.order = Some("newest".into());
    q.at = Some(ix.at().into());
    q.n = 1;
    for (grouped, expected) in [
        (true, vec!["comparison.txt", "z/set/preferred.txt"]),
        (
            false,
            vec!["a-other-copy.txt", "comparison.txt", "z/set/preferred.txt"],
        ),
    ] {
        for (page, &want) in expected.iter().enumerate() {
            q.from = page;
            let result = app.typing(&q, &mut session, grouped)?;
            assert_eq!(result.total, expected.len());
            let jsr_api::DiscoveryHit::Reading(hit) = &result.hits[0] else {
                panic!("expected a reading");
            };
            assert_eq!(&hit.file.path, want);
            if grouped && page == 1 {
                let family = &result.groups[0];
                assert_eq!(
                    family
                        .representative
                        .as_ref()
                        .map(|copy| copy.path.as_slice()),
                    Some(b"z/set/preferred.txt".as_slice())
                );
                assert_eq!(family.copies[0].path, b"a-other-copy.txt");
            }
        }
    }
    Ok(())
}

#[test]
fn location_pages_keep_relevance_and_date_order_before_slicing() -> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "location-date-page",
        &[
            ("record-old.txt", "distant place", FIRST),
            ("record.txt", "confirm value", FIRST + DAY),
            ("record-recent.txt", "same week", FIRST + 2 * DAY),
        ],
    )?;
    let ix = f.open()?;
    let names = ix.names()?;
    let mut req = Request::new("record");
    req.from = 1;
    req.n = 1;
    req.mode = Some(Mode::Words);
    req.at = Some(ix.at().into());
    assert_eq!(
        names.filtered(&req)?.json("record"),
        names.search("record", 1, 1)?.json("record")
    );
    assert_eq!(names.search("record", 0, 0)?.total, 3);
    req.order = Some("newest".into());
    for (page, want) in ["record-recent.txt", "record.txt", "record-old.txt"]
        .iter()
        .enumerate()
    {
        req.from = page;
        let dated = names.filtered(&req)?;
        assert_eq!(dated.total, 3);
        assert_eq!(dated.hits[0].path, want.as_bytes());
    }
    Ok(())
}

#[test]
fn desktop_chronology_keeps_similarity_anchored_across_pages() -> Result<(), Box<dyn Error>> {
    let source = [
        (
            "lead.txt",
            "amber amber amber amber the field team records two quiet readings for every beacon on the eastern footpath at dusk before the evening bell",
            FIRST,
        ),
        (
            "other.txt",
            "amber the field team records two quiet readings for every beacon on the eastern footpath at dusk before the painted gate",
            FIRST + DAY,
        ),
    ];
    let f = Fixture::with_files("date-of-similarity", &source)?;
    let ix = f.open()?;
    let app = ix.discovery();
    let mut session = SearchSession::default();
    let mut q = Request::new("amber");
    q.mode = Some(Mode::Words);
    q.at = Some(ix.at().into());
    q.n = 1;
    q.from = 1;
    let earlier_rank = app.typing(&q, &mut session, true)?;
    assert_eq!(earlier_rank.total, 2);
    assert_eq!(earlier_rank.groups[0].similar_to, Some(1));
    q.order = Some("newest".into());
    q.from = 0;
    let newest = app.typing(&q, &mut session, true)?;
    assert_eq!(newest.total, 2);
    assert_eq!(newest.groups[0].similar_to, Some(2));
    Ok(())
}

#[test]
fn a_replaced_near_word_no_longer_blocks_the_live_spelling() -> Result<(), Box<dyn Error>> {
    let source = [
        ("instructions.txt", "Use clamps to attach the frame", FIRST),
        ("old.txt", "Brush away dirt clumps", FIRST),
    ];
    let f = Fixture::with_files("typo-live-neighbour", &source)?;
    let q = Request::new("clmps ");
    let mut session = SearchSession::default();
    {
        let ix = f.open()?;
        let app = ix.discovery();
        let page = app.typing(&q, &mut session, true)?;
        assert!(page.word_corrections.is_empty());
    }
    f.run_again(&source[..1])?;
    let ix = f.open()?;
    let app = ix.discovery();
    let page = app.typing(&q, &mut session, true)?;
    assert_eq!(
        page.word_corrections,
        [("clmps".to_owned(), "clamps".to_owned())]
    );
    assert_eq!(page.hits.len(), 1);
    Ok(())
}

#[test]
fn replaced_typing_drops_the_page_without_changing_the_next_answer() -> Result<(), Box<dyn Error>> {
    use std::cell::Cell;
    let files: Vec<_> = (0..18)
        .map(|i| {
            (
                format!("trial-{i}.txt"),
                format!("Lumen trace {i}. Only made-up text for the cancel and restart check."),
            )
        })
        .collect();
    let source: Vec<_> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str(), FIRST))
        .collect();
    let fixture = Fixture::with_files("superseded-discovery", &source)?;
    let pin = fixture.open()?;
    let app = pin.discovery();
    let mut request = Request::new("lumen");
    request.mode = Some(Mode::Words);
    request.n = 18;
    let mut session = SearchSession::default();
    let full = app.typing(&request, &mut session, true)?;
    assert_eq!(full.locations, 18);
    assert_eq!(full.hits.len(), 18);
    let expected = full.json(&request.question);
    for visits in [0, 2, 8, 26, 42] {
        let checks = Cell::new(0);
        let result = app.typing_while(&request, &mut session, true, || {
            let already = checks.get();
            checks.set(already + 1);
            already < visits
        })?;
        assert!(result.is_none(), "returned a page at check {visits}");
        assert_eq!(checks.get(), visits + 1);
        let next = app
            .typing_while(&request, &mut session, true, || true)?
            .ok_or("lost an unreplaced page")?;
        assert_eq!(next.json(&request.question), expected);
    }

    let mut prepared = app
        .prepare_typing(&request, &mut session, true, 18, || true)?
        .ok_or("no prepared search")?;
    assert_eq!(prepared.next_from(), Some(0));
    let first = prepared.next_page(8, || true)?.ok_or("no first portion")?;
    assert_eq!(prepared.next_from(), Some(8));
    let rest = prepared.next_page(10, || true)?.ok_or("no rest")?;
    assert_eq!(prepared.next_from(), None);
    assert_eq!(first.total, rest.total);
    assert_eq!(rest.from, 8);
    assert!(std::sync::Arc::ptr_eq(&first.content, &rest.content));
    let mut seen = Vec::new();
    for page in [first, rest] {
        let json = serde_json::from_str::<serde_json::Value>(&page.json(&request.question))?;
        seen.extend(json["hits"].as_array().ok_or("no hits")?.iter().cloned());
    }
    let full = serde_json::from_str::<serde_json::Value>(&expected)?;
    assert_eq!(&seen, full["hits"].as_array().ok_or("no full hits")?);

    let mut stopped = app
        .prepare_typing(&request, &mut session, true, 12, || true)?
        .ok_or("no second prepared search")?;
    let checks = Cell::new(0);
    let newer = stopped.next_page(8, || {
        let count = checks.get();
        checks.set(count + 1);
        count < 2
    })?;
    assert!(newer.is_none());
    assert_eq!(stopped.next_from(), None);
    assert!(stopped.next_page(4, || true).is_err());
    Ok(())
}

#[test]
fn corroborate_a_partial_filename_with_a_different_complete_body_word() -> Result<(), Box<dyn Error>>
{
    let files = [
        (
            "Reference.txt",
            "412 lantern 412 lantern lamp from the workshop.",
            FIRST,
        ),
        (
            "Invoice54122.txt",
            "412 issued for an entirely different purchase on Friday morning.",
            FIRST,
        ),
        (
            "Sheet94128.txt",
            "Someone returned the brass lantern today.",
            FIRST,
        ),
    ];
    let f = Fixture::with_files("partial-filename-body-witness", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut req = Request::new("412 lantern");
    req.mode = Some(Mode::Words);
    for route in ["discovery", "typing", "grouped"] {
        let page = match route {
            "discovery" => app.search(&req, &mut session)?,
            _ => app.typing(&req, &mut session, route == "grouped")?,
        };
        let paths: Vec<_> = page
            .hits
            .iter()
            .map(|h| match h {
                jsr_api::DiscoveryHit::Reading(h) => h.file.path.as_str(),
                jsr_api::DiscoveryHit::Name(_) => "<unexpected filename-only hit>",
            })
            .collect();
        assert_eq!(
            paths,
            ["Sheet94128.txt", "Reference.txt", "Invoice54122.txt"],
            "{route}: a repeated number is not a second clue"
        );
    }
    Ok(())
}

#[test]
fn a_joined_word_beats_scattered_parts_but_never_a_printed_pair() -> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "joined-word",
        &[
            (
                "one.txt",
                "Die Dachrinne war mit Herbstlaub gefüllt. Rettich",
                FIRST,
            ),
            (
                "two.txt",
                "Dach auf dem roten Haus. Vor der alten Mauer ist eine Rinne.",
                FIRST,
            ),
            ("three.txt", "Die Butter Dose ist im Schrank.", FIRST),
            ("four.txt", "Butterdose aus Keramik.", FIRST),
            ("five.txt", "Eine Buchstütze", FIRST),
        ],
    )?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut files = |q: &str, typed: bool| -> Result<Vec<String>, Box<dyn Error>> {
        let r = Request::new(q);
        let page = if typed {
            app.typing(&r, &mut session, true)?
        } else {
            app.search(&r, &mut session)?
        };
        page.hits
            .iter()
            .map(|h| match h {
                jsr_api::DiscoveryHit::Reading(h) => Ok(h.file.path.clone()),
                _ => Err("expected reading".into()),
            })
            .collect()
    };
    assert_eq!(files("Dach Rinne", false)?, ["two.txt"]);
    assert_eq!(files("Butter Dose", true)?, ["three.txt"]);
    assert_eq!(files("Rinne Dach", true)?, ["two.txt", "one.txt"]);
    assert_eq!(files("Dach/Rinne", true)?, ["two.txt"]);
    assert!(files("\"Dach Rinne\"", true)?.is_empty());
    assert_eq!(files("Dach Rinne", true)?, ["one.txt", "two.txt"]);
    assert_eq!(files("Dach Rinne Rettich", true)?, ["one.txt", "two.txt"]);
    assert_eq!(files("Buch Stütze", true)?, ["five.txt"]);
    Ok(())
}

#[test]
fn initial_dj_finds_stroked_d_before_a_typo_but_never_over_exact_names()
-> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "initial-dj",
        &[
            ("note.txt", "Mila Đurišin", FIRST),
            ("other.txt", "Oskar Durisin", FIRST),
            ("literal.txt", "Nina Djakovic", FIRST),
            ("marked.txt", "Lena Đaković", FIRST),
            ("Đukić.wxyz", "unread", FIRST),
            ("Djuras.wxyz", "unread", FIRST),
            ("Đuraš.wxyz", "unread", FIRST),
        ],
    )?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    // An exact spelling comes first; a marked one some file holds below it.
    for (q, path, total) in [
        ("Djurisin", "note.txt", 1),
        ("Mila Djurisin", "note.txt", 1),
        ("DJUKIC", "Đukić.wxyz", 1),
        ("Durisin", "other.txt", 2),
        ("Djakovic", "literal.txt", 2),
        ("Djuras", "Djuras.wxyz", 1),
    ] {
        let page = app.typing(&Request::new(q), &mut session, true)?;
        assert_eq!(page.total, total, "{q}");
        let got = match &page.hits[0] {
            jsr_api::DiscoveryHit::Reading(h) => &h.file.path,
            jsr_api::DiscoveryHit::Name(h) => std::str::from_utf8(&h.path)?,
        };
        assert_eq!(got, path, "{q}");
        assert!(page.word_corrections.is_empty());
    }
    for q in ["Djurisin", "Djukic"] {
        assert_eq!(app.search(&Request::new(q), &mut session)?.total, 0);
        assert_eq!(
            app.typing(&Request::new(format!("\"{q}\"")), &mut session, true)?
                .total,
            0
        );
    }
    Ok(())
}

#[test]
fn spaced_or_dashed_receipt_numbers_still_require_a_complete_unique_label()
-> Result<(), Box<dyn Error>> {
    let source = [
        ("Return PR 36 513 signed.wxyz", "x", FIRST),
        ("Invoice RB–39–480.wxyz", "x", FIRST),
        ("Return TR 37 911 8.wxyz", "x", FIRST),
        ("Return TR 37 911  8.wxyz", "x", FIRST),
        ("Label PL 2025 09 07.wxyz", "x", FIRST),
        ("Label OL 37 221a.wxyz", "x", FIRST),
        ("Label WR 37 221.wxyz", "x", FIRST),
        ("Label WR-372-21.wxyz", "x", FIRST),
    ];
    let f = Fixture::with_files("printed-space", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    for q in ["PR36514", "TR37911", "PL20250907", "OL37221", "\"RB39480\""] {
        assert_eq!(
            app.typing(&Request::new(q), &mut session, true)?.total,
            0,
            "{q}"
        );
    }
    for (q, i) in [("pr36513", 0), ("RB39480", 1)] {
        let request = Request::new(q);
        assert!(app.search(&request, &mut session)?.hits.is_empty());
        let page = app.typing(&request, &mut session, true)?;
        assert_eq!(page.total, 1, "{q}");
        let jsr_api::DiscoveryHit::Name(name) = &page.hits[0] else {
            return Err("invented a reading".into());
        };
        assert_eq!(name.path, source[i].0.as_bytes());
    }
    assert_eq!(
        app.typing(&Request::new("WR37221"), &mut session, true)?
            .total,
        0
    );
    Ok(())
}

#[test]
fn printed_numbers_end_after_the_last_numeric_group() -> Result<(), Box<dyn Error>> {
    let source = [
        ("NX-63-024 99.txt", "a", FIRST),
        ("NX-63-024.txt", "b", FIRST),
        ("GR_59_003  1.wxyz", "c", FIRST),
        ("VS–91–007 8-7.txt", "d", FIRST),
        ("FK-38105 notice.txt", "e", FIRST),
        ("FK-38105 9.txt", "f", FIRST),
        ("CX 28316.txt", "g", FIRST),
        ("CX 28316 2.txt", "h", FIRST),
        ("TK36-492 4.txt", "i", FIRST),
    ];
    let f = Fixture::with_files("mixed-groups", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    for q in ["GR59003", "VS91007", "TK36492", "NX6302", "FK3810"] {
        assert_eq!(
            app.typing(&Request::new(q), &mut session, true)?.total,
            0,
            "{q}"
        );
    }
    for (q, i) in [
        ("NX63024", 1),
        ("NX63024 ", 1),
        ("fk38105", 4),
        ("CX28316", 6),
    ] {
        let page = app.typing(&Request::new(q), &mut session, true)?;
        assert_eq!(page.total, 1, "{q}");
        let jsr_api::DiscoveryHit::Name(name) = &page.hits[0] else {
            return Err("invented a reading".into());
        };
        assert_eq!(name.path, source[i].0.as_bytes());
    }
    Ok(())
}

#[test]
fn split_compound_uses_only_each_files_own_printed_pair() -> Result<(), Box<dyn Error>> {
    let source = [
        (
            "text.txt",
            "Heute kommt der Winter Regen am Nachmittag.",
            FIRST,
        ),
        ("a.txt", "Winter. Regen", FIRST),
        ("b.txt", "Winter/Regen", FIRST),
        ("c.txt", "Winter: Regen", FIRST),
        ("d.txt", "Winter, Regen", FIRST),
        ("e.txt", "Winter\nRegen", FIRST),
        ("Winter Regen.txt", "nearby", FIRST),
    ];
    let f = Fixture::with_files("printed-neighbours", &source[..1])?;
    for n in [1, 2, 6, 7] {
        if n > 1 {
            f.run_again(&source[..n])?;
        }
        let pin = f.open()?;
        let app = pin.discovery();
        let mut session = SearchSession::default();
        let page = app.typing(&Request::new("Winterregen"), &mut session, false)?;
        assert_eq!(page.total, if n == 7 { 2 } else { 1 }, "files={n}");
        for hit in page.hits {
            let jsr_api::DiscoveryHit::Reading(r) = hit else {
                return Err("unexpected name".into());
            };
            assert!(matches!(
                r.file.path.as_str(),
                "text.txt" | "Winter Regen.txt"
            ));
        }
        assert_eq!(
            app.search(&Request::new("Winterregen"), &mut session)?
                .total,
            0
        );
    }
    Ok(())
}

#[test]
fn grouping_does_not_reread_the_long_tail_of_distinct_places() -> Result<(), Box<dyn Error>> {
    let mut files: Vec<_> = (0..768)
        .map(|i| (format!("part/{i:04}.txt"), format!("cobalt {i}")))
        .collect();
    // Two pairs, including one wholly outside the similarity window.
    for i in [3, 699] {
        files.push((format!("z/{i}.txt"), format!("cobalt {i}")));
    }
    let source: Vec<_> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str(), FIRST))
        .collect();
    let fixture = Fixture::with_files("distinct-tail", &source)?;
    let pin = fixture.open()?;
    let app = pin.discovery();
    let mut request = Request::new("cobalt");
    request.mode = Some(Mode::Words);
    request.n = 1000;
    let mut session = SearchSession::default();
    let reader = &pin.index().reader;
    app.recorded_names()?;
    let before = reader.stats()?;
    let plain = app.typing(&request, &mut session, false)?;
    let middle = reader.stats()?;
    let grouped = app.typing(&request, &mut session, true)?;
    let after = reader.stats()?;
    assert_eq!(plain.total, 770);
    assert_eq!(grouped.total, 768);
    assert_eq!(
        grouped
            .groups
            .iter()
            .filter(|g| g.copies.len() == 1)
            .count(),
        2
    );
    // Compare the cost of grouping alone. The head may still read each
    // place and several records for similarity. The tail needs only copies.
    let extra = (after - middle)
        .read_calls
        .saturating_sub((middle - before).read_calls);
    assert!(extra < 650, "grouping took {extra} additional reads");
    Ok(())
}

#[test]
fn typographic_hyphens_do_not_shorten_or_hide_a_printed_file_code() -> Result<(), Box<dyn Error>> {
    let source = [
        ("Photographs MX‐4729.wxyz", "x", FIRST),
        ("Packing FY‑6305.wxyz", "y", FIRST),
        ("Later issue WB-3081‑7.wxyz", "z", FIRST),
        ("New crate XC-4067‐2.wxyz", "q", FIRST),
    ];
    let f = Fixture::with_files("hyphen-groups", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    for (q, i) in [("MX4729", 0), ("fy6305", 1), ("WB30817", 2), ("XC40672", 3)] {
        let page = app.typing(&Request::new(q), &mut session, true)?;
        assert_eq!(page.total, 1, "{q}");
        let jsr_api::DiscoveryHit::Name(name) = &page.hits[0] else {
            return Err("unsupported file presented as a reading".into());
        };
        assert_eq!(name.path, source[i].0.as_bytes(), "{q}");
    }
    for q in ["WB3081", "XC4067", "MX4728", "FY6035"] {
        assert_eq!(
            app.typing(&Request::new(q), &mut session, true)?.total,
            0,
            "{q}"
        );
    }
    Ok(())
}

#[test]
fn an_unread_recording_can_answer_a_complete_apostrophe_variant_by_name()
-> Result<(), Box<dyn Error>> {
    let source = [
        ("Loft/O’Keefe winter inventory.wav", "amber", FIRST),
        ("Barn/O’Keefe rehearsal.wav", "ochre", FIRST),
        ("Loft/O’Keefer keepsake.wav", "cedar", FIRST),
        ("Barn/D'Artois sewing ledger.wav", "silver", FIRST),
        ("Loft/L’Atelier du port.wav", "lime", FIRST),
        ("Loft/Marin’s copy.wav", "lilac", FIRST),
        ("Barn/Marin's copy.wav", "ochre", FIRST),
        ("D’Mine/generic.wav", "plain", FIRST),
        ("Barn/Drum O’Petal-Ash.wav", "scarf", FIRST),
        ("Barn/F'Day next.wav", "clip", FIRST),
        ("Loft/Report.txt", "F’Day", FIRST),
        ("Barn/Dr. L’Orange notes.wav", "citrus", FIRST),
        ("Barn/O’Kiss.wav.bak", "duplicate edition", FIRST),
    ];
    let f = Fixture::with_files("apostrophe-recordings", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut answers = |r: &Request| -> Result<Vec<String>, Box<dyn Error>> {
        let p = app.typing(r, &mut session, false)?;
        let mut paths = Vec::new();
        for hit in &p.hits {
            let jsr_api::DiscoveryHit::Name(h) = hit else {
                return Err("unread-file lookup claimed a text match".into());
            };
            assert!(!h.has_record);
            paths.push(String::from_utf8_lossy(&h.path).into_owned());
        }
        paths.sort();
        Ok(paths)
    };
    for (q, expected) in [
        (
            "O'Keefe",
            vec![
                "Barn/O’Keefe rehearsal.wav",
                "Loft/O’Keefe winter inventory.wav",
            ],
        ),
        (
            "O'Keefe winter inventory",
            vec!["Loft/O’Keefe winter inventory.wav"],
        ),
        (
            "O'Keefe winter inventory.wav",
            vec!["Loft/O’Keefe winter inventory.wav"],
        ),
        (
            "D’Artois sewing ledger",
            vec!["Barn/D'Artois sewing ledger.wav"],
        ),
        ("L'Atelier du port", vec!["Loft/L’Atelier du port.wav"]),
        ("Marin's copy", vec!["Barn/Marin's copy.wav"]),
        ("Marin’s copy", vec!["Loft/Marin’s copy.wav"]),
        ("Dr. L'Orange notes", vec!["Barn/Dr. L’Orange notes.wav"]),
        ("O'Kiss.wav", vec![]),
        ("O'Kee", vec![]),
        ("O'Keefe.wav", vec![]),
        ("O'Petal", vec![]),
        ("D'Mine", vec![]),
        ("OʻKeefe", vec![]),
        ("O′Keefe", vec![]),
        ("OKeefe", vec![]),
        ("\"O'Keefe winter inventory\"", vec![]),
    ] {
        assert_eq!(answers(&Request::new(q))?, expected, "{q}");
    }
    let mut scope = Request::new("O'Keefe");
    scope.inside = Some(f.source.join("Loft").display().to_string());
    assert_eq!(answers(&scope)?, ["Loft/O’Keefe winter inventory.wav"]);
    scope.kinds = vec!["pdf".to_owned()];
    assert!(answers(&scope)?.is_empty());
    let mut scoped_twin = Request::new("Marin's copy");
    scoped_twin.inside = Some(f.source.join("Loft").display().to_string());
    assert_eq!(answers(&scoped_twin)?, ["Loft/Marin’s copy.wav"]);
    let mut scoped_body = Request::new("F’Day");
    scoped_body.inside = Some(f.source.join("Barn").display().to_string());
    assert_eq!(answers(&scoped_body)?, ["Barn/F'Day next.wav"]);

    assert!(
        pin.names()?
            .search("D’Artois sewing ledger", 0, 10)?
            .hits
            .is_empty()
    );
    assert!(
        app.search(&Request::new("D’Artois sewing ledger"), &mut session)?
            .hits
            .is_empty()
    );
    let p = app.typing(&Request::new("F’Day"), &mut session, false)?;
    assert!(p.word_matches > 0);
    assert_eq!(p.name_matches, 0);
    Ok(())
}

#[test]
fn a_printed_number_can_identify_a_refiled_original_in_its_named_folder()
-> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "refiled-number-folder",
        &[
            (
                "Notes/Orchard.txt",
                "The workshop notebook with the red spine.",
                FIRST,
            ),
            (
                "Drawers/Orchard/card 1.txt",
                "These green records were kept for 2026.",
                FIRST,
            ),
            (
                "Drawers/Orchard/card 2.txt",
                "These russet records were kept for 2026.",
                FIRST,
            ),
            (
                "Cabinet/Juniper/ledger.txt",
                "The blue rack. Ticket 5837. Put the blue envelopes here.",
                FIRST,
            ),
            (
                "Desk/Juniper.txt",
                "On that night the reserve chamber used ticket 8926. Put the red envelopes here.",
                FIRST,
            ),
            (
                "Cabinet/reference.txt",
                "The blue rack. Ticket 5837. Put the blue envelopes here.",
                FIRST,
            ),
            (
                "Desk/Coral 3516.txt",
                "Another file with a complete matching name, no printed digits.",
                FIRST,
            ),
            (
                "Cabinet/Coral/manifest.txt",
                "Matching tag 3516. Leave by the window.",
                FIRST,
            ),
            (
                "Desk/Gala hall.txt",
                "Mosaic 6842 is the precise printed code for a different order.",
                FIRST,
            ),
            (
                "Desk/Mosaic.txt",
                "Nothing about the stage. Receipt 1146.",
                FIRST,
            ),
            (
                "Cabinet/Mosaic/manifest.txt",
                "Ticket 6842 is for the stage curtain.",
                FIRST,
            ),
            (
                "Desk/Emerald.txt",
                "The key log is called emerald in the wordmark.",
                FIRST,
            ),
            (
                "Cabinet/NightEmerald/Ledger.txt",
                "Collection label 3159.",
                FIRST,
            ),
        ],
    )?;
    let pin = f.open()?;
    let app = pin.discovery();
    for typed in [false, true] {
        let mut session = SearchSession::default();
        for (q, want) in [
            ("2026 orchard", "Notes/Orchard.txt"),
            ("5837 juniper", "Cabinet/Juniper/ledger.txt"),
            ("juniper 5837", "Cabinet/Juniper/ledger.txt"),
            ("juniper 8926", "Desk/Juniper.txt"),
            ("reference 5837", "Cabinet/reference.txt"),
            ("3516 coral", "Desk/Coral 3516.txt"),
            ("6842 mosaic", "Desk/Gala hall.txt"),
            ("3159 emerald", "Desk/Emerald.txt"),
        ] {
            let req = Request::new(q);
            let page = if typed {
                app.typing(&req, &mut session, true)?
            } else {
                app.search(&req, &mut session)?
            };
            let Some(jsr_api::DiscoveryHit::Reading(first)) = page.hits.first() else {
                return Err(format!("expected a saved reading for {q}").into());
            };
            assert_eq!(first.file.path, want, "typed={typed} {q}");
            if q.contains("5837") && q.contains("juniper") {
                assert!(
                    first
                        .file
                        .lines
                        .iter()
                        .any(|line| line.text.contains("5837"))
                );
                assert!(page.hits.iter().any(|h| matches!(h,jsr_api::DiscoveryHit::Reading(hit) if hit.file.path=="Desk/Juniper.txt")));
            }
        }
    }
    Ok(())
}

#[test]
#[cfg(unix)]
fn a_copied_local_text_link_keeps_the_exact_recorded_original_and_the_mention()
-> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "copied-local-link",
        &[
            ("Hall/Seat key.txt", "Maple drawer.", FIRST),
            ("Hall/Seat%20key.txt", "Birch drawer.", FIRST),
            ("Elsewhere/Maple copy.txt", "Maple drawer.", FIRST),
            ("Notebook.txt", "Initial program.", FIRST),
        ],
    )?;
    let root = f.source.to_str().unwrap();
    let space = format!("file://{root}/Hall/Seat%20key.txt");
    let percent = format!("file://{root}/Hall/Seat%2520key.txt");
    let mention = format!("Rehearsal program. The schedule lists {space} and {percent}.");
    f.run_again(&[
        ("Hall/Seat key.txt", "Maple drawer.", FIRST),
        ("Hall/Seat%20key.txt", "Birch drawer.", FIRST),
        ("Elsewhere/Maple copy.txt", "Maple drawer.", FIRST),
        ("Notebook.txt", &mention, FIRST + DAY),
    ])?;
    let index = f.open()?;
    let names = index.names()?;
    let app = index.discovery();
    let mut session = SearchSession::default();
    for (q, want) in [
        (&space, "Hall/Seat key.txt"),
        (&percent, "Hall/Seat%20key.txt"),
    ] {
        assert_eq!(
            names
                .search(q, 0, 10)?
                .hits
                .iter()
                .map(|h| h.path.as_slice())
                .collect::<Vec<_>>(),
            [want.as_bytes()]
        );
        for typed in [false, true] {
            let req = Request::new(q);
            let page = if typed {
                app.typing(&req, &mut session, true)?
            } else {
                app.search(&req, &mut session)?
            };
            let json: serde_json::Value = serde_json::from_str(&page.json(q))?;
            assert_eq!(json["hits"][0]["path"], want, "typed={typed}");
            assert!(
                json["hits"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|h| h["path"] == "Notebook.txt")
            );
        }
        let quoted = format!("\"{q}\"");
        let json: serde_json::Value = serde_json::from_str(
            &app.search(&Request::new(&quoted), &mut session)?
                .json(&quoted),
        )?;
        assert_eq!(json["hits"][0]["path"], "Notebook.txt");
    }
    Ok(())
}

#[test]
#[cfg(unix)]
fn a_complete_path_preserves_its_recorded_spelling_without_dropping_the_other_original()
-> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "whole-copied-path",
        &[
            ("Items/Case.txt", "Orange ribbon.", FIRST),
            ("Items/case.txt", "Ochre rope.", FIRST),
            ("Items/Café.txt", "Cedar leaf.", FIRST),
            ("Items/Cafe\u{301}.txt", "Pine leaf.", FIRST),
        ],
    )?;
    let pin = f.open()?;
    let names = pin.names()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    for (want, also) in [
        ("Items/case.txt", "Items/Case.txt"),
        ("Items/Case.txt", "Items/case.txt"),
        ("Items/Café.txt", "Items/Cafe\u{301}.txt"),
        ("Items/Cafe\u{301}.txt", "Items/Café.txt"),
    ] {
        let q = f.source.join(want).to_string_lossy().into_owned();
        let first = names.search(&q, 0, 1)?;
        assert_eq!(first.total, 2);
        assert_eq!(first.hits[0].path, want.as_bytes());
        assert_eq!(names.search(&q, 1, 1)?.hits[0].path, also.as_bytes());
        for grouped in [true, false] {
            let req = Request::new(&q);
            let j: serde_json::Value =
                serde_json::from_str(&app.typing(&req, &mut session, grouped)?.json(&q))?;
            assert_eq!(j["hits"][0]["path"], want);
            assert!(
                j["hits"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|h| h["path"] == also)
            );
        }
    }
    assert_eq!(
        names
            .search("case.txt", 0, 10)?
            .hits
            .iter()
            .map(|h| h.path.as_slice())
            .collect::<Vec<_>>(),
        [b"Items/Case.txt".as_slice(), b"Items/case.txt".as_slice()]
    );
    Ok(())
}

#[test]
fn files_holding_the_words_alike_come_newest_first_and_office_locks_stay_out()
-> Result<(), Box<dyn Error>> {
    // Monthly statements of one template: each holds "Miete" once and
    // differs only by a few booking words, so their length order is no order.
    let filler = "Buchung Lastschrift Gutschrift Konto Saldo Datum Betrag Referenz ";
    let statement = |month: usize, extra: usize| {
        format!(
            "Kontoauszug Nr. {month}/2025\nMiete Hausverwaltung Lindental -742,00\n{}{}\n",
            filler.repeat(4),
            "Umsatz ".repeat(extra)
        )
    };
    let texts: Vec<(String, String, i128)> = [(1, 3), (2, 0), (3, 4), (4, 1), (5, 2)]
        .into_iter()
        .map(|(month, extra)| {
            (
                format!("Kontoauszug_2025_0{month}.txt"),
                statement(month, extra),
                FIRST + (month as i128) * 30 * DAY,
            )
        })
        .chain([
            (
                "Mietvertrag.txt".into(),
                "Die Miete ist monatlich zu zahlen. Die Miete steigt nicht.".into(),
                FIRST,
            ),
            (
                "~$Miete Juni.docx".into(),
                "owner".into(),
                FIRST + 200 * DAY,
            ),
            (
                ".~lock.Miete Juli.odt#".into(),
                "owner".into(),
                FIRST + 200 * DAY,
            ),
        ])
        .collect();
    let source: Vec<(&str, &str, i128)> = texts
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("equal-evidence", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let page = app.typing(&Request::new("miete"), &mut SearchSession::default(), false)?;
    let paths: Vec<String> = page
        .hits
        .iter()
        .map(|hit| match hit {
            jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
            jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
        })
        .collect();
    assert_eq!(
        paths,
        [
            "Mietvertrag.txt",
            "Kontoauszug_2025_05.txt",
            "Kontoauszug_2025_04.txt",
            "Kontoauszug_2025_03.txt",
            "Kontoauszug_2025_02.txt",
            "Kontoauszug_2025_01.txt",
        ]
    );
    Ok(())
}

#[test]
fn the_year_asked_for_leads_its_near_identical_papers() -> Result<(), Box<dyn Error>> {
    // Yearly statements of one template differ only by their year; monthly
    // energy statements carry the year in their names but no mortgage.
    let mortgage = |year: usize| {
        format!(
            "Annual mortgage statement\nCabot Building Society, mortgage account 6620-118\n\
             Balance on 31 December {year}: 141,200\nInterest rate 4.19% fixed until 2030, \
             payments are taken on the first working day of each month by Direct Debit\n"
        )
    };
    let energy = |month: usize| {
        format!(
            "Your energy statement\nSevern Energy, account 88120345\nStatement period {month}/2023\n\
             Electricity used 310 kWh, amount due by Direct Debit on the 14th\n"
        )
    };
    let texts: Vec<(String, String, i128)> = (2021..=2025)
        .map(|year| {
            (
                format!("Mortgage/Annual mortgage statement {year}.txt"),
                mortgage(year),
                FIRST + (year as i128 - 2020) * 365 * DAY,
            )
        })
        .chain((1..=9).map(|month| {
            (
                format!("Energy/Severn Energy 2023-0{month}.txt"),
                energy(month),
                FIRST + (month as i128) * 30 * DAY,
            )
        }))
        // A client's yearly sheet holds only figures; its invoices name the
        // client and the year but are not the accounts.
        .chain((2023..=2024).map(|year| {
            (
                format!("Clients/Hollow Oak Bakery/Accounts {year}.txt"),
                "Month Sales Costs VAT\nJan 17148 15504 2519\nFeb 3189 3106 1942\n".into(),
                FIRST + (year as i128 - 2020) * 365 * DAY,
            )
        }))
        .chain((1..=6).map(|n| {
            (
                format!("Clients/Hollow Oak Bakery/2024/Invoice 2024-0{n}.txt"),
                format!("Invoice 2024-0{n}\nHollow Oak Bakery, Hollow Oak Lane\nBookkeeping, six hours\n"),
                FIRST + (n as i128) * 30 * DAY,
            )
        }))
        .collect();
    let source: Vec<(&str, &str, i128)> = texts
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("asked-year", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut q = Request::new("mortgage statement 2023");
    q.mode = Some(Mode::Words);
    q.n = 20;
    let page = app.typing(&q, &mut SearchSession::default(), true)?;
    let paths: Vec<String> = page
        .hits
        .iter()
        .map(|hit| match hit {
            jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
            jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
        })
        .collect();
    assert_eq!(
        paths[0], "Mortgage/Annual mortgage statement 2023.txt",
        "{paths:?}"
    );
    // The other years read alike but lack the year asked for: they are not
    // the same evidence for this question, and nothing calls them so.
    for (path, group) in paths.iter().zip(&page.groups) {
        if path.starts_with("Mortgage/") {
            assert_ne!(group.similar_to, Some(1), "{path} in {paths:?}");
        }
    }
    // A name typed with the year counts as much as the year.
    let mut q = Request::new("hollow oak accounts 2024");
    q.mode = Some(Mode::Words);
    let page = app.typing(&q, &mut SearchSession::default(), true)?;
    match &page.hits[0] {
        jsr_api::DiscoveryHit::Reading(hit) => {
            assert_eq!(hit.file.path, "Clients/Hollow Oak Bakery/Accounts 2024.txt")
        }
        jsr_api::DiscoveryHit::Name(hit) => panic!("{:?}", String::from_utf8_lossy(&hit.path)),
    }
    // Without the year they still read as one kind of paper.
    let mut q = Request::new("mortgage statement");
    q.mode = Some(Mode::Words);
    let page = app.typing(&q, &mut SearchSession::default(), true)?;
    assert_eq!(
        page.groups
            .iter()
            .filter(|g| g.similar_to == Some(1))
            .count(),
        4
    );
    Ok(())
}

#[test]
fn a_remembered_sentence_finds_its_paper_before_files_named_with_one_of_its_words()
-> Result<(), Box<dyn Error>> {
    let source: &[(&str, &str, i128)] = &[
        (
            "Home/Smoke alarms.txt",
            "Smoke alarms in the hall and kitchen.\nPress the test button for five seconds \
             every first Sunday of the month.\n",
            FIRST,
        ),
        (
            "Health/Eye test.txt",
            "Glasses for reading only. Next test in five years.\n",
            FIRST + DAY,
        ),
        (
            "Travel/Packing.txt",
            "Take the small suitcase: the big one does not fit in the boot with the bikes.\n",
            FIRST,
        ),
        // "note" holds "not", "stone" holds "one".
        (
            "Studio/Kiln safety note.txt",
            "Keep the kiln door shut while it is hot, and wear the big gloves.\n",
            FIRST + DAY,
        ),
        (
            "Garden/Stone wall.txt",
            "The wall by the shed needs new mortar in the spring.\n",
            FIRST + DAY,
        ),
        // A name and a word of the text still lift a file that lacks
        // only a little word of the question.
        (
            "Bills/Atlas invoice.txt",
            "Invoice 412, roofing repairs, due in March.\n",
            FIRST,
        ),
        (
            "Letters/Builder.txt",
            "A letter from Atlas about the Atlas invoice, from the invoice desk. \
             Repairs from Atlas, all repairs.\n",
            FIRST + DAY,
        ),
        // A file named with every word asked keeps its lift over a letter
        // holding them in its name and text.
        (
            "Boiler/Boiler service 2022 annual.txt",
            "Annual check, all fine.\n",
            FIRST,
        ),
        (
            "Letters/Boiler.txt",
            "The service in 2022 found a worn seal.\n",
            FIRST + DAY,
        ),
        // The asked day comes before its words in a name and a text.
        ("Pay/Payslip 2024-03.txt", "Paid on 25 March 2024.\n", FIRST),
        (
            "Tax/Council Tax 2024-25.txt",
            "Council Tax 2024-25, band C. Ten payments of 25 pounds, the \
             last in March. March closes the year 2024; 25 pounds in March.\n",
            FIRST + DAY,
        ),
    ];
    let f = Fixture::with_files("remembered-sentence", source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let first = |question: &str| -> Result<String, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(match &page.hits[0] {
            jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
            jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
        })
    };
    assert_eq!(
        first("press the test button for five seconds")?,
        "Home/Smoke alarms.txt"
    );
    assert_eq!(
        first("the big one does not fit in the boot with the bikes")?,
        "Travel/Packing.txt"
    );
    assert_eq!(first("invoice from atlas")?, "Bills/Atlas invoice.txt");
    // One word only in the name, the other only in the text.
    assert_eq!(first("repairs from atlas")?, "Bills/Atlas invoice.txt");
    assert_eq!(
        first("boiler service 2022")?,
        "Boiler/Boiler service 2022 annual.txt"
    );
    assert_eq!(first("25 March 2024")?, "Pay/Payslip 2024-03.txt");
    Ok(())
}

#[test]
fn a_rare_word_with_a_year_finds_its_file_before_the_papers_of_that_year()
-> Result<(), Box<dyn Error>> {
    // Invoices sit in year folders and carry the year in their names; one
    // note holds the rare word and not the year.
    let texts: Vec<(String, String, i128)> = ["Harbour Joinery", "Moorland Cycles"]
        .into_iter()
        .flat_map(|client| {
            (2023..=2025).flat_map(move |year| {
                (9..=12).map(move |n| {
                    (
                        format!("Clients/{client}/{year}/Invoice {year}-{n}.txt"),
                        format!("Invoice {year}-{n}\n{client}\nServices for {n}/{year}.\n"),
                        FIRST + (year as i128 - 2020) * 365 * DAY + n as i128 * DAY,
                    )
                })
            })
        })
        .chain(
            [
                (
                    "Haus/Schornsteinfeger.txt",
                    "Schornsteinfeger Messung, Abgaswerte in Ordnung.\n",
                ),
                // A month asked with a topic: the invoices hold only the month.
                (
                    "House/Boiler record.txt",
                    "Boiler service carried out 14 November 2024, flue fine.\n",
                ),
                (
                    "House/Boiler record 2023.txt",
                    "Boiler service carried out 9 November 2023.\n",
                ),
                // Yearly papers named by their year hold no month; the asked
                // year in the name decides between them, after a paper holding
                // the day itself.
                (
                    "House/Boiler/Boiler service 2024.txt",
                    "Boiler service record, flue fine, all safe.\n",
                ),
                (
                    "House/Boiler/Boiler service 2025.txt",
                    "Boiler service record, flue fine. Next service due November.\n",
                ),
                (
                    "House/Gas/Gas safety 2024.txt",
                    "Gas safety certificate, appliances checked. Renew by December.\n",
                ),
                (
                    "House/Gas/Gas safety 2025.txt",
                    "Gas safety certificate, appliances checked. Renew by June.\n",
                ),
                // A folder named with the subject is no second clue.
                (
                    "Docs/Decision.txt",
                    "The orchard pump retrofit was approved.\n",
                ),
            ]
            .map(|(path, text)| (path.to_owned(), text.to_owned(), FIRST)),
        )
        .chain((1..=6).map(|n| {
            (
                format!("Docs/Orchard Committee/Note-{n}.txt"),
                format!("pump item {n}\n"),
                FIRST + n as i128 * DAY,
            )
        }))
        .collect();
    let source: Vec<(&str, &str, i128)> = texts
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("rare-word-year", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let first = |question: &str| -> Result<String, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(match &page.hits[0] {
            jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
            jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
        })
    };
    assert_eq!(first("schornsteinfeger 2024")?, "Haus/Schornsteinfeger.txt");
    // A year folder still answers for the papers it holds.
    assert!(first("moorland invoice 2024")?.starts_with("Clients/Moorland Cycles/2024/"));
    assert_eq!(
        first("boiler service november 2024")?,
        "House/Boiler record.txt"
    );
    // The month still decides among the papers of the kind asked.
    assert_eq!(
        first("moorland invoice 11/2024")?,
        "Clients/Moorland Cycles/2024/Invoice 2024-11.txt"
    );
    assert_eq!(first("orchard pump")?, "Docs/Decision.txt");
    assert_eq!(
        first("gas safety june 2024")?,
        "House/Gas/Gas safety 2024.txt"
    );
    Ok(())
}

#[test]
fn a_folder_of_pictures_answers_the_question_its_name_answers() -> Result<(), Box<dyn Error>> {
    // Pictures without text, known by their folders; invoices of the same
    // years; one paper holding the words.
    let mut texts: Vec<(String, String, i128)> = (2023..=2024)
        .flat_map(|year| {
            (1..=8).map(move |n| {
                (
                    format!("Clients/Harbour/{year}/Invoice {year}-{n}.txt"),
                    format!("Invoice {year}-{n}\nServices {year}\n"),
                    FIRST + n as i128 * DAY,
                )
            })
        })
        .collect();
    for (folder, count) in [
        ("Pictures/2024 Ostsee", 6),
        ("Pictures/Handy/2024", 6),
        ("Pictures/2023 Harz Wanderung", 4),
    ] {
        for n in 1..=count {
            texts.push((
                format!("{folder}/IMG_{n:04}.jpg"),
                "\u{1}".to_owned(),
                FIRST,
            ));
        }
    }
    texts.push((
        "Reise/Buchung.txt".to_owned(),
        "Ferienwohnung Ostsee Urlaub 2024, Anreise Samstag.\n".to_owned(),
        FIRST,
    ));
    let source: Vec<(&str, &str, i128)> = texts
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("folder-pictures", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let page = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .collect())
    };
    let near = |paths: &[String], folder: &str, within: usize| {
        paths.iter().take(within).any(|p| p.starts_with(folder))
    };
    // The paper holding every word leads; the folder missing only "urlaub"
    // follows, and pictures sharing only the year do not.
    let paths = page("ostsee urlaub 2024")?;
    assert_eq!(paths[0], "Reise/Buchung.txt", "{paths:?}");
    assert!(near(&paths, "Pictures/2024 Ostsee/", 3), "{paths:?}");
    assert!(!near(&paths, "Pictures/Handy/", 8), "{paths:?}");
    // "fotos" asks for pictures, not for a word in their names.
    let paths = page("ostsee urlaub fotos")?;
    assert!(near(&paths, "Pictures/2024 Ostsee/", 3), "{paths:?}");
    // A folder naming every word comes before papers sharing only the year,
    // with a few of its pictures.
    let paths = page("harz wanderung 2023")?;
    assert!(
        paths[0].starts_with("Pictures/2023 Harz Wanderung/"),
        "{paths:?}"
    );
    Ok(())
}

#[test]
fn a_file_named_by_every_word_comes_before_papers_holding_fewer() -> Result<(), Box<dyn Error>> {
    // Invoices and receipts of a cleaner, named by their folder; pictures of
    // a birthday without text; papers holding one of the words.
    let mut texts: Vec<(String, String, i128)> = (1..=10)
        .map(|n| {
            (
                format!("Finances/Invoices/Invoice {n}.txt"),
                format!("Invoice {n} from Northgate Print, services rendered.\n"),
                FIRST + n as i128 * DAY,
            )
        })
        .collect();
    for n in 5..=7 {
        texts.push((
            format!("Finances/Cleaner invoices/2024-0{n}.txt"),
            "Invoice for cleaning services, 3 hours.\n".to_owned(),
            FIRST,
        ));
    }
    texts.push((
        "Bilder/Geburtstag Paul 2024/Einladung.txt".to_owned(),
        "Einladung zum Geburtstag: Samstag um drei, Kuchen und Spiele.\n".to_owned(),
        FIRST,
    ));
    for n in 1..=4 {
        texts.push((
            format!("Bilder/Geburtstag Paul 2024/IMG_{n:04}.jpg"),
            "\u{1}".to_owned(),
            FIRST,
        ));
    }
    for n in 1..=3 {
        texts.push((
            format!("Bilder/2024 Ostsee/IMG_{n:04}.jpg"),
            "\u{1}".to_owned(),
            FIRST,
        ));
        texts.push((
            format!("Finances/Statements/Statement 2024-{n}.txt"),
            format!("Statement 2024-{n}, balance carried forward.\n"),
            FIRST + 30 * DAY,
        ));
    }
    for (path, text) in [
        (
            "Mail/Cleaner hours.txt",
            "The cleaner worked extra hours, please add them.",
        ),
        (
            "Mail/Re cleaner.txt",
            "The cleaner can come on Thursdays from next week.",
        ),
        (
            "Familie/Geburtstag Oma.txt",
            "Geburtstag Oma im Mai: Kuchen bestellen.",
        ),
        (
            "Briefe/Von Paul.txt",
            "Danke für das Buch! Viele Grüße, dein Paul",
        ),
        (
            "Mail/Overdue.txt",
            "Your invoice from Kestrel IT is overdue, please pay.",
        ),
    ] {
        texts.push((path.to_owned(), format!("{text}\n"), FIRST + 20 * DAY));
    }
    let source: Vec<(&str, &str, i128)> = texts
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("named-by-every-word", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let page = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        let paths: Vec<String> = page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .collect();
        Ok(paths)
    };
    let first = |question: &str| -> Result<String, Box<dyn Error>> {
        Ok(page(question)?.first().cloned().unwrap_or_default())
    };
    // Folder and name hold every word, the text at most one.
    for question in ["cleaner invoices", "cleaner invoice"] {
        let path = first(question)?;
        assert!(
            path.starts_with("Finances/Cleaner invoices/"),
            "{question}: {path}"
        );
    }
    // Pictures without text, a possessive, and little words beside them.
    for question in [
        "geburtstag paul",
        "pauls geburtstag",
        "bilder von pauls geburtstag",
    ] {
        let path = first(question)?;
        assert!(
            path.starts_with("Bilder/Geburtstag Paul 2024/"),
            "{question}: {path}"
        );
    }
    // The pictures asked for come, though the folder misses "von" and
    // "feier".
    let paths = page("fotos von paul geburtstag feier")?;
    assert!(
        paths.iter().take(3).any(|p| p.ends_with(".jpg")),
        "{paths:?}"
    );
    // The invitation holds the birthday in its text, Paul in its folder:
    // it comes before the grandmother's birthday.
    let paths = page("pauls geburtstag")?;
    let at = |path: &str| paths.iter().position(|p| p == path);
    assert!(
        at("Bilder/Geburtstag Paul 2024/Einladung.txt") < at("Familie/Geburtstag Oma.txt")
            && at("Bilder/Geburtstag Paul 2024/Einladung.txt").is_some(),
        "{paths:?}"
    );
    // A folder missing only "urlaub" comes before papers sharing the year.
    let path = first("ostsee urlaub 2024")?;
    assert!(path.starts_with("Bilder/2024 Ostsee/"), "{path}");
    // No name holds both words: the paper holding them leads the names
    // holding one.
    assert_eq!(first("invoice overdue")?, "Mail/Overdue.txt");
    Ok(())
}

#[test]
fn a_picture_folder_sharing_one_word_follows_the_papers_holding_the_words()
-> Result<(), Box<dyn Error>> {
    // Picture folders sharing one word of a question: inside a word, at the
    // beginning of one, as a whole word, and in many folders of the years.
    let mut texts: Vec<(String, String, i128)> = Vec::new();
    // Every picture its own, not a copy of the others.
    let mut pictures = |folder: &str, name: &str, count: usize| {
        for n in 1..=count {
            let own = texts.len();
            texts.push((
                format!("{folder}/{name}{n:03}.jpg"),
                format!("\u{1}{own}"),
                FIRST,
            ));
        }
    };
    pictures("Fotos/Einschulung Tom", "Einschulung Tom ", 12);
    pictures("Fotos/Einschulung Lena", "IMG_", 12);
    pictures("Fotos/Schulfest 2024", "IMG_", 12);
    pictures("Fotos/Ostsee 2024", "IMG_", 12);
    for year in 2017..=2024 {
        pictures(&format!("Fotos/Urlaub {year}"), "IMG_", 4);
    }
    for (path, text) in [
        (
            "Mail/Elterndienst.txt",
            "Dienstplan Schule März: Elterndienst am Dienstag.",
        ),
        ("Mail/Schulweg.txt", "Der Schulweg ist ab Montag gesperrt."),
        (
            "Mail/Arbeit Plan.txt",
            "Der neue Dienstplan der Praxis hängt aus.",
        ),
        (
            "Mail/Formular.txt",
            "Anmeldung zur Schule bis Freitag abgeben.",
        ),
        (
            "Mail/Ferien.txt",
            "Die Schule beginnt nach den Ferien am 2. September.",
        ),
        (
            "Mail/Vorhersage.txt",
            "Wetter an der Ostsee: Regen am Montag, dann Sonne.",
        ),
        (
            "Mail/Ferienhaus.txt",
            "Ferienhaus an der Ostsee für Juli angefragt.",
        ),
        (
            "Finanzen/Abrechnung.txt",
            "Kosten für den Urlaub: 1200 Euro, geteilt durch drei.",
        ),
        (
            "Finanzen/Nebenkosten.txt",
            "Nebenkosten, Kosten für Wasser gestiegen.",
        ),
        ("Mail/Antrag.txt", "Der Urlaub im August ist genehmigt."),
    ] {
        texts.push((path.to_owned(), format!("{text}\n"), FIRST + 20 * DAY));
    }
    let source: Vec<(&str, &str, i128)> = texts
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("folder-shares-one-word", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let page = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 32;
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .collect())
    };
    // The pictures standing before the last paper of the page.
    let early = |paths: &[String]| -> Vec<String> {
        let last = paths
            .iter()
            .rposition(|p| !p.ends_with(".jpg"))
            .unwrap_or(0);
        paths[..last]
            .iter()
            .filter(|p| p.ends_with(".jpg"))
            .cloned()
            .collect()
    };
    // "schul" inside "Einschulung" answers nothing.
    let paths = page("dienstplan schul")?;
    assert_eq!(paths[0], "Mail/Elterndienst.txt", "{paths:?}");
    assert!(
        !early(&paths)
            .iter()
            .any(|p| p.starts_with("Fotos/Einschulung Tom/")),
        "{paths:?}"
    );
    // Nor a folder or a name holding it inside a word beside another word
    // of the question, "Einschulung Lena".
    for question in ["lena dienstplan schul", "schul"] {
        let paths = page(question)?;
        assert!(
            !early(&paths).iter().any(|p| p.contains("/Einschulung")),
            "{question}: {paths:?}"
        );
    }
    // A folder beginning with a word comes after the paper holding the
    // words, and "Schule" holds "schul": the first papers holding it in
    // that form keep their place before the folder.
    let paths = page("schul anmeldung")?;
    let at = |path: &str| paths.iter().position(|p| p == path);
    let picture = paths
        .iter()
        .position(|p| p.starts_with("Fotos/Schulfest 2024/"));
    assert_eq!(paths[0], "Mail/Formular.txt", "{paths:?}");
    assert!(
        picture.is_some() && at("Mail/Elterndienst.txt") < picture,
        "{paths:?}"
    );
    assert!(early(&paths).len() <= 3, "{paths:?}");
    // A whole word: the paper holding both words comes first.
    let paths = page("ostsee wetter")?;
    assert_eq!(paths[0], "Mail/Vorhersage.txt", "{paths:?}");
    assert!(early(&paths).len() <= 3, "{paths:?}");
    // Of many folders missing one word, a few stand among the papers.
    let paths = page("urlaub kosten")?;
    let folders: std::collections::BTreeSet<String> = early(&paths)
        .iter()
        .filter_map(|p| p.rsplit_once('/').map(|(folder, _)| folder.to_owned()))
        .collect();
    assert!(folders.len() <= 3, "{paths:?}");
    Ok(())
}

#[test]
fn versions_of_one_document_come_newest_first() -> Result<(), Box<dyn Error>> {
    // Drafts alike in text, the earlier ones shorter, so that word order
    // alone puts the oldest first; two letters alike in text but not in
    // name; a cover letter apart.
    let fill = "The chapter reviews earlier work on river sediment and sets out the \
                method used for the samples taken along the lower reach, with notes on \
                the laboratory and the error of each measurement. ";
    let names = [
        "thesis_v1",
        "thesis_v2",
        "thesis_v3",
        "thesis_v4",
        "thesis_v7_final",
        "thesis_v7_final_FINAL",
    ];
    let mut texts: Vec<(String, String, i128)> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            (
                format!("Thesis/drafts/{name}.txt"),
                format!("Master thesis, Amira Haddad\n{}\n", fill.repeat(i + 1)),
                FIRST + (i as i128 * 20 + 1) * DAY,
            )
        })
        .collect();
    texts.push((
        "Letters/Letter to landlord.txt".to_owned(),
        format!("Letter to the landlord about the damp.\n{fill}\n"),
        FIRST + DAY,
    ));
    texts.push((
        "Letters/Letter to council.txt".to_owned(),
        format!(
            "Letter to the council about the bins.\n{}\n",
            fill.repeat(2)
        ),
        FIRST + 90 * DAY,
    ));
    texts.push((
        "Jobs/Cover letter.txt".to_owned(),
        "Cover letter: my master thesis on river sediment.\n".to_owned(),
        FIRST + 50 * DAY,
    ));
    let source: Vec<(&str, &str, i128)> = texts
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("versions-newest-first", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let page = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 32;
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .collect())
    };
    // The drafts take their places newest first.
    let paths = page("thesis")?;
    let drafts: Vec<&str> = paths
        .iter()
        .filter_map(|p| p.strip_prefix("Thesis/drafts/"))
        .collect();
    assert_eq!(
        drafts,
        [
            "thesis_v7_final_FINAL.txt",
            "thesis_v7_final.txt",
            "thesis_v4.txt",
            "thesis_v3.txt",
            "thesis_v2.txt",
            "thesis_v1.txt"
        ],
        "{paths:?}"
    );
    // The version asked for still leads.
    let paths = page("thesis v2")?;
    assert_eq!(paths[0], "Thesis/drafts/thesis_v2.txt", "{paths:?}");
    // Letters alike in text but not in name keep their order.
    let paths = page("letter river sediment")?;
    let at = |path: &str| paths.iter().position(|p| p == path);
    assert!(
        at("Letters/Letter to landlord.txt") < at("Letters/Letter to council.txt"),
        "{paths:?}"
    );
    Ok(())
}

#[test]
fn a_number_finds_its_leading_zeros_and_counts_most_after_the_asked_word()
-> Result<(), Box<dyn Error>> {
    // Two courses of twelve numbered lectures and exercise sheets; a note
    // and a code file with the number elsewhere; rooms 3, 30 and 2003.
    let mut texts: Vec<(String, String)> = Vec::new();
    for (course, short) in [("Groundwater Hydraulics", "GWH"), ("Hydrology", "HYD")] {
        for n in 1..=12 {
            texts.push((
                format!("{course}/Slides/{short}_L{n:02}_Topic_{n}.txt"),
                format!("{course} - Lecture {n:02}\nSlides for the lecture.\n"),
            ));
            texts.push((
                format!("{course}/Exercises/{short}_Exercise_{n:02}.txt"),
                format!(
                    "{course} - Exercise sheet {n:02}\nBased on lecture {}.\n",
                    (n + 4) % 12 + 1
                ),
            ));
        }
        let first = course.split(' ').next().unwrap_or(course).to_lowercase();
        texts.push((
            format!("{course}/Notes/notes-{first}-3.md"),
            format!("Notes on {course}, week 3: the lecture ran late.\n"),
        ));
    }
    for (path, text) in [
        ("Mail/Korrektur.txt", "Korrektur von Kapitel 03, Seite 12."),
        ("Mail/Notiz.txt", "Kapitel fehlt noch, Kapitel kommt."),
        ("Keys/Room 3 key.txt", "Key for room 3."),
        (
            "Keys/Room 30 key.txt",
            "Key for room 30, kept at reception.",
        ),
        (
            "Keys/Room 2003 note.txt",
            "Room 2003 booking, conference wing.",
        ),
    ] {
        texts.push((path.to_owned(), format!("{text}\n")));
    }
    let source: Vec<(&str, &str, i128)> = texts
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str(), FIRST))
        .collect();
    let f = Fixture::with_files("numbers-with-zeros", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let first = |question: &str| -> Result<String, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(page
            .hits
            .first()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .unwrap_or_default())
    };
    // "3" holds "03" in a text.
    assert_eq!(first("kapitel 3")?, "Mail/Korrektur.txt");
    // The lecture numbered 6, not the sheet numbered 6 for lecture 11.
    let path = first("hydrology lecture 6")?;
    assert!(path.starts_with("Hydrology/Slides/HYD_L06_"), "{path}");
    // Before a note holding the number elsewhere and named by a word.
    let path = first("groundwater lecture 3")?;
    assert!(
        path.starts_with("Groundwater Hydraulics/Slides/GWH_L03_"),
        "{path}"
    );
    // 3 is not 30 or 2003.
    assert_eq!(first("room 3 key")?, "Keys/Room 3 key.txt");
    assert_eq!(first("room 30")?, "Keys/Room 30 key.txt");
    Ok(())
}

#[test]
fn a_sum_typed_without_a_currency_is_found_standing_alone_and_as_typed()
-> Result<(), Box<dyn Error>> {
    // The same digits inside larger sums, and once written the other way.
    let source = [
        (
            "Wohnung/Nebenkosten 2023.txt",
            "Hausverwaltung Krämer\nKosten von 3.412,80 Euro.\n\
             Es ergibt sich eine Nachzahlung von 412,80 Euro.\n",
            FIRST,
        ),
        (
            "Haus/Rechnung Dach.txt",
            "Dachdecker Meier\nGesamtbetrag 1.412,80 EUR\n",
            FIRST,
        ),
        (
            "Finance/Refund.txt",
            "Refund confirmation\nWe have refunded 412.80 GBP to your card.\n",
            FIRST,
        ),
        (
            "Finance/Statement.txt",
            "Statement\nOpening balance £1,412.80\n",
            FIRST,
        ),
    ];
    let f = Fixture::with_files("sums-standing-alone", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let first = |question: &str| -> Result<String, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(page
            .hits
            .first()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .unwrap_or_default())
    };
    assert_eq!(first("412,80")?, "Wohnung/Nebenkosten 2023.txt");
    assert_eq!(first("412.80")?, "Finance/Refund.txt");
    assert_eq!(first("1.412,80")?, "Haus/Rechnung Dach.txt");
    assert_eq!(first("krämer 412,80")?, "Wohnung/Nebenkosten 2023.txt");
    Ok(())
}

#[test]
fn a_month_with_its_year_finds_the_paper_of_that_month_before_a_day_in_it()
-> Result<(), Box<dyn Error>> {
    // Monthly statements name their month only as "2024-03" and "3/2024";
    // a letter holds a day in March 2024.
    let texts: Vec<(String, String, i128)> = (1..=12)
        .map(|month| {
            (
                format!("Energy/Severn Energy 2024-{month:02}.txt"),
                format!(
                    "Your energy statement\nSevern Energy, account 88120345\n\
                     Statement period {month}/2024\nAmount due by Direct Debit\n"
                ),
                FIRST + (month as i128) * 30 * DAY,
            )
        })
        .chain([
            (
                "Letters/Meter reading.txt".to_owned(),
                "Energy meter reading taken on 15 March 2024 by the landlord.\n".to_owned(),
                FIRST,
            ),
            (
                "Bank/Statement 2024-03.txt".to_owned(),
                "Current account statement for 3/2024\n".to_owned(),
                FIRST,
            ),
        ])
        // Papers sorted into year and month folders, and notes that only
        // mention the month.
        .chain((2..=4).map(|month| {
            (
                format!("Steuer/2024/0{month}/Beleg_0{month}.txt"),
                "Taxi Quittung\n".to_owned(),
                FIRST,
            )
        }))
        .chain([(
            "Fotos/2024/03/IMG_1.txt".to_owned(),
            "bild\n".to_owned(),
            FIRST,
        )])
        .chain((1..=12).map(|n| {
            (
                format!("Sonst/n{n}.txt"),
                format!("Stand 03/2024 Notiz {n}\n"),
                FIRST + (n as i128) * DAY,
            )
        }))
        .collect();
    let source: Vec<(&str, &str, i128)> = texts
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("asked-month", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let paths = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 40;
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .collect())
    };
    let found = paths("energy march 2024")?;
    let at = |path: &str| found.iter().position(|p| p == path).unwrap_or(99);
    assert_eq!(found[0], "Energy/Severn Energy 2024-03.txt", "{found:?}");
    assert!(
        at("Letters/Meter reading.txt") < at("Energy/Severn Energy 2024-12.txt"),
        "{found:?}"
    );
    let found = paths("energy 03/2024")?;
    assert_eq!(found[0], "Energy/Severn Energy 2024-03.txt", "{found:?}");
    // A folder names the month as well as a name or a text does.
    for question in ["beleg märz 2024", "beleg 2024/03", "steuer 2024/03"] {
        let found = paths(question)?;
        assert_eq!(
            found[0], "Steuer/2024/03/Beleg_03.txt",
            "{question}: {found:?}"
        );
    }
    // The folder typed as it is named; the statement naming the month is
    // as good an answer.
    let found = paths("2024/03")?;
    let at = |path: &str| found.iter().position(|p| p == path).unwrap_or(99);
    assert!(
        at("Steuer/2024/03/Beleg_03.txt") < 3 && at("Fotos/2024/03/IMG_1.txt") < 3,
        "{found:?}"
    );
    // A month without its year is only a word.
    let found = paths("energy march")?;
    assert_eq!(found[0], "Letters/Meter reading.txt", "{found:?}");
    Ok(())
}

#[test]
fn a_day_with_its_year_finds_the_file_however_written_but_never_by_a_guessed_order()
-> Result<(), Box<dyn Error>> {
    let source = [
        (
            "School.txt",
            "Elternabend am 3. März 2026 in der Aula.",
            FIRST,
        ),
        (
            "Plumber.txt",
            "Plumber visit booked for March 17, 2026.",
            FIRST,
        ),
        (
            "Bill.txt",
            "Rechnung vom 03.04.2026, Kunde 03, 2026.",
            FIRST,
        ),
        ("Fourth.txt", "Abholung am 4. März 2026.", FIRST),
        ("Scans/Scan_2026-05-09.wxyz", "unknown bytes", FIRST),
        ("Photos/IMG_20260509_1412.jpg", "unknown bytes", FIRST),
        ("Bank.txt", "09-MAY-26 Lastschrift Stadtwerke", FIRST),
        ("Log.txt", "2026-05-09T14:00:00 backup done", FIRST),
        (
            "Letter.txt",
            "Signed on the 9th of May 2026 in town.",
            FIRST,
        ),
        ("Other day.txt", "May 2026, 9 boxes, 26 bags.", FIRST),
        ("Third.txt", "Pickup on April 3, 2026.", FIRST),
        (
            "Quote.txt",
            "Quote 17/2026 for 03 taps, valid until 2026-04-17.",
            FIRST,
        ),
        (
            "Payment.txt",
            "Payment received 04/03/2026, thank you.",
            FIRST,
        ),
    ];
    let f = Fixture::with_files("written-days", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut order = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let page = app.typing(&Request::new(question), &mut session, false)?;
        Ok(page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .collect())
    };
    let mut first = |question: &str| -> Result<String, Box<dyn Error>> {
        Ok(order(question)?.into_iter().next().unwrap_or_default())
    };
    assert_eq!(first("2026-03-03")?, "School.txt");
    assert_eq!(first("03.03.2026")?, "School.txt");
    assert_eq!(first("17.03.2026")?, "Plumber.txt");
    assert_eq!(first("4 March 2026")?, "Fourth.txt");
    // Names, ordinals, bank and log forms hold the day too.
    let mut held = order("9.5.2026")?;
    held.truncate(5);
    held.sort();
    assert_eq!(
        held,
        [
            "Bank.txt",
            "Letter.txt",
            "Log.txt",
            "Photos/IMG_20260509_1412.jpg",
            "Scans/Scan_2026-05-09.wxyz",
        ]
    );
    // Day and month could be swapped here: no file is lifted on a guess.
    for question in ["04/03/2026", "03/04/2026"] {
        let found = order(question)?;
        assert!(
            found.len() >= 2
                && found[..2]
                    .iter()
                    .all(|path| ["Payment.txt", "Bill.txt"].contains(&path.as_str())),
            "{question}: {found:?}"
        );
    }
    Ok(())
}

#[test]
fn assistants_get_the_files_holding_a_sum_or_day_first_and_plain_search_keeps_its_order()
-> Result<(), Box<dyn Error>> {
    let source = [
        (
            "Shelf.txt",
            "Shelf 47, row 47, euro pallets 47 and 47.",
            FIRST,
        ),
        (
            "Letter.txt",
            "We owe 847 euros for the euro zone trip.",
            FIRST,
        ),
        ("Receipt.txt", "Hardware store\nTotal 47.00 EUR", FIRST),
        ("Notes.txt", "Elternabend 3. März 2026, Raum 3", FIRST),
        ("Room.txt", "Raum 03, plan 2026, 03 chairs, shelf 03", FIRST),
    ];
    let f = Fixture::with_files("assistant-facts", &source)?;
    let pin = f.open()?;
    let mut session = SearchSession::default();
    let paths = |answer: &jsr_api::Answer| -> Vec<String> {
        answer
            .hits
            .iter()
            .map(|hit| hit.file.path.clone())
            .collect()
    };
    for (question, holder) in [("47 euro", "Receipt.txt"), ("2026-03-03", "Notes.txt")] {
        let request = Request::new(question);
        let plain = paths(&search(&pin, &request, &mut session)?);
        let assistant = jsr_api::search_with_word_evidence(&pin, &request, &mut session)?;
        let assistant = paths(&assistant);
        assert_ne!(plain.first().map(String::as_str), Some(holder), "{plain:?}");
        assert_eq!(
            assistant.first().map(String::as_str),
            Some(holder),
            "{assistant:?}"
        );
        let mut a = assistant.clone();
        let mut b = plain.clone();
        a.sort();
        b.sort();
        assert_eq!(a, b, "{question}");
    }
    Ok(())
}

fn paths_of(page: &jsr_api::DiscoveryPage<'_>) -> Vec<String> {
    page.hits
        .iter()
        .map(|hit| match hit {
            jsr_api::DiscoveryHit::Reading(h) => h.file.path.clone(),
            jsr_api::DiscoveryHit::Name(h) => String::from_utf8_lossy(&h.path).into_owned(),
        })
        .collect()
}

const SPELLINGS: [(&str, &str, i128); 9] = [
    ("a.txt", "the bar opens at six", FIRST),
    ("b.txt", "a bar stool and a bar tab", FIRST),
    ("c.txt", "Der Bär schläft im Zoo", FIRST),
    ("d.txt", "Flight to Malaga, seat 14C", FIRST),
    ("e.txt", "Contrato en Málaga, señora Muñoz", FIRST),
    ("f.txt", "Herr Mueller kommt morgen", FIRST),
    ("g.txt", "Rechnung von Frau Müller", FIRST),
    ("h.txt", "Cafe Central, Wien", FIRST),
    ("i.txt", "Ugovor s Đorđević, Zagreb", FIRST),
];

#[test]
fn a_word_held_as_typed_also_finds_its_other_spellings_below_it() -> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files("spellings-below", &SPELLINGS)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut typed = |q: &str| -> Result<Vec<String>, Box<dyn Error>> {
        Ok(paths_of(&app.typing(
            &Request::new(q),
            &mut session,
            true,
        )?))
    };
    // A file holding Bär comes for "bar", but after every real bar.
    let bar = typed("bar")?;
    assert_eq!(bar.len(), 3, "{bar:?}");
    assert_eq!(bar[2], "c.txt");
    assert_eq!(typed("malaga")?, ["d.txt", "e.txt"]);
    assert_eq!(typed("mueller")?, ["f.txt", "g.txt"]);
    let mut muller = typed("muller")?;
    muller.sort();
    assert_eq!(muller, ["f.txt", "g.txt"]);
    // Quoted words stay exact.
    assert_eq!(typed("\"malaga\"")?, ["d.txt"]);
    Ok(())
}

#[test]
fn a_typed_mark_finds_the_plain_spelling_and_every_dj_can_be_a_stroked_d()
-> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files("spellings-marked", &SPELLINGS)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut typed = |q: &str| -> Result<Vec<String>, Box<dyn Error>> {
        Ok(paths_of(&app.typing(
            &Request::new(q),
            &mut session,
            true,
        )?))
    };
    assert_eq!(typed("café")?, ["h.txt"]);
    assert_eq!(typed("málaga")?, ["e.txt", "d.txt"]);
    assert_eq!(typed("djordjevic")?, ["i.txt"]);
    assert_eq!(typed("dordevic")?, ["i.txt"]);
    Ok(())
}

#[test]
fn a_typed_word_finds_its_vowelled_spelling_with_either_kaf_and_yeh() -> Result<(), Box<dyn Error>>
{
    let f = Fixture::with_files(
        "spellings-vowelled",
        &[
            ("a.txt", "قَرَأَ سامِرٌ كِتَابًا قَدِيمًا", FIRST),
            ("b.txt", "او یِک کِتاب خَرید", FIRST),
            ("c.txt", "كتاب في المدرسة", FIRST),
            ("d.txt", "בְּרֵאשִׁית בָּרָא", FIRST),
            ("e.txt", "سافر احمد إلى البصرة", FIRST),
        ],
    )?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut typed = |q: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut found = paths_of(&app.typing(&Request::new(q), &mut session, true)?);
        found.sort();
        Ok(found)
    };
    // Typed plain with the Arabic or the Persian kaf, and with other vowels than in the file.
    assert_eq!(typed("كتاب المدرسة")?, ["b.txt", "c.txt"]);
    assert_eq!(typed("کتاب المدرسة")?, ["b.txt", "c.txt"]);
    assert_eq!(typed("سامر")?, ["a.txt"]);
    assert_eq!(typed("سَامِرُ")?, ["a.txt"]);
    assert_eq!(typed("בראשית")?, ["d.txt"]);
    Ok(())
}

#[test]
fn two_korean_syllables_find_the_word_with_its_ending() -> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "korean-endings",
        &[
            ("a.txt", "회의에서 예산을 승인했다", FIRST),
            ("b.txt", "봄 회의록", FIRST),
            ("c.txt", "예약 확인", FIRST),
            ("d.txt", "the orchard", FIRST),
        ],
    )?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut typed = |q: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut found = paths_of(&app.typing(&Request::new(q), &mut session, true)?);
        found.sort();
        Ok(found)
    };
    assert_eq!(typed("예산")?, ["a.txt"]);
    assert_eq!(typed("회의")?, ["a.txt", "b.txt"]);
    // One syllable, or two letters of another script, are still too little to go by.
    assert!(typed("예")?.is_empty());
    assert!(typed("or")?.is_empty());
    Ok(())
}

#[test]
fn search_all_finds_other_spellings_like_the_window_and_plain_search_stays_literal()
-> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files("spellings-all", &SPELLINGS)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    for (q, all) in [
        ("malaga", &["d.txt", "e.txt"][..]),
        ("munoz", &["e.txt"]),
        ("café", &["h.txt"]),
    ] {
        let mut request = Request::new(q);
        request.spellings = true;
        assert_eq!(paths_of(&app.search(&request, &mut session)?), all, "{q}");
        let typed = paths_of(&app.typing(&Request::new(q), &mut session, true)?);
        assert_eq!(typed, all, "{q}");
        let plain = paths_of(&app.search(&Request::new(q), &mut session)?);
        assert_eq!(plain.len(), usize::from(q == "malaga"), "{q}: {plain:?}");
    }
    Ok(())
}

#[test]
fn a_word_no_file_holds_brings_its_forms_beside_it_and_is_not_called_a_slip()
-> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "forms-not-slip",
        &[
            ("a.txt", "Les visites de la caverne", FIRST),
            ("b.txt", "Une visite guidée", FIRST),
            ("c.txt", "Wash the jumper by hand", FIRST),
        ],
    )?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let page = app.typing(&Request::new("visiter "), &mut session, true)?;
    assert!(
        page.word_corrections.is_empty(),
        "{:?}",
        page.word_corrections
    );
    assert!(page.word_forms);
    let mut found = paths_of(&page);
    found.sort();
    assert_eq!(found, ["a.txt", "b.txt"]);
    let page = app.typing(&Request::new("washer "), &mut session, true)?;
    assert!(page.word_corrections.is_empty());
    assert_eq!(paths_of(&page), ["c.txt"]);
    Ok(())
}

#[test]
fn a_word_found_in_an_other_spelling_counts_as_held_when_files_hold_more_words()
-> Result<(), Box<dyn Error>> {
    let mut files = vec![
        (
            "mail.txt".to_owned(),
            "Hausverwaltung Krämer <info@kraemer.example>: Wasserabstellung am Montag".to_owned(),
        ),
        (
            "scan.txt".to_owned(),
            "Nebenkostenabrechnung 2024, Hausverwaltung Krämer. Es ergibt sich eine \
             Nachzahlung von 412,30 Euro, zu überweisen bis zum 15. März."
                .to_owned(),
        ),
        (
            "mailbox.txt".to_owned(),
            "Liebe Grüße, Anna. Viele Grüße! Mit freundlichen Grüßen, Gruß Paul".to_owned(),
        ),
        (
            "brief.txt".to_owned(),
            "Einladung zum Wandertag der Klasse 4b am Freitag, Treffpunkt um acht Uhr am \
             Schultor, bitte festes Schuhwerk mitbringen. Herzliche Grüße"
                .to_owned(),
        ),
    ];
    for i in 0..6 {
        files.push((
            format!("konto{i}.txt"),
            format!("Kontoauszug {i}: Nachzahlung Strom, Nachzahlung Gas"),
        ));
        files.push((format!("ausflug{i}.txt"), format!("Wandertag {i}, Ausflug")));
    }
    let files: Vec<(&str, &str, i128)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str(), FIRST))
        .collect();
    let f = Fixture::with_files("spellings-held-words", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    for (q, first) in [
        ("kraemer nachzahlung", "scan.txt"),
        ("gruesse wandertag", "brief.txt"),
    ] {
        let mut request = Request::new(q);
        request.spellings = true;
        let all = paths_of(&app.search(&request, &mut session)?);
        assert_eq!(all.first().map(String::as_str), Some(first), "{q}: {all:?}");
        let typed = paths_of(&app.typing(&Request::new(format!("{q} ")), &mut session, true)?);
        assert_eq!(
            typed.first().map(String::as_str),
            Some(first),
            "{q}: {typed:?}"
        );
    }
    // Among files holding as many words, the typed spelling stays first.
    let mut request = Request::new("kraemer");
    request.spellings = true;
    let all = paths_of(&app.search(&request, &mut session)?);
    assert_eq!(all, ["mail.txt", "scan.txt"]);
    Ok(())
}

#[test]
fn a_written_out_umlaut_also_finds_the_word_without_dots() -> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "spellings-dots",
        &[
            ("mail.txt", "Kontakt: info@kraemer.example", FIRST),
            ("scan.txt", "Gunter Kramer, Hausverwaltung", FIRST),
        ],
    )?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut request = Request::new("kraemer");
    request.spellings = true;
    let page = app.search(&request, &mut session)?;
    assert_eq!(paths_of(&page), ["mail.txt", "scan.txt"]);
    assert_eq!(page.word_spellings, ["kramer"]);
    let plain = paths_of(&app.search(&Request::new("kraemer"), &mut session)?);
    assert_eq!(plain, ["mail.txt"]);
    Ok(())
}

#[test]
fn a_name_with_an_umlaut_answers_the_word_written_out() -> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "spellings-names",
        &[
            (
                "Gebührenbescheid.txt",
                "Landeshauptstadt Hannover, Bescheid über Abfall für 2024. Der Betrag von \
                 315,77 Euro wird zum Monatsende fällig, bitte fristgerecht überweisen.",
                FIRST,
            ),
            ("notiz.txt", "Abfall 2024", FIRST),
        ],
    )?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    for q in [
        "gebühren abfall 2024",
        "gebuehren abfall 2024",
        "gebuhren abfall 2024",
    ] {
        let mut request = Request::new(q);
        request.spellings = true;
        let all = paths_of(&app.search(&request, &mut session)?);
        assert_eq!(all, ["Gebührenbescheid.txt", "notiz.txt"], "{q}");
    }
    // Plain search reads names as typed.
    let plain = paths_of(&app.search(&Request::new("gebuehren abfall 2024"), &mut session)?);
    assert_eq!(plain, ["notiz.txt", "Gebührenbescheid.txt"]);
    Ok(())
}

#[test]
fn a_word_naming_a_kind_of_file_is_held_by_files_of_that_kind_and_only_reorders()
-> Result<(), Box<dyn Error>> {
    let files: &[(&str, &str, i128)] = &[
        (
            "Work/Engagement letter Hollow Oak Bakery.txt",
            "Thank you for choosing us. The work with the bakery starts in April.",
            FIRST,
        ),
        (
            "Clients/Hollow Oak Bakery/Accounts 2025.csv",
            "Month,Income,Costs\nJanuary,1200,640\nFebruary,1310,700\n",
            FIRST,
        ),
        ("Bilder/2023 Gardasee/IMG_0001.jpg", "not a picture", FIRST),
        ("Bilder/2023 Gardasee/IMG_0002.jpg", "not a picture", FIRST),
        (
            "Mail/Fotos vom Wochenende.eml",
            "From: Oma <oma@example.de>\nSubject: Fotos vom Wochenende\n\nHier die Fotos vom Wochenende im Garten.\n",
            FIRST,
        ),
        // The kind word is the topic here: a guess must not pass them.
        (
            "Mail/order.eml",
            "From: Shop <shop@example.com>\nSubject: Shipped\n\nYour photo album order has shipped.\n",
            FIRST,
        ),
        ("Pictures/order/IMG_0003.jpg", "not a picture", FIRST),
        (
            "Mail/library.eml",
            "From: Library <library@example.com>\nSubject: Autumn\n\nPlaces are free on our Excel course.\n",
            FIRST,
        ),
        ("Courses/fees.csv", "Course,Fee\nPottery course,40\n", FIRST),
        // Found by their text alone.
        (
            "Van/data.csv",
            "Month,Diesel,Repairs\nMarch,80,310\n",
            FIRST,
        ),
        (
            "Van/notes.txt",
            "Ask the garage about the repairs to the van with the dent.",
            FIRST,
        ),
    ];
    let f = Fixture::with_files("kind-words", files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut answers = |q: &str| -> Result<(Vec<String>, Vec<String>), Box<dyn Error>> {
        let mut request = Request::new(q);
        request.spellings = true;
        let all = paths_of(&app.search(&request, &mut session)?);
        let typed = paths_of(&app.typing(&Request::new(format!("{q} ")), &mut session, true)?);
        Ok((all, typed))
    };
    let at = |list: &[String], path: &str| list.iter().position(|p| p == path);
    // The spreadsheet holds "spreadsheet" by its kind; "the" and "with" of
    // the letter do not outweigh it.
    for (q, sheet, letter) in [
        (
            "the spreadsheet with the bakery accounts",
            "Clients/Hollow Oak Bakery/Accounts 2025.csv",
            "Work/Engagement letter Hollow Oak Bakery.txt",
        ),
        (
            "the spreadsheet with the repairs",
            "Van/data.csv",
            "Van/notes.txt",
        ),
    ] {
        for list in <[_; 2]>::from(answers(q)?) {
            let (sheet, letter) = (at(&list, sheet), at(&list, letter));
            assert!(sheet.is_some() && sheet < letter, "{q}: {list:?}");
        }
    }
    // A picture named by its folder holds "fotos"; "vom" need not stand in
    // its name. The mail holding the words is still there. Typed on from
    // "fotos vom", which no name answers alone.
    answers("fotos vom")?;
    let (_, typed) = answers("fotos vom gardasee")?;
    for path in [
        "Bilder/2023 Gardasee/IMG_0001.jpg",
        "Mail/Fotos vom Wochenende.eml",
    ] {
        assert!(at(&typed, path).is_some(), "{path}: {typed:?}");
    }
    // Typed a letter at a time, each step finds what a fresh search does.
    for q in [
        "the spreadsheet with the bakery accounts",
        "fotos vom gardasee",
        "the in order",
    ] {
        let typing = pin.discovery();
        let mut session = SearchSession::default();
        for end in (1..=q.len()).filter(|&end| q.is_char_boundary(end)) {
            let step = Request::new(&q[..end]);
            let typed = paths_of(&typing.typing(&step, &mut session, true)?);
            let fresh = paths_of(&pin.discovery().typing(
                &step,
                &mut SearchSession::default(),
                true,
            )?);
            assert_eq!(typed, fresh, "{:?}", &q[..end]);
        }
    }
    // Nor need "spreadsheet" stand in a name: only its folder names this
    // file, which would be missing otherwise.
    for list in <[_; 2]>::from(answers("hollow oak spreadsheet")?) {
        let sheet = at(&list, "Clients/Hollow Oak Bakery/Accounts 2025.csv");
        assert!(sheet.is_some(), "{list:?}");
    }
    // Where the kind word is the topic, the file holding every word stays first.
    for (q, first) in [
        ("photo album order", "Mail/order.eml"),
        ("excel course", "Mail/library.eml"),
    ] {
        for list in <[_; 2]>::from(answers(q)?) {
            assert_eq!(
                list.first().map(String::as_str),
                Some(first),
                "{q}: {list:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_folder_named_by_every_word_but_the_year_comes_before_papers_holding_only_the_year()
-> Result<(), Box<dyn Error>> {
    let mut texts: Vec<(String, String, i128)> = Vec::new();
    // Every picture its own, not a copy of the others.
    let mut pictures = |folder: &str, count: usize| {
        for n in 1..=count {
            let own = texts.len();
            texts.push((
                format!("{folder}/IMG_{own:04}_{n}.jpg"),
                format!("\u{1}{own}"),
                FIRST,
            ));
        }
    };
    pictures("Fotos/Einschulung Tom", 8);
    pictures("Fotos/Sommerfest 2022", 8);
    pictures("Fotos/Schulfest 2021", 8);
    // Papers sharing only a year, in folder, name and text.
    for year in 2022..=2025 {
        for n in 1..=8 {
            texts.push((
                format!("Rechnungen/{year}/Rechnung {year}-{n:02}.txt"),
                format!("Rechnung {year}-{n:02}\nStadtwerke, Abschlag {n}/{year}.\n"),
                FIRST + n as i128 * DAY,
            ));
        }
    }
    for (path, text) in [
        (
            "Kinder/Kita Anmeldung/Formular.txt",
            "Anmeldeformular, Unterschrift beider Eltern.",
        ),
        (
            "Mail/Sommerfest Einladung.txt",
            "Einladung zum Sommerfest am 6. Juli 2024, Fotos bitte mitbringen.",
        ),
        (
            "Auto/Inspektion 2023.txt",
            "Inspektion beim Autohaus, alles in Ordnung.",
        ),
        (
            "Auto/Inspektion Termin.txt",
            "Inspektion am 12. März 2025 um 8 Uhr.",
        ),
    ] {
        texts.push((path.to_owned(), format!("{text}\n"), FIRST + 20 * DAY));
    }
    let source: Vec<(&str, &str, i128)> = texts
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("named-but-the-year", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let first = |question: &str| -> Result<String, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 32;
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(match &page.hits[0] {
            jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
            jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
        })
    };
    let found = first("einschulung tom fotos 2025")?;
    assert!(found.starts_with("Fotos/Einschulung Tom/"), "{found}");
    assert_eq!(
        first("kita anmeldung 2025")?,
        "Kinder/Kita Anmeldung/Formular.txt"
    );
    // One naming another year is not lifted over the file holding the year.
    assert_eq!(
        first("sommerfest fotos 2024")?,
        "Mail/Sommerfest Einladung.txt"
    );
    assert_eq!(first("inspektion 2025")?, "Auto/Inspektion Termin.txt");
    let found = first("schulfest fotos 2023")?;
    assert!(!found.starts_with("Fotos/Schulfest 2021/"), "{found}");
    Ok(())
}

#[test]
fn a_file_named_by_every_word_and_of_the_asked_kind_comes_first() -> Result<(), Box<dyn Error>> {
    let mut source: Vec<(String, String, i128)> = (1..=6)
        .map(|n| {
            (
                format!("Clients/Hollow Oak Bakery/2025/Invoice 2025-{n:02}.txt"),
                format!("Invoice 2025-{n:02}\nHollow Oak Bakery\nBookkeeping for {n}/2025.\n"),
                FIRST + n * DAY,
            )
        })
        .collect();
    for (path, text) in [
        (
            "Clients/Hollow Oak Bakery/Accounts 2025.csv",
            "Month,Sales,Costs\nJanuary,4200,3100\nFebruary,3900,2800\n",
        ),
        (
            "Letters/Letter to Hollow Oak Bakery.txt",
            "Dear Hollow Oak Bakery, the spreadsheet with your accounts follows.\n",
        ),
    ] {
        source.push((path.to_owned(), text.to_owned(), FIRST + 20 * DAY));
    }
    let source: Vec<(&str, &str, i128)> = source
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("named-and-of-the-kind", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let first = |question: &str| -> Result<String, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(match &page.hits[0] {
            jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
            jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
        })
    };
    assert_eq!(
        first("hollow oak spreadsheet")?,
        "Clients/Hollow Oak Bakery/Accounts 2025.csv"
    );
    // Asked for no kind, the letter holding every word keeps its place.
    assert_eq!(
        first("letter hollow oak")?,
        "Letters/Letter to Hollow Oak Bakery.txt"
    );
    Ok(())
}

#[test]
fn a_time_in_words_puts_files_of_that_time_first_among_equals() -> Result<(), Box<dyn Error>> {
    // 2026-01-16 09:00 UTC; "last month" is December 2025.
    const CLOCK: i128 = 1_768_554_000_000_000_000;
    // Readings as the mail reader writes them: subject, then sender and the
    // mail's own day.
    let files = [
        // Its own date is in December; its file was last changed in 2023.
        (
            "Mail/2025-12-11 quote.eml",
            "Quote\nFrom: Gareth Price · 2025-12-11\nThe quote for the boiler.",
            FIRST,
        ),
        // A copy made in December of a mail from May 2023.
        (
            "Mail/2023-05-02 quote.eml",
            "Quote\nFrom: Gareth Price · 2023-05-02\nThe quote for the boiler.",
            CLOCK - 27 * DAY,
        ),
        (
            "notes.txt",
            "Gareth rang last month about the month's bill.",
            FIRST + DAY,
        ),
        (
            "invoice.txt",
            "Invoice from Gareth, paid last month.",
            FIRST,
        ),
        ("Songs/Yesterday.txt", "Chords: G C D", FIRST),
        ("band.txt", "Chords for the band", CLOCK - DAY),
        (
            "Mail/lunch.eml",
            "Lunch\nFrom: May Jones · 2023-06-02\nLunch on Friday?",
            FIRST,
        ),
        (
            "Mail/statement.eml",
            "Statement\nFrom: Bank · 2025-05-03\nYour statement from the bank.",
            FIRST,
        ),
    ];
    let f = Fixture::with_files("time-words", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut paths = |q: &str, typing: bool| -> Result<Vec<String>, Box<dyn Error>> {
        let mut r = Request::new(q);
        r.mode = Some(Mode::Words);
        r.clock = Some(CLOCK);
        let page = if typing {
            app.typing(&r, &mut session, false)?
        } else {
            app.search(&r, &mut session)?
        };
        page.hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(h) => Ok(h.file.path.clone()),
                _ => Err("expected content".into()),
            })
            .collect()
    };
    let at = |list: &[String], name: &str| list.iter().position(|p| p == name);
    for typing in [true, false] {
        // The mail dated in December comes before files writing "last month"
        // that hold as many of the other words, and before a copy of an older
        // mail changed in December.
        let found = paths("mail from gareth last month", typing)?;
        assert_eq!(found[0], "Mail/2025-12-11 quote.eml", "{found:?}");
        assert!(
            at(&found, "notes.txt") < at(&found, "Mail/2023-05-02 quote.eml"),
            "{found:?}"
        );
        // One holding more of them keeps its place.
        let found = paths("gareth invoice last month", typing)?;
        assert_eq!(found[0], "invoice.txt", "{found:?}");
        assert!(
            at(&found, "Mail/2025-12-11 quote.eml").is_some(),
            "{found:?}"
        );
        // May's mail is not passed by a mail from May that does not name her.
        let found = paths("mail from may", typing)?;
        assert_eq!(found[0], "Mail/lunch.eml", "{found:?}");
        // A song named for the phrase keeps its place.
        let found = paths("yesterday chords", typing)?;
        assert_eq!(found[..2], ["Songs/Yesterday.txt", "band.txt"], "{found:?}");
    }
    Ok(())
}

#[test]
fn last_weekend_last_week_and_a_month_alone_list_their_files() -> Result<(), Box<dyn Error>> {
    // Tuesday, 2026-12-22, 09:00 UTC.
    const CLOCK: i128 = 1_797_930_000_000_000_000;
    let files = [
        (
            "Bilder/Kamera/IMG_20261218_120000.jpg",
            "\u{1}a",
            1_797_595_200_000_000_000,
        ),
        (
            "Bilder/Kamera/IMG_20261219_100000.jpg",
            "\u{1}b",
            1_797_674_400_000_000_000,
        ),
        (
            "Bilder/Kamera/IMG_20261220_150000.jpg",
            "\u{1}c",
            1_797_778_800_000_000_000,
        ),
        (
            "Bilder/Kamera/IMG_20261210_120000.jpg",
            "\u{1}d",
            1_796_904_000_000_000_000,
        ),
        (
            "Bilder/Screenshots/Screenshot from 2025-01-13 12-00-00.png",
            "\u{1}e",
            1_736_769_600_000_000_000,
        ),
        // Files that hold the words themselves.
        ("Notizen/letzte Woche.txt", "Einkauf, Termine", FIRST),
        (
            "Mail/Elternabend.txt",
            "Der Elternabend war letzte Woche, das Protokoll folgt.",
            FIRST,
        ),
        ("Testament.txt", "My last will and testament.", FIRST),
        ("Notizen/Lampe.txt", "Regal", 1_797_847_200_000_000_000),
        // Holds the words, and is older than the one that doesn't.
        (
            "Notizen/Garten.txt",
            "Neu seit Samstag, new since Saturday",
            1_797_760_800_000_000_000,
        ),
        (
            "Haus.txt",
            "We live here since a Saturday, seit einem Samstag.",
            FIRST,
        ),
    ];
    let f = Fixture::with_files("relative-times", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let paths = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.clock = Some(CLOCK);
        q.utc_offset = Some(3600);
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .collect())
    };
    // The photos of Saturday and Sunday, 19 and 20 December, and no others.
    let found = paths("fotos letztes wochenende")?;
    let pictures: Vec<&String> = found.iter().filter(|p| p.ends_with(".jpg")).collect();
    assert_eq!(
        pictures,
        [
            "Bilder/Kamera/IMG_20261220_150000.jpg",
            "Bilder/Kamera/IMG_20261219_100000.jpg"
        ],
        "{found:?}"
    );
    let found = paths("photos from last weekend")?;
    assert_eq!(
        found.first().map(String::as_str),
        Some("Bilder/Kamera/IMG_20261220_150000.jpg"),
        "{found:?}"
    );
    // A month without its year: the latest one that holds a screenshot.
    let found = paths("screenshot from january")?;
    assert_eq!(
        found.first().map(String::as_str),
        Some("Bilder/Screenshots/Screenshot from 2025-01-13 12-00-00.png"),
        "{found:?}"
    );
    // A file named or holding the words is still found.
    let found = paths("letzte woche")?;
    for path in ["Notizen/letzte Woche.txt", "Mail/Elternabend.txt"] {
        assert!(found.iter().any(|p| p == path), "{path}: {found:?}");
    }
    // What is new since a day: that day's and all after it, the newest first, and
    // below them what only holds these words.
    for question in [
        "since saturday",
        "since saturday?",
        "new since saturday",
        "was ist neu seit samstag?",
    ] {
        assert_eq!(
            paths(question)?,
            [
                "Notizen/Lampe.txt",
                "Bilder/Kamera/IMG_20261220_150000.jpg",
                "Notizen/Garten.txt",
                "Bilder/Kamera/IMG_20261219_100000.jpg",
                "Haus.txt",
            ],
            "{question}"
        );
    }
    let found = paths("last will")?;
    assert_eq!(found.first().map(String::as_str), Some("Testament.txt"));
    Ok(())
}

#[test]
fn yesterday_is_the_day_before_where_the_person_is() -> Result<(), Box<dyn Error>> {
    // 2026-01-15 23:30 UTC is 00:30 on 16 January in Berlin (UTC+1).
    const CLOCK: i128 = 1_768_519_800_000_000_000;
    const HOUR: i128 = 3_600_000_000_000;
    let files = [
        // 21:00 on 15 January in Berlin: yesterday there.
        ("evening.txt", "Meeting notes", CLOCK - 150 * HOUR / 60),
        // 00:20 on 16 January in Berlin: today there.
        ("night.txt", "Meeting notes", CLOCK - HOUR / 6),
    ];
    let f = Fixture::with_files("time-zone", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut first = |offset: i32, typing: bool| -> Result<String, Box<dyn Error>> {
        let mut r = Request::new("notes from yesterday");
        r.mode = Some(Mode::Words);
        r.clock = Some(CLOCK);
        r.utc_offset = Some(offset);
        let page = if typing {
            app.typing(&r, &mut session, false)?
        } else {
            app.search(&r, &mut session)?
        };
        match page.hits.first() {
            Some(jsr_api::DiscoveryHit::Reading(h)) => Ok(h.file.path.clone()),
            _ => Err("expected content".into()),
        }
    };
    for typing in [true, false] {
        assert_eq!(first(3600, typing)?, "evening.txt");
        // In UTC both are of 15 January, "today": the newer comes first.
        assert_eq!(first(0, typing)?, "night.txt");
    }
    Ok(())
}

#[test]
fn pictures_known_by_name_answer_a_time_in_words_by_the_date_in_their_name()
-> Result<(), Box<dyn Error>> {
    // 2025-12-29 09:00 UTC; "gestern" is 28 December.
    const CLOCK: i128 = 1_766_998_800_000_000_000;
    let files = [
        // Taken yesterday, copied here long ago.
        ("Bilder/IMG_20251228_101500.jpg", "\u{1}", FIRST),
        // An old photo copied yesterday.
        ("Bilder/Kopie/IMG_20230701_120000.jpg", "\u{2}", CLOCK - DAY),
        ("Bilder/IMG_20251101_090000.jpg", "\u{3}", CLOCK - DAY),
        // A picture without a date in its name goes by its file.
        ("Bilder/Weihnachtsbaum.jpg", "\u{4}", CLOCK - DAY),
        ("Verein/Gestern und heute.txt", "Chronik des Vereins", FIRST),
    ];
    let f = Fixture::with_files("time-pictures", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut paths = |q: &str, typing: bool| -> Result<Vec<String>, Box<dyn Error>> {
        let mut r = Request::new(q);
        r.mode = Some(Mode::Words);
        r.clock = Some(CLOCK);
        r.utc_offset = Some(0);
        let page = if typing {
            app.typing(&r, &mut session, false)?
        } else {
            app.search(&r, &mut session)?
        };
        Ok(page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(h) => h.file.path.clone(),
                jsr_api::DiscoveryHit::Name(h) => String::from_utf8_lossy(&h.path).into_owned(),
            })
            .collect())
    };
    for typing in [true, false] {
        let found = paths("bilder von gestern", typing)?;
        let at = |name: &str| found.iter().position(|p| p == name);
        assert!(
            at("Bilder/IMG_20251228_101500.jpg").is_some_and(|i| i < 3),
            "{found:?}"
        );
        assert!(
            at("Bilder/Weihnachtsbaum.jpg").is_some_and(|i| i < 3),
            "{found:?}"
        );
        assert_eq!(
            at("Bilder/Kopie/IMG_20230701_120000.jpg"),
            None,
            "{found:?}"
        );
        assert_eq!(at("Bilder/IMG_20251101_090000.jpg"), None, "{found:?}");
    }
    Ok(())
}

#[test]
fn russian_and_ukrainian_endings_find_the_word_that_was_meant() -> Result<(), Box<dyn Error>> {
    let files = [
        ("recipe.txt", "Бабушкины пирожки с капустой", FIRST),
        ("count.txt", "Сколько пирожков испечь?", FIRST),
        ("call.txt", "Наташа звонила вечером", FIRST),
        ("other.txt", "Рецепт: борщ", FIRST),
    ];
    let f = Fixture::with_files("slavic-forms", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut paths = |q: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut r = Request::new(q);
        r.mode = Some(Mode::Words);
        Ok(app
            .typing(&r, &mut session, false)?
            .hits
            .iter()
            .filter_map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(h) => Some(h.file.path.clone()),
                _ => None,
            })
            .collect())
    };
    // No file holds "пирожка"; "пирожки" and "пирожков" are found.
    let found = paths("рецепт пирожка ")?;
    assert!(found[..3].contains(&"recipe.txt".into()), "{found:?}");
    assert!(found.contains(&"count.txt".into()), "{found:?}");
    assert_eq!(paths("наташи ")?, ["call.txt"]);
    // A form held as typed comes first; its other endings are not searched.
    assert_eq!(paths("пирожков ")?, ["count.txt"]);
    Ok(())
}

#[test]
fn asked_in_whole_words_a_question_finds_what_its_short_form_finds() -> Result<(), Box<dyn Error>> {
    let mut texts: Vec<(String, String, i128)> = Vec::new();
    // Every picture its own, not a copy of the others.
    let mut pictures = |folder: &str, count: usize| {
        for n in 1..=count {
            let own = texts.len();
            texts.push((
                format!("{folder}/IMG_{own:04}_{n}.jpg"),
                format!("\u{1}{own}"),
                FIRST,
            ));
        }
    };
    pictures("Bilder/Mama 80. Geburtstag", 12);
    pictures("Pictures/Mum 70th birthday", 12);
    pictures("Bilder/25. Hochzeitstag", 12);
    pictures("Fotos/Geburtstag Paul", 12);
    // "kurs" is no possessive of "Kur": neither "Kurt" nor "Kurzarbeit"
    // begins with it.
    for (path, text) in [
        (
            "Uni/Kurse/Plan Wintersemester.txt",
            "Montag 10 Uhr, Raum 3.",
        ),
        (
            "Familie/Kurt Plan.txt",
            "Kurt kommt am Montag, Plan für das Wochenende.",
        ),
        (
            "Arbeit/Kurzarbeit Plan.txt",
            "Plan für die Kurzarbeit im März.",
        ),
        ("Haus/Kosten 2024.txt", "Dach und Heizung."),
        (
            "Notizen/Ausgaben.txt",
            "Kosten für das Haus: Dach 4000 Euro.",
        ),
        (
            "Arbeit/Hauptversammlung Kosten.txt",
            "Kosten der Hauptversammlung im Juni.",
        ),
    ] {
        texts.push((path.to_owned(), format!("{text}\n"), FIRST + 30 * DAY));
    }
    for (path, text) in [
        (
            "Pflege/Hausnotruf Vertrag.txt",
            "Vertrag Hausnotruf für Mama, ab dem 80. Lebensjahr ohne Zuschlag, Kündigung von beiden Seiten.",
        ),
        (
            "Familie/Einladung.txt",
            "Einladung zum 60. Geburtstag von Tante Vera, Samstag 18 Uhr.",
        ),
        (
            "Mail/Mum care home.txt",
            "Mum's care home visit is on Friday; bring the photos of the family.",
        ),
        (
            "Mail/Party plans.txt",
            "Birthday party plans: 70 guests, cake from the bakery, photos by Sam.",
        ),
        (
            "Haus/Hochzeitstag Restaurant.txt",
            "Tisch zum Hochzeitstag reserviert, Restaurant am Markt.",
        ),
        (
            "Schule/Elternbrief.txt",
            "Fotos von den Kindern vom Ausflug nur mit Einverständnis.",
        ),
    ] {
        texts.push((path.to_owned(), format!("{text}\n"), FIRST + 20 * DAY));
    }
    let source: Vec<(&str, &str, i128)> = texts
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("whole-words", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let first = |question: &str| -> Result<String, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 32;
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(paths_of(&page).into_iter().next().unwrap_or_default())
    };
    for (long, short, folder) in [
        (
            "fotos von mamas 80. geburtstag",
            "mama 80. geburtstag",
            "Bilder/Mama 80. Geburtstag/",
        ),
        (
            "photos of mum's 70th birthday",
            "mum 70th birthday",
            "Pictures/Mum 70th birthday/",
        ),
        (
            "die fotos vom 25. hochzeitstag",
            "25 hochzeitstag",
            "Bilder/25. Hochzeitstag/",
        ),
    ] {
        let found = first(short)?;
        assert!(found.starts_with(folder), "{short}: {found}");
        let found = first(long)?;
        assert!(found.starts_with(folder), "{long}: {found}");
    }
    assert_eq!(first("kurs plan")?, "Uni/Kurse/Plan Wintersemester.txt");
    let mut q = Request::new("haus kosten");
    q.mode = Some(Mode::Words);
    let paths = paths_of(&app.typing(&q, &mut SearchSession::default(), true)?);
    let at = |path: &str| paths.iter().position(|p| p == path);
    assert!(
        at("Notizen/Ausgaben.txt") < at("Arbeit/Hauptversammlung Kosten.txt"),
        "{paths:?}"
    );
    // The folder names the owner and misses only "feier".
    let mut q = Request::new("bilder von pauls geburtstag feier");
    q.mode = Some(Mode::Words);
    let paths = paths_of(&app.typing(&q, &mut SearchSession::default(), true)?);
    assert!(
        paths
            .iter()
            .take(3)
            .any(|p| p.starts_with("Fotos/Geburtstag Paul/")),
        "{paths:?}"
    );
    Ok(())
}

#[test]
fn versions_of_one_document_take_one_place_among_the_first() -> Result<(), Box<dyn Error>> {
    let drafts = [
        "Widerspruch_v1",
        "Widerspruch_v2",
        "Widerspruch_v3",
        "Widerspruch_v4",
        "Widerspruch_final",
        "Widerspruch_final_korr",
    ];
    let mut source: Vec<(String, String, i128)> = drafts
        .iter()
        .enumerate()
        .map(|(k, name)| {
            (
                format!("Pflege/Widerspruch/{name}.txt"),
                format!(
                    "Widerspruch gegen den Bescheid der Pflegekasse vom 12.03.2025 über den \
                     Pflegegrad 2. Entwurf {k}. Wir beantragen Pflegegrad 3.\n"
                ),
                FIRST + (10 + 2 * k as i128) * DAY,
            )
        })
        .collect();
    for (path, text) in [
        (
            "Pflege/Bescheide/Scan_2025-03-14.txt",
            "AOK Pflegekasse. Bescheid über die Pflegebedürftigkeit: ab März gilt der Pflegegrad 2. \
             Gegen diesen Bescheid ist Widerspruch möglich.",
        ),
        (
            "Pflege/Bescheide/Scan_2025-01-20.txt",
            "AOK Pflegekasse. Information zum Entlastungsbetrag.",
        ),
    ] {
        source.push((path.to_owned(), format!("{text}\n"), FIRST));
    }
    let source: Vec<(&str, &str, i128)> = source
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("versions-one-place", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let page = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 32;
        Ok(paths_of(&app.typing(
            &q,
            &mut SearchSession::default(),
            true,
        )?))
    };
    let draft = |name: &str| format!("Pflege/Widerspruch/{name}.txt");
    // The newest draft at its rank, the notice next, the other drafts after
    // it and still there.
    let paths = page("Bescheid der Pflegekasse über den Pflegegrad")?;
    assert_eq!(paths[0], draft("Widerspruch_final_korr"), "{paths:?}");
    assert_eq!(
        paths[1], "Pflege/Bescheide/Scan_2025-03-14.txt",
        "{paths:?}"
    );
    for name in drafts {
        assert!(paths.contains(&draft(name)), "{name}: {paths:?}");
    }
    // A named draft is found first.
    assert_eq!(page("widerspruch v3")?[0], draft("Widerspruch_v3"));
    // Looking for the drafts, the drafts stand together.
    let paths = page("widerspruch entwurf")?;
    for name in drafts {
        assert!(paths[..6].contains(&draft(name)), "{name}: {paths:?}");
    }
    Ok(())
}

#[test]
fn the_latest_or_the_first_comes_first_by_the_date_it_names() -> Result<(), Box<dyn Error>> {
    // Scanned on one day: the file dates say nothing.
    let mut source: Vec<(String, String, i128)> = [(2023, 1), (2024, 2), (2025, 3), (2025, 11)]
        .into_iter()
        .map(|(y, m)| {
            (
                format!("Vertraege/Vodafone/Rechnung {y}-{m:02}.txt"),
                format!("Vodafone GmbH\nIhre Rechnung für {m:02}/{y}\nMobilfunk.\n"),
                FIRST,
            )
        })
        .collect();
    for (n, date) in ["31.01.2025", "30.04.2025", "31.07.2025", "31.10.2025"]
        .iter()
        .enumerate()
    {
        source.push((
            format!("Bank/Kontoauszug Nr {}.txt", n + 1),
            format!("Sparkasse\nKontoauszug vom {date}\nGirokonto, alter Saldo, neuer Saldo.\n"),
            FIRST,
        ));
    }
    // Versions: the oldest was copied last.
    for (year, day) in [(2019, 30), (2021, 2), (2024, 10)] {
        source.push((
            format!("Bewerbung/Lebenslauf_{year}.txt"),
            format!(
                "Lebenslauf Anna Becker, Berufserfahrung bis {year}, Übersetzerin für Russisch \
                 und Englisch, Studium in Bremen, Sprachen und Kenntnisse.\n"
            ),
            FIRST + day * DAY,
        ));
    }
    for (y, m) in [(2024, 1), (2025, 4)] {
        source.push((
            format!("Gehalt/Gehaltsabrechnung {y}-{m:02}.txt"),
            format!("Gehaltsabrechnung {m:02}/{y}, Kanzlei Voss.\n"),
            FIRST,
        ));
    }
    // Holding only the asking word answers less than the other words.
    source.push((
        "Kurse/Erste Hilfe Kurs.txt".to_owned(),
        "Bescheinigung Erste-Hilfe-Kurs, 2018.\n".to_owned(),
        FIRST,
    ));
    // The asking word as the topic keeps its worth.
    source.push((
        "Post/Letzte Mahnung Stadtwerke.txt".to_owned(),
        "Letzte Mahnung: bitte zahlen Sie bis 10.03.2023.\n".to_owned(),
        FIRST,
    ));
    source.push((
        "Post/Mahnung Bibliothek.txt".to_owned(),
        "Mahnung der Stadtbibliothek vom 02.05.2025.\n".to_owned(),
        FIRST + 40 * DAY,
    ));
    // The letter names the notice's date; the notice, scanned later, only
    // mentions an objection.
    source.push((
        "Pflege/Widerspruch Pflegegrad.txt".to_owned(),
        "Widerspruch gegen den Bescheid vom 12.03.2025 zum Pflegegrad.\n".to_owned(),
        FIRST,
    ));
    source.push((
        "Pflege/Scans/Scan_2025-03-14.txt".to_owned(),
        "Bescheid der Pflegekasse. Gegen diesen Bescheid ist der Widerspruch \
         innerhalb eines Monats zulässig.\n"
            .to_owned(),
        FIRST,
    ));
    let source: Vec<(&str, &str, i128)> = source
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("latest-and-first", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let first = |question: &str| -> Result<String, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 32;
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(paths_of(&page).into_iter().next().unwrap_or_default())
    };
    for (question, path) in [
        (
            "letzte rechnung vodafone",
            "Vertraege/Vodafone/Rechnung 2025-11.txt",
        ),
        (
            "erste rechnung vodafone",
            "Vertraege/Vodafone/Rechnung 2023-01.txt",
        ),
        ("neuester kontoauszug", "Bank/Kontoauszug Nr 4.txt"),
        ("ältester kontoauszug", "Bank/Kontoauszug Nr 1.txt"),
        ("aktueller lebenslauf", "Bewerbung/Lebenslauf_2024.txt"),
        ("erster lebenslauf", "Bewerbung/Lebenslauf_2019.txt"),
        ("letzte mahnung", "Post/Letzte Mahnung Stadtwerke.txt"),
        (
            "erste gehaltsabrechnung",
            "Gehalt/Gehaltsabrechnung 2024-01.txt",
        ),
        ("erste hilfe", "Kurse/Erste Hilfe Kurs.txt"),
        (
            "the latest widerspruch letter",
            "Pflege/Widerspruch Pflegegrad.txt",
        ),
    ] {
        assert_eq!(first(question)?, path, "{question}");
    }
    Ok(())
}

/// Files for the questions about words that carry meaning.
fn meaning_words_fixture() -> Result<Fixture, Box<dyn Error>> {
    let mut files: Vec<(String, String, i128)> = vec![
        (
            "Versicherungen/Kfz Versicherung 2025.txt".into(),
            "Versicherungsschein Kfz-Haftpflicht für Ihr Auto, Beitrag 2025.\n".into(),
            FIRST,
        ),
        (
            "Musik/The Who 2024.txt".into(),
            "The Who live\n".into(),
            FIRST,
        ),
        (
            "Arbeit/IT Übergabe.txt".into(),
            "Laptop und Schlüssel\n".into(),
            FIRST,
        ),
        (
            "Haushalt/Rechnung Strom.txt".into(),
            "Rechnung Strom\n".into(),
            FIRST,
        ),
        (
            "Notizen/Liste.txt".into(),
            "it is what it is\n".into(),
            FIRST,
        ),
        (
            "Haus/NK.txt".into(),
            "Nebenkostenabrechnung für die Wohnung, Zeitraum bis Dezember 2024\n".into(),
            FIRST,
        ),
        (
            "Familie/Feier.txt".into(),
            "Fotos vom Geburtstag, Paul wird sechs\n".into(),
            FIRST,
        ),
        (
            "Bücher/Hamlet.txt".into(),
            "to be or not to be, that is the question\n".into(),
            FIRST,
        ),
    ];
    for n in 1..=6 {
        files.push((
            format!("Mail/2024-0{n} Termin.txt"),
            format!("Termin im Jahr 2024 und 2025, Nummer {n}.\n"),
            FIRST,
        ));
        files.push((
            format!("Mail/Fotos vom Wochenende {n}.txt"),
            format!("Hier die Fotos, Teil {n}.\n"),
            FIRST,
        ));
        files.push((
            format!("Mail/Ausflug {n}.txt"),
            format!("Bilder vom Ausflug am See, Teil {n}.\n"),
            FIRST,
        ));
    }
    let source: Vec<(&str, &str, i128)> = files
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    Fixture::with_files("meaning-words", &source)
}

#[test]
fn a_word_in_no_file_finds_its_longer_and_compound_forms_before_the_year()
-> Result<(), Box<dyn Error>> {
    let f = meaning_words_fixture()?;
    let pin = f.open()?;
    let app = pin.discovery();
    let page = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 64;
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        let paths = page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .collect();
        Ok(paths)
    };
    let at = |paths: &[String], end: &str| paths.iter().position(|p| p.ends_with(end));
    // A word in no file as typed: its longer word comes before the year.
    let paths = page("nebenkosten 2024")?;
    assert_eq!(at(&paths, "NK.txt"), Some(0), "{paths:?}");
    assert!(at(&paths, "Termin.txt").is_some(), "{paths:?}");
    // The held end of its compound: "Geburtstag" for "kindergeburtstag".
    let paths = page("kindergeburtstag fotos")?;
    assert_eq!(at(&paths, "Feier.txt"), Some(0), "{paths:?}");
    Ok(())
}

#[test]
fn a_form_of_a_missing_word_never_passes_a_file_holding_more_asked_words()
-> Result<(), Box<dyn Error>> {
    let files = [
        (
            "Bank/Kreditkarte/Abrechnung 05-2025.txt",
            "Kreditkarte 8819, Abrechnung Mai 2025\n",
            FIRST,
        ),
        (
            "Sonst/datei_1.txt",
            "Der Kontoauszugsdrucker in der Filiale ist seit 2025 defekt\n",
            FIRST + DAY,
        ),
        (
            "Work/Engagement letter Hollow Oak Bakery.txt",
            "Engagement terms for the bakery accounts\n",
            FIRST,
        ),
        (
            "Downloads/tips.html",
            "<p>A letter about signedness of numbers</p>\n",
            FIRST + DAY,
        ),
        (
            "Schule/Lena/Elternabend Klasse 7b.txt",
            "Elternabend der Klasse 7b\n",
            FIRST,
        ),
        (
            "Haushalt/Haushaltsbuch.txt",
            "Notizenblock kaufen\n",
            FIRST + DAY,
        ),
    ];
    let f = Fixture::with_files("forms-pass-fewer", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    for (question, wanted) in [
        (
            "kontoauszug 8819 mai 2025",
            "Bank/Kreditkarte/Abrechnung 05-2025.txt",
        ),
        (
            "engagement letter bakery signed",
            "Work/Engagement letter Hollow Oak Bakery.txt",
        ),
        (
            "elternabend lena notizen",
            "Schule/Lena/Elternabend Klasse 7b.txt",
        ),
    ] {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        let paths = paths_of(&app.typing(&q, &mut SearchSession::default(), true)?);
        assert_eq!(
            paths.first().map(String::as_str),
            Some(wanted),
            "{question}: {paths:?}"
        );
    }
    Ok(())
}

#[test]
fn little_words_alone_answer_nothing_beside_a_word_that_carries_meaning()
-> Result<(), Box<dyn Error>> {
    let f = meaning_words_fixture()?;
    let pin = f.open()?;
    let app = pin.discovery();
    let page = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 64;
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        let paths = page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .collect();
        Ok(paths)
    };
    let at = |paths: &[String], end: &str| paths.iter().position(|p| p.ends_with(end));
    // A file holding "vom" or "die" only in its text answers nothing; one
    // whose own name holds it stays, behind.
    let paths = page("die versicherung vom auto")?;
    assert_eq!(
        paths[0], "Versicherungen/Kfz Versicherung 2025.txt",
        "{paths:?}"
    );
    assert!(!paths.iter().any(|p| p.contains("Ausflug")), "{paths:?}");
    assert!(
        at(&paths, "Fotos vom Wochenende 1.txt").is_some_and(|i| i > 0),
        "{paths:?}"
    );
    // "IT Übergabe" is named so: it stays; "it is what it is" goes.
    let paths = page("it rechnung")?;
    assert_eq!(at(&paths, "Rechnung Strom.txt"), Some(0), "{paths:?}");
    assert!(at(&paths, "IT Übergabe.txt").is_some(), "{paths:?}");
    assert_eq!(at(&paths, "Liste.txt"), None, "{paths:?}");
    // A question of little words alone works as before.
    let paths = page("to be or not to be")?;
    assert_eq!(at(&paths, "Hamlet.txt"), Some(0), "{paths:?}");
    let paths = page("the who")?;
    assert_eq!(at(&paths, "The Who 2024.txt"), Some(0), "{paths:?}");
    // With the word held in no file, the files holding the year stay; only
    // those holding "vom" in their text go.
    let paths = page("bescheinigung vom 2025")?;
    assert!(at(&paths, "Termin.txt").is_some(), "{paths:?}");
    assert!(!paths.iter().any(|p| p.contains("Ausflug")), "{paths:?}");
    Ok(())
}

#[test]
fn a_whole_sum_finds_it_written_with_cents_below_the_sum_as_typed() -> Result<(), Box<dyn Error>> {
    let files = [
        (
            "Rechnungen/R-2026-027 Praxis Okafor.txt",
            "Rechnung R-2026-027\nPraxis Dr. Okafor\nGesamt: 4.105,50 EUR\n",
            FIRST,
        ),
        (
            "Rechnungen/R-2026-011 Autohaus.txt",
            "Rechnung R-2026-011\nAutohaus Nord\nGesamt: 4.105,00 EUR\n",
            FIRST,
        ),
        (
            "Rechnungen/R-2026-038 Bäckerei Hoffmann.txt",
            "Rechnung R-2026-038\nBäckerei Hoffmann\nGesamt: 2.310,00 EUR\n",
            FIRST + DAY,
        ),
        (
            "Rechnungen/R-2026-040 Praxis Lange.txt",
            "Rechnung R-2026-040\nPraxis Lange\nGesamt: 5.105,50 EUR\n",
            FIRST + 2 * DAY,
        ),
        ("Haus/Fliesen Angebot.txt", "Angebot Fliesen Bad\n", FIRST),
        (
            "Haus/Dach.txt",
            "Angebot Dach, Summe 2.024,50 EUR, Strom inklusive\n",
            FIRST,
        ),
        (
            "Briefe/Protokoll.txt",
            "Protokoll: Strom im Keller ausgefallen\n",
            FIRST + 3 * DAY,
        ),
        (
            "Strom/2024/Abrechnung.txt",
            "Stadtwerke Abrechnung Strom, Betrag 812,40 EUR\n",
            FIRST,
        ),
    ];
    let f = Fixture::with_files("whole-sums", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let page = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 32;
        Ok(paths_of(&app.typing(
            &q,
            &mut SearchSession::default(),
            true,
        )?))
    };
    for question in ["rechnung über 4105 euro", "rechnung 4105", "4105"] {
        let paths = page(question)?;
        assert_eq!(
            paths[..2],
            [
                "Rechnungen/R-2026-011 Autohaus.txt",
                "Rechnungen/R-2026-027 Praxis Okafor.txt"
            ],
            "{question}: {paths:?}"
        );
    }
    // The sum never passes a file holding more of the other words.
    let paths = page("fliesen 4105")?;
    assert_eq!(paths[0], "Haus/Fliesen Angebot.txt", "{paths:?}");
    // A number that can be a year is no sum unless the question says so:
    // the year in the folder comes first, and 2.024,50 passes nothing.
    let paths = page("strom 2024")?;
    let at = |path: &str| paths.iter().position(|p| p == path);
    assert_eq!(at("Strom/2024/Abrechnung.txt"), Some(0), "{paths:?}");
    assert!(
        at("Briefe/Protokoll.txt") < at("Haus/Dach.txt"),
        "{paths:?}"
    );
    Ok(())
}

#[test]
fn pictures_of_a_month_named_for_the_kind_asked_come_first() -> Result<(), Box<dyn Error>> {
    let files = [
        ("Bilder/Kamera/IMG_0001.jpg", "\u{1}", FIRST + 19 * DAY),
        ("Bilder/Kamera/IMG_0002.jpg", "\u{2}", FIRST + 24 * DAY),
        (
            "Bilder/Screenshots/Screenshot 1.png",
            "\u{3}",
            FIRST + 9 * DAY,
        ),
        // Another month.
        (
            "Bilder/Screenshots/Screenshot 2.png",
            "\u{4}",
            FIRST + 33 * DAY,
        ),
    ];
    let f = Fixture::with_files("named-kind", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let page = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.utc_offset = Some(0);
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .collect())
    };
    // The screenshot of January first, then the other pictures of January, newest first.
    assert_eq!(
        page("screenshots januar 2023")?,
        [
            "Bilder/Screenshots/Screenshot 1.png",
            "Bilder/Kamera/IMG_0002.jpg",
            "Bilder/Kamera/IMG_0001.jpg"
        ]
    );
    // A kind no name holds: the newest first.
    assert_eq!(page("fotos januar 2023")?[0], "Bilder/Kamera/IMG_0002.jpg");
    Ok(())
}

#[test]
fn the_latest_of_a_kind_is_the_newest_of_every_file_that_is_one() -> Result<(), Box<dyn Error>> {
    // Copied on one day: the file dates say nothing.
    let files = [
        (
            "Strom/Stromrechnung 2024.txt",
            "Jahresabrechnung Strom 2024\nRechnungsdatum 12.02.2025\nVerbrauch 2.410 kWh.\n",
            FIRST,
        ),
        (
            "Strom/Stromrechnung 2025.txt",
            "Jahresabrechnung Strom 2025\nRechnungsdatum 10.02.2026\nVerbrauch 2.290 kWh.\n",
            FIRST,
        ),
        // An invoice by its title, its name a number with a year.
        (
            "Downloads/RE-2026-0412.txt",
            "Rechnung RE-2026-0412 Malerbetrieb Krause GmbH\nRechnungsdatum: 30.11.2026\n\
             Wohnzimmer und Flur, zu zahlen 1.428,00 EUR.\n",
            FIRST,
        ),
        (
            "Lohn/Lohnabrechnung 2026-10.txt",
            "Musterfirma GmbH, Brutto 3.200,00 Euro.\n",
            FIRST,
        ),
        // Newer, but only mentioning an invoice.
        (
            "Post/Brief Hausverwaltung.txt",
            "Hausverwaltung Nord\nSchreiben vom 15.12.2026\nDie Rechnung folgt im Januar.\n",
            FIRST,
        ),
        (
            "Wohnung/Mietvertrag Lehmann.txt",
            "Zwischen Frau Lehmann und Anna Becker, Beginn 01.06.2021, Kaltmiete 780 Euro.\n",
            FIRST,
        ),
        (
            "Arbeit/Employment contract Brightline.txt",
            "Employment Contract\nBrightline Ltd and Anna Becker, starting 1 March 2024.\n",
            FIRST,
        ),
    ];
    let f = Fixture::with_files("latest-of-a-kind", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let page = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 32;
        Ok(paths_of(&app.typing(
            &q,
            &mut SearchSession::default(),
            true,
        )?))
    };
    // However "rechnung" was found, in a name, a compound or a title.
    for question in ["letzte rechnung", "latest bill"] {
        let paths = page(question)?;
        assert_eq!(
            paths[0], "Downloads/RE-2026-0412.txt",
            "{question}: {paths:?}"
        );
    }
    let paths = page("erste rechnung")?;
    assert_eq!(paths[0], "Strom/Stromrechnung 2024.txt", "{paths:?}");
    // A contract whose name holds only the kind, before one in other words.
    for question in ["letzter vertrag", "erster vertrag"] {
        let paths = page(question)?;
        assert_eq!(
            paths[..2],
            [
                "Wohnung/Mietvertrag Lehmann.txt",
                "Arbeit/Employment contract Brightline.txt"
            ],
            "{question}: {paths:?}"
        );
    }
    Ok(())
}

#[test]
fn a_paper_naming_the_asked_kind_by_another_compound_comes_before_one_holding_one_word()
-> Result<(), Box<dyn Error>> {
    let files = [
        (
            "Lohn/Entgelt_2025_11.txt",
            "Musterfirma GmbH\nEntgeltabrechnung November 2025\nBrutto 3.200,00 Euro.\n",
            FIRST,
        ),
        (
            "Lohn/Gehaltsabrechnung Oktober.txt",
            "Musterfirma GmbH, Brutto 3.200,00 Euro.\n",
            FIRST,
        ),
        (
            "Fotos/Wasserschaden November.txt",
            "Bilder vom Bad, die Fliesen und die Decke.\n",
            FIRST,
        ),
        (
            "Strom/Stromrechnung 2023.txt",
            "Stadtwerke, Verbrauch 2.900 kWh.\n",
            FIRST,
        ),
        (
            "Strom/Stromrechnung 2024.txt",
            "Stadtwerke, Verbrauch 2.700 kWh.\n",
            FIRST,
        ),
        (
            "Wohnung/Nebenkostenabrechnung 2023.txt",
            "Hausverwaltung, Heizung und Wasser.\n",
            FIRST,
        ),
    ];
    let f = Fixture::with_files("other-compound", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    for enter in [false, true] {
        let first_two = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
            let mut q = Request::new(question);
            q.mode = Some(Mode::Words);
            q.n = 32;
            let page = app.typing(&q, &mut SearchSession::default(), enter)?;
            Ok(paths_of(&page).into_iter().take(2).collect())
        };
        // "Entgeltabrechnung" and November hold more of the question than
        // a Gehaltsabrechnung of October or photos of November.
        assert_eq!(
            first_two("gehaltsabrechnung november")?[0],
            "Lohn/Entgelt_2025_11.txt",
            "enter {enter}"
        );
        // A file holding every word as asked keeps its own kind next.
        assert_eq!(
            first_two("stromrechnung 2023")?,
            [
                "Strom/Stromrechnung 2023.txt",
                "Strom/Stromrechnung 2024.txt"
            ],
            "enter {enter}"
        );
    }
    Ok(())
}

#[test]
fn a_sum_typed_without_cents_finds_it_written_grouped_below_the_number_as_typed()
-> Result<(), Box<dyn Error>> {
    let files = [
        (
            "Downloads/RE-2026-0412.txt",
            "Malerbetrieb Krause GmbH\nWohnzimmer und Flur\nZu zahlen: 1.428,00 EUR\n",
            FIRST,
        ),
        (
            "Downloads/RG-7.txt",
            "Gartenbau\nSumme 1 428,00 EUR\n",
            FIRST,
        ),
        ("Kasse/Bon.txt", "Kassenbon 1428 Bäckerei\n", FIRST),
        ("DCIM/IMG_20240105_214280.jpg", "", FIRST),
        (
            "Steuer/Steuerbescheid 2023.txt",
            "Finanzamt\nBescheid für 2023 über Einkommensteuer.\n",
            FIRST,
        ),
        (
            "Rechnungen/Elektro.txt",
            "Elektro Sommer\nGesamt 2.023,00 EUR\n",
            FIRST,
        ),
    ];
    let f = Fixture::with_files("bare-sums", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    for enter in [false, true] {
        let found = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
            let mut q = Request::new(question);
            q.mode = Some(Mode::Words);
            q.n = 32;
            Ok(paths_of(&app.typing(
                &q,
                &mut SearchSession::default(),
                enter,
            )?))
        };
        // "maler" finds Malerbetrieb as it does alone, and 1428 the grouped
        // sum: of the two papers writing it, the painter's comes first.
        let maler = found("maler 1428")?;
        let at = |path: &str| maler.iter().position(|p| p == path);
        assert!(
            at("Downloads/RE-2026-0412.txt").is_some_and(|i| Some(i) < at("Downloads/RG-7.txt")),
            "enter {enter}: {maler:?}"
        );
        assert!(
            found("malerrechnung 1428")?.contains(&"Downloads/RE-2026-0412.txt".to_owned()),
            "enter {enter}"
        );
        // As typed first, then as a sum, then a photo merely containing it.
        let mut bare = found("1428")?;
        bare[1..3].sort();
        assert_eq!(
            bare,
            [
                "Kasse/Bon.txt",
                "Downloads/RE-2026-0412.txt",
                "Downloads/RG-7.txt",
                "DCIM/IMG_20240105_214280.jpg"
            ],
            "enter {enter}"
        );
        let years = found("2023")?;
        assert_eq!(
            years.first().map(String::as_str),
            Some("Steuer/Steuerbescheid 2023.txt")
        );
    }
    Ok(())
}

#[test]
fn filler_words_carry_no_file_and_a_time_alone_lists_that_times_files() -> Result<(), Box<dyn Error>>
{
    // Noon on the eleventh day; "gestern" is the tenth.
    let clock = FIRST + 10 * DAY + DAY / 2;
    let files = [
        ("Kita/Speiseplan.txt", "Kita Speiseplan Woche 51\n", FIRST),
        (
            "Config/prefs.js",
            "user_pref mail vom mail von der mail vom mail\n",
            FIRST,
        ),
        (
            "Steuer/Anforderung.txt",
            "Anforderung von der Steuer, von der Kasse, von der Stadt\n",
            FIRST,
        ),
        (
            "Post/Praxis.txt",
            "Zahnarztpraxis Dr. Wendt\nIhre Mail vom Montag\n",
            FIRST,
        ),
        (
            "Notizen/Einkauf.txt",
            "Milch und Brot\n",
            FIRST + 9 * DAY + DAY / 3,
        ),
        (
            "Notizen/Anruf.txt",
            "Oma anrufen\n",
            FIRST + 9 * DAY + DAY / 4,
        ),
        ("Notizen/Alt.txt", "Alte Liste\n", FIRST + 2 * DAY),
    ];
    let f = Fixture::with_files("filler-and-time", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    for enter in [false, true] {
        let found = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
            let mut q = Request::new(question);
            q.mode = Some(Mode::Words);
            q.n = 32;
            q.clock = Some(clock);
            q.utc_offset = Some(0);
            Ok(paths_of(&app.typing(
                &q,
                &mut SearchSession::default(),
                enter,
            )?))
        };
        // "mail", "von", "der" and "gestern" hold nothing of the question
        // beside "kita": such files follow the one holding it.
        let kita = found("mail von gestern von der kita")?;
        assert_eq!(
            kita.first().map(String::as_str),
            Some("Kita/Speiseplan.txt"),
            "{kita:?}"
        );
        // "zahnarzt" held as the start of "Zahnarztpraxis" counts too.
        let praxis = found("mail vom zahnarzt")?;
        assert_eq!(
            praxis.first().map(String::as_str),
            Some("Post/Praxis.txt"),
            "{praxis:?}"
        );
        // A folder's name holds a telling word as well as the text does.
        let folder = found("notizen und")?;
        assert_eq!(
            folder.first().map(String::as_str),
            Some("Notizen/Einkauf.txt"),
            "{folder:?}"
        );
        // A time alone lists that time's files, newest first.
        assert_eq!(
            found("gestern")?,
            ["Notizen/Einkauf.txt", "Notizen/Anruf.txt"],
            "enter {enter}"
        );
    }
    Ok(())
}

#[test]
fn papers_of_one_series_named_alike_come_newest_first() -> Result<(), Box<dyn Error>> {
    let files = [
        (
            "Lohn/2025/Lohnabrechnung 2025-01.txt",
            "Entgeltabrechnung 01/2025\nMusterbau GmbH\n",
            FIRST,
        ),
        (
            "Lohn/2025/Lohnabrechnung 2025-02.txt",
            "Entgeltabrechnung 02/2025\nMusterbau GmbH\n",
            FIRST + 30 * DAY,
        ),
        (
            "Lohn/2026/Lohnabrechnung 2026-10.txt",
            "Entgeltabrechnung 10/2026\nMusterbau GmbH\n",
            FIRST + 300 * DAY,
        ),
        (
            "Lohn/2026/Lohnabrechnung 2026-11.txt",
            "Entgeltabrechnung 11/2026\nMusterbau GmbH\n",
            FIRST + 330 * DAY,
        ),
        ("Rechnungen/Rechnung 2025-064.txt", "Rechnung\n", FIRST),
        ("Bilder/IMG_20240218_264034.jpg", "", FIRST + 400 * DAY),
    ];
    let f = Fixture::with_files("series", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    for enter in [false, true] {
        let found = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
            let mut q = Request::new(question);
            q.mode = Some(Mode::Words);
            q.n = 32;
            Ok(paths_of(&app.typing(
                &q,
                &mut SearchSession::default(),
                enter,
            )?))
        };
        assert_eq!(
            found("lohnabrechnung")?,
            [
                "Lohn/2026/Lohnabrechnung 2026-11.txt",
                "Lohn/2026/Lohnabrechnung 2026-10.txt",
                "Lohn/2025/Lohnabrechnung 2025-02.txt",
                "Lohn/2025/Lohnabrechnung 2025-01.txt"
            ],
            "enter {enter}"
        );
        // Newer, but holding 64 only inside a longer number.
        assert_eq!(
            found("64")?,
            [
                "Rechnungen/Rechnung 2025-064.txt",
                "Bilder/IMG_20240218_264034.jpg"
            ],
            "enter {enter}"
        );
    }
    Ok(())
}

#[test]
fn a_question_in_one_language_finds_papers_in_the_other_below_the_typed_words()
-> Result<(), Box<dyn Error>> {
    let files = [
        ("bill.txt", "Electricity bill for March: 82 pounds", FIRST),
        ("strom.txt", "Stromrechnung März: Abschlag 64 Euro", FIRST),
        ("rechnung.txt", "Rechnung Fahrradreparatur 45 Euro", FIRST),
        (
            "kuendigung.txt",
            "Kündigung des Mietvertrags zum 30. Juni",
            FIRST,
        ),
        (
            "notice.txt",
            "Notice of cancellation of your gym membership",
            FIRST,
        ),
    ];
    let f = Fixture::with_files("other-language", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let reading = |hits: &[jsr_api::DiscoveryHit]| -> Vec<String> {
        hits.iter()
            .filter_map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(h) => Some(h.file.path.clone()),
                _ => None,
            })
            .collect()
    };
    let mut typing = |q: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut r = Request::new(q);
        r.mode = Some(Mode::Words);
        Ok(reading(&app.typing(&r, &mut session, false)?.hits))
    };
    // The file holding the typed words first, then the German compound
    // standing for both, then the one standing for one of them.
    assert_eq!(
        typing("electricity bill ")?,
        ["bill.txt", "strom.txt", "rechnung.txt"]
    );
    assert_eq!(typing("kündigung ")?, ["kuendigung.txt", "notice.txt"]);
    let mut session = SearchSession::default();
    let mut search = |q: &str, spellings: bool| -> Result<_, Box<dyn Error>> {
        let mut r = Request::new(q);
        r.mode = Some(Mode::Words);
        r.spellings = spellings;
        let page = app.search(&r, &mut session)?;
        Ok((reading(&page.hits), page.word_spellings))
    };
    // `--all` says what it searched too; a plain search stays literal.
    let (found, also) = search("electricity bill", true)?;
    assert_eq!(found, ["bill.txt", "strom.txt", "rechnung.txt"]);
    assert!(also.contains(&"stromrechnung".to_owned()), "{also:?}");
    assert_eq!(search("electricity bill", false)?.0, ["bill.txt"]);
    Ok(())
}

/// The lines a row quotes, for the file at `path` on the first page.
fn quoted(page: &jsr_api::DiscoveryPage<'_>, path: &str) -> Vec<String> {
    page.hits
        .iter()
        .find_map(|hit| match hit {
            jsr_api::DiscoveryHit::Reading(h) if h.file.path == path => {
                Some(h.file.lines.iter().map(|l| l.text.clone()).collect())
            }
            _ => None,
        })
        .unwrap_or_default()
}

#[test]
fn a_question_is_searched_by_the_words_that_tell() -> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "whole-questions",
        &[
            (
                "Verein/Protokoll.txt",
                "Jahreshauptversammlung TSV Kirchrode, 14. März 2025\nNeuer Kassenwart: Holger Wüstefeld\nBeitragserhöhung ab 2026 beschlossen.\n",
                FIRST,
            ),
            (
                "Verein/FAQ Mitglieder.txt",
                "Wer darf wählen? Alle Mitglieder ab 16.\nWer ist im Vorstand? Das steht in der Satzung.\nWie hoch ist der Beitrag? 312 Euro im Jahr.\n",
                FIRST,
            ),
            (
                "Schule/Wer bin ich.txt",
                "Wer bin ich? Ich bin neun Jahre alt und spiele Fußball.\n",
                FIRST,
            ),
            (
                "Versicherungen/Hausrat.txt",
                "Hausratversicherung, Versicherungsschein HR-4471\nSelbstbeteiligung 150 Euro, Jahresbeitrag 148,20 Euro\n",
                FIRST,
            ),
            (
                "Uni/Was ist Metaphysik.txt",
                "Was ist Metaphysik? Notizen zur Vorlesung von 1929.\n",
                FIRST,
            ),
            // Ordinary papers: "der", "die" and "das" are common words.
            (
                "Post/Stadtwerke.txt",
                "Die Abschlagszahlung für das Jahr steht in der Anlage. Der Betrag wird abgebucht.\n",
                FIRST,
            ),
            (
                "Post/Hausverwaltung.txt",
                "Die Wasserabstellung in der Kirchröder Straße betrifft das ganze Haus. Der Hausmeister.\n",
                FIRST,
            ),
            (
                "Schule/Elternbrief.txt",
                "Der Wandertag der Klasse 7b führt an das Steinhuder Meer, die Eltern.\n",
                FIRST,
            ),
        ],
    )?;
    let pin = f.open()?;
    let app = pin.discovery();
    let first = |question: &str| -> Result<String, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 32;
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(paths_of(&page).into_iter().next().unwrap_or_default())
    };
    for (question, path) in [
        ("wer ist der neue kassenwart", "Verein/Protokoll.txt"),
        (
            "wie hoch ist die selbstbeteiligung bei der hausrat",
            "Versicherungen/Hausrat.txt",
        ),
        // Titles made of question words keep their files.
        ("wer bin ich", "Schule/Wer bin ich.txt"),
        ("was ist metaphysik", "Uni/Was ist Metaphysik.txt"),
        ("faq mitglieder", "Verein/FAQ Mitglieder.txt"),
    ] {
        assert_eq!(first(question)?, path, "{question}");
    }
    Ok(())
}

#[test]
fn a_row_quotes_the_line_holding_the_day_or_sum_asked_for() -> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "answer-lines",
        &[
            (
                "Ausweise/Reisepass Jens.txt",
                "Kopie Reisepass\nBundesrepublik Deutschland, Reisepass / Passport\nName: Schneider, Vorname: Jens\nGeburtsdatum 17.04.1979, Hannover\nAusstellungsdatum 03.09.2017, Stadt Hannover\nGültig bis 02.09.2027\nPass-Nr. C4F7K91LZ\n",
                FIRST,
            ),
            (
                "Haushalt/Rechnung Waschmaschine.txt",
                "MediaMarkt Hannover, Rechnung 4471-220981\nBosch Serie 6 Waschmaschine, 1 x 649,00 Euro\nLieferung und Anschluss 39,00 Euro\nGesamtbetrag 688,00 Euro, bezahlt mit Karte\nHerstellergarantie 2 Jahre\n",
                FIRST,
            ),
            (
                "Verein/Protokoll.txt",
                "Jahreshauptversammlung TSV Kirchrode, 14. März 2025\nNeuer Kassenwart: Holger Wüstefeld\n",
                FIRST,
            ),
        ],
    )?;
    let pin = f.open()?;
    let app = pin.discovery();
    let lines = |question: &str, path: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 32;
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(quoted(&page, path))
    };
    let passport = lines(
        "wann läuft mein reisepass ab",
        "Ausweise/Reisepass Jens.txt",
    )?;
    assert!(
        passport.iter().any(|l| l == "Gültig bis 02.09.2027"),
        "{passport:?}"
    );
    let receipt = lines(
        "wie viel hat die waschmaschine gekostet",
        "Haushalt/Rechnung Waschmaschine.txt",
    )?;
    assert!(
        receipt.iter().any(|l| l.starts_with("Gesamtbetrag 688,00")),
        "{receipt:?}"
    );
    // A question asking no day or sum quotes no line holding neither word.
    let minutes = lines("wer ist der neue kassenwart", "Verein/Protokoll.txt")?;
    assert!(
        minutes.iter().any(|l| l.contains("Holger Wüstefeld")),
        "{minutes:?}"
    );
    Ok(())
}

#[test]
fn a_typed_word_stays_above_its_other_language_word_with_a_year() -> Result<(), Box<dyn Error>> {
    let files = [
        (
            "vertrag.txt",
            "Mietvertrag Wohnung Lindenstraße, Kaltmiete 450 Euro",
            FIRST,
        ),
        ("note1.txt", "Tenancy notes 2023: the rent went up", FIRST),
        (
            "note2.txt",
            "Tenancy question for the agent, 2023, rent paid",
            FIRST,
        ),
        ("stats.txt", "Statistics 2023", FIRST),
    ];
    let f = Fixture::with_files("other-language-year", &files)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let mut session = SearchSession::default();
    let mut typing = |q: &str| -> Result<(Vec<String>, Vec<String>), Box<dyn Error>> {
        let mut r = Request::new(q);
        r.mode = Some(Mode::Words);
        let page = app.typing(&r, &mut session, false)?;
        let paths = page
            .hits
            .iter()
            .filter_map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(h) => Some(h.file.path.clone()),
                _ => None,
            })
            .collect();
        Ok((paths, page.word_spellings))
    };
    // The paper holding the typed word stays above notes holding its
    // English word only because they hold the year too.
    let (found, also) = typing("mietvertrag 2023 ")?;
    assert!(also.contains(&"tenancy".to_owned()), "{also:?}");
    assert_eq!(
        found.first().map(String::as_str),
        Some("vertrag.txt"),
        "{found:?}"
    );
    // So too for a compound read by its head alone ("kaltmiete": rent).
    let (found, also) = typing("kaltmiete 2023 ")?;
    assert!(also.contains(&"rent".to_owned()), "{also:?}");
    assert_eq!(
        found.first().map(String::as_str),
        Some("vertrag.txt"),
        "{found:?}"
    );
    Ok(())
}

#[test]
fn the_folders_above_the_chosen_one_and_a_home_name_are_no_words_of_a_file()
-> Result<(), Box<dyn Error>> {
    const PAPERS: [(&str, &str); 10] = [
        (
            "Verträge/Mietvertrag Anna Becker.txt",
            "Mietvertrag zwischen Anna Becker und der Hausverwaltung.\n",
        ),
        (
            "Post/Brief an Max.txt",
            "Lieber Max, vielen Dank für deinen Besuch.\n",
        ),
        (
            "Rechnungen/Rechnung Elektro Schneider.txt",
            "Elektro Schneider GmbH, Rechnung 118 über 214,00 Euro.\n",
        ),
        (
            "Auto/Rechnung Werkstatt.txt",
            "Inspektion und Ölwechsel, 312,40 Euro.\n",
        ),
        (
            "Urkunden/Geburtsurkunde Max 1985.txt",
            "Geburtsurkunde, geboren am 3. Mai 1985.\n",
        ),
        (
            "Feiern/Hochzeitstag Restaurant.txt",
            "Tisch für den 25. Hochzeitstag reserviert.\n",
        ),
        (
            "Bank/Kontoauszug 2254842.txt",
            "Kontoauszug, Konto 2254842, Hochzeitstag-Geschenk überwiesen.\n",
        ),
        (
            "Bilder/IMG_20250812_1201.txt",
            "Hochzeitstag Fotos vom Abend.\n",
        ),
        (
            "Bank/Überweisung 25481.txt",
            "Überweisung 25481, Hochzeitstag-Blumen.\n",
        ),
        ("Haushalt/Notizen.txt", "Einkaufsliste und Termine.\n"),
    ];
    let questions = [
        "vertrag anna",
        "brief an max",
        "schneider rechnung",
        "rechnung max",
        "max1985",
        "1985",
        "25 hochzeitstag",
        "anna",
    ];
    // Each question's order, as typed and on Enter, with the chosen folder
    // below `home` and as `home` itself.
    let orders = |case: &str, home: &str| -> Result<Vec<Vec<String>>, Box<dyn Error>> {
        let mut all = Vec::new();
        for (at, below) in [("documents", "/Dokumente"), ("home", "")] {
            let files: Vec<(String, &str, i128)> = PAPERS
                .iter()
                .map(|(path, text)| {
                    let path = if below.is_empty() {
                        format!("Dokumente/{path}")
                    } else {
                        (*path).to_owned()
                    };
                    (path, *text, FIRST)
                })
                .collect();
            let files: Vec<(&str, &str, i128)> =
                files.iter().map(|(p, t, m)| (p.as_str(), *t, *m)).collect();
            let f =
                Fixture::with_files_in(&format!("{case}-{at}"), &format!("{home}{below}"), &files)?;
            let pin = f.open()?;
            let app = pin.discovery();
            for question in questions {
                for typing in [true, false] {
                    let mut q = Request::new(question);
                    q.mode = Some(Mode::Words);
                    q.n = 32;
                    let page = if typing {
                        app.typing(&q, &mut SearchSession::default(), true)?
                    } else {
                        app.search(&q, &mut SearchSession::default())?
                    };
                    all.push(
                        paths_of(&page)
                            .into_iter()
                            .map(|p| p.trim_start_matches("Dokumente/").to_owned())
                            .collect(),
                    );
                }
            }
        }
        Ok(all)
    };
    let neutral = orders("homes-neutral", "n/q7")?;
    for (case, home) in [
        ("homes-anna", "home/anna"),
        ("homes-max1985", "home/max1985"),
        ("homes-max", "Users/Max Schneider"),
    ] {
        let placed = orders(case, home)?;
        for (i, (want, got)) in neutral.iter().zip(&placed).enumerate() {
            let question = questions[i / 2 % questions.len()];
            assert_eq!(got, want, "{home}: {question}");
        }
    }
    // A number stands as a number: "25" is not held by account 2254842,
    // transfer 25481 or a picture of 2025-08-12.
    let typed = &neutral[2 * 6];
    assert_eq!(
        typed.first().map(String::as_str),
        Some("Feiern/Hochzeitstag Restaurant.txt")
    );
    Ok(())
}

#[test]
fn a_quoted_or_plain_search_keeps_its_question_words() -> Result<(), Box<dyn Error>> {
    let f = Fixture::with_files(
        "quoted-questions",
        &[
            (
                "Musik/Who Am I - Lyrics.txt",
                "Who am I? A song about a name.\n",
                FIRST,
            ),
            (
                "Musik/Song list.txt",
                "Song list: song one, song two, song three, a song for the road.\n",
                FIRST,
            ),
            (
                "Kinder/Spiele.txt",
                "Wer hat Angst vorm schwarzen Mann? Ein Fangspiel im Hof.\n",
                FIRST,
            ),
            (
                "Kinder/Märchen.txt",
                "Angst vor dem Wolf, der schwarzen Nacht und dem Mann im Mond. Angst, Mann, Angst.\n",
                FIRST,
            ),
            (
                "Lieder/Scooter.txt",
                "How much is the fish? A song.\n",
                FIRST,
            ),
            (
                "Einkauf/Fischmarkt.txt",
                "Fischmarkt: fish, fresh fish, fish prices, smoked fish.\n",
                FIRST,
            ),
        ],
    )?;
    let pin = f.open()?;
    let app = pin.discovery();
    let first = |question: &str, typing: bool| -> Result<String, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 32;
        let page = if typing {
            app.typing(&q, &mut SearchSession::default(), true)?
        } else {
            app.search(&q, &mut SearchSession::default())?
        };
        Ok(paths_of(&page).into_iter().next().unwrap_or_default())
    };
    for typing in [true, false] {
        assert_eq!(
            first("\"who am I\" song", typing)?,
            "Musik/Who Am I - Lyrics.txt",
            "typing={typing}"
        );
        assert_eq!(
            first("\"wer hat angst vorm schwarzen mann\"", typing)?,
            "Kinder/Spiele.txt",
            "typing={typing}"
        );
    }
    // A plain search is literal: the file holding every word comes first.
    assert_eq!(first("how much fish", false)?, "Lieder/Scooter.txt");
    Ok(())
}

#[test]
fn pictures_asked_in_french_or_spanish_come_before_the_papers_of_their_place()
-> Result<(), Box<dyn Error>> {
    // 2026-12-01 09:00 UTC: August is this year's.
    const CLOCK: i128 = 1_796_115_600_000_000_000;
    const AUGUST: i128 = 1_786_492_800_000_000_000; // 2026-08-12 UTC
    let mut texts: Vec<(String, String, i128)> = Vec::new();
    let mut pictures = |folder: &str, names: &[&str], time: i128| {
        for name in names {
            let own = texts.len();
            texts.push((format!("{folder}/{name}"), format!("\u{1}{own}"), time));
        }
    };
    pictures(
        "Photos/Lisbonne octobre 2025",
        &["tramway 28.jpg", "IMG_20251029_121400.jpg"],
        FIRST,
    );
    pictures(
        "Photos/Vacances Bretagne août 2026",
        &["IMG_20260812_101522.jpg", "plage de Morgat.jpg"],
        AUGUST,
    );
    pictures(
        "Fotos/Cambrils agosto 2026",
        &["IMG_20260810_090000.jpg", "playa.jpg"],
        AUGUST,
    );
    for (path, text) in [
        (
            "Voyages/Réservation hôtel Lisbonne.txt",
            "Réservation confirmée : hôtel à Lisbonne du 27 au 30 octobre 2025.",
        ),
        (
            "Voyages/Vol Lisbonne.txt",
            "Carte d'embarquement Nantes - Lisbonne, 27 octobre 2025.",
        ),
        (
            "Viajes/Reserva Cambrils.txt",
            "Reserva de apartamento en Cambrils de agosto.",
        ),
        (
            "Factures/Facture EDF août.txt",
            "Facture d'électricité, échéance de août.",
        ),
    ] {
        texts.push((path.to_owned(), format!("{text}\n"), FIRST + 20 * DAY));
    }
    let source: Vec<(&str, &str, i128)> = texts
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("pictures-in-six-languages", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let page = |question: &str| -> Result<Vec<String>, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        q.n = 16;
        q.clock = Some(CLOCK);
        let page = app.typing(&q, &mut SearchSession::default(), true)?;
        Ok(page
            .hits
            .iter()
            .map(|hit| match hit {
                jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .collect())
    };
    // The pictures of the folder naming the place come before the papers
    // that only write its name.
    for (question, folder) in [
        ("photos de lisbonne", "Photos/Lisbonne octobre 2025/"),
        ("photos d'août", "Photos/Vacances Bretagne août 2026/"),
        ("fotos de agosto", "Fotos/Cambrils agosto 2026/"),
    ] {
        let paths = page(question)?;
        assert!(
            paths.first().is_some_and(|p| p.starts_with(folder)),
            "{question}: {paths:?}"
        );
    }
    // Without a word asking for pictures the papers keep their place.
    let paths = page("lisbonne réservation")?;
    assert_eq!(
        paths.first().map(String::as_str),
        Some("Voyages/Réservation hôtel Lisbonne.txt"),
        "{paths:?}"
    );
    Ok(())
}

#[test]
fn a_name_typed_with_i_finds_it_written_with_dotless_i() -> Result<(), Box<dyn Error>> {
    let mut files = Vec::new();
    for (number, customer, day) in [
        ("026", "Familie Yılmaz", "01.04.2026"),
        ("029", "Familie Yılmaz", "10.07.2026"),
        ("032", "Familie Yılmaz", "12.05.2026"),
        ("035", "Familie Schulze-Brandt", "20.08.2026"),
        ("037", "Familie Schulze-Brandt", "04.10.2026"),
        ("038", "Bäckerei Hoffmann", "11.10.2026"),
        // The same family, written with a plain i on an older invoice.
        ("012", "Familie Yilmaz", "03.02.2026"),
    ] {
        files.push((
            format!("Rechnungen/R-2026-{number} {customer}.txt"),
            format!(
                "Rechnung R-2026-{number}\nAn: {customer}, Göttingen\nRechnungsdatum: {day}\n\
                 Zahlbar innerhalb 14 Tagen.\n"
            ),
            FIRST,
        ));
    }
    files.push((
        "Reisen/İzmir Hotel.txt".to_owned(),
        "Buchung Hotel in İzmir.\n".to_owned(),
        FIRST,
    ));
    let source: Vec<(&str, &str, i128)> = files
        .iter()
        .map(|(path, text, time)| (path.as_str(), text.as_str(), *time))
        .collect();
    let f = Fixture::with_files("dotless-i", &source)?;
    let pin = f.open()?;
    let app = pin.discovery();
    let first = |question: &str| -> Result<String, Box<dyn Error>> {
        let mut q = Request::new(question);
        q.mode = Some(Mode::Words);
        let page = app.typing(&q, &mut SearchSession::default(), false)?;
        Ok(match page.hits.first() {
            Some(jsr_api::DiscoveryHit::Reading(hit)) => hit.file.path.clone(),
            Some(jsr_api::DiscoveryHit::Name(hit)) => {
                String::from_utf8_lossy(&hit.path).into_owned()
            }
            None => String::new(),
        })
    };
    // The newest of Familie Yılmaz's invoices, not another family's.
    assert_eq!(
        first("letzte rechnung an familie yilmaz")?,
        "Rechnungen/R-2026-029 Familie Yılmaz.txt"
    );
    assert_eq!(
        first("letzte rechnung yilmaz")?,
        "Rechnungen/R-2026-029 Familie Yılmaz.txt"
    );
    // Both spellings held: the newest of either comes first.
    assert_eq!(
        first("letzte rechnung familie yilmaz")?,
        "Rechnungen/R-2026-029 Familie Yılmaz.txt"
    );
    assert_eq!(
        first("älteste rechnung yılmaz")?,
        "Rechnungen/R-2026-012 Familie Yilmaz.txt"
    );
    assert_eq!(first("hotel izmir")?, "Reisen/İzmir Hotel.txt");
    assert_eq!(first("izmir")?, "Reisen/İzmir Hotel.txt");
    Ok(())
}

fn folder_of(fixture: &Fixture) -> Vec<u8> {
    fixture.source.as_os_str().as_encoded_bytes().to_vec()
}

const BY_NAME: (&str, &str, i128) = ("harbour-video.mov", "unread binary", FIRST);

/// The files of a listing found by its name alone, with `name` as `files` holds it now.
fn with_by_name(
    files: &[(&'static str, &'static str, i128)],
) -> Vec<(&'static str, &'static str, i128)> {
    let mut all = FILES.to_vec();
    all.extend_from_slice(files);
    all
}

/// What a list of names built now records of the by-name file: size and change time.
fn listed_facts(fixture: &Fixture) -> Result<(u64, String), Box<dyn Error>> {
    let index = fixture.open()?;
    let discovery = index.discovery();
    let names = discovery.recorded_names()?;
    let page = names.filtered(&Request::new("harbour"))?;
    let hit = page
        .hits
        .iter()
        .find(|hit| hit.path == BY_NAME.0.as_bytes())
        .ok_or("the file is not found by its name")?;
    assert!(!hit.has_record, "a listing by name alone");
    assert_eq!(hit.size, BY_NAME.1.len() as u64);
    Ok((hit.size, hit.changed_at()))
}

fn still_listed(fixture: &Fixture, listed: &(u64, String)) -> Result<bool, Box<dyn Error>> {
    Ok(jsr_api::listed_as_before(
        &fixture.open()?,
        &folder_of(fixture),
        BY_NAME.0.as_bytes(),
        listed.0,
        &listed.1,
    ))
}

#[test]
fn a_file_listed_by_name_stays_the_same_listing_in_a_newer_view_only_while_unchanged()
-> Result<(), Box<dyn Error>> {
    let first = with_by_name(&[BY_NAME]);
    let case =
        |name: &str, next: &[(&'static str, &'static str, i128)]| -> Result<bool, Box<dyn Error>> {
            let fixture = Fixture::with_files(name, &first)?;
            let listed = listed_facts(&fixture)?;
            fixture.run_again(next)?;
            still_listed(&fixture, &listed)
        };
    // Unchanged while another file arrives: the same listing.
    assert!(case(
        "listed-unchanged",
        &with_by_name(&[
            BY_NAME,
            ("docs/new.txt", "a file that arrived later", FIRST + 3 * DAY)
        ])
    )?);
    // Deleted, or left out of the next run while its neighbours stay: no longer recorded.
    assert!(!case("listed-deleted", FILES)?);
    assert!(!case(
        "listed-left-out",
        &with_by_name(&[("docs/new.txt", "a file that arrived later", FIRST + 3 * DAY)])
    )?);
    // Moved: the old place is gone, the new one is another listing.
    assert!(!case(
        "listed-moved",
        &with_by_name(&[("docs/harbour-video.mov", BY_NAME.1, BY_NAME.2)])
    )?);
    // Changed in place: another size, or only another time, is another file.
    assert!(!case(
        "listed-resized",
        &with_by_name(&[(BY_NAME.0, "unread binary, cropped", BY_NAME.2)])
    )?);
    assert!(!case(
        "listed-touched",
        &with_by_name(&[(BY_NAME.0, BY_NAME.1, BY_NAME.2 + DAY)])
    )?);
    Ok(())
}
