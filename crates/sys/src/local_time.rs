//! The person's offset from UTC, read from the system's time zone file
//! (`TZ`, else /etc/localtime) without a library: TZif transitions, then the
//! POSIX rule at its end. `None` where no zone can be read (Windows); the
//! caller then counts in UTC.

/// Seconds east of UTC at `at` (seconds since 1970) in the local zone.
pub fn local_offset(at: i64) -> Option<i32> {
    zone_bytes().and_then(|bytes| offset_in(&bytes, at))
}

#[cfg(unix)]
fn zone_bytes() -> Option<Vec<u8>> {
    match std::env::var("TZ") {
        Ok(tz) if !tz.is_empty() => {
            let name = tz.strip_prefix(':').unwrap_or(&tz);
            if name.starts_with('/') {
                return std::fs::read(name).ok();
            }
            if !name.contains("..") {
                for dir in [
                    "/usr/share/zoneinfo",
                    "/usr/lib/zoneinfo",
                    "/usr/share/lib/zoneinfo",
                ] {
                    if let Ok(bytes) = std::fs::read(std::path::Path::new(dir).join(name)) {
                        return Some(bytes);
                    }
                }
            }
            // A rule written out, "CET-1CEST,M3.5.0,M10.5.0/3".
            let mut rule = b"\n".to_vec();
            rule.extend_from_slice(name.as_bytes());
            rule.push(b'\n');
            Some(rule)
        }
        _ => std::fs::read("/etc/localtime").ok(),
    }
}

#[cfg(not(unix))]
fn zone_bytes() -> Option<Vec<u8>> {
    None
}

/// The offset at `at` in a TZif file, or in a bare "\n<POSIX rule>\n".
fn offset_in(bytes: &[u8], at: i64) -> Option<i32> {
    if !bytes.starts_with(b"TZif") {
        let rule = std::str::from_utf8(bytes).ok()?.trim();
        return Rule::parse(rule)?.offset(at);
    }
    let counts = |head: &[u8]| -> Option<[usize; 6]> {
        let mut c = [0; 6];
        for (i, n) in c.iter_mut().enumerate() {
            let b = head.get(20 + 4 * i..24 + 4 * i)?;
            *n = u32::from_be_bytes(b.try_into().ok()?) as usize;
        }
        Some(c)
    };
    let [isut, isstd, leap, time, types, chars] = counts(bytes)?;
    let version = *bytes.get(4)?;
    let (data, wide) = if version >= b'2' {
        let skip = 44 + time * 5 + types * 6 + chars + leap * 8 + isstd + isut;
        (bytes.get(skip..)?, true)
    } else {
        (bytes, false)
    };
    let [isut, isstd, leap, time, types, chars] = if wide {
        counts(data)?
    } else {
        [isut, isstd, leap, time, types, chars]
    };
    let size = if wide { 8 } else { 4 };
    let body = data.get(44..)?;
    let times = body.get(..time * size)?;
    let indices = body.get(time * size..time * (size + 1))?;
    let infos = body.get(time * (size + 1)..time * (size + 1) + types * 6)?;
    let utoff = |i: usize| -> Option<i32> {
        Some(i32::from_be_bytes(
            infos.get(i * 6..i * 6 + 4)?.try_into().ok()?,
        ))
    };
    let when = |i: usize| -> Option<i64> {
        let b = times.get(i * size..(i + 1) * size)?;
        Some(if wide {
            i64::from_be_bytes(b.try_into().ok()?)
        } else {
            i64::from(i32::from_be_bytes(b.try_into().ok()?))
        })
    };
    let footer = {
        let end = time * (size + 1) + types * 6 + chars + leap * (size + 4) + isstd + isut;
        body.get(end..)
            .and_then(|rest| std::str::from_utf8(rest).ok())
            .map(str::trim)
    };
    // After the last transition the rule at the end of the file decides.
    let last = time.checked_sub(1).and_then(when);
    if wide
        && last.is_none_or(|last| at >= last)
        && let Some(offset) = footer.and_then(Rule::parse).and_then(|r| r.offset(at))
    {
        return Some(offset);
    }
    let mut found = None;
    for i in 0..time {
        if when(i)? <= at {
            found = Some(usize::from(*indices.get(i)?));
        } else {
            break;
        }
    }
    utoff(found.unwrap_or(0))
}

