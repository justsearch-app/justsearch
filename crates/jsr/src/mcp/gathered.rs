//! What `gather` answers: one row for each file. Short, because an assistant reads all of it and
//! writes much of it again.
use super::output::{BEGIN, END, FILE_NOTE, limit, mails_note, marked, name, safe_line};
use jsr_api::gather::{Gathered, Item, OwnDay, Part, Shown, written};
use jsr_engine::{MailsFrom, plant};
use jsr_settings::spaces::{Added, Joined};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

fn day(own: &OwnDay) -> String {
    let Some(day) = own.day else {
        return "no day".into();
    };
    let mut out = written(day);
    if !own.sure {
        out.push('?');
        for other in &own.others {
            let _ = write!(out, " or {}", written(*other));
        }
    }
    out
}

fn path(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => safe_line(text),
        Err(_) => name("path", bytes),
    }
}

/// A file named outside the marked rows: quoted, so its name can't pass for a sentence of ours.
fn named_file(bytes: &[u8]) -> String {
    if plant("gather-names-unquoted") {
        return path(bytes);
    }
    name("path", bytes)
}

/// `held`: the ties it holds. `tied`: it is listed for them and holds none of the names.
/// `named`: names were asked for, not only days.
fn row(item: &Item, roots: &[&[u8]], held: &str, tied: bool, named: bool) -> String {
    let mut out = format!("{} | {} | ", item.code, day(&item.day));
    if roots.len() > 1
        && let Some(n) = roots.iter().position(|root| *root == item.folder)
    {
        let _ = write!(out, "[{}] ", n + 1);
    }
    out.push_str(&path(&item.path));
    for (what, text) in [("", item.head.as_str()), ("“", item.line.as_str())] {
        // The line that names it is often the title itself.
        if !text.is_empty() && (what.is_empty() || !item.head.contains(text)) {
            let _ = write!(out, " | {}", safe_line(text));
        }
    }
    // Only its place says so: a file can lie in the wrong folder. A number of theirs in it
    // settles that; without one its first words may.
    let placed = named && item.line.is_empty() && !plant("gather-misfiled-unsaid");
    out.push_str(&match (tied, placed) {
        (false, true) if held.is_empty() => " | names them only in its path".to_owned(),
        (false, true) => format!(" | names them only in its path, holds {held}"),
        (true, true) => format!(" | holds {held} only in its path"),
        (true, false) => format!(" | holds {held}"),
        (false, false) => String::new(),
    });
    if placed && !item.opens.is_empty() && (tied || held.is_empty()) {
        let _ = write!(out, ", begins: {}", safe_line(&item.opens));
    }
    match item.copies.len() {
        0 => {}
        n => {
            let _ = write!(out, " | same as {}", path(&item.copies[0].1));
            if n > 1 {
                let _ = write!(out, " and {} more", n - 1);
            }
        }
    }
    out.push('\n');
    out
}

/// So many files without words are named.
const WORDLESS: usize = 12;
/// So many codes of files without a day are told.
const UNDATED: usize = 200;

