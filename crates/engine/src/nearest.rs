//! What a person looks for first, among files that wait equally long. A first index of a whole
//! home folder takes minutes to hours: papers (scanned PDFs among them) come before pictures,
//! a camera's photos and hidden folders (caches, thumbnails, the bin) last, and newer files
//! before older ones. A screenshot or a picture kept in a folder of papers is likely to hold
//! writing, so it waits with the pictures, not with the camera's photos.
use std::{cmp::Reverse, collections::VecDeque};

/// The class of a camera's photos.
pub(super) const PHOTO: u8 = 2;

/// The sort key of a waiting place: its class, then newest first.
pub(super) fn turn(key: &[u8], kind: &str, mtime: i128) -> (u8, Reverse<i128>) {
    // A place's key is its folder and its path, components separated by 0 (`model::place_key`).
    let path = key.get(10..).unwrap_or_default();
    let mut parts = path.split(|b| *b == 0);
    let class = if parts.clone().any(|part| part.starts_with(b".")) {
        3
    } else if kind != "picture" {
        0
    } else {
        let name = parts.next_back().unwrap_or_default();
        let mut folders = parts;
        let papers =
            folders.clone().any(papers_folder) && !crate::plant("nearest-papers-folder-ignored");
        if papers || screenshot(name) && !crate::plant("nearest-screenshot-is-a-photo") {
            1
        } else if camera_name(name)
            || screenshot(name)
            || folders.any(|part| part.eq_ignore_ascii_case(b"DCIM"))
        {
            PHOTO
        } else {
            1
        }
    };
    (class, Reverse(mtime))
}

/// A name a camera, a phone or a messenger gave: IMG_1234, PXL_…, DSC01234, 20240315_123456.
fn camera_name(name: &[u8]) -> bool {
    const STARTS: [&[u8]; 7] = [
        b"img_",
        b"img-",
        b"pxl_",
        b"dsc",
        b"mvimg_",
        b"whatsapp image",
        b"signal-",
    ];
    // What a person adds ("DSC-Vertrag", "IMG_Beleg") makes it a paper again.
    let numbered = |rest: &[u8]| {
        rest.iter()
            .find(|b| !matches!(b, b' ' | b'_' | b'-'))
            .is_some_and(u8::is_ascii_digit)
    };
    STARTS.iter().any(|start| {
        name.get(..start.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(start))
            && numbered(&name[start.len()..])
    }) || name.len() > 15
        && name[..8].iter().all(u8::is_ascii_digit)
        && matches!(name[8], b'_' | b'-')
        && name[9..15].iter().all(u8::is_ascii_digit)
}

/// A screen's picture: "Screenshot 2024-03-15 …", "Screen Shot …", "Bildschirmfoto …", "Capture d’écran …".
fn screenshot(name: &[u8]) -> bool {
    const STARTS: [&[u8]; 5] = [
        b"screenshot",
        b"screen shot",
        b"bildschirmfoto",
        b"capture d",
        b"schermafbeelding",
    ];
    STARTS.iter().any(|start| {
        name.get(..start.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(start))
    })
}

