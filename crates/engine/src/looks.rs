//! The last stage of a full personal run: what each picture and each video shows, as the picture
//! model's direction kept beside the reading of the same content (README, "Looks").
use super::own_stage::Own;
use super::*;
use crate::ahead::Class;
use crate::{LookOptions, model::place_prefix};
use jsr_look::{Failure, Passage, Runner};
use jsr_record::Look;
use jsr_scans::{
    drawing::{DisplayFrame, Drawing, Page as Drawn, Refused},
    film,
};
use std::{
    collections::BTreeSet,
    io::Seek as _,
    time::{Duration, Instant},
};

pub(super) type Content = [u8; 32];
/// The kind of a place whose video was looked at. Until then it is `unread-kind`: a name.
pub const FILM: &str = film::KIND;
/// So many frames of every video are looked at first, each kept as a page of its content.
pub use jsr_scans::film::FRAMES;
const OWN: Own = Own {
    kind: FILM,
    maker: film_maker,
};
/// Which frames are taken of a video, and the model that looks at them.
fn film_maker() -> String {
    format!("video 1;{}", jsr_look::MAKER)
}

/// What the run has met and may have to look at.
#[derive(Default)]
pub(super) struct Met {
    /// Once for each content, with when and where: the newest place.
    pictures: BTreeMap<Content, (i128, Vec<u8>)>,
    /// Videos nobody has looked at. Their content is not known yet.
    films: Vec<(i128, Vec<u8>)>,
}

impl Met {
    /// Whether the person has pictures or videos at all.
    pub(super) fn any(&self) -> bool {
        !self.pictures.is_empty() || !self.films.is_empty()
    }
}

/// With less than this left, another picture is not begun: 1.3 to 2.6 s each on one core, and
/// the model takes two to load.
pub(super) const LEAST: Duration = Duration::from_secs(8);
/// And another video: four pictures, and the whole file is read once.
const LEAST_FILM: Duration = Duration::from_secs(20);
/// Reading a video for its identity may take its size at this many bytes a millisecond.
const SLOW_DISK: u64 = 20_000;
/// After so many videos that no program here decodes, some 0.1 s each, the others are taken from
/// another place in every run, and after as many again none is tried: a folder full of them
/// neither takes the time of every run nor keeps the videos behind them out for ever.
pub(super) const UNDECODED: usize = 200;
/// One that is not opened in time costs as much as so many of them, 10 to 20 s.
const SLOW: usize = 70;
/// Pictures made are published at least this often. A killed run repeats no more than this.
const PUBLISH: Duration = Duration::from_secs(15);
/// The model program failed on this many pictures in a row: it is the program, not they.
pub(super) const FAILURES: usize = 3;
/// Each picture takes a core of its own and some 200 MB while the model looks at it.
const AT_ONCE: usize = 4;
/// A picture narrower than this is an icon or a line.
const NARROW: u32 = 64;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum What {
    Picture(Content),
    Film,
}
/// The newest first.
type Waiting = (std::cmp::Reverse<i128>, What, Vec<u8>);

/// One picture, or one frame of a video, for the model.
pub(super) struct Pixels {
    content: Content,
    /// The frame of a video, from 1; none for a picture.
    frame: Option<u32>,
    size: (u32, u32),
    rgb: Vec<u8>,
}

/// A video under way: what came of its frames so far, none or the reason why there is no look.
struct Filming {
    key: Vec<u8>,
    old: Place,
    input: Input,
    content: Content,
    seconds: f64,
    frames: [Option<Option<String>>; FRAMES as usize],
}

/// What came of taking up one video.
enum Took {
    /// It has its looks now, or its place is no longer what the walk met.
    Settled,
    /// Not in this run: nothing here decodes it, or it could not be read.
    Waits(String),
    /// The model has not answered for every frame yet.
    UnderWay,
    /// The stage is over.
    Over,
}

