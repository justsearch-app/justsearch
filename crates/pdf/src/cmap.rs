//! CMaps (ISO 32000-1 9.7.5, 9.10.3; Adobe Technical Note 5014/5099 syntax):
//! code space ranges, code-to-CID and code-to-Unicode mappings.
use crate::obj::{Lexer, Tok};
use std::collections::HashMap;

#[derive(Default, Clone, Debug)]
pub struct CMap {
    /// (bytes, low, high)
    pub space: Vec<(u8, u32, u32)>,
    pub uni: HashMap<u32, String>,
    /// (low, high, first destination as UTF-16 units)
    pub uni_ranges: Vec<(u32, u32, Vec<u16>)>,
    pub cid: HashMap<u32, u32>,
    pub cid_ranges: Vec<(u32, u32, u32)>,
    pub usecmap: Option<Vec<u8>>,
    pub vertical: bool,
    pub caps: std::collections::BTreeSet<&'static str>,
    src_lens: [u32; 5],
}

fn be(b: &[u8]) -> u32 {
    b.iter().take(4).fold(0u32, |a, &x| a << 8 | x as u32)
}

fn utf16(b: &[u8]) -> Vec<u16> {
    b.chunks(2)
        .map(|c| {
            if c.len() == 2 {
                (c[0] as u16) << 8 | c[1] as u16
            } else {
                c[0] as u16
            }
        })
        .collect()
}

/// UTF-16 units to a String, dropping unpaired surrogates.
fn u16s(u: &[u16]) -> String {
    char::decode_utf16(u.iter().copied())
        .filter_map(|r| r.ok())
        .collect()
}

const MAX_ENTRIES: usize = 2_000_000;

impl CMap {
    pub fn parse(data: &[u8]) -> CMap {
        let mut m = CMap::default();
        let mut lx = Lexer::new(data, 0);
        let mut ops: Vec<Tok> = Vec::new();
        let mut count = 0usize;
        loop {
            let t = lx.next();
            match t {
                Tok::Eof => break,
                Tok::Kw(k) => {
                    match k {
                        b"endcodespacerange" => {
                            for c in ops.chunks(2) {
                                if let [Tok::Str(lo), Tok::Str(hi)] = c {
                                    let n = lo.len().clamp(1, 4) as u8;
                                    m.space.push((n, be(lo), be(hi)));
                                }
                            }
                        }
                        b"endbfchar" => {
                            for c in ops.chunks(2) {
                                if let [Tok::Str(src), dst] = c {
                                    let s = match dst {
                                        Tok::Str(d) => u16s(&utf16(d)),
                                        Tok::Name(n) => {
                                            crate::enc::glyph_unicode(&String::from_utf8_lossy(n))
                                                .unwrap_or_default()
                                        }
                                        _ => continue,
                                    };
                                    m.note_len(src.len());
                                    m.uni.insert(be(src), s);
                                }
                            }
                        }
                        b"endbfrange" => {
                            let mut i = 0;
                            while i + 3 <= ops.len() {
                                let (lo, hi) = match (&ops[i], &ops[i + 1]) {
                                    (Tok::Str(a), Tok::Str(b)) => (a.clone(), b.clone()),
                                    _ => {
                                        i += 1;
                                        continue;
                                    }
                                };
                                m.note_len(lo.len());
                                let (l, h) = (be(&lo), be(&hi));
                                match &ops[i + 2] {
                                    Tok::Str(d) => {
                                        if h >= l {
                                            m.uni_ranges.push((l, h, utf16(d)));
                                        }
                                        i += 3;
                                    }
                                    Tok::ArrStart => {
                                        let mut j = i + 3;
                                        let mut code = l;
                                        while j < ops.len() && ops[j] != Tok::ArrEnd {
                                            if let Tok::Str(d) = &ops[j] {
                                                if code <= h {
                                                    m.uni.insert(code, u16s(&utf16(d)));
                                                }
                                                code = code.wrapping_add(1);
                                                count += 1;
                                            }
                                            j += 1;
                                        }
                                        i = j + 1;
                                    }
                                    _ => i += 3,
                                }
                            }
                        }
                        b"endcidchar" => {
                            for c in ops.chunks(2) {
                                if let [Tok::Str(src), Tok::Int(cid)] = c {
                                    m.note_len(src.len());
                                    m.cid.insert(be(src), (*cid).max(0) as u32);
                                }
                            }
                        }
                        b"endcidrange" => {
                            for c in ops.chunks(3) {
                                if let [Tok::Str(lo), Tok::Str(hi), Tok::Int(cid)] = c {
                                    m.note_len(lo.len());
                                    m.cid_ranges.push((be(lo), be(hi), (*cid).max(0) as u32));
                                }
                            }
                        }
                        b"usecmap" => {
                            if let Some(Tok::Name(n)) = ops.last() {
                                m.usecmap = Some(n.clone());
                            }
                        }
                        b"def" => {
                            if let [.., Tok::Name(k), Tok::Int(v)] = ops.as_slice()
                                && k == b"WMode"
                                && *v == 1
                            {
                                m.vertical = true;
                            }
                        }
                        _ => {}
                    }
                    if k != b"[" {
                        ops.clear();
                    }
                }
                Tok::ArrStart | Tok::ArrEnd => ops.push(t),
                t => {
                    count += 1;
                    if ops.len() < 1_000_000 {
                        ops.push(t);
                    } else {
                        m.caps.insert("CMap operands (1000000)");
                    }
                }
            }
            if count > MAX_ENTRIES {
                m.caps.insert("CMap entries (2000000)");
                break;
            }
        }
        m
    }

