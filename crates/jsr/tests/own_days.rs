//! In the window's lists by days a letter, a photo or a mail stands by its own day and not by the
//! one its file was copied on.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(dead_code)]
mod personal_support;
use jsr_api::{Request, SearchIndex, SearchSession, gather::days::Days};
use personal_support::{Home, name};
use std::{
    fs,
    path::Path,
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};

/// Seconds since 1970 at the beginning of a day.
fn at(day: &str) -> i64 {
    let n: Vec<i64> = day.split('-').map(|n| n.parse().unwrap()).collect();
    let (y, m) = if n[1] < 3 {
        (n[0] - 1, n[1] + 12)
    } else {
        (n[0], n[1])
    };
    (365 * y + y / 4 - y / 100 + y / 400 + (153 * (m - 3) + 2) / 5 + n[2] - 1 - 719_468) * 86_400
}

fn put(root: &Path, path: &str, text: &str, changed: &str) {
    fs::write(root.join(path), text).unwrap();
    let file = fs::File::options()
        .write(true)
        .open(root.join(path))
        .unwrap();
    let time = u64::try_from(at(changed) + 43_200).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(time))
        .unwrap();
}

fn mail(subject: &str, date: &str, body: &str) -> String {
    format!(
        "From: Ada <ada@example.invalid>\nTo: Bo <bo@example.invalid>\nSubject: {subject}\nDate: {date}\nContent-Type: text/plain; charset=UTF-8\n\n{body}\n"
    )
}

fn found(
    index: &SearchIndex,
    days: Option<&Days>,
    days_asked: Option<(&str, &str)>,
) -> Vec<String> {
    let mut request = Request::new("alder");
    request.order = Some("newest".into());
    request.own = days.map(|days| Arc::new(days.times(index, 3600).unwrap()));
    request.window_calendar = days_asked.map(|(a, b)| (Some(at(a)), Some(at(b) + 86_400)));
    let discovery = index.discovery();
    let mut session = SearchSession::default();
    let page = discovery.typing(&request, &mut session, true).unwrap();
    let paths = page.hits.iter().map(|hit| match hit {
        jsr_api::DiscoveryHit::Reading(hit) => hit.file.path.clone(),
        jsr_api::DiscoveryHit::Name(hit) => String::from_utf8_lossy(&hit.path).into_owned(),
    });
    paths.collect()
}

