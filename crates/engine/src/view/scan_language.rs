//! A local suggestion, not a document-language assertion. Only bounded,
//! unique, already-served text from a folder the caller still allows is used.
//! Takes no source paths, sends no text outside the process and writes nothing.
use super::{Folder, Index, Place, Result, model};
use jsr_store::Reader;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const WORDS: &[(&str, &[&str])] = &[
    (
        "deu",
        &[
            "der", "die", "das", "und", "nicht", "eine", "einen", "sich", "auch", "wird", "werden",
            "dieser", "sind", "für", "oder", "mit",
        ],
    ),
    (
        "eng",
        &[
            "the", "and", "is", "are", "that", "with", "for", "from", "which", "this", "their",
            "have", "into", "where", "without", "these",
        ],
    ),
    (
        "fra",
        &[
            "les", "des", "une", "avec", "pour", "dans", "sont", "cette", "mais", "leur", "être",
            "vous", "chez", "sans", "nous", "aussi",
        ],
    ),
    (
        "spa",
        &[
            "los", "las", "una", "para", "este", "esta", "desde", "pero", "entre", "está", "puede",
            "como", "fueron", "también", "tiene", "sobre",
        ],
    ),
    (
        "ita",
        &[
            "gli", "della", "delle", "sono", "questa", "questo", "anche", "nella", "perché",
            "degli", "alla", "come", "senza", "ogni", "può", "essere",
        ],
    ),
    (
        "nld",
        &[
            "het", "een", "zijn", "niet", "deze", "met", "voor", "naar", "wordt", "heeft", "wij",
            "worden", "hier", "zonder", "hun", "bij",
        ],
    ),
    (
        "por",
        &[
            "uma", "dos", "das", "não", "são", "com", "pela", "pelo", "para", "também", "este",
            "muito", "mais", "onde", "nosso", "quando",
        ],
    ),
    (
        "pol",
        &[
            "jest", "oraz", "przez", "który", "które", "się", "nie", "tych", "jego", "także",
            "jednak", "dla", "była", "są", "może", "przy",
        ],
    ),
    (
        "swe",
        &[
            "och", "att", "är", "för", "som", "inte", "från", "har", "ett", "också", "med", "kan",
            "eller", "till", "vid", "deras",
        ],
    ),
];
fn language(text: &str) -> Option<&'static str> {
    let mut seen = BTreeSet::new();
    jsr_tokenize::for_each(&text[..text.floor_char_boundary(6000)], |w, _| {
        seen.insert(w.to_owned());
    });
    if seen.len() < 12 {
        return None;
    }
    let mut top = (0, None);
    let mut next = 0;
    for &(lang, markers) in WORDS {
        let count = markers.iter().filter(|w| seen.contains(**w)).count();
        if count > top.0 {
            next = top.0;
            top = (count, Some(lang))
        } else {
            next = next.max(count)
        }
    }
    // Everyday Danish and Norwegian share enough of the short Swedish list
    // to clear a numerical margin. Without two distinguishing spellings,
    // declining an optional download is better than guessing its language.
    if top.1 == Some("swe")
        && !crate::plant("language-ignores-close-neighbours")
        && ["och", "är", "för", "inte", "från", "också", "till", "deras"]
            .iter()
            .filter(|w| seen.contains(**w))
            .count()
            < 2
    {
        return None;
    }
    // A short letter or mail has room for few short words; three of one language and at
    // most one of another still say which it is. Longer text needs more, and a wider margin.
    let short = seen.len() < 60 && !crate::plant("language-ignores-short-letters");
    (top.0 >= 5 && top.0 >= next + 3 || short && top.0 >= 3 && top.0 >= next + 2)
        .then_some(top.1)
        .flatten()
}
/// Bounds of one suggestion: text reads, place rows looked at, and store pages asked for.
/// Nothing here walks the whole index, however large it is.
const READS: usize = 36;
const SCAN_READS: usize = 24;
const DOCUMENT_READS: usize = 24;
const ROWS: usize = 8192;
const PAGES: usize = 512;
const PAGE: usize = 32;
/// The walk moves past a folder after this many readings or rows: a camera roll or one long
/// archive cannot use up the sample before the letters in the next folder are seen. Scans
/// and other documents have budgets of their own, so many documents early in the walk do
/// not keep it from scans later.
const FOLDER: (usize, usize) = (2, 16);
/// Not prose: their words say little about the language of letters and scans.
const NOT_PROSE: &[&str] = &["code", "json", "csv", "tsv", "calendar", "contact"];

