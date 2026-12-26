//! Content streams (ISO 32000-1, 8-9): text state, text showing, form XObjects, marked content,
//! and turning positioned glyphs into lines and words.
use crate::doc::Doc;
use crate::font::Font;
use crate::obj::{Dict, Lexer, Obj, Tok, is_ws, parse_from};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

type M = [f64; 6];
const ID: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn mul(a: &M, b: &M) -> M {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

#[derive(Clone, Debug)]
pub struct Glyph {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub ex: f64,
    pub ey: f64,
    pub size: f64,
    pub sp: f64,
    pub ang: f64,
    /// Horizontally painted text: invisible OCR and clipping-only letters have no visible gap.
    painted: bool,
    /// Drawn as ordinary filled text in any colour (not an invisible OCR layer).
    shown: bool,
    /// A positive-width PDF space on which the producer applied negative word spacing.
    squeezed_space: bool,
    /// Replacement text (ActualText): its position only orders it.
    pub unplaced: bool,
    /// Where all that a right-to-left replacement stands for was drawn: lowest, highest and
    /// baseline, in the glyph's own direction.
    pub hull: Option<(f64, f64, f64)>,
    /// A whole line with right-to-left letters, already in reading order (`rtl::arrange`).
    pub line: bool,
    /// Whether such a line holds replacement text.
    pub replaced: bool,
    /// A mark without a Unicode value, placed at its middle; only `rtl::arrange` reads it.
    pub nameless: bool,
}

#[derive(Clone)]
struct GS {
    ctm: M,
    tc: f64,
    tw: f64,
    painted_text: bool,
    black_fill: bool,
    simple_ink: bool,
    th: f64,
    tl: f64,
    rise: f64,
    fs: f64,
    font: Option<Rc<Font>>,
}

pub struct Interp<'a> {
    doc: &'a Doc,
    fonts: HashMap<u32, Rc<Font>>,
    pub glyphs: Vec<Glyph>,
    pub ops: u64,
    pub max_ops: u64,
    pub deadline: Instant,
    pub stopped: bool,
    active_forms: HashSet<u32>,
    depth: u32,
    actual: Vec<Option<Actual>>,
    pub max_glyphs: usize,
    forms_run: u64,
    pub capped: bool,
    /// Bytes of content held at once (page plus nested forms); capped at MAX_LIVE.
    live: usize,
    /// Also give marks without a Unicode value to `rtl::arrange`.
    pub nameless: bool,
    /// The box of the path being built; None when empty.
    path: Option<[f64; 4]>,
    /// A conservative envelope of non-text paint; not a reconstruction of the page.
    artwork: Option<[f64; 4]>,
}

/// Most content bytes held at once; beyond it further streams are skipped and the page marked capped.
const MAX_LIVE: usize = 256 << 20;

/// A replacement (ActualText) being read: where its glyphs start, its text, the box of what is
/// painted in it, and the place an empty inner replacement left.
struct Actual {
    start: usize,
    text: String,
    painted: Option<[f64; 4]>,
    anchor: Option<Glyph>,
    /// Extent of the glyphs drawn in it, also those without text: angle, lowest, highest,
    /// baseline and width of the widest.
    drawn: Option<[f64; 5]>,
}

/// A glyph standing at box `b` only to order replacement text that has no drawn glyph.
fn anchor_glyph(b: [f64; 4]) -> Glyph {
    let size = (b[3] - b[1]).clamp(1.0, 100.0);
    Glyph {
        text: String::new(),
        x: b[0],
        y: b[1],
        ex: b[2],
        ey: b[1],
        size,
        sp: size * 0.25,
        ang: 0.0,
        painted: false,
        shown: false,
        squeezed_space: false,
        unplaced: true,
        hull: None,
        line: false,
        replaced: false,
        nameless: false,
    }
}

