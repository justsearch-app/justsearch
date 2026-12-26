//! A Space an assistant made in an earlier conversation, as the draft it would have been: what
//! differs is then said like in the conversation that made it.
use super::draft::{Draft, Key, Line};
use super::show::{Card, Periods, day_of, in_day_order, period, periods};
use super::{Day, Item, code};
use crate::{SearchError, SearchIndex};
use jsr_engine::{MailSeen, MailsAsked, plant};
use jsr_settings::spaces::{Kept, Sorted, Space};
use std::collections::{BTreeMap, BTreeSet};

impl Draft {
    /// Of a file the index no longer has, the card stays as it was: its folder can be on a drive
    /// that is away. It is told to no one, for it can also have been left out of Search.
    pub fn of(index: &SearchIndex, space: &Space) -> Result<Self, SearchError> {
        let own = |kept: &Kept| code(&kept.folder.0, &kept.path.0);
        let codes: BTreeSet<String> = space.files.iter().map(own).collect();
        let there = there(index, &codes)?;
        let headings: BTreeMap<u64, &String> = space
            .groups
            .iter()
            .flat_map(|group| group.cards.iter().map(move |card| (*card, &group.name)))
            .collect();
        let mut draft = Self {
            title: space.name.clone(),
            headings: space
                .groups
                .iter()
                .map(|group| group.name.clone())
                .collect(),
            ..Self::default()
        };
        let numbers = numbers(index, space, &there)?;
        let mut had: BTreeSet<Key> = BTreeSet::new();
        for kept in &space.files {
            let heading = headings.get(&kept.id).map(|name| (*name).clone());
            let file = own(kept);
            let mail = match &kept.mail {
                None => None,
                Some(_) => match numbers.get(&kept.id) {
                    Some(number) => Some(*number),
                    None => {
                        draft.left.push((heading, kept.clone()));
                        continue;
                    }
                },
            };
            // A passage is the person's. Of a file that is there twice, and of mails that say the
            // same and are fewer by now, the last has no code of its own.
            let twice = !had.insert((file.clone(), mail)) && !plant("show-second-of-two-lost");
            if !there.contains_key(&file) || kept.passage.is_some() || twice {
                draft.left.push((heading, kept.clone()));
                continue;
            }
            let said = kept.said.clone().unwrap_or_default();
            let day = day_of(kept);
            draft.saved.insert((file.clone(), mail), kept.clone());
            draft.lines.push(Line {
                file,
                mail,
                day,
                dayless: day.is_none(),
                note: said.note,
                heading,
                saved: true,
                ..Line::default()
            });
        }
        if !plant("show-times-as-headings") {
            draft.timed(space.made.as_ref().and_then(|made| made.sorted));
        }
        if plant("show-forgets-what-is-away") {
            draft.left.clear();
        }
        Ok(draft)
    }

    /// The mailboxes whose mails it names by their numbers, each with its contents: these numbers
    /// hold only for them.
    pub fn mailboxes(&self, index: &SearchIndex) -> Result<BTreeMap<String, String>, SearchError> {
        let mails = self.lines.iter().filter(|line| line.mail.is_some());
        let codes = mails.map(|line| line.file.clone());
        let out = self.without.iter().filter(|(_, mail)| mail.is_some());
        let codes: BTreeSet<String> = codes.chain(out.map(|(file, _)| file.clone())).collect();
        if codes.is_empty() {
            return Ok(BTreeMap::new());
        }
        there(index, &codes)
    }

    /// Headings that only say the time of their cards are none of the assistant's own: they are
    /// worked out anew.
    fn timed(&mut self, sorted: Option<Sorted>) {
        let there = self.lines.iter().map(|line| (line.day, &line.heading));
        let left = self
            .left
            .iter()
            .map(|(heading, kept)| (day_of(kept), heading));
        let mut all: Vec<(Option<Day>, &Option<String>)> = there.chain(left).collect();
        all.sort_by_key(|(day, _)| in_day_order(*day));
        let card = |day: Option<Day>| Card {
            item: Item::default(),
            day,
            note: String::new(),
            page: None,
            line: None,
            away: None,
            saved: None,
        };
        let none = String::new();
        let same = |by: &Periods| {
            let named = periods(all.iter().map(|(day, _)| card(*day)).collect(), *by);
            let named = named
                .iter()
                .flat_map(|part| part.cards.iter().map(|_| &part.name));
            all.iter()
                .zip(named)
                .all(|((_, heading), name)| heading.as_ref().unwrap_or(&none) == name)
        };
        // Few months look the same whether months were asked for or not.
        let asked = match sorted.filter(|_| !plant("show-forgets-the-periods")) {
            None => Periods::Date,
            Some(Sorted::Month) => Periods::Month,
            Some(Sorted::Quarter) => Periods::Quarter,
            Some(Sorted::Year) => Periods::Year,
        };
        let ways = [
            asked,
            Periods::Date,
            Periods::Month,
            Periods::Quarter,
            Periods::Year,
            Periods::None,
        ];
        let bare = all.iter().any(|(_, heading)| heading.is_none());
        let Some(by) = ways.into_iter().find(same) else {
            // Its own headings. What is added under none stands like most of the others: under
            // none, or under the time.
            let under = |by: &Periods| {
                let like = |(day, heading): &&(Option<Day>, &Option<String>)| {
                    heading.as_ref() == Some(&period(*day, *by))
                };
                all.iter().filter(like).count()
            };
            let most = [Periods::Year, Periods::Quarter, Periods::Month];
            let most = most.into_iter().max_by_key(under);
            self.rest = match bare {
                true => Some(Periods::None),
                false => most.filter(|by| under(by) > 0),
            };
            return;
        };
        (self.by, self.timed) = (Some(by), true);
    }
}

