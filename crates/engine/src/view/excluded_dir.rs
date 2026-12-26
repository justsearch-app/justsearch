use super::{Index, Result, model};

/// A recorded directory, chosen for this request only. Both forms end on a
/// component boundary; similar names and other roots stay eligible.
pub struct ExcludedFolder {
    root: u64,
    relative: Vec<u8>,
    descendants: Vec<u8>,
}

impl ExcludedFolder {
    pub fn excludes(&self, root: u64, path: &[u8]) -> bool {
        root == self.root && path.starts_with(&self.relative)
    }

    pub(super) fn excludes_key(&self, key: &[u8]) -> bool {
        key.starts_with(&self.descendants)
    }
}

impl Index {
    /// The caller passes a directory only for the full listing. Seek past
    /// that contiguous key range instead of decoding every omitted place.
    /// A positive scope still resolves its own spelling on its original range.
    pub(super) fn each_search_range(
        &self,
        first: Vec<u8>,
        after: Vec<u8>,
        skip: Option<&ExcludedFolder>,
        mut visit: impl FnMut(&[u8], crate::Place) -> Result<()>,
    ) -> Result<()> {
        if let Some(dir) = skip {
            self.each_range(first, dir.descendants.clone(), &mut visit)?;
            self.each_range(model::end(&dir.descendants), after, visit)
        } else {
            self.each_range(first, after, visit)
        }
    }

    pub fn excluded_folder(&self, root: u64, path: &[u8]) -> Result<ExcludedFolder> {
        let mut relative = path.to_vec();
        if !relative.is_empty() {
            relative.push(b'/');
        }
        let descendants = model::place_key(root, &relative);
        if descendants.len() >= self.reader.max_item_bytes()
            || self
                .reader
                .range(Some(&descendants), Some(&model::end(&descendants)), 1)?
                .is_empty()
        {
            return Err(crate::usage(
                "No recorded files below that directory; use its exact recorded spelling.",
            ));
        }
        Ok(ExcludedFolder {
            root,
            relative,
            descendants,
        })
    }
}
