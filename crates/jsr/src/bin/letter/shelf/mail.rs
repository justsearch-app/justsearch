//! One mail of a mailbox as a card of its own. It is known by its own text, not by its place in
//! the mailbox: other mails come and go beside it, and it stays that mail or it is gone.
use super::File;
use crate::identity::Item;
use jsr_api::{Reading, SearchIndex};
use jsr_engine::{MailSeen, MailsAsked, mail_name};
use jsr_settings::spaces::Mail;
use serde::Deserialize;
use serde_json::{Value, json};

/// The mail a person points at, a row of the results or the one an open view shows. Its print
/// never means another mail, however old the list is; its place in the mailbox soon does.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wish {
    pub print: String,
}

/// The mail as the index holds it now.
#[derive(Clone, Debug)]
pub(super) struct Stand {
    pub mail: Mail,
    /// Its first and last line among those of the mailbox.
    pub lines: (usize, usize),
}

impl Stand {
    /// What it says itself, without the lines that name it.
    pub fn own<'a>(&self, mailbox: &'a str) -> &'a str {
        let Some((mut text, ..)) = crate::reading::mail_text(mailbox, self.lines) else {
            return "";
        };
        let first = |text: &'a str| text.split_once('\n').unwrap_or((text, ""));
        let (line, rest) = first(text);
        if !self.mail.subject.is_empty() && mail_name(line) == self.mail.subject {
            text = rest;
        }
        let (line, rest) = first(text.trim_start_matches('\n'));
        if line.starts_with("From: ") || line.starts_with("Date: ") {
            text = rest;
        }
        text
    }
}

/// The mail this card is, or the one that was asked for; none rather than one like it.
pub(super) fn find(
    index: &SearchIndex,
    place: &Item,
    reading: &Reading,
    file: &File,
) -> Option<Stand> {
    let served = Item {
        version: reading.version.clone(),
        ..place.clone()
    };
    let seen = match (&file.wish, &file.kept.mail) {
        (Some(wish), _) => MailSeen {
            number: 1,
            subject: "",
            from: "",
            date: None,
            print: &wish.print,
            reader: "",
            same_file: false,
        },
        (None, Some(mail)) => MailSeen {
            number: mail.number,
            subject: &mail.subject,
            from: &mail.from,
            date: mail.date.as_deref(),
            print: &mail.print,
            reader: &mail.reader,
            same_file: file.kept.fingerprint.is_some()
                && file.kept.fingerprint == reading.fingerprint,
        },
        (None, None) => return None,
    };
    let asked = MailsAsked::Again(seen);
    let list = served.mails(index, asked).ok().flatten()?;
    let found = list.mails.into_iter().next()?;
    let mail = Mail {
        number: found.number,
        subject: mail_name(&found.subject),
        from: mail_name(&found.from),
        date: found.date,
        print: found.print,
        reader: list.reader,
    };
    // What could not be read again is never kept: it would stop every later save.
    mail.valid().then_some(Stand {
        mail,
        lines: found.lines,
    })
}

/// The mail that was asked for is not there: neither its mailbox nor the mail at its old place.
pub(super) fn tell_wish(told: &mut Value, wish: &Wish) {
    let mailbox = told["identity"].as_str().unwrap_or_default();
    told["identity"] = json!(format!("{mailbox}#{}", wish.print));
    told["name"] = json!(crate::view::told("This mail"));
    told["mail"] = json!({"print":wish.print,"subject":"","from":"","date":null,"line":null});
}

/// What a mail is called.
pub(super) fn subject(mail: &Mail) -> String {
    match &*mail.subject {
        "" => crate::view::told("(no subject)"),
        subject => subject.to_owned(),
    }
}

