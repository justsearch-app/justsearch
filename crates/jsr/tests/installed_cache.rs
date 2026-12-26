//! An earlier desktop's unmarked cache must stay out of personal search.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
#[allow(dead_code)]
mod personal_support;

#[test]
fn installed_skips_the_old_desktop_cache_when_choosing_its_parent() {
    use std::fs;
    for custom in [false, true] {
        let h = personal_support::Home::new();
        let root = h.home().join(if custom { "other cache" } else { ".cache" });
        let prior = root.join("io.justsearch.shell");
        fs::create_dir_all(&prior).unwrap();
        fs::write(prior.join("private.txt"), "hiddenreef").unwrap();
        fs::write(root.join("ordinary.txt"), "harbour").unwrap();
        let app = |args: &[&str]| {
            let mut command = h.command(&["--installed"]);
            command.env_remove("XDG_CACHE_HOME");
            if custom {
                command.env("XDG_CACHE_HOME", &root);
            }
            personal_support::success(command.args(args).output().unwrap(), args)
        };
        app(&["folders", "add", root.to_str().unwrap()]);
        app(&["run", "--light"]);
        assert!(app(&["search", "mine", "harbour", "--json"]).contains("ordinary.txt"));
        assert!(!app(&["search", "mine", "hiddenreef", "--json"]).contains("private.txt"));
    }
}
