//! Optional downloads use the engine catalogue, never a URL supplied by the view.
//! An explicitly started transfer belongs to the CLI: it keeps its lock and can
//! finish if the window is closed or its renderer restarts.
use jsr_api::Mine;
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Child, Command, Stdio},
};

/// The downloads the window knows by name: search by meaning, pictures by what they show,
/// speech, and the reader for scans where the system has none.
pub const MEANING: &str = "bekko-a8m";
pub const LOOK: &str = "embeddinggemma-2";
pub const LISTEN: &str = "granite-speech-5";
pub const READER: &str = "ppocr6-small";

/// Whether a download is here and whole, by the state of things.
pub fn usable(state: &Value, name: &str) -> bool {
    let models = state["models"].as_array();
    models.is_some_and(|all| {
        all.iter()
            .any(|m| m["name"] == name && m["state"] == "usable")
    })
}

/// A suggested scan pack and the pages read without it, for one index and choice.
#[cfg(target_os = "linux")]
type Hint = Option<(String, Option<(String, u64)>)>;

#[derive(Default)]
pub struct Transfers {
    running: Option<(String, Child)>,
    last: Option<(String, String)>,
    /// The person pressed "Stop the download" for the one that runs.
    stopping: bool,
    pub speed: crate::waiting::Speed,
    #[cfg(target_os = "linux")]
    hint: std::cell::RefCell<Hint>,
    /// Tesseract's own languages, listed once per window.
    system_languages: std::cell::RefCell<Option<Vec<String>>>,
}

impl Transfers {
    /// Tesseract's languages from the first listing in this window.
    fn system_languages(&self, list: impl FnOnce() -> Vec<String>) -> Vec<String> {
        let mut kept = self.system_languages.borrow_mut();
        if jsr_engine::plant("desktop-lists-languages-each-time") {
            *kept = None;
        }
        kept.get_or_insert_with(list).clone()
    }

    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    pub fn list(&self, mine: &Mine) -> Result<Value, String> {
        let system_ocr = jsr_scans::cheap::on_path();
        let listing = mine.models().map_err(|e| e.to_string())?;
        #[cfg(target_os = "linux")]
        // The suggested pack, and how many pages of scans and photos were read without it.
        let language_hint = (|| {
            if !system_ocr {
                return None;
            }
            let settings = mine.settings().ok()?.settings;
            let scope = crate::identity::scope(&settings);
            let index = mine.open_recorded().ok()?;
            let key = format!(
                "{}:{}:{}",
                index.at(),
                scope,
                settings.ocr_languages.join(",")
            );
            if let Some((last, code)) = &*self.hint.borrow()
                && last == &key
            {
                return code.clone();
            }
            let code = index
                .scan_language_hint(&settings)
                .ok()?
                .map(|c| (c.to_owned(), index.pages_read_without(c)));
            let latest = mine.settings().ok()?.settings;
            if crate::identity::scope(&latest) != scope
                || latest.ocr_languages != settings.ocr_languages
            {
                return None;
            }
            *self.hint.borrow_mut() = Some((key, code.clone()));
            code
        })();
        #[cfg(not(target_os = "linux"))]
        let language_hint: Option<(String, u64)> = None;
        let (language_hint, read_without) = language_hint.unzip();
        // Languages Tesseract already has: runs use them without a download. Listed once
        // per window, on the desk thread, never the window's: the listing is killed after
        // two seconds, and a hanging tesseract only delays this first answer.
        let system_languages = if system_ocr {
            self.system_languages(|| {
                jsr_scans::cheap::installed_languages(std::time::Duration::from_secs(2))
                    .unwrap_or_default()
            })
        } else {
            Vec::new()
        };
        let models: Vec<_> = listing
            .models
            .into_iter()
            .map(|e| {
                let missing = mine.model_prerequisite(e.name, system_ocr);
                // Told before the download too. It is of use without them, for photos.
                let lacks = match e.name {
                    LOOK => jsr_scans::film::lacks(),
                    _ => None,
                };
                json!({"name":e.name,"purpose":e.purpose,"source":e.hosts,"size":e.size,
                   "licence":e.licence,"digest":e.digest,"state":e.status.state,
                   "why":e.status.why,"bytes":e.bytes,"missing":missing,"lacks":lacks})
            })
            .collect();
        Ok(
            json!({"kind":"models","items":models,"systemOcr":system_ocr,"systemLanguages":system_languages,"languageHint":language_hint,"readWithoutHint":read_without,
                  "active":self.running.as_ref().map(|(name,_)| name),"last":self.last}),
        )
    }

