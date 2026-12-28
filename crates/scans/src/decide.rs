//! The stage's decisions, without I/O: each a function of one content's records (the
//! catalogue), the page list, the request and the attempt counts.
use crate::reading;
use crate::{
    Bounds as Program, Coverage, Error, Options, Place, Result, StageError, damage, drawing, plant,
    runner::Line, scan_model,
};
use jsr_record::{
    Bounds, Composed, Composition, Drawing, Drawn, PageSource, Recognition, Recognized, Record,
    Sources, cheap_maker, one_reader,
};
#[cfg(test)]
use jsr_record::{Key, Part};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// Page decisions in one portion: published before any call for the seventeenth page.
pub(crate) const PORTION: usize = 16;
pub const NOT_SUPPLIED: &str = "models/runtime not supplied";
pub const WAITING: &str = "recognition waiting";
/// The note of a page whose reading failed and kept the text an earlier reader gave.
pub(crate) const RETAINED: &str = "retained earlier reading after failure";

/// The reason a page waits before its turn: whether this run was given models and runtime.
pub fn waiting_reason(options: &Options) -> &'static str {
    if options.explicit() && !plant("scan-waiting-reason-ignores-options") {
        WAITING
    } else {
        NOT_SUPPLIED
    }
}

pub(crate) fn part<'a>(r: &'a Record<'_>, name: &str) -> Option<&'a [u8]> {
    r.parts.iter().find(|p| p.name == name).map(|p| p.bytes)
}
pub(crate) fn text<'a>(r: &'a Record<'_>, name: &str) -> Result<&'a str> {
    std::str::from_utf8(part(r, name).unwrap_or_default()).map_err(|_| damage("scan record UTF-8"))
}
pub(crate) fn not_in_form(e: jsr_record::NotInForm) -> Error {
    damage(e.to_string())
}
#[cfg(test)]
pub(crate) fn record_bytes(
    fp: [u8; 32],
    kind: &str,
    given: &[u8],
    maker: &str,
    bounds: &str,
    parts: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>> {
    let parts: Vec<_> = parts
        .iter()
        .map(|(name, bytes)| Part { name, bytes })
        .collect();
    Ok(jsr_record::encode(
        &Key {
            fingerprint: fp,
            kind,
            form: 1,
            given,
            maker: maker.as_bytes(),
            bounds: bounds.as_bytes(),
        },
        &parts,
    )?)
}

/// A composition of the catalogue, with its outcome.
#[derive(Clone)]
pub(crate) struct ComposedEntry {
    pub(crate) composition: Composition,
    pub(crate) outcome: String,
}
#[derive(Clone)]
pub(crate) enum Item {
    /// A reader's own text record.
    Text,
    Composed(ComposedEntry),
    /// A composition of an earlier program's two readers.
    TwoReaders,
    Drawn(Drawn),
    Recognized(Recognized),
    Other,
}
/// One record of the catalogue, by its key.
#[derive(Clone)]
pub(crate) struct Entry {
    pub(crate) key: Vec<u8>,
    pub(crate) item: Item,
}
impl Entry {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let r = Record::read(bytes, bytes.len(), None)?;
        r.validate().map_err(not_in_form)?;
        // Only makers defining drawing notes interpret them; unknown parts stay opaque.
        if plant("scan-page-record-unknown-parts-read") {
            text(&r, "notes")?;
            text(&r, "to-recognize")?;
        }
        let item = if let Some(drawn) = r.drawn().map_err(not_in_form)? {
            Item::Drawn(drawn)
        } else if let Some(recognized) = r.recognized().map_err(not_in_form)? {
            Item::Recognized(recognized)
        } else if let Some(composition) = r.composition().map_err(not_in_form)? {
            Item::Composed(ComposedEntry {
                composition,
                outcome: text(&r, "outcome")?.to_owned(),
            })
        } else if r.kind == "composed" && r.known() {
            Item::TwoReaders
        } else if r.kind == "text" && r.form == 1 {
            Item::Text
        } else {
            Item::Other
        };
        Ok(Self {
            key: r.key.to_vec(),
            item,
        })
    }
    pub(crate) fn drawn(&self) -> Option<&Drawn> {
        match &self.item {
            Item::Drawn(d) => Some(d),
            _ => None,
        }
    }
    pub(crate) fn recognized(&self) -> Option<&Recognized> {
        match &self.item {
            Item::Recognized(r) => Some(r),
            _ => None,
        }
    }
}

