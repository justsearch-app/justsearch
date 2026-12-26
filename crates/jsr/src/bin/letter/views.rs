//! Files shown whole. Each open view has one worker and one bounded helper for as long as it
//! is live, so a page costs only its drawing, and one view never waits for another or for the
//! small pictures of the list. The page asks by handle and number; it never names a place.
mod beyond;
mod film;
mod found;
mod inside;
mod pages;
mod paper;
mod patience;
mod read;
mod sheets;
mod text;
mod turns;
mod why;
mod wire;

use crate::{
    desk::post,
    heavy::{Form as As, Heavy, Lost, Shows, Way},
    identity::Item,
    original,
    search::Rack,
    slide_wire::{Slide, heard},
    support::{MISSING, program},
};
use found::{Found, Left, beside, unchanged};
use jsr_office::form;
use jsr_scans::{
    Bounds,
    drawing::{
        ASK_PICTURE, DESCRIBED, Drawing, LAID, LIST, PAPER, Refused, SHEETS, SLIDES, TEXTS, Viewed,
    },
};
use jsr_sys::window::Port;
use patience::Tries;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread,
    time::Duration,
};
pub(crate) use turns::within;
use turns::{Helpers, Turns};
use why::{
    BUSY, DAMAGED, ELSEWHERE, NO_FILE, NO_SLIDE, SLOW_SLIDE, STOPPED, TOO_HEAVY, TOO_LARGE,
    UNHEARD, UNREAD, reason, unread,
};
use wire::{More, Shown, painted};

const FILE: u64 = 48 * 1024 * 1024;
const PIXELS: u64 = 12_000_000;
/// Widest drawn page, whatever the window asks; beyond that the picture is stretched.
const WIDEST: u32 = 4096;
const MEMORY: usize = 272 * 1024 * 1024;
const PAGE_MS: u64 = 6000;
/// Helpers at once, whatever the window asks for: the file being read and one beside it. A
/// further view waits for its turn; one that only shows its pages gives its helper back.
const HELPERS: usize = 2;
const TURN: Duration = Duration::from_secs(30);
/// Views with a worker, waiting ones included.
const VIEWS: usize = 40;
/// A drive that is gone may never answer. Looking at a file and reading it in are given up.
const LOOK: Duration = Duration::from_secs(8);
const LOAD: Duration = Duration::from_secs(60);
const LOOKS: usize = 64;
/// Pages the window can wait for at once, and the text looked through for matches.
const WANTED: usize = 24;
const TEXT: usize = 24 * 1024 * 1024;
/// Most text of one file taken over from text recognition.
const READ: usize = 8 * 1024 * 1024;
/// A helper that died is started again for the other pages, but not for ever.
const RESTARTS: u32 = 8;

/// Shown page by page; everything else as a document.
const PAGED: [&str; 2] = ["pdf", "picture"];
/// Taken apart by the helper and built by the window; where that can't be, their saved words.
const BUILT: [(&str, &str); 6] = [
    ("pptx", SLIDES),
    ("xlsx", SHEETS),
    ("xls", SHEETS),
    ("ods", SHEETS),
    ("table", LIST),
    ("word", PAPER),
];
/// Points of all pictures on one slide together, and how many different ones it may show.
const SLIDE_PIXELS: u64 = 24_000_000;
const SLIDE_PICTURES: usize = 120;
/// How long the words of what lies on a workbook's cells are asked for, one after the other.
const ON_CELLS: Duration = Duration::from_secs(2);
/// A picture is decoded whole, whatever part of its size is shown.
const PICTURE_MEMORY: usize = 512 * 1024 * 1024;
const PICTURE_PIXELS: u64 = 16_000_000;
/// The longer side of a picture at its natural size on the screen.
const PICTURE: f64 = 2400.0;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Want {
    page: u32,
    width: u32,
    /// The window has let go of a picture on it that was sent before.
    #[serde(default)]
    fresh: bool,
    /// The person asks for it once more after it took too long.
    #[serde(default)]
    again: bool,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Ask {
    Open {
        view: u32,
        handle: String,
        /// Only one page is wanted, for a result opened in the list.
        #[serde(default)]
        part: bool,
        /// Words only: the person switched page previews off.
        #[serde(default)]
        plain: bool,
        /// Of a mailbox, the mail with this line, and the words its mails were found by.
        #[serde(default)]
        line: Option<u32>,
        /// The mail with this print, wherever it stands by now; the line above is a hint.
        #[serde(default)]
        mail: Option<String>,
        #[serde(default)]
        asked: String,
        /// Its words, after it could not be shown as it looks.
        #[serde(default)]
        words: bool,
        /// Its saved words, though the file is gone or out of reach.
        #[serde(default)]
        left: bool,
        /// Of a mail or an archive only this PDF in it, by its place in what `inside` names.
        #[serde(default)]
        pdf: Option<u32>,
        /// A card of the Space: nobody opened it.
        #[serde(default)]
        still: bool,
    },
    /// Replaces what this view wanted before.
    Want { view: u32, pages: Vec<Want> },
    /// Read the words of all pages, from this one on, to look for matches in them.
    Seek { view: u32, from: u32 },
    /// `gone`: nothing of this view is on the page any more. Its helper may have gone long before.
    Close {
        view: u32,
        #[serde(default)]
        gone: bool,
    },
    /// All that was sent for this view stands on the screen. `held`: the longest that the window
    /// stood still for it, in thousandths of a second.
    Stands { view: u32, held: u32 },
}

/// The pictures on a sheet the window has got, by number and width: one on many places goes there once.
#[derive(Default)]
struct Sent(BTreeSet<(u32, u32)>);
impl Sent {
    /// Only named again, unless the window has let go of it.
    fn has(&self, one: (u32, u32), fresh: bool) -> bool {
        !fresh && self.0.contains(&one) && !jsr_engine::plant("desktop-picture-sent-for-each-place")
    }
}

#[derive(Default)]
struct Wishes {
    pages: Vec<Want>,
    /// All the window asked for last, also what is being drawn: that is still looked at.
    seen: Vec<u32>,
    seek: Option<u32>,
    closed: bool,
}
impl Wishes {
    fn page(&mut self) -> Option<Want> {
        let closed = self.closed && !jsr_engine::plant("desktop-closed-view-draws-on");
        (!closed && !self.pages.is_empty()).then(|| self.pages.remove(0))
    }
}
#[derive(Default)]
struct Desk {
    wishes: Mutex<Wishes>,
    changed: Condvar,
}
impl Desk {
    fn lock(&self) -> MutexGuard<'_, Wishes> {
        self.wishes.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Waits until `take` finds what it looks for among the wishes; nothing once the view is closed.
    fn next<T>(&self, mut take: impl FnMut(&mut Wishes) -> Option<T>) -> Option<T> {
        let mut wishes = self.lock();
        while !wishes.closed || jsr_engine::plant("desktop-closed-view-draws-on") {
            let found = take(&mut wishes);
            if found.is_some() {
                return found;
            }
            let changed = self.changed.wait(wishes);
            wishes = changed.unwrap_or_else(|e| e.into_inner());
        }
        None
    }
    /// The next page once the window wants one.
    fn page(&self) -> Option<Want> {
        self.next(Wishes::page)
    }
    /// The same, but it stays among the wishes until there is a helper for it. False once closed.
    fn wanted(&self) -> bool {
        self.next(|wishes| wishes.pages.first().copied()).is_some()
    }
    /// Whether the window still waits for it; `None` for the file as a whole.
    fn waits(&self, page: Option<u32>) -> bool {
        let wishes = self.lock();
        !wishes.closed && page.is_none_or(|page| wishes.seen.contains(&page))
    }
    fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_all();
    }
}

