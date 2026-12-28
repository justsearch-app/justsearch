use super::*;
use jsr_settings::Edit;

struct Scratch(Places);

impl Scratch {
    fn new(case: &str) -> io::Result<Self> {
        let root = std::env::temp_dir().join(format!("jsr-models-{case}-{}", std::process::id()));
        fs::create_dir(&root)?;
        let data = root.join("data");
        Ok(Self(Places {
            settings: root.join("settings"),
            models: data.join("models"),
            data,
            run: root.join("run"),
        }))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Some(root) = self.0.data.parent() {
            let _ = fs::remove_dir_all(root);
        }
    }
}

const FIRST: &[u8] = b"first checked model";
const SECOND: &[u8] = b"second checked model";

fn sample() -> Entry {
    let input = |name: &str, data: &[u8]| InputFile {
        name: name.into(),
        size: data.len() as u64,
        sha256: format!("{:x}", Sha256::digest(data)),
        url: format!("https://example.test/1234/{name}"),
    };
    let mut entry = Entry {
        name: "stand-in".into(),
        purpose: "test recognition".into(),
        licence: "MIT".into(),
        hosts: vec!["example.test".into()],
        files: vec![input("nested/model", FIRST), input("words", SECOND)],
        total_size: (FIRST.len() + SECOND.len()) as u64,
        digest: String::new(),
    };
    entry.digest = entry.digest();
    entry
}

fn supply(places: &Places, entry: &Entry) -> io::Result<()> {
    let missing = check(places, entry, |_| Err("unexpected probe".into()));
    assert_eq!(missing.exit_code, 1);
    let why = missing.status.why.unwrap_or_default();
    for ((_, path), bytes) in entry.files(&places.models).zip([FIRST, SECOND]) {
        assert!(why.contains(&shown(&path)), "missing {path:?} in {why:?}");
        assert!(path.parent().is_some_and(Path::is_dir));
        fs::write(path, bytes)?;
    }
    assert_eq!(jsr_sys::place_marker(&places.data)?, Some(PlaceKind::Data));
    assert_eq!(
        jsr_sys::place_marker(&places.models)?,
        Some(PlaceKind::Models)
    );
    Ok(())
}

#[test]
fn a_consumer_must_answer_before_the_entry_is_usable() -> io::Result<()> {
    let dirs = Scratch::new("probe")?;
    let entry = sample();
    supply(&dirs.0, &entry)?;
    let result = check(&dirs.0, &entry, |folder| {
        assert_eq!(Observation::new(&dirs.0).status(&entry).0.state, "checking");
        assert_eq!(folder, entry.folder(&dirs.0.models));
        Err("consumer did not answer".into())
    });
    assert_eq!(result.exit_code, 14);
    let (observed, bytes) = Observation::new(&dirs.0).status(&entry);
    assert_eq!(observed.state, "failed");
    assert_eq!(observed.why, result.status.why);
    assert_eq!(bytes, None);
    assert_eq!(check(&dirs.0, &entry, |_| Ok(())).exit_code, 0);
    assert_eq!(Observation::new(&dirs.0).status(&entry).0.state, "usable");
    Ok(())
}

#[test]
fn the_checked_sizes_and_times_must_still_match() -> io::Result<()> {
    let dirs = Scratch::new("replaced")?;
    let entry = sample();
    supply(&dirs.0, &entry)?;
    assert_eq!(check(&dirs.0, &entry, |_| Ok(())).exit_code, 0);
    let first = entry.folder(&dirs.0.models).join("nested/model");
    let replacement = first.with_file_name("replacement");
    fs::write(&replacement, b"much shorter")?;
    fs::rename(&replacement, &first)?;
    let (observed, _) = Observation::new(&dirs.0).status(&entry);
    assert_eq!(observed.state, "not checked");
    assert!(observed.why.unwrap_or_default().contains(&shown(&first)));
    fs::write(&first, FIRST)?;
    assert_eq!(check(&dirs.0, &entry, |_| Ok(())).exit_code, 0);
    let file = File::options().write(true).open(first)?;
    file.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(946_684_800))?;
    assert_eq!(
        Observation::new(&dirs.0).status(&entry).0.state,
        "not checked"
    );
    Ok(())
}

