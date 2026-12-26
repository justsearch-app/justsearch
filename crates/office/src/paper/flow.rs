//! The paragraphs of one part of a Word file in their order, each with its look, and what stands
//! in or beside them. Nothing is laid out here: that needs the letters of a font.
use super::board::Board;
use super::look::{Ink, Para, Run, child, long, on, val, word};
use super::styles::{Settings, Sheet, signs};
use super::{table, thing};
use crate::hidden::plant;
use crate::shapes::tree::Node;
use crate::styles::roman_lower;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::rc::Rc;

/// Letters, paragraphs with tables, drawings and different looks of one file.
pub(super) const LETTERS: usize = 3_000_000;
pub(super) const BLOCKS: usize = 60_000;
pub(super) const THINGS: usize = 6_000;
pub(super) const LOOKS: usize = 20_000;
/// Boxes and tables within each other.
const DEEP: usize = 12;
const FIELDS: usize = 32;

/// What the whole file shares, whichever part of it is read.
pub(super) struct Common {
    pub sheet: Sheet,
    pub settings: Settings,
    pub letters: usize,
    pub blocks: usize,
    pub things: usize,
    /// More was in the file than is shown of it.
    pub cut: bool,
    pub runs: Looks,
    pub paras: Looks,
    styles: HashMap<String, usize>,
    known: HashMap<(Option<String>, Option<String>, usize), Rc<Run>>,
    tables: usize,
    /// The notes in the order they are named: at the foot of a page, and at the end.
    pub notes: [Vec<String>; 2],
}
/// Looks that are told once and then named by their number.
#[derive(Default)]
pub(super) struct Looks {
    pub all: Vec<Value>,
    known: HashMap<String, usize>,
}
impl Looks {
    pub fn number(&mut self, look: Value) -> usize {
        let key = look.to_string();
        if let Some(n) = self.known.get(&key) {
            return *n;
        }
        if self.all.len() >= LOOKS {
            return 0;
        }
        self.all.push(look);
        self.known.insert(key, self.all.len() - 1);
        self.all.len() - 1
    }
}
impl Common {
    pub fn new(sheet: Sheet, settings: Settings) -> Self {
        Self {
            sheet,
            settings,
            letters: LETTERS,
            blocks: BLOCKS,
            things: THINGS,
            cut: false,
            runs: Looks::default(),
            paras: Looks::default(),
            styles: HashMap::new(),
            known: HashMap::new(),
            tables: 0,
            notes: [Vec::new(), Vec::new()],
        }
    }
    fn style(&mut self, name: Option<&str>) -> usize {
        let next = self.styles.len() + 1;
        name.map_or(0, |n| *self.styles.entry(n.to_owned()).or_insert(next))
    }
    pub fn table(&mut self) -> usize {
        self.tables += 1;
        self.tables
    }
}

/// What a cell or a box gives the paragraphs in it.
#[derive(Clone, Default)]
pub(super) struct Around {
    pub run: Rc<Run>,
    pub para: Rc<Para>,
    /// The colour under them.
    pub ground: Ink,
    pub deep: usize,
    /// The same number for everything that gives the same.
    pub same: usize,
}

struct Field {
    asks: String,
    /// 0 what it asks for, 1 what it said last.
    says: bool,
    /// Its own answer stands for what it said last.
    answered: bool,
    form: Option<String>,
}
impl Field {
    fn own(&self) -> Option<&'static str> {
        let mut words = self.asks.split_whitespace();
        match words.next()?.to_ascii_uppercase().as_str() {
            "PAGE" => Some("page"),
            "NUMPAGES" => Some("pages"),
            _ => None,
        }
    }
}

pub(super) struct Walk<'a, 'b> {
    pub common: &'b mut Common,
    pub board: Board<'a>,
    fields: Vec<Field>,
    /// The number of the note that is read.
    note: Option<String>,
    pub sections: Vec<Node>,
}

