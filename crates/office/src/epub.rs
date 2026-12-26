//! EPUB 2/3: bounded local ZIP package, metadata and spine. No resource is opened outside it.
use crate::{
    Document, Error, Limits,
    html::{self, Output, Warnings},
    package::Package,
    web_encoding::Known,
    web_tokens::{Tag, Token},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::{Cursor, Read, Seek},
};
pub const VERSION: &str = "2";
fn err(s: impl Into<String>) -> Error {
    Error::Office("epub", s.into())
}
/// Decode before resolving, so encoded separators and traversal obey the same containment rule.
fn resolve(base: &str, href: &str) -> Option<String> {
    let raw = href.split(['#', '?']).next().unwrap_or("");
    let mut bytes = Vec::with_capacity(raw.len());
    let b = raw.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = b.get(i + 1).and_then(|b| (*b as char).to_digit(16))?;
            let l = b.get(i + 2).and_then(|b| (*b as char).to_digit(16))?;
            bytes.push((h * 16 + l) as u8);
            i += 3;
        } else {
            bytes.push(b[i]);
            i += 1;
        }
    }
    let href = std::str::from_utf8(&bytes).ok()?;
    if href.starts_with('/') || href.contains([':', '\\', '\0']) {
        return None;
    }
    let mut parts = base
        .split('/')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    for p in href.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}
