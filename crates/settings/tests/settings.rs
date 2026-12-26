#![allow(clippy::unwrap_used, clippy::panic)]
#[cfg(unix)]
use jsr_settings::working_set;
use jsr_settings::{Edit, Pace, Settings, Switch, Work, edit};
use jsr_sys::Places;
use std::{
    fs,
    path::PathBuf,
    sync::{
        Barrier,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf, Places);
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "jsr-setting-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let places = Places {
            settings: root.join("settings"),
            data: root.join("data"),
            models: root.join("data/models"),
            run: root.join("run"),
        };
        Self(root, places)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn writers_with_the_same_change_cannot_overwrite_one_another() {
    let fixture = Fixture::new();
    let places = &fixture.1;
    edit(places, None, Edit::Add(fixture.0.clone())).unwrap();
    let barrier = Barrier::new(2);
    let results = thread::scope(|scope| {
        let writer = |change| {
            let old = Settings::read(places).unwrap().change;
            barrier.wait();
            edit(places, old, change)
        };
        let pause = scope.spawn(move || writer(Edit::Work(Work::Paused)));
        let pace = scope.spawn(move || writer(Edit::Pace(Pace::Full)));
        [pause.join().unwrap(), pace.join().unwrap()]
    });
    let race = Settings::read(places).unwrap();
    assert_eq!(race.change, Some(2));
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    let (a, b) = (results[0].is_ok(), results[1].is_ok());
    assert_eq!(race.work == Work::Paused, a);
    assert_eq!(race.pace == Pace::Full, b);
    assert!(results.into_iter().any(|r| {
        r.err()
            .is_some_and(|e| e.to_string().contains("settings changed meanwhile"))
    }));
    assert_eq!(
        fs::read_to_string(places.settings.join("changes.log"))
            .unwrap()
            .lines()
            .count(),
        2
    );
}

#[cfg(unix)]
#[test]
fn working_set_follows_nested_doubled_and_unreachable_choices() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let fixture = Fixture::new();
    let places = &fixture.1;
    let outer = fixture.0.join("outer");
    let mid = outer.join("mid");
    let inner = mid.join("inner");
    let alias = fixture.0.join("alias");
    let external = fixture.0.join("external");
    let missing = fixture.0.join("missing");
    fs::create_dir_all(&inner).unwrap();
    fs::create_dir(&alias).unwrap();
    fs::create_dir(&external).unwrap();
    fs::create_dir(&missing).unwrap();
    for (i, chosen) in [&inner, &outer, &alias, &external, &missing]
        .into_iter()
        .enumerate()
    {
        let expected = (i != 0).then_some(i as u64);
        edit(places, expected, Edit::Add(chosen.clone())).unwrap();
    }
    edit(
        places,
        Some(5),
        Edit::Exclusion {
            folder: Some(inner.clone()),
            entry: "gone.txt".into(),
            leave_out: true,
        },
    )
    .unwrap();
    edit(
        places,
        Some(6),
        Edit::Exclusion {
            folder: Some(external.clone()),
            entry: "*.md".into(),
            leave_out: true,
        },
    )
    .unwrap();
    fs::remove_dir(&alias).unwrap();
    symlink("outer", &alias).unwrap();
    fs::remove_dir(&external).unwrap();
    symlink("outer/mid/inner", &external).unwrap();
    fs::remove_dir(&missing).unwrap();
    let settings = Settings::read(places).unwrap();
    let check = |working: Vec<jsr_settings::WorkingFolder<'_>>, case, reachable| {
        assert_eq!(
            working.iter().map(|f| f.path).collect::<Vec<_>>(),
            [&outer, &missing],
            "{case}"
        );
        assert_eq!(working[0].resolved.is_some(), reachable, "{case}");
        assert!(working[1].resolved.is_none(), "{case}");
        for name in [b"gone.txt".as_slice(), b"note.md"] {
            assert!(
                working[0].excludes(&[b"mid", b"inner", name], false),
                "{case}"
            );
            assert!(!working[0].excludes(&[b"mid", name], false), "{case}");
        }
    };
    check(working_set(&settings), "reachable", true);
    let original = fs::metadata(&mid).unwrap().permissions();
    fs::set_permissions(&mid, fs::Permissions::from_mode(0o000)).unwrap();
    let closed = fs::metadata(&inner)
        .is_err()
        .then(|| working_set(&settings));
    fs::set_permissions(&mid, original).unwrap();
    if let Some(working) = closed {
        check(working, "closed between choices", true);
    } else {
        eprintln!("closed-folder case needs an account that obeys mode 000");
    }
    let away = fixture.0.join("away");
    fs::rename(&outer, &away).unwrap();
    check(
        working_set(&settings),
        "both missing with dangling links to both",
        false,
    );
    fs::create_dir(&outer).unwrap();
    check(working_set(&settings), "outer present but empty", true);
    fs::remove_dir(&outer).unwrap();
    fs::rename(&away, &outer).unwrap();
    let settings = edit(places, settings.change, Edit::Remove(outer.clone()))
        .unwrap()
        .settings;
    let working = working_set(&settings);
    assert_eq!(
        working.iter().map(|f| f.path).collect::<Vec<_>>(),
        [&alias, &missing]
    );
    let settings = edit(places, settings.change, Edit::Remove(alias.clone()))
        .unwrap()
        .settings;
    let working = working_set(&settings);
    assert_eq!(
        working.iter().map(|f| f.path).collect::<Vec<_>>(),
        [&inner, &missing]
    );
}

