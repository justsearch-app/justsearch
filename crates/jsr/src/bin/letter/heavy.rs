//! Which files are too heavy to be drawn. The page says when what it was sent stands on the
//! screen, and how much it worked until then is kept for each file. If the page has to be ended,
//! a file is only called too heavy when no other can have been the reason: it then shows its
//! words, and if those were too much as well, nothing. Where it isn't certain, those that may have
//! been the reason stay words only where nobody asked for them, and are tried again when they are
//! opened. A file is known by its contents, so a copy of it is known too. Nothing of this is kept
//! when the window closes.
use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, MutexGuard},
    time::Duration,
};

type Contents = [u8; 32];

/// How a file is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Form {
    /// As it looks.
    Looks,
    Words,
}

/// So much of the page's work in one stretch, for one file, is more than ordinary files need.
/// Laying anything else out beside it can cost as much again.
const COSTLY: Duration = Duration::from_millis(1000);

/// Where it is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Way {
    /// Opened by the person.
    Front,
    /// Still, as a card of the Space.
    Card,
    /// A small picture in the list, or the part of a result.
    Small,
}

/// What a view is about to show.
#[derive(Clone)]
pub struct Shows {
    pub contents: Contents,
    pub name: String,
    pub form: Form,
    /// Pages that come as finished pictures cost the page next to nothing.
    pub light: bool,
    pub way: Way,
}
struct Shown {
    view: u32,
    file: Shows,
    stands: bool,
    closed: bool,
    /// The page's work since it was sent something, and the most it ever was in one stretch. What was
    /// drawn at the same time is in it too, so it is never too little.
    work: Duration,
    cost: Duration,
    /// How often it stood, each time after something new was sent.
    stood: u32,
    /// Something costly stood beside it, so its own cost can't be told.
    beside: bool,
    /// The page shows it no more, but may still be busy with it.
    left: bool,
}
#[derive(Default)]
struct State {
    /// The one that was sent something last stands last.
    shown: Vec<Shown>,
    /// The highest form each was too heavy in.
    heavy: HashMap<Contents, Form>,
    /// They may have been the reason.
    perhaps: HashSet<Contents>,
    /// They stood soon when they were shown like this.
    cheap: HashSet<(Contents, Form, Way)>,
    drawing: bool,
    /// How long the page had worked when it was asked last.
    worked: Option<Duration>,
}
impl State {
    /// Counts what the page has worked since the last time for all that is being drawn.
    fn count(&mut self, now: Option<Duration>) {
        let then = std::mem::replace(&mut self.worked, now);
        // Another page begins anew.
        let Some(more) = now.zip(then).and_then(|(now, then)| now.checked_sub(then)) else {
            return;
        };
        // It may be the costly one beside it that is laid out again.
        if self.shown.iter().any(|s| s.costly()) && !jsr_engine::plant("desktop-neighbour-counted")
        {
            return;
        }
        for one in self.shown.iter_mut().filter(|s| !s.stands) {
            one.work += more;
        }
    }
}
impl Shown {
    /// Built from many parts, and laid out anew with whatever changes beside it.
    fn costly(&self) -> bool {
        (self.stands && self.stays() || self.left) && self.cost >= COSTLY
    }
    /// It is on the page for as long as its view, not only as long as its helper.
    fn stays(&self) -> bool {
        self.file.form == Form::Looks && !self.file.light && self.file.way != Way::Small
    }
    fn over(&self) -> bool {
        self.closed && self.stands && !self.stays() && !self.left
    }
}
/// The page is gone, and what is known of the reason.
#[derive(Debug, Default, PartialEq)]
pub struct Lost {
    /// The file that was, or may have been, too heavy.
    pub name: Option<String>,
    pub certain: bool,
    /// It had to be ended, and there was no file at all.
    pub unknown: bool,
}

pub struct Heavy {
    state: Mutex<State>,
    /// Told when something begins to be drawn, and when all of it stands.
    tell: Box<dyn Fn(bool) + Send + Sync>,
    /// How long the page has worked since it began, where that is known.
    worked: Box<dyn Fn() -> Option<Duration> + Send + Sync>,
}

impl Heavy {
    pub fn new(
        tell: impl Fn(bool) + Send + Sync + 'static,
        worked: impl Fn() -> Option<Duration> + Send + Sync + 'static,
    ) -> Self {
        Self {
            state: Mutex::default(),
            tell: Box::new(tell),
            worked: Box::new(worked),
        }
    }
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn changed(&self, mut state: MutexGuard<'_, State>) {
        let drawing = state.shown.iter().any(|s| !s.stands);
        if std::mem::replace(&mut state.drawing, drawing) != drawing {
            (self.tell)(drawing);
        }
    }

