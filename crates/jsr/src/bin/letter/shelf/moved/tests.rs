use super::super::tests::{SPOT, handle, item, keep, now, open, shown};
use super::super::{Action, mail::tests as mails};
use super::*;
use crate::tests::profile;
use jsr_engine::Served;
use jsr_settings::spaces::Passage;

#[cfg(unix)]
mod whole;

type Done = std::result::Result<(), Box<dyn std::error::Error>>;
const FOLDER: &[u8] = b"/home/a/Documents";

/// What lies at a place of the index, and on the disk.
#[derive(Clone)]
struct Lies {
    path: &'static str,
    print: u8,
    size: u64,
    mtime: i64,
    outcome: &'static str,
    state: State,
    /// What the disk holds now, where that is something else.
    other: Option<&'static str>,
}

fn lies(path: &'static str) -> Lies {
    Lies {
        path,
        print: 0xa1,
        size: 2048,
        mtime: 5,
        outcome: "full",
        state: State::Same,
        other: None,
    }
}

impl Lies {
    fn place(&self) -> Place {
        Place {
            reader_record: Vec::new(),
            recognition: Default::default(),
            size: self.size,
            mtime: self.mtime.into(),
            kind: if self.path.ends_with(".mbox") {
                "mbox"
            } else {
                "pdf"
            }
            .into(),
            outcome: self.outcome.into(),
            seen: true,
            again: false,
            tries: 0,
            deaths: 0,
            attempt: String::new(),
            attempted_fingerprint: Vec::new(),
            served: Some(Served {
                size: self.size,
                mtime: self.mtime.into(),
                fingerprint: vec![self.print; 32],
                record: Vec::new(),
                lengths: [0; 2],
                meaning: None,
                meaning_last_try: None,
            }),
            waiting_since: 0,
        }
    }

    fn look(&self, card: &Kept) -> Looked {
        if !self.state.open() {
            return Looked {
                item: Some(item(self.path)),
                ..self.state.into()
            };
        }
        let print = hex(&[self.print]);
        let now = now(Some(self.other.unwrap_or(&print)), self.size, self.mtime);
        let same = card.fingerprint == now.fingerprint;
        Looked {
            state: if same { State::Same } else { State::Changed },
            item: Some(item(self.path)),
            now: Some(now),
            old: None,
        }
    }
}