#[test]
fn newest_first_and_the_days_asked_for_go_by_the_day_a_file_is_from() {
    let home = Home::new();
    let root = home.folder("Papers");
    let letter = "Bergmann Joinery\nInvoice 2024-17\nInvoice date: 6 June 2024\nalder boards";
    put(&root, "Letter.txt", letter, "2026-12-20");
    put(&root, "Plain.txt", "alder and nothing else", "2025-03-01");
    // Its day is one it speaks of, not one it is from.
    let spoken = "alder tables\nThe fair on 3 May 2021 was well visited and loud.";
    put(&root, "Spoken.txt", spoken, "2026-12-01");
    let one = mail("Boards", "Thu, 27 Nov 2025 10:00:00 +0100", "alder came");
    put(&root, "Mail.eml", &one, "2026-12-21");
    let from = "From ada@example.invalid Tue Feb  3 10:00:00 2026\n";
    let old = mail("First", "Fri, 3 May 2019 10:00:00 +0200", "alder asked for");
    let late = mail("Other", "Thu, 1 Oct 2026 10:00:00 +0200", "birch only");
    put(
        &root,
        "Box.mbox",
        &format!("{from}{old}\n{from}{late}"),
        "2026-12-22",
    );
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);

    let index = SearchIndex::open(&home.index()).unwrap();
    let mut days = Days::default();
    assert_eq!(
        days.fill(&index, || false).unwrap(),
        (0, false),
        "stopped before it began"
    );
    assert_eq!(days.fill(&index, || true).unwrap(), (5, true));
    assert_eq!(
        found(&index, None, None),
        [
            "Box.mbox",
            "Mail.eml",
            "Letter.txt",
            "Spoken.txt",
            "Plain.txt"
        ],
        "without the days as before"
    );
    // The mailbox stands by the mail that holds the word, not by its last one.
    let by_day = [
        "Spoken.txt",
        "Mail.eml",
        "Plain.txt",
        "Letter.txt",
        "Box.mbox",
    ];
    assert_eq!(found(&index, Some(&days), None), by_day);
    let within = |a, b| found(&index, Some(&days), Some((a, b)));
    // Neither the days between its first and its last mail nor a mail without the word are enough.
    assert_eq!(within("2024-06-06", "2024-06-06"), ["Letter.txt"]);
    assert!(within("2024-06-07", "2024-12-31").is_empty());
    assert!(within("2026-10-01", "2026-10-01").is_empty());
    assert_eq!(within("2019-05-01", "2019-05-31"), ["Box.mbox"]);
    assert_eq!(
        within("2026-12-20", "2026-12-22"),
        ["Letter.txt"],
        "what was changed on that day is there; a mail was only fetched on it"
    );
    assert_eq!(within("2025-11-27", "2025-11-27")[0], "Mail.eml");
    // Brought in by its change it also stands by that day, not by one that was not asked for.
    assert_eq!(
        within("2026-12-01", "2026-12-31"),
        ["Letter.txt", "Spoken.txt"]
    );

    // By names alone it is the same order.
    let mut request = Request::new("txt");
    request.order = Some("newest".into());
    request.own = Some(Arc::new(days.times(&index, 3600).unwrap()));
    let discovery = index.discovery();
    let page = discovery
        .recorded_names()
        .unwrap()
        .filtered(&request)
        .unwrap();
    let names: Vec<_> = page
        .hits
        .iter()
        .map(|h| String::from_utf8_lossy(&h.path))
        .collect();
    assert_eq!(names, ["Spoken.txt", "Plain.txt", "Letter.txt"]);
    request.window_calendar = Some((Some(at("2026-12-01")), Some(at("2027-01-01"))));
    let names = discovery.recorded_names().unwrap();
    let page = names.filtered(&request).unwrap();
    let names: Vec<_> = page
        .hits
        .iter()
        .map(|h| String::from_utf8_lossy(&h.path))
        .collect();
    assert_eq!(names, ["Letter.txt", "Spoken.txt"]);
}

/// A PDF of one page without words of its own, so that the page is drawn and read.
#[cfg(target_os = "linux")]
fn scan() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>",
    ];
    let mut file = "%PDF-1.4\n".to_owned();
    let mut table = "xref\n0 4\n0000000000 65535 f \n".to_owned();
    for (i, object) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", file.len());
        file += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let at = file.len();
    format!("{file}{table}trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n").into()
}

#[test]
#[cfg(target_os = "linux")]
fn a_scan_stands_by_its_own_day_once_its_pages_are_read() {
    let home = Home::new();
    let root = home.folder("Papers");
    fs::write(root.join("Scan.pdf"), scan()).unwrap();
    let (bin, data) = (home.folder("bin"), home.folder("tessdata"));
    fs::write(data.join("eng.traineddata"), "data of eng").unwrap();
    let words: String = ["Bonn,", "6", "June", "2024", "alder", "boards"]
        .iter()
        .enumerate()
        .map(|(i, word)| {
            let (line, left) = (1 + i / 4, 10 + 45 * (i % 4));
            format!(
                "5\\t1\\t1\\t1\\t{line}\\t{}\\t{left}\\t{}\\t40\\t20\\t95\\t{word}\\n",
                i % 4 + 1,
                30 * line
            )
        })
        .collect();
    let program = bin.join("tesseract");
    let script = format!(
        "#!/bin/sh\n[ \"$1\" = - ] && echo \"<meta name='ocr-system' content='tesseract 5.0.0-stand-in' />\" && exit 0\n/bin/cat > /dev/null\nprintf 'level\\tpage_num\\tblock_num\\tpar_num\\tline_num\\tword_num\\tleft\\ttop\\twidth\\theight\\tconf\\ttext\\n{words}'\n"
    );
    fs::write(&program, script).unwrap();
    personal_support::runnable::make_runnable(&program, 0o755);
    let reader = [
        "--route",
        "cheap",
        "--tesseract",
        name(&program),
        "--tessdata",
        name(&data),
        "--language",
        "eng",
    ];
    let run = |light: &[&str]| home.ok(&[&["run"], light, &reader[..]].concat());
    home.ok(&["folders", "add", name(&root)]);
    run(&["--light"]);
    // The window is open before the page is read: until then the file says no day.
    let mut days = Days::default();
    let index = SearchIndex::open(&home.index()).unwrap();
    assert_eq!(days.fill(&index, || true).unwrap(), (1, true));
    assert!(days.times(&index, 0).unwrap().is_empty());
    drop(index);
    run(&[]);
    let index = SearchIndex::open(&home.index()).unwrap();
    assert_eq!(found(&index, None, None), ["Scan.pdf"], "it is read");
    days.fill(&index, || true).unwrap();
    let day = ("2024-06-06", "2024-06-06");
    assert_eq!(found(&index, Some(&days), Some(day)), ["Scan.pdf"]);
    assert!(days.forget(&index).unwrap(), "what it said before goes");
}

