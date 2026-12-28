//! A second look at photographed pages (README, "Photographed pages"). Tesseract reads clean
//! scans well and pages held before a camera badly. Where it is the run's reader and the
//! program's own one is there too, a picture that looks like such a photo is read once more. The
//! own reader's text is served only if it holds a word; else nothing about the place changes.
use super::*;

/// The version of `camera` and of what is kept of a photo here.
const RULE: &str = "camera 1";
/// The rows of photos that need no further look: not photographed, or nothing better found.
pub(super) const PLAIN: &[u8] = b"plain";
const KEPT: &[u8] = b"kept";
/// Lines Tesseract read about as surely as those of a clean scan.
const SURE: f32 = 0.8;

/// What came of one photo.
#[derive(Debug, PartialEq, Eq)]
pub enum Looked {
    /// The own reader's text is served now. `read`: by this look, not by an earlier one.
    Better { read: bool },
    /// The text it has stays for good. `read`: the own reader worked and found no word.
    Kept { read: bool },
    /// The file is gone, changed, or nothing opens it now.
    Later,
    /// The own reader or the drawing ended or ran out of time on it.
    Failed(Failed),
    /// The own reader isn't there.
    Unavailable(String),
}
/// A failure not counted yet: the caller learns first whether the reader works at all.
#[derive(Debug, PartialEq, Eq)]
pub struct Failed {
    pub key: Vec<u8>,
    pub counts: Vec<u8>,
    pub reason: &'static str,
    /// It ran out of time: the photo takes long, whatever the reader is like.
    pub timeout: bool,
}

/// The own reader's maker for these pages. It names the languages chosen for Tesseract, so that
/// another choice is followed as for every other scan.
pub fn photo_maker(languages: &str) -> String {
    let hash = jsr_record::lower_hex(&Sha256::digest(languages)[..8]);
    scan_model::maker().replacen(
        &format!(";recognize={};", scan_model::RECOGNIZE),
        &format!(";recognize={}-photo{hash};", scan_model::RECOGNIZE),
        1,
    )
}
/// Whether this maker read a photo for this choice of languages, in any version of its steps.
pub fn photo_for(maker: &str, languages: &str) -> bool {
    let edition = |maker: &str| {
        let steps = maker
            .split(';')
            .find_map(|s| s.strip_prefix("recognize="))?;
        Some(steps.split_once("-photo")?.1.to_owned())
    };
    maker.starts_with("ppocr6-small;") && edition(maker) == edition(&photo_maker(languages))
}

/// The row of a content's second look. Another version of the rule or the reader looks again.
pub fn photo_key(fp: &[u8]) -> Vec<u8> {
    attempt_key(fp, b"photo", b"", &scan_model::maker(), RULE)
}
/// Whether such a row leaves nothing to do.
pub fn photo_settled(row: Option<&[u8]>) -> bool {
    match row {
        None => false,
        Some(PLAIN | KEPT) => true,
        Some(counts) => Attempts::decode(Some(counts)).is_ok_and(|tries| tries.spent()),
    }
}

/// Whether a picture shows a page before a camera and not a scan: at its edges a scan is evenly
/// white. Measured on 48 photographed pages, all named, and 12 clean ones, 3 of them named.
pub(crate) fn camera(pixels: &Pixels) -> bool {
    const SIDE: usize = 64;
    let (width, height) = (pixels.width as usize, pixels.height as usize);
    if width == 0 || height == 0 || pixels.gray.len() != width * height {
        return false;
    }
    let mut cells = Vec::with_capacity(SIDE * SIDE);
    let mut border = Vec::new();
    // A picture smaller than the grid repeats its pixels.
    let part = |n: usize, of: usize| (n * of / SIDE, ((n + 1) * of / SIDE).max(n * of / SIDE + 1));
    for y in 0..SIDE {
        let (top, bottom) = part(y, height);
        for x in 0..SIDE {
            let (left, right) = part(x, width);
            let sum: u64 = (top..bottom)
                .map(|row| {
                    let line = &pixels.gray[row * width + left..row * width + right];
                    line.iter().map(|&v| u64::from(v)).sum::<u64>()
                })
                .sum();
            let mean = sum as f64 / ((bottom - top) * (right - left)) as f64;
            cells.push(mean);
            if x.min(y).min(SIDE - 1 - x).min(SIDE - 1 - y) < 3 {
                border.push(mean);
            }
        }
    }
    border.sort_by(f64::total_cmp);
    let edge = border[border.len() / 2];
    let mean = cells.iter().sum::<f64>() / cells.len() as f64;
    let spread = cells.iter().map(|c| (c - mean).powi(2)).sum::<f64>() / cells.len() as f64;
    edge < 225. || spread.sqrt() > 24. && edge < 248.
}

