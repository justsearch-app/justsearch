//! File structure (ISO 32000-1, 7.5): cross-reference tables and streams, object streams,
//! incremental updates, repair by scanning when the table is missing or wrong, encryption.
use crate::crypt::{Crypt, Method, Params};
use crate::filters;
use crate::obj::{Dict, Lexer, Obj, Stream, Tok, is_ws, parse_from};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

#[derive(Clone, Copy, Debug)]
enum XEntry {
    Off(usize),
    /// In an object stream (its number); the index inside it is not needed.
    InStm(u32),
}

pub struct Doc {
    pub buf: Vec<u8>,
    xref: HashMap<u32, XEntry>,
    scanned: Option<HashMap<u32, usize>>,
    /// Objects found by scanning the whole file, made on first need (kept per document).
    lazy_scan: std::cell::OnceCell<HashMap<u32, usize>>,
    cache: RefCell<HashMap<u32, Obj>>,
    objstm: RefCell<HashMap<u32, Rc<HashMap<u32, Obj>>>>,
    pub trailer: Dict,
    crypt: Option<Crypt>,
    pub needs_password: bool,
    depth: Cell<u32>,
    pub decoded_bytes: Cell<usize>,
    pub recovered: std::cell::Cell<bool>,
    pub caps: RefCell<std::collections::BTreeSet<&'static str>>,
    encrypt_ref: Option<u32>,
    /// After this moment no object is loaded and no stream decoded: every walk over the file
    /// (pages, fonts, annotations, forms, outline) then ends.
    deadline: Instant,
}

pub const MAX_DECODED_TOTAL: usize = 2 << 30;

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from >= hay.len() || needle.is_empty() {
        return None;
    }
    hay[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}
fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}

impl Doc {
    pub fn cap(&self, bound: &'static str) {
        self.caps.borrow_mut().insert(bound);
    }

