//! The Spaces an assistant puts in front of the person: made once, later corrected by what
//! differs, in the same conversation or in another one.
use super::gathered::{self, Theirs};
use super::tools::{Failure, same, search_failure};
use jsr_api::SearchIndex;
use jsr_api::gather::{Draft, ShowRequest, lay_out};
use jsr_engine::plant;
use jsr_settings::spaces::{self, NoRoom, Space, Spaces, View};
use jsr_sys::Places;
use std::collections::{BTreeMap, BTreeSet};

/// Spaces of one conversation that are kept as they were asked for.
const MOST: usize = 8;

/// A Space of this conversation. What it holds is only ever taken from what is saved.
#[derive(Clone)]
struct Asked {
    title: String,
    /// The saved Space it stands for, and what that held.
    saved: Option<(u32, Holds)>,
    /// This conversation gave all that is in it, so it may give all of it anew.
    own: bool,
    /// As it was shown last, for what was taken out, with the mailboxes as they were then.
    last: Option<(Draft, BTreeMap<String, String>)>,
    /// What was refused for a slip, to go on from.
    waits: Option<Waits>,
}

#[derive(Clone)]
struct Waits {
    draft: Draft,
    /// It is all the Space is to hold, not only what differs.
    whole: bool,
    /// The mailboxes its mails are numbered in, with their contents then.
    mailboxes: BTreeMap<String, String>,
}

type DayAndNote = (Option<String>, String);

/// The page and the line a file opens at.
type At = Option<(Option<u32>, Option<u32>)>;

/// What a Space holds, whatever the window did with the places of its cards.
type Holds = Vec<(
    Vec<u8>,
    Vec<u8>,
    Option<String>,
    Option<DayAndNote>,
    String,
    At,
)>;

fn holds(space: &Space) -> Holds {
    let cards = space.files.iter().map(|kept| {
        let mut groups = space.groups.iter();
        let group = groups.find(|group| group.cards.contains(&kept.id));
        (
            kept.folder.0.clone(),
            kept.path.0.clone(),
            kept.mail.as_ref().map(|mail| mail.print.clone()),
            kept.said.clone().map(|said| (said.day, said.note)),
            group.map(|group| group.name.clone()).unwrap_or_default(),
            kept.view
                .as_ref()
                .filter(|_| !plant("show-page-lost-at-once"))
                .map(|view| (view.page, view.line)),
        )
    });
    let mut all: Holds = cards.collect();
    all.sort();
    all
}

type Read = (u64, Option<View>, Option<String>);

/// How far the person read each file, and which contents of it they saw.
fn read(space: &Space) -> Vec<Read> {
    let cards = space.files.iter();
    let read = cards.map(|kept| (kept.id, kept.view, kept.fingerprint.clone()));
    read.filter(|_| !plant("show-read-on-at-once")).collect()
}

/// How a Space stands. What is put there was worked out from this and from nothing older.
fn stands(space: &Space) -> (u32, bool, Holds, Vec<Read>) {
    (space.id, theirs(space), holds(space), read(space))
}

/// How many of these are not among those. Two mails can say the same and are still two.
fn more<T: PartialEq>(these: &[T], those: &[T]) -> usize {
    let mut left: Vec<&T> = those.iter().collect();
    let mut new = 0;
    for (nth, one) in these.iter().enumerate() {
        if plant("show-twins-counted-once") && these[..nth].contains(one) {
            continue;
        }
        match left.iter().position(|had| *had == one) {
            Some(at) => _ = left.swap_remove(at),
            None => new += 1,
        }
    }
    new
}

/// What each file is said to be, without its heading: a period can change its name by what is
/// added.
fn said(holds: &Holds) -> Vec<(File<'_>, Option<&DayAndNote>)> {
    let said = holds.iter().map(|(folder, path, mail, said, ..)| {
        let file = (folder.as_slice(), path.as_slice(), mail.as_deref());
        (file, said.as_ref())
    });
    said.collect()
}

type File<'a> = (&'a [u8], &'a [u8], Option<&'a str>);

fn files(holds: &Holds) -> Vec<File<'_>> {
    let files = holds.iter();
    files
        .map(|(folder, path, mail, ..)| (folder.as_slice(), path.as_slice(), mail.as_deref()))
        .collect()
}

