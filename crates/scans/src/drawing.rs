//! Checked byte snapshots and bounded, restartable page drawing. No decoder runs here.
#[cfg(test)]
use crate::Error;
use crate::{
    Bounds, Result, damage,
    film::{self, Film},
    photo::{self, Unread},
    trouble, usage,
};
use sha2::{Digest, Sha256};
#[cfg(test)]
use std::process::Stdio;
use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, Read, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const DEFAULT_MAX_PIXELS: u64 = 50_000_000;
/// The least time a HEIC photo gets. One of 45 megapixels took 3 to 5 seconds.
const PHOTO_TIME: Duration = Duration::from_secs(12);
/// Wire text (a failure reason or page notes) is independently bounded.
pub const MAX_TEXT: usize = 4096;

#[derive(Debug, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub gray: Vec<u8>,
    pub notes: String,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Page {
    Pixels(Pixels),
    OverPixels,
    Failed(String),
    Died,
    Timeout,
}
/// A single response from the guarded helper. RGB is only requested for display;
/// grey stays available for an exact match to previously recognized page pixels.
#[derive(Debug, PartialEq, Eq)]
pub struct DisplayFrame {
    pub page: Page,
    pub rgb: Option<Vec<u8>>,
}
impl From<Page> for DisplayFrame {
    fn from(page: Page) -> Self {
        Self { page, rgb: None }
    }
}

/// What a view of all pages asks for: `u8` request, `u32` page from 1, `u32` width in pixels.
pub const ASK_SIZES: u8 = 1;
pub const ASK_DRAW: u8 = 2;
pub const ASK_WORDS: u8 = 3;
/// Most pages a view lists, and the longest description of one answer in bytes.
/// Files shown as blocks of text, never as pages: how `jsr helper draw` is told to read them.
pub const TEXTS: [&str; 10] = [
    "web", "note", "plain", "code", "table", "word", GATHERED, LAID[0], LAID[1], LAID[2],
];
/// Of these the ones whose saved text shows where they can't be laid out.
pub const LAID: [&str; 3] = ["calendar", "contact", "notebook"];
/// The files inside one archive, from its saved text: JSON of `Gathered`.
pub const GATHERED: &str = "gathered";
/// How each is shown, its text, its marks and what of it is hidden; as "name", what it is called.
pub type Gathered = Vec<(String, String, String, Vec<(usize, usize)>)>;
pub const ASK_FORM: u8 = 4;
/// Slides as they look: a slide is asked for like a page and comes as a description; the
/// pictures it names are asked for by their number.
pub const SLIDES: &str = "slides";
/// A workbook as it looks: its sheets with `ASK_SIZES`, its cells in parts with `ASK_FORM`.
pub const SHEETS: &str = "sheets";
/// A list of values between commas or other signs, handed over like a workbook.
pub const LIST: &str = "list";
/// A Word file as it looks on paper: its text comes in pieces, and its sheets are laid out where
/// the fonts are.
pub const PAPER: &str = "paper";
/// All kinds shown from a description.
pub const DESCRIBED: [&str; 4] = [SLIDES, SHEETS, LIST, PAPER];
pub const ASK_PICTURE: u8 = 5;
pub const MAX_VIEW_PAGES: usize = 20_000;
const MAX_VIEW_NOTES: u64 = 16 * 1024 * 1024;

/// One answer to a view: the picture where one was asked for, and what the helper says about
/// it as JSON. That text comes from a document reader: the caller checks its form.
#[derive(Debug, PartialEq, Eq)]
pub enum Viewed {
    Answer {
        width: u32,
        height: u32,
        rgb: Vec<u8>,
        notes: String,
    },
    OverPixels,
    Failed(String),
    Died,
    Timeout,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    Changed,
    OverFileBytes,
    Died,
    Timeout,
    /// A HEIC photo or a video on a system without a program that reads them.
    NoReader(String),
}

