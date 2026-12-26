use crate::{Hash, plant};
use jsr_record::checksum;
use std::ops::Range;

pub const CUT_VERSION: u32 = 1;
const MAX_WORDS: usize = 200;
pub const MAX_PASSAGE_BYTES: usize = 4096;

/// The installed cut version. The two K7 test builds use version 2.
pub fn cut_version() -> u32 {
    if plant("meaning-cut-raised-same") || plant("meaning-cut-raised-moved") {
        CUT_VERSION + 1
    } else {
        CUT_VERSION
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Passage {
    pub range: Range<usize>,
    pub text: String,
    pub hash: Hash,
}

pub struct Cut<'a> {
    rest: &'a str,
    offset: usize,
    words: usize,
}

/// Cut the UTF-8 `text` part of a served record into model inputs and source byte ranges.
pub fn cut(text: &str) -> Cut<'_> {
    Cut {
        rest: text,
        offset: 0,
        words: MAX_WORDS - usize::from(plant("meaning-cut-raised-moved")),
    }
}

impl Iterator for Cut<'_> {
    type Item = Passage;

    fn next(&mut self) -> Option<Self::Item> {
        let mut text = String::new();
        let mut start = self.offset;
        let mut end = start;
        for _ in 0..self.words {
            let rest = self.rest.trim_start_matches(whitespace);
            if rest.is_empty() {
                self.rest = rest;
                break;
            }
            self.offset += self.rest.len() - rest.len();
            self.rest = rest;
            // Inspect at most one bounded word piece. A continuation starts at the same
            // boundary on the next iteration, without scanning the whole word ahead.
            let mut bound = rest.len().min(MAX_PASSAGE_BYTES);
            while !rest.is_char_boundary(bound) {
                bound -= 1;
            }
            let size = rest[..bound].find(whitespace).unwrap_or(bound);
            if text.is_empty() {
                start = self.offset;
            } else {
                if text.len() + 1 + size > MAX_PASSAGE_BYTES {
                    break;
                }
                text.push(' ');
            }
            text.push_str(&rest[..size]);
            self.rest = &rest[size..];
            self.offset += size;
            end = self.offset;
        }
        if text.is_empty() {
            return None;
        }
        Some(Passage {
            range: start..end,
            hash: checksum(text.as_bytes()),
            text,
        })
    }
}

fn whitespace(c: char) -> bool {
    c.is_whitespace()
        || (matches!(c, '\u{001c}'..='\u{001f}') && !plant("meaning-cut-python-space-omitted"))
}
