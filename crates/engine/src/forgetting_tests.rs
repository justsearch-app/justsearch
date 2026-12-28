//! Each test is a stretch of days: files come and go, and a run follows with that day's clock.
use super::*;
use crate::{Index, RunBounds};
use jsr_store::memory::MemoryDisk;
use std::collections::BTreeSet;

#[derive(Clone, Default)]
struct Files {
    text: BTreeMap<String, String>,
    left_out: BTreeSet<String>,
    away: bool,
    unreadable: Option<String>,
    /// Listed, with their bytes somewhere else.
    online: BTreeSet<String>,
    other_drive: bool,
    /// Saved again without a change, or copied: a later time than the text has by itself.
    later: BTreeMap<String, i128>,
    /// The file bound of these days, where it isn't the usual one.
    bound: Option<u64>,
}

impl Files {
    fn of(files: &[(&str, &str)]) -> Self {
        let text = files
            .iter()
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .collect();
        Self {
            text,
            ..Self::default()
        }
    }
    fn put(&mut self, name: &str, text: &str) {
        self.text.insert(name.to_owned(), text.to_owned());
    }
    fn delete(&mut self, name: &str) {
        self.text.remove(name);
    }
}

impl Source for Files {
    fn events(
        &self,
        _: &Folder,
        _: &Options,
    ) -> Result<Box<dyn Iterator<Item = Result<SourceEvent>> + '_>> {
        if self.away {
            return Ok(Box::new(std::iter::once(Ok(SourceEvent::Unseen))));
        }
        let notice = self
            .unreadable
            .iter()
            .map(|p| (p.clone(), SourceEvent::Incomplete(p.clone().into_bytes())));
        let left_out = self
            .left_out
            .iter()
            .map(|p| (p.clone(), SourceEvent::Excluded(p.clone().into_bytes())));
        let files = self
            .text
            .iter()
            .filter(|(p, _)| !self.left_out.contains(*p))
            .map(|(p, text)| {
                let file = SourceFile {
                    path: p.clone().into_bytes(),
                    size: text.len() as u64,
                    // A changed text of the same length is a later one.
                    mtime: text.bytes().map(i128::from).sum::<i128>()
                        + self.later.get(p).copied().unwrap_or_default(),
                };
                let event = if self.online.contains(p) {
                    SourceEvent::Offline(file)
                } else {
                    SourceEvent::File(file)
                };
                (p.clone(), event)
            });
        let mut events: Vec<_> = notice.chain(left_out).chain(files).collect();
        events.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(Box::new(events.into_iter().map(|(_, e)| Ok(e))))
    }
    fn open(&self, _: &Folder, path: &[u8]) -> std::io::Result<Input> {
        let text = self.text.get(&*String::from_utf8_lossy(path));
        let text = text.ok_or(std::io::ErrorKind::NotFound)?;
        Ok(Input::Generated(text.clone().into_bytes()))
    }
    fn excludes(&self, _: &Folder, path: &[u8]) -> bool {
        self.left_out.contains(&*String::from_utf8_lossy(path))
    }
    fn different_filesystem(&self, _: &Folder, _: &[u8]) -> bool {
        self.other_drive
    }
    fn personal_listing(&self) -> bool {
        true
    }
    fn exclusion_seen(&self) -> bool {
        true
    }
}

struct Home {
    disk: Arc<MemoryDisk>,
    files: Files,
    /// Of the last run.
    readers_run: u64,
    did: Forgetting,
}

const START: u64 = 20_000;

impl Home {
    fn new(files: &[(&str, &str)]) -> Result<Self> {
        let mut home = Self {
            disk: Arc::new(MemoryDisk::new()),
            files: Files::of(files),
            readers_run: 0,
            did: Forgetting::default(),
        };
        home.day(0)?;
        Ok(home)
    }

