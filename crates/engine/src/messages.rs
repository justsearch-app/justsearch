//! The messages of a mailbox reading (`field-messages`, engine README): where each mail
//! stands in the served text, so that no phrase spans two mails and a citation can name
//! its mail. A missing or malformed map leaves the reading usable as one text.
use std::ops::Range;

pub(crate) const PART: &str = "field-messages";

#[derive(Debug, PartialEq)]
pub(crate) struct Message<'a> {
    pub range: Range<usize>,
    pub subject: &'a str,
    pub from: &'a str,
    /// Position in the mailbox, counting from one.
    pub number: usize,
    /// The day as the sender wrote it, `YYYY-MM-DD`.
    pub date: Option<&'a str>,
    /// Its word positions in the index: from the first to after the last.
    pub positions: Range<u32>,
    /// Its number of words (a dropped long word takes a position but is no word).
    pub words: u64,
}

/// Every line checked before any is used; `None` for a map that does not fit `text`.
pub(crate) fn parse<'a>(map: &'a str, text: &'a str) -> Option<Vec<Message<'a>>> {
    if crate::plant("messages-map-ignored") || !map.ends_with('\n') {
        return None;
    }
    let mut out: Vec<Message<'a>> = Vec::new();
    for line in map.lines() {
        let mut fields = line.split(' ');
        let mut number = || -> Option<usize> {
            let s = fields.next()?;
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            s.parse().ok()
        };
        let [start, end, sa, sb, fa, fb, n] = [(); 7].map(|()| number());
        let (start, end, sa, sb, fa, fb, n) = (start?, end?, sa?, sb?, fa?, fb?, n?);
        let date = match fields.next()? {
            "-" => None,
            d if d.len() == 10
                && d.bytes().enumerate().all(|(i, b)| {
                    if i == 4 || i == 7 {
                        b == b'-'
                    } else {
                        b.is_ascii_digit()
                    }
                }) =>
            {
                Some(d)
            }
            _ => return None,
        };
        let mut number = || -> Option<u64> {
            let s = fields.next()?;
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            s.parse().ok()
        };
        let [first, after, words] = [(); 3].map(|()| number());
        let (first, after, words) = (
            u32::try_from(first?).ok()?,
            u32::try_from(after?).ok()?,
            words?,
        );
        if fields.next().is_some()
            || first > after
            || words > u64::from(after - first)
            || out.last().is_some_and(|m| m.positions.end > first)
            || start >= end
            || !(start <= sa && sa <= sb && sb <= end)
            || !(start <= fa && fa <= fb && fb <= end)
            || n == 0
            || out
                .last()
                .is_some_and(|m| m.range.end > start || m.number >= n)
        {
            return None;
        }
        text.get(start..end)?;
        let subject = text.get(sa..sb)?;
        let from = text.get(fa..fb)?;
        if subject.contains('\n') || from.contains('\n') {
            return None;
        }
        out.push(Message {
            range: start..end,
            subject,
            from,
            number: n,
            date,
            positions: first..after,
            words,
        });
    }
    Some(out)
}

/// Byte offsets at which word positions jump: each message's start and the end of the
/// last one (recognised attachment text is appended after it).
pub(crate) fn breaks(map: Option<&str>, text: &str) -> Vec<usize> {
    mailbox(map, text).0
}

/// Whether a file of `kind` (as `Place::kind` writes it) is a mailbox, read as its mails.
/// One test for every mailbox kind.
pub fn is_mailbox(kind: &str) -> bool {
    matches!(kind, "mbox" | "pst")
}

/// Which mail holds this line, counting from one. A line between two mails belongs to the next.
pub(crate) fn with_line(all: &[Message<'_>], text: &str, line: usize) -> Option<usize> {
    let at = match line.checked_sub(2) {
        Some(n) => text.match_indices('\n').nth(n)?.0 + 1,
        None => 0,
    };
    let mail = all.partition_point(|m| m.range.end <= at);
    if crate::plant("mail-beside-the-found-one") {
        return Some(0);
    }
    (mail < all.len()).then_some(mail)
}

/// The `breaks`, and each mail's subject, sender and day in the same order.
pub(crate) fn mailbox<'a>(
    map: Option<&'a str>,
    text: &'a str,
) -> (Vec<usize>, Vec<crate::citations::MailHead<'a>>) {
    let Some(messages) = map.and_then(|m| parse(m, text)) else {
        return (Vec::new(), Vec::new());
    };
    if crate::plant("messages-without-breaks") {
        return (Vec::new(), Vec::new());
    }
    let mut breaks: Vec<usize> = messages.iter().map(|m| m.range.start).collect();
    breaks.extend(messages.last().map(|m| m.range.end));
    let start = |part: &str| part.as_ptr() as usize - text.as_ptr() as usize;
    let heads = messages
        .iter()
        .map(|m| crate::citations::MailHead {
            subject: start(m.subject)..start(m.subject) + m.subject.len(),
            from: start(m.from)..start(m.from) + m.from.len(),
            date: m.date,
        })
        .collect();
    (breaks, heads)
}

