//! The answer to "Keep JustSearch up to date?", how often may be looked, and how an update ended.
#![allow(clippy::unwrap_used)]
use jsr_settings::updates::{
    Ended, LOCK, NAME, News, answer, asks, ended, heard, hide, look_soon, may_look, may_try,
    pressed, read, told,
};
use jsr_sys::Places;
use std::{fs, path::PathBuf, sync::mpsc, thread, time::Duration};

struct Home(PathBuf);
impl Home {
    fn new(name: &str) -> (Self, Places) {
        let own = format!("jsr-updates-{name}-{}", std::process::id());
        let root = std::env::temp_dir().join(own);
        fs::create_dir(&root).unwrap();
        let p = |n: &str| root.join(n);
        let places = Places {
            settings: p("settings"),
            data: p("data"),
            models: p("data/models"),
            run: p("run"),
        };
        (Self(root), places)
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const DAY: u64 = 86_400;
const NOW: u64 = 20_000 * DAY;

fn news(version: &str) -> News {
    News {
        version: version.into(),
        changes: [("en".to_owned(), "Finds more.".to_owned())].into(),
        again_before: None,
    }
}

#[test]
fn nothing_is_looked_for_without_a_yes_that_can_be_read() {
    let (_home, p) = Home::new("unasked");
    assert!(!may_look(&p, NOW).unwrap());
    assert!(!p.settings.exists(), "asking makes no folder");
    answer(&p, false).unwrap();
    assert!(!may_look(&p, NOW).unwrap(), "after a No");
    let strange = [
        "",
        "{",
        r#"{"form":2,"on":true}"#,
        r#"{"on":true}"#,
        r#"{"form":1,"on":"yes"}"#,
    ];
    for record in strange {
        fs::write(p.settings.join(NAME), record).unwrap();
        assert!(!may_look(&p, NOW).unwrap(), "{record}");
        assert_eq!(read(&p).unwrap().on, None, "asked once more: {record}");
        answer(&p, false).unwrap();
        assert_eq!(read(&p).unwrap().on, Some(false), "and answered");
    }
}

#[test]
fn a_week_passes_between_two_looks_whatever_comes_of_them() {
    let (_home, p) = Home::new("week");
    answer(&p, true).unwrap();
    assert!(may_look(&p, NOW).unwrap());
    assert!(!read(&p).unwrap().answered, "written down before it begins");
    for later in [0, 60, DAY, 7 * DAY - 1] {
        assert!(!may_look(&p, NOW + later).unwrap(), "{later}");
    }
    answer(&p, false).unwrap();
    answer(&p, true).unwrap();
    assert!(may_look(&p, NOW).unwrap(), "a Yes after a No looks at once");
    answer(&p, true).unwrap();
    assert!(!may_look(&p, NOW + DAY).unwrap(), "said twice it is one");
    assert!(may_look(&p, NOW + 7 * DAY).unwrap());
    pressed(&p, NOW + 9 * DAY).unwrap();
    assert!(!may_look(&p, NOW + 15 * DAY).unwrap(), "a press counts too");
    assert!(may_look(&p, NOW + 16 * DAY).unwrap());
    let set_back = NOW + 16 * DAY - 3600;
    assert!(!may_look(&p, set_back).unwrap(), "a clock an hour back");
    assert!(may_look(&p, NOW).unwrap(), "one that was weeks ahead");
    assert!(!may_look(&p, NOW + 60).unwrap());
}

#[test]
fn what_was_heard_is_kept_for_a_yes_only_and_gone_with_a_no() {
    let (_home, p) = Home::new("heard");
    heard(&p, &news("9.0.0")).unwrap();
    assert!(!p.settings.exists(), "nothing comes back after a deletion");
    answer(&p, true).unwrap();
    heard(&p, &news("9.0.0")).unwrap();
    hide(&p, "8.0.0").unwrap();
    assert_eq!(read(&p).unwrap().hidden, None, "another one than is shown");
    hide(&p, "9.0.0").unwrap();
    let kept = read(&p).unwrap();
    assert_eq!(kept.news, Some(news("9.0.0")));
    assert_eq!(kept.hidden.as_deref(), Some("9.0.0"));
    assert!(kept.answered);
    answer(&p, false).unwrap();
    pressed(&p, NOW).unwrap();
    heard(&p, &news("9.0.0")).unwrap();
    let kept = read(&p).unwrap();
    assert_eq!((kept.on, kept.news), (Some(false), None));
}

#[test]
fn of_many_windows_at_once_one_looks() {
    let (_home, p) = Home::new("many");
    answer(&p, true).unwrap();
    let looked = std::thread::scope(|s| {
        let all: Vec<_> = (0..8)
            .map(|_| s.spawn(|| may_look(&p, NOW).unwrap()))
            .collect();
        all.into_iter()
            .map(|t| t.join().unwrap())
            .filter(|&l| l)
            .count()
    });
    assert_eq!(looked, 1);
}

#[test]
fn closing_asks_for_the_password_once_for_each_version() {
    let (_home, p) = Home::new("password");
    answer(&p, true).unwrap();
    for _ in 0..2 {
        assert!(may_try(&p, "0.9.2").unwrap(), "nobody was asked yet");
    }
    assert!(asks(&p, "0.9.2").unwrap());
    assert!(
        !asks(&p, "0.9.2").unwrap(),
        "a second window closed meanwhile"
    );
    assert!(!may_try(&p, "0.9.2").unwrap());
    assert!(may_try(&p, "0.9.3").unwrap());
}

#[test]
fn how_an_update_ended_is_kept_until_it_is_said() {
    let (_home, p) = Home::new("ended");
    ended(&p, Ended::Failed).unwrap();
    look_soon(&p).unwrap();
    assert!(!p.settings.exists(), "nothing comes back after a deletion");
    answer(&p, true).unwrap();
    heard(&p, &news("0.9.2")).unwrap();
    ended(&p, Ended::NoPassword).unwrap();
    assert_eq!(read(&p).unwrap().ended, Some(Ended::NoPassword));
    told(&p).unwrap();
    let now = read(&p).unwrap();
    assert_eq!((now.ended, now.on), (None, Some(true)));
    assert!(now.news.is_some(), "the version is still there to be had");
    // One that failed is tried again only when they ask for it, not at every close.
    ended(&p, Ended::Failed).unwrap();
    assert_eq!(read(&p).unwrap().asked.as_deref(), Some("0.9.2"));
    assert!(!may_try(&p, "0.9.2").unwrap());
    ended(&p, Ended::Done).unwrap();
    assert!(
        read(&p).unwrap().news.is_none(),
        "and gone once it is in place"
    );
    // Whoever puts the older one back by hand gets the newer one only when they ask for it.
    let put_in = "0.9.3";
    heard(&p, &news(put_in)).unwrap();
    ended(&p, Ended::Done).unwrap();
    assert_eq!(read(&p).unwrap().asked.as_deref(), Some(put_in));
}

#[test]
fn a_held_record_is_waited_for_only_briefly() {
    let (_home, p) = Home::new("held");
    answer(&p, true).unwrap();
    let lock = fs::OpenOptions::new()
        .write(true)
        .open(p.settings.join(LOCK))
        .unwrap();
    lock.lock().unwrap();
    let (tell, told) = mpsc::channel();
    let places = p.clone();
    thread::spawn(move || {
        let looked = may_look(&places, NOW).is_err();
        tell.send(looked && answer(&places, false).is_err())
    });
    let refused = told.recv_timeout(Duration::from_secs(20));
    assert_eq!(refused, Ok(true), "refused, not waited for");
    drop(lock);
    assert_eq!(read(&p).unwrap().looked, None);
    assert!(may_look(&p, NOW).unwrap(), "looked for later");
}
