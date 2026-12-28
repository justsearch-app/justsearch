//! All kept files are looked at again when the index is a new one. It is opened once for them, and
//! once it is asked whether a newer program wrote there: that reads the whole folder of the index.
use jsr_api::{Settings, personal::Mine, personal::guide::Guide};

/// The index one round of looks is answered from, with the round and the choice of folders
/// it was opened for.
/// Of the guide or the person, and the change of its settings.
type Choice = (Option<Guide>, Option<u64>);

pub(super) struct Opened<T>(Option<(T, u64, Choice)>, Option<Asked>);

/// The round, and whose places were found in it to be of no newer program.
type Asked = (u64, Vec<(Option<Guide>, Mine)>);

impl<T> Default for Opened<T> {
    fn default() -> Self {
        Self(None, None)
    }
}

impl<T> Opened<T> {
    /// The index of this round; without a round always the newest one. A choice of folders
    /// made since then counts at once, as it takes files out of the answers.
    pub fn get(
        &mut self,
        round: Option<u64>,
        choice: Choice,
        open: impl FnOnce() -> Option<T>,
    ) -> Option<&T> {
        let old = jsr_engine::plant("shelf-round-of-an-old-index");
        let same = (self.0.as_ref()).is_some_and(|(_, of, chosen)| {
            round.is_some_and(|round| round == *of || old) && (*chosen == choice || old)
        });
        if !same || jsr_engine::plant("shelf-index-opened-for-each-file") {
            // Closed before the next is opened: two at a time are never needed.
            self.close();
            // One opened for a person alone serves no round.
            self.0 = open().map(|index| (index, round.unwrap_or(u64::MAX), choice));
        }
        self.0.as_ref().map(|(index, ..)| index)
    }

    /// The places the person's cards, or those of a guide, are looked up in, with the settings of
    /// this moment. `ask` finds the places and refuses those a newer program wrote to. It is asked
    /// once a round; a refusal is not kept, and without a round it is asked each time.
    pub fn places(
        &mut self,
        round: Option<u64>,
        guide: Option<Guide>,
        ask: impl FnOnce() -> Option<Mine>,
    ) -> Option<(Mine, Settings)> {
        let old = jsr_engine::plant("shelf-newer-program-unseen");
        if !(self.1.as_ref()).is_some_and(|(of, _)| round == Some(*of) || old)
            || jsr_engine::plant("shelf-newer-asked-for-each-file")
        {
            self.1 = None;
        }
        let known = (self.1.iter().flat_map(|(_, all)| all)).find(|(whose, _)| *whose == guide);
        let mine = match known {
            Some((_, mine)) => mine.clone(),
            None => {
                let mine = ask()?;
                if let Some(round) = round {
                    let all = &mut self.1.get_or_insert_with(|| (round, Vec::new())).1;
                    all.push((guide, mine.clone()));
                }
                mine
            }
        };
        let settings = mine.choices_now().ok()?;
        Some((mine, settings))
    }

    /// Nothing is kept once a round is over: neither the index nor what was asked.
    pub fn end(&mut self) {
        (self.0, self.1) = (None, None);
    }

    fn close(&mut self) {
        self.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::Opened;

    #[test]
    fn all_files_of_one_round_are_looked_up_in_one_opened_index() {
        let (mut opened, mut newest) = (Opened::default(), 0);
        let mut get = |round, choice| {
            let open = || {
                newest += 1;
                Some(newest)
            };
            opened.get(round, (None, choice), open).copied()
        };
        let first: Vec<_> = (0..40).map(|_| get(Some(1), Some(7))).collect();
        assert_eq!(first, [Some(1); 40]);
        assert_eq!(get(Some(2), Some(7)), Some(2), "there is a new index");
        assert_eq!(get(Some(2), Some(8)), Some(3), "other folders are chosen");
        // Found in a list that is newer than the round: never looked up in the older index.
        assert_eq!(get(None, Some(8)), Some(4));
        assert_eq!(get(None, Some(8)), Some(5));
        assert_eq!(get(Some(2), Some(8)), Some(6));
        opened.close();
        assert_eq!(
            opened.get(Some(2), (None, Some(8)), || None),
            None,
            "not kept as open"
        );
        for (guide, n) in jsr_api::personal::guide::Guide::ALL.into_iter().zip(9..) {
            assert_eq!(
                opened.get(Some(2), (Some(guide), Some(8)), || Some(n)),
                Some(&n)
            );
        }
    }
}