/// The mails a question finds in one mailbox under a filter: the day of each cited line.
fn mails(index: &SearchIndex, days: &Days, question: &str, asked: (&str, &str)) -> Vec<String> {
    let mut request = Request::new(question);
    request.own = Some(Arc::new(days.times(index, 3600).unwrap()));
    request.window_calendar = Some((Some(at(asked.0)), Some(at(asked.1) + 86_400)));
    let discovery = index.discovery();
    let mut session = SearchSession::default();
    let page = discovery.typing(&request, &mut session, true).unwrap();
    let mut found = Vec::new();
    for hit in &page.hits {
        let jsr_api::DiscoveryHit::Reading(hit) = hit else {
            continue;
        };
        if hit.file.lines.is_empty() {
            found.push(format!("{} without a mail", hit.file.path));
        }
        for source in hit.file.lines.iter().flat_map(|line| &line.sources) {
            if let jsr_engine::Location::Mail { date, subject, .. } = &source.location {
                found.push(format!("{} {subject}", date.as_deref().unwrap_or("-")));
            }
        }
    }
    found.dedup();
    found
}

#[test]
fn of_a_mailbox_only_the_mails_of_the_days_asked_for_are_searched_and_shown() {
    let home = Home::new();
    let root = home.folder("Papers");
    let from = "From ada@example.invalid Tue Feb  3 10:00:00 2026\n";
    let undated = "From: Ada <ada@example.invalid>\nSubject: Undated\nContent-Type: text/plain; charset=UTF-8\n\nlarch and yew\n";
    let all = [
        // The best mail for the words, of another year.
        mail(
            "Alder boards",
            "Fri, 3 May 2019 10:00:00 +0200",
            "alder boards alder boards oiled",
        ),
        mail(
            "Delivery",
            "Wed, 12 Jun 2024 10:00:00 +0200",
            "the alder comes on Friday",
        ),
        mail("Invoice", "Thu, 20 Jun 2024 10:00:00 +0200", "boards paid"),
        mail(
            "Late",
            "Thu, 1 Oct 2026 23:30:00 +0200",
            "alder boards again",
        ),
        undated.to_owned(),
    ];
    let all: String = all.iter().map(|mail| format!("{from}{mail}\n")).collect();
    put(&root, "Box.mbox", &all, "2026-12-22");
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let index = SearchIndex::open(&home.index()).unwrap();
    let mut days = Days::default();
    days.fill(&index, || true).unwrap();
    let of = |question, a, b| mails(&index, &days, question, (a, b));

    let june = ("2024-06-01", "2024-06-30");
    let both = of("alder boards", june.0, june.1);
    assert!(
        !both.is_empty() && both.iter().all(|m| m.starts_with("2024-06")),
        "{both:?}"
    );
    assert_eq!(
        of("oiled", june.0, june.1),
        [""; 0],
        "only a mail of 2019 has it"
    );
    // In quotes: no mail of those days has the two side by side.
    assert_eq!(of("\"alder boards\"", june.0, june.1), [""; 0]);
    assert_eq!(
        of("\"alder boards\"", "2026-10-01", "2026-10-01"),
        ["2026-10-01 Late"]
    );
    // One side open, and the first and last day belong to it.
    assert_eq!(
        of("alder", "2019-05-03", "2019-05-03"),
        ["2019-05-03 Alder boards"]
    );
    // Nobody knows the day of this one, so it stays findable.
    assert_eq!(of("larch", june.0, june.1), ["- Undated"]);
    // Named itself, a mailbox is there between the days of its first and its last mail.
    let named = |a, b| {
        let mut request = Request::new("box");
        request.own = Some(Arc::new(days.times(&index, 3600).unwrap()));
        request.window_calendar = Some((Some(at(a)), Some(at(b) + 86_400)));
        let discovery = index.discovery();
        let names = discovery.recorded_names().unwrap();
        names.filtered(&request).unwrap().hits.len()
    };
    assert_eq!(
        (
            named("2024-06-20", "2024-06-20"),
            named("2027-01-01", "2027-12-31")
        ),
        (1, 0)
    );
}

