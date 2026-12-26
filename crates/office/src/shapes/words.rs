//! The text of a shape or a cell: what each paragraph and each piece of it looks like, looked up
//! from the text itself through its shape, layout and master to the defaults of the deck.
mod signs;
use super::paint::{Color, Fill, Look, told};
use super::tree::Node;
use serde_json::{Value, json};
pub(crate) use signs::{known_signs, sign_font};

/// Where the look of a text comes from, nearest first.
pub(crate) struct Styles<'a> {
    /// Lists of nine levels: `lstStyle`, or one kind of `txStyles`.
    pub lists: Vec<&'a Node>,
    /// How many of them are the shape's own or its placeholder's: they go before `color`.
    pub own: usize,
    /// The colour, font and weight that a shape's or table's style gives its text.
    pub color: Option<Color>,
    pub bold: Option<bool>,
    pub font: Option<String>,
    pub look: &'a Look<'a>,
    /// The number of the slide, for a field that shows it.
    pub number: usize,
    pub links: &'a dyn Fn(&str) -> bool,
}

const LEVELS: [&str; 9] = [
    "lvl1pPr", "lvl2pPr", "lvl3pPr", "lvl4pPr", "lvl5pPr", "lvl6pPr", "lvl7pPr", "lvl8pPr",
    "lvl9pPr",
];
const PARAGRAPHS: usize = 4000;
const PIECES: usize = 2000;

pub(crate) fn plain(body: &Node) -> bool {
    !body.all("p").any(|p| {
        p.kids
            .iter()
            .any(|r| r.kid("t").is_some_and(|t| !t.text.trim().is_empty()))
    })
}