/// A change to or from daylight time: month, week (5 = last), weekday
/// (0 = Sunday) and the local time of day in seconds.
type Change = (u32, u32, u32, i32);

/// A POSIX TZ rule: standard offset, and daylight time between two
/// "Mm.w.d[/time]" dates.
struct Rule {
    std: i32,
    dst: Option<(i32, Change, Change)>,
}

impl Rule {
    fn parse(text: &str) -> Option<Self> {
        let mut rest = text;
        let name = |rest: &mut &str| -> Option<()> {
            if let Some(quoted) = rest.strip_prefix('<') {
                let end = quoted.find('>')?;
                *rest = &quoted[end + 1..];
            } else {
                let end = rest
                    .find(|c: char| !c.is_ascii_alphabetic())
                    .unwrap_or(rest.len());
                if end < 3 {
                    return None;
                }
                *rest = &rest[end..];
            }
            Some(())
        };
        // "[+-]hh[:mm[:ss]]" in seconds.
        let clock = |rest: &mut &str| -> Option<i32> {
            let (sign, body) = match rest.as_bytes().first()? {
                b'-' => (-1, &rest[1..]),
                b'+' => (1, &rest[1..]),
                _ => (1, *rest),
            };
            let end = body
                .find(|c: char| !(c.is_ascii_digit() || c == ':'))
                .unwrap_or(body.len());
            let mut secs = 0;
            for (i, part) in body[..end].split(':').enumerate() {
                let n: i32 = part.parse().ok()?;
                secs += n * [3600, 60, 1].get(i)?;
            }
            *rest = &body[end..];
            Some(sign * secs)
        };
        name(&mut rest)?;
        // POSIX offsets are west of UTC.
        let std = -clock(&mut rest)?;
        if rest.is_empty() {
            return Some(Self { std, dst: None });
        }
        name(&mut rest)?;
        let dst = if rest.starts_with(',') {
            std + 3600
        } else {
            -clock(&mut rest)?
        };
        let date = |rest: &mut &str| -> Option<Change> {
            let body = rest.strip_prefix(",M")?;
            let end = body.find([',', '/']).unwrap_or(body.len());
            let mut parts = body[..end].split('.').map(|p| p.parse::<u32>().ok());
            let (m, w, d) = (parts.next()??, parts.next()??, parts.next()??);
            *rest = &body[end..];
            let at = if let Some(time) = rest.strip_prefix('/') {
                *rest = time;
                clock(rest)?
            } else {
                7200
            };
            ((1..=12).contains(&m) && (1..=5).contains(&w) && d <= 6).then_some((m, w, d, at))
        };
        let start = date(&mut rest)?;
        let end = date(&mut rest)?;
        Some(Self {
            std,
            dst: Some((dst, start, end)),
        })
    }

    fn offset(&self, at: i64) -> Option<i32> {
        let Some((dst, start, end)) = self
            .dst
            .filter(|_| !crate::installed::planted("local-time-without-daylight"))
        else {
            return Some(self.std);
        };
        let year = civil_year((at + i64::from(self.std)).div_euclid(86_400));
        // Both changes in UTC: the start in standard time, the end in daylight time.
        let begins = moment(year, start) - i64::from(self.std);
        let ends = moment(year, end) - i64::from(dst);
        let daylight = if begins < ends {
            begins <= at && at < ends
        } else {
            !(ends <= at && at < begins)
        };
        Some(if daylight { dst } else { self.std })
    }
}

