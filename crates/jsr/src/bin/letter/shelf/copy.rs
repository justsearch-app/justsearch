//! What a person copies from the ground: the files of the cards they chose, as files, and words
//! for places that take only words. Of several cards the words are in the order of the Space: under
//! the headings of their groups, with the day and the notes of each. The page names cards, never a
//! place on the disk; each is looked at anew, and what can't be copied is said.
use super::{File, Looked, Shelf, State};
use crate::identity::Item;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Hands files and words to the clipboard, and tells whether they got there.
pub type Clip = Box<dyn Fn(&[PathBuf], &str, Box<dyn FnOnce(bool) + Send>) + Send>;

#[derive(Debug, Default)]
pub(super) struct Copying {
    files: Vec<PathBuf>,
    /// Each with the heading it stands under.
    words: Vec<(Option<String>, String)>,
    /// Whether some of the words are more than the name of a file.
    text: bool,
    /// How many of the words are those of a mail, and how many a passage of a file.
    mails: usize,
    passages: usize,
    /// By what became of them.
    missing: Vec<(&'static str, String)>,
    /// Of a file left out of Search not even the name is told.
    left_out: usize,
}

impl Copying {
    /// `look` looks at a card's file now; `said` is the text of a mail that was found.
    /// A heading comes with each card, where its group has one.
    pub fn of(
        cards: &[(Option<String>, File)],
        mut look: impl FnMut(&File) -> Looked,
        said: impl Fn(&Looked) -> Option<String>,
    ) -> Self {
        let mut copy = Self::default();
        let several = cards.len() > 1 && !jsr_engine::plant("shelf-copies-names-alone");
        for (heading, card) in in_groups(cards) {
            let now = look(card);
            let known = !jsr_engine::plant("shelf-copies-left-out");
            if now.state == State::LeftOut && known {
                copy.left_out += 1;
                continue;
            }
            let Some(place) = now.item.as_ref().or(card.item.as_ref()) else {
                copy.left_out += 1;
                continue;
            };
            let before = copy.words.len();
            copy.add(card, &now, place, &said);
            if let Some((under, words)) = copy.words.get_mut(before).filter(|_| several) {
                under.clone_from(heading);
                let beside = super::folder::beside(card, &now);
                if let Some(day) = beside.day {
                    *words += &format!(", {day}");
                }
                for note in beside.notes {
                    *words += &format!("\n{note}");
                }
            }
        }
        copy
    }

    fn add(
        &mut self,
        card: &File,
        now: &Looked,
        place: &Item,
        said: &impl Fn(&Looked) -> Option<String>,
    ) {
        let file = place.describe().ok();
        let file = file.as_ref().and_then(|place| place["name"].as_str());
        let file = file.unwrap_or_default();
        let gone = matches!(now.state, State::Gone | State::Away);
        if let Some(passage) = &card.kept.passage {
            // Its words are the person's own card, also when the file is gone.
            let german = crate::view::german();
            let page = passage.page.map_or(String::new(), |page| match german {
                true => format!(", Seite {page}"),
                false => format!(", page {page}"),
            });
            let words = &passage.words;
            let words = match german {
                true => format!("„{words}“ ({file}{page})"),
                false => format!("“{words}” ({file}{page})"),
            };
            self.words.push((None, words));
            self.text = true;
            self.passages += 1;
        } else if let Some(mail) = &card.kept.mail {
            let subject = super::mail::subject(mail);
            let subject = &*subject;
            // Never its mailbox in place of it.
            match said(now).filter(|_| !gone) {
                Some(text) => {
                    self.words.push((None, letter(subject, &text)));
                    self.text = true;
                    self.mails += 1;
                }
                None => self.missing.push((State::Gone.label(), subject.to_owned())),
            }
        } else if gone && !jsr_engine::plant("shelf-copy-passes-over-gone") {
            self.missing.push((now.state.label(), file.to_owned()));
        } else {
            match place.path() {
                Ok(path) if self.files.contains(&path) => {}
                Ok(path) => {
                    self.words.push((None, file.to_owned()));
                    self.files.push(path);
                }
                Err(_) => self.missing.push((State::Gone.label(), file.to_owned())),
            }
        }
    }

