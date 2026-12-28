//! The persistent registry and the read-only compatibility guard.
use super::safe_index;
use jsr_engine::{Error, Kind, Result};
use jsr_settings::{Settings, decode_path, path_fields};
use jsr_sys::{Places, met, owned};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

pub const REGISTRY_FORM: u64 = if cfg!(feature = "test-new-search") {
    2
} else {
    1
};

#[derive(Deserialize, Serialize)]
pub struct Registry {
    pub form: u64,
    pub indexes: Vec<Registered>,
    pub model_consents: Vec<Value>,
    #[serde(flatten)]
    pub extensions: BTreeMap<String, Value>,
}

#[derive(Deserialize, Serialize)]
pub struct Registered {
    pub number: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path_hex: Option<String>,
    pub version: String,
    pub forms: Forms,
    /// Why this index replaced an earlier one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub because: Option<String>,
    #[serde(flatten)]
    pub extensions: BTreeMap<String, Value>,
}

#[derive(Deserialize, Serialize)]
pub struct Forms {
    pub settings: u64,
    pub engine: u32,
    pub commit: u32,
    pub run_table: u32,
    #[serde(flatten)]
    pub extensions: BTreeMap<String, Value>,
}

impl Registered {
    pub fn path(&self) -> Result<PathBuf> {
        let path = decode_path(self.path.clone(), self.path_hex.clone())
            .map_err(|why| Error::new(Kind::Refused, why))?;
        if !jsr_engine::plant("registry-keeps-slot-alias")
            && let (Some(parent), Some(name)) = (path.parent(), path.file_name())
        {
            // A trailing separator or "/." can make a link look like a directory
            // to symlink_metadata. Use the actual directory entry for the check.
            return Ok(parent.join(name));
        }
        Ok(path)
    }

    /// The person renamed or copied the folder that holds the data folder. The record still names
    /// the old place, and the index came along under its own name. Nothing at the old place is
    /// opened: only the slot of the same number in this data folder counts, and only if an index is
    /// in it.
    fn came_along(&mut self, places: &Places) -> Result<()> {
        let (path, here) = (self.path()?, places.index(self.number));
        if jsr_engine::plant("registry-stays-at-the-old-place")
            || self.number == 0
            || path.parent() == Some(&places.data)
            || path.file_name() != here.file_name()
            || !store_marker(&here)?
        {
            return Ok(());
        }
        let (field, value) = path_fields(&here);
        (self.path, self.path_hex) = if field == "path" {
            (Some(value), None)
        } else {
            (None, Some(value))
        };
        Ok(())
    }
}

impl Registry {
    /// The one index in use.
    pub fn entry(&self) -> Result<&Registered> {
        self.indexes
            .first()
            .ok_or_else(|| Error::new(Kind::Refused, "no registered index"))
    }

    pub fn save(&self, places: &Places) -> Result<()> {
        let mut bytes = if jsr_engine::plant("registry-drops-extensions") {
            let mut value = serde_json::to_value(self).map_err(io::Error::other)?;
            if let Some(fields) = value.as_object_mut() {
                for key in self.extensions.keys() {
                    fields.remove(key);
                }
            }
            serde_json::to_vec_pretty(&value)
        } else {
            serde_json::to_vec_pretty(self)
        }
        .map_err(io::Error::other)?;
        bytes.push(b'\n');
        owned::replace(&places.data.join("indexes.json"), &bytes)?;
        Ok(())
    }