#[test]
fn wrong_files_are_named_and_left_where_the_person_put_them() -> io::Result<()> {
    let dirs = Scratch::new("wrong")?;
    let entry = sample();
    supply(&dirs.0, &entry)?;
    let first = entry.folder(&dirs.0.models).join("nested/model");
    let second = entry.folder(&dirs.0.models).join("words");
    let mut wrong = FIRST.to_vec();
    wrong[0] ^= 1;
    fs::write(&first, &wrong)?;
    fs::write(second, b"wrong size")?;
    let result = check(&dirs.0, &entry, |_| Err("unexpected probe".into()));
    assert_eq!(result.exit_code, 13);
    let why = result.status.why.as_deref().unwrap_or_default();
    assert!(why.contains(&shown(&first)) && why.contains("SHA-256"));
    assert_eq!(fs::read(first)?, wrong);
    assert_eq!(
        Observation::new(&dirs.0).status(&entry).0.why,
        result.status.why
    );
    Ok(())
}

fn link_folder(target: &Path, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link)?;
    #[cfg(windows)]
    assert!(
        std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()?
            .status
            .success()
    );
    Ok(())
}

#[test]
fn an_entry_folder_cannot_lead_outside_the_models_place() -> io::Result<()> {
    let dirs = Scratch::new("linked")?;
    let entry = sample();
    ensure_place(&dirs.0)?;
    let outside = dirs.0.data.join("outside");
    fs::create_dir_all(outside.join("nested"))?;
    fs::write(outside.join("nested/model"), FIRST)?;
    fs::write(outside.join("words"), SECOND)?;
    let folder = entry.folder(&dirs.0.models);
    link_folder(&outside, &folder)?;
    let result = check(&dirs.0, &entry, |_| Ok(()));
    assert_eq!(result.exit_code, 1);
    assert!(
        result
            .status
            .why
            .unwrap_or_default()
            .contains(&shown(&folder))
    );
    assert_eq!(fs::read(outside.join("words"))?, SECOND);
    Ok(())
}

#[test]
#[cfg(target_os = "linux")]
fn a_models_place_replaced_during_the_probe_cannot_publish_usable() -> io::Result<()> {
    let dirs = Scratch::new("place-replaced")?;
    let entry = sample();
    supply(&dirs.0, &entry)?;
    let moved = dirs.0.data.join("moved");
    let result = check(&dirs.0, &entry, |_| {
        fs::rename(&dirs.0.models, &moved).map_err(|e| e.to_string())?;
        link_folder(&moved, &dirs.0.models).map_err(|e| e.to_string())
    });
    assert_eq!(result.exit_code, 1, "{result:?}");
    let note = read_json::<Note>(&entry.note(&moved))?;
    assert!(matches!(note.map(|n| n.result), Some(Phase::Checking)));
    Ok(())
}

#[test]
fn notes_are_scoped_to_the_current_pins_and_active_lock() -> io::Result<()> {
    let dirs = Scratch::new("notes")?;
    let places = &dirs.0;
    let entry = sample();
    assert_eq!(Observation::new(places).status(&entry).0.state, "not asked");
    ensure_place(places)?;
    let consent = |form, digest: &str| {
        fs::write(
            places.models.join("agreed.json"),
            serde_json::json!({"form": form, "agreed": {&entry.name: digest}}).to_string(),
        )
    };
    consent(1, "old digest")?;
    assert_eq!(Observation::new(places).status(&entry).0.state, "not asked");
    consent(2, &entry.digest)?;
    assert_eq!(Observation::new(places).status(&entry).0.state, "not asked");
    consent(1, &entry.digest)?;
    assert_eq!(Observation::new(places).status(&entry).0.state, "agreed");
    let folder = entry.folder(&places.models);
    fs::create_dir_all(folder.join("nested"))?;
    fs::write(folder.join("words"), SECOND)?;
    fs::write(folder.join("nested/model.part"), &FIRST[..5])?;
    let held = entry.take_lock(&places.models)?;
    // A concurrent fork can keep a descriptor alive until exec.
    #[cfg(unix)]
    let _inherited = held.0.try_clone()?;
    write_note(&places.models, &entry, Phase::Fetching)?;
    let (status, bytes) = Observation::new(places).status(&entry);
    assert_eq!(status.state, "fetching");
    assert_eq!(bytes, Some(SECOND.len() as u64 + 5));
    drop(held);
    let (status, bytes) = Observation::new(places).status(&entry);
    assert_eq!(status.state, "failed");
    assert_eq!(status.why.as_deref(), Some("interrupted"));
    assert_eq!(bytes, None);
    fs::write(entry.note(&places.models), b"not json")?;
    assert_eq!(Observation::new(places).status(&entry).0.state, "failed");
    Ok(())
}