    /// All the words as one text.
    fn said(&self) -> String {
        let between = if self.text { "\n\n" } else { "\n" };
        let mut out = String::new();
        let mut last = &None;
        for (heading, words) in &self.words {
            let new = heading != last;
            if !out.is_empty() {
                out += if new { "\n\n" } else { between };
            }
            if let Some(heading) = heading.as_ref().filter(|_| new) {
                out += heading;
                out += between;
            }
            out += words;
            last = heading;
        }
        out
    }

    fn told(&self, ok: bool) -> Value {
        json!({"kind":"space","copied":{"ok":ok,"count":self.words.len(),
            "mails":self.mails,"passages":self.passages,"missing":self.missing,"leftOut":self.left_out}})
    }

    pub fn hand_over(self, clip: &Clip, out: &super::Out) {
        // What was on the clipboard stays there if there is nothing to put in its place.
        if self.words.is_empty() && !jsr_engine::plant("shelf-copy-empties-the-clipboard") {
            return out(self.told(true));
        }
        let words = self.said();
        let out = out.clone();
        let files = self.files.clone();
        clip(&files, &words, Box::new(move |ok| out(self.told(ok))));
    }
}

/// The cards of one group stand together: first those of none, then the groups as they are read.
fn in_groups(cards: &[(Option<String>, File)]) -> Vec<&(Option<String>, File)> {
    let first = |heading: &Option<String>| cards.iter().position(|(one, _)| one == heading);
    let mut out: Vec<_> = cards.iter().collect();
    if !jsr_engine::plant("shelf-copies-groups-mixed") {
        out.sort_by_cached_key(|(heading, _)| {
            let time = super::folder::by_time(heading.as_deref());
            (heading.is_some(), time, first(heading))
        });
    }
    out
}

/// A mail as words alone. With a subject it begins with it as it was read.
pub(super) fn letter(subject: &str, text: &str) -> String {
    let text = text.trim();
    match text.starts_with(subject) {
        true => text.to_owned(),
        false => format!("{subject}\n\n{text}"),
    }
}

/// The words of a mail that was just found in its mailbox, as they were read.
pub(super) fn said(programs: &Path, now: &Looked) -> Option<String> {
    let lines = now.now.as_ref()?.mail.as_ref()?.lines;
    let item = now.item.as_ref()?;
    let index = item.mine(programs).ok()?.open_recorded().ok()?;
    let mut request = item.request();
    request.window = Some(jsr_api::Window::Lines(lines.0, lines.1));
    let mut text = String::new();
    // A long mail comes in pieces.
    loop {
        let reading = jsr_api::read(&index, &request).ok()?;
        let piece = reading.piece?;
        if reading.changed_since == Some(true) {
            return None;
        }
        text += &piece.text;
        let Some((line, byte)) = piece.next.filter(|_| piece.clipped) else {
            return Some(text);
        };
        request.window = Some(jsr_api::Window::Lines(line, lines.1));
        request.from_byte = byte;
    }
}

impl Shelf {
    /// The cards of one Space that were named, copied as they are now.
    pub(super) fn copy(&self, programs: &Path, cards: &[u64], clip: &Clip, out: &super::Out) {
        let chosen: Vec<_> = {
            let board = self.board();
            let kept = |n| (board.files.get(n)).filter(|file: &&File| file.space.is_some());
            let heading = |file: &File| {
                let mut groups = board.groups.iter().map(|(_, group)| group);
                let group = groups.find(|group| group.cards.contains(&file.kept.id))?;
                Some(group.name.trim().to_owned()).filter(|name| !name.is_empty())
            };
            let files = cards.iter().filter_map(kept);
            files.map(|file| (heading(file), file.clone())).collect()
        };
        let mut opened = super::round::Opened::default();
        let look = |file: &File| super::look(programs, file, &self.0.silent, &mut opened, Some(0));
        Copying::of(&chosen, look, |now| said(programs, now)).hand_over(clip, out);
    }
}

#[cfg(test)]
mod tests {
    use super::super::mail::tests::{mailbox, stand};
    use super::super::tests::{item, keep, now, open, shown};
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn chosen_cards_are_copied_as_files_and_what_is_missing_is_said() {
        let mut board = open();
        let mut card = |path: &str| {
            let n = shown(&mut board, path, State::Same);
            assert!(keep(&mut board, n, 1).is_ok());
            board.files[&n].clone()
        };
        let mut cards: Vec<_> = [
            "Lease.pdf",
            "Changed since.txt",
            "Old.pdf",
            "Secret.pdf",
            "Lease.pdf",
            "Notes.pdf",
            "Inbox.mbox",
            "Inbox.mbox",
        ]
        .into_iter()
        .map(&mut card)
        .collect();
        cards[5].kept.passage = Some(jsr_settings::spaces::Passage {
            words: "Kept words".into(),
            before: String::new(),
            after: String::new(),
            page: Some(3),
            line: None,
        });
        cards[6].kept.mail = Some(stand(3, "Swifts", "a").mail);
        cards[7].kept.mail = Some(stand(4, "", "b").mail);
        let cards: Vec<_> = cards.into_iter().map(|card| (None, card)).collect();
        let look = |file: &File| {
            let name = String::from_utf8_lossy(&file.kept.path.0).into_owned();
            let state = match &*name {
                "Changed since.txt" => State::Waiting,
                "Old.pdf" => State::Gone,
                "Secret.pdf" => State::LeftOut,
                "Inbox.mbox" if file.kept.mail.as_ref().is_some_and(|m| m.number == 4) => {
                    State::Gone
                }
                _ => State::Same,
            };
            let mail = (name == "Inbox.mbox").then(|| mailbox(Some(stand(3, "Swifts", "a"))));
            Looked {
                state,
                // As the look itself: of a left-out file nothing is known any more.
                item: (state != State::LeftOut).then(|| item(&name)),
                old: None,
                now: (state == State::Same).then(|| mail.unwrap_or_else(|| now(None, 1, 1))),
            }
        };
        let said = |now: &Looked| {
            (now.now.as_ref()?.mail.as_ref()).map(|_| "Today there were twenty.\n".to_owned())
        };
        let copy = Copying::of(&cards, look, said);
        let names: Vec<_> = (copy.files.iter())
            .filter_map(|path| path.file_name()?.to_str())
            .collect();
        assert_eq!(names, ["Lease.pdf", "Changed since.txt"], "each file once");
        assert_eq!(
            copy.said(),
            "Lease.pdf\n\nChanged since.txt\n\n“Kept words” (Notes.pdf, page 3)\n\n\
             Swifts\n\nToday there were twenty."
        );
        let told = copy.told(true);
        let of = |what: &str| told["copied"][what].clone();
        assert_eq!(["count", "mails", "passages"].map(of), [4, 1, 1]);
        assert_eq!(
            told["copied"]["missing"],
            json!([["gone", "Old.pdf"], ["gone", "(no subject)"]])
        );
        assert_eq!(told["copied"]["leftOut"], 1);
        assert!(!told.to_string().contains("Secret"));
    }

