//! Words that tell a document apart, and the little words that do not.
//! A file that holds only "the", "die" or "la" of a question shares its
//! grammar, not its subject. Such a file stays in the list, after the files
//! that hold at least one telling word of the same question.

/// Articles, pronouns, prepositions, conjunctions and auxiliaries of the
/// languages people most often write here. A word that is also an ordinary
/// noun elsewhere (hat, war, son, door, may, plus, pour, era, come, dove, ale,
/// ten, pod, num, dal, alle, quelle, met, tot, lub, jest) is left out.
const LITTLE: &[&str] = &[
    // English
    "a", "an", "the", "and", "or", "but", "if", "of", "to", "in", "on", "at", "by", "for", "from",
    "with", "without", "into", "onto", "over", "under", "about", "after", "before", "during",
    "while", "as", "than", "then", "so", "not", "no", "nor", "is", "are", "was", "were", "be",
    "been", "being", "am", "do", "does", "did", "done", "have", "has", "had", "having", "will",
    "would", "shall", "should", "can", "could", "might", "must", "i", "me", "my", "mine", "we",
    "our", "ours", "you", "your", "yours", "he", "him", "his", "she", "her", "hers", "it", "its",
    "they", "them", "their", "theirs", "this", "that", "these", "those", "there", "here", "where",
    "when", "why", "how", "what", "which", "who", "whom", "whose", "all", "any", "some", "each",
    "every", "both", "either", "neither", "too", "very", "just", "also", "only", "up", "down",
    "out", "off", "again", "once", // German
    "der", "die", "das", "den", "dem", "des", "ein", "eine", "einer", "eines", "einem", "einen",
    "und", "oder", "aber", "wenn", "weil", "dass", "ob", "als", "wie", "so", "nicht", "kein",
    "keine", "zu", "zum", "zur", "im", "in", "am", "an", "auf", "aus", "bei", "mit", "nach", "von",
    "vor", "für", "über", "unter", "durch", "gegen", "ohne", "um", "bis", "seit", "ist", "sind",
    "waren", "sein", "bist", "haben", "hatte", "hatten", "wird", "werden", "wurde", "wurden",
    "kann", "können", "konnte", "muss", "müssen", "soll", "sollen", "darf", "dürfen", "will",
    "wollen", "ich", "du", "er", "sie", "es", "wir", "ihr", "mich", "mir", "dich", "dir", "uns",
    "euch", "sich", "mein", "meine", "dein", "deine", "sein", "seine", "unser", "unsere", "euer",
    "ihre", "was", "wer", "wo", "wann", "warum", "wohin", "woher", "welche", "welcher", "welches",
    "dieser", "diese", "dieses", "jener", "hier", "dort", "da", "auch", "nur", "noch", "schon",
    "sehr", // French
    "le", "la", "les", "l", "un", "une", "des", "du", "de", "d", "au", "aux", "et", "ou", "mais",
    "si", "que", "qu", "qui", "quoi", "dont", "où", "quand", "comment", "pourquoi", "ne", "pas",
    "ni", "à", "a", "en", "dans", "sur", "sous", "par", "avec", "sans", "chez", "vers", "entre",
    "est", "sont", "était", "être", "ai", "as", "avons", "avez", "ont", "avoir", "fait", "faut",
    "peut", "je", "j", "tu", "il", "elle", "on", "nous", "vous", "ils", "elles", "me", "m", "te",
    "t", "se", "s", "lui", "leur", "leurs", "mon", "ma", "mes", "ta", "tes", "sa", "ses", "notre",
    "nos", "votre", "vos", "ce", "cet", "cette", "ces", "y", // Spanish
    "el", "la", "los", "las", "lo", "un", "una", "unos", "unas", "y", "o", "pero", "si", "que",
    "qué", "quien", "quién", "donde", "dónde", "cuando", "cuándo", "como", "cómo", "por", "porque",
    "para", "con", "sin", "en", "de", "del", "al", "a", "sobre", "entre", "hasta", "desde", "es",
    "fue", "ser", "estar", "está", "están", "he", "ha", "han", "tengo", "tiene", "yo", "tú", "él",
    "ella", "nosotros", "vosotros", "ellos", "ellas", "me", "te", "se", "nos", "os", "le", "les",
    "mi", "mis", "tu", "tus", "su", "sus", "nuestro", "nuestra", "este", "esta", "estos", "estas",
    "ese", "esa", "no", "ni", "muy", "también", // Croatian
    "i", "a", "ili", "da", "je", "su", "sam", "si", "smo", "ste", "biti", "bio", "bila", "bilo",
    "će", "ću", "ćeš", "ćemo", "hoće", "ne", "ni", "u", "na", "o", "od", "do", "za", "s", "sa",
    "iz", "k", "ka", "po", "pri", "kod", "kroz", "preko", "prema", "bez", "nad", "se", "mi", "ti",
    "on", "ona", "ono", "oni", "one", "vi", "me", "te", "ga", "ju", "ih", "nam", "vam", "im",
    "moj", "moja", "moje", "tvoj", "tvoja", "njegov", "njezin", "naš", "vaš", "što", "tko", "gdje",
    "kada", "kad", "kako", "zašto", "koji", "koja", "koje", "kojima", "ovaj", "ovo", "taj", "ta",
    "to", "može", "mogu", "treba", // Italian
    "il", "lo", "la", "i", "gli", "le", "un", "uno", "una", "e", "o", "ma", "se", "che", "chi",
    "cui", "quando", "perché", "non", "di", "a", "da", "in", "con", "su", "per", "tra", "fra",
    "del", "della", "dei", "delle", "al", "alla", "è", "sono", "essere", "ho", "ha", "hanno", "io",
    "tu", "lui", "noi", "voi", "loro", "mi", "ti", "ci", "vi", "si", "mio", "mia", "suo", "sua",
    "questo", "questa", "quello", "quella", // Dutch
    "de", "het", "een", "en", "of", "maar", "als", "dat", "die", "dit", "deze", "wat", "wie",
    "waar", "wanneer", "waarom", "niet", "geen", "te", "van", "in", "op", "aan", "voor", "bij",
    "naar", "uit", "om", "over", "is", "zijn", "was", "waren", "heeft", "hebben", "had", "wordt",
    "worden", "kan", "kunnen", "moet", "moeten", "zal", "zou", "ik", "jij", "je", "hij", "zij",
    "ze", "wij", "we", "jullie", "mij", "me", "mijn", "jouw", "zijn", "haar", "ons", "onze", "er",
    "hier", "daar", "ook", // Portuguese
    "o", "a", "os", "as", "um", "uma", "e", "ou", "mas", "se", "que", "quem", "onde", "quando",
    "como", "porque", "não", "de", "do", "da", "dos", "das", "em", "no", "na", "nos", "nas", "por",
    "para", "com", "sem", "ao", "à", "é", "são", "ser", "estar", "está", "tem", "tu", "ele", "ela",
    "nós", "vós", "eles", "elas", "me", "te", "se", "nos", "lhe", "meu", "minha", "seu", "sua",
    "este", "esta", "esse", "essa", "qual", "quais", "meus", "minhas", "pelo", "pela",
    "numa", // Italian, French, Spanish and Dutch, more
    "nel", "nella", "nei", "sul", "sulla", "dalla", "degli", "agli", "allo", "dello", "quale",
    "quali", "cosa", "quel", "quels", "quelles", "cuál", "cual", "zonder", "onder",
    "tegen", // Polish
    "w", "we", "z", "ze", "przy", "dla", "przez", "oraz", "albo", "że", "czy", "jak", "kto",
    "gdzie", "kiedy", "mój", "moja", "moje", "mojego", "mojej", "moich", "mnie", "się", "są",
    "był", "była", "było", "tego", "tej", "nie", "jaki", "jaka", "jakie", "który", "która",
    "które",
];

