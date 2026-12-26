//! PowerPoint 97–2003 (MS-PPT). Only the live presentation and its slide drawings are read.
use crate::embedding::{self, EmbeddedReader, Objects, Reading, Route};
use crate::{
    Document, Error, Limits,
    binary::{self, Fault, Result, line, mark, raw_line, required, slice, u16le, u32le},
    cfb::Compound,
    readers::Output,
    xml::Clock,
};
use jsr_record::MarkKind;
use std::{
    collections::{HashMap, HashSet},
    io::Read,
};

pub const VERSION: &str = "2";
const RECORDS: usize = 10_000_000;
const DEPTH: usize = 64;
const EDITS: usize = 10_000;
const PERSIST: usize = 1_000_000;
const SLIDES: usize = 100_000;
const DOCUMENT: u16 = 0x03e8;
const SLIDE: u16 = 0x03ee;
const SLIDE_ATOM: u16 = 0x03ef;
const NOTES: u16 = 0x03f0;
const SLIDE_PERSIST: u16 = 0x03f3;
const DRAWING: u16 = 0x040c;
const OUTLINE_REF: u16 = 0x0f9e;
const TEXT_HEADER: u16 = 0x0f9f;
const TEXT_CHARS: u16 = 0x0fa0;
const TEXT_BYTES: u16 = 0x0fa8;
const SLIDE_LIST: u16 = 0x0ff0;
const USER_EDIT: u16 = 0x0ff5;
const CURRENT_USER: u16 = 0x0ff6;
const PERSIST_DIRECTORY: u16 = 0x1772;
const DRAWING_CONTAINER: u16 = 0xf002;
const GROUP: u16 = 0xf003;
const SHAPE: u16 = 0xf004;
const CLIENT_TEXTBOX: u16 = 0xf00d;
const CHILD_ANCHOR: u16 = 0xf00f;
const CLIENT_DATA: u16 = 0xf011;
const GROUP_FRAME: u16 = 0xf009;
const TERTIARY_FOPT: u16 = 0xf122;

pub fn read(input: impl Read, limits: &Limits) -> std::result::Result<Document, Error> {
    read_with(input, limits, None)
}

pub fn read_with(
    input: impl Read,
    limits: &Limits,
    access: Option<EmbeddedReader<'_>>,
) -> std::result::Result<Document, Error> {
    binary::read(input, limits, "ppt", access, extract)
}

pub fn read_storage(
    cfb: &mut Compound<'_>,
    limits: &Limits,
    access: EmbeddedReader<'_>,
) -> std::result::Result<Document, Error> {
    binary::read_storage(cfb, limits, "ppt", Some(access), extract)
}

#[derive(Clone, Copy)]
struct Record<'a> {
    kind: u16,
    flags: u16,
    data: &'a [u8],
}

impl Record<'_> {
    fn instance(self) -> u16 {
        self.flags >> 4
    }
    fn container(self) -> bool {
        // This round-trip atom uses a container header for an opaque ZIP payload.
        self.kind != 0x0428
            && (self.flags & 15 == 15 || matches!(self.kind, CLIENT_TEXTBOX | CLIENT_DATA))
    }
    fn expect(self, kind: u16, label: &str) -> Result<Self> {
        if self.kind != kind {
            return Err(Fault::bad(format!(
                "invalid PowerPoint {label} record type 0x{:04x}",
                self.kind
            )));
        }
        Ok(self)
    }
}

struct Reader {
    walked: usize,
    depth_cut: bool,
    clock: Clock,
    max: usize,
    anchors: Vec<(Option<u32>, Option<u32>)>,
}

