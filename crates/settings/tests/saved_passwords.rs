#![allow(clippy::unwrap_used, clippy::panic)]
//! Files that hold saved passwords, their keys and sign-in cookies stay out by default, by their
//! exact names; a Firefox or Thunderbird profile's `prefs.js` only inside such a profile.
use jsr_settings::{Edit, Settings, edit, working_set};
use jsr_sys::Places;
use std::{fs, path::PathBuf};

struct Fixture(PathBuf, Places);
impl Fixture {
    fn new(case: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("jsr-passwords-{}-{case}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let places = Places {
            settings: root.join("settings"),
            data: root.join("data"),
            models: root.join("data/models"),
            run: root.join("run"),
        };
        Self(root, places)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const SAVED: [&str; 18] = [
    "logins.json",
    "logins-backup.json",
    "key3.db",
    "key4.db",
    "cert8.db",
    "cert9.db",
    "signons.sqlite",
    "cookies.sqlite",
    "cookies.sqlite-wal",
    "Login Data",
    "Login Data-journal",
    "Login Data For Account",
    "Login Data For Account-journal",
    "Cookies",
    "Cookies-journal",
    "signedInUser.json",
    "encrypted-openpgp-passphrase.txt",
    "Local State",
];
/// What was added last: more browsers, and what command lines sign in with.
const ACCOUNTS: [&str; 11] = [
    "microsoft-edge/",
    "Opera Software/",
    "librewolf/",
    ".librewolf/",
    ".zen/",
    "legacy_credentials/",
    ".credentials.json",
    ".claude.json",
    "application_default_credentials.json",
    ".npmrc",
    ".pypirc",
];

#[test]
fn each_name_left_out_by_default_is_told_once_with_what_it_guards() {
    let fixture = Fixture::new("told");
    let told = jsr_settings::left_out_by_default();
    assert_eq!(
        told[0].0, "password files of programs",
        "what matters most stands first"
    );
    let mut names: Vec<_> = told.iter().flat_map(|(_, names)| names).collect();
    let settings = Settings::read(&fixture.1).unwrap();
    let mut out: Vec<_> = settings.left_out_everywhere.iter().collect();
    names.sort();
    out.sort();
    assert_eq!(names, out);
}

fn parts(path: &str) -> Vec<&[u8]> {
    path.split('/').map(str::as_bytes).collect()
}

#[test]
fn saved_passwords_and_profile_settings_are_left_out_and_nothing_else() {
    let fixture = Fixture::new("names");
    let home = fixture.0.join("home");
    for (path, body) in [
        (".thunderbird/profiles.ini", "[Profile0]\n"),
        (
            ".thunderbird/m.default/prefs.js",
            "user_pref(\"mail.server\", 1);",
        ),
        ("AppData/Roaming/Thunderbird/profiles.ini", "[Profile0]\n"),
        (
            "AppData/Roaming/Thunderbird/Profiles/w.default/prefs.js",
            "x",
        ),
        ("firefox-copy/f.default/times.json", "{}"),
        ("firefox-copy/f.default/prefs.js", "x"),
        ("Projects/web/prefs.js", "export const prefs = {};"),
        ("Recipes/Cookies/Oatmeal.txt", "oats"),
        ("Documents/logins.json.docx", "x"),
    ] {
        let path = home.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    edit(&fixture.1, None, Edit::Add(home.clone())).unwrap();
    let settings = Settings::read(&fixture.1).unwrap();
    let working = working_set(&settings);
    let out = |path: &str, directory| working[0].excludes(&parts(path), directory);
    for name in SAVED {
        for folder in [".thunderbird/m.default", ".config/opera/Default", "Desktop"] {
            assert!(out(&format!("{folder}/{name}"), false), "{folder}/{name}");
        }
        // Names are compared as the system compares them: regardless of case on Windows.
        assert_eq!(
            out(&format!("x/{}", name.to_uppercase()), false),
            cfg!(windows),
            "{name}"
        );
    }
    for profile in [
        ".thunderbird/m.default/prefs.js",
        "AppData/Roaming/Thunderbird/Profiles/w.default/prefs.js",
        "firefox-copy/f.default/prefs.js",
    ] {
        assert!(out(profile, false), "{profile}");
    }
    for kept in [
        "Projects/web/prefs.js",
        "Recipes/Cookies/Oatmeal.txt",
        "Documents/logins.json.docx",
        "Documents/my logins.json",
    ] {
        assert!(!out(kept, false), "{kept}");
    }
    assert!(!out("Recipes/Cookies", true));
    assert!(!out(".thunderbird/m.default", true));
}

#[test]
fn a_list_saved_by_an_earlier_program_gains_the_saved_password_names_once() {
    let fixture = Fixture::new("saved");
    edit(&fixture.1, None, Edit::Add(fixture.0.clone())).unwrap();
    let file = fixture.1.settings.join("settings.json");
    // As an earlier program saved it: its own list, without the names or the mark.
    let mut saved: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    for mark in [
        "left_out_saved_passwords",
        "left_out_sign_ins",
        "left_out_accounts",
    ] {
        saved.as_object_mut().unwrap().remove(mark).unwrap();
    }
    saved["left_out_everywhere"] = serde_json::json!([".ssh/", "*.kdbx", "Private/"]);
    fs::write(&file, serde_json::to_vec_pretty(&saved).unwrap()).unwrap();
    let settings = Settings::read(&fixture.1).unwrap();
    assert_eq!(
        &settings.left_out_everywhere[..3],
        [".ssh/", "*.kdbx", "Private/"]
    );
    for name in &SAVED[..15] {
        assert!(
            settings.left_out_everywhere.iter().any(|e| e == name),
            "{name}"
        );
    }
    // A name the person takes back out stays out of the list.
    edit(
        &fixture.1,
        settings.change,
        Edit::Exclusion {
            folder: None,
            entry: "Cookies".into(),
            leave_out: false,
        },
    )
    .unwrap();
    let settings = Settings::read(&fixture.1).unwrap();
    assert!(!settings.left_out_everywhere.iter().any(|e| e == "Cookies"));
    assert!(settings.left_out_everywhere.iter().any(|e| e == "key4.db"));
    // A new person's default holds them too and counts as the default.
    let fresh = Fixture::new("fresh");
    edit(&fresh.1, None, Edit::Add(fresh.0.clone())).unwrap();
    let settings = Settings::read(&fresh.1).unwrap();
    assert!(!settings.has_own("left_out_everywhere"));
    for name in SAVED.into_iter().chain(ACCOUNTS) {
        assert!(
            settings.left_out_everywhere.iter().any(|e| e == name),
            "{name}"
        );
    }
}

#[test]
fn a_list_saved_with_the_password_names_gains_only_the_sign_in_names() {
    let fixture = Fixture::new("sign-ins");
    edit(&fixture.1, None, Edit::Add(fixture.0.clone())).unwrap();
    let file = fixture.1.settings.join("settings.json");
    // As the program before saved it: its mark, its names but one the person took back out.
    let mut saved: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    saved.as_object_mut().unwrap().remove("left_out_sign_ins");
    saved["left_out_everywhere"] = serde_json::json!([".ssh/", "logins.json"]);
    fs::write(&file, serde_json::to_vec_pretty(&saved).unwrap()).unwrap();
    let settings = Settings::read(&fixture.1).unwrap();
    assert_eq!(
        settings.left_out_everywhere,
        [
            ".ssh/",
            "logins.json",
            "signedInUser.json",
            "encrypted-openpgp-passphrase.txt",
            "Local State"
        ]
    );
}

#[test]
fn a_list_saved_with_the_sign_in_names_gains_only_the_accounts() {
    let fixture = Fixture::new("accounts");
    edit(&fixture.1, None, Edit::Add(fixture.0.clone())).unwrap();
    let file = fixture.1.settings.join("settings.json");
    let mut saved: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    saved.as_object_mut().unwrap().remove("left_out_accounts");
    saved["left_out_everywhere"] = serde_json::json!([".ssh/", "logins.json"]);
    fs::write(&file, serde_json::to_vec_pretty(&saved).unwrap()).unwrap();
    let settings = Settings::read(&fixture.1).unwrap();
    assert_eq!(settings.left_out_everywhere[..2], [".ssh/", "logins.json"]);
    assert_eq!(settings.left_out_everywhere[2..], ACCOUNTS);
}

/// Folders with common names are left out where programs keep their settings, and nowhere else.
#[test]
fn a_browser_or_sign_in_folder_is_left_out_only_among_the_settings_of_programs() {
    let fixture = Fixture::new("program-folders");
    let home = fixture.0.join("home");
    let (settings, named) = if cfg!(windows) {
        ("AppData/Local", "Vivaldi")
    } else {
        (".config", "vivaldi")
    };
    fs::create_dir_all(home.join(settings).join(named)).unwrap();
    let working_on = |folder: &str| {
        let at = home.join(folder);
        fs::create_dir_all(&at).unwrap();
        let own = Fixture::new(&format!("program-{}", folder.replace('/', "-")));
        edit(&own.1, None, Edit::Add(at)).unwrap();
        (Settings::read(&own.1).unwrap(), own)
    };
    let out = |folder: &str, path: &str, directory| {
        let (settings, _own) = working_on(folder);
        working_set(&settings)[0].excludes(&parts(path), directory)
    };
    let deep = format!("{settings}/{named}/Default/Bookmarks");
    assert!(out("", &format!("{settings}/{named}"), true));
    assert!(out("", &deep, false));
    // Also when the folder of the settings was chosen, but not when this very one was.
    assert!(out(settings, &format!("{named}/Default/Bookmarks"), false));
    assert!(!out(
        &format!("{settings}/{named}"),
        "Default/Bookmarks",
        false
    ));
    let zen = if cfg!(windows) {
        "AppData/Roaming/zen/Profiles/a/containers.json"
    } else {
        ".config/zen/a.Default/containers.json"
    };
    let mut left_out = vec![zen, ".docker/config.json", ".codex/auth.json"];
    left_out.extend([".gemini/oauth_creds.json", ".cargo/credentials.toml"]);
    if cfg!(windows) {
        left_out.push("AppData/Local/Google/Chrome Beta/User Data/Default/Bookmarks");
        left_out.push("AppData/Local/Microsoft/Edge SxS/User Data/Default/Bookmarks");
    }
    if cfg!(not(windows)) {
        left_out.push(".var/app/com.vivaldi.Vivaldi/config/vivaldi/Default/Bookmarks");
        left_out.push(".config/microsoft-edge-dev/Default/Bookmarks");
        // However far down the chosen folder stands.
        assert!(out(
            ".var/app/com.opera.Opera",
            "config/opera/Bookmarks",
            false
        ));
        assert!(out(
            ".var/app",
            "com.opera.Opera/config/opera/Bookmarks",
            false
        ));
    }
    for path in left_out {
        assert!(out("", path, false), "{path}");
    }
    for kept in [
        &format!("Music/{named}/Spring.txt"),
        &format!("{settings}/notes/plan.txt"),
        named,
        "project/config/opera/plan.txt",
        "project/.docker/Dockerfile",
        "project/config.json",
        ".codex/notes.md",
        "zen/garden.txt",
    ] {
        assert!(!out("", kept, false), "{kept}");
    }
}

/// Presentations of Keynote end like keys. A walk lets in what it can see to be one. Where
/// nothing can be seen, a new file stays out and a recorded one stays.
#[test]
fn only_a_presentation_passes_the_guard_on_key_files() {
    let fixture = Fixture::new("key-files");
    let home = fixture.0.join("home");
    fs::create_dir_all(&home).unwrap();
    // The list at the end of a ZIP file with one part of this name.
    let zip = |name: &str| {
        let mut bytes = b"PK\x03\x04".to_vec();
        bytes.extend([0; 40]);
        let at = bytes.len() as u32;
        let mut entry = b"PK\x01\x02".to_vec();
        entry.extend([0; 24]);
        entry.extend((name.len() as u16).to_le_bytes());
        entry.extend([0; 16]);
        entry.extend(name.as_bytes());
        let long = entry.len() as u32;
        bytes.extend(entry);
        bytes.extend(b"PK\x05\x06");
        bytes.extend([0; 8]);
        bytes.extend(long.to_le_bytes());
        bytes.extend(at.to_le_bytes());
        bytes.extend([0; 2]);
        bytes
    };
    for (name, body) in [
        ("new.key", zip("Index/Document.iwa")),
        ("old.key", zip("index.apxl")),
        ("packed.key", zip("server.pem")),
        ("named.key", zip("my Index/Document.iwa")),
        ("cut.key", zip("Index/Document.iwa")[..50].to_vec()),
        (
            "server.key",
            b"-----BEGIN PRIVATE KEY-----Index/Document.iwa".to_vec(),
        ),
        ("empty.key", Vec::new()),
    ] {
        fs::write(home.join(name), body).unwrap();
    }
    edit(&fixture.1, None, Edit::Add(home)).unwrap();
    let settings = Settings::read(&fixture.1).unwrap();
    let working = working_set(&settings);
    for (name, walked, recorded) in [
        ("new.key", false, false),
        ("old.key", false, false),
        ("packed.key", true, true),
        ("named.key", true, true),
        ("cut.key", true, true),
        ("server.key", true, true),
        ("empty.key", true, true),
        ("gone.key", true, false),
        ("gone.pem", true, true),
    ] {
        assert_eq!(working[0].excludes(&parts(name), false), walked, "{name}");
        assert_eq!(
            working[0].excludes_recorded(&parts(name)),
            recorded,
            "{name}"
        );
    }
}
