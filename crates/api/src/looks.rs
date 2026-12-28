//! Pictures offered because of what they show: "boot am see" for a photo whose name, place and
//! words say nothing of it, or a video that shows it (README, "Pictures by what they show").
//! Only suggestions, after every file the question's words, places and times find.
use crate::{Error, Moment, NamePage, NameSearch, Request, SearchError};
use jsr_engine::{LookOptions, plant};
pub use jsr_look::DIMENSIONS;
use jsr_look::{Failure, Passage, Runner, alike};
use jsr_scans::film;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, OnceLock, PoisonError, mpsc},
    time::{Duration, Instant},
};

pub type Direction = [f32; DIMENSIONS];
type Content = [u8; 32];

/// The least likeness offered. On 522 outdoor photos the best one of 62 questions about them
/// reached 0.702 to 0.841, and that of 56 others ("rechnung telekom", "giraffe", "2023") 0.702 at
/// most.
const LEAST: f32 = 0.705;
/// And no farther than this from the most alike one.
const NEAR: f32 = 0.05;
/// How much more alike than an ordinary picture it must be. "test", "screenshot" and "photo" are
/// a little like every picture: 0.067 at most among 20 such words, while every question with a
/// picture to it had 0.068 or more. On 28 other such words, 3 instead of 15 then showed something.
const APART: f32 = 0.067;
/// The mean direction of 87 outdoor photos and 26 scanned pages, none of a person's own.
const ORDINARY: &[u8; DIMENSIONS * 4] = include_bytes!("ordinary.f32le");
/// Looks remembered between two states of an index, about 90 MB. An index with more of its own keeps
/// them all: beyond this only what it doesn't hold goes.
const KEPT: usize = 300_000;

/// A picture, whose page is 1, or one frame of a video.
type Shown = (Content, u32);
/// What the looks kept in an index say of one content: a look never changes. A picture has one, a
/// video one for each of its frames.
struct Seen {
    looks: Vec<Option<Arc<[u8]>>>,
    /// The state of an index that was asked for all of them. What it had none of it will never have,
    /// the next one may.
    asked: Option<u64>,
}
type Kept = HashMap<Content, Seen>;
static KEEP: OnceLock<Mutex<Kept>> = OnceLock::new();

/// Whether the question may ask for what a picture shows: words that are not quoted.
fn may_ask(question: &str) -> bool {
    question.len() <= jsr_look::MAX_QUESTION_BYTES
        && !jsr_engine::has_query_quotes(question)
        && (question
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| !word.is_empty() && word.chars().all(char::is_alphabetic))
            || plant("looks-answer-numbers"))
}

/// Whether pictures and whether videos may answer: a question that names one of them gets no
/// other. "Film" and "clip" have other meanings and name neither.
fn kinds_asked(question: &str) -> (bool, bool) {
    let (mut pictures, mut videos) = (false, false);
    for word in question.split(|c: char| !c.is_alphanumeric()) {
        pictures |= crate::names::picture_word(word);
        let word = word.to_lowercase();
        videos |= [
            "video", "videos", "vidéo", "vidéos", "vídeo", "vídeos", "wideo",
        ]
        .contains(&word.as_str());
    }
    if pictures == videos || plant("looks-mix-pictures-and-videos") {
        return (true, true);
    }
    (pictures, videos)
}

/// The likeness of the frame most alike, with its number from 1; the earliest of equal ones.
fn best_frame(direction: &Direction, frames: &[Option<Arc<[u8]>>]) -> Option<(f32, u32)> {
    let likes = (1..).zip(frames).filter_map(|(n, look)| {
        let like = alike(direction, look.as_ref()?)?;
        Some((like, n))
    });
    if plant("looks-first-frame-only") {
        return likes.into_iter().next();
    }
    likes.reduce(|best, next| if next.0 > best.0 { next } else { best })
}

