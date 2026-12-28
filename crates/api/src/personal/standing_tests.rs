use super::*;

thread_local! {
    static FROZEN: std::cell::RefCell<HashMap<PathBuf, Stamp>> = Default::default();
}

/// What the system says of this path in this test: a clock too coarse to tell two changes apart.
pub(super) fn frozen(path: &Path) -> Option<Stamp> {
    FROZEN.with_borrow(|frozen| frozen.get(path).cloned())
}

fn freeze(path: &Path) {
    FROZEN.with_borrow_mut(|frozen| frozen.remove(path));
    let stamp = Stamp::take(&Stamps::entry(path));
    FROZEN.with_borrow_mut(|frozen| frozen.insert(path.to_owned(), stamp));
}

struct Kept {
    stamps: Stamps,
    text: Option<Part<String>>,
    path: PathBuf,
    now: Instant,
    reads: u32,
}

impl Kept {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("jsr-standing-{}-{name}", std::process::id()));
        fs::write(&path, "first").unwrap();
        Self {
            stamps: Stamps::default(),
            text: None,
            path,
            now: Instant::now(),
            reads: 0,
        }
    }

    fn look(&mut self, after: u64, trust: Trust) -> String {
        self.now += Duration::from_millis(after);
        self.stamps.begin(self.now);
        let path = self.path.clone();
        let reads = &mut self.reads;
        let on = vec![On::Now(path.clone())];
        let text = self.stamps.part(&mut self.text, on, || {
            *reads += 1;
            (fs::read_to_string(&path).unwrap(), trust, Vec::new())
        });
        (*text).clone()
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[test]
fn a_second_change_within_the_grain_of_a_clock_is_seen() {
    let mut kept = Kept::new("grain");
    freeze(&kept.path);
    assert_eq!(kept.look(0, Trust::Kept), "first");
    // Written again before the clock moved on: the stamp is the same one.
    fs::write(&kept.path, "other").unwrap();
    assert_eq!(kept.look(300, Trust::Kept), "first");
    assert_eq!(kept.look(2_300, Trust::Kept), "other");
    assert_eq!(kept.reads, 2);
    // From then on the stamp is believed, however long nothing moves.
    for _ in 0..50 {
        kept.look(60_000, Trust::Kept);
    }
    assert_eq!(kept.reads, 2);
}

#[test]
fn a_clock_set_back_is_a_change_like_any_other() {
    let mut kept = Kept::new("back");
    kept.look(0, Trust::Kept);
    kept.look(3_000, Trust::Kept);
    let reads = kept.reads;
    fs::write(&kept.path, "other").unwrap();
    let file = fs::File::options().write(true).open(&kept.path).unwrap();
    let year = Duration::from_secs(365 * 24 * 3_600);
    file.set_modified(SystemTime::now() - year).unwrap();
    assert_eq!(kept.look(300, Trust::Kept), "other");
    assert_eq!(kept.reads, reads + 1);
}

#[test]
fn what_went_wrong_is_asked_again_though_nothing_moved() {
    let mut kept = Kept::new("wrong");
    freeze(&kept.path);
    kept.look(0, Trust::Briefly);
    kept.look(3_000, Trust::Briefly);
    assert_eq!(kept.reads, 2);
    kept.look(1_000, Trust::Briefly);
    assert_eq!(kept.reads, 2);
    kept.look(4_500, Trust::Briefly);
    assert_eq!(kept.reads, 3);
    // What is under way is asked at every look.
    kept.look(5_500, Trust::No);
    let reads = kept.reads;
    kept.look(300, Trust::No);
    kept.look(300, Trust::No);
    assert_eq!(kept.reads, reads + 2);
}

#[test]
fn everything_asked_in_turn_gets_its_turn_and_a_look_stays_small() {
    let folder = std::env::temp_dir().join(format!("jsr-standing-turn-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let files: Vec<_> = (0..40).map(|n| folder.join(n.to_string())).collect();
    files.iter().for_each(|file| fs::write(file, "a").unwrap());
    let mut stamps = Stamps::default();
    let mut now = Instant::now();
    let mut look = |stamps: &mut Stamps| -> Vec<u64> {
        now += Duration::from_millis(330);
        stamps.begin(now);
        let files = files.iter().map(|file| On::Turn(file.clone()));
        files.map(|on| stamps.of(&on).0).collect()
    };
    look(&mut stamps);
    let before = look(&mut stamps);
    for file in &files {
        fs::write(file, "longer").unwrap();
    }
    // Forty files, eight at a look: after five looks every one was asked.
    let mut after = Vec::new();
    for _ in 0..5 {
        after = look(&mut stamps);
        assert!(stamps.asked <= TURN as u64, "{}", stamps.asked);
    }
    assert!(before.iter().zip(&after).all(|(was, is)| was != is));
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn what_is_no_longer_wanted_at_once_still_gets_its_turn() {
    let kept = Kept::new("demoted");
    let mut stamps = Stamps::default();
    let mut now = Instant::now();
    let mut look = |stamps: &mut Stamps, on: On| {
        now += Duration::from_millis(330);
        stamps.begin(now);
        stamps.of(&on).0
    };
    look(&mut stamps, On::Now(kept.path.clone()));
    let before = look(&mut stamps, On::Turn(kept.path.clone()));
    fs::write(&kept.path, "longer than before").unwrap();
    look(&mut stamps, On::Turn(kept.path.clone()));
    assert_ne!(look(&mut stamps, On::Turn(kept.path.clone())), before);
}
