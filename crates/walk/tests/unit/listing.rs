// Inject ReadDir's rare mid-list error without depending on permissions or a race.
#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[test]
fn w1_partial_listing_is_not_an_empty_or_complete_directory() {
    partial_listing();
}
#[allow(clippy::unwrap_used)]
fn partial_listing() {
    use super::*;
    let root = std::env::temp_dir().join(format!("jsr-walk-partial-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let mut walk = Walk::new(&root, OsStr::new("marker"), b"ours", Bounds::default()).unwrap();
    let input = vec![
        Ok(OsString::from("before")),
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "planted listing error",
        )),
        Ok(OsString::from("after")),
    ];
    let mut frame = walk.load_entries(Vec::new(), input.into_iter());
    assert!(
        matches!(frame.notices.pop_front(), Some(Event::Incomplete { parts, reason }) if parts.is_empty() && reason.kind() == io::ErrorKind::PermissionDenied)
    );
    assert_eq!(frame.entries, [OsString::from("before")]);
    fs::remove_dir(root).unwrap();
}

#[test]
#[allow(clippy::unwrap_used)]
fn offline_listing_entries_are_returned_without_entering_recall_directories() {
    use super::*;
    let root = std::env::temp_dir().join(format!("jsr-walk-offline-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let cases = [
        ("a-offline", 0x1000),
        ("b-open", 0x40000),
        ("c-data", 0x400000),
    ];
    for (name, _) in cases {
        fs::write(root.join(name), b"text").unwrap();
    }
    for (name, _) in cases {
        fs::create_dir(root.join(format!("dir-{name}"))).unwrap();
        fs::write(root.join(format!("dir-{name}/inside")), b"text").unwrap();
    }
    let mut walk = Walk::new(&root, OsStr::new("marker"), b"ours", Bounds::default()).unwrap();
    for entry in &mut walk.stack[0].entries {
        for (name, bits) in cases {
            if entry.name == name || entry.name.as_os_str() == OsStr::new(&format!("dir-{name}")) {
                entry.attributes = Some(bits);
            }
        }
    }
    let events: Vec<_> = walk.collect();
    fs::remove_dir_all(&root).unwrap();
    for (name, _) in cases {
        assert!(events.iter().any(|e| matches!(e, Event::Offline { parts, size: 4, .. } if parts == &[OsString::from(name)])), "{events:?}");
    }
    assert!(events.iter().any(
        |e| matches!(e, Event::Incomplete { parts, .. } if parts == &[OsString::from("dir-b-open")])
    ));
    assert!(
        !events
            .iter()
            .any(|e| e.parts().first().is_some_and(|p| p == "dir-b-open") && e.parts().len() > 1)
    );
    for name in ["dir-a-offline", "dir-c-data"] {
        assert!(events.iter().any(|e| matches!(e, Event::File { parts, size: 4, .. } if parts == &[OsString::from(name), "inside".into()])));
    }
}
