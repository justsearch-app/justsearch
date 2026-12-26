//! Which cards of a Space are about the same thing, by the words they share. It is worked out
//! when a person asks for it, from the text the index holds, and nothing of it is kept.
use super::{Board, PREFIX};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// So many words of a file say what it is about.
const WORDS: usize = 4000;
/// Enough text for them.
const NEAR: usize = 64 * 1024;
/// A word in the name of a file counts as much as so many in it.
const NAME: u32 = 2;
/// Fewer words shared with any other card say nothing: a photo or a line of notes stays alone.
const LEAST: usize = 5;
/// How alike two groups are on average before they become one. In an invented home folder the
/// papers of the energy, the council tax, the mortgage and the landlord then stand together, and
/// house notes, a research paper and an old bulletin alone.
const ALIKE: f64 = 0.13;
/// Two cards alone are more often alike by chance, so they have to be more so.
const PAIR: f64 = 0.2;
/// The little words of a language ("that", "nicht") say nothing of a topic. Where fewer of a text's
/// words are among those known, its language is another, and its words of three letters are taken
/// for little ones: a fourth and more in the languages known, a seventh at most in Swedish,
/// Russian or Turkish.
const KNOWN: f64 = 0.2;

/// The words of a file and how often each is there, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Words(Vec<(Box<str>, u32)>);

fn stem(name: &[u8]) -> String {
    let name = String::from_utf8_lossy(name);
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    name.rsplit_once('.')
        .map_or(name, |(stem, _)| stem)
        .to_owned()
}

/// Long enough to mean something, and no number. Two signs are a word where scripts have no spaces.
fn tells(word: &str) -> bool {
    if jsr_api::little(word) && !jsr_engine::plant("topics-by-little-words") {
        return false;
    }
    let least = if word.chars().all(|c| c >= '\u{2e80}') {
        2
    } else {
        3
    };
    word.chars().count() >= least && !word.chars().any(char::is_numeric)
}

pub(super) fn words(name: &[u8], text: &str) -> Words {
    let mut all: BTreeMap<Box<str>, u32> = BTreeMap::new();
    let mut count = 0;
    jsr_tokenize::for_each(&text[..text.floor_char_boundary(NEAR)], |word, _| {
        count += 1;
        if count <= WORDS && !word.chars().any(char::is_numeric) {
            *all.entry(word.into()).or_default() += 1;
        }
    });
    let (mut little, mut said) = (0, 0);
    for (word, count) in &all {
        said += count;
        little += if jsr_api::little(word) { *count } else { 0 };
    }
    let foreign = f64::from(little) < f64::from(said) * KNOWN;
    let short = |word: &str| word.chars().count() < 4 && word.chars().any(|c| c < '\u{2e80}');
    all.retain(|word, _| tells(word) && !(foreign && short(word)));
    jsr_tokenize::for_each(&stem(name), |word, _| {
        if tells(word) {
            *all.entry(word.into()).or_default() += NAME;
        }
    });
    Words(all.into_iter().collect())
}

/// One card that may join others.
pub(super) struct Card<'a> {
    pub name: &'a [u8],
    pub words: &'a Words,
}

type Weights<'a> = Vec<(&'a str, f64)>;

/// What each word says about where its card belongs: nothing when no other card has it, and
/// nothing when half of them do.
fn weigh<'a>(cards: &[Card<'a>]) -> Vec<Weights<'a>> {
    let mut having: HashMap<&str, usize> = HashMap::new();
    for card in cards {
        for (word, _) in &card.words.0 {
            *having.entry(word).or_default() += 1;
        }
    }
    let all = cards.len() as f64;
    let half = (all / 2.0).max(2.0);
    let common = jsr_engine::plant("topics-common-words-count");
    let weights = |card: &Card<'a>| {
        let (mut own, mut alone): (Weights, _) = (Vec::new(), 0.0);
        for (word, count) in &card.words.0 {
            let having = having.get(&**word).copied().unwrap_or(1);
            let shared = having as f64;
            let rest = if common {
                1.0
            } else {
                1.0 - (shared - 1.0) / half
            };
            let weight = (1.0 + f64::from(*count).ln()) * (all / shared).ln() * rest;
            if having > 1 && weight > 0.0 {
                own.push((word, weight));
            } else {
                alone += weight * weight;
            }
        }
        if own.len() < LEAST && !jsr_engine::plant("topics-by-one-word") {
            own.clear();
        }
        // Beside what it shares counts half what it has alone: any two texts of a language, and long
        // ones above all, have a few ordinary words in common, and that is little of what they say.
        let shared = own.iter().map(|(_, w)| w * w).sum::<f64>();
        if jsr_engine::plant("topics-by-ordinary-words") {
            alone = 0.0;
        }
        let long = (shared * (shared + alone)).powf(0.25);
        own.iter_mut().for_each(|(_, w)| *w /= long);
        own
    };
    cards.iter().map(weights).collect()
}