pub(crate) fn drawn_serves(draw: &Drawn, new: &Bounds) -> bool {
    if plant("scan-bounds-ignored") {
        return true;
    }
    match draw.drawing {
        Drawing::Full { dpi: None, .. } | Drawing::Failed(_) => true,
        Drawing::Full { .. } if plant("scan-fit-serves-raised") => true,
        _ => new.within(&draw.bounds),
    }
}
/// A composition's `chars` serves: one not cut at `chars` under any, a cut one while `chars`
/// is not raised.
fn composed_serves(c: &ComposedEntry, chars: u64) -> bool {
    c.outcome != "cut chars" || chars <= c.composition.chars
}
pub(crate) fn drawing_bounds(bounds: &Program) -> Bounds {
    Bounds(vec![
        ("file-bytes".into(), bounds.file_bytes.to_string()),
        ("memory-bytes".into(), bounds.memory_bytes.to_string()),
        ("pixels".into(), bounds.pixels.to_string()),
    ])
}
pub(crate) fn drawn_pixels(drawing: &Drawing) -> Option<&[u8; 32]> {
    match drawing {
        Drawing::Full { pixels, .. } => Some(pixels),
        _ => None,
    }
}
/// The recognition of these pixels by this model, with its key.
pub(crate) fn recognition<'a>(
    catalog: &'a [Entry],
    pixels: &[u8; 32],
    model: &str,
) -> Option<(&'a [u8], &'a Recognized)> {
    catalog.iter().find_map(|e| {
        e.recognized()
            .filter(|r| r.pixels == *pixels && r.maker == model)
            .map(|r| (e.key.as_slice(), r))
    })
}
/// The pages whose kept records hold no reading by this cheap reader yet. An edition of its
/// maker (a changed choice of languages, `recognize`) counts as the same reader. Nor are pages
/// wanted whose pixels are `spent` or which, without a drawing, are `undrawn`: the stage does not
/// try them any more.
pub(crate) fn unread(
    catalog: &[Entry],
    pages: &[String],
    maker: &str,
    spent: &dyn Fn(&[u8; 32]) -> bool,
    undrawn: &dyn Fn(&str) -> bool,
) -> Vec<u64> {
    let settings = |m: &str| m.find(";program=").map(|at| m[at..].to_owned());
    let wanted = settings(maker);
    let read = |pixels: &[u8; 32]| {
        catalog
            .iter()
            .filter_map(Entry::recognized)
            .any(|r| r.pixels == *pixels && cheap_maker(&r.maker) && settings(&r.maker) == wanted)
    };
    let settled = |page: &str| {
        let mut drawn = catalog
            .iter()
            .filter_map(Entry::drawn)
            .filter(|d| d.page == page)
            .peekable();
        if drawn.peek().is_none() {
            return undrawn(page);
        }
        drawn.any(|d| drawn_pixels(&d.drawing).is_none_or(|p| read(p) || spent(p)))
    };
    pages
        .iter()
        .filter(|page| !settled(page) || plant("ahead-reads-finished-pages"))
        .filter_map(|page| page.parse().ok())
        .collect()
}
/// The page's drawing is recognised as this request's model takes it.
pub(crate) fn recognized_for(catalog: &[Entry], draw: &Drawn, model: &str) -> bool {
    drawn_pixels(&draw.drawing).is_some_and(|p| recognition(catalog, p, model).is_some())
}

/// R1: selection never depends on catalog or publication order.
pub(crate) fn drawn_choice<'a>(
    catalog: &'a [Entry],
    page: &str,
    drawing: &str,
    model: &str,
    bounds: &Bounds,
) -> Option<&'a Drawn> {
    catalog
        .iter()
        .filter_map(|e| e.drawn().map(|d| (e, d)))
        .filter(|(_, d)| d.page == page && d.maker == drawing && drawn_serves(d, bounds))
        .min_by_key(|(e, d)| {
            let rank = match d.drawing {
                Drawing::Full { .. } if recognized_for(catalog, d, model) => 0,
                Drawing::Full { .. } => 1,
                Drawing::Failed(_) => 2,
                _ => 3,
            };
            let dpi = match d.drawing {
                Drawing::Full { dpi: Some(dpi), .. } => dpi,
                _ => 300,
            };
            (rank, std::cmp::Reverse(dpi), &e.key)
        })
        .map(|(_, d)| d)
}

/// What a composition made now is made from: the reader record and the current choice (R1)
/// of every page. None while a page has no decision or a full one no reading. It depends on the
/// kept records alone, so every path (a run, a move, a copy, `check`) makes the same one.
pub(crate) fn sources(
    catalog: &[Entry],
    reader: &[u8],
    pages: &[String],
    request: &Request,
    bounds: &Bounds,
    late: &BTreeSet<String>,
) -> Option<Sources> {
    let mut lines = Vec::new();
    for page in pages {
        if late.contains(page) {
            lines.push((page.clone(), PageSource::Failed(NOT_IN_TIME.into())));
            continue;
        }
        let draw = drawn_choice(catalog, page, &request.drawing, &request.model, bounds)?;
        if matches!(draw.drawing, Drawing::Full { .. })
            && !recognized_for(catalog, draw, &request.model)
        {
            if plant("reader-publishes-partial") {
                continue;
            }
            return None;
        }
        lines.push((page.clone(), PageSource::from(&draw.drawing)));
    }
    Some(Sources {
        reader: Sha256::digest(reader).into(),
        pages: lines,
        cheap: cheap_maker(&request.model),
    })
}

/// A page that could not be drawn in its time, and one this program gave up for it.
const UNDRAWN: &str = "drawing time-out";
pub(crate) const UNDRAWN_NOW: &str = "drawing time-out, three times";

/// Whether an earlier program counted pages here as given up. It did not tell a reader that died
/// from one that was only slow, and a page it could not draw in time hid the whole file. This
/// program words both differently, so such a place is looked at once more and then never again. It
/// says `drawing time-out` too, but only of pages that wait.
pub fn given_up_before<'a>(mut reasons: impl Iterator<Item = &'a String>) -> bool {
    let undrawn = if plant("undrawn-pages-by-another-name") {
        "drawing time-out limit"
    } else {
        UNDRAWN
    };
    let earlier = ["recognition died", undrawn];
    reasons.any(|why| earlier.contains(&why.as_str())) && !plant("given-up-pages-stay-given-up")
}
/// The same reader's reading this one is an edition of; None for the first one and for one that
/// follows another reader.
pub(crate) fn same_reader_before(model: &str) -> Option<String> {
    let digest = predecessor(model)?;
    let earlier = model.replacen(&format!("-r{digest}"), "", 1);
    (format!("{:x}", Sha256::digest(earlier.as_bytes())) == digest).then_some(earlier)
}

/// How a text names a page whose reading was not done in its time. Such a page still waits: once
/// it is read, the text is another one, from other sources.
pub(crate) const NOT_IN_TIME: &str = "not read in time";