/// The card is called by its mail, and is another one than its mailbox and the mails beside it.
pub(super) fn tell(told: &mut Value, mail: &Mail, stand: Option<&Stand>) {
    let mailbox = told["identity"].as_str().unwrap_or_default();
    let own = match jsr_engine::plant("shelf-mail-called-by-its-number") {
        true => mail.number.to_string(),
        false => mail.print.clone(),
    };
    told["identity"] = json!(format!("{mailbox}#{own}"));
    told["name"] = json!(subject(mail));
    told["mail"] = json!({"print":mail.print,"subject":mail.subject,"from":mail.from,
        "date":mail.date,"line":stand.map(|stand| stand.lines.0)});
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::tests::{handle, item, keep, now, open, shown};
    use super::super::{Action, Board, Looked, Now, State, judge, told};
    use super::*;

    pub(in crate::shelf) fn stand(number: u64, subject: &str, print: &str) -> Stand {
        Stand {
            mail: Mail {
                number,
                subject: subject.into(),
                from: "Anna Beispiel <anna@example.org>".into(),
                date: Some("2026-03-02".into()),
                print: print.repeat(32),
                reader: "mbox 3".into(),
            },
            lines: (number as usize * 10, number as usize * 10 + 5),
        }
    }

    pub(in crate::shelf) fn mailbox(stand: Option<Stand>) -> Now {
        Now {
            kind: "mbox".into(),
            mail: stand,
            ..now(Some("a1"), 2048, 5)
        }
    }

    fn found(state: State, stand: Option<Stand>) -> Looked {
        Looked {
            item: Some(item("Mail/Inbox.mbox")),
            now: Some(mailbox(stand)),
            ..state.into()
        }
    }

    /// A row of the results opened at one mail, and what the look found of it.
    pub(in crate::shelf) fn opened(board: &mut Board, stand: Stand) -> u64 {
        board.show(7, item("Mail/Inbox.mbox"));
        let (n, turn) = board.looks.pop_back().unwrap_or_default();
        let wish = json!({"print":stand.mail.print});
        if let Some(file) = board.files.get_mut(&n) {
            file.wish = serde_json::from_value(wish).ok();
            assert!(file.wish.is_some());
        }
        let looked = found(State::Same, Some(stand));
        assert!(board.looked(n, turn, looked).is_some());
        n
    }

    #[test]
    fn two_mails_of_one_mailbox_are_two_cards_and_taking_one_out_leaves_the_other() {
        let mut board = open();
        let whole = shown(&mut board, "Mail/Inbox.mbox", State::Same);
        let a = opened(&mut board, stand(1, "Swifts", "b1"));
        let b = opened(&mut board, stand(2, "", "b2"));
        for n in [whole, a, b] {
            assert!(keep(&mut board, n, 1).is_ok());
        }
        let saved = board.spaces();
        assert!(board.files[&whole].kept.mail.is_none(), "as it always was");
        let of = |n: u64| told(n, &board.files[&n]);
        let names: Vec<_> = [a, b].map(|n| of(n)["name"].clone()).to_vec();
        assert_eq!(names, ["Swifts", "(no subject)"]);
        let mail = &of(a)["mail"];
        assert_eq!(
            (&mail["from"], &mail["date"], &mail["line"]),
            (
                &json!("Anna Beispiel <anna@example.org>"),
                &json!("2026-03-02"),
                &json!(10)
            )
        );
        let ids = [whole, a, b].map(|n| of(n)["identity"].clone());
        assert!(ids[0] != ids[1] && ids[0] != ids[2] && ids[1] != ids[2]);
        assert_eq!(
            ids[1],
            json!(format!(
                "{}#{}",
                ids[0].as_str().unwrap_or_default(),
                "b1".repeat(32)
            ))
        );
        assert!(board.change(Action::TakeOut { handle: handle(a) }).is_ok());
        let left = board.spaces().spaces[0].files.clone();
        assert_eq!(
            left,
            [
                saved.spaces[0].files[0].clone(),
                saved.spaces[0].files[2].clone()
            ]
        );
    }

    #[test]
    fn a_kept_mail_is_never_its_mailbox_or_the_mail_at_its_old_place() {
        let mut board = open();
        let n = opened(&mut board, stand(4, "Swifts", "b1"));
        assert!(keep(&mut board, n, 1).is_ok());
        let kept = board.files[&n].kept.clone();
        let look = |disk, stand: Option<Stand>| {
            let held = Some(((mailbox(stand), Some("v2".into())), "view-2"));
            judge(&kept, item("Mail/Inbox.mbox"), Ok(disk), held, None)
        };
        // Another mail went out before it, and one came that is not read yet.
        for disk in [(2048, 5), (4096, 9)] {
            let looked = look(disk, Some(stand(3, "Swifts", "b1")));
            assert_eq!(looked.state, State::Same);
        }
        let looked = look((2048, 5), None);
        assert_eq!(looked.state, State::Gone);
        assert!(looked.now.is_none(), "nothing of the mailbox");
        let looked = look((4096, 9), None);
        assert_eq!(
            looked.state,
            State::Waiting,
            "it may be in what is not read yet"
        );
        // Gone, it still says which mail it was, and is no mail that has its number now.
        assert!(board.files[&n].now.is_some());
        board.look(n);
        let turn = board.looks.pop_back().unwrap_or_default().1;
        let gone = look((2048, 5), None);
        let told = board.looked(n, turn, gone).unwrap_or_default();
        let file = &told["file"];
        assert_eq!(
            (&file["name"], &file["state"]),
            (&json!("Swifts"), &json!("gone"))
        );
        let own = file["identity"].to_string();
        assert!(own.contains("#b1b1") && !own.contains("#4"), "{own}");
    }

    #[test]
    fn a_mail_found_again_is_known_as_it_is_now_and_looking_saves_nothing() {
        let mut board = open();
        let n = opened(&mut board, stand(2, "Swifts", "b1"));
        assert!(keep(&mut board, n, 1).is_ok());
        board.dirty = None;
        // One before it went out, and an update of JustSearch reads mailboxes now.
        let mut new = stand(1, "Swifts", "b1");
        new.mail.reader = "mbox 4".into();
        let mut looked = found(State::Same, Some(new.clone()));
        if let Some(now) = &mut looked.now {
            (now.fingerprint, now.size, now.mtime) = (Some("c3".repeat(32)), 1024, 9);
        }
        board.look(n);
        let turn = board.looks.pop_back().unwrap_or_default().1;
        assert!(board.looked(n, turn, looked).is_some());
        let kept = &board.files[&n].kept;
        assert_eq!(kept.mail.as_ref(), Some(&new.mail));
        assert_eq!(kept.fingerprint, Some("c3".repeat(32)));
        assert_eq!((kept.size, kept.mtime), (1024, 9));
        assert!(board.dirty.is_none(), "with the next save there is anyway");
        assert_eq!(board.spaces().spaces[0].files[0], *kept);
        // Not there, nothing takes its place.
        board.look(n);
        let turn = board.looks.pop_back().unwrap_or_default().1;
        assert!(board.looked(n, turn, State::Gone.into()).is_some());
        assert_eq!(board.files[&n].kept.mail.as_ref(), Some(&new.mail));
    }

    #[test]
    fn a_mail_asked_for_that_is_not_there_is_not_its_mailbox_and_is_not_kept() {
        let mut board = open();
        board.show(7, item("Mail/Inbox.mbox"));
        let (n, turn) = board.looks.pop_back().unwrap_or_default();
        if let Some(file) = board.files.get_mut(&n) {
            file.wish = Some(Wish {
                print: "b9".repeat(32),
            });
        }
        let looked = Looked {
            now: None,
            ..found(State::Gone, None)
        };
        let told = board.looked(n, turn, looked).unwrap_or_default();
        let file = &told["file"];
        assert_eq!(file["name"], json!(crate::view::told("This mail")));
        assert_eq!(file["state"], json!("gone"));
        let own = file["identity"].as_str().unwrap_or_default();
        assert!(own.ends_with(&format!("#{}", "b9".repeat(32))), "{own}");
        assert!(keep(&mut board, n, 1).is_err());
        assert!(board.spaces().spaces[0].files.is_empty());
    }

    #[test]
    fn a_mail_left_out_has_no_name_left() {
        let mut board = open();
        let n = opened(&mut board, stand(1, "Swifts", "b1"));
        assert!(keep(&mut board, n, 1).is_ok());
        if let Some(file) = board.files.get_mut(&n) {
            file.forget(State::LeftOut);
        }
        let told = board.listing().to_string();
        assert!(!told.contains("Swifts") && !told.contains("Anna") && !told.contains("2026"));
        let saved = serde_json::to_string(&board.spaces()).unwrap_or_default();
        assert!(!saved.contains("Swifts"), "{saved}");
    }

    #[test]
    fn a_mail_says_its_own_words_without_the_lines_that_name_it() {
        let text = "Other\n\nSwifts\n\nFrom: Anna · 2026-03-02\n\nThey are back.\nFrom: May on";
        let own = |lines, subject: &str| {
            let mut stand = stand(1, subject, "b1");
            stand.lines = lines;
            stand.own(text).trim().to_owned()
        };
        assert_eq!(own((3, 8), "Swifts"), "They are back.\nFrom: May on");
        assert_eq!(own((5, 8), ""), "They are back.\nFrom: May on");
        assert_eq!(own((7, 8), ""), "They are back.\nFrom: May on");
        assert_eq!(own((40, 80), "Swifts"), "");
    }
}