/// The box holding both.
fn union(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// The whole plane: a paint of unknown extent.
const EVERYWHERE: [f64; 4] = [f64::MIN, f64::MIN, f64::MAX, f64::MAX];

fn num(o: &Obj) -> f64 {
    o.as_f64().unwrap_or(0.0)
}

impl<'a> Interp<'a> {
    fn cap(&mut self, bound: &'static str) {
        self.capped = true;
        self.doc.cap(bound);
    }
    pub fn new(doc: &'a Doc, deadline: Instant) -> Self {
        Interp {
            doc,
            fonts: HashMap::new(),
            glyphs: Vec::new(),
            live: 0,
            ops: 0,
            max_ops: 200_000_000,
            deadline,
            stopped: false,
            active_forms: HashSet::new(),
            depth: 0,
            actual: Vec::new(),
            max_glyphs: 1_000_000,
            forms_run: 0,
            capped: false,
            nameless: false,
            path: None,
            artwork: None,
        }
    }
    /// Keep the box of what is painted inside a replacement, to place one without glyphs.
    fn paint(&mut self, b: [f64; 4]) {
        if let Some(a) = self.actual.iter_mut().rev().flatten().next() {
            a.painted = Some(a.painted.map_or(b, |p| union(p, b)));
        }
    }
    fn paint_art(&mut self, b: [f64; 4]) {
        self.artwork = Some(self.artwork.map_or(b, |previous| union(previous, b)));
        self.paint(b);
    }
    /// User-space box of four points.
    fn bbox(points: &[(f64, f64)]) -> [f64; 4] {
        points
            .iter()
            .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, (x, y)| {
                [b[0].min(*x), b[1].min(*y), b[2].max(*x), b[3].max(*y)]
            })
    }
    fn at(m: &M, x: f64, y: f64) -> (f64, f64) {
        (x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5])
    }

    fn font(&mut self, res: &Dict, name: &[u8]) -> Option<Rc<Font>> {
        // A missing or broken font: read its codes with a standard font rather than drop the text.
        let f = self.font_inner(res, name);
        if f.is_some() {
            return f;
        }
        if let Some(f) = self.fonts.get(&u32::MAX) {
            return Some(f.clone());
        }
        let f = Rc::new(Font::load(self.doc, &Dict::default()));
        self.fonts.insert(u32::MAX, f.clone());
        Some(f)
    }

    fn font_inner(&mut self, res: &Dict, name: &[u8]) -> Option<Rc<Font>> {
        let fonts = self.doc.rdict(res.get(b"Font"))?;
        let r = fonts.get(name)?.clone();
        if let Obj::Ref(n, _) = r {
            if let Some(f) = self.fonts.get(&n) {
                return Some(f.clone());
            }
            let fd = self.doc.resolve(&r).as_dict()?.clone();
            let f = Rc::new(Font::load(self.doc, &fd));
            self.fonts.insert(n, f.clone());
            return Some(f);
        }
        let fd = self.doc.resolve(&r).as_dict()?.clone();
        Some(Rc::new(Font::load(self.doc, &fd)))
    }

    pub fn run_page(&mut self, page: &Dict) {
        let res = self.doc.rdict(page.get(b"Resources")).unwrap_or_default();
        let mut data = Vec::new();
        match page.get(b"Contents").map(|o| self.doc.resolve(o)) {
            Some(Obj::Stream(s)) => {
                if let Some(d) = self.doc.stream_data(&s) {
                    data = d;
                }
            }
            Some(Obj::Array(a)) => {
                for c in a.iter() {
                    if let Obj::Stream(s) = self.doc.resolve(c)
                        && let Some(d) = self.doc.stream_data(&s)
                    {
                        if data.len() + d.len() > crate::filters::MAX_STREAM {
                            self.cap("joined page stream bytes (134217728)");
                            break;
                        }
                        data.extend_from_slice(&d);
                        data.push(b'\n');
                    }
                }
            }
            _ => {}
        }
        let gs = GS {
            ctm: ID,
            tc: 0.0,
            tw: 0.0,
            painted_text: true,
            black_fill: true,
            simple_ink: true,
            th: 1.0,
            tl: 0.0,
            rise: 0.0,
            fs: 0.0,
            font: None,
        };
        self.path = None;
        self.artwork = None;
        self.live = data.len();
        self.run(&data, &res, gs);
        // Print can place non-text art before *or after* its searchable text.
        // On overlapping paint, glyph positions are no proof of the visible ink.
        if let Some([x0, y0, x1, y1]) = self.artwork {
            for g in &mut self.glyphs {
                if g.squeezed_space
                    && x0 - g.size <= g.x
                    && g.x <= x1 + g.size
                    && y0 - g.size <= g.y
                    && g.y <= y1 + g.size
                {
                    g.squeezed_space = false;
                }
            }
        }
        self.live = 0;
    }

    fn run(&mut self, data: &[u8], res: &Dict, gs0: GS) {
        let mut lx = Lexer::new(data, 0);
        let mut st: Vec<Obj> = Vec::new();
        let mut gs = gs0;
        let mut stack: Vec<GS> = Vec::new();
        let (mut tm, mut tlm) = (ID, ID);
        loop {
            if self.stopped {
                return;
            }
            let t = lx.next();
            let op = match t {
                Tok::Eof => break,
                Tok::Kw(k) => k,
                t => {
                    if st.len() < 4096 {
                        let o = parse_from(&mut lx, t, false, 0);
                        st.push(o);
                    } else {
                        self.cap("content operands (4096)");
                        parse_from(&mut lx, t, false, 0);
                    }
                    if lx.capped {
                        self.cap("object nesting (64)");
                    }
                    continue;
                }
            };
            self.ops += 1;
            if self.ops & 0xFFFF == 0 && (Instant::now() > self.deadline || self.ops > self.max_ops)
            {
                if self.ops > self.max_ops {
                    self.cap("content operators (200000000)");
                }
                self.stopped = true;
                return;
            }
            let n = st.len();
            let a = |i: usize| -> f64 { if n >= i { num(&st[n - i]) } else { 0.0 } };
            // Optional print/view layers need a renderer to determine visibility.
            // Preserve explicit word boundaries throughout such a page.
            if matches!(op, b"BDC" | b"BMC") && st.first().and_then(Obj::as_name) == Some(b"OC") {
                self.artwork = Some(EVERYWHERE);
            }
            match op {
                b"q" => {
                    if stack.len() < 256 {
                        stack.push(gs.clone());
                    } else {
                        self.cap("graphics state nesting (256)");
                    }
                }
                b"Q" => {
                    if let Some(g) = stack.pop() {
                        gs = g;
                    }
                }
                b"cm" if n >= 6 => {
                    let m = [a(6), a(5), a(4), a(3), a(2), a(1)];
                    gs.ctm = mul(&m, &gs.ctm);
                }
                b"BT" => {
                    tm = ID;
                    tlm = ID;
                }
                b"re" if n >= 4 => {
                    let (x, y, w, h) = (a(4), a(3), a(2), a(1));
                    let b = Self::bbox(
                        &[(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
                            .map(|(px, py)| Self::at(&gs.ctm, px, py)),
                    );
                    self.path = Some(self.path.map_or(b, |p| union(p, b)));
                }
                b"m" | b"l" | b"c" | b"v" | b"y" => {
                    let mut x = None;
                    for v in st.iter().filter_map(|o| o.as_f64()) {
                        match x.take() {
                            None => x = Some(v),
                            Some(px) => {
                                let b = Self::bbox(&[Self::at(&gs.ctm, px, v)]);
                                self.path = Some(self.path.map_or(b, |p| union(p, b)));
                            }
                        }
                    }
                }
                b"f" | b"F" | b"f*" => {
                    if let Some(b) = self.path.take() {
                        self.paint_art(b);
                    }
                }
                // How far a stroke or a shading reaches is not followed.
                b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*" => {
                    if self.path.take().is_some() {
                        self.paint_art(EVERYWHERE);
                    }
                }
                b"n" => self.path = None,
                b"sh" => self.paint_art(EVERYWHERE),
                b"Tc" => gs.tc = a(1),
                b"Tw" => gs.tw = a(1),
                b"Tr" => gs.painted_text = n == 1 && a(1) == 0.0,
                b"g" => gs.black_fill = n == 1 && a(1) == 0.0,
                b"rg" => gs.black_fill = n == 3 && (1..=3).all(|i| a(i) == 0.0),
                b"k" => gs.black_fill = n == 4 && a(1) == 1.0 && (2..=4).all(|i| a(i) == 0.0),
                b"cs" | b"sc" | b"scn" => gs.black_fill = false,
                // Clipping and other graphics/opacity states are not a visibility proof.
                b"W" | b"W*" | b"gs" => gs.simple_ink = false,
                b"Tz" => gs.th = a(1) / 100.0,
                b"TL" => gs.tl = a(1),
                b"Ts" => gs.rise = a(1),
                b"Tf" if n >= 2 => {
                    gs.fs = a(1);
                    if let Some(name) = st[n - 2].as_name() {
                        let name = name.to_vec();
                        gs.font = self.font(res, &name);
                    }
                }
                b"Td" => {
                    tlm = mul(&[1.0, 0.0, 0.0, 1.0, a(2), a(1)], &tlm);
                    tm = tlm;
                }
                b"TD" => {
                    gs.tl = -a(1);
                    tlm = mul(&[1.0, 0.0, 0.0, 1.0, a(2), a(1)], &tlm);
                    tm = tlm;
                }
                b"Tm" if n >= 6 => {
                    tlm = [a(6), a(5), a(4), a(3), a(2), a(1)];
                    tm = tlm;
                }
                b"T*" => {
                    tlm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -gs.tl], &tlm);
                    tm = tlm;
                }
                b"Tj" => {
                    if let Some(Obj::Str(s)) = st.last() {
                        let s = s.clone();
                        self.show(&s, &gs, &mut tm);
                    }
                }
                b"'" => {
                    tlm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -gs.tl], &tlm);
                    tm = tlm;
                    if let Some(Obj::Str(s)) = st.last() {
                        let s = s.clone();
                        self.show(&s, &gs, &mut tm);
                    }
                }
                b"\"" if n >= 3 => {
                    gs.tw = a(3);
                    gs.tc = a(2);
                    tlm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -gs.tl], &tlm);
                    tm = tlm;
                    if let Some(Obj::Str(s)) = st.last() {
                        let s = s.clone();
                        self.show(&s, &gs, &mut tm);
                    }
                }
                b"TJ" => {
                    if let Some(Obj::Array(arr)) = st.last() {
                        let arr = arr.clone();
                        for x in arr.iter() {
                            match x {
                                Obj::Str(s) => self.show(s, &gs, &mut tm),
                                Obj::Int(_) | Obj::Real(_) => {
                                    let v = -num(x) / 1000.0 * gs.fs;
                                    let vertical = gs.font.as_ref().is_some_and(|f| f.vertical);
                                    if vertical {
                                        tm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, v], &tm);
                                    } else {
                                        tm = mul(&[1.0, 0.0, 0.0, 1.0, v * gs.th, 0.0], &tm);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                b"Do" => {
                    if let Some(name) = st.last().and_then(|o| o.as_name()).map(|n| n.to_vec()) {
                        self.do_xobject(res, &name, &gs);
                    }
                }
                b"BDC" => {
                    let props = st.last().cloned();
                    let pd = match props {
                        Some(Obj::Dict(d)) => Some(d),
                        Some(Obj::Name(n)) => self
                            .doc
                            .rdict(res.get(b"Properties"))
                            .and_then(|p| self.doc.rdict(p.get(&n))),
                        _ => None,
                    };
                    let at = pd
                        .and_then(|d| d.get(b"ActualText").map(|o| self.doc.resolve(o)))
                        .and_then(|o| o.as_str().map(crate::obj::text_string));
                    if self.actual.len() < 1024 {
                        let start = self.glyphs.len();
                        self.actual.push(at.map(|text| Actual {
                            start,
                            text,
                            painted: None,
                            anchor: None,
                            drawn: None,
                        }));
                    } else {
                        self.cap("marked content nesting (1024)");
                    }
                }
                b"BMC" => {
                    if self.actual.len() < 1024 {
                        self.actual.push(None);
                    } else {
                        self.cap("marked content nesting (1024)");
                    }
                }
                b"EMC" => {
                    if let Some(Some(a)) = self.actual.pop()
                        && let Some(anchor) = {
                            if let Some(b) = a.painted {
                                self.paint(b);
                            }
                            self.apply_actual(a)
                        }
                        && let Some(outer) = self.actual.iter_mut().rev().flatten().next()
                    {
                        // An empty replacement leaves its glyphs' place to the one around it.
                        outer.anchor.get_or_insert(anchor);
                    }
                }
                b"BI" => {
                    skip_inline_image(&mut lx);
                    let pts = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
                        .map(|(x, y)| Self::at(&gs.ctm, x, y));
                    self.paint_art(Self::bbox(&pts));
                }
                _ => {}
            }
            st.clear();
        }
    }

    /// Replace the glyphs shown inside a marked-content span with its ActualText. The text
    /// is logical: it need not match the glyphs one for one, in number, order or place, so it
    /// is never placed (`unplaced`). A position is kept only to order the text: the first drawn
    /// glyph's, else that of glyphs an empty inner replacement removed, of what was painted in
    /// the span, or of the text before it. Control characters other than tab, carriage return
    /// and line feed are dropped; a value left empty is an empty replacement, which removes its
    /// glyphs and returns the first one's place for the replacement around it.
    fn apply_actual(&mut self, a: Actual) -> Option<Glyph> {
        if a.start > self.glyphs.len() {
            return None;
        }
        let shown: Vec<Glyph> = self.glyphs.drain(a.start..).collect();
        let text: String = a
            .text
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\t' | '\r' | '\n'))
            .collect();
        if text.is_empty() {
            return shown.into_iter().next().or(a.anchor);
        }
        let mut g = match (shown.first(), shown.last()) {
            (Some(first), Some(last)) => {
                let mut g = first.clone();
                g.ex = last.ex;
                g.ey = last.ey;
                g
            }
            _ => a
                .anchor
                // What was painted in the span, when its box is finite and of page size.
                .or_else(|| {
                    a.painted
                        .filter(|b| b.iter().all(|v| v.is_finite() && v.abs() < 1e6))
                        .map(anchor_glyph)
                })
                .or_else(|| {
                    // After the text before it, one space width on: a word of its own.
                    self.glyphs.last().map(|p| Glyph {
                        x: p.ex + p.sp.max(p.size * 0.25),
                        y: p.ey,
                        ex: p.ex + p.sp.max(p.size * 0.25),
                        ..p.clone()
                    })
                })
                .unwrap_or_else(|| anchor_glyph([0.0, 0.0, 0.0, 1.0])),
        };
        g.hull = a
            .drawn
            .filter(|_| text.chars().any(rtl))
            .map(|[_, lo, hi, base, _]| (lo, hi, base));
        g.text = text;
        g.unplaced = true;
        self.glyphs.push(g);
        None
    }

    fn do_xobject(&mut self, res: &Dict, name: &[u8], gs: &GS) {
        if self.depth >= 16 {
            self.cap("form nesting (16)");
            return;
        }
        // Forms that call forms can fan out exponentially; bound the total number of calls.
        self.forms_run += 1;
        if self.forms_run > 100_000 {
            self.cap("form calls (100000)");
            return;
        }
        let Some(xo) = self.doc.rdict(res.get(b"XObject")) else {
            return;
        };
        let Some(r) = xo.get(name).cloned() else {
            return;
        };
        let key = match r {
            Obj::Ref(n, _) => n,
            _ => u32::MAX,
        };
        if self.active_forms.contains(&key) {
            return;
        }
        let Obj::Stream(s) = self.doc.resolve(&r) else {
            return;
        };
        if s.dict.get(b"OC").is_some() {
            self.artwork = Some(EVERYWHERE);
        }
        if s.dict.name(b"Subtype") == Some(b"Image") {
            let pts = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
                .map(|(x, y)| Self::at(&gs.ctm, x, y));
            self.paint_art(Self::bbox(&pts));
            return;
        }
        if s.dict.name(b"Subtype") != Some(b"Form") {
            return;
        }
        let Some(data) = self.doc.stream_data(&s) else {
            return;
        };
        if self.live + data.len() > MAX_LIVE {
            self.cap("live content bytes (268435456)");
            return;
        }
        let m = {
            let v: Vec<f64> = s
                .dict
                .get(b"Matrix")
                .map(|o| self.doc.resolve(o))
                .and_then(|o| {
                    o.as_array().map(|a| {
                        a.iter()
                            .map(|x| self.doc.resolve(x).as_f64().unwrap_or(0.0))
                            .collect()
                    })
                })
                .unwrap_or_default();
            if v.len() == 6 {
                [v[0], v[1], v[2], v[3], v[4], v[5]]
            } else {
                ID
            }
        };
        let fres = self
            .doc
            .rdict(s.dict.get(b"Resources"))
            .unwrap_or_else(|| res.clone());
        let mut g2 = gs.clone();
        g2.ctm = mul(&m, &gs.ctm);
        self.active_forms.insert(key);
        self.depth += 1;
        self.live += data.len();
        self.run(&data, &fres, g2);
        self.live -= data.len();
        self.depth -= 1;
        self.active_forms.remove(&key);
    }

    /// Add a drawn glyph to the extent of the replacement around it.
    fn drawn(&mut self, at: &M, advance: f64) {
        let Some(a) = self.actual.iter_mut().rev().take(8).flatten().next() else {
            return;
        };
        let scale = at[0].hypot(at[1]);
        let ang = a.drawn.map_or(at[1].atan2(at[0]), |d| d[0]);
        let (sn, cs) = ang.sin_cos();
        let lo = at[4] * cs + at[5] * sn;
        let base = -at[4] * sn + at[5] * cs;
        let wide = advance * scale;
        if ![lo, base, wide].iter().all(|v| v.is_finite()) {
            return;
        }
        let d = a.drawn.get_or_insert([ang, lo, lo, base, wide]);
        // The next line of a longer replacement is not followed.
        if (base - d[3]).abs() > 1.5 * at[2].hypot(at[3]) {
            return;
        }
        d[1] = d[1].min(lo);
        d[2] = d[2].max(lo + wide);
        if wide > d[4] {
            d[3] = base;
            d[4] = wide;
        }
    }

    fn show(&mut self, s: &[u8], gs: &GS, tm: &mut M) {
        let Some(font) = gs.font.clone() else { return };
        let fs = gs.fs;
        for mut g in font.decode(s) {
            let nameless = g.nameless.filter(|_| self.nameless);
            if nameless.is_some() {
                g.text = '\u{654}'.into();
            }
            let trm = mul(&[fs * gs.th, 0.0, 0.0, fs, 0.0, gs.rise], &mul(tm, &gs.ctm));
            let adv = g.w * fs * gs.th;
            let tx = (g.w * fs + gs.tc + if g.space { gs.tw } else { 0.0 }) * gs.th;
            if !g.text.is_empty() && self.glyphs.len() >= self.max_glyphs {
                self.cap("page glyphs (1000000)");
                self.stopped = true;
                return;
            }
            if !self.actual.is_empty() && !font.vertical {
                self.drawn(&trm, g.w);
            }
            if !g.text.is_empty() {
                let full = mul(tm, &gs.ctm);
                let (ex, ey) = if font.vertical {
                    let p = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -fs], &full);
                    (p[4], p[5])
                } else {
                    let p = mul(&[1.0, 0.0, 0.0, 1.0, adv, gs.rise], &full);
                    (p[4], p[5])
                };
                let size = (trm[2] * trm[2] + trm[3] * trm[3]).sqrt() * font.size_scale;
                let sp = font
                    .space_w
                    .map(|w| w * (trm[0] * trm[0] + trm[1] * trm[1]).sqrt())
                    .unwrap_or(0.0);
                let up = nameless.unwrap_or(0.0);
                self.glyphs.push(Glyph {
                    painted: gs.painted_text && gs.simple_ink && gs.black_fill && !font.vertical,
                    shown: gs.painted_text && !font.vertical,
                    squeezed_space: gs.tw < 0.0 && g.space && g.w > 0.0 && g.text == " ",
                    text: g.text,
                    x: trm[4] + up * trm[2],
                    y: trm[5] + up * trm[3],
                    ex: ex + up * trm[2],
                    ey: ey + up * trm[3],
                    size: if size.is_finite() { size } else { 0.0 },
                    sp,
                    ang: trm[1].atan2(trm[0]),
                    unplaced: false,
                    hull: None,
                    line: false,
                    replaced: false,
                    nameless: nameless.is_some(),
                });
            }
            if font.vertical {
                let ty = -fs + gs.tc + if g.space { gs.tw } else { 0.0 };
                *tm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, ty], tm);
            } else {
                *tm = mul(&[1.0, 0.0, 0.0, 1.0, tx, 0.0], tm);
            }
        }
    }
}