/// What the window calls a Space the person gave no name.
pub(super) const UNNAMED: &str = "Space";
/// So many Spaces are told beside a list.
const ABOUT: usize = 3;

#[derive(Default)]
pub(super) struct Arranged(Vec<Asked>);

impl Arranged {
    pub(super) fn show(
        &mut self,
        places: &Places,
        index: &SearchIndex,
        request: &ShowRequest,
        by: &str,
    ) -> Result<String, Failure> {
        // The person or another conversation can change the Space in between. Then it goes by that.
        for _ in 0..8 {
            let before = self.0.clone();
            if let Some(told) = self.once(places, index, request, by)? {
                return Ok(told);
            }
            self.0 = before;
        }
        Err(no_room(NoRoom::Moved))
    }

    /// None when the Space was changed while this was worked out.
    fn once(
        &mut self,
        places: &Places,
        index: &SearchIndex,
        request: &ShowRequest,
        by: &str,
    ) -> Result<Option<String>, Failure> {
        let (asked, bad) = Draft::read(index, request).map_err(search_failure)?;
        let all = spaces::all(places).map_err(no_room)?;
        // What this conversation asked for under this very title comes before a Space whose title
        // is only like it.
        let known = self.0.iter().any(|had| {
            same(&had.title, &asked.title) && (had.waits.is_some() || had.saved.is_some())
        });
        let known = known && !plant("show-retry-goes-to-another");
        let title = match nearly(&all, &asked.title) {
            Some(name) if request.change && !known => name.to_owned(),
            _ => asked.title.clone(),
        };
        let had = self.0.iter().position(|had| same(&had.title, &title));
        let one = had.map(|n| &self.0[n]);
        let id = one.and_then(|had| had.saved.as_ref()).map(|(id, _)| *id);
        let now = current(&all, id, &title);
        // What is new in a Space that is the person's is added there, and nothing else done to it.
        let fresh = request.change && one.is_none_or(|had| had.waits.is_none());
        let persons_own = into(&all, now, &title).filter(|_| fresh && !plant("show-adds-beside"));
        // Kept for a next call it would be a correction, and those go beside the person's.
        if persons_own.is_some()
            && !bad.is_empty()
            && request.without.is_empty()
            && !plant("show-slip-adds-beside")
        {
            return Err(Failure::Arguments(gathered::slips_to_the_persons(&bad)));
        }
        if let Some(space) = persons_own.filter(|_| bad.is_empty() && asked.only_adds()) {
            let shown = lay_out(index, &asked.added()).map_err(search_failure)?;
            let heading = match by.trim() {
                "" if german(places) => "Hinzugefügt".to_owned(),
                by if german(places) => format!("Hinzugefügt von {by}"),
                "" => "Added".to_owned(),
                by => format!("Added by {by}"),
            };
            let more = shown.space(by);
            let still = |all: &Spaces| {
                all.spaces
                    .iter()
                    .any(|one| one.id == space.id && theirs(one))
            };
            match spaces::join(places, space.id, &more, &heading, still, random) {
                Err(NoRoom::Moved) => return Ok(None),
                Err(NoRoom::Cards) => return Err(full(space)),
                Err(why) => return Err(no_room(why)),
                // Of what is there already it says something else: that is a correction.
                Ok(joined) if joined.new == 0 && now.is_some() && asked.corrects() => {}
                Ok(joined) => return Ok(Some(gathered::joined(&joined, &shown))),
            }
        }
        let had = had.map(|n| self.0.remove(n));
        let mut persons = persons(&all, id, &title, now);
        let had = had.unwrap_or_else(|| Asked {
            title: title.clone(),
            saved: None,
            own: false,
            last: None,
            waits: None,
        });
        let nothing = request.change && had.waits.is_none() && bad.is_empty() && asked.is_same();
        let (draft, whole) = match had.waits.clone().filter(|_| request.change) {
            Some(mut waits) => {
                let now = waits.draft.mailboxes(index).map_err(search_failure)?;
                if now != waits.mailboxes && !plant("show-waiting-mail-by-old-number") {
                    self.keep(Asked { waits: None, ..had });
                    return Err(moved());
                }
                waits.draft.change(asked);
                (waits.draft, waits.whole)
            }
            None => (asked, !request.change),
        };
        // Who gives a whole Space anew asked for none of the person's, nor what one is called.
        if let Some(theirs) = persons.as_mut().filter(|_| whole) {
            theirs.title = theirs.title.take().filter(|name| same(name, &title));
        }
        let own = now.filter(|space| !theirs(space));
        // This conversation gave all that is in it, and nobody changed it since.
        let mine = own.is_some_and(|space| {
            let held = had.saved.as_ref().filter(|(id, _)| *id == space.id);
            (had.own || plant("show-corrected-is-own"))
                && held.is_some_and(|(_, held)| *held == holds(space))
        });
        if whole {
            if let Some(space) = own.filter(|_| !mine && !plant("show-over-an-earlier")) {
                // What waits was for a Space there was none of yet.
                let lost = had.waits.is_some();
                self.keep(Asked { waits: None, ..had });
                return Err(there(space, lost));
            }
        } else if now.is_none() {
            return Err(none(&all, &title, &self.0));
        }
        if !bad.is_empty() {
            // What was right need not be written again.
            let kept = !whole || draft.says();
            if kept {
                let mailboxes = draft.mailboxes(index).map_err(search_failure)?;
                let waits = Some(Waits {
                    draft,
                    whole,
                    mailboxes,
                });
                self.keep(Asked { waits, ..had });
            }
            let told = gathered::slips(&bad, kept, request.change);
            return Err(Failure::Arguments(told));
        }
        // A mail that was taken out by its number, and the mailbox was read again since.
        let mut renumbered = false;
        let full = match now {
            Some(space) if !whole => {
                let old = had.last.clone();
                let mut full = match old.clone().filter(|_| plant("show-old-draft-counts")) {
                    Some((old, _)) => old,
                    None => Draft::of(index, space).map_err(search_failure)?,
                };
                if let Some((old, then)) = old {
                    let now = old.mailboxes(index).map_err(search_failure)?;
                    renumbered = full.still_without(old, &then, &now);
                }
                full.change(draft);
                full
            }
            Some(space) if own.is_some() => {
                let mut draft = draft;
                draft.instead_of(Draft::of(index, space).map_err(search_failure)?);
                draft
            }
            _ => draft,
        };
        // The person can have taken the last card out of it.
        if let Some(space) = now.filter(|space| nothing && space.files.is_empty())
            && !plant("show-emptied-is-refused")
        {
            self.keep(had);
            return Ok(Some(gathered::emptied(&space.name, persons.as_ref())));
        }
        let shown = match lay_out(index, &full) {
            Ok(shown) => shown,
            Err(why) => {
                // A correction that can't be is as if it had not been said.
                let mailboxes = full.mailboxes(index).map_err(search_failure)?;
                let waits = Waits {
                    draft: full,
                    whole,
                    mailboxes,
                };
                let first = now.is_none() || plant("show-refusal-stays");
                let waits = if first { Some(waits) } else { had.waits };
                self.keep(Asked { waits, ..had });
                return Err(search_failure(why));
            }
        };
        if nothing {
            self.keep(had);
            return Ok(Some(gathered::held(&shown, persons.as_ref())));
        }
        let mut space = shown.space(by);
        space.id = own.map_or(0, |space| space.id);
        if let Some(of) = now.filter(|_| own.is_none()) {
            let first = before(&all, of).pop().unwrap_or(of);
            first.name.clone_into(&mut space.name);
        }
        if let (Some(made), Some(now)) = (&mut space.made, now) {
            let of = now.made.as_ref().and_then(|made| made.beside);
            made.beside = if own.is_some() { of } else { Some(now.id) };
        }
        let state = |all: &Spaces| current(all, id, &title).map(stands);
        let was = state(&all);
        let added = match spaces::add(places, &space, |all| state(all) == was, random) {
            Err(NoRoom::Moved) => return Ok(None),
            added => added.map_err(no_room)?,
        };
        let held = holds(&space);
        let differs = was.filter(|_| request.change);
        let differs = differs.map(|(_, _, had, _)| {
            let (now, before) = (files(&held), files(&had));
            let added = more(&now, &before);
            gathered::Differs {
                added,
                out: more(&before, &now),
                corrected: more(&said(&held), &said(&had)).saturating_sub(added),
            }
        });
        let mailboxes = full.mailboxes(index).map_err(search_failure)?;
        self.keep(Asked {
            title,
            saved: Some((added.id, held)),
            own: whole || mine && added.again,
            last: Some((full, mailboxes)),
            waits: None,
        });
        let mut told = gathered::shown(&shown, &added, differs, persons.as_ref());
        if renumbered {
            told.push_str("A mailbox was read again and its mails have other codes now, so a mail you took out of it before can be back. Take it out by the code it has now.\n");
        }
        Ok(Some(told))
    }