#[test]
fn an_unreadable_file_cannot_be_reset_by_an_edit() {
    let fixture = Fixture::new();
    let places = &fixture.1;
    edit(places, None, Edit::Add(fixture.0.clone())).unwrap();
    let file = places.settings.join("settings.json");
    let log = places.settings.join("changes.log");
    let bad = b"{\n\"form\":1,\n\"change\":";
    fs::write(&file, bad).unwrap();
    let before = fs::read(&log).unwrap();
    assert!(edit(places, None, Edit::Work(Work::Paused)).is_err());
    assert_eq!(fs::read(&file).unwrap(), bad);
    assert_eq!(fs::read(&log).unwrap(), before);
}

#[cfg(feature = "letter")]
#[test]
fn where_the_bar_was_put_outlasts_a_restart_and_leaves_the_display_choices_alone() {
    use jsr_settings::window;
    let f = Fixture::new();
    let place = |bar: u16, wide: Option<u16>| -> window::Place {
        serde_json::from_value(serde_json::json!({"bar":[bar,0],"file":[1000,0],"wide":wide}))
            .unwrap()
    };
    assert_eq!(window::place(&f.1).unwrap(), None);
    window::keep_place(&f.1, place(380, None)).unwrap();
    assert_eq!(window::place(&f.1).unwrap(), Some(place(380, None)));
    let (seen, look) = window::read(&f.1).unwrap();
    window::keep_place(&f.1, place(520, Some(700))).unwrap();
    assert_eq!(window::read(&f.1).unwrap().0, seen);
    let mut other = serde_json::to_value(look).unwrap();
    other["larger"] = true.into();
    window::save(&f.1, &seen, serde_json::from_value(other).unwrap()).unwrap();
    assert_eq!(window::place(&f.1).unwrap(), Some(place(520, Some(700))));
    assert!(window::keep_place(&f.1, place(1001, None)).is_err());
    assert!(window::keep_place(&f.1, place(0, Some(99))).is_err());
    // A file of an earlier window, with the border it had, opens and loses only the border.
    let file = f.1.settings.join("window.json");
    let mut old: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("place");
    old["split"] = 380.into();
    fs::write(&file, old.to_string()).unwrap();
    assert_eq!(window::place(&f.1).unwrap(), None);
    window::keep_place(&f.1, place(40, None)).unwrap();
    assert_eq!(window::place(&f.1).unwrap(), Some(place(40, None)));
    assert_eq!(window::read(&f.1).unwrap().0, "2");
}

#[cfg(feature = "letter")]
#[test]
fn not_now_for_a_scan_language_outlasts_a_restart_and_display_choices() {
    use jsr_settings::window;
    let f = Fixture::new();
    assert!(window::not_now(&f.1).unwrap().is_empty());
    window::answer_not_now(&f.1, "deu").unwrap();
    window::answer_not_now(&f.1, "deu").unwrap();
    assert_eq!(window::not_now(&f.1).unwrap(), ["deu"]);
    // The display choices keep working with the revision they now show.
    let (seen, _) = window::read(&f.1).unwrap();
    let dark: window::Look =
        serde_json::from_str(r#"{"appearance":"dark","larger":true,"previews":true}"#).unwrap();
    assert!(window::save(&f.1, &seen, dark).unwrap());
    window::answer_not_now(&f.1, "fra").unwrap();
    assert_eq!(window::not_now(&f.1).unwrap(), ["deu", "fra"]);
    let (seen_after, look) = window::read(&f.1).unwrap();
    assert!(look == dark);
    // An answer leaves the revision alone: a panel opened before it can still save.
    let (now, _) = window::read(&f.1).unwrap();
    assert_eq!(seen_after, now);
    assert!(window::answer_not_now(&f.1, "../x").is_err());
    // A file written before answers existed is read as before.
    fs::write(
        f.1.settings.join("window.json"),
        r#"{"form":1,"change":4,"look":{"appearance":"light","larger":false,"previews":true}}"#,
    )
    .unwrap();
    assert!(window::not_now(&f.1).unwrap().is_empty());
}

#[test]
fn picture_search_is_on_until_turned_off_and_the_choice_is_written_only_then() {
    let fixture = Fixture::new();
    let places = &fixture.1;
    let file = || fs::read_to_string(places.settings.join("settings.json")).unwrap();
    let mut saved = edit(places, None, Edit::Pace(Pace::Full)).unwrap().settings;
    assert_eq!(saved.pictures, Switch::On);
    assert!(!file().contains("pictures"));
    for choice in [Switch::Off, Switch::On] {
        saved = edit(places, saved.change, Edit::Pictures(choice))
            .unwrap()
            .settings;
        let read = Settings::read(places).unwrap();
        assert_eq!((read.pictures, read.pace), (choice, Pace::Full));
        assert_eq!(read.has_own("work.pictures"), choice == Switch::Off);
        assert!(file().contains("pictures"));
    }
    // Listening to recordings is a choice of its own, kept the same way.
    assert!(!file().contains("recordings"));
    saved = edit(places, saved.change, Edit::Recordings(Switch::Off))
        .unwrap()
        .settings;
    assert_eq!(
        (saved.pictures, saved.recordings),
        (Switch::On, Switch::Off)
    );
    let read = Settings::read(places).unwrap();
    assert!(read.recordings == Switch::Off && read.has_own("work.recordings"));
}