#[derive(Clone)]
pub struct Views {
    open: Arc<Mutex<HashMap<u32, Arc<Desk>>>>,
    helpers: Helpers,
    heavy: Arc<Heavy>,
    port: Port,
    programs: PathBuf,
}

impl Views {
    pub fn start(port: Port, programs: PathBuf) -> Self {
        let (told, page) = (port.clone(), port.clone());
        Self {
            heavy: Arc::new(Heavy::new(
                move |on| told.drawing(on),
                move || page.worked(),
            )),
            open: Arc::default(),
            helpers: Helpers::default(),
            port,
            programs,
        }
    }

    pub fn ask(&self, ask: Ask, rack: &Rack) {
        let Ok(mut open) = self.open.lock() else {
            return;
        };
        match ask {
            Ask::Open {
                view,
                handle,
                part,
                plain,
                line,
                mail,
                asked,
                words,
                left,
                pdf,
                still,
            } => {
                if open.contains_key(&view) {
                    return;
                }
                let desk = Arc::new(Desk::default());
                let work = Work {
                    view,
                    heavy: self.heavy.clone(),
                    port: self.port.clone(),
                    programs: self.programs.clone(),
                    desk: desk.clone(),
                    turns: self.helpers.turns(part),
                    short: self.helpers.turns(true),
                    plain,
                    part,
                    way: match (part, still) {
                        (true, _) => Way::Small,
                        (_, true) => Way::Card,
                        _ => Way::Front,
                    },
                    pictures: !part && !plain,
                    line: line.map(|l| l as usize),
                    mail,
                    asked,
                    words,
                    left,
                    pdf,
                };
                let item = if open.len() < VIEWS {
                    if left {
                        rack.lost(&handle)
                    } else {
                        rack.find(&handle)
                    }
                } else {
                    Err("Too many files are open. Close one first.".into())
                };
                let list = self.open.clone();
                let spawned = item.and_then(|item| {
                    thread::Builder::new()
                        .name("letter-view".into())
                        .spawn(move || {
                            let own = work.desk.clone();
                            work.run(&Arc::new(item));
                            // The number may belong to the same view, opened anew, by now.
                            if let Ok(mut open) = list.lock()
                                && open.get(&view).is_some_and(|d| Arc::ptr_eq(d, &own))
                            {
                                open.remove(&view);
                            }
                        })
                        .map_err(|_| NO_FILE.to_owned())
                });
                match spawned {
                    Ok(_) => {
                        open.insert(view, desk);
                    }
                    Err(message) => post(
                        &self.port,
                        json!({"kind":"view","op":"failed","view":view,"message":message}),
                    ),
                }
            }
            Ask::Want { view, mut pages } => {
                if let Some(desk) = open.get(&view) {
                    pages.truncate(WANTED);
                    let mut wishes = desk.lock();
                    wishes.seen = pages.iter().map(|want| want.page).collect();
                    wishes.pages = pages;
                    drop(wishes);
                    desk.changed.notify_all();
                }
            }
            Ask::Seek { view, from } => {
                if let Some(desk) = open.get(&view) {
                    desk.lock().seek = Some(from);
                    desk.changed.notify_all();
                }
            }
            Ask::Close { view, gone } => {
                if let Some(desk) = open.remove(&view) {
                    desk.close();
                }
                self.heavy.closed(view, gone);
            }
            Ask::Stands { view, held } => {
                self.heavy
                    .stands(view, Duration::from_millis(u64::from(held)));
            }
        }
    }

    pub fn clear(&self) {
        if let Ok(mut open) = self.open.lock() {
            open.drain().for_each(|(_, desk)| desk.close());
        }
    }

    /// The page comes again because it was asked to: no file is to blame.
    pub fn anew(&self) {
        self.clear();
        self.heavy.anew();
    }

    /// The page is gone: what is known of the reason.
    pub fn lost(&self, ended: bool) -> Lost {
        self.clear();
        self.heavy.lost(ended)
    }
}

