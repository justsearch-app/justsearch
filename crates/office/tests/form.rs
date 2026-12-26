//! Web pages and Markdown notes as blocks: they look like documents, and nothing of a hostile
//! one but its words comes through. A block is written here as "shape: words", with emphasis
//! as <b>, <i>, <c>ode, <a>, <s>truck and <p>icture.
use jsr_office::Limits;
use jsr_office::form::{self, Form, Shape, Span};
use jsr_record::{Mark, MarkKind};
use std::time::{Duration, Instant};

fn words(spans: &[Span]) -> String {
    let mut out = String::new();
    for span in spans {
        let signs: String = "bicasp"
            .chars()
            .enumerate()
            .filter(|(i, _)| span.style & 1 << i != 0)
            .map(|(_, c)| c)
            .collect();
        if signs.is_empty() {
            out.push_str(&span.text);
        } else {
            out.push_str(&format!("<{signs}>{}</>", span.text));
        }
    }
    out
}
fn show(form: &Form) -> Vec<String> {
    form.blocks
        .iter()
        .map(|b| {
            let name = match &b.shape {
                Shape::Title => "title".into(),
                Shape::Heading(n) => format!("h{n}"),
                Shape::Paragraph => "p".into(),
                Shape::Item(None) => "-".into(),
                Shape::Item(Some(n)) => format!("{n}."),
                Shape::Code => "code".into(),
                Shape::Plain => "plain".into(),
                Shape::Rule => "rule".into(),
                Shape::Gap => "gap".into(),
                Shape::Hidden => "hidden".into(),
                Shape::Table { head, rows, .. } => {
                    let rows: Vec<_> = rows
                        .iter()
                        .map(|r| r.iter().map(|c| words(c)).collect::<Vec<_>>().join("|"))
                        .collect();
                    format!("table{}: {}", if *head { "+" } else { "" }, rows.join("/"))
                }
            };
            format!(
                "{}{}{name}: {}",
                ">".repeat(b.quote.into()),
                " ".repeat(b.level.into()),
                words(&b.spans)
            )
        })
        .collect()
}
fn web(text: &str) -> Vec<String> {
    show(&form::web(text, &Limits::default()))
}
fn note(text: &str) -> Vec<String> {
    show(&form::markdown(text, &Limits::default()))
}

#[test]
fn a_web_page_looks_like_a_document() {
    assert_eq!(
        web(
            "<html><head><title>Seite</title><style>p{color:red}</style></head><body>\n\
             <h1>Induktion</h1><p>Ein <b>fester</b>  <i>Leiter</i>,<br>neue Zeile &amp; <code>U</code>.\
             <p>Zweiter<ul><li>eins<li>zwei<ol start=1><li>innen</ol></ul>\
             <blockquote>Zitat</blockquote><pre>\n  a\n    b</pre><hr>Ende</body>"
        ),
        [
            "title: Seite",
            "h1: Induktion",
            "p: Ein <b>fester</> <i>Leiter</>,\nneue Zeile & <c>U</>.",
            "p: Zweiter",
            " -: eins",
            " -: zwei",
            "  1.: innen",
            ">p: Zitat",
            "code:   a\n    b",
            "rule: ",
            "p: Ende",
        ]
    );
}

