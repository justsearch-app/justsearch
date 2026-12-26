//! One PDF page to bounded, top-to-bottom pixels inside the document helper.

mod book;
mod letters;

pub use book::Book;
pub use letters::{Before, Word};

use hayro::hayro_interpret::{InterpreterSettings, InterpreterWarning, WarningSinkFn};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Array, Dict, Name, Object, Stream};
use hayro::hayro_syntax::page::{Page, Rotation};
use hayro::kurbo::Affine;
use hayro::vello_cpu::{
    Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit, color::palette::css::WHITE,
};
use std::fmt;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

/// The reader's input-byte ceiling (100 MiB).
pub const MAX_INPUT: usize = 100 << 20;
/// The agreed default per-page ceiling.
pub const DEFAULT_MAX_PIXELS: u64 = 50_000_000;
/// Resolution used for recognition.
pub const DEFAULT_DPI: f64 = 300.0;
/// Below this, small print can no longer be recognized.
const LEAST_DPI: u16 = 150;

#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub dpi: f64,
    pub max_pixels: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dpi: DEFAULT_DPI,
            max_pixels: DEFAULT_MAX_PIXELS,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub gray: Vec<u8>,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Memory,
    OverPixels,
    Failed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Memory => f.write_str("out of memory"),
            Self::OverPixels => f.write_str("over pixels"),
            Self::Failed(reason) => write!(f, "failed {reason}"),
        }
    }
}

impl std::error::Error for Error {}

fn failed(reason: &str) -> Error {
    Error::Failed(reason.into())
}

fn load(bytes: &[u8]) -> Result<Pdf, Error> {
    if bytes.len() > MAX_INPUT {
        return Err(failed("input exceeds 100 MiB"));
    }
    let pdf = Pdf::new(bytes.to_vec()).map_err(|_| failed("invalid or unsupported PDF"))?;
    if pdf.pages().is_empty() {
        return Err(failed("PDF has no pages"));
    }
    Ok(pdf)
}

/// Counts pages without drawing any page. No saved state is created.
pub fn page_count(bytes: &[u8]) -> Result<usize, Error> {
    Ok(load(bytes)?.pages().len())
}

#[derive(Debug, PartialEq, Eq)]
pub struct ColorPixels {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    pub notes: String,
}

/// Recognition retains its original single-channel bytes and resolution.
pub fn page(bytes: &[u8], number: usize, settings: Settings) -> Result<Pixels, Error> {
    let Drawn {
        width,
        height,
        pixmap,
        notes,
        ..
    } = paint(bytes, number, settings, LEAST_DPI)?;
    let mut gray = Vec::new();
    gray.try_reserve_exact(width as usize * height as usize)
        .map_err(|_| Error::Memory)?;
    for rgb in pixmap.data_as_u8_slice().as_chunks::<4>().0 {
        // Pillow's fixed-point ITU-R 601-2 conversion, rounded to the nearest byte.
        gray.push(
            ((u32::from(rgb[0]) * 19595
                + u32::from(rgb[1]) * 38470
                + u32::from(rgb[2]) * 7471
                + 32768)
                >> 16) as u8,
        );
    }
    Ok(Pixels {
        width,
        height,
        gray,
        notes,
    })
}

/// The display receives the three actual channels of the same painted page.
/// The white compositing target, page transform and admission limits are shared. Only looked at,
/// a very large page is better coarse than missing: a photo saved as PDF can measure a meter.
pub fn color_page(bytes: &[u8], number: usize, settings: Settings) -> Result<ColorPixels, Error> {
    let least = if plant("display-as-fine-as-recognition") {
        LEAST_DPI
    } else {
        1
    };
    paint(bytes, number, settings, least)?.colors()
}

pub(crate) struct Drawn {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixmap: Pixmap,
    pub(crate) notes: String,
    pub(crate) transform: Affine,
}

impl Drawn {
    pub(crate) fn colors(self) -> Result<ColorPixels, Error> {
        let len = (self.width as usize * self.height as usize)
            .checked_mul(3)
            .ok_or(Error::Memory)?;
        let mut rgb = Vec::new();
        rgb.try_reserve_exact(len).map_err(|_| Error::Memory)?;
        for sample in self.pixmap.data_as_u8_slice().as_chunks::<4>().0 {
            rgb.extend_from_slice(&sample[..3]);
        }
        Ok(ColorPixels {
            width: self.width,
            height: self.height,
            rgb,
            notes: self.notes,
        })
    }
}

