#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "../../api/tests/data/model_tool.rs"]
mod model_tool;
#[allow(dead_code)]
mod personal_support;

use personal_support::{Home, name};
use serde_json::{Value, json};
use std::{fs, path::Path};

const MODEL: &str = "bekko-a8m";

fn stand_in(home: &Home) -> std::path::PathBuf {
    let tools = home.folder("tools");
    model_tool::install(&tools.join(if cfg!(windows) { "curl.exe" } else { "curl" })).unwrap();
    fs::write(tools.join("script"), b"fail|no download here\n").unwrap();
    tools
}

#[test]
fn fetch_prints_the_one_named_entry_and_requires_agree() {
    let home = Home::new();
    let tools = stand_in(&home);
    let refused = home
        .command(&["models", "fetch", MODEL])
        .env("PATH", &tools)
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--agree"));
    let offered = String::from_utf8(refused.stdout).unwrap();
    for text in [
        MODEL,
        "Find files from a description",
        "164462521 bytes",
        "Licence MIT",
        "huggingface.co",
        "servers under hf.co",
    ] {
        assert!(offered.contains(text), "{text:?} absent from {offered:?}");
    }
    assert!(!offered.contains("ppocr6-small"));
    let unknown = home
        .command(&["models", "fetch", "../../unknown", "--agree"])
        .env("PATH", &tools)
        .output()
        .unwrap();
    assert_eq!(unknown.status.code(), Some(1));
    assert!(!tools.join("calls").exists());
    assert_eq!(fs::read_dir(home.home()).unwrap().count(), 0);
}

#[test]
fn the_fetch_uses_only_absolute_path_entries_to_find_the_tool() {
    let home = Home::new();
    let tools = stand_in(&home);
    let args = ["models", "fetch", MODEL, "--agree"];
    let listing = home.json(&["models", "--json"]);
    let missing = home
        .command(&args)
        .env("PATH", std::env::join_paths(["", "tools"]).unwrap())
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(10), "{missing:?}");
    assert!(!tools.join("calls").exists());
    let consent: Value =
        serde_json::from_slice(&fs::read(home.places.models.join("agreed.json")).unwrap()).unwrap();
    assert_eq!(
        consent,
        json!({"form": 1, "agreed": {MODEL: listing["models"][0]["digest"]}})
    );
}

#[test]
fn fetch_refuses_unmarked_places_and_listing_names_old_revisions() {
    let home = Home::new();
    fs::create_dir_all(&home.places.models).unwrap();
    let personal = home.places.models.join("supplied file");
    fs::write(&personal, b"preserve these bytes").unwrap();
    let refused = home
        .command(&["models", "fetch", MODEL, "--agree"])
        .env("PATH", "")
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(1));
    let instructions = String::from_utf8_lossy(&refused.stderr);
    for text in [
        "move the files out",
        "move the empty models folder out",
        "run check once",
        "put them back",
    ] {
        assert!(instructions.contains(text), "{instructions}");
    }
    assert_eq!(fs::read(&personal).unwrap(), b"preserve these bytes");
    assert!(!home.places.models.join("justsearch-place").exists());
    fs::rename(personal, home.root.join("supplied file")).unwrap();
    fs::rename(&home.places.models, home.root.join("unmarked models")).unwrap();
    assert_eq!(home.jsr(&["models", "check", MODEL]).status.code(), Some(1));
    for folder in [
        "bekko-a8m-00000001",
        "bekko-a8m-00000000",
        "bekko-a8m-unrelated",
    ] {
        fs::create_dir(home.places.models.join(folder)).unwrap();
    }
    let listing = home.json(&["models", "--json"]);
    assert_eq!(
        listing["models"][0]["old"],
        json!(["bekko-a8m-00000000", "bekko-a8m-00000001"])
    );
    assert_eq!(listing["models"][1]["old"], json!([]));
}

