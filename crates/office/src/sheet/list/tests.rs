use super::*;

fn book(text: &str, near: Option<u32>) -> Sheet {
    let mut book = read(text, near, None);
    book.sheets.remove(0)
}
/// Row, column and words of every cell.
fn words(sheet: &Sheet) -> Vec<(u32, u32, &str)> {
    let cells = sheet
        .rows
        .iter()
        .flat_map(|r| r.cells.iter().map(|c| (r.number, c)));
    cells
        .map(|(row, c)| (row, c.column, c.words[0].0.as_str()))
        .collect()
}

#[test]
fn a_list_stands_as_the_file_has_it() {
    let text = "Name;Amount;Note\r\nBäcker;1,50;\"a;b \"\"c\"\"\"\r\n\r\n Zoo ; ;x\"y\nLast;007;\"two\r\nlines\"";
    let sheet = book(text, None);
    assert_eq!(
        words(&sheet),
        [
            (1, 1, "Name"),
            (1, 2, "Amount"),
            (1, 3, "Note"),
            (2, 1, "Bäcker"),
            (2, 2, "1,50"),
            (2, 3, "a;b \"c\""),
            (4, 1, " Zoo"),
            (4, 3, "x\"y"),
            (5, 1, "Last"),
            (5, 2, "007"),
            (5, 3, "two\nlines")
        ]
    );
    // The names of the columns stay in sight, and a value of two lines has two.
    assert_eq!((sheet.fixed, sheet.name.as_str()), ((1, 0), ""));
    let cell = |row: usize, at: usize| &sheet.rows[row].cells[at];
    assert_eq!(
        (cell(1, 1).sort, cell(3, 1).sort),
        (Sort::Number, Sort::Text)
    );
    assert_ne!(cell(3, 2).look, 0);
}

#[test]
fn a_named_separator_is_no_row_of_the_list() {
    let sheet = book("sep=|\r\na,b|c\n1|2", None);
    assert_eq!(
        words(&sheet),
        [(1, 1, "a,b"), (1, 2, "c"), (2, 1, "1"), (2, 2, "2")]
    );
}

#[test]
fn amounts_and_days_stand_at_the_right_and_names_do_not() {
    for yes in [
        "5",
        "-1.234,56",
        "12 %",
        "3.1e-05",
        "2024-02-28",
        "28.02.2024",
        "2024-02-28T10:11:12Z",
        "0.5",
    ] {
        assert!(counts(yes), "{yes}");
    }
    for no in [
        "",
        "a",
        "0123",
        "12345678901234567890",
        "5 kg",
        "1-2",
        "--5",
        "e5",
        "1.",
        "10:30 Uhr",
        "1.2.3.4",
    ] {
        assert!(!counts(no), "{no}");
    }
}

#[test]
fn a_column_is_as_wide_as_its_words_up_to_a_limit() {
    let long = "x".repeat(400);
    let sheet = book(&format!("id,name of a person,{long}\n1,2,3"), None);
    let sizes: Vec<_> = sheet
        .wide
        .iter()
        .map(|z| (z.first, z.size.unwrap_or(0)))
        .collect();
    assert!(
        matches!(sizes[..], [(2, a), (3, b)] if a > 100 && a < 160 && b > 300 && b < 400),
        "{sizes:?}"
    );
}

#[test]
fn a_quote_that_never_ends_takes_only_its_own_value() {
    let sheet = book(&format!("\"a,b\n{}", "c,d\n".repeat(QUOTED / 4 + 10)), None);
    assert_eq!(
        words(&sheet)[..3],
        [(1, 1, "\"a"), (1, 2, "b"), (2, 1, "c")]
    );
}

#[test]
fn a_long_list_shows_its_beginning_and_what_lies_around_the_found_row() {
    let text: String = std::iter::once("name,b,c,d\n".into())
        .chain((2..=300_000).map(|n| format!("row {n},1,2,3\n")))
        .collect();
    let sheet = book(&text, None);
    assert_eq!((sheet.rows.len(), sheet.gap), (MAX_CELLS / 4, None));
    let sheet = book(&text, Some(250_000));
    let (from, to) = sheet.gap.expect("rows left out");
    let at = |n: u32| sheet.rows.iter().any(|r| r.number == n);
    assert_eq!((from, to), (MAX_CELLS as u32 / 8 + 1, 250_000 - BEFORE - 1));
    assert!(
        at(1) && at(from - 1) && !at(from) && !at(to) && at(to + 1) && at(250_000) && at(300_000)
    );
    // One that lies in the part shown anyway leaves nothing out.
    assert_eq!(book(&text, Some(140_000)).gap, None);
}

#[test]
fn the_found_row_is_shown_even_when_those_before_it_are_very_long() {
    let row = format!("{}\n", "1,".repeat(1_000));
    let sheet = book(&row.repeat(3_000), Some(2_500));
    let cells: usize = sheet.rows.iter().map(|r| r.cells.len()).sum();
    assert!(sheet.rows.iter().any(|r| r.number == 2_500) && cells <= MAX_CELLS);
}

#[test]
fn a_list_that_takes_too_long_ends_with_what_it_has() {
    let book = read(&"a,b\n".repeat(100_000), None, Some(Instant::now()));
    assert!(book.cut && book.sheets[0].rows.len() < 1_000);
}

#[test]
fn a_value_longer_than_a_cell_can_be_is_cut_and_said_to_be() {
    let of = |n: usize| {
        let book = read(&"x".repeat(n), None, None);
        (book.sheets[0].rows[0].cells[0].words[0].0.len(), book.cut)
    };
    assert_eq!(of(MAX_WORDS), (MAX_WORDS, false));
    assert_eq!(of(MAX_WORDS + 1), (MAX_WORDS, true));
}

#[test]
fn a_file_cut_anywhere_still_gives_a_sheet() {
    let text = "sep=;\r\n\"ä;\"\"ö\";b\r\n1;\"x\ny\";;\r\r\n;;\"";
    for end in (0..=text.len()).filter(|n| text.is_char_boundary(*n)) {
        let told = crate::sheet::list(&text[..end], Some(2), None);
        assert_eq!(told.about["sheets"].as_array().map(Vec::len), Some(1));
    }
}