#[derive(Default)]
struct Votes {
    scans: BTreeMap<&'static str, usize>,
    documents: BTreeMap<&'static str, usize>,
    unclear: usize,
}
/// One clear language: at least three readings, and three quarters of the clear ones.
/// Readings with no clear language (statements, tables, receipts) neither help nor hinder.
fn clear(votes: &BTreeMap<&'static str, usize>, unclear: usize) -> Option<&'static str> {
    let unclear = if crate::plant("language-counts-unclear-readings") {
        unclear
    } else {
        0
    };
    let decided = votes.values().sum::<usize>() + unclear;
    votes
        .iter()
        .find(|&(_, n)| *n >= 3 && n.saturating_mul(4) >= decided.saturating_mul(3))
        .map(|(lang, _)| *lang)
}
/// Text that was recognised is the best witness of the language of scans: even read with
/// another language's data, most short words of a Latin script survive. Only without three
/// clear scans do other documents decide.
fn decide(v: &Votes) -> Option<&'static str> {
    if v.scans.values().sum::<usize>() >= 3 && !crate::plant("language-ignores-scans") {
        return clear(&v.scans, 0);
    }
    let mut all = v.documents.clone();
    for (lang, n) in &v.scans {
        *all.entry(lang).or_default() += n;
    }
    clear(&all, v.unclear)
}

/// What the walk may ask of one place: whether it would be read, and as what; then its
/// clear language, if any, which spends one read.
trait Source {
    /// Some(true) for recognised text, Some(false) for other prose, None to pass it by.
    fn candidate(&mut self, root: usize, key: &[u8], value: &[u8]) -> Result<Option<bool>>;
    /// The clear language of its text; None for too little or no clear language.
    fn read(&mut self, root: usize, key: &[u8], value: &[u8]) -> Result<Option<&'static str>>;
}

/// Reads spent, in all and in one chosen folder.
#[derive(Clone, Default)]
struct Spent {
    reads: usize,
    scans: usize,
    documents: usize,
    rows: usize,
    pages: usize,
}

#[derive(Default)]
struct Group {
    prefix: Vec<u8>,
    reads: usize,
    rows: usize,
}
impl Group {
    fn enter(&mut self, prefix: &[u8]) {
        if self.prefix != prefix {
            *self = Self {
                prefix: prefix.to_vec(),
                ..Self::default()
            }
        }
        self.rows += 1;
    }
    fn full(&self, (reads, rows): (usize, usize)) -> bool {
        self.reads >= reads || self.rows >= rows
    }
}

/// Up to `share` reads in one chosen folder, two thirds of it at most for either kind, so
/// one folder's documents do not leave another's scans unheard. Spread: one folder at a
/// time gives a few readings, then the walk seeks past it. Otherwise the first places.
#[allow(clippy::too_many_arguments)]
fn walk(
    r: &Reader,
    root: usize,
    prefix: &[u8],
    share: usize,
    spread: bool,
    spent: &mut Spent,
    here: &mut Spent,
    votes: &mut Votes,
    source: &mut dyn Source,
) -> Result<()> {
    let end = model::end(prefix);
    let (mut from, mut after, mut more) = (prefix.to_vec(), None::<Vec<u8>>, true);
    let mut rows = VecDeque::new();
    let mut folder = Group::default();
    let kind = (share * 2).div_ceil(3);
    while here.reads < share && spent.reads < READS && spent.rows < ROWS {
        let Some((key, value)) = rows.pop_front() else {
            if !more || spent.pages >= PAGES {
                break;
            }
            spent.pages += 1;
            let (page, rest) = r.range_page(&from, &end, after.as_deref(), PAGE, usize::MAX)?;
            more = rest;
            after = page.last().map(|(k, _)| k.clone());
            rows.extend(page);
            continue;
        };
        spent.rows += 1;
        let path = &key[prefix.len()..];
        let cut = |at: Option<usize>| &key[..prefix.len() + at.map_or(0, |i| i + 1)];
        folder.enter(cut(path.iter().rposition(|&b| b == 0)));
        let room = |scan| {
            if scan {
                spent.scans < SCAN_READS && here.scans < kind
            } else {
                spent.documents < DOCUMENT_READS && here.documents < kind
            }
        };
        if let Some(scan) = source.candidate(root, &key, &value)?
            && room(scan)
        {
            folder.reads += 1;
            for s in [&mut *spent, &mut *here] {
                s.reads += 1;
                *if scan { &mut s.scans } else { &mut s.documents } += 1;
            }
            match source.read(root, &key, &value)? {
                Some(lang) if scan => *votes.scans.entry(lang).or_default() += 1,
                Some(lang) => *votes.documents.entry(lang).or_default() += 1,
                None => votes.unclear += 1,
            }
        }
        if !spread {
            continue;
        }
        if folder.prefix.len() > prefix.len() && folder.full(FOLDER) {
            let next = model::end(&folder.prefix);
            more = next < end;
            (from, after) = (next, None);
            rows.clear();
        }
    }
    Ok(())
}

