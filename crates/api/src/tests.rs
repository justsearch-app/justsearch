use super::*;
use jsr_engine::{Engine, Folder, Input, Options, Source, SourceEvent, SourceFile};
use jsr_meaning::{DIMENSIONS, groups};
use jsr_record::Vectors;
use jsr_store::disk::RealDisk;
use std::{fs, io, path::PathBuf, sync::Arc};

fn hit(path: &str, score: f64) -> EngineHit {
    EngineHit {
        recognized_by: None,
        path: path.into(),
        path_hex: None,
        folder: "root".into(),
        folder_hex: None,
        score,
        title: None,
        fingerprint: "fingerprint".into(),
        record: "record".into(),
        commit: 1,
        kind: "text".into(),
        size: 20,
        changed: 0,
        path_bytes: path.as_bytes().into(),
        folder_bytes: b"root".to_vec(),
        passage: None,
        lines: Vec::new(),
        mails_from: None,
        head: Vec::new(),
    }
}

fn equal(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-12, "{a} != {b}");
}

#[test]
fn a_tiny_combined_share_fits_the_extended_hit_budget() -> Result<(), serde_json::Error> {
    let mut file = hit("part.txt", 0.1);
    file.kind = "csv".into();
    file.size = u64::MAX;
    file.changed = i128::MAX;
    file.commit = u64::MAX;
    file.lines.push(jsr_engine::CitedLine {
        start: 0,
        focus: None,
        sources: Vec::new(),
        line: 1,
        text: "needle and context".into(),
        offset: Some(0),
        unseen: None,
    });
    let path_room = 4095 - file.json().len();
    file.path
        .extend((0..path_room).map(|i| if i % 200 == 0 { '/' } else { 'a' }));
    let before = file.json();
    assert_eq!(before.len() + 1, 4096);

    file.score = 1.9576540722605887e-92;
    file.passage = Some(jsr_engine::MatchedPassage {
        range: 100_000_000..100_000_010,
        over_limit: false,
    });
    let after = Hit::new(
        file,
        Mode::Both,
        Ranks {
            words: Some(100),
            meaning: Some(100),
        },
    )
    .json();
    assert!(after.len() < 4400, "{} bytes with newline", after.len() + 1);
    let before: serde_json::Value = serde_json::from_str(&before)?;
    let after: serde_json::Value = serde_json::from_str(&after)?;
    assert_eq!(after["lines"], before["lines"]);
    assert_eq!(after["path"], before["path"]);
    assert!(after["score"].as_f64().is_some_and(|score| score > 0.0));
    Ok(())
}

#[test]
fn combination_uses_the_floor_and_keeps_stable_ties() {
    let words: Vec<_> = (0..100)
        .map(|i| hit(&format!("w{i}"), if i < 2 { 10.0 } else { 6.0 }))
        .collect();
    let meaning: Vec<_> = (0..100)
        .map(|i| hit(&format!("m{i}"), if i < 2 { 5.0 } else { 3.0 }))
        .collect();
    let combined = combine(words, meaning);
    assert_eq!(combined.len(), 200);
    for (row, path) in combined.iter().take(4).zip(["w0", "w1", "m0", "m1"]) {
        assert_eq!(row.file.path, path);
        equal(row.file.score, 0.5);
    }
    assert!(combined[4..].iter().all(|row| row.file.score == 0.0));

    let combined = combine(
        vec![hit("one", 0.3)],
        vec![hit("other", -0.5), hit("one", -0.75)],
    );
    assert_eq!(combined[0].file.path, "one");
    equal(combined[0].file.score, 1.0);
    equal(combined[1].file.score, 1.0);
    assert_eq!(
        combined[0].ranks,
        Ranks {
            words: Some(1),
            meaning: Some(2)
        }
    );
    assert_eq!(combined[0].found_by, Mode::Both);

    let combined = combine(
        vec![hit("one", 4.0), hit("two", 2.0)],
        vec![hit("three", -2.0), hit("four", -2.0)],
    );
    for (row, score) in combined.iter().zip([2.0 / 3.0, 0.5, 0.5, 1.0 / 3.0]) {
        equal(row.file.score, score);
    }
    let identical = (0..100)
        .map(|i| hit(&format!("{i:03}"), 4.0))
        .collect::<Vec<_>>();
    assert!(shares(&identical).into_iter().all(|score| score == 0.01));
}