    fn keep(&mut self, one: Asked) {
        self.0.push(one);
        let old = self.0.len().saturating_sub(MOST);
        self.0.drain(..old);
    }
}

/// Whether the window speaks German: the heading over what is added stands there, for the person.
fn german(places: &Places) -> bool {
    use jsr_settings::window::{Spoken, read};
    let look = read(places).map(|(_, look)| look).unwrap_or_default();
    look.speaks(jsr_sys::shown_languages) == Spoken::De && !plant("language-heading-in-english")
}

fn theirs(space: &Space) -> bool {
    space.made.as_ref().is_none_or(|made| made.theirs)
}

/// What is to be told when the Space that is meant is the person's by now. `now`: the one that is
/// gone on with.
fn persons(all: &Spaces, id: Option<u32>, title: &str, now: Option<&Space>) -> Option<Theirs> {
    let now = now?;
    let space = if theirs(now) {
        now
    } else if same(&now.name, title) {
        // One of an assistant's own with this very title is the one that is meant.
        return None;
    } else {
        // Of those it goes back to the one of this title, for the person may ask for theirs where
        // this has long gone on beside it.
        let before = before(all, now);
        let named = before.iter().find(|space| same(&space.name, title));
        let first = before.iter().find(|space| Some(space.id) == id);
        // One between them can be gone since. Then only the title still leads to theirs.
        let mut titled = all.spaces.iter().filter(|space| theirs(space));
        let titled = titled.find(|space| same(&space.name, title));
        let titled = titled.filter(|_| !plant("show-theirs-lost-with-the-middle"));
        named.or(first).or(before.first()).copied().or(titled)?
    };
    let drew = !space.drawn.is_empty() || space.files.iter().any(|kept| !kept.drawn.is_empty());
    Some(Theirs {
        title: (theirs(now) || same(&space.name, title)).then(|| space.name.clone()),
        drew,
        linked: !space.links.is_empty(),
        beside: now.id != space.id,
    })
}