impl Reader {
    fn record<'a>(&mut self, data: &mut &'a [u8], depth: usize) -> Result<Record<'a>> {
        let flags = u16le(data, 0)?;
        let kind = u16le(data, 2)?;
        let body = slice(data, 8, u32le(data, 4)? as usize)
            .map_err(|e| e.context(&format!("PowerPoint record 0x{kind:04x} at depth {depth}")))?;
        if depth > DEPTH {
            return Err(Fault::Bound("depth", DEPTH));
        }
        if self.walked == RECORDS {
            return Err(Fault::Bound("records", RECORDS));
        }
        self.walked += 1;
        self.clock.tick().map_err(|_| Fault::Time)?;
        *data = &data[8 + body.len()..];
        Ok(Record {
            kind,
            flags,
            data: body,
        })
    }

    fn at<'a>(&mut self, data: &'a [u8], offset: usize) -> Result<Record<'a>> {
        let mut records = data
            .get(offset..)
            .ok_or_else(|| Fault::bad("PowerPoint record offset out of range"))?;
        self.record(&mut records, 0)
    }

    fn skip(&mut self, r: Record<'_>, depth: usize) -> Result<()> {
        if r.container() {
            if depth == DEPTH && !r.data.is_empty() {
                self.depth_cut = true;
                return Ok(());
            }
            let mut children = r.data;
            while !children.is_empty() {
                let child = self.record(&mut children, depth + 1)?;
                self.skip(child, depth + 1)?;
            }
        }
        Ok(())
    }

    fn edits(&mut self, current: &[u8], doc: &[u8]) -> Result<(usize, HashMap<u32, usize>)> {
        let current = self
            .at(current, 0)?
            .expect(CURRENT_USER, "Current User")?
            .data;
        match u32le(current, 4)? {
            0xf3d1c4df => return Err(Fault::bad("password-protected PowerPoint presentation")),
            0xe391c05f => {}
            _ => return Err(Fault::bad("invalid PowerPoint Current User token")),
        }
        let mut offset = u32le(current, 8)? as usize;
        let mut seen = HashSet::new();
        let mut directories = HashSet::new();
        let mut objects = HashMap::new();
        let mut live_doc = 0;
        let mut entries = 0;
        loop {
            if seen.contains(&offset) {
                return Err(Fault::bad("PowerPoint user edit chain cycle"));
            }
            if seen.len() == EDITS {
                return Err(Fault::Bound("edits", EDITS));
            }
            let edit = self.at(doc, offset)?.expect(USER_EDIT, "user edit")?.data;
            if seen.is_empty() {
                live_doc = u32le(edit, 16)?;
                if edit.len() >= 32 && !matches!(u32le(edit, 28)?, 0 | 0xffffffff) {
                    return Err(Fault::bad(
                        "password-protected PowerPoint presentation (live edit)",
                    ));
                }
            }
            seen.insert(offset);
            let dir_at = u32le(edit, 12)? as usize;
            if !directories.insert(dir_at) {
                return Err(Fault::bad("PowerPoint persist directory loop"));
            }
            let mut dir = self
                .at(doc, dir_at)?
                .expect(PERSIST_DIRECTORY, "persist directory")?
                .data;
            let mut last_end = 0;
            while !dir.is_empty() {
                let head = u32le(dir, 0)?;
                let count = head >> 20;
                let first = head & 0xfffff;
                let end = first + count;
                if count == 0 || first == 0 || first < last_end || end > 0x100000 {
                    return Err(Fault::bad(
                        "invalid or overlapping PowerPoint persist entry range",
                    ));
                }
                let values = slice(dir, 4, count as usize * 4)?;
                if entries + count as usize > PERSIST {
                    return Err(Fault::Bound("persist", PERSIST));
                }
                entries += count as usize;
                for (id, value) in (first..end).zip(values.as_chunks::<4>().0) {
                    objects
                        .entry(id)
                        .or_insert(u32::from_le_bytes(*value) as usize);
                }
                dir = &dir[4 + values.len()..];
                last_end = end;
            }
            let prev = u32le(edit, 8)? as usize;
            if prev == 0 {
                break;
            }
            if prev >= offset {
                return Err(Fault::bad(
                    "invalid PowerPoint user edit chain (cycle or forward link)",
                ));
            }
            offset = prev;
        }
        Ok((lookup(&objects, live_doc)?, objects))
    }

    fn lists<'a>(
        &mut self,
        mut children: &'a [u8],
    ) -> Result<(Vec<Slide<'a>>, HashMap<u32, Slide<'a>>)> {
        let mut slides = Vec::new();
        let mut notes = HashMap::new();
        while !children.is_empty() {
            let r = self.record(&mut children, 1)?;
            if r.kind != SLIDE_LIST || !matches!(r.instance(), 0 | 2) {
                self.skip(r, 1)?;
                continue;
            }
            let slide_list = r.instance() == 0;
            let mut children = r.data;
            let mut current = None;
            while !children.is_empty() {
                let item = self.record(&mut children, 2)?;
                if item.kind == SLIDE_PERSIST {
                    if let Some(previous) = current.take() {
                        add_slide(previous, slide_list, &mut slides, &mut notes)?;
                    }
                    current = Some(Slide {
                        persist: u32le(item.data, 0)?,
                        id: u32le(item.data, 12)?,
                        outline: Vec::new(),
                    });
                } else if let Some(slide) = &mut current {
                    if item.kind == TEXT_HEADER {
                        slide.outline.push(Text {
                            kind: u32le(item.data, 0)?,
                            ..Text::default()
                        });
                    } else if let Some(last) = slide.outline.last_mut() {
                        last.atom(item)?;
                    }
                    self.skip(item, 2)?;
                } else {
                    return Err(Fault::bad(
                        "missing PowerPoint slide persist record preceding text",
                    ));
                }
            }
            if let Some(last) = current {
                add_slide(last, slide_list, &mut slides, &mut notes)?;
            }
        }
        Ok((slides, notes))
    }

    fn slide<'a>(&mut self, r: Record<'a>, slide: &Slide<'a>, out: &mut Output) -> Result<u32> {
        let mut entries = r.data;
        let mut notes = 0;
        let mut outline = Outline {
            texts: &slide.outline,
            used: HashSet::new(),
        };
        while !entries.is_empty() {
            let child = self.record(&mut entries, 1)?;
            match child.kind {
                SLIDE_ATOM if r.kind == SLIDE => notes = u32le(child.data, 16)?,
                DRAWING => self.draw(child.data, 2, &mut outline, out, false)?,
                _ => self.skip(child, 1)?,
            }
        }
        // Some writers retain outline text on a slide with no matching drawing placeholder.
        for (i, text) in slide.outline.iter().enumerate() {
            if !outline.used.contains(&i) {
                text.emit(out, r.kind == SLIDE && matches!(text.kind, 0 | 6), self.max);
            }
        }
        Ok(notes)
    }

    /// A drawing's shapes. In a group, the first shape is the group's own.
    fn draw<'a>(
        &mut self,
        mut children: &'a [u8],
        depth: usize,
        outline: &mut Outline<'_, 'a>,
        out: &mut Output,
        group: bool,
    ) -> Result<()> {
        let mut table = false;
        let mut cells = Vec::new();
        let mut first = group;
        while !children.is_empty() {
            let r = self.record(&mut children, depth)?;
            match r.kind {
                GROUP => self.draw(r.data, depth + 1, outline, out, true)?,
                DRAWING_CONTAINER => self.draw(r.data, depth + 1, outline, out, false)?,
                SHAPE => {
                    let shape = self.shape(r.data, depth + 1)?;
                    if std::mem::take(&mut first) && shape.group {
                        // The group's own shape: its table flag, never text of its own.
                        table |= shape.table;
                        if shape.object.is_none() && shape.picture.is_none() {
                            continue;
                        }
                    }
                    if shape.object.is_some() || shape.picture.is_some() {
                        self.anchors.push((shape.object, shape.picture));
                    }
                    table |= shape.table;
                    if table {
                        if let Some(position) = shape.position {
                            let text = shape
                                .text(outline)?
                                .map(|text| text.to_string(self.max))
                                .unwrap_or_default();
                            cells.push((position, text));
                        }
                    } else if let Some(text) = shape.text(outline)? {
                        let heading = matches!(shape.placeholder, Some(0x0d | 0x0f))
                            || (shape.reference.is_some() && matches!(text.kind, 0 | 6));
                        text.emit(out, heading, self.max);
                    }
                }
                _ => self.skip(r, depth)?,
            }
        }
        cells.sort_by_key(|(position, _)| *position);
        let mut row = String::new();
        let mut prior = None;
        for ((y, _), cell) in cells {
            if prior != Some(y) {
                raw_line(out, &row, None);
                row.clear();
            } else {
                row.push('\t');
            }
            row.push_str(&cell);
            prior = Some(y);
        }
        raw_line(out, &row, None);
        Ok(())
    }

    fn shape<'a>(&mut self, mut children: &'a [u8], depth: usize) -> Result<Shape<'a>> {
        let mut shape = Shape::default();
        while !children.is_empty() {
            let r = self.record(&mut children, depth)?;
            match r.kind {
                CLIENT_DATA | CLIENT_TEXTBOX => {
                    let mut client = r.data;
                    while !client.is_empty() {
                        let item = self.record(&mut client, depth + 1)?;
                        if r.kind == CLIENT_DATA {
                            if item.kind == 0x0bc3 {
                                shape.placeholder = Some(slice(item.data, 4, 1)?[0]);
                            } else if item.kind == 0x0bc1 {
                                shape.object = u32le(item.data, 0).ok();
                            }
                        } else {
                            match item.kind {
                                OUTLINE_REF => {
                                    shape.reference = Some(u32le(item.data, 0)? as usize)
                                }
                                TEXT_HEADER => shape.inline.kind = u32le(item.data, 0)?,
                                _ => shape.inline.atom(item)?,
                            }
                        }
                        self.skip(item, depth + 1)?;
                    }
                }
                CHILD_ANCHOR => {
                    shape.position = Some((u32le(r.data, 4)? as i32, u32le(r.data, 0)? as i32));
                }
                GROUP_FRAME => shape.group = r.data.len() >= 16,
                0xf00b | 0xf121 | TERTIARY_FOPT => {
                    // The group shape's tableProperties flag identifies a native table.
                    for prop in r
                        .data
                        .get(..usize::from(r.instance()) * 6)
                        .unwrap_or_default()
                        .as_chunks::<6>()
                        .0
                    {
                        let property = u16le(prop, 0)? & 0x3fff;
                        let value = u32le(prop, 2)?;
                        match property {
                            0x0104 if value != 0 => shape.picture = Some(value),
                            0x039f if r.kind == TERTIARY_FOPT && value & 1 != 0 => {
                                shape.table = true
                            }
                            _ => {}
                        }
                    }
                }
                _ => self.skip(r, depth)?,
            }
        }
        Ok(shape)
    }
}