/// The area is checked before a surface exists. Decoder intermediates are
/// bounded by the calling helper's allocator and deadline.
fn paint(bytes: &[u8], number: usize, settings: Settings, least: u16) -> Result<Drawn, Error> {
    if !settings.dpi.is_finite() || settings.dpi <= 0.0 {
        return Err(failed("invalid resolution"));
    }
    let pdf = load(bytes)?;
    let page = number
        .checked_sub(1)
        .and_then(|n| pdf.pages().get(n))
        .ok_or_else(|| failed("page number out of range"))?;
    paint_page(page, settings, least)
}

/// The page box in points as shown (turned where the page says so), and the matrix to it.
pub(crate) fn upright(page: &Page<'_>) -> Result<(f64, f64, [f64; 6]), Error> {
    // pdftoppm uses MediaBox unless explicitly asked for CropBox. Preserve its origin and rotation.
    let media = page.media_box();
    let (w, h) = (media.width(), media.height());
    if !w.is_finite()
        || !h.is_finite()
        || w <= 0.0
        || h <= 0.0
        || !media.x0.is_finite()
        || !media.y0.is_finite()
    {
        return Err(failed("invalid page dimensions"));
    }
    let matrix = match page.rotation() {
        Rotation::None => [1.0, 0.0, 0.0, -1.0, -media.x0, media.y1],
        Rotation::Horizontal => [0.0, 1.0, 1.0, 0.0, -media.y0, -media.x0],
        Rotation::Flipped => [-1.0, 0.0, 0.0, 1.0, media.x1, -media.y0],
        Rotation::FlippedHorizontal => [0.0, -1.0, -1.0, 0.0, media.y1, media.x1],
    };
    let (w, h) = if matches!(
        page.rotation(),
        Rotation::Horizontal | Rotation::FlippedHorizontal
    ) {
        (h, w)
    } else {
        (w, h)
    };
    Ok((w, h, matrix))
}

/// The resolution and the pixels of a page of `w` by `h` points: at most 300 dots per inch, fewer
/// for a page over the limit. A place found in such a drawing leads back to the page by this.
pub fn raster(w: f64, h: f64, wanted: f64, max_pixels: u64) -> Option<(f64, f64, f64)> {
    fitted(w, h, wanted, max_pixels, LEAST_DPI)
}

fn fitted(w: f64, h: f64, wanted: f64, max_pixels: u64, least: u16) -> Option<(f64, f64, f64)> {
    let dimensions = |dpi: f64| ((w * (dpi / 72.0)).ceil(), (h * (dpi / 72.0)).ceil());
    let (width, height) = dimensions(wanted);
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return None;
    }
    if width * height > max_pixels as f64 && wanted == DEFAULT_DPI {
        let candidates = if plant("draw-fit-lowest-dpi") {
            least..least + 1
        } else {
            least..300
        };
        for candidate in candidates.rev() {
            let (cw, ch) = dimensions(f64::from(candidate));
            if cw * ch <= max_pixels as f64 {
                return Some((f64::from(candidate), cw, ch));
            }
        }
    }
    Some((wanted, width, height))
}