/// The Spaces this one was made beside, the next one first.
fn before<'a>(all: &'a Spaces, space: &'a Space) -> Vec<&'a Space> {
    let mut before = Vec::new();
    let mut at = space;
    for _ in &all.spaces {
        let of = at.made.as_ref().and_then(|made| made.beside);
        match all.spaces.iter().find(|one| Some(one.id) == of) {
            Some(one) => at = one,
            None => break,
        }
        before.push(at);
    }
    before
}

/// The saved Space that is meant: the one with this number, or an assistant's of this title.
fn meant<'a>(all: &'a Spaces, id: Option<u32>, title: &str) -> Option<&'a Space> {
    let by_id = all.spaces.iter().find(|space| Some(space.id) == id);
    let of = |space: &&Space| space.made.is_some() && same(&space.name, title);
    let mut named = all.spaces.iter().filter(of);
    let untouched = named.clone().find(|space| !theirs(space));
    by_id.or(untouched).or_else(|| named.next())
}

/// The Space of the person's that is added to: of those this goes back to the one of this very
/// title, or the one they changed. One they made themselves only by its very title.
fn into<'a>(all: &'a Spaces, now: Option<&'a Space>, title: &str) -> Option<&'a Space> {
    let called = |space: &Space| !space.name.is_empty() && same(&space.name, title);
    let Some(now) = now else {
        let own = all.spaces.iter().filter(|space| space.made.is_none());
        // The one without a name is called so in the window.
        let nameless = |space: &&Space| space.name.is_empty() && same(UNNAMED, title);
        let mut named = own.clone().filter(|space| called(space));
        return named.next().or_else(|| own.clone().find(nameless));
    };
    if !theirs(now) && called(now) {
        return None;
    }
    let mut before = before(all, now).into_iter();
    let named = before.find(|space| theirs(space) && called(space));
    let now = Some(now).filter(|space| theirs(space));
    now.filter(|space| called(space)).or(named).or(now)
}