#[derive(Default)]
struct Words {
    all: Vec<Value>,
    look: Option<usize>,
    text: String,
}
impl Words {
    fn close(&mut self) {
        if let Some(look) = self.look.take()
            && !self.text.is_empty()
        {
            self.all.push(json!([look, std::mem::take(&mut self.text)]));
        }
    }
    fn say(&mut self, look: usize, text: &str) {
        if self.look != Some(look) {
            self.close();
            self.look = Some(look);
        }
        self.text.push_str(text);
    }
    fn put(&mut self, thing: Value) {
        self.close();
        self.all.push(thing);
    }
}

/// What a paragraph gives the letters in it.
struct Line<'n> {
    style: Option<&'n str>,
    around: &'n Around,
    ground: Ink,
}

pub(super) fn holder(name: &str) -> bool {
    matches!(
        name,
        "ins" | "moveTo" | "smartTag" | "customXml" | "hyperlink" | "sdtContent" | "dir" | "bdo"
    )
}
/// What was taken out while changes were tracked, and what only says where something was moved.
pub(super) fn gone(name: &str) -> bool {
    matches!(name, "del" | "moveFrom")
}

impl<'a, 'b> Walk<'a, 'b> {
    pub fn new(common: &'b mut Common, board: Board<'a>, note: Option<String>) -> Self {
        Self {
            common,
            board,
            fields: Vec::new(),
            note,
            sections: Vec::new(),
        }
    }

    pub fn blocks(&mut self, kids: &[Node], around: &Around) -> Vec<Value> {
        let mut all = Vec::new();
        let mut held: Option<(&Node, Vec<Value>)> = None;
        self.each(kids, around, &mut all, &mut held);
        self.frame(&mut held, &mut all);
        all
    }
    /// Paragraphs that stand together in a frame of their own.
    fn frame(&mut self, held: &mut Option<(&Node, Vec<Value>)>, all: &mut Vec<Value>) {
        if let Some((frame, blocks)) = held.take()
            && self.common.things > 0
        {
            self.common.things -= 1;
            all.push(json!({"float": thing::framed(frame, blocks)}));
        }
    }
    fn each<'n>(
        &mut self,
        kids: &'n [Node],
        around: &Around,
        all: &mut Vec<Value>,
        held: &mut Option<(&'n Node, Vec<Value>)>,
    ) {
        for n in kids {
            if self.common.letters == 0 || self.common.blocks == 0 {
                self.common.cut = true;
                return;
            }
            match &*n.name {
                "p" => {
                    self.common.blocks -= 1;
                    let frame = n.at(&["pPr", "framePr"]).filter(|f| thing::frame(f));
                    let block = self.paragraph(n, around);
                    let same = |a: &Node, b: &Node| a.attributes() == b.attributes();
                    match (&mut *held, frame) {
                        (Some((open, blocks)), Some(f)) if same(open, f) => blocks.push(block),
                        (_, Some(f)) => {
                            self.frame(held, all);
                            *held = Some((f, vec![block]));
                        }
                        (_, None) => {
                            self.frame(held, all);
                            all.push(block);
                        }
                    }
                    if let Some(section) = n.at(&["pPr", "sectPr"])
                        && around.deep == 0
                    {
                        self.ends(section, all);
                    }
                }
                "tbl" => {
                    self.common.blocks -= 1;
                    self.frame(held, all);
                    if around.deep < DEEP || plant("paper-tables-unbounded") {
                        if let Some(made) = table::table(self, n, around) {
                            all.push(made);
                        }
                    } else {
                        self.common.cut = true;
                    }
                }
                "sdt" => {
                    if let Some(own) = n.kid("sdtContent") {
                        self.each(&own.kids, around, all, held);
                    }
                }
                "AlternateContent" => {
                    for way in &n.kids {
                        self.each(&way.kids, around, all, held);
                    }
                }
                "oMathPara" => all.push(self.formula(n, around)),
                "sectPr" if around.deep == 0 => {
                    self.frame(held, all);
                    self.ends(n, all);
                }
                name if holder(name) => self.each(&n.kids, around, all, held),
                _ => {}
            }
        }
    }