const MAX_PIECES: u32 = 41;

enum Stop {
    /// The file is not what was found any more; the frame says which.
    Trouble(&'static str),
    Failed(String, Option<String>),
}
impl From<&str> for Stop {
    fn from(message: &str) -> Self {
        Self::Failed(message.into(), None)
    }
}

struct Work {
    view: u32,
    heavy: Arc<Heavy>,
    port: Port,
    programs: PathBuf,
    desk: Arc<Desk>,
    turns: Arc<Turns>,
    part: bool,
    way: Way,
    /// Pictures beside a text are wanted too: not in the list, nor with previews off.
    pictures: bool,
    /// For what is read once and done, such as a text.
    short: Arc<Turns>,
    plain: bool,
    line: Option<usize>,
    mail: Option<String>,
    asked: String,
    words: bool,
    left: bool,
    pdf: Option<u32>,
}

/// It comes as finished pictures, which cost the page next to nothing to draw.
fn finished(kind: &str) -> bool {
    PAGED.contains(&kind) || kind == jsr_engine::FILM && !jsr_engine::plant("desktop-video-heavy")
}

/// Shown from the file, not from its saved words. A video has none, also where pages are off.
fn itself(kind: &str, plain: bool) -> bool {
    (PAGED.contains(&kind) || DESCRIBED.contains(&kind)) && !plain
        || TEXTS.contains(&kind) && !LAID.contains(&kind)
        || kind == jsr_engine::FILM && !jsr_engine::plant("desktop-video-as-words")
}

/// A name for what is in a file, by which the page remembers which of its pages were too slow to
/// draw: the same for a copy of it, another once it has changed.
fn same(fingerprint: &[u8; 32]) -> String {
    let known = usize::from(!jsr_engine::plant("desktop-files-called-the-same")) * 8;
    let known = &fingerprint[..known];
    known.iter().map(|b| format!("{b:02x}")).collect()
}
/// What a view shows: the file, or one PDF in it, which can be too heavy where its mail is not.
fn contents(fingerprint: &[u8; 32], pdf: Option<(u32, u32)>) -> [u8; 32] {
    let Some((mail, number)) =
        pdf.filter(|_| !jsr_engine::plant("desktop-attached-pdf-called-as-its-mail"))
    else {
        return *fingerprint;
    };
    let mut own = Sha256::new_with_prefix(fingerprint);
    own.update(mail.to_le_bytes());
    own.update(number.to_le_bytes());
    own.finalize().into()
}

impl Work {
    fn tell(&self, op: &str, mut data: Value) {
        if self.desk.lock().closed {
            return;
        }
        data["kind"] = json!("view");
        data["op"] = json!(op);
        data["view"] = json!(self.view);
        self.heavy.sent(self.view);
        post(&self.port, data);
    }

    fn run(&self, item: &Arc<Item>) {
        match self.serve(item) {
            Ok(()) => {}
            Err(Stop::Trouble(why)) => self.tell("trouble", json!({"why":why})),
            Err(Stop::Failed(message, why)) => {
                let again = may_help(&message);
                self.tell("failed", json!({"message":message,"why":why,"again":again}))
            }
        }
    }

    /// What the index still holds of a file that is not there: only its words.
    fn left(&self, item: &Arc<Item>) -> std::result::Result<(), Stop> {
        let (programs, item) = (self.programs.clone(), item.clone());
        let (line, print, asked) = (self.line, self.mail.clone(), self.asked.clone());
        let look = move || Left::look(&programs, &item, (line, print.as_deref(), &asked));
        let found = within(LOOK, look)
            .ok_or(Stop::Trouble("away"))?
            .map_err(|message| Stop::Failed(message, None))?;
        if unread(&found.form, &found.outcome) {
            return Err(reason(&found.outcome).into());
        }
        let (pieces, cut) = form::pieces(found.form);
        self.opened(
            &found.kind,
            (pieces, cut),
            found.mail.as_ref(),
            json!({"limits":found.limits}),
        );
        Ok(())
    }

    /// A text from its saved words, piece by piece.
    fn opened(
        &self,
        kind: &str,
        (pieces, cut): (Vec<Value>, bool),
        mail: Option<&jsr_engine::MailPlace>,
        mut more: Value,
    ) {
        more["text"] = json!(kind);
        more["pieces"] = json!(pieces.len());
        more["cut"] = json!(cut);
        more["mail"] = json!(mail.map(beside));
        self.tell("opened", more);
        for (n, blocks) in pieces.into_iter().enumerate() {
            self.tell("form", json!({"piece":n + 1,"blocks":blocks}));
        }
    }

    /// The file as it is found now, with what the index holds of it.
    fn found(&self, item: &Arc<Item>) -> std::result::Result<Found, Stop> {
        let (programs, item) = (self.programs.clone(), item.clone());
        let plain = (self.plain, self.words);
        let (line, print, asked) = (self.line, self.mail.clone(), self.asked.clone());
        within(LOOK, move || {
            let mail = (line, print.as_deref(), &*asked);
            Found::look(&programs, &item, plain, mail).map_err(|message| {
                let gone = message == found::NO_MAIL;
                trouble(&programs, &item).unwrap_or(match gone {
                    true => Stop::Trouble("gone"),
                    false => Stop::Failed(message, None),
                })
            })
        })
        .unwrap_or(Err(Stop::Trouble("away")))
    }

