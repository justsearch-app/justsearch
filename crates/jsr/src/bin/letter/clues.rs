//! Read-only filters on the current window query, never search settings.
use crate::identity::Result;
use jsr_api::{Request, Settings};
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Clues {
    kind: Option<Group>,
    folder: Option<usize>,
    subfolder: Option<String>,
    #[serde(rename = "omitFolder", skip_serializing_if = "std::ops::Not::not")]
    omit_folder: bool,
    without: Option<String>,
    start: Option<String>,
    end: Option<String>,
    // Seconds for local midnight and the following local midnight. The page
    // uses the same time zone for these as for the timestamps it displays.
    #[serde(rename = "startSecond")]
    start_second: Option<i64>,
    #[serde(rename = "afterSecond")]
    after_second: Option<i64>,
    newest: bool,
    // Preserve the label in the in-memory renderer-recovery bookmark.
    when: Option<When>,
}
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum When {
    Month,
    Spring,
    Custom,
}
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Group {
    Slides,
    Documents,
    Sheets,
    Pdf,
    Pictures,
    Mail,
}
impl Group {
    fn kinds(self) -> &'static [&'static str] {
        match self {
            Self::Slides if jsr_engine::plant("desktop-slides-without-odp") => &["ppt", "pptx"],
            Self::Slides => &["ppt", "pptx", "odp", "keynote"],
            Self::Documents if jsr_engine::plant("desktop-documents-without-pages") => {
                &["doc", "docx", "odt", "rtf", "text"]
            }
            Self::Documents => &["doc", "docx", "odt", "rtf", "pages", "text"],
            Self::Sheets => &["xls", "xlsx", "ods", "numbers", "csv", "tsv"],
            Self::Pdf => &["pdf"],
            Self::Pictures => &["picture"],
            Self::Mail => &["mail", "msg", "mbox", "pst"],
        }
    }
}
impl Clues {
    pub fn pictures(&self) -> bool {
        matches!(self.kind, Some(Group::Pictures))
    }
    pub fn valid(&self) -> bool {
        self.start
            .iter()
            .chain(self.end.iter())
            .all(|d| d.len() == 10 && d.is_ascii())
            && self.start.is_some() == self.start_second.is_some()
            && self.end.is_some() == self.after_second.is_some()
            && self
                .start_second
                .zip(self.after_second)
                .is_none_or(|(a, b)| a <= b)
            && self.subfolder.as_ref().is_none_or(|s| s.len() <= 1024)
            && self.without.as_ref().is_none_or(|w| w.len() <= 128)
    }
    pub fn apply(&self, r: &mut Request, settings: &Settings) -> Result<()> {
        if !self.valid()
            || self
                .start
                .as_ref()
                .zip(self.end.as_ref())
                .is_some_and(|(s, e)| s > e)
        {
            return Err("Choose a valid date range with the start first.".into());
        }
        if let Some(group) = self.kind {
            r.kinds = group.kinds().iter().map(|s| (*s).to_owned()).collect();
        }
        if let Some(i) = self.folder {
            let folder = settings
                .folders
                .get(i)
                .ok_or("That folder is no longer available. Clear the folder clue.")?;
            // A typed relative path identifies a place inside this chosen root. The
            // search uses recorded names (no source file access or picker bypass).
            let mut path = folder.path.clone();
            if let Some(sub) = &self.subfolder {
                if sub.is_empty()
                    || sub.contains('\0')
                    || sub.split(['/', '\\']).any(|p| p == ".." || p == ".")
                    || std::path::Path::new(sub)
                        .components()
                        .any(|c| !matches!(c, std::path::Component::Normal(_)))
                {
                    return Err("Choose a subfolder inside the selected folder.".into());
                }
                path.push(sub);
            }
            if self.omit_folder {
                r.without_folder = Some(path);
            } else {
                r.in_hex = Some(jsr_engine::hex(jsr_sys::choice_bytes(&path)));
            }
        }
        if (self.subfolder.is_some() || self.omit_folder) && self.folder.is_none() {
            return Err("Choose the parent folder first.".into());
        }
        if !jsr_engine::plant("desktop-forgets-exclusion") {
            r.without_word = self.without.clone();
        }
        if !jsr_engine::plant("desktop-forgets-local-days") {
            r.window_calendar = Some((self.start_second, self.after_second));
        }
        if self.newest {
            r.order = Some("newest".into())
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presentation_kind_includes_odp_and_the_separate_word_survives() -> Result<()> {
        let c: Clues = serde_json::from_str(r#"{"kind":"slides","without":"draft"}"#)
            .map_err(|e| e.to_string())?;
        let mut r = Request::new("tide");
        c.apply(&mut r, &Settings::default())?;
        assert_eq!(r.kinds, ["ppt", "pptx", "odp", "keynote"]);
        assert_eq!(r.without_word.as_deref(), Some("draft"));
        Ok(())
    }
    #[test]
    fn documents_and_sheets_hold_what_apple_programs_write() -> Result<()> {
        let kinds = |name: &str| -> Result<Vec<String>> {
            let c: Clues = serde_json::from_value(serde_json::json!({ "kind": name }))
                .map_err(|e| e.to_string())?;
            let mut r = Request::new("tide");
            c.apply(&mut r, &Settings::default())?;
            Ok(r.kinds)
        };
        assert_eq!(
            kinds("documents")?,
            ["doc", "docx", "odt", "rtf", "pages", "text"]
        );
        assert!(kinds("sheets")?.contains(&"numbers".into()));
        Ok(())
    }
    #[test]
    fn local_labels_and_instants_are_paired_even_for_open_ended_ranges() -> Result<()> {
        let parse = |s| serde_json::from_str::<Clues>(s).map_err(|e| e.to_string());
        assert!(!parse(r#"{"start":"2026-03-01"}"#)?.valid());
        assert!(!parse(r#"{"afterSecond":1}"#)?.valid());
        let c = parse(r#"{"start":"2026-03-01","startSecond":1772319600,"when":"custom"}"#)?;
        let mut r = Request::new("tide");
        c.apply(&mut r, &Settings::default())?;
        assert_eq!(r.window_calendar, Some((Some(1772319600), None)));
        Ok(())
    }
}