fn lookup(objects: &HashMap<u32, usize>, id: u32) -> Result<usize> {
    objects
        .get(&id)
        .copied()
        .ok_or_else(|| Fault::bad(format!("missing PowerPoint persist object {id}")))
}

struct Slide<'a> {
    persist: u32,
    id: u32,
    outline: Vec<Text<'a>>,
}

fn add_slide<'a>(
    slide: Slide<'a>,
    is_slide: bool,
    slides: &mut Vec<Slide<'a>>,
    notes: &mut HashMap<u32, Slide<'a>>,
) -> Result<()> {
    if is_slide {
        if slides.len() == SLIDES {
            return Err(Fault::Bound("slides", SLIDES));
        }
        slides.push(slide);
    } else if notes.insert(slide.id, slide).is_some() {
        return Err(Fault::bad("duplicate PowerPoint notes identifier"));
    }
    Ok(())
}

struct Outline<'s, 'a> {
    texts: &'s [Text<'a>],
    used: HashSet<usize>,
}

#[derive(Default)]
struct Shape<'a> {
    placeholder: Option<u8>,
    reference: Option<usize>,
    inline: Text<'a>,
    position: Option<(i32, i32)>,
    table: bool,
    object: Option<u32>,
    picture: Option<u32>,
    /// It states a group's child space: the group's own shape.
    group: bool,
}