/// The deaths and time-outs counted for one page's drawing or pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Attempts {
    pub(crate) deaths: u64,
    pub(crate) timeouts: u64,
}
impl Attempts {
    pub(crate) fn decode(bytes: Option<&[u8]>) -> Result<Self> {
        let Some(bytes) = bytes else {
            return Ok(Self::default());
        };
        let n = |at: usize| {
            bytes
                .get(at..at + 8)
                .and_then(|b| b.try_into().ok())
                .map(u64::from_le_bytes)
                .ok_or_else(|| damage("short engine metadata"))
        };
        let value = Self {
            deaths: n(0)?,
            timeouts: n(8)?,
        };
        if bytes.len() != 16 {
            return Err(damage("extra metadata"));
        }
        Ok(value)
    }
    pub(crate) fn encode(&self) -> Vec<u8> {
        [self.deaths, self.timeouts]
            .iter()
            .flat_map(|n| n.to_le_bytes())
            .collect()
    }
    pub(crate) fn reason(&self) -> &'static str {
        if self.timeouts >= 3 {
            "recognition time-out limit"
        } else if self.deaths >= 2 {
            "recognition runner died twice"
        } else if self.timeouts > 0 {
            "recognition time-out"
        } else {
            "recognition runner died"
        }
    }
    /// The bounded attempts are spent: three time-outs, or two deaths.
    pub(crate) fn spent(&self) -> bool {
        self.timeouts >= 3 || self.deaths >= 2
    }
}
/// What became of one drawing or one recognition.
pub(crate) enum Outcome {
    /// A decision: this record is kept.
    Kept(Vec<u8>),
    Died,
    Timeout,
}
/// What settling an outcome leaves: the new counts to write, and a record to keep.
pub(crate) struct Settled {
    pub(crate) counts: Option<Attempts>,
    pub(crate) keep: Option<Vec<u8>>,
}
/// Settle one outcome: a decision is kept; a death or a time-out is counted, and the second
/// death is kept as `died` (the record `died` makes).
pub(crate) fn settle(
    outcome: Outcome,
    old: Attempts,
    died: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<Settled> {
    let mut a = old;
    match outcome {
        Outcome::Kept(bytes) => {
            return Ok(Settled {
                counts: None,
                keep: Some(bytes),
            });
        }
        Outcome::Timeout if !plant("scan-attempts-conflated") => a.timeouts += 1,
        Outcome::Timeout | Outcome::Died => a.deaths += 1,
    }
    Ok(Settled {
        counts: Some(a),
        keep: if a.deaths >= 2 || a.deaths == 1 && plant("scan-died-at-first-death") {
            Some(died()?)
        } else {
            None
        },
    })
}

/// What this run asks for one file: its drawing, its model and the attempts' reset text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Request {
    pub(crate) drawing: String,
    pub(crate) model: String,
    pub(crate) reset: String,
}
/// The request a content's place last asked for explicitly, with the cause it last waited
/// for (README, "The reading and the work due"): a stage row of its own, durable through an
/// update, a restart, a move and a copy, so a run without options projects it
/// as it was instead of the serving composition's model or a generic wait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Preferred {
    pub(crate) request: Request,
    pub(crate) cause: String,
}
impl Preferred {
    /// `preferred 1`, then the model, the attempts' reset, an empty line (earlier programs named
    /// the heavy runner there) and the cause, one per line (a cause's line breaks become spaces).
    pub(crate) fn encode(&self) -> Vec<u8> {
        let clean = |s: &str| s.replace(['\n', '\r'], " ");
        format!(
            "preferred 1\n{}\n{}\n\n{}",
            clean(&self.request.model),
            clean(&self.request.reset),
            clean(&self.cause)
        )
        .into_bytes()
    }
    /// The row as written; None for another form or a model of two readers, as earlier programs
    /// asked for (it is then not projected).
    pub(crate) fn decode(bytes: &[u8], drawing: &str) -> Option<Self> {
        let text = std::str::from_utf8(bytes).ok()?;
        let mut lines = text.split('\n');
        if lines.next()? != "preferred 1" {
            return None;
        }
        let (model, reset, _, cause) = (lines.next()?, lines.next()?, lines.next()?, lines.next()?);
        if lines.next().is_some() || !(model.is_empty() || one_reader(model)) {
            return None;
        }
        Some(Self {
            request: Request {
                drawing: drawing.to_owned(),
                model: model.to_owned(),
                reset: reset.to_owned(),
            },
            cause: cause.to_owned(),
        })
    }
}
/// The model: the supplied one; without models the model of the composition the place
/// serves, else the one with the most recognised pages for the place (ties to the smallest
/// maker as bytes), else the supplied identity.
#[allow(clippy::too_many_arguments)]
pub(crate) fn request(
    catalog: &[Entry],
    place: &Place<'_>,
    reader_maker: &str,
    pages: &[String],
    options: &Options,
    cheap: Option<std::result::Result<String, String>>,
    winner: Option<String>,
    drawing: String,
) -> Request {
    let bounds = drawing_bounds(&options.bounds);
    let model = if options.explicit() {
        // A cheap route without a cheap reader asks for nothing (its pages wait).
        match (options.route, cheap) {
            (crate::Route::Heavy, _) => scan_model::maker(),
            (crate::Route::Cheap, Some(Ok(m))) => m,
            (crate::Route::Cheap, _) => String::new(),
        }
    } else {
        catalog
            .iter()
            .find_map(|r| match &r.item {
                Item::Composed(c)
                    if !plant("scan-forgets-served-composition")
                        && place.served.is_some_and(|s| s == r.key) =>
                {
                    Some(c.composition.maker.model.clone())
                }
                _ => None,
            })
            // Else the route that last won for this content (a move, a copy).
            .or(winner)
            // Else the one model whose complete composition holds now, when only one does.
            .or_else(|| {
                let models: BTreeSet<&str> = catalog
                    .iter()
                    .filter_map(|e| match &e.item {
                        Item::Composed(c) => Some(c.composition.maker.model.as_str()),
                        _ => None,
                    })
                    .collect();
                let holding: Vec<&str> = models
                    .into_iter()
                    .filter(|m| {
                        let r = Request {
                            drawing: drawing.clone(),
                            model: (*m).to_owned(),
                            reset: String::new(),
                        };
                        sources(catalog, place.reader, pages, &r, &bounds, &BTreeSet::new())
                            .and_then(|s| {
                                existing(
                                    catalog,
                                    &r,
                                    reader_maker,
                                    &s,
                                    options.bounds.chars as u64,
                                    None,
                                )
                            })
                            .is_some()
                    })
                    .collect();
                match holding.as_slice() {
                    [one] => Some((*one).to_owned()),
                    _ => None,
                }
            })
            .or_else(|| {
                // Only the heavy reader's: a run without options publishes no route.
                let models: BTreeSet<&str> = catalog
                    .iter()
                    .filter_map(Entry::recognized)
                    .map(|r| r.maker.as_str())
                    .filter(|m| !cheap_maker(m))
                    .collect();
                models
                    .into_iter()
                    .map(|model| {
                        let recognised = pages
                            .iter()
                            .filter(|page| {
                                drawn_choice(catalog, page, &drawing, model, &bounds)
                                    .is_some_and(|d| recognized_for(catalog, d, model))
                            })
                            .count();
                        (recognised, std::cmp::Reverse(model))
                    })
                    .max()
                    .map(|(_, std::cmp::Reverse(model))| model.to_owned())
            })
            .unwrap_or_else(scan_model::maker)
    };
    with_drawing(drawing, reader_maker, options, model)
}
#[cfg(test)]
/// The request of this model for a file of this kind: its drawing, and the attempts' reset
/// naming the bounds, the reader, the drawing and the model.
pub(crate) fn request_for(
    kind: &str,
    reader_maker: &str,
    options: &Options,
    model: String,
) -> Request {
    with_drawing(scan_model::drawing(kind), reader_maker, options, model)
}
pub(crate) fn with_drawing(
    drawing: String,
    reader_maker: &str,
    options: &Options,
    model: String,
) -> Request {
    let bounds = &options.bounds;
    let reset = format!(
        "{};{reader_maker};{drawing};{model};ms={}",
        bounds.key(),
        bounds.ms
    ) + &format!(";pixels={}", bounds.pixels);
    Request {
        drawing,
        model,
        reset,
    }
}
/// The listed pages the default reading reads, and the others: a page is read when the
/// reader's evidence counts no index word in its native text. Without readable evidence no
/// page is.
pub(crate) fn bare_pages(
    reader: &Record<'_>,
    pages: &[String],
) -> Result<(Vec<String>, Vec<String>)> {
    let evidence = match part(reader, "evidence") {
        Some(bytes) => {
            let part = std::str::from_utf8(bytes).map_err(|_| damage("evidence UTF-8"))?;
            jsr_record::Evidence::parse(part, text(reader, "text")?)
                .ok()
                .flatten()
        }
        None => None,
    };
    Ok(pages.iter().cloned().partition(|page| {
        plant("default-reads-worded-pages")
            || evidence
                .as_ref()
                .is_some_and(|e| e.bare.iter().any(|bare| bare.to_string() == *page))
    }))
}
/// R2: a composition of this request whose `chars` serves and whose sources are the ones a
/// composition made now has; among several, the one the place serves now.
pub(crate) fn existing(
    catalog: &[Entry],
    request: &Request,
    reader_maker: &str,
    sources: &Sources,
    chars: u64,
    served: Option<&[u8]>,
) -> Option<Vec<u8>> {
    // A previous composition proves which subset of pages was read,
    // even when its text needs rebuilding. Prefer an up-to-date record.
    catalog
        .iter()
        .filter_map(|r| {
            let Item::Composed(c) = &r.item else {
                return None;
            };
            let maker = &c.composition.maker;
            (maker.reader == reader_maker
                && maker.drawing == request.drawing
                && maker.model == request.model
                && composed_serves(c, chars)
                && (c.composition.sources == *sources
                    || plant("scan-composition-decisions-ignored")))
            .then_some((jsr_record::needs_recomposition(&r.key), &r.key))
        })
        .min_by_key(|(legacy, key)| (*legacy, served != Some(key.as_slice())))
        .map(|(_, key)| key.clone())
}