fn index(places: &[Lies]) -> impl FnOnce(&mut Visit<'_>) -> bool + '_ {
    move |visit| {
        for one in places {
            visit(FOLDER, one.path.as_bytes(), &one.place());
        }
        true
    }
}

/// As the shelf does it, with another index and disk. `below`: the way below what was renamed.
fn search(board: &mut Board, places: &[Lies], below: Option<&str>) {
    let strays = board.strays();
    let all: Vec<_> = strays.iter().map(|(.., lost)| lost.clone()).collect();
    let known = known(&all, index(places)).unwrap_or_default();
    let mut found = Vec::new();
    for (n, file, lost) in &strays {
        let look = |there: &File| {
            let at = places
                .iter()
                .find(|one| one.path.as_bytes() == there.kept.path.0);
            at.map_or(State::Gone.into(), |at| at.look(&there.kept))
        };
        let one = find(file, lost, &known, look, || {
            below.map(|below| below.as_bytes().to_vec())
        });
        found.push((
            *n,
            one.and_then(|(looked, earlier)| {
                let item = looked.item?;
                Some(Found { item, earlier })
            }),
        ));
    }
    board.offer(found);
}

fn look(board: &mut Board, n: u64, looked: Looked) {
    board.look(n);
    let turn = board.looks.pop_back().unwrap_or_default().1;
    assert!(board.looked(n, turn, looked).is_some());
}

/// Cards that were seen and then lost their files, all at once: a file of the same contents that is
/// kept later would mend them.
fn all_lost<const N: usize>(board: &mut Board, paths: [&str; N]) -> [u64; N] {
    let all = paths.map(|path| {
        let n = shown(board, path, State::Same);
        assert!(keep(board, n, 1).is_ok());
        n
    });
    for (n, path) in all.iter().zip(paths) {
        look(board, *n, gone(path));
    }
    all
}

fn lost(board: &mut Board, path: &str) -> u64 {
    let [n] = all_lost(board, [path]);
    n
}

fn gone(path: &str) -> Looked {
    Looked {
        item: Some(item(path)),
        ..State::Gone.into()
    }
}

/// The path that is offered for this card, and whether it is an earlier version.
fn offered(board: &Board, n: u64) -> Option<(String, bool)> {
    let found = board.files.get(&n)?.found.as_ref()?;
    let path = String::from_utf8_lossy(&found.item.path).into_owned();
    Some((path, found.earlier))
}

fn to(path: &str) -> Option<(String, bool)> {
    Some((path.to_owned(), false))
}

/// What is offered for the card of "Trip/a.pdf" when the index has these.
fn alone(places: &[Lies]) -> Option<(String, bool)> {
    let mut board = open();
    let n = lost(&mut board, "Trip/a.pdf");
    search(&mut board, places, Some("/a.pdf"));
    offered(&board, n)
}

#[test]
fn a_file_is_offered_where_its_contents_are_now() {
    let mut board = open();
    let n = lost(&mut board, "Trip/a.pdf");
    assert_eq!(told(&board.files[&n]), Value::Null);
    let mut other = lies("Trip/other.pdf");
    other.print = 0xb2;
    search(&mut board, &[other, lies("2025/b.pdf")], None);
    let told = told(&board.files[&n]);
    assert_eq!(told["name"], "b.pdf");
    assert_eq!(told["earlier"], false);
    assert!(board.list, "and the page hears it");
    assert_eq!(
        board.files[&n].state,
        State::Gone,
        "nothing moved by itself"
    );
    // Its file is back: there is nothing to offer.
    let card = board.files[&n].kept.clone();
    look(&mut board, n, lies("Trip/a.pdf").look(&card));
    assert_eq!(super::told(&board.files[&n]), Value::Null);
}

#[test]
fn nothing_in_the_trash_is_offered() {
    for bin in [
        ".local/share/Trash/files/a.pdf",
        ".Trash-1000/files/a.pdf",
        ".Trash/a.pdf",
        "$RECYCLE.BIN/S-1/a.pdf",
    ] {
        assert_eq!(alone(&[lies(bin)]), None, "{bin}");
        // Nor does it make another place one of several.
        assert_eq!(alone(&[lies(bin), lies("New/a.pdf")]), to("New/a.pdf"));
    }
    assert_eq!(alone(&[lies("Trash/a.pdf")]), to("Trash/a.pdf"), "a name");
}

#[test]
fn an_empty_file_is_never_offered() {
    let mut board = open();
    let n = lost(&mut board, "a.txt");
    let file = board.files.get_mut(&n);
    if let Some(file) = file {
        file.kept.size = 0;
        file.stood = None;
    }
    let mut empty = lies("b.txt");
    empty.size = 0;
    search(&mut board, &[empty], None);
    assert_eq!(offered(&board, n), None);
}

#[test]
fn nothing_is_offered_while_the_old_place_is_still_listed() {
    let mut old = lies("Trip/a.pdf");
    old.state = State::Gone;
    assert_eq!(alone(&[old, lies("New/a.pdf")]), None);
}

#[test]
fn nothing_is_offered_before_each_file_that_can_be_it_is_read() {
    let mut unread = lies("Else/a.pdf");
    (unread.outcome, unread.print) = ("waiting", 0);
    assert_eq!(alone(&[lies("New/a.pdf"), unread.clone()]), None);
    unread.size = 7;
    let places = [lies("New/a.pdf"), unread];
    assert_eq!(alone(&places), to("New/a.pdf"), "it can't be that one");
}

#[test]
fn a_place_whose_file_is_another_one_by_now_is_not_offered() {
    let mut other = lies("New/a.pdf");
    other.other = Some("c3");
    assert_eq!(alone(&[other.clone()]), None);
    assert_eq!(alone(&[other, lies("Old/a.pdf")]), to("Old/a.pdf"));
}

#[test]
fn a_place_left_out_or_empty_or_away_is_not_offered() {
    let at = |state| Lies {
        state,
        ..lies("New/a.pdf")
    };
    for state in [State::LeftOut, State::Gone] {
        assert_eq!(alone(&[at(state)]), None);
        let places = [at(state), lies("Old/b.pdf")];
        assert_eq!(alone(&places), to("Old/b.pdf"), "{state:?}");
    }
    // It may well be the one on the drive that is away, or that was just written.
    for state in [State::Away, State::Waiting] {
        assert_eq!(alone(&[at(state)]), None);
        assert_eq!(alone(&[at(state), lies("Old/a.pdf")]), None, "{state:?}");
    }
}

#[test]
fn of_several_places_only_the_one_that_is_meant_is_offered() {
    let named = [lies("New/b.pdf"), lies("New/a.pdf"), lies("New/c.pdf")];
    assert_eq!(alone(&named), to("New/a.pdf"), "the one of its name");
    assert_eq!(alone(&[lies("New/b.pdf"), lies("New/c.pdf")]), None);
    let twice = [lies("New/a.pdf"), lies("Backup/a.pdf")];
    let mut board = open();
    let n = lost(&mut board, "Trip/Day 1/a.pdf");
    search(&mut board, &twice, Some("/Day 1/a.pdf"));
    assert_eq!(offered(&board, n), None);
    search(&mut board, &twice, None);
    assert_eq!(offered(&board, n), None);
    let below = [lies("2025/Day 1/a.pdf"), lies("Backup/a.pdf")];
    search(&mut board, &below, Some("/Day 1/a.pdf"));
    assert_eq!(offered(&board, n), to("2025/Day 1/a.pdf"));
    let many: Vec<_> = (0..=MANY).map(|_| lies("New/b.pdf")).collect();
    search(&mut board, &many, None);
    assert_eq!(offered(&board, n), None);
}

#[test]
fn a_file_this_space_has_a_card_of_is_not_offered() {
    let mut board = open();
    let [n, here] = all_lost(&mut board, ["Trip/a.pdf", "New/a.pdf"]);
    let card = board.files[&here].kept.clone();
    look(&mut board, here, lies("New/a.pdf").look(&card));
    search(&mut board, &[lies("New/a.pdf")], None);
    assert_eq!(offered(&board, n), None);
    // Put there after it was offered.
    assert!(
        board
            .change(Action::TakeOut {
                handle: handle(here)
            })
            .is_ok()
    );
    search(&mut board, &[lies("New/a.pdf")], None);
    assert_eq!(offered(&board, n), to("New/a.pdf"));
    let all = ready(&board, &[lies("New/a.pdf")]);
    assert!(board.back(true).is_ok());
    assert_eq!(board.go_on(all).map(|all| all.len()), Ok(0));
}

#[test]
fn of_two_lost_cards_of_the_same_contents_each_file_is_offered_to_one() {
    let mut board = open();
    let [b, a] = all_lost(&mut board, ["Trip/b.pdf", "Trip/a.pdf"]);
    search(&mut board, &[lies("New/a.pdf")], None);
    assert_eq!(
        (offered(&board, a), offered(&board, b)),
        (to("New/a.pdf"), None)
    );
    let both = [lies("New/a.pdf"), lies("New/b.pdf")];
    search(&mut board, &both, None);
    let each = (offered(&board, a), offered(&board, b));
    assert_eq!(each, (to("New/a.pdf"), to("New/b.pdf")));
}

#[test]
fn words_out_of_a_file_go_on_with_it_beside_its_own_card() {
    let mut board = open();
    let n = lost(&mut board, "Trip/a.pdf");
    let mut words = board.files[&n].clone();
    words.kept.passage = Some(Passage {
        words: "kept".into(),
        before: String::new(),
        after: String::new(),
        page: None,
        line: None,
    });
    board.files.insert(500, words);
    search(&mut board, &[lies("New/a.pdf")], None);
    assert_eq!(offered(&board, n), to("New/a.pdf"));
    assert_eq!(offered(&board, 500), to("New/a.pdf"));
}

#[test]
fn a_card_whose_file_changed_goes_on_with_the_newest_and_says_what_is_earlier() {
    let mut board = open();
    let n = lost(&mut board, "Trip/a.pdf");
    let mut newer = lies("Trip/a.pdf");
    (newer.print, newer.mtime) = (0xb2, 9);
    let card = board.files[&n].kept.clone();
    look(&mut board, n, newer.look(&card));
    assert_eq!(board.files[&n].state, State::Changed);
    look(&mut board, n, gone("Trip/a.pdf"));
    let backup = lies("Backup/a.pdf");
    newer.path = "New/a.pdf";
    search(&mut board, &[backup.clone(), newer.clone()], None);
    assert_eq!(offered(&board, n), to("New/a.pdf"), "what it said last");
    let earlier = Some(("Backup/a.pdf".to_owned(), true));
    search(&mut board, std::slice::from_ref(&backup), None);
    assert_eq!(offered(&board, n), earlier);
    // The newest is on a drive that is away: this is no time to go back.
    newer.state = State::Away;
    search(&mut board, &[backup.clone(), newer], None);
    assert_eq!(offered(&board, n), None);
    // Written, but not read before it was moved.
    let unread = Looked {
        item: Some(item("Trip/a.pdf")),
        old: Some((Default::default(), Stood::of(&now(Some("a1"), 2048, 5)))),
        ..State::Waiting.into()
    };
    look(&mut board, n, lies("Trip/a.pdf").look(&card));
    look(&mut board, n, unread);
    look(&mut board, n, gone("Trip/a.pdf"));
    search(&mut board, &[backup], None);
    assert_eq!(offered(&board, n), earlier);
}

#[test]
fn that_a_file_changed_is_known_after_a_restart() {
    let mut board = open();
    let n = shown(&mut board, "Trip/a.pdf", State::Same);
    assert!(keep(&mut board, n, 1).is_ok());
    let mut newer = lies("Trip/a.pdf");
    (newer.print, newer.mtime) = (0xb2, 5 + 2 * CLOSELY);
    let card = board.files[&n].kept.clone();
    board.dirty = None;
    look(&mut board, n, newer.look(&card));
    assert!(board.dirty.is_some());
    board.dirty = None;
    look(&mut board, n, newer.look(&card));
    assert!(board.dirty.is_none(), "once");
    let saved = board.spaces();
    let mut next = Board::default();
    next.take(super::super::Found::Saved {
        change: 1,
        spaces: saved,
    });
    let n = next.files.keys().copied().next().unwrap_or(0);
    look(&mut next, n, gone("Trip/a.pdf"));
    search(&mut next, &[lies("Backup/a.pdf")], None);
    assert_eq!(offered(&next, n), Some(("Backup/a.pdf".to_owned(), true)));
}

#[test]
fn a_card_that_got_another_file_is_no_longer_known_by_the_old_one() {
    let mut board = open();
    let n = lost(&mut board, "Trip/a.pdf");
    assert!(board.files[&n].stood.is_some());
    // The other window gave it another file, which is gone by now too.
    let mut saved = board.whole();
    let card = &mut saved.spaces[0].files[0];
    card.path = Bytes(b"Trip/c.pdf".to_vec());
    card.fingerprint = Some("c3".repeat(32));
    board.stand(saved);
    look(&mut board, n, gone("Trip/c.pdf"));
    let mut newer = lies("New/c.pdf");
    newer.print = 0xc3;
    search(&mut board, &[lies("New/a.pdf"), newer], None);
    assert_eq!(offered(&board, n), to("New/c.pdf"));
}

#[test]
fn a_mail_is_found_in_its_mailbox_at_another_place() {
    let mut board = open();
    let n = lost(&mut board, "Mail/Inbox.mbox");
    if let Some(file) = board.files.get_mut(&n) {
        file.kept.mail = Some(mails::stand(3, "Swifts", "d4").mail);
    }
    // More mails came in: the mailbox is not the same any more, the mail is.
    let mut grown = lies("Old mail/Inbox.mbox");
    (grown.print, grown.size) = (0xb2, 9000);
    let known_places = [grown.clone()];
    let strays = board.strays();
    let (_, file, lost) = &strays[0];
    let known = known(std::slice::from_ref(lost), index(&known_places)).unwrap_or_default();
    let with = |mail: bool| {
        let mut looked = grown.look(&file.kept);
        if let Some(now) = looked.now.as_mut().filter(|_| mail) {
            now.mail = Some(mails::stand(4, "Swifts", "d4"));
        }
        find(file, lost, &known, |_| looked_again(&looked), || None).map(|(_, earlier)| earlier)
    };
    assert_eq!(with(true), Some(false));
    assert_eq!(with(false), None, "it was deleted there");
}

fn looked_again(looked: &Looked) -> Looked {
    Looked {
        state: looked.state,
        item: looked.item.clone(),
        now: looked.now.clone(),
        old: None,
    }
}

/// The files of these cards as they were found, ready to be taken.
fn ready(board: &Board, places: &[Lies]) -> Vec<(u64, File, Looked)> {
    let all = board.files.iter().filter(|(_, file)| file.found.is_some());
    all.filter_map(|(n, file)| {
        let path = &file.found.as_ref()?.item.path;
        let at = places.iter().find(|one| one.path.as_bytes() == path)?;
        Some((*n, file.clone(), at.look(&file.kept)))
    })
    .collect()
}

#[test]
fn all_that_is_taken_is_one_step_and_each_card_stays_what_it_was() {
    let mut board = open();
    let [a, b] = all_lost(&mut board, ["Trip/a.pdf", "Trip/b.pdf"]);
    let spot = jsr_settings::spaces::Spot { x: 500, ..SPOT };
    for (n, spot) in [(a, spot), (b, SPOT)] {
        let handle = handle(n);
        assert!(board.change(Action::Spot { handle, spot }).is_ok());
    }
    if let Some(file) = board.files.get_mut(&a) {
        file.kept.passage = Some(Passage {
            words: "from Anna".into(),
            before: String::new(),
            after: String::new(),
            page: None,
            line: None,
        });
    }
    let cards = vec![handle(a), handle(b)];
    let name = "Trip".to_owned();
    assert!(board.change(Action::Group { cards, name }).is_ok());
    let before = board.whole();
    let places = [lies("2025/a.pdf"), lies("2025/b.pdf")];
    search(&mut board, &places, None);
    let all = ready(&board, &places);
    assert_eq!(board.go_on(all).map(|all| all.len()), Ok(2));
    let after = board.whole();
    let mut goal = before.clone();
    for (card, path) in goal.spaces[0]
        .files
        .iter_mut()
        .zip(["2025/a.pdf", "2025/b.pdf"])
    {
        card.path = Bytes(path.into());
    }
    assert_eq!(after, goal, "nothing but the place is another");
    assert!([a, b].iter().all(|n| board.files[n].state == State::Same));
    assert!(board.back(true).is_ok());
    assert_eq!(board.whole(), before, "one step back for both");
    assert!(board.back(false).is_ok());
    assert_eq!(board.whole(), goal);
}

#[test]
fn a_card_that_was_changed_or_taken_out_meanwhile_is_left_alone() {
    let mut board = open();
    let names = ["Trip/a.pdf", "Trip/b.pdf", "Trip/c.pdf", "Trip/d.pdf"];
    let cards = all_lost(&mut board, names);
    let places = [
        lies("2025/a.pdf"),
        lies("2025/b.pdf"),
        lies("2025/c.pdf"),
        lies("2025/d.pdf"),
    ];
    search(&mut board, &places, None);
    let all = ready(&board, &places);
    assert_eq!(all.len(), 4);
    let handle = handle(cards[0]);
    assert!(board.change(Action::TakeOut { handle }).is_ok());
    // Its file is back, and the third is offered nothing any more.
    let card = board.files[&cards[1]].kept.clone();
    look(&mut board, cards[1], lies("Trip/b.pdf").look(&card));
    if let Some(file) = board.files.get_mut(&cards[2]) {
        file.found = None;
    }
    assert_eq!(board.go_on(all).map(|all| all.len()), Ok(1));
    let paths: Vec<_> = (board.whole().spaces[0].files.iter())
        .map(|file| String::from_utf8_lossy(&file.path.0).into_owned())
        .collect();
    assert_eq!(paths, ["Trip/b.pdf", "Trip/c.pdf", "2025/d.pdf"]);
}

#[test]
fn nothing_is_looked_for_while_a_check_goes_on_or_no_card_is_lost() {
    let shelf = Shelf::default();
    *shelf.board() = open();
    let mut search = Search::default();
    let n = shown(&mut shelf.board(), "Trip/a.pdf", State::Same);
    assert!(keep(&mut shelf.board(), n, 1).is_ok());
    shelf.checking(false);
    assert!(!shelf.board().seeks(&mut search), "no card is lost");
    look(&mut shelf.board(), n, gone("Trip/a.pdf"));
    assert!(shelf.board().seeks(&mut search));
    super::tests::search(&mut shelf.board(), &[lies("New/a.pdf")], None);
    assert_eq!(offered(&shelf.board(), n), to("New/a.pdf"));
    shelf.checking(true);
    assert_eq!(
        offered(&shelf.board(), n),
        None,
        "it may be elsewhere by now"
    );
    assert!(!shelf.board().seeks(&mut search));
    shelf.checking(true);
    assert!(!shelf.board().seeks(&mut search));
    shelf.checking(false);
    assert!(shelf.board().seeks(&mut search), "the check has ended");
    // Told the same again, the shelf has nothing to do anew.
    search = Search::default();
    super::tests::search(&mut shelf.board(), &[lies("New/a.pdf")], None);
    shelf.checking(false);
    assert!(!shelf.board().seeks(&mut search));
    assert_eq!(offered(&shelf.board(), n), to("New/a.pdf"));
}

#[test]
fn a_file_that_was_just_lost_asks_for_one_check() {
    let shelf = Shelf::default();
    *shelf.board() = open();
    let n = shown(&mut shelf.board(), "Trip/a.pdf", State::Same);
    assert!(keep(&mut shelf.board(), n, 1).is_ok());
    shelf.checking(false);
    assert!(!shelf.missed(), "nothing is lost");
    look(&mut shelf.board(), n, gone("Trip/a.pdf"));
    assert!(shelf.missed());
    look(&mut shelf.board(), n, gone("Trip/a.pdf"));
    assert!(!shelf.missed(), "deleted for good, it is asked for once");
    look(&mut shelf.board(), n, State::Same.into());
    look(&mut shelf.board(), n, gone("Trip/a.pdf"));
    shelf.checking(true);
    assert!(!shelf.missed(), "the check that began sees it");
}

#[test]
fn an_offer_ends_with_the_index_it_came_from() {
    let shelf = Shelf::default();
    *shelf.board() = open();
    shelf.checking(false);
    let n = lost(&mut shelf.board(), "Trip/a.pdf");
    super::tests::search(&mut shelf.board(), &[lies("New/a.pdf")], None);
    shelf.recheck();
    assert_eq!(offered(&shelf.board(), n), None);
}

#[cfg(test)]
#[test]
fn the_way_below_a_renamed_folder_is_told_by_the_disk() -> Done {
    let (root, _) = profile("moved-below", &["Docs/2025/Day 1"])?;
    let at = |path: &str| below(root.join("Docs"), path.as_bytes());
    assert_eq!(at("Trip/Day 1/a.pdf"), Some(b"/Day 1/a.pdf".to_vec()));
    assert_eq!(at("2025/Day 1/a.pdf"), None, "only the file was renamed");
    std::fs::remove_dir_all(root)?;
    Ok(())
}
