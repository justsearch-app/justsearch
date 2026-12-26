#[allow(dead_code)]
mod personal_support;
use personal_support::{Home, name};
use std::fs;

#[test]
fn leaving_out_a_recorded_folder_is_local_to_this_question_and_location()
-> Result<(), Box<dyn std::error::Error>> {
    let h = Home::new();
    let cab = h.folder("Cabinet");
    let wrong = h.folder("Cabinet/Practice");
    let deep = h.folder("Cabinet/Practice/Unit");
    let near = h.folder("Cabinet/Practice notes");
    let second = h.folder("Workshop");
    let other = h.folder("Workshop/Practice");
    let same = "cobalt latch; one signed invoice.";
    fs::write(deep.join("Copy.txt"), same)?;
    fs::write(near.join("Kept.txt"), same)?;
    fs::write(wrong.join("Cobalt latch.wav"), [])?;
    fs::write(other.join("Cobalt latch.abc"), [])?;
    fs::write(second.join("Bill.txt"), "A cobalt latch on the blue card.")?;
    h.ok(&["folders", "add", name(&cab)]);
    h.ok(&["folders", "add", name(&second)]);
    h.ok(&["run", "--light"]);
    let query = [
        "search",
        "mine",
        "cobalt latch",
        "--words",
        "--json",
        "--locations",
    ];
    let normal = h.ok(&query);
    let mut args = query.to_vec();
    args.extend(["--without-folder", name(&wrong)]);
    let result: serde_json::Value = serde_json::from_str(&h.ok(&args))?;
    let rows = result["hits"].as_array().ok_or("missing hits")?;
    let mut paths = rows
        .iter()
        .filter_map(|r| r["path"].as_str())
        .collect::<Vec<_>>();
    paths.sort_unstable();
    assert_eq!(
        paths,
        [
            "Bill.txt",
            "Practice notes/Kept.txt",
            "Practice/Cobalt latch.abc"
        ]
    );
    assert_eq!(result["total"], 3);
    let grouped = [
        "search",
        "mine",
        "cobalt latch",
        "--words",
        "--json",
        "--all",
    ];
    let groups = h.json(&grouped);
    assert_eq!(groups["locations"], 5);
    assert_eq!(groups["total"], 4);
    let mut cut = grouped.to_vec();
    cut.extend(["--without-folder", name(&wrong)]);
    let groups = h.json(&cut);
    assert_eq!(groups["locations"], 3);
    assert_eq!(groups["total"], 3);
    let kept = groups["hits"]
        .as_array()
        .ok_or("missing groups")?
        .iter()
        .find(|h| h["path"] == "Practice notes/Kept.txt")
        .ok_or("missing retained copy")?;
    assert!(kept["copies"].as_array().is_none_or(Vec::is_empty));
    assert_eq!(fs::read(near.join("Kept.txt"))?, same.as_bytes());
    assert_eq!(h.ok(&query), normal);
    let mut only = args.clone();
    only.extend(["--in", name(&cab)]);
    let kept: serde_json::Value = serde_json::from_str(&h.ok(&only))?;
    assert_eq!(kept["total"], 1);
    assert_eq!(kept["hits"][0]["path"], "Practice notes/Kept.txt");
    for not_dir in [cab.join("Practive"), near.join("Kept.txt")] {
        let mut bad = query.to_vec();
        bad.extend(["--without-folder", name(&not_dir)]);
        let out = h.command(&bad).output()?;
        assert_eq!(out.status.code(), Some(64));
        assert!(out.stdout.is_empty());
    }
    // The omission describes the recorded snapshot, not today's filesystem.
    fs::rename(&wrong, cab.join("Moved practice"))?;
    assert_eq!(h.json(&args), result);
    for extra in [
        vec!["--without-folder"],
        vec!["--without-folder", "Practice"],
        vec![
            "--without-folder",
            name(&wrong),
            "--without-folder",
            name(&near),
        ],
    ] {
        let mut bad = query.to_vec();
        bad.extend(extra);
        assert_eq!(h.command(&bad).output()?.status.code(), Some(64));
    }
    Ok(())
}
