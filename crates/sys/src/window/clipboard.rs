//! What a person copies goes to other programs as files, and as words for places that take only
//! words. The caller has decided which files these are; nothing here comes from a page.
use std::{io, path::PathBuf};

/// Files and words that are ready for the clipboard of the system.
pub struct Copied {
    #[cfg(target_os = "linux")]
    offers: Vec<(&'static str, Vec<u8>)>,
    #[cfg(windows)]
    package: windows::ApplicationModel::DataTransfer::DataPackage,
}

#[cfg(target_os = "linux")]
impl Copied {
    /// Every name the file managers look for; each program takes the one it knows.
    pub fn new(files: &[PathBuf], words: &str) -> io::Result<Self> {
        use gtk::gio::{self, prelude::*};
        let mut offers = Vec::new();
        if !files.is_empty() {
            let each: Vec<_> = (files.iter())
                .map(|file| gio::File::for_path(file).uri().to_string())
                .collect();
            let list: String = each.iter().map(|uri| format!("{uri}\r\n")).collect();
            // "copy": pasting never moves the file away from its place.
            let copy = format!("copy\n{}", each.join("\n"));
            offers.push(("text/uri-list", list.into_bytes()));
            offers.push(("x-special/gnome-copied-files", copy.into_bytes()));
        }
        for name in [
            "UTF8_STRING",
            "text/plain;charset=utf-8",
            "text/plain",
            "STRING",
            "TEXT",
        ] {
            offers.push((name, words.as_bytes().to_vec()));
        }
        Ok(Self { offers })
    }

    /// On the thread of the window.
    pub(super) fn set(self) -> io::Result<()> {
        use gtk::{TargetEntry, TargetFlags, gdk};
        let Self { offers } = self;
        let named: Vec<_> = (0_u32..)
            .zip(&offers)
            .map(|(n, (name, _))| TargetEntry::new(name, TargetFlags::empty(), n))
            .collect();
        let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
        let set = board.set_with_data(&named, move |_, asked, n| {
            if let Some((_, data)) = offers.get(n as usize) {
                asked.set(&asked.target(), 8, data);
            }
        });
        if !set {
            return Err(io::Error::other(
                "The clipboard is held by another program.",
            ));
        }
        Ok(())
    }
}

#[cfg(windows)]
impl Copied {
    /// Not on the thread of the window: Windows looks each file up.
    pub fn new(files: &[PathBuf], words: &str) -> io::Result<Self> {
        use windows::{
            ApplicationModel::DataTransfer::{DataPackage, DataPackageOperation},
            Storage::StorageFile,
            System::FolderLauncherOptions,
            core::HSTRING,
        };
        let err = |e: windows::core::Error| io::Error::other(e.to_string());
        let package = DataPackage::new().map_err(err)?;
        // Pasting never moves the file away from its place.
        package
            .SetRequestedOperation(DataPackageOperation::Copy)
            .map_err(err)?;
        package.SetText(&HSTRING::from(words)).map_err(err)?;
        // The one list of files that can be had without another library.
        let found = FolderLauncherOptions::new()
            .and_then(|options| options.ItemsToSelect())
            .map_err(err)?;
        for file in files {
            let name = file
                .to_str()
                .ok_or_else(|| io::Error::other("Windows can’t name this file exactly."))?;
            let name = HSTRING::from(name.strip_prefix(r"\\?\").unwrap_or(name));
            let item = StorageFile::GetFileFromPathAsync(&name)
                .and_then(|op| op.get())
                .map_err(err)?;
            found.Append(&item).map_err(err)?;
        }
        if !files.is_empty() {
            package.SetStorageItems(&found, true).map_err(err)?;
        }
        Ok(Self { package })
    }

    /// On the thread of the window. It stays there also after the window has closed.
    pub(super) fn set(self) -> io::Result<()> {
        use windows::ApplicationModel::DataTransfer::Clipboard;
        let err = |e: windows::core::Error| io::Error::other(e.to_string());
        Clipboard::SetContent(&self.package).map_err(err)?;
        Clipboard::Flush().map_err(err)
    }
}

#[cfg(test)]
mod tests {
    use super::Copied;
    use std::{error::Error, path::PathBuf};

    #[cfg(target_os = "linux")]
    #[test]
    fn copied_files_are_offered_as_files_that_stay_and_as_words() -> Result<(), Box<dyn Error>> {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        let odd = PathBuf::from(OsStr::from_bytes(b"/d/50% \x80#1.txt"));
        let copied = Copied::new(&["/d/Grüße 1.pdf".into(), odd], "Grüße 1.pdf\n50%")?;
        let offer = |name: &str| {
            (copied.offers.iter().find(|(n, _)| *n == name))
                .map(|(_, data)| String::from_utf8_lossy(data).into_owned())
        };
        let (one, two) = (
            "file:///d/Gr%C3%BC%C3%9Fe%201.pdf",
            "file:///d/50%25%20%80%231.txt",
        );
        assert_eq!(offer("text/uri-list"), Some(format!("{one}\r\n{two}\r\n")));
        assert_eq!(
            offer("x-special/gnome-copied-files"),
            Some(format!("copy\n{one}\n{two}"))
        );
        assert_eq!(offer("UTF8_STRING").as_deref(), Some("Grüße 1.pdf\n50%"));
        let words = Copied::new(&[], "Words")?;
        assert!(
            words
                .offers
                .iter()
                .all(|(n, _)| !n.contains('/') || n.starts_with("text/plain"))
        );
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn copied_files_are_offered_as_files_and_as_words() -> Result<(), Box<dyn Error>> {
        use windows::ApplicationModel::DataTransfer::StandardDataFormats;
        let file = std::env::temp_dir().join(format!("letter-copied-{}.txt", std::process::id()));
        std::fs::write(&file, "Words")?;
        let offers = |files: &[PathBuf]| -> Result<_, Box<dyn Error>> {
            let view = Copied::new(files, "Words")?.package.GetView()?;
            let files = view.Contains(&StandardDataFormats::StorageItems()?)?;
            Ok((files, view.Contains(&StandardDataFormats::Text()?)?))
        };
        let both = offers(std::slice::from_ref(&file));
        std::fs::remove_file(&file)?;
        assert_eq!(both?, (true, true));
        assert_eq!(offers(&[])?, (false, true));
        assert!(
            offers(&[file]).is_err(),
            "a file that is gone is no empty clipboard"
        );
        Ok(())
    }
}
