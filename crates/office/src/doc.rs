//! Word 97–2003 text, in logical story order (MS-DOC).
use crate::embedding::{EmbeddedReader, Objects};
use crate::{
    Document, Error, Limits,
    binary::{self, Fault, Result, line, required, slice, u16le, u32le},
    cfb::Compound,
    readers::Output,
    xml::Clock,
};
use std::{collections::HashSet, io::Read, ops::Range};

pub const VERSION: &str = "3";
const PIECES: usize = 1_000_000;
const RUNS: usize = 10_000_000;

pub fn read(input: impl Read, limits: &Limits) -> std::result::Result<Document, Error> {
    read_with(input, limits, None)
}

pub fn read_with(
    input: impl Read,
    limits: &Limits,
    access: Option<EmbeddedReader<'_>>,
) -> std::result::Result<Document, Error> {
    binary::read(input, limits, "doc", access, extract)
}

pub fn read_storage(
    cfb: &mut Compound<'_>,
    limits: &Limits,
    access: EmbeddedReader<'_>,
) -> std::result::Result<Document, Error> {
    binary::read_storage(cfb, limits, "doc", Some(access), extract)
}

struct Fib<'a> {
    table: &'static str,
    lengths: [usize; 7],
    pairs: &'a [u8],
}

impl<'a> Fib<'a> {
    fn read(word: &'a [u8]) -> Result<Self> {
        let ident = u16le(word, 0)?;
        let version = u16le(word, 2)?;
        if matches!(ident, 0xa5dc | 0xa5ec) && version < 0xc1 {
            return Err(Fault::bad(
                "unsupported Word binary version (before Word 97)",
            ));
        }
        if ident != 0xa5ec {
            return Err(Fault::bad("invalid Word FIB identifier"));
        }
        let flags = u16le(word, 10)?;
        if flags & 0x8100 != 0 {
            return Err(Fault::bad("password-protected Word file"));
        }
        let table = if flags & 0x200 == 0 {
            "0Table"
        } else {
            "1Table"
        };
        let lw = 34 + usize::from(u16le(word, 32)?) * 2;
        let longs = usize::from(u16le(word, lw)?);
        if longs < 11 {
            return Err(Fault::bad("invalid Word FIB story lengths"));
        }
        let pairs_at = lw + 2 + longs * 4;
        let pairs = slice(word, pairs_at + 2, usize::from(u16le(word, pairs_at)?) * 8)?;
        let new_at = pairs_at + 2 + pairs.len();
        if u16le(word, new_at)? > 0 {
            let version_new = u16le(word, new_at + 2)?;
            slice(word, new_at + 2, 2 * usize::from(u16le(word, new_at)?))?;
            if version_new != 0 && version_new < 0xc1 {
                return Err(Fault::bad("unsupported Word binary version (FibRgCswNew)"));
            }
        }
        let mut lengths = [0; 7];
        for (length, index) in lengths.iter_mut().zip([3, 4, 5, 7, 8, 9, 10]) {
            let n = u32le(word, lw + 2 + index * 4)?;
            if n > i32::MAX as u32 {
                return Err(Fault::bad("invalid Word story character count"));
            }
            *length = n as usize;
        }
        if pairs.len() < 34 * 8 {
            return Err(Fault::bad("short Word FIB offset table"));
        }
        Ok(Self {
            table,
            lengths,
            pairs,
        })
    }

    fn part<'b>(&self, table: &'b [u8], index: usize) -> Result<&'b [u8]> {
        if index * 8 >= self.pairs.len() {
            return Ok(&[]);
        }
        let len = u32le(self.pairs, index * 8 + 4)? as usize;
        if len == 0 {
            return Ok(&[]);
        }
        slice(table, u32le(self.pairs, index * 8)? as usize, len)
            .map_err(|e| e.context("Word table offset"))
    }
}

struct Piece<'a> {
    cp: usize,
    fc: usize,
    data: &'a [u8],
    compressed: bool,
}