#[test]
fn a_list_ending_on_a_high_score_keeps_its_order() {
    // Ninety files hold a word as typed, the ten after them another spelling of it.
    let words: Vec<_> = (0..100)
        .map(|i| {
            let score = match i {
                0 => 6.0,
                1..90 => 0.5,
                _ => 5.0,
            };
            hit(&format!("w{i}"), score)
        })
        .collect();
    let shares = shares(&words);
    assert_eq!(shares[1], 0.0);
    assert!(shares[0] > shares[99] && shares[99] > shares[1]);
    equal(shares.iter().sum(), 1.0);
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(case: &str) -> io::Result<Self> {
        let path = std::env::temp_dir().join(format!("jsr-api-{case}-{}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Texts(&'static str, i128);
impl Source for Texts {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> jsr_engine::Result<Box<dyn Iterator<Item = jsr_engine::Result<SourceEvent>> + '_>> {
        Ok(Box::new(std::iter::once(Ok(SourceEvent::File(
            SourceFile {
                path: b"a.txt".to_vec(),
                size: self.0.len() as u64,
                mtime: self.1,
            },
        )))))
    }

    fn open(&self, _: &Folder, _: &[u8]) -> io::Result<Input> {
        Ok(Input::Generated(self.0.as_bytes().to_vec()))
    }
}

fn question() -> Vector {
    let mut numbers = [0.0; DIMENSIONS];
    numbers[0] = 1.0;
    Vector { tokens: 2, numbers }
}

const BEFORE: &str = "common original text\n";
const AFTER: &str = "common replacement text of a different length\n";

/// Finished vectors for both texts, so that no model has to run.
fn keep_vectors(engine: &mut Engine) -> Result<(), Box<dyn std::error::Error>> {
    for text in [BEFORE, AFTER] {
        let group = groups(text).next().ok_or("missing fixture passage")?;
        let bytes = Vectors {
            maker: MAKER,
            numbers: DIMENSIONS as u32,
            sources: group.sources,
            vectors: question().numbers.to_vec(),
            tokens: vec![2],
            notes: None,
        }
        .encode(Sha256::digest(text).into())?;
        engine.keep_record(&bytes)?;
    }
    Ok(())
}

fn indexed(path: &Path) -> Result<Engine, Box<dyn std::error::Error>> {
    let options = Options {
        now: Some(10_000_000_000),
        ..Options::default()
    };
    let mut engine = Engine::on_disk(Arc::new(RealDisk::new(path)), options)?;
    keep_vectors(&mut engine)?;
    engine.run(&["root".into()], &Texts(BEFORE, 1), &mut io::sink())?;
    Ok(engine)
}

#[test]
fn combination_stays_on_one_commit_during_publication() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("pinned")?;
    let mut engine = indexed(&scratch.0)?;
    let snapshot = SearchIndex::open(&scratch.0)?;
    let mut request = Request::new("common");
    request.mode = Some(Mode::Both);
    let mut writer_error = None;
    let answer = search_using(&snapshot, &request, Mode::Both, |_, passages| {
        assert_eq!(passages, 1);
        keep_vectors(&mut engine)
            .map_err(|error| (ListStatus::Failed(error.to_string()), false))?;
        writer_error = engine
            .run(&["root".into()], &Texts(AFTER, 2), &mut io::sink())
            .err();
        Ok(question())
    })?;
    if let Some(error) = writer_error {
        return Err(error.into());
    }
    let latest = SearchIndex::open(&scratch.0)?;
    assert!(latest.index.reader.commit_number() > answer.metadata.commit);
    let [hit] = answer.hits.as_slice() else {
        return Err("expected one combined hit".into());
    };
    let passage = hit.file.passage.as_ref().ok_or("missing passage")?;
    assert_eq!(hit.found_by, Mode::Both);
    assert_eq!(hit.file.commit, answer.metadata.commit);
    assert_eq!(hit.file.lines[0].text, BEFORE.trim_end());
    let next = search_using(&latest, &request, Mode::Both, |_, _| Ok(question()))?;
    let [next] = next.hits.as_slice() else {
        return Err("expected one replacement hit".into());
    };
    assert_ne!(
        next.file
            .passage
            .as_ref()
            .ok_or("missing replacement passage")?
            .range,
        passage.range
    );
    assert_ne!(next.version, hit.version);
    Ok(())
}

#[test]
fn combination_keeps_the_other_lists_scores_when_one_is_empty()
-> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("empty-side")?;
    let _engine = indexed(&scratch.0)?;
    let snapshot = SearchIndex::open(&scratch.0)?;
    let request = Request::new("common");
    let words = search(&snapshot, &request, &mut SearchSession::default())?;
    let fallback = search_using(&snapshot, &request, Mode::Both, |_, _| {
        Err((ListStatus::Skipped("no vectors".into()), false))
    })?;
    assert_eq!(fallback.metadata.mode, Mode::Words);
    assert_eq!(fallback.hits[0].json(), words.hits[0].json());

    let request = Request::new("absent");
    let meaning = search_using(&snapshot, &request, Mode::Meaning, |_, _| Ok(question()))?;
    let both = search_using(&snapshot, &request, Mode::Both, |_, _| Ok(question()))?;
    assert_eq!(both.metadata.mode, Mode::Meaning);
    assert_eq!(both.hits[0].json(), meaning.hits[0].json());

    Ok(())
}

#[test]
fn asking_for_more_than_a_hundred_preserves_code_ranking() -> Result<(), Box<dyn std::error::Error>>
{
    let scratch = Scratch::new("code-limit")?;
    let _engine = indexed(&scratch.0)?;
    let snapshot = SearchIndex::open(&scratch.0)?;
    let request = Request {
        mode: Some(Mode::Meaning),
        n: 101,
        ..Request::new("common")
    };
    let code = search_using(&snapshot, &request, Mode::Meaning, |_, _| Ok(question()))?;
    assert_eq!(code.metadata.ranking, Some("code"));
    assert_eq!(code.metadata.count, 1);
    Ok(())
}

#[test]
fn supplying_model_options_defaults_to_both() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("default-mode")?;
    let _engine = indexed(&scratch.0)?;
    let snapshot = SearchIndex::open(&scratch.0)?;
    let mut session = SearchSession::default();
    session.set_meaning("--meaning-model".as_ref(), Some(scratch.0.as_os_str()))?;
    let answer = search(&snapshot, &Request::new("common"), &mut session)?;
    assert_eq!(answer.metadata.asked, Mode::Both);
    assert_eq!(answer.metadata.mode, Mode::Words);
    assert_eq!(
        answer.metadata.fallback.as_deref(),
        Some("no runtime given")
    );
    Ok(())
}