fn alike(a: &Weights, b: &Weights) -> f64 {
    let (mut sum, mut a, mut b) = (0.0, a.iter().peekable(), b.iter().peekable());
    while let (Some((left, x)), Some((right, y))) = (a.peek(), b.peek()) {
        match left.cmp(right) {
            std::cmp::Ordering::Less => _ = a.next(),
            std::cmp::Ordering::Greater => _ = b.next(),
            std::cmp::Ordering::Equal => {
                sum += x * y;
                a.next();
                b.next();
            }
        }
    }
    sum
}

/// The two groups most alike become one, again and again, until none are alike enough.
fn gathered(weights: &[Weights]) -> Vec<Vec<usize>> {
    let mut groups: Vec<_> = (0..weights.len()).map(|card| vec![card]).collect();
    let mut sums: Vec<Vec<f64>> = weights
        .iter()
        .map(|a| weights.iter().map(|b| alike(a, b)).collect())
        .collect();
    loop {
        let mut best = (ALIKE, None);
        for (i, a) in groups.iter().enumerate().filter(|(_, a)| !a.is_empty()) {
            for (j, b) in groups[..i]
                .iter()
                .enumerate()
                .filter(|(_, b)| !b.is_empty())
            {
                let near = sums[i][j] / (a.len() * b.len()) as f64;
                if near > best.0 {
                    best = (near, Some((i, j)));
                }
            }
        }
        let Some((i, j)) = best.1 else { break };
        let more = std::mem::take(&mut groups[i]);
        groups[j].extend(more);
        let row = sums[i].clone();
        for ((sums, add), other) in sums.iter_mut().zip(row).zip(0..) {
            if other != j {
                sums[j] += add;
            }
        }
        sums[j] = sums.iter().map(|sums| sums[j]).collect();
    }
    groups.retain(|group| match group[..] {
        [] | [_] => false,
        [a, b] => {
            alike(&weights[a], &weights[b]) >= PAIR || jsr_engine::plant("topics-pairs-by-chance")
        }
        _ => true,
    });
    groups.sort_by_key(|group| std::cmp::Reverse(group.len()));
    groups
}

/// What the buttons of the Space say would be no name beside them.
fn own(name: &str) -> bool {
    const OWN: [&str; 24] = [
        "add", "arrange", "card", "cards", "changed", "close", "compare", "copy", "feedback",
        "file", "files", "group", "keep", "kept", "link", "move", "open", "remove", "rename",
        "search", "sort", "space", "take", "undo",
    ];
    !jsr_engine::plant("topics-called-by-a-button") && OWN.contains(&name.to_lowercase().as_str())
}