fn piece_table<'a>(
    word: &'a [u8],
    mut clx: &[u8],
    total: usize,
    terminal: bool,
) -> Result<Vec<Piece<'a>>> {
    while clx.first() == Some(&1) {
        let length = usize::from(u16le(clx, 1)?);
        clx = clx
            .get(3 + length..)
            .ok_or_else(|| Fault::bad("short Word CLX properties"))?;
    }
    if clx.first() != Some(&2) {
        return Err(Fault::bad("missing Word piece table"));
    }
    let plc = slice(clx, 5, u32le(clx, 1)? as usize)?;
    let n = plc_count(plc, 8)?;
    if n > PIECES {
        return Err(Fault::Bound("pieces", PIECES));
    }
    if u32le(plc, 0)? != 0 || u32le(plc, 4 * n)? as usize != total {
        return Err(Fault::bad(
            "Word piece table character positions disagree with the story lengths",
        ));
    }
    let mut pieces = Vec::with_capacity(n);
    for (i, pcd) in plc[4 * (n + 1)..].as_chunks::<8>().0.iter().enumerate() {
        let cp = u32le(plc, 4 * i)? as usize;
        let end = u32le(plc, 4 * (i + 1))? as usize;
        if end <= cp || end > total {
            return Err(Fault::bad("invalid Word piece table character positions"));
        }
        let raw = u32le(pcd, 2)? as usize;
        let compressed = raw & 0x40000000 != 0;
        let width = if compressed { 1 } else { 2 };
        let fc = (raw & 0x3fffffff) / if compressed { 2 } else { 1 };
        if raw & 0x80000000 != 0 || (compressed && raw & 1 != 0) {
            return Err(Fault::bad("invalid Word piece offset"));
        }
        let data = slice(word, fc, (end - cp).saturating_mul(width))
            .map_err(|e| e.context("Word piece offset"))?;
        pieces.push(Piece {
            cp,
            fc,
            data,
            compressed,
        });
    }
    if terminal && units(&pieces, total - 1..total).next().map(|(_, _, u)| u) != Some(13) {
        return Err(Fault::bad("invalid Word terminal paragraph character"));
    }
    Ok(pieces)
}

fn compressed(b: u8) -> u16 {
    match b {
        0x82..=0x8c | 0x91..=0x9c | 0x9f => {
            crate::rtf_encoding::decode(1252, b).map_or(u16::from(b), |c| c as u16)
        }
        _ => u16::from(b),
    }
}

fn units<'a>(
    pieces: &'a [Piece<'a>],
    range: Range<usize>,
) -> impl Iterator<Item = (usize, usize, u16)> + 'a {
    let start = pieces
        .partition_point(|p| p.cp <= range.start)
        .saturating_sub(1);
    pieces[start..]
        .iter()
        .take_while(move |p| p.cp < range.end)
        .flat_map(move |p| {
            let width = if p.compressed { 1 } else { 2 };
            let first = range.start.saturating_sub(p.cp);
            let end = (range.end - p.cp).min(p.data.len() / width);
            (first..end).map(move |i| {
                let at = i * width;
                let u = if p.compressed {
                    compressed(p.data[at])
                } else {
                    u16::from_le_bytes([p.data[at], p.data[at + 1]])
                };
                (p.cp + i, p.fc + at, u)
            })
        })
}

fn plc_count(plc: &[u8], record_size: usize) -> Result<usize> {
    if plc.len() < 4 || !(plc.len() - 4).is_multiple_of(4 + record_size) {
        return Err(Fault::bad("invalid Word position table length"));
    }
    Ok((plc.len() - 4) / (4 + record_size))
}

#[derive(Clone, Copy, Default)]
struct Paragraph {
    style: usize,
    outline: Option<u8>,
    table: bool,
    depth: u32,
    row: bool,
    inner_cell: bool,
}

