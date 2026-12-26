//! What stands within a line: emphasis, code, links and what only looks like them.
use super::{BREAK, FAR};
use crate::form::web::{emphasis, hides, is_block};
use crate::form::{BOLD, CODE, ITALIC, LINK, PICTURE, STRUCK, Span};
use crate::{
    Limits, web_entities,
    web_tokens::{Token, Tokens},
};
use std::collections::HashMap;

pub enum Piece {
    Text(String, u8),
    /// Signs of emphasis not used up yet.
    Signs(char, usize),
}

pub struct Inline<'a> {
    text: &'a str,
    pieces: Vec<Piece>,
    /// From and to which piece a style reaches.
    ranges: Vec<(usize, usize, u8)>,
    waiting: HashMap<char, Vec<usize>>,
    brackets: Vec<(usize, bool)>,
    open: [usize; 5],
    hidden: String,
    /// Elements whose end does not follow, so that none is looked for twice.
    endless: Vec<String>,
}

/// The words with their emphasis, and those the note itself hides.
pub fn inline(text: &str) -> (Vec<Span>, String) {
    let mut inline = Inline {
        text,
        pieces: Vec::new(),
        ranges: Vec::new(),
        waiting: HashMap::new(),
        brackets: Vec::new(),
        open: [0; 5],
        hidden: String::new(),
        endless: Vec::new(),
    };
    inline.read();
    let hidden = std::mem::take(&mut inline.hidden);
    (inline.spans(), hidden)
}