/// The places in `found` of those to offer, the most alike first.
fn offered(found: &[Option<f32>], ordinary: f32, n: usize) -> Vec<usize> {
    let mut good: Vec<(f32, usize)> = found
        .iter()
        .enumerate()
        .filter_map(|(i, like)| Some(((*like)?, i)))
        .filter(|(like, _)| *like >= LEAST || plant("looks-offer-anything"))
        .filter(|(like, _)| like - ordinary >= APART || plant("looks-offer-to-any-word"))
        .collect();
    good.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let best = good.first().map_or(0.0, |(like, _)| *like);
    good.into_iter()
        .take_while(|(like, _)| *like >= best - NEAR || plant("looks-offer-far-ones"))
        .take(n)
        .map(|(_, i)| i)
        .collect()
}

/// How alike an ordinary picture is to this direction.
fn ordinary(direction: &Direction) -> f32 {
    let mean = ORDINARY.as_chunks::<4>().0;
    let products = direction.iter().zip(mean);
    products.map(|(v, m)| v * f32::from_le_bytes(*m)).sum()
}

fn unseen(looks: usize) -> Seen {
    Seen {
        looks: vec![None; looks],
        asked: None,
    }
}

/// Of an index with more than is remembered nothing goes that it holds: the search is about to need it.
fn forget_others(keep: &mut Kept, here: &[Content]) {
    let here: HashSet<_> = here.iter().collect();
    keep.retain(|content, _| here.contains(content) && !plant("looks-forget-what-is-asked"));
}

/// Which looks of these contents to ask this state of the index for: once for each it may have.
fn wanted(keep: &Kept, here: &[Content], state: u64) -> Vec<Shown> {
    let mut wanted = Vec::new();
    for content in here {
        let Some(seen) = keep.get(content) else {
            continue;
        };
        if seen.asked != Some(state) || plant("looks-asked-again") {
            let missing = (1..).zip(&seen.looks).filter(|(_, look)| look.is_none());
            wanted.extend(missing.map(|(n, _)| (*content, n)));
        }
    }
    wanted
}

impl NameSearch<'_> {
    /// Read the looks this state of the index has and the program has not seen yet.
    pub fn looks(&self) -> Result<(), Error> {
        let mut keep = KEEP
            .get_or_init(Mutex::default)
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.read_looks(&mut keep)
    }

    fn read_looks(&self, keep: &mut Kept) -> Result<(), Error> {
        let index = &self.index.index;
        let known = keep.len();
        for content in self.picture_contents() {
            keep.entry(*content).or_insert_with(|| unseen(1));
        }
        let (videos, records): (Vec<_>, Vec<_>) = self
            .videos()
            .filter(|(_, video)| !keep.contains_key(&video.content))
            .map(|(_, video)| (video.content, video.record.clone()))
            .unzip();
        for (video, seconds) in videos.into_iter().zip(index.video_seconds(&records)?) {
            let all = film::frames(seconds.unwrap_or(0.0));
            keep.insert(video, unseen(all as usize));
        }
        let pictures = self.picture_contents().iter().copied();
        let here: Vec<_> = pictures
            .chain(self.videos().map(|(_, video)| video.content))
            .collect();
        if keep.len() > known && keep.values().map(|seen| seen.looks.len()).sum::<usize>() > KEPT {
            forget_others(keep, &here);
        }
        let state = u64::from_str_radix(&self.index.at[..16], 16).unwrap_or_default();
        let wanted = wanted(keep, &here, state);
        for ((content, n), look) in wanted.iter().zip(index.looks(&wanted)?) {
            if let Some(seen) = keep.get_mut(content) {
                seen.looks[*n as usize - 1] = look.map(Arc::from);
            }
        }
        for content in &here {
            if let Some(seen) = keep.get_mut(content) {
                seen.asked = Some(state);
            }
        }
        Ok(())
    }

    /// Up to `n` pictures and videos that look like the question, whose direction is given, among
    /// those the request's filters allow. A video is as alike as the best of its frames.
    pub fn alike(
        &self,
        request: &Request,
        direction: &Direction,
        n: usize,
    ) -> Result<NamePage<'_>, SearchError> {
        request.validate()?;
        let filter = request.filter(self.index)?;
        let mut page = self.page_of(Vec::new());
        if !may_ask(&request.question) {
            return Ok(page);
        }
        let (pictures, videos) = kinds_asked(&request.question);
        let mut keep = KEEP
            .get_or_init(Mutex::default)
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.read_looks(&mut keep).map_err(|e| e.into_engine())?;
        // Each with the frame and the record of a video.
        let mut shown = Vec::new();
        let mut found: Vec<Option<f32>> = Vec::new();
        // A copy shows nothing new.
        let mut seen = std::collections::BTreeSet::new();
        for (hit, content) in self.pictures_with_contents().filter(|_| pictures) {
            let look = keep.get(content).and_then(|seen| seen.looks[0].as_ref());
            let like = look.and_then(|look| alike(direction, look));
            shown.push((hit, None));
            found.push(like.filter(|_| hit.allowed(&filter) && seen.insert(*content)));
        }
        for (hit, video) in self.videos().filter(|_| videos) {
            let looks = keep.get(&video.content).map_or(&[][..], |seen| &seen.looks);
            let best = best_frame(direction, looks);
            shown.push((hit, best.map(|(_, n)| (n, &video.record))));
            let like = best.map(|(like, _)| like);
            found.push(like.filter(|_| hit.allowed(&filter) && seen.insert(video.content)));
        }
        drop(keep);
        let offered = offered(&found, ordinary(direction), n);
        for (at, &i) in offered.iter().enumerate() {
            if let (_, Some((frame, record))) = shown[i]
                && let Some(second) = self.index.index.frame_second(record, frame)?
            {
                page.moments.insert(at, Moment { frame, second });
            }
        }
        page.hits = offered.into_iter().map(|i| shown[i].0).collect();
        page.total = page.hits.len();
        Ok(page)
    }
}

