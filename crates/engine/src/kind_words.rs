//! Words that name a kind of file, as people say them: "the pdf about the
//! knee", "fotos vom gardasee", "the spreadsheet with the accounts". A file of
//! that kind holds such a word whether or not its name or text writes it.
//! The word stays an ordinary word too: a mail about "photos from the
//! weekend" still holds "photos". It only ever changes the order, never which
//! files are found.
//!
//! Words that are as often the topic as the kind ("letter", "brief", "note",
//! "page", "sheet") are left out.

const PICTURE: &[&str] = &["picture"];
const PDF: &[&str] = &["pdf"];
const SHEET: &[&str] = &["xlsx", "xls", "ods", "csv", "tsv", "numbers"];
const WORD: &[&str] = &["docx", "doc", "odt", "rtf", "pages"];
const MAIL: &[&str] = &["mail", "msg", "mbox", "pst"];
const SLIDES: &[&str] = &["pptx", "ppt", "odp", "keynote"];
const WEB: &[&str] = &["html", "mhtml"];
const TEXT: &[&str] = &["text", "markdown", "plain-note"];
const ONENOTE: &[&str] = &["onenote"];
/// Held by a file of any kind: "the file", "die Datei", "im Ordner".
const ANY: &[&str] = &[];

/// Each word as the index writes it (lower case), with the kinds holding it.
const WORDS: &[(&str, &[&str])] = &[
    // Pictures
    ("photo", PICTURE),
    ("photos", PICTURE),
    ("picture", PICTURE),
    ("pictures", PICTURE),
    ("pic", PICTURE),
    ("pics", PICTURE),
    ("image", PICTURE),
    ("images", PICTURE),
    ("screenshot", PICTURE),
    ("screenshots", PICTURE),
    ("jpg", PICTURE),
    ("jpeg", PICTURE),
    ("png", PICTURE),
    ("foto", PICTURE),
    ("fotos", PICTURE),
    ("bild", PICTURE),
    ("bilder", PICTURE),
    ("bildschirmfoto", PICTURE),
    ("fotografie", PICTURE),
    ("fotografien", PICTURE),
    ("photograph", PICTURE),
    ("photographs", PICTURE),
    ("fotografía", PICTURE),
    ("fotografías", PICTURE),
    ("fotografia", PICTURE),
    ("fotografias", PICTURE),
    ("immagine", PICTURE),
    ("immagini", PICTURE),
    ("imagen", PICTURE),
    ("imágenes", PICTURE),
    ("imagem", PICTURE),
    ("imagens", PICTURE),
    ("zdjęcie", PICTURE),
    ("zdjęcia", PICTURE),
    ("zdjęć", PICTURE),
    ("zdjecie", PICTURE),
    ("zdjecia", PICTURE),
    ("zdjec", PICTURE),
    ("fotka", PICTURE),
    ("fotki", PICTURE),
    ("afbeelding", PICTURE),
    ("afbeeldingen", PICTURE),
    // PDF
    ("pdf", PDF),
    ("pdfs", PDF),
    // Spreadsheets
    ("spreadsheet", SHEET),
    ("spreadsheets", SHEET),
    ("excel", SHEET),
    ("xlsx", SHEET),
    ("xls", SHEET),
    ("ods", SHEET),
    ("csv", SHEET),
    ("tabelle", SHEET),
    ("tabellen", SHEET),
    ("kalkulationstabelle", SHEET),
    ("tableur", SHEET),
    ("tableurs", SHEET),
    ("calcul", SHEET),
    ("cálculo", SHEET),
    ("calculo", SHEET),
    ("calcolo", SHEET),
    ("arkusz", SHEET),
    ("arkusze", SHEET),
    ("arkuszu", SHEET),
    ("arkuszem", SHEET),
    ("kalkulacyjny", SHEET),
    ("kalkulacyjnym", SHEET),
    ("rekenblad", SHEET),
    ("rekenbladen", SHEET),
    ("planilha", SHEET),
    ("planilhas", SHEET),
    // Word processor files
    ("word", WORD),
    ("docx", WORD),
    ("doc", WORD),
    ("odt", WORD),
    ("rtf", WORD),
    // Mail
    ("mail", MAIL),
    ("mails", MAIL),
    ("email", MAIL),
    ("emails", MAIL),
    ("eml", MAIL),
    ("courriel", MAIL),
    ("courriels", MAIL),
    ("correo", MAIL),
    ("correos", MAIL),
    // Presentations
    ("presentation", SLIDES),
    ("presentations", SLIDES),
    ("powerpoint", SLIDES),
    ("slides", SLIDES),
    ("pptx", SLIDES),
    ("ppt", SLIDES),
    ("odp", SLIDES),
    ("präsentation", SLIDES),
    ("präsentationen", SLIDES),
    ("praesentation", SLIDES),
    ("folien", SLIDES),
    ("présentation", SLIDES),
    ("présentations", SLIDES),
    ("presentación", SLIDES),
    ("presentacion", SLIDES),
    ("presentazione", SLIDES),
    ("prezentacja", SLIDES),
    ("prezentację", SLIDES),
    ("presentatie", SLIDES),
    ("apresentação", SLIDES),
    ("apresentacao", SLIDES),
    ("diapositivas", SLIDES),
    ("diapositive", SLIDES),
    // Web pages
    ("webpage", WEB),
    ("webseite", WEB),
    ("html", WEB),
    ("htm", WEB),
    // Plain text
    ("txt", TEXT),
    ("textdatei", TEXT),
    // OneNote sections
    ("onenote", ONENOTE),
    // Any file
    ("file", ANY),
    ("files", ANY),
    ("datei", ANY),
    ("dateien", ANY),
    ("document", ANY),
    ("documents", ANY),
    ("dokument", ANY),
    ("dokumente", ANY),
    ("folder", ANY),
    ("folders", ANY),
    ("ordner", ANY),
    ("fichier", ANY),
    ("fichiers", ANY),
    ("archivo", ANY),
    ("archivos", ANY),
    ("carpeta", ANY),
    ("carpetas", ANY),
    ("documento", ANY),
    ("documentos", ANY),
    ("documenti", ANY),
    ("cartella", ANY),
    ("plik", ANY),
    ("pliki", ANY),
    ("pliku", ANY),
    ("dokumenty", ANY),
    ("ficheiro", ANY),
    ("ficheiros", ANY),
    ("arquivo", ANY),
    ("arquivos", ANY),
];