/// Skip "BI ... ID <data> EI".
fn skip_inline_image(lx: &mut Lexer) {
    let mut len: Option<usize> = None;
    loop {
        match lx.next() {
            Tok::Eof => return,
            Tok::Kw(b"ID") => break,
            Tok::Name(n) if n == b"L" || n == b"Length" => {
                if let Tok::Int(v) = lx.next() {
                    len = Some(v.max(0) as usize);
                }
            }
            _ => {}
        }
    }
    let b = lx.b;
    let start = lx.pos + 1;
    if let Some(l) = len {
        let p = start + l;
        if p <= b.len() {
            let mut q = p;
            while q < b.len() && is_ws(b[q]) {
                q += 1;
            }
            if b[q..].starts_with(b"EI") {
                lx.pos = q + 2;
                return;
            }
        }
    }
    let mut i = start;
    while i + 2 <= b.len() {
        if b[i] == b'E'
            && b[i + 1] == b'I'
            && i > 0
            && is_ws(b[i - 1])
            && (i + 2 == b.len() || is_ws(b[i + 2]))
        {
            lx.pos = i + 2;
            return;
        }
        i += 1;
    }
    lx.pos = b.len();
}

/// A paragraph of `layout_segments` as it is stored, put in reading order line by line and
/// hyphen-joined, and whether it holds replacement text (ActualText). A replacement is an
/// opaque segment, written as it is: no ordering or joining crosses it.
pub fn paragraph(raw: &str, segs: &[Seg], glyphs: &[Glyph]) -> (String, bool) {
    let ordered = |s: &str| {
        let lines: Vec<String> = s.split('\n').map(bidi_line).collect();
        join_line_end_hyphens(&lines.join("\n"))
    };
    let mut out = String::with_capacity(raw.len());
    let mut at = 0;
    let mut replaced = false;
    for s in segs {
        let whole = glyphs.get(s.glyph).filter(|g| g.unplaced || g.line);
        if s.start < s.end
            && let Some(g) = whole
        {
            if at < s.start {
                out.push_str(&ordered(raw.get(at..s.start).unwrap_or("")));
            }
            out.push_str(raw.get(s.start..s.end).unwrap_or(""));
            at = s.end;
            replaced |= g.unplaced || g.replaced;
        }
    }
    if at == 0 {
        let lines: Vec<String> = raw.lines().map(bidi_line).collect();
        return (join_line_end_hyphens(&lines.join("\n")), false);
    }
    if at < raw.len() {
        out.push_str(&ordered(raw.get(at..).unwrap_or("")));
    }
    (out, replaced)
}

