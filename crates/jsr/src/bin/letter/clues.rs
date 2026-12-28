//! Read-only filters on the current window query, never search settings.
use crate::identity::{Item, Result};
use jsr_api::{Request, Settings};
use jsr_engine::ChosenFile;
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Arc};

#[derive(Default, Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Clues {
    kind: Option<Group>,
    folder: Option<usize>,
    subfolder: Option<String>,
    #[serde(rename = "omitFolder", skip_serializing_if = "std::ops::Not::not")]
    omit_folder: bool,
    /// Only the files of this Space.
    #[serde(skip_serializing_if = "Option::is_none")]
    space: Option<u32>,
    /// Which those are. The page doesn't say it: the shelf does, for each question anew.
    #[serde(skip)]
    only: Option<Arc<Vec<ChosenFile>>>,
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
    Yesterday,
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
    /// Whether the list goes by days, so that each row has to say its own.
    pub fn by_days(&self) -> bool {
        self.newest || self.in_days()
    }

    /// Whether only some days are asked for.
    pub fn in_days(&self) -> bool {
        self.start.is_some() || self.end.is_some()
    }
    pub fn space(&self) -> Option<u32> {
        self.space
    }

    /// The files that lie in the Space now.
    pub fn among(&mut self, files: Vec<ChosenFile>) {
        self.only = Some(Arc::new(files));
    }

    /// The prints of the mails that lie in the Space of this mailbox. None: all of it does, or no Space is asked for.
    pub fn kept_mails(&self, folder: &[u8], path: &[u8]) -> Option<Vec<&str>> {
        let here = |file: &&ChosenFile| file.folder == folder && file.path == path;
        let of = self.only.as_deref()?.iter().filter(here);
        of.map(|file| file.mail.as_deref()).collect()
    }

    /// Whether a mail of this day is asked for; one that says none always is.
    pub fn on_day(&self, day: Option<&str>) -> bool {
        let after = |start: &String| day.is_none_or(|day| day >= start.as_str());
        let before = |end: &String| day.is_none_or(|day| day <= end.as_str());
        self.start.as_ref().is_none_or(after) && self.end.as_ref().is_none_or(before)
    }

    /// Whether of a mailbox perhaps only some mails are asked for.
    pub fn some_mails(&self) -> bool {
        self.in_days() || self.space.is_some()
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
    /// The folder asked for, or left aside with `omit_folder`.
    fn path(&self, settings: &Settings) -> Result<Option<PathBuf>> {
        let Some(i) = self.folder else {
            return Ok(None);
        };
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
        Ok(Some(path))
    }

    /// Whether the search looks into this file: by its kind, its place and the Space, never its days.
    pub fn reaches(&self, kind: &str, item: &Item, settings: &Settings) -> Result<bool> {
        if self
            .kind
            .is_some_and(|group| !group.kinds().contains(&kind))
        {
            return Ok(false);
        }
        if let Some(folder) = self.path(settings)?
            && item.path()?.starts_with(folder) == self.omit_folder
        {
            return Ok(false);
        }
        // Of single mails that lie there nothing is missing: each was read.
        let mut lying = self.only.iter().flat_map(|only| only.iter());
        Ok(self.space.is_none()
            || lying.any(|file| {
                (&file.folder, &file.path, &file.mail) == (&item.root, &item.path, &None)
            }))
    }

    /// Whether only days after this one are asked for.
    pub fn begins_after(&self, day: &str) -> bool {
        self.start.as_deref().is_some_and(|start| start > day)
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
        if let Some(path) = self.path(settings)? {
            if self.omit_folder {
                r.without_folder = Some(path);
            } else {
                r.in_hex = Some(jsr_engine::hex(jsr_sys::choice_bytes(&path)));
            }
        }
        if (self.subfolder.is_some() || self.omit_folder) && self.folder.is_none() {
            return Err("Choose the parent folder first.".into());
        }
        if self.space.is_some() && !jsr_engine::plant("desktop-forgets-the-space") {
            // Nothing said about it is a Space without files, never all of them.
            r.only = Some(self.only.clone().unwrap_or_default());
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
    fn a_space_is_searched_by_what_the_shelf_says_and_never_as_everything() -> Result<()> {
        let mut c: Clues = serde_json::from_str(r#"{"space":3}"#).map_err(|e| e.to_string())?;
        assert_eq!((c.space(), c.some_mails()), (Some(3), true));
        let asked = |c: &Clues| -> Result<_> {
            let mut r = Request::new("tide");
            c.apply(&mut r, &Settings::default())?;
            Ok(r.only.map(|only| only.to_vec()))
        };
        assert_eq!(asked(&c)?, Some(vec![]));
        let file = ChosenFile {
            folder: b"/a".to_vec(),
            path: b"b.txt".to_vec(),
            mail: None,
        };
        c.among(vec![file.clone()]);
        assert_eq!(asked(&c)?, Some(vec![file]));
        // Which files lie there is not the page's to say, nor told to it.
        assert!(serde_json::from_str::<Clues>(r#"{"space":3,"only":[]}"#).is_err());
        let told = serde_json::to_value(&c).map_err(|e| e.to_string())?;
        assert_eq!(
            (told["space"].as_u64(), told.get("only")),
            (Some(3), None),
            "{told}"
        );
        assert_eq!(asked(&Clues::default())?, None);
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
    /// A choice the program doesn't know is refused with the whole question, and the window waits.
    #[test]
    fn every_choice_the_page_offers_is_understood() -> Result<()> {
        let page = include_str!("index.html");
        for (list, field) in [("clueKind", "kind"), ("clueWhen", "when")] {
            let from = page.split(&format!("id=\"{list}\"")).nth(1).ok_or(list)?;
            let options = from.split("</select>").next().ok_or(list)?;
            let values: Vec<&str> = options
                .split("<option value=\"")
                .skip(1)
                .filter_map(|o| o.split('"').next())
                .filter(|v| !v.is_empty())
                .collect();
            assert!(values.len() > 3, "{list}: {values:?}");
            for value in values {
                let asked = serde_json::json!({ field: value });
                serde_json::from_value::<Clues>(asked).map_err(|e| format!("{value}: {e}"))?;
            }
        }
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