/// A folder a person keeps papers in, in the languages of the release.
fn papers_folder(name: &[u8]) -> bool {
    const NAMES: [&[u8]; 22] = [
        b"documents",
        b"dokumente",
        b"documenti",
        b"documentos",
        b"documenten",
        b"scans",
        b"scan",
        b"belege",
        b"receipts",
        b"rechnungen",
        b"invoices",
        b"unterlagen",
        b"papers",
        b"papiere",
        b"briefe",
        b"letters",
        b"steuer",
        b"taxes",
        b"vertr\xc3\xa4ge",
        b"contracts",
        b"versicherungen",
        b"insurance",
    ];
    NAMES.iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// Photos in the order in which writing on them is likely. A phone holds thousands, a few of
/// them photographed letters and receipts, and one takes seconds to read: a look costs a small
/// part of that (`jsr_scans::signs`). A few of the newest are read without it. Then all are
/// looked at, and what is clearly a page is read at once; the others follow by their count,
/// among them now and then the newest, so that what a look misses does not wait for the end.
#[derive(Default)]
pub(super) struct PhotoOrder {
    /// Newest first, not yet looked at.
    waiting: VecDeque<Waiting>,
    /// To be read next.
    ready: VecDeque<Waiting>,
    /// Looked at, for later, newest first.
    looked: Vec<(u32, Waiting)>,
    begun: bool,
}
/// A folder's position and the place's key.
type Waiting = (usize, Vec<u8>);

impl PhotoOrder {
    /// Every run begins with so many, so they take only a small part of its time.
    const NEWEST: usize = 12;
    const LOOKS: usize = 64;
    /// After so many by their count comes one by its time.
    const BY_COUNT: usize = 8;
    /// Where a photo stands whose count is not known: behind the likely ones.
    const UNKNOWN: u32 = 35;

    pub(super) fn wait(&mut self, photo: Waiting) {
        self.waiting.push_back(photo);
    }
    pub(super) fn is_empty(&self) -> bool {
        self.waiting.is_empty() && self.ready.is_empty() && self.looked.is_empty()
    }
    /// The next photo to read. `look` says how much one looks like writing, if that is known;
    /// its outer None ends the looks, and then there is no next one.
    pub(super) fn next(
        &mut self,
        mut look: impl FnMut(&Waiting) -> crate::Result<Option<Option<u32>>>,
    ) -> crate::Result<Option<Waiting>> {
        if !self.waiting.is_empty() && !std::mem::replace(&mut self.begun, true) {
            let newest = self.waiting.len().min(Self::NEWEST);
            self.ready.extend(self.waiting.drain(..newest));
        }
        while self.ready.is_empty() && !self.waiting.is_empty() {
            let mut pages = Vec::new();
            for _ in 0..Self::LOOKS {
                let Some(photo) = self.waiting.front() else {
                    break;
                };
                let Some(count) = look(photo)? else {
                    // What this batch found waits with the others.
                    self.looked.append(&mut pages);
                    return Ok(None);
                };
                let count = count.unwrap_or(Self::UNKNOWN);
                let kept = if count >= jsr_scans::signs::PAGE {
                    &mut pages
                } else {
                    &mut self.looked
                };
                kept.extend(self.waiting.pop_front().map(|photo| (count, photo)));
            }
            // Equal ones stay newest first.
            pages.sort_by_key(|(count, _)| Reverse(*count));
            self.ready.extend(pages.into_iter().map(|(_, photo)| photo));
        }
        if self.ready.is_empty() {
            self.by_count();
        }
        Ok(self.ready.pop_front())
    }
    fn by_count(&mut self) {
        let mut photos: Vec<_> = self.looked.drain(..).map(Some).collect();
        let mut order: Vec<usize> = (0..photos.len()).collect();
        order.sort_by_key(|i| Reverse(photos[*i].as_ref().map(|(count, _)| *count)));
        let mut newest = 0;
        for i in order {
            let Some((_, photo)) = photos[i].take() else {
                continue;
            };
            self.ready.push_back(photo);
            if self.ready.len() % (Self::BY_COUNT + 1) == Self::BY_COUNT {
                while photos.get(newest).is_some_and(Option::is_none) {
                    newest += 1;
                }
                let next = photos.get_mut(newest).and_then(Option::take);
                self.ready.extend(next.map(|(_, photo)| photo));
            }
        }
    }
}

/// An iPhone's photo: the system's own program decodes it whole, which takes about as long as
/// reading it, so a look would save nothing.
pub(super) fn photo_only_the_system_reads(key: &[u8]) -> bool {
    [&b".heic"[..], b".heif", b".hif"]
        .iter()
        .any(|end| key.len() > end.len() && key[key.len() - end.len()..].eq_ignore_ascii_case(end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn papers_come_before_photos_and_hidden_folders_last_newest_first() {
        let mut files = [
            (".cache/thumbnails/x.png", "picture", 90),
            (".config/app/notes.txt", "text", 99),
            ("Bilder/IMG_2041.jpg", "picture", 80),
            ("Bilder/20240315_123456.jpg", "picture", 81),
            ("DCIM/100/anything.jpg", "picture", 82),
            ("Dokumente/Scan Krankenkasse.png", "picture", 10),
            ("Dokumente/.git/config", "text", 95),
            ("Dokumente/Vertrag.pdf", "pdf", 20),
            ("Dokumente/Brief.docx", "docx", 70),
            // A dot inside a name hides nothing, nor do digits alone name a photo.
            ("Dokumente/a.b/20240315 Rechnung.pdf", "pdf", 60),
            ("Dokumente/2024-03-15 Brief.png", "picture", 9),
            ("Bilder/DSC-Vertrag.png", "picture", 8),
            ("Bilder/IMG_Beleg.jpg", "picture", 7),
        ];
        files.sort_by_key(|(path, kind, at)| {
            turn(&crate::model::place_key(7, path.as_bytes()), kind, *at)
        });
        let names: Vec<_> = files.iter().map(|(path, ..)| *path).collect();
        assert_eq!(
            names,
            [
                "Dokumente/Brief.docx",
                "Dokumente/a.b/20240315 Rechnung.pdf",
                "Dokumente/Vertrag.pdf",
                "Dokumente/Scan Krankenkasse.png",
                "Dokumente/2024-03-15 Brief.png",
                "Bilder/DSC-Vertrag.png",
                "Bilder/IMG_Beleg.jpg",
                "DCIM/100/anything.jpg",
                "Bilder/20240315_123456.jpg",
                "Bilder/IMG_2041.jpg",
                ".config/app/notes.txt",
                "Dokumente/.git/config",
                ".cache/thumbnails/x.png",
            ]
        );
    }

    #[test]
    fn screenshots_and_pictures_among_papers_come_before_the_camera_s_photos() {
        let mut files = [
            ("Bilder/Handy/2025/IMG_20250301_101010.jpg", "picture", 90),
            ("Bilder/Screenshot 2024-03-15 101010.png", "picture", 10),
            ("Dokumente/Steuer/IMG_20240310_090909.jpg", "picture", 20),
            ("Bilder/Belege/PXL_20240101_121212.jpg", "picture", 30),
            ("DCIM/Camera/IMG_0001.jpg", "picture", 95),
            ("Dokumente/Scans/Scan_2019_0001.pdf", "pdf", 5),
        ];
        files.sort_by_key(|(path, kind, at)| {
            turn(&crate::model::place_key(7, path.as_bytes()), kind, *at)
        });
        let names: Vec<_> = files.iter().map(|(path, ..)| *path).collect();
        assert_eq!(
            names,
            [
                "Dokumente/Scans/Scan_2019_0001.pdf",
                "Bilder/Belege/PXL_20240101_121212.jpg",
                "Dokumente/Steuer/IMG_20240310_090909.jpg",
                "Bilder/Screenshot 2024-03-15 101010.png",
                "DCIM/Camera/IMG_0001.jpg",
                "Bilder/Handy/2025/IMG_20250301_101010.jpg",
            ]
        );
    }

    /// The order of `count` photos, newest first in, whose counts `signs` gives.
    fn order(count: usize, signs: impl Fn(usize) -> Option<u32>) -> Vec<usize> {
        let mut photos = PhotoOrder::default();
        for i in 0..count {
            photos.wait((i, Vec::new()));
        }
        let mut order = Vec::new();
        while let Some((i, _)) = photos.next(|(i, _)| Ok(Some(signs(*i)))).unwrap() {
            order.push(i);
        }
        assert!(photos.is_empty());
        order
    }

    #[test]
    fn an_old_photographed_letter_is_read_before_the_photos_without_writing() {
        let place = |order: &[usize], photo| order.iter().position(|i| *i == photo).unwrap();
        // One letter is clear, one counts little; one photo in ten also looks like writing.
        let signs = |i: usize| {
            Some(match i {
                900 => 700,
                950 => 70,
                _ if i % 10 == 3 => 60,
                _ => 2,
            })
        };
        let read = order(1_000, signs);
        assert_eq!(place(&read, 900), 12, "right after the newest");
        assert_eq!(place(&read, 950), 13, "then by the count");
        // Every photo is read, once.
        let mut all = read.clone();
        all.sort_unstable();
        assert_eq!(all, (0..1_000).collect::<Vec<_>>());
        // The newest ones first, whatever they look like.
        assert_eq!(read[..12], (0..12).collect::<Vec<_>>());
        // A letter that counts nothing comes by its time before most of the likely ones.
        let read = order(1_000, |i| Some(if i == 14 { 0 } else { 60 }));
        assert!(place(&read, 14) < 50, "{}", place(&read, 14));
        let read = order(1_000, |i| Some(if i == 30 { 0 } else { 60 + i as u32 % 9 }));
        assert!(place(&read, 30) < 300, "{}", place(&read, 30));
        // What cannot be looked at keeps the order of time among the rest.
        assert_eq!(order(200, |_| None), (0..200).collect::<Vec<_>>());
        // Asked before there is a photo, the newest are still read without a look.
        let mut photos = PhotoOrder::default();
        assert!(photos.next(|_| Ok(Some(None))).unwrap().is_none());
        photos.wait((7, Vec::new()));
        let next = photos.next(|_| panic!("a look at one of the newest"));
        assert_eq!(next.unwrap().map(|(i, _)| i), Some(7));
        assert_eq!(order(0, |_| None), [0; 0]);
        assert_eq!(order(5, |_| None), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn looks_that_end_early_lose_no_photo() {
        let mut photos = PhotoOrder::default();
        for i in 0..60 {
            photos.wait((i, Vec::new()));
        }
        for _ in 0..12 {
            photos.next(|_| Ok(None)).unwrap().unwrap();
        }
        let mut left = 5;
        let ended = photos.next(|_| {
            left -= 1;
            Ok((left > 0).then_some(Some(0)))
        });
        assert!(ended.unwrap().is_none());
        assert!(!photos.is_empty());
    }
}
