//! What a person looks for first, among files that wait equally long. A first index of a whole
//! home folder takes minutes to hours: papers (scanned PDFs among them) come before pictures,
//! a camera's photos and hidden folders (caches, thumbnails, the bin) last, and newer files
//! before older ones. A screenshot or a picture kept in a folder of papers is likely to hold
//! writing, so it waits with the pictures, not with the camera's photos.
use std::cmp::Reverse;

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
            2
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
}
