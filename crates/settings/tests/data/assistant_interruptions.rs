#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;
use std::{env, process::Command};
#[test]
fn a_killed_edit_keeps_a_whole_file_and_next_action_recovers_its_own_scratch() {
    const NAME: &str = "assistant_files::interruptions::a_killed_edit_keeps_a_whole_file_and_next_action_recovers_its_own_scratch";
    let points = [
        Phase::IntentStaged,
        Phase::ProposalStaged,
        Phase::BeforePublish,
        Phase::AfterPublish,
    ];
    if let Some(at) = env::var_os("JSR_UNIT_ASSISTANT_EXIT_AT") {
        let n: usize = at.to_str().unwrap().parse().unwrap();
        let root = PathBuf::from(env::var_os("JSR_UNIT_INVENTED_SETTINGS").unwrap());
        assert!(
            root.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("jsr-invented-abrupt-")
                && root.join("invented").is_file()
        );
        let p = root.join("config.json");
        let b = snapshot(&p).unwrap();
        let _ = update(
            &p,
            Client::Claude,
            b.as_deref(),
            "fully prepared candidate",
            |phase| {
                if phase == points[n] {
                    std::process::exit(19);
                }
            },
        );
        panic!("child did not reach phase");
    }
    let base = env::temp_dir();
    for existing in [false, true] {
        for (n, phase) in points.iter().enumerate() {
            let d = base.join(format!(
                "jsr-invented-abrupt-{}-{existing}-{n}",
                std::process::id()
            ));
            fs::create_dir(&d).unwrap();
            fs::write(d.join("invented"), "").unwrap();
            let p = d.join("config.json");
            if existing {
                fs::write(&p, "original settings").unwrap();
            }
            let status = Command::new(env::current_exe().unwrap())
                .args(["--exact", NAME])
                .env("JSR_UNIT_ASSISTANT_EXIT_AT", n.to_string())
                .env("JSR_UNIT_INVENTED_SETTINGS", &d)
                .output()
                .unwrap();
            assert_eq!(
                status.status.code(),
                Some(19),
                "{}",
                String::from_utf8_lossy(&status.stdout)
            );
            let expected = if *phase == Phase::AfterPublish {
                Some("fully prepared candidate")
            } else if existing {
                Some("original settings")
            } else {
                None
            };
            assert_eq!(snapshot(&p).unwrap().as_deref(), expected);
            recover_if_needed(&p, Client::Claude).unwrap();
            assert_eq!(snapshot(&p).unwrap().as_deref(), expected);
            let area = d.join(".justsearch-claude-connection");
            assert!(ART.iter().all(|n| !area.join(n).exists()));
            fs::remove_dir_all(d).unwrap();
        }
    }
}

/// Cut short between its owner's mark and itself, the private folder stands empty. It must not
/// keep a later connection or removal from working; anything in it must.
#[test]
fn an_empty_private_folder_is_nobodys_and_a_full_one_stays() {
    let d = env::temp_dir().join(format!("jsr-invented-empty-{}", std::process::id()));
    fs::create_dir(&d).unwrap();
    let p = d.join(".claude.json");
    let area = d.join(".justsearch-claude-connection");
    let id = "0123456789abcdef0123456789abcdef";
    let connect = |after| {
        let before = snapshot(&p).unwrap();
        let grant = Access::Grant(id);
        update_access(&p, Client::Claude, before.as_deref(), after, grant, |_| {})
    };
    fs::create_dir(&area).unwrap();
    recover_if_needed(&p, Client::Claude).unwrap();
    assert!(!area.exists());
    connect("one").unwrap();
    assert!(allowed(&p, Client::Claude, id));
    // An access that stands, a file kept for a recovery, and a stranger's.
    retire(&p, Client::Claude).unwrap();
    assert!(allowed(&p, Client::Claude, id));
    assert!(revoke_current(&p, Client::Claude).unwrap());
    for other in ["previous", "notes.txt"] {
        fs::write(area.join(other), "kept").unwrap();
        retire(&p, Client::Claude).unwrap();
        assert_eq!(fs::read(area.join(other)).unwrap(), b"kept");
        assert!(area.join("owner").is_file());
        fs::remove_file(area.join(other)).unwrap();
    }
    fs::write(area.join("next-access"), format!("{GRANT}cut")).unwrap();
    retire(&p, Client::Claude).unwrap();
    assert!(!area.exists());
    retire(&p, Client::Claude).unwrap();
    assert_eq!(snapshot(&p).unwrap().as_deref(), Some("one"));
    // Somebody else's folder of that name.
    fs::create_dir(&area).unwrap();
    fs::write(area.join("theirs"), "kept").unwrap();
    assert!(retire(&p, Client::Claude).is_err());
    assert_eq!(fs::read(area.join("theirs")).unwrap(), b"kept");
    fs::remove_dir_all(d).unwrap();
}

/// A program just being started still holds the lock of a finished edit for a moment: that is
/// waited for. An edit that really goes on is not waited for without end.
#[test]
fn a_lock_held_for_a_moment_is_waited_for_and_a_lasting_one_is_named() {
    let d = env::temp_dir().join(format!("jsr-invented-lock-{}", std::process::id()));
    fs::create_dir(&d).unwrap();
    let p = d.join(".claude.json");
    let grant = Access::Grant("0123456789abcdef0123456789abcdef");
    update_access(&p, Client::Claude, None, "one", grant, |_| {}).unwrap();
    let owner = d.join(".justsearch-claude-connection").join("owner");
    let held = || {
        let file = read_opts().open(&owner).unwrap();
        file.lock().unwrap();
        file
    };
    let moment = held();
    let waiter = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        drop(moment);
    });
    recover_if_needed(&p, Client::Claude).unwrap();
    waiter.join().unwrap();
    let lasting = held();
    let refused = recover_if_needed(&p, Client::Claude).unwrap_err();
    assert!(refused.to_string().contains("in progress"), "{refused}");
    let edit = update_access(&p, Client::Claude, Some("one"), "two", grant, |_| {});
    let refused = edit.unwrap_err();
    assert!(refused.to_string().contains("in progress"), "{refused}");
    assert_eq!(snapshot(&p).unwrap().as_deref(), Some("one"));
    drop(lasting);
    fs::remove_dir_all(d).unwrap();
}