fn sprms(
    mut bytes: &[u8],
    para: &mut Paragraph,
    huge: &mut dyn FnMut(usize, &mut Paragraph) -> Result<()>,
) -> Result<()> {
    while bytes.len() >= 2 {
        let op = u16le(bytes, 0)?;
        bytes = &bytes[2..];
        let (skip, size) = match op >> 13 {
            0 | 1 => (0, 1),
            2 | 4 | 5 => (0, 2),
            3 => (0, 4),
            7 => (0, 3),
            _ if matches!(op, 0xd606 | 0xd608) => {
                (2, usize::from(u16le(bytes, 0)?).saturating_sub(1))
            }
            _ => (
                1,
                usize::from(
                    *bytes
                        .first()
                        .ok_or_else(|| Fault::bad("short Word sprm operand"))?,
                ),
            ),
        };
        let size = if op == 0xc615 && size == 255 {
            let del = usize::from(slice(bytes, 1, 1)?[0]);
            let add = usize::from(slice(bytes, 2 + 4 * del, 1)?[0]);
            2 + 4 * del + 3 * add
        } else {
            size
        };
        let operand = slice(bytes, skip, size)?;
        match op {
            0x4600 => para.style = usize::from(u16le(operand, 0)?),
            0x2416 => para.table = operand[0] != 0,
            0x2417 | 0x244c => para.row = operand[0] != 0,
            0x244b => para.inner_cell = operand[0] != 0,
            0x2640 => para.outline = Some(operand[0]),
            0x6649 => para.depth = u32le(operand, 0)?,
            0x6646 | 0x6645 => huge(u32le(operand, 0)? as usize, para)?,
            _ => {}
        }
        bytes = &bytes[skip + size..];
    }
    if bytes.iter().any(|&b| b != 0) {
        return Err(Fault::bad("short Word sprm opcode"));
    }
    Ok(())
}

struct Style {
    builtin: u16,
    base: usize,
    outline: Option<u8>,
}

fn styles(mut sheet: &[u8]) -> Result<Vec<Option<Style>>> {
    if sheet.is_empty() {
        return Ok(Vec::new());
    }
    let info = slice(sheet, 2, usize::from(u16le(sheet, 0)?))?;
    let n = usize::from(u16le(info, 0)?);
    let base_len = usize::from(u16le(info, 2)?);
    sheet = &sheet[2 + info.len()..];
    if n > 0xfff || base_len < 6 {
        return Err(Fault::bad("invalid Word style table"));
    }
    let mut styles = Vec::with_capacity(n);
    for _ in 0..n {
        let data = slice(sheet, 2, usize::from(u16le(sheet, 0)?))?;
        sheet = &sheet[2 + data.len()..];
        if data.is_empty() || u16le(data, 2)? & 15 != 1 {
            styles.push(None);
            continue;
        }
        let builtin = u16le(data, 0)? & 0xfff;
        let base = usize::from(u16le(data, 2)? >> 4);
        let mut para = Paragraph::default();
        if u16le(data, 4)? & 15 != 0 {
            let props_at = base_len + 4 + 2 * usize::from(u16le(data, base_len)?);
            let props = slice(data, props_at + 2, usize::from(u16le(data, props_at)?))?;
            if props.len() >= 2 {
                sprms(&props[2..], &mut para, &mut |_, _| Ok(()))?;
            }
        }
        styles.push(Some(Style {
            builtin,
            base,
            outline: para.outline,
        }));
    }
    Ok(styles)
}

struct Run {
    start: usize,
    end: usize,
    props: Paragraph,
}