/// The kinds of file holding a word that names a kind; empty for a word
/// held by a file of any kind; `None` for any other word.
pub fn kinds(word: &str) -> Option<&'static [&'static str]> {
    if crate::plant("kind-words-ignored") {
        return None;
    }
    let lower = word.to_lowercase();
    WORDS
        .iter()
        .find(|(w, _)| *w == lower)
        .map(|&(_, kinds)| kinds)
}

/// Whether a word names a kind of file (or a file of any kind).
pub fn is_kind_word(word: &str) -> bool {
    kinds(word).is_some()
}

/// Whether a file of `kind` (as `Place::kind` writes it) holds `word` by
/// being of that kind. "file", "Datei" or "Ordner" is held by every kind.
pub fn holds(word: &str, kind: &str) -> bool {
    kinds(word).is_some_and(|kinds| kinds.is_empty() || kinds.contains(&kind))
}

#[cfg(test)]
mod tests {
    use super::{holds, is_kind_word};

    #[test]
    fn kind_words_are_held_by_their_kind_only() {
        assert!(holds("Fotos", "picture"));
        assert!(holds("spreadsheet", "xlsx"));
        assert!(holds("tabelle", "ods"));
        assert!(holds("pdf", "pdf"));
        assert!(holds("word", "docx"));
        assert!(holds("mail", "mbox"));
        assert!(holds("onenote", "onenote"));
        assert!(holds("Präsentation", "pptx"));
        assert!(holds("datei", "picture"));
        assert!(!holds("fotos", "mail"));
        assert!(!holds("pdf", "docx"));
        // The same kinds asked in French, Spanish, Italian, Polish, Dutch
        // and Portuguese.
        for (word, kind) in [
            ("tableur", "xlsx"),
            ("cálculo", "xlsx"),
            ("arkusz", "ods"),
            ("planilha", "xlsx"),
            ("zdjęcia", "picture"),
            ("fotografías", "picture"),
            ("afbeeldingen", "picture"),
            ("présentation", "pptx"),
            ("fichier", "pdf"),
            ("ficheiro", "docx"),
        ] {
            assert!(holds(word, kind), "{word}");
        }
        assert!(!holds("zdjęcia", "pdf"));
        // Words of German or English stay words.
        for word in ["katalog", "bestand", "bestanden", "dossier", "dossiers"] {
            assert!(!is_kind_word(word), "{word}");
        }
        // Topic words, not kinds.
        for word in [
            "letter", "brief", "note", "page", "sheet", "album", "garden",
        ] {
            assert!(!is_kind_word(word), "{word}");
        }
    }
}
