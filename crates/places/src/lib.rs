//! Which town a position is near, and the names people give that town.
//!
//! Second layer: no other workspace part, no file access, no network. The data is built once by
//! `tools/places_pack.py` and compiled in (README).
use std::collections::BTreeMap;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

static POINTS: &[u8] = include_bytes!("../data/points.bin");
static NAMES: &[u8] = include_bytes!("../data/names.bin");
/// Bytes of one place in `POINTS`: longitude, latitude, id.
const POINT: usize = 12;
/// Rows of one degree of latitude, from the south.
const ROWS: usize = 180;
/// Farther from every settlement than this, a position has no town.
pub const MAX_KM: f64 = 60.0;
/// No block of names is larger once unpacked (the largest has 1.2 MB in the
/// file of 22 December 2026); more means a damaged program.
const MAX_BLOCK: usize = 8 << 20;

/// The settlement nearest to a position, and how far its centre is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Near {
    /// Its GeoNames number, the same in every version of the data.
    pub id: u32,
    /// Whole kilometres.
    pub km: u32,
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    let b: [u8; 4] = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(b))
}

/// The place `n` in `POINTS`, as degrees and id.
fn point(n: usize) -> Option<(f64, f64, u32)> {
    let at = ROWS * 4 + n * POINT;
    let degrees = |at| number(POINTS, at).map(|v| f64::from(v.cast_signed()) / 1e4);
    Some((degrees(at)?, degrees(at + 4)?, number(POINTS, at + 8)?))
}

/// The settlement nearest to a position in degrees, within `MAX_KM`. None
/// for a position off the globe, and for exactly 0, 0, which cameras write
/// for "unknown".
pub fn nearest(lat: f64, lon: f64) -> Option<Near> {
    if !(-90.0..=90.0).contains(&lat)
        || !(-180.0..=180.0).contains(&lon)
        || (lat.abs() < 1e-4 && lon.abs() < 1e-4)
    {
        return None;
    }
    let count = (POINTS.len() - ROWS * 4) / POINT;
    let row = |r: usize| -> usize {
        number(POINTS, r * 4)
            .filter(|_| r < ROWS)
            .map_or(count, |n| n as usize)
    };
    // Straight distance on a map drawn for this latitude: right to a few
    // metres in a kilometre at the distances that matter.
    let across = lat.to_radians().cos().max(0.01);
    let mut best: Option<(f64, u32)> = None;
    let home = (lat + 90.0).floor().clamp(0.0, 179.0) as i64;
    for r in home - 1..=home + 1 {
        let Ok(r) = usize::try_from(r) else { continue };
        if r >= ROWS {
            continue;
        }
        let (from, to) = (row(r), row(r + 1));
        // Its part of the row, and across the date line.
        for shift in [0.0, 360.0, -360.0] {
            let reach = MAX_KM / 111.2 / across;
            let (west, east) = (lon + shift - reach, lon + shift + reach);
            if east < -180.0 || west > 180.0 {
                continue;
            }
            let (mut low, mut high) = (from, to);
            while low < high {
                let middle = usize::midpoint(low, high);
                if point(middle)?.0 < west {
                    low = middle + 1;
                } else {
                    high = middle;
                }
            }
            for n in low..to {
                let (x, y, id) = point(n)?;
                if x > east {
                    break;
                }
                let km = ((x - lon - shift) * across).hypot(y - lat) * 111.2;
                if km <= MAX_KM && best.is_none_or(|(least, _)| km < least) {
                    best = Some((km, id));
                }
            }
        }
    }
    best.map(|(km, id)| Near {
        id,
        km: km.round() as u32,
    })
}

/// A name as it is compared: capitals without accents, "ß" as "SS", and
/// words separated by one space.
pub fn key(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut gap = false;
    for c in name.nfkd().filter(|&c| !is_combining_mark(c)) {
        if !c.is_alphanumeric() {
            // "L'Aquila" is asked for as "laquila" and "l aquila"; one form.
            gap |= !matches!(c, '\'' | '’' | '.');
            continue;
        }
        if gap && !out.is_empty() {
            out.push(' ');
        }
        gap = false;
        match c {
            'ø' | 'Ø' => out.push('O'),
            'ł' | 'Ł' => out.push('L'),
            'æ' | 'Æ' => out.push_str("AE"),
            'œ' | 'Œ' => out.push_str("OE"),
            'đ' | 'Đ' => out.push('D'),
            'ı' => out.push('I'),
            c => out.extend(c.to_uppercase()),
        }
    }
    out
}

/// A name with its umlauts written out, "Muenchen", when that differs.
fn written_out(name: &str) -> Option<String> {
    name.contains(['ä', 'ö', 'ü', 'Ä', 'Ö', 'Ü']).then(|| {
        let mut out = String::new();
        for c in name.nfc() {
            match c {
                'ä' | 'Ä' => out.push_str("ae"),
                'ö' | 'Ö' => out.push_str("oe"),
                'ü' | 'Ü' => out.push_str("ue"),
                c => out.push(c),
            }
        }
        key(&out)
    })
}