/// Holds at most file-bytes of source, shared with the pipe worker, plus one page answer.
/// A fresh helper after a death uses this same snapshot, never a second read of the path.
pub struct Drawing {
    bytes: Arc<Vec<u8>>,
    fingerprint: [u8; 32],
    kind: String,
    pub(crate) attachments: Option<[u8; 32]>,
    display_color: bool,
    whole_view: bool,
    book: Option<(u32, u32)>,
    command: Vec<OsString>,
    bounds: Bounds,
    max_pixels: u64,
    session: Option<Session>,
    stop: Option<Arc<AtomicBool>>,
    photo: Photo,
    /// A video stays where it is (`film`).
    source: Option<File>,
    film: Option<Film>,
}
/// Whether the source is a HEIC photo, which the system's own program reads first (`photo`).
enum Photo {
    No,
    Asked,
    /// `bytes` and `fingerprint` are the plain picture's now; the notes name the file.
    Read(String),
    /// The program refused it, or a video, for good.
    Refused(String),
}
impl Drawing {
    /// A `video` has up to `film::MOST_FRAMES` pages. It is neither read here nor compared with its
    /// fingerprint, which would take all of its bytes: the caller answers for its size and time.
    pub fn open(
        mut file: File,
        fingerprint: [u8; 32],
        kind: &str,
        command: &[OsString],
        bounds: Bounds,
        max_pixels: u64,
    ) -> Result<std::result::Result<Self, Refused>> {
        if kind == film::KIND {
            let mut drawing =
                Self::holding(Vec::new(), fingerprint, kind, command, bounds, max_pixels)?;
            drawing.source = Some(file);
            return Ok(Ok(drawing));
        }
        let limit =
            usize::try_from(bounds.file_bytes).map_err(|_| usage("file bound too large"))?;
        // Reserve from the bounded metadata hint; grow fallibly if the file grows meanwhile.
        let hint = file.metadata()?.len().min(bounds.file_bytes);
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(hint as usize)
            .map_err(|_| trouble("cannot hold drawing input"))?;
        let mut chunk = [0; 65536];
        loop {
            let n = file.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            if n > limit.saturating_sub(bytes.len()) {
                return Ok(Err(Refused::OverFileBytes));
            }
            bytes
                .try_reserve_exact(n)
                .map_err(|_| trouble("cannot hold drawing input"))?;
            bytes.extend_from_slice(&chunk[..n]);
        }
        Self::holding(bytes, fingerprint, kind, command, bounds, max_pixels).map(Ok)
    }
    /// The files inside an archive, as JSON of `Gathered`: a view of texts, one after the other.
    pub fn gathered(bytes: Vec<u8>, command: &[OsString], bounds: Bounds) -> Result<Self> {
        let pixels = bounds.pixels;
        let fingerprint = Sha256::digest(&bytes).into();
        let own = Self::holding(bytes, fingerprint, GATHERED, command, bounds, pixels)?;
        Ok(own.with_whole_view())
    }
    fn holding(
        bytes: Vec<u8>,
        fingerprint: [u8; 32],
        kind: &str,
        command: &[OsString],
        bounds: Bounds,
        max_pixels: u64,
    ) -> Result<Self> {
        if !["pdf", "picture", "odt", "pptx"].contains(&kind)
            && !DESCRIBED.contains(&kind)
            && !crate::container(kind)
            && !TEXTS.contains(&kind)
            && kind != film::KIND
        {
            return Err(usage("unsupported drawing kind"));
        }
        let photo = if kind == "picture" && jsr_pictures::is_heif(&bytes) {
            Photo::Asked
        } else {
            Photo::No
        };
        Ok(Self {
            bytes: Arc::new(bytes),
            fingerprint,
            kind: kind.into(),
            attachments: None,
            display_color: false,
            whole_view: false,
            book: None,
            command: command.into(),
            bounds,
            max_pixels,
            session: None,
            stop: None,
            photo,
            source: None,
            film: None,
        })
    }
    /// Optional display-only transport. Without this explicit choice the
    /// command, wire format and single-channel recognition pixels are unchanged.
    pub fn with_display_color(mut self) -> Self {
        self.display_color = true;
        self
    }
    /// How long the helper may take for one thing. One that runs with less ends, since it keeps
    /// to its own limit, and the next `start` begins another.
    pub fn allow(&mut self, ms: u64) {
        if ms > self.bounds.ms && !crate::plant("running-helper-keeps-its-limit") {
            self.session = None;
        }
        self.bounds.ms = ms;
    }
    /// All pages of one PDF from one helper, for as long as it is kept (`view`, not `frame`).
    pub fn with_whole_view(mut self) -> Self {
        self.whole_view = ["pdf", "picture"].contains(&self.kind.as_str())
            || DESCRIBED.contains(&self.kind.as_str())
            || TEXTS.contains(&self.kind.as_str())
            || crate::container(&self.kind);
        self
    }
    /// Of a mail or an archive one PDF in it, as if it were the file: the mail that is shown of a
    /// mailbox (else 0), and its place among the PDFs that are named with the pictures.
    pub fn with_book(mut self, mail: u32, number: u32) -> Self {
        self.book = (self.whole_view && crate::container(&self.kind)).then_some((mail, number));
        self
    }
    /// Once `stop` is set the waits end like a time-out, which ends the process too.
    pub(crate) fn until(mut self, stop: &Arc<AtomicBool>) -> Self {
        self.stop = Some(Arc::clone(stop));
        self
    }
    /// End the process. `start` begins a new one.
    pub(crate) fn close(&mut self) {
        self.session = None;
    }
    /// Announce each helper synchronously, before anything is sent to it. Setup failures are
    /// separate from page failures: an unconfirmed source must never yield a page.
    pub fn start(
        &mut self,
        mut started: impl FnMut(u32),
    ) -> Result<std::result::Result<(), Refused>> {
        if crate::container(&self.kind) && self.attachments.is_none() && !self.whole_view {
            return Err(usage("attachment list required"));
        }
        if self.session.is_some() {
            return Ok(Ok(()));
        }
        if self.source.is_some() || self.film.is_some() {
            return Ok(self.open_film());
        }
        if let Err(refused) = self.read_photo() {
            return Ok(Err(refused));
        }
        if matches!(self.photo, Photo::Refused(_)) {
            return Ok(Ok(()));
        }
        let (program, args) = self
            .command
            .split_first()
            .ok_or_else(|| usage("no drawing helper"))?;
        let child = jsr_sys::spawn_reader(
            jsr_sys::document_helper_command(program, args)
                .arg("draw")
                .arg(&self.kind)
                .args(self.display_color.then_some("display-rgb"))
                .args(self.whole_view.then_some("display-view"))
                .args(self.book.map(|(mail, n)| format!("book={mail}-{n}")))
                .args(self.bounds.arguments())
                .arg(format!("max-pixels={}", self.max_pixels)),
            None,
        )?;
        // Own the child immediately: every return path kills and reaps it.
        let (tx, requests) = mpsc::channel();
        let (answers, rx) = mpsc::sync_channel(1);
        let mut session = Session {
            child,
            tx,
            rx,
            worker: None,
        };
        started(session.child.id());
        let mut input = session
            .child
            .stdin
            .take()
            .ok_or_else(|| trouble("drawing stdin missing"))?;
        let mut output = session
            .child
            .stdout
            .take()
            .ok_or_else(|| trouble("drawing stdout missing"))?;
        let bytes = Arc::clone(&self.bytes);
        let fingerprint = self.fingerprint;
        let max_pixels = self.max_pixels;
        let display_color = self.display_color;
        let attachments = self.attachments;
        session.worker = Some(thread::spawn(move || {
            let setup = (|| -> io::Result<bool> {
                let sent = (|| -> io::Result<bool> {
                    input.write_all(&(bytes.len() as u64).to_le_bytes())?;
                    let mut hash = Sha256::new();
                    for chunk in bytes.chunks(65536) {
                        input.write_all(chunk)?;
                        hash.update(chunk);
                    }
                    let matches = <[u8; 32]>::from(hash.finalize()) == fingerprint
                        || crate::plant("draw-fingerprint-unchecked");
                    input.write_all(&[u8::from(matches)])?;
                    if matches && let Some(hash) = attachments {
                        input.write_all(&hash)?;
                    }
                    input.flush()?;
                    Ok(matches)
                })();
                if matches!(sent, Ok(false)) {
                    return Ok(false);
                }
                // Refusal can close stdin before a whole image fits in the pipe. A short
                // typed reason is still available on stdout, independent of input size.
                let mut ack = [0];
                output.read_exact(&mut ack)?;
                if &ack == b"P" {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        read_text(&mut output)?,
                    ));
                }
                sent?;
                if &ack != b"R" {
                    return Err(invalid("drawing confirmation"));
                }
                Ok(true)
            })();
            let ready = matches!(setup, Ok(true));
            if answers.send(Reply::Ready(setup)).is_err() || !ready {
                return;
            }
            while let Ok(ask) = requests.recv() {
                let number = match ask {
                    Ask::Page(number) => number,
                    Ask::View(ask) => {
                        let result = (|| {
                            input.write_all(&ask)?;
                            input.flush()?;
                            read_view(&mut output, max_pixels)
                        })();
                        let failed = result.is_err();
                        if answers.send(Reply::View(result)).is_err() || failed {
                            break;
                        }
                        continue;
                    }
                };
                let result = (|| {
                    input.write_all(&u64::to_le_bytes(number))?;
                    input.flush()?;
                    if display_color {
                        read_frame(&mut output, max_pixels, true)
                    } else {
                        read_page(&mut output, max_pixels).map(DisplayFrame::from)
                    }
                })();
                let failed = result.is_err();
                if answers.send(Reply::Page(result)).is_err() || failed {
                    break;
                }
            }
        }));
        let ready = session.ready(self.bounds.ms, self.stop.as_deref())?;
        if ready.is_ok() {
            self.session = Some(session);
        }
        Ok(ready)
    }
    /// Have the system's program read a HEIC photo, once and only from the confirmed bytes.
    fn read_photo(&mut self) -> std::result::Result<(), Refused> {
        if !matches!(self.photo, Photo::Asked) {
            return Ok(());
        }
        if <[u8; 32]>::from(Sha256::digest(&*self.bytes)) != self.fingerprint {
            return Err(Refused::Changed);
        }
        let stopped = |_| self.stop.as_ref().is_some_and(|stop| stop.load(Relaxed));
        let read = photo::read(
            &self.bytes,
            // The view of a whole file shows colours too.
            !self.display_color && (!self.whole_view || crate::plant("whole-photo-view-grey")),
            self.max_pixels,
            self.bounds.file_bytes,
            Duration::from_millis(self.bounds.ms).max(PHOTO_TIME),
            &stopped,
        );
        self.photo = match read {
            Ok(picture) => {
                let notes = photo::notes(&self.fingerprint);
                self.fingerprint = Sha256::digest(&picture).into();
                self.bytes = Arc::new(picture);
                Photo::Read(notes)
            }
            Err(Unread::Refused(reason)) => Photo::Refused(reason),
            Err(Unread::NoReader(why)) => return Err(Refused::NoReader(why)),
            Err(Unread::Died) => return Err(Refused::Died),
            Err(Unread::Timeout) => return Err(Refused::Timeout),
        };
        Ok(())
    }
    /// Have the system's program open the video, once.
    fn open_film(&mut self) -> std::result::Result<(), Refused> {
        let Some(file) = &self.source else {
            return Ok(());
        };
        let reader = self.command.first().map_or(OsStr::new(""), |own| own);
        let opened = Film::open(file, reader, &|_| self.stopped());
        match opened {
            Ok(film) => self.film = Some(film),
            Err(Unread::Refused(reason)) => self.photo = Photo::Refused(reason),
            Err(Unread::NoReader(why)) if why != film::NO_DECODER => {
                return Err(Refused::NoReader(format!("{}: {why}", film::NO_DECODER)));
            }
            Err(Unread::NoReader(why)) => return Err(Refused::NoReader(why)),
            Err(Unread::Died) => return Err(Refused::Died),
            Err(Unread::Timeout) => return Err(Refused::Timeout),
        }
        self.source = None;
        Ok(())
    }
    fn stopped(&self) -> bool {
        self.stop.as_ref().is_some_and(|stop| stop.load(Relaxed))
    }
    /// How long the started video is. None for anything else and one that cannot be read.
    pub fn seconds(&self) -> Option<f64> {
        self.film.as_ref().map(|film| film.seconds)
    }
    /// One frame of the video, drawn like the picture file the system's program makes of it.
    fn film_frame(&self, film: &Film, number: u64) -> Result<DisplayFrame> {
        let n = u32::try_from(number)
            .ok()
            .filter(|n| (1..=film::MOST_FRAMES).contains(n))
            .ok_or_else(|| usage("a video has no such frame"))?;
        let time = Duration::from_millis(self.bounds.ms);
        let most = self.bounds.file_bytes;
        let picture = match film.picture(n, self.max_pixels, most, time, &|_| self.stopped()) {
            Ok(picture) => picture,
            Err(Unread::Refused(why)) => return Ok(Page::Failed(why).into()),
            Err(Unread::NoReader(_)) => return Ok(Page::Failed(film::NO_DECODER.into()).into()),
            Err(Unread::Died) => return Ok(Page::Died.into()),
            Err(Unread::Timeout) => return Ok(Page::Timeout.into()),
        };
        let mut drawing = Self {
            fingerprint: Sha256::digest(&picture).into(),
            bytes: Arc::new(picture),
            kind: "picture".into(),
            attachments: None,
            display_color: self.display_color,
            whole_view: false,
            book: None,
            command: self.command.clone(),
            bounds: self.bounds.clone(),
            max_pixels: self.max_pixels,
            session: None,
            stop: self.stop.clone(),
            photo: Photo::No,
            source: None,
            film: None,
        };
        match drawing.start(|_| {})? {
            Ok(()) => drawing.drawn_frame(1),
            Err(Refused::Timeout) => Ok(Page::Timeout.into()),
            Err(_) => Ok(Page::Died.into()),
        }
    }
    /// Call start before each page: after a death/time-out this starts a replacement helper.
    pub fn page(&mut self, number: u64) -> Result<Page> {
        self.frame(number).map(|f| f.page)
    }
    /// Read one indivisible page/colour pair for a display caller. A helper
    /// that only knows grey still gives a truthful grey result.
    pub fn frame(&mut self, number: u64) -> Result<DisplayFrame> {
        if let Photo::Refused(reason) = &self.photo {
            return Ok(Page::Failed(reason.clone()).into());
        }
        if let Some(film) = &self.film {
            return self.film_frame(film, number);
        }
        let mut frame = self.drawn_frame(number)?;
        if let (Photo::Read(notes), Page::Pixels(pixels)) = (&self.photo, &mut frame.page) {
            pixels.notes.clone_from(notes);
        }
        Ok(frame)
    }
    fn drawn_frame(&mut self, number: u64) -> Result<DisplayFrame> {
        let Some(session) = self.session.as_mut() else {
            if crate::plant("draw-missing-session-died") {
                return Ok(Page::Died.into());
            }
            return Err(usage(
                "drawing page requested without a live session; call start first",
            ));
        };
        let result = (|| {
            let result = if session.tx.send(Ask::Page(number)).is_err() {
                Page::Died.into()
            } else {
                match session.reply(self.bounds.ms, self.stop.as_deref()) {
                    Ok(Reply::Page(Ok(page))) => page,
                    Ok(Reply::Ready(_)) => {
                        if crate::plant("draw-ready-during-page-died") {
                            return Ok(Page::Died.into());
                        }
                        return Err(damage("drawing received ready reply during page"));
                    }
                    Ok(Reply::Page(Err(e))) if e.kind() == io::ErrorKind::OutOfMemory => {
                        return Err(e.into());
                    }
                    Ok(Reply::Page(Err(_))) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                        Page::Died.into()
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => Page::Timeout.into(),
                    Ok(Reply::View(_)) => return Err(damage("drawing received a view's reply")),
                }
            };
            if result.page == Page::Died && session.expired()? {
                Ok(Page::Timeout.into())
            } else {
                Ok(result)
            }
        })();
        if matches!(
            result,
            Ok(DisplayFrame {
                page: Page::Died | Page::Timeout,
                ..
            }) | Err(_)
        ) {
            self.session.take();
        }
        result
    }
    /// One thing for a view that shows all pages. A helper that died or ran out of time is
    /// gone afterwards; `start` begins a new one, and the caller decides how often.
    pub fn view(&mut self, ask: u8, page: u32, width: u32) -> Result<Viewed> {
        if let Photo::Refused(reason) = &self.photo
            && !crate::plant("refused-photo-view-is-a-fault")
        {
            return Ok(Viewed::Failed(reason.clone()));
        }
        let Some(session) = self.session.as_mut().filter(|_| self.whole_view) else {
            return Err(usage(
                "view requested without a live session; call start first",
            ));
        };
        let mut request = [ask; 9];
        request[1..5].copy_from_slice(&page.to_le_bytes());
        request[5..].copy_from_slice(&width.to_le_bytes());
        let answer = if session.tx.send(Ask::View(request)).is_err() {
            Viewed::Died
        } else {
            match session.reply(self.bounds.ms, self.stop.as_deref()) {
                Ok(Reply::View(Ok(answer))) => answer,
                Err(mpsc::RecvTimeoutError::Timeout) => Viewed::Timeout,
                _ => Viewed::Died,
            }
        };
        let answer = if answer == Viewed::Died && session.expired()? {
            Viewed::Timeout
        } else {
            answer
        };
        if matches!(answer, Viewed::Died | Viewed::Timeout) {
            self.session = None;
        }
        Ok(answer)
    }
}