/// Those of these codes that stand for one file that can be found, with its contents as hex.
fn there(
    index: &SearchIndex,
    codes: &BTreeSet<String>,
) -> Result<BTreeMap<String, String>, SearchError> {
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    index.index().visit_places(|folder, path, place| {
        let code = code(&folder.path, &path);
        if let Some(served) = place.served.filter(|_| codes.contains(&code)) {
            let print = jsr_engine::hex(&served.fingerprint);
            found.entry(code).or_default().push(print);
        }
    })?;
    let one = found.into_iter().filter(|(_, places)| places.len() == 1);
    Ok(one
        .map(|(code, mut print)| (code, print.remove(0)))
        .collect())
}

/// Where the mails of these cards stand in their mailboxes now, by the numbers of the cards. Of
/// mails that say the same each card has one of its own, in their order.
fn numbers(
    index: &SearchIndex,
    space: &Space,
    there: &BTreeMap<String, String>,
) -> Result<BTreeMap<u64, u64>, SearchError> {
    let mut found = BTreeMap::new();
    let mut boxes: BTreeMap<String, Vec<(u64, &Kept)>> = BTreeMap::new();
    for kept in &space.files {
        let Some(mail) = &kept.mail else { continue };
        let file = code(&kept.folder.0, &kept.path.0);
        if let Some(number) = numbered(index, kept, there.get(&file))? {
            found.insert(kept.id, number);
            boxes.entry(file).or_default().push((mail.number, kept));
        }
    }
    for mut cards in boxes.into_values() {
        let each: BTreeSet<&u64> = cards.iter().map(|(_, kept)| &found[&kept.id]).collect();
        let Some((_, any)) = cards.first().filter(|_| each.len() < cards.len()) else {
            continue;
        };
        if plant("show-second-of-two-has-no-code") {
            continue;
        }
        let folder = index.index().recorded_folder(&any.folder.0);
        let list = folder.map(|folder| index.index().mails(folder, &any.path.0, MailsAsked::Every));
        let Some((_, Some(list))) = list.transpose()?.flatten() else {
            continue;
        };
        let mut alike: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
        for mail in &list.mails {
            alike.entry(&mail.print).or_default().push(mail.number);
        }
        cards.sort_by_key(|(number, kept)| (*number, kept.id));
        for numbers in alike.into_values().filter(|numbers| numbers.len() > 1) {
            let of = |(_, kept): &&(u64, &Kept)| numbers.contains(&found[&kept.id]);
            let ids: Vec<u64> = cards.iter().filter(of).map(|(_, kept)| kept.id).collect();
            let some: BTreeSet<u64> = ids.iter().map(|id| found[id]).collect();
            if some.len() < ids.len() {
                // Those it has already, and as many of the others as there are cards.
                let mut own: Vec<u64> = some.into_iter().collect();
                let rest = numbers.iter().filter(|number| !own.contains(number));
                let rest: Vec<u64> = rest.copied().take(ids.len() - own.len()).collect();
                own.extend(rest);
                own.sort_unstable();
                found.extend(ids.into_iter().zip(own));
            }
        }
    }
    Ok(found)
}

/// Where the mail of this card stands in its mailbox now.
fn numbered(
    index: &SearchIndex,
    kept: &Kept,
    print: Option<&String>,
) -> Result<Option<u64>, SearchError> {
    let (Some(mail), Some(folder)) = (&kept.mail, index.index().recorded_folder(&kept.folder.0))
    else {
        return Ok(None);
    };
    let seen = MailSeen {
        number: mail.number,
        subject: &mail.subject,
        from: &mail.from,
        date: mail.date.as_deref(),
        print: &mail.print,
        reader: &mail.reader,
        same_file: print.is_some() && kept.fingerprint.as_ref() == print,
    };
    if plant("show-mail-by-old-number") {
        return Ok(Some(mail.number));
    }
    let found = index
        .index()
        .mails(folder, &kept.path.0, MailsAsked::Again(seen))?;
    let list = found.and_then(|(_, list)| list);
    Ok(list.and_then(|list| list.mails.first().map(|mail| mail.number)))
}