    fn serve(&self, item: &Arc<Item>) -> std::result::Result<(), Stop> {
        if self.left {
            return self.left(item);
        }
        let mut verified = self.found(item)?;
        // It is the mail that was found and that stays the same; what is shown is the PDF in it.
        let pdf = self.pdf.map(|n| (verified.mail_number(), n));
        if pdf.is_some() {
            if !jsr_scans::container(&verified.kind) {
                return Err(NO_FILE.into());
            }
            verified.saved = None;
            verified.limits = None;
            verified.outcome = "full".into();
        }
        let contents = contents(&verified.fingerprint, pdf);
        let light = finished(&verified.kind) || pdf.is_some();
        let built = DESCRIBED.contains(&verified.kind.as_str());
        let pages = light || built;
        let form = if pages && verified.saved.is_none() {
            As::Looks
        } else {
            As::Words
        };
        if let Some(was) = self.heavy.known(&contents) {
            if form == As::Looks && built {
                return self.words();
            }
            if was >= form {
                return Err(TOO_HEAVY.into());
            }
            verified.limits.get_or_insert_with(|| json!({}))["heavy"] = json!(true);
        }
        let perhaps = || self.heavy.perhaps(&contents);
        if form == As::Looks && built && self.way != Way::Front && perhaps() {
            return self.words();
        }
        let place = item.describe().unwrap_or_default();
        self.heavy.begins(
            self.view,
            Shows {
                contents,
                name: place["name"].as_str().unwrap_or("A file").into(),
                form,
                light: form == As::Looks && light,
                way: self.way,
            },
        );
        if let Some(form) = verified.saved.take() {
            return self.saved(item, verified, form);
        }
        if verified.kind == jsr_engine::FILM {
            return self.film(item, verified);
        }
        if !pages && !TEXTS.contains(&verified.kind.as_str()) {
            let unheard = verified.kind == jsr_engine::SOUND && verified.outcome == "no-text";
            return Err(match unheard {
                true => UNHEARD,
                false => reason(&verified.outcome),
            }
            .into());
        }
        let exe = program(verified.mine.programs()).ok_or(MISSING)?;
        // Before the file is read in, so that waiting views hold no contents.
        let turns = if pages { &self.turns } else { &self.short };
        let Some(_turn) = turns.wait(TURN, || self.desk.lock().closed) else {
            return Err(BUSY.into());
        };
        let verified = Arc::new(verified);
        let mut tries = Tries::default();
        let ready = {
            let verified = verified.clone();
            within(LOAD, move || load(&verified, &exe)).ok_or(Stop::Trouble("away"))?
        };
        let ready = ready.and_then(|draw| {
            let mut draw = draw.with_whole_view();
            if let Some((mail, number)) = pdf {
                draw = draw.with_book(mail, number);
            }
            self.begun(&mut draw, &mut tries, &mut 0, None)
                .map(|()| draw)
        });
        let mut draw = match ready {
            Err(Stop::Failed(..)) if built => return self.words(),
            ready => ready?,
        };
        match (&verified.known, verified.kind.as_str()) {
            (_, PAPER) => self.paper(item, &verified, &mut draw),
            (Some(known), _) => self.word(item, &verified, &mut draw, known),
            (_, SHEETS | LIST) => self.sheets(item, &verified, &mut draw),
            _ if pages => self.pages(item, &verified, &mut draw, tries, &contents),
            _ => self.text(item, &verified, &mut draw),
        }
    }

    /// A file from its saved words, with the pictures beside them.
    fn saved(
        &self,
        item: &Arc<Item>,
        mut verified: Found,
        form: form::Form,
    ) -> std::result::Result<(), Stop> {
        let inside = verified.inside.take();
        let files = inside.as_ref().map(found::names);
        if unread(&form, &verified.outcome) {
            return Err(reason(&verified.outcome).into());
        }
        let verified = Arc::new(verified);
        let read = verified.clone();
        // A mailbox grows by every mail; those already in it stay as they were read.
        if !jsr_engine::is_mailbox(&verified.kind) {
            within(LOAD, move || unchanged(&read)).ok_or(Stop::Trouble("away"))??;
        }
        let text = inside
            .and_then(|inside| self.inside(&verified, &inside))
            .or_else(|| self.laid(&verified))
            .unwrap_or_else(|| form::pieces(form));
        let pictures = verified
            .pictures
            .filter(|p| self.pictures && (*p != found::INSIDE || self.way == Way::Front));
        self.confirm(item, &verified)?;
        self.opened(
            &verified.kind,
            text,
            verified.mail.as_ref(),
            json!({"pictures":pictures,"files":files,"limits":verified.limits}),
        );
        match pictures {
            Some(found::INSIDE) => self.pictured(item, &verified),
            Some(_) => self.beside(item, &verified),
            None => Ok(()),
        }
    }

    /// It can't be shown as it looks: the window asks again, for its words.
    fn words(&self) -> std::result::Result<(), Stop> {
        self.tell("words", json!({}));
        Ok(())
    }

    /// One slide with the pictures on it. One that can't be shown stays empty in its place.
    fn slide(
        &self,
        draw: &mut Drawing,
        tries: &mut Tries,
        want: Want,
        answer: Viewed,
        read: fn(&str) -> Option<Slide>,
        mut sent: Option<&mut Sent>,
    ) -> std::result::Result<Value, Stop> {
        let mut data = json!({"page":want.page,"asked":want.width});
        let slow = answer == Viewed::Timeout;
        let said = match answer {
            Viewed::Answer { notes, .. } => notes,
            _ => String::new(),
        };
        let Some(slide) = read(&said) else {
            data["lines"] = json!(heard(&said));
            data["error"] = json!(if slow { SLOW_SLIDE } else { NO_SLIDE });
            data["again"] = json!(slow);
            return Ok(data);
        };
        let dots = f64::from(want.width) / slide.wide();
        let mut pictures = serde_json::Map::new();
        let mut left = SLIDE_PIXELS;
        for (number, wide) in slide.pictures().into_iter().take(SLIDE_PICTURES) {
            if self.desk.lock().closed {
                break;
            }
            let width = (wide * dots).clamp(8.0, f64::from(WIDEST)) as u32;
            let one = (number, width);
            let again = json!({"again":width});
            if let Some(sent) = &sent
                && sent.has(one, want.fresh)
            {
                pictures.insert(number.to_string(), again);
                continue;
            }
            let Viewed::Answer {
                width,
                height,
                rgb,
                notes,
            } = self.asked(draw, tries, (ASK_PICTURE, number, width), Some(want.page))?
            else {
                continue;
            };
            let taken = u64::from(width) * u64::from(height);
            if taken > left {
                break;
            }
            left -= taken;
            if let Some(mut picture) = painted(&rgb, (width, height), &notes) {
                if let Some(sent) = &mut sent {
                    picture["asked"] = json!(one.1);
                    sent.0.insert(one);
                }
                pictures.insert(number.to_string(), picture);
            }
        }
        data["slide"] = json!(slide);
        data["pictures"] = pictures.into();
        Ok(data)
    }

