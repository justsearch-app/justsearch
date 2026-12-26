//! Evidence for a display tie, not another way to match or rank files.
use jsr_engine::{CitedLine, Location, SourceSpan};

/// The searcher's existing whole-phrase classifier supplies `complete_phrases`.
/// Strip only the outer pair. Separate phrases still contain punctuation and
/// cannot be treated as one complete saved cell.
pub fn literal(question: &str, complete_phrases: bool) -> Option<&str> {
    let q = question.trim();
    let value = if complete_phrases {
        let mut wrapped = q.chars();
        let opener = wrapped.next()?;
        wrapped.next_back()?;
        let body = wrapped.as_str();
        if opener == '«' {
            // French typography can pad its delimiters with nonbreaking space.
            body.trim_matches(['\u{00a0}', '\u{202f}'])
        } else {
            body
        }
    } else {
        // Preserve the established ASCII single-word and unquoted cases.
        q.strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(q)
    };
    (!value.is_empty() && value.chars().all(|c| c.is_alphanumeric() || c == ' ')).then_some(value)
}

pub fn matches(value: &str, line: &CitedLine, source: &SourceSpan) -> bool {
    if !matches!(source.location, Location::Cell { whole: true, .. })
        || line.offset.is_some()
        || !line.focus.is_some_and(|at| source.range.contains(&at))
    {
        return false;
    }
    let Some(start) = source.range.start.checked_sub(line.start) else {
        return false;
    };
    let Some(end) = source.range.end.checked_sub(line.start) else {
        return false;
    };
    line.text.get(start..end).is_some_and(|s| {
        s == value
            || s.chars()
                .flat_map(char::to_lowercase)
                .eq(value.chars().flat_map(char::to_lowercase))
    })
}

/// A short quoted-result excerpt can label two to four *known complete*
/// cells. A tab alone is not a cell boundary (a cell can itself contain a tab).
/// If even one byte is unexplained, retain the ordinary excerpt instead.
pub fn short_row(line: &CitedLine) -> Option<Vec<(&str, &str)>> {
    if line.offset.is_some()
        || line.unseen.is_some()
        || line.text.len() > 120
        || !(2..=4).contains(&line.sources.len())
    {
        return None;
    }
    let focus = line.focus?;
    let mut fields = Vec::new();
    let mut cursor = 0;
    let mut sheet_name: Option<&str> = None;
    let mut focus_in_cell = false;
    for source in &line.sources {
        let Location::Cell {
            sheet,
            cell,
            whole: true,
        } = &source.location
        else {
            return None;
        };
        if sheet_name.is_some_and(|s| s != sheet) || fields.iter().any(|&(c, _)| c == cell.as_str())
        {
            return None;
        }
        sheet_name = Some(sheet);
        if !fields.is_empty() {
            if line.text.as_bytes().get(cursor) != Some(&b'\t') {
                return None;
            }
            cursor += 1;
        }
        if source.range.start.checked_sub(line.start)? != cursor {
            return None;
        }
        let end = source.range.end.checked_sub(line.start)?;
        let value = line.text.get(cursor..end)?;
        if value.is_empty() {
            return None;
        }
        focus_in_cell |= source.range.contains(&focus);
        fields.push((cell.as_str(), value));
        cursor = end;
    }
    (cursor == line.text.len() && focus_in_cell).then_some(fields)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn question_value(q: &str) -> Option<&str> {
        literal(q, jsr_engine::without_phrase_quotes(q).is_some())
    }

    #[test]
    fn only_a_real_single_phrase_can_describe_one_cell() {
        for q in [
            "Grüne Erde",
            "\"Grüne Erde\"",
            "“Grüne Erde”",
            "„Grüne Erde“",
            "«Grüne Erde»",
            "«\u{a0}Grüne Erde\u{a0}»",
            "«\u{202f}Grüne Erde\u{202f}»",
        ] {
            assert_eq!(question_value(q), Some("Grüne Erde"), "{q}");
        }
        assert_eq!(question_value("\"Grün\""), Some("Grün"));
        assert_eq!(question_value("“Grüne  Erde”"), Some("Grüne  Erde"));
        assert_eq!(question_value("“ Grüne Erde ”"), Some(" Grüne Erde "));
        for q in [
            "“Grün”",
            "“Grüne Erde",
            "“Grüne Erde\"",
            "“Grüne Erde“",
            "“Grüne Erde” “Blauer Staub”",
            "\"Grüne Erde\" \"Blauer Staub\"",
            "«Grüne Erde» Blau",
            "“Grüne–Erde Blau”",
            "“Grüne\u{202f}Erde”",
        ] {
            assert_eq!(question_value(q), None, "{q}");
        }
    }

    #[test]
    fn short_row_preserves_cell_text_and_requires_the_recorded_boundaries() {
        let source = |cell: &str, start, end| SourceSpan {
            range: start..end,
            location: Location::Cell {
                sheet: "Bill".into(),
                cell: cell.into(),
                whole: true,
            },
        };
        let mut line = CitedLine {
            start: 20,
            focus: Some(21),
            sources: vec![source("B7", 20, 25), source("C7", 26, 32)],
            line: 12,
            text: "Grün\t\tNebel".into(),
            offset: None,
            unseen: None,
        };
        // One tab is part of the second cell: no third address may be invented.
        assert_eq!(
            short_row(&line),
            Some(vec![("B7", "Grün"), ("C7", "\tNebel")])
        );
        line.focus = Some(25);
        assert!(short_row(&line).is_none());
        line.focus = Some(21);
        line.sources[1] = source("C7", 27, 32);
        assert!(short_row(&line).is_none());
        line.sources[1] = source("B7", 26, 32);
        assert!(short_row(&line).is_none());
        line.sources[1] = source("C7", 26, 32);
        line.offset = Some(5);
        assert!(short_row(&line).is_none());
        line.offset = None;
        if let Location::Cell { whole, .. } = &mut line.sources[1].location {
            *whole = false;
        }
        assert!(short_row(&line).is_none());
    }

    #[test]
    fn only_a_complete_located_value_at_the_actual_match_breaks_a_display_tie() {
        let mut line = CitedLine {
            start: 130,
            focus: Some(140),
            sources: vec![],
            line: 4,
            text: "Dépot\tMarten Pier".into(),
            offset: None,
            unseen: None,
        };
        let mut source = SourceSpan {
            range: 137..148,
            location: Location::Cell {
                sheet: "Return".into(),
                cell: "B4".into(),
                whole: true,
            },
        };
        for s in ["Marten Pier", "marten pier", "\"Marten Pier\""] {
            assert!(matches(question_value(s).unwrap(), &line, &source));
        }
        for s in ["\"Marten\" Pier", "Marten*", "-Marten"] {
            assert!(question_value(s).is_none());
        }
        for s in ["Marten", "Marten Pier West", "Dépot Marten Pier"] {
            assert!(!matches(question_value(s).unwrap(), &line, &source));
        }
        line.text = "Dépot\tÄhren Steg".into();
        source.range.end = source.range.start + "Ähren Steg".len();
        assert!(matches("ähren steg", &line, &source));
        assert!(!matches("ahren steg", &line, &source));
        line.text = "Dépot\tMarten Pier".into();
        source.range = 137..148;
        line.focus = Some(130);
        assert!(!matches("Marten Pier", &line, &source));
        line.focus = Some(140);
        line.offset = Some(15);
        assert!(!matches("Marten Pier", &line, &source));
        line.offset = None;
        source.location = Location::Cell {
            sheet: "Return".into(),
            cell: "B4".into(),
            whole: false,
        };
        assert!(!matches("Marten Pier", &line, &source));
    }
}
