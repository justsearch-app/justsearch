//! A changed format, or `jsr rebuild`, starts a new index from the person's files. Nothing is
//! copied. One write of the registry names the new folder, and every later run goes on from
//! there. The old folder is removed once the new index has worked for a week and has
//! everything the old one had.
use super::*;
use jsr_engine::Index;

const FORMAT_CHANGED: &str = "its format changed";

pub(super) fn manual_allowed(places: &Places) -> Result<()> {
    let registry = Registry::read(places)?.ok_or_else(jsr_api::personal::no_index)?;
    let path = registry.entry()?.path()?;
    if !safe_index(&path)? {
        return Err(jsr_api::personal::no_index());
    }
    let check = Index::open_personal(&path).and_then(|index| {
        if index.reader.commit_number() == 0 {
            return Err(jsr_api::personal::no_index());
        }
        index.check().map(|_| ())
    });
    match check {
        Ok(()) => Err(Error::new(
            Kind::Refused,
            "the personal index is sound; jsr run goes on with files still to be read",
        )),
        Err(e)
            if matches!(e.kind, Kind::Damaged | Kind::Refused | Kind::AnotherForm)
                && e.message != jsr_api::personal::NO_INDEX
                && (!e.message.contains(jsr_store::NEWER_DATA) || plant("replace-newer-words")) =>
        {
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// Points the registry at a new, unused folder when the index must be made again, and says why.
pub(super) fn prepare(
    registry: &mut Registry,
    places: &Places,
    manual: bool,
) -> Result<Option<&'static str>> {
    let why = if manual {
        "you asked for it"
    } else if jsr_api::personal::older_index(registry.entry()?)? && !plant("older-index-kept") {
        FORMAT_CHANGED
    } else {
        return Ok(None);
    };
    start_new(registry, places, why)?;
    Ok(Some(why))
}

/// The index could not be opened. If that is because it was saved in an older form, the
/// registry points at a new one afterwards.
pub(super) fn after_refusal(
    registry: &mut Registry,
    places: &Places,
    error: Error,
) -> Result<&'static str> {
    if error.kind != Kind::AnotherForm
        || !jsr_engine::saved_in_older_form(&registry.entry()?.path()?)
        || plant("older-index-kept")
    {
        return Err(error);
    }
    start_new(registry, places, FORMAT_CHANGED)?;
    Ok(FORMAT_CHANGED)
}

fn start_new(registry: &mut Registry, places: &Places, why: &'static str) -> Result<()> {
    let entry = registry.entry()?;
    let old = entry.path()?;
    let mut number = entry.number;
    let path = loop {
        number = number
            .checked_add(1)
            .ok_or_else(|| Error::new(Kind::Refused, "index slot numbers exhausted"))?;
        let path = places.index(number);
        if !occupied(&path)? {
            break path;
        }
    };
    let mut entry = index_entry(number, &path);
    entry.because = Some(why.into());
    let earlier = registry.entry()?.number;
    registry.form = REGISTRY_FORM;
    registry.indexes = vec![entry];
    stop("replace-before-registry");
    // What earlier looks found says nothing about an index that has read no file yet.
    if !plant("replace-keeps-looks") {
        match owned::remove_entry(&places.run.join("looks.json")) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    jsr_api::personal::forgetting::replaced(places, earlier)?;
    registry.save(places)?;
    stop("replace-registered");
    println!("new index: {why}; your files are read again");
    if fs::symlink_metadata(&old).is_ok() {
        println!(
            "the old index is no longer used and is removed once the new one is a week old and has everything: {}",
            display_path(&old)
        );
    }
    Ok(())
}

fn occupied(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