#[test]
fn the_digest_depends_on_file_and_source_fields() {
    let mut entry = sample();
    let original = entry.digest();
    entry.purpose.clear();
    entry.licence.clear();
    assert_eq!(entry.digest(), original);
    entry.hosts.swap_remove(0);
    assert_ne!(entry.digest(), original);
    let mut entry = sample();
    entry.files.swap(0, 1);
    assert_ne!(entry.digest(), original);
}

#[test]
fn the_system_reader_comes_before_the_programs_own() -> io::Result<()> {
    let scratch = Scratch::new("system-reader")?;
    let mine = Mine {
        programs: scratch.0.data.clone(),
        places: scratch.0.clone(),
    };
    for (system, route) in [
        (true, jsr_scans::Route::Cheap),
        (false, jsr_scans::Route::Heavy),
    ] {
        let mut options = jsr_engine::Options::default();
        mine.reader_from(system, &mut options);
        assert_eq!(options.route, route);
        assert!(options.models.is_none() && options.runner.is_none());
    }
    Ok(())
}

#[test]
fn photographed_pages_are_for_the_own_reader_beside_the_systems() {
    let own = || jsr_engine::SecondReader {
        models: "models".into(),
        runtime: "runtime".into(),
        runner: "runner".into(),
    };
    let handed = |system, own| {
        let mut options = jsr_engine::Options::default();
        hand_reader(system, own, &mut options);
        (
            options.route,
            options.models.is_some(),
            options.second.is_some(),
        )
    };
    use jsr_scans::Route::{Cheap, Heavy};
    assert_eq!(handed(true, Some(own())), (Cheap, false, true));
    assert_eq!(handed(true, None), (Cheap, false, false));
    assert_eq!(handed(false, Some(own())), (Heavy, true, false));
    assert_eq!(handed(false, None), (Heavy, false, false));
}

#[test]
fn missing_windows_runtime_files_are_named_before_a_download() -> io::Result<()> {
    let scratch = Scratch::new("msvc")?;
    let root = scratch.0.data.with_file_name("msvc");
    let (programs, system) = (root.join("programs"), root.join("system"));
    fs::create_dir_all(&programs)?;
    fs::create_dir_all(&system)?;
    let all = [
        "msvcp140.dll",
        "msvcp140_1.dll",
        "vcruntime140.dll",
        "vcruntime140_1.dll",
    ];
    assert_eq!(absent_msvc(&programs, &system), all);
    for (i, name) in all.iter().enumerate() {
        let place = if i % 2 == 0 { &programs } else { &system };
        fs::write(place.join(name), b"present")?;
        assert_eq!(absent_msvc(&programs, &system), all[i + 1..]);
    }
    Ok(())
}

#[test]
fn the_picture_model_offered_is_the_one_the_program_is_started_with() -> Result<(), String> {
    let entry = Entry::named(LOOK_ENTRY)?;
    let offered: Vec<_> = entry
        .files
        .iter()
        .map(|file| (file.name.as_str(), file.size, file.sha256.as_str()))
        .collect();
    let started = jsr_look::FILES.map(|file| (file.path, file.size, file.sha256));
    assert_eq!(offered, started);
    let whole: u64 = entry.files.iter().map(|file| file.size).sum();
    assert_eq!(entry.total_size, whole);
    Ok(())
}

#[test]
fn the_picture_model_is_used_only_once_it_was_checked() -> Result<(), Box<dyn std::error::Error>> {
    let dirs = Scratch::new("looks")?;
    let mine = Mine {
        programs: "/nowhere".into(),
        places: Places::clone(&dirs.0),
    };
    let entry = Entry::named(LOOK_ENTRY)?;
    assert_eq!(
        check(&dirs.0, entry, |_| Err("unexpected probe".into())).exit_code,
        1
    );
    let mut stamps = Vec::new();
    for (file, path) in entry.files(&dirs.0.models) {
        let made = File::create(path)?;
        made.set_len(file.size)?;
        let at = made.metadata()?.modified()?.duration_since(UNIX_EPOCH)?;
        stamps.push(serde_json::json!({
            "size": file.size, "modified": [at.as_secs(), at.subsec_nanos()],
        }));
    }
    assert!(mine.look_options().is_none(), "there and not checked");
    let note = serde_json::json!({
        "form": 1, "digest": entry.digest, "result": {"state": "usable", "files": stamps},
    });
    fs::write(
        dirs.0.models.join(format!("{LOOK_ENTRY}.json")),
        note.to_string(),
    )?;
    let options = mine.look_options().ok_or("checked and not used")?;
    assert_eq!(options.model, entry.folder(&dirs.0.models));
    for (pictures, used) in [(Switch::Off, false), (Switch::On, true)] {
        let change = Settings::read(mine.places())?.change;
        jsr_settings::edit(mine.places(), change, Edit::Pictures(pictures))?;
        assert_eq!(mine.look_options().is_some(), used, "{pictures:?}");
    }
    Ok(())
}