    pub fn read(places: &Places) -> Result<Option<Self>> {
        if !safe_index(&places.data)? {
            return Ok(None);
        }
        let file = places.data.join("indexes.json");
        let refuse = |reason: &str| {
            Error::new(
                Kind::Refused,
                format!("{}: {reason}", jsr_settings::display_path(&file)),
            )
        };
        let bytes = match owned::read(&file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(refuse(&e.to_string())),
        };
        let header: Value = serde_json::from_slice(&bytes).map_err(|e| refuse(&e.to_string()))?;
        match header["form"].as_u64() {
            Some(form) if form > REGISTRY_FORM => return Err(newer_index()),
            Some(form) if form >= 1 => {}
            _ => {
                let kind = if jsr_engine::plant("registry-malformed-as-damaged") {
                    Kind::Refused
                } else {
                    Kind::AnotherForm
                };
                return Err(Error::new(
                    kind,
                    refuse("unsupported index record form").message,
                ));
            }
        }
        let mut registry: Self =
            serde_json::from_slice(&bytes).map_err(|e| refuse(&e.to_string()))?;
        for entry in &mut registry.indexes {
            entry.came_along(places)?;
        }
        let mut numbers = std::collections::BTreeSet::new();
        let mut paths = std::collections::BTreeSet::new();
        for entry in &registry.indexes {
            let path = entry.path()?;
            if entry.number == 0
                || !numbers.insert(entry.number)
                || !paths.insert(path.clone())
                || (path != places.index(entry.number)
                    && (path.parent() != Some(&places.data) || !store_marker(&path)?))
            {
                return Err(refuse(
                    "the registered path is outside or duplicates its index slot",
                ));
            }
        }
        if registry.indexes.len() != 1 {
            return Err(refuse("invalid index registry references"));
        }
        Ok(Some(registry))
    }
}

pub fn newer_index() -> Error {
    Error::new(
        Kind::AnotherForm,
        format!("{} (index-refused)", jsr_store::NEWER_DATA),
    )
}

pub fn index_marker_form(path: &Path) -> Result<Option<u32>> {
    inspect_marked(path, |_, form| Ok(form))
}

