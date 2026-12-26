//! Select one data folder for an entire personal recognition pass. The system
//! folder is always a source; it is never a destination.
use super::*;
use jsr_scans::cheap::{self, Settings};
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize)]
struct CopyNote {
    source: Stamp,
    local: Stamp,
}

fn stamp(path: &Path) -> io::Result<Option<Stamp>> {
    physical_metadata(path, false)?
        .as_ref()
        .map(Stamp::read)
        .transpose()
}

fn copy_system(places: &Places, source: &Path, code: &str) -> io::Result<bool> {
    const MAX_DATA: u64 = 128 << 20;
    let place = &places.models;
    let file = format!("{code}.traineddata");
    let path = place.join("tessdata").join(&file);
    let system = source.join(file);
    let original = stamp(&system)?;
    if original.is_none() && file_metadata(place, &path)?.is_none() {
        return Ok(false);
    }
    ensure_place(places)?;
    check_parents(place, &path, true)?;
    // A changed system file replaces our own copy only, never a hand-supplied file.
    let lock = place.join(format!("{code}.lock"));
    physical_metadata(&lock, false)?;
    let _hold = ModelLock(owned::lock(&lock, false)?);
    let note = place.join(format!("{code}.system.json"));
    let old = read_json::<CopyNote>(&note)?;
    let existing = stamp(&path)?;
    if let Some(local) = existing {
        let Some(old) = old.filter(|v| v.local == local) else {
            return Ok(false);
        };
        if original.as_ref().is_none_or(|s| *s == old.source) {
            return Ok(true);
        }
    }
    let Some(source_stamp) = original.filter(|s| s.size > 0 && s.size <= MAX_DATA) else {
        return Ok(false);
    };
    if source.canonicalize()? == place.join("tessdata").canonicalize()? {
        return Ok(false);
    }
    let mut bytes = Vec::new();
    open_regular(&system)?
        .take(source_stamp.size + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 != source_stamp.size || stamp(&system)?.as_ref() != Some(&source_stamp) {
        return Ok(false);
    }
    check_parents(place, &path, false)?;
    // Check the destination before any write, including in the fault build.
    let target = if plant("languages-write-system") {
        &system
    } else {
        &path
    };
    if target.parent() != Some(place.join("tessdata").as_path()) {
        return Err(io::Error::other("not the private language folder"));
    }
    owned::replace(target, &bytes)?;
    let local = stamp(&path)?.ok_or_else(|| io::Error::other("language copy disappeared"))?;
    owned::replace(
        &note,
        &serde_json::to_vec(&CopyNote {
            source: source_stamp,
            local,
        })?,
    )?;
    Ok(true)
}

impl Mine {
    /// Called only if scans actually exist and this is a full run. Work shares
    /// the slice's remaining budget, including the admission picture.
    pub fn languages_for_run(&self, wanted: &[String], until: Instant) -> cheap::Selection {
        // One budget for the *whole* decision. A per-language cut used to
        // discard only the slow pack and publish a degraded reading.
        let end = until.min(Instant::now() + Duration::from_secs(30));
        let choice = self.select_languages(wanted, end);
        if Instant::now() >= end {
            cheap::Selection::Deferred
        } else {
            cheap::Selection::Ready(choice)
        }
    }

    fn select_languages(&self, wanted: &[String], until: Instant) -> Option<Settings> {
        let left = || {
            let time = until.saturating_duration_since(Instant::now());
            if plant("languages-probe-partial") {
                time.min(Duration::from_secs(2))
            } else {
                time
            }
        };
        if left().is_zero() {
            return None;
        }
        let sys = cheap::installation(left()).ok()?;
        let valid = |code: &str| {
            !code.is_empty()
                && code != "osd"
                && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && !(plant("languages-skip-custom") && code.bytes().any(|b| b.is_ascii_uppercase()))
        };
        let listed = |name: &str| valid(name) && sys.languages.iter().any(|v| v == name);
        // A filename in --list-langs is not evidence that Tesseract can
        // load it. Fall back to the whole private set if even one cannot
        // be used. A checked private entry then wins over corrupt system data.
        let probe = |folder: &Path, code: &str| {
            !left().is_zero()
                && cheap::probe_language_before(
                    folder,
                    probe::independent(code),
                    include_bytes!("language.png"),
                    left(),
                )
                .is_ok()
        };
        let names_only = plant("languages-name-only");
        let all = wanted.iter().all(|l| listed(l))
            && (names_only || wanted.iter().all(|l| probe(&sys.tessdata, l)));
        let own = self.places().models.join("tessdata");
        let folder = if all { &sys.tessdata } else { &own };
        let mut available = Vec::new();
        for code in wanted {
            if left().is_zero() {
                break;
            }
            if !valid(code) || available.contains(code) {
                continue;
            }
            if !all {
                // A fetched pack must have passed the catalogue's hash and probe.
                // A copied system pack has its own stamp and is probed here.
                let admitted = catalogue()
                    .ok()?
                    .iter()
                    .find(|e| e.language() && e.name == *code)
                    .is_some_and(|entry| {
                        Observation::new(self.places()).status(entry).0.state == "usable"
                    });
                if admitted {
                    available.push(code.clone());
                    continue;
                }
                if !copy_system(self.places(), &sys.tessdata, code).unwrap_or(false) {
                    continue;
                }
            }
            if (all && !names_only) || probe(folder, code) {
                available.push(code.clone());
            }
        }
        (!available.is_empty()).then(|| Settings {
            program: sys.program,
            tessdata: folder.clone(),
            language: available.join("+"),
        })
    }
}