/// What a person keeps in a Space is searched alone: these files, and of a mailbox the mails they kept.
#[test]
fn among_files_chosen_one_by_one_nothing_else_is_found_not_even_the_mail_beside() {
    let home = Home::new();
    let root = home.folder("Papers");
    let from = "From ada@example.invalid Tue Feb  3 10:00:00 2026\n";
    let day = "Wed, 12 Jun 2024 10:00:00 +0200";
    let all: String = [
        mail("Boards", day, "alder boards alder boards oiled"),
        mail("Delivery", day, "the alder comes on Friday"),
        mail("Invoice", day, "boards paid"),
    ]
    .iter()
    .map(|mail| format!("{from}{mail}\n"))
    .collect();
    put(&root, "Box.mbox", &all, "2026-12-22");
    put(&root, "Kept.txt", "an alder by the brook", "2026-12-20");
    put(&root, "Other.txt", "alder alder alder", "2026-12-20");
    put(
        &root,
        "Kept copy.txt",
        "an alder by the brook",
        "2026-12-20",
    );
    put(&root, "Alder.txt", "nothing", "2026-12-20");
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let index = SearchIndex::open(&home.index()).unwrap();
    let folder = index.index().folders[0].path.clone();
    let at = |path: &str, mail: Option<&String>| jsr_engine::ChosenFile {
        folder: folder.clone(),
        path: path.as_bytes().to_vec(),
        mail: mail.cloned(),
    };
    let request = |question: &str, only: Vec<jsr_engine::ChosenFile>| {
        let mut request = Request::new(question);
        request.only = Some(Arc::new(only));
        request
    };
    // The file of each row and the mails it is found by, and the prints of those.
    let found = |question: &str, only: Vec<jsr_engine::ChosenFile>| {
        let discovery = index.discovery();
        let mut session = SearchSession::default();
        let page = (discovery.typing(&request(question, only), &mut session, true)).unwrap();
        let mut rows = Vec::new();
        let mut prints = Vec::new();
        for (hit, group) in page.hits.iter().zip(&page.groups) {
            assert!(group.copies.is_empty(), "a copy elsewhere is no file of it");
            match hit {
                jsr_api::DiscoveryHit::Name(hit) => {
                    rows.push(String::from_utf8_lossy(&hit.path).into_owned());
                }
                jsr_api::DiscoveryHit::Reading(hit) => {
                    rows.push(hit.file.path.clone());
                    for source in hit.file.lines.iter().flat_map(|line| &line.sources) {
                        if let jsr_engine::Location::Mail { subject, print, .. } = &source.location
                        {
                            rows.push(format!("- {subject}"));
                            prints.push((subject.clone(), print.clone()));
                        }
                    }
                }
            }
        }
        rows.sort();
        rows.dedup();
        (rows, prints)
    };
    let print = |subject: &str, word: &str| {
        let (_, prints) = found(word, vec![at("Box.mbox", None)]);
        let mut of = prints.into_iter().filter(|(one, _)| one == subject);
        of.next().unwrap().1
    };
    let (delivery, invoice) = (print("Delivery", "friday"), print("Invoice", "paid"));
    let rows = |question, only| found(question, only).0;

    assert_eq!(rows("alder", vec![at("Kept.txt", None)]), ["Kept.txt"]);
    assert_eq!(rows("alder", Vec::new()), [""; 0], "a Space without files");
    let of_one = || vec![at("Box.mbox", Some(&delivery))];
    assert_eq!(rows("alder", of_one()), ["- Delivery", "Box.mbox"]);
    assert_eq!(rows("oiled", of_one()), [""; 0], "another mail has it");
    assert_eq!(rows("\"alder boards\"", of_one()), [""; 0]);
    let two = vec![
        at("Box.mbox", Some(&delivery)),
        at("Box.mbox", Some(&invoice)),
    ];
    assert_eq!(
        rows("alder paid", two.clone()),
        ["- Delivery", "- Invoice", "Box.mbox"]
    );
    // The whole mailbox was kept as well, in whatever order.
    for turn in 0..3 {
        let mut all = two.clone();
        all.insert(turn, at("Box.mbox", None));
        assert!(rows("oiled", all).contains(&"- Boards".to_owned()));
    }
    // A mail that is gone brings no other one, and a folder nobody chose no file.
    let gone = "0".repeat(64);
    assert_eq!(rows("alder", vec![at("Box.mbox", Some(&gone))]), [""; 0]);
    // Nor does its mailbox come by its name then; with a mail that is there it does.
    assert_eq!(rows("box", vec![at("Box.mbox", Some(&gone))]), [""; 0]);
    assert_eq!(rows("box", of_one()), ["Box.mbox"]);
    let mut elsewhere = at("Kept.txt", None);
    elsewhere.folder.push(b'x');
    assert_eq!(rows("alder", vec![elsewhere]), [""; 0]);
    // By names alone too.
    let discovery = index.discovery();
    let names = discovery.recorded_names().unwrap();
    let named = |only| {
        let request = request("alder", only);
        names.filtered(&request).unwrap().hits.len()
    };
    assert_eq!(
        (
            named(vec![at("Alder.txt", None)]),
            named(vec![at("Kept.txt", None)])
        ),
        (1, 0)
    );
}

