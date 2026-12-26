//! Saved events and contacts as somebody reads them: what, when, where and with whom. Only for
//! looking at; what the search knows of such a file is what `read` says.
use super::{date, decode, name, one_of, opaque_uri, parameter_tokens, unfold, visible};
use jsr_office::form::{Block, Form, MAX_CHARS, Shape, Span};
use std::time::Instant;

const ENTRIES: usize = 20_000;
const DEEP: usize = 16;

/// One line of the file: its name, what stands beside the name, and its value.
struct Field {
    key: String,
    beside: Vec<(String, String)>,
    value: String,
}
impl Field {
    fn says(&self, name: &str) -> Option<&str> {
        let mut all = self.beside.iter();
        let own = all.find(|(k, _)| k == name).map(|(_, v)| v.as_str());
        own.filter(|v| !v.is_empty())
    }
}
struct Entry {
    kind: String,
    fields: Vec<Field>,
}
impl Entry {
    fn all<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a Field> {
        self.fields.iter().filter(move |f| f.key == key)
    }
    fn first(&self, key: &str) -> Option<&Field> {
        self.fields
            .iter()
            .find(|f| f.key == key && !f.value.is_empty())
    }
    fn text(&self, key: &str) -> Option<String> {
        self.first(key).map(|f| visible(&f.value, false))
    }
}

/// The parts of the file somebody wrote, in its order, and whether some are left out.
fn entries(bytes: &[u8], until: Option<Instant>) -> (Vec<Entry>, bool) {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let lines = bytes.split(|&b| b == b'\n');
    let mut lines = lines.map(|l| l.strip_suffix(b"\r").unwrap_or(l)).peekable();
    let (mut all, mut stack, mut left) = (
        Vec::<Entry>::new(),
        Vec::<(String, usize)>::new(),
        MAX_CHARS,
    );
    while let Some(first) = lines.next() {
        if until.is_some_and(|u| Instant::now() >= u) || all.len() > ENTRIES || left == 0 {
            return (all, true);
        }
        let (line, Some(colon), false) = unfold(first, &mut lines) else {
            continue;
        };
        let Ok(head) = std::str::from_utf8(&line[..colon]) else {
            continue;
        };
        let (key, value) = (name(head).to_ascii_uppercase(), &line[colon + 1..]);
        if key == "BEGIN" {
            let kind = String::from_utf8_lossy(value).trim().to_ascii_uppercase();
            if stack.len() < DEEP {
                all.push(Entry {
                    kind: kind.clone(),
                    fields: Vec::new(),
                });
                stack.push((kind, all.len() - 1));
            }
        } else if key == "END" {
            stack.pop();
        } else if let Some((_, at)) = stack.last()
            && let Some(value) = decode(head, value)
        {
            let value: String = value.chars().take(left).collect();
            left -= value.chars().count();
            // Older contacts write a kind of telephone without its name.
            let beside = parameter_tokens(head).take(20).map(|t| {
                let (k, v) = t.split_once('=').unwrap_or(("TYPE", t));
                (k.to_ascii_uppercase(), v.trim_matches('"').to_owned())
            });
            all[*at].fields.push(Field {
                key,
                beside: beside.collect(),
                value,
            });
        }
    }
    (all, false)
}

fn block(shape: Shape, text: String) -> Block {
    Block {
        shape,
        level: 0,
        quote: 0,
        spans: vec![Span { text, style: 0 }],
    }
}

/// Days since 1970 of a day written 2025-04-18, and back.
fn number(day: &str) -> Option<i64> {
    let (y, m, d) = (day.get(..4)?, day.get(5..7)?, day.get(8..10)?);
    let (y, m, d): (i64, i64, i64) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    Some(
        y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * m + 2) / 5 + d
            - 719_469,
    )
}
fn day(number: i64) -> String {
    let z = number + 719_468;
    let era = z.div_euclid(146_097);
    let of = z.rem_euclid(146_097);
    let year = (of - of / 1460 + of / 36_524 - of / 146_096) / 365;
    let left = of - (365 * year + year / 4 - year / 100);
    let m = (5 * left + 2) / 153;
    let (d, month) = (
        left - (153 * m + 2) / 5 + 1,
        if m < 10 { m + 3 } else { m - 9 },
    );
    format!(
        "{:04}-{month:02}-{d:02}",
        era * 400 + year + i64::from(month <= 2)
    )
}