thread_local! {
    /// The question's vector for the next search here, so that no model has to run.
    pub(crate) static ASKED: std::cell::Cell<Option<Vector>> = const { std::cell::Cell::new(None) };
}

/// A vector as close to the question's as `near` says.
fn pointing(at: usize, near: f32) -> Vector {
    let mut numbers = [0.0; DIMENSIONS];
    numbers[0] = near;
    numbers[at] = (1.0 - near * near).sqrt();
    if at == 0 {
        numbers[0] = 1.0;
    }
    Vector { tokens: 2, numbers }
}

struct Files(Vec<(&'static str, &'static str)>);
impl Source for Files {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> jsr_engine::Result<Box<dyn Iterator<Item = jsr_engine::Result<SourceEvent>> + '_>> {
        // Each later one was changed later.
        Ok(Box::new((1..).zip(&self.0).map(|(mtime, (path, text))| {
            Ok(SourceEvent::File(SourceFile {
                path: path.as_bytes().to_vec(),
                size: text.len() as u64,
                mtime,
            }))
        })))
    }

    fn open(&self, _: &Folder, path: &[u8]) -> io::Result<Input> {
        self.0
            .iter()
            .find(|(name, _)| name.as_bytes() == path)
            .map(|(_, text)| Input::Generated(text.as_bytes().to_vec()))
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
}

