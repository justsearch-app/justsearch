//! Fonts (ISO 32000-1, 9.5-9.10): character codes to Unicode and to glyph widths.
use crate::cmap::{self, CMap};
use crate::doc::Doc;
use crate::enc::{self, Base};
use crate::obj::{Dict, Obj};
use std::collections::HashMap;

pub struct Font {
    composite: bool,
    simple_uni: Vec<Option<String>>,
    simple_w: Vec<f64>,
    enc: CMap,
    uni16: bool,
    tounicode: Option<CMap>,
    cid_w: HashMap<u32, f64>,
    dw: f64,
    cid_uni: HashMap<u32, String>,
    gid_of_cid: Option<Vec<u16>>,
    ucs2: Option<std::rc::Rc<CMap>>,
    pub vertical: bool,
    pub space_w: Option<f64>,
    pub size_scale: f64,
    /// Marks of an Arabic font that its Unicode map leaves out, with the height of their middle.
    nameless: HashMap<u32, f64>,
}

pub struct G {
    pub text: String,
    pub w: f64,
    pub space: bool,
    /// A mark without a Unicode value over an Arabic letter: how high its middle stands, in ems.
    pub nameless: Option<f64>,
}

fn base_name(fd: &Dict) -> String {
    let n = String::from_utf8_lossy(fd.name(b"BaseFont").unwrap_or(b"")).to_string();
    match n.split_once('+') {
        Some((p, rest)) if p.len() == 6 && p.bytes().all(|c| c.is_ascii_uppercase()) => {
            rest.to_string()
        }
        _ => n,
    }
}

fn num_array(doc: &Doc, o: Option<&Obj>) -> Vec<f64> {
    match o.map(|o| doc.resolve(o)) {
        Some(Obj::Array(a)) => a
            .iter()
            .map(|x| doc.resolve(x).as_f64().unwrap_or(0.0))
            .collect(),
        _ => vec![],
    }
}

impl Font {
    pub fn load(doc: &Doc, fd: &Dict) -> Font {
        let sub = fd.name(b"Subtype").unwrap_or(b"Type1").to_vec();
        let mut f = Font {
            composite: false,
            simple_uni: vec![None; 256],
            simple_w: vec![0.0; 256],
            enc: CMap::default(),
            uni16: false,
            tounicode: None,
            cid_w: HashMap::new(),
            dw: 1.0,
            cid_uni: HashMap::new(),
            gid_of_cid: None,
            ucs2: None,
            vertical: false,
            space_w: None,
            size_scale: 1.0,
            nameless: HashMap::new(),
        };
        if let Some(Obj::Stream(s)) = fd.get(b"ToUnicode").map(|o| doc.resolve(o))
            && let Some(d) = doc.stream_data(&s)
        {
            let m = CMap::parse(&d);
            for bound in &m.caps {
                doc.cap(bound);
            }
            if !m.uni.is_empty() || !m.uni_ranges.is_empty() {
                f.tounicode = Some(m);
            }
        }
        if sub == b"Type0" {
            f.load_composite(doc, fd);
        } else {
            f.load_simple(doc, fd, &sub);
        }
        for m in [Some(&f.enc), f.tounicode.as_ref(), f.ucs2.as_deref()]
            .into_iter()
            .flatten()
        {
            for bound in &m.caps {
                doc.cap(bound);
            }
        }
        f
    }