/// "2025-04-18 18:00" of a time in the file, with what it says of the zone it means.
fn moment(field: &Field) -> Option<(String, String)> {
    let at = date(field.value.trim())?;
    let zone = if field.value.trim().ends_with(['Z', 'z']) {
        "UTC"
    } else {
        field.says("TZID").unwrap_or("")
    };
    // Names of zones as people know them; an own definition of a program says nothing.
    let known = zone == "UTC" || zone.contains('/') && zone.len() < 40 && !zone.starts_with('/');
    Some((at, if known { zone.into() } else { String::new() }))
}

/// How long, in minutes: P1DT2H30M.
fn long(text: &str) -> Option<i64> {
    let (mut all, mut n) = (0, 0i64);
    for c in text.trim().strip_prefix('P')?.chars() {
        let of = match c {
            '0'..='9' => {
                n = n.checked_mul(10)?.checked_add(i64::from(c as u8 - b'0'))?;
                continue;
            }
            'W' => 7 * 24 * 60,
            'D' => 24 * 60,
            'H' => 60,
            'M' => 1,
            'S' | 'T' => 0,
            _ => return None,
        };
        all += n.checked_mul(of)?;
        n = 0;
    }
    (all < 1 << 32).then_some(all)
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
/// "18 April 2025, 18:00" of 2025-04-18 18:00, as the window writes every other day.
fn written(at: &str) -> String {
    let (day, time) = at.split_once(' ').map_or((at, None), |(d, t)| (d, Some(t)));
    let mut parts = day.split('-').map(|p| p.parse::<usize>().unwrap_or(0));
    let (year, month, of) = (parts.next(), parts.next(), parts.next());
    let month = month.and_then(|m| MONTHS.get(m.checked_sub(1)?));
    let (Some(year), Some(month), Some(of @ 1..=31)) = (year, month, of) else {
        return at.into();
    };
    let time = time.map_or_else(String::new, |t| format!(", {t}"));
    format!("{of} {month} {year}{time}")
}

/// The days and times of an event in one line.
fn when(entry: &Entry) -> Option<String> {
    let from = entry.first("DTSTART").or_else(|| entry.first("DUE"))?;
    let due = from.key == "DUE";
    let (start, zone) = moment(from)?;
    let end = entry
        .first("DTEND")
        .or_else(|| entry.first("DUE"))
        .and_then(moment);
    let end = end.map(|(end, _)| end).or_else(|| {
        let more = long(&entry.first("DURATION")?.value)?;
        let (h, m) = (start.get(11..13)?, start.get(14..16)?);
        let at =
            number(&start)? * 1440 + h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()? + more;
        Some(format!(
            "{} {:02}:{:02}",
            day(at.div_euclid(1440)),
            at.rem_euclid(1440) / 60,
            at % 60
        ))
    });
    // The day a whole day ends with is the one after it.
    let end = end.and_then(|end| {
        if end.len() == 10 && !crate::plant("calendar-whole-day-too-long") {
            Some(day(number(&end)? - 1))
        } else {
            Some(end)
        }
    });
    let mut text = if crate::plant("calendar-days-as-kept") {
        start.clone()
    } else {
        written(&start)
    };
    if let Some(end) = end.filter(|end| *end > start) {
        text += "–";
        text += &match end.split_once(' ') {
            Some((day, time)) if start.starts_with(day) => time.to_owned(),
            _ => written(&end),
        };
    }
    if !zone.is_empty() && start.len() > 10 {
        text += &format!(" ({zone})");
    }
    Some(if due { format!("Due {text}") } else { text })
}

/// "Every 2 weeks on Monday, until 2026-03-30". A rule with more in it than that is only named.
fn again(rule: &str) -> Option<String> {
    let part = |key: &str| {
        let mut all = rule.split(';').filter_map(|p| p.split_once('='));
        all.find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.trim())
    };
    let (one, many) = match part("FREQ")?.to_ascii_uppercase().as_str() {
        "DAILY" => ("day", "days"),
        "WEEKLY" => ("week", "weeks"),
        "MONTHLY" => ("month", "months"),
        "YEARLY" => ("year", "years"),
        _ => return Some("Repeats".into()),
    };
    let mut text = match part("INTERVAL").and_then(|n| n.parse::<u16>().ok()) {
        Some(n) if n > 1 => format!("Every {n} {many}"),
        _ => format!("Every {one}"),
    };
    let names = part("BYDAY").map(|days| {
        let name = |d| match d {
            "MO" => Some("Monday"),
            "TU" => Some("Tuesday"),
            "WE" => Some("Wednesday"),
            "TH" => Some("Thursday"),
            "FR" => Some("Friday"),
            "SA" => Some("Saturday"),
            "SU" => Some("Sunday"),
            _ => None,
        };
        days.split(',')
            .take(8)
            .map(name)
            .collect::<Option<Vec<_>>>()
    });
    if let Some(Some(names)) = names.filter(|_| one == "week") {
        text += &format!(" on {}", names.join(", "));
    }
    if let Some(end) = part("UNTIL").and_then(date) {
        text += &format!(", until {}", written(&end[..10]));
    } else if let Some(n) = part("COUNT").and_then(|n| n.parse::<u32>().ok()) {
        text += &format!(", {n} times");
    }
    Some(text)
}