    /// The form the file was too heavy in, if any.
    pub fn known(&self, contents: &Contents) -> Option<Form> {
        self.lock()
            .heavy
            .get(contents)
            .copied()
            .filter(|_| !jsr_engine::plant("desktop-heavy-file-forgotten"))
    }
    /// It may have stopped the window: not shown as it looks where nobody asked for it.
    pub fn perhaps(&self, contents: &Contents) -> bool {
        self.lock().perhaps.contains(contents)
    }
    /// What a view is about to show. Nothing has been sent to the page yet.
    pub fn begins(&self, view: u32, file: Shows) {
        let mut state = self.lock();
        // The same view takes its file up again: what it cost is known.
        let had = |s: &Shown| s.view == view && s.file.contents == file.contents;
        let cost = state.shown.iter().find(|s| had(s)).map(|s| s.cost);
        state.shown.retain(|s| s.view != view || s.left);
        state.shown.insert(
            0,
            Shown {
                view,
                file,
                stands: true,
                closed: false,
                work: Duration::ZERO,
                cost: cost.unwrap_or_default(),
                stood: 0,
                beside: false,
                left: false,
            },
        );
    }
    /// The page was sent something for this view.
    pub fn sent(&self, view: u32) {
        let mut state = self.lock();
        if let Some(at) = state.shown.iter().position(|s| s.view == view && !s.left) {
            let mut one = state.shown.remove(at);
            if std::mem::take(&mut one.stands) {
                state.count((self.worked)());
                one.work = Duration::ZERO;
            }
            state.shown.push(one);
        }
        self.changed(state);
    }
    /// All of it that was sent stands on the screen.
    /// `held`: the longest that the window stood still for it.
    pub fn stands(&self, view: u32, held: Duration) {
        let mut state = self.lock();
        let at = state.shown.iter().position(|s| s.view == view && !s.stands);
        if let Some(at) = at {
            let now = (self.worked)();
            state.count(now);
            let beside = state.shown.iter().any(|s| s.costly());
            let one = &mut state.shown[at];
            one.stands = true;
            one.stood += 1;
            one.beside |= beside || now.is_none();
            // Work in many short turns holds nothing up, and a busy computer makes every turn long.
            one.cost = one.cost.max(one.work.min(held));
            // The page is quick again: nothing of those is left in it.
            if held < COSTLY / 4 {
                state.shown.retain(|s| !s.left);
            }
        }
        let over: Vec<_> = state.shown.extract_if(.., |s| s.over()).collect();
        state.proved(&over);
        self.changed(state);
    }
    /// The page gives its helper back as soon as it has everything, before it draws.
    /// `gone`: with it goes what the page showed of the file.
    pub fn closed(&self, view: u32, gone: bool) {
        let mut state = self.lock();
        let own = |s: &Shown| s.view == view && !s.left;
        if let Some(at) = state.shown.iter().position(own) {
            state.shown[at].closed = true;
            if gone {
                if !state.shown[at].stands {
                    state.count((self.worked)());
                }
                let mut one = state.shown.remove(at);
                state.proved([&one]);
                if !one.stands {
                    one.cost = one.cost.max(one.work);
                }
                (one.left, one.stands) = (true, true);
                if one.costly() && !one.file.light {
                    state.shown.insert(0, one);
                }
            }
        }
        let forgets = jsr_engine::plant("desktop-heavy-file-gone-when-closed");
        let over: Vec<_> = state.shown.extract_if(.., |s| s.over()).collect();
        state.proved(&over);
        state.shown.retain(|s| s.left || !(s.closed && forgets));
        self.changed(state);
    }
    /// The page was asked to come again: nothing stands any more, and nothing is held against a file.
    pub fn anew(&self) {
        let mut state = self.lock();
        state.shown.clear();
        state.worked = None;
        self.changed(state);
    }
    /// The page is gone. `ended`: because it did not answer or grew too large.
    pub fn lost(&self, ended: bool) -> Lost {
        let mut state = self.lock();
        let shown = std::mem::take(&mut state.shown);
        state.worked = None;
        let lost = state.blame(&shown, ended);
        self.changed(state);
        lost
    }
}

