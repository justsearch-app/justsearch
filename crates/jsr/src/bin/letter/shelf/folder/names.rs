//! Names for files and folders that go to another person: they are taken by Windows and Linux
//! alike, each is given once in its folder, and a file keeps its ending.
use std::collections::HashSet;

/// A path is refused by many Windows programs beyond 260 letters, and the folder is given on.
const FOLDER: usize = 50;
const FILE: usize = 100;
/// Some drives take no longer names, counted as they are stored.
const BYTES: usize = 140;
/// Longer than this it is no ending but a part of the name.
const ENDING: usize = 16;

/// Letters that no name may have, and those that turn a name round so that it seems another.
fn clean(name: &str) -> String {
    let turns = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let safe = |c: char| match c {
        '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
        c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => '_',
        c => c,
    };
    let kept = name.chars().filter(|&c| !turns(c));
    match jsr_engine::plant("folder-names-as-they-are") {
        true => name.to_owned(),
        false => kept.map(safe).collect(),
    }
}

/// Names Windows keeps for its devices, whatever ending they have.
fn reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_uppercase();
    let numbered = |stem: &str| {
        let number = stem.strip_prefix("COM").or(stem.strip_prefix("LPT"));
        number.is_some_and(|n| {
            n.chars().count() == 1 && n.chars().all(|c| "0123456789¹²³".contains(c))
        })
    };
    matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered(&stem)
}

/// The name and its ending with the dot; a name without an ending is all name.
fn ending(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(at)
            if at > 0
                && (2..=ENDING + 1).contains(&name[at..].chars().count())
                && !name[at..].contains(' ') =>
        {
            name.split_at(at)
        }
        _ => (name, ""),
    }
}

/// As much of it as fits, counted as Windows counts and as most drives do.
fn cut(name: &str, letters: usize, bytes: usize) -> &str {
    let mut room = (letters, bytes);
    for (at, c) in name.char_indices() {
        let (Some(letters), Some(bytes)) = (
            room.0.checked_sub(c.len_utf16()),
            room.1.checked_sub(c.len_utf8()),
        ) else {
            return &name[..at];
        };
        room = (letters, bytes);
    }
    name
}

const MONTHS: [(&str, &str); 12] = [
    ("january", "januar"),
    ("february", "februar"),
    ("march", "märz"),
    ("april", "april"),
    ("may", "mai"),
    ("june", "juni"),
    ("july", "juli"),
    ("august", "august"),
    ("september", "september"),
    ("october", "oktober"),
    ("november", "november"),
    ("december", "dezember"),
];

/// "2024-03" of the heading "Mar 2024", so that the folders stand in the order of their time.
pub fn stretch(heading: &str) -> Option<String> {
    let (months, year) = heading.rsplit_once(' ').unwrap_or(("", heading));
    if year.len() != 4 || !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // In short or in full, as `Made.month` in the page takes them.
    let of = |month: &str| {
        let month = month.trim().trim_end_matches('.').to_lowercase();
        let is = |full: &&str| month.chars().count() > 2 && full.starts_with(&month);
        let at = MONTHS.iter().position(|(en, de)| is(en) || is(de));
        let at = at.or((month == "mrz").then_some(2))?;
        Some(format!("{year}-{:02}", at + 1))
    };
    let named = match months.split_once(['–', '-']) {
        _ if months.is_empty() => year.to_owned(),
        Some((first, last)) => {
            let (first, last) = (of(first)?, of(last)?);
            if last < first {
                return None;
            }
            format!("{first} – {last}")
        }
        None => of(months)?,
    };
    (!jsr_engine::plant("folder-months-by-the-alphabet")).then_some(named)
}

/// The names given in one folder.
#[derive(Default)]
pub struct Given(HashSet<String>);

impl Given {
    /// This one is taken already.
    pub fn with(name: &str) -> Self {
        Self(HashSet::from([name.to_lowercase()]))
    }

    fn give(&mut self, stem: &str, end: &str, most: usize) -> String {
        let mut number = 1;
        loop {
            let more = match number {
                1 => String::new(),
                n => format!(" ({n})"),
            };
            let taken = more.len() + end.encode_utf16().count();
            let room = (
                most.saturating_sub(taken),
                BYTES.saturating_sub(more.len() + end.len()),
            );
            let mut short = cut(stem, room.0, room.1);
            if short.len() < stem.len() || end.is_empty() {
                // Windows takes no name that ends in a dot or a space.
                short = short.trim_end_matches(['.', ' ']);
            }
            let name = format!("{short}{more}{end}");
            let same = jsr_engine::plant("folder-equal-names-meet");
            // Windows tells no small letter from a capital.
            if self.0.insert(name.to_lowercase()) || same {
                return name;
            }
            number += 1;
        }
    }

    /// The name of a file. `day` goes before it, unless it begins with it already.
    pub fn file(&mut self, day: Option<&str>, name: &str, instead: &str) -> String {
        let name = clean(name);
        let (stem, end) = ending(name.trim_end_matches(['.', ' ']));
        let stem = match stem.trim_matches(' ') {
            "" => instead,
            stem => stem,
        };
        let day = day
            .filter(|day| !stem.starts_with(day) && !jsr_engine::plant("folder-files-of-no-day"));
        let stem = match day {
            Some(day) => format!("{day} {stem}"),
            // Such a file would be hidden from the one who gets the folder.
            None if stem.starts_with('.') || reserved(stem) => format!("_{stem}"),
            None => stem.to_owned(),
        };
        self.give(&stem, end, FILE)
    }

