//! Compare an explicitly copied full location with already recorded names.
//! This is not a link opener: no filesystem access, resolution, or URL fetch.
use super::{NameHit, NameSearch, SearchFilter};
use std::borrow::Cow;

fn copied_path(query: &str) -> Option<Vec<u8>> {
    let path = query.strip_prefix("file:///")?;
    if path.is_empty() || path.ends_with('/') || path.contains(['?', '#', '\r', '\n']) {
        return None;
    }
    let mut result = Vec::with_capacity(path.len() + 1);
    for part in path.split('/') {
        if part.is_empty() {
            return None;
        }
        result.push(b'/');
        let mut bytes = part.as_bytes().iter().copied();
        while let Some(b) = bytes.next() {
            let b = if b == b'%' {
                let digits = [bytes.next()?, bytes.next()?];
                u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
            } else {
                b
            };
            if b == b'/' || b.is_ascii_control() {
                return None;
            }
            result.push(b);
        }
    }
    Some(result)
}

// A recorded Windows drive root uses native separators, while its URL and
// the stored relative path use slash. Compare names, never resolve components.
fn relative_to<'a>(full: &'a [u8], root: &[u8]) -> Option<&'a [u8]> {
    if root.starts_with(b"/") {
        return full
            .strip_prefix(root.strip_suffix(b"/").unwrap_or(root))?
            .strip_prefix(b"/");
    }
    if !root.first()?.is_ascii_alphabetic() || root.get(1) != Some(&b':') {
        return None;
    }
    let full = full.strip_prefix(b"/")?;
    let root = root
        .strip_suffix(b"\\")
        .or_else(|| root.strip_suffix(b"/"))
        .unwrap_or(root);
    let prefix = full.get(..root.len())?;
    if !prefix
        .iter()
        .zip(root)
        .all(|(&a, &b)| a == if b == b'\\' { b'/' } else { b })
    {
        return None;
    }
    full[root.len()..].strip_prefix(b"/")
}

fn addressed_path(q: &str) -> Option<Cow<'_, [u8]>> {
    if q.starts_with('/') {
        return Some(Cow::Borrowed(q.as_bytes()));
    }
    let bytes = q.as_bytes();
    if bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes.get(1) == Some(&b':')
        && matches!(bytes.get(2), Some(b'/' | b'\\'))
    {
        let mut path = vec![b'/'];
        path.extend(bytes.iter().map(|&b| if b == b'\\' { b'/' } else { b }));
        return Some(Cow::Owned(path));
    }
    copied_path(q.trim()).map(Cow::Owned)
}

impl NameSearch<'_> {
    pub(super) fn addressed<'a>(
        &'a self,
        query: &str,
        filter: &SearchFilter,
    ) -> Vec<&'a NameHit<'a>> {
        let Some(full) = addressed_path(query) else {
            return Vec::new();
        };
        // One binary lookup per matching recorded root, not one URI per filename.
        self.index
            .index
            .folders
            .iter()
            .filter_map(|folder| {
                let relative = relative_to(&full, &folder.path)?;
                self.recorded(&folder.path, relative)
                    .filter(|entry| entry.allowed(filter))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copied_link_is_one_literal_recorded_name() {
        let path = copied_path("file:///C:/Stage/Blue%20room/5%25%20%2B%20%C3%A9.txt").unwrap();
        assert_eq!(
            relative_to(&path, br"C:\Stage"),
            Some("Blue room/5% + é.txt".as_bytes())
        );
        assert_eq!(relative_to(&path, br"C:\Stag"), None);
        let path = copied_path("file:///Show/Rack%2520A/Blue+cloth.txt").unwrap();
        assert_eq!(
            relative_to(&path, b"/Show"),
            Some(b"Rack%20A/Blue+cloth.txt".as_slice())
        );
        assert_eq!(
            relative_to(&path, b"/"),
            Some(b"Show/Rack%20A/Blue+cloth.txt".as_slice())
        );
        assert!(copied_path("file:///Show/program.html#cast").is_none());
        assert!(copied_path("https://theater.example/program").is_none());
    }
}
