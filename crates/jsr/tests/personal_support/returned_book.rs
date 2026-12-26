// A real personal index and commands, synthetic text, and a deliberately incomplete local model.
#[test]
fn a_reader_can_find_the_same_cited_beginning_at_its_new_path_without_embedding_it_again() {
    let home = Home::new();
    let folder = home.folder("books");
    let old = "notes.txt";
    let new = "renamed.txt";
    let book = (0..145)
        .map(|p| {
            let prefix = if p < 64 {
                "section"
            } else {
                "fixturefuturegroup"
            };
            format!("{prefix}{p:03} ").repeat(200)
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(folder.join(old), &book).unwrap();
    choose(&home, &folder);
    let models = Models::new(&home);
    fs::write(models.path.join("hold-later-groups"), b"").unwrap();
    models.run(&[]);
    let row = |name| {
        lines(&home.ok(&["list", "mine"]))
            .into_iter()
            .find(|r| r["path"] == name)
            .expect("lost book in actual listing")
    };
    let saved = row(old);
    assert_eq!(saved["meaning"]["partial"], true, "{saved}");
    assert_eq!(saved["meaning"]["passages"], 64, "{saved}");
    let search = || {
        let args = ["search", "mine", "fixture query", "--meaning", "--json"];
        let hits = personal_support::success(
            home.model_command(&models.path, &args).output().unwrap(),
            &args,
        );
        lines(&hits)
            .into_iter()
            .filter(|r| r.get("path").is_some())
            .collect::<Vec<_>>()
    };
    let before = search();
    assert_eq!(before.len(), 1, "{before:?}");
    assert_eq!(before[0]["path"], old);
    assert_eq!(before[0]["found_by"], "meaning");
    fs::rename(folder.join(old), folder.join(new)).unwrap();
    let model_log = fs::read(models.path.join("vectors.log")).unwrap();
    for _ in 0..2 {
        models.run(&["--light"]);
        let at_new = row(new);
        assert_eq!(
            at_new["meaning"], saved["meaning"],
            "a normal light run must return the real beginning under its new path"
        );
        assert_eq!(at_new["record"], saved["record"]);
        assert_eq!(
            fs::read(models.path.join("vectors.log")).unwrap(),
            model_log
        );
    }
    let after = search();
    assert_eq!(after.len(), 1, "{after:?}");
    let mut expected = before[0].clone();
    expected["path"] = Value::from(new);
    // The path entered a newer index commit; its content version and citation did not change.
    assert!(after[0]["commit"].as_u64().unwrap() > expected["commit"].as_u64().unwrap());
    expected["commit"] = after[0]["commit"].clone();
    assert_eq!(
        after[0], expected,
        "apart from the live path and its publication, every result field must match"
    );
    assert_eq!(home.ok(&["text", "mine", new]).trim_end_matches('\n'), book);
    home.ok(&["check", "mine"]);
    // Correctness after the current place is edited: no borrowed old hit or citation.
    fs::write(folder.join(new), "completely unrelated replacement\n").unwrap();
    models.run(&["--light"]);
    let changed = row(new);
    assert_ne!(changed["record"], saved["record"]);
    assert!(changed["meaning"].is_null(), "{changed}");
    assert!(search().is_empty());
    home.ok(&["check", "mine"]);
}