pub(crate) fn paragraphs(body: &Node, styles: &Styles<'_>, left: &mut usize) -> Vec<Value> {
    let mut counts = [0u32; 9];
    let mut kinds: [String; 9] = Default::default();
    body.all("p")
        .take(PARAGRAPHS)
        .map(|p| {
            let own = p.kid("pPr");
            let level = own.and_then(|p| p.n("lvl")).unwrap_or(0.0).clamp(0.0, 8.0) as usize;
            let lists: Vec<_> = styles.lists.iter().map(|s| s.kid(LEVELS[level])).collect();
            let sources: Vec<&Node> = own.into_iter().chain(lists.iter().copied().flatten()).collect();
            let given = |key: &str| sources.iter().find_map(|s| s.pt(key));
            let said = |key: &str| sources.iter().find_map(|s| s.a(key));
            let space = |key: &str| {
                sources.iter().find_map(|s| s.kid(key)).and_then(|s| {
                    let pct = s.kid("spcPct").and_then(|v| v.share("val"));
                    let pts = s.kid("spcPts").and_then(|v| v.n("val"));
                    // Shares above, points below zero, so that one number says which.
                    pct.map(|v| v.clamp(0.0, 20.0)).or_else(|| Some(-(pts? / 100.0).clamp(0.0, 2000.0)))
                })
            };
            let faces = Faces {
                own: lists.iter().take(styles.own).copied().flatten().filter_map(|l| l.kid("defRPr")).collect(),
                far: lists.iter().skip(styles.own).copied().flatten().filter_map(|l| l.kid("defRPr")).collect(),
                styles,
            };
            let mut runs = Vec::new();
            for r in &p.kids {
                if *left == 0 || runs.len() >= PIECES {
                    break;
                }
                let props = r.kid("rPr");
                let text = match &*r.name {
                    "br" => "\n".into(),
                    "r" | "fld" => {
                        let own = r.kid("t").map_or("", |t| t.text.as_str());
                        if r.a("type") == Some("slidenum") {
                            styles.number.to_string()
                        } else {
                            own.replace('\u{b}', "\n")
                        }
                    }
                    // A formula by its letters.
                    "m" | "oMath" | "oMathPara" => letters(r),
                    _ => continue,
                };
                let text: String = text.chars().take(*left).filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
                *left -= text.chars().count().min(*left);
                if !text.is_empty() {
                    runs.push(faces.run(&text, props));
                }
            }
            let first = p.kids.iter().find(|k| matches!(&*k.name, "r" | "fld" | "br")).and_then(|r| r.kid("rPr"));
            let size = faces.size(first.or(p.kid("endParaRPr")));
            let filled = runs.iter().any(|r| r["t"].as_str().is_some_and(|t| !t.trim().is_empty()));
            let mark = sources.iter().find_map(|s| {
                s.kids.iter().find(|k| matches!(&*k.name, "buNone" | "buChar" | "buAutoNum" | "buBlip"))
            });
            let numbered = mark.filter(|m| &*m.name == "buAutoNum" && filled);
            for deeper in counts.iter_mut().skip(level + 1) {
                *deeper = 0;
            }
            if filled && numbered.is_none() {
                counts[level] = 0;
            }
            let sign = mark.filter(|_| filled).and_then(|m| match &*m.name {
                "buChar" => {
                    let font = sources.iter().find_map(|s| s.kid("buFont")).and_then(|f| f.a("typeface"));
                    Some(known_signs(m.a("char")?, font.unwrap_or_default()))
                }
                "buAutoNum" => {
                    let kind = m.a("type").unwrap_or("arabicPeriod");
                    if kinds[level] != kind {
                        counts[level] = 0;
                        kinds[level] = kind.into();
                    }
                    let start = m.n("startAt").unwrap_or(1.0).clamp(1.0, 32_767.0) as u32;
                    counts[level] += 1;
                    Some(counted(kind, start + counts[level] - 1))
                }
                "buBlip" => Some("•".into()),
                _ => None,
            });
            let bullet = sign.filter(|s| !s.trim().is_empty()).map(|sign| {
                let color = sources
                    .iter()
                    .find_map(|s| s.kids.iter().find(|k| matches!(&*k.name, "buClr" | "buClrTx")))
                    .and_then(|c| styles.look.color(c, None))
                    .or_else(|| faces.color(first));
                let share = sources
                    .iter()
                    .find_map(|s| s.kids.iter().find(|k| matches!(&*k.name, "buSzPct" | "buSzPts" | "buSzTx")));
                let size = share.map_or(size, |s| match &*s.name {
                    "buSzPct" => size * s.share("val").unwrap_or(1.0).clamp(0.25, 4.0),
                    "buSzPts" => s.n("val").map_or(size, |v| v / 100.0),
                    _ => size,
                });
                json!({"t": sign.chars().take(12).collect::<String>(), "size": rounded(size), "color": color.map(told)})
            });
            json!({
                "align": match said("algn").unwrap_or("l") {
                    "ctr" => "center",
                    "r" => "right",
                    "just" | "dist" | "justLow" => "justify",
                    _ => "left",
                },
                "left": rounded(given("marL").unwrap_or(0.0).clamp(0.0, 4000.0)),
                "first": rounded(given("indent").unwrap_or(0.0).clamp(-4000.0, 4000.0)),
                "line": space("lnSpc").map(rounded),
                "before": rounded(space("spcBef").unwrap_or(0.0)),
                "after": rounded(space("spcAft").unwrap_or(0.0)),
                "back": said("rtl").is_some_and(|v| v == "1" || v == "true"),
                "size": rounded(size),
                "bullet": bullet,
                "runs": runs,
            })
        })
        .collect()
}

pub(crate) fn letters(n: &Node) -> String {
    let mut out = if matches!(&*n.name, "t" | "text") {
        n.text.clone()
    } else {
        String::new()
    };
    for k in &n.kids {
        out.push_str(&letters(k));
    }
    out
}