#[test]
fn the_days_are_worked_out_once_and_a_damaged_file_of_them_costs_only_the_time() {
    let home = Home::new();
    let root = home.folder("Papers");
    put(
        &root,
        "Letter.txt",
        "Bonn, 6 June 2024\nalder",
        "2026-12-20",
    );
    put(&root, "Other.txt", "Bonn, 7 June 2024\nalder", "2026-12-20");
    home.ok(&["folders", "add", name(&root)]);
    home.ok(&["run", "--light"]);
    let index = SearchIndex::open(&home.index()).unwrap();
    let kept = home.root.join("days.bin");
    let mut days = Days::read(&kept);
    assert_eq!(days.fill(&index, || true).unwrap(), (2, true));
    std::fs::write(&kept, days.saved(&index).unwrap()).unwrap();
    let mut again = Days::read(&kept);
    assert_eq!(again.fill(&index, || true).unwrap(), (0, true));
    assert_eq!(
        again.times(&index, 0).unwrap(),
        days.times(&index, 0).unwrap()
    );
    // East and west of Greenwich the noon of that day is in that day.
    for hours in [-12, 0, 14] {
        let times = again.times(&index, hours * 3600).unwrap();
        for own in times.values() {
            let day = own.last.div_euclid(86_400_000_000_000);
            assert!([at("2024-06-06") / 86_400, at("2024-06-07") / 86_400].contains(&(day as i64)));
        }
    }
    let whole = fs::read(&kept).unwrap();
    for damaged in [&whole[..whole.len() - 1], b"something else".as_slice(), b""] {
        fs::write(&kept, damaged).unwrap();
        assert_eq!(Days::read(&kept).fill(&index, || true).unwrap(), (2, true));
    }
    // What is gone from the index goes from the file, too.
    fs::remove_file(root.join("Other.txt")).unwrap();
    home.ok(&["run", "--light"]);
    drop(index);
    let index = SearchIndex::open(&home.index()).unwrap();
    // It is let go of though no new file came, so that somebody knows to save it.
    assert!(days.forget(&index).unwrap() && !days.forget(&index).unwrap());
    std::fs::write(&kept, days.saved(&index).unwrap()).unwrap();
    assert!(fs::read(&kept).unwrap().len() < whole.len());
    assert_eq!(days.fill(&index, || true).unwrap(), (0, true));
}