fn full(space: &Space) -> Failure {
    Failure::Arguments(format!(
        "nothing was added: that Space is the person's and holds {} already, a Space holds {}. Give fewer files, or make a Space of its own with another title",
        gathered::cards(space.files.len()),
        spaces::FILES
    ))
}

/// Once the person changed the one that is meant, what was made beside it since goes on from there.
fn current<'a>(all: &'a Spaces, id: Option<u32>, title: &str) -> Option<&'a Space> {
    let mut space = meant(all, id, title)?;
    // As many steps as there are Spaces, should they ever point in a ring.
    for _ in &all.spaces {
        let beside = |one: &&Space| {
            let made = one.made.as_ref();
            made.is_some_and(|made| made.beside == Some(space.id))
                && !plant("show-beside-forgotten")
        };
        match all.spaces.iter().rfind(beside).filter(|_| theirs(space)) {
            Some(next) => space = next,
            None => break,
        }
    }
    Some(space)
}

/// All words of `part` stand in `whole`.
fn within(part: &str, whole: &str) -> bool {
    let words = |text: &str| -> BTreeSet<String> {
        let words = text.split(|c: char| !c.is_alphanumeric());
        let words = words.filter(|word| !word.is_empty());
        words.map(str::to_lowercase).collect()
    };
    let part = words(part);
    !part.is_empty() && part.is_subset(&words(whole))
}

/// The Spaces of assistants that are about one of these names, with the number of their cards.
/// The person's own are not told.
pub(super) fn about(places: &Places, names: &[String]) -> Vec<(String, usize)> {
    let all = spaces::all(places).unwrap_or_default();
    let mut found: Vec<&Space> = Vec::new();
    for space in all.spaces.iter().filter(|space| space.made.is_some()) {
        let like = |name: &String| within(name, &space.name) || within(&space.name, name);
        if names.iter().any(like)
            && let Some(now) = current(&all, Some(space.id), &space.name)
            && found.iter().all(|had| had.id != now.id)
            && !plant("gather-silent-about-spaces")
        {
            found.push(now);
        }
    }
    let found = found.into_iter().take(ABOUT);
    found
        .map(|space| (space.name.clone(), space.files.len()))
        .collect()
}

/// Who asks for "Harbour Clinic" means the one Space "Harbour Clinic 2025" when no other has
/// either title. The answer says which it was.
fn nearly<'a>(all: &'a Spaces, title: &str) -> Option<&'a str> {
    if all.spaces.iter().any(|space| same(&space.name, title)) || plant("show-title-to-the-letter")
    {
        return None;
    }
    // Who says more than its title, such as another year, can mean one that is not there.
    let near = |space: &&Space| {
        let longer = plant("show-longer-title-is-like") && within(&space.name, title);
        space.made.is_some() && (within(title, &space.name) || longer)
    };
    // What stands beside the person's own is not another one.
    let near = all.spaces.iter().filter(near);
    let mut near = near.filter_map(|space| current(all, Some(space.id), title));
    let one = near.next()?;
    near.all(|space| space.id == one.id).then_some(&one.name)
}

/// The mails of what waited can't be told any more.
fn moved() -> Failure {
    Failure::Arguments(
        "nothing was changed: the mailbox was read again since, and its mails have other codes now. Nothing of the refused request is kept. Take the codes from gather or search again and give all of it".into(),
    )
}

fn there(space: &Space, lost: bool) -> Failure {
    let lost = if lost {
        ". Nothing of the refused request is kept"
    } else {
        ""
    };
    Failure::Arguments(format!(
        "nothing was changed: JustSearch has the Space {:?} with {} from before, and this would take their place. To add to it, correct it or take something out, call show again with this title, change true and only what differs. This title and change true alone list what it holds. For a new Space give another title{lost}",
        space.name,
        gathered::cards(space.files.len())
    ))
}

