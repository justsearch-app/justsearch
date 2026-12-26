//! Lengths and colours as files write them.

/// A length in points. `bare` is what a number without a unit counts in; without it there has to
/// be one.
pub(crate) fn length(said: &str, bare: Option<f64>) -> Option<f64> {
    let said = said.trim();
    let split = said
        .find(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(said.len());
    let (n, unit) = said.split_at(split);
    let by = match unit {
        "" => bare?,
        "pt" => 1.0,
        "px" => 0.75,
        "in" => 72.0,
        "cm" => 72.0 / 2.54,
        "mm" => 7.2 / 2.54,
        "pc" | "pi" => 12.0,
        "emu" => 1.0 / 12_700.0,
        _ => return None,
    };
    let v = n.trim().parse::<f64>().ok()? * by;
    (v.is_finite() && v.abs() < 100_000.0).then_some(v)
}

/// Six digits: red, green and blue.
pub(crate) fn rgb(said: &str) -> Option<u32> {
    let sound = said.len() == 6 && said.bytes().all(|b| b.is_ascii_hexdigit());
    sound.then(|| u32::from_str_radix(said, 16).ok())?
}
/// Six digits after a `#`.
pub(crate) fn hash(said: &str) -> Option<u32> {
    rgb(said.trim().strip_prefix('#')?)
}

const NAMED: [(&str, u32); 43] = [
    ("black", 0),
    ("white", 0xff_ffff),
    ("red", 0xff_0000),
    ("green", 0x00_8000),
    ("blue", 0x00_00ff),
    ("yellow", 0xff_ff00),
    ("cyan", 0x00_ffff),
    ("aqua", 0x00_ffff),
    ("magenta", 0xff_00ff),
    ("fuchsia", 0xff_00ff),
    ("gray", 0x80_8080),
    ("grey", 0x80_8080),
    ("ltGray", 0xd3_d3d3),
    ("lightGray", 0xd3_d3d3),
    ("dkGray", 0xa9_a9a9),
    ("darkGray", 0xa9_a9a9),
    ("silver", 0xc0_c0c0),
    ("orange", 0xff_a500),
    ("purple", 0x80_0080),
    ("navy", 0x00_0080),
    ("maroon", 0x80_0000),
    ("teal", 0x00_8080),
    ("olive", 0x80_8000),
    ("lime", 0x00_ff00),
    ("brown", 0xa5_2a2a),
    ("pink", 0xff_c0cb),
    ("gold", 0xff_d700),
    ("indigo", 0x4b_0082),
    ("violet", 0xee_82ee),
    ("beige", 0xf5_f5dc),
    ("ivory", 0xff_fff0),
    ("tan", 0xd2_b48c),
    ("crimson", 0xdc_143c),
    ("coral", 0xff_7f50),
    ("salmon", 0xfa_8072),
    ("khaki", 0xf0_e68c),
    ("dkBlue", 0x00_008b),
    ("dkRed", 0x8b_0000),
    ("dkGreen", 0x00_6400),
    ("steelBlue", 0x46_82b4),
    ("skyBlue", 0x87_ceeb),
    ("ltBlue", 0xad_d8e6),
    ("whiteSmoke", 0xf5_f5f5),
];
pub(crate) fn named(said: &str) -> Option<u32> {
    NAMED.iter().find(|(k, _)| *k == said).map(|(_, v)| *v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_is_what_its_unit_makes_of_it() {
        for (said, points) in [
            ("1in", 72.0),
            (" 2.54 cm", 72.0),
            ("25.4mm", 72.0),
            ("96px", 72.0),
            ("6pc", 72.0),
            ("914400emu", 72.0),
            ("-3pt", -3.0),
        ] {
            let own = length(said, None).unwrap();
            assert!((own - points).abs() < 1e-9, "{said}: {own}");
        }
        assert_eq!(length("40", Some(0.05)), Some(2.0));
        for bad in ["40", "", "cm", "50%", "3 ells", "1e9in", "nan pt"] {
            assert_eq!(length(bad, None), None, "{bad}");
        }
    }

    #[test]
    fn a_colour_has_six_digits_or_a_name() {
        assert_eq!(rgb("1A2b3C"), Some(0x1a_2b3c));
        assert_eq!(hash(" #ff8000 "), Some(0xff_8000));
        assert_eq!(named("teal"), Some(0x00_8080));
        for bad in ["", "abc", "+12345", "12345g", "1234567", "äöü"] {
            assert_eq!(rgb(bad), None, "{bad}");
        }
        assert_eq!((hash("ff8000"), named("nothing")), (None, None));
    }
}
