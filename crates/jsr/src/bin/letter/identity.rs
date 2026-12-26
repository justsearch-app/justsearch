//! Native location and saved version travel together. Display text never
//! crosses the boundary in the other direction.
use jsr_api::{Mine, Name, ReadRequest, Reading, SearchIndex, Settings};
use jsr_settings::{WorkingFolder, working_set};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

use crate::desk::display;

pub type Result<T> = std::result::Result<T, String>;

pub use jsr_api::personal::folder_scope as scope;

pub fn settings_for(mine: &Mine, expected: &str) -> Result<Settings> {
    let settings = mine.settings().map_err(|e| e.to_string())?.settings;
    if settings.folders.is_empty() || scope(&settings) != expected {
        return Err(
            "Your folder choices changed. Check the current folders and search again.".into(),
        );
    }
    Ok(settings)
}

pub(super) fn allowed_path(root_bytes: &[u8], path: &[u8], roots: &[WorkingFolder<'_>]) -> bool {
    let parts: Vec<_> = path.split(|&b| b == b'/').collect();
    roots.iter().any(|root| {
        jsr_sys::choice_bytes(root.path) == root_bytes
            && !root.entire_excluded()
            && !root.excludes_recorded(&parts)
    })
}

/// A listing without a version holds in a newer index only while the file is listed there as before.
pub const LIST_CHANGED: &str =
    "The list changed. Select this name again to check its current reading.";

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub root: Vec<u8>,
    pub path: Vec<u8>,
    pub version: Option<String>,
    pub fingerprint: Option<String>,
    pub scope: String,
    pub at: String,
    /// The frame of a video that looks like the question.
    pub frame: Option<u32>,
    /// Size and change time the list showed, for a listing that has no version.
    pub listed: Option<(u64, String)>,
}

impl Item {
    /// The page to draw of a video: the first one asked for is the frame it was found by.
    pub fn film_page(&self, page: u32) -> u32 {
        self.frame
            .filter(|_| page == 1 && !jsr_engine::plant("desktop-video-shows-first-frame"))
            .unwrap_or(page)
    }
    pub fn path(&self) -> Result<PathBuf> {
        let mut path = PathBuf::from(jsr_sys::os_string(&self.root).map_err(|e| e.to_string())?);
        if !path.is_absolute() {
            return Err("The recorded folder is not an absolute path.".into());
        }
        for part in self.path.split(|&b| b == b'/') {
            let name = jsr_sys::os_string(part).map_err(|e| e.to_string())?;
            if !matches!(Path::new(&name).file_name(),Some(actual) if actual==name)
                || part.contains(&0)
            {
                return Err("The saved name is not a single path component.".into());
            }
            path.push(name);
        }
        Ok(path)
    }

