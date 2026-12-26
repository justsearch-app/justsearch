//! What a shape in a place of a layout takes from the layout and the master.
use super::layer::Layer;
use super::store::Part;
use super::tree::Node;

pub(crate) fn placeholder(shape: &Node) -> Option<&Node> {
    let about = shape.kids.iter().find(|k| k.name.starts_with("nv"))?;
    about.at(&["nvPr", "ph"])
}
pub(crate) fn kind_of(ph: &Node) -> &str {
    ph.a("type").unwrap_or("obj")
}
/// The placeholder of a layout or a master that this one takes after.
pub(crate) fn followed<'a>(ph: &Node, part: &'a Part, master: bool) -> Option<&'a Node> {
    let same = |a: &str, b: &str| {
        let title = |k: &str| matches!(k, "title" | "ctrTitle");
        let body = |k: &str| !title(k) && !matches!(k, "dt" | "ftr" | "sldNum" | "hdr");
        a == b || title(a) && title(b) || master && body(a) && b == "body"
    };
    let all = || {
        part.shapes()
            .iter()
            .filter_map(|s| Some((s, placeholder(s)?)))
    };
    let kind = kind_of(ph);
    let index = ph.a("idx");
    let by_index = || all().find(|(_, p)| index.is_some() && p.a("idx") == index);
    let by_kind = || all().find(|(_, p)| same(kind, kind_of(p)));
    if master {
        by_kind()
    } else {
        by_index().or_else(by_kind)
    }
    .map(|(s, _)| s)
}

impl<'a> Layer<'a> {
    /// What stands behind a picture or a frame of this slide, nearest first.
    pub fn framed_after(&self, s: &Node) -> Vec<&'a Node> {
        let Some(ph) = placeholder(s) else {
            return Vec::new();
        };
        let parts = self.behind.iter().enumerate();
        parts
            .filter_map(|(i, p)| followed(ph, p, i + 1 == self.behind.len()))
            .collect()
    }
}