/// Look at one picture again, whose place Tesseract has settled, and serve what the own reader
/// found. `options` are the own reader's, `languages` those chosen for Tesseract.
pub fn second_look<L, D, R>(
    ledger: &mut L,
    place: &Place<'_>,
    session: &mut Session<R>,
    drawer: &D,
    options: &Options,
    languages: &str,
) -> std::result::Result<Looked, StageError<L::Error>>
where
    L: Ledger,
    D: Drawer<L::File>,
    R: Recognizer,
{
    let bytes = stored(ledger, place.reader, "scan record missing")?;
    let reader = Record::read(&bytes, bytes.len(), Some(place.reader))?;
    reader.validate().map_err(|e| damage(e.to_string()))?;
    let pages: Vec<String> = text(&reader, "to-recognize")?
        .lines()
        .map(str::to_owned)
        .collect();
    let fp: [u8; 32] = reader
        .fingerprint
        .try_into()
        .map_err(|_| damage("scan fingerprint"))?;
    let reader_maker = std::str::from_utf8(reader.maker).map_err(|_| damage("reader maker"))?;
    let catalog = catalog(ledger, &fp)?;
    let drawing = drawing_for(place.kind, &reader, &catalog);
    if photo::unread(&drawing) {
        return Ok(Looked::Later);
    }
    let model = photo_maker(languages);
    let request = decide::with_drawing(drawing, reader_maker, options, model.clone());
    let mut file = File {
        page: 1,
        attachments: None,
        ledger,
        session,
        fp,
        catalog,
        request,
        bounds: drawing_bounds(&options.bounds),
        pages,
        rest: Vec::new(),
        served: &place.coverage.served,
        options,
        waiting: false,
        counting: None,
    };
    let key = photo_key(&fp);
    if photo_settled(counted_row(&file.session.attempts, &*file.ledger, &key)?.as_deref()) {
        return Ok(Looked::Kept { read: false });
    }
    let [number] = &file.pages[..] else {
        return file.settle_photo(&key, KEPT, false);
    };
    let number = number.clone();
    let kept = decide::drawn_choice(
        &file.catalog,
        &number,
        &file.request.drawing,
        &model,
        &file.bounds,
    )
    .cloned();
    let known = kept
        .as_ref()
        .map(|drawn| drawn_pixels(&drawn.drawing).copied());
    match known {
        // There is nothing to see.
        Some(None) => return file.settle_photo(&key, KEPT, false),
        // A copy of the file, or a run that ended before this place was served.
        Some(Some(pixels)) if recognition(&file.catalog, &pixels, &model).is_some() => {
            file.serve_photo(&reader, place.reader)?;
            return Ok(Looked::Better { read: false });
        }
        _ => {}
    }
    let opened = file
        .ledger
        .open(|opened| drawer.open(opened, fp, place.kind))?;
    let Opened::File(mut drawing) = opened else {
        return Ok(Looked::Later);
    };
    match drawing.start()? {
        Ok(()) => {}
        Err(Refused::Died) => return file.photo_failed(key, Some(false)),
        Err(Refused::Timeout) => return file.photo_failed(key, Some(true)),
        Err(_) => return Ok(Looked::Later),
    }
    let one = number
        .parse()
        .map_err(|_| damage("page number exceeds drawing interface"))?;
    let pixels = match drawing.page(one)? {
        Page::Pixels(pixels) => pixels,
        Page::Died => return file.photo_failed(key, Some(false)),
        Page::Timeout => return file.photo_failed(key, Some(true)),
        _ => return file.settle_photo(&key, KEPT, false),
    };
    drop(drawing);
    let hash = pixel_hash(&pixels);
    if known.is_some_and(|known| known != Some(hash)) {
        // Not the picture that was read before.
        return Ok(Looked::Later);
    }
    if !camera(&pixels) && !plant("photo-pages-any-picture") {
        return file.settle_photo(&key, PLAIN, false);
    }
    let prepared = file.session.prepare()?;
    if let Some(PageResult::Unavailable(why)) = prepared {
        return Ok(Looked::Unavailable(why));
    }
    let mut answers = Answers::new();
    let answer = answers.exchange(&mut file.session.runner, prepared, &pixels)?;
    let lines = match answer.result {
        Some(PageResult::Lines(lines)) => lines,
        Some(PageResult::Unavailable(why)) => return Ok(Looked::Unavailable(why)),
        Some(PageResult::Stopped) => return Ok(Looked::Later),
        Some(PageResult::Timeout) => return file.photo_failed(key, Some(true)),
        Some(PageResult::Died) | None => return file.photo_failed(key, Some(false)),
    };
    answers.hold(());
    if !matches!(
        answers.drain(&mut file.session.runner)?,
        Some(((), Some(true)))
    ) && !plant("photo-pages-unconfirmed")
    {
        return file.photo_failed(key, Some(false));
    }
    let Ok(record) = recognized_bytes(fp, &hash, &model, &lines) else {
        return file.photo_failed(key, Some(false));
    };
    let word = |line: &crate::runner::Line| line.text.chars().any(char::is_alphanumeric);
    if !lines.iter().any(word) && !plant("photo-pages-serve-nothing")
        || file.lost_with(&hash, &lines)?
        || record.len() > options.max_item_bytes
        || record.len() as u64 + 8 > options.upkeep_bytes
    {
        return file.settle_photo(&key, KEPT, true);
    }
    if kept.is_none() {
        let full = Drawing::Full {
            pixels: hash,
            dpi: None,
        };
        let drawn = file.drawn(&number, full, Some((pixels.width, pixels.height)))?;
        file.keep(drawn)?;
    }
    file.keep(record)?;
    file.serve_photo(&reader, place.reader)?;
    Ok(Looked::Better { read: true })
}

