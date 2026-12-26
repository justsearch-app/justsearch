//! What a person copies from the ground: the files of the cards they chose, as files, and words
//! for places that take only words. The page names cards, never a place on the disk; each is
//! looked at anew, and what can't be copied is said.
use super::{File, Looked, Shelf, State};
use crate::identity::Item;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Hands files and words to the clipboard, and tells whether they got there.
pub type Clip = Box<dyn Fn(&[PathBuf], &str, Box<dyn FnOnce(bool) + Send>) + Send>;

#[derive(Debug, Default)]
pub(super) struct Copying {
    files: Vec<PathBuf>,
    words: Vec<String>,
    /// Whether some of the words are more than the name of a file.
    text: bool,
    /// By what became of them.
    missing: Vec<(&'static str, String)>,
    /// Of a file left out of Search not even the name is told.
    left_out: usize,
}

impl Copying {
    /// `look` looks at a card's file now; `said` is the text of a mail that was found.
    pub fn of(
        cards: &[File],
        mut look: impl FnMut(&File) -> Looked,
        said: impl Fn(&Looked) -> Option<String>,
    ) -> Self {
        let mut copy = Self::default();
        for card in cards {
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
            copy.add(card, &now, place, &said);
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
            self.words.push(match german {
                true => format!("„{words}“ ({file}{page})"),
                false => format!("“{words}” ({file}{page})"),
            });
            self.text = true;
        } else if let Some(mail) = &card.kept.mail {
            let subject = super::mail::subject(mail);
            let subject = &*subject;
            // Never its mailbox in place of it.
            match said(now).filter(|_| !gone) {
                Some(text) => {
                    // A mail with a subject begins with it as it was read.
                    let named = text.trim().starts_with(subject);
                    self.words.push(match named {
                        true => text.trim().to_owned(),
                        false => format!("{subject}\n\n{}", text.trim()),
                    });
                    self.text = true;
                }
                None => self.missing.push((State::Gone.label(), subject.to_owned())),
            }
        } else if gone && !jsr_engine::plant("shelf-copy-passes-over-gone") {
            self.missing.push((now.state.label(), file.to_owned()));
        } else {
            match place.path() {
                Ok(path) if self.files.contains(&path) => {}
                Ok(path) => {
                    self.words.push(file.to_owned());
                    self.files.push(path);
                }
                Err(_) => self.missing.push((State::Gone.label(), file.to_owned())),
            }
        }
    }

    fn told(&self, ok: bool) -> Value {
        json!({"kind":"space","copied":{"ok":ok,"count":self.words.len(),"text":self.text,
            "missing":self.missing,"leftOut":self.left_out}})
    }

    pub fn hand_over(self, clip: &Clip, out: &super::Out) {
        // What was on the clipboard stays there if there is nothing to put in its place.
        if self.words.is_empty() && !jsr_engine::plant("shelf-copy-empties-the-clipboard") {
            return out(self.told(true));
        }
        let words = self.words.join(if self.text { "\n\n" } else { "\n" });
        let out = out.clone();
        let files = self.files.clone();
        clip(&files, &words, Box::new(move |ok| out(self.told(ok))));
    }
}

/// The words of a mail that was just found in its mailbox, as they were read.
fn said(programs: &Path, now: &Looked) -> Option<String> {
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
            cards.iter().filter_map(kept).cloned().collect()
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
            copy.words,
            [
                "Lease.pdf",
                "Changed since.txt",
                "“Kept words” (Notes.pdf, page 3)",
                "Swifts\n\nToday there were twenty."
            ]
        );
        let told = copy.told(true);
        assert_eq!(
            told["copied"]["missing"],
            json!([["gone", "Old.pdf"], ["gone", "(no subject)"]])
        );
        assert_eq!(told["copied"]["leftOut"], 1);
        assert!(!told.to_string().contains("Secret"));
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
            words: words.iter().map(|&w| w.to_owned()).collect(),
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
