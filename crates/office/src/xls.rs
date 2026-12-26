//! BIFF8 workbook text (MS-XLS). Only stored cell results and sheet text are read.
use crate::embedding::{EmbeddedReader, Objects};
use crate::{
    Document, Error, Limits,
    binary::{self, Fault, Result, line, required, slice, u16le, u32le, u64le, wide},
    cfb::Compound,
    format,
    readers::Output,
    xlsx::header,
    xml::Clock,
};
use std::{collections::HashMap, io::Read};

pub const VERSION: &str = "3";
pub(crate) const STRINGS: usize = 1_000_000;
const RECORDS: usize = 10_000_000;
pub(crate) const BOF: u16 = 0x0809;
pub(crate) const EOF: u16 = 0x000a;
pub(crate) const CONTINUE: u16 = 0x003c;

pub fn read(input: impl Read, limits: &Limits) -> std::result::Result<Document, Error> {
    read_with(input, limits, None)
}

pub fn read_with(
    input: impl Read,
    limits: &Limits,
    access: Option<EmbeddedReader<'_>>,
) -> std::result::Result<Document, Error> {
    binary::read(input, limits, "xls", access, extract)
}

pub fn read_storage(
    cfb: &mut Compound<'_>,
    limits: &Limits,
    access: EmbeddedReader<'_>,
) -> std::result::Result<Document, Error> {
    binary::read_storage(cfb, limits, "xls", Some(access), extract)
}

pub(crate) struct Records<'a> {
    pub(crate) rest: &'a [u8],
    pub(crate) count: &'a mut usize,
    pub(crate) clock: &'a mut Clock,
}
impl<'a> Records<'a> {
    pub(crate) fn next(&mut self) -> Result<(u16, &'a [u8])> {
        let kind = u16le(self.rest, 0)?;
        let data = slice(self.rest, 4, usize::from(u16le(self.rest, 2)?))?;
        if *self.count == RECORDS {
            return Err(Fault::Bound("records", RECORDS));
        }
        *self.count += 1;
        self.clock.tick().map_err(|_| Fault::Time)?;
        self.rest = &self.rest[4 + data.len()..];
        Ok((kind, data))
    }

    fn peek(&self) -> Option<u16> {
        u16le(self.rest, 0).ok()
    }
}

pub(crate) fn bof(kind: u16, data: &[u8]) -> Result<u16> {
    if kind != BOF {
        return Err(Fault::bad("invalid Excel BOF record"));
    }
    if u16le(data, 0)? != 0x0600 {
        return Err(Fault::bad(
            "unsupported Excel binary version (expected BIFF8)",
        ));
    }
    u16le(data, 2)
}

/// Structural bytes continue without a flag. A continued character array begins each new
/// record with its width flag. Collect UTF-16 units so a surrogate pair can straddle records.
pub(crate) struct Continued<'a, 'b> {
    pub(crate) data: &'a [u8],
    pub(crate) records: Option<&'b mut Records<'a>>,
}
impl<'a> Continued<'a, '_> {
    fn next_part(&mut self) -> Result<()> {
        let records = self
            .records
            .as_mut()
            .filter(|r| r.peek() == Some(CONTINUE))
            .ok_or_else(|| Fault::bad("missing Excel string continuation"))?;
        self.data = records.next()?.1;
        Ok(())
    }

    pub(crate) fn byte(&mut self) -> Result<u8> {
        while self.data.is_empty() {
            self.next_part()?;
        }
        let (&value, rest) = self
            .data
            .split_first()
            .ok_or_else(|| Fault::bad("short Excel byte string"))?;
        self.data = rest;
        Ok(value)
    }

    pub(crate) fn uint<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        for b in &mut bytes {
            *b = self.byte()?;
        }
        Ok(bytes)
    }

    pub(crate) fn skip(&mut self, mut count: usize) -> Result<()> {
        while count > 0 {
            if self.data.is_empty() {
                self.next_part()?;
            }
            let take = count.min(self.data.len());
            self.data = &self.data[take..];
            count -= take;
        }
        Ok(())
    }

    pub(crate) fn chars(&mut self, mut count: usize, mut high: bool) -> Result<String> {
        let mut units = Vec::with_capacity(count);
        while count > 0 {
            if self.data.is_empty() {
                self.next_part()?;
                high = self.byte()? & 1 != 0;
                continue;
            }
            let width = if high { 2 } else { 1 };
            let chunk = count.min(self.data.len() / width);
            if chunk == 0 {
                return Err(Fault::bad("partial UTF-16 code unit in Excel CONTINUE"));
            }
            let (bytes, rest) = self.data.split_at(chunk * width);
            self.data = rest;
            count -= chunk;
            if high {
                units.extend(wide(bytes));
            } else {
                units.extend(bytes.iter().copied().map(u16::from));
            }
        }
        Ok(String::from_utf16_lossy(&units))
    }

    fn string(&mut self, short: bool, rich: bool) -> Result<String> {
        let len = if short {
            usize::from(self.byte()?)
        } else {
            usize::from(u16::from_le_bytes(self.uint()?))
        };
        let flags = self.byte()?;
        let runs = if rich && flags & 8 != 0 {
            usize::from(u16::from_le_bytes(self.uint()?))
        } else {
            0
        };
        let phonetic = if rich && flags & 4 != 0 {
            u32::from_le_bytes(self.uint()?) as usize
        } else {
            0
        };
        let value = self.chars(len, flags & 1 != 0)?;
        self.skip(runs * 4)?;
        self.skip(phonetic)?;
        Ok(value)
    }
}