#[test]
fn little_words_alone_do_not_pass_the_files_the_model_finds_closest()
-> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("little-words")?;
    let options = Options {
        now: Some(10_000_000_000),
        ..Options::default()
    };
    let mut engine = Engine::on_disk(Arc::new(RealDisk::new(&scratch.0)), options)?;
    // Only these texts have vectors. The first is what the question means,
    // the others come close, as meaning scores usually do.
    let meant = [
        "Angebot Dachdecker Ziegel und Rinne\n",
        "Kuchen backen mit Kirschen\n",
        "Fahrplan Bus Linie sieben\n",
        "Garten Hecke schneiden\n",
        "Steuer Bescheid Jahr\n",
        "Urlaub Ostsee Juni\n",
    ];
    for (at, text) in meant.iter().enumerate() {
        let group = groups(text).next().ok_or("missing fixture passage")?;
        let bytes = Vectors {
            maker: MAKER,
            numbers: DIMENSIONS as u32,
            sources: group.sources,
            vectors: pointing(at, 0.95 - at as f32 / 100.0).numbers.to_vec(),
            tokens: vec![2],
            notes: None,
        }
        .encode(Sha256::digest(text).into())?;
        engine.keep_record(&bytes)?;
    }
    let files = Files(vec![
        ("angebot.txt", meant[0]),
        ("kuchen.txt", meant[1]),
        ("fahrplan.txt", meant[2]),
        ("garten.txt", meant[3]),
        ("steuer.txt", meant[4]),
        ("urlaub.txt", meant[5]),
        (
            "station.txt",
            "where is the station, and where is the train\n",
        ),
        ("note.txt", "the roof needs a look\n"),
    ]);
    engine.run(&["root".into()], &files, &mut io::sink())?;
    let snapshot = SearchIndex::open(&scratch.0)?;
    let order = |question: &str| -> Result<Vec<String>, Box<dyn std::error::Error>> {
        let mut request = Request::new(question);
        request.mode = Some(Mode::Both);
        ASKED.with(|asked| asked.set(Some(pointing(0, 1.0))));
        let discovery = snapshot.discovery();
        let page = discovery.typing(&request, &mut SearchSession::default(), false)?;
        Ok(page
            .hits
            .iter()
            .map(|hit| match hit {
                DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .collect())
    };
    let first = order("where is the roof proposal")?;
    let at = |name: &str| first.iter().position(|path| path == name);
    assert!(at("angebot.txt").is_some(), "{first:?}");
    // Holding only little words in its text, it is no answer.
    assert_eq!(at("station.txt"), None, "{first:?}");
    // Beside a telling word too short to carry meaning, it stays, after
    // the files the model finds closest.
    let short = order("where is the bid")?;
    let at_short = |name: &str| short.iter().position(|path| path == name);
    assert!(at_short("station.txt").is_some(), "{short:?}");
    assert!(
        at_short("angebot.txt") < at_short("station.txt"),
        "{short:?}"
    );
    // A telling word keeps its place, and so does a question of little words only.
    assert_eq!(at("note.txt"), Some(0), "{first:?}");
    let little = order("where is the")?;
    assert_eq!(
        little.first().map(String::as_str),
        Some("station.txt"),
        "{little:?}"
    );
    Ok(())
}

#[test]
fn a_month_with_a_topic_in_another_language_finds_the_paper_the_model_finds_closest()
-> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("month-other-language")?;
    let options = Options {
        now: Some(10_000_000_000),
        ..Options::default()
    };
    let mut engine = Engine::on_disk(Arc::new(RealDisk::new(&scratch.0)), options)?;
    // The English vet visit comes closest by meaning to "tierarzt november
    // 2024"; invoices say the month twice and nothing of a vet; a German
    // vet bill of another month holds the word.
    let files: Vec<(&'static str, &'static str, Vector)> = vec![
        (
            "Pets/Vet visit.txt",
            "Vet visit for Biscuit on 12 November 2024, booster given.\n",
            pointing(1, 0.95),
        ),
        (
            "Haustiere/Tierarzt Rechnung.txt",
            "Tierarzt Rechnung vom 4. März 2025, Impfung.\n",
            pointing(2, 0.7),
        ),
        (
            "Garden/Notes.txt",
            "Plant the bulbs before the frost.\n",
            pointing(3, 0.6),
        ),
        (
            "Work/Invoice 1.txt",
            "Invoice one\nBookkeeping for November 2024, November 2024\n",
            pointing(4, 0.5),
        ),
        (
            "Work/Invoice 2.txt",
            "Invoice two\nBookkeeping for November 2024, November 2024\n",
            pointing(5, 0.45),
        ),
        (
            "Work/Invoice 3.txt",
            "Invoice three\nBookkeeping for November 2024, November 2024\n",
            pointing(6, 0.4),
        ),
    ];
    for (_, text, vector) in &files {
        let group = groups(text).next().ok_or("missing fixture passage")?;
        let bytes = Vectors {
            maker: MAKER,
            numbers: DIMENSIONS as u32,
            sources: group.sources,
            vectors: vector.numbers.to_vec(),
            tokens: vec![2],
            notes: None,
        }
        .encode(Sha256::digest(text).into())?;
        engine.keep_record(&bytes)?;
    }
    let source = Files(files.iter().map(|(path, text, _)| (*path, *text)).collect());
    engine.run(&["root".into()], &source, &mut io::sink())?;
    let snapshot = SearchIndex::open(&scratch.0)?;
    let discovery = snapshot.discovery();
    let mut request = Request::new("tierarzt november 2024");
    request.mode = Some(Mode::Both);
    ASKED.with(|asked| asked.set(Some(pointing(0, 1.0))));
    let page = discovery.typing(&request, &mut SearchSession::default(), false)?;
    let paths: Vec<String> = page
        .hits
        .iter()
        .map(|hit| match hit {
            DiscoveryHit::Reading(hit) => hit.file.path.clone(),
            DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
        })
        .collect();
    assert_eq!(paths[0], "Pets/Vet visit.txt", "{paths:?}");
    Ok(())
}