/// Spread over folders first; what that leaves of each folder's share goes to its first
/// places, so one flat folder of letters is still heard.
fn sample(r: &Reader, roots: &[Vec<u8>], source: &mut dyn Source) -> Result<Option<&'static str>> {
    let mut spent = Spent::default();
    let mut votes = Votes::default();
    let share = READS / roots.len().max(1);
    let mut here = vec![Spent::default(); roots.len()];
    let spread = !crate::plant("language-samples-first-keys");
    for (i, prefix) in roots.iter().enumerate() {
        walk(
            r,
            i,
            prefix,
            share,
            spread,
            &mut spent,
            &mut here[i],
            &mut votes,
            source,
        )?;
    }
    for (i, prefix) in roots.iter().enumerate() {
        walk(
            r,
            i,
            prefix,
            share,
            false,
            &mut spent,
            &mut here[i],
            &mut votes,
            source,
        )?;
    }
    Ok(decide(&votes))
}

struct Served<'a, F> {
    index: &'a Index,
    roots: Vec<&'a Folder>,
    allowed: F,
    seen: BTreeSet<Vec<u8>>,
}
impl<F: Fn(&Folder, Option<&[u8]>) -> bool> Source for Served<'_, F> {
    fn candidate(&mut self, root: usize, key: &[u8], value: &[u8]) -> Result<Option<bool>> {
        let path = model::path_bytes(key)?;
        if !(self.allowed)(self.roots[root], Some(&path)) {
            return Ok(None);
        }
        let place = Place::decode(value)?;
        let Some(served) = &place.served else {
            return Ok(None);
        };
        // Fewer words than a clear reading needs: no read is spent on a photo without words.
        let usable = place.seen
            && served.lengths[1] >= 12
            && !NOT_PROSE.contains(&place.kind.as_str())
            && !self.seen.contains(&served.fingerprint);
        Ok(usable.then_some(place.recognition.recognized > 0))
    }
    fn read(&mut self, _: usize, _: &[u8], value: &[u8]) -> Result<Option<&'static str>> {
        let place = Place::decode(value)?;
        let Some(served) = &place.served else {
            return Ok(None);
        };
        self.seen.insert(served.fingerprint.clone());
        let Some(text) = self.index.comparison_text(&place, 192 * 1024)? else {
            return Ok(None);
        };
        if text.chars().take(55).count() < 55 {
            return Ok(None);
        }
        Ok(language(&text))
    }
}