pub(crate) fn string(data: &[u8], short: bool) -> Result<String> {
    Continued {
        data,
        records: None,
    }
    .string(short, false)
}

fn shared<'a>(data: &'a [u8], records: &mut Records<'a>) -> Result<Vec<String>> {
    let n = u32le(data, 4)? as usize;
    if n > STRINGS {
        return Err(Fault::Bound("strings", STRINGS));
    }
    let mut input = Continued {
        data: &data[8..],
        records: Some(records),
    };
    (0..n).map(|_| input.string(false, true)).collect()
}

struct Sheet {
    name: String,
    offset: usize,
    kind: u8,
}

#[derive(Default)]
struct Workbook {
    sheets: Vec<Sheet>,
    xfs: Vec<u16>,
    formats: HashMap<u16, String>,
    shared: Vec<String>,
    epoch: bool,
}

impl Workbook {
    fn read(records: &mut Records<'_>) -> Result<Self> {
        let (kind, data) = records.next()?;
        if bof(kind, data)? != 5 {
            return Err(Fault::bad("invalid Excel workbook globals BOF"));
        }
        let mut wb = Self::default();
        loop {
            let (kind, data) = records.next()?;
            match kind {
                EOF => return Ok(wb),
                0x002f => return Err(Fault::bad("password-protected Excel workbook (FILEPASS)")),
                0x0085 => wb.sheets.push(Sheet {
                    offset: u32le(data, 0)? as usize,
                    kind: slice(data, 5, 1)?[0],
                    name: string(&data[6..], true)?,
                }),
                0x00e0 => wb.xfs.push(u16le(data, 2)?),
                0x041e => {
                    let id = u16le(data, 0)?;
                    let code = string(&data[2..], false)?;
                    if format::limit(&code).is_none() {
                        wb.formats.insert(id, code);
                    }
                }
                0x0022 => wb.epoch = u16le(data, 0)? == 1,
                0x00fc => wb.shared = shared(data, records)?,
                _ => {}
            }
        }
    }

    fn format(&self, xf: u16) -> &str {
        if let Some(id) = self.xfs.get(usize::from(xf)) {
            self.formats
                .get(id)
                .map(String::as_str)
                .unwrap_or_else(|| format::builtin(u32::from(*id)))
        } else {
            "General"
        }
    }
}

fn rk(raw: u32) -> f64 {
    let value = if raw & 2 != 0 {
        f64::from((raw as i32) >> 2)
    } else {
        f64::from_bits(u64::from(raw & !3) << 32)
    };
    if raw & 1 == 0 { value } else { value / 100.0 }
}

fn boolean_error(value: u8, is_error: bool) -> &'static str {
    if !is_error {
        return if value == 0 { "FALSE" } else { "TRUE" };
    }
    match value {
        0x00 => "#NULL!",
        0x07 => "#DIV/0!",
        0x0f => "#VALUE!",
        0x17 => "#REF!",
        0x1d => "#NAME?",
        0x24 => "#NUM!",
        0x2a => "#N/A",
        0x2b => "#GETTING_DATA",
        _ => "#ERROR!",
    }
}