#[test]
fn the_speech_model_offered_is_the_one_the_program_is_started_with() -> Result<(), String> {
    let entry = Entry::named(LISTEN_ENTRY)?;
    let offered: Vec<_> = entry
        .files
        .iter()
        .map(|file| (file.name.as_str(), file.size, file.sha256.as_str()))
        .collect();
    let started = jsr_listen::FILES.map(|file| (file.path, file.size, file.sha256));
    assert_eq!(offered, started);
    let whole: u64 = entry.files.iter().map(|file| file.size).sum();
    assert_eq!(entry.total_size, whole);
    Ok(())
}

#[test]
fn the_speech_model_is_used_only_once_it_was_checked() -> Result<(), Box<dyn std::error::Error>> {
    let dirs = Scratch::new("listens")?;
    let mine = Mine {
        programs: "/nowhere".into(),
        places: Places::clone(&dirs.0),
    };
    let entry = Entry::named(LISTEN_ENTRY)?;
    assert_eq!(
        check(&dirs.0, entry, |_| Err("unexpected probe".into())).exit_code,
        1
    );
    let mut stamps = Vec::new();
    for (file, path) in entry.files(&dirs.0.models) {
        let made = File::create(path)?;
        made.set_len(file.size)?;
        let at = made.metadata()?.modified()?.duration_since(UNIX_EPOCH)?;
        stamps.push(serde_json::json!({
            "size": file.size, "modified": [at.as_secs(), at.subsec_nanos()],
        }));
    }
    assert!(mine.listen_options().is_none(), "there and not checked");
    let note = serde_json::json!({
        "form": 1, "digest": entry.digest, "result": {"state": "usable", "files": stamps},
    });
    fs::write(
        dirs.0.models.join(format!("{LISTEN_ENTRY}.json")),
        note.to_string(),
    )?;
    let options = mine.listen_options().ok_or("checked and not used")?;
    assert_eq!(options.model, entry.folder(&dirs.0.models));
    for (recordings, used) in [(Switch::Off, false), (Switch::On, true)] {
        let change = Settings::read(mine.places())?.change;
        jsr_settings::edit(mine.places(), change, Edit::Recordings(recordings))?;
        assert_eq!(mine.listen_options().is_some(), used, "{recordings:?}");
    }
    Ok(())
}

/// Of about 120 downloads nearly all have no note, and each look at how things stand asked for
/// several files of every one. What isn't in the folder isn't asked for; what is said stays.
#[test]
fn notes_that_are_not_there_are_not_asked_for() -> io::Result<()> {
    let scratch = Scratch::new("absent-notes")?;
    let (places, entry) = (&scratch.0, sample());
    let said = |quick: bool| {
        let mut view = Observation::new(places);
        if !quick {
            view.there = None;
        }
        let (status, bytes) = view.status(&entry);
        (serde_json::json!(status).to_string(), bytes)
    };
    let view = Observation::new(places);
    assert!(!view.may_hold(&entry.note(&places.models)), "no folder yet");
    assert_eq!(said(true), said(false));
    ensure_place(places)?;
    assert_eq!(said(true), said(false));
    fs::write(places.models.join("other.json"), "{}")?;
    let view = Observation::new(places);
    assert!(!view.may_hold(&entry.note(&places.models)));
    assert!(view.may_hold(&places.models.join("other.json")));
    let notes = [entry.note(&places.models), entry.fetch_note(&places.models)];
    for note in &notes {
        for text in ["{", r#"{"form":99}"#, r#"{"form":1,"digest":"old"}"#] {
            fs::write(note, text)?;
            assert!(Observation::new(places).may_hold(note));
            assert_eq!(said(true), said(false), "{} {text}", note.display());
        }
        fs::remove_file(note)?;
    }
    write_note(&places.models, &entry, Phase::Failed { why: "no".into() })?;
    assert_eq!(said(true), said(false));
    assert!(said(true).0.contains("failed"), "{:?}", said(true));
    Ok(())
}
