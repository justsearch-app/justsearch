//! After layout: the app's header and footer removal across pages.

use std::collections::HashMap;

/// The app's rule (StructuredDocument.removeHeadersFooters): with more than two pages, drop a
/// page's first or last paragraph when the same text is first (or last) on at least half the
/// pages with text. Departure from the app's rule: only short paragraphs (at most 3 lines and
/// 300 bytes) count, since applied to whole paragraphs it removed repeated form letters.
pub(crate) fn remove_headers_footers(pages: &mut [Vec<String>], page_count: usize) {
    let plan = header_footer_plan(pages, page_count);
    for (page, (first, last)) in pages.iter_mut().zip(plan) {
        if last {
            page.pop();
        }
        if first {
            page.remove(0);
        }
    }
}

/// Per page, whether its first and its last paragraph go (`remove_headers_footers`).
pub(crate) fn header_footer_plan(pages: &[Vec<String>], page_count: usize) -> Vec<(bool, bool)> {
    let mut plan = vec![(false, false); pages.len()];
    if page_count <= 2 {
        return plan;
    }
    let with: Vec<usize> = (0..pages.len())
        .filter(|&i| pages.get(i).is_some_and(|p| !p.is_empty()))
        .collect();
    if with.len() <= 2 {
        return plan;
    }
    let mut heads: HashMap<String, usize> = HashMap::new();
    let mut foots: HashMap<String, usize> = HashMap::new();
    for p in with.iter().filter_map(|&i| pages.get(i)) {
        if let (Some(first), Some(last)) = (p.first(), p.last()) {
            *heads.entry(first.trim().to_string()).or_insert(0) += 1;
            *foots.entry(last.trim().to_string()).or_insert(0) += 1;
        }
    }
    let thr = (with.len() as f64 * 0.5).ceil() as usize;
    let short = |p: &str| p.len() <= 300 && p.lines().count() <= 3;
    let repeated = |map: &HashMap<String, usize>, p: Option<&String>| {
        p.is_some_and(|p| short(p) && map.get(p.trim()).is_some_and(|&c| c >= thr))
    };
    for &i in &with {
        let (Some(page), Some(p)) = (pages.get(i), plan.get_mut(i)) else {
            continue;
        };
        let n = page.len();
        let last_rep = repeated(&foots, page.last());
        let first_rep = repeated(&heads, page.first());
        // After the last goes, the first goes too unless it was the same, only paragraph.
        *p = (first_rep && (n > 1 || !last_rep), last_rep);
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(p: &[&str]) -> Vec<String> {
        p.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn repeated_short_first_and_last_paragraphs_go() {
        let mut pages = vec![
            page(&["Head", "one", "Foot"]),
            page(&["Head", "two", "Foot"]),
            page(&["Head", "three", "Foot"]),
        ];
        remove_headers_footers(&mut pages, 3);
        assert_eq!(
            pages,
            vec![page(&["one"]), page(&["two"]), page(&["three"])]
        );
    }

    #[test]
    fn two_pages_or_long_paragraphs_stay() {
        let mut two = vec![page(&["H", "a"]), page(&["H", "b"])];
        remove_headers_footers(&mut two, 2);
        assert_eq!(two[0].len(), 2);
        let long = "x".repeat(400);
        let mut pages = vec![
            page(&[&long, "a"]),
            page(&[&long, "b"]),
            page(&[&long, "c"]),
        ];
        remove_headers_footers(&mut pages, 3);
        assert_eq!(pages[0].len(), 2);
    }
}