fn inspect_marked<T>(
    path: &Path,
    inspect: impl FnOnce(&Path, u32) -> Result<T>,
) -> Result<Option<T>> {
    if !safe_index(path)? {
        return Ok(None);
    }
    #[cfg(target_os = "linux")]
    let (_directory, path) = if jsr_engine::plant("newer-marker-needs-slot-listing") {
        jsr_sys::open_bound_directory(path)?
    } else {
        jsr_sys::open_searchable_directory(path)?
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        let marker = path.join(jsr_store::MARKER_NAME);
        match met::noted(fs::symlink_metadata(marker)) {
            Ok(meta)
                if meta.is_file()
                    && meta.file_attributes() & REPARSE_POINT == 0
                    && !jsr_sys::windows_file_unavailable(meta.file_attributes()) => {}
            Ok(_) => return Ok(None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        }
    }
    #[cfg(target_os = "linux")]
    let path = path.as_path();
    jsr_store::marker_form(&jsr_store::disk::RealDisk::new(path))?
        .map(|form| inspect(path, form))
        .transpose()
}

pub(super) fn numbered_slot(name: &OsStr) -> bool {
    let bytes = name.as_encoded_bytes();
    let Some((prefix, number)) = bytes.split_at_checked(b"index-".len()) else {
        return false;
    };
    jsr_sys::names_equal(prefix, b"index-")
        && number.first().is_some_and(|b| matches!(b, b'1'..=b'9'))
        && number.iter().all(u8::is_ascii_digit)
        && std::str::from_utf8(number).is_ok_and(|s| s.parse::<u64>().is_ok())
}

fn describes_newer(engine: u64, commit: u64, table: u64) -> bool {
    engine > u64::from(jsr_engine::PERSONAL_ENGINE_FORM)
        || commit > u64::from(jsr_store::COMMIT_FORM)
        || table > u64::from(jsr_store::RUN_FORM)
}

// Registry validity controls use of an index, not which local versions are
// visible. Collect names once, even when another reference cannot be resolved.
fn known_indexes(places: &Places, header: &Value) -> BTreeMap<PathBuf, bool> {
    let mut paths = BTreeMap::new();
    let direct = !jsr_engine::plant("newer-marker-needs-listing");
    let registered_only = jsr_engine::plant("newer-marker-needs-registry");
    let numbers_only = jsr_engine::plant("newer-marker-uses-only-entry-numbers");
    let number = |value: &Value| value.as_u64().filter(|n| *n != 0).map(|n| places.index(n));
    for entry in header["indexes"].as_array().into_iter().flatten() {
        let forms = &entry["forms"];
        let declared = describes_newer(
            forms["engine"].as_u64().unwrap_or_default(),
            forms["commit"].as_u64().unwrap_or_default(),
            forms["run_table"].as_u64().unwrap_or_default(),
        );
        let text = entry["path"].as_str().map(str::to_owned);
        let hex = entry["path_hex"].as_str().map(str::to_owned);
        let mut recorded = false;
        // Treat each spelling independently. Never probe outside the data
        // directory, and rebuild the final component before checking for links.
        if !numbers_only
            && !(jsr_engine::plant("newer-marker-requires-one-path-field")
                && text.is_some()
                && hex.is_some())
        {
            for path in [decode_path(text, None), decode_path(None, hex)]
                .into_iter()
                .flatten()
            {
                if path.parent() == Some(&places.data)
                    && let Some(name) = path.file_name()
                    && (direct || !numbered_slot(name))
                    && (!jsr_engine::plant("newer-ignores-recovered") || numbered_slot(name))
                {
                    *paths.entry(places.data.join(name)).or_default() |= declared;
                    recorded = true;
                }
            }
        }
        if direct
            && !registered_only
            && !jsr_engine::plant("newer-marker-ignores-displaced-slot")
            && let Some(slot) = number(&entry["number"])
        {
            *paths.entry(slot).or_default() |= declared && !recorded;
        }
    }
    if registered_only {
        return paths;
    }
    if direct {
        paths.entry(places.index(1)).or_default();
    }
    let data = &places.data;
    #[cfg(target_os = "linux")]
    let Ok((_directory, data)) = jsr_sys::open_bound_directory(data) else {
        return paths;
    };
    // Only a missing registry allows a run to adopt a marked direct child
    // under an arbitrary name. Check those candidates before run preparation.
    let recovering = !jsr_engine::plant("newer-skips-registration-candidates")
        && fs::symlink_metadata(data.join("indexes.json"))
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound);
    for entry in met::entries(data.as_path()) {
        if numbered_slot(&entry.file_name())
            || (recovering && entry.file_type().is_ok_and(|kind| kind.is_dir()))
        {
            paths
                .entry(places.data.join(entry.file_name()))
                .or_default();
        }
    }
    paths
}

/// Index folders in the data place other than the one in use, such as those a new index
/// replaced. Nothing here reads, changes or removes what they hold.
pub fn unused_indexes(places: &Places, current: &Path) -> Vec<PathBuf> {
    let mut found: Vec<_> = met::entries(&places.data)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| entry.path() != current)
        .filter(|entry| {
            numbered_slot(&entry.file_name()) || store_marker(&entry.path()).is_ok_and(|yes| yes)
        })
        .map(|entry| entry.path())
        .collect();
    found.sort();
    if jsr_engine::plant("state-hides-unused-indexes") {
        found.clear();
    }
    found
}

