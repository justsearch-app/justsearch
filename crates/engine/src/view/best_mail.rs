//! A mailbox is ranked by its best mail: the index's own BM25 over that mail as if it were a
//! file of its own, so that words standing together in one mail beat words scattered over
//! many, also against other files (engine README). Only mailboxes (`.mbox` or read as one)
//! with a message map; quoted questions keep the whole file's score. Under a filter by days, or by
//! mails chosen one by one, only those mails are there at all.
use super::{Index, MailDays, Result, model, run};
use crate::Place;
use jsr_wordindex::{Query, Totals, View};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Where each mail's words stand, kept per served record while the index is open: reading a
/// mailbox's record again for every question would cost more than the search.
#[derive(Default)]
pub(super) struct Cache(RefCell<HashMap<Vec<u8>, Option<Rc<Stretches>>>>);

pub(super) struct Mail {
    pub positions: std::ops::Range<u32>,
    pub words: u64,
    /// `YYYY-MM-DD`, when the mail says.
    pub date: Option<String>,
}
pub(super) struct Stretches {
    pub mails: Vec<Mail>,
}

impl Cache {
    pub(super) fn get(
        &self,
        reader: &jsr_store::Reader,
        record: &[u8],
    ) -> Result<Option<Rc<Stretches>>> {
        if let Some(known) = self.0.borrow().get(record) {
            return Ok(known.clone());
        }
        let answer = run::stored_answer(reader, record)?;
        let found = match answer.string(crate::messages::PART)? {
            Some(map) => crate::messages::parse(map, answer.text()?).map(|messages| {
                Rc::new(Stretches {
                    mails: messages
                        .into_iter()
                        .map(|m| Mail {
                            positions: m.positions,
                            words: m.words,
                            date: m.date.map(str::to_owned),
                        })
                        .collect(),
                })
            }),
            None => None,
        };
        let mut cache = self.0.borrow_mut();
        // A few mailboxes; start again rather than grow without bound.
        if cache.len() >= 64 {
            cache.clear();
        }
        cache.insert(record.to_vec(), found.clone());
        Ok(found)
    }
}

pub(super) struct BestMail<'q> {
    words: &'q [String],
    /// Asked times with the bits of the words naming them: a mail of such a day holds them.
    times: Vec<(u32, crate::citations::AskedTime)>,
    /// Per query word and field (name, body), as `jsr_wordindex::search` computes it.
    idf: Vec<[f64; 2]>,
    avg: [f64; 2],
    /// The quoted words, by their place in `words`.
    phrases: Vec<Vec<usize>>,
    /// Whether a mailbox takes the score of its best mail.
    ranks: bool,
    days: Option<MailDays>,
    found: RefCell<HashMap<Vec<u8>, Option<Found>>>,
}

/// What a mailbox has for the question.
#[derive(Clone, Copy)]
pub(super) struct Found {
    /// None where it keeps the score of the whole file.
    pub score: Option<f64>,
    /// Under a filter by days: the asked words its mails of those days hold. None without one.
    pub held: Option<u32>,
    /// Neither its name nor a mail of those days answers the question.
    pub gone: bool,
}

fn part(idf: f64, tf: u64, dl: u64, avg: f64) -> f64 {
    if tf == 0 || avg == 0.0 {
        return 0.0;
    }
    let tf = tf as f64;
    idf * tf / (tf + 1.2 * (0.25 + 0.75 * dl as f64 / avg))
}