/// The words of a served body with the breaks of its message map, as the index stores them.
pub(crate) fn body_words(text: &str, map: Option<&str>, emit: &mut dyn FnMut(&str, u32)) {
    jsr_tokenize::for_each_between(text, &breaks(map, text), emit);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_belongs_to_one_mail() {
        let text = "Pulleys\nFrom: Jonas\ntagged\n\nBobbin\nFrom: Ilse\nloom\n\nof the attachment";
        let map = "0 26 0 7 14 19 1 - 0 9 3\n28 50 28 34 41 45 3 - 10 14 4\n";
        let all = parse(map, text).unwrap();
        let mail = |line| with_line(&all, text, line).map(|m| &text[all[m].range.clone()]);
        assert_eq!(mail(1), Some("Pulleys\nFrom: Jonas\ntagged"));
        assert_eq!(mail(3), mail(1));
        assert_eq!(mail(5), Some("Bobbin\nFrom: Ilse\nloom"));
        assert_eq!(mail(7), mail(5));
        assert_eq!(mail(4), mail(5));
        for line in [9, 99] {
            assert_eq!(mail(line), None, "line {line}");
        }
    }

    #[test]
    fn a_map_is_used_only_when_every_line_fits_the_text() {
        let text =
            "Pulleys\nFrom: Jonas <j@x> · 2016-03-04\ntagged vervain\nBobbin\nFrom: Ilse\nloom";
        let map = "0 54 0 7 14 25 1 2016-03-04 0 9 9\n55 77 55 61 68 72 3 - 10 14 4\n";
        let m = parse(map, text).unwrap();
        assert_eq!(m[0].subject, "Pulleys");
        assert_eq!(m[0].from, "Jonas <j@x>");
        assert_eq!(m[1].from, "Ilse");
        assert_eq!((m[1].number, m[1].date), (3, None));
        assert_eq!((m[1].positions.clone(), m[1].words), (10..14, 4));
        assert_eq!(breaks(Some(map), text), [0, 55, 77]);
        for bad in [
            "0 54 0 7 14 25 1 2016-03-04 0 9 9\n55 77 55 61 68 72 1 - 10 14 4\n",
            "0 56 0 7 14 25 1 - 0 9 9\n55 77 55 61 68 72 3 - 10 14 4\n",
            "0 54 0 7 14 25 1 2016-3-4 0 9 9\n",
            "0 54 0 7 14 25 1 - 0 9 9",
            "0 99 0 7 14 25 1 - 0 9 9\n",
            "0 54 0 60 14 25 1 - 0 9 9\n",
            "0 54 0 7 14 25 1 - 0 9 9 x\n",
            "0 54 0 7 +14 25 1 - 0 9 9\n",
            "0 54 0 20 14 25 1 - 0 9 9\n",
            "0 54 0 7 14 25 1 -\n",
            "0 54 0 7 14 25 1 - 9 0 0\n",
            "0 54 0 7 14 25 1 - 0 9 10\n",
            "0 54 0 7 14 25 1 - 0 9 9\n55 77 55 61 68 72 3 - 8 14 4\n",
        ] {
            assert!(parse(bad, text).is_none(), "{bad}");
            assert!(breaks(Some(bad), text).is_empty(), "{bad}");
        }
        assert!(breaks(None, text).is_empty());
    }

    #[test]
    fn the_reader_places_each_mail_where_the_index_puts_its_words() {
        let mbox = "From a Fri Mar  4 09:12:00 2016\nFrom: Jonas <j@example.invalid>\n\
            Subject: Pulleys\nDate: 4 Mar 2016 09:12 +0100\n\nTagged vervain, see\n\
            see qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqq end\n\n\
            From b Mon Aug 21 17:40:00 2017\nSubject: Bobbin\n\nThread order\n";
        let limits = jsr_extract::Limits::default();
        let d = jsr_extract::extract_stream(
            std::io::Cursor::new(mbox.as_bytes()),
            jsr_extract::Kind::Mbox,
            &limits,
            std::time::Instant::now() + limits.time,
        )
        .unwrap();
        let messages = parse(&d.messages, &d.text).unwrap();
        assert_eq!(messages.len(), 2);
        let mut words = Vec::new();
        body_words(&d.text, Some(&d.messages), &mut |_, p| words.push(p));
        for m in &messages {
            let inside: Vec<_> = words.iter().filter(|p| m.positions.contains(p)).collect();
            assert_eq!(inside.len() as u64, m.words);
            assert_eq!(inside.first().copied(), Some(&m.positions.start));
            assert_eq!(inside.last().map(|p| *p + 1), Some(m.positions.end));
        }
        assert_eq!(
            words.len() as u64,
            messages.iter().map(|m| m.words).sum::<u64>()
        );
    }
}