/// What to do with one page this run.
pub(crate) enum Plan {
    /// Its chosen drawing is not full, or is recognised.
    Decided,
    /// Three time-outs under this request.
    Stopped,
    /// Tried already in this run, or once ran out of time while other files still wait.
    Tried,
    /// Draw it; the kept drawing, if one serves.
    Draw(Option<Drawn>),
}
pub(crate) fn attempt_key(
    fp: &[u8],
    stage: &[u8],
    given: &[u8],
    maker: &str,
    reset: &str,
) -> Vec<u8> {
    let mut e = Vec::new();
    for b in [stage, given, maker.as_bytes(), reset.as_bytes()] {
        e.extend((b.len() as u64).to_le_bytes());
        e.extend(b);
    }
    let mut key = vec![b'a'];
    key.extend(fp);
    key.extend(Sha256::digest(e));
    key
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn plan<E>(
    catalog: &[Entry],
    fp: &[u8],
    page: &str,
    request: &Request,
    bounds: &Bounds,
    attempted: &BTreeSet<Vec<u8>>,
    late: bool,
    attempts: &mut impl FnMut(&[u8]) -> std::result::Result<Attempts, StageError<E>>,
) -> std::result::Result<Plan, StageError<E>> {
    let Request {
        drawing,
        model,
        reset,
        ..
    } = request;
    let draw = drawn_choice(catalog, page, drawing, model, bounds).cloned();
    let need_pixels = match &draw {
        Some(draw) => {
            !recognized_for(catalog, draw, model) && matches!(draw.drawing, Drawing::Full { .. })
        }
        None => true,
    };
    if !need_pixels {
        return Ok(Plan::Decided);
    }
    let draw_attempt = attempt_key(fp, b"draw", page.as_bytes(), drawing, reset);
    let da = attempts(&draw_attempt)?;
    // Also of a page drawn before: its pixels are needed once more to be read.
    if draw.is_none() || !plant("page-drawn-differently-for-ever") {
        if da.timeouts >= 3 {
            return Ok(Plan::Stopped);
        }
        if attempted.contains(&draw_attempt) || da.timeouts > 0 && !late {
            return Ok(Plan::Tried);
        }
    }
    if let Some(hash) = draw.as_ref().and_then(|d| drawn_pixels(&d.drawing)) {
        let rec_attempt = attempt_key(fp, b"recognize", hash, model, reset);
        let a = attempts(&rec_attempt)?;
        if a.spent() {
            return Ok(Plan::Stopped);
        }
        if attempted.contains(&rec_attempt) || a.timeouts > 0 && !late {
            return Ok(Plan::Tried);
        }
    }
    Ok(Plan::Draw(draw))
}

fn drawing_reason(tries: Attempts) -> &'static str {
    // Earlier programs say `UNDRAWN` of both (`given_up_before`).
    if tries.timeouts >= 3 {
        UNDRAWN_NOW
    } else {
        UNDRAWN
    }
}

