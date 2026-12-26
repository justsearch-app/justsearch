//! How the page is painted, settled before the window begins.
use std::{
    fs::{OpenOptions, read_dir},
    path::Path,
};

const NO_SHARED_MEMORY: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
const BY_PROCESSOR: &str = "WEBKIT_SKIA_ENABLE_CPU_RENDERING";

/// Whether a graphics card can be drawn with: one of its devices in this folder opens.
pub(super) fn card(devices: &Path) -> bool {
    let opens = |path: &Path| OpenOptions::new().read(true).write(true).open(path).is_ok();
    read_dir(devices).is_ok_and(|all| {
        all.flatten().any(|one| {
            one.file_name().to_string_lossy().starts_with("renderD")
                && (opens(&one.path()) || crate::installed::planted("painting-trusts-the-name"))
        })
    })
}

/// The switches of `WebKit` that are still to be turned on. One that has a value already, from the
/// person or from here, stays as it is, so there is nothing left to do after one new start.
/// Without a card `WebKit` hands its painting to a stand-in for one. That can fall behind, and the
/// waiting work then takes gigabytes until the page is lost. The processor paints directly instead.
pub(super) fn switches(nvidia: bool, card: bool, set: impl Fn(&str) -> bool) -> Vec<&'static str> {
    let card = card && !crate::installed::planted("painting-slow-beside-a-card")
        || crate::installed::planted("painting-by-a-stand-in");
    [(NO_SHARED_MEMORY, nvidia), (BY_PROCESSOR, !card)]
        .into_iter()
        .filter(|(name, wanted)| {
            *wanted && (!set(name) || crate::installed::planted("painting-own-value-lost"))
        })
        .map(|(name, _)| name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_card_counts_only_if_it_opens() {
        let root = std::env::temp_dir().join(format!("jsr-painting-{}", std::process::id()));
        assert!(!card(&root), "no folder");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("card0"), "").unwrap();
        assert!(!card(&root), "a screen alone");
        // Neither of the two opens, whoever runs this.
        fs::create_dir(root.join("renderD128")).unwrap();
        std::os::unix::fs::symlink("gone", root.join("renderD129")).unwrap();
        assert!(!card(&root), "none that opens");
        fs::write(root.join("renderD130"), "").unwrap();
        assert!(card(&root), "one of three");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_without_a_card_the_processor_paints() {
        let none = |_: &str| false;
        assert!(switches(false, true, none).is_empty());
        assert_eq!(switches(false, false, none), [BY_PROCESSOR]);
        assert_eq!(switches(true, true, none), [NO_SHARED_MEMORY]);
        let both = [NO_SHARED_MEMORY, BY_PROCESSOR];
        assert_eq!(switches(true, false, none), both);
    }

    #[test]
    fn a_value_that_is_set_stays_and_the_window_starts_anew_only_once() {
        let own = |name: &str| name == BY_PROCESSOR;
        assert!(switches(false, false, own).is_empty());
        assert_eq!(switches(true, false, own), [NO_SHARED_MEMORY]);
        for (nvidia, card) in [(false, false), (true, false), (true, true)] {
            let first = switches(nvidia, card, |_| false);
            assert!(switches(nvidia, card, |name| first.contains(&name)).is_empty());
        }
    }
}