impl Index {
    pub fn sampled_language(
        &self,
        allowed: impl Fn(&Folder, Option<&[u8]>) -> bool,
    ) -> Result<Option<&'static str>> {
        // Avoid reading all million entries on opening a settings panel. A small or
        // unrepresentative sample is a reason for silence, not a default language.
        let roots: Vec<_> = self
            .folders
            .iter()
            .filter(|f| f.seen && allowed(f, None))
            .take(9)
            .collect();
        if roots.len() > 8 {
            return Ok(None);
        }
        let prefixes: Vec<_> = roots.iter().map(|f| model::place_prefix(f.id)).collect();
        let mut source = Served {
            index: self,
            roots,
            allowed,
            seen: BTreeSet::new(),
        };
        sample(&self.reader, &prefixes, &mut source)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn close_scandinavian_readings_do_not_trigger_a_swedish_offer() {
        let danish = "Vi har modtaget Deres brev og kan sende kopien med posten. Den som vil se bilaget eller hente det selv, er velkommen her.";
        let norwegian = "Vi har sendt brevet med kartet som viser veien, eller du kan hente det her hvis du er i byen denne uken.";
        let shared =
            "Vi har med en plan som kan deles eller sendes direkte til gruppen denne gang.";
        for text in [danish, norwegian, shared] {
            assert_ne!(language(text), Some("swe"), "{text}");
        }
        let swedish = "Vi har fått brevet och kan skicka det till er. Det är viktigt att det finns ett exemplar för alla som inte är här idag.";
        assert_eq!(language(swedish), Some("swe"));
    }
    #[test]
    fn waits_for_several_independent_clear_readings() {
        let sentence = "Die Grafik wird für diese Aufgabe verwendet. Der Text und das Bild sind auch in einer anderen Sammlung, aber nicht mit anderen Werten.";
        assert_eq!(language(sentence), Some("deu"));
        assert_eq!(language("Der die das"), None);
        assert_eq!(
            language(
                "Volcano basalt feldspar granite geology sediment mineral mantle earthquake valley glacier mountain."
            ),
            None
        );
        let documents = |votes: &[(&'static str, usize)]| Votes {
            documents: votes.iter().copied().collect(),
            ..Votes::default()
        };
        assert_eq!(decide(&documents(&[("deu", 2)])), None);
        assert_eq!(decide(&documents(&[("deu", 3), ("eng", 3)])), None);
        assert_eq!(decide(&documents(&[("deu", 3), ("eng", 1)])), Some("deu"));
    }

    const DE_LETTER: &str = "Sehr geehrte Frau Vukelić, mit diesem Schreiben erhalten Sie die Abrechnung für das vergangene Jahr. Der Betrag wird am Monatsende fällig und ist nicht mit anderen Forderungen zu verrechnen. Bitte beachten Sie, dass die Zahlung auch per Lastschrift erfolgen kann, wenn Sie sich im Kundenportal anmelden oder uns schreiben.";
    /// The same letter read with English data: umlauts are lost, short words are not.
    const DE_READ_AS_ENGLISH: &str = "Sehr geehrte Frau Vukelic, mit diesem Schreiben erhalten Sie die Abrechnung fur das vergangene Jahr. Der Betrag wird am Monatsende fallig und ist nicht mit anderen Forderungen zu verrechnen. Bitte beachten Sie, dass die Zahlung auch per Lastschrift erfolgen kann, wenn Sie sich im Kundenportal anmelden oder uns schreiben.";
    const DE_NOTE: &str = "Hi Mara, ich bringe Kocher und Plane mit, du das Zelt. Bis Freitag am Hafen, dann fahren wir zusammen los!";
    const EN_LETTER: &str = "Dear Ms Carter, this letter confirms that the payment for the last quarter has been received. The amount is due at the end of each month and their account will be updated from the next statement, which you can view without signing in where these details are kept.";
    const FR_LETTER: &str = "Madame, nous vous confirmons que les documents pour votre dossier sont arrivés dans nos bureaux. Cette lettre est envoyée avec une copie des pièces, mais leur traitement peut être plus long sans votre signature, aussi chez nous.";
    const ES_LETTER: &str = "Estimada señora, le informamos que los documentos para su solicitud están en nuestra oficina desde el lunes. Esta carta incluye una copia de las facturas, pero el pago también puede hacerse entre semana sobre la cuenta que tiene registrada.";
    const STATEMENT: &str = "Kontoauszug Nr. 3/2025 Sparbank Lindental Saldo 1.234,56 EUR Buchung Miete Strom Gas Lastschrift 742,00 312,10 Gutschrift Gehalt 2.100,00 EUR";
    const RECEIPT: &str =
        "Backerei Kuster Bon 6446 Brotchen 8,84 EUR Summe 54,00 EUR Vielen Dank fur Ihren Einkauf";

    #[derive(Clone, Copy)]
    enum Entry {
        /// A photo without words, program code: never read.
        Passed,
        Scan(&'static str),
        Document(&'static str),
    }
    use Entry::*;

    #[derive(Default)]
    struct Home(Vec<(String, Entry)>);
    impl Home {
        fn add(
            mut self,
            n: usize,
            folders: usize,
            path: impl Fn(usize, usize) -> String,
            entry: Entry,
        ) -> Self {
            self.0
                .extend((0..n).map(|i| (path(i % folders.max(1), i), entry)));
            self
        }
    }
    struct Fixture {
        entries: Vec<Entry>,
        rows: usize,
        reads: usize,
    }
    impl Source for Fixture {
        fn candidate(&mut self, _: usize, _: &[u8], value: &[u8]) -> Result<Option<bool>> {
            self.rows += 1;
            let i = u32::from_le_bytes(value.try_into().unwrap()) as usize;
            Ok(match self.entries[i] {
                Passed => None,
                Scan(_) => Some(true),
                Document(_) => Some(false),
            })
        }
        fn read(&mut self, _: usize, _: &[u8], value: &[u8]) -> Result<Option<&'static str>> {
            self.reads += 1;
            let i = u32::from_le_bytes(value.try_into().unwrap()) as usize;
            Ok(match self.entries[i] {
                Scan(text) | Document(text) => language(text),
                Passed => None,
            })
        }
    }
    /// Each home is one chosen folder; the result and the rows and reads it took.
    fn suggest(homes: &[Home]) -> (Option<&'static str>, usize, usize) {
        use jsr_store::{Options, Writer, memory::MemoryDisk};
        let mut store =
            Writer::open(std::sync::Arc::new(MemoryDisk::new()), Options::small()).unwrap();
        let mut entries = Vec::new();
        let mut roots = Vec::new();
        for (id, home) in homes.iter().enumerate() {
            roots.push(model::place_prefix(id as u64 + 7));
            for (path, entry) in &home.0 {
                store
                    .put(
                        &model::place_key(id as u64 + 7, path.as_bytes()),
                        &(entries.len() as u32).to_le_bytes(),
                    )
                    .unwrap();
                entries.push(*entry);
            }
        }
        store.commit().unwrap();
        let mut f = Fixture {
            entries,
            rows: 0,
            reads: 0,
        };
        let found = sample(store.reader(), &roots, &mut f).unwrap();
        (found, f.rows, f.reads)
    }
    fn photos(home: Home, n: usize) -> Home {
        home.add(
            n,
            4,
            |d, i| format!("Bilder/Handy/{}/IMG_{i:05}.jpg", 2021 + d),
            Passed,
        )
    }
    /// A German household: a large camera roll, receipts, statements, short notes, scanned
    /// letters read with English data, English manuals and a course's program code.
    fn german(photo_count: usize) -> Home {
        photos(Home::default(), photo_count)
            .add(
                30,
                1,
                |_, i| format!("Bilder/Belege/IMG_{i:03}.jpg"),
                Scan(RECEIPT),
            )
            .add(
                40,
                1,
                |_, i| format!("Dokumente/Bank/Kontoauszug_{i:02}.pdf"),
                Document(STATEMENT),
            )
            .add(
                12,
                1,
                |_, i| format!("Dokumente/Briefe/Brief {i:02}.txt"),
                Document(DE_NOTE),
            )
            .add(
                60,
                11,
                |d, i| format!("Dokumente/Scans/Archiv {}/Scan_{i:04}.pdf", 2015 + d),
                Scan(DE_READ_AS_ENGLISH),
            )
            .add(
                300,
                100,
                |d, i| format!("Downloads/Handbuecher/pkg{d:03}/README{i}"),
                Document(EN_LETTER),
            )
            .add(
                600,
                60,
                |d, i| format!("Projekte/kurs/lib/m{d:02}/x{i}.py"),
                Passed,
            )
    }
    fn like(text: &'static str, scans: &'static str) -> Home {
        photos(Home::default(), 400)
            .add(
                30,
                1,
                |_, i| format!("Bilder/Belege/IMG_{i:03}.jpg"),
                Scan(RECEIPT),
            )
            .add(
                40,
                1,
                |_, i| format!("Documents/Bank/statement_{i:02}.pdf"),
                Document(STATEMENT),
            )
            .add(
                30,
                6,
                |d, i| format!("Documents/Letters/{d}/letter {i:02}.txt"),
                Document(text),
            )
            .add(
                20,
                4,
                |d, i| format!("Documents/Scans/{d}/scan_{i:02}.pdf"),
                Scan(scans),
            )
    }

    #[test]
    fn a_household_behind_its_camera_roll_is_heard() {
        assert_eq!(suggest(&[german(1200)]).0, Some("deu"));
        assert_eq!(
            suggest(&[german(3000)]).0,
            Some("deu"),
            "a walk that takes the first places only reaches photos and receipts"
        );
    }
    #[test]
    fn statements_and_tables_do_not_outvote_short_letters() {
        // No scans yet; the first folder holds statements, the clear readings are short notes.
        let home = Home::default()
            .add(
                12,
                1,
                |_, i| format!("Bank/Kontoauszug_{i:02}.pdf"),
                Document(STATEMENT),
            )
            .add(
                6,
                3,
                |d, i| format!("Post/{d}/Notiz {i}.txt"),
                Document(DE_NOTE),
            );
        assert_eq!(suggest(&[home]).0, Some("deu"));
    }
    #[test]
    fn scans_speak_for_scans_in_a_home_of_another_language() {
        let home = like(EN_LETTER, DE_READ_AS_ENGLISH);
        assert_eq!(suggest(&[home]).0, Some("deu"));
    }
    #[test]
    fn each_language_is_named_only_where_it_is_clear() {
        assert_eq!(suggest(&[like(EN_LETTER, EN_LETTER)]).0, Some("eng"));
        assert_eq!(suggest(&[like(FR_LETTER, FR_LETTER)]).0, Some("fra"));
        assert_eq!(suggest(&[like(ES_LETTER, ES_LETTER)]).0, Some("spa"));
        assert_eq!(suggest(&[like(DE_LETTER, RECEIPT)]).0, Some("deu"));
        // Undecidable: photos, statements and receipts only.
        assert_eq!(suggest(&[like(STATEMENT, RECEIPT)]).0, None);
        // Truly mixed letters, and truly mixed scans.
        let letters = like(DE_LETTER, RECEIPT).add(
            30,
            6,
            |d, i| format!("Documents/Post/{d}/letter {i:02}.txt"),
            Document(EN_LETTER),
        );
        assert_eq!(suggest(&[letters]).0, None);
        let scans = like(STATEMENT, DE_READ_AS_ENGLISH).add(
            20,
            4,
            |d, i| format!("Documents/Scanned/{d}/scan_{i:02}.pdf"),
            Scan(EN_LETTER),
        );
        assert_eq!(suggest(&[scans]).0, None);
        // Two homes of different languages.
        assert_eq!(
            suggest(&[like(DE_LETTER, DE_LETTER), like(EN_LETTER, EN_LETTER)]).0,
            None
        );
    }
    #[test]
    fn a_flat_folder_of_letters_is_enough() {
        let home = Home::default().add(
            4,
            1,
            |_, i| format!("research/paper-{i}.txt"),
            Document(DE_LETTER),
        );
        assert_eq!(suggest(&[home]).0, Some("deu"));
    }
    #[test]
    fn a_very_large_index_is_sampled_within_its_bounds() {
        let big = Home::default().add(
            60_000,
            3_000,
            |d, i| format!("Archive/{d:04}/file {i}.txt"),
            Document(EN_LETTER),
        );
        let (found, rows, reads) = suggest(&[big]);
        assert_eq!(found, Some("eng"));
        assert!(rows <= ROWS && reads <= READS, "{rows} rows, {reads} reads");
        // Eight chosen folders share the same reads: few each, so silence is allowed here.
        let many: Vec<_> = (0..8).map(|_| german(500)).collect();
        let (found, rows, reads) = suggest(&many);
        assert_ne!(found, Some("eng"));
        assert!(rows <= ROWS && reads <= READS, "{rows} rows, {reads} reads");
    }
}