fn cjk(c: Option<char>) -> bool {
    c.is_some_and(|c| matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x2FFFF))
}

/// Where one glyph's text went in a paragraph of `layout_segments`: its byte range and the glyph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub start: usize,
    pub end: usize,
    pub glyph: usize,
}

/// TeX can draw a spacing accent and back up to paint its base beneath it.
/// Do not reinterpret adjacent punctuation (e.g. x^a), spaces or ActualText.
/// The prior segment must be the accent alone, on this line, with pen overlap.
fn under_accent(
    g: &Glyph,
    segs: &mut Vec<Seg>,
    out: &mut String,
    glyphs: &[Glyph],
) -> Option<char> {
    let seg = segs.last()?;
    if seg.end != out.len() {
        return None;
    }
    let prior = glyphs.get(seg.glyph)?;
    let mark = match prior.text.as_str() {
        "¨" => '\u{308}',
        "´" => '\u{301}',
        "\u{60}" => '\u{300}',
        "^" | "ˆ" => '\u{302}',
        "~" | "˜" => '\u{303}',
        "¸" => '\u{327}',
        "ˇ" => '\u{30c}',
        _ => return None,
    };
    if prior.unplaced
        || g.unplaced
        || !g.text.chars().next()?.is_alphabetic()
        || (g.ang - prior.ang).abs() > 0.05
    {
        return None;
    }
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").as_deref() == Ok("pdf-overprint-left-split") {
        return None;
    }
    let (sin, cos) = g.ang.sin_cos();
    let advance = (prior.ex - prior.x) * cos + (prior.ey - prior.y) * sin;
    let step = (g.x - prior.x) * cos + (g.y - prior.y) * sin;
    let height = prior.size.min(g.size);
    let overlaps = advance.is_finite()
        && step.is_finite()
        && height > 0.0
        && step >= -0.55 * height
        && (step < advance - 0.06 * height
            || (advance.abs() < 0.03 * height && step.abs() < 0.18 * height));
    if !overlaps || out.get(seg.start..) != Some(prior.text.as_str()) {
        return None;
    }
    out.truncate(seg.start);
    segs.pop();
    Some(mark)
}