    /// Ask the helper. One that died over a page is started again for the next one; one that
    /// took too long also for the same, while the window waits for `page`: only for the file
    /// somebody opened. A card gives others their turn first, and the window asks again.
    fn asked(
        &self,
        draw: &mut Drawing,
        tries: &mut Tries,
        (ask, number, width): (u8, u32, u32),
        page: Option<u32>,
    ) -> std::result::Result<Viewed, Stop> {
        let mut times = 0;
        loop {
            match tries.over() {
                Some(true) => return Ok(Viewed::Timeout),
                Some(false) => return Ok(Viewed::Died),
                None => self.begun(draw, tries, &mut times, page)?,
            }
            let answer = draw.view(ask, number, width).map_err(|_| NO_FILE)?;
            match answer {
                Viewed::Timeout if self.longer(draw, tries, &mut times, page) => {}
                Viewed::Died => {
                    tries.died();
                    return Ok(answer);
                }
                _ => return Ok(answer),
            }
        }
    }

    /// A helper that is ready, given more time where only that was missing.
    fn begun(
        &self,
        draw: &mut Drawing,
        tries: &mut Tries,
        times: &mut u32,
        page: Option<u32>,
    ) -> std::result::Result<(), Stop> {
        loop {
            match begin(draw) {
                Err(Stop::Failed(_, Some(why)))
                    if why == crate::preview::LATE && self.longer(draw, tries, times, page) => {}
                ended => return ended,
            }
        }
    }

    fn longer(
        &self,
        draw: &mut Drawing,
        tries: &mut Tries,
        times: &mut u32,
        page: Option<u32>,
    ) -> bool {
        let more = tries.late(times, self.way == Way::Front && self.desk.waits(page));
        draw.allow(more.unwrap_or(PAGE_MS));
        more.is_some()
    }

    /// The file still is the one that was found, at its place and inside the chosen folders.
    fn confirm(&self, item: &Arc<Item>, verified: &Arc<Found>) -> std::result::Result<(), Stop> {
        let (programs, item, verified) = (self.programs.clone(), item.clone(), verified.clone());
        within(LOOK, move || {
            if verified.original.confirm().is_ok() && item.check(&verified.mine).is_ok() {
                return Ok(());
            }
            Err(trouble(&programs, &item).unwrap_or(Stop::Trouble("changed")))
        })
        .unwrap_or(Err(Stop::Trouble("away")))
    }
}

fn trouble(programs: &Path, item: &Item) -> Option<Stop> {
    let mine = item.mine(programs).ok()?;
    if item.check(&mine).is_err() {
        return Some(Stop::Trouble("left-out"));
    }
    if original::is_gone(item) {
        return Some(Stop::Trouble("gone"));
    }
    let root = PathBuf::from(jsr_sys::os_string(&item.root).ok()?);
    (!root.exists()).then_some(Stop::Trouble("away"))
}

fn load(verified: &Found, exe: &Path) -> std::result::Result<Drawing, Stop> {
    let mut input = verified.original.reader().map_err(|_| NO_FILE)?;
    std::io::Seek::rewind(&mut input).map_err(|_| NO_FILE)?;
    let bounds = bounds(&verified.kind);
    let pixels = bounds.pixels;
    Drawing::open(
        input,
        verified.fingerprint,
        &verified.kind,
        &[exe.as_os_str().to_owned(), "helper".into()],
        bounds,
        pixels,
    )
    .map_err(|_| NO_FILE)?
    .map_err(|e| match e {
        Refused::OverFileBytes => Stop::from(TOO_LARGE),
        _ => NO_FILE.into(),
    })
}

fn bounds(kind: &str) -> Bounds {
    let (memory_bytes, pixels) = limits(kind);
    Bounds {
        // One mail of it is taken out, whatever the rest weighs.
        file_bytes: if kind == "mbox" { 4 * FILE } else { FILE },
        chars: 1_000_000,
        memory_bytes,
        ms: PAGE_MS,
        pixels,
    }
}

/// Trying again helps where the file, what is known of it or this computer may be another by then.
fn may_help(message: &str) -> bool {
    let started = message != crate::preview::NOT_STARTED;
    [DAMAGED, STOPPED, NO_FILE, UNREAD, ELSEWHERE, BUSY].contains(&message)
        || !started && !jsr_engine::plant("desktop-unstarted-reader-for-good")
}

fn begin(draw: &mut Drawing) -> std::result::Result<(), Stop> {
    let mut why = None;
    crate::preview::start(draw, &mut why).map_err(|message| {
        if message == crate::preview::CHANGED {
            Stop::Trouble("changed")
        } else {
            Stop::Failed(message, why)
        }
    })
}

fn limits(kind: &str) -> (usize, u64) {
    if ["picture", jsr_engine::FILM].contains(&kind)
        || DESCRIBED.contains(&kind)
        || jsr_scans::container(kind)
    {
        (PICTURE_MEMORY, PICTURE_PIXELS)
    } else {
        (MEMORY, PIXELS)
    }
}

#[cfg(test)]
mod tests {
    use super::{beyond::*, found::*, paper::*, read::*, turns::*, why::*, wire::*, *};
    use crate::paper_wire;
    use jsr_office::form::Form;
    use jsr_scans::page_mark::ReadLine;
    use std::{collections::HashSet, sync::mpsc, time::Instant};