pub(super) fn list(found: &Gathered) -> String {
    let quoted = |names: &mut dyn Iterator<Item = &String>| {
        names
            .map(|name| format!("“{}”", safe_line(name)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let roots: BTreeSet<&[u8]> = found
        .items
        .iter()
        .chain(&found.more)
        .map(|item| item.folder.as_slice())
        .collect();
    let roots: Vec<&[u8]> = roots.into_iter().collect();
    let mut head = String::new();
    if !found.items.is_empty() || !found.more.is_empty() {
        marked(&mut head, FILE_NOTE);
    }
    let copies: usize = found.items.iter().map(|item| item.copies.len()).sum();
    let common = |name: &&String| found.wide.iter().any(|wide| wide.name == **name);
    let names = quoted(&mut found.names.iter().filter(|name| !common(name)));
    let named = !found.names.is_empty();
    let elsewhere: usize = found.elsewhere.values().sum();
    let _ = match found.items.len() {
        _ if named && names.is_empty() => write!(head, "Each of these names is a common word here"),
        0 if !named => write!(head, "No file or mail is here for this"),
        1 if !named => write!(head, "1 file or mail is here for this"),
        n if !named => write!(head, "{n} files and mails are here for this"),
        0 if elsewhere + found.undated.len() > 0 => write!(head, "No file or mail holds {names}"),
        0 => write!(head, "No file or mail holds {names} as written"),
        1 => write!(head, "1 file or mail holds {names}"),
        n => write!(head, "{n} files and mails hold {names}"),
    };
    let _ = match copies {
        0 => Ok(()),
        1 => write!(head, ", 1 exact copy beside them"),
        n => write!(head, ", {n} exact copies beside them"),
    };
    let years = |of: &BTreeMap<u16, usize>| {
        let years = of.iter().map(|(year, n)| format!("{year} ({n})"));
        years.collect::<Vec<_>>().join(", ")
    };
    if named && elsewhere > 0 {
        let _ = write!(
            head,
            " in the days asked for, and {elsewhere} on other days: {}",
            years(&found.elsewhere)
        );
    }
    let other = found.items.is_empty() && elsewhere > 0;
    head.push_str(if !named || names.is_empty() || other {
        ".\n"
    } else if found.items.is_empty() && !found.undated.is_empty() {
        " in the days asked for.\n"
    } else if found.items.is_empty() {
        ". Another spelling, a shorter part of the name or search may find it.\n"
    } else if found.cut {
        ". There are more than are listed: ask for a folder with in, or for a rarer name.\n"
    } else {
        ". This is every one that can be searched, so no further search for these names is needed.\n"
    });
    let waiting = found.waiting.len();
    if waiting > 0 {
        let _ = match waiting {
            1 => write!(head, "1 file here waits"),
            n => write!(head, "{n} files here wait"),
        };
        head.push_str(" to be read, so what belongs here may be missing. Tell the person that this is not complete yet, and gather again once they are read.\n");
        let listed: BTreeSet<&str> = found
            .items
            .iter()
            .chain(&found.more)
            .map(|item| item.code.as_str())
            .collect();
        for (code, at) in found.waiting.iter().filter(|_| waiting <= WORDLESS) {
            if !listed.contains(code.as_str()) {
                let _ = writeln!(head, "{code} {}", named_file(at));
            }
        }
    }
    if found.unread > 0 {
        let _ = match found.unread {
            1 => write!(head, "1 file in the index"),
            n => write!(head, "{n} files in the index"),
        };
        head.push_str(" could not be read, or not whole, and may be missing here.\n");
    }
    let silent = !found.wordless.is_empty() && !plant("gather-wordless-unsaid");
    if silent && found.wordless.len() <= WORDLESS {
        head.push_str("Scans and photos were read for words too. These have none, so what is in them is not known:\n");
        for (code, at, _) in &found.wordless {
            let _ = writeln!(head, "{code} {}", named_file(at));
        }
    } else if silent {
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        for (.., kind) in &found.wordless {
            *kinds.entry(kind).or_default() += 1;
        }
        let kinds = kinds.iter().map(|(kind, n)| format!("{kind} ({n})"));
        let _ = writeln!(
            head,
            "Scans and photos were read for words too. {} files have none, so what is in them is not known: {}.",
            found.wordless.len(),
            kinds.collect::<Vec<_>>().join(", ")
        );
    }
    if named && found.wordless.is_empty() && found.unread + waiting == 0 {
        let _ = writeln!(
            head,
            "All {} files here {}have words and were searched, scans and photos too, so no unread one is left to look for; only a misread word can still hide something.",
            found.all - found.no_kind,
            match found.no_kind {
                0 => "",
                _ => "that can be read ",
            }
        );
    }
    let cut: BTreeMap<&[u8], &MailsFrom> = found
        .items
        .iter()
        .chain(&found.more)
        .filter_map(|item| Some((item.path.as_slice(), item.cut.as_ref()?)))
        .collect();
    for (at, mails) in cut {
        let _ = writeln!(head, "{}: {}", named_file(at), mails_note(mails));
    }
    // An assistant with a search of its own can look for these; others can say it.
    let mail = |item: &Item| item.mail.is_some() || item.kind == "mail";
    if named && found.items.iter().any(mail) && !plant("gather-recipients-unsaid") {
        head.push_str("Whom a mail went to is not indexed: one that was sent to them and says none of this in its text is missing here.\n");
    }
    for (n, root) in roots.iter().enumerate() {
        let shown = name("folder", root);
        let _ = if roots.len() > 1 {
            writeln!(head, "[{}] {shown}", n + 1)
        } else {
            writeln!(head, "{shown}")
        };
    }
    let told = |ties: &[usize]| {
        let ties = ties.iter().filter_map(|n| found.ties.get(*n));
        let ties: Vec<_> = ties.map(|tie| safe_line(&tie.text)).collect();
        ties.join(", ")
    };
    let mut room = limit().saturating_sub(head.len() + 1200);
    let mut rows = String::new();
    let mut left = 0;
    // What an earlier call listed is only called by its code.
    let new = |item: &&Item| !found.before.contains(&item.code) || plant("gather-known-again");
    let codes = |items: &[Item]| {
        let old = items.iter().filter(|item| !new(item));
        let codes: Vec<_> = old.map(|item| item.code.as_str()).collect();
        codes.join(" ")
    };
    let (known, known_more) = (codes(&found.items), codes(&found.more));
    room = room.saturating_sub(known.len() + known_more.len());
    for item in found.items.iter().filter(new) {
        let row = row(item, &roots, &told(&item.ties), false, named);
        if row.len() > room {
            left += 1;
            continue;
        }
        room -= row.len();
        rows.push_str(&row);
    }
    let mut more = String::new();
    let mut without = 0;
    for item in found.more.iter().filter(new) {
        let row = row(item, &roots, &told(&item.holds), true, true);
        if row.len() > room {
            without += 1;
            continue;
        }
        room -= row.len();
        more.push_str(&row);
    }
    let mut out = head;
    if !rows.is_empty() {
        marked(&mut out, BEGIN);
        out.push_str(&rows);
        marked(&mut out, END);
    }
    if !rows.is_empty() {
        out.push_str("A day without ? stands in the file itself, so these rows need no reading. Read only what you would judge against its row, or a ? that matters.\n");
    }
    for wide in &found.wide {
        let _ = writeln!(
            out,
            "“{0}” alone is in {1} more files. So common a word seldom means one client, so they are not listed. If it does here, gather “{0}” by itself. They lie in:",
            safe_line(&wide.name),
            wide.files
        );
        marked(&mut out, BEGIN);
        for (folder, n) in &wide.folders {
            let folder = match folder.as_str() {
                "" => "(no folder)".to_owned(),
                folder => safe_line(folder),
            };
            let _ = writeln!(out, "{folder} ({n})");
        }
        let told: usize = wide.folders.iter().map(|(_, n)| n).sum();
        if told < wide.files {
            let _ = writeln!(out, "elsewhere ({})", wide.files - told);
        }
        marked(&mut out, END);
    }
    if !found.undated.is_empty() && !named && !plant("gather-dayless-unsaid") {
        let _ = writeln!(
            out,
            "Files that say no day anywhere: {}. Search can filter by when a file was changed.",
            found.undated.len()
        );
    } else if !found.undated.is_empty() {
        let told = found.undated.iter().take(UNDATED);
        let codes: Vec<_> = told.map(String::as_str).collect();
        let _ = write!(
            out,
            "These hold a name too, their day is not known: {}",
            codes.join(" ")
        );
        let rest = found.undated.len() - codes.len();
        if rest > 0 && !plant("gather-undated-cut-unsaid") {
            let _ = write!(
                out,
                " and {rest} more, which come last in the list without day_from and day_to"
            );
        }
        out.push('\n');
    }
    if !known.is_empty() {
        let _ = writeln!(out, "Listed for the known names before: {known}");
    }
    if left > 0 {
        let _ = writeln!(
            out,
            "{left} more rows do not fit here. Ask again for fewer: some days with day_from and day_to, one folder with in, or kinds. All of them by year: {}.",
            years(&found.years)
        );
    }
    if !found.ties.is_empty() {
        out.push_str("Ties, with how many of the files above and how many others hold them, and a line that holds one beside the name:\n");
        marked(&mut out, BEGIN);
        for tie in &found.ties {
            let _ = write!(
                out,
                "{} ({} and {})",
                safe_line(&tie.text),
                tie.here,
                tie.more
            );
            if !tie.proof.is_empty() {
                let _ = write!(out, " | {}", safe_line(&tie.proof));
            }
            out.push('\n');
        }
        marked(&mut out, END);
        if !more.is_empty() || without == 0 {
            out.push_str("All files that hold a tie and none of the names, so gathering for these ties again brings nothing new. Where a line above shows that a tie is theirs, such as the number or name of their project, its files belong with the rest though they don't name them. Leave out those that are plainly about someone else:\n");
            marked(&mut out, BEGIN);
            out.push_str(&more);
            marked(&mut out, END);
        }
        if !known_more.is_empty() {
            let _ = writeln!(out, "Listed for the known names before: {known_more}");
        }
        if without > 0 {
            let _ = writeln!(
                out,
                "{without} files that hold a tie and none of the names do not fit here. Ask for a tie by name."
            );
        }
    }
    out
}

/// What was added to a Space of the person's.
pub(super) fn joined(joined: &Joined, shown: &Shown) -> String {
    let name = match joined.name.as_str() {
        "" => super::arranged::UNNAMED.to_owned(),
        name => safe_line(name),
    };
    let files = |n: usize| match n {
        1 => "1 file".to_owned(),
        n => format!("{n} files"),
    };
    let there = match joined.there {
        0 => String::new(),
        n => format!(
            " {} {} there already and stay{} as {}.",
            files(n),
            if n == 1 { "was" } else { "were" },
            if n == 1 { "s" } else { "" },
            if n == 1 { "it is" } else { "they are" }
        ),
    };
    if joined.new == 0 {
        return format!("Nothing was added to “{name}”.{there}\n");
    }
    let headings: Vec<String> = (joined.headings.iter())
        .map(|heading| format!("“{}”", safe_line(heading)))
        .collect();
    let mut out = format!(
        "Added {} to “{name}”, the person's own Space, under {}, below what is there.{there} Nothing else in it was changed; an assistant can only add to it. JustSearch tells the person, who can take it back in one step.\n",
        files(joined.new),
        headings.join(", ")
    );
    if !shown.odd.is_empty() {
        let odd = shown.odd.iter().take(SLIPS);
        let odd = odd.map(|(day, file)| format!("“{}” ({file})", safe_line(day)));
        let _ = writeln!(
            out,
            "No day as YYYY-MM-DD or YYYY-MM, so the file's own stands: {}{}.",
            odd.collect::<Vec<_>>().join(", "),
            further(shown.odd.len())
        );
    }
    if !shown.given.is_empty() {
        let given: Vec<&str> = shown.given.iter().take(SLIPS).map(String::as_str).collect();
        let _ = writeln!(
            out,
            "No day was found in {}{}, so the one shown is yours. Tell the person so.",
            given.join(", "),
            further(shown.given.len())
        );
    }
    out
}

/// The Space of this title the person changed: it is theirs, and what assistants do goes into
/// another one beside it.
pub(super) struct Theirs {
    /// None where the person gave it another one since and nobody here has said that.
    pub(super) title: Option<String>,
    pub(super) drew: bool,
    pub(super) linked: bool,
    /// It has one beside it already, which is what is listed or changed here.
    pub(super) beside: bool,
}

impl Theirs {
    fn listed(&self) -> String {
        if plant("show-theirs-listed-unsaid") {
            return String::new();
        }
        if self.beside {
            return self.other("listed");
        }
        let drew = match self.drew {
            true => ", without what they drew or wrote on it",
            false => "",
        };
        format!(
            "The person changed this Space, so it is theirs. Files you give with change true are added to it under a heading of their own; nothing in it is changed or taken out. Correcting it or taking something out makes a second one beside it{drew}. Tell the person so before they expect it in theirs.\n"
        )
    }

    /// `done`: what was done with the one beside theirs.
    fn other(&self, done: &str) -> String {
        let whose = match &self.title {
            Some(title) => format!("“{}” itself is the person's", safe_line(title)),
            None => "The one it goes on from is the person's".to_owned(),
        };
        let drew = match self.drew {
            true => " What they drew or wrote is only in theirs.",
            false => "",
        };
        format!(
            "{whose}: they changed it, so assistants can only add files to it, by its own title. The one {done} here goes on from it, as a Space of its own.{drew} Tell the person which of the two you mean.\n"
        )
    }

    fn made(&self) -> String {
        let mut only = Vec::new();
        if self.drew {
            only.push("what they drew or wrote on it");
        }
        if self.linked {
            only.push("their links");
        }
        let (only, what) = match only.is_empty() {
            true => (String::new(), ""),
            false => {
                let only = format!(" Only theirs has {}.", only.join(" and "));
                (only, " and what only theirs has")
            }
        };
        let mut out = match &self.title {
            Some(title) => format!(
                "It stands beside “{}”, which is the person's and stays as it is.",
                safe_line(title)
            ),
            None => "It stands beside one that is the person's and stays as it is.".to_owned(),
        };
        if !plant("show-left-behind-unsaid") {
            let _ = write!(
                out,
                "{only} The new one is laid out anew. Tell the person that this is a Space of its own{what}."
            );
        }
        out.push('\n');
        out
    }
}

/// Cards a correction brought and took out.
pub(super) struct Differs {
    pub(super) added: usize,
    pub(super) out: usize,
    /// Of the others, those that say another day or note now.
    pub(super) corrected: usize,
}

/// What the person has in front of them now.
pub(super) fn shown(
    shown: &Shown,
    added: &Added,
    differs: Option<Differs>,
    theirs: Option<&Theirs>,
) -> String {
    let count = shown.cards().count() + shown.away();
    let mut out = format!(
        "The Space “{}” in JustSearch now holds {}",
        safe_line(&added.name),
        cards(count)
    );
    let whole = differs.is_none();
    let _ = match differs {
        Some(differs) => {
            let Differs {
                added,
                out: gone,
                corrected,
            } = differs;
            let files = match (added, gone) {
                (0, 0) => "the same files as before".to_owned(),
                _ => format!("{added} added, {gone} taken out"),
            };
            let said = match corrected {
                0 => String::new(),
                n => format!(", {n} with another day or note"),
            };
            write!(out, " ({files}{said})")
        }
        None if added.again => write!(out, " (made anew)"),
        None => write!(out, " in this order"),
    };
    let named = |part: &&Part| !part.name.is_empty() && part.cards().next().is_some();
    let parts = shown.parts.iter().filter(named);
    let parts: Vec<_> = parts
        .map(|part| format!("{} ({})", safe_line(&part.name), part.cards().count()))
        .collect();
    if !parts.is_empty() {
        let _ = write!(out, ": {}", parts.join(", "));
    }
    out.push_str(".\n");
    match theirs {
        Some(theirs) if !added.again => out.push_str(&theirs.made()),
        Some(theirs) if !plant("show-theirs-changed-unsaid") => {
            out.push_str(&theirs.other("changed"));
        }
        // One the person made themself has this title.
        None if added.name != shown.title && !added.again => {
            let _ = writeln!(
                out,
                "It stands beside “{}”, which is the person's and stays as it is.",
                safe_line(&shown.title)
            );
        }
        _ => {}
    }
    out.push_str(&away(shown));
    out.push_str("No file was moved or changed. Tell the person the Space's name. To correct it, call show with the same title, change true and only what differs.\n");
    if !shown.odd.is_empty() && !plant("show-odd-days-unsaid") {
        let odd = shown.odd.iter().take(SLIPS);
        let odd = odd.map(|(day, file)| format!("“{}” ({file})", safe_line(day)));
        let _ = writeln!(
            out,
            "No day as YYYY-MM-DD or YYYY-MM, so the file's own stands: {}{}.",
            odd.collect::<Vec<_>>().join(", "),
            further(shown.odd.len())
        );
    }
    if !shown.given.is_empty() && whole && !plant("show-made-up-days-unsaid") {
        let given: Vec<&str> = shown.given.iter().take(SLIPS).map(String::as_str).collect();
        let _ = writeln!(
            out,
            "No day was found in {}{}, so the one shown is yours. Unless the person or the file itself told you, take it back: change true, files [\"{} | no day\"].",
            given.join(", "),
            further(shown.given.len()),
            given[0]
        );
    }
    if shown.reordered && whole && !plant("show-other-order-unsaid") {
        out.push_str("Under a heading the cards stand by their days, not in your order. What the person is to see first needs a heading of its own.\n");
    }
    if !shown.long.is_empty() && !plant("show-long-notes-unsaid") {
        let long: Vec<&str> = shown.long.iter().take(SLIPS).map(String::as_str).collect();
        let _ = writeln!(
            out,
            "A note holds {} characters, so what these say ends early: {}{}. Say it shorter if the person needs the rest.",
            jsr_settings::spaces::NOTE,
            long.join(", "),
            further(shown.long.len())
        );
    }
    out
}

/// A Space that is there already is not made a second time.
pub(super) fn there_is(spaces: &[(String, usize)]) -> String {
    let each = |(name, n): &(String, usize)| {
        format!(
            "JustSearch already has the Space “{}” with {}. If the person means it, whatever they call it, call show with this title and change true: alone it lists what it holds, with files, names, without or by it is corrected.\n",
            safe_line(name),
            cards(*n)
        )
    };
    spaces.iter().map(each).collect()
}

pub(super) fn cards(n: usize) -> String {
    match n {
        1 => "1 card".to_owned(),
        n => format!("{n} cards"),
    }
}

/// Which files those are is not said: they can have been left out of Search since.
fn away(shown: &Shown) -> String {
    match shown.away() {
        0 => String::new(),
        n => format!(
            "Kept as before, for the index does not have their files now or can't tell them from others: {}.\n",
            cards(n)
        ),
    }
}

/// What a Space holds, for an assistant that is to change it.
pub(super) fn held(shown: &Shown, theirs: Option<&Theirs>) -> String {
    /// Beyond this a row is only code and day, so that no assistant's program cuts the list.
    const WHOLE: usize = 30_000;
    let mut out = String::new();
    marked(&mut out, FILE_NOTE);
    let count = shown.cards().count() + shown.away();
    let _ = writeln!(
        out,
        "The Space “{}” holds {}. Nothing was changed. Each: code | day | path | note",
        safe_line(&shown.title),
        cards(count)
    );
    marked(&mut out, BEGIN);
    for part in &shown.parts {
        if !part.name.is_empty() && part.cards().next().is_some() {
            let _ = writeln!(out, "# {}", safe_line(&part.name));
        }
        for card in part.cards() {
            let day = card.day.map_or_else(|| "no day".into(), written);
            let _ = write!(out, "{} | {day}", card.item.code);
            if out.len() > WHOLE && !plant("show-list-too-long") {
                out.push('\n');
                continue;
            }
            let _ = write!(out, " | {}", path(&card.item.path));
            if !card.note.is_empty() {
                let _ = write!(out, " | {}", safe_line(&card.note));
            }
            out.push('\n');
        }
    }
    marked(&mut out, END);
    out.push_str(&away(shown));
    if let Some(theirs) = theirs {
        out.push_str(&theirs.listed());
    }
    out
}

/// A Space the person took the last card out of.
pub(super) fn emptied(title: &str, theirs: Option<&Theirs>) -> String {
    let mut out = format!(
        "The Space “{}” holds no cards. Nothing was changed.\n",
        safe_line(title)
    );
    if let Some(theirs) = theirs {
        out.push_str(&theirs.listed());
    }
    out
}

/// So many lines with something wrong are told at once.
const SLIPS: usize = 12;

fn further(n: usize) -> String {
    match n.saturating_sub(SLIPS) {
        0 => String::new(),
        n => format!(" and {n} more"),
    }
}

/// Why nothing was added to a Space of the person's.
pub(super) fn slips_to_the_persons(bad: &[String]) -> String {
    slips(bad, false, true)
        + ". Nothing was added: that Space is the person's. Call show again with the same title, change true and all the files, these corrected or left out"
}

/// Why nothing was shown. `kept`: the other lines need not be written again. `change`: the Space
/// stands as it did.
pub(super) fn slips(bad: &[String], kept: bool, change: bool) -> String {
    let told = bad.iter().take(SLIPS).map(String::as_str);
    let mut out = told.collect::<Vec<_>>().join("; ") + &further(bad.len());
    if kept && !plant("show-slip-forgets-the-rest") {
        out.push_str(if change {
            ". Nothing was changed yet"
        } else {
            ". Nothing is shown yet"
        });
        out.push_str(". All the rest is kept: call show with the same title, change true and only these, corrected, or none of them to go without");
    }
    out
}
