//! What a card says of its file: the title inside it, its first sentences, or the first rows
//! of a table. Taken from the text the index holds at each look, never kept anywhere.
use serde::Serialize;

/// As much as a card pulled high can hold.
const SAYS: usize = 1500;
const HEAD: usize = 110;
/// Of a program: so many lines, each so long.
const LINES: usize = 60;
const LINE: usize = 120;
const ROWS: usize = 12;
const CELLS: usize = 8;
const CELL: usize = 48;
/// So much of a long text is enough to find its first sentences.
const NEAR: usize = 24 * 1024;

/// Endings of what hangs on a mail; a line that ends in "example.com" is none.
const HANGING: [&str; 30] = [
    "pdf", "doc", "docx", "odt", "rtf", "txt", "md", "xls", "xlsx", "ods", "csv", "ppt", "pptx",
    "odp", "jpg", "jpeg", "png", "gif", "heic", "webp", "tif", "tiff", "svg", "htm", "html", "zip",
    "eml", "ics", "vcf", "mp3",
];

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(super) struct About {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub head: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub says: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Vec<String>>,
    /// A mail saved as a file is called as every mail is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mail: Option<Letter>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(super) struct Letter {
    pub subject: String,
    pub from: String,
    pub date: Option<String>,
}

/// The two lines a saved mail begins with, as its reader writes them, and what it says itself.
fn letter(text: &str) -> Option<(Letter, &str)> {
    let first = |text| str::split_once(text, '\n').unwrap_or((text, ""));
    let (mut line, mut rest) = first(text.trim_start_matches('\n'));
    let mut subject = String::new();
    if !line.starts_with("From: ") && !line.starts_with("Date: ") {
        subject = plain(line);
        (line, rest) = first(rest.trim_start_matches('\n'));
    }
    let (from, date) = match line.strip_prefix("Date: ") {
        Some(day) => ("", Some(day)),
        None => match line.strip_prefix("From: ")?.rsplit_once(" · ") {
            Some((from, day)) => (from, Some(day)),
            None => (&line["From: ".len()..], None),
        },
    };
    let (from, date) = (from.to_owned(), date.map(str::to_owned));
    let mail = Letter {
        subject,
        from,
        date,
    };
    Some((mail, rest))
}

fn table(kind: &str) -> bool {
    matches!(kind, "xlsx" | "xls" | "ods" | "csv" | "tsv")
}

/// Written by hand from beginning to end: a card shows it as it goes on, lists and all.
fn note(kind: &str) -> bool {
    matches!(kind, "text" | "plain-note")
}

/// A program as it stands, from its first line on.
fn program(text: &str) -> String {
    let line = |line: &str| {
        let line = line.trim_end().replace('\t', "    ");
        let clean = line.chars().filter(|c| !c.is_control());
        clean.take(LINE).collect::<String>()
    };
    let lines = text.lines().skip_while(|line| line.trim().is_empty());
    let lines: Vec<_> = lines.take(LINES).map(line).collect();
    lines.join("\n").trim_end().to_owned()
}

/// What a mail says itself: not what it quotes, and nothing of the files that hang on it, whose
/// names stand below it with their words.
fn written(text: &str) -> String {
    let file = |line: &str| {
        let end = line.trim_end().rsplit_once('.').map(|(_, end)| end);
        end.is_some_and(|end| HANGING.contains(&end.to_lowercase().as_str()))
    };
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines() {
        let quoted = line.trim_start().starts_with('>');
        if lines.last().is_none_or(|last| last.is_empty()) && !quoted && file(line) {
            break;
        }
        // "On 3 May Anna wrote:"
        let said = |last: &&str| last.ends_with(':') && last.chars().any(char::is_numeric);
        if quoted && lines.last().is_some_and(said) {
            lines.pop();
        }
        if !quoted {
            lines.push(line);
        }
    }
    lines.join("\n")
}