/// How far the answer for a question is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Ready,
    Waiting,
    /// There is no model, or it does not answer.
    Never,
}

type Told = (String, Result<Direction, Failure>);
struct Program {
    ask: mpsc::Sender<String>,
    told: mpsc::Receiver<Told>,
}

/// The picture model for the questions of one window. It works on a thread of its own, so
/// nobody waits for it, and ends with `close` or when dropped.
#[derive(Default)]
pub struct LookSession {
    options: Option<LookOptions>,
    program: Option<Program>,
    asked: Option<String>,
    known: Option<(String, Direction)>,
    failures: u8,
}

const FAILURES: u8 = 2;
const START: Duration = Duration::from_secs(30);

impl LookSession {
    /// The model the person has now, or none.
    pub fn follow(&mut self, options: Option<LookOptions>) {
        if self.options != options {
            *self = Self {
                options,
                ..Self::default()
            };
        }
    }

    /// Keep a question's direction, in the place of the one before.
    pub fn remember(&mut self, question: &str, direction: Direction) {
        self.known = Some((question.to_owned(), direction));
    }

    /// The direction of this question if it is known already.
    pub fn known(&self, question: &str) -> Option<&Direction> {
        self.known
            .as_ref()
            .filter(|(known, _)| known == question)
            .map(|(_, direction)| direction)
    }

    /// Ask for a question's direction, or look whether it has come.
    pub fn ask(&mut self, question: &str) -> Asked {
        if self.known(question).is_some() {
            return Asked::Ready;
        }
        let Some(options) = &self.options else {
            return Asked::Never;
        };
        if self.failures >= FAILURES || !may_ask(question) {
            return Asked::Never;
        }
        if self.program.is_none() {
            self.program = Program::start(options.clone()).ok();
        }
        let Some(program) = &self.program else {
            return self.failed();
        };
        if self.asked.as_deref() != Some(question) {
            self.asked = Some(question.to_owned());
            if program.ask.send(question.to_owned()).is_err() {
                return self.failed();
            }
        }
        loop {
            match program.told.try_recv() {
                Ok((told, Ok(direction))) => {
                    self.failures = 0;
                    let ready = told == question;
                    self.known = Some((told, direction));
                    if ready {
                        return Asked::Ready;
                    }
                }
                Ok((_, Err(_))) | Err(mpsc::TryRecvError::Disconnected) => return self.failed(),
                Err(mpsc::TryRecvError::Empty) => return Asked::Waiting,
            }
        }
    }

