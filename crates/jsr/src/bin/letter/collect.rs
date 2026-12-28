//! Collect the searched name and any others the person supplies. Only choices go back.
//! The files stay here until the person makes a Space or asks something else.
use crate::{
    identity::{Item, Result, allowed_path, settings_for},
    search::Query,
    shelf::{Action, Out},
};
use jsr_api::{
    Mine, Request, SearchIndex, Settings,
    gather::{self, Gathered, Shown},
};
use jsr_engine::plant;
use jsr_settings::{spaces, working_set};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread,
};

const AGAIN: &str = "The search changed. Search again to collect these files.";

/// One wake-up, however often the words change while the worker is busy.
pub struct Collector {
    wake: mpsc::SyncSender<()>,
    state: Arc<Mutex<Latest>>,
}

#[derive(Default)]
struct Latest {
    question: Option<Query>,
    pending: Option<Job>,
    revision: u32,
    original: Option<Arc<Offer>>,
    ready: Option<Arc<Offer>>,
}

struct Job {
    at: String,
    revision: u32,
    names: Vec<String>,
    title: Option<String>,
}

impl Latest {
    fn accepts(&self, id: u32) -> bool {
        self.question.as_ref().is_some_and(|q| q.id == id) || plant("collect-old-answer")
    }
    fn current(&self, id: u32, revision: u32) -> bool {
        self.accepts(id) && (self.revision == revision || plant("collect-stale-names"))
    }
    fn next(&mut self) -> Option<(Query, Job)> {
        Some((self.question.clone()?, self.pending.take()?))
    }
}

impl Collector {
    pub fn start(programs: PathBuf, out: Out) -> std::io::Result<Self> {
        let (wake, hear) = mpsc::sync_channel(1);
        let state = Arc::new(Mutex::new(Latest::default()));
        let work = state.clone();
        thread::Builder::new()
            .name("letter-collect".into())
            .spawn(move || {
                while hear.recv().is_ok() {
                    let Some((q, job)) = work.lock().unwrap_or_else(|e| e.into_inner()).next()
                    else {
                        continue;
                    };
                    let Ok(mut offer) = prepare(&programs, &q, &job) else {
                        let current = work.lock().unwrap_or_else(|e| e.into_inner())
                            .current(q.id, job.revision);
                        if job.revision != 0 && current {
                            out(json!({"kind":"collection","id":q.id,"revision":job.revision,"failed":true}));
                        }
                        continue;
                    };
                    let message = offer.message(q.id, job.revision);
                    // Keep only what a later selection can put on a card.
                    offer.found.wordless = Vec::new();
                    offer.found.waiting = Vec::new();
                    for row in offer.found.items.iter_mut().chain(&mut offer.found.more) {
                        row.copies = Vec::new();
                    }
                    let mut latest = work.lock().unwrap_or_else(|e| e.into_inner());
                    if latest.current(q.id, job.revision) {
                        latest.ready = Some(Arc::new(offer));
                        if job.revision == 0 {
                            latest.original = latest.ready.clone();
                        }
                        drop(latest);
                        out(message);
                    }
                }
            })?;
        Ok(Self { wake, state })
    }
    pub fn replace(&self, question: Option<Query>) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = Latest {
            question,
            ..Default::default()
        };
    }
    pub fn ask(&self, id: u32, at: String, revision: u32, names: Vec<String>) {
        let mut latest = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if latest.accepts(id) {
            // Closing the dialog or removing the last name returns immediately to
            // the original offer. Never reuse an edited answer for that button.
            if revision != 0 && names.is_empty() {
                latest.pending = None;
                latest.revision = 0;
                latest.ready = latest.original.clone();
                return;
            }
            if revision == 0 && !names.is_empty() {
                return;
            }
            latest.revision = revision;
            if !plant("collect-pending") {
                latest.ready = None;
            }
            latest.pending = Some(Job {
                at,
                revision,
                names,
                title: latest.original.as_ref().map(|o| o.title.clone()),
            });
            let _ = self.wake.try_send(());
        }
    }
    pub fn order(&self, choice: Choice) -> Result<Box<Order>> {
        let latest = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !latest.current(choice.id, choice.revision) {
            return Err(AGAIN.into());
        }
        // They can return to this same answer for a second year.
        let offer = latest.ready.clone().ok_or(AGAIN)?;
        Ok(Box::new(Order { choice, offer }))
    }
}