impl<'a> Shape<'a> {
    fn text<'s>(&'s self, outline: &'s mut Outline<'_, 'a>) -> Result<Option<&'s Text<'a>>> {
        if let Some(index) = self.reference {
            let text = outline
                .texts
                .get(index)
                .ok_or_else(|| Fault::bad("PowerPoint outline text reference out of range"))?;
            Ok(outline.used.insert(index).then_some(text))
        } else {
            Ok(Some(&self.inline))
        }
    }
}

#[derive(Default)]
struct Text<'a> {
    kind: u32,
    data: &'a [u8],
    wide: bool,
    meta: Vec<usize>,
}

impl<'a> Text<'a> {
    fn atom(&mut self, r: Record<'a>) -> Result<()> {
        match r.kind {
            TEXT_CHARS | TEXT_BYTES => {
                self.data = r.data;
                self.wide = r.kind == TEXT_CHARS;
                if self.wide && !self.data.len().is_multiple_of(2) {
                    return Err(Fault::bad("odd PowerPoint UTF-16 text atom length"));
                }
            }
            0x0fd8 | 0x0ff7 | 0x0ff8 | 0x0ffa => self.meta.push(u32le(r.data, 0)? as usize),
            _ => {}
        }
        Ok(())
    }

    fn characters(&self) -> impl Iterator<Item = char> + '_ {
        let width = if self.wide { 2 } else { 1 };
        let marked: HashSet<_> = self.meta.iter().copied().collect();
        let units = self
            .data
            .chunks_exact(width)
            .enumerate()
            .filter(move |(i, _)| !marked.contains(i))
            .map(move |(_, raw)| {
                if self.wide {
                    u16::from_le_bytes([raw[0], raw[1]])
                } else {
                    u16::from(raw[0])
                }
            });
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .filter_map(|c| match c {
                '\r' | '\u{b}' => Some('\n'),
                '\n' | '\t' => Some(c),
                '\0'..='\u{1f}' => None,
                _ => Some(c),
            })
    }

    fn to_string(&self, max: usize) -> String {
        self.characters().take(max.saturating_add(1)).collect()
    }

    fn emit(&self, out: &mut Output, heading: bool, max: usize) {
        if out.cut {
            return;
        }
        let mut heading = heading.then_some(1);
        let mut paragraph = String::new();
        let room_bytes = max.saturating_mul(4).saturating_add(16);
        for c in self.characters() {
            if c == '\n' {
                if !paragraph.trim().is_empty() {
                    line(out, &paragraph, heading.take());
                }
                paragraph.clear();
            } else if !matches!(c, ' ' | '\t')
                || (!paragraph.is_empty() && paragraph.len() <= room_bytes)
            {
                paragraph.push(c);
                if paragraph.len() > room_bytes && !paragraph.ends_with([' ', '\t']) {
                    line(out, &paragraph, heading.take());
                }
            }
            if out.cut {
                return;
            }
        }
        if !paragraph.trim().is_empty() {
            line(out, &paragraph, heading);
        }
    }
}

