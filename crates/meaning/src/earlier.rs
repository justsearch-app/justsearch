//! Passages a file already had before it was changed. One new mail makes a new version of the
//! whole mailbox, and all its other passages are what they were: their vectors are taken from
//! the groups of the earlier version instead of asking the model again.
use crate::{DIMENSIONS, Group, Hash, Ledger, plant, read_vectors};
use std::collections::BTreeMap;

#[derive(Clone)]
pub(crate) struct Row {
    pub numbers: Vec<f32>,
    pub tokens: u32,
}

/// Where each earlier passage lies. The vectors themselves stay in the index.
#[derive(Default)]
pub(crate) struct Earlier {
    groups: Vec<Vec<u8>>,
    /// The group, and the row in it.
    passages: BTreeMap<Hash, (usize, usize)>,
}

/// What of one group is known, and what the runtime noted when it was made.
#[derive(Default)]
pub(crate) struct Known {
    pub rows: BTreeMap<Hash, Row>,
    pub notes: Option<String>,
}

impl Earlier {
    pub fn of<L: Ledger>(ledger: &mut L, place: &[u8]) -> Result<Self, L::Error> {
        let mut earlier = Self::default();
        if plant("meaning-changed-file-asks-for-all") {
            return Ok(earlier);
        }
        for key in ledger.earlier_groups(place)? {
            if ledger.interrupted() {
                break;
            }
            // Of another model, or damaged: the model is asked, as for a new passage.
            let Ok(Some(bytes)) = ledger.bytes(&key) else {
                continue;
            };
            let Ok(vectors) = read_vectors(&bytes, &key) else {
                continue;
            };
            let group = earlier.groups.len();
            for (row, source) in vectors.sources.iter().enumerate() {
                let row = if plant("meaning-earlier-row-of-another-passage") {
                    0
                } else {
                    row
                };
                earlier.passages.entry(*source).or_insert((group, row));
            }
            earlier.groups.push(key);
        }
        Ok(earlier)
    }

    pub fn known<L: Ledger>(&self, ledger: &L, group: &Group) -> Known {
        let mut wanted: BTreeMap<usize, Vec<(Hash, usize)>> = BTreeMap::new();
        for source in &group.sources {
            if let Some(&(at, row)) = self.passages.get(source) {
                wanted.entry(at).or_default().push((*source, row));
            }
        }
        let mut known = Known::default();
        for (at, sources) in wanted {
            let key = &self.groups[at];
            let Ok(Some(bytes)) = ledger.bytes(key) else {
                continue;
            };
            let Ok(vectors) = read_vectors(&bytes, key) else {
                continue;
            };
            let numbers = vectors.vectors.as_chunks::<DIMENSIONS>().0;
            for (source, row) in sources {
                if let (Some(numbers), Some(&tokens)) = (numbers.get(row), vectors.tokens.get(row))
                {
                    let numbers = numbers.to_vec();
                    known.rows.insert(source, Row { numbers, tokens });
                }
            }
            if known.notes.is_none() {
                known.notes = vectors.notes.map(str::to_owned);
            }
        }
        known
    }
}