impl State {
    /// They were shown and are over: those that stood soon are not meant as long as there is another.
    fn proved<'a>(&mut self, over: impl IntoIterator<Item = &'a Shown>) {
        for one in over {
            // First comes only how many pages it has.
            let whole = one.stood > u32::from(one.file.way == Way::Front);
            if !one.stands || one.beside || one.cost >= COSTLY || !whole {
                continue;
            }
            let file = &one.file;
            self.cheap.insert((file.contents, file.form, file.way));
            if file.way == Way::Front && file.form == Form::Looks {
                self.perhaps.remove(&file.contents);
            }
        }
    }
    fn blame(&mut self, shown: &[Shown], ended: bool) -> Lost {
        let named = |one: &Shown, certain| Lost {
            name: Some(one.file.name.clone()),
            certain,
            unknown: false,
        };
        let (mut may, sure) = suspects(shown, ended);
        self.proved(
            shown
                .iter()
                .filter(|s| s.stands && !s.left && may.iter().all(|m| m.view != s.view)),
        );
        // What stands and cost much may have stopped the page once more, whatever else is drawn.
        let costly: Vec<_> = shown
            .iter()
            .filter(|s| s.costly() && may.iter().all(|m| m.file.contents != s.file.contents))
            .collect();
        let untried = |all: &HashSet<Contents>, s: &Shown| !all.contains(&s.file.contents);
        let most = costly.iter().filter(|s| untried(&self.perhaps, s));
        if let Some(most) = most.max_by_key(|s| s.cost)
            && !jsr_engine::plant("desktop-costly-neighbour-spared")
        {
            self.perhaps.extend(costly.iter().map(|s| s.file.contents));
            return named(most, false);
        }
        // Those that stood soon before are not meant while there is another.
        let new = |s: &&Shown| {
            let file = &s.file;
            !self.cheap.contains(&(file.contents, file.form, file.way))
        };
        if may.iter().any(new) {
            may.retain(new);
        }
        let Some(last) = may.last() else {
            return Lost {
                unknown: ended,
                ..Lost::default()
            };
        };
        let one = may.iter().all(|s| s.file.contents == last.file.contents);
        let again = !may.iter().any(|s| untried(&self.perhaps, s));
        if one && sure && costly.is_empty()
            || again && !last.file.light
            || jsr_engine::plant("desktop-neighbour-blamed")
        {
            let form = self.heavy.entry(last.file.contents);
            let form = form.or_insert(last.file.form);
            *form = last.file.form.max(*form);
            return named(last, true);
        }
        if last.file.light {
            return Lost {
                unknown: true,
                ..Lost::default()
            };
        }
        self.perhaps.extend(may.iter().map(|s| s.file.contents));
        if one {
            named(last, false)
        } else {
            Lost::default()
        }
    }
}