/// Folders in the data place whose name doesn't say that they hold an index.
pub(super) fn unnumbered(places: &Places) -> Vec<PathBuf> {
    met::entries(&places.data)
        .filter(|entry| !numbered_slot(&entry.file_name()))
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

pub const UNVERIFIED_INDEX: &str =
    "The registry reports a newer index. This program cannot verify its format (index-refused)";

pub(super) enum SlotForm {
    Supported,
    Newer,
    /// No index is there.
    None,
    Unreadable,
}

pub(super) fn slot_form(path: &Path) -> SlotForm {
    match inspect_marked(path, |path, marker| {
        if marker > jsr_store::SEARCH_FORM {
            return Ok(SlotForm::Newer);
        }
        if jsr_engine::plant("newer-trusts-marker-only") {
            return Ok(SlotForm::Supported);
        }
        let engine = jsr_engine::saved_personal_form(path)?;
        Ok(if engine > jsr_engine::PERSONAL_ENGINE_FORM {
            SlotForm::Newer
        } else {
            SlotForm::Supported
        })
    }) {
        Ok(Some(form)) => form,
        Err(error) if error.is_newer_form() => SlotForm::Newer,
        Ok(None) => SlotForm::None,
        Err(_) => SlotForm::Unreadable,
    }
}

/// Only older-program refusal is special here. Other unreadable state is
/// diagnosed by the command that owns it.
fn refuse_newer_index(places: &Places) -> Result<()> {
    refuse_newer_index_by(places, slot_form)
}

pub(super) fn refuse_newer_index_by(
    places: &Places,
    mut form: impl FnMut(&Path) -> SlotForm,
) -> Result<()> {
    if super::erase::unfinished(places) {
        return Err(Error::new(Kind::Refused, super::erase::UNFINISHED));
    }
    if !safe_index(&places.data).unwrap_or(false) {
        return Ok(());
    }
    let header = owned::read(&places.data.join("indexes.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .unwrap_or_default();
    if header["form"].as_u64().is_some_and(|n| n > REGISTRY_FORM) {
        return Err(newer_index());
    }
    let mut uncertain = false;
    for (path, declared) in known_indexes(places, &header) {
        if declared && jsr_engine::plant("newer-marker-trusts-entry-forms") {
            return Err(newer_index());
        }
        match form(&path) {
            SlotForm::Newer => return Err(newer_index()),
            SlotForm::Supported => {}
            SlotForm::None | SlotForm::Unreadable => uncertain |= declared,
        }
    }
    if uncertain && !jsr_engine::plant("newer-assumes-unreadable-supported") {
        return Err(Error::new(Kind::AnotherForm, UNVERIFIED_INDEX));
    }
    Ok(())
}

pub fn refuse_newer(places: &Places) -> Result<()> {
    check_compatibility(places, &Settings::read_for_run(places))
}

/// A run uses the same settings snapshot for compatibility and work selection.
/// Check again under its lock, before any journal or registry changes.
pub fn check_compatibility(places: &Places, settings: &Result<Settings>) -> Result<()> {
    if let Err(error) = settings
        && error.kind == Kind::AnotherForm
    {
        return Err(Error::new(error.kind, &error.message));
    }
    refuse_newer_index(places)
}

/// Whether this program must make the index again: its recorded or marked format is older. The
/// forms saved inside it are seen when it is opened (`jsr_engine::saved_in_older_form`).
pub fn older_index(entry: &Registered) -> Result<bool> {
    let forms = &entry.forms;
    if forms.engine < jsr_engine::PERSONAL_ENGINE_FORM
        || forms.commit < jsr_store::COMMIT_FORM
        || forms.run_table < jsr_store::RUN_FORM
    {
        return Ok(true);
    }
    let marked = index_marker_form(&entry.path()?);
    Ok(matches!(marked, Ok(Some(form)) if form < jsr_store::SEARCH_FORM))
}

pub fn registered(places: &Places) -> Result<Option<PathBuf>> {
    Registry::read(places)?
        .map(|registry| registry.entry()?.path())
        .transpose()
}

/// Whether a physical folder holds this store's marker, of any declared form.
pub fn store_marker(path: &Path) -> Result<bool> {
    Ok(index_marker_form(path)?.is_some())
}

impl super::Mine {
    /// The days of the files, in a file of the data place that can be worked out again at any time.
    pub fn keep_days(
        &self,
        days: &crate::gather::days::Days,
        index: &crate::SearchIndex,
    ) -> jsr_engine::Result<()> {
        let path = self.places.data.join(crate::gather::days::FILE);
        Ok(jsr_sys::owned::replace(&path, &days.saved(index)?)?)
    }
}