pub(super) fn about(name: &[u8], kind: &str, text: &str) -> About {
    if kind == "mail"
        && !jsr_engine::plant("shelf-saved-mail-as-a-file")
        && let Some((mail, own)) = letter(text)
    {
        let subject = format!("{}.", mail.subject.replace(['/', '\\'], " "));
        return About {
            mail: Some(mail),
            ..about(subject.as_bytes(), "mbox", own)
        };
    }
    let own;
    let mut text = &text[..text.floor_char_boundary(NEAR)];
    if matches!(kind, "mbox" | "pst") && !jsr_engine::plant("shelf-mail-says-what-it-quotes") {
        own = written(text);
        text = &own;
    }
    if table(kind) {
        let rows = rows(text);
        if !rows.is_empty() {
            return About {
                rows,
                ..About::default()
            };
        }
    }
    if kind == "code" && !jsr_engine::plant("shelf-code-as-running-text") {
        return About {
            says: program(text),
            ..About::default()
        };
    }
    let name = String::from_utf8_lossy(name);
    let ending = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
    let marked = ending.is_some_and(|end| end == "md" || end == "markdown");
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = name.rsplit_once('.').map_or(name, |(name, _)| name);
    let (called, name) = (words(name), letters(name));
    // Neither the name again, nor a line that is little else: "Bill 2025-01" and "Bill January 2025".
    let own = |line: &str| {
        let (short, words) = (letters(line), words(line));
        let again = words.iter().filter(|word| called.contains(word)).count();
        let mostly = words.len() > 1 && again * 3 >= words.len() * 2;
        !short.is_empty()
            && !name.contains(&short)
            && (!mostly || jsr_engine::plant("shelf-card-says-its-name-again"))
    };
    let mut head = None;
    let (mut says, mut lines) = (String::new(), Vec::new());
    for mut part in parts(text, marked) {
        // Its title can run into the text below it.
        let below = part.get(1).and_then(|line| line.chars().next());
        if head.is_none()
            && says.is_empty()
            && !own(&part[0])
            && !part[0].ends_with(['.', ','])
            && below.is_some_and(|first| !first.is_lowercase())
        {
            part.remove(0);
        }
        let whole = part.join(" ");
        if head.is_none() && own(&whole) {
            // All of it or none: its first line alone can end in the middle of a name.
            let first = match jsr_engine::plant("shelf-title-cut-at-its-line") {
                true => &part[0],
                false => &whole,
            };
            // In a note a line break is one: the lines below a title are none of it.
            let title = first.chars().count() <= HEAD
                && (part.len() == 1 || !note(kind))
                && !first.ends_with(['.', ':', ';', ','])
                && first.chars().any(char::is_alphabetic)
                && !sentences(&whole);
            head = Some(if title { first.clone() } else { String::new() });
            if title && note(kind) {
                continue;
            }
        }
        let runs = sentences(&whole);
        if note(kind) && !jsr_engine::plant("shelf-note-without-its-lists") {
            let own: Vec<_> = part.into_iter().filter(|line| own(line)).collect();
            if !says.is_empty() && !own.is_empty() {
                says.push('\n');
            }
            says.push_str(&if runs { whole } else { own.join("\n") });
            if says.chars().count() >= SAYS {
                break;
            }
            continue;
        }
        if runs {
            if !says.is_empty() {
                says.push(' ');
            }
            says.push_str(&whole);
        }
        if says.chars().count() >= SAYS {
            break;
        }
        if lines.len() < 9 {
            let title = head.as_deref().map(letters).unwrap_or_default();
            lines.extend(part.into_iter().filter(|line| {
                own(line) && letters(line) != title && line.chars().any(char::is_alphanumeric)
            }));
        }
    }
    if says.is_empty() || jsr_engine::plant("shelf-card-says-the-first-lines") {
        lines.truncate(9);
        says = lines.join("\n");
    }
    About {
        head: head.unwrap_or_default(),
        says: cut(&says, SAYS),
        ..About::default()
    }
}

