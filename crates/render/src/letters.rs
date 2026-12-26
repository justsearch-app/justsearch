//! Where every word of a page stands, for marking and copying. Unlike `ink`, which looks for
//! one word it can be certain of, this lists all of them and says which can be seen.
use hayro::hayro_interpret::{
    self as hi, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask,
    font::{Glyph, GlyphRun},
    hayro_cmap::BfString,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{Affine, BezPath, Point, Rect, Shape, Vec2};

use crate::plant;

/// Most letters listed of one page; what comes after is drawn, but neither marked nor copied.
const LETTERS: usize = 60_000;
/// A letter's box reaches from below its line to above it, in thousandths of the type size.
const BELOW: f64 = -220.0;
const ABOVE: f64 = 780.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Before {
    Nothing,
    Space,
    Line,
}

/// Letters without a gap between them. Places are pixels of the drawn page.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub before: Before,
    pub rect: [f32; 4],
    /// For level text the left edge of each character and the right edge of the last.
    pub edges: Vec<f32>,
    /// Something can be seen at this place of the picture.
    pub seen: bool,
    /// It stands on a dark ground.
    pub dark: bool,
}

struct Letter {
    text: String,
    from: Point,
    to: Point,
    along: Vec2,
    em: f64,
    rect: Rect,
}

#[derive(Default)]
struct Letters {
    list: Vec<Letter>,
    full: bool,
}

impl Letters {
    fn add(&mut self, text: String, place: Affine, advance: f64) {
        let from = place * Point::ORIGIN;
        let em = (place * Point::new(0.0, 1000.0) - from).hypot();
        let right = place * Point::new(1000.0, 0.0) - from;
        let wide = right.hypot();
        if !em.is_finite() || !wide.is_finite() || em < 0.5 || wide < 0.5 {
            return;
        }
        if self.list.len() >= LETTERS {
            self.full = true;
            return;
        }
        self.list.push(Letter {
            text,
            from,
            to: place * Point::new(advance, 0.0),
            along: right / wide,
            em,
            rect: place.transform_rect_bbox(Rect::new(0.0, BELOW, advance.max(1.0), ABOVE)),
        });
    }

    fn words(self) -> Vec<Word> {
        let mut words: Vec<Word> = Vec::new();
        let mut gap = Before::Line;
        let mut last: Option<Letter> = None;
        for letter in self.list {
            if let Some(last) = &last
                && !plant("whole-page-words-run-together")
            {
                let size = letter.em.max(last.em);
                // The same letter painted again on its own place, for bold or a shadow.
                if letter.text == last.text && (letter.from - last.from).hypot() < 0.1 * size {
                    continue;
                }
                let step = letter.from - last.to;
                let forward = step.dot(last.along);
                let aside = step.cross(last.along).abs();
                if letter.along.dot(last.along) < 0.95
                    || aside > 0.6 * size
                    || forward < -1.5 * size
                {
                    gap = Before::Line;
                } else if !(-0.4 * size..=0.2 * size).contains(&forward) && gap == Before::Nothing {
                    gap = Before::Space;
                }
            }
            let text: String = letter.text.chars().filter(|c| !c.is_control()).collect();
            if text.trim().is_empty() {
                if gap == Before::Nothing {
                    gap = Before::Space;
                }
                last = Some(letter);
                continue;
            }
            let r = letter.rect;
            let rect = [r.x0, r.y0, r.x1, r.y1].map(|v| v as f32);
            let level = letter.along.y.abs() < 0.01 && letter.along.x > 0.0;
            match words.last_mut() {
                Some(word) if gap == Before::Nothing && level != word.edges.is_empty() => {
                    let w = &mut word.rect;
                    *w = [
                        w[0].min(rect[0]),
                        w[1].min(rect[1]),
                        w[2].max(rect[2]),
                        w[3].max(rect[3]),
                    ];
                    if level {
                        word.edges.pop();
                        spread(&mut word.edges, rect, text.chars().count());
                    }
                    word.text.push_str(&text);
                }
                _ => {
                    let mut edges = Vec::new();
                    if level {
                        spread(&mut edges, rect, text.chars().count());
                    }
                    words.push(Word {
                        text,
                        before: gap,
                        rect,
                        edges,
                        seen: true,
                        dark: false,
                    });
                }
            }
            gap = Before::Nothing;
            last = Some(letter);
        }
        words
    }
}

/// One drawn letter can stand for several characters (a ligature): they share its width.
fn spread(edges: &mut Vec<f32>, rect: [f32; 4], n: usize) {
    let step = (rect[2] - rect[0]) / n as f32;
    edges.extend((0..n).map(|i| rect[0] + step * i as f32));
    edges.push(rect[2]);
}

impl<'a> Device<'a> for Letters {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_rect(&mut self, _: &Rect) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn pop_clip(&mut self) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn pop_transparency_group(&mut self) {}
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, p: DrawProps<'a>, _: &DrawMode) {
        for g in run.glyphs() {
            if self.full {
                return;
            }
            let advance = match &**g {
                Glyph::Outline(o) => o
                    .advance_width()
                    .map_or_else(|| o.outline().bounding_box().x1, f64::from),
                Glyph::Type3(t) => t.advance_width().map_or(500.0, f64::from),
            };
            let text = match g.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) if s.len() <= 32 => s.to_string(),
                // A letter without a meaning still keeps its place, so words do not run together.
                _ => char::REPLACEMENT_CHARACTER.to_string(),
            };
            self.add(text, p.transform * g.transform(), advance);
        }
    }
}

pub(crate) fn words(page: &Page<'_>, transform: Affine, area: Rect) -> Vec<Word> {
    let cache = InterpreterCache::new();
    let mut ctx = Context::new(
        transform,
        area,
        &cache,
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut letters = Letters::default();
    hi::interpret_page(page, &mut ctx, &mut letters);
    letters.words()
}

/// Whether the picture shows anything at a word's place: its colours differ there. Text under
/// a picture, white on white or outside the page is in the file but not to be seen.
pub(crate) fn look(words: &mut [Word], rgb: &[u8], width: u32, height: u32) {
    let (w, h) = (width as usize, height as usize);
    for word in words {
        let [l, t, r, b] = word.rect;
        // A word can stand off the page; then nothing of it is looked at.
        let x = (l.max(0.0) as usize).min(w)..(r.max(0.0).ceil() as usize).min(w);
        let y = t.max(0.0) as usize..(b.max(0.0).ceil() as usize).min(h);
        let (mut low, mut high) = ([255u8; 3], [0u8; 3]);
        let (mut light, mut points) = (0u64, 0u64);
        for row in y {
            for px in rgb[(row * w + x.start) * 3..(row * w + x.end.max(x.start)) * 3]
                .as_chunks::<3>()
                .0
            {
                light += px.iter().map(|v| u64::from(*v)).sum::<u64>();
                points += 3;
                for i in 0..3 {
                    low[i] = low[i].min(px[i]);
                    high[i] = high[i].max(px[i]);
                }
            }
        }
        // Letters cover the smaller part of their box, so its mean tells the ground.
        word.dark = light < points * 110;
        word.seen = plant("whole-page-hidden-word-seen")
            || (0..3).any(|i| high[i].saturating_sub(low[i]) >= 48);
    }
}
