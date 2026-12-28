//! A mailbox of which only some mails are asked for: those of some days, or some that were chosen one
//! by one. Only they are searched, ranked and cited, as if each were a file of its own. By days a mail
//! that says no day stays, and so does what was read from pictures in the mails: nobody knows its day,
//! and leaving it out would say it isn't there.
use super::chosen::Chosen;
use super::ranked::{OwnTimes, SearchFilter};
use crate::citations::MailHead;
use std::{collections::BTreeSet, ops::Range, sync::Arc};

const DAY: i128 = 86_400_000_000_000;

/// The days asked for, where the days of the files are known, and the mails chosen one by one.
#[derive(Clone)]
pub struct MailDays {
    from: Option<i128>,
    to: Option<i128>,
    own: Option<Arc<OwnTimes>>,
    only: Option<Arc<Chosen>>,
}

/// What a word search is limited to: these places, and of a mailbox the mails of these days.
#[derive(Clone, Copy, Default)]
pub struct Within<'a> {
    pub allowed: Option<&'a BTreeSet<Vec<u8>>>,
    pub mails: Option<&'a MailDays>,
}

impl<'a> From<Option<&'a BTreeSet<Vec<u8>>>> for Within<'a> {
    fn from(allowed: Option<&'a BTreeSet<Vec<u8>>>) -> Self {
        let mails = None;
        Self { allowed, mails }
    }
}

impl SearchFilter {
    /// None where every mail of a mailbox counts: no single one was chosen, and there is no filter by
    /// days or no file's own day is known.
    pub fn mails(&self) -> Option<MailDays> {
        let days = (self.changed_from.is_some() || self.changed_to.is_some())
            && !crate::plant("days-of-the-whole-mailbox");
        let own = self.own.clone().filter(|_| days);
        let only = self.only.clone().filter(|only| only.single());
        (own.is_some() || only.is_some()).then_some(MailDays {
            from: self.changed_from,
            to: self.changed_to,
            own,
            only,
        })
    }
}

/// The question to each mail of one mailbox.
pub(crate) struct Asked {
    /// Where noon is for this person: days are told apart there.
    days: Option<(Option<i128>, Option<i128>, i128)>,
    /// By their place in the mailbox, from nought.
    only: Option<BTreeSet<usize>>,
}

impl MailDays {
    /// None for a place all of which is asked for: one that is no mail, or holds none that says a day.
    pub(crate) fn of(&self, key: &[u8]) -> Option<Asked> {
        let own = self.own.as_ref().and_then(|own| own.get(key));
        let days = own.filter(|own| own.alone);
        let days = days.map(|own| (self.from, self.to, own.first.rem_euclid(DAY)));
        let only = self.only.as_ref().and_then(|only| only.mails(key)).cloned();
        (days.is_some() || only.is_some()).then_some(Asked { days, only })
    }
}

impl Asked {
    /// Of the mail at this place, which says `YYYY-MM-DD` or no day. None is what stands around them.
    pub(crate) fn holds(&self, mail: Option<usize>, date: Option<&str>) -> bool {
        if let Some(only) = &self.only
            && !mail.is_some_and(|mail| only.contains(&mail))
        {
            return false;
        }
        let Some((from, to, noon)) = self.days else {
            return true;
        };
        let Some(day) = date.and_then(day_number) else {
            return !crate::plant("undated-mails-left-out");
        };
        let time = i128::from(day) * DAY + noon;
        from.is_none_or(|from| time >= from) && to.is_none_or(|to| time <= to)
    }

    /// The parts of a mailbox's text that are asked for: its mails, and what stands around them.
    pub(crate) fn parts(
        &self,
        text: &str,
        breaks: &[usize],
        heads: &[MailHead<'_>],
    ) -> Vec<Range<usize>> {
        let starts = std::iter::once(0).chain(breaks.iter().copied());
        let ends = breaks.iter().copied().chain([text.len()]);
        starts
            .zip(ends)
            .enumerate()
            .filter(|(at, _)| {
                let mail = at.checked_sub(1);
                self.holds(mail, mail.and_then(|n| heads.get(n)?.date))
            })
            .map(|(_, (start, end))| start..end)
            .filter(|part| !part.is_empty())
            .collect()
    }

    /// The text with every other part blank, each byte and line where it was.
    pub(crate) fn only(text: &str, parts: &[Range<usize>]) -> String {
        let mut out = String::with_capacity(text.len());
        let blank = |out: &mut String, part: &str| {
            out.extend(part.bytes().map(|b| if b == b'\n' { '\n' } else { ' ' }));
        };
        let mut at = 0;
        for part in parts {
            blank(&mut out, &text[at..part.start]);
            out.push_str(&text[part.clone()]);
            at = part.end;
        }
        blank(&mut out, &text[at..]);
        out
    }

    /// Whether a passage is mostly of these parts, or has one of them whole.
    pub(crate) fn speaks(parts: &[Range<usize>], passage: &Range<usize>) -> bool {
        let shared = |part: &Range<usize>| {
            part.end
                .min(passage.end)
                .saturating_sub(part.start.max(passage.start))
        };
        parts.iter().map(shared).sum::<usize>() * 2 > passage.len()
            || parts
                .iter()
                .any(|part| passage.start <= part.start && part.end <= passage.end)
    }
}

/// Days since 1970 of `YYYY-MM-DD`.
fn day_number(date: &str) -> Option<i64> {
    let mut parts = date.split('-').map(str::parse::<i64>);
    let (year, month, day) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let (year, month) = if month < 3 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let days = 365 * year + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    Some(days + (153 * month + 2) / 5 + day - 719_469)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_has_its_number() {
        for (date, day) in [
            ("1970-01-01", Some(0)),
            ("2000-02-29", Some(11_016)),
            ("2024-03-01", Some(19_783)),
            ("1969-12-31", Some(-1)),
            ("2024-13-01", None),
            ("2024-00-10", None),
            ("2024-01", None),
        ] {
            assert_eq!(day_number(date), day, "{date}");
        }
    }

    #[test]
    fn what_is_not_asked_for_is_blank_and_all_else_stands_where_it_stood() {
        let text = "Äpfel\nalt\nBirnen\nneu\nAnhang";
        let parts = std::slice::from_ref(&(11..22));
        let only = Asked::only(text, parts);
        assert_eq!(only.len(), text.len());
        assert_eq!(only, "      \n   \nBirnen\nneu\n      ");
        assert_eq!(&only[11..22], &text[11..22]);
        assert!(Asked::speaks(parts, &(8..20)) && Asked::speaks(parts, &(0..text.len())));
        assert!(!Asked::speaks(parts, &(0..14)));
    }
}
