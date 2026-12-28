//! Files a last stage of a full run reads and no reader does: recordings and videos. Such a place
//! is `unread-kind`, a name, until its stage settled it; then it has a kind of its own.
use super::*;

/// Whose place it becomes. The maker names what the stage made and with which model.
#[derive(Clone, Copy)]
pub(super) struct Own {
    pub kind: &'static str,
    pub maker: fn() -> String,
}

/// Whether places of this kind belong to such a stage and not to a reader.
pub(super) fn is(kind: &str) -> bool {
    kind == listening::KIND || kind == looks::FILM
}

/// The content such a place was settled for.
fn settled_for(place: &Place) -> Option<&[u8]> {
    Some(&place.served.as_ref()?.fingerprint)
}

/// Whether what is known of this place rests on a content that can be checked again.
pub(super) fn has_content(place: &Place) -> bool {
    if is(&place.kind) {
        settled_for(place).is_some()
    } else {
        place.attempted_fingerprint.len() == 32
    }
}

impl Engine {
    /// The walk met this place. One settled by a program that gave it no turn in the regular
    /// check of contents gets one.
    pub(super) fn meet_own(&mut self, key: &[u8], place: &Place) -> Result<()> {
        if self.personal_form
            && is(&place.kind)
            && has_content(place)
            && Self::last_check(self.writer.reader(), key)?.is_none()
            && !plant("own-stage-turn-not-made-up")
        {
            self.set_last_check(key, slice_work::check_time())?;
        }
        Ok(())
    }

    /// Its turn in that check. With other content than it was settled for it is a name again,
    /// and its stage meets it still in this run.
    pub(super) fn recheck_own(
        &mut self,
        folder: &Folder,
        key: &[u8],
        old: &Place,
        source: &dyn Source,
    ) -> Result<()> {
        self.rechecked += 1;
        if !self.other_content(folder, key, old, source)? {
            // Also where it cannot be read now: it keeps no other from its turn.
            return self.set_last_check(key, slice_work::check_time());
        }
        let mut place = old.clone();
        place.kind = "unread-kind".into();
        self.only_a_name(key, &mut place, "unread-kind")?;
        self.leave_sound(key, old)?;
        self.put(key, Some(old), Some(&place), None, None)?;
        self.meet_film(key, &place)?;
        self.meet_sound(key, &place)
    }

    /// Whether the file holds other content, though its size and time are those of the place.
    fn other_content(
        &self,
        folder: &Folder,
        key: &[u8],
        old: &Place,
        source: &dyn Source,
    ) -> Result<bool> {
        let met = (old.size, old.mtime);
        let input = source.open(folder, &model::path_bytes(key)?);
        let Ok(Input::File(file)) = input else {
            return Ok(false);
        };
        let bound = self.options.bounds.ms;
        let Ok((file, content)) = fingerprint_file(file, old.size, bound) else {
            return Ok(false);
        };
        Ok(settled_for(old) != Some(&content) && unchanged(&Input::File(file), met)?)
    }

    /// The stage's answer becomes the reading of this content and of this place.
    pub(super) fn settle_own(
        &mut self,
        own: Own,
        key: &[u8],
        old: &Place,
        input: &Input,
        content: [u8; 32],
        answer: &Answer,
    ) -> Result<()> {
        let bytes = answer.encode_record(content, &(own.maker)(), &self.options.bounds)?;
        let record = jsr_record::Record::read(&bytes, bytes.len(), None)?
            .key
            .to_vec();
        self.serve_own(own, key, old, input, content, answer, record, Some(&bytes))
    }

    /// The text becomes that of the file, as a reading does.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn serve_own(
        &mut self,
        own: Own,
        key: &[u8],
        old: &Place,
        input: &Input,
        content: [u8; 32],
        answer: &Answer,
        record: Vec<u8>,
        bytes: Option<&[u8]>,
    ) -> Result<()> {
        // Changed while the stage worked on it: the next walk meets it as another file.
        if !unchanged(input, (old.size, old.mtime))? {
            return Ok(());
        }
        if let Some(bytes) = bytes {
            self.keep_reading(content, &(own.maker)(), false, &record, answer, bytes)?;
        }
        let mut place = old.clone();
        place.kind = own.kind.into();
        place.attempt = (own.maker)();
        place.outcome = answer.outcome()?.to_owned();
        // A video has no words, and nobody expects any: it stays a file found by its name.
        if own.kind == looks::FILM && place.outcome == "no-text" {
            place.outcome = "unread-kind".into();
        }
        let text = answer.text()?;
        self.staged_bytes += text.len();
        let path = model::path_bytes(key)?;
        let path = String::from_utf8_lossy(&path);
        let fields = [name_words(&path), text];
        let lengths = self
            .docs
            .push(
                model::identity(key)?,
                crate::run::field_words(),
                |field, emit| {
                    body_words(field, fields[field], None, emit);
                },
            )
            .map_err(word_error)?;
        if old.served.is_some() {
            self.marks.retire(&model::identity(key)?);
        }
        place.outcome = crate::run::indexed_outcome(&place.outcome, lengths);
        decide::whole_version(&mut place, content.to_vec(), record, lengths)?;
        if self.personal_form && !plant("own-stage-without-a-turn") {
            self.set_last_check(key, slice_work::check_time())?;
        }
        if own.kind == looks::FILM {
            self.meet_scenes(key, &place);
        }
        let new = bytes.map(|bytes| bytes.len() as u64);
        self.put(key, Some(old), Some(&place), new, None)
    }
}