enum Ask {
    Page(u64),
    View([u8; 9]),
}
enum Reply {
    Ready(io::Result<bool>),
    Page(io::Result<DisplayFrame>),
    View(io::Result<Viewed>),
}
struct Session {
    child: jsr_sys::ReaderChild,
    tx: mpsc::Sender<Ask>,
    rx: mpsc::Receiver<Reply>,
    worker: Option<JoinHandle<()>>,
}
impl Session {
    fn reply(
        &self,
        ms: u64,
        stop: Option<&AtomicBool>,
    ) -> std::result::Result<Reply, mpsc::RecvTimeoutError> {
        let limit = Duration::from_millis(ms);
        let Some(stop) = stop.filter(|_| !crate::plant("draw-ignores-a-stop")) else {
            return self.rx.recv_timeout(limit);
        };
        let start = Instant::now();
        loop {
            let left = limit.saturating_sub(start.elapsed());
            match self.rx.recv_timeout(left.min(Duration::from_millis(50))) {
                Err(mpsc::RecvTimeoutError::Timeout)
                    if !stop.load(Relaxed) && start.elapsed() < limit => {}
                reply => return reply,
            }
        }
    }
    fn ready(
        &mut self,
        ms: u64,
        stop: Option<&AtomicBool>,
    ) -> Result<std::result::Result<(), Refused>> {
        match self.reply(ms, stop) {
            Ok(Reply::Ready(Ok(true))) => Ok(Ok(())),
            Ok(Reply::Ready(Ok(false))) => Ok(Err(Refused::Changed)),
            Ok(Reply::Page(_) | Reply::View(_)) => {
                if crate::plant("draw-page-during-setup-died") {
                    return Ok(Err(Refused::Died));
                }
                Err(damage("drawing received page reply during setup"))
            }
            // The decoder never opened this original. Do not book a bad page or use up
            // retries meant for a genuinely unreadable file when the OS guard is missing.
            Ok(Reply::Ready(Err(e))) if e.kind() == io::ErrorKind::PermissionDenied => {
                Err(e.into())
            }
            Ok(Reply::Ready(Err(_))) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                Ok(Err(if self.expired()? {
                    Refused::Timeout
                } else {
                    Refused::Died
                }))
            }
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(Err(Refused::Timeout)),
        }
    }
    fn expired(&mut self) -> Result<bool> {
        let status = self.child.try_wait().map_err(|e| {
            io::Error::new(e.kind(), format!("cannot check drawing helper status: {e}"))
        })?;
        #[cfg(windows)]
        if let Some(why) = status.and_then(jsr_sys::reader_loader_failure) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, why).into());
        }
        Ok(status.is_some_and(|status| status.code() == Some(124)))
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // Disconnect requests before joining a worker waiting for the next page.
        let (unused, _) = mpsc::channel();
        self.tx = unused;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}