/// Some print producers leave a literal space between syllables but take its full advance back.
/// Compare where the *next letter actually begins* with the previous letter's drawn advance.
/// Do not subtract a positioning operator or character spacing: either can create a real gap.
/// The text of an invisible OCR layer and the author's ActualText are never reinterpreted here.
fn visibly_closed_space(glyphs: &[Glyph], i: usize) -> bool {
    let Some([left, blank, right]) = i.checked_sub(1).and_then(|n| glyphs.get(n..=i + 1)) else {
        return false;
    };
    if !blank.squeezed_space
        || ![left, blank, right]
            .iter()
            .all(|g| g.painted && !g.unplaced)
        || (left.ang - right.ang).abs() > 0.015
        || (left.ang - blank.ang).abs() > 0.015
        || !left.text.ends_with(char::is_alphabetic)
        || !right.text.starts_with(char::is_alphabetic)
        || (left.text.ends_with(char::is_lowercase) && right.text.starts_with(char::is_uppercase))
    {
        return false;
    }
    let nominal = left.sp.min(right.sp).min(blank.sp);
    nominal > 0.0
        && nominal.is_finite()
        && (right.x - left.ex).hypot(right.y - left.ey) <= 0.04 * nominal
}

/// Turn a page's glyphs (in content order) into paragraphs of lines, with the glyph segments
/// of each paragraph.
/// `tracking`: join letter-spaced words (a top-level reading).
pub fn layout_segments(glyphs: &[Glyph], tracking: bool) -> (Vec<String>, Vec<Vec<Seg>>) {
    let mut paras: Vec<String> = Vec::new();
    let mut para_segs: Vec<Vec<Seg>> = Vec::new();
    let mut segs: Vec<Seg> = Vec::new();
    let mut out = String::new();
    // (xr_end, yr, size, dir, space width)
    // previous glyph: (x, y, end x, end y, size, angle, space width), page coordinates
    let mut prev: Option<(f64, f64, f64, f64, f64, f64, f64)> = None;
    let mut prev_gi = 0usize;
    let mut recent: Vec<(usize, f64, f64)> = Vec::new();
    let mut pending_space = false;
    let mut line_start = 0usize;
    // Where the last replacement (ActualText) ends: its bytes are never trimmed.
    let mut kept = 0usize;
    // Where the last replacement of white space alone ends: it stands for the gap after it.
    let mut gap_at = usize::MAX;
    let (mut wsum, mut wn) = (0.0f64, 0usize);
    // Gaps between two single letters of this line, for letter-spaced (tracked) words.
    #[cfg(feature = "planted")]
    let tracking =
        tracking || std::env::var("JSR_PLANT").ok().as_deref() == Some("pdf-tracking-embedded");
    let mut tracked = Tracking {
        on: tracking,
        ..Tracking::default()
    };
    for (gi, g) in glyphs.iter().enumerate() {
        // Coordinates along the glyph's own baseline direction (exact angle, so slanted labels stay on one line).
        let (sn, cs) = if g.ang.is_finite() {
            g.ang.sin_cos()
        } else {
            (0.0, 1.0)
        };
        let rot = |x: f64, y: f64| -> (f64, f64) { (x * cs + y * sn, -x * sn + y * cs) };
        let (xr, yr) = rot(g.x, g.y);
        let (exr, _) = rot(g.ex, g.ey);
        let size = if g.size > 0.0 { g.size } else { 1.0 };
        if g.text.chars().all(char::is_whitespace) {
            if g.unplaced {
                // A replacement of white space alone (a tab, a no-break space) is written where
                // it falls and takes the place of a separating space; it breaks no line and the
                // next glyph is still measured against the last drawn one.
                segs.push(Seg {
                    start: out.len(),
                    end: out.len() + g.text.len(),
                    glyph: gi,
                });
                out.push_str(&g.text);
                kept = out.len();
                gap_at = out.len();
                pending_space = false;
            } else if prev.is_some() {
                pending_space |= !visibly_closed_space(glyphs, gi);
            }
            continue;
        }
        // Text drawn twice at (almost) the same place, e.g. fake bold (never a replacement).
        let gw = (exr - xr).abs();
        let tol = (0.3 * gw).max(0.02 * size);
        if !g.unplaced
            && recent.iter().any(|&(j, rx, ry)| {
                !glyphs[j].unplaced
                    && glyphs[j].text == g.text
                    && (rx - xr).abs() < tol
                    && (ry - yr).abs() < 0.1 * size
            })
        {
            continue;
        }
        if let Some((px, py, pex0, pey0, psize, pang, psp)) = prev {
            let h = psize.max(size);
            let turned = (g.ang - pang).abs() > 0.17;
            let (pxr, pyr) = rot(px, py);
            let pex = rot(pex0, pey0).0.max(pxr);
            let dy = pyr - yr;
            let newline = turned || dy.abs() > 0.55 * h || xr < pex - 0.6 * h;
            if newline {
                tracked.close(&mut out, &mut segs, line_start.max(kept));
                trim_end_spaces(&mut out, kept);
                clip(&mut segs, out.len());
                let new_para = turned || dy > 1.8 * h || dy < -0.55 * h;
                if new_para {
                    if !out.trim().is_empty() || kept > 0 {
                        paras.push(std::mem::take(&mut out));
                        para_segs.push(std::mem::take(&mut segs));
                    }
                    out.clear();
                    segs.clear();
                    kept = 0;
                } else if out.len() > line_start {
                    out.push('\n');
                }
                line_start = out.len();
                gap_at = usize::MAX;
                wsum = 0.0;
                wn = 0;
                pending_space = false;
                recent.clear();
            } else {
                let gap = xr - pex;
                let sp = if psp > 0.0 { psp } else { 0.25 * h };
                let avgw = if wn > 0 { wsum / wn as f64 } else { gw };
                let mut thr = (0.5 * sp).clamp(0.1 * h, 0.3 * h);
                if avgw > 0.0 {
                    thr = thr.min((0.3 * avgw).max(0.04 * h));
                }
                if cjk(out.chars().last()) || cjk(g.text.chars().next()) {
                    thr = thr.max(0.35 * h);
                }
                let letters = single_letter(&glyphs[prev_gi]) && single_letter(g);
                if (pending_space || gap > thr)
                    && !out.ends_with(' ')
                    && out.len() > line_start
                    && out.len() != gap_at
                {
                    if letters && !pending_space && gap <= 0.6 * h {
                        tracked.pair(Some(out.len()), gap / h, h);
                    }
                    out.push(' ');
                } else if letters && !pending_space {
                    tracked.pair(None, gap / h, h);
                }
                pending_space = false;
            }
        }
        let mark = under_accent(g, &mut segs, &mut out, glyphs);
        let start = out.len();
        tracked.before(start);
        if let Some((base, mark)) = g.text.chars().next().zip(mark) {
            use unicode_normalization::UnicodeNormalization;
            out.extend([base, mark].into_iter().nfc());
            out.push_str(&g.text[base.len_utf8()..]);
        } else if g.unplaced {
            // Replacement text: one logical segment, written as it is.
            out.push_str(&g.text);
            kept = out.len();
        } else if g.line {
            out.push_str(&g.text);
        } else if g.text.chars().count() > 1 && g.text.chars().any(rtl) {
            // A ligature of a right-to-left script: stored reversed so that bidi_line restores it.
            out.extend(g.text.chars().rev());
        } else {
            out.push_str(&g.text);
        }
        segs.push(Seg {
            start,
            end: out.len(),
            glyph: gi,
        });
        if gw > 0.0 && g.text.chars().count() == 1 {
            wsum += gw;
            wn += 1;
        }
        recent.push((gi, xr, yr));
        if recent.len() > 8 {
            recent.remove(0);
        }
        prev = Some((g.x, g.y, g.ex, g.ey, size, g.ang, g.sp));
        prev_gi = gi;
    }
    tracked.close(&mut out, &mut segs, line_start.max(kept));
    trim_end_spaces(&mut out, kept);
    clip(&mut segs, out.len());
    if !out.trim().is_empty() || kept > 0 {
        paras.push(out);
        para_segs.push(segs);
    }
    (paras, para_segs)
}