impl Inline<'_> {
    fn base(&self) -> u8 {
        [BOLD, ITALIC, CODE, LINK, STRUCK]
            .iter()
            .zip(self.open)
            .filter(|(_, n)| *n > 0)
            .fold(0, |all, (bit, _)| all | bit)
    }
    fn put(&mut self, text: &str, style: u8) {
        let style = style | self.base();
        // The bracket that may open a link stays a piece of its own.
        let free = self
            .brackets
            .last()
            .is_none_or(|(at, _)| *at + 1 < self.pieces.len());
        if free
            && let Some(Piece::Text(last, had)) = self.pieces.last_mut()
            && *had == style
        {
            last.push_str(text);
        } else {
            self.pieces.push(Piece::Text(text.into(), style));
        }
    }

    fn read(&mut self) {
        let text = self.text;
        // For each length of a run of ` where the next ones stand, so that none is looked for twice.
        let mut ticks: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut at = 0;
        while let Some(next) = text[at..].find('`') {
            let start = at + next;
            let n = text[start..].bytes().take_while(|b| *b == b'`').count();
            ticks.entry(n).or_default().push(start);
            at = start + n;
        }
        ticks.values_mut().for_each(|all| all.reverse());
        let mut at = 0;
        while at < text.len() {
            let rest = &text[at..];
            let plain = rest
                .find(['`', '*', '_', '~', '[', ']', '!', '<', '\\'])
                .unwrap_or(rest.len());
            if plain > 0 {
                let words = web_entities::decode(&rest[..plain], false, false).0;
                self.put(&words, 0);
                at += plain;
                continue;
            }
            let c = rest.chars().next().unwrap_or_default();
            at += match c {
                '`' => {
                    let n = rest.bytes().take_while(|b| *b == b'`').count();
                    let ends = ticks.entry(n).or_default();
                    while ends.last().is_some_and(|end| *end < at + n) {
                        ends.pop();
                    }
                    if let Some(end) = ends.last().copied() {
                        let code = text[at + n..end].replace(BREAK, " ");
                        let bare = code.strip_prefix(' ').and_then(|c| c.strip_suffix(' '));
                        self.put(bare.unwrap_or(&code), CODE);
                        end + n - at
                    } else {
                        self.put(&rest[..n], 0);
                        n
                    }
                }
                '\\' => {
                    let sign = rest[1..].chars().next().filter(char::is_ascii_punctuation);
                    match sign {
                        Some(sign) => {
                            self.put(sign.encode_utf8(&mut [0; 4]), 0);
                            2
                        }
                        None => {
                            self.put("\\", 0);
                            1
                        }
                    }
                }
                '*' | '_' | '~' => self.signs(at, c),
                '!' if !rest.starts_with("![") => {
                    self.put("!", 0);
                    1
                }
                '[' | '!' => self.opens(rest, c == '!'),
                ']' => self.closes(rest),
                '<' => self.tag(rest),
                _ => {
                    self.put(c.encode_utf8(&mut [0; 4]), 0);
                    c.len_utf8()
                }
            };
        }
    }

    fn signs(&mut self, at: usize, c: char) -> usize {
        let text = self.text;
        let n = text[at..].chars().take_while(|x| *x == c).count();
        let before = text[..at].chars().next_back().unwrap_or(' ');
        let after = text[at + n..].chars().next().unwrap_or(' ');
        let word = |c: char| c.is_alphanumeric();
        let mut opens = !after.is_whitespace() && !(c == '_' && word(before));
        let mut closes = !before.is_whitespace() && !(c == '_' && word(after));
        if c == '~' && n < 2 {
            (opens, closes) = (false, false);
        }
        let here = self.pieces.len();
        let mut left = n;
        if closes {
            let waiting = self.waiting.entry(c).or_default();
            while left > 0
                && let Some(from) = waiting.last().copied()
            {
                let Some(Piece::Signs(_, had)) = self.pieces.get_mut(from) else {
                    waiting.pop();
                    continue;
                };
                let used = (*had).min(left).min(2);
                *had -= used;
                left -= used;
                if *had == 0 {
                    waiting.pop();
                }
                let style = match (c, used) {
                    ('~', _) => STRUCK,
                    (_, 2) => BOLD,
                    _ => ITALIC,
                };
                self.ranges.push((from, here, style));
            }
        }
        self.pieces.push(Piece::Signs(c, left));
        if opens && left > 0 {
            self.waiting.entry(c).or_default().push(here);
        }
        n
    }

    fn opens(&mut self, rest: &str, picture: bool) -> usize {
        let from = usize::from(picture);
        // [[A note]] and ![[a picture.png]], as some note programs write them.
        if rest[from..].starts_with("[[") {
            let near = &rest[from + 2..];
            let end = near
                .char_indices()
                .take(300)
                .find(|(i, _)| near[*i..].starts_with("]]"))
                .map(|(i, _)| i);
            if let Some(end) = end {
                let name = near[..end].rsplit('|').next().unwrap_or_default();
                self.put(name, if picture { PICTURE } else { LINK });
                return from + 2 + end + 2;
            }
        }
        self.brackets.push((self.pieces.len(), picture));
        self.pieces
            .push(Piece::Text(rest[..=from].into(), self.base()));
        from + 1
    }

    fn closes(&mut self, rest: &str) -> usize {
        let Some((from, picture)) = self.brackets.pop() else {
            self.put("]", 0);
            return 1;
        };
        let after = &rest[1..];
        let address = if after.starts_with('(') {
            bracketed(after, '(', ')')
        } else if after.starts_with('[') {
            bracketed(after, '[', ']')
        } else {
            None
        };
        let Some(address) = address else {
            self.put("]", 0);
            return 1;
        };
        let empty = from + 1 == self.pieces.len();
        self.pieces[from] = Piece::Text(String::new(), 0);
        if picture && empty {
            let name = address.split([' ', '?', '#']).next().unwrap_or_default();
            let name: String = name
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or_default()
                .chars()
                .take(80)
                .collect();
            self.pieces.push(Piece::Text(name, 0));
        }
        self.ranges.push((
            from,
            self.pieces.len(),
            if picture { PICTURE } else { LINK },
        ));
        // What follows is a piece of its own, outside the link.
        self.pieces.push(Piece::Text(String::new(), 0));
        1 + address.len() + 2
    }

    fn tag(&mut self, rest: &str) -> usize {
        if rest.starts_with("<!--") {
            return rest.find("-->").map_or(rest.len(), |n| n + 3);
        }
        let end = rest
            .char_indices()
            .take(FAR)
            .skip(1)
            .find(|(_, c)| matches!(c, '<' | '>'))
            .filter(|(_, c)| *c == '>')
            .map(|(i, _)| i);
        let Some(end) = end else {
            self.put("<", 0);
            return 1;
        };
        let inside = &rest[1..end];
        if !inside.contains([' ', BREAK]) && (inside.contains("://") || inside.contains('@')) {
            self.put(inside, LINK);
            return end + 1;
        }
        let (ends, inside) = match inside.strip_prefix('/') {
            Some(inside) => (true, inside),
            None => (false, inside),
        };
        let name: String = inside
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_lowercase();
        if !ends && let Some(length) = self.away(rest, end + 1, &name) {
            return length;
        }
        if !ends && self.endless.contains(&name) {
            self.put("<", 0);
            return 1;
        }
        if let Some(kind) = emphasis(&name) {
            self.open[kind] = if ends {
                self.open[kind].saturating_sub(1)
            } else {
                self.open[kind] + 1
            };
        } else if name == "br" {
            self.put("\x0b", 0);
        } else if !(is_block(&name)
            || matches!(
                name.as_str(),
                "span"
                    | "sub"
                    | "sup"
                    | "u"
                    | "mark"
                    | "small"
                    | "big"
                    | "font"
                    | "img"
                    | "picture"
                    | "source"
                    | "abbr"
                    | "q"
                    | "ins"
                    | "wbr"
            ))
        {
            // Not a tag a note uses, so it is what somebody wrote: "a <Name> here".
            self.put("<", 0);
            return 1;
        }
        end + 1
    }

    /// How far an element reaches that shows nothing of its words: a script, a style, or one the
    /// note hides. Somebody who only writes about a <script> tag has no end of it.
    fn away(&mut self, rest: &str, start: usize, name: &str) -> Option<usize> {
        let program = matches!(name, "script" | "style");
        let hidden = || {
            let mut tokens = Tokens::with_all_attrs(&rest[..start]);
            matches!(tokens.next(&Limits::default()), Ok(Some(Token::Tag(tag))) if hides(&tag))
        };
        if crate::hidden::plant("note-script-shown")
            || self.endless.iter().any(|n| n == name)
            || !(program || rest[..start].contains(' ') && hidden())
        {
            return None;
        }
        let (mut open, mut at) = (1, start);
        while let Some(next) = rest[at..].find('<') {
            at += next + 1;
            let inside = &rest[at..];
            let ends = inside.starts_with('/');
            let word = inside.strip_prefix('/').unwrap_or(inside);
            let same = word
                .get(..name.len())
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
                && !word[name.len()..].starts_with(|c: char| c.is_ascii_alphanumeric());
            if !same || program && !ends {
                continue;
            }
            open = if ends { open - 1 } else { open + 1 };
            if open == 0 {
                if !program {
                    self.hide(&rest[start..at - 1]);
                }
                return Some(at + inside.find('>').map_or(inside.len(), |n| n + 1));
            }
        }
        if program {
            self.endless.push(name.into());
            return None;
        }
        self.hide(&rest[start..]);
        Some(rest.len())
    }

    /// Without the tags between the hidden words.
    fn hide(&mut self, text: &str) {
        self.hidden.push(' ');
        let mut within = false;
        for c in text.chars() {
            match c {
                '<' => within = true,
                '>' if within => within = false,
                BREAK => self.hidden.push(' '),
                c if !within => self.hidden.push(c),
                _ => {}
            }
        }
    }

    fn spans(self) -> Vec<Span> {
        let mut turns: Vec<[i32; 6]> = vec![[0; 6]; self.pieces.len() + 1];
        for (from, to, style) in self.ranges {
            let bit = style.trailing_zeros() as usize;
            turns[from][bit] += 1;
            turns[to.min(self.pieces.len())][bit] -= 1;
        }
        let mut now = [0; 6];
        let mut spans = Vec::new();
        for (piece, turn) in self.pieces.into_iter().zip(turns) {
            for (n, by) in now.iter_mut().zip(turn) {
                *n += by;
            }
            let bits = (0..6)
                .filter(|i| now[*i] > 0)
                .fold(0, |all, i| all | 1 << i);
            let (text, style) = match piece {
                Piece::Text(text, style) => (text, style),
                Piece::Signs(c, left) => (c.to_string().repeat(left), 0),
            };
            // A break is a piece of its own for the one who writes the line.
            let mut rest = text.as_str();
            while let Some(at) = rest.find(BREAK) {
                spans.push(Span {
                    text: rest[..=at].into(),
                    style: style | bits,
                });
                rest = &rest[at + 1..];
            }
            if !rest.is_empty() {
                spans.push(Span {
                    text: rest.into(),
                    style: style | bits,
                });
            }
        }
        spans
    }
}

/// What stands between these signs at the start of `text`, on one line and not too long.
pub fn bracketed(text: &str, open: char, close: char) -> Option<&str> {
    let mut depth = 0;
    for (i, c) in text.char_indices().take(FAR) {
        if c == open {
            depth += 1;
            if depth > 8 {
                return None;
            }
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(&text[1..i]);
            }
        } else if c == BREAK {
            return None;
        }
    }
    None
}
