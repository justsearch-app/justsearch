//! One part of the package as a small tree, bounded in depth and in the number of its elements.
use crate::readers::{Xml, walk_all};
use crate::{Error, Limits};

/// Deepest nesting of a slide's part; ordinary ones stay under forty.
const DEPTH: usize = 160;
const ELEMENTS: usize = 400_000;

#[derive(Default, Debug, Clone)]
pub(crate) struct Node {
    pub name: Box<str>,
    attrs: Vec<(Box<str>, Box<str>)>,
    pub kids: Vec<Node>,
    pub text: String,
}

impl Node {
    pub fn read(xml: &str, l: &Limits) -> Result<Self, Error> {
        Self::each(xml, l, 0, &mut |_, _| Ok(()))
    }

    /// The same, where whatever ends `deep` elements down goes to `take` with the name of what
    /// holds it, instead of into the tree: a long file is never whole in memory. 0 for no such.
    pub fn each(
        xml: &str,
        l: &Limits,
        deep: usize,
        take: &mut dyn FnMut(&str, Self) -> Result<(), Error>,
    ) -> Result<Self, Error> {
        let mut limits = l.clone();
        limits.max_depth = limits.max_depth.min(DEPTH);
        let mut open = vec![Self::default()];
        let mut count = 0;
        let mut root: Option<Box<str>> = None;
        walk_all(xml, &limits, |e| {
            match e {
                Xml::Start(name, e) => {
                    count += 1;
                    root.get_or_insert_with(|| name.into());
                    if count > ELEMENTS {
                        return Err(Error::TooLarge("slide elements"));
                    }
                    let attrs = e
                        .attributes()
                        .with_checks(false)
                        .flatten()
                        .map(|a| {
                            let value = a
                                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                .map_or_else(|_| a.value.to_string(), |v| v.into_owned());
                            (a.key.as_ref().into(), value.into())
                        })
                        .collect();
                    open.push(Self {
                        name: name.into(),
                        attrs,
                        ..Self::default()
                    });
                }
                Xml::Text(t) => {
                    if let Some(n) = open.last_mut() {
                        n.text.push_str(t);
                    }
                }
                Xml::End(_) => {
                    let at = open.len() - 1;
                    if let Some(done) = open.pop()
                        && let Some(n) = open.last_mut()
                    {
                        // Space between elements says nothing.
                        let mut done = done;
                        // The words of an OpenDocument chart stand in many places.
                        let open_doc = root.as_deref() == Some("document-content");
                        if !open_doc
                            && !matches!(
                                &*done.name,
                                "t" | "v"
                                    | "text"
                                    | "tableStyleId"
                                    | "formatCode"
                                    | "separator"
                                    | "x"
                                    | "y"
                                    | "col"
                                    | "colOff"
                                    | "row"
                                    | "rowOff"
                                    | "instrText"
                                    | "posOffset"
                                    | "align"
                            )
                        {
                            done.text = String::new();
                        }
                        if &*done.name == "AlternateContent" {
                            done.one_way();
                        }
                        if deep > 0 && at == deep {
                            count = 0;
                            take(&n.name, done)?;
                        } else {
                            n.kids.push(done);
                        }
                    }
                }
            }
            Ok(())
        })?;
        open.pop()
            .and_then(|mut n| n.kids.pop())
            .ok_or_else(|| Error::Xml("empty part".into()))
    }

    /// What is told in several ways is kept in one: the plain one, often a picture, where the
    /// others need more than is known here; the first where there is no plain one.
    fn one_way(&mut self) {
        let drawn = |k: &Self| {
            let needs = k.a("Requires").unwrap_or_default();
            &*k.name == "Choice" && matches!(needs, "wps" | "wpg" | "wpc")
        };
        // The shapes of a Word file are read as they are; their plain way is one of long ago.
        let plain = self.kids.iter().position(drawn).or_else(|| {
            let plain = |k: &Self| &*k.name == "Fallback" && !k.kids.is_empty();
            self.kids.iter().position(plain)
        });
        if let Some(plain) = plain {
            self.kids.swap(0, plain);
        }
        self.kids.truncate(1);
    }

    /// All relationships named here or anywhere below.
    pub fn links(&self, all: &mut std::collections::HashSet<Box<str>>) {
        let named = self
            .attrs
            .iter()
            .filter(|(k, _)| k.contains(':') && !k.starts_with("xmlns"));
        all.extend(named.map(|(_, v)| v.clone()));
        self.kids.iter().for_each(|k| k.links(all));
    }

    /// An element nobody wrote, to ask the same questions with.
    pub fn made(name: &str, kids: Vec<Self>) -> Self {
        Self {
            name: name.into(),
            kids,
            ..Self::default()
        }
    }
    /// An element that only says one value, and one that only holds words.
    pub fn val(name: &str, value: &str) -> Self {
        Self::made(name, Vec::new()).with("val", value)
    }
    pub fn said(name: &str, text: &str) -> Self {
        let mut own = Self::made(name, Vec::new());
        text.clone_into(&mut own.text);
        own
    }
    /// A length in points, as it is written.
    pub fn long(points: f64) -> String {
        (points * 12_700.0).round().to_string()
    }
    pub fn with(mut self, key: &str, value: &str) -> Self {
        self.attrs.push((key.into(), value.into()));
        self
    }

    /// An attribute without a prefix.
    pub fn a(&self, key: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| **k == *key).map(|a| &*a.1)
    }
    /// An attribute with a prefix, as the one that names a relationship.
    pub fn r(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.split_once(':').is_some_and(|(_, k)| k == key))
            .map(|a| &*a.1)
    }
    pub fn attributes(&self) -> &[(Box<str>, Box<str>)] {
        &self.attrs
    }
    pub fn n(&self, key: &str) -> Option<f64> {
        let v: f64 = self.a(key)?.trim().parse().ok()?;
        (v.is_finite() && v.abs() < 1e12).then_some(v)
    }
    /// A share as a whole number of thousandths of a percent, or written with a percent sign.
    pub fn share(&self, key: &str) -> Option<f64> {
        let v = self.a(key)?.trim();
        let share = match v.strip_suffix('%') {
            Some(v) => v.parse::<f64>().ok()? / 100.0,
            None => v.parse::<f64>().ok()? / 100_000.0,
        };
        (share.is_finite() && share.abs() < 1e6).then_some(share)
    }
    /// A length in points.
    pub fn pt(&self, key: &str) -> Option<f64> {
        self.n(key).map(|v| v / 12_700.0)
    }
    pub fn on(&self, key: &str) -> Option<bool> {
        self.a(key).map(|v| matches!(v, "1" | "true" | "on"))
    }
    pub fn kid(&self, name: &str) -> Option<&Self> {
        self.kids.iter().find(|k| *k.name == *name)
    }
    pub fn at(&self, path: &[&str]) -> Option<&Self> {
        path.iter().try_fold(self, |n, name| n.kid(name))
    }
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.kids.iter().filter(move |k| *k.name == *name)
    }
    /// The first such element anywhere below, in the order of the file.
    pub fn deep(&self, name: &str) -> Option<&Self> {
        self.kids.iter().find_map(|k| {
            if *k.name == *name {
                Some(k)
            } else {
                k.deep(name)
            }
        })
    }
}
