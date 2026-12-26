//! How the cells of an old workbook look: its fonts, colours, number forms and edges.
use crate::binary::{Fault, Result, slice, u16le, u32le};
use crate::format;
use crate::hidden::plant;
use crate::sheet::build::Rich;
use crate::sheet::look::{Across, Color, Down, Edge, Font, INDEXED, Look, Looks, mixed};
use crate::sheet::{MAX_WORDS, number};
use crate::xls::{CONTINUE, Continued, EOF, Records, STRINGS, bof, string};
use std::collections::HashMap;
use std::sync::Arc;

/// Most cell formats and fonts: each is counted by a number of two bytes.
pub const STYLES: usize = 65_536;
/// Colours a workbook can choose itself begin with this one.
pub const OWN: usize = 8;
/// A text with the font of its parts by number.
pub struct Words {
    pub text: String,
    pub runs: Vec<(u16, u16)>,
}

pub struct Form {
    font: usize,
    code: u16,
    look: Look,
}

pub struct Tab {
    pub name: String,
    pub offset: usize,
    pub hidden: bool,
    pub kind: u8,
}

#[derive(Default)]
pub struct Globals {
    pub tabs: Vec<Tab>,
    colors: Vec<Color>,
    fonts: Vec<(Font, u16)>,
    /// Still with the colours' numbers: the palette may come after them.
    forms: Vec<Vec<u8>>,
    codes: HashMap<u16, Arc<str>>,
    pub shared: Vec<Words>,
    pub epoch: bool,
    pub first: usize,
    /// The sheets of this workbook that formulas name, by the number they name them by.
    pub others: Vec<Option<u16>>,
    /// The pictures of all sheets, still as records.
    pub art: Vec<u8>,
}

/// What the cells' numbers of a format stand for.
pub struct Styles {
    pub looks: Looks,
    pub forms: Vec<(usize, Arc<str>)>,
    pub fonts: Vec<Font>,
}

/// A text of the shared table, with where its fonts change.
pub fn words(input: &mut Continued<'_, '_>) -> Result<Words> {
    let len = usize::from(u16::from_le_bytes(input.uint()?));
    let flags = input.byte()?;
    let runs = if flags & 8 != 0 {
        usize::from(u16::from_le_bytes(input.uint()?))
    } else {
        0
    };
    let sound = if flags & 4 != 0 {
        u32::from_le_bytes(input.uint()?) as usize
    } else {
        0
    };
    let text = input.chars(len, flags & 1 != 0)?;
    let mut all = Vec::new();
    for _ in 0..runs {
        let run = (
            u16::from_le_bytes(input.uint()?),
            u16::from_le_bytes(input.uint()?),
        );
        if all.len() < 200 {
            all.push(run);
        }
    }
    input.skip(sound)?;
    Ok(Words { text, runs: all })
}

impl Globals {
    pub fn read(records: &mut Records<'_>) -> Result<Self> {
        let (kind, data) = records.next()?;
        if bof(kind, data)? != 5 {
            return Err(Fault::bad("invalid Excel workbook globals BOF"));
        }
        let mut all = Self {
            colors: INDEXED.to_vec(),
            ..Self::default()
        };
        let mut last = 0;
        // Of the books formulas can name, which one is this.
        let (mut books, mut this) = (0, None);
        loop {
            let (mut kind, data) = records.next()?;
            if kind == CONTINUE && last == 0x00eb {
                kind = last;
            }
            last = kind;
            match kind {
                EOF => return Ok(all),
                0x00eb => all.art.extend(data),
                0x002f => return Err(Fault::bad("password-protected Excel workbook (FILEPASS)")),
                0x003d => all.first = usize::from(u16le(data, 10)?),
                0x0085 => all.tabs.push(Tab {
                    offset: u32le(data, 0)? as usize,
                    hidden: slice(data, 4, 1)?[0] & 3 != 0,
                    kind: slice(data, 5, 1)?[0],
                    name: string(&data[6..], true)?,
                }),
                0x0031 if all.fonts.len() < STYLES => all.fonts.push(font(data)?),
                0x00e0 if all.forms.len() < STYLES => {
                    all.forms.push(slice(data, 0, 20)?.to_vec());
                }
                0x0092 => {
                    let own = all.colors.iter_mut().skip(OWN);
                    for (color, rgb) in
                        own.zip(data.get(2..).unwrap_or_default().as_chunks::<4>().0)
                    {
                        *color = u32::from_be_bytes([0, rgb[0], rgb[1], rgb[2]]);
                    }
                }
                0x041e => {
                    let code = string(slice(data, 2, data.len() - 2)?, false)?;
                    if format::limit(&code).is_none() {
                        all.codes.insert(u16le(data, 0)?, code.into());
                    }
                }
                0x01ae => {
                    if u16le(data, 2)? == 0x0401 {
                        this = Some(books);
                    }
                    books += 1;
                }
                0x0017 => {
                    let own = data.get(2..).unwrap_or_default().as_chunks::<6>().0;
                    all.others.extend(own.iter().map(|o| {
                        let n = |at: usize| u16::from_le_bytes([o[at], o[at + 1]]);
                        (Some(n(0)) == this).then(|| n(2))
                    }));
                }
                0x0022 => all.epoch = u16le(data, 0)? == 1,
                0x00fc => {
                    let n = u32le(data, 4)? as usize;
                    if n > STRINGS {
                        return Err(Fault::Bound("strings", STRINGS));
                    }
                    let mut input = Continued {
                        data: slice(data, 8, data.len() - 8)?,
                        records: Some(records),
                    };
                    for _ in 0..n {
                        all.shared.push(words(&mut input)?);
                    }
                }
                _ => {}
            }
        }
    }