/// Whether a word, in any case, is a little word.
pub fn little(clue: &str) -> bool {
    LITTLE.contains(&clue.to_lowercase().as_str())
}

/// The little words of a question that also has others, in lower case: a window that marks
/// the found words leaves these unmarked. Quoted words are all meant, and so are the words of
/// a question made of little words alone.
pub fn little_words(question: &str) -> Vec<String> {
    if jsr_engine::has_query_quotes(question) {
        return Vec::new();
    }
    let (little, other): (Vec<_>, Vec<_>) = question
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .partition(|word| little(word));
    if other.is_empty() {
        return Vec::new();
    }
    little.into_iter().map(str::to_lowercase).collect()
}

/// The telling words of a question as the index writes them. Empty when the
/// question is made of little words alone, so that it keeps its usual order.
pub(super) fn words(question: &str) -> Vec<String> {
    let mut telling = Vec::new();
    jsr_tokenize::for_each(question, |word, _| {
        if !(LITTLE.contains(&word) && !jsr_engine::plant("telling-little-words-tell"))
            && !telling.iter().any(|w| w == word)
        {
            telling.push(word.to_owned());
        }
    });
    telling
}

/// Words that open a question, in German and English.
const ASKING: &[&str] = &[
    "wer", "wen", "wem", "wessen", "was", "wann", "wo", "woher", "wohin", "wie", "wieso",
    "weshalb", "warum", "welche", "welcher", "welches", "welchen", "welchem", "wieviel",
    "wieviele", "who", "whom", "whose", "what", "whats", "when", "where", "which", "why", "how",
];
/// "bis wann", "seit wann", "until when": a word opening the question with one of `ASKING`.
const BEFORE_ASKING: &[&str] = &["bis", "seit", "ab", "until", "since", "from"];
/// "wie viel", "wie lange", "how much", "how long": right after "wie" or "how".
const HOW: &[&str] = &[
    "viel", "viele", "hoch", "lange", "oft", "spät", "much", "many", "long", "often", "late",
];
/// Helper verbs and the one asking, as a question holds them.
const HELPING: &[&str] = &[
    "ist", "sind", "war", "waren", "hat", "hatte", "hatten", "habe", "hab", "haben", "hast", "bin",
    "bist", "wird", "werden", "wurde", "wurden", "kann", "können", "muss", "müssen", "soll",
    "sollen", "darf", "is", "are", "was", "were", "am", "do", "does", "did", "have", "has", "had",
    "will", "can", "could", "should", "would", "s", "ich", "du", "wir", "ihr", "man", "i", "you",
    "we",
];