    fn note_len(&mut self, n: usize) {
        if (1..=4).contains(&n) {
            self.src_lens[n] += 1;
        }
    }

    /// Split a string into codes per the code space ranges: (code, byte length).
    pub fn codes(&self, s: &[u8]) -> Vec<(u32, usize)> {
        let mut out = Vec::with_capacity(s.len() / 2 + 1);
        let mut i = 0;
        while i < s.len() {
            let mut hit = None;
            for n in 1..=4usize {
                if i + n > s.len() {
                    break;
                }
                let c = be(&s[i..i + n]);
                if self
                    .space
                    .iter()
                    .any(|&(len, lo, hi)| len as usize == n && in_range(c, lo, hi, n))
                {
                    hit = Some((c, n));
                    break;
                }
            }
            let (c, n) = hit.unwrap_or_else(|| {
                // No matching range: use the shortest length declared (spec 9.7.6.3 approximation).
                let n = self
                    .space
                    .iter()
                    .map(|r| r.0 as usize)
                    .min()
                    .unwrap_or(2)
                    .min(s.len() - i);
                (be(&s[i..i + n]), n)
            });
            out.push((c, n));
            i += n;
        }
        out
    }

    /// Whether a code stands for an Arabic letter.
    pub fn arabic(&self) -> bool {
        let is = |c: u32| matches!(c, 0x621..=0x6D3 | 0xFB50..=0xFDFF | 0xFE80..=0xFEFC);
        self.uni.values().any(|s| s.chars().any(|c| is(c as u32)))
            || self
                .uni_ranges
                .iter()
                .any(|(_, _, d)| d.iter().any(|&u| is(u as u32)))
    }

    pub fn unicode(&self, code: u32) -> Option<String> {
        if let Some(s) = self.uni.get(&code) {
            return Some(s.clone());
        }
        for (lo, hi, d) in &self.uni_ranges {
            if code >= *lo && code <= *hi {
                let mut d = d.clone();
                if let Some(last) = d.last_mut() {
                    *last = last.wrapping_add((code - lo) as u16);
                }
                return Some(u16s(&d));
            }
        }
        None
    }

    pub fn cid_of(&self, code: u32) -> Option<u32> {
        if let Some(c) = self.cid.get(&code) {
            return Some(*c);
        }
        self.cid_ranges
            .iter()
            .find(|r| code >= r.0 && code <= r.1)
            .map(|r| r.2 + (code - r.0))
    }
}