fn paragraphs(
    word: &[u8],
    plc: &[u8],
    cfb: &mut Compound<'_>,
    clock: &mut Clock,
) -> Result<Vec<Run>> {
    if plc.is_empty() {
        return Ok(Vec::new());
    }
    let n = plc_count(plc, 4)?;
    let mut runs: Vec<Run> = Vec::new();
    let mut data_stream = None;
    let mut huge = |offset, para: &mut Paragraph| {
        if data_stream.is_none() {
            data_stream = Some(required(cfb, "Data")?);
        }
        let data = data_stream
            .as_deref()
            .ok_or_else(|| Fault::bad("missing Word Data stream"))?;
        let bytes = slice(data, offset + 2, usize::from(u16le(data, offset)?))?;
        sprms(bytes, para, &mut |_, _| {
            Err(Fault::bad("nested Word huge PAPX"))
        })
    };
    for (i, pn) in plc[4 * (n + 1)..].as_chunks::<4>().0.iter().enumerate() {
        clock.tick().map_err(|_| Fault::Time)?;
        let page_at = ((u32le(pn, 0)? & 0x3fffff) as usize).saturating_mul(512);
        let page = slice(word, page_at, 512).map_err(|e| e.context("Word PAPX FKP page"))?;
        let count = usize::from(page[511]);
        let bx = 4 * (count + 1);
        let first_props = bx + 13 * count;
        if first_props > 511 || count == 0 {
            return Err(Fault::bad("invalid Word PAPX FKP count"));
        }
        if runs.len() + count > RUNS {
            return Err(Fault::Bound("runs", RUNS));
        }
        let bte_start = u32le(plc, 4 * i)? as usize;
        let bte_end = u32le(plc, 4 * (i + 1))? as usize;
        if bte_start >= bte_end {
            return Err(Fault::bad("invalid Word PAPX FKP BTE positions"));
        }
        for j in 0..count {
            let start = u32le(page, 4 * j)? as usize;
            let end = u32le(page, 4 * (j + 1))? as usize;
            if start > end || end > word.len() || runs.last().is_some_and(|p| p.end > start) {
                return Err(Fault::bad("invalid or overlapping Word PAPX FKP positions"));
            }
            let at = usize::from(page[bx + 13 * j]) * 2;
            let mut props = Paragraph::default();
            if at != 0 {
                if at < first_props || at >= 511 {
                    return Err(Fault::bad("invalid Word PAPX FKP properties offset"));
                }
                let (offset, count) = if page[at] == 0 {
                    (at + 2, usize::from(page[at + 1]) * 2)
                } else {
                    (at + 1, usize::from(page[at]) * 2 - 1)
                };
                let papx = slice(&page[..511], offset, count)?;
                props.style = usize::from(u16le(papx, 0)?);
                sprms(&papx[2..], &mut props, &mut huge)?;
            }
            runs.push(Run { start, end, props });
        }
    }
    Ok(runs)
}

struct Stories<'a> {
    pieces: Vec<Piece<'a>>,
    runs: Vec<Run>,
    styles: Vec<Option<Style>>,
    custom_marks: HashSet<usize>,
    clock: Clock,
    max: usize,
}