impl<'q> BestMail<'q> {
    pub(super) fn new(
        views: &[View<'_>],
        query: &'q Query,
        times: Vec<(u32, crate::citations::AskedTime)>,
        days: Option<MailDays>,
        totals: Totals,
    ) -> Result<Option<Self>> {
        let ranks = query.phrases.is_empty() && !crate::plant("mailbox-ranked-as-one-text");
        if !ranks && days.is_none() || query.words.is_empty() || totals.documents == 0 {
            return Ok(None);
        }
        let at = |word: &String| query.words.iter().position(|one| one == word);
        let live = totals.documents as f64;
        let idf = jsr_wordindex::document_frequencies(views, &query.words)
            .map_err(super::word_error)?
            .iter()
            .map(|counts| counts.map(|n| (1.0 + (live - n as f64 + 0.5) / (n as f64 + 0.5)).ln()))
            .collect();
        Ok(Some(Self {
            words: &query.words,
            times,
            idf,
            avg: totals.field_lengths.map(|n| n as f64 / live),
            phrases: (query.phrases.iter())
                .map(|phrase| phrase.iter().filter_map(at).collect())
                .collect(),
            ranks,
            days,
            found: RefCell::default(),
        }))
    }

    /// What the place's mails have for the question, or `None` for any other place. `document` is
    /// the hit's document in `view`.
    pub(super) fn look(
        &self,
        index: &Index,
        key: &[u8],
        view: &View<'_>,
        document: u32,
    ) -> Result<Option<Found>> {
        if let Some(known) = self.found.borrow().get(key) {
            return Ok(*known);
        }
        let found = self.compute(index, key, view, document)?;
        self.found.borrow_mut().insert(key.to_vec(), found);
        Ok(found)
    }

    fn compute(
        &self,
        index: &Index,
        key: &[u8],
        view: &View<'_>,
        document: u32,
    ) -> Result<Option<Found>> {
        let path = model::path_bytes(key)?;
        // Thunderbird's folders ("Inbox") carry no ending: the kind read from their first
        // line says mailbox. Other files are not looked up, which would cost a read per hit.
        let lower = path.to_ascii_lowercase();
        let by_name = lower.ends_with(b".mbox") || lower.ends_with(b".pst");
        if !by_name && (!run::unsuffixed(&path) || crate::plant("best-mail-by-name-only")) {
            return Ok(None);
        }
        let Some(bytes) = index.reader.get(key)? else {
            return Ok(None);
        };
        let place = Place::decode(&bytes)?;
        if place.kind != "mbox" && !by_name {
            return Ok(None);
        }
        let Some(served) = place.served else {
            return Ok(None);
        };
        let Some(stretches) = index.mail_words.get(&index.reader, &served.record)? else {
            return Ok(None);
        };
        let days = self.days.as_ref();
        let days = days.and_then(|days| days.of(key));
        if !self.ranks && days.is_none() {
            return Ok(None);
        }
        // The name counts as it does for every file.
        let mut named = Vec::new();
        jsr_tokenize::for_each(
            run::name_words(&String::from_utf8_lossy(&path)),
            |word, _| {
                named.push(self.words.iter().position(|one| one == word));
            },
        );
        let mut name = 0.0;
        for i in 0..self.words.len() {
            let tf = named.iter().filter(|one| **one == Some(i)).count() as u64;
            name += part(self.idf[i][0], tf, served.lengths[0], self.avg[0]);
        }
        // Where the asked words stand, by mail; recognised attachment text after the last
        // mail counts as one more text.
        let positions =
            jsr_wordindex::positions(view, document, self.words, 1).map_err(super::word_error)?;
        let messages = &stretches.mails;
        let Some(last) = messages.last() else {
            return Ok(None);
        };
        let firsts: Vec<u32> = messages.iter().map(|m| m.positions.start).collect();
        // Of the days asked for, if any are.
        let there = |mail: usize| {
            let date = messages.get(mail).and_then(|m| m.date.as_deref());
            days.as_ref()
                .is_none_or(|days| days.holds(Some(mail), date))
        };
        let mail_at = |pos: u32| {
            let at = firsts.partition_point(|&f| f <= pos);
            let mail = if at > 0 && pos < messages[at - 1].positions.end {
                at - 1
            } else if pos >= last.positions.end {
                messages.len()
            } else {
                return None;
            };
            there(mail).then_some(mail)
        };
        let mut found: HashMap<usize, Vec<u64>> = HashMap::new();
        for (i, list) in positions.iter().enumerate() {
            for &pos in list {
                let Some(mail) = mail_at(pos) else { continue };
                found
                    .entry(mail)
                    .or_insert_with(|| vec![0; self.words.len()])[i] += 1;
            }
        }
        let held = (found.values()).fold(0, |bits, tf| {
            let words = tf.iter().enumerate().filter(|(_, n)| **n != 0);
            words.fold(bits, |bits, (i, _)| {
                bits | 1u32.checked_shl(i as u32).unwrap_or(0)
            })
        });
        // Quoted words stand side by side in one of the mails, or in the name.
        let whole = |phrase: &Vec<usize>| {
            let wanted = || phrase.iter().map(|word| Some(*word));
            named
                .windows(phrase.len().max(1))
                .any(|part| part.iter().copied().eq(wanted()))
                || phrase.first().is_some_and(|first| {
                    positions[*first].iter().any(|&pos| {
                        let mut next = (pos..).zip(phrase);
                        mail_at(pos).is_some()
                            && next.all(|(at, word)| positions[*word].binary_search(&at).is_ok())
                    })
                })
        };
        let answers = held != 0 || named.iter().any(Option::is_some);
        let gone = days.is_some()
            && !(answers && self.phrases.iter().all(whole))
            && !crate::plant("mailbox-without-such-a-mail-stays");
        let held = days.is_some().then_some(held);
        if !self.ranks || gone {
            let score = None;
            return Ok(Some(Found { score, held, gone }));
        }
        let in_mails: u64 = messages.iter().map(|m| m.words).sum();
        let mut best = 0.0f64;
        for (mail, mut tf) in found {
            // A mail of an asked day holds the words naming it once, if not already.
            if let Some(day) = messages.get(mail).and_then(|m| m.date.as_deref())
                && !crate::plant("mail-day-not-a-word")
            {
                for (bits, time) in &self.times {
                    if time.holds(day) {
                        for (i, n) in tf.iter_mut().enumerate() {
                            if *n == 0 && bits & 1u32.checked_shl(i as u32).unwrap_or(0) != 0 {
                                *n = 1;
                            }
                        }
                    }
                }
            }
            let dl = messages
                .get(mail)
                .map_or(served.lengths[1].saturating_sub(in_mails), |m| m.words);
            let body: f64 = tf
                .iter()
                .enumerate()
                .map(|(i, &n)| part(self.idf[i][1], n, dl, self.avg[1]))
                .sum();
            best = best.max(body);
        }
        let score = Some(name + best);
        Ok(Some(Found { score, held, gone }))
    }
}