fn single_letter(g: &Glyph) -> bool {
    let mut c = g.text.chars();
    g.shown && !g.unplaced && c.next().is_some_and(char::is_alphabetic) && c.next().is_none()
}

/// Letter-spaced (tracked) words: a title set with extra space after every letter reads
/// "D E S I G N" by gaps alone. Where, at one size in a line, at least three gaps between two
/// single letters are about the same (the tracking) and hardly any letters touch, those gaps
/// are not word breaks. An explicit space, or a clearly wider gap, still breaks.
#[derive(Default)]
struct Tracking {
    on: bool,
    /// Gaps between two single letters: (byte offset of the inserted space, if one was, gap /
    /// size, size).
    pairs: Vec<(Option<usize>, f64, f64)>,
}

impl Tracking {
    fn pair(&mut self, at: Option<usize>, gap: f64, size: f64) {
        self.pairs.push((at, gap, size));
    }
    /// Text from `len` on was rewritten (an accent joined its base): its spaces are gone.
    fn before(&mut self, len: usize) {
        self.pairs
            .retain(|&(at, _, _)| at.is_none_or(|at| at < len));
    }
    /// At the end of a line: drop the tracking spaces at or after `from`, moving the segments.
    fn close(&mut self, out: &mut String, segs: &mut [Seg], from: usize) {
        let pairs = std::mem::take(&mut self.pairs);
        if !self.on {
            return;
        }
        #[cfg(feature = "planted")]
        if std::env::var("JSR_PLANT").ok().as_deref() == Some("pdf-tracking-kept") {
            return;
        }
        let same = |a: f64, b: f64| (a - b).abs() <= 0.02 * a.max(b);
        let mut sizes: Vec<f64> = Vec::new();
        let mut drop = Vec::new();
        for &(_, _, size) in &pairs {
            if sizes.iter().any(|&s| same(s, size)) {
                continue;
            }
            sizes.push(size);
            let group = || pairs.iter().filter(move |&&(_, _, s)| same(s, size));
            let mut gaps: Vec<f64> = group()
                .filter(|&&(at, _, _)| at.is_some_and(|at| at >= from))
                .map(|&(_, g, _)| g)
                .collect();
            gaps.sort_by(f64::total_cmp);
            let Some(&m) = gaps.get(gaps.len() / 2) else {
                continue;
            };
            let letter = |g: f64| g <= (1.5 * m).min(m + 0.12);
            let tracked: Vec<usize> = group()
                .filter_map(|&(at, g, _)| at.filter(|&at| at >= from && letter(g)))
                .collect();
            let touching = group().filter(|&&(_, g, _)| g < 0.5 * m).count();
            if tracked.len() >= 3 && touching * 4 <= tracked.len() {
                drop.extend(tracked);
            }
        }
        drop.retain(|&at| out.as_bytes().get(at) == Some(&b' '));
        drop.sort_unstable();
        drop.dedup();
        for &a in drop.iter().rev() {
            out.remove(a);
            for s in segs.iter_mut() {
                if s.start > a {
                    s.start -= 1;
                }
                if s.end > a {
                    s.end -= 1;
                }
            }
        }
    }
}

