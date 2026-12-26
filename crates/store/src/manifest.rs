use crate::{
    Error, Options, Result,
    codec::{self, Cursor},
};
use std::collections::{BTreeMap, BTreeSet};
const MAGIC: &[u8] = b"JSCOM001";
pub const FORM: u32 = 2;
pub(crate) const DEEPEST: u32 = 63;
#[derive(Clone, Debug)]
pub(crate) struct FileSpec {
    pub name: String,
    pub length: u64,
}
/// A table file as its commit names it: its level, and what the file holds.
#[derive(Clone, Debug)]
pub(crate) struct Run {
    pub file: FileSpec,
    pub level: u32,
    pub entries: u64,
    pub deletions: u64,
    pub first: Vec<u8>,
    pub last: Vec<u8>,
}
impl Run {
    pub fn covers(&self, key: &[u8]) -> bool {
        self.first.as_slice() <= key && key <= self.last.as_slice()
    }
    pub fn overlaps(&self, first: &[u8], last: &[u8]) -> bool {
        self.first.as_slice() <= last && first <= self.last.as_slice()
    }
    /// Half or more of its entries are deletions.
    pub fn mostly_deletions(&self) -> bool {
        self.deletions > 0 && self.deletions >= self.entries - self.deletions
    }
}
#[derive(Clone, Debug)]
pub(crate) struct Records {
    pub file: FileSpec,
    pub dead: u64,
}
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub file: FileSpec,
    pub length: u64,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Manifest {
    pub number: u64,
    pub runs: Vec<Run>,
    pub records: Vec<Records>,
    pub pieces: BTreeMap<String, Piece>,
}
pub(crate) fn commit_name(n: u64) -> String {
    format!("commit-{n:020}")
}
pub(crate) fn lock_name(n: u64) -> String {
    format!("pin-{n:020}")
}
pub(crate) fn number(n: &str) -> Option<u64> {
    let s = n.strip_prefix("commit-")?;
    if s.len() != 20 {
        return None;
    }
    s.parse().ok()
}
fn count(c: &mut Cursor<'_>, o: &Options) -> Result<usize> {
    let n = c.u32()? as usize;
    if n > o.max_files || n > c.bytes.len().saturating_sub(c.pos) / 12 {
        return Err(Error::damage("manifest file count"));
    }
    Ok(n)
}
fn file(c: &mut Cursor<'_>, prefix: &str, o: &Options) -> Result<FileSpec> {
    let name = c.string()?;
    let length = c.u64()?;
    if !name.starts_with(prefix)
        || name.len() > 80
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || length > o.max_file_bytes
    {
        return Err(Error::damage("manifest filename or length"));
    }
    Ok(FileSpec { name, length })
}
fn putfile(out: &mut Vec<u8>, f: &FileSpec) -> Result<()> {
    codec::sized(out, f.name.as_bytes())?;
    out.extend_from_slice(&f.length.to_le_bytes());
    Ok(())
}
impl Manifest {
    /// The table files of one level, in the list's order.
    pub fn level(&self, level: u32) -> &[Run] {
        let start = self.runs.partition_point(|r| r.level < level);
        let end = self.runs.partition_point(|r| r.level <= level);
        &self.runs[start..end]
    }
    pub fn deepest(&self) -> u32 {
        self.runs.last().map_or(0, |r| r.level)
    }
    /// Level order; level 0 keeps its order of age, every other level is ordered by key.
    pub fn order_runs(&mut self) {
        self.runs.sort_by(|a, b| {
            a.level.cmp(&b.level).then_with(|| {
                if a.level == 0 {
                    std::cmp::Ordering::Equal
                } else {
                    a.first.cmp(&b.first)
                }
            })
        });
    }
    pub fn files(&self) -> impl Iterator<Item = &FileSpec> {
        self.runs
            .iter()
            .map(|r| &r.file)
            .chain(self.records.iter().map(|r| &r.file))
            .chain(self.pieces.values().map(|p| &p.file))
    }
    pub fn encode(&self, o: &Options) -> Result<Vec<u8>> {
        if self.files().count() > o.max_files {
            return Err(Error::usage("too many store files"));
        }
        let mut b = codec::header(MAGIC, FORM);
        b.extend_from_slice(&self.number.to_le_bytes());
        b.extend_from_slice(&(self.runs.len() as u32).to_le_bytes());
        for r in &self.runs {
            putfile(&mut b, &r.file)?;
            b.extend_from_slice(&r.level.to_le_bytes());
            b.extend_from_slice(&r.entries.to_le_bytes());
            b.extend_from_slice(&r.deletions.to_le_bytes());
            codec::sized(&mut b, &r.first)?;
            codec::sized(&mut b, &r.last)?;
        }
        b.extend_from_slice(&(self.records.len() as u32).to_le_bytes());
        for r in &self.records {
            putfile(&mut b, &r.file)?;
            b.extend_from_slice(&r.dead.to_le_bytes());
        }
        b.extend_from_slice(&(self.pieces.len() as u32).to_le_bytes());
        for (n, p) in &self.pieces {
            codec::sized(&mut b, n.as_bytes())?;
            putfile(&mut b, &p.file)?;
            b.extend_from_slice(&p.length.to_le_bytes());
        }
        let b = codec::seal(b);
        if b.len() > o.max_manifest_bytes {
            return Err(Error::usage("commit list exceeds bound"));
        }
        Ok(b)
    }
    pub fn decode(b: &[u8], expected: u64, o: &Options, verify: bool) -> Result<Self> {
        let mut c = Cursor::new(codec::checked(b, verify)?, o.max_item_bytes);
        c.form(MAGIC, FORM)?;
        let number = c.u64()?;
        if number != expected {
            return Err(Error::damage("commit number mismatch"));
        }
        let mut m = Self {
            number,
            ..Self::default()
        };
        for _ in 0..count(&mut c, o)? {
            let file = file(&mut c, "run-", o)?;
            let level = c.u32()?;
            let entries = c.u64()?;
            let deletions = c.u64()?;
            let first = c.sized()?.to_vec();
            let last = c.sized()?.to_vec();
            let before = m.runs.last();
            if level > DEEPEST
                || entries == 0
                || deletions > entries
                || first > last
                || before.is_some_and(|b| {
                    b.level > level || (level > 0 && b.level == level && b.last >= first)
                })
            {
                return Err(Error::damage("table file in the commit list"));
            }
            m.runs.push(Run {
                file,
                level,
                entries,
                deletions,
                first,
                last,
            });
        }
        for _ in 0..count(&mut c, o)? {
            let file = file(&mut c, "rec-", o)?;
            let dead = c.u64()?;
            if dead > file.length {
                return Err(Error::damage("record dead length"));
            }
            m.records.push(Records { file, dead });
        }
        for _ in 0..count(&mut c, o)? {
            let name = c.string()?;
            if !piece_name(&name) {
                return Err(Error::damage("piece name"));
            }
            let file = file(&mut c, "piece-", o)?;
            let length = c.u64()?;
            if length > o.max_file_bytes
                || length > file.length
                || m.pieces.insert(name, Piece { file, length }).is_some()
            {
                return Err(Error::damage("piece length or duplicate"));
            }
        }
        c.done()?;
        let mut names = BTreeSet::new();
        for f in m.files() {
            if !names.insert(&f.name) {
                return Err(Error::damage("file named twice"));
            }
        }
        if names.len() > o.max_files {
            return Err(Error::damage("too many files"));
        }
        Ok(m)
    }
}
pub(crate) fn piece_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && n.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
