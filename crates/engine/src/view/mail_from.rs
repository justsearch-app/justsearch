//! A deliberate lookup in saved mail metadata. Never called by ordinary search.
use super::{Index, Obj, Result, Write, damage, model, path_fields};

impl Index {
    /// Stream matching standalone mail locations of this snapshot in list order.
    /// Return the numbers of mail locations, known labels and matches.
    pub fn mail_from(&self, fragment: &str, out: &mut dyn Write) -> Result<(u64, u64, u64)> {
        if fragment.trim().is_empty() {
            return Err(crate::usage("supply part of a saved From label"));
        }
        let needle = jsr_tokenize::display_key(fragment);
        let (mut mail, mut labels, mut matched) = (0, 0, 0);
        self.each(true, |key, place| {
            if place.kind != "mail" {
                return Ok(());
            }
            mail += 1;
            let Some(served) = &place.served else {
                return Ok(());
            };
            let label = self
                .reader
                .inspect_record(&served.record, |record| -> Result<_> {
                    if !record.known() {
                        return Ok(None);
                    }
                    let Some(part) = record.parts.iter().find(|p| p.name == "field-author") else {
                        return Ok(None);
                    };
                    let label = std::str::from_utf8(part.bytes)
                        .map_err(|_| damage("saved From label is not UTF-8"))?;
                    if label.trim().is_empty() {
                        return Ok(None);
                    }
                    labels += 1;
                    Ok(jsr_tokenize::display_key(label)
                        .contains(&needle)
                        .then(|| label.to_owned()))
                })?
                .ok_or_else(|| damage("serving mail record is missing"))??;
            if let Some(label) = label {
                let folder = self.folder(key)?;
                let row = path_fields(
                    path_fields(Obj::new(), "folder", &folder.path),
                    "path",
                    &model::path_bytes(key)?,
                )
                .str("saved_from", &label)
                .bool("seen", place.seen && folder.seen)
                .int("commit", self.reader.commit_number())
                .finish();
                writeln!(out, "{row}")?;
                matched += 1;
            }
            Ok(())
        })?;
        Ok((mail, labels, matched))
    }
}
