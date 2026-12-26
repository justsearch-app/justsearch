//! Character-reference states from WHATWG HTML §13.2.5.72–80. Never expands a DTD.
use crate::web_named::NAMED;

pub(super) fn c1(n: u32) -> u32 {
    const C1: [u32; 32] = [
        0x20ac, 0x81, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039,
        0x152, 0x8d, 0x17d, 0x8f, 0x90, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014,
        0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0x9d, 0x17e, 0x178,
    ];
    if (0x80..=0x9f).contains(&n) {
        C1[(n - 0x80) as usize]
    } else {
        n
    }
}
/// Returns the consumed bytes (including &) and decoded text. Unknown references stay literal.
fn reference(s: &str, xml: bool, attribute: bool) -> Option<(usize, String)> {
    let tail = s.strip_prefix('&')?;
    if let Some(num) = tail.strip_prefix('#') {
        let (radix, digits) = if num.starts_with(['x', 'X']) {
            (16, &num[1..])
        } else {
            (10, num)
        };
        let n = digits
            .bytes()
            .take_while(|b| {
                if radix == 16 {
                    b.is_ascii_hexdigit()
                } else {
                    b.is_ascii_digit()
                }
            })
            .count();
        if n == 0 {
            return None;
        }
        let semi = digits.as_bytes().get(n) == Some(&b';');
        if xml && !semi {
            return None;
        }
        let cp = u32::from_str_radix(&digits[..n], radix).unwrap_or(0x110000);
        let cp = if xml { cp } else { c1(cp) };
        let c = if cp == 0 {
            '\u{fffd}'
        } else {
            char::from_u32(cp).unwrap_or('\u{fffd}')
        };
        return Some((
            1 + tail.len() - digits.len() + n + usize::from(semi),
            c.to_string(),
        ));
    }
    // Longest match; no standard name exceeds 32 ASCII bytes. Work per & is constant.
    let n = tail
        .bytes()
        .take(32)
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b';')
        .count();
    for end in (1..=n).rev() {
        let name = &tail[..end];
        if xml && !name.ends_with(';') {
            continue;
        }
        if let Ok(i) = NAMED.binary_search_by_key(&name, |(k, _)| *k) {
            if attribute
                && !name.ends_with(';')
                && tail
                    .as_bytes()
                    .get(end)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'=')
            {
                return None;
            }
            return Some((end + 1, NAMED[i].1.to_owned()));
        }
    }
    None
}
pub(super) fn decode(s: &str, xml: bool, attribute: bool) -> (String, usize) {
    let mut out = String::with_capacity(s.len());
    let mut pos = 0;
    let mut unknown = 0;
    while let Some(i) = s[pos..].find('&') {
        let at = pos + i;
        out.push_str(&s[pos..at]);
        if let Some((n, value)) = reference(&s[at..], xml, attribute) {
            out.push_str(&value);
            pos = at + n;
        } else {
            out.push('&');
            pos = at + 1;
            if xml {
                unknown += 1;
            }
        }
    }
    out.push_str(&s[pos..]);
    (out, unknown)
}