    /// The end of a section. Beyond the last that is told, the text goes on in the same one.
    fn ends(&mut self, section: &Node, all: &mut Vec<Value>) {
        if self.sections.len() >= super::SECTIONS && !plant("paper-sections-unbounded") {
            self.common.cut = true;
            return;
        }
        self.sections.push(section.clone());
        all.push(json!({"end": self.sections.len() - 1}));
    }

    fn formula(&mut self, n: &Node, around: &Around) -> Value {
        let p = Node::made("p", vec![n.clone()]);
        let mut made = self.paragraph(&p, around);
        let (para, _) = self.common.sheet.para(&Para::default(), None, &around.para);
        let para = Para {
            align: Some(1),
            ..para
        };
        made["p"] = json!(self.common.paras.number(para.told(0)));
        made
    }

    fn look(&mut self, own: &Run, letters: Option<&str>, line: &Line<'_>) -> (Run, usize) {
        let all = self.resolved(own, letters, line);
        let n = self.common.runs.number(all.told(line.ground));
        (all, n)
    }
    fn resolved(&mut self, own: &Run, letters: Option<&str>, line: &Line<'_>) -> Run {
        let key = (
            letters.map(str::to_owned),
            line.style.map(str::to_owned),
            line.around.same,
        );
        let below = if let Some(run) = self.common.known.get(&key) {
            run.clone()
        } else {
            let run = Rc::new(self.common.sheet.run(letters, line.style, &line.around.run));
            if self.common.known.len() < 50_000 {
                self.common.known.insert(key, run.clone());
            }
            run
        };
        own.over(&below)
    }

    fn paragraph(&mut self, n: &Node, around: &Around) -> Value {
        let props = n.kid("pPr");
        let style = props.and_then(|p| child(p, "pStyle"));
        let own = Para::read(props, self.board.look());
        let (para, level) = self.common.sheet.para(&own, style, &around.para);
        let line = Line {
            style,
            around,
            ground: para.fill.flatten().or(around.ground),
        };
        let mark = props.and_then(|p| p.kid("rPr"));
        let mark_run = Run::read(mark, self.board.look());
        let letters = mark.and_then(|m| child(m, "rStyle"));
        let (mark_run, mark) = self.look(&mark_run, letters, &line);
        let mut words = Words::default();
        self.runs(&n.kids, &line, &mut words, 0);
        words.close();
        let list = para.list.clone().filter(|l| l != "0");
        let label = list.zip(level).and_then(|(list, level)| {
            let at = para.level.unwrap_or(0);
            let counted = self.common.sheet.counting.label(&list, at);
            let text = level.sign.clone().or(counted)?;
            // The sign takes after the end of the paragraph, but is not underlined like it.
            let plain = Run {
                under: Some(0),
                ..mark_run.clone()
            };
            let run = level.run.over(&plain);
            let run = self.common.runs.number(run.told(line.ground));
            let text: String = text.chars().take(80).collect();
            self.common.letters = self.common.letters.saturating_sub(text.len());
            Some(json!({"t": text, "r": run, "then": level.then, "align": level.align}))
        });
        let label = label.filter(|_| !plant("paper-list-lost"));
        let style = self
            .common
            .style(style)
            .min(if self.common.styles.len() < LOOKS {
                usize::MAX
            } else {
                0
            });
        let look = self.common.paras.number(para.told(style));
        json!({"p": look, "mark": mark, "label": label, "r": words.all})
    }