#[test]
fn a_file_first_by_words_and_close_in_meaning_comes_first() -> Result<(), Box<dyn std::error::Error>>
{
    let scratch = Scratch::new("tiers")?;
    let options = Options {
        now: Some(10_000_000_000),
        ..Options::default()
    };
    let mut engine = Engine::on_disk(Arc::new(RealDisk::new(&scratch.0)), options)?;
    // One bill holds both words. Ninety long papers hold them in passing, one in English, and
    // after them come short papers holding one word: fewer of the words, but a higher score.
    let bill = "Rechnung für Internet im März\n";
    let mut files = vec![("bill.txt", bill)];
    for i in 0..130 {
        let text = match i {
            0..90 => format!(
                "{} internet invoice {i}\n",
                "a long paper about gardens ".repeat(80)
            ),
            90..102 => format!("Rechnung {i}\n"),
            _ => format!("Plants and flowers {i}\n"),
        };
        files.push((format!("{i:03}.txt").leak(), text.leak()));
    }
    for (at, (_, text)) in files.iter().rev().take(2).chain(files.first()).enumerate() {
        let group = groups(text).next().ok_or("missing fixture passage")?;
        let near = if at == 2 { 0.55 } else { 0.6 };
        let bytes = Vectors {
            maker: MAKER,
            numbers: DIMENSIONS as u32,
            sources: group.sources,
            vectors: pointing(at + 1, near).numbers.to_vec(),
            tokens: vec![2],
            notes: None,
        }
        .encode(Sha256::digest(text).into())?;
        engine.keep_record(&bytes)?;
    }
    engine.run(&["root".into()], &Files(files), &mut io::sink())?;
    let snapshot = SearchIndex::open(&scratch.0)?;
    let discovery = snapshot.discovery();
    let mut request = Request::new("internet rechnung");
    request.mode = Some(Mode::Both);
    ASKED.with(|asked| asked.set(Some(pointing(0, 1.0))));
    let page = discovery.typing(&request, &mut SearchSession::default(), true)?;
    let paths: Vec<String> = page
        .hits
        .iter()
        .map(|hit| match hit {
            DiscoveryHit::Reading(hit) => hit.file.path.clone(),
            DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
        })
        .collect();
    assert_eq!(
        paths.first().map(String::as_str),
        Some("bill.txt"),
        "{paths:?}"
    );
    Ok(())
}

#[test]
fn a_picture_its_folder_names_too_is_told_from_one_found_by_meaning_alone()
-> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("picture-named-too")?;
    let mut engine = Engine::on_disk(Arc::new(RealDisk::new(&scratch.0)), Options::default())?;
    let files: Vec<(&'static str, &'static str, Vector)> = vec![
        (
            "Istanbul/IMG_1.jpg",
            "Tickets for the ferry to the other shore\n",
            pointing(1, 0.95),
        ),
        (
            "Camera/IMG_2.jpg",
            "Opening hours of the bazaar and the mosque\n",
            pointing(2, 0.9),
        ),
    ];
    for (_, text, vector) in &files {
        let group = groups(text).next().ok_or("missing fixture passage")?;
        let bytes = Vectors {
            maker: MAKER,
            numbers: DIMENSIONS as u32,
            sources: group.sources,
            vectors: vector.numbers.to_vec(),
            tokens: vec![2],
            notes: None,
        }
        .encode(Sha256::digest(text).into())?;
        engine.keep_record(&bytes)?;
    }
    let source = Files(files.iter().map(|(path, text, _)| (*path, *text)).collect());
    engine.run(&["root".into()], &source, &mut io::sink())?;
    let snapshot = SearchIndex::open(&scratch.0)?;
    let discovery = snapshot.discovery();
    let mut request = Request::new("istanbul");
    request.mode = Some(Mode::Both);
    ASKED.with(|asked| asked.set(Some(pointing(0, 1.0))));
    let page = discovery.typing(&request, &mut SearchSession::default(), false)?;
    let mut found: Vec<(&str, Mode, bool)> = Vec::new();
    for (hit, group) in page.hits.iter().zip(&page.groups) {
        let DiscoveryHit::Reading(hit) = hit else {
            return Err("found without its reading".into());
        };
        assert_eq!(hit.file.kind, "picture");
        found.push((&hit.file.path, hit.found_by, group.named));
    }
    found.sort_by_key(|(path, ..)| *path);
    assert_eq!(
        found,
        [
            ("Camera/IMG_2.jpg", Mode::Meaning, false),
            ("Istanbul/IMG_1.jpg", Mode::Meaning, true)
        ]
    );
    Ok(())
}

