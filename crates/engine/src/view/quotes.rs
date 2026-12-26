//! Exact-phrase delimiters in a query. Never change document words or byte offsets.

/// Recognize a whole question built only from complete multiword phrases in
/// the same typographic style. Keep ordinary prose and mixed syntax alone.
fn framed(q: &str, allow_straight: bool) -> Option<(&str, [char; 2])> {
    let q = q.trim();
    let pair = match q.chars().next()? {
        '"' if allow_straight => ['"', '"'],
        '“' => ['“', '”'],
        '„' => ['„', '“'],
        '«' => ['«', '»'],
        _ => return None,
    };
    let mut rest = q;
    loop {
        let (body, tail) = rest.strip_prefix(pair[0])?.split_once(pair[1])?;
        if body.contains(['"', '“', '”', '„', '«', '»']) {
            return None;
        }
        let mut count = 0u8;
        jsr_tokenize::for_each(body, |_, _| count = (count + 1).min(2));
        if count < 2 {
            return None;
        }
        if tail.is_empty() {
            return Some((q, pair));
        }
        rest = tail.trim_start();
        if rest.len() == tail.len() {
            return None;
        }
    }
}

/// A straight delimiter still suppresses filename and typing expansions even when unfinished.
pub fn has_query_quotes(q: &str) -> bool {
    q.contains('"') || framed(q, false).is_some()
}

/// A deliberate alternate question, only when every delimiter frames real
/// multiword text. Leave ordinary prose, unfinished input and punctuation alone.
pub fn without_phrase_quotes(q: &str) -> Option<String> {
    let (text, pair) = framed(q, true)?;
    Some(text.replace(pair, ""))
}

pub(super) fn parts(q: &str) -> impl Iterator<Item = &str> {
    // Split only after validation; punctuation marks elsewhere have not become operators.
    let mut styled = framed(q, false).map(|(text, pair)| text.split(pair));
    let mut ordinary = q.split('"');
    std::iter::from_fn(move || match &mut styled {
        Some(parts) => parts.next(),
        None => ordinary.next(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deliberate_trial_removes_only_complete_whole_question_wrappers() {
        for q in [
            r#""copper bowl" "green dye""#,
            "“copper bowl” “green dye”",
            "„copper bowl“ „green dye“",
            "«copper bowl» «green dye»",
        ] {
            assert_eq!(
                without_phrase_quotes(q).as_deref(),
                Some("copper bowl green dye")
            );
        }
        assert_eq!(
            without_phrase_quotes("  «l’artiste et l’encre»  ").as_deref(),
            Some("l’artiste et l’encre")
        );
        for q in [
            r#"a "copper bowl""#,
            r#""copper bowl" x"#,
            r#""unfinished"#,
            r#""one""#,
            r#""a b""c d""#,
            r#""a b", "c d""#,
            "«a b» “c d”",
            r#""“a b”""#,
            "bare words",
            "copper’s shelf",
            "«! ?»",
        ] {
            assert!(without_phrase_quotes(q).is_none(), "{q}");
        }
    }

    #[test]
    fn complete_outer_pairs_only() {
        let spans = |q: &str| parts(q).map(str::to_owned).collect::<Vec<_>>();
        for q in [
            "\"Birne und Seil\"",
            "“Birne und Seil”",
            "„Birne und Seil“",
            "«Birne und Seil»",
        ] {
            assert_eq!(spans(q), ["", "Birne und Seil", ""], "{q}");
            assert!(has_query_quotes(q));
        }
        assert_eq!(
            spans(" \t«\u{202f}deux mots\u{202f}»\n"),
            ["", "\u{202f}deux mots\u{202f}", ""]
        );
        assert_eq!(spans("“courier’s parcel”"), ["", "courier’s parcel", ""]);
        for q in [
            "»Birne und Seil«",
            "«single»",
            "«! ?»",
            "12″ shelf",
            "courier’s parcel",
            "a 12” shelf",
            "“cedar pulley",
            "cedar pulley”",
            "„wrong pair”",
            "say “cedar pulley” now",
            "«first» «second»",
            "«an “inner” quote»",
            "« »",
        ] {
            assert_eq!(spans(q), [q], "{q}");
            assert!(!has_query_quotes(q), "{q}");
        }
        for q in [
            "before \"part\" after",
            "“outer \"inner\" quote”",
            "unfinished \"",
        ] {
            assert_eq!(spans(q), q.split('"').collect::<Vec<_>>());
        }
    }
    #[test]
    fn separate_multiword_groups_keep_their_whitespace_and_source_order() {
        let spans = |q: &str| parts(q).map(str::to_owned).collect::<Vec<_>>();
        let straight = spans("\"silver hoop\"\t\"green émail\"\n\"truss ring\"");
        for styled in [
            "“silver hoop”\t“green émail”\n“truss ring”",
            "„silver hoop“\t„green émail“\n„truss ring“",
            "«silver hoop»\t«green émail»\n«truss ring»",
        ] {
            assert_eq!(spans(styled), straight);
            assert!(has_query_quotes(styled));
        }
        for ordinary in [
            "“jade brush”“red tassel”",
            "«jade brush», «red tassel»",
            "“jade brush” and “red tassel”",
            "„jade brush“ «red tassel»",
            "“jade brush” “one”",
            "“jade brush” “red tassel",
            "“jade brush” tail",
            "a “jade brush” “red tassel”",
        ] {
            assert_eq!(spans(ordinary), [ordinary]);
            assert!(!has_query_quotes(ordinary));
        }
    }
}
