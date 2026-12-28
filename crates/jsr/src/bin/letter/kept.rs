//! What programs keep in a folder the person chooses. A home folder can hold a hundred times more
//! of that than of the person's own files, and every one of them is listed, read and looked
//! through. Only such a folder is meant: it holds `AppData`, `.cache` or `.config`. One that holds
//! several of them, such as `C:\Users`, counts with them all.
use jsr_settings::{folders_in, of_programs};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Counting ends after this time, and what was counted by then is a lower bound.
pub const COUNTING: Duration = Duration::from_secs(3);
/// Mail that lies among the files of programs; it is offered as a folder of its own.
const MAIL: [&str; 5] = [
    ".var/app/org.mozilla.Thunderbird/.thunderbird",
    ".local/share/evolution/mail",
    "AppData/Roaming/Thunderbird/Profiles",
    "AppData/Local/Microsoft/Windows Live Mail",
    OUTLOOK,
];
/// Here only where it holds a file that can be read: current versions keep `.ost` files there.
const OUTLOOK: &str = "AppData/Local/Microsoft/Outlook";

#[derive(Debug, Default)]
pub struct Kept {
    /// What the person is told stays out, each name ending in `/`.
    pub names: Vec<String>,
    pub mail: Vec<PathBuf>,
    places: Vec<PathBuf>,
}

impl Kept {
    pub fn look(folder: &Path) -> Self {
        let homes = jsr_settings::homes(folder);
        let known = jsr_settings::left_out_by_default();
        let known: Vec<&str> = known.iter().flat_map(|(_, names)| names).copied().collect();
        let (mut names, mut places) = (BTreeSet::new(), Vec::new());
        for place in homes.iter().flat_map(|home| folders_in(home)) {
            let Some(name) = place.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let entry = format!("{name}/");
            // Left out everywhere already, unless the person wants it.
            if of_programs(name.as_bytes()) && !known.contains(&&*entry) {
                names.insert(entry);
                places.push(place);
            }
        }
        let mail = homes
            .iter()
            .flat_map(|home| MAIL.map(|place| (place, home.join(place))))
            .filter(|(place, at)| at.is_dir() && (*place != OUTLOOK || holds_pst(at)))
            .map(|(_, at)| at)
            .filter(|_| !jsr_engine::plant("mail-left-out-with-the-programs"))
            .collect();
        Self {
            names: names.into_iter().collect(),
            mail,
            places,
        }
    }

    /// How many files that is, and whether all were counted.
    pub fn count(&self, within: Duration) -> (u64, bool) {
        let until = Instant::now() + within;
        let mut left = self.places.clone();
        let mut files = 0;
        while let Some(folder) = left.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                if Instant::now() >= until {
                    return (files, false);
                }
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() => left.push(entry.path()),
                    Ok(kind) if kind.is_file() => files += 1,
                    _ => {}
                }
            }
        }
        (files, true)
    }
}

fn holds_pst(folder: &Path) -> bool {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let name = entry.file_name();
            Path::new(&name)
                .extension()
                .is_some_and(|ending| ending.eq_ignore_ascii_case("pst"))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Root(PathBuf);
    impl Root {
        fn new(case: &str, files: &[&str]) -> Self {
            let root = std::env::temp_dir().join(format!("jsr-kept-{case}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            for file in files {
                let file = root.join(file);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, "x").unwrap();
            }
            Self(root)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_home_folder_names_what_programs_keep_and_an_ordinary_one_nothing() {
        let root = Root::new(
            "names",
            &[
                "mara/Documents/letter.txt",
                "mara/Documents/.drafts/a.txt",
                "mara/AppData/Local/Editor/a.js",
                "mara/AppData/Local/Editor/b.js",
                "mara/.cache/c",
                "mara/.ssh/known",
                "mara/.thunderbird/x/Mail/Inbox",
                "mara/.profile",
                "tom/.config/d",
                "public/.hidden/e",
            ],
        );
        let kept = Kept::look(&root.0.join("mara"));
        assert_eq!(kept.names, [".cache/", "AppData/"]);
        assert_eq!(kept.count(COUNTING), (3, true));
        assert_eq!(kept.count(Duration::ZERO), (0, false));
        // The folder of everybody, and a disk that holds it.
        assert_eq!(
            Kept::look(&root.0).names,
            [".cache/", ".config/", "AppData/"]
        );
        let disk = Root::new("disk", &["Users/mara/AppData/a", "Windows/b"]);
        assert_eq!(Kept::look(&disk.0).names, ["AppData/"]);
        for ordinary in ["mara/Documents", "public", "nowhere"] {
            let kept = Kept::look(&root.0.join(ordinary));
            assert!(kept.names.is_empty() && kept.mail.is_empty(), "{ordinary}");
        }
    }

    #[test]
    fn mail_among_the_files_of_programs_is_offered_as_a_folder_of_its_own() {
        let root = Root::new(
            "mail",
            &[
                "AppData/Roaming/Thunderbird/Profiles/x/Mail/Inbox",
                "AppData/Local/Microsoft/Outlook/mara.ost",
            ],
        );
        let of = |kept: Kept| -> Vec<PathBuf> {
            (kept.mail.iter())
                .map(|at| at.strip_prefix(&root.0).unwrap().to_owned())
                .collect()
        };
        let thunderbird = PathBuf::from("AppData/Roaming/Thunderbird/Profiles");
        assert_eq!(of(Kept::look(&root.0)), std::slice::from_ref(&thunderbird));
        fs::write(root.0.join(OUTLOOK).join("archive.PST"), "x").unwrap();
        assert_eq!(
            of(Kept::look(&root.0)),
            [thunderbird, PathBuf::from(OUTLOOK)]
        );
    }
}