/// Code space ranges compare byte by byte (each byte within its own low/high bound).
fn in_range(c: u32, lo: u32, hi: u32, n: usize) -> bool {
    for k in 0..n {
        let sh = 8 * (n - 1 - k);
        let (b, l, h) = ((c >> sh) & 0xFF, (lo >> sh) & 0xFF, (hi >> sh) & 0xFF);
        if b < l || b > h {
            return false;
        }
    }
    true
}

/// A predefined CMap from Adobe's data, with its "usecmap" parent merged in. Cached per thread.
pub fn adobe(name: &str) -> Option<std::rc::Rc<CMap>> {
    thread_local! {
        static CACHE: std::cell::RefCell<HashMap<String, Option<std::rc::Rc<CMap>>>> = std::cell::RefCell::new(HashMap::new());
    }
    if let Some(c) = CACHE.with(|c| c.borrow().get(name).cloned()) {
        return c;
    }
    let data = crate::cmapdata::CMAPS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, d)| *d);
    let r = data.map(|d| {
        let mut m = CMap::parse(d);
        let mut depth = 0;
        while let Some(u) = m.usecmap.take() {
            if depth >= 4 {
                m.caps.insert("CMap parent nesting (4)");
                break;
            }
            depth += 1;
            if let Some(p) = crate::cmapdata::CMAPS
                .iter()
                .find(|(n, _)| n.as_bytes() == u.as_slice())
                .map(|(_, d)| CMap::parse(d))
            {
                m.caps.extend(p.caps.iter().copied());
                if m.space.is_empty() {
                    m.space = p.space.clone();
                }
                for (k, v) in p.cid {
                    m.cid.entry(k).or_insert(v);
                }
                m.cid_ranges.extend(p.cid_ranges);
                for (k, v) in p.uni {
                    m.uni.entry(k).or_insert(v);
                }
                m.uni_ranges.extend(p.uni_ranges);
                m.usecmap = p.usecmap;
            }
        }
        std::rc::Rc::new(m)
    });
    CACHE.with(|c| c.borrow_mut().insert(name.to_string(), r.clone()));
    r
}

/// Predefined CMaps by name: Adobe's data where present; else Identity, else code lengths only.
pub fn predefined(name: &[u8]) -> Option<CMap> {
    let n = String::from_utf8_lossy(name).to_string();
    if !n.starts_with("Identity")
        && let Some(m) = adobe(&n)
    {
        return Some((*m).clone());
    }
    let n = String::from_utf8_lossy(name).to_string();
    let mut m = CMap {
        vertical: n.ends_with("-V"),
        ..CMap::default()
    };
    if n.starts_with("Identity") {
        m.space.push((2, 0, 0xFFFF));
        m.cid_ranges.push((0, 0xFFFF, 0));
        return Some(m);
    }
    if n.contains("UCS2") || n.contains("UTF16") {
        m.space.push((2, 0, 0xFFFF));
        return Some(m);
    }
    if n.contains("RKSJ") {
        m.space = vec![
            (1, 0x00, 0x80),
            (1, 0xA0, 0xDF),
            (2, 0x8140, 0x9FFC),
            (2, 0xE040, 0xFCFC),
        ];
    } else if n.contains("EUC") {
        m.space = vec![(1, 0x00, 0x80), (2, 0x8EA0, 0x8EDF), (2, 0xA1A1, 0xFEFE)];
    } else if n.contains("GBK")
        || n.contains("GBpc")
        || n.contains("GBT")
        || n.contains("KSCms")
        || n.contains("KSCpc")
        || n.contains("B5")
        || n.contains("ETen")
        || n.contains("HKscs")
        || n.contains("ETHK")
    {
        m.space = vec![(1, 0x00, 0x80), (2, 0x8140, 0xFEFE)];
    } else {
        m.space = vec![(2, 0, 0xFFFF)];
    }
    Some(m)
}