#[test]
fn a_table_is_a_table_and_one_that_only_places_things_is_not() {
    assert_eq!(
        web("<table><tr><th>Jahr<th>Summe<tr><td>2023<td><b>12</b> €<br>netto</table>"),
        ["table+: <>".replace("<>", "Jahr|Summe/2023|<b>12</> €\nnetto") + ": "]
    );
    assert_eq!(
        web(
            "<table><tr><td>Oben<td><h2>Titel</h2><p>Text<table><tr><td>a<td>b</table><tr><td>Unten</table>"
        ),
        [
            "p: Oben",
            "h2: Titel",
            "p: Text",
            "table: a|b: ",
            "p: Unten"
        ]
    );
    // The sum stands under the prices, and a name for two rows moves nothing in the second.
    assert_eq!(
        web(
            "<table><tr><th>Artikel<th>Menge<th>Preis<tr><td rowspan=2>Bremse<td>1<td>9<tr><td>2<td>18\
             <tr><td colspan=2>Summe<td>27<tr><td>Ende<td colspan=x>a<td>b</table>"
        ),
        ["table+: Artikel|Menge|Preis/Bremse|1|9/|2|18/Summe||27/Ende|a|b: "]
    );
    assert_eq!(
        web(
            "<table><tr><td width=20><td>nur<tr><td colspan=2 rowspan=0>eine<tr><td>Spalte</table>"
        ),
        ["p: nur", "p: eine", "p: Spalte"]
    );
    assert_eq!(
        web("<table><tr><td>nur<tr><td>eine</table>"),
        ["p: nur", "p: eine"]
    );
}

#[test]
fn nothing_of_a_hostile_page_but_its_words_comes_through() {
    assert_eq!(
        web(
            "<base href=//x.test><meta http-equiv=refresh content='0;url=//x.test'>\
             <script>steal()</script><p onclick=steal() style='position:fixed' id=list class=primary>Text\
             <a href='javascript:steal()'>Link</a><img src=//x.test/p.png onerror=steal()>\
             <img src=file:///etc/passwd alt='Ein Bild'><svg onload=steal()><script>steal()</script></svg>\
             <iframe src=//x.test></iframe><template><p>nie</template>\
             &lt;script&gt;steal()&lt;/script&gt;"
        ),
        [
            "p: Text<a>Link</> <p>Ein Bild</>",
            "p: <script>steal()</script>"
        ]
    );
    let note = note(
        "<script>steal()</script>\n\n[Link](javascript:steal()) ![Bild](//x.test/p.png)\n\n<img src=x onerror=steal()>\n\nEnde",
    );
    assert_eq!(note, ["p: <a>Link</> <p>Bild</>", "p: Ende"]);
}

#[test]
fn a_note_leaves_out_scripts_within_its_lines_and_names_what_it_hides() {
    assert_eq!(
        note(
            "Vor <script>steal('<b>')</script>nach <STYLE>p{color:red}</style>ihm.\n\nEin <script>-Tag allein bleibt.\n\n\
              Preis <span hidden>geheim <span>tief</span> drin</span>12 €\n\n| a | b |\n|--|--|\n| 1 <i style='display:none'>weg</i>| 2 |"
        ),
        [
            "p: Vor nach ihm.",
            "p: Ein <script>-Tag allein bleibt.",
            "p: Preis 12 €",
            "hidden: geheim tief drin",
            "table+: a|b/1|2: ",
            "hidden: weg",
        ]
    );
}