/// Segments end at most at `len`; those wholly past it go (trailing spaces trimmed).
fn clip(segs: &mut Vec<Seg>, len: usize) {
    segs.retain(|s| s.start < len);
    for s in segs {
        s.end = s.end.min(len);
    }
}

/// Trailing spaces go, never into bytes before `kept` (a replacement's).
fn trim_end_spaces(out: &mut String, kept: usize) {
    while out.len() > kept && out.ends_with(' ') {
        out.pop();
    }
}

/// The app's line-end hyphen repair: a letter, a hyphen, a line break, then a lower-case letter.
fn join_line_end_hyphens(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut at: Vec<usize> = s.char_indices().map(|(i, _)| i).collect();
    at.push(s.len());
    let mut out = String::with_capacity(s.len());
    let mut kept = 0;
    let mut i = 0;
    while i < c.len() {
        if matches!(c[i], '-' | '\u{2010}' | '\u{AD}') && i > 0 && c[i - 1].is_alphabetic() {
            let mut j = i + 1;
            while j < c.len() && (c[j] == ' ' || c[j] == '\t') {
                j += 1;
            }
            let nl = if j < c.len() && c[j] == '\r' && c.get(j + 1) == Some(&'\n') {
                2
            } else if j < c.len() && (c[j] == '\n' || c[j] == '\r') {
                1
            } else {
                0
            };
            if nl > 0 {
                let mut k = j + nl;
                while k < c.len() && (c[k] == ' ' || c[k] == '\t') {
                    k += 1;
                }
                if k < c.len() && c[k].is_lowercase() {
                    out.push_str(s.get(kept..at[i]).unwrap_or(""));
                    kept = at[k];
                    i = k;
                    continue;
                }
            }
        }
        i += 1;
    }
    out.push_str(s.get(kept..).unwrap_or(""));
    out
}