#[test]
fn readings_with_next_to_no_words_take_no_place_by_meaning()
-> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("empty-readings")?;
    let options = Options {
        now: Some(10_000_000_000),
        ..Options::default()
    };
    let mut engine = Engine::on_disk(Arc::new(RealDisk::new(&scratch.0)), options)?;
    // Photos whose recognised text is a mark or two come closest to the
    // question, as such vectors do; the doctor's letter comes next.
    let texts = [
        "®\n",
        "an |\n",
        "®\n\n",
        "Letter from the surgery: your blood results are normal, see the doctor in May\n",
    ];
    for (at, text) in texts.iter().enumerate() {
        let group = groups(text).next().ok_or("missing fixture passage")?;
        let bytes = Vectors {
            maker: MAKER,
            numbers: DIMENSIONS as u32,
            sources: group.sources,
            vectors: pointing(0, 0.99 - at as f32 / 100.0).numbers.to_vec(),
            tokens: vec![2],
            notes: None,
        }
        .encode(Sha256::digest(text).into())?;
        engine.keep_record(&bytes)?;
    }
    let files = Files(vec![
        ("IMG_0412.jpg.txt", texts[0]),
        ("IMG_0413.jpg.txt", texts[1]),
        ("doctor visit.txt", texts[2]),
        ("surgery.txt", texts[3]),
    ]);
    engine.run(&["root".into()], &files, &mut io::sink())?;
    let snapshot = SearchIndex::open(&scratch.0)?;
    let discovery = snapshot.discovery();
    let mut request = Request::new("physician");
    request.mode = Some(Mode::Both);
    ASKED.with(|asked| asked.set(Some(pointing(0, 1.0))));
    let page = discovery.typing(&request, &mut SearchSession::default(), false)?;
    let paths: Vec<String> = page
        .hits
        .iter()
        .map(|hit| match hit {
            DiscoveryHit::Reading(hit) => hit.file.path.clone(),
            DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
        })
        .collect();
    assert_eq!(paths, ["surgery.txt"]);
    // Its name still finds a near-empty reading.
    let mut request = Request::new("doctor");
    request.mode = Some(Mode::Both);
    ASKED.with(|asked| asked.set(Some(pointing(0, 1.0))));
    let page = discovery.typing(&request, &mut SearchSession::default(), false)?;
    let paths: Vec<String> = page
        .hits
        .iter()
        .map(|hit| match hit {
            DiscoveryHit::Reading(hit) => hit.file.path.clone(),
            DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
        })
        .collect();
    assert!(paths.iter().any(|p| p == "doctor visit.txt"), "{paths:?}");
    assert_eq!(
        paths.iter().filter(|p| p.starts_with("IMG")).count(),
        0,
        "{paths:?}"
    );
    Ok(())
}

/// Texts with their own change times.
struct Dated(Vec<(&'static str, &'static str, i128)>);
impl Source for Dated {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> jsr_engine::Result<Box<dyn Iterator<Item = jsr_engine::Result<SourceEvent>> + '_>> {
        Ok(Box::new(self.0.iter().map(|(path, text, mtime)| {
            Ok(SourceEvent::File(SourceFile {
                path: path.as_bytes().to_vec(),
                size: text.len() as u64,
                mtime: *mtime,
            }))
        })))
    }

    fn open(&self, _: &Folder, path: &[u8]) -> io::Result<Input> {
        self.0
            .iter()
            .find(|(name, ..)| name.as_bytes() == path)
            .map(|(_, text, _)| Input::Generated(text.as_bytes().to_vec()))
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
}

#[test]
fn a_time_in_words_orders_the_models_list_below_its_closest_files()
-> Result<(), Box<dyn std::error::Error>> {
    const DAY: i128 = 86_400_000_000_000;
    // 2026-01-16 09:00 UTC; "last month" is December 2025.
    const CLOCK: i128 = 1_768_554_000_000_000_000;
    let december = CLOCK - 37 * DAY;
    let older = CLOCK - 400 * DAY;
    let scratch = Scratch::new("time-words-model")?;
    let options = Options {
        now: Some(CLOCK),
        ..Options::default()
    };
    let mut engine = Engine::on_disk(Arc::new(RealDisk::new(&scratch.0)), options)?;
    // In the model's order: three closest, then the rest.
    let meant = [
        ("near-1.txt", "Roofing offer for the gutter\n", older),
        ("near-2.txt", "Invoice for the hedge\n", older),
        ("near-3.txt", "Bus timetable line seven\n", older),
        ("far-4.txt", "Invoice for the cake\n", older),
        ("far-5.txt", "Invoice for the tax advice\n", older),
        ("late.txt", "Invoice for the window cleaning\n", december),
    ];
    for (at, (_, text, _)) in meant.iter().enumerate() {
        let group = groups(text).next().ok_or("missing fixture passage")?;
        let bytes = Vectors {
            maker: MAKER,
            numbers: DIMENSIONS as u32,
            sources: group.sources,
            vectors: pointing(at, 0.95 - at as f32 / 100.0).numbers.to_vec(),
            tokens: vec![2],
            notes: None,
        }
        .encode(Sha256::digest(text).into())?;
        engine.keep_record(&bytes)?;
    }
    engine.run(&["root".into()], &Dated(meant.to_vec()), &mut io::sink())?;
    let snapshot = SearchIndex::open(&scratch.0)?;
    let order = |question: &str, typing: bool| -> Result<Vec<String>, Box<dyn std::error::Error>> {
        let mut request = Request::new(question);
        request.mode = Some(Mode::Both);
        request.clock = Some(CLOCK);
        request.utc_offset = Some(0);
        ASKED.with(|asked| asked.set(Some(pointing(0, 1.0))));
        let discovery = snapshot.discovery();
        let mut session = SearchSession::default();
        let page = if typing {
            discovery.typing(&request, &mut session, false)?
        } else {
            discovery.search(&request, &mut session)?
        };
        Ok(page
            .hits
            .iter()
            .map(|hit| match hit {
                DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            })
            .collect())
    };
    for typing in [true, false] {
        // The December invoice passes older ones holding as many words, but
        // not the model's closest file that holds one.
        let found = order("invoice from last month", typing)?;
        assert_eq!(
            found[..4],
            ["near-2.txt", "late.txt", "far-4.txt", "far-5.txt"],
            "{found:?}"
        );
    }
    Ok(())
}

