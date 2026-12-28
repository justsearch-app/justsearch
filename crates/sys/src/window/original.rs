//! Validate an already chosen local document. Never turn its name into a
//! command, URI, shell text or a new file. Associations can still fail: the
//! caller must report acceptance as a request, not proof of what another app did.
use crate::leads_elsewhere;
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io,
    path::{Path, PathBuf},
};

fn changed() -> io::Error {
    io::Error::other("The location changed or contains a link.")
}

// Some desktop viewers convert GIO's native path to Unicode before opening it.
// A lossy conversion can select a different existing file, even when the held
// file was verified. Keep such names usable internally, never hand them off.
#[cfg(target_os = "linux")]
fn viewer_name(path: &Path) -> io::Result<&str> {
    path.to_str().ok_or_else(|| {
        io::Error::other(
            "Another app can’t represent this file or folder name exactly. Nothing was opened. Read the saved text here instead.",
        )
    })
}

fn present(info: &Metadata) -> bool {
    if leads_elsewhere(info) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if crate::windows_file_unavailable(info.file_attributes()) {
            return false;
        }
    }
    true
}

fn ordinary(path: &Path) -> io::Result<()> {
    if !path.is_absolute() {
        return Err(changed());
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return Err(changed());
        };
        if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) {
            return Err(changed());
        }
        for c in path.components() {
            if let Component::Normal(name) = c {
                let name = name.to_str().ok_or_else(changed)?;
                if name.contains([':', '/', '\\']) || name.ends_with([' ', '.']) {
                    return Err(changed());
                }
                let stem = name
                    .split('.')
                    .next()
                    .unwrap_or_default()
                    .trim_end()
                    .to_ascii_uppercase();
                if matches!(
                    stem.as_str(),
                    "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                ) || (stem.starts_with("COM") || stem.starts_with("LPT"))
                    && stem.len() == 4
                    && stem.as_bytes()[3].is_ascii_digit()
                {
                    return Err(changed());
                }
            }
        }
    }
    // Check from the root, so a link above the leaf is refused before
    // consulting any children behind it.
    for parent in path
        .ancestors()
        .skip(1)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let info = fs::symlink_metadata(parent)?;
        #[cfg(windows)]
        let away = {
            use std::os::windows::fs::MetadataExt;
            crate::windows_directory_unavailable(info.file_attributes())
        };
        #[cfg(not(windows))]
        let away = false;
        if leads_elsewhere(&info) || !info.is_dir() || away {
            return Err(changed());
        }
    }
    let leaf = fs::symlink_metadata(path)?;
    if !present(&leaf)
        || !leaf.is_file()
        || path.canonicalize()? != crate::canonical_form(path.to_owned())
    {
        return Err(changed());
    }
    Ok(())
}

pub struct Original {
    file: File,
    path: PathBuf,
    stamp: Vec<u8>,
    pub length: u64,
}

impl Original {
    pub fn at(path: PathBuf) -> io::Result<Self> {
        Self::held(path, true)
    }

    /// To be read here for as long as someone likes: meanwhile it can be moved, changed and deleted
    /// as if nothing read it, and `confirm` tells.
    pub fn free(path: PathBuf) -> io::Result<Self> {
        Self::held(path, false)
    }

