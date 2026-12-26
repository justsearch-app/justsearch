//! The words of the other language that ordinary papers carry for a typed
//! word: "electricity bill" asked of a German Stromrechnung, "kündigung" of
//! an English notice of termination. English and German only, from a plain
//! table of everyday words, a phrase on the English side standing for one
//! German compound. Each other word is searched only if some file holds it,
//! and a file found only through one comes after the files holding the word
//! as typed (see `Typed::below`).
use super::forms;

/// The other-language words to search for the typed `words`, each with the
/// typed word it stands for, closest first. A German compound the table
/// lacks is read by its parts ("reiseversicherung": reise, versicherung).
/// The forms of each other word (other endings and spellings) come too; the
/// caller keeps only those the index holds.
pub(super) fn of(words: &[String]) -> Vec<(String, Vec<String>)> {
    let words: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let mut found: Vec<(String, Vec<String>)> = Vec::new();
    // A word of the table is also searched in its plural: "rechnungen",
    // "invoices"; never shortened ("kind" for "kinder") or otherwise ended
    // ("müller" for "müll", "reported" for "report").
    let plurals = |word: &str| {
        let mut all = vec![word.to_owned()];
        all.extend(forms::spellings(word));
        all.extend(
            forms::of(word)
                .endings
                .into_iter()
                .filter(|f| plural(word, f)),
        );
        all
    };
    let mut add = |typed: &str, other: &str| {
        let all: Vec<String> = plurals(other)
            .into_iter()
            .filter(|form| !words.contains(form))
            .collect();
        if !all.is_empty() && !found.iter().any(|(t, f)| t == typed && f[0] == all[0]) {
            found.push((typed.to_owned(), all));
        }
    };
    // English phrases standing for one German word: each typed word of the
    // phrase stands for it.
    for (english, german) in PAIRS {
        let parts: Vec<&str> = english.split(' ').collect();
        if parts.len() > 1
            && words
                .windows(parts.len())
                .any(|run| run.iter().zip(&parts).all(|(w, p)| w == p))
        {
            for part in parts {
                add(part, german);
            }
        }
    }
    for word in &words {
        if word.chars().count() < 3 || !word.chars().all(char::is_alphabetic) {
            continue;
        }
        // The typed word, or its singular: "bills", "rechnungen"; "care" is
        // not "car".
        let keys = std::iter::once(word.clone())
            .chain(forms::spellings(word))
            .chain(
                forms::of(word)
                    .endings
                    .into_iter()
                    .filter(|f| plural(f, word)),
            );
        let mut any = false;
        for key in keys {
            for other in others(&key) {
                any = true;
                for part in other.split(' ') {
                    add(word, part);
                }
            }
        }
        if any {
            continue;
        }
        // A German compound by its parts: the last names what it is, the
        // first what kind. A joining s stays out ("arbeitsvertrag").
        let chars: Vec<char> = word.chars().collect();
        for cut in 3..chars.len().saturating_sub(3) {
            let heads = german(&chars[cut..].iter().collect::<String>());
            if heads.is_empty() {
                continue;
            }
            let lead: String = chars[..cut].iter().collect();
            let mut leads = german(&lead);
            if let Some(stem) = lead.strip_suffix('s').filter(|_| leads.is_empty()) {
                leads = german(stem);
            }
            for other in heads.into_iter().chain(leads) {
                for part in other.split(' ') {
                    add(word, part);
                }
            }
            break;
        }
    }
    found
}

/// Whether an asked word dates or counts rather than says what a paper is
/// about: a year, a number, a month. A file found through the other
/// language does not pass one holding the typed word for holding these too.
pub(super) fn dating(word: &str) -> bool {
    const MONTHS: [&str; 23] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
        "januar",
        "februar",
        "märz",
        "mai",
        "juni",
        "juli",
        "oktober",
        "dezember",
        "jan",
        "feb",
        "dez",
    ];
    word.chars().any(|c| c.is_ascii_digit()) || MONTHS.contains(&word.to_lowercase().as_str())
}

/// Whether `plural` is `word` with a plural ending: s, es, n, en or e (the
/// last after an umlaut: "verträge" of "vertrag").
fn plural(word: &str, plural: &str) -> bool {
    let plain = |w: &str| w.replace('ä', "a").replace('ö', "o").replace('ü', "u");
    let umlaut = plain(plural) != plural;
    plain(plural)
        .strip_prefix(&plain(word))
        .is_some_and(|ending| matches!(ending, "s" | "es" | "n" | "en") || ending == "e" && umlaut)
}