pub(crate) enum Value {
    None,
    Number(f64),
    Shared(u32),
    Text(String),
    Literal(&'static str),
}

pub(crate) struct Cell {
    /// Row times 256 and column, both from 0.
    pub(crate) key: u32,
    pub(crate) xf: u16,
    pub(crate) value: Value,
}

fn cached<'a>(data: &'a [u8], records: &mut Records<'a>) -> Result<Value> {
    if u16le(data, 12)? != 0xffff {
        return Ok(Value::Number(f64::from_bits(u64le(data, 6)?)));
    }
    match data[6] {
        0 => {
            while matches!(records.peek(), Some(0x04bc | 0x0221 | 0x0236)) {
                records.next()?;
            }
            let (kind, raw) = records.next()?;
            if kind != 0x0207 {
                return Err(Fault::bad("missing Excel cached formula STRING record"));
            }
            Ok(Value::Text(
                Continued {
                    data: raw,
                    records: Some(records),
                }
                .string(false, false)?,
            ))
        }
        1 | 2 => Ok(Value::Literal(boolean_error(data[8], data[6] == 2))),
        3 => Ok(Value::None),
        _ => Err(Fault::bad("invalid Excel formula cache type")),
    }
}

pub(crate) fn cells_from<'a>(
    kind: u16,
    data: &'a [u8],
    records: &mut Records<'a>,
    cells: &mut Vec<Cell>,
) -> Result<()> {
    let row = u32::from(u16le(data, 0)?);
    let first = u32::from(u16le(data, 2)?);
    if first > 255 {
        return Err(Fault::bad("Excel cell column out of range"));
    }
    if kind == 0x00bd {
        if data.len() < 12 || !(data.len() - 6).is_multiple_of(6) {
            return Err(Fault::bad("invalid Excel MULRK record length"));
        }
        let last = u32::from(u16le(data, data.len() - 2)?);
        if last > 255 || last < first || (last - first + 1) as usize != (data.len() - 6) / 6 {
            return Err(Fault::bad("invalid Excel MULRK column range"));
        }
        for (col, raw) in (first..=last).zip(data[4..data.len() - 2].as_chunks::<6>().0) {
            cells.push(Cell {
                key: row * 256 + col,
                xf: u16le(raw, 0)?,
                value: Value::Number(rk(u32le(raw, 2)?)),
            });
        }
        return Ok(());
    }
    let xf = u16le(data, 4)?;
    let value = match kind {
        0x00fd => Value::Shared(u32le(data, 6)?),
        0x0204 | 0x00d6 => Value::Text(
            Continued {
                data: &data[6..],
                records: Some(records),
            }
            .string(false, false)?,
        ),
        0x0203 => Value::Number(f64::from_bits(u64le(data, 6)?)),
        0x027e => Value::Number(rk(u32le(data, 6)?)),
        0x0205 => {
            let bytes = slice(data, 6, 2)?;
            Value::Literal(boolean_error(bytes[0], bytes[1] != 0))
        }
        0x0006 => cached(data, records)?,
        _ => return Err(Fault::bad("invalid Excel cell record type")),
    };
    cells.push(Cell {
        key: row * 256 + first,
        xf,
        value,
    });
    Ok(())
}

#[derive(Default)]
struct Worksheet {
    cells: Vec<Cell>,
    notes: Vec<u16>,
    objects: Vec<(u16, u16, String)>,
    headers: [String; 2],
    embedded: Vec<u32>,
}