    #[test]
    fn a_file_is_called_by_what_is_in_it() {
        assert_eq!(same(&[7; 32]), same(&[7; 32]));
        assert_ne!(same(&[7; 32]), same(&[8; 32]));
        // And a PDF in it by which one it is.
        let own = [None, Some((0, 1)), Some((0, 2)), Some((2, 1)), Some((1, 2))];
        let names: HashSet<_> = own
            .iter()
            .map(|pdf| same(&contents(&[7; 32], *pdf)))
            .collect();
        assert_eq!(names.len(), own.len());
    }

    #[test]
    fn two_files_have_a_helper_and_a_third_waits_until_one_gives_it_back() {
        let turns = Arc::new(Turns::new(HELPERS));
        let short = Duration::from_millis(20);
        let first = turns.wait(short, || false);
        let second = turns.wait(short, || false);
        assert!(first.is_some() && second.is_some());
        assert!(turns.wait(short, || false).is_none(), "never a third");
        let waiting = {
            let turns = turns.clone();
            thread::spawn(move || turns.wait(TURN, || false).is_some())
        };
        thread::sleep(short);
        drop(first);
        assert!(waiting.join().is_ok_and(|came| came));
        // A view closed while it waits gives up at once.
        let (_a, _b) = (turns.wait(short, || false), second);
        let start = Instant::now();
        assert!(turns.wait(TURN, || true).is_none());
        assert!(start.elapsed() < TURN / 2);
    }

    #[test]
    fn a_result_opened_in_the_list_has_a_helper_while_two_files_are_open() {
        let helpers = Helpers::default();
        let now = Duration::ZERO;
        let files = helpers.turns(false);
        let (_one, _two) = (files.wait(now, || false), files.wait(now, || false));
        assert!(helpers.turns(true).wait(now, || false).is_some());
    }

    #[test]
    fn a_wanted_page_waits_for_its_helper_and_a_closed_view_gives_nothing_more() {
        let desk = Arc::new(Desk::default());
        let waiting = {
            let desk = desk.clone();
            thread::spawn(move || (desk.wanted(), desk.page()))
        };
        let want = |page| Want {
            page,
            width: 800,
            fresh: false,
            again: false,
        };
        desk.lock().pages = vec![want(3)];
        desk.changed.notify_all();
        assert_eq!(waiting.join().unwrap(), (true, Some(want(3))));
        // The next is never drawn: nobody looks at it any more.
        desk.lock().pages.push(want(4));
        desk.close();
        assert!(!desk.wanted() && desk.page().is_none() && desk.lock().page().is_none());
    }

    #[test]
    fn a_drive_that_never_answers_is_given_up() {
        let (hold, held) = mpsc::channel::<()>();
        let start = Instant::now();
        let answer = within(Duration::from_millis(50), move || held.recv().is_ok());
        assert_eq!(answer, None);
        assert!(start.elapsed() < Duration::from_secs(5));
        drop(hold);
        assert_eq!(within(LOOK, || 7), Some(7));
    }

    #[test]
    fn a_small_picture_waits_for_no_more_of_a_word_file_than_its_first_sheet() {
        assert!(!enough(499, false));
        assert!(enough(500, false) && enough(1, true));
    }

    #[test]
    fn what_no_sheet_of_a_word_file_shows_is_told_beside_it() {
        let para = |text: &str| json!({"p":0,"mark":0,"label":null,"r":[[0, text]]});
        let blocks: Vec<paper_wire::Block> = serde_json::from_value(json!([
            para("Rent agreement"),
            para("The rent is due on the first day of every month."),
            {"p":0,"mark":0,"label":null,"r":[[0,"Page "],{"field":"page","r":0},[0," of 4"]]}
        ]))
        .unwrap();
        let mut seen = Seen::default();
        seen.add(&blocks);
        let text = "# Rent agreement\nPage 3 of 4\n17\nrent is due on the first day\n[1] Ask the landlord\nA line in white\n";
        let white = text.find("A line").unwrap();
        let known = Known {
            text: text.into(),
            hidden: std::iter::once(white..text.len()).collect(),
            form: Form::default(),
        };
        let beside = seen.beside(&known);
        let said: Vec<_> = beside.iter().map(|(t, h)| (t.as_str(), *h)).collect();
        assert_eq!(
            said,
            [("[1] Ask the landlord", false), ("A line in white", true)]
        );
    }

    #[test]
    fn a_word_file_shows_what_else_the_search_knows_of_it_above_and_below() {
        let blocks: Vec<Shown> = serde_json::from_value(json!([
            ["h", 1, 0, 0, [["Rent ", 0], ["agreement", 2]]],
            ["table", {"head":true,"wide":[],"rows":[[[["Item", 0]], [["Amount", 0]]], [[["Rent", 0]], [["380", 0]]]]}, 0, 0, []]
        ]))
        .unwrap();
        let mut shown = HashSet::new();
        standing(&blocks, &mut shown);
        let known = Known {
            text: "Harbour Homes\n# Rent agreement\nRent, Amount = 380\n[1] A note\n".into(),
            hidden: Vec::new(),
            form: Form::default(),
        };
        let words = |pieces: &[Value]| -> Vec<Value> {
            let blocks = pieces.iter().flat_map(|p| p.as_array().unwrap());
            blocks.map(|b| json!([b[0], b[4][0][0]])).collect()
        };
        let [above, below] = beyond(&known, &shown);
        assert_eq!(
            words(&above),
            [json!(["p", "Harbour Homes"]), json!(["hr", null])]
        );
        assert_eq!(
            words(&below),
            [json!(["hr", null]), json!(["p", "[1] A note"])]
        );
    }

