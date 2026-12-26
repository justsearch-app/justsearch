//! The run-state owner's bounded, fixed-code diagnostics for the desktop.
//! There is no raw-message or caller-chosen-path entry point.
use jsr_sys::{PlaceKind, owned};
use std::io::{self, Read};
const HEADER: &str = "JustSearch window events 1\n";
const MAX_ROWS: usize = 128;
const MAX_BYTES: usize = 8192;
const FILE: &str = "letter-events.log";
const CODES: &[&str] = &[
    "window-start",
    "window-error",
    "renderer-lost",
    "renderer-restored",
    "profile-refused",
    "settings-refused",
    "action-refused",
    "search-error",
    "read-error",
    "preview-error",
    "download-error",
    "schedule-error",
    "folder-check-notice",
];
#[derive(Clone, Copy)]
pub enum Event {
    Start,
    WindowError,
    Lost,
    Restored,
    Profile,
    Settings,
    Action,
    Search,
    Read,
    Preview,
    Download,
    Schedule,
    Run,
}
impl Event {
    pub fn code(self) -> &'static str {
        match self {
            Self::Start => CODES[0],
            Self::WindowError => CODES[1],
            Self::Lost => CODES[2],
            Self::Restored => CODES[3],
            Self::Profile => CODES[4],
            Self::Settings => CODES[5],
            Self::Action => CODES[6],
            Self::Search => CODES[7],
            Self::Read => CODES[8],
            Self::Preview => CODES[9],
            Self::Download => CODES[10],
            Self::Schedule => CODES[11],
            Self::Run => CODES[12],
        }
    }
}
fn next(old: &str, tick: u64, code: &str) -> Option<String> {
    if !CODES.contains(&code) {
        return None;
    }
    let mut rows: Vec<_> = if old.is_empty() {
        Vec::new()
    } else {
        let saved = old.strip_prefix(HEADER)?;
        if !saved.is_empty() && !saved.ends_with('\n') {
            return None;
        }
        let rows: Vec<_> = saved.lines().collect();
        if rows.iter().any(|l| {
            !l.split_once(' ').is_some_and(|(n, c)| {
                !n.is_empty()
                    && n.bytes().all(|b| b.is_ascii_digit())
                    && n.parse::<u64>().is_ok()
                    && CODES.contains(&c)
            })
        }) {
            return None;
        }
        rows
    };
    let start = rows.len().saturating_sub(MAX_ROWS - 1);
    let new = format!("{tick} {code}");
    rows.push(&new);
    let body = format!("{HEADER}{}\n", rows[start..].join("\n"));
    (body.len() <= MAX_BYTES).then_some(body)
}
pub fn append(tick: u64, event: Event) -> io::Result<()> {
    append_at(&jsr_sys::Places::find()?, tick, event)
}

fn append_at(places: &jsr_sys::Places, tick: u64, event: Event) -> io::Result<()> {
    let run = &places.run;
    // Windows nests the run place inside data. Mark the intended parent
    // before diagnostics can leave an apparently foreign nonempty folder.
    if run.starts_with(&places.data) {
        owned::ensure(&places.data, PlaceKind::Data)?;
    }
    owned::ensure(run, PlaceKind::Run)?;
    let _hold = owned::lock(&run.join("letter-events-lock"), false)?;
    let path = run.join(FILE);
    let mut old = String::new();
    match owned::open_read(&path) {
        Ok(file) => {
            let size = file.metadata()?.len();
            if size == 0 || size > MAX_BYTES as u64 {
                return Ok(());
            }
            file.take(MAX_BYTES as u64 + 1).read_to_string(&mut old)?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    if let Some(contents) = next(&old, tick, event.code()) {
        owned::replace(&path, contents.as_bytes())?
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn nested(case: &str) -> io::Result<(Scratch, jsr_sys::Places)> {
        let root =
            std::env::temp_dir().join(format!("jsr-window-events-{case}-{}", std::process::id()));
        fs::create_dir(&root)?;
        let data = root.join("data");
        let places = jsr_sys::Places {
            settings: root.join("settings"),
            models: data.join("models"),
            run: data.join("run"),
            data,
        };
        Ok((Scratch(root), places))
    }

    #[test]
    fn first_nested_event_leaves_a_readable_data_place() -> io::Result<()> {
        let (_scratch, places) = nested("fresh")?;
        assert!(!places.data.exists());
        append_at(&places, 1, Event::Start)?;
        owned::check(&places.data, PlaceKind::Data)?;
        owned::check(&places.run, PlaceKind::Run)?;
        assert_eq!(
            fs::read_to_string(places.run.join(FILE))?,
            format!("{HEADER}1 window-start\n")
        );
        Ok(())
    }

    #[test]
    fn nested_event_does_not_adopt_unmarked_foreign_parent() -> io::Result<()> {
        let (_scratch, places) = nested("foreign")?;
        fs::create_dir(&places.data)?;
        let kept = places.data.join("somebody-elses-file");
        fs::write(&kept, b"preserve")?;
        assert!(append_at(&places, 1, Event::Start).is_err());
        assert!(!places.run.exists());
        assert!(!places.data.join(jsr_sys::PLACE_MARKER).exists());
        assert_eq!(fs::read(&kept)?, b"preserve");
        Ok(())
    }

    #[test]
    fn bounded_events_accept_only_fixed_codes_and_never_copy_external_details() {
        let secret = "invented-secret-query file:///invented/Private.pdf";
        let event = Event::Action;
        let mut log = String::new();
        for i in 0..500 {
            log = next(&log, i, event.code()).unwrap_or_default();
        }
        assert_eq!(log.lines().count(), MAX_ROWS + 1);
        assert!(
            log.len() <= MAX_BYTES && !log.contains(secret) && log.contains("499 action-refused\n")
        );
        assert_eq!(log.lines().nth(1), Some("372 action-refused"));
        assert!(next(&log, 501, secret).is_none());
        assert!(next("somebody's file", 500, "window-start").is_none());
        assert!(next(&format!("{HEADER}1 {secret}\n"), 500, "window-start").is_none());
    }
}