    pub fn start(&mut self, mine: &Mine, name: &str, digest: &str) -> Result<(), String> {
        if self.busy() {
            return Err("One download is already running in this window.".into());
        }
        let listing = mine.models().map_err(|e| e.to_string())?;
        let Some(entry) = listing
            .models
            .iter()
            .find(|e| e.name == name && e.digest == digest)
        else {
            return Err("This download has changed. Look at it again before downloading.".into());
        };
        if let Some(reason) = mine.model_prerequisite(name, jsr_scans::cheap::on_path()) {
            return Err(reason);
        }
        if entry.status.state == "usable" {
            return Err("This download is already ready.".into());
        }
        let exe = crate::support::program(mine.programs()).ok_or(crate::support::MISSING)?;
        let mut cmd = Command::new(exe);
        let child = jsr_sys::no_window(&mut cmd)
            .args(jsr_sys::installed::arguments())
            .args([
                "models",
                "fetch",
                entry.name,
                "--agree-digest",
                entry.digest,
                "--hears-stop",
            ])
            .current_dir(mine.programs())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Couldn't start the download: {e}"))?;
        self.running = Some((name.to_owned(), child));
        (self.last, self.stopping) = (None, false);
        Ok(())
    }

    /// Ends the download this window began. What has been loaded stays for the next time.
    pub fn stop(&mut self) {
        if let Some((_, child)) = &mut self.running
            && let Some(input) = &mut child.stdin
        {
            self.stopping = input.write_all(b"stop\n").is_ok();
        }
    }

    /// Safe to call from the ordinary native status tick; never waits on IO.
    pub fn finished(&mut self) -> Option<bool> {
        let (name, child) = self.running.as_mut()?;
        let ended = child.try_wait();
        // Ended because somebody wanted it to: nothing went wrong.
        if self.stopping
            && matches!(&ended, Ok(Some(status)) if !status.success())
            && !jsr_engine::plant("desktop-stopped-download-failed")
        {
            self.running = None;
            return Some(false);
        }
        let (ok, message) = match ended {
            Ok(None) => return None,
            Ok(Some(status)) if status.success() => (true, "Ready to use.".to_owned()),
            Ok(Some(_)) => (false, "The download did not finish. Try again.".to_owned()),
            Err(_) => (
                false,
                "It is not certain whether the download finished. Open the settings again to see."
                    .to_owned(),
            ),
        };
        if !ok {
            crate::events::record(crate::events::Event::Download);
        }
        self.last = Some((name.clone(), message));
        self.running = None;
        Some(ok)
    }
}

#[cfg(test)]
mod tests {
    use super::Transfers;
    use std::cell::Cell;

    #[cfg(unix)]
    #[test]
    fn a_download_somebody_stopped_is_no_failure() {
        let ends = |told: bool| {
            let mut transfers = Transfers::default();
            let child = std::process::Command::new("/bin/sh")
                .args(["-c", "read said; exit 1"])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            transfers.running = Some(("a".into(), child));
            if told {
                transfers.stop();
            } else {
                transfers.running.as_mut().unwrap().1.stdin = None;
            }
            loop {
                if let Some(ok) = transfers.finished() {
                    return (ok, transfers.last.is_some(), transfers.busy());
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        assert_eq!(ends(true), (false, false, false));
        assert_eq!(ends(false), (false, true, false));
    }

    #[test]
    fn tesseract_languages_are_listed_once_per_window() {
        let mut transfers = Transfers::default();
        let calls = Cell::new(0);
        let list = || {
            calls.set(calls.get() + 1);
            vec!["eng".to_owned()]
        };
        assert_eq!(transfers.system_languages(list), ["eng"]);
        assert_eq!(transfers.system_languages(list), ["eng"]);
        assert_eq!(
            calls.get(),
            1,
            "a second models request lists nothing again"
        );
        transfers = Transfers::default();
        transfers.system_languages(list);
        assert_eq!(calls.get(), 2, "a new window lists once");
    }
}
