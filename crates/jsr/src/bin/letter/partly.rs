//! Which files were read only in part, told where a search ends without what was looked for: a
//! mailbox with the day its read mails begin on, Outlook's own file without one. Only what the filters reach is told, and nothing
//! of a folder the person left out.
use crate::{
    clues::Clues,
    errand::Errand,
    identity::{Item, Result, settings_for},
};
use jsr_api::{Mine, Window};
use jsr_settings::{Settings, WorkingFolder, working_set};
use jsr_sys::window::Port;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

/// So many mailboxes by name; the rest only as a number.
const NAMED: usize = 2;

#[derive(Debug, Deserialize)]
pub struct Ask {
    pub id: u32,
    pub scope: String,
    #[serde(default)]
    pub clues: Clues,
}

#[derive(Default)]
struct Partly {
    /// Each with its size, and whether it is Outlook's own.
    mailboxes: Vec<(u64, Item, bool)>,
    others: Vec<Item>,
}

impl Partly {
    fn add(
        &mut self,
        item: Item,
        (kind, outcome, size): (&str, &str, u64),
        (clues, settings, roots): (&Clues, &Settings, &[WorkingFolder<'_>]),
    ) -> Result<()> {
        if !outcome.starts_with("cut ")
            || !item.allowed(roots) && !jsr_engine::plant("desktop-partly-names-left-out")
            || !clues.reaches(kind, &item, settings)?
        {
            return Ok(());
        }
        match kind {
            "mbox" => self.mailboxes.push((size, item, false)),
            // Cut for another reason it need not hold the newest.
            "pst" if outcome == "cut chars" => self.mailboxes.push((size, item, true)),
            _ => self.others.push(item),
        }
        Ok(())
    }

    /// `since`: the first day of the mails that were read, where all say theirs. Outlook's own file
    /// keeps the newest by when they arrived, and a mail's own date can be years older: no day is
    /// told there, and it counts as incomplete for every day.
    fn told(mut self, clues: &Clues, since: impl Fn(&Item) -> Option<String>) -> Result<Value> {
        self.mailboxes
            .sort_by_key(|(size, ..)| std::cmp::Reverse(*size));
        let mut mails = vec![];
        for (_, item, outlook) in self.mailboxes {
            let day = if outlook { None } else { since(&item) };
            // All mails of the days asked for were read; of the first day itself some may be missing.
            if day.as_deref().is_some_and(|day| clues.begins_after(day)) {
                continue;
            }
            if mails.len() < NAMED && (outlook || day.is_some()) {
                mails.push(json!({"name":item.describe()?["name"],"since":day}));
            } else {
                self.others.push(item);
            }
        }
        let alone = match &*self.others {
            [one] => Some(one.describe()?["name"].take()),
            _ => None,
        };
        Ok(json!({"mails":mails,"others":self.others.len(),"alone":alone}))
    }
}

fn look(programs: &Path, ask: &Ask) -> Result<Value> {
    let mine = Mine::of_scope(programs, &ask.scope).map_err(|e| e.to_string())?;
    let settings = settings_for(&mine, &ask.scope)?;
    let index = mine.open_recorded().map_err(|e| e.to_string())?;
    let (roots, mut partly, mut wrong) = (working_set(&settings), Partly::default(), None);
    let visited = index.index().visit_places(|folder, path, place| {
        let item = Item {
            root: folder.path.clone(),
            path,
            scope: ask.scope.clone(),
            ..Item::default()
        };
        let what = (&*place.kind, &*place.outcome, place.size);
        if let Err(e) = partly.add(item, what, (&ask.clues, &settings, &roots)) {
            wrong = Some(e);
        }
    });
    visited.map_err(|e| e.to_string())?;
    if let Some(e) = wrong {
        return Err(e);
    }
    partly.told(&ask.clues, |item| {
        let mut request = item.request();
        request.window = Some(Window::Lines(1, 1));
        let reading = jsr_api::read(&index, &request).ok()?;
        reading.mails_from?.since
    })
}

/// Every place of the index is looked at, so not on the window's own threads.
pub fn ask(ask: Ask, port: &Port, programs: &Path) {
    let programs = programs.to_owned();
    Errand::default().run(port, ("partly", ask.id), "", move || look(&programs, &ask));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{choose, profile};
    use jsr_settings::Edit;

    #[test]
    fn files_read_in_part_are_told_as_far_as_the_filters_reach_and_none_of_a_folder_left_out()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let (root, places) = profile("partly", &["Docs/Private", "Docs/Mail"])?;
        let docs = root.join("Docs");
        choose(&places, Edit::Add(docs.clone()))?;
        let settings = choose(
            &places,
            Edit::Exclusion {
                folder: Some(docs.clone()),
                entry: "Private/".into(),
                leave_out: true,
            },
        )?;
        let folder = jsr_sys::choice_bytes(&docs).to_vec();
        let told = |clues: Clues, more: &[(&str, &str)]| -> Result<Value> {
            let mut partly = Partly::default();
            let mut place = |path: &str, kind: &str, outcome: &str, size: u64| {
                let item = Item {
                    root: folder.clone(),
                    path: path.as_bytes().to_vec(),
                    ..Item::default()
                };
                let by = (&clues, &settings, &*working_set(&settings));
                partly.add(item, (kind, outcome, size), by)
            };
            place("Mail/Archive.mbox", "mbox", "cut chars", 900)?;
            place("Mail/Small.mbox", "mbox", "full", 9)?;
            place("Private/Secret.mbox", "mbox", "cut chars", 999)?;
            place("Private/secret.log", "text", "cut chars", 999)?;
            place("server.log", "text", "cut file-bytes", 500)?;
            place("later.pdf", "pdf", "waiting", 5)?;
            for (path, kind) in more {
                place(path, kind, "cut chars", 100)?;
            }
            partly.told(&clues, |item| {
                let undated = item.path.ends_with(b"Undated.mbox");
                (!undated).then(|| "2023-10-01".to_owned())
            })
        };
        let clues = |s: &str| serde_json::from_str::<Clues>(s);
        let archive = json!([{"name":"Archive.mbox","since":"2023-10-01"}]);
        assert_eq!(
            told(Clues::default(), &[])?,
            json!({"mails":archive,"others":1,"alone":"server.log"})
        );
        // Of many only the largest mailboxes by name; one whose mails say no day is a file like others.
        let many = [
            ("a.mbox", "mbox"),
            ("b.mbox", "mbox"),
            ("Undated.mbox", "mbox"),
        ];
        let all = told(Clues::default(), &many)?;
        assert_eq!(all["mails"].as_array().map(Vec::len), Some(2));
        assert_eq!((&all["mails"][0], &all["others"]), (&archive[0], &json!(3)));
        assert_eq!(all["alone"], Value::Null);
        // Outlook's own file by name, never with a day, also where later days are asked for.
        let old = told(Clues::default(), &[("Office.pst", "pst")])?;
        assert_eq!(old["mails"][1], json!({"name":"Office.pst","since":null}));
        let later = clues(r#"{"kind":"mail","start":"2024-01-01","startSecond":1}"#)?;
        assert_eq!(
            told(later, &[("Office.pst", "pst")])?["mails"],
            json!([{"name":"Office.pst","since":null}])
        );
        // Only what the filters reach.
        let only = |json: Value| json!({"mails":json,"others":0,"alone":null});
        assert_eq!(
            told(clues(r#"{"kind":"mail"}"#)?, &[])?,
            only(archive.clone())
        );
        assert_eq!(told(clues(r#"{"kind":"pdf"}"#)?, &[])?, only(json!([])));
        let inside = clues(r#"{"folder":0,"subfolder":"Mail"}"#)?;
        assert_eq!(
            told(inside, &[("Mailing.csv", "csv")])?,
            only(archive.clone())
        );
        let beside = clues(r#"{"folder":0,"subfolder":"Mail","omitFolder":true}"#)?;
        assert_eq!(told(beside, &[])?["alone"], "server.log");
        let days = |start: &str| {
            clues(&format!(
                r#"{{"kind":"mail","start":"{start}","startSecond":1}}"#
            ))
        };
        assert_eq!(told(days("2023-10-02")?, &[])?, only(json!([])), "all read");
        assert_eq!(told(days("2023-10-01")?, &[])?, only(archive.clone()));
        // In a Space a mailbox that lies there whole, not one mail of it.
        let mut space = clues(r#"{"space":3}"#)?;
        assert_eq!(told(space.clone(), &[])?, only(json!([])));
        let mut lies = |mail: Option<&str>| {
            space.among(vec![jsr_engine::ChosenFile {
                folder: folder.clone(),
                path: b"Mail/Archive.mbox".to_vec(),
                mail: mail.map(str::to_owned),
            }]);
            told(space.clone(), &[])
        };
        assert_eq!(lies(Some("p"))?, only(json!([])));
        assert_eq!(lies(None)?, only(archive));
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }
}