struct Faces<'a> {
    own: Vec<&'a Node>,
    far: Vec<&'a Node>,
    styles: &'a Styles<'a>,
}
impl<'a> Faces<'a> {
    fn sources(&self, props: Option<&'a Node>) -> impl Iterator<Item = &'a Node> {
        props
            .into_iter()
            .chain(self.own.iter().copied())
            .chain(self.far.iter().copied())
    }
    fn size(&self, props: Option<&'a Node>) -> f64 {
        self.sources(props)
            .find_map(|s| s.n("sz"))
            .map_or(18.0, |v| v / 100.0)
            .clamp(1.0, 4000.0)
    }
    fn color(&self, props: Option<&'a Node>) -> Option<Color> {
        let look = self.styles.look;
        let of = |s: &Node| match look.fill(s, None)? {
            Fill::Color(c) => Some(c),
            Fill::Blend(stops, ..) => stops.first().map(|s| s.1),
            Fill::None => Some([0.0; 4]),
            _ => None,
        };
        props
            .and_then(of)
            .or_else(|| self.own.iter().find_map(|s| of(s)))
            .or(self.styles.color)
            .or_else(|| self.far.iter().find_map(|s| of(s)))
            .or_else(|| look.scheme("tx1"))
    }
    /// The line drawn around its letters.
    fn edge(&self, props: Option<&'a Node>) -> Value {
        let line = self.sources(props).find_map(|s| s.kid("ln"));
        let color = line.and_then(|l| match self.styles.look.fill(l, None)? {
            Fill::Color(c) => Some(c),
            Fill::Blend(stops, ..) => stops.first().map(|s| s.1),
            _ => None,
        });
        match color {
            Some(c) if !crate::hidden::plant("slides-letters-without-their-line") => {
                let wide = line.and_then(|l| l.pt("w")).unwrap_or(0.75);
                json!({"color": told(c), "width": rounded(wide.clamp(0.0, 100.0))})
            }
            _ => Value::Null,
        }
    }
    fn run(&self, text: &str, props: Option<&'a Node>) -> Value {
        let on = |key: &str| self.sources(props).find_map(|s| s.on(key));
        let said = |key: &str| self.sources(props).find_map(|s| s.a(key));
        let theme = self.styles.look.theme;
        let link = props
            .and_then(|p| p.kid("hlinkClick"))
            .and_then(|h| h.r("id"))
            .is_some_and(|id| (self.styles.links)(id));
        // A sign of a sign font stands for the character it looks like.
        let sign = props
            .and_then(|p| p.kid("sym"))
            .and_then(|f| f.a("typeface"));
        let latin = props
            .and_then(|p| p.kid("latin"))
            .and_then(|f| f.a("typeface"));
        let special = [sign, latin].into_iter().flatten().find(|f| sign_font(f));
        let text = match special {
            Some(font)
                if text.chars().any(|c| ('\u{f000}'..='\u{f0ff}').contains(&c))
                    || latin == Some(font) =>
            {
                known_signs(text, font)
            }
            _ => text.to_owned(),
        };
        let face = |props: Option<&'a Node>| {
            let near = props.into_iter().chain(self.own.iter().copied());
            let of = |s: &'a Node| s.kid("latin").and_then(|f| f.a("typeface"));
            near.into_iter()
                .find_map(of)
                .or(self.styles.font.as_deref())
                .or_else(|| self.far.iter().find_map(|s| of(s)))
                .unwrap_or("+mn-lt")
                .to_owned()
        };
        let color = if link {
            self.styles
                .look
                .scheme("hlink")
                .or_else(|| self.color(props))
        } else {
            self.color(props)
        };
        let raise = self
            .sources(props)
            .find_map(|s| s.share("baseline"))
            .unwrap_or(0.0);
        let bold = props
            .and_then(|p| p.on("b"))
            .or_else(|| self.own.iter().find_map(|s| s.on("b")))
            .or(self.styles.bold)
            .or_else(|| on("b"));
        json!({
            "t": text,
            "size": rounded(self.size(props)),
            "color": color.map(told),
            "edge": self.edge(props),
            "mark": props.and_then(|p| p.kid("highlight")).and_then(|h| self.styles.look.color(h, None)).map(told),
            "font": font_name(theme.font(&face(props))),
            "bold": bold.unwrap_or(false),
            "italic": on("i").unwrap_or(false),
            "under": link || said("u").is_some_and(|u| u != "none"),
            "struck": said("strike").is_some_and(|u| u != "noStrike"),
            "caps": match said("cap") { Some("all") => 2, Some("small") => 1, _ => 0 },
            "raise": rounded(raise.clamp(-1.0, 1.0)),
            "apart": rounded(said("spc").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.0).clamp(-10_000.0, 10_000.0) / 100.0),
        })
    }
}

