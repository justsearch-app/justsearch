//! A format-only alternative is not the person's message. Prefer exactly one body,
//! only when ordinary local markup establishes its extra text and nothing substantive
//! from the plain version would be lost. There is deliberately no "longest wins".
use super::{encoding, mime::Part};
use std::time::Instant;

fn decode(bytes: &[u8], part: &Part, cap: usize) -> Option<String> {
    let source = bytes.get(part.body.clone())?;
    if source.len() > cap || part.name.is_some() || part.attachment {
        return None;
    }
    let (b, bad) = encoding::transfer(source, &part.transfer, cap);
    if bad || b.len() > cap {
        return None;
    }
    let (u, w) = encoding::text(&b, part.charset.as_deref());
    (w.is_none() && !u.contains('�')).then_some(u)
}
fn words(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}
fn sentences(s: &str) -> Vec<String> {
    // Keep numbers, punctuation *within* a statement and negation when comparing any real
    // plain statement. Terminal punctuation may follow the same text in the other body.
    s.split_inclusive(['.', '!', '?', ';', '\n'])
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .collect()
}
/// An optional tail can only name the subject of the extra details; its words must
/// themselves occur in the local rendered body. Explicit times, codes or other clauses
/// are not discarded as pointers.
fn pointer<'a>(w: &'a [&'a str]) -> Option<&'a [&'a str]> {
    let w = if w.first().is_some_and(|s| matches!(*s, "please" | "bitte")) {
        &w[1..]
    } else {
        w
    };
    if matches!(
        w,
        [
            "this",
            "message" | "email",
            "is",
            "only",
            "available",
            "in",
            "html",
            "format"
        ] | [
            "diese",
            "nachricht",
            "ist",
            "nur",
            "im",
            "html",
            "format",
            "verfügbar"
        ]
    ) {
        return Some(&[]);
    }
    let tail = match w {
        [
            "see" | "read" | "view" | "open",
            "the" | "this",
            "formatted" | "html",
            "version" | "message" | "email",
            rest @ ..,
        ] => rest,
        [
            "öffnen" | "lesen" | "betrachten",
            "sie",
            "die",
            "html" | "formatierte",
            "version" | "ansicht" | "fassung",
            rest @ ..,
        ] => rest,
        _ => return None,
    };
    let tail = tail
        .strip_prefix(&["of", "this", "message"])
        .or_else(|| tail.strip_prefix(&["of", "this", "email"]))
        .or_else(|| tail.strip_prefix(&["dieser", "nachricht"]))
        .unwrap_or(tail);
    if tail.is_empty() {
        return Some(&[]);
    }
    let (&last, lead) = tail.split_last()?;
    if !matches!(
        last,
        "details" | "information" | "einzelheiten" | "detailsangaben"
    ) {
        return None;
    }
    let lead = match lead {
        ["for" | "für", rest @ ..] => rest,
        _ => return None,
    };
    let lead = if lead
        .first()
        .is_some_and(|s| matches!(*s, "your" | "the" | "die" | "weitere" | "nähere"))
    {
        &lead[1..]
    } else {
        lead
    };
    (lead.len() <= 6 && lead.iter().all(|w| w.chars().all(char::is_alphabetic))).then_some(lead)
}
pub(super) fn choose(
    p: &Part,
    parts: &[Part],
    bytes: &[u8],
    deadline: Instant,
    room: usize,
) -> Option<usize> {
    let &[a, b] = p.children.as_slice() else {
        return None;
    };
    if p.ty != "multipart/alternative" || room == 0 {
        return None;
    }
    let (plain_i, rich_i) = match (parts[a].ty.as_str(), parts[b].ty.as_str()) {
        ("text/plain", "text/html") => (a, b),
        ("text/html", "text/plain") => (b, a),
        _ => return None,
    };
    let plain = decode(bytes, &parts[plain_i], 1024.min(room))?.to_lowercase();
    let plain_s = sentences(&plain);
    if plain_s.len() > 4
        || !plain_s
            .iter()
            .any(|s| !s.ends_with('?') && pointer(&words(s)).is_some())
    {
        return None;
    }
    let rich = decode(bytes, &parts[rich_i], 32_768.min(room))?;
    let limits = jsr_office::Limits {
        max_chars: 8192,
        deadline: Some(deadline),
        ..jsr_office::Limits::default()
    };
    let rendered = jsr_office::html::unambiguous_mail_body(&rich, &limits)?.to_lowercase();
    let rwords = words(&rendered);
    let pwords = words(&plain);
    // A very short answer can stand alone when the *entire* plain part
    // is a single notice. Do not lose punctuation such as a currency sign
    // that the word comparison below would otherwise ignore.
    if rwords.len() < 4
        && (plain_s.len() != 1
            || !plain
                .trim()
                .trim_end_matches(['.', '!'])
                .chars()
                .all(|c| c.is_alphabetic() || c.is_whitespace() || c == '-'))
    {
        return None;
    }
    if rwords
        .iter()
        .copied()
        .filter(|w| !pwords.contains(w))
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        < 2
    {
        return None;
    }
    let rich_s = sentences(&rendered);
    for s in &plain_s {
        let w = words(s);
        match pointer(&w) {
            Some(info)
                if !s.ends_with('?')
                    && info
                        .iter()
                        .all(|w| matches!(*w, "and" | "und") || rwords.contains(w)) => {}
            None if rich_s.contains(s) => {}
            _ => return None,
        }
    }
    Some(rich_i)
}