impl Worksheet {
    fn read(records: &mut Records<'_>) -> Result<Option<Self>> {
        let mut sheet = Self::default();
        let mut nested = 0usize;
        let mut object = None;
        let mut dialog = false;
        loop {
            let (kind, data) = records.next()?;
            match kind {
                BOF => nested += 1,
                EOF if nested == 0 => return Ok((!dialog).then_some(sheet)),
                EOF => nested -= 1,
                _ if nested != 0 || dialog => {}
                0x0081 => dialog = u16le(data, 0)? & 0x10 != 0,
                0x00fd | 0x0204 | 0x00d6 | 0x0203 | 0x027e | 0x00bd | 0x0205 | 0x0006 => {
                    cells_from(kind, data, records, &mut sheet.cells)?;
                }
                0x0014 | 0x0015 => {
                    if !data.is_empty() {
                        sheet.headers[usize::from(kind - 0x14)] = header(&string(data, false)?);
                    }
                }
                0x001c => sheet.notes.push(u16le(data, 6)?),
                0x005d => {
                    if let Some(id) = picture_storage(data) {
                        sheet.embedded.push(id);
                    }
                    object = if u16le(data, 0)? == 0x15 {
                        Some((u16le(data, 6)?, u16le(data, 4)?))
                    } else {
                        None
                    };
                }
                0x01b6 => {
                    let len = usize::from(u16le(data, 10)?);
                    let mut input = Continued {
                        data: &[],
                        records: Some(records),
                    };
                    let text = input.chars(len, false)?;
                    input.skip(usize::from(u16le(data, 12)?))?;
                    if let Some((id, kind)) = object.take() {
                        sheet.objects.push((id, kind, text));
                    }
                }
                _ => {}
            }
        }
    }

    fn emit(self, wb: &Workbook, out: &mut Output, max: usize, sheet: (usize, usize)) {
        let emit_row =
            |out: &mut Output, text: &str, row: u32, spans: &mut Vec<(u32, usize, usize)>| {
                let at = out.text.len() + usize::from(!out.text.is_empty());
                let trim = text.len() - text.trim_start_matches(['\n', '\r', '\t', ' ']).len();
                line(out, text, None);
                for (col, start, end) in spans.drain(..) {
                    out.cell(
                        sheet,
                        u64::from(row) + 1,
                        u64::from(col) + 1,
                        at + start.saturating_sub(trim),
                        at + end.saturating_sub(trim),
                    );
                }
            };
        let mut spans = Vec::new();
        let mut text = String::new();
        let mut row = 0;
        let mut cells = self.cells.into_iter().peekable();
        while let Some(cell) = cells.next() {
            if cells.peek().is_some_and(|next| next.key == cell.key) {
                continue;
            }
            if cell.key / 256 != row {
                emit_row(out, &text, row, &mut spans);
                text.clear();
                row = cell.key / 256;
            }
            if out.cut {
                return;
            }
            let code = wb.format(cell.xf);
            let value = match cell.value {
                Value::None => continue,
                Value::Number(n) => format::number(n, code, wb.epoch),
                Value::Shared(s) => {
                    let Some(s) = wb.shared.get(s as usize) else {
                        continue;
                    };
                    format::text(s, code, max.saturating_add(1))
                }
                Value::Text(s) => format::text(&s, code, max.saturating_add(1)),
                Value::Literal(s) => s.to_owned(),
            };
            if !value.is_empty() {
                if !text.is_empty() {
                    text.push('\t');
                }
                let start = text.len();
                text.push_str(&value);
                spans.push((cell.key % 256, start, text.len()));
            }
        }
        emit_row(out, &text, row, &mut spans);
        let by_id: HashMap<_, _> = self
            .objects
            .iter()
            .map(|(id, _, text)| (*id, text))
            .collect();
        for id in self.notes {
            if let Some(text) = by_id.get(&id) {
                emit_lines(out, text);
            }
        }
        for text in self.headers {
            emit_lines(out, &text);
        }
        for (_, kind, text) in self.objects {
            if matches!(kind, 6 | 0x0e) {
                emit_lines(out, &text);
            }
        }
    }
}

// [MS-XLS] Obj, FtPioGrbit and FtPictFmla: a picture OBJ's PtgTbl formula
// supplies a storage identifier after the variable-size formula.
fn picture_storage(mut data: &[u8]) -> Option<u32> {
    if u16le(data, 0).ok()? != 0x15 || u16le(data, 4).ok()? != 8 {
        return None;
    }
    let mut embedded_picture = false;
    while data.len() >= 4 {
        let kind = u16le(data, 0).ok()?;
        let len = usize::from(u16le(data, 2).ok()?);
        let body = data.get(4..4 + len)?;
        match kind {
            0x08 => embedded_picture = u16le(body, 0).ok()? & 0x0092 == 0,
            0x09 if embedded_picture => {
                let formula_len = usize::from(u16le(body, 0).ok()?);
                let formula = body.get(2..2 + formula_len)?;
                if u16le(formula, 0).ok()? == 5
                    && formula.get(6) == Some(&2)
                    && formula.get(11) == Some(&3)
                {
                    return u32le(body, 2 + formula_len).ok();
                }
            }
            0 => break,
            _ => {}
        }
        data = &data[4 + len..];
    }
    None
}