pub(crate) fn rtl(c: char) -> bool {
    matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}
pub(crate) fn ltr_strong(c: char) -> bool {
    c.is_alphabetic() && !rtl(c)
}

/// Glyphs of right-to-left scripts are drawn left to right; put each right-to-left stretch of a
/// line back in reading order (numbers inside it keep their own order).
fn bidi_line(line: &str) -> String {
    if !line.chars().any(rtl) {
        return line.to_string();
    }
    let c: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < c.len() {
        if !rtl(c[i]) {
            out.push(c[i]);
            i += 1;
            continue;
        }
        // Stretch: from this RTL char up to the last RTL char before the next strong LTR letter.
        let mut j = i;
        let mut last = i;
        while j < c.len() && !ltr_strong(c[j]) {
            if rtl(c[j]) {
                last = j;
            }
            j += 1;
        }
        let seg = &c[i..=last];
        let mut items: Vec<String> = Vec::new();
        let mut k = 0;
        while k < seg.len() {
            if seg[k].is_ascii_digit() {
                let s = k;
                while k < seg.len()
                    && (seg[k].is_ascii_digit()
                        || (matches!(seg[k], '.' | ',')
                            && k + 1 < seg.len()
                            && seg[k + 1].is_ascii_digit()))
                {
                    k += 1;
                }
                items.push(seg[s..k].iter().collect());
            } else {
                let ch = match seg[k] {
                    '(' => ')',
                    ')' => '(',
                    '[' => ']',
                    ']' => '[',
                    '<' => '>',
                    '>' => '<',
                    x => x,
                };
                items.push(ch.to_string());
                k += 1;
            }
        }
        for it in items.iter().rev() {
            out.push_str(it);
        }
        i = last + 1;
    }
    out
}
