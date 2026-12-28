//! The zip package (ECMA-376 Part 2): part names, relationships, content types, bounded unpacking.

use std::collections::HashMap;
use std::io::{Read, Seek};

use quick_xml::NsReader;
use quick_xml::events::Event;

use crate::xml::{Clock, attr, past, xml_err};
use crate::{Error, Limits};

pub(crate) struct Package<R: Read + Seek> {
    zip: zip::ZipArchive<R>,
    /// Lower-cased name -> name as stored (part names compare without case, Part 2, 8.1.1.2).
    names: HashMap<String, String>,
    exact: bool,
    unpacked: u64,
    pub reached: std::collections::BTreeSet<&'static str>,
    limits: Limits,
    budget: Option<std::rc::Rc<crate::embedding::Budget>>,
}

#[derive(Clone)]
pub(crate) struct Rel {
    pub id: String,
    pub kind: String,
    pub target: String,
}

impl<R: Read + Seek> Package<R> {
    pub fn open(input: R, limits: &Limits) -> Result<Self, Error> {
        let zip = zip::ZipArchive::new(input).map_err(|e| Error::NotDocx(format!("zip: {e}")))?;
        if zip.len() > limits.max_entries {
            return Err(Error::TooLarge("package entry count"));
        }
        let names = zip
            .file_names()
            .flatten() // Any bytes make a name (UTF-8, else code page 437).
            .map(|n| (n.to_ascii_lowercase(), n.into_owned()))
            .collect();
        Ok(Package {
            zip,
            names,
            exact: false,
            unpacked: 0,
            reached: std::collections::BTreeSet::new(),
            limits: limits.clone(),
            budget: None,
        })
    }

    /// Another request to a package that stays open: it may unpack as much again, until then.
    pub fn again(&mut self, until: Option<std::time::Instant>) {
        self.unpacked = 0;
        self.limits.deadline = until;
    }

    pub fn embedded(mut self, access: Option<crate::embedding::EmbeddedReader<'_>>) -> Self {
        self.budget = access.filter(|a| a.level > 1).map(|a| a.budget.clone());
        self
    }

    pub fn object_bytes(
        &mut self,
        name: &str,
        access: crate::embedding::EmbeddedReader<'_>,
    ) -> Result<Option<Vec<u8>>, Error> {
        self.part_bytes_charged(name, Some(access.budget), Some(access.max_input_bytes))
    }

    pub fn picture_bytes(
        &mut self,
        name: &str,
        access: crate::embedding::EmbeddedReader<'_>,
    ) -> Result<Option<Vec<u8>>, Error> {
        self.part_bytes_charged(name, Some(access.budget), None)
    }

    pub fn exact(mut self) -> Self {
        self.names = self
            .zip
            .file_names()
            .flatten()
            .map(|n| (n.to_string(), n.into_owned()))
            .collect();
        self.exact = true;
        self
    }

    pub fn has(&self, name: &str) -> bool {
        self.stored_name(name).is_some()
    }

    /// Stored names (as stored) that satisfy `keep`, sorted.
    pub fn names_where(&self, keep: impl Fn(&str) -> bool) -> Vec<String> {
        let mut v: Vec<String> = self.names.values().filter(|n| keep(n)).cloned().collect();
        v.sort();
        v
    }

    pub fn stored_name(&self, name: &str) -> Option<&String> {
        self.names.get(&if self.exact {
            name.to_owned()
        } else {
            name.trim_start_matches('/').to_ascii_lowercase()
        })
    }

    /// The size the archive claims for a part (not trusted for reading, only for listing).
    pub fn claimed_size(&mut self, stored: &str) -> u64 {
        self.zip.by_name(stored).map(|e| e.size()).unwrap_or(0)
    }

    /// Unpack one part, as text.
    pub fn part(&mut self, name: &str) -> Result<Option<String>, Error> {
        Ok(self.part_bytes(name)?.map(decode_text))
    }