/// The question as the word search takes it: a question opening with a
/// question word ("wann", "how much") leaves out its question words, helper
/// verbs and the one asking. Papers rarely write "wann" or "did"; a FAQ or a
/// title like "Wer bin ich" does, and would outrank the paper that answers.
/// A question made of such words alone stays as it is, as does one holding
/// quotes, and any other.
pub(crate) fn searched(question: &str) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    if jsr_engine::plant("question-words-searched") {
        return Cow::Borrowed(question);
    }
    // "\"who am I\" song": a quoted phrase is searched as written.
    if jsr_engine::has_query_quotes(question)
        && !jsr_engine::plant("question-words-in-quotes-left-out")
    {
        return Cow::Borrowed(question);
    }
    let mut spans: Vec<(String, std::ops::Range<usize>)> = Vec::new();
    jsr_tokenize::for_each_spanned(question, |word, _, span| {
        spans.push((word.to_owned(), span))
    });
    let opens = match spans.as_slice() {
        [(first, _), ..] if ASKING.contains(&first.as_str()) => 1,
        [(first, _), (second, _), ..]
            if BEFORE_ASKING.contains(&first.as_str()) && ASKING.contains(&second.as_str()) =>
        {
            2
        }
        _ => return Cow::Borrowed(question),
    };
    let how = matches!(spans[opens - 1].0.as_str(), "wie" | "how");
    let last = spans.len() - 1;
    let mut kept = String::with_capacity(question.len());
    let mut from = 0;
    for (i, (word, span)) in spans.iter().enumerate() {
        // The last word may be unfinished while typing: it stays.
        let asking = i < opens
            || how && i == opens && HOW.contains(&word.as_str())
            || i < last && (ASKING.contains(&word.as_str()) || HELPING.contains(&word.as_str()));
        if asking && span.start >= from {
            kept.push_str(&question[from..span.start]);
            kept.push(' ');
            from = span.end;
        }
    }
    kept.push_str(&question[from..]);
    if words(&kept).is_empty() {
        Cow::Borrowed(question)
    } else {
        Cow::Owned(kept)
    }
}

/// Words asking what something costs, wherever they stand.
const COSTING: &[&str] = &[
    "kostet", "kosten", "gekostet", "kostete", "preis", "cost", "costs", "price",
];