    /// The words and things of a paragraph, however they are wrapped.
    fn runs(&mut self, kids: &[Node], line: &Line<'_>, out: &mut Words, deep: usize) {
        if deep > 40 {
            return;
        }
        for n in kids {
            if self.common.letters == 0 {
                self.common.cut = true;
                return;
            }
            match &*n.name {
                "r" => self.run(n, line, out),
                "fldSimple" => {
                    self.fields.push(Field {
                        asks: word(n, "instr")
                            .unwrap_or_default()
                            .chars()
                            .take(200)
                            .collect(),
                        says: true,
                        answered: false,
                        form: None,
                    });
                    self.runs(&n.kids, line, out, deep + 1);
                    self.answer(None, line, out);
                    self.fields.pop();
                }
                "sdt" => {
                    if let Some(own) = n.kid("sdtContent") {
                        self.runs(&own.kids, line, out, deep + 1);
                    }
                }
                "oMath" => self.math(n, line, out, &Run::default(), 0),
                "oMathPara" => {
                    for m in n.all("oMath") {
                        self.math(m, line, out, &Run::default(), 0);
                    }
                }
                "AlternateContent" => {
                    for way in &n.kids {
                        self.runs(&way.kids, line, out, deep + 1);
                    }
                }
                name if holder(name) => self.runs(&n.kids, line, out, deep + 1),
                _ => {}
            }
        }
    }