#[derive(Default)]
struct DrawingObjects<'a> {
    // A present identifier with no persist id is an external link or a control.
    ole: HashMap<u32, Option<u32>>,
    pictures: Vec<Record<'a>>,
    seen_pictures: HashSet<u32>,
    delayed: Option<Vec<u8>>,
}

impl<'a> DrawingObjects<'a> {
    fn read(reader: &mut Reader, mut data: &'a [u8]) -> Result<Self> {
        let mut objects = Self::default();
        while !data.is_empty() {
            let r = reader.record(&mut data, 1)?;
            if r.kind == 0x0409 {
                let mut list = r.data;
                while !list.is_empty() {
                    let item = reader.record(&mut list, 2)?;
                    if !matches!(item.kind, 0x0fcc | 0x0fce | 0x0fee) {
                        continue;
                    }
                    let mut children = item.data;
                    while !children.is_empty() {
                        let atom = reader.record(&mut children, 3)?;
                        if atom.kind == 0x0fc3
                            && let Ok(id) = u32le(atom.data, 8)
                        {
                            let persist = (item.kind == 0x0fcc
                                && u32le(atom.data, 4).ok() == Some(0))
                            .then(|| u32le(atom.data, 16).ok())
                            .flatten();
                            objects.ole.entry(id).or_insert(persist);
                        }
                    }
                }
            } else if r.kind == 0x040b {
                let mut group = r.data;
                while !group.is_empty() {
                    let officeart = reader.record(&mut group, 2)?;
                    if officeart.kind != 0xf000 {
                        continue;
                    }
                    let mut children = officeart.data;
                    while !children.is_empty() {
                        let store = reader.record(&mut children, 3)?;
                        if store.kind == 0xf001 {
                            let mut entries = store.data;
                            while !entries.is_empty() {
                                objects.pictures.push(reader.record(&mut entries, 4)?);
                            }
                        }
                    }
                }
            }
        }
        Ok(objects)
    }

