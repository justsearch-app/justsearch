//! One mail out of a mailbox file, as it was sent, for a file of its own. Which mail stands at a
//! number is said by the reading; a mailbox that changed since is asked whether it still is that
//! mail (`reading`).
use super::{HEADER, MESSAGES, header_date, mime};
use crate::{Kind, Limits, extract_stream};
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::time::Instant;

/// Where the mails of a mailbox file lie, numbered from one as its reading numbers them.
pub struct MailFile(Vec<mime::MailPlace>);

impl MailFile {
    /// One pass over the file, never held whole. `go_on` is asked now and then.
    pub fn open(input: impl Read, go_on: impl Fn() -> bool) -> Result<Self, String> {
        let ask = || go_on().then_some(()).ok_or_else(|| "stopped".to_owned());
        let (most, header) = (MESSAGES as usize, HEADER as usize);
        mime::mailbox_places(input, most, header, header_date, ask).map(|(places, _)| Self(places))
    }

    /// The numbers of the mails of this day, or of those that name none.
    pub fn on<'a>(&'a self, day: Option<&'a str>) -> impl Iterator<Item = u64> + 'a {
        let all = (1..).zip(&self.0);
        all.filter(move |(_, place)| !place.expunged && place.day.as_deref() == day)
            .map(|(number, _)| number)
    }

    fn place(&self, number: u64) -> Option<&mime::MailPlace> {
        let place = usize::try_from(number).ok()?.checked_sub(1)?;
        self.0.get(place).filter(|place| !place.expunged)
    }

    /// The bytes of this mail. None when there is no such one, it was deleted, or it is larger
    /// than `max`.
    pub fn mail(
        &self,
        file: &mut (impl Read + Seek),
        number: u64,
        max: u64,
    ) -> Result<Option<Vec<u8>>, String> {
        match self.place(number) {
            Some(place) => mime::mail_at(file, place, max),
            None => Ok(None),
        }
    }

    /// What the reading of this mailbox says of this one mail, for telling it again.
    pub fn reading(
        &self,
        file: &mut (impl Read + Seek),
        number: u64,
        limits: &Limits,
    ) -> Option<String> {
        let place = self.place(number)?;
        let len = place.end - place.start;
        if len > limits.max_input_bytes {
            return None;
        }
        // As it stands in the file: a line of it that looks like a next mail is marked there.
        let mut alone = b"From -\n".to_vec();
        file.seek(SeekFrom::Start(place.start)).ok()?;
        file.take(len).read_to_end(&mut alone).ok()?;
        let until = Instant::now() + limits.time;
        let read = extract_stream(Cursor::new(alone), Kind::Mbox, limits, until).ok()?;
        Some(read.text.trim().to_owned())
    }
}
