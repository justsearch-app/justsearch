//! Change only the order of already-selected table rows. Folder membership and all
//! source opening still come from the normal bound walk and exclusions.
use super::{Folder, Slice, WorkStage, model};

pub(super) struct Focus {
    pub root: Vec<u8>,
    pub relative: Vec<u8>,
}

pub(super) struct Span {
    pub start: Vec<u8>,
    pub end: Vec<u8>,
}

/// A continuing stream of new files in the chosen folder must not starve other
/// libraries. Vary this with the run number, even with alternating full/light runs.
pub(super) fn ordinary_turn(slice: &Slice) -> bool {
    let n = slice.number.saturating_sub(1);
    // Keep the evenly spaced quarter of the turn cycle, but offset it so it
    // doesn't coincide with the long-files-first quarter. Both length orders
    // must be able to serve the chosen folder and give the other folders a turn.
    let phase = n.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let shift = if super::plant("slice-couples-folder-and-length-turns") {
        0
    } else {
        1 << 61
    };
    phase.wrapping_add(shift) >> 62 == 3
}

impl Focus {
    pub fn applies(&self, slice: &Slice) -> bool {
        !ordinary_turn(slice)
            && !slice.prior_stops.contains_key(&WorkStage::Vectors)
            && !slice.prior_stops.contains_key(&WorkStage::Recognition)
    }

    /// Divide the normal working roots into disjoint cursors. A nested chosen folder
    /// starts with an entire native component: "books" never borrows rows from "books-old".
    pub fn spans(&self, folders: &[Folder], max_item: usize) -> Option<(Span, Vec<Span>)> {
        let i = folders.iter().position(|f| f.path == self.root)?;
        let mut start = model::place_key(folders[i].id, &self.relative);
        if !self.relative.is_empty() {
            start.push(0);
        }
        // The store's maximum is exclusive. A prefix this wide cannot have a valid descendant.
        if start.len() + 1 >= max_item {
            return None;
        }
        let end = model::end(&start);
        let mut normal = Vec::new();
        for (k, folder) in folders.iter().enumerate() {
            let lo = model::place_prefix(folder.id);
            let hi = model::end(&lo);
            if k != i {
                normal.push(Span { start: lo, end: hi });
            } else {
                if lo < start {
                    normal.push(Span {
                        start: lo,
                        end: start.clone(),
                    });
                }
                if end < hi {
                    normal.push(Span {
                        start: end.clone(),
                        end: hi,
                    });
                }
            }
        }
        Some((Span { start, end }, normal))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_nested_choice_is_a_disjoint_partition_not_a_string_prefix() -> crate::Result<()> {
        let folders: Vec<_> = [b"/library".to_vec(), b"/other".to_vec()]
            .into_iter()
            .enumerate()
            .map(|(i, path)| Folder {
                id: 17 + i as u64,
                path,
                seen: true,
                complete: true,
            })
            .collect();
        let focus = Focus {
            root: b"/library".to_vec(),
            relative: b"my-books".to_vec(),
        };
        let Some((chosen, rest)) = focus.spans(&folders, 4096) else {
            return Err(crate::damage("missing chosen span"));
        };
        for (index, name, expected) in [
            (0, &b"abc.txt"[..], false),
            (0, &b"my-books"[..], false),
            (0, &b"my-books-old/atlas"[..], false),
            (0, &b"my-books/one/atlas"[..], true),
            (0, &b"my-books/\xff"[..], true),
            (0, &b"z/new"[..], false),
            (1, &b"my-books/one/atlas"[..], false),
        ] {
            let k = model::place_key(folders[index].id, name);
            let inside = |s: &Span| k >= s.start && k < s.end;
            assert_eq!(inside(&chosen), expected, "{name:?}");
            assert_eq!(
                std::iter::once(&chosen)
                    .chain(rest.iter())
                    .filter(|s| inside(s))
                    .count(),
                1
            );
        }
        assert!(focus.spans(&folders, 12).is_none());
        let root = Focus {
            root: b"/library".to_vec(),
            relative: vec![],
        };
        let (chosen, rest) = root
            .spans(&folders, 4096)
            .ok_or_else(|| crate::damage("missing root span"))?;
        assert_eq!((chosen.start, rest.len()), (model::place_prefix(17), 1));
        assert_eq!(rest[0].start, model::place_prefix(18));
        assert!(
            Focus {
                root: b"/unselected".to_vec(),
                relative: vec![]
            }
            .spans(&folders, 4096)
            .is_none()
        );
        Ok(())
    }
    #[test]
    fn fair_turns_still_honor_the_first_full_pass_and_often_admit_the_focus() -> crate::Result<()> {
        let priority = Focus {
            root: b"/library".to_vec(),
            relative: vec![],
        };
        for stride in [1_u64, 2] {
            let mut consecutive = 0;
            let mut ordinary = 0;
            for n in (0..256).map(|i| 2 + i * stride) {
                let slice = Slice::new(
                    crate::RunBounds::default(),
                    false,
                    n,
                    std::time::Instant::now(),
                    std::collections::BTreeMap::new(),
                    || false,
                    |_| Ok(()),
                )?;
                if !priority.applies(&slice) {
                    assert_ne!(
                        n, 2,
                        "the first full pass after a light full-library index must honor the chosen folder"
                    );
                    ordinary += 1;
                    consecutive += 1;
                    assert!(
                        consecutive <= 2,
                        "several automatic slices ignored the chosen folder in a row"
                    );
                } else {
                    consecutive = 0;
                }
            }
            assert!(
                (57..=72).contains(&ordinary),
                "{ordinary} of 256 normal turns"
            );
        }
        Ok(())
    }
}