/// The words of three letters or digits and more, as a person would type them. Chinese and
/// Japanese writing has no spaces: there each sign counts.
fn words(text: &str) -> impl Iterator<Item = String> {
    text.split(|c: char| !c.is_alphanumeric()).flat_map(|word| {
        let signs = word.chars().any(|c| c >= '\u{2E80}');
        let whole = (!signs && word.chars().count() >= 3).then(|| word.to_lowercase());
        let each = word.chars().filter(move |_| signs).map(String::from);
        whole.into_iter().chain(each)
    })
}

/// Whether a page found by its words now would be found by fewer: `sure` are the words read well
/// enough to be right, `new` those of the other reading. One that runs two sure words together
/// finds neither.
fn loses(sure: &BTreeSet<String>, new: &BTreeSet<String>) -> bool {
    let lost: Vec<_> = sure.difference(new).collect();
    let gained = new
        .difference(sure)
        .filter(|word| !lost.iter().any(|lost| word.contains(lost.as_str())));
    let (lost, gained) = (lost.len(), gained.count());
    lost > 0 && lost >= gained
}

impl<L: Ledger, R: Recognizer> File<'_, L, R> {
    /// Whether Tesseract's text of these pixels, where it serves now, finds more than `lines`.
    fn lost_with(
        &self,
        pixels: &[u8; 32],
        lines: &[crate::runner::Line],
    ) -> std::result::Result<bool, StageError<L::Error>> {
        if plant("photo-pages-worse-text-served") {
            return Ok(false);
        }
        let served = self.catalog.iter().find(|entry| {
            entry.recognized().is_some_and(|read| {
                read.pixels == *pixels
                    && jsr_record::cheap_maker(&read.maker)
                    && self.served.contains_key(&read.maker)
            })
        });
        let Some(served) = served else {
            return Ok(false);
        };
        let bytes = stored(self.ledger, &served.key, "scan record missing")?;
        let record = Record::read(&bytes, bytes.len(), Some(&served.key))?;
        record.validate().map_err(|e| damage(e.to_string()))?;
        let part = |name| record.parts.iter().find(|part| part.name == name);
        let (Some(text), Some(marks)) = (part("text"), part("lines")) else {
            return Ok(false);
        };
        let text = std::str::from_utf8(text.bytes).map_err(|_| damage("recognized text"))?;
        let marks = marks.bytes.as_chunks::<36>().0;
        let sure = text.lines().zip(marks).filter(|(_, mark)| {
            let [.., a, b, c, d] = **mark;
            f32::from_le_bytes([a, b, c, d]) >= SURE
        });
        let sure = sure.flat_map(|(line, _)| words(line)).collect();
        let new = lines
            .iter()
            .filter(|line| line.confidence >= scan_model::MIN_CONFIDENCE);
        let new = new.flat_map(|line| words(&line.text)).collect();
        Ok(loses(&sure, &new))
    }
    /// This content needs no further look.
    fn settle_photo(
        &mut self,
        key: &[u8],
        row: &[u8],
        read: bool,
    ) -> std::result::Result<Looked, StageError<L::Error>> {
        if !plant("photo-pages-looked-at-again") {
            self.session.attempts.insert(key.to_vec(), row.to_vec());
            self.ledger.count(key, row).map_err(StageError::Ledger)?;
        }
        self.end_photo()?;
        Ok(Looked::Kept { read })
    }
    fn photo_failed(
        &mut self,
        key: Vec<u8>,
        timeout: Option<bool>,
    ) -> std::result::Result<Looked, StageError<L::Error>> {
        self.session.close()?;
        let mut tries = self.attempts(&key)?;
        if timeout == Some(true) {
            tries.timeouts += 1;
        } else {
            tries.deaths += 1;
        }
        Ok(Looked::Failed(Failed {
            key,
            counts: tries.encode(),
            reason: tries.reason(),
            timeout: timeout == Some(true),
        }))
    }
    /// The text of the reading kept for this request, served in one commit with it.
    fn serve_photo(
        &mut self,
        reader: &Record<'_>,
        reader_key: &[u8],
    ) -> std::result::Result<(), StageError<L::Error>> {
        let coverage = self.cover("")?;
        self.compose_and_serve(reader, reader_key, &coverage)?;
        self.end_photo()
    }
    fn end_photo(&mut self) -> std::result::Result<(), StageError<L::Error>> {
        self.session.portion += 1;
        self.session.time_to_save();
        self.end_portion(PORTION)
    }
}