    #[allow(clippy::too_many_arguments)]
    fn emit(
        &mut self,
        reader: &mut Reader,
        doc: &[u8],
        persists: &HashMap<u32, usize>,
        cfb: &mut Compound<'_>,
        out: &mut Output,
        l: &Limits,
        embeds: &mut Objects<'_>,
    ) -> Result<()> {
        for (object, picture) in std::mem::take(&mut reader.anchors) {
            let Some(access) = embeds.access else { break };
            let preview = match object {
                Some(id) => match self.ole.get(&id) {
                    Some(None) => false,
                    persist => {
                        let key = persist
                            .and_then(|p| *p)
                            .map_or_else(|| format!("missing:{id}"), |p| p.to_string());
                        embeds
                            .read(key, out, |a, room| {
                                let mut get = || -> Result<_> {
                                    let id = persist.and_then(|p| *p).ok_or_else(|| {
                                        Fault::bad("missing PowerPoint embedded-object reference")
                                    })?;
                                    reader
                                        .at(doc, lookup(persists, id)?)?
                                        .expect(0x1011, "embedded storage")
                                };
                                let stg = get().map_err(|e| binary::error("ppt", e))?;
                                match stg.instance() {
                                    0 => {
                                        a.budget.charge(stg.data.len() as u64)?;
                                        a.reader.bytes(stg.data, Route::Object, a.level, room)
                                    }
                                    1 => {
                                        let size = u32le(stg.data, 0)
                                            .map_err(|e| binary::error("ppt", e))?
                                            as usize;
                                        a.budget.allow(size as u64)?;
                                        if size as u64 > a.max_input_bytes {
                                            return Err(Error::TooLarge("embedded input size"));
                                        }
                                        let data = embedding::inflate(&stg.data[4..], size, a, l)?;
                                        a.reader.bytes(&data, Route::Object, a.level, room)
                                    }
                                    _ => Ok(Reading::Warning(
                                        "unsupported PowerPoint embedded storage".into(),
                                    )),
                                }
                            })
                            .map_err(binary::embed_error)?
                    }
                },
                None => true,
            };
            if let Some(id) = picture
                && preview
                && !out.cut
                && self.seen_pictures.insert(id)
            {
                match self.picture(reader, cfb, id, access, l) {
                    Ok(Some(s)) => line(out, &s, None),
                    Ok(None) => {}
                    Err(Error::TooLarge("embed-bytes")) => {
                        embeds.own("embed-bytes", embedding::BYTES)
                    }
                    Err(Error::TimeLimit) => return Err(Fault::Time),
                    Err(_) => {
                        embeds.warning("PowerPoint picture", "damaged PowerPoint metafile picture")
                    }
                }
            }
        }
        Ok(())
    }

