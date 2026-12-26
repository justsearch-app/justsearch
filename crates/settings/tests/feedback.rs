//! What a person sent, and hearing once that it is done.
#![allow(clippy::unwrap_used)]
use jsr_settings::feedback::{DRAFTS, Draft, NAME, done, draft, keep_draft, remember, seen};
use jsr_sys::{PlaceKind, Places, owned};
use std::{fs, path::PathBuf};

struct Home(PathBuf);
impl Home {
    fn new(name: &str) -> (Self, Places) {
        let own = format!("jsr-feedback-{name}-{}", std::process::id());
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
const ONE: &str = "00000000000000010000000000000000";
const TWO: &str = "00000000000000020000000000000000";

#[test]
fn what_is_done_is_told_until_it_was_seen() {
    let (_home, p) = Home::new("told");
    let texts = |numbers: &[&str]| -> Vec<String> {
        let found = done(&p, numbers).unwrap();
        found.into_iter().map(|s| s.text).collect()
    };
    assert!(texts(&[&ONE[..16]]).is_empty(), "nothing was ever sent");
    assert!(!p.data.exists(), "asking makes no folder");
    remember(&p, ONE, " It froze \n").unwrap();
    remember(&p, ONE, "It froze").unwrap();
    remember(&p, TWO, &"ä".repeat(5000)).unwrap();
    assert!(texts(&[]).is_empty());
    assert_eq!(texts(&[&ONE[..16], "ffffffffffffffff"]), ["It froze"]);
    let both = texts(&[&ONE[..16], &TWO[..16]]);
    assert_eq!(both.len(), 2);
    assert_eq!(both[0].chars().count(), 601, "the newest first, cut short");
    seen(&p, &[ONE.into()]).unwrap();
    assert!(texts(&[&ONE[..16]]).is_empty(), "said once");
    remember(&p, ONE, "It froze").unwrap();
    assert!(texts(&[&ONE[..16]]).is_empty(), "and not again");
}

#[test]
fn only_the_last_hundred_are_kept_and_a_strange_file_is_left_alone() {
    let (_home, p) = Home::new("many");
    let id = |n: usize| format!("{n:016x}{:016x}", 0);
    for n in 0..103 {
        remember(&p, &id(n), &n.to_string()).unwrap();
    }
    let all: Vec<_> = (0..103).map(|n| format!("{n:016x}")).collect();
    let all: Vec<_> = all.iter().map(String::as_str).collect();
    let kept = done(&p, &all).unwrap();
    assert_eq!((kept.len(), kept[99].text.as_str()), (100, "3"));
    for strange in ["{\"form\":2,\"sent\":[]}", "{", ""] {
        owned::replace(&p.data.join(NAME), strange.as_bytes()).unwrap();
        assert!(done(&p, &all).is_err());
        assert!(remember(&p, ONE, "x").is_err());
        assert!(seen(&p, &[id(5)]).is_err());
        assert_eq!(fs::read(p.data.join(NAME)).unwrap(), strange.as_bytes());
    }
    owned::check(&p.data, PlaceKind::Data).unwrap();
}

#[test]
fn unsent_words_come_back_and_two_windows_never_wipe_each_other_s() {
    let (_home, p) = Home::new("drafts");
    let of = |text: &str| Draft {
        text: text.into(),
        email: "a@b.example".into(),
        asked: vec!["roof".into()],
    };
    let none = Draft::default();
    assert_eq!(draft(&p).unwrap(), None);
    keep_draft(&p, None, &none).unwrap();
    assert!(!p.data.join(DRAFTS).exists(), "nothing written, no file");
    let (one, more) = (of("One"), of("One and more"));
    keep_draft(&p, None, &one).unwrap();
    keep_draft(&p, Some(&one), &more).unwrap();
    assert_eq!(draft(&p).unwrap(), Some(more.clone()));
    // Both windows began with the same words, and each writes on.
    let (here, there) = (of("One and more, here"), of("One and more, there"));
    keep_draft(&p, Some(&more), &here).unwrap();
    keep_draft(&p, Some(&more), &there).unwrap();
    assert_eq!(draft(&p).unwrap(), Some(there.clone()));
    // The second is sent: the first comes back at the next start.
    keep_draft(&p, Some(&there), &none).unwrap();
    assert_eq!(draft(&p).unwrap(), Some(here.clone()));
    keep_draft(&p, Some(&here), &none).unwrap();
    assert!(!p.data.join(DRAFTS).exists());
    // One of a later version is left as it is.
    let strange = b"{\"form\":2}";
    owned::replace(&p.data.join(DRAFTS), strange).unwrap();
    assert!(draft(&p).is_err() && keep_draft(&p, None, &one).is_err());
    assert_eq!(fs::read(p.data.join(DRAFTS)).unwrap(), strange);
}
