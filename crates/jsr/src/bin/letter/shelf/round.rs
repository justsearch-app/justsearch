//! All kept files are looked at again when the index is a new one. It is opened once for them.

/// The index one round of looks is answered from, with the round and the choice of folders
/// it was opened for.
/// Of the guide or the person, and the change of its settings.
type Choice = (Option<jsr_api::personal::guide::Guide>, Option<u64>);

pub(super) struct Opened<T>(Option<(T, u64, Choice)>);

impl<T> Default for Opened<T> {
    fn default() -> Self {
        Self(None)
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

    pub fn close(&mut self) {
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