pub fn read_u64(input: &mut impl Read) -> io::Result<u64> {
    let mut bytes = [0; 8];
    input.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}
fn read_u32(input: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}
pub fn write_text(output: &mut impl Write, text: &str) -> io::Result<()> {
    if text.len() > MAX_TEXT {
        return Err(invalid("drawing text bound"));
    }
    output.write_all(&(text.len() as u16).to_le_bytes())?;
    output.write_all(text.as_bytes())
}
fn read_text(input: &mut impl Read) -> io::Result<String> {
    let mut len = [0; 2];
    input.read_exact(&mut len)?;
    let len = usize::from(u16::from_le_bytes(len));
    if len > MAX_TEXT {
        return Err(invalid("drawing text bound"));
    }
    let mut bytes = vec![0; len];
    input.read_exact(&mut bytes)?;
    let text = String::from_utf8(bytes).map_err(|_| invalid("drawing text UTF-8"))?;
    if text.chars().any(char::is_control) {
        return Err(invalid("drawing text control character"));
    }
    Ok(text)
}
fn read_view(input: &mut impl Read, max_pixels: u64) -> io::Result<Viewed> {
    let mut status = [0];
    input.read_exact(&mut status)?;
    match status[0] {
        0 => {
            let (width, height) = (read_u32(input)?, read_u32(input)?);
            let area = u64::from(width) * u64::from(height);
            if area > max_pixels {
                return Err(invalid("view pixel bound"));
            }
            let rgb = read_bytes(input, area * 3)?;
            let len = read_u64(input)?;
            if len > MAX_VIEW_NOTES {
                return Err(invalid("view description bound"));
            }
            let notes = String::from_utf8(read_bytes(input, len)?)
                .map_err(|_| invalid("view description UTF-8"))?;
            Ok(Viewed::Answer {
                width,
                height,
                rgb,
                notes,
            })
        }
        1 => Ok(Viewed::OverPixels),
        2 => Ok(Viewed::Failed(read_text(input)?)),
        _ => Err(invalid("view status")),
    }
}
fn read_bytes(input: &mut impl Read, len: u64) -> io::Result<Vec<u8>> {
    let len = usize::try_from(len).map_err(|_| invalid("view size"))?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))?;
    bytes.resize(len, 0);
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}
fn read_page(input: &mut impl Read, max_pixels: u64) -> io::Result<Page> {
    read_frame(input, max_pixels, false).map(|f| f.page)
}
fn read_frame(
    input: &mut impl Read,
    max_pixels: u64,
    display_color: bool,
) -> io::Result<DisplayFrame> {
    let mut status = [0];
    input.read_exact(&mut status)?;
    match status[0] {
        code @ (0 | 3) if code == 0 || display_color => {
            let width = read_u32(input)?;
            let height = read_u32(input)?;
            let area = u64::from(width) * u64::from(height);
            if width == 0
                || height == 0
                || (area > max_pixels && !crate::plant("draw-answer-unbounded"))
            {
                return Err(invalid("drawing pixel bound"));
            }
            let notes = read_text(input)?;
            let channels = if code != 0 { 3 } else { 1 };
            let size = area
                .checked_mul(channels)
                .ok_or_else(|| invalid("drawing pixel size"))?;
            if read_u64(input)? != size {
                return Err(invalid("drawing payload length"));
            }
            let len = usize::try_from(size).map_err(|_| invalid("drawing pixel size"))?;
            let allocate =
                || io::Error::new(io::ErrorKind::OutOfMemory, "cannot allocate drawing answer");
            let mut raw = Vec::new();
            raw.try_reserve_exact(len).map_err(|_| allocate())?;
            raw.resize(len, 0);
            input.read_exact(&mut raw)?;
            let (gray, rgb) = if code != 0 {
                let mut gray = Vec::new();
                gray.try_reserve_exact(len / 3).map_err(|_| allocate())?;
                for &[r, g, b] in raw.as_chunks::<3>().0 {
                    gray.push(
                        ((u32::from(r) * 19595
                            + u32::from(g) * 38470
                            + u32::from(b) * 7471
                            + 32768)
                            >> 16) as u8,
                    );
                }
                (gray, Some(raw))
            } else {
                (raw, None)
            };
            Ok(DisplayFrame {
                page: Page::Pixels(Pixels {
                    width,
                    height,
                    gray,
                    notes,
                }),
                rgb,
            })
        }
        1 => Ok(Page::OverPixels.into()),
        2 => {
            let reason = read_text(input)?;
            if reason.trim().is_empty() {
                return Err(invalid("drawing failure has no reason"));
            }
            Ok(Page::Failed(reason).into())
        }
        _ => Err(invalid("drawing status")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn drawing() -> Drawing {
        Drawing {
            bytes: Arc::new(Vec::new()),
            fingerprint: [0; 32],
            kind: "picture".into(),
            attachments: None,
            display_color: false,
            whole_view: false,
            book: None,
            command: Vec::new(),
            bounds: Bounds {
                file_bytes: 104_857_600,
                chars: 10_485_760,
                memory_bytes: 536_870_912,
                ms: 60_000,
                pixels: 50_000_000,
            },
            max_pixels: 1,
            session: None,
            stop: None,
            photo: Photo::No,
            source: None,
            film: None,
        }
    }
    // Queue internal replies directly: the pipe worker cannot produce these out of order.
    fn session(reply: Reply) -> Result<(Session, mpsc::Receiver<Ask>)> {
        let child = std::process::Command::new(std::env::current_exe()?)
            .arg("--list")
            .stdout(Stdio::null())
            .spawn()?;
        let (tx, requests) = mpsc::channel();
        let (answers, rx) = mpsc::sync_channel(1);
        answers
            .send(reply)
            .map_err(|_| damage("test reply disconnected"))?;
        #[cfg(windows)]
        let child = jsr_sys::ReaderChild::from(child);
        Ok((
            Session {
                child,
                tx,
                rx,
                worker: None,
            },
            requests,
        ))
    }
    #[test]
    fn drawing_page_without_start_names_the_missing_session() {
        let mut drawing = drawing();
        let answer = format!("{:?}", drawing.page(1));
        assert!(answer.starts_with("Err("), "{answer}");
        assert!(
            answer.contains("drawing page requested without a live session"),
            "{answer}"
        );
    }
    #[test]
    fn drawing_page_reply_during_setup_names_the_wrong_state() -> Result<()> {
        for reply in [
            Reply::Page(Ok(Page::OverPixels.into())),
            Reply::Page(Err(invalid("test"))),
        ] {
            let (mut session, _requests) = session(reply)?;
            let error = session
                .ready(1000, None)
                .err()
                .ok_or_else(|| damage("setup accepted page reply"))?;
            assert!(
                matches!(error, Error::Damaged(m) if m == "drawing received page reply during setup")
            );
        }
        Ok(())
    }
    /// A helper ends itself at the limit it was begun with.
    #[test]
    fn a_helper_that_runs_with_less_time_is_begun_again() -> Result<()> {
        let mut drawing = drawing();
        for (ms, stays) in [(60_000, true), (240_000, false)] {
            let (session, _requests) = session(Reply::Ready(Ok(true)))?;
            drawing.session = Some(session);
            drawing.allow(ms);
            assert_eq!(drawing.session.is_some(), stays, "{ms}");
        }
        Ok(())
    }
    #[test]
    fn drawing_ready_reply_during_page_names_the_wrong_state() -> Result<()> {
        for ready in [Ok(true), Ok(false), Err(invalid("test"))] {
            let (session, _requests) = session(Reply::Ready(ready))?;
            let mut drawing = drawing();
            drawing.session = Some(session);
            let error = drawing
                .page(1)
                .err()
                .ok_or_else(|| damage("page accepted ready reply"))?;
            assert!(
                matches!(error, Error::Damaged(m) if m == "drawing received ready reply during page")
            );
            assert!(drawing.session.is_none());
            assert!(drawing.page(2).is_err());
        }
        Ok(())
    }
    #[test]
    fn only_a_display_caller_gets_the_three_original_channels() -> io::Result<()> {
        let mut wire = pixels(2, 1, "", 6, &[255, 0, 0, 0, 0, 255]);
        wire[0] = 3;
        let frame = read_frame(&mut wire.as_slice(), 2, true)?;
        assert_eq!(frame.rgb, Some(vec![255, 0, 0, 0, 0, 255]));
        assert!(matches!(frame.page,Page::Pixels(Pixels{gray,..}) if gray==[76,29]));
        assert!(read_page(&mut wire.as_slice(), 2).is_err());
        let ordinary = pixels(2, 1, "", 2, &[76, 29]);
        assert_eq!(read_frame(&mut ordinary.as_slice(), 2, true)?.rgb, None);
        // Any other kind of answer is refused.
        wire[0] = 4;
        assert!(read_frame(&mut wire.as_slice(), 2, true).is_err());
        Ok(())
    }

    fn pixels(w: u32, h: u32, text: &str, len: u64, raw: &[u8]) -> Vec<u8> {
        let mut wire = vec![0];
        wire.extend(w.to_le_bytes());
        wire.extend(h.to_le_bytes());
        wire.extend((text.len() as u16).to_le_bytes());
        wire.extend(text.as_bytes());
        wire.extend(len.to_le_bytes());
        wire.extend(raw);
        wire
    }
    #[test]
    fn drawing_answers_are_bounded_and_malformed_frames_die() -> io::Result<()> {
        let wire = pixels(2, 1, "", 2, &[42, 99]);
        assert!(
            matches!(read_page(&mut wire.as_slice(), 2)?, Page::Pixels(Pixels { gray, .. }) if gray == [42, 99])
        );
        assert!(read_page(&mut wire.as_slice(), 1).is_err());
        for wire in [
            pixels(0, 1, "", 0, &[]),
            pixels(1, 0, "", 0, &[]),
            pixels(1, 1, "", 2, &[1, 2]),
            pixels(1, 1, "", 1, &[]),
            pixels(1, 1, "\n", 1, &[1]),
            pixels(1, 1, &"a".repeat(MAX_TEXT + 1), 1, &[1]),
            vec![3],
            vec![2, 0, 0],
            vec![2, 1, 0, 255],
            vec![2, 1, 0, b' '],
        ] {
            assert!(read_page(&mut wire.as_slice(), 2).is_err());
        }
        assert_eq!(read_page(&mut &[1][..], 0)?, Page::OverPixels);
        assert_eq!(
            read_page(&mut &[2, 3, 0, b'b', b'a', b'd'][..], 0)?,
            Page::Failed("bad".into())
        );
        Ok(())
    }
}
