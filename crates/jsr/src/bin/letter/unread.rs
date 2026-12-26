//! The files behind "Files that could not be read": where each lies, grouped by the reason the
//! person sees. Only their names are told, and nothing of a folder they left out.
use crate::{
    errand::Errand,
    identity::{Item, Result, scope},
    search::Rack,
    support::reading_reason,
};
use jsr_api::{Mine, personal::failed_reason};
use jsr_settings::{WorkingFolder, working_set};
use jsr_sys::window::Port;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

/// So many of each reason; of the rest only the number.
const MOST: usize = 200;

#[derive(Default)]
struct Unread {
    groups: BTreeMap<&'static str, (Vec<Value>, u64)>,
    tickets: HashMap<String, Item>,
}
impl Unread {
    /// A place of the saved listing, if reading it failed and it is still searched.
    fn add(&mut self, item: Item, outcome: &str, roots: &[WorkingFolder<'_>]) {
        let Some(reason) = failed_reason(outcome) else {
            return;
        };
        if !item.allowed(roots) && !jsr_engine::plant("desktop-unread-names-left-out") {
            return;
        }
        let Ok(file) = item.describe() else {
            return;
        };
        let (files, more) = self.groups.entry(reading_reason(reason)).or_default();
        if files.len() == MOST {
            *more += 1;
            return;
        }
        // The same file has the same ticket each time it is asked for.
        let ticket = format!("unread:{}", file["identity"].as_str().unwrap_or_default());
        files.push(json!({"ticket":ticket,"name":file["name"],"parent":file["parent"],"full":file["full"]}));
        self.tickets.insert(ticket, item);
    }

    fn told(&self) -> Value {
        self.groups
            .iter()
            .map(|(why, (files, more))| ((*why).to_owned(), json!({"files":files,"more":more})))
            .collect::<serde_json::Map<_, _>>()
            .into()
    }
}

fn list(programs: &Path, rack: &Rack) -> Result<Value> {
    let mine = Mine::new(programs).map_err(|e| e.to_string())?;
    let settings = mine.settings().map_err(|e| e.to_string())?.settings;
    let index = mine.open_recorded().map_err(|e| e.to_string())?;
    let (roots, scope, at) = (working_set(&settings), scope(&settings), index.at());
    let mut unread = Unread::default();
    index
        .index()
        .visit_places(|folder, path, place| {
            let item = Item {
                root: folder.path.clone(),
                path,
                scope: scope.clone(),
                at: at.to_owned(),
                ..Item::default()
            };
            unread.add(item, &place.outcome, &roots);
        })
        .map_err(|e| e.to_string())?;
    let told = unread.told();
    rack.keep_unread(unread.tickets)?;
    Ok(told)
}

/// Every place of the index is looked at, so not on the window's own threads.
pub fn ask(id: u32, port: &Port, programs: &Path, rack: &Rack) {
    let (programs, rack) = (programs.to_owned(), rack.clone());
    Errand::default().run(port, ("unread", id), "", move || {
        Ok(json!({"groups":list(&programs, &rack)?}))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{choose, profile};
    use jsr_settings::Edit;

    #[test]
    fn unread_files_stand_by_reason_and_none_of_a_folder_left_out_is_named()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let (root, places) = profile("unread", &["Docs/Private"])?;
        let docs = root.join("Docs");
        let edit = |edit| choose(&places, edit);
        edit(Edit::Add(docs.clone()))?;
        let settings = edit(Edit::Exclusion {
            folder: Some(docs.clone()),
            entry: "Private/".into(),
            leave_out: true,
        })?;
        let mut unread = Unread::default();
        let mut place = |folder: &Path, path: &str, outcome: &str| {
            let item = Item {
                root: jsr_sys::choice_bytes(folder).to_vec(),
                path: path.as_bytes().to_vec(),
                scope: scope(&settings),
                at: "1".into(),
                ..Item::default()
            };
            unread.add(item, outcome, &working_set(&settings));
        };
        place(&docs, "Tax/2024.pdf", "failed encrypted with a password");
        place(&docs, "scan.docx", "failed not a readable docx");
        place(&docs, "read.txt", "full");
        place(&docs, "later.pdf", "waiting");
        let locked = "failed encrypted with a password";
        place(&docs, "Private/diary.pdf", locked);
        place(&root.join("Gone"), "old.pdf", locked);
        for n in 0..MOST + 3 {
            place(&docs, &format!("big-{n}.iso"), "over 512 MB");
        }
        let told = unread.told();
        std::fs::remove_dir_all(&root)?;
        let locked = &told["Locked with a password"];
        assert_eq!(
            locked["files"].as_array().map(Vec::len),
            Some(1),
            "{locked}"
        );
        assert_eq!(locked["files"][0]["name"], "2024.pdf");
        assert_eq!(
            locked["files"][0]["parent"],
            crate::desk::display(&docs.join("Tax"))
        );
        assert_eq!(
            told["Damaged or in an unknown format"]["files"][0]["name"],
            "scan.docx"
        );
        let large = &told["Too large"];
        assert_eq!(large["files"].as_array().map(Vec::len), Some(MOST));
        assert_eq!(large["more"], 3);
        assert_eq!(told.as_object().map(serde_json::Map::len), Some(3));
        // Each told file can be shown where it lies, and none that was not told.
        let rack = Rack::default();
        rack.keep_unread(unread.tickets)?;
        let ticket = locked["files"][0]["ticket"].as_str().unwrap_or_default();
        assert_eq!(rack.find(ticket)?.path, b"Tax/2024.pdf");
        assert!(rack.find("unread:other").is_err());
        Ok(())
    }
}