    /// A formula in one line: what stands above a line, then below it.
    fn math(&mut self, n: &Node, line: &Line<'_>, out: &mut Words, look: &Run, deep: usize) {
        if deep > 40 {
            return;
        }
        let raised = |by: i8| Run {
            raise: Some(by),
            ..look.clone()
        };
        let several = |n: Option<&Node>| n.is_some_and(|n| n.kids.len() > 1);
        match &*n.name {
            "r" => {
                let plain = n
                    .at(&["rPr", "sty"])
                    .and_then(val)
                    .is_some_and(|v| v == "p");
                let own = Run {
                    font: Some("Cambria Math".into()),
                    italic: Some(!plain),
                    ..look.clone()
                };
                let (_, number) = self.look(&own, None, line);
                for t in n.all("t") {
                    self.letters(&t.text, number, out);
                }
            }
            "f" => {
                let (_, number) = self.look(look, None, line);
                for (i, part) in ["num", "den"].iter().enumerate() {
                    if i > 0 {
                        self.letters("/", number, out);
                    }
                    let part = n.kid(part);
                    let held = several(part);
                    if held {
                        self.letters("(", number, out);
                    }
                    if let Some(p) = part {
                        self.math(p, line, out, look, deep + 1);
                    }
                    if held {
                        self.letters(")", number, out);
                    }
                }
            }
            "rad" => {
                let (_, number) = self.look(look, None, line);
                self.letters("√", number, out);
                if let Some(e) = n.kid("e") {
                    self.math(e, line, out, look, deep + 1);
                }
            }
            "nary" | "d" => {
                let (_, number) = self.look(look, None, line);
                let props = n.kids.iter().find(|k| k.name.ends_with("Pr"));
                let sign = |k: &str, or: &'static str| {
                    let own = props.and_then(|p| p.kid(k)).map(|s| val(s).unwrap_or(""));
                    own.unwrap_or(or).chars().take(4).collect::<String>()
                };
                if &*n.name == "d" {
                    self.letters(&sign("begChr", "("), number, out);
                    for (i, e) in n.all("e").enumerate() {
                        if i > 0 {
                            self.letters(&sign("sepChr", "|"), number, out);
                        }
                        self.math(e, line, out, look, deep + 1);
                    }
                    self.letters(&sign("endChr", ")"), number, out);
                } else {
                    self.letters(&sign("chr", "∫"), number, out);
                    for (k, by) in [("sub", -1), ("sup", 1)] {
                        if let Some(k) = n.kid(k) {
                            self.math(k, line, out, &raised(by), deep + 1);
                        }
                    }
                    if let Some(e) = n.kid("e") {
                        self.math(e, line, out, look, deep + 1);
                    }
                }
            }
            "sup" | "sub" => {
                let by = if &*n.name == "sup" { 1 } else { -1 };
                for k in &n.kids {
                    self.math(k, line, out, &raised(by), deep + 1);
                }
            }
            name if name.ends_with("Pr") => {}
            _ => {
                for k in &n.kids {
                    self.math(k, line, out, look, deep + 1);
                }
            }
        }
    }

    fn letters(&mut self, text: &str, look: usize, out: &mut Words) {
        let text: String = text
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
            .collect();
        let most = text.floor_char_boundary(self.common.letters.min(text.len()));
        if most < text.len() {
            self.common.cut = true;
        }
        self.common.letters -= most;
        out.say(look, &text[..most]);
    }

    /// Whether what is read now is the question of a field and not its answer.
    fn asking(&self) -> bool {
        self.fields.iter().any(|f| !f.says)
    }
    fn answer(&mut self, look: Option<usize>, line: &Line<'_>, out: &mut Words) -> bool {
        let Some(at) = self.fields.iter().rposition(|f| f.own().is_some()) else {
            return false;
        };
        if self.fields[at].answered || self.asking() {
            return self.fields[at].answered;
        }
        let Some(own) = self.fields[at].own() else {
            return false;
        };
        let look = look.unwrap_or_else(|| self.look(&Run::default(), None, line).1);
        self.fields[at].answered = true;
        out.put(json!({"field": own, "r": look}));
        true
    }

    fn run(&mut self, n: &Node, line: &Line<'_>, out: &mut Words) {
        let props = n.kid("rPr");
        let own = Run::read(props, self.board.look());
        // The lines of a table of contents are links, but do not look like them.
        let contents = |f: &Field| f.asks.trim_start().get(..3) == Some("TOC");
        let plain = self.fields.iter().any(contents);
        let links = self.common.sheet.links.as_deref().filter(|_| plain);
        let named = props
            .and_then(|p| child(p, "rStyle"))
            .filter(|n| links != Some(*n));
        let (all, look) = self.look(&own, named, line);
        // What the file hides is told beside the page, by whoever knows what it says.
        let hidden = all.hidden == Some(true) && !plant("paper-hidden-shown");
        self.pieces(&n.kids, &all, (look, hidden), line, out);
    }
    fn pieces(
        &mut self,
        kids: &[Node],
        all: &Run,
        (look, hidden): (usize, bool),
        line: &Line<'_>,
        out: &mut Words,
    ) {
        for k in kids {
            if &*k.name == "fldChar" {
                self.field(k, look, line, out);
                continue;
            }
            if &*k.name == "instrText" {
                if let Some(f) = self.fields.last_mut().filter(|f| !f.says)
                    && f.asks.len() < 200
                {
                    f.asks.push_str(&k.text);
                }
                continue;
            }
            if hidden || self.asking() {
                continue;
            }
            match &*k.name {
                "t" => {
                    if self.answer(Some(look), line, out) {
                        continue;
                    }
                    let kept = word(k, "space") == Some("preserve");
                    let text = if kept { &*k.text } else { k.text.trim() };
                    let text = signs(text, all.font.as_deref().unwrap_or_default());
                    self.letters(&text, look, out);
                }
                "tab" => self.letters("\t", look, out),
                "ptab" => out.put(json!({
                    "to": match word(k, "alignment") { Some("center") => 1, Some("right") => 2, _ => 0 },
                    "r": look,
                })),
                "cr" => self.letters("\n", look, out),
                "br" => match word(k, "type") {
                    Some("page") => out.put(json!({"break": "page"})),
                    Some("column") => out.put(json!({"break": "column"})),
                    _ => self.letters("\n", look, out),
                },
                "lastRenderedPageBreak" => out.put(json!({"break": "was"})),
                "noBreakHyphen" => self.letters("\u{2011}", look, out),
                "softHyphen" => self.letters("\u{ad}", look, out),
                "sym" => {
                    let code = word(k, "char").and_then(|c| u32::from_str_radix(c, 16).ok());
                    if let Some(c) = code.and_then(char::from_u32) {
                        let font = word(k, "font").unwrap_or_default();
                        self.letters(&signs(c.encode_utf8(&mut [0; 4]), font), look, out);
                    }
                }
                "footnoteReference" | "endnoteReference" => {
                    self.note(k, look, out);
                }
                "footnoteRef" | "endnoteRef" => {
                    if let Some(n) = self.note.clone() {
                        self.letters(&n, look, out);
                    }
                }
                "ruby" => {
                    if let Some(base) = k.kid("rubyBase") {
                        self.runs(&base.kids, line, out, 30);
                    }
                }
                "drawing" | "pict" | "object" => {
                    if self.common.things == 0 {
                        self.common.cut = true;
                        continue;
                    }
                    self.common.things -= 1;
                    for made in thing::things(self, k, line.around) {
                        out.put(json!({"thing": made, "r": look}));
                    }
                }
                "AlternateContent" => {
                    for way in &k.kids {
                        self.pieces(&way.kids, all, (look, hidden), line, out);
                    }
                }
                _ => {}
            }
        }
    }

    fn note(&mut self, n: &Node, look: usize, out: &mut Words) {
        let end = usize::from(&*n.name == "endnoteReference");
        let Some(id) = word(n, "id") else { return };
        // A sign of its own follows in the text.
        let own = word(n, "customMarkFollows").is_some_and(|v| matches!(v, "1" | "true" | "on"));
        let notes = &mut self.common.notes[end];
        if notes.len() >= 5000 {
            self.common.cut = true;
            return;
        }
        notes.push(if own { format!("*{id}") } else { id.to_owned() });
        let at = notes.iter().filter(|n| !n.starts_with('*')).count();
        if !own {
            self.letters(&counted(end == 1, at), look, out);
        }
        if end == 0 {
            out.put(json!({"note": self.common.notes[0].len() - 1}));
        }
    }

    fn field(&mut self, k: &Node, look: usize, line: &Line<'_>, out: &mut Words) {
        match word(k, "fldCharType") {
            Some("begin") if self.fields.len() < FIELDS => {
                let form = k.kid("ffData").and_then(form);
                self.fields.push(Field {
                    asks: String::new(),
                    says: false,
                    answered: false,
                    form,
                });
            }
            Some("separate") => {
                if let Some(f) = self.fields.last_mut() {
                    f.says = true;
                }
            }
            Some("end") => {
                if let Some(f) = self.fields.last_mut() {
                    f.says = true;
                }
                if !self.asking() {
                    self.answer(Some(look), line, out);
                }
                if let Some(text) = self.fields.pop().and_then(|f| f.form)
                    && !self.asking()
                {
                    self.letters(&text, look, out);
                }
            }
            _ => {}
        }
    }
}

/// The number of a note: at the end of a file they are counted in small Roman ones.
pub(super) fn counted(end: bool, at: usize) -> String {
    if end {
        roman_lower(at as u32)
    } else {
        at.to_string()
    }
}

/// What a box to tick or a list to choose from in an old form shows.
fn form(n: &Node) -> Option<String> {
    if let Some(tick) = n.kid("checkBox") {
        let set = tick.kid("checked").or_else(|| tick.kid("default"));
        return Some(if set.is_some_and(on) { "☒" } else { "☐" }.into());
    }
    let list = n.kid("ddList")?;
    let chosen = child(list, "result")
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let entry = list.all("listEntry").nth(chosen)?;
    val(entry).map(|v| v.chars().take(200).collect())
}

/// One length of a floating thing, or nothing where it is left open.
pub(super) fn some_long(n: &Node, key: &str) -> Option<f64> {
    long(n, key).filter(|v| *v > 0.0)
}