/// One settlement with every name it answers to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// The name shown: its own, or its city's for a quarter of a city.
    pub shown: String,
    /// Its country's name in English.
    pub country: String,
    /// The keys (`key`) of its own and its city's names.
    pub town: Vec<String>,
    /// The keys of its region, country, and the islands, lakes, seas and
    /// mountains it lies at.
    pub around: Vec<String>,
    /// South of the equator, where summer is in January.
    pub south: bool,
}

struct Row<'a> {
    part: bool,
    country: usize,
    region: Option<usize>,
    city: Option<u32>,
    areas: Vec<usize>,
    names: Vec<&'a str>,
}

fn row(line: &str) -> Option<(u32, Row<'_>)> {
    let mut f = line.split('\t');
    let id = f.next()?.parse().ok()?;
    Some((
        id,
        Row {
            part: f.next()? == "x",
            country: f.next()?.parse().ok()?,
            region: f.next()?.parse().ok(),
            city: f.next()?.parse().ok(),
            areas: f
                .next()?
                .split(',')
                .filter_map(|a| a.parse().ok())
                .collect(),
            names: f.next()?.split('|').collect(),
        },
    ))
}

/// Block `n` of `NAMES`, unpacked.
fn block(n: usize) -> Option<String> {
    let count = number(NAMES, 0)? as usize;
    if n >= count {
        return None;
    }
    let body = 4 + count * 8;
    let end = |n: usize| number(NAMES, 4 + n * 8 + 4).map(|e| body + e as usize);
    let from = if n == 0 { body } else { end(n - 1)? };
    let bytes = NAMES.get(from..end(n)?)?;
    String::from_utf8(miniz_oxide::inflate::decompress_to_vec_with_limit(bytes, MAX_BLOCK).ok()?)
        .ok()
}

/// The block holding `id`: the last one that starts at or before it.
fn block_of(id: u32) -> Option<usize> {
    let count = number(NAMES, 0)? as usize;
    (1..count)
        .take_while(|&n| number(NAMES, 4 + n * 8).is_some_and(|first| first <= id))
        .last()
}

fn keys(names: &[&str]) -> impl Iterator<Item = String> {
    names
        .iter()
        .flat_map(|name| std::iter::once(key(name)).chain(written_out(name)))
        .filter(|key| !key.is_empty())
        .collect::<Vec<_>>()
        .into_iter()
}