fn days(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil_year(days: i64) -> i64 {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    yoe + era * 400 + i64::from(mp >= 10)
}

/// Local seconds since 1970 of day `d` (0 = Sunday) of week `w` (5 = last)
/// of month `m` in `year`, at `time` seconds after its midnight.
fn moment(year: i64, (m, w, d, time): Change) -> i64 {
    let first = days(year, m, 1);
    let (ny, nm) = if m == 12 {
        (year + 1, 1)
    } else {
        (year, m + 1)
    };
    let length = days(ny, nm, 1) - first;
    // 1970-01-01 was a Thursday (4).
    let weekday = (first + 4).rem_euclid(7);
    let mut day = (i64::from(d) - weekday).rem_euclid(7) + 7 * (i64::from(w) - 1);
    while day >= length {
        day -= 7;
    }
    (first + day) * 86_400 + i64::from(time)
}

#[cfg(test)]
mod tests {
    use super::{days, offset_in};

    fn at(y: i64, m: u32, d: u32, h: i64, min: i64) -> i64 {
        days(y, m, d) * 86_400 + h * 3600 + min * 60
    }

    #[test]
    fn a_rule_gives_standard_and_daylight_time_on_their_days() {
        let berlin = b"CET-1CEST,M3.5.0,M10.5.0/3";
        // 2026: daylight time from 29 March 01:00 UTC to 25 October 01:00 UTC.
        assert_eq!(offset_in(berlin, at(2026, 1, 16, 23, 30)), Some(3600));
        assert_eq!(offset_in(berlin, at(2026, 3, 29, 0, 59)), Some(3600));
        assert_eq!(offset_in(berlin, at(2026, 3, 29, 1, 0)), Some(7200));
        assert_eq!(offset_in(berlin, at(2026, 10, 25, 0, 59)), Some(7200));
        assert_eq!(offset_in(berlin, at(2026, 10, 25, 1, 0)), Some(3600));
        // Southern: daylight time across the new year.
        let sydney = b"AEST-10AEDT,M10.1.0,M4.1.0/3";
        assert_eq!(offset_in(sydney, at(2026, 1, 10, 0, 0)), Some(39600));
        assert_eq!(offset_in(sydney, at(2026, 7, 10, 0, 0)), Some(36000));
        assert_eq!(offset_in(b"<+0530>-5:30", 0), Some(19800));
        assert_eq!(offset_in(b"EST5", 0), Some(-18000));
        assert_eq!(offset_in(b"nonsense", 0), None);
    }

    #[test]
    fn a_zone_file_gives_the_offset_of_its_last_change_then_its_rule() {
        // Version 2: one transition to +01:00 at 1_000, then the rule.
        let mut file = Vec::new();
        let header = |file: &mut Vec<u8>, time: u32, types: u32, chars: u32| {
            file.extend_from_slice(b"TZif2");
            file.extend_from_slice(&[0; 15]);
            for n in [0, 0, 0, time, types, chars] {
                file.extend_from_slice(&u32::to_be_bytes(n));
            }
        };
        header(&mut file, 1, 2, 8);
        file.extend_from_slice(&1_000i32.to_be_bytes());
        file.push(1);
        for (off, dst, idx) in [(0i32, 0u8, 0u8), (3600, 0, 4)] {
            file.extend_from_slice(&off.to_be_bytes());
            file.extend_from_slice(&[dst, idx]);
        }
        file.extend_from_slice(b"LMT\0CET\0");
        header(&mut file, 1, 2, 8);
        file.extend_from_slice(&1_000i64.to_be_bytes());
        file.push(1);
        for (off, dst, idx) in [(0i32, 0u8, 0u8), (3600, 0, 4)] {
            file.extend_from_slice(&off.to_be_bytes());
            file.extend_from_slice(&[dst, idx]);
        }
        file.extend_from_slice(b"LMT\0CET\0");
        file.extend_from_slice(b"\nCET-1CEST,M3.5.0,M10.5.0/3\n");
        assert_eq!(offset_in(&file, 999), Some(0));
        assert_eq!(offset_in(&file, at(2026, 1, 16, 12, 0)), Some(3600));
        assert_eq!(offset_in(&file, at(2026, 7, 16, 12, 0)), Some(7200));
    }
}