/// There is none to correct. The person's own are not named. The title of one they changed can be
/// theirs by now, and what was made beside it took that title over: those are only counted, but for
/// a title that was said in this conversation.
fn none(all: &Spaces, title: &str, said: &[Asked]) -> Failure {
    let told = |space: &Space| {
        let made = space.made.as_ref();
        made.is_some_and(|made| !made.theirs && made.beside.is_none())
            || said.iter().any(|had| same(&had.title, &space.name))
            || plant("show-tells-the-persons-title")
    };
    let made = all.spaces.iter().filter(|space| space.made.is_some());
    let (named, counted): (Vec<_>, Vec<_>) = made.partition(|space| told(space));
    let mut others: Vec<String> = named
        .iter()
        .map(|space| format!("{:?}", space.name))
        .collect();
    match counted.len() {
        0 => {}
        1 => others.push("1 whose title can be the person's own".into()),
        n => others.push(format!("{n} whose titles can be the person's own")),
    }
    let others = match others.is_empty() {
        true => "there is none".to_owned(),
        false => format!("there are: {}", others.join(", ")),
    };
    Failure::Arguments(format!(
        "no assistant made a Space {title:?}, so there is nothing to change. To one the person made, files can only be added, by its exact title with change true and those files alone. Of those made by assistants {others}. To make a new one, leave change out and give everything that belongs"
    ))
}

fn random() -> u64 {
    let mut bytes = [0; 8];
    // Without the system's random numbers the clock tells them apart; none is given twice.
    if getrandom::getrandom(&mut bytes).is_err() {
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        bytes = (time.map_or(0, |time| time.as_nanos()) as u64).to_le_bytes();
    }
    u64::from_le_bytes(bytes)
}

fn no_room(why: NoRoom) -> Failure {
    let say = |text: &str| Failure::Engine(text.into());
    match why {
        NoRoom::Spaces => say(
            "There are 32 Spaces already. Ask the person to remove one, or use the title of one you made before.",
        ),
        NoRoom::Cards => say("The person's Spaces are full. Ask them to remove one."),
        NoRoom::Damaged => say(
            "The saved Spaces can't be read, so nothing was added. Ask the person to open JustSearch, which says more.",
        ),
        NoRoom::Moved => say(
            "The Space is being changed elsewhere just now. Nothing was changed. Call show again.",
        ),
        NoRoom::Saving(spaces::Refused::Newer) => {
            say("The person uses a newer JustSearch than this one. Start the connection again.")
        }
        NoRoom::Saving(_) => say("The Space could not be saved. Nothing was changed."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsr_settings::spaces::{Bytes, Form, Kept, Spot};

    #[test]
    fn one_who_reads_on_while_a_correction_is_worked_out_is_not_set_back() {
        let view = |line, top| View {
            v: 1,
            form: Form::Text,
            page: None,
            line: Some(line),
            column: None,
            top,
            zoom: 0.,
        };
        let file = Kept {
            id: 4,
            folder: Bytes(b"/docs".to_vec()),
            path: Bytes(b"letter.txt".to_vec()),
            fingerprint: Some("a1".repeat(32)),
            size: 30,
            mtime: 1,
            view: Some(view(2, 0.)),
            spot: Spot {
                x: 0,
                y: 0,
                w: 200,
                h: 200,
                own: false,
            },
            passage: None,
            said: None,
            mail: None,
            drawn: Vec::new(),
            face: None,
        };
        let mut space = Spaces::default().spaces.remove(0);
        space.files = vec![file];
        let was = stands(&space);
        let mut moved = space.clone();
        moved.files[0].spot.x += 40;
        assert_eq!(stands(&moved), was, "a card in another place is no reason");
        let mut further = space.clone();
        further.files[0].view = Some(view(2, 0.4));
        assert_ne!(stands(&further), was);
        space.files[0].fingerprint = Some("b2".repeat(32));
        assert_ne!(stands(&space), was);
    }
}