    fn held(path: PathBuf, still: bool) -> io::Result<Self> {
        ordinary(&path)?;
        let mut options = OpenOptions::new();
        options.read(true);
        crate::no_follow(&mut options);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Keep this path and its bytes stable through the call to Windows.
            if still {
                options.share_mode(1);
            }
        }
        #[cfg(not(windows))]
        let _ = still;
        let file = options.open(&path)?;
        let info = file.metadata()?;
        let original = Self {
            file,
            path,
            stamp: crate::file_stamp(&info),
            length: info.len(),
        };
        original.confirm()?;
        Ok(original)
    }

    pub fn reader(&self) -> io::Result<File> {
        self.file.try_clone()
    }

    pub fn confirm(&self) -> io::Result<()> {
        crate::opened_without_links(&self.file, &self.path)?;
        if !crate::same_file(&self.file, &self.path)? {
            return Err(changed());
        }
        let current = self.file.metadata()?;
        if !present(&current)
            || current.len() != self.length
            || crate::file_stamp(&current) != self.stamp
        {
            return Err(changed());
        }
        ordinary(&self.path)
    }

    /// The caller has checked the bytes against the served reading, or the size and time of a
    /// video or recording against the index. All
    /// decisions below use this same held handle and unchanged native name.
    #[cfg(target_os = "linux")]
    pub fn launch(&self, mime: &'static str, still_wanted: impl Fn() -> bool) -> io::Result<()> {
        use gtk::gio::{self, prelude::*};
        use std::os::unix::fs::PermissionsExt;
        if self.file.metadata()?.permissions().mode() & 0o111 != 0 {
            return Err(io::Error::other("This file is marked executable."));
        }
        let name = viewer_name(&self.path)?;
        let handler = gio::AppInfo::default_for_type(mime, false).ok_or_else(|| {
            io::Error::other("No application is set up for this kind of document.")
        })?;
        let file = gio::File::for_path(name);
        self.confirm()?;
        if !still_wanted() {
            return Err(io::Error::other("Cancelled."));
        }
        handler
            .launch(&[file], None::<&gio::AppLaunchContext>)
            .map_err(|e| io::Error::other(e.to_string()))
    }

    /// Ask the file manager to show this file in its folder. Nothing in the file is opened.
    #[cfg(target_os = "linux")]
    pub fn show(&self, still_wanted: impl Fn() -> bool) -> io::Result<()> {
        use gtk::gio::{self, prelude::*};
        viewer_name(&self.path)?;
        let folder = self.path.parent().ok_or_else(changed)?;
        self.confirm()?;
        if !still_wanted() {
            return Err(io::Error::other("Cancelled."));
        }
        // File managers that can select the file answer here; the others open its folder.
        let uris = vec![gio::File::for_path(&self.path).uri().to_string()];
        let asked =
            gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).and_then(|bus| {
                bus.call_sync(
                    Some("org.freedesktop.FileManager1"),
                    "/org/freedesktop/FileManager1",
                    "org.freedesktop.FileManager1",
                    "ShowItems",
                    Some(&(uris, "").to_variant()),
                    None,
                    gio::DBusCallFlags::NONE,
                    4000,
                    gio::Cancellable::NONE,
                )
            });
        if asked.is_ok() {
            return Ok(());
        }
        gio::AppInfo::default_for_type("inode/directory", false)
            .ok_or_else(|| io::Error::other("No file manager is set up."))?
            .launch(
                &[gio::File::for_path(folder)],
                None::<&gio::AppLaunchContext>,
            )
            .map_err(|e| io::Error::other(e.to_string()))
    }

    #[cfg(windows)]
    pub fn show(&self, still_wanted: impl Fn() -> bool) -> io::Result<()> {
        use windows::{
            Storage::{StorageFile, StorageFolder},
            System::{FolderLauncherOptions, Launcher},
            core::HSTRING,
        };
        let err = |e: windows::core::Error| io::Error::other(e.to_string());
        let native = |path: &Path| {
            let name = path.to_str().ok_or_else(changed)?;
            Ok::<_, io::Error>(HSTRING::from(name.strip_prefix(r"\\?\").unwrap_or(name)))
        };
        let parent = native(self.path.parent().ok_or_else(changed)?)?;
        let folder = StorageFolder::GetFolderFromPathAsync(&parent)
            .and_then(|op| op.get())
            .map_err(err)?;
        let file = StorageFile::GetFileFromPathAsync(&native(&self.path)?)
            .and_then(|op| op.get())
            .map_err(err)?;
        let options = FolderLauncherOptions::new().map_err(err)?;
        options
            .ItemsToSelect()
            .and_then(|items| items.Append(&file))
            .map_err(err)?;
        self.confirm()?;
        if !still_wanted() {
            return Err(io::Error::other("Cancelled."));
        }
        if Launcher::LaunchFolderWithOptionsAsync(&folder, &options)
            .and_then(|op| op.get())
            .map_err(err)?
        {
            Ok(())
        } else {
            Err(io::Error::other("Windows couldn’t open this folder."))
        }
    }

    #[cfg(windows)]
    pub fn launch(&self, _mime: &'static str, still_wanted: impl Fn() -> bool) -> io::Result<()> {
        use windows::{Storage::StorageFile, System::Launcher, core::HSTRING};
        let err = |e: windows::core::Error| io::Error::other(e.to_string());
        let target = self.path.to_str().ok_or_else(changed)?;
        let name = HSTRING::from(target.strip_prefix(r"\\?\").unwrap_or(target));
        let file = StorageFile::GetFileFromPathAsync(&name)
            .and_then(|op| op.get())
            .map_err(err)?;
        let handed = PathBuf::from(file.Path().map_err(err)?.to_os_string());
        if crate::canonical_form(handed) != crate::canonical_form(self.path.clone())
            || !file.IsAvailable().map_err(err)?
        {
            return Err(changed());
        }
        self.confirm()?;
        if !still_wanted() {
            return Err(io::Error::other("Cancelled."));
        }
        if Launcher::LaunchFileAsync(&file)
            .and_then(|op| op.get())
            .map_err(err)?
        {
            Ok(())
        } else {
            Err(io::Error::other(
                "Windows couldn’t hand off this document. Check the default application.",
            ))
        }
    }
}

/// Open a folder in the file manager, for a file no longer in it. Only a real folder, not a
/// link, is handed over; nothing in it is opened.
#[cfg(target_os = "linux")]
pub fn show_folder(folder: &Path, still_wanted: impl Fn() -> bool) -> io::Result<()> {
    use gtk::gio::{self, prelude::*};
    let name = viewer_name(folder)?;
    real_folder(folder)?;
    let manager = gio::AppInfo::default_for_type("inode/directory", false)
        .ok_or_else(|| io::Error::other("No file manager is set up."))?;
    if !still_wanted() {
        return Err(io::Error::other("Cancelled."));
    }
    manager
        .launch(&[gio::File::for_path(name)], None::<&gio::AppLaunchContext>)
        .map_err(|e| io::Error::other(e.to_string()))
}

#[cfg(windows)]
pub fn show_folder(folder: &Path, still_wanted: impl Fn() -> bool) -> io::Result<()> {
    use windows::{
        Storage::StorageFolder,
        System::{FolderLauncherOptions, Launcher},
        core::HSTRING,
    };
    let err = |e: windows::core::Error| io::Error::other(e.to_string());
    real_folder(folder)?;
    let name = folder.to_str().ok_or_else(changed)?;
    let native = HSTRING::from(name.strip_prefix(r"\\?\").unwrap_or(name));
    let found = StorageFolder::GetFolderFromPathAsync(&native)
        .and_then(|op| op.get())
        .map_err(err)?;
    let options = FolderLauncherOptions::new().map_err(err)?;
    if !still_wanted() {
        return Err(io::Error::other("Cancelled."));
    }
    if Launcher::LaunchFolderWithOptionsAsync(&found, &options)
        .and_then(|op| op.get())
        .map_err(err)?
    {
        Ok(())
    } else {
        Err(io::Error::other("Windows couldn’t open this folder."))
    }
}

/// Open a page in the person's browser. Only one whose address stands in the program itself.
#[cfg(target_os = "linux")]
pub fn show_page(address: &'static str) -> io::Result<()> {
    use gtk::gio;
    gio::AppInfo::launch_default_for_uri(address, None::<&gio::AppLaunchContext>)
        .map_err(|e| io::Error::other(e.to_string()))
}

#[cfg(windows)]
pub fn show_page(address: &'static str) -> io::Result<()> {
    use windows::{Foundation::Uri, System::Launcher, core::HSTRING};
    let err = |e: windows::core::Error| io::Error::other(e.to_string());
    let page = Uri::CreateUri(&HSTRING::from(address)).map_err(err)?;
    if Launcher::LaunchUriAsync(&page)
        .and_then(|op| op.get())
        .map_err(err)?
    {
        Ok(())
    } else {
        Err(io::Error::other("Windows couldn’t open this page."))
    }
}

fn real_folder(folder: &Path) -> io::Result<()> {
    let info = fs::symlink_metadata(folder)?;
    if leads_elsewhere(&info) || !info.is_dir() {
        return Err(changed());
    }
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::viewer_name;
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::Path};

    #[test]
    fn external_names_preserve_every_component_or_are_refused() {
        for bytes in [
            b"/archive/lane \x80.txt".as_slice(),
            b"/archive/lane \x81.txt",
            b"/archive/room\x80/note.txt",
        ] {
            assert!(viewer_name(Path::new(OsStr::from_bytes(bytes))).is_err());
        }
        for exact in ["/archive/lane �.txt", "/archive/Grüße/早春.txt"] {
            assert_eq!(viewer_name(Path::new(exact)).ok(), Some(exact));
        }
    }
}

#[cfg(test)]
mod held {
    use super::Original;
    use std::fs;

    #[test]
    fn a_file_that_is_only_read_here_can_be_moved_changed_and_deleted_meanwhile() {
        let folder = std::env::temp_dir().join(format!("jsr-held-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let folder = folder.canonicalize().unwrap();
        let (film, moved) = (folder.join("film.mp4"), folder.join("moved.mp4"));
        fs::write(&film, b"one").unwrap();
        // Handed to another program it stands still, where the system can do that.
        let still = Original::at(film.clone()).unwrap();
        assert_eq!(fs::rename(&film, &moved).is_err(), cfg!(windows));
        drop(still);
        if moved.exists() {
            fs::rename(&moved, &film).unwrap();
        }
        let free = Original::free(film.clone()).unwrap();
        free.confirm().unwrap();
        fs::rename(&film, &moved).unwrap();
        assert!(free.confirm().is_err());
        fs::write(&moved, b"other").unwrap();
        fs::remove_file(&moved).unwrap();
        fs::remove_dir_all(&folder).unwrap();
    }
}