/// Whoever is named: by name, else by address.
fn person(field: &Field) -> String {
    let own = || {
        let v = visible(&field.value, false);
        let mail = v
            .get(..7)
            .is_some_and(|m| m.eq_ignore_ascii_case("mailto:"));
        if mail { v[7..].to_owned() } else { v }
    };
    field
        .says("CN")
        .map_or_else(own, |name| visible(name, false))
}

/// The entries of a calendar, one after the other as they happen. Nothing when there are none.
pub(crate) fn calendar(bytes: &[u8], until: Option<Instant>) -> Option<Form> {
    let (all, cut) = entries(bytes, until);
    let mut form = Form {
        blocks: Vec::new(),
        cut,
    };
    let root = all.iter().find(|e| e.kind == "VCALENDAR")?;
    if let Some(own) = root.text("X-WR-CALNAME").filter(|t| !t.is_empty()) {
        form.blocks.push(block(Shape::Title, own));
    }
    let shown = |e: &&Entry| one_of(&e.kind, &["VEVENT", "VTODO", "VJOURNAL"]);
    let mut events: Vec<&Entry> = all.iter().filter(shown).collect();
    events.sort_by_cached_key(|e| {
        let from = e.first("DTSTART").or_else(|| e.first("DUE"));
        from.and_then(|f| date(f.value.trim())).unwrap_or_default()
    });
    if events.is_empty() {
        return None;
    }
    for event in events {
        let title = event.text("SUMMARY").filter(|t| !t.is_empty());
        let title = title.unwrap_or_else(|| "No title".into());
        form.blocks.push(block(Shape::Heading(2), title));
        let mut lines: Vec<String> = when(event).into_iter().collect();
        lines.extend(event.first("RRULE").and_then(|f| again(&f.value)));
        if event
            .text("STATUS")
            .is_some_and(|s| s.eq_ignore_ascii_case("CANCELLED"))
        {
            lines.push("Cancelled".into());
        }
        if !lines.is_empty() {
            form.blocks.push(block(Shape::Paragraph, lines.join("\n")));
        }
        let place = event.text("LOCATION");
        let host: Vec<String> = event.all("ORGANIZER").map(person).collect();
        let mut with: Vec<String> = event.all("ATTENDEE").take(500).map(person).collect();
        with.retain(|p| !p.is_empty() && !host.contains(p));
        with.dedup();
        let mut lines: Vec<String> = place.into_iter().collect();
        lines.extend(
            host.first()
                .filter(|h| !h.is_empty())
                .map(|h| format!("Invited by {h}")),
        );
        if !with.is_empty() {
            lines.push(format!("With {}", with.join(", ")));
        }
        for key in ["URL", "CATEGORIES", "RESOURCES", "CONTACT"] {
            let kept = event.all(key).filter(|f| !opaque_uri(&f.value));
            lines.extend(kept.map(|f| visible(&f.value, false)));
        }
        lines.retain(|l| !l.is_empty());
        if !lines.is_empty() {
            form.blocks.push(block(Shape::Paragraph, lines.join("\n")));
        }
        for text in event.all("DESCRIPTION").chain(event.all("COMMENT")) {
            let text = visible(&text.value, false);
            for part in text.split("\n\n").map(str::trim).filter(|t| !t.is_empty()) {
                form.blocks.push(block(Shape::Paragraph, part.into()));
            }
        }
    }
    Some(form)
}