/// zip 2's name map keeps the last duplicate. Reversing only central-directory records makes
/// its normal CRC/size-checked loader select the first. Local records/payloads stay untouched.
pub(crate) fn first_entries(
    bytes: &mut [u8],
    l: &Limits,
    w: &mut Warnings,
    trailing: bool,
) -> Result<(), Error> {
    let u16at = |p: usize| {
        bytes
            .get(p..p + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
    };
    let u32at = |p: usize| {
        bytes
            .get(p..p + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let start = bytes.len().saturating_sub(65557);
    let eocd = (start..bytes.len().saturating_sub(21))
        .rev()
        .find(|&p| {
            bytes.get(p..p + 4) == Some(b"PK\x05\x06")
                && u16at(p + 20).is_some_and(|n| {
                    if trailing {
                        p + 22 + n <= bytes.len()
                    } else {
                        p + 22 + n == bytes.len()
                    }
                })
        })
        .ok_or_else(|| err("zip: missing directory"))?;
    let count = u16at(eocd + 10).ok_or_else(|| err("zip directory"))?;
    if count > l.max_entries {
        return Err(Error::TooLarge("package entry count"));
    }
    let mut p = u32at(eocd + 16).ok_or_else(|| err("zip directory offset"))?;
    let end = p
        .checked_add(u32at(eocd + 12).ok_or_else(|| err("zip directory size"))?)
        .filter(|e| *e <= eocd)
        .ok_or_else(|| err("zip directory bounds"))?;
    let begin = p;
    let mut records = Vec::new();
    let mut seen = HashSet::new();
    for _ in 0..count {
        if bytes.get(p..p + 4) != Some(b"PK\x01\x02") {
            return Err(err("zip central record"));
        }
        let n = u16at(p + 28).ok_or_else(|| err("zip name"))?;
        let len = 46
            + n
            + u16at(p + 30).ok_or_else(|| err("zip extra"))?
            + u16at(p + 32).ok_or_else(|| err("zip comment"))?;
        let next = p
            .checked_add(len)
            .filter(|n| *n <= end)
            .ok_or_else(|| err("zip central record bounds"))?;
        let name = String::from_utf8_lossy(&bytes[p + 46..p + 46 + n]).into_owned();
        if !seen.insert(name.clone()) {
            w.add(
                "duplicate entry",
                format!("duplicate archive entry {name}; first used"),
            );
        }
        records.push(bytes[p..next].to_vec());
        p = next;
    }
    if p != end {
        return Err(err("zip directory size mismatch"));
    }
    let mut p = begin;
    for r in records.iter().rev() {
        bytes[p..p + r.len()].copy_from_slice(r);
        p += r.len();
    }
    Ok(())
}
fn load<R: Read + Seek>(p: &mut Package<R>, name: &str) -> Result<String, Error> {
    let bytes = p
        .part_bytes(name)?
        .ok_or_else(|| err(format!("missing {name}")))?;
    let charset = crate::web_encoding::sniff_charset(&bytes, Known::Unicode)?;
    let (s, _) = html::decode(&bytes, charset);
    Ok(s)
}
fn walk(
    s: &str,
    l: &Limits,
    mut f: impl FnMut(Token<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    html::xml_tokens(s, l, |token| match token {
        Token::Tag(mut t) => {
            t.name = t.name.strip_prefix("other:").unwrap_or(&t.name).to_owned();
            f(Token::Tag(t))
        }
        other => f(other),
    })
}
fn required<R: Read + Seek>(
    p: &mut Package<R>,
    name: &str,
    l: &Limits,
    f: impl FnMut(Token<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    let s = load(p, name).map_err(|e| match e {
        Error::TooLarge(_) | Error::TimeLimit => e,
        _ => err(format!("{name}: {e}")),
    })?;
    walk(&s, l, f).map_err(|e| match e {
        Error::TooLarge(_) | Error::TimeLimit => e,
        _ => err(format!("{name}: {e}")),
    })
}
#[derive(Default)]
struct Item {
    href: String,
    media: String,
    fallback: String,
}
fn attr(t: &Tag, n: &str) -> String {
    t.get(n).unwrap_or("").to_owned()
}
fn readable<'a>(
    id: &str,
    items: &'a BTreeMap<String, Item>,
    cache: &mut HashMap<String, Option<String>>,
) -> Option<&'a Item> {
    let mut current = id;
    let mut seen = HashSet::new();
    let mut path = Vec::new();
    let resolved = loop {
        if let Some(found) = cache.get(current) {
            break found.clone();
        }
        if !seen.insert(current) {
            break None;
        }
        path.push(current);
        let Some(item) = items.get(current) else {
            break None;
        };
        if item.media == "application/xhtml+xml" {
            break Some(current.to_owned());
        }
        current = &item.fallback;
    };
    // Every manifest edge is walked at most once, also for cycles and unresolved floods.
    for id in path {
        cache.insert(id.to_owned(), resolved.clone());
    }
    resolved.and_then(|id| items.get(&id))
}

pub fn read<R: Read + Seek>(mut input: R, l: &Limits) -> Result<Document, Error> {
    let mut out = Output::new(l.max_chars);
    let mut warnings = Warnings::default();
    let mut title = None;
    let mut author = None;
    let mut bounds = Vec::new();
    let result = (|| -> Result<(), Error> {
        let mut bytes = Vec::new();
        input
            .by_ref()
            .take(l.max_input_bytes + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > l.max_input_bytes {
            return Err(Error::TooLarge("input file size"));
        }
        first_entries(&mut bytes, l, &mut warnings, false)?;
        let mut pkg = Package::open(Cursor::new(bytes), l)?.exact();
        let mut root = None;
        required(&mut pkg, "META-INF/container.xml", l, |t| {
            if let Token::Tag(ref t) = t {
                warnings.unknown_entities(t.unknown_entities);
            }
            if let Token::Tag(t) = t
                && !t.end
                && t.name == "rootfile"
                && t.get("media-type") == Some("application/oebps-package+xml")
                && root.is_none()
            {
                root = Some(attr(&t, "full-path"));
            }
            Ok(())
        })?;
        let root = root
            .and_then(|s| resolve("", &s))
            .ok_or_else(|| err("META-INF/container.xml: no package rootfile"))?;
        let dir = root.rsplit_once('/').map_or("", |(d, _)| d);
        let mut items = BTreeMap::new();
        let mut spine = Vec::new();
        let mut capture = None;
        let mut title_out = Output::new(l.max_chars.max(512));
        let mut author_out = Output::new(512);
        let mut title_seen = false;
        let mut author_seen = false;
        let mut package_root = false;
        required(&mut pkg, &root, l, |token| {
            match token {
                Token::Tag(t) => {
                    warnings.unknown_entities(t.unknown_entities);
                    if t.name == "package" && !t.end {
                        package_root = true;
                    }
                    if t.end {
                        if t.name == "title" || t.name == "creator" {
                            capture = None;
                        }
                    } else {
                        match t.name.as_str() {
                            "item" => {
                                items.entry(attr(&t, "id")).or_insert(Item {
                                    href: attr(&t, "href"),
                                    media: attr(&t, "media-type"),
                                    fallback: attr(&t, "fallback"),
                                });
                            }
                            "itemref" => spine.push(attr(&t, "idref")),
                            "title"
                                if !title_seen
                                    && t.namespace == "http://purl.org/dc/elements/1.1/" =>
                            {
                                title_seen = true;
                                capture = Some(true);
                            }
                            "creator"
                                if !author_seen
                                    && t.namespace == "http://purl.org/dc/elements/1.1/" =>
                            {
                                author_seen = true;
                                capture = Some(false);
                            }
                            _ => {}
                        }
                    }
                }
                Token::Text(s, refs) => {
                    if let Some(is_title) = capture {
                        let text = if refs {
                            let (text, unknown) = crate::web_entities::decode(s, true, false);
                            warnings.unknown_entities(unknown);
                            text
                        } else {
                            s.to_owned()
                        };
                        if is_title {
                            title_out.push(&text, false);
                        } else {
                            author_out.push(&text, false);
                        }
                    }
                }
            }
            Ok(())
        })?;
        if !package_root {
            return Err(err(format!("{root}: missing package element")));
        }
        if spine.is_empty() {
            return Err(err(format!("{root}: empty spine")));
        }
        title = title_seen.then(|| title_out.text.chars().take(512).collect());
        author = author_seen.then_some(author_out.text);
        // Resolve every usable spine path before producing text; encryption applies at chars=0 too.
        let mut used = HashSet::new();
        let mut chapters = Vec::new();
        let mut fallbacks = HashMap::new();
        for id in spine {
            let Some(item) = readable(&id, &items, &mut fallbacks) else {
                warnings.add(
                    "missing spine",
                    format!(
                        "unresolved or unsupported spine idref {id} {}",
                        items.get(&id).map_or("", |i| i.href.as_str())
                    ),
                );
                continue;
            };
            if !used.insert(id.clone()) {
                warnings.add(
                    "repeated idref",
                    format!("repeated spine idref {id}; first used"),
                );
                continue;
            }
            let Some(name) = resolve(dir, &item.href) else {
                warnings.add(
                    "archive escape",
                    format!("spine {id}: refused archive reference {}", item.href),
                );
                continue;
            };
            chapters.push(name);
        }
        if pkg.has("META-INF/encryption.xml") {
            let mut encrypted = Vec::new();
            let mut encryption_root = false;
            let mut descriptors: Vec<(String, Vec<String>)> = Vec::new();
            required(&mut pkg, "META-INF/encryption.xml", l, |token| {
                if let Token::Tag(t) = token {
                    warnings.unknown_entities(t.unknown_entities);
                    if t.end {
                        if t.name == "EncryptedData"
                            && let Some((algorithm, paths)) = descriptors.pop()
                        {
                            for path in paths {
                                encrypted.push((path, algorithm.clone()));
                            }
                        }
                    } else {
                        match t.name.as_str() {
                            "encryption" => encryption_root = true,
                            "EncryptedData" => descriptors.push((String::new(), Vec::new())),
                            "EncryptionMethod" => {
                                if let Some((algorithm, _)) = descriptors.last_mut() {
                                    *algorithm = attr(&t, "Algorithm");
                                }
                            }
                            "CipherReference" => {
                                if let Some((_, paths)) = descriptors.last_mut() {
                                    paths.push(attr(&t, "URI"));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Ok(())
            })?;
            if !encryption_root {
                return Err(err("META-INF/encryption.xml: missing encryption element"));
            }
            let selected: HashSet<_> = chapters.iter().map(String::as_str).collect();
            for (uri, algorithm) in encrypted {
                if let Some(path) = resolve("", &uri)
                    && selected.contains(path.as_str())
                    && !algorithm.is_empty()
                {
                    return Err(err(format!("protected spine document {path}: {algorithm}")));
                }
            }
        }
        out.append(&title_out.text, &[]);
        out.cut |= title_out.cut;
        let mut available = 0;
        for name in chapters {
            crate::xml::past(l.deadline)?;
            let s = match load(&mut pkg, &name) {
                Ok(s) => s,
                Err(Error::TooLarge(what)) => return Err(Error::TooLarge(what)),
                Err(Error::TimeLimit) => return Err(Error::TimeLimit),
                Err(e) => {
                    warnings.add("unavailable chapter", format!("{name}: skipped: {e}"));
                    continue;
                }
            };
            let d = match html::read_text(&s, l, true, false) {
                Ok(d) => d,
                Err(Error::TimeLimit) => return Err(Error::TimeLimit),
                Err(e) => {
                    warnings.add("unavailable chapter", format!("{name}: skipped: {e}"));
                    continue;
                }
            };
            available += 1;
            out.line();
            out.append(&d.text, &d.marks);
            out.cut |= d.chars_cut;
            for note in d.warnings {
                // Preserve the shared reader's exact suppressed count when merging chapters.
                // These summary strings are generated by Warnings, never by document text.
                let summary = note
                    .split_once(" further warnings (")
                    .and_then(|(head, tail)| {
                        tail.ends_with(" total)")
                            .then_some(head)?
                            .rsplit_once(": ")?
                            .1
                            .parse::<usize>()
                            .ok()
                    });
                if let Some(count) = summary {
                    warnings.suppressed("chapter warning", count);
                } else {
                    warnings.add("chapter warning", format!("{name}: {note}"));
                }
            }
            for (n, v) in d.bounds {
                bounds.push((n.replacen("html-", "epub-", 1), v));
            }
            if !bounds.is_empty() {
                break;
            }
        }
        if available == 0 && bounds.is_empty() {
            return Err(err("no readable content in spine"));
        }
        Ok(())
    })();
    match result {
        Err(Error::TooLarge(what)) => bounds.push(html::bound(what, l, "epub")),
        Err(e) => return Err(e),
        Ok(()) => {}
    }
    bounds.sort();
    bounds.dedup();
    #[cfg(feature = "planted")]
    if std::env::var("JSR_PLANT").as_deref() == Ok("epub-reading-changed") {
        out.text.push_str(" changed");
    }
    Ok(Document {
        text: out.text,
        marks: out.marks,
        truncated: out.cut || !bounds.is_empty(),
        chars_cut: out.cut,
        title,
        author,
        bounds,
        warnings: warnings.finish(),
        ..Document::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn warning_counts_span_chapters() -> Result<(), Box<dyn std::error::Error>> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let chapter = format!(
            "<html><body><p>{}</p></body></html>",
            "&unknown;".repeat(80)
        );
        for (name, text) in [
            (
                "META-INF/container.xml",
                "<container><rootfiles><rootfile full-path=\"book.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles></container>",
            ),
            (
                "book.opf",
                "<package><manifest><item id=\"a\" href=\"a.xhtml\" media-type=\"application/xhtml+xml\"/><item id=\"b\" href=\"b.xhtml\" media-type=\"application/xhtml+xml\"/></manifest><spine><itemref idref=\"a\"/><itemref idref=\"b\"/></spine></package>",
            ),
            ("a.xhtml", chapter.as_str()),
            ("b.xhtml", chapter.as_str()),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())?;
            zip.write_all(text.as_bytes())?;
        }
        let doc = read(Cursor::new(zip.finish()?.into_inner()), &Limits::default())?;
        assert_eq!(doc.warnings.len(), 21);
        assert_eq!(
            doc.warnings.last().map(String::as_str),
            Some("chapter warning: 140 further warnings (160 total)")
        );
        Ok(())
    }
}
