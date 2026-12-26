//! Bounded streaming RFC-4180 CSV/TSV reader.

use crate::{Failure, Kind, Limits};
use jsr_record::{Mark, MarkKind};
use std::time::Instant;

pub const CSV_VERSION: &str = "2";
pub const TSV_VERSION: &str = "1";
pub const MAX_RECORD_BYTES: u64 = 1_048_576;
const MAX_WARNINGS: usize = 20;
const DEADLINE_STRIDE: usize = 4096;

pub(crate) struct TabularOutput {
    pub text: String,
    pub truncated: bool,
    pub warnings: Vec<String>,
    pub bounds: Vec<(String, u64)>,
    pub marks: Vec<Mark>,
    pub chars_cut: bool,
}

struct CharCap {
    text: String,
    chars: usize,
    max_chars: usize,
    chars_cut: bool,
}

impl CharCap {
    fn new(max_chars: usize) -> Self {
        Self {
            text: String::new(),
            chars: 0,
            max_chars,
            chars_cut: false,
        }
    }

    fn push_char(&mut self, c: char) -> bool {
        if self.chars >= self.max_chars {
            self.chars_cut = true;
            return false;
        }
        self.text.push(c);
        self.chars += 1;
        true
    }

    fn push_str(&mut self, s: &str) -> bool {
        if s.is_empty() {
            return true;
        }
        if self.chars >= self.max_chars {
            self.chars_cut = true;
            return false;
        }
        let room = self.max_chars - self.chars;
        if let Some((cut_byte, _)) = s.char_indices().nth(room) {
            if let Some(prefix) = s.get(..cut_byte) {
                self.text.push_str(prefix);
            }
            self.chars = self.max_chars;
            self.chars_cut = true;
            false
        } else {
            self.text.push_str(s);
            self.chars += s.chars().count();
            true
        }
    }
}

#[derive(Default)]
struct BoundedWarnings {
    lines: Vec<String>,
    total: usize,
}

impl BoundedWarnings {
    fn push(&mut self, message: impl Into<String>) {
        self.total += 1;
        if self.lines.len() < MAX_WARNINGS {
            self.lines.push(message.into());
        }
    }

    fn finish(mut self) -> Vec<String> {
        if self.total > MAX_WARNINGS {
            self.lines.push(format!(
                "malformed quote: {} further warnings ({} total)",
                self.total - MAX_WARNINGS,
                self.total
            ));
        }
        self.lines
    }
}

pub(crate) fn read(
    bytes: &[u8],
    kind: Kind,
    limits: &Limits,
    deadline: Instant,
    unicode: bool,
) -> Result<TabularOutput, Failure> {
    let fail = |reason: String| Failure {
        kind: Some(kind),
        reason,
    };
    if unicode {
        let decoded = std::str::from_utf8(bytes).map_err(|_| fail("invalid UTF-8".into()))?;
        let text = decoded.strip_prefix('\u{FEFF}').unwrap_or(decoded);
        parse(text, kind, limits, deadline)
    } else {
        let decoded = crate::plain::decode(bytes).ok_or_else(|| fail("binary content".into()))?;
        parse(&decoded, kind, limits, deadline)
    }
}

/// A literal `sep=;` is also a valid one-field comma CSV record. Only give it
/// special meaning when the next complete record has at least two fully quoted
/// semicolon fields: the semicolon after a closing quote rules out comma CSV.
/// Unmarked or ambiguous files retain their existing reading.
fn declared_semicolon(input: &str) -> Option<&str> {
    let tail = input.strip_prefix("sep=;")?;
    let body = tail
        .strip_prefix("\r\n")
        .or_else(|| tail.strip_prefix(['\r', '\n']))?;
    let bytes = body.as_bytes();
    let head = &bytes[..bytes.len().min(4096)];
    let mut at = 0;
    let mut fields = 0;
    loop {
        if head.get(at) != Some(&b'"') {
            return None;
        }
        at += 1;
        loop {
            at += head.get(at..)?.iter().position(|&b| b == b'"')? + 1;
            if head.get(at) != Some(&b'"') {
                break;
            }
            at += 1; // a doubled quote is part of this cell
        }
        fields += 1;
        match head.get(at) {
            Some(b';') => at += 1,
            Some(b'\r' | b'\n') if fields >= 2 => return Some(body),
            None if fields >= 2 && at == bytes.len() => return Some(body),
            _ => return None,
        }
    }
}