/// The names of the settlements `ids`, read together: only the blocks that
/// hold them are unpacked. A number the data does not know is left out.
pub fn places(ids: impl IntoIterator<Item = u32>) -> BTreeMap<u32, Place> {
    let mut wanted: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for id in ids {
        if let Some(n) = block_of(id) {
            wanted.entry(n).or_default().push(id);
        }
    }
    let mut out = BTreeMap::new();
    if wanted.is_empty() {
        return out;
    }
    let Some(head) = block(0) else { return out };
    let mut lists = head.lines().map(|line| {
        line.split(';')
            .map(|e| e.split('|').collect::<Vec<_>>())
            .collect::<Vec<_>>()
    });
    let countries = lists.next().unwrap_or_default();
    let regions = lists.next().unwrap_or_default();
    let areas = lists.next().unwrap_or_default();
    let mut cities: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut parts = Vec::new();
    for (n, mut ids) in wanted {
        ids.sort_unstable();
        ids.dedup();
        let Some(text) = block(n) else { continue };
        for (id, row) in text.lines().filter_map(row) {
            if ids.binary_search(&id).is_err() {
                continue;
            }
            // The country's code comes first in its list.
            let country = countries
                .get(row.country)
                .and_then(|c| c.get(1..))
                .unwrap_or_default();
            let region = row
                .region
                .and_then(|r| regions.get(r))
                .map_or(&[][..], Vec::as_slice);
            let mut around: Vec<String> = keys(country).chain(keys(region)).collect();
            for area in row.areas.iter().filter_map(|&a| areas.get(a)) {
                around.extend(keys(area));
            }
            around.sort();
            around.dedup();
            if let Some(city) = row.city {
                cities.entry(city).or_default().push(id);
            }
            if row.part {
                parts.push(id);
            }
            out.insert(
                id,
                Place {
                    shown: row.names.first().copied().unwrap_or_default().to_owned(),
                    country: country.first().copied().unwrap_or_default().to_owned(),
                    town: keys(&row.names).collect(),
                    around,
                    south: false,
                },
            );
        }
    }
    let mut blocks: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for &city in cities.keys() {
        if let Some(n) = block_of(city) {
            blocks.entry(n).or_default().push(city);
        }
    }
    for (n, wanted) in blocks {
        let Some(text) = block(n) else { continue };
        for (city, row) in text.lines().filter_map(row) {
            if !wanted.contains(&city) {
                continue;
            }
            for id in cities.get(&city).into_iter().flatten() {
                if let Some(place) = out.get_mut(id) {
                    place.town.extend(keys(&row.names));
                    if parts.contains(id) {
                        place.shown = row.names.first().copied().unwrap_or_default().to_owned();
                    }
                }
            }
        }
    }
    // The rows of points begin at the south pole.
    let equator = number(POINTS, ROWS / 2 * 4).unwrap_or_default() as usize;
    for (.., id) in (0..equator).map_while(point) {
        if let Some(place) = out.get_mut(&id) {
            place.south = true;
        }
    }
    for place in out.values_mut() {
        place.town.sort();
        place.town.dedup();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(lat: f64, lon: f64) -> Place {
        let near = nearest(lat, lon).unwrap();
        places([near.id]).remove(&near.id).unwrap()
    }

    #[test]
    fn a_town_is_south_of_the_equator_or_not() {
        for (lat, lon, south) in [
            (-33.8688, 151.2093, true),
            (-0.2299, -78.5249, true), // Quito
            (0.3476, 32.5825, false),  // Kampala
            (52.3667, 9.7110, false),
        ] {
            assert_eq!(near(lat, lon).south, south, "{lat}");
        }
    }

    #[test]
    fn a_position_names_its_town_in_the_languages_people_type() {
        // Belém, Alfama and Baixa in Lisbon, Linden in Hanover.
        for (lat, lon) in [(38.6977, -9.2063), (38.7119, -9.1303), (38.7114, -9.1372)] {
            let place = near(lat, lon);
            for name in ["LISBON", "LISSABON", "LISBOA", "LISBONNE"] {
                assert!(place.town.contains(&name.to_owned()), "{name} in {place:?}");
            }
            assert!(place.around.contains(&"PORTUGAL".to_owned()));
            assert_eq!(place.shown, "Lisbon");
        }
        let linden = near(52.3667, 9.7110);
        assert!(linden.town.contains(&key("Hannover")), "{linden:?}");
        assert!(linden.around.contains(&key("Niedersachsen")));
        assert!(linden.around.contains(&key("Deutschland")));
        let munich = near(48.1374, 11.5755);
        for name in ["münchen", "Munchen", "muenchen", "Monaco di Baviera"] {
            assert!(munich.town.contains(&key(name)), "{name} in {munich:?}");
        }
    }

    #[test]
    fn a_village_knows_its_island_lake_and_sea() {
        let malcesine = near(45.7640, 10.8090);
        assert_eq!(malcesine.shown, "Malcesine");
        assert!(malcesine.around.contains(&key("Gardasee")));
        let westerland = near(54.9079, 8.3033);
        assert!(westerland.around.contains(&key("Sylt")));
        assert!(westerland.around.contains(&key("Nordsee")));
        let binz = near(54.4000, 13.6050);
        assert!(binz.around.contains(&key("Ostsee")), "{binz:?}");
        assert!(binz.around.contains(&key("Rügen")));
        let palma = near(39.5696, 2.6502);
        assert!(palma.around.contains(&key("Mallorca")), "{palma:?}");
    }

    #[test]
    fn unknown_positions_have_no_town() {
        // What a camera without a fix writes, the open sea, and nonsense.
        assert_eq!(nearest(0.0, 0.0), None);
        assert_eq!(nearest(-45.0, -120.0), None);
        for (lat, lon) in [
            (f64::NAN, 9.0),
            (91.0, 9.0),
            (52.0, 181.0),
            (f64::INFINITY, 0.0),
        ] {
            assert_eq!(nearest(lat, lon), None);
        }
    }

    #[test]
    fn the_nearest_is_found_across_rows_and_the_date_line() {
        // Against every place looked at in turn, at positions of all kinds.
        let count = (POINTS.len() - ROWS * 4) / POINT;
        let all: Vec<_> = (0..count).map(|n| point(n).unwrap()).collect();
        for n in 0..60u32 {
            let lat = -55.0 + f64::from(n) * 2.17;
            let lon = -180.0 + f64::from(n * 47 % 360) + 0.37;
            let across = lat.to_radians().cos().max(0.01);
            let least = all
                .iter()
                .map(|&(x, y, _)| {
                    let turn = (x - lon + 540.0).rem_euclid(360.0) - 180.0;
                    (turn * across).hypot(y - lat) * 111.2
                })
                .fold(f64::MAX, f64::min);
            assert_eq!(
                nearest(lat, lon).map(|near| near.km),
                (least <= MAX_KM).then(|| least.round() as u32),
                "{lat} {lon}"
            );
        }
        // Egvekinot (179.1 W) is the nearest from just west of the line too.
        let over = nearest(66.32, 179.9).unwrap();
        assert_eq!(over.id, nearest(66.32, -179.12).unwrap().id);
        assert!((30..60).contains(&over.km), "{over:?}");
        // Taveuni in Fiji lies on the line: asked from its other side.
        assert_eq!(
            nearest(-16.85, 179.99).map(|n| n.id),
            nearest(-16.85, -179.99).map(|n| n.id)
        );
    }

    #[test]
    fn every_place_can_be_named() {
        let count = (POINTS.len() - ROWS * 4) / POINT;
        let ids: Vec<u32> = (0..count).map(|n| point(n).unwrap().2).collect();
        let all = places(ids.iter().copied());
        assert_eq!(all.len(), count);
        assert!(
            all.values()
                .all(|p| !p.shown.is_empty() && !p.town.is_empty() && !p.country.is_empty())
        );
        assert!(places([7]).is_empty());
    }
}
