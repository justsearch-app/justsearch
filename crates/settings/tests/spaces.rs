//! What stands on the right side of the window survives everything that can happen to its file.
#![allow(clippy::unwrap_used, clippy::panic)]
use jsr_settings::spaces::{
    Bytes, DRAWN, Drawn, FILES, Face, Form, Found, Group, Kept, Kind, Link, Made, Mail, NAME,
    NoRoom, Passage, Refused, Said, Space, Spaces, Spot, View, add, change, fits, heard, is_day,
    join, meet, merge, news, own_name, read, save, step,
};
use jsr_sys::Places;
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

#[path = "spaces/games.rs"]
mod games;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Home(PathBuf, Places);
impl Home {
    fn new() -> Self {
        Self::within(&std::env::temp_dir())
    }
    fn within(folder: &std::path::Path) -> Self {
        let root = folder.join(format!(
            "jsr-spaces-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let places = Places {
            settings: root.join("settings"),
            data: root.join("data"),
            models: root.join("data/models"),
            run: root.join("run"),
        };
        Self(root, places)
    }
    fn file(&self) -> PathBuf {
        self.1.data.join(NAME)
    }
    fn write(&self, bytes: &[u8]) {
        fs::write(self.file(), bytes).unwrap();
    }
    fn loaded(&self) -> (u64, Spaces) {
        match read(&self.1).unwrap() {
            Found::Saved { change, spaces } => (change, spaces),
            _ => panic!("not readable"),
        }
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A number of its own for each path.
fn number(path: &[u8]) -> u64 {
    path.iter()
        .fold(7, |n, b| (n * 31 + u64::from(*b)) % (1 << 40))
        + 1
}

fn kept(path: &[u8]) -> Kept {
    Kept {
        id: number(path),
        folder: Bytes(b"/home/a/Documents".to_vec()),
        path: Bytes(path.to_vec()),
        fingerprint: Some("a1".repeat(32)),
        size: 2048,
        mtime: 1_772_445_600_123_456_789,
        view: Some(View {
            v: 1,
            form: Form::Pages,
            page: Some(7),
            line: None,
            column: None,
            top: 0.25,
            zoom: 0.,
        }),
        spot: Spot {
            x: -40,
            y: 12,
            w: 700,
            h: 900,
            own: false,
        },
        passage: None,
        said: None,
        mail: None,
        drawn: Vec::new(),
        face: None,
    }
}

fn passage(path: &[u8], words: &str) -> Kept {
    Kept {
        id: number(words.as_bytes()),
        passage: Some(Passage {
            words: words.into(),
            before: "In the spring ".into(),
            after: ", as before".into(),
            page: Some(3),
            line: None,
        }),
        ..kept(path)
    }
}

fn link(from: u64, to: u64) -> Link {
    Link {
        id: from * 3 + to * 5 + (1 << 45),
        from,
        to,
        word: String::new(),
    }
}

fn group(name: &str, cards: &[u64]) -> Group {
    Group {
        id: number(name.as_bytes()) + (1 << 46),
        name: name.into(),
        cards: cards.to_vec(),
    }
}

fn school() -> Spaces {
    Spaces {
        current: 2,
        spaces: vec![
            Space {
                id: 1,
                name: String::new(),
                files: vec![kept(b"Tax/2024.pdf")],
                ..Space::default()
            },
            Space {
                id: 2,
                name: "Klasse 7b <b>".into(),
                files: vec![
                    kept(b"Plan \xff\xfe.pdf"),
                    kept("Prüfung.md".as_bytes()),
                    passage(
                        "Prüfung.md".as_bytes(),
                        "Zwei Seiten\nüber die <b>Schwalbe</b>",
                    ),
                ],
                groups: vec![group("Biologie", &[number("Prüfung.md".as_bytes())])],
                links: vec![Link {
                    word: "belegt".into(),
                    ..link(number(b"Plan \xff\xfe.pdf"), group("Biologie", &[]).id)
                }],
                drawn: Vec::new(),
                made: None,
            },
        ],
    }
}

#[test]
fn several_spaces_come_back_as_they_were_also_with_names_that_are_no_text() {
    let home = Home::new();
    let (change, empty) = home.loaded();
    assert_eq!((change, &empty), (0, &Spaces::default()));
    assert!(!home.1.data.exists(), "reading makes nothing");
    let saved = save(&home.1, Some(0), &school()).unwrap();
    assert_eq!((saved.change, saved.aside), (1, None));
    assert_eq!(home.loaded(), (1, school()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(home.file()).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "names of private files are the owner's");
    }
}

#[test]
fn an_unreadable_file_is_set_aside_each_time_and_never_written_over() {
    let home = Home::new();
    save(&home.1, Some(0), &school()).unwrap();
    let whole = fs::read(home.file()).unwrap();
    let mut far: serde_json::Value = serde_json::from_slice(&whole).unwrap();
    far["spaces"][0]["files"][0]["view"]["top"] = 7.into();
    let mut twice: serde_json::Value = serde_json::from_slice(&whole).unwrap();
    twice["spaces"][1]["id"] = 1.into();
    let mut words: serde_json::Value = serde_json::from_slice(&whole).unwrap();
    words["spaces"][0]["files"][0]["view"]["text"] = "Dear Anna".into();
    let mut long: serde_json::Value = serde_json::from_slice(&whole).unwrap();
    long["spaces"][1]["files"][2]["passage"]["words"] = "x".repeat(4001).into();
    let mut shared: serde_json::Value = serde_json::from_slice(&whole).unwrap();
    shared["spaces"][0]["files"][0]["id"] = shared["spaces"][1]["files"][0]["id"].clone();
    let damaged = [
        b"".to_vec(),
        whole[..whole.len() / 2].to_vec(),
        b"{\"form\":2,\"change\":3}".to_vec(),
        far.to_string().into_bytes(),
        twice.to_string().into_bytes(),
        words.to_string().into_bytes(),
        long.to_string().into_bytes(),
        shared.to_string().into_bytes(),
        vec![b' '; 9 * 1024 * 1024],
    ];
    let mut seen = Vec::new();
    for bytes in &damaged {
        home.write(bytes);
        assert!(matches!(read(&home.1).unwrap(), Found::Damaged));
        assert_eq!(
            &fs::read(home.file()).unwrap(),
            bytes,
            "reading changes nothing"
        );
        let aside = save(&home.1, None, &Spaces::default()).unwrap().aside;
        seen.push(aside.expect("said where it went"));
        assert_eq!(home.loaded().1, Spaces::default());
    }
    for (path, bytes) in seen.iter().zip(&damaged) {
        assert_eq!(&fs::read(path).unwrap(), bytes, "{}", path.display());
        assert!(own_name(path.file_name().unwrap().to_str().unwrap()));
    }
    // No room beside it: the damaged file itself stays instead.
    home.write(b"the tenth");
    assert!(matches!(
        save(&home.1, None, &Spaces::default()),
        Err(Refused::Aside)
    ));
    assert_eq!(fs::read(home.file()).unwrap(), b"the tenth");
}

#[test]
fn the_file_of_a_newer_version_is_neither_shown_nor_changed() {
    let home = Home::new();
    save(&home.1, Some(0), &school()).unwrap();
    let newer = br#"{"form":6,"change":9,"boards":[]}"#;
    home.write(newer);
    assert!(matches!(read(&home.1).unwrap(), Found::Newer));
    for seen in [None, Some(1), Some(9)] {
        assert!(matches!(
            save(&home.1, seen, &Spaces::default()),
            Err(Refused::Newer)
        ));
    }
    assert_eq!(fs::read(home.file()).unwrap(), newer);
}

#[test]
fn a_second_window_does_not_overwrite_what_it_has_not_seen() {
    let home = Home::new();
    save(&home.1, Some(0), &school()).unwrap();
    for unseen in [None, Some(0), Some(5)] {
        assert!(matches!(
            save(&home.1, unseen, &Spaces::default()),
            Err(Refused::Elsewhere)
        ));
    }
    assert_eq!(home.loaded(), (1, school()));
    assert_eq!(
        save(&home.1, Some(1), &Spaces::default()).unwrap().change,
        2
    );
    // Taken away by hand: what the window holds is all there is.
    fs::remove_file(home.file()).unwrap();
    assert_eq!(save(&home.1, Some(2), &school()).unwrap().change, 3);
    assert_eq!(home.loaded(), (3, school()));
}

#[test]
fn a_save_that_fails_or_was_cut_short_leaves_the_last_whole_one() {
    let home = Home::new();
    save(&home.1, Some(0), &school()).unwrap();
    let cut = home.1.data.join(format!(".{NAME}.77-123.new"));
    fs::write(&cut, b"{\"form\":2,\"chan").unwrap();
    assert_eq!(home.loaded(), (1, school()));
    let mut crowded = school();
    crowded.spaces[0].files = vec![kept(b"a"); 2];
    assert!(matches!(
        save(&home.1, Some(1), &crowded),
        Err(Refused::Disk(_))
    ));
    assert_eq!(home.loaded(), (1, school()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let lock = |mode| {
            fs::set_permissions(&home.1.data, fs::Permissions::from_mode(mode)).unwrap();
        };
        lock(0o500);
        let refused = save(&home.1, Some(1), &Spaces::default());
        lock(0o700);
        assert!(matches!(refused, Err(Refused::Disk(_))));
        assert_eq!(home.loaded(), (1, school()));
    }
    save(&home.1, Some(1), &Spaces::default()).unwrap();
    assert!(!cut.exists(), "the next save clears what was cut short");
}

fn with(id: u32, name: &str, paths: &[&str]) -> Space {
    Space {
        id,
        name: name.into(),
        files: paths.iter().map(|path| kept(path.as_bytes())).collect(),
        ..Space::default()
    }
}

fn all(spaces: Vec<Space>) -> Spaces {
    Spaces { current: 1, spaces }
}

fn paths(space: &Space) -> Vec<String> {
    let text = |file: &Kept| String::from_utf8_lossy(&file.path.0).into_owned();
    space.files.iter().map(text).collect()
}

#[test]
fn what_two_windows_kept_is_all_there_afterwards() {
    let base = all(vec![with(1, "", &["a", "b", "c"]), with(2, "Old", &["o"])]);
    // Here: a taken out, d kept, b read on, Old removed, School added.
    let mut mine = all(vec![
        with(1, "Home", &["b", "c", "d"]),
        with(3, "School", &["s"]),
    ]);
    mine.current = 3;
    mine.spaces[0].files[0].spot.x = 99;
    // There: c taken out, e kept, another Space under the same number.
    let theirs = all(vec![
        with(1, "", &["a", "b", "e"]),
        with(2, "Old", &["o"]),
        with(3, "Work", &["w"]),
    ]);
    let merged = merge(&base, &mine, &theirs);
    let spaces = &merged.spaces.spaces;
    assert_eq!(
        spaces
            .iter()
            .map(|s| (s.id, s.name.as_str()))
            .collect::<Vec<_>>(),
        [(1, "Home"), (3, "Work"), (4, "School")]
    );
    assert_eq!(paths(&spaces[0]), ["b", "e", "d"]);
    assert_eq!(spaces[0].files[0].spot.x, 99);
    assert_eq!(
        (paths(&spaces[1]), paths(&spaces[2])),
        (vec!["w".into()], vec!["s".into()])
    );
    assert_eq!(
        (merged.renumbered, merged.spaces.current),
        (vec![(3, 4)], 4)
    );
    // Removed on one side, filled on the other: it stays.
    let filled = all(vec![with(1, "", &[]), with(2, "Old", &["o", "new"])]);
    let removed = all(vec![with(1, "", &[])]);
    let start = all(vec![with(1, "", &[]), with(2, "Old", &["o"])]);
    for (mine, theirs) in [(&filled, &removed), (&removed, &filled)] {
        let merged = merge(&start, mine, theirs).spaces;
        assert_eq!(paths(&merged.spaces[1]), ["o", "new"]);
    }
}

#[test]
fn a_removed_space_comes_back_into_what_became_of_it() {
    let before = all(vec![with(1, "", &[]), with(9, "Birds", &["a", "b"])]);
    let after = all(vec![with(1, "", &[])]);
    // Nobody touched it since: it is simply there again.
    assert_eq!(merge(&after, &before, &after).spaces.spaces, before.spaces);
    // Another window filled it, so it stayed: there is one Space, with what both had.
    let mut now = all(vec![with(1, "", &[]), with(9, "Swifts", &["b", "c"])]);
    now.spaces[1].files[0].spot.x = 5;
    let merged = merge(&after, &before, &now).spaces;
    assert_eq!(merged.spaces.len(), 2);
    let space = &merged.spaces[1];
    assert_eq!((space.id, space.name.as_str()), (9, "Swifts"));
    assert_eq!(paths(space), ["b", "c", "a"]);
    assert_eq!(space.files[0].spot.x, 5);
}

/// A file kept in this window, under a number only this window knows.
fn here(path: &str, id: u64) -> Kept {
    Kept {
        id,
        ..kept(path.as_bytes())
    }
}

#[test]
fn what_two_windows_did_to_the_same_cards_is_all_there() {
    let n = |path: &str| number(path.as_bytes());
    let mut base = all(vec![
        with(1, "", &["a", "b", "c", "d"]),
        with(2, "Else", &[]),
    ]);
    base.spaces[0].groups = vec![group("G", &[n("a"), n("b")])];
    base.spaces[0].links = vec![link(n("a"), n("b")), link(n("b"), n("c"))];
    // Here: a moved, c into the group, the group named, a line drawn to it, x kept.
    let mut mine = base.clone();
    let space = &mut mine.spaces[0];
    space.files[0].spot.x = 500;
    space.files.push(here("x", 11));
    space.groups[0].name = "Birds".into();
    space.groups[0].cards.push(n("c"));
    space.links.push(link(n("d"), space.groups[0].id));
    space.links.push(link(n("a"), 11));
    // There: a read on, b taken out with its lines, d to the other Space, x kept as well.
    let mut theirs = base.clone();
    let space = &mut theirs.spaces[0];
    space.files[0].view.as_mut().unwrap().page = Some(90);
    let d = space.files.remove(3);
    space.files.remove(1);
    space.groups[0].cards = vec![n("a")];
    space.links.clear();
    space.files.push(here("x", 12));
    theirs.spaces[1].files.push(d);
    let merged = merge(&base, &mine, &theirs).spaces;
    let (one, two) = (&merged.spaces[0], &merged.spaces[1]);
    assert_eq!(
        (paths(one), paths(two)),
        (["a", "c", "x"].map(String::from).to_vec(), vec!["d".into()])
    );
    assert_eq!(one.files[0].spot.x, 500);
    assert_eq!(one.files[0].view.unwrap().page, Some(90));
    assert_eq!(one.groups[0].name, "Birds");
    assert_eq!(one.groups[0].cards, [n("a"), n("c")]);
    // The file kept in both is there once, with the line drawn to it here; lines to what is
    // gone or elsewhere are gone.
    let ends: Vec<_> = one.links.iter().map(|link| (link.from, link.to)).collect();
    assert_eq!(ends, [(n("a"), 12)]);
    // Sent to two different Spaces at once, a card is in one of them.
    let start = all(vec![
        with(1, "", &["a"]),
        with(2, "", &[]),
        with(3, "", &[]),
    ]);
    let sent = |to: usize| {
        let mut all = start.clone();
        let card = all.spaces[0].files.remove(0);
        all.spaces[to].files.push(card);
        all
    };
    let merged = merge(&start, &sent(1), &sent(2)).spaces;
    let held: Vec<_> = merged.spaces.iter().map(|s| s.files.len()).collect();
    assert_eq!(held, [0, 1, 0]);
}

/// No number twice, or the next save would be refused, and every one after it.
fn savable(all: &Spaces) {
    let home = Home::new();
    assert!(save(&home.1, Some(0), all).is_ok(), "{all:?}");
    assert_eq!(home.loaded().1, *all);
}

#[test]
fn what_two_windows_took_to_different_spaces_is_in_one_of_them() {
    let card = |path: &str| kept(path.as_bytes());
    let id = |path: &str| number(path.as_bytes());
    let (g, l) = (group("G", &[id("a"), id("b")]), link(id("a"), id("b")));
    let space = |n, files: &[&str], tied: bool| Space {
        id: n,
        name: n.to_string(),
        files: files.iter().map(|path| card(path)).collect(),
        groups: if tied { vec![g.clone()] } else { Vec::new() },
        links: if tied { vec![l.clone()] } else { Vec::new() },
        drawn: Vec::new(),
        made: None,
    };
    let base = all(vec![
        space(1, &["a", "b", "c"], true),
        space(2, &[], false),
        space(3, &[], false),
    ]);
    let one = all(vec![
        space(1, &["c"], false),
        space(2, &["a", "b"], true),
        space(3, &[], false),
    ]);
    let mut other = all(vec![
        space(1, &[], false),
        space(2, &[], false),
        space(3, &["a", "b", "c"], true),
    ]);
    other.spaces[2].groups[0].cards.push(id("c"));
    for (mine, theirs, at) in [(&one, &other, 1), (&other, &one, 2)] {
        let both = merge(&base, mine, theirs).spaces;
        savable(&both);
        assert_eq!(
            both.spaces[at].groups.len(),
            1,
            "with the window that saves"
        );
        assert!(
            both.spaces[at].groups[0]
                .cards
                .starts_with(&[id("a"), id("b")])
        );
        assert_eq!(both.spaces[at].links.len(), 1);
    }
    // One sends the only card away and removes the Space, the other goes on in it.
    let base = all(vec![space(1, &[], false), space(2, &["a", "b"], true)]);
    let gone = all(vec![space(1, &["a", "b"], true)]);
    let mut more = all(vec![space(1, &[], false), space(2, &["a", "b", "c"], true)]);
    more.spaces[1].groups[0].cards.push(id("c"));
    for (mine, theirs) in [(&gone, &more), (&more, &gone)] {
        let both = merge(&base, mine, theirs).spaces;
        savable(&both);
        let cards = both.spaces.iter().flat_map(|space| &space.files);
        assert_eq!(cards.count(), 3);
        assert_eq!(both.spaces.iter().map(|s| s.groups.len()).sum::<usize>(), 1);
    }
}

#[test]
fn a_group_that_lost_its_last_card_here_stays_for_the_one_that_came_there() {
    let id = |path: &str| number(path.as_bytes());
    let mut base = all(vec![with(1, "", &["a", "b"])]);
    base.spaces[0].groups = vec![group("G", &[id("a")])];
    let (mut out, mut into) = (base.clone(), base.clone());
    out.spaces[0].files.remove(0);
    out.spaces[0].groups.clear();
    into.spaces[0].groups[0].cards.push(id("b"));
    for (mine, theirs) in [(&out, &into), (&into, &out)] {
        let both = merge(&base, mine, theirs).spaces;
        assert_eq!(both.spaces[0].groups.len(), 1);
        assert_eq!(both.spaces[0].groups[0].cards, [id("b")]);
    }
    // Only smaller there, it goes.
    let mut less = base.clone();
    less.spaces[0].groups[0].cards = vec![id("a"), id("b")];
    let base = std::mem::replace(&mut less, base);
    out.spaces[0] = with(1, "", &["a", "b"]);
    assert!(merge(&base, &out, &less).spaces.spaces[0].groups.is_empty());
}

#[test]
fn files_kept_by_the_first_version_get_their_numbers_and_nothing_else_changes() {
    let home = Home::new();
    save(&home.1, Some(0), &school()).unwrap();
    let mut old: serde_json::Value =
        serde_json::from_slice(&fs::read(home.file()).unwrap()).unwrap();
    old["form"] = 1.into();
    old["change"] = 41.into();
    old["spaces"][1]["files"]
        .as_array_mut()
        .unwrap()
        .truncate(2);
    for space in old["spaces"].as_array_mut().unwrap() {
        let space = space.as_object_mut().unwrap();
        space.remove("groups");
        space.remove("links");
        for file in space["files"].as_array_mut().unwrap() {
            file.as_object_mut().unwrap().remove("id");
        }
    }
    let bytes = old.to_string().into_bytes();
    home.write(&bytes);
    let (change, read) = home.loaded();
    assert_eq!(
        (change, home.loaded().1),
        (41, read.clone()),
        "the same each time"
    );
    assert_eq!(
        fs::read(home.file()).unwrap(),
        bytes,
        "reading changes nothing"
    );
    let mut expected = school();
    expected.spaces[1].files.truncate(2);
    expected.spaces[1].groups.clear();
    expected.spaces[1].links.clear();
    let mut ids = Vec::new();
    let mut blank = read.clone();
    for (space, was) in blank.spaces.iter_mut().zip(&expected.spaces) {
        for (file, was) in space.files.iter_mut().zip(&was.files) {
            ids.push(std::mem::replace(&mut file.id, was.id));
        }
    }
    assert_eq!(blank, expected);
    let numbers = ids.clone();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 3);
    save(&home.1, Some(41), &read).unwrap();
    assert_eq!(home.loaded(), (42, read));
    // An older window takes out the first file: the second one is still the same card.
    let mut fewer = old.clone();
    fewer["spaces"][1]["files"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    home.write(fewer.to_string().as_bytes());
    assert_eq!(home.loaded().1.spaces[1].files[0].id, numbers[2]);
    // What the first version never wrote is no file of it.
    old["spaces"][0]["files"][0]["passage"] = serde_json::json!({"words":"Dear Anna"});
    home.write(old.to_string().as_bytes());
    assert!(matches!(
        jsr_settings::spaces::read(&home.1).unwrap(),
        Found::Damaged
    ));
}

#[test]
fn a_line_to_nothing_costs_only_itself() {
    let home = Home::new();
    let mut spaces = school();
    let space = &mut spaces.spaces[1];
    let (a, b) = (space.files[0].id, space.files[1].id);
    space.groups.push(group("Empty", &[5]));
    space.groups.push(group("Second", &[b, a]));
    space.links.push(link(a, 99));
    space.links.push(link(a, a));
    space.links.push(link(a, b));
    space.links.push(Link {
        id: 77,
        ..link(b, a)
    });
    save(&home.1, Some(0), &spaces).unwrap();
    let read = home.loaded().1;
    let (now, was) = (&read.spaces[1], &school().spaces[1]);
    assert_eq!((&now.files, &now.name), (&was.files, &was.name));
    let groups: Vec<_> = now
        .groups
        .iter()
        .map(|g| (g.name.as_str(), g.cards.clone()))
        .collect();
    assert_eq!(groups, [("Biologie", vec![b]), ("Second", vec![a])]);
    let ends: Vec<_> = now.links.iter().map(|l| (l.from, l.to)).collect();
    assert_eq!(ends, [(a, was.groups[0].id), (a, b)]);
}

#[test]
fn nothing_is_kept_that_could_not_be_read_again() {
    let home = Home::new();
    let long = "x".repeat(20_000);
    let mut spaces = Spaces::default();
    // The first ones fit for certain; asking each time would take long.
    while spaces.spaces.iter().map(|s| s.files.len()).sum::<usize>() < 340 || fits(&spaces) {
        let held = spaces.spaces.iter().map(|s| s.files.len()).sum::<usize>();
        assert!(held < 420, "names of this length do not fit everywhere");
        if spaces.spaces.last().unwrap().files.len() == FILES {
            let id = spaces.spaces.len() as u32 + 1;
            spaces.spaces.push(with(id, "", &[]));
        }
        let id =
            spaces.spaces.len() as u64 * 1000 + spaces.spaces.last().unwrap().files.len() as u64;
        let last = spaces.spaces.last_mut().unwrap();
        last.files.push(here(&long, id));
    }
    spaces.spaces.last_mut().unwrap().files.pop();
    save(&home.1, Some(0), &spaces).unwrap();
    assert_eq!(home.loaded(), (1, spaces));
}

fn numbers() -> impl FnMut() -> u64 {
    let mut n = 0u64;
    move || {
        n = n
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        n >> 1
    }
}

/// What an assistant hands over: two dated cards under one heading, numbered from 1.
fn collected(name: &str, paths: &[&[u8]]) -> Space {
    let files: Vec<Kept> = paths
        .iter()
        .zip(1..)
        .map(|(path, id)| Kept {
            id,
            said: Some(Said {
                day: Some("2025-03-14".into()),
                note: "First offer".into(),
            }),
            ..kept(path)
        })
        .collect();
    Space {
        name: name.into(),
        groups: vec![Group {
            id: 900,
            name: "March 2025".into(),
            cards: files.iter().map(|file| file.id).collect(),
        }],
        files,
        made: Some(Made {
            beside: None,
            by: "Claude".into(),
            new: true,
            theirs: false,
            turn: 0,
            sorted: None,
        }),
        ..Space::default()
    }
}

#[test]
fn what_an_assistant_puts_together_stands_beside_the_persons_own_and_changes_none_of_it() {
    let home = Home::new();
    save(&home.1, Some(0), &school()).unwrap();
    let own = |spaces: &Spaces| spaces.spaces[..2].to_vec();
    let mut random = numbers();
    let first = add(
        &home.1,
        &collected("Harbour", &[b"a", b"b"]),
        |_| true,
        &mut random,
    )
    .unwrap();
    let (_, now) = home.loaded();
    assert_eq!((first.name.as_str(), first.again), ("Harbour", false));
    assert_eq!(own(&now), school().spaces);
    assert_eq!((now.spaces.len(), now.current), (3, first.id));
    let there = &now.spaces[2];
    assert_eq!(there.groups[0].cards.len(), 2);
    assert!(
        there
            .files
            .iter()
            .all(|file| there.groups[0].cards.contains(&file.id) && file.id > 1000)
    );
    // With its number it takes its own place anew. With its title alone it stands beside it.
    let of = |id, name, files: &[&[u8]]| Space {
        id,
        ..collected(name, files)
    };
    let again = add(
        &home.1,
        &of(first.id, "Harbour", &[b"c"]),
        |_| true,
        &mut random,
    )
    .unwrap();
    let (_, now) = home.loaded();
    assert_eq!((again.id, again.again), (first.id, true));
    assert_eq!((now.spaces.len(), now.spaces[2].files.len()), (3, 1));
    // One the person changed is theirs, and so is one they made.
    let mut theirs = now.clone();
    theirs.spaces[2].made.as_mut().unwrap().theirs = true;
    let (change, _) = home.loaded();
    save(&home.1, Some(change), &theirs).unwrap();
    let beside = add(
        &home.1,
        &of(first.id, "Harbour", &[b"d"]),
        |_| true,
        &mut random,
    )
    .unwrap();
    let class = add(
        &home.1,
        &of(1, "Klasse 7b <b>", &[b"d"]),
        |_| true,
        &mut random,
    )
    .unwrap();
    assert_eq!((beside.name.as_str(), beside.again), ("Harbour 2", false));
    assert_eq!(
        (class.name.as_str(), class.again),
        ("Klasse 7b <b> 2", false)
    );
    let (_, now) = home.loaded();
    assert_eq!(now.spaces[..3], theirs.spaces[..3]);
    // What was changed in between is not written over.
    let one = of(beside.id, "Harbour 2", &[b"x"]);
    let moved = |all: &Spaces| {
        all.spaces
            .iter()
            .any(|space| space.id == beside.id && space.files.len() == 2)
    };
    assert!(matches!(
        add(&home.1, &one, moved, &mut random),
        Err(NoRoom::Moved)
    ));
    assert_eq!(home.loaded().1, now);
    // One made in another conversation keeps every card it has.
    let other = add(
        &home.1,
        &collected("Harbour 2", &[b"e"]),
        |_| true,
        &mut random,
    )
    .unwrap();
    assert_eq!((other.name.as_str(), other.again), ("Harbour 2 2", false));
    assert_eq!(home.loaded().1.spaces[..5], now.spaces[..5]);
}

/// What an assistant adds lies below all that is there, under headings of its own, and all that
/// was there is as it was. Which cards came is known until the person was told.
#[test]
fn what_an_assistant_adds_to_the_persons_own_lies_below_it_and_is_told() {
    let home = Home::new();
    let mut before = school();
    let low = before.spaces[0].files.len() as i32 * 300;
    for (file, n) in before.spaces[0].files.iter_mut().zip(0..) {
        file.spot = Spot {
            x: 40,
            y: n * 300,
            w: 300,
            h: 236,
            own: false,
        };
    }
    // Drawn far below the last card, in tenths of a point.
    before.spaces[0].drawn = vec![Arc::new(Drawn {
        at: vec![0, 0, 100, low * 10 + 9000],
        ..(*stroke(77, None)).clone()
    })];
    save(&home.1, Some(0), &before).unwrap();
    let id = before.spaces[0].id;
    let had = before.spaces[0].files[0].path.0.clone();
    let mut random = numbers();
    let mut give = |paths: &[&[u8]], still: bool| {
        let more = collected("", paths);
        join(
            &home.1,
            id,
            &more,
            "Added by Claude",
            |_| still,
            &mut random,
        )
    };
    let done = give(&[&had, b"new 1", b"new 2"], true).unwrap();
    assert_eq!((done.new, done.there), (2, 1));
    assert_eq!(done.headings, ["March 2025"]);
    let (_, now) = home.loaded();
    assert_eq!(now.current, id);
    let n = before.spaces[0].files.len();
    assert_eq!(now.spaces[0].files[..n], before.spaces[0].files[..]);
    assert_eq!(now.spaces[0].drawn, before.spaces[0].drawn);
    assert_eq!(now.spaces[1..], before.spaces[1..]);
    let new = &now.spaces[0].files[n..];
    assert!(
        new.iter().all(|file| file.spot.y > low + 900),
        "{:?}",
        new.iter().map(|file| file.spot).collect::<Vec<_>>()
    );
    assert_ne!(new[0].spot, new[1].spot);
    let told = news(&home.1);
    let ids: Vec<u64> = new.iter().map(|file| file.id).collect();
    assert_eq!((told[0].space, &told[0].cards), (id, &ids));
    assert_eq!(told[0].by, "Claude");

    // Nothing new, no longer the one that was meant, or too many: nothing is written.
    let was = home.loaded();
    assert_eq!(give(&[&had], true).unwrap().new, 0);
    assert!(matches!(give(&[b"x"], false), Err(NoRoom::Moved)));
    let many: Vec<Vec<u8>> = (0..FILES).map(|n| format!("m{n}").into_bytes()).collect();
    let many: Vec<&[u8]> = many.iter().map(Vec::as_slice).collect();
    assert!(matches!(give(&many, true), Err(NoRoom::Cards)));
    assert_eq!(home.loaded(), was);
    assert_eq!(news(&home.1), told);

    // Answered it is told no more, and the last ones are enough.
    heard(&home.1, &[told[0].id]).unwrap();
    assert_eq!(news(&home.1), []);
    for n in 0..20 {
        give(&[format!("l{n}").as_bytes()], true).unwrap();
    }
    assert_eq!(news(&home.1).len(), 16);
    // What a newer JustSearch wrote there is left as it is, and the cards come all the same.
    let file = home.1.data.join("added.json");
    fs::write(&file, r#"{"form":2,"added":"else"}"#).unwrap();
    give(&[b"late"], true).unwrap();
    assert_eq!(news(&home.1), []);
    assert_eq!(fs::read(&file).unwrap(), br#"{"form":2,"added":"else"}"#);
}

#[test]
fn a_space_too_many_is_refused_and_nothing_is_written() {
    let home = Home::new();
    let many = Spaces {
        current: 1,
        spaces: (1..=32)
            .map(|id| Space {
                id,
                name: id.to_string(),
                ..Space::default()
            })
            .collect(),
    };
    save(&home.1, Some(0), &many).unwrap();
    let before = fs::read(home.file()).unwrap();
    let refused = add(&home.1, &collected("Harbour", &[b"a"]), |_| true, numbers());
    assert!(matches!(refused, Err(NoRoom::Spaces)));
    home.write(b"{\"form\":99,\"change\":3}");
    let refused = add(&home.1, &collected("Harbour", &[b"a"]), |_| true, numbers());
    assert!(matches!(refused, Err(NoRoom::Saving(Refused::Newer))));
    home.write(b"no list");
    let refused = add(&home.1, &collected("Harbour", &[b"a"]), |_| true, numbers());
    assert!(matches!(refused, Err(NoRoom::Damaged)));
    assert_eq!(fs::read(home.file()).unwrap(), b"no list");
    home.write(&before);
    assert_eq!(home.loaded().1, many);
}

#[test]
fn a_justsearch_from_before_reads_everything_until_an_assistant_put_something_in() {
    let home = Home::new();
    save(&home.1, Some(0), &school()).unwrap();
    let form = || {
        let all: serde_json::Value =
            serde_json::from_slice(&fs::read(home.file()).unwrap()).unwrap();
        all["form"].as_u64().unwrap()
    };
    assert_eq!(form(), 2);
    let added = add(&home.1, &collected("Harbour", &[b"a"]), |_| true, numbers()).unwrap();
    assert_eq!(form(), 4);
    let (change, mut all) = home.loaded();
    all.spaces.retain(|space| space.id != added.id);
    all.current = 1;
    save(&home.1, Some(change), &all).unwrap();
    assert_eq!(form(), 2);
    // Said to be of the older form, it is no file any JustSearch wrote.
    add(&home.1, &collected("Harbour", &[b"a"]), |_| true, numbers()).unwrap();
    let text = fs::read_to_string(home.file()).unwrap();
    home.write(text.replace("\"form\":4", "\"form\":2").as_bytes());
    assert!(matches!(read(&home.1).unwrap(), Found::Damaged));
}

#[test]
fn a_day_on_a_card_is_a_day() {
    for day in ["2025-03-14", "2025-03"] {
        assert!(is_day(day), "{day}");
    }
    for day in [
        "",
        "2025",
        "2025-13",
        "2025-3-1",
        "14.03.2025",
        "2025-03-32",
        "2025-03-14T",
        "0000-01",
        "２０２５-03",
    ] {
        assert!(!is_day(day), "{day}");
    }
}

fn mail(id: u64, number: u64, subject: &str) -> Kept {
    Kept {
        mail: Some(Mail {
            number,
            subject: subject.into(),
            from: "Anna Beispiel <anna@example.org>".into(),
            date: Some("2026-03-02".into()),
            print: format!("{number:064x}"),
            reader: "mbox 3".into(),
        }),
        ..here("Mail/Inbox.mbox", id)
    }
}

fn form(home: &Home) -> u64 {
    let bytes = fs::read(home.file()).unwrap();
    serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["form"]
        .as_u64()
        .unwrap()
}

#[test]
fn a_mail_comes_back_as_that_mail_and_only_then_the_form_is_a_new_one() {
    let home = Home::new();
    // What a JustSearch from before wrote opens as it is, and is written the same way again.
    save(&home.1, Some(0), &school()).unwrap();
    let old = fs::read(home.file()).unwrap();
    assert_eq!(form(&home), 2);
    assert!(!String::from_utf8_lossy(&old).contains("mail"));
    assert_eq!(home.loaded(), (1, school()));
    assert_eq!(
        fs::read(home.file()).unwrap(),
        old,
        "opening writes nothing"
    );
    let mut spaces = school();
    let files = &mut spaces.spaces[0].files;
    files.push(here("Mail/Inbox.mbox", 20));
    files.push(mail(21, 1, "Swifts"));
    files.push(mail(22, 2, ""));
    files.push(Kept {
        id: 23,
        mail: files[2].mail.clone(),
        ..passage(b"Mail/Inbox.mbox", "They come in May")
    });
    save(&home.1, Some(1), &spaces).unwrap();
    assert_eq!((home.loaded(), form(&home)), ((2, spaces.clone()), 3));
    // The last mail taken out again, everybody reads the file as before.
    spaces.spaces[0].files.truncate(2);
    save(&home.1, Some(2), &spaces).unwrap();
    assert_eq!((home.loaded(), form(&home)), ((3, spaces), 2));
}

#[test]
fn a_mail_that_could_not_be_read_again_is_refused_and_costs_nothing() {
    let home = Home::new();
    save(&home.1, Some(0), &school()).unwrap();
    let whole = fs::read(home.file()).unwrap();
    let wrong: [fn(&mut Mail); 8] = [
        |mail| mail.number = 0,
        |mail| mail.subject = "x".repeat(201),
        |mail| mail.subject = "Two\nlines".into(),
        |mail| mail.from = "x".repeat(201),
        |mail| mail.date = Some("2026-3-02".into()),
        |mail| mail.date = Some("2026-03-0é".into()),
        |mail| mail.print.clear(),
        |mail| mail.reader = "\u{7f}".into(),
    ];
    for wrong in wrong {
        let mut card = mail(9, 1, "Swifts");
        wrong(card.mail.as_mut().unwrap());
        assert!(!card.mail.as_ref().unwrap().valid());
        let mut spaces = school();
        spaces.spaces[0].files.push(card);
        assert!(save(&home.1, Some(1), &spaces).is_err());
        assert_eq!(fs::read(home.file()).unwrap(), whole);
    }
    let mut fine = mail(9, 1, &"ü".repeat(200));
    fine.mail.as_mut().unwrap().date = None;
    let mut spaces = school();
    spaces.spaces[0].files.push(fine);
    save(&home.1, Some(1), &spaces).unwrap();
    assert_eq!(home.loaded(), (2, spaces));
}

#[test]
fn two_mails_of_one_mailbox_kept_in_two_windows_are_two_cards() {
    let base = all(vec![with(1, "", &[])]);
    let kept = |card: Kept| {
        let mut all = base.clone();
        all.spaces[0].files.push(card);
        all
    };
    let ids = |all: &Spaces| all.spaces[0].files.iter().map(|f| f.id).collect::<Vec<_>>();
    let one = kept(mail(11, 1, "Swifts"));
    let merged = merge(&base, &one, &kept(mail(12, 2, "Swifts"))).spaces;
    assert_eq!(ids(&merged), [12, 11]);
    let merged = merge(&base, &one, &kept(here("Mail/Inbox.mbox", 12))).spaces;
    assert_eq!(ids(&merged), [12, 11], "the mailbox itself is another card");
    // The same mail is one, whatever number it had by then.
    let mut moved = mail(12, 1, "Swifts");
    moved.mail.as_mut().unwrap().number = 7;
    assert_eq!(ids(&merge(&base, &one, &kept(moved)).spaces), [12]);
}

#[test]
fn a_card_that_was_given_its_new_place_is_not_lost_to_the_other_window() {
    let base = all(vec![with(1, "", &["a", "b"]), with(2, "", &[])]);
    let mut mended = base.clone();
    let card = &mut mended.spaces[0].files[0];
    card.path = Bytes(b"new/a".to_vec());
    let card = card.clone();
    // Taken out there, or with its whole Space.
    let mut out = base.clone();
    out.spaces[0].files.remove(0);
    let mut gone = base.clone();
    gone.spaces.remove(0);
    gone.current = 2;
    for other in [&out, &gone] {
        for (mine, theirs) in [(&mended, other), (other, &mended)] {
            let merged = merge(&base, mine, theirs).spaces;
            let held = merged.spaces.iter().flat_map(|space| &space.files);
            assert_eq!(held.filter(|file| **file == card).count(), 1);
            savable(&merged);
        }
    }
    // Moved there and taken to another Space there: it is there, with its new place.
    let mut away = base.clone();
    let mut sent = away.spaces[0].files.remove(0);
    sent.spot.x = 900;
    away.spaces[1].files.push(sent);
    for (mine, theirs) in [(&mended, &away), (&away, &mended)] {
        let merged = merge(&base, mine, theirs).spaces;
        assert_eq!(paths(&merged.spaces[0]), ["b"]);
        assert_eq!(paths(&merged.spaces[1]), ["new/a"]);
        assert_eq!(merged.spaces[1].files[0].spot.x, 900);
    }
    // The same file told by another chosen folder is no new place: taken out stays out.
    let mut wider = base.clone();
    let card = &mut wider.spaces[0].files[0];
    card.folder = Bytes(b"/home/a".to_vec());
    card.path = Bytes(b"Documents/a".to_vec());
    let merged = merge(&base, &wider, &out).spaces;
    assert_eq!(paths(&merged.spaces[0]), ["b"]);
    for (mine, theirs) in [(&mended, &wider), (&wider, &mended)] {
        let merged = merge(&base, mine, theirs).spaces;
        assert_eq!(paths(&merged.spaces[0]), ["new/a", "b"]);
    }
    // Another mail of the same mailbox was put in the place of a lost one.
    let one = Spaces {
        current: 1,
        spaces: vec![Space {
            files: vec![mail(11, 1, "Swifts")],
            ..with(1, "", &[])
        }],
    };
    let mut other = one.clone();
    other.spaces[0].files = vec![mail(11, 2, "Swifts")];
    let mut out = one.clone();
    out.spaces[0].files.clear();
    assert_eq!(merge(&one, &out, &other).spaces, other);
}

/// The chosen folder of these cards was moved and chosen at its new place.
fn elsewhere(all: &Spaces) -> Spaces {
    let mut all = all.clone();
    for file in &mut all.spaces[0].files {
        file.folder = Bytes(b"/media/b/Documents".to_vec());
    }
    all
}

#[test]
fn a_card_taken_out_while_its_folder_moved_stays_taken_out() {
    let base = all(vec![with(1, "", &["old/a", "b"]), with(2, "", &[])]);
    let moved = elsewhere(&base);
    let mut out = base.clone();
    out.spaces[0].files.remove(0);
    let mut mended = base.clone();
    mended.spaces[0].files[0].path = Bytes(b"a".to_vec());
    for (mine, theirs) in [(&out, &moved), (&moved, &out)] {
        let merged = merge(&base, mine, theirs).spaces;
        assert_eq!(paths(&merged.spaces[0]), ["b"]);
        assert_eq!(
            merged.spaces[0].files[0].folder,
            moved.spaces[0].files[0].folder
        );
    }
    // The new place of one file goes before that of its folder, which is still found by looking.
    for (mine, theirs) in [(&mended, &moved), (&moved, &mended)] {
        let merged = merge(&base, mine, theirs).spaces;
        assert_eq!(paths(&merged.spaces[0]), ["a", "b"]);
        assert_eq!(merged.spaces[0].files[0], mended.spaces[0].files[0]);
    }
    for (mine, theirs) in [(&out, &mended), (&mended, &out)] {
        let merged = merge(&base, mine, theirs).spaces;
        assert_eq!(
            paths(&merged.spaces[0]).len(),
            2,
            "moved up in its folder, by itself"
        );
    }
}

#[test]
fn a_removed_space_stays_removed_when_its_files_were_only_looked_at_elsewhere() {
    let mut base = all(vec![with(1, "", &["a", "b"]), with(2, "", &["c"])]);
    base.spaces[0].files.push(mail(11, 5, "Swifts"));
    let mut gone = base.clone();
    gone.spaces.remove(0);
    gone.current = 2;
    let mut looked = elsewhere(&base);
    let card = &mut looked.spaces[0].files[2];
    (card.size, card.mtime) = (9, 9);
    card.fingerprint = Some("c3".repeat(32));
    card.mail.as_mut().unwrap().number = 4;
    card.mail.as_mut().unwrap().reader = "mbox 4".into();
    card.mail.as_mut().unwrap().print = "d4".repeat(32);
    for (mine, theirs) in [(&gone, &looked), (&looked, &gone)] {
        assert_eq!(merge(&base, mine, theirs).spaces, gone);
    }
    // Something was done there since: read on, or another card.
    let mut read = looked.clone();
    read.spaces[0].files[0].spot.x = 900;
    let mut more = looked.clone();
    more.spaces[0].files.push(here("d", 12));
    for other in [&read, &more] {
        for (mine, theirs) in [(&gone, other), (other, &gone)] {
            let merged = merge(&base, mine, theirs).spaces;
            assert_eq!(merged.spaces.len(), 2);
            savable(&merged);
        }
    }
}

#[test]
fn that_a_file_changed_is_nothing_anybody_did_to_its_card() {
    let base = all(vec![with(1, "", &["a", "b"]), with(2, "", &["c"])]);
    let mut gone = base.clone();
    gone.spaces.remove(0);
    gone.current = 2;
    let mut noticed = base.clone();
    noticed.spaces[0].files[0].mtime += 5;
    for (mine, theirs) in [(&gone, &noticed), (&noticed, &gone)] {
        assert_eq!(merge(&base, mine, theirs).spaces, gone);
    }
    // Kept as it is while nobody did anything else to the card.
    assert_eq!(merge(&base, &noticed, &base).spaces, noticed);
    assert_eq!(merge(&base, &base, &noticed).spaces, noticed);
}

#[test]
fn a_change_the_person_saw_in_one_window_is_not_new_again_through_the_other() {
    let base = all(vec![with(1, "", &["a"])]);
    let (mut noticed, mut seen) = (base.clone(), base.clone());
    noticed.spaces[0].files[0].mtime += 5;
    let card = &mut seen.spaces[0].files[0];
    (card.size, card.mtime) = (9, card.mtime + 5);
    card.fingerprint = Some("c3".repeat(32));
    for (mine, theirs) in [(&noticed, &seen), (&seen, &noticed)] {
        assert_eq!(merge(&base, mine, theirs).spaces, seen);
    }
}

#[test]
fn a_new_place_given_to_a_card_stays_though_its_file_changed_since() {
    let base = all(vec![with(1, "", &["a"])]);
    let (mut given, mut noticed) = (base.clone(), base.clone());
    // A copy made without keeping its time.
    let card = &mut given.spaces[0].files[0];
    (card.path, card.mtime) = (Bytes(b"new/a".to_vec()), card.mtime + 3);
    noticed.spaces[0].files[0].mtime += 5;
    for (mine, theirs) in [(&given, &noticed), (&noticed, &given)] {
        let merged = merge(&base, mine, theirs).spaces;
        assert_eq!(merged.spaces[0].files[0].path.0, b"new/a");
    }
    // Taken back after the file was edited at its new place.
    let mut edited = given.clone();
    let card = &mut edited.spaces[0].files[0];
    (card.size, card.mtime) = (9, card.mtime + 4);
    card.fingerprint = Some("c3".repeat(32));
    for now in [&given, &edited] {
        let back = step(&given, &base, now, |_| false);
        assert_eq!(back.spaces[0].files[0].path.0, b"a");
    }
}

#[test]
fn two_first_cards_do_not_lie_over_each_other() {
    let base = all(vec![with(1, "", &[])]);
    let kept = |cards: Vec<Kept>| {
        let mut all = base.clone();
        all.spaces[0].files = cards;
        all
    };
    let (one, two) = (kept(vec![here("a", 11)]), kept(vec![here("b", 12)]));
    let merged = merge(&base, &one, &two).spaces;
    let spots: Vec<_> = merged.spaces[0].files.iter().map(|f| f.spot).collect();
    let first = here("b", 12).spot;
    assert_eq!(spots[0], first, "the one saved first stays");
    assert_eq!((spots[1].x, spots[1].y), (first.x, first.y + first.h + 24));
    // The other window takes it in as it was saved.
    assert_eq!(merge(&two, &two, &merged).spaces, merged);
}

#[test]
fn a_file_kept_there_and_given_to_its_lost_card_here_is_that_one_card() {
    let base = Spaces {
        current: 1,
        spaces: vec![Space {
            links: vec![link(number(b"old/a"), number(b"b"))],
            ..with(1, "", &["old/a", "b", "c"])
        }],
    };
    let mut mended = base.clone();
    mended.spaces[0].files[0].path = Bytes(b"new/x".to_vec());
    let card = mended.spaces[0].files[0].clone();
    // Kept there: it lies elsewhere, in a group, with a line of its own.
    let mut kept = base.clone();
    let mut again = here("new/x", 77);
    again.spot.x = 900;
    kept.spaces[0].files.push(again);
    kept.spaces[0].links.push(link(77, number(b"c")));
    kept.spaces[0]
        .groups
        .push(group("Birds", &[77, number(b"c")]));
    for (mine, theirs, twins) in [
        (&mended, &kept, vec![]),
        (&kept, &mended, vec![(77, card.id)]),
    ] {
        let merged = merge(&base, mine, theirs);
        let space = &merged.spaces.spaces[0];
        assert_eq!(paths(space), ["new/x", "b", "c"]);
        assert_eq!(space.files[0], card);
        let ends: Vec<_> = space.links.iter().map(|l| (l.from, l.to)).collect();
        assert_eq!(ends, [(card.id, number(b"b")), (card.id, number(b"c"))]);
        let mut both = vec![card.id, number(b"c")];
        both.sort_unstable();
        assert_eq!(space.groups[0].cards, both);
        assert_eq!(merged.twins, twins);
        savable(&merged.spaces);
    }
}

/// What one window gave to a lost card while the other one took the card out.
#[test]
fn whatever_a_lost_card_was_given_here_is_not_lost_when_it_is_taken_out_there() {
    let all = |files: Vec<Kept>| {
        all(vec![Space {
            files,
            ..with(1, "", &[])
        }])
    };
    let in_folder = |folder: &str, path: &str| Kept {
        folder: Bytes(folder.into()),
        ..here(path, 11)
    };
    let file = in_folder("/h/Docs", "A/x.pdf");
    let letter = mail(11, 1, "Swifts");
    let read_anew = |mut kept: Kept| {
        let mail = kept.mail.as_mut().unwrap();
        (mail.reader, mail.print) = ("mbox 16".into(), "7a".repeat(32));
        kept
    };
    let left = |old: &Kept, new: &Kept| {
        let (base, here, there) = (all(vec![old.clone()]), all(vec![new.clone()]), all(vec![]));
        let one = merge(&base, &here, &there).spaces.spaces[0].files.clone();
        let other = merge(&base, &there, &here).spaces.spaces[0].files.clone();
        assert_eq!(one, other);
        one
    };
    for (old, new) in [
        (&file, in_folder("/h/New", "x.pdf")),
        (&file, in_folder("/h/Docs", "B/x.pdf")),
        (&letter, mail(11, 2, "Bees")),
        (&letter, read_anew(mail(11, 2, "Bees"))),
        (&letter, read_anew(mail(11, 2, "Swifts"))),
        (&letter, here("Mail/Inbox.mbox", 11)),
    ] {
        assert_eq!(left(old, &new), [new]);
    }
    // Nobody gave it anything: its folder moved, or another reader words the same mail anew.
    for (old, new) in [
        (&file, in_folder("/h/Moved", "A/x.pdf")),
        (&letter, read_anew(letter.clone())),
    ] {
        assert_eq!(left(old, &new), []);
    }
}

fn face(page: u32, print: &str) -> Face {
    Face {
        page,
        ratio: 1.414,
        cut: [0.1, 0.25, 0.48, 0.9],
        beside: Some([0.02, 0.5]),
        marks: vec![[0.2, 0.3, 0.26, 0.32, 0.]],
        print: print.repeat(32),
    }
}

/// Two cards: one made high by hand and showing a found place, one as it comes.
fn faced() -> Spaces {
    let mut all = Spaces::default();
    let mut found = kept(b"found.pdf");
    (found.spot.own, found.spot.h) = (true, 420);
    found.face = Some(face(7, "a1"));
    all.spaces[0].files = vec![found, kept(b"plain.pdf")];
    all
}

fn plain(mut all: Spaces) -> Spaces {
    for file in all.spaces.iter_mut().flat_map(|space| &mut space.files) {
        (file.spot.own, file.face) = (false, None);
    }
    all
}

#[test]
fn what_a_card_shows_stands_beside_the_spaces_and_never_in_them() {
    let (home, older) = (Home::new(), Home::new());
    save(&home.1, Some(0), &faced()).unwrap();
    save(&older.1, Some(0), &plain(faced())).unwrap();
    assert_eq!(home.loaded(), (1, faced()));
    // An older JustSearch refuses a file with a word it does not know.
    assert_eq!(
        fs::read(home.file()).unwrap(),
        fs::read(older.file()).unwrap()
    );
    let beside = home.1.data.join("cards.json");
    assert!(!older.1.data.join("cards.json").exists());
    assert!(own_name("cards.json"), "Delete all data takes it");
    // Numbers, and the print of the file: nothing a person could read.
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&beside).unwrap()).unwrap();
    let id = number(b"found.pdf").to_string();
    assert_eq!(value["cards"].as_object().unwrap().len(), 1);
    assert_eq!(value["cards"][&id]["face"]["print"], "a1".repeat(32));
    let text = fs::read_to_string(&beside).unwrap();
    assert!(!text.contains("found") && !text.contains("Documents"));
}

#[test]
fn nothing_wrong_beside_the_spaces_ever_changes_them() {
    let home = Home::new();
    save(&home.1, Some(0), &faced()).unwrap();
    let (spaces, beside) = (
        fs::read(home.file()).unwrap(),
        home.1.data.join("cards.json"),
    );
    let odd = br#"{"form":1,"cards":{"1":{"face":{"page":0,"ratio":9,"cut":[2,0,1,1]}}}}"#;
    for bytes in [&b""[..], b"{", b"[]", &vec![b' '; 17 << 20], odd] {
        fs::write(&beside, bytes).unwrap();
        assert_eq!(home.loaded(), (1, plain(faced())));
        assert_eq!(fs::read(home.file()).unwrap(), spaces);
    }
    fs::remove_file(&beside).unwrap();
    assert_eq!(home.loaded(), (1, plain(faced())));
    // It is made anew with what this window knows, and the Spaces stay the very same file.
    let saved = save(&home.1, Some(1), &faced()).unwrap();
    assert_eq!((saved.change, home.loaded()), (1, (1, faced())));
    assert_eq!(fs::read(home.file()).unwrap(), spaces);
    // One of a newer JustSearch is neither used nor touched.
    let newer = br#"{"form":2,"faces":[]}"#;
    fs::write(&beside, newer).unwrap();
    let mut more = faced();
    more.spaces[0].files.push(kept(b"more.pdf"));
    save(&home.1, Some(1), &more).unwrap();
    assert_eq!(home.loaded(), (2, plain(more)));
    assert_eq!(fs::read(&beside).unwrap(), newer);
}

#[test]
fn a_place_that_makes_no_sense_costs_that_card_its_place_and_no_other() {
    let home = Home::new();
    let mut all = faced();
    all.spaces[0].files[1].face = Some(face(2, "b2"));
    save(&home.1, Some(0), &all).unwrap();
    let beside = home.1.data.join("cards.json");
    let good: serde_json::Value = serde_json::from_slice(&fs::read(&beside).unwrap()).unwrap();
    let (one, two) = (&all.spaces[0].files[0], &all.spaces[0].files[1]);
    let spoil = |to: &dyn Fn(&mut serde_json::Value)| {
        let mut bad = good.clone();
        to(&mut bad["cards"][one.id.to_string()]);
        fs::write(&beside, bad.to_string()).unwrap();
        let there = home.loaded().1.spaces[0].files.clone();
        assert_eq!(there[1].face, two.face, "the other one has its own");
        there[0].face.clone()
    };
    assert_eq!(spoil(&|_| {}), one.face);
    // No part of a page is without width or height: a page can't be made so large that it fills a card.
    for cut in [
        [0.5, 0.5, 0.5, 0.5],
        [0.5, 0.1, 0.52, 0.9],
        [0.9, 0.1, 0.1, 0.9],
        [0.1, 0.9, 0.9, 0.9],
    ] {
        assert_eq!(
            spoil(&|card| card["face"]["cut"] = serde_json::json!(cut)),
            None
        );
    }
    // Or nothing that can be read at all.
    for odd in [
        serde_json::json!("x"),
        serde_json::json!({"face":{"page":"1"}}),
    ] {
        assert_eq!(spoil(&|card| *card = odd.clone()), None);
    }
}

#[test]
fn a_height_counts_as_made_by_hand_only_while_the_card_has_it() {
    let home = Home::new();
    save(&home.1, Some(0), &faced()).unwrap();
    // An older JustSearch knows nothing of the file beside the Spaces and gives another height.
    let text = fs::read_to_string(home.file()).unwrap();
    let other = text.replace("\"h\":420", "\"h\":663");
    assert_ne!(text, other);
    home.write(other.as_bytes());
    let file = &home.loaded().1.spaces[0].files[0];
    assert_eq!((file.spot.h, file.spot.own), (663, false));
    assert_eq!(
        file.face,
        faced().spaces[0].files[0].face,
        "its place stays"
    );
}

#[test]
fn what_is_known_of_a_card_goes_with_it_and_no_window_forgets_what_another_knows() {
    let home = Home::new();
    let mut all = faced();
    all.spaces[0].files[1].face = Some(face(2, "b2"));
    save(&home.1, Some(0), &all).unwrap();
    // A window that has not heard of the places saves something else.
    let mut mine = plain(all.clone());
    mine.spaces[0].name = "Trip".into();
    save(&home.1, Some(1), &mine).unwrap();
    let there = home.loaded().1;
    let faces = |all: &Spaces| {
        all.spaces[0]
            .files
            .iter()
            .map(|file| file.face.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(faces(&there), faces(&all));
    // The first card is taken out; put back by a step, it brings its place along.
    let mut less = there.clone();
    less.spaces[0].files.remove(0);
    save(&home.1, Some(2), &less).unwrap();
    let text = fs::read_to_string(home.1.data.join("cards.json")).unwrap();
    assert!(!text.contains(&number(b"found.pdf").to_string()));
    save(&home.1, Some(3), &there).unwrap();
    assert_eq!(faces(&home.loaded().1), faces(&all));
}

#[test]
fn a_place_learned_here_and_a_card_moved_there_are_both_kept() {
    let base = plain(faced());
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine.spaces[0].files[0].face = Some(face(7, "a1"));
    theirs.spaces[0].files[0].spot.x = 900;
    for (mine, theirs) in [(&mine, &theirs), (&theirs, &mine)] {
        let merged = merge(&base, mine, theirs).spaces;
        let file = &merged.spaces[0].files[0];
        assert_eq!((file.spot.x, &file.face), (900, &Some(face(7, "a1"))));
    }
    // To have drawn a card is no reason for a removed Space to come back.
    let mut gone = base.clone();
    gone.spaces[0].id = 2;
    gone.current = 2;
    let merged = merge(&base, &mine, &gone).spaces;
    assert_eq!(
        merged
            .spaces
            .iter()
            .map(|space| space.id)
            .collect::<Vec<_>>(),
        [2]
    );
}

#[test]
fn a_hands_height_and_a_shown_page_outlast_whatever_an_assistant_puts_there() {
    let home = Home::new();
    let mut random = numbers();
    save(&home.1, Some(0), &faced()).unwrap();
    let first = collected("Harbour", &[b"a", b"b"]);
    let first = add(&home.1, &first, |_| true, &mut random).unwrap();
    let (change, mut seen) = home.loaded();
    assert_eq!(seen.spaces[0], faced().spaces[0]);
    // At the very moment of a correction a window saves only this: other pages on two cards, and
    // that a hand gave a third the height it has.
    seen.spaces[0].files[0].face = Some(face(9, "a1"));
    seen.spaces[0].files[1].spot.own = true;
    seen.spaces[1].files[0].face = Some(face(3, "a1"));
    let once = std::cell::Cell::new(true);
    let meanwhile = |_: &Spaces| {
        if once.take() {
            assert_eq!(save(&home.1, Some(change), &seen).unwrap().change, change);
        }
        true
    };
    let more = Space {
        id: first.id,
        ..collected("Harbour", &[b"a", b"c"])
    };
    assert!(add(&home.1, &more, meanwhile, &mut random).unwrap().again);
    let now = home.loaded().1;
    assert_eq!(now.spaces[0], seen.spaces[0]);
    assert_eq!(now.spaces[1].files[1].path.0, b"c");
    assert_eq!(now.spaces[1].files[0].face, Some(face(3, "a1")));
}

#[test]
fn what_a_card_was_just_seen_to_show_stays_known_through_a_correction() {
    let home = Home::new();
    let first = collected("Harbour", &[b"a", b"b"]);
    let first = add(&home.1, &first, |_| true, numbers()).unwrap();
    let base = home.loaded().1;
    let mut mine = base.clone();
    mine.spaces[1].files[0].face = Some(face(3, "a1"));
    let more = Space {
        id: first.id,
        ..collected("Harbour", &[b"a", b"c"])
    };
    add(&home.1, &more, |_| true, numbers()).unwrap();
    let there = home.loaded().1;
    let met = meet(&base, &mine, &there, |_| false, numbers()).spaces;
    let mut whole = there.clone();
    whole.spaces[1].files[0].face = Some(face(3, "a1"));
    assert_eq!(met.spaces, whole.spaces);
}

#[test]
fn a_correction_turns_no_page_back_that_was_just_turned() {
    let home = Home::new();
    let at = |page, top| {
        Some(View {
            v: 1,
            form: Form::Pages,
            page: Some(page),
            line: None,
            column: None,
            top,
            zoom: 1.5,
        })
    };
    let first = collected("Harbour", &[b"a", b"b"]);
    let first = add(&home.1, &first, |_| true, numbers()).unwrap();
    let base = home.loaded().1;
    let mut mine = base.clone();
    // Read on in this window and not saved yet.
    for file in &mut mine.spaces[1].files {
        file.view = at(3, 0.31);
    }
    // The correction speaks of the second alone.
    let mut more = Space {
        id: first.id,
        ..collected("Harbour", &[b"a", b"b", b"c"])
    };
    more.files[0].view = base.spaces[1].files[0].view;
    more.files[1].view = at(7, 0.);
    add(&home.1, &more, |_| true, numbers()).unwrap();
    let met = meet(&base, &mine, &home.loaded().1, |_| false, numbers()).spaces;
    let views: Vec<_> = met.spaces[1].files.iter().map(|file| file.view).collect();
    assert_eq!(views[..2], [at(3, 0.31), at(7, 0.)]);
}

fn stroke(id: u64, page: Option<u32>) -> Arc<Drawn> {
    Arc::new(Drawn {
        id,
        kind: Kind::Free,
        page,
        at: vec![100, 200, 340, -20],
        press: vec![90, 200],
        ink: 2,
        wide: 54,
        light: false,
        word: Some(id),
        text: String::new(),
        most: None,
        turn: 0,
    })
}

fn on_page(ids: &[u64]) -> Vec<Arc<Drawn>> {
    ids.iter().map(|id| stroke(*id, Some(3))).collect()
}

fn on_ground(ids: &[u64]) -> Vec<Arc<Drawn>> {
    ids.iter().map(|id| stroke(*id, None)).collect()
}

fn drawn(all: &[Arc<Drawn>]) -> Vec<u64> {
    all.iter().map(|one| one.id).collect()
}

#[test]
fn what_was_drawn_comes_back_and_only_then_the_form_is_a_new_one() {
    let home = Home::new();
    save(&home.1, Some(0), &school()).unwrap();
    let old = fs::read(home.file()).unwrap();
    assert!(form(&home) == 2 && !String::from_utf8_lossy(&old).contains("drawn"));
    let mut spaces = school();
    let text = Drawn {
        id: 9,
        kind: Kind::Text,
        at: vec![-70, 10],
        press: Vec::new(),
        text: "Größe?\n<b>".into(),
        most: Some(900),
        ..(*stroke(9, None)).clone()
    };
    spaces.spaces[1].drawn = on_ground(&[4]);
    spaces.spaces[1].drawn.push(Arc::new(text));
    save(&home.1, Some(1), &spaces).unwrap();
    assert_eq!((home.loaded(), form(&home)), ((2, spaces.clone()), 5));
    spaces.spaces[0].files[0].drawn = on_page(&[4, 5]);
    spaces.spaces[1].drawn.clear();
    save(&home.1, Some(2), &spaces).unwrap();
    assert_eq!((home.loaded(), form(&home)), ((3, spaces.clone()), 5));
    // Drawings under the number of a form that had none are nothing this program wrote.
    let bytes = String::from_utf8(fs::read(home.file()).unwrap()).unwrap();
    home.write(bytes.replacen("\"form\":5", "\"form\":4", 1).as_bytes());
    assert!(matches!(read(&home.1).unwrap(), Found::Damaged));
    home.write(bytes.as_bytes());
    // The last one rubbed out, everybody reads the file as before.
    spaces.spaces[0].files[0].drawn.clear();
    save(&home.1, Some(3), &spaces).unwrap();
    assert_eq!((home.loaded(), form(&home)), ((4, spaces.clone()), 2));
    // More than one window puts there, as two of them can, but not without end.
    spaces.spaces[1].drawn = (1..=DRAWN as u64 + 1).map(|id| stroke(id, None)).collect();
    save(&home.1, Some(4), &spaces).unwrap();
    let whole = fs::read(home.file()).unwrap();
    for wrong in [on_ground(&[1, 1]), on_page(&[1]), on_ground(&[0])] {
        spaces.spaces[1].drawn = wrong;
        assert!(save(&home.1, Some(5), &spaces).is_err());
        assert_eq!(fs::read(home.file()).unwrap(), whole);
    }
}

#[test]
fn more_than_one_window_may_draw_can_still_be_rubbed_out() {
    let full = DRAWN as u64;
    let mut now: Vec<_> = (1..=full + 2).map(|id| stroke(id, None)).collect();
    let new = |id| vec![(*stroke(id, None)).clone()];
    assert!(
        !change(&mut now, &[], new(full + 9), false),
        "no more of it"
    );
    assert_eq!(now.len(), DRAWN + 2);
    assert!(change(&mut now, &[1], vec![], false));
    assert!(change(&mut now, &[2], new(3), false), "nor moved less");
    assert!(change(&mut now, &[4], new(full + 9), false));
    assert!(!change(&mut now, &[], new(full + 10), false));
    assert_eq!(now.len(), DRAWN);
}

#[test]
fn two_windows_that_draw_on_the_same_keep_what_both_drew() {
    let mut base = all(vec![with(1, "", &["a", "b"])]);
    base.spaces[0].files[0].drawn = on_page(&[1, 2, 3]);
    base.spaces[0].drawn = on_ground(&[1, 2]);
    // Here: one more, the first rubbed out, the second moved. There: one more, those two the
    // other way round.
    let moved = |one: &mut Arc<Drawn>| Arc::make_mut(one).at[0] += 500;
    let mut mine = base.clone();
    let mut theirs = base.clone();
    let file = &mut mine.spaces[0].files[0];
    file.drawn.push(stroke(10, Some(1)));
    moved(&mut file.drawn[1]);
    file.drawn.remove(0);
    mine.spaces[0].drawn = on_ground(&[1, 2, 20]);
    let file = &mut theirs.spaces[0].files[0];
    file.drawn.push(stroke(9, Some(1)));
    file.drawn.remove(1);
    moved(&mut file.drawn[0]);
    theirs.spaces[0].drawn = on_ground(&[2, 30]);
    for (mine, theirs) in [(&mine, &theirs), (&theirs, &mine)] {
        let both = merge(&base, mine, theirs).spaces;
        savable(&both);
        let space = &both.spaces[0];
        assert_eq!(drawn(&space.files[0].drawn), [1, 2, 3, 9, 10]);
        assert_eq!(space.files[0].drawn[0].at[0], 600, "as it was moved");
        assert_eq!(space.files[0].drawn[1].at[0], 600);
        assert_eq!(drawn(&space.drawn), [2, 20, 30]);
    }
}

#[test]
fn a_card_drawn_on_there_is_not_lost_when_it_is_taken_out_here() {
    let mut base = all(vec![with(1, "", &["a", "b"]), with(2, "Else", &["c"])]);
    base.spaces[0].files[0].drawn = on_page(&[1, 2]);
    let mut out = base.clone();
    out.spaces[0].files.remove(0);
    let mut more = base.clone();
    more.spaces[0].files[0].drawn = on_page(&[1, 2, 3]);
    let mut less = base.clone();
    less.spaces[0].files[0].drawn = on_page(&[1]);
    for swap in [false, true] {
        let after = |there: &Spaces| {
            let (mine, theirs) = if swap { (there, &out) } else { (&out, there) };
            merge(&base, mine, theirs).spaces
        };
        let kept = after(&more);
        let card = kept.spaces[0].files.iter().find(|f| f.path.0 == b"a");
        assert_eq!(drawn(&card.unwrap().drawn), [1, 2, 3]);
        savable(&kept);
        // Only rubbed out, or not touched: it goes.
        assert_eq!(paths(&after(&less).spaces[0]), ["b"]);
        assert_eq!(paths(&after(&base).spaces[0]), ["b"]);
    }
    // The whole Space removed on one side, drawn on in the other: it stays.
    let mut gone = base.clone();
    gone.spaces.remove(1);
    let mut ground = base.clone();
    ground.spaces[1].drawn = on_ground(&[7]);
    for (mine, theirs) in [(&gone, &ground), (&ground, &gone)] {
        let both = merge(&base, mine, theirs).spaces;
        let space = both.spaces.iter().find(|space| space.id == 2).unwrap();
        assert_eq!(
            (drawn(&space.drawn), paths(space)),
            (vec![7], vec!["c".into()])
        );
    }
}

#[test]
fn a_card_that_went_elsewhere_has_what_was_drawn_on_it_meanwhile() {
    let mut base = all(vec![
        with(1, "", &["a", "b"]),
        with(2, "Two", &["c"]),
        with(3, "Three", &["d"]),
    ]);
    base.spaces[0].files[0].drawn = on_page(&[1]);
    let sent = |to: usize, more: &[u64]| {
        let mut all = base.clone();
        let mut card = all.spaces[0].files.remove(0);
        card.drawn = on_page(more);
        all.spaces[to].files.push(card);
        all
    };
    let mut there = base.clone();
    there.spaces[0].files[0].drawn = on_page(&[1, 5]);
    let one = sent(1, &[1, 4]);
    let same = sent(1, &[1, 6]);
    let other = sent(2, &[1, 6]);
    for (mine, theirs, all) in [
        (&one, &there, [1, 4, 5]),
        (&there, &one, [1, 4, 5]),
        (&one, &other, [1, 4, 6]),
        (&other, &one, [1, 4, 6]),
        (&one, &same, [1, 4, 6]),
        (&same, &one, [1, 4, 6]),
    ] {
        let both = merge(&base, mine, theirs).spaces;
        savable(&both);
        let cards = both.spaces.iter().flat_map(|space| &space.files);
        let cards: Vec<_> = cards.filter(|file| file.path.0 == b"a").collect();
        assert_eq!(cards.len(), 1);
        assert_eq!(drawn(&cards[0].drawn), all);
    }
}

#[test]
fn a_card_that_went_to_a_new_space_has_what_was_drawn_on_it_in_the_old_one() {
    let mut base = all(vec![with(1, "", &["a", "b"])]);
    base.spaces[0].files[0].drawn = on_page(&[1]);
    let mut mine = base.clone();
    let mut card = mine.spaces[0].files.remove(0);
    card.drawn = on_page(&[1, 4]);
    mine.spaces.push(Space {
        files: vec![card],
        ..with(9, "New", &[])
    });
    let mut there = base.clone();
    there.spaces[0].files[0].drawn = on_page(&[1, 5]);
    for (mine, theirs) in [(&mine, &there), (&there, &mine)] {
        let both = merge(&base, mine, theirs).spaces;
        savable(&both);
        assert_eq!(paths(&both.spaces[0]), ["b"]);
        assert_eq!(drawn(&both.spaces[1].files[0].drawn), [1, 4, 5]);
    }
}

#[test]
fn a_file_kept_and_drawn_on_in_two_windows_is_one_card_with_both() {
    let base = all(vec![with(1, "", &["old/a", "b"])]);
    let kept = |id: u64, strokes: &[u64]| {
        let mut all = base.clone();
        all.spaces[0].files.push(Kept {
            drawn: on_page(strokes),
            ..here("x", id)
        });
        all
    };
    let both = merge(&base, &kept(11, &[1, 2]), &kept(12, &[3])).spaces;
    savable(&both);
    assert_eq!(paths(&both.spaces[0]), ["old/a", "b", "x"]);
    assert_eq!(drawn(&both.spaces[0].files[2].drawn), [1, 2, 3]);
    // Kept as a new card there, given to the card that had lost its file here.
    let mut mended = base.clone();
    mended.spaces[0].files[0].path = Bytes(b"x".to_vec());
    mended.spaces[0].files[0].drawn = on_page(&[4]);
    let again = kept(11, &[1, 2]);
    for (mine, theirs) in [(&mended, &again), (&again, &mended)] {
        let both = merge(&base, mine, theirs).spaces;
        savable(&both);
        assert_eq!(paths(&both.spaces[0]), ["x", "b"]);
        assert_eq!(drawn(&both.spaces[0].files[0].drawn), [1, 2, 4]);
    }
}

#[test]
fn two_new_spaces_of_one_number_that_were_only_drawn_in_stay_two() {
    let base = all(vec![with(1, "", &["a"])]);
    let space = |name: &str, id: u64| {
        let mut all = base.clone();
        all.spaces.push(Space {
            drawn: on_ground(&[id]),
            ..with(2, name, &[])
        });
        all
    };
    let both = merge(&base, &space("Mine", 5), &space("Theirs", 6)).spaces;
    let named: Vec<_> = both.spaces[1..]
        .iter()
        .map(|s| (s.name.as_str(), drawn(&s.drawn)))
        .collect();
    assert_eq!(named, [("Theirs", vec![6]), ("Mine", vec![5])]);
}

#[test]
fn what_was_drawn_there_stays_whatever_was_looked_at_or_removed_here() {
    let mut base = all(vec![with(1, "", &["a", "b"]), with(2, "Else", &["c"])]);
    base.spaces[1].files[0].drawn = on_page(&[1]);
    let mut more = base.clone();
    more.spaces[1].files[0].drawn = on_page(&[1, 2]);
    // Read on, moved and its page as it looks now: nothing of that says that nothing was drawn.
    let mut looked = base.clone();
    let card = &mut looked.spaces[1].files[0];
    card.view = Some(View {
        v: 1,
        form: Form::Pages,
        page: Some(4),
        line: None,
        column: None,
        top: 0.5,
        zoom: 0.0,
    });
    card.spot.x += 40;
    let mut gone = base.clone();
    gone.spaces.remove(1);
    for (here, there) in [(&looked, &more), (&gone, &more)] {
        for (mine, theirs) in [(here, there), (there, here)] {
            let both = merge(&base, mine, theirs).spaces;
            savable(&both);
            assert_eq!(both.spaces.len(), 2);
            assert_eq!(drawn(&both.spaces[1].files[0].drawn), [1, 2]);
        }
    }
}