/// The kind of answer a question asks for, as the largest of it a line
/// holds: a day for "wann", "bis wann" or "when"; a sum for "wie viel",
/// "how much" or "was kostet". `None` for any other search.
pub(crate) fn answer(question: &str) -> Option<fn(&str) -> Option<u64>> {
    if jsr_engine::plant("citations-answer-line-left-out") {
        return None;
    }
    let mut words = Vec::new();
    jsr_tokenize::for_each(question, |word, _| words.push(word.to_owned()));
    let at = |i: usize| words.get(i).map_or("", String::as_str);
    let first = if BEFORE_ASKING.contains(&at(0)) && ASKING.contains(&at(1)) {
        at(1)
    } else {
        at(0)
    };
    let how_much = matches!(
        (at(0), at(1)),
        ("wie", "viel" | "viele") | ("how", "much") | ("wieviel", _)
    );
    if how_much || ASKING.contains(&first) && words.iter().any(|w| COSTING.contains(&w.as_str())) {
        Some(|line| {
            super::amounts::amounts(line)
                .iter()
                .map(super::amounts::Amount::cents)
                .max()
        })
    } else if matches!(first, "wann" | "when") {
        Some(|line| {
            let day = |(y, m, d): (u16, u8, u8)| {
                u64::from(y) * 10_000 + u64::from(m) * 100 + u64::from(d)
            };
            super::dates::dates(line)
                .iter()
                .map(|date| day(date.key()))
                .chain(
                    super::dates::months(line, false)
                        .iter()
                        .map(|month| day(month.key())),
                )
                .max()
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{answer, little_words, searched, words};

    #[test]
    fn a_question_asks_for_a_day_or_a_sum() {
        let day = answer("wann läuft mein reisepass ab").unwrap();
        assert_eq!(day("Gültig bis 02.09.2027"), Some(20_270_902));
        assert_eq!(day("Nächste Hauptuntersuchung 06/2027"), Some(20_270_600));
        assert_eq!(day("Gebühr 141,70 Euro"), None);
        let sum = answer("wie viel hat die waschmaschine gekostet").unwrap();
        assert_eq!(sum("Gesamtbetrag 688,00 Euro, bezahlt"), Some(68_800));
        assert!(answer("how much did I pay for the washing machine").is_some());
        assert!(answer("was kostet die klassenfahrt").is_some());
        assert!(answer("bis wann läuft der vertrag").is_some());
        assert!(answer("wer ist der neue kassenwart").is_none());
        assert!(answer("tüv kosten").is_none());
        assert!(answer("wann").is_some());
    }

    #[test]
    fn a_question_is_searched_without_its_question_words() {
        let words = |q: &str| super::words(&searched(q));
        assert_eq!(
            words("wann läuft mein reisepass ab"),
            ["läuft", "reisepass", "ab"]
        );
        assert_eq!(
            words("wie viel hat die waschmaschine gekostet"),
            ["waschmaschine", "gekostet"]
        );
        assert_eq!(
            words("how much did I pay for the washing machine"),
            ["pay", "washing", "machine"]
        );
        assert_eq!(words("bis wann läuft der vertrag"), ["läuft", "vertrag"]);
        assert_eq!(
            words("which doctor did I see in march"),
            ["doctor", "see", "march"]
        );
        // A title made of question words stays whole, as does any other search.
        assert_eq!(searched("wer bin ich"), "wer bin ich");
        assert_eq!(words("Was ist Metaphysik"), ["metaphysik"]);
        assert_eq!(searched("kassenwart wer ist"), "kassenwart wer ist");
        // While typing, the last word stays.
        assert_eq!(words("wann ist"), Vec::<String>::new());
        assert_eq!(words("welche versicherung hab"), ["versicherung", "hab"]);
    }

    #[test]
    fn little_words_stay_unmarked_only_beside_others() {
        assert_eq!(little_words("Letter from the landlord"), ["from", "the"]);
        assert_eq!(little_words("Brief von der Vermieterin"), ["von", "der"]);
        assert!(little_words("the who").is_empty());
        assert!(little_words("\"to the lighthouse\"").is_empty());
        assert!(little_words("nebenkosten 2024").is_empty());
    }

    #[test]
    fn little_words_do_not_tell() {
        assert_eq!(
            words("where will the kids compete if it gets too hot"),
            ["kids", "compete", "gets", "hot"]
        );
        assert_eq!(
            words("wo legt der Bote die Sendungen hin"),
            ["legt", "bote", "sendungen", "hin"]
        );
        assert_eq!(words("où laisser les petits"), ["laisser", "petits"]);
        assert!(words("the who").is_empty());
        assert_eq!(words("my red hat"), ["red", "hat"]);
        assert_eq!(words("47 euro"), ["47", "euro"]);
        assert_eq!(words("kiedy wygasa mój paszport"), ["wygasa", "paszport"]);
        assert_eq!(words("quale contratto nel 2024"), ["contratto", "2024"]);
        assert_eq!(words("factuur zonder btw"), ["factuur", "btw"]);
        // Words of German or English stay words.
        for (question, all) in [
            ("jest config", ["jest", "config"]),
            ("met office", ["met", "office"]),
            ("dal recipe", ["dal", "recipe"]),
            ("alle rechnungen", ["alle", "rechnungen"]),
            ("quelle angeben", ["quelle", "angeben"]),
            ("tiny tot", ["tiny", "tot"]),
            ("num lock", ["num", "lock"]),
            ("lub oil", ["lub", "oil"]),
        ] {
            assert_eq!(words(question), all, "{question}");
        }
    }
}
