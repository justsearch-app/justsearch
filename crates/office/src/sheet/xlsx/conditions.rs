//! The rules of a sheet that change how its cells look.
use super::styles::{Changing, Styles};
use super::{area, on};
use crate::readers::Xml;
use crate::sheet::formula::Sign;
use crate::sheet::look::Color;
use crate::sheet::number;
use crate::sheet::rules::{AREAS, Area, Change, Found, Part, Point, RULES, Rule, When};
use crate::xlsx::decode;
use crate::xml::attr;
use std::sync::Arc;

/// What stands in a sheet's part beside its cells.
#[derive(Default)]
pub struct Gathered {
    pub found: Found,
    pub tables: bool,
    pub drawing: bool,
    areas: Vec<Area>,
    from: usize,
    /// The rule that is read, the formulas in it, and what stands in the one that is.
    rule: Option<Raw>,
    change: Option<Changing>,
    text: Option<String>,
}

#[derive(Default)]
pub struct Raw {
    kind: String,
    sign: String,
    words: String,
    order: i64,
    stop: bool,
    percent: bool,
    lowest: bool,
    count: u32,
    above: bool,
    equal: bool,
    plain: bool,
    change: Option<usize>,
    formulas: Vec<String>,
    points: Vec<Point>,
    colors: Vec<Color>,
    own: Option<Change>,
}

pub fn areas(text: &str) -> Vec<Area> {
    text.split_whitespace()
        .take(AREAS)
        .filter_map(area)
        .collect()
}

impl Gathered {
    /// Rules stand after the cells, those of later versions of Excel at the end of the part.
    /// True for what belongs to one.
    pub fn see(&mut self, e: &Xml<'_>, styles: &Styles) -> bool {
        if let Some(change) = &mut self.change {
            if matches!(e, Xml::End("dxf")) {
                let own = self.change.take().map(|c| c.change);
                if let Some(rule) = &mut self.rule {
                    rule.own = own;
                }
            } else {
                change.see(e, &styles.colors);
            }
            return true;
        }
        match e {
            Xml::Start("tablePart", _) => self.tables = true,
            Xml::Start("drawing", _) => self.drawing = true,
            Xml::Start("conditionalFormatting", e) => {
                self.areas = attr(e, "sqref").map_or_else(Vec::new, |t| areas(&t));
                self.from = self.found.rules.len();
            }
            Xml::Start("cfRule", e) if self.found.rules.len() < RULES => {
                let yes = |key, usual| on(e, key).unwrap_or(usual);
                self.rule = Some(Raw {
                    kind: attr(e, "type").unwrap_or_default(),
                    sign: attr(e, "operator").unwrap_or_default(),
                    words: decode(&attr(e, "text").unwrap_or_default()),
                    order: number(e, "priority").unwrap_or(i64::MAX),
                    stop: yes("stopIfTrue", false),
                    percent: yes("percent", false),
                    lowest: yes("bottom", false),
                    count: number(e, "rank").unwrap_or(10),
                    above: yes("aboveAverage", true),
                    equal: yes("equalAverage", false),
                    plain: attr(e, "stdDev").is_none(),
                    change: number(e, "dxfId"),
                    ..Raw::default()
                });
            }
            Xml::Start("dxf", _) if self.rule.is_some() => self.change = Some(Changing::default()),
            Xml::Start("cfvo", e) => {
                let value = attr(e, "val").unwrap_or_default();
                let plain = value.trim().parse::<f64>().ok().filter(|x| x.is_finite());
                let point = match (attr(e, "type").as_deref(), plain) {
                    (Some("min"), _) => Point::Least,
                    (Some("max"), _) => Point::Most,
                    (Some("percent"), Some(x)) => Point::Percent(x),
                    (Some("percentile"), Some(x)) => Point::Percentile(x),
                    (_, Some(x)) => Point::Number(x),
                    _ => Point::Formula(value),
                };
                if let Some(rule) = self.rule.as_mut().filter(|r| r.points.len() < 10) {
                    rule.points.push(point);
                }
            }
            Xml::Start("color", e) => {
                if let Some(rule) = self.rule.as_mut().filter(|r| r.colors.len() < 10) {
                    rule.colors.extend(styles.colors.of(e));
                }
            }
            Xml::Start("formula" | "f" | "sqref", _) => self.text = Some(String::new()),
            Xml::Text(t) => match &mut self.text {
                Some(text) if text.len() < 100_000 => text.push_str(t),
                _ => return self.rule.is_some(),
            },
            Xml::End("formula" | "f") => {
                if let (Some(text), Some(rule)) = (self.text.take(), &mut self.rule)
                    && rule.formulas.len() < 3
                {
                    rule.formulas.push(text);
                }
            }
            Xml::End("sqref") => {
                self.areas = self.text.take().map_or_else(Vec::new, |t| areas(&t));
            }
            Xml::End("cfRule") => {
                let rule = self.rule.take().and_then(|r| r.rule(&styles.changes));
                self.found.rules.extend(rule);
            }
            // Its areas can stand after its rules.
            Xml::End("conditionalFormatting") => {
                let areas: Arc<[Area]> = std::mem::take(&mut self.areas).into();
                for rule in &mut self.found.rules[self.from..] {
                    rule.areas.clone_from(&areas);
                }
            }
            _ => return self.rule.is_some(),
        }
        true
    }
}