#[test]
fn a_file_of_one_endless_line_comes_in_short_blocks() {
    let block = |b: &serde_json::Value| {
        let cells = b[1]["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|r| r.as_array().into_iter().flatten());
        let words = |cell: &serde_json::Value| {
            cell.as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| s[0].as_str())
                .collect::<String>()
        };
        cells.map(&words).collect::<String>() + &words(&b[4])
    };
    let words = "Spule und Kern, ".repeat(60_000);
    let json = "{\"spule\":12},".repeat(80_000);
    let sheet = "Wert,".repeat(30).trim_end_matches(',').to_owned()
        + "\n"
        + &(format!("{},", "lang ".repeat(4_000)).repeat(20) + "\n").repeat(30);
    for (name, form, whole) in [
        ("words", form::plain(&words, false, None), Some(&words)),
        ("json", form::plain(&json, true, None), Some(&json)),
        (
            "page",
            form::web(&format!("<p>{words}</p>"), &Limits::default()),
            None,
        ),
        ("sheet", form::separated(&sheet, None), None),
    ] {
        let (pieces, _) = form::pieces(form);
        let blocks: Vec<String> = pieces
            .iter()
            .flat_map(|p| p.as_array().into_iter().flatten())
            .map(block)
            .collect();
        let most = blocks.iter().map(|b| b.chars().count()).max().unwrap_or(0);
        assert!(
            blocks.len() > 8 && most <= 21_000,
            "{name}: {} blocks, {most}",
            blocks.len()
        );
        if let Some(whole) = whole {
            assert!(most <= 4_000, "{name}: {most}");
            assert_eq!(&blocks.concat(), whole, "{name}: nothing is lost");
            assert!(
                blocks[0].ends_with(|c: char| !c.is_alphanumeric()),
                "{name}: no word is broken"
            );
        }
    }
    // Each part but the last says that its line goes on.
    let on = |form: Form| -> Vec<bool> {
        let blocks = form::pieces(form).0;
        let blocks = blocks
            .iter()
            .flat_map(|p| p.as_array().into_iter().flatten());
        blocks
            .map(|b| {
                b[4].as_array()
                    .and_then(|s| s.last()?[1].as_u64())
                    .unwrap_or(0)
                    == 64
            })
            .collect()
    };
    let short = "{\"spule\":\"und Kern\"},".repeat(400);
    assert_eq!(on(form::plain(&short, true, None)), [true, true, false]);
    // Whole lines need no such sign.
    let lines = (short[..2_999].to_owned() + "\n").repeat(3);
    assert_eq!(on(form::plain(&lines, true, None)), [false, false, false]);
}

#[test]
fn signs_of_a_font_only_the_page_had_are_left_out() {
    let page = "<p>Like <i>\u{f004}</i> it</p><p><i>\u{e001}</i></p><p>Next</p>";
    assert_eq!(web(page), ["p: Like it", "p: Next"]);
}
#[test]
fn words_a_page_hides_are_kept_apart_from_what_it_shows() {
    assert_eq!(
        web(
            "<p>Preis <span style='color:red; DISPLAY : none !important'>geheim <b>drin</b></span>12 €</p>\
             <div hidden>versteckt<div>tief</div>noch</div><p hidden>offen<p>Danach</p>"
        ),
        [
            "p: Preis 12 €",
            "hidden: geheim drin",
            "hidden: versteckt\ntief\nnoch\noffen",
            "p: Danach",
        ]
    );
}

#[test]
fn a_note_looks_like_a_document() {
    assert_eq!(
        note(
            "---\ntags: physik\n---\n# Induktion #\nEin **fester** und *schräger* Leiter mit `U = 1`,\n\
              eine Zeile weiter  \nneu. snake_case_name, 2 * 3 * 4, \\*so\\*, ~~weg~~\n\nUnter\n---\n\
              - eins\n- [x] zwei\n  weiter\n    1. innen\n\n  Absatz\n\n> Zitat\nnoch\n\n\
              ```rust\nfn a() {\n    b\n```\n***\n    code\n\nEnde &amp; aus"
        ),
        [
            "code: tags: physik",
            "h1: Induktion",
            "p: Ein <b>fester</> und <i>schräger</> Leiter mit <c>U = 1</>, eine Zeile weiter\nneu. snake_case_name, 2 * 3 * 4, *so*, <s>weg</>",
            "h2: Unter",
            " -: eins",
            " -: ☑ zwei weiter",
            "  1.: innen",
            " p: Absatz",
            ">p: Zitat noch",
            "code: fn a() {\n    b",
            "rule: ",
            "code: code",
            "p: Ende & aus",
        ]
    );
}

