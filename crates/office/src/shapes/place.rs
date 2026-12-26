//! Where shapes stand, also in groups that are turned, mirrored and stretched.
use super::rounded;
use super::tree::Node;

/// Where a shape stands: its frame before it is turned and mirrored about its middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub middle: (f64, f64),
    pub size: (f64, f64),
    pub turn: f64,
    pub flip: (bool, bool),
}
/// What a group does to the places in it.
#[derive(Clone, Copy)]
pub(crate) struct Group {
    pub own: Place,
    pub from: (f64, f64),
    pub scale: (f64, f64),
}
impl Place {
    pub fn read(x: &Node) -> Option<Self> {
        let (off, ext) = (x.kid("off")?, x.kid("ext")?);
        let size = (ext.pt("cx")?.max(0.0), ext.pt("cy")?.max(0.0));
        Some(Self {
            middle: (off.pt("x")? + size.0 / 2.0, off.pt("y")? + size.1 / 2.0),
            size,
            turn: x.n("rot").unwrap_or(0.0) / 60_000.0 % 360.0,
            flip: (
                x.on("flipH").unwrap_or(false),
                x.on("flipV").unwrap_or(false),
            ),
        })
    }
    pub fn within(mut self, groups: &[Group]) -> Self {
        for g in groups.iter().rev() {
            let c = (
                (self.middle.0 - g.from.0) * g.scale.0,
                (self.middle.1 - g.from.1) * g.scale.1,
            );
            // Lying on its side, a shape is stretched the other way.
            let lying = (45.0..135.0).contains(&self.turn.rem_euclid(180.0));
            let (sx, sy) = if lying {
                (g.scale.1, g.scale.0)
            } else {
                g.scale
            };
            self.size = (self.size.0 * sx, self.size.1 * sy);
            let (mut x, mut y) = (c.0 - g.own.size.0 / 2.0, c.1 - g.own.size.1 / 2.0);
            if g.own.flip.0 {
                x = -x;
            }
            if g.own.flip.1 {
                y = -y;
            }
            if g.own.flip.0 != g.own.flip.1 {
                self.turn = -self.turn;
            }
            self.flip = (self.flip.0 != g.own.flip.0, self.flip.1 != g.own.flip.1);
            let (sin, cos) = g.own.turn.to_radians().sin_cos();
            self.middle = (
                g.own.middle.0 + x * cos - y * sin,
                g.own.middle.1 + x * sin + y * cos,
            );
            self.turn += g.own.turn;
        }
        self.turn %= 360.0;
        self
    }
    pub fn sound(&self) -> bool {
        [
            self.middle.0,
            self.middle.1,
            self.size.0,
            self.size.1,
            self.turn,
        ]
        .iter()
        .all(|v| v.is_finite() && v.abs() < 200_000.0)
    }
}

pub(crate) fn at(p: &Place) -> [f64; 4] {
    [
        p.middle.0 - p.size.0 / 2.0,
        p.middle.1 - p.size.1 / 2.0,
        p.size.0,
        p.size.1,
    ]
    .map(rounded)
}
