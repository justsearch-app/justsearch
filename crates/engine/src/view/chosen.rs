//! Files chosen one by one, as the cards of a Space are: a search among them alone. Of a mailbox it
//! can be single mails, each known by its own text as everywhere (`MailEntry::print`).
use super::{Index, Result, model, run};
use crate::Place;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

/// The places of the files, each with the mails chosen of it by their place in the mailbox, from
/// nought. None is all of the file.
#[derive(Debug, Default)]
pub struct Chosen(BTreeMap<Vec<u8>, Option<BTreeSet<usize>>>);

/// One of them as it is named from outside: its folder as it was recorded, its path in there, and
/// the print of a mail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChosenFile {
    pub folder: Vec<u8>,
    pub path: Vec<u8>,
    pub mail: Option<String>,
}

/// The prints of the mails of each mailbox asked for: a question is asked again with every letter
/// typed, and reading a mailbox each time would cost more than the search.
#[derive(Default)]
pub(super) struct Prints(RefCell<HashMap<Vec<u8>, Rc<Vec<String>>>>);

impl Chosen {
    pub fn holds(&self, key: &[u8]) -> bool {
        self.0.contains_key(key) || crate::plant("chosen-files-not-heeded")
    }

    pub(super) fn single(&self) -> bool {
        self.0.values().any(Option::is_some) && !crate::plant("chosen-mail-is-its-mailbox")
    }

    pub(super) fn mails(&self, key: &[u8]) -> Option<&BTreeSet<usize>> {
        self.0.get(key)?.as_ref()
    }
}

impl Index {
    /// These files as the index has them. One of a folder it doesn't know is left out; so is a mail
    /// that is no longer in its mailbox, never another one in its place.
    pub fn chosen(&self, files: &[ChosenFile]) -> Result<Chosen> {
        let mut out = BTreeMap::new();
        for file in files {
            let Some(folder) = self.folders.iter().find(|one| one.path == file.folder) else {
                continue;
            };
            let key = model::place_key(folder.id, &file.path);
            if key.len() >= self.reader.max_item_bytes() {
                continue;
            }
            let Some(print) = &file.mail else {
                out.insert(key, None);
                continue;
            };
            let mail = self.prints(&key)?.iter().position(|one| one == print);
            // Without a set the whole mailbox is there as well.
            if let Some(mails) = out.entry(key).or_insert_with(|| Some(BTreeSet::new())) {
                mails.extend(mail);
            }
        }
        // None of its mails is there any more: its name alone is no card.
        if !crate::plant("chosen-mailbox-without-its-mails") {
            out.retain(|_, mails| mails.as_ref().is_none_or(|mails| !mails.is_empty()));
        }
        Ok(Chosen(out))
    }

    fn prints(&self, key: &[u8]) -> Result<Rc<Vec<String>>> {
        let none = Rc::default();
        let Some(bytes) = self.reader.get(key)? else {
            return Ok(none);
        };
        let Some(served) = Place::decode(&bytes)?.served else {
            return Ok(none);
        };
        if let Some(known) = self.mail_prints.0.borrow().get(&served.record) {
            return Ok(known.clone());
        }
        let answer = run::stored_answer(&self.reader, &served.record)?;
        let text = answer.text()?;
        let map = answer.string(crate::messages::PART)?;
        let mails = map.and_then(|map| crate::messages::parse(map, text));
        let prints = mails.unwrap_or_default();
        let prints = prints.iter().map(|mail| super::mails::print(text, mail));
        let prints = Rc::new(prints.collect::<Vec<_>>());
        let mut known = self.mail_prints.0.borrow_mut();
        // A few mailboxes; start again rather than grow without bound.
        if known.len() >= 64 {
            known.clear();
        }
        known.insert(served.record, prints.clone());
        Ok(prints)
    }
}