#[test]
fn links_tables_and_pictures_of_a_note_show_their_words() {
    assert_eq!(
        note(
            "Siehe [die **Regel**](http://x.test/a_(b)) und [[Notiz|dort]], [hier][1] oder <http://y.test>.\n\
              Kein [Link] und a < b.\n\n![](bilder/Spule%20A.png) ![[skizze.png]]\n\n[1]: http://z.test/geheim\n\n\
              | Jahr | Wert |\n|---|:-:|\n| 2023 | `a|b` |\n| 2024 | **3** |\nDanach"
        ),
        [
            "p: Siehe <a>die </><ba>Regel</> und <a>dort</>, <a>hier</> oder <a>http://y.test</>. Kein [Link] und a < b.",
            "p: <p>Spule%20A.png</> <p>skizze.png</>",
            "hidden: [1]: http://z.test/geheim",
            "table+: Jahr|Wert/2023|<c>a|b</>/2024|<b>3</>: ",
            "p: Danach",
        ]
    );
}

/// The time this thread has worked, whatever else keeps the computer busy.
fn worked() -> Duration {
    let told = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    let nanos = told.split(' ').next().and_then(|n| n.parse().ok());
    static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    nanos.map_or_else(|| START.elapsed(), Duration::from_nanos)
}

#[test]
fn a_huge_or_broken_file_ends_at_a_limit_in_even_time() {
    let limits = Limits::default();
    let deep = |tag: &str| tag.repeat(100_000) + "Mitte";
    let long = [
        deep("<div>"),
        deep("<ul><li>"),
        deep("<table><tr><td>"),
        deep("<blockquote>"),
        deep("<b><i>"),
        deep("<p hidden>"),
        "<td>x".repeat(300_000),
        "a<br>".repeat(400_000),
        "ö".repeat(5_000_000),
    ];
    let marks = [
        "[", "]", "![", "](", "[]", "*", "_a", "**a ", "`", "``a`", "<", "<a", "&", "> ", "- ",
        "|", "[a](", "[[", "~~", "\\", "#", "1. ",
    ];
    let start = worked();
    for text in &long {
        let form = form::web(text, &limits);
        assert!(form.blocks.len() <= form::MAX_BLOCKS);
        let size: usize = form
            .blocks
            .iter()
            .flat_map(|b| &b.spans)
            .map(|s| s.text.chars().count())
            .sum();
        assert!(size <= form::MAX_CHARS);
    }
    assert!(form::web(&long[8], &limits).cut);
    for mark in marks {
        for text in [
            mark.repeat(100_000),
            (mark.to_owned() + "\n").repeat(30_000),
        ] {
            let one = worked();
            form::markdown(&text, &limits);
            let took = worked() - one;
            assert!(took < Duration::from_secs(8), "{mark:?} took {took:?}");
        }
    }
    let took = worked() - start;
    assert!(took < Duration::from_secs(60), "{took:?}");
}

#[test]
fn plain_lines_stay_as_they_are() {
    let text = (1..=250)
        .map(|n| format!("  Zeile {n}\r\n"))
        .collect::<String>();
    let form = form::plain(&text, false, None);
    assert_eq!(form.blocks.len(), 3);
    assert!(
        form.blocks[0].spans[0]
            .text
            .starts_with("  Zeile 1\n  Zeile 2\n")
    );
    assert!(form.blocks[2].spans[0].text.ends_with("  Zeile 250") && !form.cut);
    assert!(form::plain(&"x".repeat(form::MAX_CHARS + 1), true, None).cut);
}

fn saved(kind: &str, text: &str, marks: Vec<(usize, MarkKind)>) -> Vec<String> {
    let marks: Vec<_> = marks
        .into_iter()
        .map(|(offset, kind)| Mark { offset, kind })
        .collect();
    show(&form::saved(kind, text, &marks, &[]))
}