impl Raw {
    fn rule(self, changes: &[Change]) -> Option<Rule> {
        let formula = |n: usize| self.formulas.get(n).cloned();
        let says = |part, on| {
            // The words also stand in the formula; that is all newer rules have.
            if self.words.is_empty() {
                formula(0).map(When::True)
            } else {
                Some(When::Says(part, on, self.words.clone()))
            }
        };
        let when = match self.kind.as_str() {
            "expression" => When::True(formula(0)?),
            "cellIs" => {
                let sign = match self.sign.as_str() {
                    "equal" => Sign::Same,
                    "notEqual" => Sign::Other,
                    "lessThan" => Sign::Less,
                    "lessThanOrEqual" => Sign::Most,
                    "greaterThan" => Sign::More,
                    "greaterThanOrEqual" => Sign::Least,
                    "between" | "notBetween" => {
                        let within = self.sign == "between";
                        let when = When::Between(within, formula(0)?, formula(1)?);
                        return Some(self.with(when, changes));
                    }
                    _ => return None,
                };
                When::Is(sign, formula(0)?)
            }
            "containsText" => says(Part::Within, true)?,
            "notContainsText" => says(Part::Within, false)?,
            "beginsWith" => says(Part::Start, true)?,
            "endsWith" => says(Part::End, true)?,
            "containsBlanks" => When::Blank(true),
            "notContainsBlanks" => When::Blank(false),
            "containsErrors" => When::Fault(true),
            "notContainsErrors" => When::Fault(false),
            "duplicateValues" => When::Twice(true),
            "uniqueValues" => When::Twice(false),
            "top10" => When::Top {
                count: self.count,
                percent: self.percent,
                lowest: self.lowest,
            },
            "aboveAverage" if self.plain => When::Mean {
                above: self.above,
                equal: self.equal,
            },
            "colorScale" if self.points.len() > 1 && self.points.len() == self.colors.len() => {
                let points = self.points.iter().cloned();
                When::Scale(points.zip(self.colors.iter().copied()).collect())
            }
            _ => return None,
        };
        Some(self.with(when, changes))
    }
    fn with(self, when: When, changes: &[Change]) -> Rule {
        let named = self.change.and_then(|n| changes.get(n)).cloned();
        Rule {
            areas: Arc::new([]),
            base: None,
            order: self.order,
            stop: self.stop,
            group: 0,
            when,
            change: self.own.or(named).unwrap_or_default(),
        }
    }
}
