use super::*;

#[test]
fn empty_or_missing_needs_the_same_real_path_and_two_known_equal_identities() {
    let path = Path::new("chosen");
    let other_path = Path::new("somewhere else");
    for found in [Found::Entries, Found::EmptyOrMissing, Found::Unreadable] {
        for real in [path, other_path] {
            for before in [
                None,
                Some("unknown"),
                Some("linux ext4 /dev/a -"),
                Some("linux ext4 /dev/b -"),
            ] {
                for after in ["unknown", "linux ext4 /dev/a -", "linux ext4 /dev/b -"] {
                    let old = before.map(|id| Location {
                        real: path.to_owned(),
                        identity: id.into(),
                    });
                    let expect = if found == Found::Entries {
                        Look::Present
                    } else if found == Found::EmptyOrMissing
                        && real == path
                        && before == Some(after)
                        && after != "unknown"
                    {
                        Look::Gone
                    } else {
                        Look::Unseen
                    };
                    assert_eq!(
                        decide(found, old.as_ref(), real, after),
                        expect,
                        "{found:?} {real:?} {before:?} {after}"
                    );
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn mount_table_uses_the_longest_unescaped_mount_point_and_last_overmount() {
    let table = linux::Mounts::read(
        br"1 0 8:1 / / rw - ext4 /dev/root rw
2 1 0:80 / /seven\040trees rw - tmpfs tmpfs rw
3 2 0:81 / /seven\040trees/with\134slash rw - tmpfs before rw
4 2 8:5 / /seven\040trees/with\134slash rw - ext4 /dev/stick rw
5 1 0:84 / /remote rw - nfs4 nas:/home rw
",
    );
    let uuids = BTreeMap::from([(PathBuf::from("/dev/stick"), "ABCD".into())]);
    for (path, expected) in [
        (
            r"/seven trees/with\slash/notes",
            "linux ext4 /dev/stick ABCD",
        ),
        ("/seven trees/notes", "linux tmpfs tmpfs -"),
        ("/seven trees-other/notes", "linux ext4 /dev/root -"),
        ("/remote/notes", "linux nfs4 nas:/home -"),
    ] {
        assert_eq!(
            table.identity(Path::new(path), &uuids).as_deref(),
            Some(expected)
        );
    }
    assert_eq!(
        linux::Mounts::read(b"malformed").identity(Path::new("/"), &uuids),
        None
    );
}

#[test]
fn vol_uses_the_last_serial_without_reading_the_language() {
    assert_eq!(
        serial(b"Volume in drive C is 1234-ABCD\r\n Volume Serial Number is DA25-CE75\r\n")
            .as_deref(),
        Some("windows DA25-CE75")
    );
    assert_eq!(
        serial(b"Datentrager in Laufwerk C: ist DATA\r\n Volumeseriennummer: ab12-cd34\r\n")
            .as_deref(),
        Some("windows AB12-CD34")
    );
    assert_eq!(serial(b"Device not ready\r\nSerial: 1234-235Z"), None);
}