    /// Unpack one part, stopping as soon as a size or compression-ratio limit is crossed; the size
    /// the entry claims is not trusted.
    pub fn part_bytes(&mut self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        let budget = self.budget.clone();
        self.part_bytes_charged(name, budget.as_ref(), None)
    }

    /// Optional short view metadata; the real decompressed size is capped, not trusted.
    pub(crate) fn small_part(&mut self, name: &str, max: u64) -> Result<Option<Vec<u8>>, Error> {
        let budget = self.budget.clone();
        self.part_bytes_charged(name, budget.as_ref(), Some(max))
    }

    fn part_bytes_charged(
        &mut self,
        name: &str,
        budget: Option<&std::rc::Rc<crate::embedding::Budget>>,
        input_limit: Option<u64>,
    ) -> Result<Option<Vec<u8>>, Error> {
        let Some(stored) = self.stored_name(name).cloned() else {
            return Ok(None);
        };
        let mut entry = self
            .zip
            .by_name(&stored)
            .map_err(|e| Error::NotDocx(format!("zip: {e}")))?;
        let packed = entry.compressed_size().max(1);
        let allowed = self
            .limits
            .max_part_bytes
            .min(self.limits.max_total_bytes.saturating_sub(self.unpacked));
        let mut bytes = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            past(self.limits.deadline)?;
            let n = entry
                .read(&mut chunk)
                .map_err(|e| Error::NotDocx(format!("unpack {stored}: {e}")))?;
            let Some(piece) = chunk.get(..n).filter(|p| !p.is_empty()) else {
                break;
            };
            let len = bytes.len() as u64 + n as u64;
            if input_limit.is_some_and(|max| len > max) {
                return Err(Error::TooLarge("embedded input size"));
            }
            if len > allowed {
                let what = if self.limits.max_total_bytes.saturating_sub(self.unpacked)
                    < self.limits.max_part_bytes
                {
                    "unpacked total size"
                } else {
                    "unpacked part size"
                };
                self.reached.insert(what);
                return Err(Error::TooLarge(what));
            }
            if len > self.limits.ratio_floor_bytes && len / packed > self.limits.max_ratio {
                self.reached.insert("compression ratio");
                return Err(Error::TooLarge("compression ratio"));
            }
            if let Some(budget) = budget
                && let Err(error) = budget.charge(n as u64)
            {
                self.reached.insert("embed-bytes");
                return Err(error);
            }
            bytes.extend_from_slice(piece);
        }
        self.unpacked = self.unpacked.saturating_add(bytes.len() as u64);
        Ok(Some(bytes))
    }

    /// The part a file is about (Part 2, 9.3), or where it `usually` is.
    pub fn main(&mut self, usually: &str) -> Result<String, Error> {
        let mut links = self.rels("")?.into_iter();
        let main = links.find(|r| r.kind.ends_with("/officeDocument"));
        Ok(main.map_or_else(|| usually.to_owned(), |r| r.target))
    }

    /// Relationships of a part (Part 2, 9.3): `dir/_rels/name.rels`, targets resolved against
    /// `dir`. Links to outside the package are never followed.
    pub fn rels(&mut self, part: &str) -> Result<Vec<Rel>, Error> {
        let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
        let rels_name = if dir.is_empty() {
            format!("_rels/{file}.rels")
        } else {
            format!("{dir}/_rels/{file}.rels")
        };
        let Some(xml) = self.part(&rels_name)? else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        let mut reader = NsReader::from_str(&xml);
        let mut clock = Clock::new(&self.limits);
        loop {
            clock.tick()?;
            match reader.read_event().map_err(xml_err)? {
                Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == "Relationship" => {
                    if attr(&e, "TargetMode").as_deref() == Some("External") {
                        continue;
                    }
                    if let (Some(kind), Some(target)) = (attr(&e, "Type"), attr(&e, "Target")) {
                        out.push(Rel {
                            id: attr(&e, "Id").unwrap_or_default(),
                            kind,
                            target: resolve_target(dir, &target),
                        });
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
        Ok(out)
    }

    /// [Content_Types].xml (Part 2, 10.1.2): overrides by part name (lower case, leading slash)
    /// and defaults by extension. A damaged or missing one gives empty maps.
    pub fn content_types(&mut self) -> (HashMap<String, String>, HashMap<String, String>) {
        let (mut over, mut def) = (HashMap::new(), HashMap::new());
        let Ok(Some(xml)) = self.part("[Content_Types].xml") else {
            return (over, def);
        };
        let mut reader = NsReader::from_str(&xml);
        let mut clock = Clock::new(&self.limits);
        while let Ok(ev) = reader.read_event() {
            if clock.tick().is_err() {
                break;
            }
            match ev {
                Event::Start(e) | Event::Empty(e) => match e.local_name().as_ref() {
                    "Override" => {
                        if let (Some(n), Some(t)) = (attr(&e, "PartName"), attr(&e, "ContentType"))
                        {
                            over.insert(n.to_ascii_lowercase(), t);
                        }
                    }
                    "Default" => {
                        if let (Some(x), Some(t)) = (attr(&e, "Extension"), attr(&e, "ContentType"))
                        {
                            def.insert(x.to_ascii_lowercase(), t);
                        }
                    }
                    _ => {}
                },
                Event::Eof => break,
                _ => {}
            }
        }
        (over, def)
    }
}

/// Resolve a relationship target against the source part's folder ("../x", "/x", "x").
pub(crate) fn resolve_target(dir: &str, target: &str) -> String {
    let target = target.split('#').next().unwrap_or("");
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    percent_decode(&parts.join("/"))
}

pub(crate) fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |i: usize| b.get(i).and_then(|&c| (c as char).to_digit(16));
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        if c == b'%'
            && let (Some(h), Some(l)) = (hex(i + 1), hex(i + 2))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
            continue;
        }
        out.push(c);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// XML parts are UTF-8 or UTF-16 (Part 2, 8.1.4); a byte-order mark decides.
pub(crate) fn decode_text(bytes: Vec<u8>) -> String {
    let utf16 = |le: bool, b: &[u8]| -> String {
        let units = b.as_chunks::<2>().0.iter().map(|c| {
            let pair = [
                c.first().copied().unwrap_or(0),
                c.get(1).copied().unwrap_or(0),
            ];
            if le {
                u16::from_le_bytes(pair)
            } else {
                u16::from_be_bytes(pair)
            }
        });
        char::decode_utf16(units)
            .map(|r| r.unwrap_or('\u{FFFD}'))
            .collect()
    };
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(true, rest);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(false, rest);
    }
    let start = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };
    match String::from_utf8(bytes) {
        Ok(mut s) => {
            s.drain(..start);
            s
        }
        Err(e) => String::from_utf8_lossy(e.as_bytes().get(start..).unwrap_or(&[])).into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_resolve_against_the_part_folder() {
        assert_eq!(resolve_target("word", "media/a.png"), "word/media/a.png");
        assert_eq!(
            resolve_target("word", "../customXml/x.xml"),
            "customXml/x.xml"
        );
        assert_eq!(
            resolve_target("word", "/word/document.xml"),
            "word/document.xml"
        );
        assert_eq!(
            resolve_target("", "word/my%20doc.xml#frag"),
            "word/my doc.xml"
        );
        assert_eq!(
            resolve_target("word", "../../../../etc/passwd"),
            "etc/passwd"
        );
    }

    #[test]
    fn text_decoding_follows_the_byte_order_mark() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFab".to_vec()), "ab");
        assert_eq!(decode_text(vec![0xFF, 0xFE, b'a', 0, b'b', 0]), "ab");
        assert_eq!(decode_text(vec![0xFE, 0xFF, 0, b'a', 0]), "a");
        assert_eq!(decode_text(vec![b'a', 0xFF]), "a\u{FFFD}");
    }
}