/// Those that may have been the reason, the likeliest last, and whether one alone is it for sure.
fn suspects(shown: &[Shown], ended: bool) -> (Vec<&Shown>, bool) {
    for light in [false, true] {
        let drawn = shown.iter().filter(|s| !s.stands && s.file.light == light);
        let drawn: Vec<_> = drawn.collect();
        if !drawn.is_empty() {
            return (drawn, true);
        }
    }
    if !ended {
        return (Vec::new(), false);
    }
    // It was scrolled or enlarged: the one that had something to draw last.
    let here = shown.iter().filter(|s| !s.left);
    let own = here.clone().filter(|s| !s.file.light).count();
    let last = here.rev().find(|s| !s.file.light || own == 0);
    (last.into_iter().collect(), own.max(1) == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicU32, AtomicU64, Ordering},
    };
    const DECK: Contents = [1; 32];
    const PAGE: Contents = [2; 32];
    const SCAN: Contents = [3; 32];
    const LONG: Duration = Duration::from_secs(99);
    /// A page whose work is told by the test, in thousandths of a second.
    struct Desk {
        heavy: Heavy,
        worked: Arc<AtomicU64>,
    }
    impl std::ops::Deref for Desk {
        type Target = Heavy;
        fn deref(&self) -> &Heavy {
            &self.heavy
        }
    }
    impl Desk {
        fn new() -> Self {
            let worked = Arc::new(AtomicU64::new(0));
            let now = worked.clone();
            let told = move || Some(Duration::from_millis(now.load(Ordering::Relaxed)));
            Self {
                heavy: Heavy::new(|_| {}, told),
                worked,
            }
        }
        fn begin(&self, view: u32, contents: Contents, form: Form, way: Way) {
            let shows = Shows {
                contents,
                name: name(contents).into(),
                form,
                light: contents == SCAN,
                way,
            };
            self.begins(view, shows);
        }
        fn work(&self, ms: u64) {
            self.worked.fetch_add(ms, Ordering::Relaxed);
        }
        /// Sent, worked at for so long, and it stands.
        fn draw(&self, view: u32, ms: u64) {
            self.sent(view);
            self.work(ms);
            self.stands(view, LONG);
        }
    }
    fn name(contents: Contents) -> &'static str {
        match contents {
            DECK => "deck",
            PAGE => "page",
            _ => "scan",
        }
    }
    fn blamed(contents: Contents, certain: bool) -> Lost {
        Lost {
            name: Some(name(contents).into()),
            certain,
            unknown: false,
        }
    }

    #[test]
    fn the_file_that_was_being_drawn_is_shown_as_words_and_then_not_at_all() {
        let h = Desk::new();
        h.begin(1, PAGE, Form::Looks, Way::Card);
        h.begin(2, DECK, Form::Looks, Way::Small);
        h.draw(1, 10);
        h.sent(2);
        // Its helper went back before the page painted it.
        h.closed(2, false);
        assert_eq!(h.lost(true), blamed(DECK, true));
        assert_eq!(h.known(&DECK), Some(Form::Looks));
        assert_eq!(h.known(&PAGE), None, "that one stood");
        h.begin(3, DECK, Form::Words, Way::Front);
        h.sent(3);
        h.lost(true);
        assert_eq!(h.known(&DECK), Some(Form::Words));
        h.begin(4, DECK, Form::Looks, Way::Front);
        h.sent(4);
        h.lost(true);
        assert_eq!(h.known(&DECK), Some(Form::Words), "it does not get lighter");
    }
    #[test]
    fn a_page_drawn_as_a_picture_is_not_blamed_for_another_file() {
        let h = Desk::new();
        h.begin(1, SCAN, Form::Looks, Way::Front);
        h.begin(2, DECK, Form::Looks, Way::Front);
        h.sent(2);
        h.sent(1);
        assert_eq!(h.lost(true), blamed(DECK, true));
        assert_eq!((h.known(&SCAN), h.known(&DECK)), (None, Some(Form::Looks)));
        h.begin(1, SCAN, Form::Looks, Way::Front);
        h.sent(1);
        assert_eq!(h.lost(true), blamed(SCAN, true));
    }
    #[test]
    fn when_nothing_is_drawn_the_one_used_last_is_meant() {
        let h = Desk::new();
        h.begin(1, PAGE, Form::Looks, Way::Front);
        h.draw(1, 10);
        // The page ended by itself while everything stood: nobody knows why.
        assert_eq!(h.lost(false), Lost::default());
        h.begin(1, PAGE, Form::Looks, Way::Front);
        h.draw(1, 10);
        assert_eq!(h.lost(true), blamed(PAGE, true));
        // With another beside it that is not certain.
        let h = Desk::new();
        h.begin(1, PAGE, Form::Looks, Way::Front);
        h.begin(2, DECK, Form::Looks, Way::Front);
        h.draw(1, 10);
        h.draw(2, 10);
        assert_eq!(h.lost(true), blamed(DECK, false));
        assert_eq!((h.known(&PAGE), h.known(&DECK)), (None, None));
        h.begin(3, DECK, Form::Words, Way::Small);
        h.sent(3);
        h.closed(3, false);
        h.stands(3, LONG);
        assert!(h.lost(true).unknown, "no file can be named");
    }
    #[test]
    fn an_ordinary_file_is_not_blamed_for_a_costly_one_beside_it() {
        let h = Desk::new();
        h.begin(1, DECK, Form::Looks, Way::Card);
        h.draw(1, 2000);
        // Its helper has long gone; the card still stands.
        h.closed(1, false);
        h.begin(2, PAGE, Form::Looks, Way::Front);
        h.sent(2);
        h.work(6000);
        assert_eq!(h.lost(true), blamed(DECK, false));
        assert_eq!((h.known(&PAGE), h.known(&DECK)), (None, None));
        assert_eq!((h.perhaps(&PAGE), h.perhaps(&DECK)), (false, true));
        // Opened again it is shown as it looks; if the page stops now, it was that one after all.
        h.begin(3, PAGE, Form::Looks, Way::Front);
        h.sent(3);
        assert_eq!(h.lost(true), blamed(PAGE, true));
    }
    #[test]
    fn what_was_just_closed_may_still_hold_the_page() {
        for form in [Form::Looks, Form::Words] {
            let h = Desk::new();
            h.begin(1, DECK, form, Way::Front);
            h.draw(1, 2000);
            h.closed(1, true);
            h.begin(2, PAGE, Form::Looks, Way::Front);
            h.sent(2);
            assert_eq!(h.lost(true), blamed(DECK, false));
        }
        // Once the page was quick again, it is out of it.
        let h = Desk::new();
        h.begin(1, DECK, Form::Looks, Way::Front);
        h.draw(1, 2000);
        h.closed(1, true);
        h.begin(2, SCAN, Form::Looks, Way::Front);
        h.sent(2);
        h.stands(2, Duration::from_millis(20));
        h.begin(3, PAGE, Form::Looks, Way::Front);
        h.sent(3);
        assert_eq!(h.lost(true), blamed(PAGE, true));
    }
    #[test]
    fn of_two_costly_ones_the_costlier_is_named_and_both_stay_words_unless_opened() {
        let h = Desk::new();
        h.begin(1, DECK, Form::Looks, Way::Card);
        h.draw(1, 3000);
        h.begin(2, PAGE, Form::Looks, Way::Card);
        // Beside a costly one nobody knows what a file costs by itself.
        h.draw(2, 5000);
        h.begin(3, SCAN, Form::Looks, Way::Front);
        h.sent(3);
        assert_eq!(h.lost(true), blamed(DECK, false));
        assert!(h.perhaps(&DECK) && !h.perhaps(&PAGE));
        let h = Desk::new();
        for (view, contents) in [(1, DECK), (2, PAGE)] {
            h.begin(view, contents, Form::Looks, Way::Card);
            h.sent(view);
        }
        assert_eq!(h.lost(true), Lost::default(), "either of them");
        assert!(h.perhaps(&DECK) && h.perhaps(&PAGE));
        // Opened by the person and soon there: it was not the one.
        h.begin(3, PAGE, Form::Looks, Way::Front);
        h.draw(3, 5);
        h.draw(3, 40);
        h.closed(3, true);
        assert!(h.perhaps(&DECK) && !h.perhaps(&PAGE));
    }
    #[test]
    fn one_that_stood_soon_before_is_not_meant_while_there_is_another() {
        let h = Desk::new();
        h.begin(1, PAGE, Form::Looks, Way::Small);
        h.draw(1, 50);
        h.closed(1, false);
        h.begin(2, PAGE, Form::Looks, Way::Small);
        h.begin(3, DECK, Form::Looks, Way::Front);
        h.sent(3);
        h.sent(2);
        assert_eq!(h.lost(true), blamed(DECK, true));
        assert!(!h.perhaps(&PAGE));
    }
    #[test]
    fn work_in_many_short_turns_is_not_costly() {
        let h = Desk::new();
        h.begin(1, PAGE, Form::Looks, Way::Card);
        h.sent(1);
        h.work(9000);
        h.stands(1, Duration::from_millis(80));
        h.begin(2, DECK, Form::Looks, Way::Front);
        h.sent(2);
        assert_eq!(h.lost(true), blamed(DECK, true));
    }
    #[test]
    fn the_window_is_told_when_drawing_begins_and_ends() {
        let told = Arc::new(AtomicU32::new(0));
        let seen = told.clone();
        let tell = move |on| {
            seen.fetch_add(if on { 1 } else { 100 }, Ordering::Relaxed);
        };
        let h = Desk {
            heavy: Heavy::new(tell, || None),
            worked: Arc::default(),
        };
        let all = || told.load(Ordering::Relaxed);
        h.begin(1, PAGE, Form::Looks, Way::Front);
        assert_eq!(all(), 0);
        h.sent(1);
        h.sent(1);
        h.begin(2, DECK, Form::Looks, Way::Small);
        h.sent(2);
        h.stands(1, LONG);
        assert_eq!(all(), 1);
        h.closed(2, false);
        assert_eq!(all(), 1, "it is still being painted");
        h.stands(2, LONG);
        assert_eq!(all(), 101);
        h.sent(1);
        h.lost(false);
        assert_eq!(all(), 202);
        h.stands(9, LONG);
        assert_eq!(all(), 202);
    }
}