    pub fn color(&self, n: u32) -> Option<Color> {
        self.colors.get(n as usize).copied()
    }

    /// The code of a number form.
    pub fn code(&self, n: u16) -> Arc<str> {
        let own = self.codes.get(&n).cloned();
        own.unwrap_or_else(|| number::code(u32::from(n)).into())
    }

    pub fn styles(&self) -> Result<Styles> {
        let fonts: Vec<Font> = self
            .fonts
            .iter()
            .map(|(font, color)| Font {
                color: self.color(u32::from(*color)),
                ..font.clone()
            })
            .collect();
        let mut forms = Vec::with_capacity(self.forms.len());
        for data in &self.forms {
            forms.push(self.form(data)?);
        }
        for form in &mut forms {
            form.look.font = fonts.get(form.font).cloned().unwrap_or_default();
        }
        // The usual look is that of the cells' first format, the sixteenth of the workbook.
        let usual = forms.get(15).or(forms.first());
        let mut looks = Looks::new(usual.map(|f| f.look.clone()).unwrap_or_default());
        let numbered = |f: Form| {
            let code = self.code(f.code);
            (looks.number(f.look), code)
        };
        Ok(Styles {
            forms: forms.into_iter().map(numbered).collect(),
            looks,
            fonts,
        })
    }

    /// A cell format (2.4.353).
    fn form(&self, data: &[u8]) -> Result<Form> {
        let (across, turn, more) = (data[6], data[7], data[8]);
        let (sides, below, fill) = (u32le(data, 10)?, u32le(data, 14)?, u16le(data, 18)?);
        let edge =
            |style: u32, color: u32| (edge(style & 15), self.color(color & 127).unwrap_or(0));
        let mut look = Look {
            across: match across & 7 {
                1 => Across::Left,
                2 => Across::Middle,
                3 => Across::Right,
                4 => Across::Fill,
                5 | 7 => Across::Justify,
                6 => Across::Over,
                _ => Across::Usual,
            },
            down: match across >> 4 & 7 {
                0 | 3 => Down::Top,
                1 | 4 => Down::Middle,
                _ => Down::Bottom,
            },
            wrap: across & 8 != 0,
            indent: more & 15,
            shrink: more & 16 != 0,
            turn: match i16::from(turn) {
                turn @ 0..=90 => turn,
                turn @ 91..=180 => 90 - turn,
                255 => 255,
                _ => 0,
            },
            edges: [
                edge(sides, sides >> 16),
                edge(sides >> 4, sides >> 23),
                edge(sides >> 8, below),
                edge(sides >> 12, below >> 7),
            ],
            fill: {
                let front = self.color(u32::from(fill & 127));
                let back = self.color(u32::from(fill >> 7 & 127));
                match below >> 26 {
                    0 => None,
                    1 => Some(front.unwrap_or(0xff_ffff)),
                    n => Some(mixed(
                        front.unwrap_or(0),
                        back.unwrap_or(0xff_ffff),
                        cover(n),
                    )),
                }
            },
            font: Font::default(),
        };
        look.wrap |= look.across == Across::Justify;
        Ok(Form {
            font: place(u16le(data, 0)?),
            code: u16le(data, 2)?,
            look,
        })
    }
}

/// There is no font with the number 4: those after it stand one place earlier.
pub fn place(font: u16) -> usize {
    usize::from(font) - usize::from(font > 4 && !plant("sheet-old-fonts-shifted"))
}

pub fn font(data: &[u8]) -> Result<(Font, u16)> {
    let flags = u16le(data, 2)?;
    let font = Font {
        name: string(slice(data, 14, data.len().saturating_sub(14))?, true)?,
        size: (u16le(data, 0)? / 2).clamp(10, 4_090),
        bold: u16le(data, 6)? >= 600,
        italic: flags & 2 != 0,
        struck: flags & 8 != 0,
        raised: match u16le(data, 8)? {
            n @ 1..=2 => n as u8,
            _ => 0,
        },
        under: match slice(data, 10, 1)?[0] {
            0 => 0,
            2 | 0x22 => 2,
            _ => 1,
        },
        color: None,
    };
    Ok((font, u16le(data, 4)?))
}

pub fn edge(style: u32) -> Edge {
    match style {
        1 => Edge::Thin,
        2 => Edge::Medium,
        3 | 9 | 11 => Edge::Dashed,
        4 => Edge::Dotted,
        5 => Edge::Thick,
        6 => Edge::Double,
        7 => Edge::Hair,
        8 | 10 | 12 | 13 => Edge::MediumDashed,
        _ => Edge::None,
    }
}

/// How much of a pattern's own colour covers its ground (2.5.128).
pub fn cover(pattern: u32) -> f64 {
    match pattern {
        2 | 5..=10 => 0.5,
        3 => 0.75,
        17 => 0.125,
        18 => 0.0625,
        _ => 0.25,
    }
}

impl Words {
    pub fn parts(&self, fonts: &[Font]) -> Rich {
        let mut parts: Rich = vec![(String::new(), None)];
        let mut runs = self.runs.iter().peekable();
        let mut at = 0;
        for c in self.text.chars().take(MAX_WORDS) {
            while let Some((_, font)) = runs.next_if(|(from, _)| usize::from(*from) <= at) {
                parts.push((String::new(), fonts.get(place(*font)).cloned()));
            }
            at += c.len_utf16();
            if let Some(last) = parts.last_mut() {
                last.0.push(c);
            }
        }
        parts.retain(|(text, _)| !text.is_empty());
        parts
    }
}

impl Styles {
    pub fn look(&self, form: u16) -> usize {
        self.forms.get(usize::from(form)).map_or(0, |f| f.0)
    }
}
