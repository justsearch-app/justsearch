//! Stream filters (ISO 32000-1, 7.4). Image-only filters are not decoded (no text in them).
use crate::obj::{Dict, Obj};

pub const MAX_STREAM: usize = 128 << 20;

#[derive(Debug)]
pub enum FilterErr {
    Image,
    Unsupported,
}

pub fn decode(
    data: &[u8],
    filters: &[Vec<u8>],
    parms: &[Option<Dict>],
    limit: usize,
) -> Result<(Vec<u8>, bool), FilterErr> {
    let mut capped = false;
    let mut cur: Vec<u8> = data.to_vec();
    for (i, f) in filters.iter().enumerate() {
        let p = parms.get(i).cloned().flatten();
        cur = match f.as_slice() {
            b"FlateDecode" | b"Fl" => predict(inflate(&cur, limit, &mut capped), p.as_ref()),
            b"LZWDecode" | b"LZW" => {
                let early = p
                    .as_ref()
                    .and_then(|d| d.get(b"EarlyChange"))
                    .and_then(|o| o.as_i64())
                    .unwrap_or(1);
                predict(lzw(&cur, early != 0, limit, &mut capped), p.as_ref())
            }
            b"ASCII85Decode" | b"A85" => a85(&cur),
            b"ASCIIHexDecode" | b"AHx" => ahx(&cur),
            b"RunLengthDecode" | b"RL" => rle(&cur, limit, &mut capped),
            b"Crypt" => cur,
            b"DCTDecode" | b"DCT" | b"JPXDecode" | b"JBIG2Decode" | b"CCITTFaxDecode" | b"CCF" => {
                return Err(FilterErr::Image);
            }
            _ => return Err(FilterErr::Unsupported),
        };
    }
    if cur.len() > limit {
        capped = true;
    }
    Ok((cur, capped))
}

/// Inflate a zlib stream; on damage, keep what decoded before the damage (raw deflate tried too).
pub fn inflate(d: &[u8], limit: usize, capped: &mut bool) -> Vec<u8> {
    use miniz_oxide::inflate::{decompress_to_vec_with_limit, decompress_to_vec_zlib_with_limit};
    let (z, zcapped) = match decompress_to_vec_zlib_with_limit(d, limit) {
        Ok(v) => return v,
        Err(e) => (
            e.output,
            e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput,
        ),
    };
    let skip = if d.len() >= 2 && (d[0] & 0x0F) == 8 {
        2
    } else {
        0
    };
    let (r, rcapped) = match decompress_to_vec_with_limit(&d[skip..], limit) {
        Ok(v) => (v, false),
        Err(e) => (
            e.output,
            e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput,
        ),
    };
    if r.len() > z.len() {
        *capped |= rcapped;
        r
    } else {
        *capped |= zcapped;
        z
    }
}

fn predict(data: Vec<u8>, p: Option<&Dict>) -> Vec<u8> {
    let Some(p) = p else { return data };
    let pred = p.get(b"Predictor").and_then(|o| o.as_i64()).unwrap_or(1);
    if pred < 2 {
        return data;
    }
    let colors = p
        .get(b"Colors")
        .and_then(|o| o.as_i64())
        .unwrap_or(1)
        .clamp(1, 32) as usize;
    let bpc = p
        .get(b"BitsPerComponent")
        .and_then(|o| o.as_i64())
        .unwrap_or(8)
        .clamp(1, 16) as usize;
    let cols = p
        .get(b"Columns")
        .and_then(|o| o.as_i64())
        .unwrap_or(1)
        .clamp(1, 1 << 20) as usize;
    let bpp = (colors * bpc).div_ceil(8).max(1);
    let row = (colors * bpc * cols).div_ceil(8);
    if pred == 2 {
        if bpc != 8 {
            return data;
        }
        let mut out = data;
        for r in out.chunks_mut(row) {
            for i in bpp..r.len() {
                r[i] = r[i].wrapping_add(r[i - bpp]);
            }
        }
        return out;
    }
    // PNG predictors: each row starts with a filter type byte.
    let mut out = Vec::with_capacity(data.len());
    let mut prev = vec![0u8; row];
    for chunk in data.chunks(row + 1) {
        if chunk.is_empty() {
            break;
        }
        let ft = chunk[0];
        let mut cur = chunk[1..].to_vec();
        cur.resize(row, 0);
        for i in 0..row {
            let a = if i >= bpp { cur[i - bpp] } else { 0 };
            let b = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };
            cur[i] = match ft {
                1 => cur[i].wrapping_add(a),
                2 => cur[i].wrapping_add(b),
                3 => cur[i].wrapping_add(((a as u16 + b as u16) / 2) as u8),
                4 => {
                    let pa = (b as i16 - c as i16).abs();
                    let pb = (a as i16 - c as i16).abs();
                    let pc = (a as i16 + b as i16 - 2 * c as i16).abs();
                    let pr = if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    };
                    cur[i].wrapping_add(pr)
                }
                _ => cur[i],
            };
        }
        out.extend_from_slice(&cur[..(chunk.len() - 1).min(row)]);
        prev = cur;
    }
    out
}