/// Whether `other` alone is the table's word for `word` in the other language:
/// "rechnung" for "bill", not "bill" for "nebenkostenabrechnung" ("utility bill").
pub fn whole_other(word: &str, other: &str) -> bool {
    let other = other.to_lowercase();
    others(&word.to_lowercase()).contains(&other.as_str())
}

/// The table's words of the other language for one word, as either side.
fn others(word: &str) -> Vec<&'static str> {
    let mut found: Vec<&'static str> = Vec::new();
    for (english, german) in PAIRS {
        let other = if *english == word {
            *german
        } else if *german == word && !crate::plant("other-language-one-way") {
            *english
        } else {
            continue;
        };
        if !found.contains(&other) {
            found.push(other);
        }
    }
    // An English phrase is searched word by word, so only where no single
    // word says it: "zeugnis" is a certificate, not a "report" and a "card".
    if found.iter().any(|other| !other.contains(' ')) {
        found.retain(|other| !other.contains(' '));
    }
    found
}

/// The English words for a German word of the table.
fn german(word: &str) -> Vec<&'static str> {
    PAIRS
        .iter()
        .filter(|(_, german)| *german == word)
        .map(|(english, _)| *english)
        .collect()
}

/// English and German words for the same thing in ordinary papers. A word
/// that means something else in the other language ("gift", "rat", "kind",
/// "chef", "brief", "handy", "note", "police") is not among them.
const PAIRS: &[(&str, &str)] = &[
    // money and bills
    ("bill", "rechnung"),
    ("invoice", "rechnung"),
    ("receipt", "quittung"),
    ("receipt", "beleg"),
    ("receipt", "kassenbon"),
    ("payment", "zahlung"),
    ("payment reminder", "mahnung"),
    ("reminder", "mahnung"),
    ("bank statement", "kontoauszug"),
    ("statement", "kontoauszug"),
    ("account", "konto"),
    ("transfer", "überweisung"),
    ("direct debit", "lastschrift"),
    ("salary", "gehalt"),
    ("wage", "lohn"),
    ("payslip", "gehaltsabrechnung"),
    ("payslip", "lohnabrechnung"),
    ("pay slip", "gehaltsabrechnung"),
    ("tax", "steuer"),
    ("taxes", "steuern"),
    ("tax return", "steuererklärung"),
    ("tax office", "finanzamt"),
    ("tax assessment", "steuerbescheid"),
    ("refund", "erstattung"),
    ("refund", "rückerstattung"),
    ("fee", "gebühr"),
    ("fees", "gebühren"),
    ("cost", "kosten"),
    ("costs", "kosten"),
    ("price", "preis"),
    ("offer", "angebot"),
    ("quote", "angebot"),
    ("order", "bestellung"),
    ("delivery", "lieferung"),
    ("contract", "vertrag"),
    ("cancellation", "kündigung"),
    ("termination", "kündigung"),
    ("notice", "kündigung"),
    ("deposit", "kaution"),
    ("debt", "schulden"),
    ("loan", "kredit"),
    ("loan", "darlehen"),
    ("pension", "rente"),
    ("pension", "rentenversicherung"),
    ("budget", "haushaltsbuch"),
    ("donation", "spende"),
    ("membership", "mitgliedschaft"),
    ("membership fee", "mitgliedsbeitrag"),
    ("contribution", "beitrag"),
    ("subscription", "abo"),
    ("subscription", "abonnement"),
    // utilities and home
    ("electricity", "strom"),
    ("electricity bill", "stromrechnung"),
    ("electricity", "stromrechnung"),
    ("power bill", "stromrechnung"),
    ("water", "wasser"),
    ("heating", "heizung"),
    ("heating costs", "heizkosten"),
    ("heating", "heizkostenabrechnung"),
    ("utilities", "nebenkosten"),
    ("utility bill", "nebenkostenabrechnung"),
    ("service charges", "nebenkosten"),
    ("meter", "zähler"),
    ("meter reading", "zählerstand"),
    ("rent", "miete"),
    ("rental contract", "mietvertrag"),
    ("rental agreement", "mietvertrag"),
    ("lease", "mietvertrag"),
    ("tenancy", "mietvertrag"),
    ("landlord", "vermieter"),
    ("tenant", "mieter"),
    ("flat", "wohnung"),
    ("apartment", "wohnung"),
    ("house", "haus"),
    ("home", "zuhause"),
    ("address", "adresse"),
    ("address", "anschrift"),
    ("move", "umzug"),
    ("moving", "umzug"),
    ("registration", "anmeldung"),
    ("registration", "meldebescheinigung"),
    ("repair", "reparatur"),
    ("craftsman", "handwerker"),
    ("plumber", "klempner"),
    ("key", "schlüssel"),
    ("keys", "schlüssel"),
    ("furniture", "möbel"),
    ("kitchen", "küche"),
    ("garden", "garten"),
    ("cellar", "keller"),
    ("basement", "keller"),
    ("neighbour", "nachbar"),
    ("neighbor", "nachbar"),
    ("phone", "telefon"),
    ("mobile contract", "handyvertrag"),
    ("phone contract", "handyvertrag"),
    ("broadcasting fee", "rundfunkbeitrag"),
    ("tv licence", "rundfunkbeitrag"),
    ("waste", "müll"),
    ("rubbish", "müll"),
    ("garbage", "müll"),
    ("cleaning", "reinigung"),
    // insurance
    ("insurance", "versicherung"),
    ("health insurance", "krankenversicherung"),
    ("health insurance", "krankenkasse"),
    ("liability insurance", "haftpflichtversicherung"),
    ("liability insurance", "haftpflicht"),
    ("car insurance", "kfz-versicherung"),
    ("car insurance", "autoversicherung"),
    ("household insurance", "hausratversicherung"),
    ("contents insurance", "hausratversicherung"),
    ("policy", "versicherungsschein"),
    ("claim", "schadensmeldung"),
    ("damage", "schaden"),
    // health
    ("doctor", "arzt"),
    ("doctor", "ärztin"),
    ("dentist", "zahnarzt"),
    ("hospital", "krankenhaus"),
    ("hospital", "klinik"),
    ("pharmacy", "apotheke"),
    ("medicine", "medikament"),
    ("medication", "medikament"),
    ("medicines", "medikamente"),
    ("prescription", "rezept"),
    ("sick note", "krankmeldung"),
    ("sick note", "arbeitsunfähigkeitsbescheinigung"),
    ("sick leave", "krankschreibung"),
    ("appointment", "termin"),
    ("vaccination", "impfung"),
    ("vaccination", "impfpass"),
    ("blood test", "blutbild"),
    ("blood", "blut"),
    ("findings", "befund"),
    ("diagnosis", "diagnose"),
    ("referral", "überweisung"),
    ("glasses", "brille"),
    ("surgery", "operation"),
    ("health", "gesundheit"),
    ("illness", "krankheit"),
    ("pregnancy", "schwangerschaft"),
    ("therapy", "therapie"),
    ("physiotherapy", "physiotherapie"),
    // work
    ("job", "stelle"),
    ("job", "arbeit"),
    ("work", "arbeit"),
    ("employer", "arbeitgeber"),
    ("employee", "arbeitnehmer"),
    ("employment contract", "arbeitsvertrag"),
    ("work contract", "arbeitsvertrag"),
    ("application", "bewerbung"),
    ("job application", "bewerbung"),
    ("cover letter", "anschreiben"),
    ("cv", "lebenslauf"),
    ("resume", "lebenslauf"),
    ("reference", "zeugnis"),
    ("job reference", "arbeitszeugnis"),
    ("certificate", "bescheinigung"),
    ("certificate", "zeugnis"),
    ("certificate", "urkunde"),
    ("meeting", "besprechung"),
    ("meeting", "sitzung"),
    ("minutes", "protokoll"),
    ("report", "bericht"),
    ("holiday", "urlaub"),
    ("vacation", "urlaub"),
    ("leave request", "urlaubsantrag"),
    ("overtime", "überstunden"),
    ("working hours", "arbeitszeit"),
    ("timesheet", "stundenzettel"),
    ("colleague", "kollege"),
    ("manager", "vorgesetzter"),
    ("unemployment", "arbeitslosigkeit"),
    ("unemployment benefit", "arbeitslosengeld"),
    ("job centre", "jobcenter"),
    ("employment agency", "arbeitsagentur"),
    // study and school
    ("university", "universität"),
    ("university", "uni"),
    ("exam", "prüfung"),
    ("exams", "prüfungen"),
    ("exam", "klausur"),
    ("lecture", "vorlesung"),
    ("course", "kurs"),
    ("transcript", "notenübersicht"),
    ("thesis", "abschlussarbeit"),
    ("thesis", "masterarbeit"),
    ("thesis", "bachelorarbeit"),
    ("enrolment", "immatrikulation"),
    ("enrollment", "immatrikulation"),
    ("enrolment certificate", "immatrikulationsbescheinigung"),
    ("semester fee", "semesterbeitrag"),
    ("student", "studentin"),
    ("studies", "studium"),
    ("school", "schule"),
    ("teacher", "lehrer"),
    ("homework", "hausaufgaben"),
    ("report card", "zeugnis"),
    ("timetable", "stundenplan"),
    ("schedule", "zeitplan"),
    ("scholarship", "stipendium"),
    ("library", "bibliothek"),
    ("language course", "sprachkurs"),
    ("kindergarten", "kita"),
    ("daycare", "kita"),
    // authorities and documents
    ("passport", "reisepass"),
    ("identity card", "personalausweis"),
    ("id card", "personalausweis"),
    ("residence permit", "aufenthaltstitel"),
    ("residence permit", "aufenthaltserlaubnis"),
    ("visa", "visum"),
    ("birth certificate", "geburtsurkunde"),
    ("marriage certificate", "heiratsurkunde"),
    ("driving licence", "führerschein"),
    ("driver's license", "führerschein"),
    ("form", "formular"),
    ("application form", "antrag"),
    ("request", "antrag"),
    ("decision", "bescheid"),
    ("notice", "bescheid"),
    ("authority", "behörde"),
    ("office", "amt"),
    ("town hall", "rathaus"),
    ("citizens office", "bürgeramt"),
    ("court", "gericht"),
    ("lawyer", "anwalt"),
    ("lawyer", "rechtsanwalt"),
    ("parking ticket", "strafzettel"),
    ("deadline", "frist"),
    ("power of attorney", "vollmacht"),
    ("signature", "unterschrift"),
    ("child benefit", "kindergeld"),
    ("parental allowance", "elterngeld"),
    ("housing benefit", "wohngeld"),
    // travel and car
    ("travel", "reise"),
    ("trip", "reise"),
    ("journey", "reise"),
    ("flight", "flug"),
    ("ticket", "fahrkarte"),
    ("train", "zug"),
    ("train ticket", "bahnticket"),
    ("booking", "buchung"),
    ("booking confirmation", "buchungsbestätigung"),
    ("reservation", "reservierung"),
    ("holiday flat", "ferienwohnung"),
    ("luggage", "gepäck"),
    ("car", "auto"),
    ("car", "fahrzeug"),
    ("vehicle registration", "fahrzeugschein"),
    ("inspection", "tüv"),
    ("garage", "werkstatt"),
    ("petrol", "benzin"),
    ("fuel", "tanken"),
    ("bicycle", "fahrrad"),
    ("bike", "fahrrad"),
    // family and household
    ("child", "kinder"),
    ("children", "kinder"),
    ("birthday", "geburtstag"),
    ("wedding", "hochzeit"),
    ("invitation", "einladung"),
    ("recipe", "rezept"),
    ("recipes", "rezepte"),
    ("shopping list", "einkaufsliste"),
    ("groceries", "lebensmittel"),
    ("instructions", "anleitung"),
    ("manual", "bedienungsanleitung"),
    ("manual", "handbuch"),
    ("warranty", "garantie"),
    ("guarantee", "garantie"),
    ("pet", "haustier"),
    ("dog", "hund"),
    ("cat", "katze"),
    ("vet", "tierarzt"),
];

