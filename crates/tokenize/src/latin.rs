//! Search-side alternatives for an ASCII Latin letter. The words written to
//! an index, their bytes, and exact matching are unchanged.
use std::sync::OnceLock;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

fn base(c: char) -> Option<u8> {
    // These common letters with a stroke have no canonical Unicode
    // decomposition. They are alternatives for an unmarked *query* only.
    let stroke = match c {
        'đ' => 'd',
        'ł' => 'l',
        'ø' => 'o',
        'ħ' => 'h',
        'ŧ' => 't',
        'ƶ' => 'z',
        'ƀ' => 'b',
        'ɨ' => 'i',
        // Turkish dotless i.
        'ı' => 'i',
        _ => '\0',
    };
    if stroke != '\0' {
        return Some(stroke as u8);
    }
    if !c.is_lowercase() {
        return None;
    }
    let mut buffer = [0; 4];
    let mut d = c.encode_utf8(&mut buffer).nfd();
    let first = d.next()?;
    (first.is_ascii_lowercase() && d.all(is_combining_mark)).then_some(first as u8)
}
/// Per-letter choices in stored word order. Never fold digits, punctuation,
/// non-Latin lookalikes or entire personal names. In particular æ is not a,
/// and German ß/ss, ä/ae etc. keep their own already established route.
pub fn unmarked_latin_letter(c: u8) -> Option<&'static [char]> {
    if !c.is_ascii_lowercase() {
        return None;
    }
    static LETTERS: OnceLock<[Vec<char>; 26]> = OnceLock::new();
    let letters = LETTERS.get_or_init(|| {
        let mut a: [Vec<char>; 26] = std::array::from_fn(|i| vec![(b'a' + i as u8) as char]);
        // Latin-1, Latin Extended A/B, IPA extensions (stroked i), Latin
        // Extended Additional, C, D and E. Other scripts are never candidates.
        for (start, end) in [
            (0xc0, 0x024f),
            (0x0250, 0x02af),
            (0x1e00, 0x1eff),
            (0x2c60, 0x2c7f),
            (0xa720, 0xa7ff),
            (0xab30, 0xab6f),
        ] {
            for k in start..=end {
                if let Some(ch) = char::from_u32(k)
                    && let Some(b) = base(ch)
                {
                    a[(b - b'a') as usize].push(ch)
                }
            }
        }
        a
    });
    Some(&letters[(c - b'a') as usize])
}

/// The word with every mark taken off its letters, if each letter is Latin
/// and has a plain form (`Málaga` gives `malaga`, `Łódź` gives `lodz`). The
/// German umlauts and ß keep their written-out route; here ü is u like any mark.
pub fn unmarked(word: &str) -> Option<String> {
    word.chars().map(|c| base(c).map(char::from)).collect()
}

/// An initial Dj can stand for Đ. Require that exact letter in the
/// dictionary, even when later letters also lost their marks.
pub fn initial_dj(word: &str) -> Option<Vec<&'static [char]>> {
    let rest = word.strip_prefix("dj")?;
    if rest.len() < 2 || !rest.bytes().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    let mut columns = vec![&['đ'][..]];
    columns.extend(rest.bytes().filter_map(unmarked_latin_letter));
    Some(columns)
}

/// Every way to read some of a word's "dj" as Đ (at most three places), each
/// read place requiring that exact letter, the other letters as in
/// [`unmarked_latin_letter`]: "djordjevic" can be Đorđević, Đordjević or Djorđević.
pub fn dj_spellings(word: &str) -> Vec<Vec<&'static [char]>> {
    if !word.bytes().all(|c| c.is_ascii_lowercase()) {
        return Vec::new();
    }
    let places: Vec<usize> = word.match_indices("dj").map(|(i, _)| i).take(3).collect();
    let mut all = Vec::new();
    for chosen in 1u32..(1 << places.len()) {
        let mut columns = Vec::new();
        let mut i = 0;
        let bytes = word.as_bytes();
        while i < bytes.len() {
            if let Some(k) = places.iter().position(|&p| p == i)
                && chosen & (1 << k) != 0
            {
                columns.push(&['đ'][..]);
                i += 2;
            } else {
                columns.extend(unmarked_latin_letter(bytes[i]));
                i += 1;
            }
        }
        if columns.len() >= 3 {
            all.push(columns);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basic_latin_input_offers_canonical_and_common_stroked_latin_not_lookalikes() {
        for (b, c) in [
            (b's', 'š'),
            (b'c', 'č'),
            (b'c', 'ć'),
            (b'd', 'đ'),
            (b'z', 'ż'),
            (b'o', 'ø'),
            (b'a', 'ầ'),
            (b'e', 'é'),
            (b'l', 'ł'),
        ] {
            assert!(unmarked_latin_letter(b).is_some_and(|v| v.binary_search(&c).is_ok()));
        }
        for b in b'a'..=b'z' {
            let a = unmarked_latin_letter(b).unwrap();
            assert_eq!(a[0], b as char);
            assert!(a.windows(2).all(|s| s[0] < s[1]));
        }
        assert!(!unmarked_latin_letter(b'a').unwrap().contains(&'а'));
        assert!(!unmarked_latin_letter(b'o').unwrap().contains(&'0'));
        assert!(unmarked_latin_letter(b'8').is_none());
        assert!(unmarked_latin_letter(b'i').unwrap().contains(&'ı'));
    }
    #[test]
    fn a_word_loses_its_marks_only_when_every_letter_has_a_plain_form() {
        assert_eq!(unmarked("málaga").as_deref(), Some("malaga"));
        assert_eq!(unmarked("łódź").as_deref(), Some("lodz"));
        assert_eq!(unmarked("kırmızı").as_deref(), Some("kirmizi"));
        assert_eq!(unmarked("nguyễn").as_deref(), Some("nguyen"));
        assert_eq!(unmarked("cafe").as_deref(), Some("cafe"));
        assert_eq!(unmarked("smørrebrød").as_deref(), Some("smorrebrod"));
        assert_eq!(unmarked("æble"), None);
        assert_eq!(unmarked("straße"), None);
        assert_eq!(unmarked("москва"), None);
        assert_eq!(unmarked("a1"), None);
    }
    #[test]
    fn each_dj_of_a_word_can_stand_for_stroked_d() {
        let all = dj_spellings("djordjevic");
        assert_eq!(all.len(), 3);
        assert!(all.iter().all(|c| c.iter().any(|col| *col == ['đ'])));
        assert_eq!(all.iter().map(Vec::len).collect::<Vec<_>>(), [9, 9, 8]);
        assert!(dj_spellings("dorde").is_empty());
        assert!(dj_spellings("dj").is_empty());
    }
}