fn emit_lines(out: &mut Output, value: &str) {
    for text in value.split(['\r', '\n']) {
        line(out, text, None);
    }
}

fn extract(
    cfb: &mut Compound<'_>,
    out: &mut Output,
    limits: &Limits,
    embeds: &mut Objects<'_>,
) -> Result<()> {
    if !cfb.has_stream(cfb.root(), "Workbook") && cfb.has_stream(cfb.root(), "Book") {
        return Err(Fault::bad(
            "unsupported Excel binary version (BIFF5/7 Book stream)",
        ));
    }
    let bytes = required(cfb, "Workbook")?;
    let mut count = 0;
    let mut clock = Clock::new(limits);
    let mut records = Records {
        rest: &bytes,
        count: &mut count,
        clock: &mut clock,
    };
    let wb = Workbook::read(&mut records)?;
    let min_offset = bytes.len() - records.rest.len();
    let mut unique = crate::readers::unique_sheets(wb.sheets.iter().map(|s| s.name.as_str()));
    let mut offsets = Vec::new();
    for sheet in &wb.sheets {
        if sheet.kind == 6 {
            continue; // Visual Basic modules have no worksheet substream.
        }
        let header = |offset| -> Result<()> {
            if offset < min_offset {
                return Err(Fault::bad(
                    "Excel sheet offset points inside workbook globals",
                ));
            }
            let raw = slice(&bytes, offset, 8)?;
            bof(u16le(raw, 0)?, &raw[4..])?;
            Ok(())
        };
        header(sheet.offset).map_err(|e| e.context(&sheet.name))?;
        offsets.push(sheet.offset);
    }
    offsets.sort_unstable();
    for sheet in &wb.sheets {
        if sheet.kind == 6 {
            continue;
        }
        let at = offsets.partition_point(|&offset| offset < sheet.offset);
        let end = offsets.get(at + 1).copied().unwrap_or(bytes.len());
        let mut records = Records {
            rest: &bytes[sheet.offset..end],
            count: &mut count,
            clock: &mut clock,
        };
        let parsed = (|| {
            let (kind, data) = records.next()?;
            let kind = bof(kind, data)?;
            if sheet.kind == 0 && kind == 0x10 {
                Worksheet::read(&mut records)
            } else {
                // The non-worksheet substream is never used as a source of text.
                let mut nested = 0usize;
                loop {
                    match records.next()?.0 {
                        BOF => nested += 1,
                        EOF if nested == 0 => return Ok(None),
                        EOF => nested -= 1,
                        _ => {}
                    }
                }
            }
        })()
        .map_err(|e: Fault| e.context(&sheet.name))?;
        if let Some(mut parsed) = parsed {
            // Binary line extraction trims the sheet heading and keeps the
            // last cell at each key. Neither may erase an ambiguity.
            unique &= sheet.name.trim_matches(['\n', '\r', '\t', ' ']) == sheet.name;
            parsed.cells.sort_by_key(|c| c.key);
            unique &= !parsed.cells.windows(2).any(|w| w[0].key == w[1].key);
            let start = out.text.len() + usize::from(!out.text.is_empty());
            line(out, &sheet.name, Some(1));
            let objects = std::mem::take(&mut parsed.embedded);
            parsed.emit(&wb, out, limits.max_chars, (start, out.text.len()));
            for id in objects {
                let name = format!("MBD{id:08X}");
                let storage = cfb.storage(cfb.root(), &name);
                embeds
                    .read(name, out, |a, room| match storage {
                        Some(storage) => a.reader.storage(cfb, storage, a.level, room),
                        None => Ok(crate::embedding::Reading::Warning(
                            "damaged Excel picture object: missing storage".into(),
                        )),
                    })
                    .map_err(binary::embed_error)?;
            }
        }
        if out.cut {
            break;
        }
    }
    if !unique {
        out.locations.clear();
    }
    Ok(())
}