    fn picture(
        &mut self,
        reader: &mut Reader,
        cfb: &mut Compound<'_>,
        id: u32,
        access: EmbeddedReader<'_>,
        l: &Limits,
    ) -> std::result::Result<Option<String>, Error> {
        let Some(entry) = self.pictures.get(id as usize - 1) else {
            return Ok(None);
        };
        let blip = if matches!(entry.kind, 0xf01a | 0xf01b) {
            *entry
        } else if entry.kind == 0xf007 && matches!(entry.data.first(), Some(2 | 3)) {
            let inline = 36
                + usize::from(
                    *entry
                        .data
                        .get(33)
                        .ok_or(Error::TooLarge("invalid picture"))?,
                );
            if let Some(data) = entry.data.get(inline..).filter(|data| !data.is_empty()) {
                reader.at(data, 0).map_err(|e| binary::error("ppt", e))?
            } else {
                let offset = u32le(entry.data, 28).map_err(|e| binary::error("ppt", e))? as usize;
                if self.delayed.is_none() {
                    self.delayed = cfb
                        .with_storage(cfb.root(), Some(access.budget.clone()), |cfb| {
                            cfb.open_stream(cfb.root(), "Pictures")
                        })
                        .map_err(|e| binary::error("ppt", e))?;
                }
                let Some(data) = &self.delayed else {
                    return Ok(None);
                };
                reader
                    .at(data, offset)
                    .map_err(|e| binary::error("ppt", e))?
            }
        } else {
            return Ok(None);
        };
        let uid = match (blip.kind, blip.instance()) {
            (0xf01a, 0x3d4) | (0xf01b, 0x216) => 16,
            (0xf01a, 0x3d5) | (0xf01b, 0x217) => 32,
            _ => return Ok(None),
        };
        let header = slice(blip.data, uid, 34).map_err(|e| binary::error("ppt", e))?;
        let size = u32le(header, 0).map_err(|e| binary::error("ppt", e))? as usize;
        let stored = u32le(header, 28).map_err(|e| binary::error("ppt", e))? as usize;
        let data = slice(blip.data, uid + 34, stored).map_err(|e| binary::error("ppt", e))?;
        let inflated;
        let bytes = match header[32] {
            0 => {
                inflated = embedding::inflate(data, size, access, l)?;
                inflated.as_slice()
            }
            0xfe if size == stored => data,
            _ => return Err(Error::Office("ppt", "invalid metafile BLIP header".into())),
        };
        let text = if blip.kind == 0xf01a {
            crate::pictures::emf_text(bytes, l)
        } else {
            crate::pictures::wmf_text(bytes, l)
        };
        crate::xml::past(l.deadline)?;
        Ok(Some(text))
    }
}

/// The slide size in points (the document atom's, in master units).
fn extract(
    cfb: &mut Compound<'_>,
    out: &mut Output,
    limits: &Limits,
    embeds: &mut Objects<'_>,
) -> Result<()> {
    let current = required(cfb, "Current User")?;
    let doc = required(cfb, "PowerPoint Document")?;
    let mut reader = Reader {
        walked: 0,
        depth_cut: false,
        clock: Clock::new(limits),
        max: limits.max_chars,
        anchors: Vec::new(),
    };
    let (document_offset, objects) = reader.edits(&current, &doc)?;
    let live = reader
        .at(&doc, document_offset)?
        .expect(DOCUMENT, "live document")?;
    let (slides, notes) = reader.lists(live.data)?;
    let mut embedded = if embeds.access.is_some() {
        DrawingObjects::read(&mut reader, live.data)?
    } else {
        DrawingObjects::default()
    };
    let first_offset = out.text.len();
    for (n, slide) in slides.iter().enumerate() {
        mark(out, MarkKind::Page(n + 1));
        let r = reader
            .at(&doc, lookup(&objects, slide.persist)?)?
            .expect(SLIDE, "live slide")?;
        let notes_id = reader.slide(r, slide, out)?;
        embedded.emit(&mut reader, &doc, &objects, cfb, out, limits, embeds)?;
        if notes_id != 0
            && let Some(note) = notes.get(&notes_id)
        {
            let r = reader
                .at(&doc, lookup(&objects, note.persist)?)?
                .expect(NOTES, "live slide notes")?;
            reader.slide(r, note, out)?;
            embedded.emit(&mut reader, &doc, &objects, cfb, out, limits, embeds)?;
        }
        if out.cut {
            break;
        }
    }
    if out.text.len() == first_offset && !out.cut {
        out.marks.clear();
    }
    if reader.depth_cut {
        return Err(Fault::Bound("depth", DEPTH));
    }
    Ok(())
}