/// Draws one page of an opened file.
pub(crate) fn paint_page(page: &Page<'_>, settings: Settings, least: u16) -> Result<Drawn, Error> {
    let (w, h, matrix) = upright(page)?;
    let (dpi, width, height) = fitted(w, h, settings.dpi, settings.max_pixels, least)
        .ok_or_else(|| failed("invalid page dimensions"))?;
    if width * height > settings.max_pixels as f64 {
        return Err(Error::OverPixels);
    }
    let scale = dpi / 72.0;
    // Vello uses 16-bit surface dimensions. Check before its constructors can truncate or panic.
    if width > f64::from(u16::MAX) || height > f64::from(u16::MAX) {
        return Err(failed("page dimension exceeds renderer range"));
    }
    let (width, height) = (width as u16, height as u16);
    let area = usize::from(width) * usize::from(height);
    if area as u64 > settings.max_pixels {
        return Err(Error::OverPixels);
    }
    let mut ctx = RenderContext::new(width, height);
    let transform = Affine::scale(scale) * Affine::new(matrix);
    let warnings = Warnings::default();
    let interpreter = InterpreterSettings {
        warning_sink: warnings.sink(),
        ..Default::default()
    };
    hayro::render_into(
        page,
        &hayro::RenderCache::new(),
        &interpreter,
        &hayro::RenderSettings {
            force_image_interpolation: true,
            ..Default::default()
        },
        &mut ctx,
        transform,
    );
    if !warnings.complete(page) {
        return Err(failed("PDF content could not be drawn completely"));
    }
    ctx.flush();
    let mut pixmap = Pixmap::new(width, height);
    ctx.render_with(
        &mut pixmap,
        &mut Resources::default(),
        RasterizerSettings {
            target_init: TargetInit::Clear(WHITE),
            ..Default::default()
        },
    );
    Ok(Drawn {
        width: width.into(),
        height: height.into(),
        pixmap,
        transform,
        notes: if dpi != settings.dpi {
            format!("dpi {dpi}")
        } else {
            String::new()
        },
    })
}

/// What the drawing library could not draw of one page. A warning means something of the
/// page is missing, and the page is refused, except for tick boxes
/// that by the PDF rules show nothing (`blank_boxes`).
#[derive(Default)]
pub(crate) struct Warnings {
    other: Arc<AtomicBool>,
    unresolved: Arc<AtomicUsize>,
}

impl Warnings {
    pub(crate) fn sink(&self) -> WarningSinkFn {
        let (other, unresolved) = (self.other.clone(), self.unresolved.clone());
        Arc::new(move |kind| match kind {
            InterpreterWarning::UnresolvedAnnotationAppearance => {
                unresolved.fetch_add(1, Ordering::Relaxed);
            }
            _ => other.store(true, Ordering::Relaxed),
        })
    }

    /// Nothing that shows is missing: no warning but one for each blank tick box.
    pub(crate) fn complete(&self, page: &Page<'_>) -> bool {
        (!self.other.load(Ordering::Relaxed) || plant("blank-box-other-warning-ignored"))
            && self.unresolved.load(Ordering::Relaxed) == blank_boxes(page)
    }
}

/// Tick boxes left unticked whose appearance holds no picture for that: the drawing library
/// warns for each, as it finds nothing to draw, yet by the PDF rules nothing is drawn there
/// (the box's frame is part of the page). Filled-in tax forms are full of them. Counted by the
/// library's own conditions (`interpret_annotation` in hayro-interpret 0.9): an annotation of
/// the page that is shown (neither hidden nor no-view) with an appearance dictionary whose
/// normal entry is a dictionary of states, in state `Off` or none, without an `Off` picture.
/// A box in a ticked state without its picture is not counted: there a tick would be missing.
fn blank_boxes(page: &Page<'_>) -> usize {
    const HIDDEN: u32 = 1 << 1;
    const NO_VIEW: u32 = 1 << 5;
    let Some(annotations) = page.raw().get::<Array<'_>>(b"Annots") else {
        return 0;
    };
    annotations
        .iter::<Dict<'_>>()
        .filter(|a| {
            if a.get::<u32>(b"F").unwrap_or(0) & (HIDDEN | NO_VIEW) != 0
                && !plant("blank-box-hidden-counted")
            {
                return false;
            }
            let Some(Object::Dict(states)) = a
                .get::<Dict<'_>>(b"AP")
                .and_then(|ap| ap.get::<Object<'_>>(b"N"))
            else {
                return false;
            };
            let unticked = a
                .get::<Name<'_>>(b"AS")
                .is_none_or(|state| &*state == b"Off")
                || plant("blank-box-ticked-excused");
            unticked && states.get::<Stream<'_>>(b"Off").is_none() && !plant("blank-box-refused")
        })
        .count()
}

/// A planted fault (tools/planted.sh) is set for this run.
fn plant(name: &str) -> bool {
    #[cfg(feature = "planted")]
    {
        std::env::var("JSR_PLANT").as_deref() == Ok(name)
    }
    #[cfg(not(feature = "planted"))]
    {
        let _ = name;
        false
    }
}