    #[test]
    fn in_words_several_cards_come_with_their_headings_days_and_notes_and_one_alone_as_its_name() {
        let mut board = open();
        let mut card = |heading: Option<&str>, path: &str, day: Option<&str>, note: &str| {
            let n = shown(&mut board, path, State::Same);
            assert!(keep(&mut board, n, 1).is_ok());
            let mut file = board.files[&n].clone();
            file.kept.said = Some(jsr_settings::spaces::Said {
                day: day.map(str::to_owned),
                note: note.to_owned(),
            });
            (heading.map(str::to_owned), file)
        };
        // As they are read across the Space, the groups beside each other.
        let cards = [
            card(Some("Offers"), "Offer.pdf", None, ""),
            card(
                Some("Mar 2024"),
                "Lease.pdf",
                Some("2024-03-04"),
                "Ends in June",
            ),
            card(Some("Feb 2024"), "Letter.pdf", Some("2024-02"), ""),
            card(None, "Loose.pdf", None, ""),
            card(Some("Mar 2024"), "Bill.pdf", Some("2024-03-09"), ""),
        ];
        let look = |file: &File| Looked {
            state: State::Same,
            item: Some(item(&String::from_utf8_lossy(&file.kept.path.0))),
            old: None,
            now: Some(now(None, 1, 1)),
        };
        let copy = Copying::of(&cards, look, |_| None);
        assert_eq!(
            copy.said(),
            "Loose.pdf\n\nFeb 2024\nLetter.pdf, February 2024\n\n\
             Mar 2024\nLease.pdf, 4 March 2024\nEnds in June\nBill.pdf, 9 March 2024\n\n\
             Offers\nOffer.pdf"
        );
        assert_eq!((copy.files.len(), copy.words.len()), (5, 5));
        let one = Copying::of(&cards[1..2], look, |_| None);
        assert_eq!(one.said(), "Lease.pdf");
        // Passages without a file beside them come the same way; they are of no day of their own.
        let passages: Vec<_> = (cards.iter().take(3).enumerate())
            .map(|(n, (heading, card))| {
                let mut card = card.clone();
                card.kept.passage = Some(jsr_settings::spaces::Passage {
                    words: format!("Words {n}"),
                    before: String::new(),
                    after: String::new(),
                    page: (n == 0).then_some(2),
                    line: None,
                });
                (heading.clone(), card)
            })
            .collect();
        let copy = Copying::of(&passages, look, |_| None);
        assert_eq!(
            copy.said(),
            "Feb 2024\n\n“Words 2” (Letter.pdf)\n\n\
             Mar 2024\n\n“Words 1” (Lease.pdf)\nEnds in June\n\n\
             Offers\n\n“Words 0” (Offer.pdf, page 2)"
        );
        assert_eq!((copy.files.len(), copy.passages), (0, 3));
    }

