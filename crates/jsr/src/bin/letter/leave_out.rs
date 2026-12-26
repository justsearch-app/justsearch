//! What a typed name to leave out means here. `Rezepte` alone only ever means files, and a folder
//! needs its `/` (crates/settings, `exclusions.rs`). Whoever types it can't know that, so a new
//! name is looked for among the recorded files and saved in the form that fits.
use crate::identity::Result;
use jsr_api::{Mine, Settings};
use jsr_settings::name_fits;
use std::path::Path;

/// The names to save for `entry`, and whether nothing here has this name: then it is saved as typed.
pub fn forms(
    mine: &Mine,
    settings: &Settings,
    folder: Option<&Path>,
    entry: &str,
) -> Result<(Vec<String>, bool)> {
    let mut name = Name::new(folder, entry);
    // Before the first check nothing is recorded: no name is here yet.
    if mine.state().json["index"]["found"] == "ok" {
        let index = mine.open_recorded().map_err(|e| e.to_string())?;
        index
            .index()
            .visit_places(|root, path, _| name.see(&root.path, &path))
            .map_err(|e| e.to_string())?;
    }
    Ok(name.forms(match folder {
        None => &settings.left_out_everywhere,
        Some(path) => {
            let chosen = settings.folders.iter().find(|f| f.path == path);
            chosen.map_or(&[], |f| &f.left_out)
        }
    }))
}

struct Name<'a> {
    folder: Option<&'a Path>,
    typed: &'a str,
    /// The same name as a folder's, where it was typed without saying which.
    whole: Option<String>,
    of_a_file: bool,
    of_a_folder: bool,
}

impl<'a> Name<'a> {
    fn new(folder: Option<&'a Path>, typed: &'a str) -> Self {
        let either = !typed.ends_with('/') && !typed.starts_with('*');
        Self {
            folder,
            typed,
            whole: (either && !jsr_engine::plant("desktop-folder-name-means-files"))
                .then(|| format!("{typed}/")),
            of_a_file: false,
            of_a_folder: false,
        }
    }

    /// One recorded file, below the recorded folder `root`.
    fn see(&mut self, root: &[u8], path: &[u8]) {
        let Some(inside) = below(root, self.folder) else {
            return;
        };
        let parts: Vec<&[u8]> = path.split(|&b| b == b'/').collect();
        let same = |(part, wanted): (&&[u8], &Vec<u8>)| jsr_sys::names_equal(part, wanted);
        if parts.len() <= inside.len() || !parts.iter().zip(&inside).all(same) {
            return;
        }
        let parts = &parts[inside.len()..];
        self.of_a_file |= name_fits(self.typed, parts);
        self.of_a_folder |= self.whole.as_ref().is_some_and(|w| name_fits(w, parts));
    }

    /// `there`: what is left out already, of which nothing is recorded any more.
    fn forms(self, there: &[String]) -> (Vec<String>, bool) {
        let known = there
            .iter()
            .any(|old| old == self.typed || Some(old) == self.whole.as_ref());
        let nothing = !self.of_a_file && !self.of_a_folder && !known;
        let whole = self.whole.filter(|_| self.of_a_folder);
        let typed = (self.of_a_file || whole.is_none()).then(|| self.typed.to_owned());
        (typed.into_iter().chain(whole).collect(), nothing)
    }
}

/// Where a chosen folder stands in a recorded one; none if it is not in it. A name for all
/// folders counts from the recorded one itself.
fn below(root: &[u8], folder: Option<&Path>) -> Option<Vec<Vec<u8>>> {
    let Some(folder) = folder else {
        return Some(Vec::new());
    };
    let root = jsr_sys::os_string(root).ok()?;
    let inside = folder.strip_prefix(Path::new(&root)).ok()?;
    let parts = inside.components();
    Some(
        parts
            .map(|part| part.as_os_str().as_encoded_bytes().to_vec())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_saved_as_what_here_has_it() {
        let docs = Path::new(if cfg!(windows) { r"C:\Docs" } else { "/h/Docs" });
        let forms = |folder: Option<&Path>, typed: &str, there: &[&str]| {
            let mut name = Name::new(folder, typed);
            let root = jsr_sys::choice_bytes(docs);
            for path in [
                "Rezepte/Kuchen.txt",
                "Home/Bank/2024.pdf",
                "Bank",
                "Home/key.bak",
            ] {
                name.see(root, path.as_bytes());
            }
            let there: Vec<String> = there.iter().map(|&s| s.into()).collect();
            let (forms, nothing) = name.forms(&there);
            (forms.join(" "), nothing)
        };
        let saved = |words: &str, nothing| (words.to_owned(), nothing);
        assert_eq!(forms(None, "Rezepte", &[]), saved("Rezepte/", false));
        assert_eq!(forms(None, "Rezepte/", &[]), saved("Rezepte/", false));
        assert_eq!(forms(None, "2024.pdf", &[]), saved("2024.pdf", false));
        assert_eq!(forms(None, "Bank", &[]), saved("Bank Bank/", false));
        assert_eq!(forms(None, "*.bak", &[]), saved("*.bak", false));
        // Misspelled, or not here yet: kept as typed, and said.
        for typed in ["Rezpte", "Rezpte/", "*.old"] {
            assert_eq!(forms(None, typed, &[]), saved(typed, true));
        }
        assert_eq!(forms(None, "Alt", &["Alt/"]), saved("Alt", false));
        // Of one chosen folder: a path in it counts, and nothing beside it.
        assert_eq!(
            forms(Some(docs), "Home/Bank", &[]),
            saved("Home/Bank/", false)
        );
        let home = docs.join("Home");
        assert_eq!(forms(Some(&home), "Bank", &[]), saved("Bank/", false));
        assert_eq!(forms(Some(&home), "Rezepte", &[]), saved("Rezepte", true));
        assert_eq!(
            forms(Some(Path::new("/else")), "Bank", &[]),
            saved("Bank", true)
        );
    }
}