/// A day in one of the ways contacts keep it: 19800214, 1980-02-14, or --0214 without a year.
fn birthday(text: &str) -> String {
    let bare: String = text.chars().filter(|c| *c != '-').collect();
    if text.starts_with("--") && bare.len() == 4 && bare.is_ascii() {
        let whole = written(&format!("2000-{}-{}", &bare[..2], &bare[2..]));
        return whole.strip_suffix(" 2000").unwrap_or(text).to_owned();
    }
    date(&bare).map_or_else(|| text.to_owned(), |d| written(&d[..10]))
}

/// The contacts of a file, each with its name above what is known of it.
pub(crate) fn contacts(bytes: &[u8], until: Option<Instant>) -> Option<Form> {
    let (all, cut) = entries(bytes, until);
    let mut form = Form {
        blocks: Vec::new(),
        cut,
    };
    for card in all.iter().filter(|e| e.kind == "VCARD") {
        let own = || {
            let v = &card.first("N")?.value;
            let mut parts: Vec<_> = v.split(';').take(3).map(|p| visible(p, true)).collect();
            if !crate::plant("contact-family-name-first") {
                parts.rotate_left(1);
            }
            Some(
                parts
                    .join(" ")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        };
        let name = card.text("FN").or_else(own).filter(|n| !n.is_empty());
        form.blocks.push(block(
            Shape::Heading(2),
            name.unwrap_or_else(|| "No name".into()),
        ));
        let mut rows = Vec::new();
        for (key, label) in [
            ("NICKNAME", "Nickname"),
            ("TITLE", "Position"),
            ("ROLE", "Role"),
            ("ORG", "Company"),
            ("TEL", "Phone"),
            ("EMAIL", "Email"),
            ("IMPP", "Chat"),
            ("ADR", "Address"),
            ("URL", "Website"),
            ("BDAY", "Birthday"),
            ("ANNIVERSARY", "Anniversary"),
            ("CATEGORIES", "Groups"),
            ("NOTE", "Note"),
        ] {
            for field in card.all(key).filter(|f| !opaque_uri(&f.value)).take(200) {
                // An address and a company are lists of parts, some of them empty.
                let value = if one_of(key, &["ADR", "ORG"]) {
                    let parts = field.value.split(';').map(|p| visible(p, false));
                    parts
                        .filter(|p| !p.is_empty())
                        .collect::<Vec<_>>()
                        .join(", ")
                } else if one_of(key, &["BDAY", "ANNIVERSARY"]) {
                    birthday(field.value.trim())
                } else {
                    let v = visible(&field.value, false);
                    v.strip_prefix("tel:").map(str::to_owned).unwrap_or(v)
                };
                if value.is_empty() {
                    continue;
                }
                let kinds = [
                    ("HOME", "home"),
                    ("WORK", "work"),
                    ("CELL", "mobile"),
                    ("FAX", "fax"),
                ];
                let said = field.says("TYPE").unwrap_or("").to_ascii_uppercase();
                let mut said = said.split(',');
                let kind = said.find_map(|s| kinds.iter().find(|(k, _)| *k == s));
                let label = kind.map_or_else(|| label.to_owned(), |(_, k)| format!("{label}, {k}"));
                rows.push(
                    [label, value]
                        .map(|text| vec![Span { text, style: 0 }])
                        .to_vec(),
                );
            }
        }
        if !rows.is_empty() {
            form.blocks.push(Block {
                shape: Shape::Table {
                    head: false,
                    rows,
                    wide: Vec::new(),
                },
                level: 0,
                quote: 0,
                spans: Vec::new(),
            });
        }
    }
    (!form.blocks.is_empty()).then_some(form)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(form: &Form) -> Vec<String> {
        let line = |spans: &[Span]| spans.iter().map(|s| s.text.as_str()).collect::<String>();
        let mut all = Vec::new();
        for block in &form.blocks {
            match &block.shape {
                Shape::Heading(_) => all.push(format!("# {}", line(&block.spans))),
                Shape::Table { rows, .. } => {
                    all.extend(
                        rows.iter()
                            .map(|r| format!("{}: {}", line(&r[0]), line(&r[1]))),
                    );
                }
                _ => all.push(line(&block.spans)),
            }
        }
        all
    }

    #[test]
    fn a_calendar_says_what_when_where_and_with_whom() {
        let file = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Family\r\nBEGIN:VTIMEZONE\r\nBEGIN:STANDARD\r\nDTSTART:19701025T030000\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n\
            BEGIN:VEVENT\r\nSUMMARY:Fair\r\nDTSTART;VALUE=DATE:20250531\r\nDTEND;VALUE=DATE:20250602\r\nSTATUS:CANCELLED\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nUID:1\r\nSUMMARY:Dentist\r\nDTSTART;TZID=Europe/Berlin:20250418T180000\r\nDURATION:PT45M\r\n\
            RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE;UNTIL=20260330T000000Z\r\nLOCATION:Long Street 3\\, Hanover\r\nDESCRIPTION:Bring the card.\\n\\nBe on\r\n  time.\r\n\
            ORGANIZER;CN=Dr Weber:mailto:w@example.org\r\nATTENDEE;CN=Mia:mailto:mia@example.org\r\nATTENDEE:mailto:tom@example.org\r\n\
            BEGIN:VALARM\r\nDESCRIPTION:Reminder\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        assert_eq!(
            words(&calendar(file.as_bytes(), None).unwrap()),
            [
                "Family",
                "# Dentist",
                "18 April 2025, 18:00–18:45 (Europe/Berlin)\nEvery 2 weeks on Monday, Wednesday, until 30 March 2026",
                "Long Street 3, Hanover\nInvited by Dr Weber\nWith Mia, tom@example.org",
                "Bring the card.",
                "Be on time.",
                "# Fair",
                "31 May 2025–1 June 2025\nCancelled",
            ]
        );
        let late = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20241231T230000Z\nDURATION:PT2H\nRRULE:FREQ=HOURLY\nEND:VEVENT\nEND:VCALENDAR\n";
        assert_eq!(
            words(&calendar(late.as_bytes(), None).unwrap()),
            [
                "# No title",
                "31 December 2024, 23:00–1 January 2025, 01:00 (UTC)\nRepeats"
            ]
        );
        assert!(calendar(b"BEGIN:VCALENDAR\nEND:VCALENDAR\n", None).is_none());
        assert!(calendar("BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:2025ääää\nDURATION:P99999999999999999999D\nRRULE:UNTIL=ä\nEND:VEVENT\n".as_bytes(), None).is_some());
    }

    #[test]
    fn a_contact_is_a_name_and_what_is_known_of_it() {
        let file = "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Weber;Anna;Maria;;\r\nTEL;TYPE=CELL:+49 511 1234\r\nitem1.EMAIL;TYPE=WORK:anna@example.org\r\nADR;TYPE=HOME:;;Long Street 3;Hanover;;30159;Germany\r\nBDAY:1980-02-14\r\nPHOTO;ENCODING=b:AAAA\r\nUID:7\r\nEND:VCARD\r\n\
            BEGIN:VCARD\r\nFN:Tom\r\nTEL;HOME:12\r\nBDAY:--0229\r\nEND:VCARD\r\n";
        assert_eq!(
            words(&contacts(file.as_bytes(), None).unwrap()),
            [
                "# Anna Maria Weber",
                "Phone, mobile: +49 511 1234",
                "Email, work: anna@example.org",
                "Address, home: Long Street 3, Hanover, 30159, Germany",
                "Birthday: 14 February 1980",
                "# Tom",
                "Phone, home: 12",
                "Birthday: 29 February",
            ]
        );
        assert!(contacts(b"BEGIN:VCALENDAR\nEND:VCALENDAR\n", None).is_none());
    }

    #[test]
    fn days_are_counted_across_months_and_leap_years() {
        for (from, by, to) in [
            ("2024-02-28", 1, "2024-02-29"),
            ("2025-03-01", -1, "2025-02-28"),
            ("1999-12-31", 1, "2000-01-01"),
        ] {
            assert_eq!(day(number(from).unwrap() + by), to);
        }
        assert_eq!(number("1970-01-01"), Some(0));
    }
}