    fn failed(&mut self) -> Asked {
        self.close();
        self.failures += 1;
        Asked::Never
    }

    /// Give the model's memory back. The next question starts it again.
    pub fn close(&mut self) {
        self.program = None;
        self.asked = None;
    }

    pub fn running(&self) -> bool {
        self.program.is_some()
    }
}

impl Program {
    fn start(options: LookOptions) -> std::io::Result<Self> {
        let (ask, questions) = mpsc::channel::<String>();
        let (answers, told) = mpsc::channel();
        std::thread::Builder::new()
            .name("jsr-looks".into())
            .spawn(move || {
                let mut runner = None;
                while let Ok(mut question) = questions.recv() {
                    // Only the last one still matters.
                    while let Ok(newer) = questions.try_recv() {
                        question = newer;
                    }
                    let answer = direction(&options, &mut runner, &question);
                    let failed = answer.is_err();
                    if answers.send((question, answer)).is_err() || failed {
                        return;
                    }
                }
            })?;
        Ok(Self { ask, told })
    }
}

/// What the model is asked. A single word is told to mean a photo: on 522 photos and 213 words
/// that kept "wald" and "ente" (71 -> 80 of 102 things) and brought no more for "bericht" and
/// other general words (10 -> 11 of 111).
fn worded(question: &str) -> std::borrow::Cow<'_, str> {
    if question.split_whitespace().nth(1).is_some()
        || question.len() > jsr_look::MAX_QUESTION_BYTES / 2
        || plant("looks-ask-the-bare-word")
    {
        question.into()
    } else {
        format!("Foto: {}", question.trim()).into()
    }
}