#[derive(Default)]
pub(super) struct Work {
    /// Drawn, for the next request.
    pub(super) ready: Vec<Pixels>,
    films: Vec<Filming>,
    settled: usize,
    /// Looks kept of them.
    pub(super) kept: usize,
    /// Videos that wait for another run, and why.
    pub(super) waits: usize,
    pub(super) waits_why: Option<String>,
    /// What they cost, against `UNDECODED`.
    pub(super) lost: usize,
    /// The program failed on these. Each is asked for once more after another picture went
    /// well, and only then is it to blame: the program may have been ended by something else.
    pub(super) failed: Vec<Pixels>,
    pub(super) why: Option<String>,
    /// When what is finished was last saved.
    pub(super) published: Option<Instant>,
}

impl Work {
    pub(super) fn waits(&mut self, why: String) {
        let slow = why == film::SLOW && !plant("films-slow-cost-nothing");
        self.waits += 1;
        self.lost += if slow { SLOW } else { 1 };
        self.waits_why.get_or_insert(why);
    }
}

/// What the drawing helper says of a picture.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Shown {
    /// Width, height and three bytes for each pixel.
    Pixels(u32, u32, Vec<u8>),
    /// There is nothing to see, and that will not change.
    Nothing(&'static str),
    /// Not now: the file is no longer the one that was read, or nothing here opens it yet.
    Changed,
}