    fn engine(&self, day: u64) -> Result<Engine> {
        let mut options = Options {
            now: Some(i128::from((START + day) * DAY) * 1_000_000),
            ..Options::default()
        };
        if let Some(bound) = self.files.bound {
            options.bounds.file_bytes = bound;
        }
        let slice = Slice::new(
            RunBounds::default(),
            false,
            1,
            Instant::now(),
            BTreeMap::new(),
            || false,
            |_| Ok(()),
        )?;
        Engine::on_disk_at(self.disk.clone(), options, Some(slice), |_| Ok(()))
    }

    fn day(&mut self, day: u64) -> Result<()> {
        self.run(day, Forgetting::default())
    }

    fn run(&mut self, day: u64, forgetting: Forgetting) -> Result<()> {
        let mut engine = self.engine(day)?;
        engine.forgetting = forgetting;
        engine.run(&[PathBuf::from("home")], &self.files, &mut std::io::sink())?;
        self.readers_run = engine.readers_run;
        self.did = engine.forgetting.clone();
        drop(engine);
        self.index()?.check()?;
        Ok(())
    }

    fn index(&self) -> Result<Index> {
        Index::reader(Reader::open(self.disk.clone(), Options::default().store())?)
    }

    /// Whether the word stands readable in any file of the index, not only in what is searched.
    fn on_disk(&self, word: &str) -> Result<bool> {
        for entry in self.disk.list()? {
            let bytes = self.disk.read(&entry.name, 0, entry.length as usize)?;
            if bytes.windows(word.len()).any(|w| w == word.as_bytes()) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

const DIARY: (&str, &str) = ("diary.txt", "sentineldiary of a quiet day");
const LETTER: (&str, &str) = ("letter.txt", "sentinelletter to a friend");

fn two() -> Result<Home> {
    Home::new(&[DIARY, LETTER])
}

#[test]
fn a_deleted_file_is_forgotten_after_a_week_and_the_others_stay() -> Result<()> {
    // In one file of the index with many others, which is not written anew for this one anyway.
    let others: Vec<_> = (0..300)
        .map(|n| (format!("{n}.txt"), format!("sentinelother{n}x of many")))
        .collect();
    let mut files: Vec<_> = others.iter().map(|(n, t)| (&**n, &**t)).collect();
    files.extend([DIARY, LETTER]);
    let mut home = Home::new(&files)?;
    home.files.delete("diary.txt");
    for day in 1..8 {
        home.day(day)?;
        assert!(home.on_disk("sentineldiary")?, "day {day}");
    }
    home.day(8)?;
    assert!(!home.on_disk("sentineldiary")?);
    assert!(!home.on_disk("diary.txt")?);
    assert!(home.on_disk("sentinelletter")? && home.on_disk("sentinelother7x")?);
    assert_eq!(home.did.contents, 1);
    home.day(9)?;
    assert_eq!((home.did.contents, home.readers_run), (0, 0));
    Ok(())
}

#[test]
fn earlier_versions_go_and_the_present_one_stays() -> Result<()> {
    let mut home = two()?;
    for version in 1..=3 {
        home.files
            .put("diary.txt", &format!("sentinelversion{version} of the day"));
        home.day(version)?;
    }
    home.day(20)?;
    home.day(28)?;
    for gone in ["sentineldiary", "sentinelversion1", "sentinelversion2"] {
        assert!(!home.on_disk(gone)?, "{gone}");
    }
    assert!(home.on_disk("sentinelversion3")?);
    Ok(())
}

#[test]
fn a_copy_keeps_its_text() -> Result<()> {
    let mut home = Home::new(&[DIARY, ("copy.txt", DIARY.1), LETTER])?;
    home.files.delete("diary.txt");
    for day in [1, 9, 40] {
        home.day(day)?;
        assert!(home.on_disk("sentineldiary")?, "day {day}");
        assert_eq!(home.did.contents, 0);
    }
    Ok(())
}

#[test]
fn a_file_that_comes_back_in_time_is_not_read_again() -> Result<()> {
    let mut home = two()?;
    home.files.delete("diary.txt");
    home.day(1)?;
    home.files.put("other/name.txt", DIARY.1);
    home.day(6)?;
    assert_eq!(home.readers_run, 0);
    // Gone again: the week begins anew.
    home.files.delete("other/name.txt");
    home.day(7)?;
    home.day(9)?;
    assert!(home.on_disk("sentineldiary")?);
    // Words of the first absence were cleaned away on the way: at most one clean-up a week.
    home.day(16)?;
    assert!(!home.on_disk("sentineldiary")?);
    // Back after it was forgotten: read like a new one.
    home.files.put("diary.txt", DIARY.1);
    home.day(17)?;
    assert_eq!(home.readers_run, 1);
    assert!(home.on_disk("sentineldiary")?);
    Ok(())
}

#[test]
fn what_is_only_not_seen_is_never_forgotten() -> Result<()> {
    let mut home = Home::new(&[DIARY, LETTER, ("private/plan.txt", "sentinelplan")])?;
    home.files.away = true;
    for day in [1, 9, 400] {
        home.day(day)?;
        home.run(
            day,
            Forgetting {
                now: true,
                ..Forgetting::default()
            },
        )?;
    }
    home.files.away = false;
    home.files.unreadable = Some("private".into());
    home.files.delete("private/plan.txt");
    for day in [401, 410, 500] {
        home.day(day)?;
    }
    for word in ["sentineldiary", "sentinelletter", "sentinelplan"] {
        assert!(home.on_disk(word)?, "{word}");
    }
    Ok(())
}

#[test]
fn what_was_taken_out_goes_at_once() -> Result<()> {
    let mut home = two()?;
    home.files.left_out.insert("diary.txt".into());
    home.day(1)?;
    assert!(!home.on_disk("sentineldiary")?);
    assert!(home.on_disk("sentinelletter")?);
    Ok(())
}

#[test]
fn what_was_taken_out_waits_until_every_new_file_was_looked_at() -> Result<()> {
    let home = two()?;
    let mut engine = home.engine(1)?;
    // The same bytes under a folder that was just chosen, not opened yet.
    let mut waiting = Place::decode(
        &engine
            .writer
            .reader()
            .range(Some(b"p"), Some(b"q"), 1)?
            .remove(0)
            .1,
    )?;
    waiting.served = None;
    waiting.reader_record.clear();
    waiting.attempted_fingerprint.clear();
    waiting.outcome = "waiting".into();
    assert!(engine.unopened_files()?.waiting.is_empty());
    engine
        .writer
        .put(&model::place_key(9, b"new.txt"), &waiting.encode())?;
    engine.writer.commit()?;
    let sizes: Vec<_> = engine.unopened_files()?.waiting.into_iter().collect();
    assert_eq!(sizes, [waiting.size]);
    drop(engine);
    // A folder chosen in another way: gone from one place and new at another in one run.
    let mut home = two()?;
    home.files.left_out.insert("diary.txt".into());
    home.files.put("chosen/anew.txt", DIARY.1);
    home.day(1)?;
    assert_eq!((home.readers_run, home.did.contents), (0, 0));
    home.day(2)?;
    assert!(home.on_disk("sentineldiary")?);
    Ok(())
}

#[test]
fn many_gone_at_once_wait_a_month() -> Result<()> {
    let mut home = two()?;
    for n in 0..MANY {
        home.files
            .put(&format!("many/{n}.txt"), &format!("sentinelmany{n}x"));
    }
    home.day(1)?;
    home.files.text.retain(|name, _| !name.starts_with("many/"));
    home.day(2)?;
    // Past the days in which every loss counts as part of the large one.
    home.files.delete("diary.txt");
    home.day(10)?;
    home.day(17)?;
    assert!(home.on_disk("sentinelmany7x")?);
    assert!(!home.on_disk("sentineldiary")?);
    home.day(31)?;
    assert!(home.on_disk("sentinelmany7x")?);
    home.day(32)?;
    assert!(!home.on_disk("sentinelmany7x")?);
    Ok(())
}

#[test]
fn asked_now_nothing_waits_and_nothing_is_read() -> Result<()> {
    let mut home = two()?;
    home.files.delete("diary.txt");
    home.files.put("new.txt", "sentinelnew");
    home.run(
        1,
        Forgetting {
            now: true,
            only: true,
            ..Forgetting::default()
        },
    )?;
    assert!(home.did.finished);
    assert_eq!((home.did.contents, home.readers_run), (1, 0));
    assert!(!home.on_disk("sentineldiary")?);
    assert!(home.on_disk("sentinelletter")?);
    Ok(())
}

#[test]
fn a_full_disk_puts_it_off() -> Result<()> {
    let mut home = two()?;
    home.files.delete("diary.txt");
    let asked = Forgetting {
        now: true,
        free: Some(ROOM),
        ..Forgetting::default()
    };
    home.run(1, asked.clone())?;
    assert!(!home.did.finished);
    assert!(home.on_disk("sentineldiary")?);
    home.run(
        1,
        Forgetting {
            free: Some(u64::MAX),
            ..asked
        },
    )?;
    assert!(home.did.finished);
    assert!(!home.on_disk("sentineldiary")?);
    Ok(())
}

#[test]
fn a_clock_that_was_wrong_neither_hurries_nor_stops_it() -> Result<()> {
    let mut home = two()?;
    home.files.delete("diary.txt");
    // Noted while the computer believed to be ten years ahead.
    home.day(3650)?;
    home.day(1)?;
    home.day(2)?;
    assert!(home.on_disk("sentineldiary")?);
    home.day(9)?;
    assert!(!home.on_disk("sentineldiary")?);
    assert!(home.on_disk("sentinelletter")?);
    Ok(())
}

#[test]
fn an_index_of_before_gives_what_lies_there_its_week() -> Result<()> {
    let mut home = two()?;
    let files: Vec<_> = (0..MANY)
        .map(|n| (format!("{n}.txt"), format!("sentinelold{n}x")))
        .collect();
    for (name, text) in &files {
        home.files.put(name, text);
    }
    home.day(1)?;
    // As a program before this one leaves it: contents without a place, no notes.
    home.files.text.retain(|name, _| name == "letter.txt");
    home.day(2)?;
    let mut engine = home.engine(2)?;
    let notes = engine
        .writer
        .reader()
        .range(Some(NOTES.0), Some(NOTES.1), 1000)?;
    assert!(notes.len() > MANY);
    for (key, _) in notes {
        engine.writer.delete(&key)?;
    }
    engine.writer.delete(STATE)?;
    engine.writer.commit()?;
    drop(engine);
    home.day(3)?;
    home.day(9)?;
    assert!(home.on_disk("sentinelold7x")?);
    home.day(10)?;
    assert!(!home.on_disk("sentinelold7x")?);
    Ok(())
}

/// Stopped after every single step: each state answers and checks, keeps every file that is
/// there, and later runs end the work.
#[test]
fn a_stop_after_any_step_loses_nothing_and_the_next_run_goes_on() -> Result<()> {
    for stop in 0..40 {
        let mut home = Home::new(&[DIARY, LETTER, ("third.txt", "sentinelthird")])?;
        home.files.delete("diary.txt");
        home.files.put("third.txt", "sentinelfourth");
        home.day(1)?;
        home.day(2)?;
        let mut engine = home.engine(9)?;
        engine.stop_forgetting_after = Some(stop);
        engine.run(&[PathBuf::from("home")], &home.files, &mut std::io::sink())?;
        let stopped = !engine.forgetting.finished;
        drop(engine);
        home.index()?.check()?;
        assert!(home.on_disk("sentinelletter")? && home.on_disk("sentinelfourth")?);
        home.day(10)?;
        assert!(
            !home.on_disk("sentineldiary")? && !home.on_disk("sentinelthird")?,
            "{stop}"
        );
        assert!(home.on_disk("sentinelletter")? && home.on_disk("sentinelfourth")?);
        if !stopped {
            assert!(stop > 1, "nothing was ever stopped");
            return Ok(());
        }
    }
    panic!("the clean-up never ended");
}

#[test]
fn an_index_of_their_own_making_keeps_everything() -> Result<()> {
    let disk = Arc::new(MemoryDisk::new());
    let mut files = Files::of(&[DIARY, LETTER]);
    for day in [0, 1, 50] {
        let options = Options {
            now: Some(i128::from((START + day) * DAY) * 1_000_000),
            ..Options::default()
        };
        let mut engine = Engine::on_disk(disk.clone(), options)?;
        engine.run(&[PathBuf::from("home")], &files, &mut std::io::sink())?;
        assert_eq!(engine.forgetting.contents, 0);
        assert!(engine.writer.reader().get(STATE)?.is_none());
        files.delete("diary.txt");
    }
    Ok(())
}

#[test]
fn many_gone_little_by_little_wait_a_month_too() -> Result<()> {
    let mut home = two()?;
    for n in 0..MANY {
        home.files
            .put(&format!("many/{n}.txt"), &format!("sentinelmany{n}x"));
    }
    home.day(1)?;
    for (day, left) in [(2, 60), (3, 20), (4, 0)] {
        let mut seen = 0;
        home.files.text.retain(|name, _| {
            seen += usize::from(name.starts_with("many/"));
            !name.starts_with("many/") || seen <= left
        });
        home.day(day)?;
    }
    home.day(20)?;
    assert!(home.on_disk("sentinelmany7x")? && home.on_disk("sentinelmany99x")?);
    home.day(34)?;
    assert!(!home.on_disk("sentinelmany7x")? && !home.on_disk("sentinelmany99x")?);
    Ok(())
}

#[test]
fn files_of_another_drive_at_the_same_path_wait_a_month() -> Result<()> {
    let mut home = two()?;
    home.files.delete("diary.txt");
    home.files.other_drive = true;
    home.day(1)?;
    home.files.other_drive = false;
    home.day(20)?;
    assert!(home.on_disk("sentineldiary")?);
    home.day(31)?;
    assert!(!home.on_disk("sentineldiary")?);
    Ok(())
}

#[test]
fn a_file_that_is_only_online_now_is_not_read_again() -> Result<()> {
    let mut home = two()?;
    home.files.online.insert("diary.txt".into());
    for day in [1, 2, 60] {
        home.day(day)?;
    }
    home.run(
        61,
        Forgetting {
            now: true,
            only: true,
            ..Forgetting::default()
        },
    )?;
    assert!(home.on_disk("sentineldiary")?);
    home.files.online.clear();
    home.day(62)?;
    assert_eq!(home.readers_run, 0);
    // Deleted while only online: as any other.
    home.files.online.insert("diary.txt".into());
    home.day(63)?;
    home.files.delete("diary.txt");
    home.day(64)?;
    home.day(65)?;
    home.day(73)?;
    assert!(!home.on_disk("sentineldiary")?);
    Ok(())
}

#[test]
fn with_a_folder_taken_out_its_earlier_versions_go_too() -> Result<()> {
    let mut home = two()?;
    home.files.put("diary.txt", "sentinelsecond of the day");
    home.day(1)?;
    home.files.left_out.insert("diary.txt".into());
    home.day(2)?;
    for gone in ["sentineldiary", "sentinelsecond"] {
        assert!(!home.on_disk(gone)?, "{gone}");
    }
    assert!(home.on_disk("sentinelletter")?);
    Ok(())
}

/// Its minutes are kept one by one, long before the recording has a text.
#[test]
fn a_recording_still_being_heard_keeps_its_minutes() -> Result<()> {
    let hears = |home: &Home, day| -> Result<Engine> {
        let mut engine = home.engine(day)?;
        engine.options.listen = Some(crate::ListenOptions {
            model: "model".into(),
            runtime: "runtime".into(),
            runner: "runner".into(),
            threads: 1,
        });
        Ok(engine)
    };
    let mut home = two()?;
    home.files.put("talk.wav", "bytes of a recording");
    home.day(1)?;
    let mut engine = hears(&home, 1)?;
    let heard = jsr_record::Heard::Words(vec![(0, "sentinelminute".into())]);
    engine.keep_minute([7; 32], 0, &heard)?;
    engine.commit(&mut std::io::sink())?;
    drop(engine);
    for (day, now) in [(2, false), (20, false), (21, true)] {
        let mut engine = hears(&home, day)?;
        engine.forgetting.now = now;
        engine.forgetting.only = true;
        engine.run(&[PathBuf::from("home")], &home.files, &mut std::io::sink())?;
        drop(engine);
        assert!(home.on_disk("sentinelminute")?, "day {day}");
    }
    // The recording is gone and none waits: what was heard of it goes like any other text.
    home.files.delete("talk.wav");
    home.day(22)?;
    home.day(30)?;
    assert!(!home.on_disk("sentinelminute")?);
    Ok(())
}

#[test]
fn a_note_that_is_wrong_takes_nothing() -> Result<()> {
    let mut home = two()?;
    // Looked at already today, so nothing puts the notes right before they are read.
    let mut engine = home.engine(0)?;
    let contents = engine.writer.reader().range(Some(b"c"), Some(b"d"), 9)?;
    assert_eq!(contents.len(), 2);
    let since = START * DAY - LONG_WAIT;
    for (key, _) in contents {
        let why = Why::Replaced;
        let file = Gone::default();
        let note = Note { since, why, file };
        engine.writer.put(&note_key(&key[1..]), &note.encode())?;
    }
    engine.writer.commit()?;
    drop(engine);
    home.day(0)?;
    assert!(home.on_disk("sentineldiary")? && home.on_disk("sentinelletter")?);
    Ok(())
}

/// Noticed on a day that was already looked through, and then nobody ran anything for a week.
#[test]
fn many_gone_before_a_week_without_a_run_wait_a_month() -> Result<()> {
    let mut home = two()?;
    for n in 0..MANY {
        home.files
            .put(&format!("many/{n}.txt"), &format!("sentinelmany{n}x"));
    }
    // The look of that day is over when the many go; the next one is more than a week later.
    home.files.delete("diary.txt");
    home.day(1)?;
    home.files.text.retain(|name, _| !name.starts_with("many/"));
    home.day(1)?;
    home.day(9)?;
    assert!(home.on_disk("sentinelmany7x")? && home.on_disk("sentinelmany99x")?);
    home.day(32)?;
    assert!(!home.on_disk("sentinelmany7x")?);
    Ok(())
}

/// The run that saw it go ended before it read the new place, for the person asked meanwhile.
#[test]
fn a_file_an_earlier_run_saw_move_keeps_its_text_when_asked_twice() -> Result<()> {
    let mut home = two()?;
    home.files.delete("diary.txt");
    home.files.put("other/name.txt", DIARY.1);
    let only = Forgetting {
        only: true,
        ..Forgetting::default()
    };
    home.run(1, only.clone())?;
    for _ in 0..2 {
        let now = true;
        home.run(
            1,
            Forgetting {
                now,
                ..only.clone()
            },
        )?;
        assert_eq!((home.did.unread, home.did.contents), (1, 0));
        assert!(home.on_disk("sentineldiary")?);
    }
    home.day(1)?;
    assert_eq!(home.readers_run, 0);
    home.day(40)?;
    assert!(home.on_disk("sentineldiary")?);
    Ok(())
}

#[test]
fn what_was_deleted_elsewhere_waits_when_a_folder_is_taken_out() -> Result<()> {
    let mut home = Home::new(&[DIARY, LETTER, ("plan.txt", "sentinelplan")])?;
    home.files.delete("letter.txt");
    home.files.delete("plan.txt");
    home.day(1)?;
    // Beside the diary a file that is deleted already, and was in what is taken out.
    home.files.left_out.insert("diary.txt".into());
    home.files.left_out.insert("plan.txt".into());
    home.day(2)?;
    assert!(!home.on_disk("sentineldiary")? && !home.on_disk("sentinelplan")?);
    assert!(home.on_disk("sentinelletter")?);
    home.files.put("letter.txt", LETTER.1);
    home.day(3)?;
    assert_eq!(home.readers_run, 0);
    Ok(())
}

/// A large mailbox that changed is read again a day later, and listed as it was until then.
#[test]
fn a_mailbox_moved_over_another_keeps_its_text() -> Result<()> {
    let mails = |word: &str| {
        let mail =
            format!("From a@b.example Thu Jan  1 00:00:00 1970\nSubject: {word}\n\n{word}\n\n");
        mail.repeat(4)
    };
    let (one, two) = (mails("sentinelriver"), mails("sentinelharbour"));
    let mut home = Home::new(&[])?;
    home.files = Files::of(&[DIARY, ("a/one.mbox", &one), ("b/two.mbox", &two)]);
    home.files.bound = Some(100);
    home.day(0)?;
    home.files.delete("b/two.mbox");
    home.files.put("a/one.mbox", &two);
    home.files.left_out.insert("b/two.mbox".into());
    // The folder is out with the first run, its texts are due with the second: both still leave
    // the changed mailbox for a day.
    for _ in 0..2 {
        home.day(1)?;
        assert_eq!(home.readers_run, 0);
        assert!(home.on_disk("sentinelharbour")? && home.on_disk("sentinelriver")?);
    }
    // Asked, it is read with the next run, and the one it replaced goes.
    let asked = Forgetting {
        now: true,
        only: true,
        ..Forgetting::default()
    };
    home.run(1, asked)?;
    assert!(home.did.unread > 0 && home.on_disk("sentinelharbour")?);
    home.day(1)?;
    assert_eq!(home.readers_run, 0);
    home.day(1)?;
    assert!(home.on_disk("sentinelharbour")? && !home.on_disk("sentinelriver")?);
    Ok(())
}

/// A drive was listed and went away before its files were read.
fn listed_and_gone(home: &mut Home, day: u64, file: &str) -> Result<()> {
    home.files.put("away/other.txt", file);
    let look = Forgetting {
        only: true,
        ..Forgetting::default()
    };
    home.run(day, look)?;
    home.files.delete("away/other.txt");
    home.files.unreadable = Some("away".into());
    Ok(())
}

#[test]
fn an_unread_file_out_of_reach_keeps_a_deleted_text_one_week_more_at_most() -> Result<()> {
    let mut home = two()?;
    listed_and_gone(&mut home, 1, &"o".repeat(DIARY.1.len()))?;
    home.files.delete("diary.txt");
    // It may be this one, moved there: it has the size.
    for day in [1, 9] {
        home.day(day)?;
        assert!(home.on_disk("sentineldiary")?, "day {day}");
    }
    for day in [16, 24] {
        home.day(day)?;
    }
    assert!(!home.on_disk("sentineldiary")? && home.on_disk("sentinelletter")?);
    Ok(())
}

/// Days nobody thought of: files are written, edited, deleted, copied, moved and moved over each
/// other, names are left out and taken back, runs that read or only look come between, and then
/// the person asks. A drive may be away with unread files. What a file still has is never given
/// up, and what is left is said.
#[test]
fn asked_at_any_moment_what_is_gone_goes_and_nothing_else() -> Result<()> {
    let plays = std::env::var("JSR_PLAYS").ok().and_then(|n| n.parse().ok());
    for seed in 0..plays.unwrap_or(120) {
        play(seed).map_err(|e| damage(format!("play {seed}: {e}")))?;
    }
    Ok(())
}

/// Which texts ever written a file has now, and which are in the index.
fn there_and_stored(home: &Home, texts: &[String]) -> Result<Vec<(bool, bool)>> {
    let files = &home.files;
    let listed: BTreeSet<&String> = files
        .text
        .iter()
        .filter(|(name, _)| !files.left_out.contains(*name))
        .map(|(_, text)| text)
        .collect();
    texts
        .iter()
        .map(|text| Ok((listed.contains(text), home.on_disk(&text[..12])?)))
        .collect()
}

/// A whole run reads what the index doesn't have, and nothing it has.
fn read_once(home: &mut Home, day: u64, texts: &[String], told: &[String]) -> Result<()> {
    let before = there_and_stored(home, texts)?;
    let new = before.iter().filter(|text| **text == (true, false)).count() as u64;
    home.day(day)?;
    if home.readers_run > new {
        let read = home.readers_run;
        return Err(damage(format!(
            "{read} read, {new} were new on day {day}: {told:#?}"
        )));
    }
    Ok(())
}

fn play(seed: u64) -> Result<()> {
    let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut pick = |n: u64| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        random % n
    };
    let forgetting = |now| Forgetting {
        now,
        only: true,
        ..Forgetting::default()
    };
    let name = |n: u64| format!("{n}.txt");
    // Each with a word of its own and its own length.
    let mut texts: Vec<String> = Vec::new();
    let write = |texts: &mut Vec<String>| {
        let n = texts.len();
        texts.push(format!("sentinel{n:03}x {}", ".".repeat(n)));
        texts[n].clone()
    };
    let mut home = Home::new(&[])?;
    for n in 0..4 {
        home.files.put(&name(n), &write(&mut texts));
    }
    home.day(1)?;
    // In some a file nobody could read is out of reach all the time, as long as one of the texts.
    let away = seed.is_multiple_of(3);
    if away {
        listed_and_gone(&mut home, 1, &"o".repeat(texts[0].len() + pick(8) as usize))?;
    }
    let mut told = Vec::new();
    let mut day = 1;
    for _ in 0..12 {
        let (from, to) = (name(pick(6)), name(pick(6)));
        let was = home.files.text.get(&from).cloned();
        let step = pick(14);
        told.push(format!("day {day}, step {step} with {from} and {to}"));
        match (step, was) {
            (0..=2, _) => home.files.put(&from, &write(&mut texts)),
            (3, _) => home.files.delete(&from),
            (4..=6, Some(text)) if from != to => {
                home.files.delete(&from);
                home.files.put(&to, &text);
                let time = home.files.later.remove(&from).unwrap_or_default();
                home.files.later.insert(to, time);
            }
            // A copy has its own time, and sometimes a file is only saved again.
            (7, Some(text)) => {
                home.files.put(&to, &text);
                home.files
                    .later
                    .insert(to, i128::from(1 + pick(1000)) * 100_000);
            }
            (8, _) if !home.files.left_out.remove(&from) => {
                home.files.left_out.insert(from);
            }
            _ => {}
        }
        let asked = step >= 12;
        if step < 9 {
            continue;
        }
        let before = there_and_stored(&home, &texts)?;
        match step {
            9 => home.run(day, forgetting(false))?,
            10 | 11 => {
                day += pick(9);
                read_once(&mut home, day, &texts, &told)?;
            }
            _ => home.run(day, forgetting(true))?,
        }
        let done = asked && home.did.finished && home.did.unread == 0;
        let after = there_and_stored(&home, &texts)?;
        for (n, (before, after)) in before.iter().zip(&after).enumerate() {
            if *before == (true, true) && !after.1 {
                return Err(damage(format!(
                    "text {n} of a file was forgotten: {told:#?}"
                )));
            }
            if done && *after == (false, true) {
                return Err(damage(format!(
                    "nobody says that text {n} is left: {told:#?}"
                )));
            }
        }
        // What had to stay for now goes with the next runs, without waiting a week. They may
        // come much later: nothing of a file goes meanwhile.
        if asked {
            day += [0, 0, 6, 8, 20, 40][pick(6) as usize];
            read_once(&mut home, day, &texts, &told)?;
            // The one out of reach may be one of them for a week.
            day += if away { 7 } else { 0 };
            read_once(&mut home, day, &texts, &told)?;
            let later = there_and_stored(&home, &texts)?;
            if let Some(n) = later.iter().position(|(there, stored)| there != stored) {
                return Err(damage(format!(
                    "text {n} on day {day} {:?}: {told:#?}",
                    later[n]
                )));
            }
        }
    }
    Ok(())
}