    fn parse<'a>(&self, lx: &mut Lexer<'a>, t: Tok<'a>) -> Obj {
        let out = parse_from(lx, t, true, 0);
        if lx.capped {
            self.cap("object nesting (64)");
        }
        out
    }

    pub fn load(buf: Vec<u8>, deadline: Instant) -> Doc {
        let mut d = Doc {
            buf,
            xref: HashMap::new(),
            scanned: None,
            lazy_scan: std::cell::OnceCell::new(),
            cache: RefCell::new(HashMap::new()),
            objstm: RefCell::new(HashMap::new()),
            trailer: Dict::default(),
            crypt: None,
            needs_password: false,
            depth: Cell::new(0),
            decoded_bytes: Cell::new(0),
            recovered: std::cell::Cell::new(false),
            caps: RefCell::new(std::collections::BTreeSet::new()),
            encrypt_ref: None,
            deadline,
        };
        let ok = d.load_xref();
        d.setup_crypt();
        if !(ok && d.root_ok(&d.trailer.clone())) {
            d.crypt = None;
            d.needs_password = false;
            d.cache.borrow_mut().clear();
            d.objstm.borrow_mut().clear();
            d.reconstruct();
        }
        d
    }

    /// Whether the time budget is spent.
    pub fn over(&self) -> bool {
        Instant::now() >= self.deadline
    }

    fn root_ok(&self, tr: &Dict) -> bool {
        tr.get(b"Root")
            .map(|r| self.resolve(r))
            .and_then(|r| r.as_dict().cloned())
            .is_some_and(|d| d.get(b"Pages").is_some())
    }

    fn load_xref(&mut self) -> bool {
        let b = &self.buf;
        let tail_from = b.len().saturating_sub(64 * 1024);
        let Some(sx) = rfind(&b[tail_from..], b"startxref").map(|p| p + tail_from) else {
            return false;
        };
        let mut lx = Lexer::new(b, sx + 9);
        let Tok::Int(mut off) = lx.next() else {
            return false;
        };
        let mut seen = HashSet::new();
        let mut first = true;
        let mut any = false;
        let mut pending: Vec<i64> = Vec::new();
        loop {
            if seen.len() >= 512 {
                self.cap("cross-reference sections (512)");
            }
            if off <= 0 || off as usize >= self.buf.len() || !seen.insert(off) || seen.len() > 512 {
                // A wrong offset: look for the nearest "xref" keyword before giving up.
                if first {
                    return false;
                }
                if let Some(n) = pending.pop() {
                    off = n;
                    continue;
                }
                break;
            }
            let Some(tr) = self.read_section(off as usize) else {
                if first {
                    return false;
                }
                if let Some(n) = pending.pop() {
                    off = n;
                    continue;
                }
                break;
            };
            any = true;
            for (k, v) in tr.entries().iter() {
                if first
                    || (self.trailer.get(k).is_none()
                        && k.as_slice() != b"Prev"
                        && k.as_slice() != b"XRefStm")
                {
                    self.trailer.entries_mut().push((k.clone(), v.clone()));
                }
            }
            first = false;
            if let Some(Obj::Int(prev)) = tr.get(b"Prev") {
                pending.insert(0, *prev);
            }
            if let Some(Obj::Int(xs)) = tr.get(b"XRefStm") {
                pending.push(*xs);
            }
            match pending.pop() {
                Some(n) => off = n,
                None => break,
            }
        }
        any
    }

    /// Read one cross-reference section at `off`; entries already known (newer) win. Returns its trailer.
    fn read_section(&mut self, off: usize) -> Option<Dict> {
        let mut lx = Lexer::new(&self.buf, off);
        let _save = lx.pos;
        match lx.next() {
            Tok::Kw(b"xref") => {
                let mut entries = Vec::new();
                loop {
                    let _p = lx.pos;
                    match lx.next() {
                        Tok::Int(start) => {
                            let Tok::Int(count) = lx.next() else {
                                return None;
                            };
                            if count > 10_000_000 {
                                self.cap("cross-reference entries per section (10000000)");
                            }
                            if start < 0 || !(0..=10_000_000).contains(&count) {
                                return None;
                            }
                            for i in 0..count {
                                let a = lx.next();
                                let g = lx.next();
                                let t = lx.next();
                                match (a, g, t) {
                                    (Tok::Int(o), Tok::Int(_), Tok::Kw(k)) => {
                                        if k == b"n" && o > 0 {
                                            entries.push((
                                                (start + i) as u32,
                                                XEntry::Off(o as usize),
                                            ));
                                        }
                                    }
                                    _ => return None,
                                }
                            }
                        }
                        Tok::Kw(b"trailer") => {
                            let t = lx.next();
                            let tr = self.parse(&mut lx, t);
                            for (n, e) in entries {
                                self.xref.entry(n).or_insert(e);
                            }
                            return tr.as_dict().cloned();
                        }
                        _ => {
                            return None;
                        }
                    }
                }
            }
            _ => {
                let (_, obj) = self.parse_indirect_at(off)?;
                let Obj::Stream(s) = obj else { return None };
                if s.dict.name(b"Type") != Some(b"XRef") {
                    return None;
                }
                let data = self.stream_data_raw(&s, false)?;
                let w: Vec<usize> = s
                    .dict
                    .get(b"W")?
                    .as_array()?
                    .iter()
                    .map(|o| o.as_i64().unwrap_or(0).clamp(0, 8) as usize)
                    .collect();
                if w.len() < 3 {
                    return None;
                }
                let size = s.dict.get(b"Size").and_then(|o| o.as_i64()).unwrap_or(0);
                let idx: Vec<i64> = match s.dict.get(b"Index").and_then(|o| o.as_array()) {
                    Some(a) => a.iter().map(|o| o.as_i64().unwrap_or(0)).collect(),
                    None => vec![0, size],
                };
                let rl = w[0] + w[1] + w[2];
                if rl == 0 {
                    return None;
                }
                let mut pos = 0;
                let field = |d: &[u8], p: usize, n: usize| -> u64 {
                    d[p..p + n].iter().fold(0u64, |a, &b| a << 8 | b as u64)
                };
                for pair in idx.chunks(2) {
                    if pair.len() < 2 {
                        break;
                    }
                    if pair[1] > 10_000_000 {
                        self.cap("cross-reference entries per section (10000000)");
                    }
                    for i in 0..pair[1].clamp(0, 10_000_000) {
                        if pos + rl > data.len() {
                            break;
                        }
                        let t = if w[0] == 0 {
                            1
                        } else {
                            field(&data, pos, w[0])
                        };
                        let f2 = field(&data, pos + w[0], w[1]);
                        pos += rl;
                        let n = (pair[0] + i) as u32;
                        let e = match t {
                            1 if f2 > 0 => XEntry::Off(f2 as usize),
                            2 => XEntry::InStm(f2 as u32),
                            _ => continue,
                        };
                        self.xref.entry(n).or_insert(e);
                    }
                }
                Some(s.dict.clone())
            }
        }
    }

    /// Scan the whole file for "n g obj" and "trailer" (repair of damaged files).
    fn reconstruct(&mut self) {
        let map = self.scan_objects();
        self.xref.clear();
        for (&n, &o) in map.iter() {
            self.xref.insert(n, XEntry::Off(o));
        }
        self.scanned = Some(map);
        // Trailers, last one wins.
        let mut pos = 0;
        let mut tr = Dict::default();
        while let Some(p) = find(&self.buf, b"trailer", pos) {
            if self.over() {
                break;
            }
            let mut lx = Lexer::new(&self.buf, p + 7);
            let t = lx.next();
            if let Obj::Dict(d) = self.parse(&mut lx, t) {
                for (k, v) in d.entries() {
                    tr.entries_mut().push((k.clone(), v.clone()));
                }
            }
            pos = p + 7;
        }
        // Trailer keys from cross-reference streams (not encrypted).
        let nums: Vec<u32> = self.xref.keys().copied().collect();
        let mut objstms = Vec::new();
        for &n in &nums {
            if let Obj::Stream(s) = self.get(n) {
                match s.dict.name(b"Type") {
                    Some(b"ObjStm") => objstms.push(n),
                    Some(b"XRef") => {
                        for k in [&b"Root"[..], b"Info", b"Encrypt", b"ID"] {
                            if let (Some(v), None) = (s.dict.get(k), tr.get(k)) {
                                tr.entries_mut().push((k.to_vec(), v.clone()));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        self.trailer = tr.clone();
        self.cache.borrow_mut().clear();
        self.setup_crypt();
        // Objects inside object streams (only where not present directly).
        for n in objstms {
            if let Some(m) = self.objstm_objects(n) {
                for &k in m.keys() {
                    self.xref.entry(k).or_insert(XEntry::InStm(n));
                }
            }
        }
        if !self.root_ok(&tr) {
            let mut nums: Vec<u32> = self.xref.keys().copied().collect();
            nums.sort();
            let mut catalog = None;
            for n in nums {
                if let Some(d) = self.get(n).as_dict()
                    && d.name(b"Type") == Some(b"Catalog")
                    && d.get(b"Pages").is_some()
                {
                    catalog = Some(n);
                }
            }
            if let Some(c) = catalog {
                tr.entries_mut().push((b"Root".to_vec(), Obj::Ref(c, 0)));
            }
        }
        self.trailer = tr;
    }

    fn scan_objects(&self) -> HashMap<u32, usize> {
        let b = &self.buf;
        let mut map = HashMap::new();
        let mut pos = 0;
        while let Some(p) = find(b, b"obj", pos) {
            pos = p + 3;
            if map.len() & 0xFFF == 0 && self.over() {
                break;
            }
            if p > 0 && !is_ws(b[p - 1]) {
                continue;
            }
            // Walk back over: ws gen ws num
            let mut i = p;
            while i > 0 && is_ws(b[i - 1]) {
                i -= 1;
            }
            let ge = i;
            while i > 0 && b[i - 1].is_ascii_digit() {
                i -= 1;
            }
            if i == ge {
                continue;
            }
            let gs = i;
            while i > 0 && is_ws(b[i - 1]) {
                i -= 1;
            }
            if i == gs {
                continue;
            }
            let ne = i;
            while i > 0 && b[i - 1].is_ascii_digit() {
                i -= 1;
            }
            if i == ne || ne - i > 10 {
                continue;
            }
            if i > 0 && !(is_ws(b[i - 1]) || crate::obj::is_delim(b[i - 1])) {
                continue;
            }
            if let Ok(n) = std::str::from_utf8(&b[i..ne]).unwrap_or("x").parse::<u32>() {
                map.insert(n, i);
            }
        }
        map
    }

    fn setup_crypt(&mut self) {
        let Some(e) = self.trailer.get(b"Encrypt").cloned() else {
            return;
        };
        if let Obj::Ref(n, _) = e {
            self.encrypt_ref = Some(n);
        }
        let Some(ed) = self.resolve(&e).as_dict().cloned() else {
            return;
        };
        if ed.name(b"Filter") != Some(b"Standard") {
            self.needs_password = true;
            return;
        }
        let gi = |k: &[u8], d: i64| ed.get(k).and_then(|o| o.as_i64()).unwrap_or(d);
        let gs = |k: &[u8]| {
            ed.get(k)
                .and_then(|o| o.as_str())
                .map(|s| s.to_vec())
                .unwrap_or_default()
        };
        let v = gi(b"V", 0);
        let r = gi(b"R", 2);
        let id0 = self
            .trailer
            .get(b"ID")
            .and_then(|o| o.as_array())
            .and_then(|a| a.first())
            .and_then(|o| o.as_str())
            .map(|s| s.to_vec())
            .unwrap_or_default();
        let enc_md = !matches!(ed.get(b"EncryptMetadata"), Some(Obj::Bool(false)));
        let method_of = |name: Option<&[u8]>| -> Method {
            let name = match name {
                Some(n) => n,
                None => return Method::None,
            };
            if name == b"Identity" {
                return Method::None;
            }
            let cfm = ed
                .get(b"CF")
                .and_then(|o| o.as_dict())
                .and_then(|cf| cf.get(name))
                .and_then(|o| o.as_dict())
                .and_then(|d| d.name(b"CFM").map(|n| n.to_vec()));
            match cfm.as_deref() {
                Some(b"AESV2") => Method::AesV2,
                Some(b"AESV3") => Method::AesV3,
                Some(b"None") => Method::None,
                _ => Method::Rc4,
            }
        };
        let (stm, str_) = if v >= 4 {
            (
                method_of(Some(ed.name(b"StmF").unwrap_or(b"Identity"))),
                method_of(Some(ed.name(b"StrF").unwrap_or(b"Identity"))),
            )
        } else {
            (Method::Rc4, Method::Rc4)
        };
        let (o, u, ue) = (gs(b"O"), gs(b"U"), gs(b"UE"));
        let p = Params {
            r,
            length_bits: gi(b"Length", 40),
            o: &o,
            u: &u,
            ue: &ue,
            p: gi(b"P", 0),
            id0: &id0,
            encrypt_metadata: enc_md,
            stm,
            str_,
        };
        match Crypt::new(&p) {
            Some(c) => self.crypt = Some(c),
            None => self.needs_password = true,
        }
        self.cache.borrow_mut().clear();
        self.objstm.borrow_mut().clear();
    }

    fn decrypt_strings(&self, o: &mut Obj, id: (u32, u16)) {
        let Some(c) = &self.crypt else { return };
        match o {
            Obj::Str(s) => *s = c.decrypt(c.str_, id, s),
            Obj::Array(a) => a.iter_mut().for_each(|x| self.decrypt_strings(x, id)),
            Obj::Dict(d) => d
                .entries_mut()
                .iter_mut()
                .for_each(|(_, x)| self.decrypt_strings(x, id)),
            _ => {}
        }
    }

    /// Parse "n g obj ..." at an offset.
    fn parse_indirect_at(&self, off: usize) -> Option<(u32, Obj)> {
        let b = &self.buf;
        let mut lx = Lexer::new(b, off);
        let Tok::Int(n) = lx.next() else { return None };
        let Tok::Int(g) = lx.next() else { return None };
        let Tok::Kw(b"obj") = lx.next() else {
            return None;
        };
        let t = lx.next();
        let mut o = self.parse(&mut lx, t);
        let id = (n as u32, g as u16);
        if let Obj::Dict(d) = &o {
            let _save = lx.pos;
            if let Tok::Kw(b"stream") = lx.next() {
                let mut p = lx.pos;
                if b.get(p) == Some(&b'\r') {
                    p += 1;
                }
                if b.get(p) == Some(&b'\n') {
                    p += 1;
                }
                let len = d
                    .get(b"Length")
                    .map(|l| self.resolve_len(l))
                    .unwrap_or(None);
                let end = match len {
                    Some(l)
                        if l >= 0
                            && p + (l as usize) <= b.len()
                            && Self::endstream_at(b, p + l as usize) =>
                    {
                        p + l as usize
                    }
                    _ => {
                        let e = find(b, b"endstream", p).unwrap_or(b.len());
                        let mut e2 = e;
                        if e2 > p && b[e2 - 1] == b'\n' {
                            e2 -= 1;
                        }
                        if e2 > p && b[e2 - 1] == b'\r' {
                            e2 -= 1;
                        }
                        e2
                    }
                };
                let mut d = d.clone();
                if Some(n as u32) != self.encrypt_ref {
                    self.decrypt_strings_dict(&mut d, id);
                }
                return Some((
                    n as u32,
                    Obj::Stream(Rc::new(Stream {
                        dict: d,
                        start: p,
                        end,
                        id,
                    })),
                ));
            }
        }
        if Some(n as u32) != self.encrypt_ref {
            self.decrypt_strings(&mut o, id);
        }
        Some((n as u32, o))
    }

    fn decrypt_strings_dict(&self, d: &mut Dict, id: (u32, u16)) {
        d.entries_mut()
            .iter_mut()
            .for_each(|(_, x)| self.decrypt_strings(x, id));
    }

    fn endstream_at(b: &[u8], mut p: usize) -> bool {
        while p < b.len() && is_ws(b[p]) {
            p += 1;
        }
        b[p.min(b.len())..].starts_with(b"endstream")
    }

    fn resolve_len(&self, l: &Obj) -> Option<i64> {
        match l {
            Obj::Int(i) => Some(*i),
            Obj::Ref(n, _) => {
                // Avoid deep recursion: a length object is a plain number.
                match self.xref.get(n) {
                    Some(XEntry::Off(o)) => {
                        let mut lx = Lexer::new(&self.buf, *o);
                        lx.next();
                        lx.next();
                        lx.next();
                        match lx.next() {
                            Tok::Int(i) => Some(i),
                            _ => None,
                        }
                    }
                    _ => self.get(*n).as_i64(),
                }
            }
            _ => None,
        }
    }

    pub fn get(&self, n: u32) -> Obj {
        if let Some(o) = self.cache.borrow().get(&n) {
            return o.clone();
        }
        if self.depth.get() > 32 {
            self.cap("object loading nesting (33)");
        }
        if self.depth.get() > 32 || self.over() {
            return Obj::Null;
        }
        self.depth.set(self.depth.get() + 1);
        let o = self.load_obj(n);
        self.depth.set(self.depth.get() - 1);
        self.cache.borrow_mut().insert(n, o.clone());
        o
    }

    fn load_obj(&self, n: u32) -> Obj {
        match self.xref.get(&n).copied() {
            Some(XEntry::Off(off)) => {
                if let Some((num, o)) = self.parse_indirect_at(off)
                    && num == n
                {
                    return o;
                }
                // Wrong offset: fall back to a scan of the file.
                if let Some(off2) = self.scan_lookup(n)
                    && off2 != off
                    && let Some((num, o)) = self.parse_indirect_at(off2)
                    && num == n
                {
                    return o;
                }
                Obj::Null
            }
            Some(XEntry::InStm(s)) => self
                .objstm_objects(s)
                .and_then(|m| m.get(&n).cloned())
                .unwrap_or(Obj::Null),
            None => match self.scan_lookup(n) {
                Some(off) => self
                    .parse_indirect_at(off)
                    .filter(|(num, _)| *num == n)
                    .map(|(_, o)| o)
                    .unwrap_or(Obj::Null),
                None => Obj::Null,
            },
        }
    }

    fn scan_lookup(&self, n: u32) -> Option<usize> {
        if let Some(m) = &self.scanned {
            return m.get(&n).copied();
        }
        self.lazy_scan
            .get_or_init(|| self.scan_objects())
            .get(&n)
            .copied()
    }

    fn objstm_objects(&self, s: u32) -> Option<Rc<HashMap<u32, Obj>>> {
        if let Some(m) = self.objstm.borrow().get(&s) {
            return Some(m.clone());
        }
        // Mark as in progress to stop cycles.
        self.objstm.borrow_mut().insert(s, Rc::new(HashMap::new()));
        let so = self.get(s);
        let Obj::Stream(st) = so else { return None };
        let data = self.stream_data(&st)?;
        let n = st
            .dict
            .get(b"N")
            .and_then(|o| self.resolve(o).as_i64())
            .unwrap_or(0);
        if n > 1_000_000 {
            self.cap("objects per object stream (1000000)");
        }
        let n = n.clamp(0, 1_000_000) as usize;
        let first = st
            .dict
            .get(b"First")
            .and_then(|o| self.resolve(o).as_i64())
            .unwrap_or(0)
            .max(0) as usize;
        let mut lx = Lexer::new(&data, 0);
        let mut hdr = Vec::with_capacity(n);
        for _ in 0..n {
            match (lx.next(), lx.next()) {
                (Tok::Int(num), Tok::Int(off)) if num >= 0 && off >= 0 => {
                    hdr.push((num as u32, off as usize))
                }
                _ => break,
            }
        }
        let mut m = HashMap::new();
        for (num, off) in hdr {
            let p = first + off;
            if p >= data.len() {
                continue;
            }
            let mut lx = Lexer::new(&data, p);
            let t = lx.next();
            let o = self.parse(&mut lx, t);
            m.entry(num).or_insert(o);
        }
        let m = Rc::new(m);
        self.objstm.borrow_mut().insert(s, m.clone());
        Some(m)
    }

    pub fn resolve(&self, o: &Obj) -> Obj {
        let mut cur = o.clone();
        for _ in 0..16 {
            match cur {
                Obj::Ref(n, _) => cur = self.get(n),
                _ => return cur,
            }
        }
        self.cap("reference chain (16)");
        Obj::Null
    }

    pub fn rdict(&self, o: Option<&Obj>) -> Option<Dict> {
        o.map(|o| self.resolve(o))
            .and_then(|o| o.as_dict().cloned())
    }

    /// Decoded data of a stream (decrypted, filters applied).
    pub fn stream_data(&self, s: &Stream) -> Option<Vec<u8>> {
        self.stream_data_raw(s, true)
    }

    fn stream_data_raw(&self, s: &Stream, decrypt: bool) -> Option<Vec<u8>> {
        if self.over() {
            return None;
        }
        let raw = &self.buf[s.start.min(self.buf.len())..s.end.min(self.buf.len())];
        let f = s.dict.get(b"Filter").map(|o| self.resolve(o));
        let p = s
            .dict
            .get(b"DecodeParms")
            .or_else(|| s.dict.get(b"DP"))
            .map(|o| self.resolve(o));
        let p = p.map(|p| match p {
            Obj::Array(a) => Obj::Array(a.iter().map(|x| self.resolve(x)).collect()),
            x => x,
        });
        let (names, parms) = filters::filter_list(f.as_ref(), p.as_ref());
        for p in parms.iter().flatten() {
            if p.get(b"Predictor").and_then(|o| o.as_i64()).unwrap_or(1) >= 2 {
                for (name, max, bound) in [
                    (&b"Colors"[..], 32, "predictor colors (32)"),
                    (
                        &b"BitsPerComponent"[..],
                        16,
                        "predictor bits per component (16)",
                    ),
                    (&b"Columns"[..], 1 << 20, "predictor columns (1048576)"),
                ] {
                    if p.get(name)
                        .and_then(|o| o.as_i64())
                        .is_some_and(|n| n > max)
                    {
                        self.cap(bound);
                    }
                }
            }
        }
        let dec;
        let raw = match (&self.crypt, decrypt) {
            (Some(c), true) if s.dict.name(b"Type") != Some(b"XRef") => {
                let mut m = c.stm;
                if names.first().map(|n| n.as_slice()) == Some(b"Crypt") {
                    let nm = parms
                        .first()
                        .cloned()
                        .flatten()
                        .and_then(|d| d.name(b"Name").map(|n| n.to_vec()));
                    if nm.as_deref().unwrap_or(b"Identity") == b"Identity" {
                        m = Method::None;
                    }
                }
                // Metadata left unencrypted (EncryptMetadata false, or producers such as Ghostscript that
                // write plain XMP into encrypted files).
                if s.dict.name(b"Type") == Some(b"Metadata")
                    && (!c.encrypt_metadata
                        || raw.starts_with(b"<?xpacket")
                        || raw.starts_with(b"<x:xmpmeta"))
                {
                    m = Method::None;
                }
                dec = c.decrypt(m, s.id, raw);
                &dec[..]
            }
            _ => raw,
        };
        let left = MAX_DECODED_TOTAL.saturating_sub(self.decoded_bytes.get());
        let limit = filters::MAX_STREAM.min(left);
        if limit == 0 {
            self.cap("total decoded stream bytes (2147483648)");
            return None;
        }
        let (out, capped) = filters::decode(raw, &names, &parms, limit).ok()?;
        if capped {
            self.cap(if left < filters::MAX_STREAM {
                "total decoded stream bytes (2147483648)"
            } else {
                "decoded stream bytes (134217728)"
            });
        }
        self.decoded_bytes.set(self.decoded_bytes.get() + out.len());
        Some(out)
    }

    pub fn catalog(&self) -> Option<Dict> {
        self.rdict(self.trailer.get(b"Root"))
    }

    /// Pages in order, each with its inherited resources (and the page object's ref when known).
    pub fn pages(&self) -> Vec<Dict> {
        let mut out = Vec::new();
        let Some(cat) = self.catalog() else {
            return self.pages_by_scan();
        };
        let Some(root) = cat.get(b"Pages").cloned() else {
            return self.pages_by_scan();
        };
        let mut seen = HashSet::new();
        // Iterative walk: stack of (node, inherited resources)
        let mut stack: Vec<(Obj, Option<Obj>)> = vec![(root, None)];
        while let Some((node, inh)) = stack.pop() {
            if out.len() > 200_000 {
                self.cap("pages (200001)");
                break;
            }
            if let Obj::Ref(n, _) = node
                && !seen.insert(n)
            {
                continue;
            }
            let Some(d) = self.resolve(&node).as_dict().cloned() else {
                continue;
            };
            let res = d.get(b"Resources").cloned().or(inh);
            let kids = d.get(b"Kids").map(|k| self.resolve(k));
            let is_pages = d.name(b"Type") == Some(b"Pages")
                || (d.name(b"Type") != Some(b"Page") && kids.is_some());
            if is_pages {
                if let Some(Obj::Array(k)) = kids {
                    for kid in k.into_iter().rev() {
                        stack.push((kid, res.clone()));
                    }
                }
            } else {
                let mut d = d;
                if let Some(r) = res {
                    d.entries_mut().push((b"Resources".to_vec(), r));
                }
                out.push(d);
            }
        }
        if out.is_empty() {
            return self.pages_by_scan();
        }
        out
    }

    fn pages_by_scan(&self) -> Vec<Dict> {
        self.recovered.set(true);
        let map = self.scan_objects();
        let mut nums: Vec<(usize, u32)> = map.iter().map(|(n, o)| (*o, *n)).collect();
        nums.sort();
        let mut out = Vec::new();
        for (_, n) in nums {
            if out.len() > 200_000 {
                self.cap("pages (200001)");
                break;
            }
            if let Some(d) = self.get(n).as_dict()
                && d.name(b"Type") == Some(b"Page")
            {
                out.push(d.clone());
            }
        }
        out
    }
}
