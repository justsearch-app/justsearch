//! An explicit query in a saved snapshot, not an ordinary search or a MIME inventory.
use super::{Index, Obj, Result, Write, damage, model, path_fields};

/// A short, ordered property for one chosen saved mail. An absent label text is
/// over the display limit; its positive recorded page count is still known.
#[derive(Debug, PartialEq, Eq)]
pub struct SavedMailScanLabels {
    pub total_labels: usize,
    pub first: Vec<(Option<String>, usize)>,
}

fn manifest<'a>(record: &'a jsr_record::Record<'_>) -> Result<Option<&'a str>> {
    if !record.known()
        || !matches!(record.kind, "text" | "composed")
        || !record.parts.iter().any(|p| p.name == "field-attachments")
    {
        return Ok(None);
    }
    jsr_scans::attachments(record)
        .map(Some)
        .map_err(|e| damage(e.to_string()))
}

pub(super) fn selected(record: &jsr_record::Record<'_>) -> Option<SavedMailScanLabels> {
    // Optional source information never makes the already readable text fail.
    Some(summary(manifest(record).ok()??))
}

fn summary(list: &str) -> SavedMailScanLabels {
    use std::collections::{BTreeMap, btree_map::Entry};
    let mut counts = BTreeMap::new();
    let mut first = Vec::new();
    // The existing validator bounded the manifest at 256 pages. A long label
    // must not be clipped into a different, genuine-looking filename.
    for label in list.lines().filter_map(|row| row.splitn(4, ' ').nth(3)) {
        match counts.entry(label) {
            Entry::Occupied(mut count) => *count.get_mut() += 1,
            Entry::Vacant(count) => {
                count.insert(1_usize);
                if first.len() < 3 {
                    first.push(label);
                }
            }
        }
    }
    SavedMailScanLabels {
        total_labels: counts.len(),
        first: first
            .into_iter()
            .map(|name| ((name.len() <= 256).then(|| name.to_owned()), counts[name]))
            .collect(),
    }
}

impl Index {
    /// Stream one row per matching recorded scan page at a standalone mail location.
    /// The caller can distinguish the count of recorded pages from the number of mail locations.
    pub fn mail_scan_label(&self, fragment: &str, out: &mut dyn Write) -> Result<(u64, u64, u64)> {
        if fragment.trim().is_empty() {
            return Err(crate::usage("supply part of a saved scan label"));
        }
        let needle = jsr_tokenize::display_key(fragment);
        let (mut mail, mut pages, mut matched) = (0, 0, 0);
        self.each(true, |key, place| {
            if place.kind != "mail" {
                return Ok(());
            }
            mail += 1;
            let Some(served) = &place.served else {
                return Ok(());
            };
            // Use this served edition, not the most recently attempted source or a live file.
            // A composed OCR reading keeps the native manifest even if some pages still wait.
            self.reader
                .inspect_record(&served.record, |record| -> Result<()> {
                    let Some(list) = manifest(&record)? else {
                        return Ok(());
                    };
                    for row in list.lines() {
                        let mut fields = row.splitn(4, ' ').skip(2);
                        let page = fields
                            .next()
                            .and_then(|n| n.parse::<u64>().ok())
                            .ok_or_else(|| damage("saved scan page number"))?;
                        let label = fields.next().ok_or_else(|| damage("saved scan label"))?;
                        pages += 1;
                        if !jsr_tokenize::display_key(label).contains(&needle) {
                            continue;
                        }
                        let folder = self.folder(key)?;
                        let row = path_fields(
                            path_fields(Obj::new(), "folder", &folder.path),
                            "path",
                            &model::path_bytes(key)?,
                        )
                        .str("scan_label", label)
                        .int("scan_page", page)
                        .str("fingerprint", &jsr_record::lower_hex(&served.fingerprint))
                        .bool("seen", place.seen && folder.seen)
                        .int("commit", self.reader.commit_number())
                        .finish();
                        writeln!(out, "{row}")?;
                        matched += 1;
                    }
                    Ok(())
                })?
                .ok_or_else(|| damage("serving mail record is missing"))??;
            Ok(())
        })?;
        Ok((mail, pages, matched))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chosen_labels_are_bounded_complete_and_count_pages_not_unique_files() {
        let long = "ü".repeat(129);
        let rows = format!(
            "id pdf 2 Étage sheet.pdf\nid pdf 8 Étage sheet.pdf\nid pdf 1 {long}\nid picture 1 Lamp.png\nid pdf 1 Later.pdf\nid pdf 9 Étage sheet.pdf\n"
        );
        assert_eq!(
            summary(&rows),
            SavedMailScanLabels {
                total_labels: 4,
                first: vec![
                    (Some("Étage sheet.pdf".into()), 3),
                    (None, 1),
                    (Some("Lamp.png".into()), 1)
                ]
            }
        );
    }
}