    pub fn allowed(&self, roots: &[WorkingFolder<'_>]) -> bool {
        allowed_path(&self.root, &self.path, roots)
    }

    pub fn check(&self, mine: &Mine) -> Result<()> {
        let settings = settings_for(mine, &self.scope)?;
        if !self.allowed(&working_set(&settings)) {
            return Err("This location is no longer included in your search.".into());
        }
        Ok(())
    }

    /// Whose settings and index this file was found with: the person's, or those of the guide.
    pub fn mine(&self, programs: &Path) -> Result<Mine> {
        Mine::of_scope(programs, &self.scope).map_err(|e| e.to_string())
    }

    /// The index that holds this file, once it is certain that the folders chosen now include it.
    pub fn recorded(&self, programs: &Path) -> Result<(Mine, SearchIndex)> {
        let mine = self.mine(programs)?;
        self.check(&mine)?;
        let index = mine.open_recorded().map_err(|e| e.to_string())?;
        Ok((mine, index))
    }

    /// The stable key is only a rendering hint. Commands use an opaque
    /// short-lived ticket and the original vectors retained on the Rust side.
    pub fn describe(&self) -> Result<Value> {
        let path = self.path()?;
        let name = path.file_name().ok_or("Missing file name.")?;
        let mut hash = Sha256::new();
        hash.update((self.root.len() as u64).to_le_bytes());
        hash.update(&self.root);
        hash.update(&self.path);
        let location = jsr_engine::hex(&hash.finalize());
        Ok(json!({
            "name":display(Path::new(name)),
            "full":display(&path),
            "parent":path.parent().map(display),
            "identity":location,"version":self.version,
        }))
    }

    /// The stored reading of this exact saved version.
    pub fn request(&self) -> ReadRequest {
        let mut request = ReadRequest::new(
            Some(Name::Bytes(self.root.clone())),
            Name::Bytes(self.path.clone()),
        );
        request.version = self.version.clone();
        request
    }

    /// This mailbox's mails as asked; `Ok(None)` when the file is not read as its mails.
    pub fn mails(
        &self,
        index: &SearchIndex,
        asked: jsr_engine::MailsAsked<'_>,
    ) -> Result<Option<jsr_engine::MailList>> {
        if self.version.is_none() {
            return Ok(None);
        }
        jsr_api::mails(index, &self.request(), asked).map_err(|e| e.to_string())
    }

    pub fn read(&self, index: &SearchIndex) -> Result<Reading> {
        self.read_for_display(index, None)
    }

    pub fn read_for_display(
        &self,
        index: &SearchIndex,
        focus: Option<jsr_engine::SheetFocus>,
    ) -> Result<Reading> {
        // While pages are being read the index moves on all the time; the file itself has not.
        let as_listed = || {
            !jsr_engine::plant("desktop-named-file-lost-with-its-view")
                && self.listed.as_ref().is_some_and(|(size, changed)| {
                    jsr_api::listed_as_before(index, &self.root, &self.path, *size, changed)
                })
                || jsr_engine::plant("desktop-named-file-unchecked")
        };
        if self.at != index.at() && self.version.is_none() && !as_listed() {
            return Err(LIST_CHANGED.into());
        }
        let mut request = self.request();
        // The window consumes the stored reading itself. Do not materialise a
        // default megabyte-long wire excerpt merely to throw it away.
        request.window = Some(jsr_api::Window::Lines(1, 1));
        let reading =
            jsr_api::read_for_display(index, &request, focus).map_err(|e| e.to_string())?;
        if reading.folder != self.root
            || reading.path != self.path
            || reading.changed_since == Some(true)
            || (self.version.is_some() && self.version != reading.version)
            || (self.fingerprint.is_some() && self.fingerprint != reading.fingerprint)
        {
            return Err("This file was read again. Search again to see it.".into());
        }
        Ok(reading)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_found_by_its_name_is_read_in_a_newer_index_only_while_it_is_listed_as_before()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        use jsr_engine::{Engine, GeneratedSource, Options};
        let folder = std::env::temp_dir().join(format!("letter-listed-{}", std::process::id()));
        std::fs::create_dir(&folder)?;
        let run = |files, changed| -> std::result::Result<_, Box<dyn std::error::Error>> {
            let disk = std::sync::Arc::new(jsr_store::disk::RealDisk::new(&folder));
            Engine::on_disk(disk, Options::default())?.run(
                &["root".into()],
                &GeneratedSource { files, changed },
                &mut std::io::sink(),
            )?;
            Ok(jsr_api::SearchIndex::open(&folder)?)
        };
        let path = b"00000000/00000000.txt";
        let first = run(2, 0)?;
        let discovery = first.discovery();
        let names = discovery.recorded_names()?;
        let page = names.filtered(&jsr_api::Request::new("00000000"))?;
        let hit = page.hits.iter().find(|hit| hit.path == path);
        let hit = hit.ok_or("not listed by name")?;
        let listed = Item {
            root: b"root".to_vec(),
            path: path.to_vec(),
            at: first.at().to_owned(),
            listed: Some((hit.size, hit.changed_at())),
            ..Item::default()
        };
        listed.read(&first)?;
        // Another file arrives: a newer index, the same file.
        listed.read(&run(3, 0)?)?;
        // The file changes: the same name is another file now.
        let changed = listed.read(&run(3, 1)?);
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(changed.err().as_deref(), Some(LIST_CHANGED));
        Ok(())
    }
}
