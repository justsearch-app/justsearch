//! What JustSearch put into other programs: its connections to assistants and its keyboard
//! shortcut. Both start a program of ours, so they go with the programs, and with the data
//! (README.md, "Installed programs"). What a person wrote or changed stays and is named.
use super::data::ending;
use crate::{assistants, shortcut};
use jsr_api::personal::stop;
use jsr_engine::plant;
use std::path::{Path, PathBuf};

pub(super) struct Ties {
    /// Ours: assistants by name with the file that holds the entry.
    pub(super) assistants: Vec<(&'static str, PathBuf)>,
    pub(super) shortcut: bool,
    /// Not ours, or out of reach, so still there.
    left: Vec<(&'static str, PathBuf)>,
    shortcut_left: bool,
}

/// What points at the programs in `folder`. Changes nothing.
pub(super) fn look(folder: &Path) -> Ties {
    let program = folder.join(super::programs::SEARCH);
    sorted(
        assistants::installed(&program, false, false),
        shortcut::installed(folder, false),
    )
}

/// Take away what JustSearch made for the programs in `folder`. Never fails: neither programs
/// nor data stay because of a file of another program. With `keep_others`, a copy of JustSearch
/// that stays keeps its connection; without, the data it would search goes too.
pub(super) fn take(folder: &Path, keep_others: bool) -> Ties {
    let program = folder.join(super::programs::SEARCH);
    let disconnect = !plant(if keep_others {
        "removal-keeps-connections"
    } else {
        "data-keeps-connections"
    });
    let assistants = assistants::installed(&program, disconnect, keep_others);
    stop("ties-assistants");
    let shortcut = shortcut::installed(folder, true);
    stop("ties-taken");
    sorted(assistants, shortcut)
}

fn sorted(found: Vec<(&'static str, assistants::Held)>, shortcut: shortcut::Held) -> Ties {
    let mut ties = Ties {
        assistants: Vec::new(),
        shortcut: shortcut == shortcut::Held::Ours,
        left: Vec::new(),
        shortcut_left: shortcut == shortcut::Held::Other
            && !plant("removal-hides-a-shortcut-that-stays"),
    };
    for (name, held) in found {
        match held {
            assistants::Held::Nothing => {}
            assistants::Held::Ours(path) => ties.assistants.push((name, path)),
            assistants::Held::Other(_) if plant("removal-hides-entries-that-stay") => {}
            assistants::Held::Other(path) => ties.left.push((name, path)),
        }
    }
    ties
}

impl Ties {
    pub(super) fn taken(&self) -> Option<String> {
        let names: Vec<_> = self.assistants.iter().map(|(name, _)| *name).collect();
        // Whole sentences: the window says them in its language.
        Some(match (names.is_empty(), self.shortcut) {
            (true, false) => return None,
            (true, true) => "Taken away: the keyboard shortcut.".to_owned(),
            (false, false) => format!("Taken away: the connection to {}.", and(&names)),
            (false, true) => format!(
                "Taken away: the connection to {}, and the keyboard shortcut.",
                and(&names)
            ),
        })
    }

    /// Who still has an entry, and how to take it out. `most`: the letters of one path.
    pub(super) fn left(&self, most: usize) -> Option<String> {
        let mut lines = Vec::new();
        if !self.left.is_empty() {
            let names: Vec<_> = self.left.iter().map(|(name, _)| *name).collect();
            // More than three assistants, told here and in `taken`, share the room of three.
            let told = self.assistants.len() + self.left.len();
            let most = most * 3 / told.max(3);
            let paths: Vec<_> = self
                .left
                .iter()
                .map(|(_, path)| ending(path, most))
                .collect();
            let paths: Vec<_> = paths.iter().map(String::as_str).collect();
            let (all, paths) = (and(&names), and(&paths));
            lines.push(match names.len() {
                1 => format!(
                    "{all} still has an entry named justsearch that JustSearch did not make or cannot safely take out: delete it yourself in {paths}."
                ),
                _ => format!(
                    "{all} still have an entry named justsearch that JustSearch did not make or cannot safely take out: delete it yourself in {paths}."
                ),
            });
        }
        if self.shortcut_left {
            lines.push(format!(
                "The keyboard shortcut Ctrl+Alt+J was changed or is out of reach, so it stays: {}.",
                shortcut::BY_HAND
            ));
        }
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}

fn and(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Everything at once, for the bound of a message.
#[cfg(test)]
pub(super) fn most(gone: usize, path: &Path) -> Ties {
    let mut all = jsr_settings::assistant_files::CLIENTS.map(|c| (c.label(), path.to_owned()));
    let (gone, left) = all.split_at_mut(gone);
    Ties {
        assistants: gone.to_vec(),
        shortcut: false,
        left: left.to_vec(),
        shortcut_left: true,
    }
}
