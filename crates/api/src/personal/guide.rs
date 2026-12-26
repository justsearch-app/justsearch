//! The Space "How it works": files that come with the program and say how it is used. They
//! are read into a small index of their own, so that no search of the person's files finds
//! them and no search there finds anything else.
use super::{Mine, folder_scope};
use jsr_engine::{Error, Kind, Result, plant};
use jsr_sys::owned;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// The guide in one language. Each has a folder, names and an index of its own, so that the cards
/// of one stay whole while a person goes on to the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guide {
    English,
    German,
}

impl Guide {
    pub const ALL: [Self; 2] = [Self::English, Self::German];

    pub(super) fn folder(self) -> &'static str {
        jsr_sys::GUIDE_FOLDERS[usize::from(self == Self::German)]
    }

    pub fn names(self) -> [&'static str; 14] {
        match self {
            Self::English => FILES,
            Self::German => {
                let mut names = FILES;
                names[..GERMAN.len()].copy_from_slice(&GERMAN);
                names
            }
        }
    }
}

/// These names stay once they were published, only what is in the files changes: the cards of
/// a person, an update and "Delete all data" know the files by them.
const FILES: [&str; 14] = [
    "1 Find a file.pdf",
    "2 Keep a file.pdf",
    "3 Find a photo.pdf",
    "4 Keep a passage.pdf",
    "5 Copy several.pdf",
    "What Settings can add.pdf",
    "What the switches do.pdf",
    "Switch Spaces.pdf",
    "Remove a Space.pdf",
    "IMG_4870.jpg",
    "IMG_5201.jpg",
    "IMG_5204.jpg",
    "IMG_5209.jpg",
    "IMG_5213.jpg",
];
/// The pages in German; the photos are the same.
const GERMAN: [&str; 9] = [
    "1 Datei finden.pdf",
    "2 Datei behalten.pdf",
    "3 Foto finden.pdf",
    "4 Textstelle behalten.pdf",
    "5 Mehrere kopieren.pdf",
    "Was Downloads bringen.pdf",
    "Was die Schalter bewirken.pdf",
    "Spaces wechseln.pdf",
    "Space entfernen.pdf",
];
/// Which files were read last; written once their index is there.
pub(super) const MADE: &str = "made";
pub(super) const LOCK: &str = "lock";

/// Where its files lie, as its own settings name them.
pub fn files(places: &jsr_sys::Places, guide: Guide) -> PathBuf {
    root(places, guide).join("files")
}

fn root(places: &jsr_sys::Places, guide: Guide) -> PathBuf {
    places.data.join(guide.folder())
}

impl Mine {
    /// Its own index and settings, beside the person's.
    pub fn guide(&self, guide: Guide) -> Self {
        Self {
            programs: self.programs.clone(),
            places: self.places.below(&root(&self.places, guide)),
        }
    }

    /// The index that answers for these folders: the person's, or that of a guide.
    pub fn of_scope(programs: impl Into<PathBuf>, scope: &str) -> Result<Self> {
        let mine = Self::new(programs)?;
        let own = |guide: &Guide| mine.guide_scope(*guide).is_some_and(|own| own == scope);
        let guide = Guide::ALL.into_iter().find(own);
        Ok(match guide {
            Some(guide) if !plant("guide-asks-the-persons-index") => mine.guide(guide),
            _ => mine,
        })
    }

    /// What stands for the guide's folder in a search. None while there is no guide, and
    /// never for another folder, whatever its settings say.
    pub fn guide_scope(&self, guide: Guide) -> Option<String> {
        let settings = self.guide(guide).settings().ok()?.settings;
        let own = files(&self.places, guide);
        let alone = settings.folders.len() == 1 && settings.folders[0].path == own;
        (alone || plant("guide-of-any-folder")).then(|| folder_scope(&settings))
    }

    pub fn guide_stands(&self, guide: Guide, contents: &[(&str, &[u8])], made: &str) -> bool {
        let here = |name: &str, bytes: &[u8]| {
            let file = files(&self.places, guide).join(name);
            fs::read(file).is_ok_and(|is| is == bytes || plant("guide-overwritten-file-stays"))
        };
        owned::read(&root(&self.places, guide).join(MADE)).is_ok_and(|said| said == made.as_bytes())
            && contents.iter().all(|(name, bytes)| here(name, bytes))
            && self.guide_scope(guide).is_some()
            && self.guide(guide).open_recorded().is_ok()
    }

    /// The files are there and can be searched. `made` names these files: with another name
    /// than last time, or when any part is missing, all of it is made anew.
    pub fn make_guide(
        &self,
        guide: Guide,
        contents: &[(&str, &[u8])],
        made: &str,
        patience: Duration,
    ) -> Result<()> {
        if self.guide_stands(guide, contents, made) {
            return Ok(());
        }
        owned::ensure(&self.places.data, jsr_sys::PlaceKind::Data)?;
        let root = root(&self.places, guide);
        folder(&root)?;
        // Two windows that open at once make it once.
        let _hold = owned::lock(&root.join(LOCK), true)?;
        if self.guide_stands(guide, contents, made) {
            return Ok(());
        }
        for part in ["config", "data", "state", "cache"] {
            match owned::remove_tree(&root.join(part)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        let until = Instant::now() + patience;
        let files = files(&self.places, guide);
        folder(&files)?;
        for (name, bytes) in contents {
            if Instant::now() >= until {
                return Err(Error::new(Kind::Refused, "Making the guide took too long."));
            }
            write(&files.join(name), bytes)?;
        }
        self.guide_run(&root, &["folders".as_ref(), "add".as_ref(), &files], until)?;
        self.guide_run(&root, &["run".as_ref()], until)?;
        if self.guide_scope(guide).is_none() || self.guide(guide).open_recorded().is_err() {
            return Err(Error::new(Kind::Refused, "The guide could not be read."));
        }
        owned::replace(&root.join(MADE), made.as_bytes())?;
        Ok(())
    }

    fn guide_run(&self, root: &Path, args: &[&Path], until: Instant) -> Result<()> {
        let mut child = jsr_sys::no_window(&mut Command::new(self.program("jsr")))
            .args(jsr_sys::installed::arguments())
            .args(args)
            .envs(jsr_sys::environment(root))
            .current_dir(&self.programs)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        match ended(&mut child, until) {
            Ok(Some(true)) => Ok(()),
            other => {
                let _ = child.kill();
                let _ = child.wait();
                let why = match other {
                    Ok(Some(_)) => "The guide could not be read.",
                    _ => "Reading the guide took too long.",
                };
                Err(Error::new(Kind::Refused, why))
            }
        }
    }
}

/// Whether it ended well; None when it is still going.
fn ended(child: &mut Child, until: Instant) -> io::Result<Option<bool>> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status.success()));
        }
        if Instant::now() >= until {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Not forced onto the disk one by one, which takes seconds each where the disk is busy: what a
/// power cut leaves half written is seen by its contents and made anew.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    owned::remove_entry(path)?;
    owned::create(path)?.write_all(bytes)
}

fn folder(path: &Path) -> Result<()> {
    match owned::make_private_folders(path, false) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e.into()),
        _ => {}
    }
    // Never through a link to somewhere else.
    let meta = fs::symlink_metadata(path)?;
    if (!meta.is_dir() || jsr_sys::linked(&meta)) && !plant("guide-through-a-link") {
        return Err(Error::new(Kind::Refused, "The guide's folder is in use."));
    }
    Ok(())
}