#[test]
fn a_letter_a_mail_and_slides_come_back_from_what_the_index_holds() {
    assert_eq!(
        saved(
            "docx",
            "Boiler service\n\nBoiler service\n\nThe valve\nweeps.\n\nPart\tPrice\nValve\t165\n\nOne\tgap\n",
            vec![(16, MarkKind::Heading(1))],
        ),
        [
            "title: Boiler service",
            "h1: Boiler service",
            "p: The valve\nweeps.",
            "table+: Part|Price/Valve|165: ",
            "p: One\u{2003}gap",
        ]
    );
    assert_eq!(
        saved(
            "mail",
            "Quote\nFrom: Gareth\nHello\n> as I wrote\n>> and you\nBye\n",
            vec![]
        ),
        [
            "h2: Quote",
            "p: From: Gareth",
            "p: Hello",
            ">p: as I wrote",
            ">>p: and you",
            "p: Bye"
        ]
    );
    assert_eq!(
        saved(
            "pptx",
            "Hello\nThe end\n",
            vec![(0, MarkKind::Page(1)), (6, MarkKind::Page(2))]
        ),
        ["h6: Slide 1", "p: Hello", "h6: Slide 2", "p: The end"]
    );
}

/// Where to listen, as a player shows it; a short note needs no time beside its only words.
#[test]
fn the_words_of_a_long_recording_stand_below_their_minute() {
    let said = |marks| saved("sound", "Hello\n\nThe end\n", marks);
    assert_eq!(
        said(vec![(0, MarkKind::Page(1)), (7, MarkKind::Page(66))]),
        ["h6: 0:00", "p: Hello", "h6: 1:05:00", "p: The end"]
    );
    assert_eq!(
        said(vec![(0, MarkKind::Page(1))]),
        ["p: Hello", "p: The end"]
    );
}

#[test]
fn exported_lists_are_tables_whatever_stands_between_their_values() {
    let table = "table+: Name|Town, street/Ann \"A.\"|Leeds\nmain road/Bo|: ";
    for sign in [',', ';', '\t', '|'] {
        let text =
            "Name#\"Town, street\"\r\n\"Ann \"\"A.\"\"\"#\"Leeds\nmain road\"\r\n\r\nBo#\r\n";
        let text = text.replace('#', &sign.to_string());
        assert_eq!(show(&form::separated(&text, None)), [table], "{sign:?}");
    }
    assert!(form::separated("", None).blocks.is_empty());
}