/// The place's coverage: per page recognised, failed or waiting, with the reasons.
#[allow(clippy::too_many_arguments)]
pub(crate) fn coverage<E>(
    served: &BTreeMap<String, u64>,
    fp: &[u8],
    pages: &[String],
    catalog: &[Entry],
    request: &Request,
    bounds: &Bounds,
    unavailable: &str,
    attempts: &mut impl FnMut(&[u8]) -> std::result::Result<Attempts, StageError<E>>,
) -> std::result::Result<Coverage, StageError<E>> {
    let Request {
        drawing,
        model,
        reset,
        ..
    } = request;
    let mut counts = Coverage::default();
    if !model.is_empty() {
        counts.requested.insert(model.into(), pages.len() as u64);
    }
    counts.served = served.clone();
    for page in pages {
        let draw = drawn_choice(catalog, page, drawing, model, bounds);
        let mut reason = unavailable.to_owned();
        if let Some(draw) = draw {
            let Some(pixels) = drawn_pixels(&draw.drawing) else {
                counts.failed += 1;
                *counts
                    .reasons
                    .entry(format!("drawing {}", draw.drawing.outcome()))
                    .or_default() += 1;
                continue;
            };
            if let Some((_, rec)) = recognition(catalog, pixels, model) {
                if rec.outcome == Recognition::Died {
                    counts.failed += 1;
                    *counts
                        .reasons
                        .entry("recognition runner died twice".into())
                        .or_default() += 1;
                } else {
                    counts.recognized += 1;
                }
                continue;
            }
            let a = attempts(&attempt_key(fp, b"recognize", pixels, model, reset))?;
            if a.deaths > 0 || a.timeouts > 0 {
                reason = a.reason().into();
            }
            let again = attempts(&attempt_key(fp, b"draw", page.as_bytes(), drawing, reset))?;
            if again.timeouts > 0 && !a.spent() {
                reason = drawing_reason(again).into();
            }
            if a.spent() || again.timeouts >= 3 {
                counts.failed += 1;
            } else {
                counts.waiting += 1;
            }
        } else {
            let a = attempts(&attempt_key(fp, b"draw", page.as_bytes(), drawing, reset))?;
            if a.deaths > 0 || a.timeouts > 0 {
                reason = if a.timeouts > 0 {
                    drawing_reason(a).into()
                } else {
                    "drawing helper died".into()
                };
            }
            if a.timeouts >= 3 {
                counts.failed += 1;
            } else {
                counts.waiting += 1;
            }
        }
        *counts
            .reasons
            .entry(if reason.is_empty() {
                WAITING.into()
            } else {
                reason
            })
            .or_default() += 1;
    }
    Ok(counts)
}
/// The coverage a served composition gives: its model serves every page asked for.
pub(crate) fn served_coverage(coverage: &Coverage, composition: &[u8]) -> Result<Coverage> {
    let mut coverage = coverage.clone();
    let r = Record::read(composition, composition.len(), None)?;
    if let Some(c) = r.composition().map_err(not_in_form)? {
        // Every page is counted once. The request can name no model, and so no pages.
        let n = if plant("scan-served-counts-request") {
            coverage.requested.values().sum()
        } else {
            coverage.recognized + coverage.waiting + coverage.failed
        };
        coverage.served = BTreeMap::from([(c.maker.model, n)]);
    }
    Ok(coverage)
}

pub(crate) fn predecessor(model: &str) -> Option<&str> {
    let version = model
        .split(';')
        .find(|s| s.starts_with("tesseract ") || s.starts_with("recognize="))?;
    let (_, previous) = version.rsplit_once("-r")?;
    let digest = previous.split("-p").next()?;
    (digest.len() == 64).then_some(digest)
}

/// A re-reading edition names the composition that was serving when it
/// started. Follow only that chain, in the same file, for this same page
/// and these same pixels. The unsuccessful new record stays a failure.
/// Recomposition during an integrity check follows the identical links.
fn retained<'a>(
    catalog: &'a [Entry],
    model: &str,
    number: &str,
    pixels: &[u8; 32],
) -> Option<&'a str> {
    let mut current = model;
    for _ in 0..catalog.len() {
        let previous = predecessor(current)?;
        let earlier = catalog.iter().find_map(|entry| {
            let Item::Composed(c) = &entry.item else {
                return None;
            };
            let c = &c.composition;
            (format!("{:x}", Sha256::digest(c.maker.model.as_bytes())) == previous
                && c.sources
                    .pages
                    .iter()
                    .any(|(n, p)| n == number && p == &PageSource::Pixels(*pixels)))
            .then_some(c)
        })?;
        current = &earlier.maker.model;
        let (_, reading) = recognition(catalog, pixels, current)?;
        if reading.outcome != Recognition::Died {
            return Some(&reading.maker);
        }
    }
    None
}