    fn load_simple(&mut self, doc: &Doc, fd: &Dict, sub: &[u8]) {
        let name = base_name(fd);
        let desc = doc.rdict(fd.get(b"FontDescriptor"));
        let flags = desc
            .as_ref()
            .and_then(|d| d.get(b"Flags"))
            .and_then(|o| doc.resolve(o).as_i64())
            .unwrap_or(0);
        let symbolic = flags & 4 != 0 && flags & 32 == 0;
        let std = enc::std14(&name);
        let type3 = sub == b"Type3";
        let fm = if type3 {
            let m = num_array(doc, fd.get(b"FontMatrix"));
            if m.len() == 6 {
                m
            } else {
                vec![0.001, 0.0, 0.0, 0.001, 0.0, 0.0]
            }
        } else {
            vec![0.001, 0.0, 0.0, 0.001, 0.0, 0.0]
        };
        if type3 {
            self.size_scale = (fm[3].abs() * 1000.0).clamp(0.001, 1000.0);
            if !self.size_scale.is_finite() || self.size_scale == 0.0 {
                self.size_scale = 1.0;
            }
        }

        // Base encoding.
        let encoding = fd.get(b"Encoding").map(|o| doc.resolve(o));
        let mut diffs: Vec<(u8, String)> = Vec::new();
        let mut base: Option<Base> = None;
        match &encoding {
            Some(Obj::Name(n)) => base = enc::base_by_name(n),
            Some(o @ Obj::Dict(_)) | Some(o @ Obj::Stream(_)) if let Some(d) = o.as_dict() => {
                base = d.name(b"BaseEncoding").and_then(enc::base_by_name);
                if let Some(Obj::Array(a)) = d.get(b"Differences").map(|o| doc.resolve(o)) {
                    let mut code: i64 = 0;
                    for x in a.iter() {
                        match doc.resolve(x) {
                            Obj::Int(i) => code = i,
                            Obj::Real(r) => code = r as i64,
                            Obj::Name(n) => {
                                if (0..256).contains(&code) {
                                    diffs.push((
                                        code as u8,
                                        String::from_utf8_lossy(&n).to_string(),
                                    ));
                                }
                                code += 1;
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
        let builtin = if base.is_none() {
            self.builtin_encoding(doc, desc.as_ref())
        } else {
            None
        };
        let base = base.unwrap_or(match std {
            Some("Symbol") => Base::Symbol,
            Some("ZapfDingbats") => Base::Zapf,
            _ if sub == b"TrueType" && !symbolic => Base::WinAnsi,
            _ => Base::Standard,
        });
        let symbolic_tt = sub == b"TrueType"
            && symbolic
            && !matches!(encoding, Some(Obj::Name(_)) | Some(Obj::Dict(_)));
        for c in 0..256usize {
            let u = if let Some(b) = &builtin {
                b.get(&(c as u8)).and_then(|n| enc::glyph_unicode(n))
            } else if symbolic_tt {
                None
            } else {
                enc::base_char(base, c as u8)
            };
            self.simple_uni[c] = u;
        }
        if symbolic_tt && self.tounicode.is_none() {
            self.symbolic_truetype(doc, desc.as_ref());
        }
        for (c, n) in &diffs {
            // Names such as "g12" or "a7" have no meaning outside their font; a1..a191 only in ZapfDingbats.
            self.simple_uni[*c as usize] = if std == Some("ZapfDingbats") {
                enc::zapf_unicode(n)
            } else {
                enc::glyph_unicode(n)
            };
        }
        if let Some(tu) = &self.tounicode {
            for c in 0..256u32 {
                if let Some(s) = tu.unicode(c) {
                    self.simple_uni[c as usize] = Some(s);
                }
            }
        }
        // Widths.
        let first = fd
            .get(b"FirstChar")
            .and_then(|o| doc.resolve(o).as_i64())
            .unwrap_or(0)
            .clamp(0, 255) as usize;
        let ws = num_array(doc, fd.get(b"Widths"));
        let missing = desc
            .as_ref()
            .and_then(|d| d.get(b"MissingWidth"))
            .and_then(|o| doc.resolve(o).as_f64())
            .unwrap_or(0.0);
        if !ws.is_empty() {
            for c in 0..256 {
                self.simple_w[c] = missing * fm[0];
            }
            for (i, w) in ws.iter().enumerate() {
                if first + i < 256 {
                    self.simple_w[first + i] = w * fm[0];
                }
            }
        } else if let Some((sn, afm)) = std
            .or(if desc.is_none() {
                Some("Helvetica")
            } else {
                None
            })
            .and_then(|sn| Some((sn, enc::afm(sn)?)))
        {
            // Names sorted so that, where two names give one character, the same width wins every run.
            let mut named: Vec<(&String, &f64)> = afm.width_by_name.iter().collect();
            named.sort_by(|a, b| b.0.cmp(a.0));
            let by_uni: HashMap<String, f64> = named
                .into_iter()
                .filter_map(|(n, w)| enc::glyph_unicode(n).map(|u| (u, *w)))
                .collect();
            let names_w: HashMap<&str, f64> = afm
                .width_by_name
                .iter()
                .map(|(n, w)| (n.as_str(), *w))
                .collect();
            for c in 0..256 {
                let w = diffs
                    .iter()
                    .rev()
                    .find(|(dc, _)| *dc as usize == c)
                    .and_then(|(_, n)| names_w.get(n.as_str()).copied())
                    .or_else(|| {
                        self.simple_uni[c]
                            .as_ref()
                            .and_then(|u| by_uni.get(u).copied())
                    })
                    .unwrap_or(if sn.starts_with("Courier") {
                        600.0
                    } else {
                        500.0
                    });
                self.simple_w[c] = w / 1000.0;
            }
        } else {
            let avg = desc
                .as_ref()
                .and_then(|d| d.get(b"AvgWidth"))
                .and_then(|o| doc.resolve(o).as_f64())
                .filter(|w| *w > 0.0)
                .unwrap_or(500.0);
            for c in 0..256 {
                self.simple_w[c] = if missing > 0.0 { missing } else { avg } / 1000.0;
            }
        }
        // PDF readers commonly show an unmapped code of a simple font as the character with that code.
        for c in 0..256usize {
            if self.simple_uni[c].is_none() && ((32..127).contains(&c) || (160..256).contains(&c)) {
                self.simple_uni[c] = char::from_u32(c as u32).map(|ch| ch.to_string());
            }
        }
        if self.simple_uni[32].as_deref() == Some(" ") && self.simple_w[32] > 0.0 {
            self.space_w = Some(self.simple_w[32]);
        }
    }

    /// Symbolic TrueType without encoding: codes go through the font's (3,0) or (1,0) cmap to glyphs,
    /// whose names (post table) or Unicode cmap entries give the text.
    fn symbolic_truetype(&mut self, doc: &Doc, desc: Option<&Dict>) {
        let Some(Obj::Stream(ff)) = desc
            .and_then(|d| d.get(b"FontFile2"))
            .map(|o| doc.resolve(o))
        else {
            return;
        };
        let Some(data) = doc.stream_data(&ff) else {
            return;
        };
        let names = crate::truetype::post_names(&data, doc);
        let uni = crate::truetype::gid_to_unicode(&data, doc);
        let c30 = crate::truetype::cmap_lookup(&data, 3, 0, doc);
        let c10 = crate::truetype::cmap_lookup(&data, 1, 0, doc);
        for c in 0..256u32 {
            let gid = c30
                .as_ref()
                .and_then(|m| m.get(&(0xF000 + c)).or_else(|| m.get(&c)))
                .or_else(|| c10.as_ref().and_then(|m| m.get(&c)));
            let Some(&g) = gid else { continue };
            let by_name = names
                .get(g as usize)
                .filter(|n| !n.is_empty() && *n != ".notdef")
                .and_then(|n| enc::glyph_unicode(n));
            if let Some(u) = by_name.or_else(|| uni.get(&g).cloned()) {
                self.simple_uni[c as usize] = Some(u);
            }
        }
    }

    /// The built-in encoding of an embedded Type 1 font program ("dup 65 /A put" lines).
    fn builtin_encoding(&self, doc: &Doc, desc: Option<&Dict>) -> Option<HashMap<u8, String>> {
        let desc = desc?;
        if let Some(Obj::Stream(s)) = desc.get(b"FontFile3").map(|o| doc.resolve(o))
            && s.dict.name(b"Subtype") != Some(b"OpenType")
        {
            return crate::cff::encoding(&doc.stream_data(&s)?);
        }
        let Obj::Stream(s) = doc.resolve(desc.get(b"FontFile")?) else {
            return None;
        };
        let data = doc.stream_data(&s)?;
        let l1 = s
            .dict
            .get(b"Length1")
            .and_then(|o| doc.resolve(o).as_i64())
            .unwrap_or(data.len() as i64)
            .clamp(0, data.len() as i64) as usize;
        let clear = &data[..if l1 > 0 { l1 } else { data.len() }];
        let p = clear.windows(9).position(|w| w == b"/Encoding")?;
        let rest = &clear[p + 9..];
        let head: Vec<u8> = rest.iter().take(40).copied().collect();
        if head.windows(16).any(|w| w == b"StandardEncoding") {
            return None;
        }
        let mut m = HashMap::new();
        if rest.len() > 200_000 {
            doc.cap("Type1 encoding bytes (200000)");
        }
        let text = String::from_utf8_lossy(&rest[..rest.len().min(200_000)]);
        let mut toks = text.split_whitespace().peekable();
        while let Some(t) = toks.next() {
            if t == "readonly" || t == "def" && !m.is_empty() {
                break;
            }
            if t == "dup"
                && let (Some(c), Some(n)) = (toks.next(), toks.next())
                && let (Ok(c), Some(n)) = (c.parse::<u32>(), n.strip_prefix('/'))
                && c < 256
            {
                m.insert(c as u8, n.to_string());
            }
        }
        if m.is_empty() { None } else { Some(m) }
    }

    fn load_composite(&mut self, doc: &Doc, fd: &Dict) {
        self.composite = true;
        self.dw = 1.0;
        let e = fd.get(b"Encoding").map(|o| doc.resolve(o));
        let mut ename = Vec::new();
        self.enc = match e {
            Some(Obj::Name(n)) => {
                ename = n.clone();
                cmap::predefined(&n).unwrap_or_default()
            }
            Some(Obj::Stream(s)) => {
                let mut m = doc
                    .stream_data(&s)
                    .map(|d| CMap::parse(&d))
                    .unwrap_or_default();
                if let Some(u) = m.usecmap.clone() {
                    ename = u.clone();
                    if let Some(p) = cmap::predefined(&u) {
                        m.caps.extend(p.caps.iter().copied());
                        if m.space.is_empty() {
                            m.space = p.space;
                        }
                        if m.cid.is_empty() && m.cid_ranges.is_empty() {
                            m.cid_ranges = p.cid_ranges;
                        }
                    }
                }
                if let Some(n) = s.dict.name(b"CMapName")
                    && ename.is_empty()
                {
                    ename = n.to_vec();
                }
                if m.space.is_empty() {
                    m.space.push((2, 0, 0xFFFF));
                }
                m
            }
            _ => cmap::predefined(b"Identity-H").unwrap_or_default(),
        };
        let en = String::from_utf8_lossy(&ename);
        self.uni16 = en.contains("UCS2") || en.contains("UTF16");
        self.vertical = self.enc.vertical || en.ends_with("-V");
        let Some(desc_font) = fd
            .get(b"DescendantFonts")
            .map(|o| doc.resolve(o))
            .and_then(|o| o.as_array().and_then(|a| a.first().cloned()))
            .and_then(|o| doc.resolve(&o).as_dict().cloned())
        else {
            return;
        };
        if let Some(dw) = desc_font.get(b"DW").and_then(|o| doc.resolve(o).as_f64()) {
            self.dw = dw / 1000.0;
        }
        if let Some(Obj::Array(w)) = desc_font.get(b"W").map(|o| doc.resolve(o)) {
            let w: Vec<Obj> = w.iter().map(|x| doc.resolve(x)).collect();
            let mut i = 0;
            let mut n = 0usize;
            while i < w.len() && n < 2_000_000 {
                let Some(c0) = w[i].as_i64() else {
                    i += 1;
                    continue;
                };
                match w.get(i + 1) {
                    Some(Obj::Array(a)) => {
                        for (k, x) in a.iter().enumerate() {
                            if let Some(v) = doc.resolve(x).as_f64() {
                                self.cid_w
                                    .insert((c0 as u32).wrapping_add(k as u32), v / 1000.0);
                                n += 1;
                            }
                        }
                        i += 2;
                    }
                    Some(c1) => {
                        let c1 = c1.as_i64().unwrap_or(c0);
                        let v = w.get(i + 2).and_then(|o| o.as_f64()).unwrap_or(0.0);
                        if c1 >= c0 && c1 - c0 >= 100_000 {
                            doc.cap("CID width range (100000)");
                        }
                        if c1 >= c0 && c1 - c0 < 100_000 {
                            for c in c0..=c1 {
                                self.cid_w.insert(c as u32, v / 1000.0);
                                n += 1;
                            }
                        }
                        i += 3;
                    }
                    None => break,
                }
            }
            if i < w.len() && n >= 2_000_000 {
                doc.cap("CID widths (2000000)");
            }
        }
        if self.tounicode.is_none() && !self.uni16 {
            self.cid_unicode_fallback(doc, &desc_font);
            if self.cid_uni.is_empty() {
                // Adobe character collections: CID to Unicode from Adobe's tables.
                let csi = doc.rdict(desc_font.get(b"CIDSystemInfo"));
                let ord = csi
                    .as_ref()
                    .and_then(|c| c.get(b"Ordering"))
                    .map(|o| doc.resolve(o))
                    .and_then(|o| o.as_str().map(|s| String::from_utf8_lossy(s).to_string()));
                if let Some(ord) =
                    ord.filter(|o| matches!(o.as_str(), "Japan1" | "GB1" | "CNS1" | "Korea1"))
                {
                    self.ucs2 = cmap::adobe(&format!("Adobe-{ord}-UCS2"));
                }
            }
        }
        self.nameless_marks(doc, &desc_font);
        // Space width: the lowest code mapped to U+0020, if any (lowest, so the choice is the same every run).
        if let Some(tu) = &self.tounicode
            && let Some(c) = tu
                .uni
                .iter()
                .filter(|(_, s)| s.as_str() == " ")
                .map(|(c, _)| *c)
                .min()
        {
            let cid = self.enc.cid_of(c).unwrap_or(c);
            self.space_w = Some(*self.cid_w.get(&cid).unwrap_or(&self.dw));
        }
    }

    /// Qt draws a hamza with its vowel as one mark and gives that mark no Unicode value.
    fn nameless_marks(&mut self, doc: &Doc, df: &Dict) {
        let Some(tu) = self.tounicode.as_ref().filter(|m| m.arabic()) else {
            return;
        };
        let named = |c: u32| {
            tu.unicode(c)
                .is_some_and(|t| !t.trim_matches('\0').is_empty())
        };
        let mut marks: Vec<u32> = self
            .cid_w
            .iter()
            .filter(|(c, w)| **w == 0.0 && **c != 0)
            .map(|(c, _)| *c)
            .collect();
        marks.sort_unstable();
        // A real font has a few dozen marks.
        marks.truncate(256);
        marks.retain(|&c| !named(c));
        if marks.is_empty()
            || matches!(
                df.get(b"CIDToGIDMap").map(|o| doc.resolve(o)),
                Some(Obj::Stream(_))
            )
        {
            return;
        }
        let Some(Obj::Stream(ff)) = doc
            .rdict(df.get(b"FontDescriptor"))
            .and_then(|d| d.get(b"FontFile2").map(|o| doc.resolve(o)))
        else {
            return;
        };
        let Some(data) = doc.stream_data(&ff) else {
            return;
        };
        for c in marks {
            if let Some(m) = crate::truetype::middle(&data, c, doc) {
                self.nameless.insert(c, m);
            }
        }
    }

    /// Without ToUnicode: invert the embedded TrueType font's Unicode cmap through CIDToGIDMap.
    fn cid_unicode_fallback(&mut self, doc: &Doc, df: &Dict) {
        let Some(desc) = doc.rdict(df.get(b"FontDescriptor")) else {
            return;
        };
        if let Some(Obj::Stream(m)) = df.get(b"CIDToGIDMap").map(|o| doc.resolve(o))
            && let Some(d) = doc.stream_data(&m)
        {
            self.gid_of_cid = Some(
                d.chunks(2)
                    .map(|c| {
                        if c.len() == 2 {
                            (c[0] as u16) << 8 | c[1] as u16
                        } else {
                            0
                        }
                    })
                    .collect(),
            );
        }
        let Some(Obj::Stream(ff)) = desc.get(b"FontFile2").map(|o| doc.resolve(o)) else {
            return;
        };
        let Some(data) = doc.stream_data(&ff) else {
            return;
        };
        let gid_uni = crate::truetype::gid_to_unicode(&data, doc);
        if gid_uni.is_empty() {
            return;
        }
        // Map back from GID to CID.
        match &self.gid_of_cid {
            Some(map) => {
                for (cid, g) in map.iter().enumerate() {
                    if let Some(u) = gid_uni.get(&(*g as u32)) {
                        self.cid_uni.insert(cid as u32, u.clone());
                    }
                }
            }
            None => self.cid_uni = gid_uni,
        }
    }

    pub fn decode(&self, s: &[u8]) -> Vec<G> {
        if !self.composite {
            return s
                .iter()
                .map(|&c| G {
                    text: self.simple_uni[c as usize].clone().unwrap_or_default(),
                    w: self.simple_w[c as usize],
                    space: c == 32,
                    nameless: None,
                })
                .collect();
        }
        let codes = self.enc.codes(s);
        let mut out = Vec::with_capacity(codes.len());
        let mut pending_hi: Option<u16> = None;
        for (code, n) in codes {
            let cid = self.enc.cid_of(code).unwrap_or(code);
            let w = *self.cid_w.get(&cid).unwrap_or(&self.dw);
            let mut text = String::new();
            if let Some(u) = self.tounicode.as_ref().and_then(|t| t.unicode(code)) {
                text = u;
            } else if self.uni16 {
                let u = code as u16;
                if (0xD800..0xDC00).contains(&u) {
                    pending_hi = Some(u);
                } else if let Some(h) = pending_hi.take() {
                    text = String::from_utf16_lossy(&[h, u]);
                } else {
                    text = char::from_u32(code)
                        .map(|c| c.to_string())
                        .unwrap_or_default();
                }
            } else if let Some(u) = self.cid_uni.get(&cid) {
                text = u.clone();
            } else if let Some(u) = self.ucs2.as_ref().and_then(|m| m.unicode(cid)) {
                text = u;
            }
            out.push(G {
                nameless: (w == 0.0 && text.trim_matches('\0').is_empty())
                    .then(|| self.nameless.get(&cid).copied())
                    .flatten(),
                text,
                w,
                space: n == 1 && code == 32,
            });
        }
        out
    }
}