fn direction(
    options: &LookOptions,
    runner: &mut Option<Runner>,
    question: &str,
) -> Result<Direction, Failure> {
    let runner = match runner {
        Some(runner) => runner,
        None => {
            let mut new = options.start()?;
            new.ready(Instant::now() + START, jsr_meaning::ADMITTED_LIBRARIES)?;
            runner.insert(new)
        }
    };
    runner
        .ask(
            &[Passage::Question(&worded(question))],
            Instant::now() + START,
        )?
        .into_iter()
        .next()
        .ok_or_else(|| Failure::Broken("no direction".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pictures_alike_enough_and_near_the_best_are_offered() {
        let found = [
            Some(0.70),
            Some(0.71),
            None,
            Some(0.80),
            Some(0.76),
            Some(0.749),
            Some(0.80),
        ];
        assert_eq!(offered(&found, 0.6, 9), [3, 6, 4]);
        assert_eq!(offered(&found, 0.6, 2), [3, 6]);
        assert_eq!(offered(&found[..3], 0.6, 9), [1]);
        assert!(offered(&found[..1], 0.6, 9).is_empty());
    }

    #[test]
    fn a_video_is_as_alike_as_its_best_frame_and_says_which() {
        let look = |n: usize, v: i8| {
            let mut look = [0u8; DIMENSIONS];
            look[n] = v.cast_unsigned();
            Some(Arc::from(look.as_slice()))
        };
        let mut direction = [0.0; DIMENSIONS];
        direction[7] = 1.0;
        let frames = [look(3, 127), None, look(7, 127), look(7, 127)];
        let (like, n) = best_frame(&direction, &frames).unwrap();
        assert!(like > 0.99 && n == 3, "{like} {n}");
        assert_eq!(best_frame(&direction, &[None, None]), None);
    }

    #[test]
    fn what_an_index_holds_is_never_forgotten_and_each_state_of_it_is_asked_once() {
        let [picture, film, other] = [1u8, 2, 3].map(|n| [n; 32]);
        let mut keep = Kept::from([
            (picture, unseen(1)),
            (film, unseen(108)),
            (other, unseen(1)),
        ]);
        // The first eight came without a picture, a later one has its look.
        keep.get_mut(&film).unwrap().looks[21] = Some(Arc::from([1u8; DIMENSIONS].as_slice()));
        let here = [picture, film];
        let asked = wanted(&keep, &here, 7);
        assert_eq!(asked.len(), 1 + 107);
        assert_eq!(
            (asked[0], asked[1], asked[107]),
            ((picture, 1), (film, 1), (film, 108))
        );
        assert!(!asked.contains(&(film, 22)));
        keep.get_mut(&film).unwrap().asked = Some(7);
        assert_eq!(wanted(&keep, &here, 7), [(picture, 1)]);
        assert_eq!(
            wanted(&keep, &here, 8),
            asked,
            "the next state may have more"
        );
        forget_others(&mut keep, &here);
        assert_eq!(keep.len(), 2);
        assert_eq!(keep[&film].looks.iter().flatten().count(), 1);
    }

    #[test]
    fn a_question_for_pictures_gets_no_video_and_one_for_videos_no_picture() {
        for (question, kinds) in [
            ("fotos von der katze", (true, false)),
            ("pictures of a cat", (true, false)),
            ("Video katze am fenster", (false, true)),
            ("vidéos du chat", (false, true)),
            ("fotos und videos vom strand", (true, true)),
            ("katze am fenster", (true, true)),
            ("film einlegen", (true, true)),
            ("montevideo", (true, true)),
        ] {
            assert_eq!(kinds_asked(question), kinds, "{question}");
        }
    }

    #[test]
    fn a_word_a_little_like_every_picture_offers_none() {
        // "screenshot" and "bahngleise" on the same 522 photos.
        assert!(offered(&[Some(0.728), Some(0.708)], 0.681, 9).is_empty());
        assert_eq!(offered(&[Some(0.726), Some(0.694)], 0.636, 9), [0]);
        let mean = ORDINARY.as_chunks::<4>().0;
        let mean: Direction = std::array::from_fn(|n| f32::from_le_bytes(mean[n]));
        let length = ordinary(&mean).sqrt();
        assert!(
            (0.5..1.0).contains(&length),
            "a mean of directions: {length}"
        );
    }

    #[test]
    fn a_single_word_is_asked_as_a_photo() {
        assert_eq!(worded(" wald "), "Foto: wald");
        assert_eq!(worded("boot am see"), "boot am see");
        let long = "a".repeat(jsr_look::MAX_QUESTION_BYTES);
        assert_eq!(worded(&long), long);
    }

    #[test]
    fn a_number_or_a_quoted_phrase_asks_for_no_picture() {
        for question in ["boot am see", "strand 2023", "été"] {
            assert!(may_ask(question), "{question}");
        }
        let long = "a".repeat(jsr_look::MAX_QUESTION_BYTES + 1);
        for question in ["2023", "", "12.03.2024", "\"boot am see\"", "a4", &long] {
            assert!(!may_ask(question), "{question}");
        }
    }

    #[test]
    fn a_program_that_does_not_start_is_given_up() {
        let mut session = LookSession::default();
        assert_eq!(session.ask("boot"), Asked::Never);
        let nowhere = std::path::PathBuf::from("/nowhere/at-all");
        session.follow(Some(LookOptions {
            model: nowhere.clone(),
            runtime: nowhere.clone(),
            runner: nowhere,
            threads: 1,
        }));
        for _ in 0..FAILURES {
            let end = Instant::now() + Duration::from_secs(10);
            while session.ask("boot") == Asked::Waiting && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        assert_eq!(session.failures, FAILURES);
        assert_eq!(session.ask("boot"), Asked::Never);
        assert!(!session.running());
    }
}