#[test]
fn other_commands_do_not_start_curl_even_with_a_saved_yes() {
    let home = Home::new();
    let tools = stand_in(&home);
    let listing = home.json(&["models", "--json"]);
    let initialized = home.jsr(&["models", "check", MODEL]);
    assert_eq!(initialized.status.code(), Some(1));
    fs::write(
        home.places.models.join("agreed.json"),
        json!({"form": 1, "agreed": {MODEL: listing["models"][0]["digest"]}}).to_string(),
    )
    .unwrap();
    let folder = home.folder("fixtures");
    fs::write(folder.join("local.txt"), b"a local railway bridge").unwrap();
    home.ok(&["folders", "add", name(&folder)]);
    let programs = std::env::join_paths(std::iter::once(tools.clone()).chain(
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
    ))
    .unwrap();
    let model = Path::new(listing["models"][0]["files"][0]["path"].as_str().unwrap());
    let model = name(model.parent().unwrap().parent().unwrap());
    let commands: &[(&[&str], i32)] = &[
        (&["run", "--meaning-model", model], 64),
        (&["run"], 0),
        (&["search", "mine", "railway", "--json"], 0),
        (&["state", "--json"], 0),
        (&["settings", "--json"], 0),
        (&["folders", "--json"], 0),
        (&["schedule"], 0),
        (&["models", "--json"], 0),
        (&["models", "check", MODEL], 1),
        (&["mcp"], 0),
    ];
    for (args, status) in commands {
        let note = home.places.models.join(format!("{MODEL}.json"));
        let before = fs::read(&note).unwrap();
        let output = home.command(args).env("PATH", &programs).output().unwrap();
        assert_eq!(output.status.code(), Some(*status), "{args:?}: {output:?}");
        assert!(!tools.join("calls").exists(), "{args:?} started curl");
        if *args != ["models", "check", MODEL] {
            assert_eq!(
                fs::read(note).unwrap(),
                before,
                "{args:?} changed the fetch note"
            );
        }
    }
}

#[test]
fn desktop_consent_binds_one_displayed_entry_revision() {
    let home = Home::new();
    let tools = stand_in(&home);
    let listing = home.json(&["models", "--json"]);
    let entries = listing["models"].as_array().unwrap();
    let one = entries.iter().find(|e| e["name"] == MODEL).unwrap();
    let other = entries
        .iter()
        .find(|e| e["name"] == "ppocr6-small")
        .unwrap();
    let invoke = |digest: &str| {
        home.command(&["models", "fetch", MODEL, "--agree-digest", digest])
            .env("PATH", &tools)
            .output()
            .unwrap()
    };
    assert_eq!(
        invoke(other["digest"].as_str().unwrap()).status.code(),
        Some(1)
    );
    assert!(!tools.join("calls").exists());
    assert!(!home.places.models.join("agreed.json").exists());
    // The stand-in fails its first transfer; consent is still for this one revision only.
    assert!(!invoke(one["digest"].as_str().unwrap()).status.success());
    assert!(tools.join("calls").is_file());
    let consent: Value =
        serde_json::from_slice(&fs::read(home.places.models.join("agreed.json")).unwrap()).unwrap();
    assert_eq!(consent, json!({"form":1,"agreed":{MODEL:one["digest"]}}));
}

/// A download the window began, with half of its first piece here, and the tool still at it.
fn begun(home: &Home, tools: &Path) -> std::process::Child {
    let listing = home.json(&["models", "--json"]);
    let digest = listing["models"][0]["digest"].as_str().unwrap().to_owned();
    fs::write(tools.join("script"), b"pause|body\nfail|the second time\n").unwrap();
    fs::write(tools.join("body"), vec![b'x'; 4000]).unwrap();
    let child = home
        .command(&["models", "fetch", MODEL, "--agree-digest", &digest])
        .arg("--hears-stop")
        .env("PATH", tools)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let since = std::time::Instant::now();
    while !tools.join("paused").exists() {
        assert!(since.elapsed().as_secs() < 14, "no download began");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    child
}

#[test]
fn a_download_ends_when_told_to_and_what_was_loaded_stays() {
    use std::io::Write;
    let home = Home::new();
    let tools = stand_in(&home);
    let mut child = begun(&home, &tools);
    let mut input = child.stdin.take().unwrap();
    input.write_all(b"stop\n").unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(17));
    // Its tool has ended with it, else it would go on to load.
    fs::write(tools.join("release"), b"").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!tools.join("released").exists(), "the tool went on");
    let model = &home.json(&["models", "--json"])["models"][0];
    assert_eq!(
        (&model["state"], &model["why"]),
        (&json!("failed"), &json!("stopped"))
    );
    // The next one goes on from there.
    let digest = model["digest"].as_str().unwrap();
    home.command(&["models", "fetch", MODEL, "--agree-digest", digest])
        .env("PATH", &tools)
        .output()
        .unwrap();
    let calls = fs::read_to_string(tools.join("calls")).unwrap();
    assert!(calls.lines().nth(1).unwrap().ends_with(" 2000"), "{calls}");
}

#[test]
fn a_download_goes_on_when_the_window_closes() {
    let home = Home::new();
    let tools = stand_in(&home);
    let mut child = begun(&home, &tools);
    drop(child.stdin.take());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(child.try_wait().unwrap().is_none());
    fs::write(tools.join("release"), b"").unwrap();
    assert_ne!(child.wait().unwrap().code(), Some(17));
    assert!(tools.join("released").exists());
}