    pub fn folder(&mut self, name: &str, instead: &str) -> String {
        let name = folder(name, instead);
        self.give(&name, "", FOLDER)
    }
}

/// The name of a folder, to be tried with a number behind it where there is one already.
pub fn folder(name: &str, instead: &str) -> String {
    let name = clean(name);
    let name = cut(name.trim_matches(' '), FOLDER, BYTES).trim_end_matches(['.', ' ']);
    match name {
        "" => instead.to_owned(),
        name if name.starts_with('.') || reserved(name) => format!("_{name}"),
        name => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_safe_on_every_system_and_keeps_its_ending() {
        let file = |name: &str| Given::default().file(None, name, "File");
        for (name, safe) in [
            ("Invoice L24-0732.pdf", "Invoice L24-0732.pdf"),
            ("Übergabe #3 100%.docx", "Übergabe #3 100%.docx"),
            (
                "Re: What? <a/b\\c|d*\"e\">.eml",
                "Re_ What_ _a_b_c_d__e__.eml",
            ),
            ("two\nlines\u{7}.txt", "two_lines_.txt"),
            // Shown as "Leasefdp.exe" it would seem another file.
            ("Lease\u{202e}fdp.exe", "Leasefdp.exe"),
            ("CON", "_CON"),
            ("nul.tar.gz", "_nul.tar.gz"),
            ("COM1.txt", "_COM1.txt"),
            ("lpt³.txt", "_lpt³.txt"),
            ("Contract.pdf", "Contract.pdf"),
            ("COM10.txt", "COM10.txt"),
            (".bashrc", "_.bashrc"),
            ("Notes. . ", "Notes"),
            ("...", "File"),
            ("  ", "File"),
            ("", "File"),
            ("Report v1. final version", "Report v1. final version"),
        ] {
            assert_eq!(file(name), safe, "{name:?}");
        }
        for (name, safe) in [
            ("a/b", "a_b"),
            ("AUX", "_AUX"),
            ("..", "Group"),
            ("Bills.", "Bills"),
            (" ", "Group"),
        ] {
            assert_eq!(folder(name, "Group"), safe, "{name:?}");
        }
    }

    #[test]
    fn a_long_name_is_cut_before_its_ending_and_fits_every_drive() {
        for letter in ["a", "ü", "漢", "🦆"] {
            let mut given = Given::default();
            let long = format!("{}.pdf", letter.repeat(300));
            let names: Vec<_> = (0..12)
                .map(|_| given.file(Some("2024-06-06"), &long, "File"))
                .collect();
            for name in &names {
                assert!(
                    name.encode_utf16().count() <= FILE && name.len() <= BYTES,
                    "{name}"
                );
                assert!(
                    name.starts_with("2024-06-06 ") && name.ends_with(".pdf"),
                    "{name}"
                );
            }
            assert!(names[11].ends_with(" (12).pdf"), "{}", names[11]);
            let name = folder(&letter.repeat(300), "Group");
            assert!(name.encode_utf16().count() <= FOLDER && name.len() <= BYTES);
        }
        let name = Given::default().file(None, &format!("x.{}", "y".repeat(400)), "File");
        assert!(name.len() <= BYTES, "{name}");
    }

    #[test]
    fn two_of_one_name_are_told_apart_also_where_only_the_letters_size_differs() {
        let mut given = Given::with("Overview.html");
        let names = [
            "Lease.pdf",
            "lease.PDF",
            "Lease.pdf",
            "Lease (2).pdf",
            "overview.html",
        ];
        assert_eq!(
            names.map(|name| given.file(None, name, "File")),
            [
                "Lease.pdf",
                "lease (2).PDF",
                "Lease (3).pdf",
                "Lease (2) (2).pdf",
                "overview (2).html"
            ]
        );
        assert_eq!(given.folder("Lease.pdf", "Group"), "Lease.pdf (2)");
    }

    #[test]
    fn the_day_stands_once_before_the_name() {
        let file = |day, name| Given::default().file(Some(day), name, "File");
        assert_eq!(
            file("2024-06-06", "Invoice L24-0732.pdf"),
            "2024-06-06 Invoice L24-0732.pdf"
        );
        assert_eq!(
            file("2024-06-06", "2024-06-06 Invoice.pdf"),
            "2024-06-06 Invoice.pdf"
        );
        assert_eq!(file("2024-06", "CON.pdf"), "2024-06 CON.pdf");
    }

    #[test]
    fn months_stand_in_the_order_of_their_time() {
        for (heading, name) in [
            ("Mar 2024", Some("2024-03")),
            ("März 2024", Some("2024-03")),
            ("Dez 2023", Some("2023-12")),
            ("Oct–Dec 2023", Some("2023-10 – 2023-12")),
            ("2024", Some("2024")),
            ("April 2024", Some("2024-04")),
            ("mrz 2024", Some("2024-03")),
            ("März – Mai 2024", Some("2024-03 – 2024-05")),
            ("Sept.-Okt. 2024", Some("2024-09 – 2024-10")),
            ("Dec–Jan 2024", None),
            ("Ma 2024", None),
            ("No date", None),
            ("Paris 2024", None),
            ("Mar 24", None),
            ("Tax Mar 2024", None),
        ] {
            assert_eq!(stretch(heading).as_deref(), name, "{heading}");
        }
    }
}