fn prepare(programs: &Path, q: &Query, job: &Job) -> Result<Offer> {
    // The guide has its own files. They can only be kept in the guide.
    let mine = Mine::new(programs).map_err(|e| e.to_string())?;
    let settings = settings_for(&mine, &q.scope)?;
    let index = mine.open_recorded().map_err(|e| e.to_string())?;
    if index.at() != job.at {
        return Err(AGAIN.into());
    }
    let found = find(&index, &settings, q, &job.names)?;
    settings_for(&mine, &q.scope)?;
    Ok(Offer {
        scope: q.scope.clone(),
        title: job.title.clone().unwrap_or_else(|| title(&found)),
        found,
    })
}

fn find(index: &SearchIndex, settings: &Settings, q: &Query, names: &[String]) -> Result<Gathered> {
    let name = q.question.trim();
    if names.len() >= gather::NAMES
        || std::iter::once(name)
            .chain(names.iter().map(String::as_str))
            .any(|n| n.chars().filter(|c| c.is_alphanumeric()).take(2).count() < 2)
    {
        return Err(AGAIN.into());
    }
    let mut request = Request::new(name);
    q.clues.apply(&mut request, settings)?;
    // What lies in one Space already needs no other.
    if q.clues.space().is_some()
        || request.without_word.is_some()
        || request
            .window_calendar
            .is_some_and(|days| days != (None, None))
    {
        return Err(AGAIN.into());
    }
    let roots = working_set(settings);
    let mut found = gather::collect_in(index, &request, names, |root, path| {
        allowed_path(root, path, &roots)
            || plant("collect-left-out")
            || !names.is_empty() && plant("collect-names-excluded")
    })
    .map_err(|e| e.to_string())?;
    if found.items.len() < 3 {
        return Err(AGAIN.into());
    }
    // A copy in another folder can hold a tie in its path without naming the client there.
    let mut seen = BTreeSet::new();
    let same = |item: &gather::Item| (item.fingerprint.clone(), item.mail);
    for item in &found.items {
        seen.insert(same(item));
    }
    found
        .more
        .retain(|item| item.fingerprint.is_empty() || seen.insert(same(item)));
    Ok(found)
}

/// "renner" becomes the Space "Renner": typed all small, it is written as the files mostly do.
fn as_written<'a>(asked: &str, lines: impl Iterator<Item = &'a str>) -> String {
    if asked.chars().any(char::is_uppercase) || plant("collect-as-typed") {
        return asked.to_owned();
    }
    let long = asked.chars().count();
    let mut forms = BTreeMap::new();
    for line in lines {
        let starts = line.char_indices().map(|(at, _)| at);
        let form = starts
            .zip(std::iter::once(' ').chain(line.chars()))
            .find_map(|(at, before)| {
                let end = line[at..]
                    .char_indices()
                    .nth(long)
                    .map_or(line.len(), |(n, _)| at + n);
                let (form, after) = (&line[at..end], line[end..].chars().next());
                let whole = !before.is_alphanumeric() && !after.is_some_and(char::is_alphanumeric);
                (whole && form.to_lowercase() == asked).then_some(form)
            });
        if let Some(form) = form {
            *forms.entry(form).or_insert(0usize) += 1;
        }
    }
    let most = forms.into_iter().max_by_key(|(_, n)| *n);
    most.map_or(asked, |(form, _)| form).to_owned()
}

struct Offer {
    title: String,
    scope: String,
    found: Gathered,
}

