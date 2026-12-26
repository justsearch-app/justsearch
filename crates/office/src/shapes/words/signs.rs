//! Fonts made of signs: which character of every other font each of theirs is.

pub(crate) fn sign_font(name: &str) -> bool {
    [
        "Wingdings",
        "Wingdings 2",
        "Wingdings 3",
        "Webdings",
        "Symbol",
        "Monotype Sorts",
        "ZapfDingbats",
    ]
    .contains(&name)
}

/// What a sign of an old sign font looks like, as a character every computer has.
pub(crate) fn known_signs(text: &str, font: &str) -> String {
    let wing = font.starts_with("Wingdings") || font == "Monotype Sorts" || font == "ZapfDingbats";
    let table: &[(char, char)] = match font {
        "Wingdings" => &[
            ('l', '●'),
            ('n', '■'),
            ('m', '❍'),
            ('o', '□'),
            ('p', '❐'),
            ('q', '❑'),
            ('r', '❒'),
            ('s', '⬧'),
            ('t', '⧫'),
            ('u', '◆'),
            ('v', '❖'),
            ('w', '⬥'),
            ('§', '▪'),
            ('¨', '◻'),
            ('Ø', '➢'),
            ('ü', '✔'),
            ('û', '✘'),
            ('à', '→'),
            ('ß', '←'),
            ('á', '↑'),
            ('â', '↓'),
            ('è', '➔'),
            ('ð', '⇨'),
            ('ó', '⬄'),
            ('F', '☞'),
            ('J', '☺'),
            ('L', '☹'),
            ('K', '😐'),
            ('±', '◎'),
            ('¡', '○'),
            ('¤', '◉'),
            ('Ÿ', '•'),
            ('ž', '·'),
            ('þ', '☑'),
            ('ý', '☒'),
            ('«', '★'),
            ('(', '☎'),
            ('*', '✉'),
            ('!', '✏'),
            ('ê', '➘'),
            ('é', '➚'),
            ('ï', '⇦'),
            ('N', '☠'),
            ('R', '☼'),
            ('T', '❄'),
            ('E', '☜'),
            ('G', '☝'),
            ('H', '☟'),
            ('¬', '✬'),
            ('¯', '✭'),
            ('°', '⌖'),
            ('P', '⚐'),
            ('O', '⚐'),
        ],
        "Wingdings 2" => &[
            ('P', '✓'),
            ('O', '✗'),
            ('—', '●'),
            ('¡', '◻'),
            ('£', '☐'),
            ('R', '☑'),
            ('˜', '●'),
        ],
        "Wingdings 3" => &[
            ('}', '▶'),
            ('u', '▶'),
            ('t', '◀'),
            ('g', '→'),
            ('f', '←'),
            ('p', '▲'),
            ('q', '▼'),
            ('Ž', '▶'),
        ],
        "Webdings" => &[
            ('4', '▶'),
            ('3', '◀'),
            ('a', '✔'),
            ('r', '✖'),
            ('g', '■'),
            ('n', '●'),
            ('=', '■'),
        ],
        "Symbol" => &[
            ('·', '•'),
            ('a', 'α'),
            ('b', 'β'),
            ('g', 'γ'),
            ('d', 'δ'),
            ('e', 'ε'),
            ('z', 'ζ'),
            ('h', 'η'),
            ('q', 'θ'),
            ('i', 'ι'),
            ('k', 'κ'),
            ('l', 'λ'),
            ('m', 'μ'),
            ('n', 'ν'),
            ('x', 'ξ'),
            ('p', 'π'),
            ('r', 'ρ'),
            ('s', 'σ'),
            ('t', 'τ'),
            ('u', 'υ'),
            ('f', 'φ'),
            ('c', 'χ'),
            ('y', 'ψ'),
            ('w', 'ω'),
            ('G', 'Γ'),
            ('D', 'Δ'),
            ('Q', 'Θ'),
            ('L', 'Λ'),
            ('X', 'Ξ'),
            ('P', 'Π'),
            ('S', 'Σ'),
            ('F', 'Φ'),
            ('Y', 'Ψ'),
            ('W', 'Ω'),
            ('®', '→'),
            ('¬', '←'),
            ('\u{ad}', '↑'),
            ('¯', '↓'),
            ('Þ', '⇒'),
            ('Û', '⇔'),
            ('£', '≤'),
            ('³', '≥'),
            ('¹', '≠'),
            ('»', '≈'),
            ('´', '×'),
            ('±', '±'),
            ('¥', '∞'),
            ('Ö', '√'),
            ('å', '∑'),
            ('ò', '∫'),
            ('¶', '∂'),
            ('Ñ', '∇'),
            ('Î', '∈'),
            ('º', '≡'),
            ('°', '°'),
            ('-', '−'),
        ],
        _ => &[],
    };
    text.chars()
        .map(|c| {
            let low = match c {
                '\u{f020}'..='\u{f0ff}' => win(c as u32 - 0xf000),
                '\u{80}'..='\u{9f}' if wing => win(c as u32),
                c => c,
            };
            if let Some((_, to)) = table.iter().find(|(from, _)| *from == low) {
                *to
            } else if low == c || low.is_control() {
                if low.is_control() || wing && !c.is_whitespace() && c.is_ascii() {
                    '•'
                } else {
                    c
                }
            } else if wing || !low.is_ascii() {
                '•'
            } else {
                low
            }
        })
        .collect()
}

/// The characters of Windows that Latin-1 has no letter for.
pub fn win(v: u32) -> char {
    match v {
        0x97 => '—',
        0x98 => '˜',
        0x9e => 'ž',
        0x9f => 'Ÿ',
        0x8e => 'Ž',
        v => char::from_u32(v).unwrap_or('•'),
    }
}