/// The place's served text under this composing version, made from the sources its earlier
/// version names; None when there is nothing to make again.
pub(crate) fn recomposed<E>(
    catalog: &[Entry],
    reader: &Record<'_>,
    place: &Place<'_>,
    stored: &mut impl FnMut(&[u8]) -> std::result::Result<Vec<u8>, StageError<E>>,
) -> std::result::Result<Option<Vec<u8>>, StageError<E>> {
    let served = catalog.iter().find(|e| {
        place.served == Some(e.key.as_slice())
            && jsr_record::needs_recomposition(&e.key)
            && !plant("scan-serves-joined-words")
    });
    let Some(Item::Composed(old)) = served.map(|e| &e.item) else {
        return Ok(None);
    };
    let old = &old.composition;
    if old.maker.reader.as_bytes() != reader.maker
        || old.sources.reader != jsr_record::checksum(place.reader)
    {
        return Ok(None);
    }
    let maker = Composed::new(&old.maker.reader, &old.maker.drawing, &old.maker.model);
    compose(
        catalog,
        reader,
        &maker,
        &old.sources,
        old.chars,
        &mut |pixels, model| match recognition(catalog, pixels, model) {
            Some((key, _)) => stored(key).map(Some),
            None => Ok(None),
        },
    )
    .map(Some)
}

/// Validate the entire helper-supplied list before interpreting an ordinal.
/// The digest is of decoded bytes. Names are display text only.
pub fn attachments<'a>(reader: &'a Record<'_>) -> Result<&'a str> {
    let pages = text(reader, "to-recognize")?;
    let list = text(reader, "field-attachments")?;
    if list.len() > 1_048_576
        || !list.ends_with('\n')
        || list.lines().count() > 256
        || list.lines().count() != pages.lines().count()
    {
        return Err(damage("attachment page count"));
    }
    for (i, (number, row)) in pages.lines().zip(list.lines()).enumerate() {
        let mut parts = row.splitn(4, ' ');
        if number != (i + 1).to_string()
            || !parts
                .next()
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
            || !matches!(parts.next(), Some("pdf" | "picture"))
            || !parts.next().is_some_and(|s| {
                s.parse::<usize>()
                    .is_ok_and(|n| n > 0 && n.to_string() == s)
            })
            || !parts.next().is_some_and(|s| {
                !s.is_empty() && s.len() <= 2200 && !s.chars().any(char::is_control)
            })
        {
            return Err(damage("attachment page description"));
        }
    }
    Ok(list)
}

/// The words recognized on a page as this composing version sets them.
fn page_text(rec: &Record<'_>, maker: &Composed) -> Result<String> {
    let text = text(rec, "text")?;
    if !maker.arranged() || text.is_empty() {
        return Ok(text.to_owned());
    }
    let corners = part(rec, "lines").and_then(reading::corners);
    let lines: Vec<&str> = text.lines().collect();
    let corners = corners
        .filter(|c| c.len() == lines.len())
        .ok_or_else(|| damage("recognized lines"))?;
    Ok(reading::text(
        &lines,
        &corners,
        reading::columns_in(rec.maker),
    ))
}