pub(crate) fn rounded(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Only what a font can be called; the window sets it as a name and nothing else.
pub(crate) fn font_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        .take(64)
        .collect::<String>()
        .trim()
        .into()
}

fn counted(kind: &str, n: u32) -> String {
    let body = if kind.starts_with("alpha") {
        let mut s = String::new();
        // After z comes aa, bb and so on.
        let letter = char::from(b'a' + ((n - 1) % 26) as u8);
        for _ in 0..=((n - 1) / 26).min(10) {
            s.push(letter);
        }
        s
    } else if kind.starts_with("roman") {
        roman(n)
    } else {
        n.to_string()
    };
    let body = if kind.contains("Uc") {
        body.to_uppercase()
    } else {
        body
    };
    if kind.ends_with("ParenBoth") {
        format!("({body})")
    } else if kind.ends_with("ParenR") {
        format!("{body})")
    } else if kind.ends_with("Period") {
        format!("{body}.")
    } else {
        body
    }
}
fn roman(mut n: u32) -> String {
    let mut out = String::new();
    for (v, s) in [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ] {
        while n >= v && out.len() < 40 {
            out.push_str(s);
            n -= v;
        }
    }
    out
}

/// How a text stands in its shape, from its own properties through those of its placeholders.
pub(crate) fn frame(bodies: &[&Node]) -> Value {
    let props: Vec<_> = bodies.iter().filter_map(|b| b.kid("bodyPr")).collect();
    let said = |key: &str| props.iter().find_map(|p| p.a(key));
    let given = |key: &str, usual: f64| {
        rounded(
            props
                .iter()
                .find_map(|p| p.pt(key))
                .unwrap_or(usual)
                .clamp(-1000.0, 1000.0),
        )
    };
    let fit = props.first().and_then(|p| p.kid("normAutofit"));
    let turn = match said("vert").unwrap_or("horz") {
        "vert" | "eaVert" | "wordArtVert" | "mongolianVert" => 90,
        "vert270" => 270,
        _ => 0,
    };
    json!({
        "inset": [given("lIns", 7.2), given("tIns", 3.6), given("rIns", 7.2), given("bIns", 3.6)],
        "anchor": match said("anchor").unwrap_or("t") { "ctr" => "middle", "b" => "bottom", _ => "top" },
        "middle": said("anchorCtr").is_some_and(|v| v == "1" || v == "true"),
        "wrap": said("wrap") != Some("none"),
        "turn": turn,
        "tilt": rounded(props.first().and_then(|p| p.n("rot")).unwrap_or(0.0) / 60_000.0 % 360.0),
        "columns": props.iter().find_map(|p| p.n("numCol")).unwrap_or(1.0).clamp(1.0, 16.0) as u32,
        "gap": given("spcCol", 0.0),
        "scale": rounded(fit.and_then(|f| f.share("fontScale")).unwrap_or(1.0).clamp(0.1, 1.0)),
        "tighter": rounded(fit.and_then(|f| f.share("lnSpcReduction")).unwrap_or(0.0).clamp(0.0, 0.9)),
        "fits": props.iter().any(|p| p.kid("normAutofit").is_some())
            && !props.first().is_some_and(|p| p.kid("noAutofit").is_some() || p.kid("spAutoFit").is_some()),
    })
}
