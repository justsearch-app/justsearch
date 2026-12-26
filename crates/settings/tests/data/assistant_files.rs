#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
static ID: AtomicUsize = AtomicUsize::new(1);
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "jsr-ordinary-settings-race-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn newer_settings_survive_the_snapshot_gap_and_atomic_exchange_gap() {
    for phase in [
        Phase::BeforeCheck,
        Phase::BeforePublish,
        Phase::AfterPublish,
    ] {
        let d = Scratch::new();
        let p = d.0.join("fixture.json");
        fs::write(&p, "before").unwrap();
        let e = update(&p, Client::Claude, Some("before"), "ours", |at| {
            if at == phase {
                fs::write(&p, "other editor").unwrap();
            }
        })
        .unwrap_err();
        assert!(e.to_string().contains("changed"));
        assert_eq!(fs::read_to_string(&p).unwrap(), "other editor");
    }
}
#[test]
fn creation_never_overwrites_a_file_that_appears_during_save() {
    let d = Scratch::new();
    let p = d.0.join("fixture.json");
    let e = update(&p, Client::Claude, None, "ours", |phase| {
        if phase == Phase::BeforePublish {
            fs::write(&p, "appeared").unwrap();
        }
    })
    .unwrap_err();
    assert!(e.to_string().contains("created"));
    assert_eq!(fs::read_to_string(&p).unwrap(), "appeared");
}
#[test]
fn two_distinct_external_versions_survive_without_a_guess() {
    let d = Scratch::new();
    let p = d.0.join("fixture.json");
    fs::write(&p, "before").unwrap();
    let e = update(&p, Client::Codex, Some("before"), "ours", |at| {
        if at == Phase::BeforePublish {
            fs::write(&p, "first outside change").unwrap();
        }
        if at == Phase::AfterPublish {
            fs::write(&p, "second outside change").unwrap();
        }
    })
    .unwrap_err();
    assert!(e.to_string().contains("Recovery files"));
    assert_eq!(fs::read_to_string(&p).unwrap(), "second outside change");
    assert!(
        fs::read_dir(d.0.join(".justsearch-codex-connection"))
            .unwrap()
            .filter_map(|v| v.ok())
            .any(|f| fs::read_to_string(f.path()).ok().as_deref() == Some("first outside change"))
    );
}