/// The composed record's bytes, from its reader record and what its sources name: the
/// reader's text with each page's recognised text at its page mark, cut at `chars`, with the
/// cuts and refusals named. `recognized` gives the recognition of pixels by the maker's model.
pub(crate) fn compose<E>(
    catalog: &[Entry],
    reader: &Record<'_>,
    maker: &Composed,
    sources: &Sources,
    chars: u64,
    recognized: &mut impl FnMut(&[u8; 32], &str) -> std::result::Result<Option<Vec<u8>>, StageError<E>>,
) -> std::result::Result<Vec<u8>, StageError<E>> {
    let mut parts: BTreeMap<String, Vec<u8>> = reader
        .parts
        .iter()
        // A reader's evidence describes the source record's text.
        .filter(|p| !matches!(p.name, "text" | "marks" | "outcome" | "evidence"))
        .map(|p| (p.name.into(), p.bytes.to_vec()))
        .collect();
    let mut notes = text(reader, "notes")?.to_owned();
    if !notes.is_empty() && !notes.ends_with('\n') {
        notes.push('\n');
    }
    let original_outcome = text(reader, "outcome")?;
    if original_outcome.starts_with("cut ") {
        notes += &format!("reader {original_outcome}\n");
    }
    let attached = maker.attachment_text();
    let mut room = usize::try_from(chars)
        .unwrap_or(usize::MAX)
        .saturating_add(1);
    let mut additions = BTreeMap::new();
    let (mut over_pixels, mut draw_died) = (false, false);
    for (number, source) in &sources.pages {
        let outcome = match source {
            PageSource::Pixels(_) => None,
            PageSource::OverPixels => Some("over pixels".to_owned()),
            PageSource::Died => Some("died".to_owned()),
            PageSource::Failed(reason) => Some(format!("failed {reason}")),
        };
        let PageSource::Pixels(hash) = source else {
            over_pixels |= *source == PageSource::OverPixels;
            draw_died |= *source == PageSource::Died;
            notes += &match source {
                PageSource::Failed(reason) if reason == NOT_IN_TIME => {
                    format!("page {number}: {NOT_IN_TIME}\n")
                }
                _ => format!("page {number}: drawing {}\n", outcome.unwrap_or_default()),
            };
            additions.insert(number.clone(), String::new());
            continue;
        };
        let bytes = recognized(hash, &maker.model)?
            .ok_or_else(|| damage("composition recognition absent"))?;
        let rec = Record::read(&bytes, bytes.len(), None)?;
        let recognition = rec
            .recognized()
            .map_err(not_in_form)?
            .ok_or_else(|| damage("composition recognition absent"))?;
        if recognition.outcome != Recognition::Full {
            notes += &format!(
                "page {number}: recognition {}\n",
                recognition.outcome.outcome()
            );
        }
        let content = if recognition.outcome == Recognition::Died
            && !plant("reader-discards-failed-page")
            && let Some(previous) = retained(catalog, &maker.model, number, hash)
        {
            let previous =
                recognized(hash, previous)?.ok_or_else(|| damage("previous reading absent"))?;
            let old = Record::read(&previous, previous.len(), None)?;
            notes += &format!("page {number}: {RETAINED}\n");
            page_text(&old, maker)?
        } else {
            page_text(&rec, maker)?
        };
        // Repeated attachments can reference the same long answer many times.
        let mut content = content;
        if attached {
            if let Some((at, _)) = content.char_indices().nth(room) {
                content.truncate(at);
            }
            room = room.saturating_sub(content.chars().count());
        }
        additions.insert(number.clone(), content);
    }
    let pages: Vec<&String> = sources.pages.iter().map(|(n, _)| n).collect();
    let original = text(reader, "text")?;
    // Previous PDF/picture composition keys must still reproduce byte-for-byte.
    // Slides, newly admitted here, can carry real native notes and hidden spans.
    let native_evidence =
        if maker.drawing.starts_with("pictures slide-") && part(reader, "evidence").is_some() {
            Some(
                jsr_record::Evidence::parse(text(reader, "evidence")?, original)
                    .map_err(not_in_form)?
                    .ok_or_else(|| damage("unknown slide evidence form"))?,
            )
        } else {
            None
        };
    let mut spans = Vec::new();
    let mut body = String::new();
    let mut marks = Vec::new();
    let mut placed = BTreeSet::new();
    if attached {
        // Append after the complete native reading, preserving its byte
        // offsets, ZIP addresses and priority under the character limit.
        body += original;
        for line in text(reader, "marks")?.lines() {
            let (at, kind) = line
                .split_once(' ')
                .ok_or_else(|| damage("attachment mark"))?;
            marks.push((
                at.parse().map_err(|_| damage("attachment offset"))?,
                kind.to_owned(),
            ));
        }
        let list = attachments(reader)?;
        if !text(reader, "to-recognize")?
            .lines()
            .eq(pages.iter().map(|n| n.as_str()))
        {
            return Err(damage("attachment page order").into());
        }
        if !maker
            .drawing
            .ends_with(&jsr_record::lower_hex(&jsr_record::checksum(
                list.as_bytes(),
            )))
        {
            return Err(damage("attachment drawing list").into());
        }
        for (number, row) in pages.iter().copied().zip(list.lines()) {
            placed.insert(number.clone());
            let Some(answer) = additions.get(number).filter(|a| !a.is_empty()) else {
                continue;
            };
            let mut fields = row.splitn(4, ' ').skip(2);
            let page = fields.next().ok_or_else(|| damage("attachment page"))?;
            let label = fields.next().ok_or_else(|| damage("attachment label"))?;
            if !body.is_empty() && !body.ends_with('\n') {
                body.push('\n');
            }
            marks.push((body.len(), "heading 1".to_owned()));
            body += &format!("{label} · page {page} (OCR)\n");
            body += answer;
        }
    } else if part(reader, "text").is_none() {
        for number in &pages {
            marks.push((body.len(), format!("page {number}")));
            body += additions.get(*number).map(String::as_str).unwrap_or("");
            placed.insert((*number).clone());
        }
    } else {
        let mut offset = 0;
        for line in text(reader, "marks")?.lines() {
            let (at, kind) = line
                .split_once(' ')
                .ok_or_else(|| damage("composition mark"))?;
            let at: usize = at.parse().map_err(|_| damage("composition mark offset"))?;
            let span = original
                .get(offset..at)
                .ok_or_else(|| damage("composition mark outside text"))?;
            if native_evidence.is_some() && offset < at {
                spans.push((offset..at, body.len()));
            }
            body += span;
            offset = at;
            let addition = kind
                .strip_prefix("page ")
                .and_then(|number| {
                    let text = additions.get(number)?;
                    placed.insert(number.to_owned());
                    Some(text.as_str())
                })
                .unwrap_or("");
            // Recognized lines already end in LF. The native span before
            // the page mark can end in a word with no trailing whitespace.
            // Replaying older keys must reproduce their exact bytes.
            if maker.compose != "1"
                && body.ends_with(|c: char| !c.is_whitespace())
                && addition.starts_with(|c: char| !c.is_whitespace())
                && !plant("scan-joins-native-words")
            {
                body.push('\n');
            }
            marks.push((body.len(), kind.into()));
            if !plant("scan-compose-loses-lines") {
                body += addition;
            }
        }
        if native_evidence.is_some() && offset < original.len() {
            spans.push((offset..original.len(), body.len()));
        }
        body += original
            .get(offset..)
            .ok_or_else(|| damage("composition remaining text"))?;
    }
    for number in &pages {
        if !placed.contains(*number) {
            notes += &format!(
                "page {number}: page mark removed by reader cut chars; recognized text not placed\n"
            );
        }
    }
    let cut_at = if plant("scan-compose-no-chars-cut") {
        None
    } else {
        usize::try_from(chars)
            .ok()
            .and_then(|chars| body.char_indices().nth(chars))
            .map(|(at, _)| at)
    };
    let chars_cut = cut_at.is_some() || pages.iter().any(|n| !placed.contains(*n));
    if let Some(at) = cut_at {
        body.truncate(at);
        notes += "composition cut chars\n";
    }
    if over_pixels {
        notes += "composition cut pixels\n";
    }
    if draw_died {
        notes += "composition cut memory-bytes\n";
    }
    // Earlier compositions must still replay byte for byte under check.
    let inner_cut;
    let reader_cut = original_outcome.strip_prefix("cut ");
    let program_cut =
        reader_cut.is_some_and(|b| ["chars", "file-bytes", "memory-bytes"].contains(&b));
    let outcome = if chars_cut {
        "cut chars"
    } else if program_cut {
        original_outcome
    } else if over_pixels {
        "cut pixels"
    } else if draw_died {
        "cut memory-bytes"
    } else if reader_cut.is_some() {
        original_outcome
    } else if maker.compose != "attachments-1"
        && attached
        && sources
            .pages
            .iter()
            .any(|(_, source)| matches!(source, PageSource::Failed(_)))
        && !plant("attachments-failed-full")
    {
        let kind = maker.reader.split([' ', ':']).next().unwrap_or_default();
        inner_cut = format!("cut {kind}-inner");
        &inner_cut
    } else if body.is_empty() {
        "no-text"
    } else {
        "full"
    };
    parts.insert("outcome".into(), outcome.as_bytes().to_vec());
    if outcome == "full" || outcome.starts_with("cut ") {
        let mut encoded = String::new();
        for (offset, kind) in marks {
            if offset <= body.len() {
                encoded += &format!("{offset} {kind}\n");
            }
        }
        if !encoded.is_empty() {
            parts.insert("marks".into(), encoded.into_bytes());
        }
        if let Some(native) = native_evidence
            && let Some(mapped) = slide_hidden(&native.hidden, &spans).encode(&body)
        {
            parts.insert("evidence".into(), mapped.into_bytes());
        }
        parts.insert("text".into(), body.into_bytes());
    }
    if !notes.is_empty() {
        parts.insert("notes".into(), notes.into_bytes());
    }
    Ok(maker.encode(
        reader
            .fingerprint
            .try_into()
            .map_err(|_| damage("fingerprint"))?,
        chars,
        sources,
        &parts,
    )?)
}