    #[test]
    fn each_file_of_an_archive_is_shown_as_its_own_kind() {
        let text =
            "a/tide.py\ndef f():\n    return 1\nb.zip\nnotes.md\n# Tide\nc.csv\nday\tm\nd.bin\n";
        let at = |s: &str| text.find(s).unwrap();
        let member = |name, body: &str, end: &str| jsr_engine::MemberText {
            name,
            at: at(name),
            text: at(body)..at(end),
        };
        let members = [
            member("a/tide.py", "def", "b.zip"),
            member("b.zip", "notes.md", "d.bin"),
            member("notes.md", "# Tide", "c.csv"),
            member("c.csv", "day", "d.bin"),
        ];
        let marks = [jsr_record::Mark {
            offset: at("d.bin"),
            kind: jsr_record::MarkKind::Heading(1),
        }];
        let all = gathered(text, &members, &marks, &[]);
        let told: Vec<_> = all.iter().map(|(k, t, ..)| (&k[..], &t[..])).collect();
        assert_eq!(
            told,
            [
                ("name", "a/tide.py"),
                ("code", "def f():\n    return 1\n"),
                ("name", "b.zip"),
                ("name", "notes.md"),
                ("note", "# Tide\n"),
                ("name", "c.csv"),
                ("table", "day\tm\n"),
                ("zip", "d.bin\n"),
            ]
        );
        assert_eq!(all[7].2, "0 heading 1\n");
    }

    #[test]
    fn what_is_no_fault_of_the_file_can_be_tried_again() {
        for message in [crate::preview::NOT_STARTED, BUSY, DAMAGED] {
            assert!(may_help(message), "{message}");
        }
        assert!(!may_help(LOCKED) && !may_help(TOO_LARGE));
    }

    #[test]
    fn a_file_that_cannot_be_shown_says_why() {
        for (outcome, said) in [
            ("failed encrypted with a password", LOCKED),
            ("failed the file is cut short", DAMAGED),
            ("full", NO_FILE),
            ("failed time bound", STOPPED),
            ("over pixels", TOO_LARGE),
            ("over file-bytes 104857600", TOO_LARGE),
            ("waiting", UNREAD),
            ("not on this machine", ELSEWHERE),
        ] {
            assert_eq!(reason(outcome), said, "{outcome}");
        }
        let none = Form::default();
        assert!(unread(&none, "failed encrypted with a password"));
        assert!(!unread(&none, "no-text"), "a file without words is read");
    }

    #[test]
    fn a_video_with_only_sound_is_not_called_damaged() {
        assert_eq!(unseen(jsr_scans::film::NO_PICTURE), crate::preview::UNSEEN);
        assert_eq!(unseen("anything else"), DAMAGED);
    }

    #[test]
    fn a_video_is_as_light_to_draw_as_a_photo() {
        assert!(finished(jsr_engine::FILM) && finished("picture") && !finished(SLIDES));
    }

    #[test]
    fn a_video_is_shown_from_its_file_and_a_recording_as_its_words() {
        for plain in [false, true] {
            assert!(itself(jsr_engine::FILM, plain));
            assert!(!itself("sound", plain));
            assert_eq!(itself("picture", plain), !plain);
        }
    }

    #[test]
    fn only_a_file_that_was_refused_is_called_damaged() {
        let refused = Viewed::Failed("unknown request".into());
        for outcome in ["full", "cut chars"] {
            assert_eq!(unshown(Some(&refused), outcome), DAMAGED);
            for ended in [Some(&Viewed::Died), Some(&Viewed::Timeout), None] {
                assert_eq!(unshown(ended, outcome), STOPPED, "{ended:?}");
            }
        }
        let locked = "failed encrypted with a password";
        assert_eq!(unshown(Some(&Viewed::Died), locked), LOCKED);
    }

    #[test]
    fn a_line_read_from_a_scan_stands_where_it_was_read() {
        // Recognition saw A4 at 300 dots per inch; the page is shown 595 pixels wide.
        let line = |rect| ReadLine {
            text: "Rezept".into(),
            rect,
            goes_on: false,
        };
        let at = |rect| {
            let lines = [line(rect)];
            placed(&lines, drawn(&lines, (595.0, 842.0), 595.0))
        };
        let shown = at([300, 600, 900, 675]);
        assert_eq!(shown, [json!(["Rezept", [72.0, 144.0, 216.0, 162.0]])]);
        // Read turned: as wide as the page is high.
        let shown = at([300, 600, 3300, 675]);
        assert_eq!(shown, [json!(["Rezept", [72.0, 144.0, 792.0, 162.0]])]);
        let shown = at([300, 600, 9000, 675]);
        assert!(shown.is_empty(), "off the drawing it was read from");
        // A photo is read in its own pixels.
        let lines = [line([300, 600, 900, 675])];
        let scale = over(&lines, (4000.0, 3000.0), 1000.0);
        assert_eq!(
            placed(&lines, scale),
            [json!(["Rezept", [75.0, 150.0, 225.0, 168.8]])]
        );
    }

    #[test]
    fn words_in_the_picture_of_a_slide_stand_where_they_were_read() {
        // A picture one inch from the left and two from the top was drawn with 144 dots per inch.
        let lines = [ReadLine {
            text: "saffron prism".into(),
            rect: [144, 288, 432, 324],
            goes_on: false,
        }];
        assert_eq!(
            placed(&lines, Some(slide_point())),
            [json!(["saffron prism", [72.0, 144.0, 216.0, 162.0]])]
        );
        let on = lines.map(|l| ReadLine { goes_on: true, ..l });
        assert_eq!(placed(&on, Some(slide_point()))[0][2], json!(true));
    }

