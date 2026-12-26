//! XML helpers shared by the story, style, property and picture walkers: namespaces,
//! attributes, character references. No DTD is ever read.

use quick_xml::events::{BytesRef, BytesStart};
use quick_xml::name::{Namespace, ResolveResult};

use std::time::Instant;

use crate::{Error, Limits};

pub(crate) fn xml_err(e: quick_xml::Error) -> Error {
    Error::Xml(e.to_string())
}

/// An attribute's value by local name, entities resolved where possible.
pub(crate) fn attr(e: &BytesStart, local: &str) -> Option<String> {
    e.attributes()
        .with_checks(false)
        .flatten()
        .find(|a| a.key.local_name().as_ref() == local)
        .map(|a| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map(|v| v.into_owned())
                .unwrap_or_else(|_| a.value.to_string())
        })
}

/// Character references and the five predefined entities. Anything else (a DTD-declared entity)
/// is dropped: no DTD is ever read.
pub(crate) fn push_ref(out: &mut String, r: &BytesRef) {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        out.push(c);
        return;
    }
    match r.as_ref() {
        "amp" => out.push('&'),
        "lt" => out.push('<'),
        "gt" => out.push('>'),
        "quot" => out.push('"'),
        "apos" => out.push('\''),
        _ => {}
    }
}

const W_NS: [&str; 2] = [
    "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
    "http://purl.oclc.org/ooxml/wordprocessingml/main",
];
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const M_NS: [&str; 2] = [
    "http://schemas.openxmlformats.org/officeDocument/2006/math",
    "http://purl.oclc.org/ooxml/officeDocument/math",
];

/// The namespaces the walkers tell apart; strict (purl.oclc.org) and transitional are the same.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Ns {
    W,
    Mc,
    M,
    Other,
}

pub(crate) fn ns_of(r: &ResolveResult) -> Ns {
    match r {
        ResolveResult::Bound(Namespace(n)) if W_NS.contains(n) => Ns::W,
        ResolveResult::Bound(Namespace(n)) if *n == MC_NS => Ns::Mc,
        ResolveResult::Bound(Namespace(n)) if M_NS.contains(n) => Ns::M,
        _ => Ns::Other,
    }
}

/// Counts XML events and looks at the clock every 4,096th against `Limits::deadline`.
pub(crate) struct Clock {
    deadline: Option<Instant>,
    events: u32,
}

impl Clock {
    pub fn new(limits: &Limits) -> Self {
        Clock {
            deadline: limits.deadline,
            events: 0,
        }
    }

    pub fn tick(&mut self) -> Result<(), Error> {
        self.events = self.events.wrapping_add(1);
        if self.events & 0xFFF == 0 {
            return past(self.deadline);
        }
        Ok(())
    }
}

/// `Err(TimeLimit)` once the deadline has passed.
pub(crate) fn past(deadline: Option<Instant>) -> Result<(), Error> {
    match deadline {
        Some(d) if Instant::now() >= d => Err(Error::TimeLimit),
        _ => Ok(()),
    }
}