#[test]
fn files_with_too_little_to_do_with_the_question_are_left_out_when_asked()
-> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("related")?;
    let options = Options {
        now: Some(10_000_000_000),
        ..Options::default()
    };
    let mut engine = Engine::on_disk(Arc::new(RealDisk::new(&scratch.0)), options)?;
    let texts = [
        (
            "estimate.txt",
            "Ziegel und Rinne erneuern, zwei Tage\n",
            0.5,
        ),
        (
            "both.txt",
            "the roof repair is planned for the summer\n",
            0.1,
        ),
        (
            "cake.txt",
            "Kuchen backen mit Kirschen, zwei Stunden\n",
            0.34,
        ),
        (
            "bicycle.txt",
            "bicycle repair at the shop in town, closed on Monday\n",
            0.1,
        ),
        (
            "copy of bicycle.txt",
            "bicycle repair at the shop in town, closed on Monday\n",
            0.1,
        ),
    ];
    for (at, (_, text, near)) in texts.iter().enumerate() {
        let group = groups(text).next().ok_or("missing fixture passage")?;
        let bytes = Vectors {
            maker: MAKER,
            numbers: DIMENSIONS as u32,
            sources: group.sources,
            vectors: pointing(at + 1, *near).numbers.to_vec(),
            tokens: vec![2],
            notes: None,
        }
        .encode(Sha256::digest(text).into())?;
        engine.keep_record(&bytes)?;
    }
    let mut files: Vec<_> = texts.iter().map(|(name, text, _)| (*name, *text)).collect();
    engine.run(&["root".into()], &Files(files.clone()), &mut io::sink())?;
    type Shown = (Vec<String>, Option<usize>, usize, usize);
    let shown_by =
        |mode: Mode, question: &str, related: bool, model: bool| -> Result<Shown, SearchError> {
            let snapshot = SearchIndex::open(&scratch.0)?;
            let mut request = Request::new(question);
            request.mode = Some(mode);
            request.related = related;
            ASKED.with(|asked| asked.set(model.then(|| pointing(0, 1.0))));
            let discovery = snapshot.discovery();
            let page = discovery.typing(&request, &mut SearchSession::default(), true)?;
            let mut paths: Vec<String> = page
                .hits
                .iter()
                .map(|hit| match hit {
                    DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                    DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
                })
                .collect();
            paths.sort();
            Ok((paths, page.left_out, page.locations, page.word_matches))
        };
    let shown =
        |question: &str, related: bool, model: bool| shown_by(Mode::Both, question, related, model);
    // Close in meaning, or two of the three words. Copies count as the files they are.
    for question in ["roof repair quote", "Roof repair quote?"] {
        let (paths, left_out, locations, word_matches) = shown(question, true, true)?;
        assert_eq!(paths, ["both.txt", "estimate.txt"], "{question}");
        assert_eq!((left_out, locations, word_matches), (Some(3), 2, 1));
    }
    // A file holding only little words is neither listed nor counted.
    let (paths, _, locations, word_matches) = shown("for the kitchen", true, true)?;
    assert!(!paths.contains(&"both.txt".to_owned()), "{paths:?}");
    assert!(word_matches <= locations, "{word_matches} of {locations}");
    // Nothing fits, so nothing is listed.
    let (paths, left_out, ..) = shown("gardening weather forecast", true, true)?;
    assert_eq!((paths.len(), left_out), (1, Some(4)), "{paths:?}");
    // Such a question is answered by meaning alone. Asked so, as its next page is, it leaves
    // out the same files.
    let by_meaning = shown_by(Mode::Meaning, "gardening weather forecast", true, true)?;
    assert_eq!((by_meaning.0, by_meaning.1), (paths, left_out));
    // Most words of a chatty sentence speak of the search: the file named after the one that
    // doesn't stays, a file only holding that word goes.
    let (paths, ..) = shown(
        "damn, saved that repair bicycle thing somewhere here",
        true,
        true,
    )?;
    assert!(
        paths.iter().any(|path| path.contains("bicycle.txt")),
        "{paths:?}"
    );
    assert!(!paths.contains(&"both.txt".to_owned()), "{paths:?}");
    // Not asked for, every file found is listed and nothing is said.
    let (paths, left_out, locations, word_matches) = shown("roof repair quote", false, true)?;
    assert_eq!((paths.len(), left_out), (4, None), "{paths:?}");
    assert_eq!((locations, word_matches), (5, 3));
    // Without an answer by meaning, words alone leave nothing out.
    let (paths, left_out, ..) = shown("roof repair quote", true, false)?;
    assert_eq!((paths.len(), left_out), (2, Some(0)), "{paths:?}");
    // Nor in a quoted question.
    let (paths, left_out, ..) = shown("\"repair at\" roof quote", true, true)?;
    assert_eq!((paths.len(), left_out), (1, Some(0)), "{paths:?}");
    // The window lists every file and only puts those behind the others.
    type Apart = (Vec<(String, bool)>, usize, Vec<String>);
    let apart = |question: &str, order: Option<&str>| -> Result<Apart, SearchError> {
        let snapshot = SearchIndex::open(&scratch.0)?;
        let mut request = Request::new(question);
        request.apart = true;
        request.mode = Some(Mode::Both);
        request.order = order.map(str::to_owned);
        ASKED.with(|asked| asked.set(Some(pointing(0, 1.0))));
        let discovery = snapshot.discovery();
        let page = discovery.typing(&request, &mut SearchSession::default(), true)?;
        let rows = page.hits.iter().zip(&page.groups).map(|(hit, group)| {
            let path = match hit {
                DiscoveryHit::Reading(hit) => hit.file.path.clone(),
                DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
            };
            (path, group.less)
        });
        assert_eq!(
            page.less,
            page.groups.iter().filter(|group| group.less).count()
        );
        Ok((rows.collect(), page.total, page.nowhere))
    };
    for order in [None, Some("newest"), Some("oldest")] {
        let (rows, total, nowhere) = apart("roof repair quote", order)?;
        let less: Vec<_> = rows.iter().map(|(_, less)| *less).collect();
        // By days too, or the first page would hold none that fits where the others are newer.
        assert_eq!(less, [false, false, true, true], "{order:?} {rows:?}");
        let mut first: Vec<_> = rows[..2].iter().map(|(path, _)| path.as_str()).collect();
        match order {
            None => first.sort_unstable(),
            Some("newest") => {}
            Some(_) => first.reverse(),
        }
        assert_eq!((first, total), (vec!["both.txt", "estimate.txt"], 4));
        assert_eq!(nowhere, ["quote"], "one of the three");
    }
    // Words no file holds are told as they were typed. One in a name, one that begins a longer
    // word, a little one and one for a kind of file are no such words.
    for (question, told) in [
        ("Zebrafinch, repair", vec!["Zebrafinch"]),
        (
            "the zebrafinch Drosophila zebrafinch",
            vec!["zebrafinch", "Drosophila"],
        ),
        ("bicycle repair", vec![]),
        ("repai", vec![]),
        ("photos of the roof", vec![]),
        ("\"zebrafinch\"", vec![]),
    ] {
        assert_eq!(apart(question, None)?.2, told, "{question}");
    }
    // A file the model has not read yet stays: how close it is isn't known.
    files.push(("day.txt", "a quote for the day, seen on a wall in Lisbon\n"));
    engine.run(&["root".into()], &Files(files), &mut io::sink())?;
    let (paths, ..) = shown("roof repair quote", true, true)?;
    assert_eq!(paths, ["both.txt", "day.txt", "estimate.txt"]);
    Ok(())
}