fn lzw(d: &[u8], early: bool, limit: usize, capped: &mut bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut table: Vec<Vec<u8>> = Vec::new();
    let reset = |t: &mut Vec<Vec<u8>>| {
        t.clear();
        for i in 0..256 {
            t.push(vec![i as u8]);
        }
        t.push(Vec::new());
        t.push(Vec::new());
    };
    reset(&mut table);
    let mut bits = 9;
    let (mut acc, mut nacc) = (0u32, 0u32);
    let mut prev: Option<usize> = None;
    for &byte in d {
        acc = (acc << 8) | byte as u32;
        nacc += 8;
        while nacc >= bits {
            let code = ((acc >> (nacc - bits)) & ((1 << bits) - 1)) as usize;
            nacc -= bits;
            if code == 256 {
                reset(&mut table);
                bits = 9;
                prev = None;
                continue;
            }
            if code == 257 {
                return out;
            }
            let entry = if code < table.len() {
                let e = table[code].clone();
                if let (Some(p), Some(&first)) = (prev, e.first())
                    && table.len() < 4096
                {
                    let mut n = table[p].clone();
                    n.push(first);
                    table.push(n);
                }
                e
            } else if let (true, Some(p)) = (code == table.len(), prev) {
                let mut n = table[p].clone();
                let Some(&first) = n.first() else { return out };
                n.push(first);
                if table.len() < 4096 {
                    table.push(n.clone());
                }
                n
            } else {
                return out;
            };
            out.extend_from_slice(&entry);
            if out.len() > limit {
                *capped = true;
                return out;
            }
            prev = Some(code);
            let n = table.len() + if early { 1 } else { 0 };
            bits = if n >= 2048 {
                12
            } else if n >= 1024 {
                11
            } else if n >= 512 {
                10
            } else {
                9
            };
            if table.len() >= 4096 {
                // Encoder should have sent a clear code; keep 12 bits.
                bits = 12;
            }
        }
    }
    out
}

fn a85(d: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut grp = [0u32; 5];
    let mut n = 0;
    let mut i = 0;
    if d.starts_with(b"<~") {
        i = 2;
    }
    while i < d.len() {
        let c = d[i];
        i += 1;
        if c == b'~' {
            break;
        }
        if c == b'z' && n == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        if !(b'!'..=b'u').contains(&c) {
            continue;
        }
        grp[n] = (c - b'!') as u32;
        n += 1;
        if n == 5 {
            let v = grp.iter().fold(0u64, |a, &x| a * 85 + x as u64) as u32;
            out.extend_from_slice(&v.to_be_bytes());
            n = 0;
        }
    }
    if n > 1 {
        for g in grp.iter_mut().skip(n) {
            *g = 84;
        }
        let v = grp.iter().fold(0u64, |a, &x| a * 85 + x as u64) as u32;
        out.extend_from_slice(&v.to_be_bytes()[..n - 1]);
    }
    out
}

fn ahx(d: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut hi: Option<u8> = None;
    for &c in d {
        if c == b'>' {
            break;
        }
        let v = match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            _ => continue,
        };
        match hi {
            None => hi = Some(v),
            Some(h) => {
                out.push(h << 4 | v);
                hi = None;
            }
        }
    }
    if let Some(h) = hi {
        out.push(h << 4);
    }
    out
}

fn rle(d: &[u8], limit: usize, capped: &mut bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < d.len() && out.len() < limit {
        let l = d[i] as usize;
        i += 1;
        if l == 128 {
            break;
        } else if l < 128 {
            let e = (i + l + 1).min(d.len());
            out.extend_from_slice(&d[i..e]);
            i = e;
        } else if i < d.len() {
            out.extend(std::iter::repeat_n(d[i], 257 - l));
            i += 1;
        }
    }
    if out.len() > limit || (out.len() == limit && i < d.len() && d[i] != 128) {
        *capped = true;
    }
    out
}

/// Filter names and parameters of a stream dictionary (already resolved).
pub fn filter_list(f: Option<&Obj>, p: Option<&Obj>) -> (Vec<Vec<u8>>, Vec<Option<Dict>>) {
    let names: Vec<Vec<u8>> = match f {
        Some(Obj::Name(n)) => vec![n.clone()],
        Some(Obj::Array(a)) => a
            .iter()
            .filter_map(|o| o.as_name().map(|n| n.to_vec()))
            .collect(),
        _ => vec![],
    };
    let parms: Vec<Option<Dict>> = match p {
        Some(Obj::Dict(d)) => vec![Some(d.clone())],
        Some(Obj::Array(a)) => a.iter().map(|o| o.as_dict().cloned()).collect(),
        _ => vec![],
    };
    (names, parms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoded_size_caps_survive_filters_and_exact_limits_stay_full() -> Result<(), FilterErr> {
        let plain = b"readable content";
        let flate = miniz_oxide::deflate::compress_to_vec_zlib(plain, 6);
        for (encoded, filter) in [
            (flate, b"FlateDecode".to_vec()),
            (
                [vec![(plain.len() - 1) as u8], plain.to_vec(), vec![128]].concat(),
                b"RunLengthDecode".to_vec(),
            ),
        ] {
            let (text, capped) = decode(&encoded, std::slice::from_ref(&filter), &[], plain.len())?;
            assert_eq!(text, plain);
            assert!(!capped, "exactly fitting output is complete");
            let (_, capped) = decode(&encoded, &[filter], &[], 3)?;
            assert!(capped, "partial decoding must name its size cap");
        }
        // Nine-bit literal LZW codes: clear, A, B, C, D, end-of-data.
        let codes = [256u16, 65, 66, 67, 68, 257];
        let mut bits = Vec::new();
        for code in codes {
            for n in (0..9).rev() {
                bits.push(((code >> n) & 1) as u8);
            }
        }
        let encoded: Vec<_> = bits
            .chunks(8)
            .map(|chunk| {
                chunk
                    .iter()
                    .enumerate()
                    .fold(0, |byte, (i, bit)| byte | (bit << (7 - i)))
            })
            .collect();
        let (text, capped) = decode(&encoded, &[b"LZWDecode".to_vec()], &[], 4)?;
        assert_eq!(text, b"ABCD");
        assert!(!capped);
        assert!(decode(&encoded, &[b"LZWDecode".to_vec()], &[], 3)?.1);
        Ok(())
    }
}