    #[test]
    fn what_a_scan_says_itself_is_not_counted_again() {
        let lines = ["Titel: Die Spule", "Spule und Kern"].map(|text| ReadLine {
            text: text.into(),
            rect: [0; 4],
            goes_on: false,
        });
        assert_eq!(unsaid("Die Spule", &lines), "\nTitel:\nSpule und Kern");
        assert_eq!(unsaid("", &lines), "\nTitel: Die Spule\nSpule und Kern");
        // A word broken at a line's end is joined by the window only where the saved text joins it.
        let broken = [("Reit-", false), ("und Fahrver-", false), ("ein", true)];
        let lines = broken.map(|(text, goes_on)| ReadLine {
            text: text.into(),
            rect: [0; 4],
            goes_on,
        });
        assert_eq!(unsaid("", &lines), "\nReit- und Fahrver-\nein");
    }

    #[test]
    fn a_saved_text_is_shown_only_of_the_bytes_it_was_taken_from() -> std::io::Result<()> {
        let read = <[u8; 32]>::from(Sha256::digest(b"the letter as it was read"));
        assert!(same_bytes(&b"the letter as it was read"[..], &read)?);
        assert!(!same_bytes(&b"the letter as it is now"[..], &read)?);
        Ok(())
    }

    #[test]
    fn only_the_mail_that_was_asked_for_is_shown() {
        let mail = jsr_engine::MailPlace {
            range: 0..9,
            line: 4,
            at: 2,
            of: 3,
            found: false,
            print: "b2".into(),
            before: Some(1),
            after: Some(9),
            beside: [None, Some("c3".into())],
            number: Some(2),
            list: Vec::new(),
        };
        assert!(that_mail(Some("b2"), Some(&mail)).is_ok());
        assert_eq!(that_mail(Some("a1"), Some(&mail)), Err(NO_MAIL.into()));
        assert_eq!(that_mail(Some("a1"), None), Err(NO_MAIL.into()));
        // The whole mailbox, or a file of another kind.
        assert!(that_mail(None, Some(&mail)).is_ok() && that_mail(None, None).is_ok());
    }

    #[test]
    fn the_saved_cover_is_shown_of_a_letter_without_words_only() {
        let words = form::saved("odt", "Dear Ida", &[], &[]);
        let none = form::saved("odt", " \n", &[], &[]);
        assert!(cover_alone(Some(&none), "no-text") && cover_alone(Some(&none), "full"));
        assert!(!cover_alone(Some(&words), "full"));
        assert!(!cover_alone(Some(&none), "failed damaged") && !cover_alone(None, "no-text"));
    }

    #[test]
    fn a_name_without_words_is_asked_about() {
        let zip = |text: &str, names: &[usize]| {
            let marks: Vec<_> = names
                .iter()
                .map(|at| jsr_record::Mark {
                    offset: *at,
                    kind: jsr_record::MarkKind::Heading(1),
                })
                .collect();
            form::saved("zip", text, &marks, &[])
        };
        assert!(bare(&zip("a.csv", &[0])) && bare(&zip("a.csv\nb.csv\n1", &[0, 6])));
        assert!(!bare(&zip("a.csv\n1", &[0])) && !bare(&zip("1", &[])));
    }

    #[test]
    fn a_mail_that_is_gone_leads_to_no_other_one() {
        let near = jsr_engine::MailNear {
            line: 9,
            print: "c3".into(),
            subject: "Another".into(),
            from: String::new(),
            date: None,
        };
        let mail = alone(jsr_engine::MailPlace {
            range: 3..9,
            line: 4,
            at: 2,
            of: 3,
            found: true,
            print: "b2".into(),
            before: Some(1),
            after: Some(9),
            beside: [None, Some("c3".into())],
            number: Some(2),
            list: vec![near],
        });
        assert_eq!((mail.before, mail.after, mail.of), (None, None, 1));
        assert_eq!(mail.beside, [None, None]);
        assert!(mail.list.is_empty());
        assert_eq!((mail.range, &*mail.print), (3..9, "b2"));
    }

    #[test]
    fn a_note_a_log_and_code_are_told_apart_by_their_names() {
        for (kind, name, shown) in [
            ("html", "a.htm", "web"),
            ("text", "a.MD", "note"),
            ("text", "a.log", "plain"),
            ("text", "Makefile", "code"),
            ("code", "a.py", "code"),
            ("json", "a.json", "code"),
            ("pdf", "a.pdf", "pdf"),
            ("csv", "a.csv", "table"),
        ] {
            assert_eq!(shown_as(kind, Path::new(name)), shown, "{name}");
        }
        // Such a list is built as a sheet.
        assert!(BUILT.contains(&("table", LIST)));
    }

    #[test]
    fn a_picture_the_window_has_is_not_sent_again_unless_it_let_go_of_it() {
        let sent = Sent(BTreeSet::from([(3, 640)]));
        assert!(sent.has((3, 640), false) && !sent.has((3, 640), true));
        assert!(!sent.has((3, 320), false) && !sent.has((4, 640), false));
        let want: Want = serde_json::from_str(r#"{"page":1,"width":9}"#).unwrap();
        assert!(!want.fresh);
    }

    #[test]
    fn a_page_is_never_drawn_wider_or_larger_than_the_limit() {
        assert_eq!(fitting(900, 595.0, 842.0, PIXELS), 900);
        assert_eq!(fitting(u32::MAX, 842.0, 300.0, PIXELS), WIDEST);
        assert_eq!(fitting(0, 595.0, 842.0, PIXELS), 40);
        for (w, h) in [(595.0, 842.0), (10.0, 20_000.0), (20_000.0, 1.0)] {
            let wide = f64::from(fitting(u32::MAX, w, h, PIXELS));
            assert!(wide * (wide * h / w) <= PIXELS as f64, "{w} by {h}");
        }
    }
}