fn title(found: &Gathered) -> String {
    let asked = &found.names[0];
    let written = found.items.iter().map(|i| i.line.as_str());
    as_written(asked, written)
        .chars()
        .take(spaces::TITLE)
        .collect::<String>()
        .trim_end()
        .to_owned()
}
impl Offer {
    fn message(&self, id: u32, revision: u32) -> Value {
        let f = &self.found;
        let ties = f
            .ties
            .iter()
            .map(|t| (&t.text, &t.proof))
            .collect::<Vec<_>>();
        let extra = f
            .more
            .iter()
            .map(|i| (i.day.day.map(|d| d.0).unwrap_or(0), &i.holds))
            .collect::<Vec<_>>();
        let mut years = f.years.clone();
        let dates = f.items.iter().filter_map(|i| i.day.day);
        let unknown = f.items.len() - years.values().sum::<usize>();
        if unknown > 0 {
            years.insert(0, unknown);
        }
        // Charge each file to the first name that brings it. Recompute when
        // a name is removed, as a later name may now bring that file instead.
        let mut added = vec![0usize; f.names.len()];
        if revision != 0 {
            let each = if plant("collect-name-twice") {
                usize::MAX
            } else {
                1
            };
            for item in &f.items {
                for n in item.holds.iter().take(each) {
                    added[*n] += 1;
                }
            }
        }
        json!({"kind":"collection","id":id,"revision":revision,"added":&added[1..],"name":self.title,"count":f.items.len(),
          "first":dates.clone().min().map(gather::written),"last":dates.max().map(gather::written),
          "years":years,"ties":ties,"extra":extra,"waiting":f.waiting.len(),"unread":f.unread,"cut":f.cut})
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    #[serde(default)]
    revision: u32,
    id: u32,
    ties: BTreeSet<usize>,
    // A year with over 200 files is offered in parts, direct matches first. Zero means no date.
    years: Option<BTreeSet<(u16, usize)>>,
    another: bool,
}

impl Choice {
    fn select(&self, found: &Gathered) -> Result<Vec<gather::Item>> {
        let mut counted = BTreeMap::new();
        let more = found
            .more
            .iter()
            .filter(|i| i.holds.iter().any(|t| self.ties.contains(t)));
        let selected = found
            .items
            .iter()
            .chain(more)
            .filter(|i| {
                let year = i.day.day.map_or(0, |d| d.0);
                let n = counted.entry(year).or_insert(0usize);
                let part = *n / spaces::FILES;
                *n += 1;
                self.years
                    .as_ref()
                    .is_none_or(|years| years.contains(&(year, part)))
            })
            .take(spaces::FILES + 1)
            .cloned()
            .collect::<Vec<_>>();
        if selected.is_empty() || selected.len() > spaces::FILES && !plant("collect-over-limit") {
            return Err("Choose up to 200 files.".into());
        }
        Ok(selected)
    }
}

pub struct Order {
    choice: Choice,
    offer: Arc<Offer>,
}
impl Order {
    pub fn action(self, programs: &Path) -> Result<Action> {
        let title = self.offer.title.clone();
        let items = self.choice.select(&self.offer.found)?;
        let mine = Mine::new(programs).map_err(|e| e.to_string())?;
        let settings = settings_for(&mine, &self.offer.scope)?;
        let roots = working_set(&settings);
        for i in &items {
            let item = Item {
                root: i.folder.clone(),
                path: i.path.clone(),
                ..Default::default()
            };
            if !item.allowed(&roots) {
                return Err(AGAIN.into());
            }
            item.path()?;
        }
        let shown = Shown::collected(title, items).map_err(|e| e.to_string())?;
        let mut space = shown.space("");
        space.made = None;
        if crate::view::german() {
            for group in &mut space.groups {
                group.name = in_german(&group.name);
            }
        }
        Ok(Action::Collect {
            space: Box::new(space),
            another: self.choice.another,
        })
    }
}

/// The months as the headings of a collection write them, in English and in German.
pub const MONTHS: [(&str, &str); 12] = [
    ("Jan", "Jan"),
    ("Feb", "Feb"),
    ("Mar", "März"),
    ("Apr", "Apr"),
    ("May", "Mai"),
    ("Jun", "Juni"),
    ("Jul", "Juli"),
    ("Aug", "Aug"),
    ("Sep", "Sept"),
    ("Oct", "Okt"),
    ("Nov", "Nov"),
    ("Dec", "Dez"),
];

/// A heading of a collection: "Jan–Mar 2024", "2024", "No date".
fn in_german(heading: &str) -> String {
    if heading == "No date" {
        return "Ohne Datum".into();
    }
    let each = MONTHS.iter();
    each.fold(heading.to_owned(), |all, (english, german)| {
        all.replace(english, german)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{choose, profile};
    use jsr_engine::{Engine, Folder, Input, Options, Source, SourceEvent, SourceFile};
    use jsr_settings::Edit;
    type Done = std::result::Result<(), Box<dyn std::error::Error>>;

    struct Letters;
    const FILES: &[(&str, &str)] = &[
        ("Case/Harbour Clinic.txt", "Opening day"),
        ("Case/a.txt", "Harbour Clinic, contract HC-4092"),
        ("Case/b.txt", "Invoice for Harbour Clinic, HC-4092"),
        ("Case/copy.txt", "Invoice for Harbour Clinic, HC-4092"),
        ("Case/other.txt", "Harbour Street Clinic"),
        ("Else/d.txt", "Harbour Clinic plans"),
        ("Private/d.txt", "Harbour Clinic confidential"),
        ("Private/secret.txt", "Street confidential"),
        ("Else/extra.txt", "Project HC-4092"),
        ("Mill/a.txt", "North Mill, job 24K03\nRoom 36B12"),
        ("Mill/b.txt", "Offer to North Mill, 24K03\nRoom 36B12"),
        ("Mill/job.txt", "Screws for 24K03"),
        ("Mill/room.txt", "Keys of 36B12"),
        ("Case/map.csv", "Street,plans"),
    ];
    impl Source for Letters {
        fn events(
            &self,
            _: &Folder,
            _: &Options,
        ) -> jsr_engine::Result<Box<dyn Iterator<Item = jsr_engine::Result<SourceEvent>>>> {
            Ok(Box::new(FILES.iter().map(|(path, text)| {
                Ok(SourceEvent::File(SourceFile {
                    path: path.as_bytes().to_vec(),
                    size: text.len() as u64,
                    mtime: 1,
                }))
            })))
        }
        fn open(&self, _: &Folder, path: &[u8]) -> std::io::Result<Input> {
            let (_, body) = FILES
                .iter()
                .find(|(p, _)| p.as_bytes() == path)
                .ok_or(std::io::ErrorKind::NotFound)?;
            Ok(Input::Generated(body.as_bytes().to_vec()))
        }
    }

    fn query(id: u32, clues: Value) -> Query {
        serde_json::from_value(json!({"id":id,"question":"Harbour Clinic","scope":"scope","stamp":"stamp","clues":clues})).unwrap()
    }

    #[test]
    fn collect_names_share_one_row_and_respect_scope() -> Done {
        let (root, places) = profile("collect-names", &["docs/Case"])?;
        let docs = root.join("docs");
        let ix = root.join("index");
        Engine::open(&ix, Options::default())?.run(
            std::slice::from_ref(&docs),
            &Letters,
            &mut std::io::sink(),
        )?;
        let index = SearchIndex::open(&ix)?;
        choose(&places, Edit::Add(docs.clone()))?;
        let settings = choose(
            &places,
            Edit::Exclusion {
                folder: Some(docs),
                entry: "Private/".into(),
                leave_out: true,
            },
        )?;
        let q = query(1, json!({"folder":0,"subfolder":"Case","kind":"documents"}));
        let names = vec![
            "HC-4092".into(),
            "Street".into(),
            "Missing".into(),
            "confidential".into(),
            "plans".into(),
        ];
        let found = find(&index, &settings, &q, &names)?;
        assert_eq!(found.items.len(), 4);
        assert!(
            found
                .items
                .iter()
                .all(|i| i.path.starts_with(b"Case/") && i.path.ends_with(b".txt"))
        );
        let offer = Offer {
            title: title(&found),
            scope: String::new(),
            found,
        };
        let message = offer.message(1, 2);
        assert_eq!(message["added"], json!([0, 1, 0, 0, 0]));
        assert_eq!(message["name"], "Harbour Clinic");
        assert_eq!(message["years"]["0"], 4);
        assert_eq!(find(&index, &settings, &q, &[])?.items.len(), 3);
        let all = find(&index, &settings, &query(1, json!({})), &names)?;
        assert!(!all.items.iter().any(|i| i.path.starts_with(b"Private/")));
        assert!(find(&index, &settings, &q, &["X".into()]).is_err());
        drop(index);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn collect_offers_a_repeated_reference_but_not_a_shared_word() -> Done {
        let (root, _) = profile("collect-ties", &["docs"])?;
        let docs = root.join("docs");
        let ix = root.join("index");
        Engine::open(&ix, Options::default())?.run(&[docs], &Letters, &mut std::io::sink())?;
        let index = SearchIndex::open(&ix)?;
        // Of the two in the mill's files only the job's number stands beside the name.
        for (name, number) in [("Harbour Clinic", "HC-4092"), ("North Mill", "24K03")] {
            let found = gather::collect_in(&index, &Request::new(name), &[], |_, _| true)?;
            let offered: Vec<_> = found.ties.iter().map(|t| t.text.as_str()).collect();
            assert_eq!(offered, [number]);
            assert_eq!(found.more.len(), 1);
            assert_eq!(found.more[0].holds, [0]);
        }
        drop(index);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn only_different_files_in_the_current_folders_that_name_the_whole_client_count() -> Done {
        let (root, places) = profile("collect", &["docs/Case"])?;
        let docs = root.join("docs");
        let ix = root.join("index");
        Engine::open(&ix, Options::default())?.run(
            std::slice::from_ref(&docs),
            &Letters,
            &mut std::io::sink(),
        )?;
        let index = SearchIndex::open(&ix)?;
        choose(&places, Edit::Add(docs.clone()))?;
        let settings = choose(
            &places,
            Edit::Exclusion {
                folder: Some(docs),
                entry: "Private/".into(),
                leave_out: true,
            },
        )?;
        let ask = |c| find(&index, &settings, &query(1, c), &[]);
        let all = ask(json!({}))?;
        assert_eq!(all.items.len(), 4);
        assert!(all.items.iter().all(|i| !i.path.starts_with(b"Private")));
        let here = ask(json!({"folder":0,"subfolder":"Case","kind":"documents"}))?;
        assert_eq!(here.items.len(), 3);
        assert_eq!(here.items.iter().map(|i| i.copies.len()).sum::<usize>(), 1);
        assert!(ask(json!({"kind":"pdf"})).is_err());
        assert!(ask(json!({"without":"street"})).is_err());
        assert!(ask(json!({"start":"2024-01-01","startSecond":1})).is_err());
        drop(index);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn a_name_typed_small_is_written_as_most_files_write_it() {
        let lines = [
            "Laura Renner, Lindenweg 4",
            "RENNER",
            "Dear Mrs Renner,",
            "prerenner",
        ];
        let form = |asked| as_written(asked, lines.into_iter());
        assert_eq!(form("renner"), "Renner");
        assert_eq!(form("Renner"), "Renner");
        assert_eq!(form("laura renner"), "Laura Renner");
        assert_eq!(form("rennerin"), "rennerin");
        assert_eq!(as_written("öl", ["Öl", "x"].into_iter()), "Öl");
    }

    #[test]
    fn one_card_for_two_ties_and_only_the_chosen_years_up_to_two_hundred() -> Done {
        let row = |year, holds| {
            let mut item = gather::Item::default();
            item.day.day = Some((year, 1, 1));
            item.holds = holds;
            item
        };
        let found = Gathered {
            items: vec![row(2024, vec![]); 199],
            more: vec![
                row(2024, vec![0, 1]),
                row(2025, vec![1]),
                row(2024, vec![2]),
            ],
            ..Default::default()
        };
        let mut choice = Choice {
            revision: 0,
            id: 1,
            ties: [0, 1].into(),
            years: None,
            another: false,
        };
        assert!(choice.select(&found).is_err());
        choice.years = Some([(2024, 0)].into());
        assert_eq!(choice.select(&found)?.len(), 200);
        choice.years = Some([(2025, 0)].into());
        assert_eq!(choice.select(&found)?.len(), 1);
        Ok(())
    }

    #[test]
    fn the_headings_of_a_collection_are_german_in_the_german_window() {
        for (english, german) in [
            ("Mar 2024", "März 2024"),
            ("Oct–Dec 2023", "Okt–Dez 2023"),
            ("2024", "2024"),
            ("No date", "Ohne Datum"),
        ] {
            assert_eq!(in_german(english), german);
        }
    }

    #[test]
    fn only_the_last_set_of_names_can_publish_or_make_a_space() {
        let original = Arc::new(Offer {
            title: "Clinic".into(),
            scope: String::new(),
            found: Gathered::default(),
        });
        let collector = Collector {
            wake: mpsc::sync_channel(1).0,
            state: Arc::new(Mutex::new(Latest {
                question: Some(query(7, json!({}))),
                ready: Some(original.clone()),
                original: Some(original),
                ..Default::default()
            })),
        };
        let choose = |revision| {
            collector.order(Choice {
                id: 7,
                revision,
                ties: BTreeSet::new(),
                years: None,
                another: false,
            })
        };
        collector.ask(7, "a".into(), 1, vec!["One".into()]);
        assert!(choose(1).is_err());
        let (_, old) = collector.state.lock().unwrap().next().unwrap();
        collector.ask(7, "a".into(), 2, vec!["Two".into()]);
        {
            let state = collector.state.lock().unwrap();
            assert!(!state.current(7, old.revision));
            assert!(state.current(7, 2));
        }
        collector.ask(7, "a".into(), 3, vec![]);
        assert!(choose(2).is_err());
        assert!(choose(0).is_ok());
        assert!(collector.state.lock().unwrap().next().is_none());
    }

    #[test]
    fn a_replaced_question_can_neither_publish_nor_be_collected() {
        let mut latest = Latest {
            question: Some(query(7, json!({}))),
            pending: Some(Job {
                at: "a".into(),
                revision: 0,
                names: Vec::new(),
                title: None,
            }),
            ..Default::default()
        };
        let (running, _) = latest.next().unwrap();
        latest.question = Some(query(8, json!({})));
        assert!(!latest.accepts(running.id));
        assert!(latest.accepts(8));
        latest.ready = Some(Arc::new(Offer {
            title: String::new(),
            scope: String::new(),
            found: Gathered::default(),
        }));
        let collector = Collector {
            wake: mpsc::sync_channel(1).0,
            state: Arc::new(Mutex::new(latest)),
        };
        let choose = |id| {
            collector.order(Choice {
                revision: 0,
                id,
                ties: BTreeSet::new(),
                years: None,
                another: false,
            })
        };
        assert!(choose(7).is_err());
        assert!(choose(8).is_ok());
        assert!(choose(8).is_ok());
        collector.replace(Some(query(9, json!({}))));
        assert!(choose(8).is_err());
        assert!(choose(9).is_err());
    }
}