fn parse(
    input: &str,
    kind: Kind,
    limits: &Limits,
    deadline: Instant,
) -> Result<TabularOutput, Failure> {
    let fail = |reason: String| Failure {
        kind: Some(kind),
        reason,
    };
    let (input, delimiter) = if kind == Kind::Tsv {
        (input, b'\t')
    } else if let Some(body) = declared_semicolon(input) {
        (body, b';')
    } else {
        (input, b',')
    };
    let bound_name = format!("{}-record-bytes", kind.name());
    let b = input.as_bytes();
    let mut i = 0usize;
    let mut next_deadline_at = 0usize;
    let mut out = CharCap::new(limits.max_chars);
    let mut warnings = BoundedWarnings::default();
    let mut bounds = Vec::new();
    let mut truncated = false;
    let mut row_buf = String::new();
    let mut row_count = 0usize;

    while i < b.len() {
        if i >= next_deadline_at {
            if Instant::now() >= deadline {
                return Err(fail("time limit reached".into()));
            }
            next_deadline_at = i.saturating_add(DEADLINE_STRIDE);
        }
        row_buf.clear();
        let row_start = i;
        let mut field_idx = 0usize;
        let mut over_record = false;

        loop {
            if field_idx > 0 {
                row_buf.push('\t');
            }
            field_idx += 1;

            if b.get(i) == Some(&b'"') {
                i += 1;
                loop {
                    if (i - row_start) as u64 > MAX_RECORD_BYTES {
                        over_record = true;
                        break;
                    }
                    if i >= next_deadline_at {
                        if Instant::now() >= deadline {
                            return Err(fail("time limit reached".into()));
                        }
                        next_deadline_at = i.saturating_add(DEADLINE_STRIDE);
                    }
                    match b.get(i).copied() {
                        None => {
                            warnings.push("malformed quote: unclosed quoted field at end of input");
                            break;
                        }
                        Some(b'"') => {
                            if b.get(i + 1) == Some(&b'"') {
                                row_buf.push('"');
                                i += 2;
                            } else {
                                i += 1;
                                if let Some(next) = b.get(i).copied()
                                    && next != delimiter
                                    && next != b'\r'
                                    && next != b'\n'
                                {
                                    warnings.push(
                                        "malformed quote: unexpected characters after closing quote",
                                    );
                                    while let Some(c) = b.get(i).copied() {
                                        if c == delimiter || c == b'\r' || c == b'\n' {
                                            break;
                                        }
                                        if c == b'\t' {
                                            row_buf.push(' ');
                                            i += 1;
                                            if (i - row_start) as u64 > MAX_RECORD_BYTES {
                                                over_record = true;
                                                break;
                                            }
                                        } else {
                                            let run_start = i;
                                            while let Some(r) = b.get(i).copied() {
                                                if r == delimiter
                                                    || matches!(r, b'\r' | b'\n' | b'\t')
                                                {
                                                    break;
                                                }
                                                i += 1;
                                                if (i - row_start) as u64 > MAX_RECORD_BYTES {
                                                    over_record = true;
                                                    break;
                                                }
                                            }
                                            if over_record {
                                                break;
                                            }
                                            if let Some(chunk) = input.get(run_start..i) {
                                                row_buf.push_str(chunk);
                                            }
                                        }
                                    }
                                }
                                break;
                            }
                        }
                        Some(b'\r') => {
                            row_buf.push(' ');
                            if b.get(i + 1) == Some(&b'\n') {
                                i += 2;
                            } else {
                                i += 1;
                            }
                        }
                        Some(b'\n' | b'\t') => {
                            row_buf.push(' ');
                            i += 1;
                        }
                        Some(_) => {
                            let run_start = i;
                            while let Some(c) = b.get(i).copied() {
                                if matches!(c, b'"' | b'\r' | b'\n' | b'\t') {
                                    break;
                                }
                                i += 1;
                                if (i - row_start) as u64 > MAX_RECORD_BYTES {
                                    over_record = true;
                                    break;
                                }
                            }
                            if over_record {
                                break;
                            }
                            if let Some(chunk) = input.get(run_start..i) {
                                row_buf.push_str(chunk);
                            }
                        }
                    }
                }
            } else {
                loop {
                    if (i - row_start) as u64 > MAX_RECORD_BYTES {
                        over_record = true;
                        break;
                    }
                    if i >= next_deadline_at {
                        if Instant::now() >= deadline {
                            return Err(fail("time limit reached".into()));
                        }
                        next_deadline_at = i.saturating_add(DEADLINE_STRIDE);
                    }
                    match b.get(i).copied() {
                        None | Some(b'\r' | b'\n') => break,
                        Some(c) if c == delimiter => break,
                        Some(b'"') => {
                            warnings.push("malformed quote: unexpected quote in unquoted field");
                            row_buf.push('"');
                            i += 1;
                        }
                        Some(b'\t') => {
                            row_buf.push(' ');
                            i += 1;
                        }
                        Some(_) => {
                            let run_start = i;
                            while let Some(c) = b.get(i).copied() {
                                if c == delimiter || matches!(c, b'"' | b'\r' | b'\n' | b'\t') {
                                    break;
                                }
                                i += 1;
                                if (i - row_start) as u64 > MAX_RECORD_BYTES {
                                    over_record = true;
                                    break;
                                }
                            }
                            if over_record {
                                break;
                            }
                            if let Some(chunk) = input.get(run_start..i) {
                                row_buf.push_str(chunk);
                            }
                        }
                    }
                }
            }

            if over_record {
                break;
            }

            match b.get(i).copied() {
                Some(c) if c == delimiter => {
                    i += 1;
                    if (i - row_start) as u64 > MAX_RECORD_BYTES {
                        over_record = true;
                        break;
                    }
                }
                Some(b'\r') => {
                    i += 1;
                    if b.get(i) == Some(&b'\n') {
                        i += 1;
                    }
                    break;
                }
                Some(b'\n') => {
                    i += 1;
                    break;
                }
                _ => break,
            }
        }

        if over_record {
            bounds.push((bound_name, MAX_RECORD_BYTES));
            truncated = true;
            break;
        }

        if row_count > 0 && !out.push_char('\n') {
            truncated = true;
            break;
        }
        if !out.push_str(&row_buf) {
            truncated = true;
            break;
        }
        row_count += 1;
    }

    let mut marks = Vec::new();
    if !out.text.is_empty() {
        #[cfg(feature = "planted")]
        let drop_header = kind == Kind::Csv
            && std::env::var("JSR_PLANT").as_deref() == Ok("structured-csv-drops-header-mark");
        #[cfg(not(feature = "planted"))]
        let drop_header = false;
        if !drop_header {
            marks.push(Mark {
                offset: 0,
                kind: MarkKind::Heading(2),
            });
        }
    }

    Ok(TabularOutput {
        text: out.text,
        truncated: truncated || out.chars_cut,
        warnings: warnings.finish(),
        bounds,
        marks,
        chars_cut: out.chars_cut,
    })
}