#[cfg(test)]
mod tests {
    use super::of;

    fn others(question: &str, typed: &str) -> Vec<String> {
        let words: Vec<String> = question.split(' ').map(str::to_owned).collect();
        of(&words)
            .into_iter()
            .filter(|(t, _)| t == typed)
            .map(|(_, forms)| forms[0].clone())
            .collect()
    }

    #[test]
    fn everyday_words_reach_the_other_language_both_ways() {
        assert!(others("electricity bill", "bill").contains(&"rechnung".to_owned()));
        assert!(others("electricity bill", "electricity").contains(&"stromrechnung".to_owned()));
        assert!(others("electricity bill", "bill").contains(&"stromrechnung".to_owned()));
        assert!(others("kündigung", "kündigung").contains(&"cancellation".to_owned()));
        assert!(others("mietvertrag", "mietvertrag").contains(&"tenancy".to_owned()));
        // A phrase word by word only where no single word says it.
        assert!(others("stromrechnung", "stromrechnung").contains(&"electricity".to_owned()));
        assert!(!others("zeugnis", "zeugnis").contains(&"card".to_owned()));
        // Other endings of the typed word reach the table: "bills", "rechnungen".
        assert!(others("bills", "bills").contains(&"rechnung".to_owned()));
        assert!(others("rechnungen", "rechnungen").contains(&"bill".to_owned()));
        // A compound the table lacks, by its parts.
        let parts = others("reiseversicherung", "reiseversicherung");
        assert!(parts.contains(&"insurance".to_owned()) && parts.contains(&"travel".to_owned()));
        // Words meaning something else in the other language stay as typed.
        for word in [
            "gift", "rat", "kind", "chef", "brief", "handy", "mist", "art", "fast",
        ] {
            assert!(others(word, word).is_empty(), "{word}");
        }
    }
}
