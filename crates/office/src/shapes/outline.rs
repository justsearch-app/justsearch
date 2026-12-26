//! The outline of a shape in points, from a preset's name or from its own path (ECMA-376
//! Part 1, 20.1.9 and 20.1.10.56).
mod arrows;
mod bands;
mod boxes;
mod callouts;
mod drawings;
mod flow;
mod lines;
mod pen;
mod signs;
mod solids;

use super::tree::Node;
use pen::Path;
use pen::boxed;
use std::collections::HashMap;

pub(crate) struct Outline {
    pub paths: Vec<Path>,
    /// Where its text stands: left, top, right and bottom, measured in the shape.
    pub text: [f64; 4],
}

/// The size of a shape that has a name, and what the file says otherwise about it.
struct Frame<'a> {
    w: f64,
    h: f64,
    /// A setting by its number, or its usual value.
    adjust: &'a dyn Fn(usize, f64) -> f64,
}
impl Frame<'_> {
    /// A setting as a share of the shape, from none to the most it may be.
    fn share(&self, i: usize, usual: f64, most: f64) -> f64 {
        (self.adjust)(i, usual).clamp(0.0, most) / 100_000.0
    }
    /// Where the text stands in a shape with round corners: they take it inwards.
    fn inset(&self, r: f64) -> Option<[f64; 4]> {
        let i = r * 0.292_89;
        Some([i, i, self.w - i, self.h - i])
    }
    /// Where the text stands in a circle.
    fn circle(&self) -> Option<[f64; 4]> {
        let (near, far) = (0.146_45, 0.853_55);
        Some([self.w * near, self.h * near, self.w * far, self.h * far])
    }
    /// Where the tail of a callout ends, by its usual shares from the middle.
    fn tail(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.w / 2.0 + (self.adjust)(1, x) / 100_000.0 * self.w,
            self.h / 2.0 + (self.adjust)(2, y) / 100_000.0 * self.h,
        )
    }
}

/// Its paths, and where its text stands if not in all of it.
type Known = Option<(Vec<Path>, Option<[f64; 4]>)>;

fn known(name: &str, f: &Frame<'_>) -> Known {
    let all = [
        boxes::known,
        arrows::known,
        signs::known,
        solids::known,
        drawings::known,
        callouts::known,
        lines::known,
        flow::known,
        bands::known,
    ];
    all.iter().find_map(|kind| kind(name, f))
}

pub(crate) fn outline(props: Option<&Node>, w: f64, h: f64) -> Outline {
    let frame = [0.0, 0.0, w, h];
    if let Some(own) = props.and_then(|p| p.kid("custGeom"))
        && let Some(done) = custom(own, w, h)
    {
        return done;
    }
    let preset = props.and_then(|p| p.kid("prstGeom"));
    let name = preset.and_then(|p| p.a("prst")).unwrap_or("rect");
    let set = preset.and_then(|p| p.kid("avLst"));
    let adjust = |i: usize, usual: f64| -> f64 {
        let names = [format!("adj{i}"), "adj".to_owned()];
        set.and_then(|s| {
            s.all("gd").find(|g| {
                g.a("name")
                    .is_some_and(|n| n == names[0] || i == 1 && n == names[1])
            })
        })
        .and_then(|g| {
            g.a("fmla")?
                .strip_prefix("val ")?
                .trim()
                .parse::<f64>()
                .ok()
        })
        .filter(|v| v.is_finite() && v.abs() < 1e9)
        .unwrap_or(usual)
    };
    let Some((paths, text)) = known(
        name,
        &Frame {
            w,
            h,
            adjust: &adjust,
        },
    ) else {
        return Outline {
            paths: vec![boxed(0.0, 0.0, w, h)],
            text: frame,
        };
    };
    Outline {
        paths,
        text: text.unwrap_or(frame),
    }
}

