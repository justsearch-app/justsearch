//! UTC calendar conversion for the index's signed nanosecond timestamps.
const SECOND: i128 = 1_000_000_000;
const DAY: i128 = 86_400 * SECOND;

pub(crate) fn parse(text: &str, through_day: bool) -> Option<i128> {
    let b = text.as_bytes();
    if !matches!(b.len(), 10 | 20) || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let number = |bytes: &[u8]| {
        bytes.iter().try_fold(0i128, |n, &b| {
            b.is_ascii_digit().then(|| n * 10 + i128::from(b - b'0'))
        })
    };
    let year = number(&b[..4])?;
    let month = number(&b[5..7])?;
    let day = number(&b[8..10])?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 => 28 + i128::from(leap),
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return None,
    };
    if !(1..=days).contains(&day) {
        return None;
    }
    // Count days in Gregorian 400-year cycles starting in March.
    let year = year - i128::from(month < 3);
    let cycle = year.div_euclid(400);
    let year = year.rem_euclid(400);
    let month = if month < 3 { month + 9 } else { month - 3 };
    let days = cycle * 146_097 + year * 365 + year / 4 - year / 100 + (153 * month + 2) / 5 + day
        - 1
        - 719_468;
    if b.len() == 10 {
        return Some(days * DAY + if through_day { DAY - 1 } else { 0 });
    }
    if b[10] != b'T' || b[13] != b':' || b[16] != b':' || b[19] != b'Z' {
        return None;
    }
    let hour = number(&b[11..13])?;
    let minute = number(&b[14..16])?;
    let second = number(&b[17..19])?;
    (hour < 24 && minute < 60 && second < 60)
        .then_some(days * DAY + (hour * 3600 + minute * 60 + second) * SECOND)
}

pub(crate) fn format(nanos: i128) -> String {
    let days = nanos.div_euclid(DAY) + 719_468;
    let cycle = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = cycle * 400 + year + i128::from(month < 3);
    let second = nanos.rem_euclid(DAY) / SECOND;
    let (hour, minute, second) = (second / 3600, second / 60 % 60, second % 60);
    let fraction = nanos.rem_euclid(SECOND);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{fraction:09}Z")
}