#[test]
fn a_long_table_comes_in_parts_that_agree_on_their_columns() {
    let text: String = (0..120)
        .map(|n| format!("{n},{}\n", "x".repeat(n)))
        .collect();
    let form = form::separated(&text, None);
    let parts: Vec<_> = form
        .blocks
        .iter()
        .filter_map(|b| match &b.shape {
            Shape::Table { rows, wide, .. } => Some((rows.len(), wide.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(parts.iter().map(|p| p.0).collect::<Vec<_>>(), [50, 50, 20]);
    assert!(parts.iter().all(|p| p.1 == [4, 40]), "{parts:?}");
}

/// The blocks of a form as text, and the first and last line of each stretch without a gap.
fn stretches(form: &form::Form) -> Vec<(String, String)> {
    let (mut all, mut now) = (Vec::new(), Vec::new());
    for b in &form.blocks {
        let words = |cell: &form::Cell| cell.iter().map(|s| s.text.as_str()).collect::<String>();
        match &b.shape {
            Shape::Gap => all.extend([std::mem::take(&mut now), vec![words(&b.spans)]]),
            Shape::Table { rows, .. } => now.extend(rows.iter().map(|r| words(&r[0]))),
            _ => now.extend(words(&b.spans).split('\n').map(str::to_owned)),
        }
    }
    all.push(now);
    let ends = |s: Vec<String>| Some((s.first()?.clone(), s.last()?.clone()));
    all.into_iter().filter_map(ends).collect()
}

#[test]
fn a_list_too_wide_for_a_table_is_shown_whole_as_its_lines() {
    let told = |columns: usize| -> String {
        let row = |r: usize| (1..=columns).map(move |c| format!("v{r}x{c}"));
        let rows: Vec<String> = (0..40)
            .map(|r| row(r).collect::<Vec<_>>().join(";"))
            .collect();
        let form = form::separated(&rows.join("\n"), Some(30));
        let (pieces, _) = form::pieces(form);
        pieces.iter().map(ToString::to_string).collect()
    };
    let wide = told(300);
    assert!(wide.contains("v30x250;v30x251") && wide.contains("v39x300"));
    let table = told(64);
    assert!(table.contains("\"v30x64\"") && !table.contains(';'));
}

#[test]
fn a_long_list_shows_its_beginning_and_the_rows_around_the_match() {
    let rows = |n: usize| -> String {
        let rows = (1..n).map(|i| format!("r{i},a{i},b{i},c{i}\n"));
        ["Name,A,B,C\n".to_owned()]
            .into_iter()
            .chain(rows)
            .collect()
    };
    let whole = form::separated(&rows(20_000), Some(15_000));
    assert!(!whole.cut);
    assert_eq!(stretches(&whole), [("Name".into(), "r19999".into())]);
    let long = rows(200_000);
    let begins = form::separated(&long, None);
    assert!(begins.cut && begins.blocks.len() > 200);
    assert!(!form::pieces(begins).0.is_empty());
    let around = form::separated(&long, Some(150_000));
    let all = stretches(&around);
    assert_eq!(all.len(), 3, "{all:?}");
    assert_eq!(all[0].0, "Name");
    let last: usize = all[0].1[1..].parse().unwrap();
    assert!(last > 5_000);
    assert_eq!(
        all[1].0,
        format!("Rows {} to 149799 are not shown.", last + 2)
    );
    assert_eq!(
        all[2].0, "Name",
        "the names of the columns stand above both"
    );
    assert!(all[2].1[1..].parse::<usize>().unwrap() > 155_000);
    let (pieces, _) = form::pieces(around);
    assert!(pieces.len() <= 40);
    let told = pieces.iter().map(ToString::to_string).collect::<String>();
    assert!(
        told.contains("\"r149799\"")
            && told.contains("\"r155000\"")
            && !told.contains("\"r100000\"")
    );
}

#[test]
fn a_long_text_shows_its_beginning_and_the_lines_around_the_match() {
    let long: String = (1..=300_000)
        .map(|i| format!("line {i} of a log\n"))
        .collect();
    let short = form::plain(&long[..2_000_000], false, Some(80_000));
    assert!(!short.cut && short.blocks.iter().all(|b| b.shape != Shape::Gap));
    let all = stretches(&form::plain(&long, true, Some(250_000)));
    assert_eq!(all.len(), 3, "{all:?}");
    let n = |s: &str| s.split(' ').nth(1).unwrap().parse::<usize>().unwrap();
    assert_eq!(n(&all[0].0), 1);
    assert_eq!(
        all[1].0,
        format!("Lines {} to 249799 are not shown.", n(&all[0].1) + 1)
    );
    assert_eq!(n(&all[2].0), 249_800);
    assert!(n(&all[2].1) > 260_000);
    // A place in the beginning, or none, shows the beginning as far as it goes.
    for near in [None, Some(100), Some(900_000)] {
        let form = form::plain(&long, true, near);
        assert!(form.cut && stretches(&form).len() == 1, "{near:?}");
    }
}

#[test]
fn what_a_document_hides_stands_apart_and_named() {
    let text = "The price is fair\nName\tPrice\tCost\nLamp\t20\t11\nAll of this is hidden\n";
    let at = |words: &str| {
        let from = text.find(words).unwrap_or_default();
        from..from + words.len()
    };
    let hidden = [
        at("is fair"),
        at("Cost"),
        at("11"),
        at("All of this is hidden"),
    ];
    assert_eq!(
        show(&form::saved("docx", text, &[], &hidden)),
        [
            "p: The price",
            "table: Name|Price|/Lamp|20|: ",
            "hidden: is fair",
            "hidden: Cost",
            "hidden: 11",
            "hidden: All of this is hidden",
        ]
    );
}