impl Stories<'_> {
    fn paragraph(&self, fc: usize) -> Paragraph {
        let at = self.runs.partition_point(|r| r.end <= fc);
        self.runs
            .get(at)
            .filter(|r| r.start <= fc)
            .map(|r| r.props)
            .unwrap_or_default()
    }

    fn heading(&self, para: Paragraph) -> Option<u8> {
        let style = self.styles.get(para.style).and_then(Option::as_ref);
        if let Some(style) = style
            && (1..=9).contains(&style.builtin)
        {
            return Some(style.builtin.min(6) as u8);
        }
        let mut outline = para.outline;
        let mut id = para.style;
        for _ in 0..self.styles.len() {
            if outline.is_some() {
                break;
            }
            let Some(style) = self.styles.get(id).and_then(Option::as_ref) else {
                break;
            };
            outline = style.outline;
            id = style.base;
        }
        outline.filter(|&n| n < 6).map(|n| n + 1)
    }

    fn render(&mut self, range: Range<usize>, out: &mut Output) -> Result<()> {
        let mut input = units(&self.pieces, range).peekable();
        let mut fields = Vec::new();
        let mut hidden = 0usize;
        let mut paragraph = String::new();
        let mut row = String::new();
        let mut cell = String::new();
        let mut row_heading = None;
        let mut last_fc = 0;
        let room_bytes = self.max.saturating_mul(4).saturating_add(16);
        while let Some((cp, fc, unit)) = input.next() {
            self.clock.tick().map_err(|_| Fault::Time)?;
            match unit {
                0x13 => {
                    fields.push(false);
                    hidden += 1;
                    continue;
                }
                0x14 => {
                    if let Some(show) = fields.last_mut()
                        && !*show
                    {
                        *show = true;
                        hidden -= 1;
                    }
                    continue;
                }
                0x15 => {
                    if fields.pop() == Some(false) {
                        hidden -= 1;
                    }
                    continue;
                }
                _ if hidden != 0 || self.custom_marks.contains(&cp) => continue,
                _ => {}
            }
            last_fc = fc;
            if matches!(unit, 7 | 11 | 12 | 13) {
                let para = self.paragraph(fc);
                let heading = self.heading(para);
                if unit == 11 || unit == 12 || para.depth > 1 || (unit != 7 && !para.table) {
                    if !row.is_empty() || !cell.is_empty() {
                        join(&mut row, &cell, '\t');
                        line(out, &row, row_heading.take());
                        row.clear();
                        cell.clear();
                    }
                    line(out, &paragraph, heading);
                } else {
                    let has_text = !paragraph.trim().is_empty();
                    if row_heading.is_none() && row.is_empty() && cell.is_empty() && has_text {
                        row_heading = heading;
                    }
                    join(&mut cell, &paragraph, ' ');
                    if unit == 7 || para.row || para.inner_cell {
                        join(&mut row, &cell, '\t');
                        cell.clear();
                    }
                    if para.row {
                        line(out, &row, row_heading.take());
                        row.clear();
                    }
                }
                paragraph.clear();
            } else {
                let mut value = u32::from(unit);
                if (0xd800..=0xdbff).contains(&unit)
                    && let Some(&(_, _, low)) = input.peek()
                    && (0xdc00..=0xdfff).contains(&low)
                {
                    input.next();
                    value = 0x10000 + ((value - 0xd800) << 10) + u32::from(low - 0xdc00);
                }
                match unit {
                    0x1e => paragraph.push('-'),
                    0x09 => {
                        if !paragraph.is_empty() && paragraph.len() <= room_bytes {
                            paragraph.push('\t');
                        }
                    }
                    0..=0x1f => {}
                    _ => {
                        let c = char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER);
                        if c != ' ' || (!paragraph.is_empty() && paragraph.len() <= room_bytes) {
                            paragraph.push(c);
                        }
                    }
                }
            }
            // A long paragraph need not be buffered after its prefix fills the output.
            if row.len() + cell.len() > room_bytes
                || (paragraph.len() > room_bytes && !paragraph.ends_with([' ', '\t']))
            {
                join(&mut cell, &paragraph, ' ');
                join(&mut row, &cell, '\t');
                line(
                    out,
                    &row,
                    row_heading.or_else(|| self.heading(self.paragraph(fc))),
                );
            }
            if out.cut {
                return Ok(());
            }
        }
        if row.is_empty() && cell.is_empty() {
            line(out, &paragraph, self.heading(self.paragraph(last_fc)));
        } else {
            join(&mut cell, &paragraph, ' ');
            join(&mut row, &cell, '\t');
            line(out, &row, row_heading);
        }
        Ok(())
    }
}

fn join(out: &mut String, value: &str, sep: char) {
    let value = value.trim();
    if !value.is_empty() {
        if !out.is_empty() {
            out.push(sep);
        }
        out.push_str(value);
    }
}

fn story_ranges(
    plc: &[u8],
    base: usize,
    len: usize,
    item: usize,
    skip: usize,
) -> Result<Vec<Range<usize>>> {
    let n = plc_count(plc, item)?;
    let mut ranges = Vec::new();
    for i in 0..n {
        let start = u32le(plc, i * 4)? as usize;
        // The final CP is a sentinel. Text reaches the story's end if there is no dummy range.
        let end = if i + 1 == n {
            len
        } else {
            u32le(plc, (i + 1) * 4)? as usize
        };
        if start > end || end > len {
            return Err(Fault::bad("Word story character positions outside story"));
        }
        if i >= skip && start < end {
            ranges.push(base + start..base + end);
        }
    }
    Ok(ranges)
}