    #[test]
    fn nothing_to_copy_leaves_the_clipboard_as_it_was() {
        let (told, handed) = (Arc::new(Mutex::new(vec![])), Arc::new(Mutex::new(0)));
        let (hear, count) = (told.clone(), handed.clone());
        let out: super::super::Out = Arc::new(move |data| {
            if let Ok(mut told) = hear.lock() {
                told.push(data);
            }
        });
        let clip: Clip = Box::new(move |_, _, done| {
            if let Ok(mut handed) = count.lock() {
                *handed += 1;
            }
            done(false);
        });
        let copy = |words: &[&str]| Copying {
            words: words.iter().map(|&w| (None, w.to_owned())).collect(),
            missing: vec![("gone", "Old.pdf".into())],
            ..Copying::default()
        };
        copy(&[]).hand_over(&clip, &out);
        assert_eq!(handed.lock().map(|n| *n).unwrap_or(9), 0);
        copy(&["a.pdf"]).hand_over(&clip, &out);
        assert_eq!(handed.lock().map(|n| *n).unwrap_or(9), 1);
        let told: Vec<_> = (told.lock().map(|told| told.clone()).unwrap_or_default())
            .iter()
            .map(|told| {
                (
                    told["copied"]["ok"].clone(),
                    told["copied"]["count"].clone(),
                )
            })
            .collect();
        assert_eq!(told, [(json!(true), json!(0)), (json!(false), json!(1))]);
    }
}