/// What stands together: a paragraph, whose lines a page may have broken anywhere.
fn parts(text: &str, marked: bool) -> Vec<Vec<String>> {
    let mut parts = vec![Vec::new()];
    for line in text.lines() {
        let heading = line.starts_with('#');
        let mut line = plain(line);
        if marked && !jsr_engine::plant("shelf-note-with-its-signs") {
            line = unmarked(&line);
        }
        if line.is_empty() || heading {
            parts.push(Vec::new());
        }
        if let Some(part) = parts.last_mut().filter(|_| !line.is_empty()) {
            part.push(line);
        }
        if heading {
            parts.push(Vec::new());
        }
    }
    parts.retain(|part| !part.is_empty());
    parts
}

/// Without the signs that only say how a line is to look.
fn plain(line: &str) -> String {
    let mut line = line.trim().trim_start_matches(['#', '>']).trim_start();
    for sign in ["- [x] ", "- [ ] ", "- ", "* ", "• "] {
        line = line.strip_prefix(sign).unwrap_or(line);
    }
    let rule = |c: char| matches!(c, '-' | '=' | '_' | '|' | ':' | '*' | ' ');
    if line.chars().all(rule) {
        return String::new();
    }
    let line = line.replace("**", "").replace("__", "").replace('`', "");
    let clean = line.chars().filter(|c| !c.is_control() || *c == '\t');
    let line: String = clean.collect();
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a Markdown line says: a link by its words, a row of a table by its cells, and without the
/// single signs around a word.
fn unmarked(line: &str) -> String {
    let (mut text, mut rest) = (String::new(), line);
    while let Some(open) = rest.find('[') {
        let link = rest[open + 1..].split_once("](").filter(|(words, _)| {
            // The nearest bracket that opens one.
            !words.contains(['[', ']'])
        });
        let end = link.and_then(|(words, to)| Some((words, to.split_once(')')?.1)));
        let Some((words, after)) = end else {
            text.push_str(&rest[..=open]);
            rest = &rest[open + 1..];
            continue;
        };
        text.push_str(rest[..open].trim_end_matches('!'));
        text.push_str(words);
        rest = after;
    }
    text.push_str(rest);
    if let Some(row) = text.strip_prefix('|').and_then(|t| t.strip_suffix('|')) {
        let cells = row.split('|').map(str::trim);
        let cells: Vec<_> = cells.filter(|cell| !cell.is_empty()).collect();
        text = cells.join(" · ");
    }
    for sign in ['*', '_'] {
        let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let (mut open, mut pairs) = (None, Vec::new());
        for (at, _) in text.match_indices(sign) {
            let before = word(text[..at].chars().next_back());
            match (before, word(text[at + 1..].chars().next()), open) {
                (false, true, _) => open = Some(at),
                (true, false, Some(from)) => {
                    pairs.extend([from, at]);
                    open = None;
                }
                _ => {}
            }
        }
        for at in pairs.into_iter().rev() {
            text.remove(at);
        }
    }
    text
}

/// Running text, unlike an address, a menu, a list of names or what a scan was misread as.
fn sentences(part: &str) -> bool {
    let words: Vec<_> = part
        .split_whitespace()
        .filter(|word| word.chars().next().is_some_and(char::is_alphabetic))
        .collect();
    let cased = |word: &&&str| word.chars().any(|c| c.is_lowercase() || c.is_uppercase());
    let all = part.split_whitespace().count();
    let with_case = words.iter().filter(cased).count();
    if with_case * 2 < words.len() || words.is_empty() {
        // A script without small letters, often without spaces.
        return part.chars().count() >= 24 && part.chars().any(char::is_alphabetic);
    }
    let small = words
        .iter()
        .filter(|word| word.chars().next().is_some_and(char::is_lowercase));
    let long = words.iter().filter(|word| word.chars().count() > 1).count();
    words.len() >= 6
        && small.count() * 2 >= words.len()
        && words.len() * 10 >= all * 7
        && long * 10 >= words.len() * 7
        && part.contains(['.', '!', '?'])
}

fn rows(text: &str) -> Vec<Vec<String>> {
    let lines = text.lines().skip_while(|line| !line.contains('\t'));
    let mut rows: Vec<Vec<String>> = lines
        .take_while(|line| line.contains('\t'))
        .take(ROWS)
        .map(|line| {
            let cells = line.split('\t').take(CELLS);
            cells.map(|cell| cut(&plain(cell), CELL)).collect()
        })
        .collect();
    // Columns that are empty in every row shown.
    let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
    for at in (0..wide).rev() {
        if rows
            .iter()
            .all(|row| row.get(at).is_none_or(String::is_empty))
        {
            for row in &mut rows {
                if at < row.len() {
                    row.remove(at);
                }
            }
        }
    }
    rows.retain(|row| !row.is_empty());
    rows
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn letters(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let short: String = text.chars().take(most).collect();
    let end = short.rfind(' ').filter(|at| *at * 2 > short.len());
    format!("{} …", short[..end.unwrap_or(short.len())].trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_says_the_title_and_the_first_sentences_of_its_file() {
        let paper = "Proceedings of the 58th Meeting, pages 2664–2680\nJuly 5 - 10, 2020. c\n\
            ©2020 Association for Linguistics\n\n2664\n\nInteractive Questions\n\nLili Yu1, Howard Chen1\n\
            1ASAPP Inc., New York, USA\n\nAbstract\n\nWe study the potential for interaction in\n\
            natural language and show that it helps\npeople a great deal.\n";
        let said = about(b"Papers/2020.acl-main.237.pdf", "pdf", paper);
        assert!(
            said.says
                .starts_with("We study the potential for interaction in natural")
        );
        let titled = about(
            b"a/x1.docx",
            "docx",
            "Lost card\n\n# Lost card\n\nDear Society,\n\nI reported my debit card lost on 2 February. A new one has not arrived.\n\nRuth",
        );
        assert_eq!(titled.head, "Lost card");
        assert_eq!(
            titled.says,
            "I reported my debit card lost on 2 February. A new one has not arrived."
        );
        let same = about(b"a/Lost card.docx", "docx", "Lost card\n\nRuth Hale");
        assert_eq!(same.head, "Ruth Hale", "not what the file is called anyway");
        // Whole or not at all: the first of its lines ends in the middle of a name.
        let sheet = "Institut für\nPraktische Informatik\n\nÜbung 7";
        let said = about(b"a/x.pdf", "pdf", sheet);
        assert_eq!(said.head, "Institut für Praktische Informatik");
        let long = format!("{sheet}, {}", "Blatt ".repeat(20)).replace("\n\n", "\n");
        assert_eq!(about(b"a/x.pdf", "pdf", &long).head, "");
        // No sentence at all: the first lines, as they stand.
        let list = about(
            b"a/Dal.txt",
            "text",
            "Dal\n\nFor two\n- [ ] Red lentils\n- cumin\n---\n",
        );
        assert_eq!(
            (list.head.as_str(), list.says.as_str()),
            ("", "For two\nRed lentils\ncumin")
        );
        let han =
            "東京都は日本の首都であり、世界でも最大級の都市のひとつである。人口は約千四百万人。";
        assert_eq!(about(b"a/x.txt", "text", han).says, han);
        assert_eq!(about(b"a/x.txt", "text", ""), About::default());
        let long = "word is here and there. ".repeat(4000);
        let said = about(b"a/x.txt", "text", &long).says;
        assert!(said.chars().count() <= SAYS + 2 && said.ends_with('…'));
    }

    #[test]
    fn a_note_is_shown_as_it_goes_on_and_a_program_line_by_line() {
        let note = "# House\n\n- Paint for the hall\n- Ask Ruth\n\nThe man comes on Friday to look at the boiler.\n\n- Keys";
        let said = about(b"a/x.md", "text", note);
        assert_eq!(
            (&*said.head, &*said.says),
            (
                "House",
                "Paint for the hall\nAsk Ruth\nThe man comes on Friday to look at the boiler.\nKeys"
            )
        );
        let signs = "# A\n\n*November* is my_own_name, 2 * 3, 5* here\n| Offer | Price |\n|---|---|\n| Blue [door](https://x.example/a) | 40 |\n![the hall](a.png) [ ] [x";
        assert_eq!(
            about(b"a/x.md", "text", signs).says,
            "November is my_own_name, 2 * 3, 5* here\nOffer · Price\nBlue door · 40\nthe hall [ ] [x"
        );
        let code = "\n#!/bin/sh\n\nif true; then\n\techo a  b\nfi\n";
        let said = about(b"a/x.sh", "code", code);
        assert_eq!(
            (&*said.head, &*said.says),
            ("", "#!/bin/sh\n\nif true; then\n    echo a  b\nfi")
        );
        let long = "x = 1  # and so on\n".repeat(900);
        assert_eq!(about(b"a/x.py", "code", &long).says.lines().count(), LINES);
    }

    #[test]
    fn a_card_never_says_its_name_again() {
        let bill = "Broadband bill February 2025\nHome office share for your tax return 2025.\nAmount due £62.10.";
        let said = about(b"a/Broadband bill 2025-02.pdf", "pdf", bill);
        let own = "Home office share for your tax return 2025. Amount due £62.10.";
        assert_eq!((&*said.head, &*said.says), ("", own));
        // A title that says more stays, and so does a sentence that begins with the name.
        let more = about(
            b"a/Invoice 2025.pdf",
            "pdf",
            "Invoice 114 Miller and Sons\n\nDue",
        );
        assert_eq!(more.head, "Invoice 114 Miller and Sons");
        let run = "Broadband bill for\nour home has risen by ten pounds, and I can not say why.";
        let said = about(b"a/Broadband bill for.txt", "text", run).says;
        assert!(said.starts_with("Broadband bill for our home"));
    }

    #[test]
    fn a_saved_mail_is_told_as_a_mail() {
        let text = "Your e-ticket\nFrom: Rail Bookings <tickets@rail.example> · 2025-02-10\nCoach C seat 21.\nTotal £86.40";
        let said = about(b"a/ticket 1.eml", "mail", text);
        let mail = |subject: &str, from: &str, date: Option<&str>| {
            Some(Letter {
                subject: subject.into(),
                from: from.into(),
                date: date.map(Into::into),
            })
        };
        let rail = "Rail Bookings <tickets@rail.example>";
        assert_eq!(said.mail, mail("Your e-ticket", rail, Some("2025-02-10")));
        assert_eq!(said.says, "Coach C seat 21.\nTotal £86.40");
        let answer = "Re: Rent\nFrom: a@b.example\n\nSee example.com\n\nYes.\n\nOn 3 May Anna wrote:\n> Is it paid?\n\nGrace\n\nBill 3.PDF\n\nTotal 80";
        let said = about(b"a/x.eml", "mail", answer).says;
        assert_eq!(
            said, "Yes.\nGrace",
            "nothing it quotes, nothing that hangs on it"
        );
        let bare = |text| about(b"a/x.eml", "mail", text).mail;
        assert_eq!(
            bare("From: a@b.example\n\nHi"),
            mail("", "a@b.example", None)
        );
        assert_eq!(bare("Date: 2025-02-10"), mail("", "", Some("2025-02-10")));
        assert_eq!(bare("Only words"), None);
        assert_eq!(about(b"a/x.txt", "text", text).mail, None);
    }

    #[test]
    fn a_table_shows_its_first_rows_without_empty_columns() {
        let said = about(
            b"a/Accounts.xlsx",
            "xlsx",
            "0366\nMonth\tSales\t\tVAT\nJan\t7710\t\t3575\nFeb\t10518\t\t3622\n\nNext\n",
        );
        assert_eq!(said.rows[0], ["Month", "Sales", "VAT"]);
        assert_eq!(said.rows.len(), 3);
        assert_eq!(said.says, "");
        let odd = about(b"a/b.csv", "csv", "only one column\nand more of it\n");
        assert!(odd.rows.is_empty() && !odd.says.is_empty());
    }
}