fn custom_refs(
    plc: &[u8],
    base: usize,
    length: usize,
    notes: &[Range<usize>],
    marks: &mut HashSet<usize>,
) -> Result<()> {
    if plc.is_empty() {
        return Ok(());
    }
    let n = plc_count(plc, 2)?;
    for (i, value) in plc[4 * (n + 1)..].as_chunks::<2>().0.iter().enumerate() {
        let cp = u32le(plc, i * 4)? as usize;
        if cp >= length {
            return Err(Fault::bad("Word note reference position outside body"));
        }
        if *value == [0, 0] {
            marks.insert(cp);
            if let Some(range) = notes.get(i) {
                marks.insert(range.start.max(base));
            }
        }
    }
    Ok(())
}

fn extract(
    cfb: &mut Compound<'_>,
    out: &mut Output,
    limits: &Limits,
    embeds: &mut Objects<'_>,
) -> Result<()> {
    let word = required(cfb, "WordDocument")?;
    let fib = Fib::read(&word)?;
    let table = required(cfb, fib.table)?;
    let mut starts = [0usize; 8];
    for (i, n) in fib.lengths.into_iter().enumerate() {
        starts[i + 1] = starts[i]
            .checked_add(n)
            .ok_or_else(|| Fault::bad("Word story size overflow"))?;
    }
    let terminal = starts[7] > starts[1];
    let total = starts[7]
        .checked_add(usize::from(terminal))
        .ok_or_else(|| Fault::bad("Word story size overflow"))?;
    if total > i32::MAX as usize {
        return Err(Fault::bad("Word story character count out of range"));
    }
    let pieces = piece_table(&word, fib.part(&table, 33)?, total, terminal)?;
    let papx = fib.part(&table, 13)?;
    let mut clock = Clock::new(limits);
    let runs = paragraphs(&word, papx, cfb, &mut clock)?;
    let mut stories = Stories {
        pieces,
        runs,
        styles: styles(fib.part(&table, 1)?)?,
        clock,
        custom_marks: HashSet::new(),
        max: limits.max_chars,
    };
    let mut ordered = Vec::new();
    for (index, plc, item, skip, refs) in [
        (1, 3, 0, 0, 2),
        (4, 47, 0, 0, 46),
        (2, 11, 0, 6, 0),
        (3, 5, 0, 0, 0),
        (5, 56, 22, 0, 0),
    ] {
        let len = fib.lengths[index];
        let ranges = if len == 0 {
            Vec::new()
        } else {
            let plc = fib.part(&table, plc)?;
            story_ranges(plc, starts[index], len, item, skip)?
        };
        if refs != 0 {
            custom_refs(
                fib.part(&table, refs)?,
                starts[index],
                starts[1],
                &ranges,
                &mut stories.custom_marks,
            )?;
        }
        ordered.push((index, ranges));
    }
    stories.render(0..starts[1], out)?;
    if embeds.access.is_some()
        && let Some(pool) = cfb.storage(cfb.root(), "ObjectPool")
    {
        let mut storages: Vec<_> = cfb
            .storages(pool)
            .filter_map(|name| {
                let number = name.strip_prefix('_')?.parse::<u32>().ok()?;
                Some((number, name))
            })
            .collect();
        storages.sort();
        for (_, name) in storages {
            let Some(storage) = cfb.storage(pool, &name) else {
                continue;
            };
            embeds
                .read(name, out, |a, room| {
                    a.reader.storage(cfb, storage, a.level, room)
                })
                .map_err(binary::embed_error)?;
        }
    }
    let mut headers = HashSet::new();
    for (index, ranges) in ordered {
        for range in ranges {
            if out.cut {
                return Ok(());
            }
            if index == 2 {
                let mut header = Output::new(limits.max_chars);
                stories.render(range, &mut header)?;
                if header.text.is_empty() && !header.cut {
                    continue;
                }
                if !header.cut && !headers.insert(header.text.clone()) {
                    continue;
                }
                if !out.text.is_empty() && !header.text.is_empty() {
                    out.push("\n");
                }
                out.append(&header);
                out.marks.truncate(binary::MARKS + 1);
            } else {
                stories.render(range, out)?;
            }
        }
    }
    Ok(())
}