/// A shape with a path of its own, written with formulas over its size.
fn custom(own: &Node, w: f64, h: f64) -> Option<Outline> {
    let e = 12_700.0;
    let (we, he) = (w * e, h * e);
    let s = we.min(he);
    let mut names: HashMap<String, f64> = [
        ("l", 0.0),
        ("t", 0.0),
        ("r", we),
        ("b", he),
        ("w", we),
        ("h", he),
        ("hc", we / 2.0),
        ("vc", he / 2.0),
        ("ss", s),
        ("ls", we.max(he)),
        ("cd2", 10_800_000.0),
        ("cd4", 5_400_000.0),
        ("cd8", 2_700_000.0),
        ("3cd4", 16_200_000.0),
        ("3cd8", 8_100_000.0),
        ("5cd8", 13_500_000.0),
        ("7cd8", 18_900_000.0),
    ]
    .map(|(k, v)| (k.to_owned(), v))
    .into();
    for n in [2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 16.0, 32.0] {
        for (name, v) in [("wd", we), ("hd", he), ("ssd", s)] {
            names.insert(format!("{name}{n}"), v / n);
        }
    }
    let value = |names: &HashMap<String, f64>, word: &str| -> f64 {
        word.parse::<f64>()
            .ok()
            .or_else(|| names.get(word).copied())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    };
    for list in ["avLst", "gdLst"] {
        for g in own.kid(list).map_or(&[][..], |l| &l.kids).iter().take(4000) {
            if let (Some(name), Some(f)) = (g.a("name"), g.a("fmla")) {
                let words: Vec<_> = f.split_whitespace().take(4).collect();
                let v = |i: usize| words.get(i).map_or(0.0, |w| value(&names, w));
                let done = formula(words.first().copied().unwrap_or_default(), v(1), v(2), v(3));
                names.insert(name.into(), if done.is_finite() { done } else { 0.0 });
            }
        }
    }
    let mut paths = Vec::new();
    for one in own.kid("pathLst")?.all("path").take(400) {
        // A path may have a measure of its own.
        let own_size = |key, whole: f64| {
            one.n(key)
                .filter(|v| *v > 0.0)
                .map_or(1.0 / e, |v| whole / v)
        };
        let (sx, sy) = (own_size("w", w), own_size("h", h));
        let mut path = Path::new();
        path.line = one.on("stroke").unwrap_or(true);
        match one.a("fill") {
            Some("none") => path.fill = false,
            Some("lighten") => path.light = 0.4,
            Some("lightenLess") => path.light = 0.2,
            Some("darken") => path.light = -0.4,
            Some("darkenLess") => path.light = -0.2,
            _ => {}
        }
        for step in &one.kids {
            let pts: Vec<_> = step
                .all("pt")
                .take(3)
                .map(|p| {
                    let part = |k| p.a(k).map_or(0.0, |w| value(&names, w));
                    (part("x") * sx, part("y") * sy)
                })
                .collect();
            path = match (&*step.name, pts.as_slice()) {
                ("moveTo", [p, ..]) => path.m(p.0, p.1),
                ("lnTo", [p, ..]) => path.l(p.0, p.1),
                ("cubicBezTo", [a, b, c]) => path.c(*a, *b, *c),
                ("quadBezTo", [a, b, ..]) => path.q(*a, *b),
                ("close", _) => path.z(),
                ("arcTo", _) => {
                    let part = |k| step.a(k).map_or(0.0, |w| value(&names, w));
                    path.arc(
                        part("wR") * sx,
                        part("hR") * sy,
                        part("stAng") / 60_000.0,
                        part("swAng") / 60_000.0,
                    )
                }
                _ => path,
            };
        }
        if !path.d.is_empty() {
            paths.push(path);
        }
    }
    let text = own.kid("rect").map_or([0.0, 0.0, w, h], |r| {
        let part = |k| r.a(k).map_or(0.0, |w| value(&names, w)) / e;
        [part("l"), part("t"), part("r"), part("b")]
    });
    let text = if text[2] > text[0] && text[3] > text[1] {
        text
    } else {
        [0.0, 0.0, w, h]
    };
    Some(Outline { paths, text })
}

fn formula(op: &str, x: f64, y: f64, z: f64) -> f64 {
    let turn = |v: f64| (v / 60_000.0).to_radians();
    let back = |v: f64| v.to_degrees() * 60_000.0;
    match op {
        "*/" => x * y / z,
        "+-" => x + y - z,
        "+/" => (x + y) / z,
        "?:" => {
            if x > 0.0 {
                y
            } else {
                z
            }
        }
        "abs" => x.abs(),
        "at2" => back(y.atan2(x)),
        "cat2" => x * z.atan2(y).cos(),
        "sat2" => x * z.atan2(y).sin(),
        "cos" => x * turn(y).cos(),
        "sin" => x * turn(y).sin(),
        "tan" => x * turn(y).tan(),
        "max" => x.max(y),
        "min" => x.min(y),
        "mod" => (x * x + y * y + z * z).sqrt(),
        "pin" => y.max(x).min(z),
        "sqrt" => x.sqrt(),
        _ => x,
    }
}