#[test]
fn a_pasted_path_keeps_its_file_when_little_related_files_are_left_out()
-> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("related-path")?;
    let options = Options {
        now: Some(10_000_000_000),
        ..Options::default()
    };
    let mut engine = Engine::on_disk(Arc::new(RealDisk::new(&scratch.0)), options)?;
    let text = "a visit on Tuesday between eight and noon\n";
    let group = groups(text).next().ok_or("missing fixture passage")?;
    let bytes = Vectors {
        maker: MAKER,
        numbers: DIMENSIONS as u32,
        sources: group.sources,
        vectors: pointing(1, 0.1).numbers.to_vec(),
        tokens: vec![2],
        notes: None,
    }
    .encode(Sha256::digest(text).into())?;
    engine.keep_record(&bytes)?;
    let root = "/media/lea/Backup disk/Old laptop/Documents";
    // Its own name holds no word of the path, which alone would keep it.
    let files = Files(vec![("House/7", text)]);
    engine.run(&[root.into()], &files, &mut io::sink())?;
    let snapshot = SearchIndex::open(&scratch.0)?;
    let discovery = snapshot.discovery();
    let mut request = Request::new(format!("{root}/House/7"));
    request.mode = Some(Mode::Both);
    request.related = true;
    ASKED.with(|asked| asked.set(Some(pointing(0, 1.0))));
    let page = discovery.search(&request, &mut SearchSession::default())?;
    assert_eq!((page.total, page.left_out), (1, Some(0)));
    Ok(())
}
