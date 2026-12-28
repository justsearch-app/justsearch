//! The page that comes with the files: what lies in the folder, in its order, and what was said
//! about it. It is read in any browser, also in years, and printed: no script, nothing loaded.
use super::{Became, Card, Plan, What};

const LOOK: &str = "\
:root{color-scheme:light}\
body{font:16px/1.5 system-ui,-apple-system,'Segoe UI',sans-serif;color:#1c1c1c;background:#fff;max-width:46rem;margin:2.5rem auto;padding:0 1.25rem;overflow-wrap:anywhere}\
h1{font-size:1.75rem;line-height:1.25;margin:0 0 1.5rem}\
h2{font-size:1.15rem;margin:2rem 0 .5rem}\
ul{list-style:none;margin:0;padding:0}\
li{margin:0 0 .75rem}\
.days li{display:grid;grid-template-columns:9.5rem 1fr;column-gap:1rem}\
time{color:#555}\
p{margin:0;white-space:pre-line}\
.quiet{color:#555}\
blockquote{margin:0;white-space:pre-line}\
a{color:#0b57a4}\
@media(max-width:36rem){.days li{display:block}}\
@media print{body{margin:0;max-width:none;padding:0;font-size:11pt}a{color:inherit;text-decoration:none}li{break-inside:avoid}h2{break-after:avoid}}\
@page{margin:18mm}";

/// The browser holds to it too: no script, nothing from anywhere, only the look above.
const NOTHING_LOADED: &str = r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">"#;

/// Every letter that could be taken for more than itself.
fn text(words: &str) -> String {
    if jsr_engine::plant("folder-overview-unescaped") {
        return words.to_owned();
    }
    let mut out = String::with_capacity(words.len());
    for c in words.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\'' => out += "&#39;",
            // What can't be shown, and what no page may hold.
            c if c.is_control() && c != '\n' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// A place in the folder as a link names it.
pub(super) fn link(place: &str) -> String {
    let mut out = String::with_capacity(place.len());
    for byte in place.bytes() {
        let plain = byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte);
        if plain || jsr_engine::plant("folder-links-as-the-name-is") && byte.is_ascii() {
            out.push(char::from(byte));
        } else {
            out += &format!("%{byte:02X}");
        }
    }
    out
}

/// "6 June 2024", or "June 2024" of a day that is only a month. In German "6. Juni 2024".
pub(super) fn day(day: &str, german: bool) -> String {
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
    const MONATE: [&str; 12] = [
        "Januar",
        "Februar",
        "März",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ];
    let (months, dot) = if german { (MONATE, ".") } else { (MONTHS, "") };
    let mut parts = day.split('-').map(str::parse::<usize>);
    let mut next = || parts.next().and_then(Result::ok);
    let (year, month, date) = (next(), next(), next());
    let month = month.and_then(|month| months.get(month.checked_sub(1)?));
    match (year, month, date) {
        (Some(year), Some(month), Some(date)) => format!("{date}{dot} {month} {year}"),
        (Some(year), Some(month), None) => format!("{month} {year}"),
        _ => day.to_owned(),
    }
}

fn named(card: &Card) -> String {
    let name = text(&card.called);
    match &card.became {
        Became::Here(place) => format!("<a href=\"{}\"><bdi>{name}</bdi></a>", link(place)),
        _ => format!("<bdi>{name}</bdi>"),
    }
}

fn card(card: &Card, days: bool, german: bool) -> String {
    let when = card
        .day
        .as_ref()
        .map(|at| format!("<time datetime=\"{}\">{}</time>", text(at), day(at, german)));
    let mut out = String::from("<li>");
    if days {
        // Its place stays free, so that the names stand below each other.
        out += when.as_deref().unwrap_or("<span></span>");
    }
    out += "<div>";
    if let What::Passage { words, page } = &card.what {
        let page = page.map_or(String::new(), |page| match german {
            true => format!(", Seite {page}"),
            false => format!(", page {page}"),
        });
        let (open, close) = if german {
            ('„', '“')
        } else {
            ('“', '”')
        };
        out += &format!(
            "<blockquote dir=\"auto\">{open}{}{close}</blockquote><p class=\"quiet\">{}{page}</p>",
            text(words),
            named(card)
        );
    } else {
        out += &named(card);
        if matches!(card.became, Became::Missing(_)) {
            let away = crate::view::told("(not in this folder)");
            out += &format!(" <span class=\"quiet\">{away}</span>");
        }
    }
    for note in &card.notes {
        out += &format!("<p dir=\"auto\">{}</p>", text(note));
    }
    out + "</div></li>\n"
}

pub(super) fn page(plan: &Plan) -> String {
    let german = crate::view::german();
    let name = text(&plan.name);
    let mut out = format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
         {NOTHING_LOADED}\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{name}</title>\n<style>{LOOK}</style>\n</head>\n<body>\n<h1 dir=\"auto\">{name}</h1>\n"
    );
    for part in &plan.parts {
        let cards: Vec<_> = part
            .cards
            .iter()
            .filter(|card| card.became != Became::LeftOut)
            .collect();
        if cards.is_empty() {
            continue;
        }
        if let Some(heading) = &part.heading {
            out += &format!("<h2 dir=\"auto\">{}</h2>\n", text(heading));
        }
        let days = cards.iter().any(|card| card.day.is_some());
        out += if days {
            "<ul class=\"days\">\n"
        } else {
            "<ul>\n"
        };
        for one in cards {
            out += &card(one, days, german);
        }
        out += "</ul>\n";
    }
    if !plan.ground.is_empty() {
        out += &format!("<h2>{}</h2>\n<ul>\n", crate::view::told("Notes"));
        for note in &plan.ground {
            out += &format!("<li><p dir=\"auto\">{}</p></li>\n", text(note));
        }
        out += "</ul>\n";
    }
    out + "</body>\n</html>\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_names_its_file_whatever_letters_it_has() {
        for (place, named) in [
            (
                "Invoices/2024-06-06 Invoice.pdf",
                "Invoices/2024-06-06%20Invoice.pdf",
            ),
            ("100% #1 & ä?.pdf", "100%25%20%231%20%26%20%C3%A4%3F.pdf"),
            ("javascript:x.html", "javascript%3Ax.html"),
        ] {
            assert_eq!(link(place), named);
        }
    }

    #[test]
    fn a_day_is_written_as_people_write_it() {
        assert_eq!(day("2024-06-06", false), "6 June 2024");
        assert_eq!(day("2024-06-06", true), "6. Juni 2024");
        assert_eq!(day("2024-12", false), "December 2024");
        assert_eq!(day("soon", true), "soon");
    }
}