/// The programs the stage needs. Both read what may come from strangers.
pub(super) trait Eyes {
    fn pixels(&mut self, file: File, content: Content) -> Result<Shown>;
    /// Take up a video, whose frames are then asked for: how many seconds it has, or why it
    /// must wait.
    fn film(&mut self, file: File) -> Result<std::result::Result<f64, String>>;
    /// `Changed` when nothing here decodes this video.
    fn frame(&mut self, n: u32) -> Result<Shown>;
    fn directions(&mut self, pictures: &[Passage<'_>], end: Instant) -> Asked;
    /// How many pictures the model takes at once.
    fn at_once(&self) -> usize;
}
type Asked = std::result::Result<Vec<[f32; jsr_look::DIMENSIONS]>, Failure>;

pub(super) struct Programs {
    options: LookOptions,
    helper: Vec<std::ffi::OsString>,
    bounds: jsr_scans::Bounds,
    film: Option<Drawing>,
    runner: Option<Runner>,
}

impl Programs {
    pub(super) fn new(options: &Options) -> Option<Self> {
        Some(Self {
            options: options.look.clone()?,
            helper: options.helper.clone(),
            bounds: options.bounds.scans(),
            film: None,
            runner: None,
        })
    }
}

impl Eyes for Programs {
    fn pixels(&mut self, mut file: File, content: Content) -> Result<Shown> {
        // Known from its first bytes, so that no run reads all such photos in vain.
        if jsr_scans::photo::no_reader_for(&mut file)? {
            return Ok(Shown::Changed);
        }
        let drawing = Drawing::open(
            file,
            content,
            "picture",
            &self.helper,
            self.bounds.clone(),
            jsr_look::MAX_PIXELS,
        )
        .map_err(crate::scan_error)?;
        let mut drawing = match drawing {
            Ok(drawing) => drawing.with_display_color(),
            Err(refused) => return Ok(without(&refused)),
        };
        if let Err(refused) = drawing.start(|_| {}).map_err(crate::scan_error)? {
            return Ok(without(&refused));
        }
        Ok(shown(drawing.frame(1).map_err(crate::scan_error)?))
    }

    fn film(&mut self, file: File) -> Result<std::result::Result<f64, String>> {
        let drawing = Drawing::open(
            file,
            Content::default(),
            FILM,
            &self.helper,
            self.bounds.clone(),
            jsr_look::MAX_PIXELS,
        );
        let Ok(drawing) = drawing.map_err(crate::scan_error)? else {
            return Err(damage("a video refused before it was opened"));
        };
        let mut drawing = drawing.with_display_color();
        let started = drawing.start(|_| {}).map_err(crate::scan_error)?;
        if let Some(why) = started.as_ref().err().and_then(must_wait) {
            return Ok(Err(why));
        }
        // One that cannot be opened has four frames without a picture.
        let seconds = drawing.seconds().unwrap_or(0.0);
        self.film = started.is_ok().then_some(drawing);
        Ok(Ok(seconds))
    }

    fn frame(&mut self, n: u32) -> Result<Shown> {
        let Some(film) = &mut self.film else {
            return Ok(Shown::Nothing("drawing died"));
        };
        Ok(shown(film.frame(n.into()).map_err(crate::scan_error)?))
    }

    fn at_once(&self) -> usize {
        (self.options.threads as usize).clamp(1, AT_ONCE)
    }

    fn directions(&mut self, pictures: &[Passage<'_>], end: Instant) -> Asked {
        let mut runner = match self.runner.take() {
            Some(runner) => runner,
            None => self.options.start()?,
        };
        runner.ready(end, jsr_meaning::ADMITTED_LIBRARIES)?;
        let rows = runner.ask(pictures, end)?;
        self.runner = Some(runner);
        Ok(rows)
    }
}

/// Why a video that was refused may well be opened by another run.
fn must_wait(refused: &Refused) -> Option<String> {
    match refused {
        Refused::NoReader(why) => Some(why.clone()),
        Refused::Timeout if !plant("films-slow-is-damaged") => Some(film::SLOW.into()),
        _ => None,
    }
}

fn shown(frame: DisplayFrame) -> Shown {
    match frame.page {
        Drawn::Pixels(page) => Shown::Pixels(
            page.width,
            page.height,
            frame
                .rgb
                .unwrap_or_else(|| page.gray.iter().flat_map(|&v| [v; 3]).collect()),
        ),
        Drawn::OverPixels => Shown::Nothing("over pixels"),
        Drawn::Failed(why) if why == film::NO_DECODER => Shown::Changed,
        Drawn::Failed(why) if why == film::NO_PICTURE => Shown::Nothing(NO_PICTURE),
        Drawn::Failed(_) => Shown::Nothing("failed"),
        Drawn::Died => Shown::Nothing("drawing died"),
        Drawn::Timeout => Shown::Nothing("drawing too slow"),
    }
}
const NO_PICTURE: &str = "no picture";
const ICON: &str = "narrow";

fn without(refused: &Refused) -> Shown {
    match refused {
        // A photo nothing here can open waits for the run that finds a program for it.
        Refused::Changed | Refused::NoReader(_) => Shown::Changed,
        Refused::OverFileBytes => Shown::Nothing("over file bytes"),
        Refused::Died => Shown::Nothing("drawing died"),
        Refused::Timeout => Shown::Nothing("drawing too slow"),
    }
}

impl Engine {
    /// The walk or a reading met this place.
    pub(super) fn meet_picture(&mut self, key: &[u8], place: &Place) {
        if self.slice.is_none() || self.options.look.is_none() || place.kind != "picture" {
            return;
        }
        let Some(served) = &place.served else { return };
        let Ok(content) = Content::try_from(served.fingerprint.as_slice()) else {
            return;
        };
        let here = (place.mtime, key.to_vec());
        self.pictures
            .pictures
            .entry(content)
            .and_modify(|there| {
                if there.0 < here.0 {
                    there.clone_from(&here);
                }
            })
            .or_insert(here);
    }

    /// The walk met this place.
    pub(super) fn meet_film(&mut self, key: &[u8], place: &Place) -> Result<()> {
        if self.slice.is_none() || self.options.look.is_none() {
            return Ok(());
        }
        let settled = place.kind == FILM && place.attempt == film_maker();
        if (!settled || plant("films-looked-at-again"))
            && (place.kind == FILM || place.kind == "unread-kind")
            && film::is_film(&model::path_bytes(key)?, place.size)
        {
            self.pictures.films.push((place.mtime, key.to_vec()));
        }
        if settled {
            self.meet_scenes(key, place);
        }
        Ok(())
    }

    /// Whether a picture or video this run met still waits to be looked at.
    pub(super) fn pictures_wait(&self) -> Result<bool> {
        for &content in self.pictures.pictures.keys() {
            if !self.has_look(content, 1)? {
                return Ok(true);
            }
        }
        Ok(!self.pictures.films.is_empty())
    }

    /// How many pictures and videos this run met still wait.
    pub(super) fn pictures_left(&self) -> Result<(u64, u64)> {
        let mut left = 0;
        for &content in self.pictures.pictures.keys() {
            left += u64::from(!self.has_look(content, 1)?);
        }
        Ok((left, self.pictures.films.len() as u64))
    }

    pub(super) fn has_look(&self, content: Content, page: u32) -> Result<bool> {
        let key = Look::key(content, page, jsr_look::MAKER).map_err(|e| damage(e.0))?;
        Ok(self.refs.contains_key(&key)
            || self
                .writer
                .reader()
                .get(&[b"r", key.as_slice()].concat())?
                .is_some())
    }

    /// What an earlier run made of this frame.
    fn kept_frame(&self, content: Content, n: u32) -> Result<Option<Option<String>>> {
        let key = Look::key(content, n, jsr_look::MAKER).map_err(|e| damage(e.0))?;
        if plant("films-forget-frames") {
            return Ok(None);
        }
        let Some(bytes) = self.writer.reader().record(&key)? else {
            return Ok(None);
        };
        let record = jsr_record::Record::read(&bytes, bytes.len(), Some(&key))?;
        Ok(match record.look().map_err(|e| damage(e.0))? {
            Some(Look::Values(_)) => Some(None),
            Some(Look::None(why)) => Some(Some(why.to_owned())),
            None => None,
        })
    }

    fn keep_look(
        &mut self,
        work: &mut Work,
        content: Content,
        frame: Option<u32>,
        look: Look<'_>,
    ) -> Result<()> {
        let page = frame.unwrap_or(1);
        let why = match &look {
            Look::Values(_) => None,
            Look::None(why) => Some((*why).to_owned()),
        };
        if !self.has_look(content, page)? || plant("looks-made-again") {
            let bytes = look
                .encode(content, page, jsr_look::MAKER)
                .map_err(|e| damage(e.0))?;
            let key = Look::key(content, page, jsr_look::MAKER).map_err(|e| damage(e.0))?;
            self.writer.add_record(&bytes)?;
            self.retain_record(&key, Some(bytes.len() as u64))?;
            self.staged_bytes += bytes.len();
            self.dirty = true;
        }
        work.kept += 1;
        match frame {
            None => work.settled += 1,
            Some(n) => {
                let film = work.films.iter_mut().find(|film| film.content == content);
                if let Some(slot) = film.and_then(|film| film.frames.get_mut(n as usize - 1)) {
                    *slot = Some(why);
                }
            }
        }
        Ok(())
    }

    /// Whether the slice has nothing more to do here, and how many pictures still wait.
    pub(super) fn look_at_pictures(
        &mut self,
        slice: &Slice,
        folders: &[Folder],
        source: &dyn Source,
        eyes: Option<&mut dyn Eyes>,
        out: &mut dyn Write,
    ) -> Result<bool> {
        let mut waiting: Vec<Waiting> = Vec::new();
        let met = std::mem::take(&mut self.pictures);
        for (content, (time, key)) in met.pictures {
            if !self.has_look(content, 1)? || plant("looks-made-again") {
                waiting.push((std::cmp::Reverse(time), What::Picture(content), key));
            }
        }
        for (time, key) in met.films {
            waiting.push((std::cmp::Reverse(time), What::Film, key));
        }
        // The pictures a person asks for are rather the new ones.
        if !plant("looks-in-any-order") {
            waiting.sort_unstable();
        }
        let mut left = waiting.len();
        let mut done = left == 0;
        let films = waiting.iter().filter(|one| matches!(one.1, What::Film));
        let films = films.count();
        let count = |pictures: usize, films: usize| {
            let mut meter = slice.meter.borrow_mut();
            meter.set(Class::Pictures, pictures as u64);
            meter.set(Class::Films, films as u64);
        };
        count(left - films, films);
        if let Some(eyes) = eyes
            && !done
            && !slice.light
        {
            slice.work_a_third(WorkStage::Looks);
            let work = self.look_at(slice, folders, source, eyes, waiting, out)?;
            left -= work.settled;
            // Videos nothing here can read are no work left: they would keep the run, and who
            // waits for its end, waiting for ever. The stage says why instead.
            if !plant("films-count-undecoded") {
                left -= work.waits;
            }
            done = left == 0 || work.why.is_some();
            if left == 0 {
                count(0, 0);
            }
            let why = work.why.or(work.waits_why);
            slice.tried_stage(WorkStage::Looks, work.settled, why);
            if !done {
                slice.part_over();
            }
        }
        slice.facts.borrow_mut().waiting_looks = left as u64;
        Ok(done || slice.light)
    }

    /// What came of `waiting`, and why the stage stopped if it did.
    fn look_at(
        &mut self,
        slice: &Slice,
        folders: &[Folder],
        source: &dyn Source,
        eyes: &mut dyn Eyes,
        waiting: Vec<Waiting>,
        out: &mut dyn Write,
    ) -> Result<Work> {
        let mut work = Work {
            published: Some(Instant::now()),
            ..Work::default()
        };
        let mut waiting = waiting.into_iter().peekable();
        let mut turned = false;
        let mut told = 0;
        while let Some((_, what, key)) = waiting.next() {
            let class = match what {
                What::Picture(_) => Class::Pictures,
                What::Film => Class::Films,
            };
            let least = match what {
                What::Picture(_) => LEAST,
                What::Film => LEAST_FILM,
            };
            if slice.interrupted() || slice.stage_left() < least && !plant("looks-begun-too-late") {
                break;
            }
            let path = model::path_bytes(&key)?;
            let file = folders
                .iter()
                .find(|folder| key.starts_with(&place_prefix(folder.id)))
                .and_then(|folder| source.open(folder, &path).ok());
            let more = match (what, file) {
                (What::Picture(content), Some(Input::File(file))) => {
                    let shown = eyes.pixels(file, content)?;
                    if slice.interrupted() {
                        break;
                    }
                    self.take_picture(&mut work, content, None, shown)?;
                    work.ready.len() < eyes.at_once() && waiting.peek().is_some()
                        || self.ask_model(slice, eyes, &mut work)?
                }
                (What::Film, _) if work.lost >= 2 * UNDECODED => {
                    work.waits += 1;
                    waiting.peek().is_some() || self.ask_model(slice, eyes, &mut work)?
                }
                (What::Film, Some(Input::File(file))) => {
                    match self.look_at_film(slice, eyes, &mut work, &key, file, out)? {
                        Took::Settled => work.settled += 1,
                        Took::UnderWay => {}
                        Took::Waits(why) => work.waits(why),
                        Took::Over => break,
                    }
                    waiting.peek().is_some() || self.ask_model(slice, eyes, &mut work)?
                }
                // Gone or unreadable: the next walk says what it is now.
                _ => {
                    work.settled += 1;
                    waiting.peek().is_some() || self.ask_model(slice, eyes, &mut work)?
                }
            };
            self.settle_films(&mut work)?;
            slice.did(class, work.settled - told);
            told = work.settled;
            if !more {
                break;
            }
            self.publish(&mut work, out)?;
            if work.lost >= UNDECODED && !turned {
                turned = true;
                let (mut rest, mut films): (Vec<_>, Vec<_>) =
                    waiting.partition(|(_, what, _)| matches!(what, What::Picture(_)));
                let turn = slice.number.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32;
                let turn = if plant("films-behind-undecoded") {
                    0
                } else {
                    usize::try_from(turn).unwrap_or(0) % films.len().max(1)
                };
                films.rotate_left(turn);
                rest.append(&mut films);
                waiting = rest.into_iter().peekable();
            }
        }
        // The table's upkeep was put off by the commits before this one.
        slice.work(WorkStage::Looks, 1);
        self.commit(out)?;
        Ok(work)
    }

    /// Save what is finished, now and then.
    pub(super) fn publish(&mut self, work: &mut Work, out: &mut dyn Write) -> Result<()> {
        let due = work.published.is_none_or(|last| last.elapsed() >= PUBLISH);
        if due || self.staged_bytes >= self.options.commit_bytes {
            self.commit(out)?;
            work.published = Some(Instant::now());
        }
        Ok(())
    }

    /// What was drawn goes to the model, or is settled without it.
    pub(super) fn take_picture(
        &mut self,
        work: &mut Work,
        content: Content,
        frame: Option<u32>,
        shown: Shown,
    ) -> Result<()> {
        match shown {
            Shown::Pixels(w, h, rgb) if w.min(h) >= NARROW || plant("looks-at-icons") => {
                work.ready.push(Pixels {
                    content,
                    frame,
                    size: (w, h),
                    rgb,
                });
            }
            Shown::Pixels(..) => self.keep_look(work, content, frame, Look::None(ICON))?,
            Shown::Nothing(why) => self.keep_look(work, content, frame, Look::None(why))?,
            Shown::Changed => work.settled += usize::from(frame.is_none()),
        }
        Ok(())
    }

    /// Take the frames of one video to the model. What an earlier run kept is not made again.
    fn look_at_film(
        &mut self,
        slice: &Slice,
        eyes: &mut dyn Eyes,
        work: &mut Work,
        key: &[u8],
        mut file: File,
        out: &mut dyn Write,
    ) -> Result<Took> {
        let old = self.load_place(key)?;
        let met = (old.size, old.mtime);
        let seconds = match eyes.film(file.try_clone()?)? {
            Ok(seconds) => seconds,
            Err(why) => return Ok(Took::Waits(why)),
        };
        // Before the whole file is read for its identity, which a video that must wait would
        // otherwise cost in every run.
        let mut first = Some(eyes.frame(1)?);
        if first == Some(Shown::Changed) {
            return Ok(Took::Waits(film::NO_DECODER.into()));
        }
        if slice.stage_over() {
            return Ok(Took::Over);
        }
        // The copy the programs had shares its position.
        file.rewind()?;
        let ms = self.options.bounds.ms.max(old.size / SLOW_DISK);
        let left = u64::try_from(slice.left().as_millis()).unwrap_or(u64::MAX);
        let (file, content) = match fingerprint_file(file, old.size, ms.min(left)) {
            Ok(read) => read,
            Err(_) if slice.interrupted() => return Ok(Took::Over),
            Err(error) => return Ok(Took::Waits(format!("a video was not read: {error}"))),
        };
        let input = Input::File(file);
        if !unchanged(&input, met)? {
            return Ok(Took::Settled);
        }
        // The same video under another name.
        if let Some((record, answer)) =
            self.reuse(&content, &film_maker(), Reuse::Reading { relist: false })?
        {
            self.serve_own(OWN, key, &old, &input, content, &answer, record, None)?;
            return Ok(Took::Settled);
        }
        if work.films.iter().any(|film| film.content == content) {
            return Ok(Took::UnderWay);
        }
        let mut frames = [const { None }; FRAMES as usize];
        for (n, frame) in (1..).zip(&mut frames) {
            *frame = self.kept_frame(content, n)?;
        }
        let wanted: Vec<u32> = (1..=FRAMES)
            .filter(|n| frames[*n as usize - 1].is_none())
            .collect();
        work.films.push(Filming {
            key: key.to_vec(),
            old,
            input,
            content,
            seconds,
            frames,
        });
        for n in wanted {
            let shown = match first.take_if(|_| n == 1) {
                Some(shown) => shown,
                None if slice.stage_over() => return Ok(Took::Over),
                None => eyes.frame(n)?,
            };
            if shown == Shown::Changed {
                // Its program went away meanwhile.
                work.films.pop();
                return Ok(Took::Waits(film::NO_DECODER.into()));
            }
            // Written to meanwhile: this frame is not of the content that was read.
            let same = work.films.last().map(|film| unchanged(&film.input, met));
            if !same.transpose()?.unwrap_or(false) && !plant("films-keep-changed-frames") {
                work.films.pop();
                return Ok(Took::Settled);
            }
            self.take_picture(work, content, Some(n), shown)?;
            if work.ready.len() >= eyes.at_once() {
                if !self.ask_model(slice, eyes, work)? {
                    return Ok(Took::Over);
                }
                if !plant("films-published-whole") {
                    self.publish(work, out)?;
                }
            }
        }
        // The next film can be long; these frames are kept before it.
        if !self.ask_model(slice, eyes, work)? {
            return Ok(Took::Over);
        }
        Ok(Took::UnderWay)
    }

    /// Videos all of whose frames are settled become places of their own kind.
    fn settle_films(&mut self, work: &mut Work) -> Result<()> {
        let (done, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut work.films)
            .into_iter()
            .partition(|film| film.frames.iter().all(Option::is_some));
        work.films = rest;
        for film in done {
            let whys: Vec<&str> = film
                .frames
                .iter()
                .flatten()
                .flatten()
                .map(|why| &**why)
                .collect();
            let mut answer = Answer::failed("no-text");
            if whys.len() < film.frames.len() {
                let seconds = format!("seconds {:.3}", film.seconds);
                answer
                    .parts
                    .insert(0, ("field-video".into(), seconds.into_bytes()));
            } else if !whys.iter().all(|why| [ICON, NO_PICTURE].contains(why)) {
                answer = Answer::failed("failed no frame of this video can be read");
            }
            self.settle_own(
                OWN,
                &film.key,
                &film.old,
                &film.input,
                film.content,
                &answer,
            )?;
            work.settled += 1;
        }
        Ok(())
    }

    /// Ask for the pictures at hand, one by one once the program failed on them together.
    /// False when the stage is over.
    pub(super) fn ask_model(
        &mut self,
        slice: &Slice,
        eyes: &mut dyn Eyes,
        work: &mut Work,
    ) -> Result<bool> {
        // Each with whether the program failed on it before.
        let mut parts: VecDeque<(Vec<Pixels>, bool)> = VecDeque::new();
        let ready = std::mem::take(&mut work.ready);
        if !ready.is_empty() {
            parts.push_back((ready, false));
        }
        while let Some((part, again)) = parts.pop_front() {
            let passages: Vec<_> = part
                .iter()
                .map(|p| Passage::Picture(p.size.0, p.size.1, &p.rgb))
                .collect();
            let bound = Duration::from_secs(jsr_look::ANSWER_SECONDS).min(slice.left());
            match eyes.directions(&passages, Instant::now() + bound) {
                Ok(rows) => {
                    for (picture, direction) in part.iter().zip(rows) {
                        let small = jsr_look::small(&direction)
                            .ok_or_else(|| damage("a picture without a direction"))?;
                        let look = Look::Values(&small);
                        self.keep_look(work, picture.content, picture.frame, look)?;
                    }
                    let failed = std::mem::take(&mut work.failed).into_iter();
                    parts.extend(failed.map(|picture| (vec![picture], true)));
                    work.why = None;
                    slice.went_well();
                }
                Err(_) if slice.interrupted() => return Ok(false),
                Err(failure) if part.len() > 1 && !matches!(failure, Failure::NotStarted(_)) => {
                    parts.extend(part.into_iter().map(|picture| (vec![picture], false)));
                }
                Err(failure)
                    if (again || plant("looks-blame-at-once"))
                        && !matches!(failure, Failure::NotStarted(_)) =>
                {
                    for picture in part {
                        let look = Look::None("model failed");
                        self.keep_look(work, picture.content, picture.frame, look)?;
                    }
                }
                Err(failure) => {
                    let started = !matches!(failure, Failure::NotStarted(_));
                    work.why = Some(failure.to_string());
                    work.failed.extend(part);
                    // The frames of one video count once.
                    let failed: BTreeSet<_> = work.failed.iter().map(|p| p.content).collect();
                    if !started || failed.len() >= FAILURES {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
#[path = "looks_tests.rs"]
mod tests;
