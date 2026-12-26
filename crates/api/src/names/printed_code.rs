//! A remembered compact identifier, not general punctuation removal.
//! Preserve every letter, number and leading zero of the recorded label.
pub(super) fn separator(c: char) -> bool {
    matches!(c, '-' | '_' | '–' | '‐' | '‑')
}
pub(super) fn separator_or_space(c: char) -> bool {
    c == ' ' || separator(c)
}

pub(super) struct Code<'a> {
    prefix: &'a str,
    digits: &'a str,
}
impl<'a> Code<'a> {
    pub(super) fn from_question(q: &'a str) -> Option<Self> {
        if q.len() > 22 || !q.is_ascii() {
            return None;
        }
        let split = q.bytes().position(|b| b.is_ascii_digit())?;
        let (prefix, digits) = q.split_at(split);
        ((2..=6).contains(&prefix.len())
            && (4..=16).contains(&digits.len())
            && prefix.bytes().all(|b| b.is_ascii_alphabetic())
            && digits.bytes().all(|b| b.is_ascii_digit()))
        .then_some(Self { prefix, digits })
    }
    fn matches(&self, token: &str) -> bool {
        if token.len() <= self.prefix.len() || !token.is_char_boundary(self.prefix.len()) {
            return false;
        }
        let (prefix, n) = token.split_at(self.prefix.len());
        if !prefix.eq_ignore_ascii_case(self.prefix) {
            return false;
        }
        let tail = n.strip_prefix(separator_or_space).unwrap_or(n);
        let mut lengths = [0; 6];
        let mut groups = 0;
        let mut rest = self.digits;
        for g in tail.split(separator_or_space) {
            if groups == lengths.len() || g.is_empty() || !g.bytes().all(|c| c.is_ascii_digit()) {
                return false;
            }
            let Some(r) = rest.strip_prefix(g) else {
                return false;
            };
            rest = r;
            lengths[groups] = g.len();
            groups += 1;
        }
        let date_like =
            groups == 3 && matches!(&lengths[..3], [4, 1..=2, 1..=2] | [1..=2, 1..=2, 4]);
        (groups >= 2 || tail.len() != n.len()) && rest.is_empty() && !date_like
    }
    pub(super) fn tokens<'b>(&'b self, stem: &'b str) -> impl Iterator<Item = &'b str> {
        // A space normally ends a label, except before another numeric
        // group. Apply the same boundary to dashed and spaced spellings.
        stem.char_indices().filter_map(move |(start, c)| {
            let (before, candidate) = stem.split_at(start);
            if !c.is_ascii_alphabetic()
                || before.ends_with(char::is_alphanumeric)
                || !candidate
                    .get(..self.prefix.len())?
                    .eq_ignore_ascii_case(self.prefix)
            {
                return None;
            }
            let spaced = candidate[self.prefix.len()..].starts_with(' ');
            if (spaced && jsr_engine::plant("typed-skips-spaced-code"))
                || (!spaced
                    && before
                        .trim_end_matches(separator)
                        .ends_with(char::is_alphanumeric))
            {
                return None;
            }
            let mut end = candidate.len();
            for (at, ch) in candidate.char_indices() {
                if ch.is_alphanumeric() || separator(ch) {
                    continue;
                }
                let rest = &candidate[at..];
                if !ch.is_whitespace()
                    || !rest.trim_start().starts_with(|c: char| c.is_ascii_digit())
                    || (!spaced && jsr_engine::plant("typed-stops-at-space"))
                {
                    end = at;
                    break;
                }
                // Refuse ambiguous gaps instead of ending the label early.
                if ch != ' ' || rest[1..].starts_with(char::is_whitespace) {
                    return None;
                }
            }
            let token = candidate[..end].trim_end_matches(separator);
            self.matches(token).then_some(token)
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_complete_printed_code_keeps_its_digits_order_and_zeroes() {
        let q = Code::from_question("kt48971").unwrap();
        for yes in ["KT-48-971", "KT48-971", "KT_48_971"] {
            assert!(q.matches(yes), "{yes}")
        }
        for no in [
            "KT-48-9710",
            "KT-48-97",
            "KT-04-8971",
            "XT-48-971",
            "KT-48-972",
            "XKT-48-971",
            "KT-48--971",
            "KT-48-971A",
            "KT-48.971",
        ] {
            assert!(!q.matches(no), "{no}")
        }
        for no in [
            "48971",
            "K1",
            "2026-03-07",
            "KT-48-971",
            "12B345",
            "KΤ48971",
        ] {
            assert!(Code::from_question(no).is_none(), "{no}")
        }
        assert!(
            !Code::from_question("LOG20260307")
                .unwrap()
                .matches("LOG-2026-03-07")
        );
        assert!(
            !Code::from_question("LOG07032026")
                .unwrap()
                .matches("LOG-07-03-2026")
        );
    }
}