/// The words the names of all these files share, one after the other, as they are written there.
fn shared(names: &[String]) -> Option<String> {
    let parts = |name: &str| -> Vec<String> {
        name.split(|c: char| !c.is_alphanumeric())
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let first = parts(names.first()?);
    let lower = |parts: &[String]| parts.join(" ").to_lowercase();
    let rest: Vec<_> = names[1..]
        .iter()
        .map(|name| format!(" {} ", lower(&parts(name))))
        .collect();
    let mut best: &[String] = &[];
    for from in 0..first.len() {
        for to in from + 1..=first.len() {
            let run = &first[from..to];
            let written = run.iter().all(|part| !part.chars().any(char::is_numeric));
            let said = format!(" {} ", lower(run));
            if written && run.len() > best.len() && rest.iter().all(|name| name.contains(&said)) {
                best = run;
            }
        }
    }
    let long = best.iter().any(|part| {
        tells(&part.to_lowercase())
            && (part.chars().count() > 3 || part.chars().all(|c| c >= '\u{2e80}'))
    });
    long.then(|| best.join(" "))
}

fn large(name: &str) -> String {
    let mut signs = name.chars();
    let first = signs.next().into_iter().flat_map(char::to_uppercase);
    first.chain(signs).collect()
}

/// A word most of the group has and few others do; one that is in the names of files first.
fn strongest(
    group: &[usize],
    weights: &[Weights],
    named: &[HashSet<String>],
    taken: &HashSet<String>,
) -> Option<String> {
    let mut score: BTreeMap<&str, (f64, usize)> = BTreeMap::new();
    for &card in group {
        for (word, weight) in &weights[card] {
            let twice = if named[card].contains(*word) {
                2.0
            } else {
                1.0
            };
            let (sum, times) = score.entry(word).or_default();
            *sum += weight * twice;
            *times += 1;
        }
    }
    let others = (weights.len() - group.len()).max(1) as f64;
    let mut best = (0.0, None);
    for (word, (sum, times)) in score {
        let outside = weights
            .iter()
            .enumerate()
            .filter(|(card, own)| {
                !group.contains(card) && own.binary_search_by(|(w, _)| (*w).cmp(word)).is_ok()
            })
            .count();
        let share = times as f64 / group.len() as f64;
        let long = word.chars().count() > 3 || word.chars().all(|c| c >= '\u{2e80}');
        let points = sum * share * (1.0 - outside as f64 / others).powi(2);
        if long && share > 0.5 && points > best.0 && !taken.contains(word) && !own(word) {
            best = (points, Some(word));
        }
    }
    best.1.map(large)
}

/// Groups of cards that share a topic, largest first, each with a name none of `taken` has.
pub(super) fn topics(cards: &[Card], taken: &[String]) -> Vec<(String, Vec<usize>)> {
    let weights = weigh(cards);
    let stems: Vec<_> = cards.iter().map(|card| stem(card.name)).collect();
    let named: Vec<HashSet<_>> = stems
        .iter()
        .map(|stem| jsr_tokenize::tokens(stem).into_iter().collect())
        .collect();
    let mut taken: HashSet<_> = taken.iter().map(|name| name.to_lowercase()).collect();
    let mut all = Vec::new();
    for mut group in gathered(&weights) {
        group.sort_unstable();
        let names: Vec<_> = group.iter().map(|card| stems[*card].clone()).collect();
        let name = shared(&names)
            .filter(|name| !taken.contains(&name.to_lowercase()) && !own(name))
            .map(|name| large(&name))
            .or_else(|| strongest(&group, &weights, &named, &taken));
        // Nothing to call it by: they have too little in common.
        let Some(name) = name.filter(|name| jsr_settings::spaces::title(name)) else {
            continue;
        };
        taken.insert(name.to_lowercase());
        all.push((name, group));
    }
    all
}

/// A file of a Space that is in no group, with everything taken from it.
struct Loose {
    path: Vec<u8>,
    words: Arc<Words>,
    handles: Vec<String>,
}

/// What a Space holds that could be sorted. The work itself needs nothing of the board.
pub(super) struct Sorting {
    space: u32,
    files: Vec<Loose>,
    taken: Vec<String>,
}

impl Board {
    pub(super) fn sorting(&self, space: u32) -> Sorting {
        let groups = self.groups.iter().filter(|(here, _)| *here == space);
        let (mut taken, mut inside) = (Vec::new(), HashSet::<u64>::new());
        for (_, group) in groups {
            taken.push(group.name.clone());
            inside.extend(&group.cards);
        }
        let mut files: BTreeMap<_, Loose> = BTreeMap::new();
        let mut settled = HashSet::new();
        for (n, file) in self.files.iter().filter(|(_, f)| f.space == Some(space)) {
            let (Some(item), Some(now)) = (&file.item, &file.now) else {
                continue;
            };
            if !file.state.open() {
                continue;
            }
            let place = (&item.root, &item.path);
            if inside.contains(&file.kept.id) {
                // What was taken from a file that has its group stays as it lies.
                if file.kept.passage.is_none() {
                    settled.insert(place);
                }
                continue;
            }
            let file = files.entry(place).or_insert_with(|| Loose {
                path: item.path.clone(),
                words: now.words.clone(),
                handles: Vec::new(),
            });
            file.handles.push(format!("{PREFIX}{n}"));
        }
        files.retain(|place, _| !settled.contains(place));
        Sorting {
            space,
            files: files.into_values().collect(),
            taken,
        }
    }
}

impl Sorting {
    pub(super) fn told(&self) -> Value {
        let cards: Vec<_> = self
            .files
            .iter()
            .map(|file| Card {
                name: &file.path,
                words: &file.words,
            })
            .collect();
        let groups: Vec<_> = topics(&cards, &self.taken)
            .into_iter()
            .map(|(name, group)| {
                let files = group.iter().map(|card| &self.files[*card]);
                let cards: Vec<_> = files.flat_map(|file| &file.handles).collect();
                json!({"name":name,"cards":cards})
            })
            .collect();
        json!({"kind":"space","topics":{"space":self.space,"groups":groups}})
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{handle, item, keep, now, open, shown};
    use super::super::{Action, State};
    use super::*;

    const BOILER: &str = "Boiler service carried out, pressure and flue checked, burner cleaned.";
    const BANK: &str = "Mortgage statement of the building society, interest and balance owed.";

    fn sorted(files: &[(&str, &str)], taken: &[String]) -> Vec<(String, Vec<usize>)> {
        let words: Vec<_> = files
            .iter()
            .map(|(name, text)| super::words(name.as_bytes(), text))
            .collect();
        let cards: Vec<_> = files
            .iter()
            .zip(&words)
            .map(|((name, _), words)| Card {
                name: name.as_bytes(),
                words,
            })
            .collect();
        topics(&cards, taken)
    }

    fn some() -> Vec<(&'static str, &'static str)> {
        vec![
            ("Home/Boiler service 2024.docx", BOILER),
            ("Bank/Mortgage 2023.pdf", BANK),
            ("Home/Boiler service 2025.docx", BOILER),
            ("Bank/statement 2025.pdf", BANK),
            (
                "Notes/Lyon.txt",
                "Museum of cinema, the old town, a boat on the river.",
            ),
            ("Pictures/IMG_1.jpg", ""),
            ("Pictures/IMG_2.jpg", ""),
            ("Bank/Mortgage 2025.pdf", BANK),
        ]
    }

    #[test]
    fn cards_about_the_same_thing_come_together_under_a_name_and_the_rest_stay() {
        let found = sorted(&some(), &[]);
        assert_eq!(
            found,
            [
                ("Mortgage".to_owned(), vec![1, 3, 7]),
                ("Boiler service".to_owned(), vec![0, 2]),
            ]
        );
        let other = sorted(&some(), &["boiler service".to_owned()]);
        assert_eq!(other[1].1, [0, 2]);
        assert_ne!(other[1].0.to_lowercase(), "boiler service");
    }

    #[test]
    fn no_group_is_called_as_a_button_is() {
        let own = "keep keep keep keep keep receipt kettle warranty invoice delivery";
        let mut files = some();
        files.extend([("x/one.txt", own), ("x/two.txt", own), ("x/three.txt", own)]);
        let of = |files: &[_]| {
            let all = sorted(files, &[]);
            let name = all.into_iter().find(|(_, cards)| cards == &[8, 9, 10]);
            name.map(|(name, _)| name)
        };
        assert!(of(&files).is_some_and(|name| own.contains(&name.to_lowercase())));
        assert_ne!(of(&files).as_deref(), Some("Keep"));
        for (file, name) in files[8..].iter_mut().zip(["Keep 1", "Keep 2", "Keep 3"]) {
            file.0 = name;
        }
        assert!(of(&files).is_some_and(|name| name != "Keep"));
    }

    #[test]
    fn a_word_that_many_cards_have_joins_none() {
        let own = [
            "apple pear plum cherry quince",
            "harbour ship sail mast anchor",
            "violin cello flute drum organ",
        ];
        let all = "dear all please find the enclosed copy of our letter with kind regards";
        // Four of six write letters, about two things.
        let text = |i: usize| match i % 3 {
            2 => own[2].to_owned(),
            other => format!("{all} {}", own[other]),
        };
        let texts: Vec<_> = (0..6).map(text).collect();
        let files: Vec<_> = texts.iter().map(|text| ("x.txt", text.as_str())).collect();
        let found: Vec<_> = sorted(&files, &[])
            .into_iter()
            .map(|(_, cards)| cards)
            .collect();
        assert_eq!(found, [vec![0, 3], vec![1, 4], vec![2, 5]]);
    }

    /// Letters about nothing alike, in English and in German.
    const LETTERS: [(&str, &str); 8] = [
        (
            "house-notes.md",
            "Everything about the kitchen that we have talked about. The tiles that Tom chose were too dark, so these are the ones that will be laid there after Easter.",
        ),
        (
            "Letter to landlord.docx",
            "I am writing about the window in the flat that has not been closing. These are the days on which I was there, and they are all that I can do after work.",
        ),
        (
            "bulletin.pdf",
            "These are the tables that were printed there in March. All that have been changed after that are marked, and the ones which are not were taken from the year before.",
        ),
        (
            "paper.pdf",
            "We have shown that asking about what they were looking for is all that these programs need. There are questions which have been answered after one more word.",
        ),
        (
            "Lehrerin.odt",
            "Unsere Tochter war krank und wird auch heute nicht in die Schule kommen. Wenn das noch einmal ist, werden wir uns bei Ihnen melden, aber sie kann schon lesen.",
        ),
        (
            "Reise.txt",
            "Wenn wir nach Porto fahren, werden wir auch die Brücken sehen. Das ist noch nicht sicher, aber wir haben schon ein Zimmer, und die Koffer sind bei uns.",
        ),
        (
            "Garten.txt",
            "Die Tomaten sind noch grün, aber wir haben schon Bohnen. Wenn das Wetter nicht wird, kann auch der Salat unter das Dach, und die Kürbisse werden bei uns im Keller liegen.",
        ),
        (
            "Verein.txt",
            "Wir haben auch den Raum noch nicht, aber die Noten sind schon da. Wenn das nicht wird, werden wir bei der Kirche fragen, und die Stühle kann man leihen.",
        ),
    ];

    #[test]
    fn little_words_bring_no_cards_together_and_name_no_group() {
        assert_eq!(sorted(&LETTERS, &[]), []);
        assert_eq!(sorted(&LETTERS[..4], &[]), []);
        let mut files = some();
        files.extend(LETTERS);
        let found = sorted(&files, &[]);
        assert_eq!(found, sorted(&some(), &[]));
        assert_eq!(
            shared(&["What was that 1", "What was that 2"].map(str::to_owned)),
            None
        );
    }

    /// Two about one boiler, one of a journey and one to a school, in languages whose little
    /// words the program doesn't know.
    const FOREIGN: [[(&str, &str); 4]; 4] = [
        [
            (
                "Pannan 2024.txt",
                "Hej, vi har varit hos er och gjort service på pannan i källaren. Trycket var för lågt och brännaren behövde rengöras. Vi har också bytt en packning som läckte vatten. Pannan ska kontrolleras igen om ett år, men om trycket sjunker före dess måste ni ringa till oss.",
            ),
            (
                "Service värme.txt",
                "Det här är ett kvitto för service av pannan. Brännaren är rengjord och trycket är inställt på rätt nivå, men en packning kommer att behöva bytas efter vintern. Om det läcker vatten från pannan ska ni stänga kranen och ringa till oss.",
            ),
            (
                "Lyon.txt",
                "När vi kom till Lyon var det redan mörkt, men vi hittade en liten restaurang som hade öppet. Efter maten gick vi över bron och tittade på staden från andra sidan floden. Nästa dag ska vi åka med båten och kanske också till museet om det inte regnar.",
            ),
            (
                "Till skolan.txt",
                "Hej, min dotter har varit sjuk sedan i måndags och kommer inte till skolan den här veckan. Hon har fått läxor av en kompis och ska göra dem när hon mår bättre. Om det är något mer som vi måste veta kan ni skriva till mig efter klockan fem.",
            ),
        ],
        [
            (
                "Kattila 2024.txt",
                "Kävimme teillä ja huolsimme kellarin kattilan. Paine oli liian alhainen, ja poltin piti puhdistaa. Vaihdoimme myös tiivisteen, koska se vuoti vettä. Kattila pitää tarkastaa uudelleen vuoden kuluttua, mutta jos paine laskee ennen sitä, teidän täytyy soittaa meille.",
            ),
            (
                "Huolto.txt",
                "Tämä on kuitti kattilan huollosta. Poltin on puhdistettu ja paine on säädetty oikein, mutta tiiviste pitää vaihtaa talven jälkeen. Jos kattila vuotaa vettä, sulkekaa hana ja soittakaa meille.",
            ),
            (
                "Lyon.txt",
                "Kun tulimme Lyoniin, oli jo pimeää, mutta löysimme pienen ravintolan, joka oli vielä auki. Ruoan jälkeen kävelimme sillan yli ja katselimme kaupunkia joen toiselta puolelta. Huomenna menemme laivalla ja ehkä myös museoon, jos ei sada.",
            ),
            (
                "Koululle.txt",
                "Hei, tyttäreni on ollut sairas maanantaista asti, eikä hän tule kouluun tällä viikolla. Hän on saanut läksyt ystävältään ja tekee ne, kun hän voi paremmin. Jos on vielä jotain, mitä meidän pitää tietää, voitte kirjoittaa minulle, mutta vasta viiden jälkeen.",
            ),
        ],
        [
            (
                "Kazan 2024.txt",
                "Evinize geldik ve bodrumdaki kazanın bakımını yaptık. Basınç çok düşüktü ve brülörün temizlenmesi gerekiyordu. Su kaçıran bir conta da değiştirildi. Kazan bir yıl sonra tekrar kontrol edilmeli, ama basınç daha önce düşerse bizi aramanız gerekiyor.",
            ),
            (
                "Bakım.txt",
                "Bu, kazanın bakımı için bir makbuzdur. Brülör temizlendi ve basınç doğru ayarlandı, ama conta kıştan sonra değiştirilmeli. Kazan su kaçırırsa vanayı kapatın ve bizi arayın.",
            ),
            (
                "Lyon.txt",
                "Lyon'a geldiğimizde hava çoktan kararmıştı, ama daha açık olan küçük bir lokanta bulduk. Yemekten sonra köprüden geçtik ve şehre nehrin öbür tarafından baktık. Yarın gemiyle gideceğiz, yağmur yağmazsa belki müzeye de gideriz, çok güzel olduğu için.",
            ),
            (
                "Okula.txt",
                "Merhaba, kızım pazartesiden beri hasta ve bu hafta okula gelmeyecek. Ödevlerini bir arkadaşından aldı, daha iyi olduktan sonra yapacak. Bilmemiz gereken başka bir şey varsa bana yazabilirsiniz, ama saat beşten sonra çok iyi olur.",
            ),
        ],
        [
            (
                "Котёл 2024.txt",
                "Мы были у вас и сделали обслуживание котла в подвале. Давление было слишком низким, и горелку нужно было почистить. Мы также заменили прокладку, потому что она пропускала воду. Котёл нужно проверить через год, но если давление упадёт раньше, вы должны нам позвонить.",
            ),
            (
                "Обслуживание.txt",
                "Это квитанция за обслуживание котла. Горелка почищена, и давление настроено правильно, но прокладку нужно будет заменить после зимы. Если котёл пропускает воду, закройте кран и позвоните нам.",
            ),
            (
                "Лион.txt",
                "Когда мы приехали в Лион, было уже темно, но мы нашли маленький ресторан, который был ещё открыт. После ужина мы перешли через мост и смотрели на город с другой стороны реки. Завтра мы поедем на корабле, а если не будет дождя, то также в музей.",
            ),
            (
                "В школу.txt",
                "Здравствуйте, моя дочь болеет с понедельника и на этой неделе не придёт в школу. Она получила уроки от подруги и сделает их, когда ей будет лучше. Если есть ещё что-то, что мы должны знать, вы можете написать мне, но только после пяти часов.",
            ),
        ],
    ];

    #[test]
    fn a_language_the_program_knows_no_little_words_of_is_no_topic() {
        let all = FOREIGN.concat();
        let pairs = [vec![0, 1], vec![4, 5], vec![8, 9], vec![12, 13]];
        let of = |files: &[_], from: usize| {
            let found = sorted(files, &[]).into_iter().map(|(_, cards)| cards);
            let mut found: Vec<_> = found
                .filter(|cards| cards.iter().any(|c| *c >= from))
                .collect();
            found.sort();
            found
        };
        assert_eq!(of(&all, 0), pairs);
        for own in FOREIGN {
            // Among few cards and among many.
            for before in [LETTERS[..5].to_vec(), [some(), LETTERS.to_vec()].concat()] {
                let n = before.len();
                assert_eq!(
                    of(&[before, own.to_vec()].concat(), n),
                    [[n, n + 1]],
                    "{}",
                    own[0].0
                );
            }
        }
    }

    #[test]
    fn one_or_two_words_in_common_are_no_topic() {
        let found = sorted(
            &[
                ("a.txt", "Meet Claire on Friday"),
                ("b.txt", "Claire likes pears"),
                ("c.txt", BANK),
                ("d.txt", BOILER),
                ("e.txt", ""),
            ],
            &[],
        );
        assert_eq!(found, []);
    }

    #[test]
    fn two_cards_alone_have_to_be_more_alike_than_several() {
        let card = |own, same: f64| vec![("same", same), (own, (1.0 - same * same).sqrt())];
        let some = [card("t", 0.4), card("u", 0.4), card("v", 0.4)];
        assert_eq!(gathered(&some), [[0, 1, 2]]);
        assert!(gathered(&some[..2]).is_empty());
        assert_eq!(gathered(&[card("t", 0.5), card("u", 0.5)]), [[0, 1]]);
    }

    #[test]
    fn names_are_taken_from_what_the_files_are_called() {
        let name =
            |names: &[&str]| shared(&names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>());
        assert_eq!(
            name(&["Council Tax 2025-26", "Council_Tax 2019"]).as_deref(),
            Some("Council Tax")
        );
        assert_eq!(name(&["IMG_1", "IMG_2"]), None);
        assert_eq!(name(&["scan0046", "scan0047"]), None);
        assert_eq!(large("öl"), "Öl");
    }

    #[test]
    fn only_loose_files_that_may_be_shown_are_sorted_with_what_was_taken_from_them()
    -> Result<(), &'static str> {
        let mut board = open();
        let mut put = |path: &str, text: &str, state: State| {
            let n = shown(&mut board, path, State::Same);
            keep(&mut board, n, 1)?;
            if let Some(file) = board.files.get_mut(&n) {
                let words = Arc::new(super::words(path.as_bytes(), text));
                file.item = Some(item(path));
                file.now = Some(super::super::Now {
                    words,
                    ..now(Some("a1"), 2048, 5)
                });
                file.state = state;
            }
            Ok::<_, &str>(n)
        };
        let first = put("Mortgage 2023.pdf", BANK, State::Same)?;
        let second = put("Mortgage 2024.pdf", BANK, State::Changed)?;
        let grouped = put("Mortgage 2025.pdf", BANK, State::Same)?;
        put("Mortgage secret.pdf", BANK, State::LeftOut)?;
        put("Boiler service 2024.docx", BOILER, State::Same)?;
        put("Boiler service 2025.docx", BOILER, State::Gone)?;
        put(
            "Lyon.txt",
            "Museum of cinema, the old town, a boat.",
            State::Same,
        )?;
        put(
            "Garden.txt",
            "Beans, peas and carrots in the third bed.",
            State::Same,
        )?;
        put(
            "Claire.txt",
            "Birthday cake with lemon and a new scarf.",
            State::Same,
        )?;
        let own = |words: &str| jsr_settings::spaces::Passage {
            words: words.to_owned(),
            before: String::new(),
            after: String::new(),
            page: None,
            line: None,
        };
        board.change(Action::Group {
            cards: vec![handle(grouped)],
            name: "Mortgage".to_owned(),
        })?;
        let mut taken = Vec::new();
        for n in [first, grouped] {
            board.change(Action::Excerpt {
                id: 9,
                handle: handle(n),
                space: 1,
                spot: super::super::tests::SPOT,
                passage: own("interest and balance owed"),
                group: None,
            })?;
            taken.push(handle(board.next));
        }
        let before = board.whole();
        let told = board.sorting(1).told();
        assert_eq!(told["topics"]["space"], 1);
        let groups = told["topics"]["groups"].as_array().cloned();
        let groups = groups.unwrap_or_default();
        assert_eq!(groups.len(), 1, "{told}");
        let cards = [handle(first), taken[0].clone(), handle(second)];
        assert_eq!(groups[0]["cards"], json!(cards));
        assert_ne!(groups[0]["name"], "Mortgage");
        assert_eq!(board.whole(), before);
        Ok(())
    }
}