pub(crate) fn pixel_hash(pixels: &drawing::Pixels) -> [u8; 32] {
    let mut hash = Sha256::new();
    // The system's program can change with any update, the photo it read does not.
    if pixels.notes.starts_with(crate::photo::NOTE) && !plant("photo-known-by-pixels") {
        hash.update(&pixels.notes);
        return hash.finalize().into();
    }
    if !plant("scan-pixels-no-shape") {
        hash.update(pixels.width.to_le_bytes());
        hash.update(pixels.height.to_le_bytes());
    }
    hash.update(1u32.to_le_bytes());
    hash.update(&pixels.gray);
    hash.finalize().into()
}
/// A reader's lines as a `recognized` record; malformed lines refuse the whole answer.
pub(crate) fn recognized_bytes(
    fp: [u8; 32],
    pixels: &[u8; 32],
    maker: &str,
    lines: &[Line],
) -> Result<Vec<u8>> {
    // Refuse the entire answer before any setting can discard malformed lines.
    if !plant("scan-confidence-filter-hides-invalid")
        && lines.iter().any(|line| {
            line.text.contains(['\r', '\n'])
                || !line.confidence.is_finite()
                || !(0.0..=1.0).contains(&line.confidence)
                || line
                    .corners
                    .iter()
                    .flatten()
                    .any(|c| !c.is_finite() || *c < 0.0 || f64::from(*c) > f64::from(u32::MAX))
        })
    {
        return Err(damage("recognized line not in form"));
    }
    let lines: Vec<_> = lines
        .iter()
        .filter(|line| line.confidence >= scan_model::MIN_CONFIDENCE)
        .collect();
    let encode = |r: Recognized, text: &str, geometry: &[u8]| -> Result<Vec<u8>> {
        Ok(if cheap_maker(maker) {
            r.encode_cheap(fp, text, geometry, None)?
        } else {
            r.encode(fp, text, geometry)?
        })
    };
    if lines.is_empty() {
        return encode(
            Recognized {
                pixels: *pixels,
                maker: maker.into(),
                outcome: Recognition::NoText,
            },
            "",
            &[],
        );
    }
    let mut text = String::new();
    let mut geometry = Vec::new();
    for line in &lines {
        if line.text.contains(['\r', '\n'])
            || !line.confidence.is_finite()
            || !(0.0..=1.0).contains(&line.confidence)
        {
            return Err(damage("recognized line not in form"));
        }
        text += &line.text;
        text.push('\n');
        for coordinate in line.corners.iter().flatten() {
            if !coordinate.is_finite()
                || *coordinate < 0.0
                || f64::from(*coordinate) > f64::from(u32::MAX)
            {
                return Err(damage("recognized coordinate outside u32"));
            }
            geometry.extend((*coordinate as u32).to_le_bytes());
        }
        geometry.extend(line.confidence.to_le_bytes());
    }
    encode(
        Recognized {
            pixels: *pixels,
            maker: maker.into(),
            outcome: Recognition::Full,
        },
        &text,
        &geometry,
    )
}

/// Map original byte ranges through added photograph text. Intersections with separate native
/// spans remain separate: an OCR insertion never acquires the hidden status of its neighbors.
fn slide_hidden(
    hidden: &[jsr_record::Hidden],
    spans: &[(std::ops::Range<usize>, usize)],
) -> jsr_record::Evidence {
    let mut result = jsr_record::Evidence::default();
    let mut first = 0;
    for (segment, dest) in spans {
        while first < hidden.len() && hidden[first].end <= segment.start {
            first += 1;
        }
        for range in &hidden[first..] {
            if range.start >= segment.end {
                break;
            }
            let start = range.start.max(segment.start);
            let end = range.end.min(segment.end);
            if start < end {
                result.hidden.push(jsr_record::Hidden {
                    start: dest + (start - segment.start),
                    end: dest + (end - segment.start),
                    tokens: range.tokens.clone(),
                });
            }
        }
    }
    result
}
#[cfg(test)]
mod slide_evidence_tests {
    use super::*;
    #[test]
    fn slide_recognition_between_hidden_words_is_not_itself_a_hidden_note() {
        let native = [jsr_record::Hidden {
            start: 1,
            end: 8,
            tokens: "notes".into(),
        }];
        let out = slide_hidden(&native, &[(0..3, 0), (3..9, 7)]);
        let spans: Vec<_> = out.hidden.iter().map(|h| (h.start, h.end)).collect();
        assert_eq!(spans, [(1, 3), (7, 12)]);
    }
}
