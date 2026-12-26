use crate::{SearchError, SearchIndex, Settings};

impl SearchIndex {
    /// Suggest a Linux scan pack from a bounded sample of current, included
    /// text. No filenames or snippets leave this method. Nothing is enabled.
    pub fn scan_language_hint(
        &self,
        settings: &Settings,
    ) -> Result<Option<&'static str>, SearchError> {
        let roots = jsr_settings::working_set(settings);
        let code = self.index.sampled_language(|f, path| {
            jsr_engine::plant("language-ignores-chosen-folders")
                || roots.iter().any(|r| {
                    jsr_sys::choice_bytes(r.path) == f.path
                        && !r.entire_excluded()
                        && path.is_none_or(|p| {
                            !r.excludes_recorded(&p.split(|&b| b == b'/').collect::<Vec<_>>())
                        })
                })
        })?;
        Ok(code.filter(|c| {
            jsr_engine::plant("language-offers-existing-choice")
                || !settings.ocr_languages.iter().any(|lang| lang == c)
        }))
    }
}

impl SearchIndex {
    /// Pages of scans and photos whose words Tesseract read without this language: what
    /// choosing it would read again. Counted from the index summary, without reading pages.
    pub fn pages_read_without(&self, code: &str) -> u64 {
        self.index
            .summary
            .recognition
            .served
            .iter()
            .filter(|(maker, _)| {
                maker.starts_with("tesseract ")
                    && maker
                        .split(';')
                        .find_map(|field| field.strip_prefix("language="))
                        .is_some_and(|read| {
                            let wanted = jsr_scans::cheap::recorded_language(maker, code);
                            jsr_engine::plant("offer-counts-pages-read-in-its-language")
                                || !read.split('+').any(|l| l == wanted)
                        })
            })
            .map(|(_, pages)| *pages)
            .sum()
    }
}
