//! XML 1.0 lexical checks not performed by the streaming tokenizer. DTD subsets
//! are opaque: no declarations or resources are loaded, and unknown entities stay literal.
use crate::Error;
use quick_xml::events::BytesStart;

pub(super) fn malformed(why: &str) -> Error {
    Error::Xml(why.into())
}
pub(super) fn character(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
}
fn start(c: char) -> bool {
    matches!(c, ':' | '_' | 'A'..='Z' | 'a'..='z'
        | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}' | '\u{f8}'..='\u{2ff}'
        | '\u{370}'..='\u{37d}' | '\u{37f}'..='\u{1fff}' | '\u{200c}'..='\u{200d}'
        | '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}' | '\u{3001}'..='\u{d7ff}'
        | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}' | '\u{10000}'..='\u{effff}')
}
pub(super) fn name(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(start) && chars.all(|c| start(c)
        || matches!(c, '-' | '.' | '0'..='9' | '\u{b7}' | '\u{300}'..='\u{36f}' | '\u{203f}'..='\u{2040}'))
}
pub(super) fn whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}
pub(super) fn reference(s: &str) -> Result<(), Error> {
    let valid = if let Some(n) = s.strip_prefix('#') {
        let (radix, digits) = n.strip_prefix('x').map_or((10, n), |n| (16, n));
        !digits.is_empty()
            && digits.bytes().all(|b| {
                if radix == 16 {
                    b.is_ascii_hexdigit()
                } else {
                    b.is_ascii_digit()
                }
            })
            && u32::from_str_radix(digits, radix)
                .ok()
                .and_then(char::from_u32)
                .is_some_and(character)
    } else {
        name(s)
    };
    if valid {
        Ok(())
    } else {
        Err(malformed("invalid XML reference"))
    }
}
pub(super) fn attribute(s: &str) -> Result<(), Error> {
    if s.contains('<') {
        return Err(malformed("< in XML attribute"));
    }
    let mut rest = s;
    while let Some((_, tail)) = rest.split_once('&') {
        let (r, tail) = tail
            .split_once(';')
            .ok_or_else(|| malformed("unclosed XML reference"))?;
        reference(r)?;
        rest = tail;
    }
    Ok(())
}
pub(super) fn declaration(s: &str) -> Result<(), Error> {
    let tag = BytesStart::from_content(s, 3);
    let mut previous = 0;
    for a in tag.attributes() {
        let a = a.map_err(|e| malformed(&e.to_string()))?;
        let order = match a.key.as_ref() {
            "version" if a.value == "1.0" => 1,
            "encoding"
                if a.value.starts_with(|c: char| c.is_ascii_alphabetic())
                    && a.value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) =>
            {
                2
            }
            "standalone" if matches!(a.value.as_ref(), "yes" | "no") => 3,
            _ => return Err(malformed("invalid XML declaration")),
        };
        if order <= previous || (previous == 0 && order != 1) {
            return Err(malformed("invalid XML declaration order"));
        }
        previous = order;
    }
    if previous == 0 {
        return Err(malformed("missing XML version"));
    }
    Ok(())
}
