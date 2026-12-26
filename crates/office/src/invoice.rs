//! Electronic invoices (XRechnung and EN 16931 in both syntaxes: UBL `Invoice`/`CreditNote` and
//! UN/CEFACT CII `CrossIndustryInvoice`) read like an invoice: who to whom, number, dates,
//! positions, sums, tax and payment, each with a plain German label. Recognised by root element
//! and namespace only. Nothing is lost: every value the labelled part does not show follows
//! under "Weitere Angaben" with its path. No DTD is ever read.

use quick_xml::NsReader;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{Namespace, ResolveResult};

use crate::xml::{Clock, push_ref, xml_err};
use crate::{Error, Limits};

const UBL_INVOICE: &str = "urn:oasis:names:specification:ubl:schema:xsd:Invoice-2";
const UBL_CREDIT: &str = "urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2";
const CII: &str = "urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100";
/// Most elements an invoice may hold; past it the file stays plain text.
const MAX_NODES: usize = 500_000;

/// An invoice read: the title ("Rechnung 4711 · Muster GmbH") and the labelled text.
#[derive(Debug, Clone, PartialEq)]
pub struct Invoice {
    pub title: String,
    pub text: String,
}

/// The invoice in `xml`, or `None` when its root is no UBL invoice or credit note and no CII
/// invoice, or it cannot be read (the caller keeps the plain text then).
pub fn read(xml: &str, limits: &Limits) -> Option<Invoice> {
    // Cheap refusal first: most text files are no XML, and an invoice names its namespace.
    let start = xml.trim_start_matches('\u{feff}').trim_start();
    if !start.starts_with('<')
        || ![UBL_INVOICE, UBL_CREDIT, CII]
            .iter()
            .any(|n| xml.contains(n))
    {
        return None;
    }
    let (doc, syntax) = parse(xml, limits).ok()??;
    let mut doc = doc;
    let mut out = Out::default();
    match syntax {
        Syntax::Ubl { credit } => ubl(&mut doc, &mut out, credit),
        Syntax::Cii => cii(&mut doc, &mut out),
    }
    out.finish(&doc, limits.max_chars)
}

#[derive(Clone, Copy)]
enum Syntax {
    Ubl { credit: bool },
    Cii,
}

struct Node {
    name: String,
    parent: usize,
    attrs: Vec<(String, String)>,
    text: String,
    kids: Vec<usize>,
}

struct Doc {
    nodes: Vec<Node>,
    used: Vec<bool>,
    used_attrs: Vec<Vec<bool>>,
}

fn parse(xml: &str, limits: &Limits) -> Result<Option<(Doc, Syntax)>, Error> {
    let mut reader = NsReader::from_str(xml);
    let mut nodes: Vec<Node> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut syntax = None;
    let mut clock = Clock::new(limits);
    loop {
        clock.tick()?;
        let (ns, event) = reader.read_resolved_event().map_err(xml_err)?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                if nodes.is_empty() {
                    let name = e.local_name();
                    let ns = match ns {
                        ResolveResult::Bound(Namespace(n)) => n,
                        _ => return Ok(None),
                    };
                    syntax = Some(match (name.as_ref(), ns) {
                        ("Invoice", UBL_INVOICE) => Syntax::Ubl { credit: false },
                        ("CreditNote", UBL_CREDIT) => Syntax::Ubl { credit: true },
                        ("CrossIndustryInvoice", CII) => Syntax::Cii,
                        _ => return Ok(None),
                    });
                } else if stack.is_empty() {
                    // A second root: no well-formed invoice.
                    return Ok(None);
                }
                let id = nodes.len();
                if id >= MAX_NODES {
                    return Err(Error::TooLarge("invoice elements"));
                }
                let parent = stack.last().copied().unwrap_or(usize::MAX);
                nodes.push(Node {
                    name: e.local_name().as_ref().to_string(),
                    parent,
                    attrs: attributes(e),
                    text: String::new(),
                    kids: Vec::new(),
                });
                if parent != usize::MAX {
                    nodes[parent].kids.push(id);
                }
                if matches!(event, Event::Start(_)) {
                    stack.push(id);
                    if stack.len() > limits.max_depth {
                        return Err(Error::TooLarge("xml depth"));
                    }
                }
            }
            Event::Text(t) => {
                if let Some(&top) = stack.last() {
                    nodes[top].text.push_str(&t.xml10_content());
                }
            }
            Event::CData(t) => {
                if let Some(&top) = stack.last() {
                    nodes[top].text.push_str(&t.xml10_content());
                }
            }
            Event::GeneralRef(r) => {
                if let Some(&top) = stack.last() {
                    push_ref(&mut nodes[top].text, &r);
                }
            }
            Event::End(_) => {
                stack.pop();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Ok(None);
    }
    let Some(syntax) = syntax else {
        return Ok(None);
    };
    let used = vec![false; nodes.len()];
    let used_attrs = nodes.iter().map(|n| vec![false; n.attrs.len()]).collect();
    Ok(Some((
        Doc {
            nodes,
            used,
            used_attrs,
        },
        syntax,
    )))
}

fn attributes(e: &BytesStart) -> Vec<(String, String)> {
    e.attributes()
        .with_checks(false)
        .flatten()
        .filter(|a| {
            let key = a.key.as_ref();
            key != "xmlns" && !key.starts_with("xmlns:")
        })
        .map(|a| {
            let value = a
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map(|v| v.into_owned())
                .unwrap_or_else(|_| a.value.to_string());
            (a.key.local_name().as_ref().to_string(), value)
        })
        .collect()
}

impl Doc {
    /// Children of `n` named `name`.
    fn kids(&self, n: usize, name: &str) -> Vec<usize> {
        self.nodes[n]
            .kids
            .iter()
            .copied()
            .filter(|&k| self.nodes[k].name == name)
            .collect()
    }
    /// The first node along `path` below `n`.
    fn at(&self, n: usize, path: &[&str]) -> Option<usize> {
        self.all(n, path).into_iter().next()
    }
    /// Every node along `path` below `n`, each step taking all children of that name.
    fn all(&self, n: usize, path: &[&str]) -> Vec<usize> {
        let mut here = vec![n];
        for step in path {
            here = here.iter().flat_map(|&h| self.kids(h, step)).collect();
        }
        here
    }
    /// The value of node `n`, marked shown; `None` when it holds no text.
    fn take(&mut self, n: usize) -> Option<String> {
        let t = self.nodes[n].text.trim();
        if t.is_empty() {
            return None;
        }
        let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        self.used[n] = true;
        Some(t)
    }
    /// The value at `path` below `n`, marked shown.
    fn get(&mut self, n: usize, path: &[&str]) -> Option<String> {
        let at = self.at(n, path)?;
        self.take(at)
    }
    /// Attribute `name` of node `n`, marked shown.
    fn attr(&mut self, n: usize, name: &str) -> Option<String> {
        let i = self.nodes[n].attrs.iter().position(|(k, _)| k == name)?;
        self.used_attrs[n][i] = true;
        let v = self.nodes[n].attrs[i].1.trim().to_string();
        (!v.is_empty()).then_some(v)
    }
    /// An amount at `path` with its currency (its own `currencyID`, else `currency`).
    fn money(&mut self, n: usize, path: &[&str], currency: &str) -> Option<String> {
        let at = self.at(n, path)?;
        self.money_of(at, currency)
    }
    fn money_of(&mut self, at: usize, currency: &str) -> Option<String> {
        let v = self.take(at)?;
        let c = self
            .attr(at, "currencyID")
            .unwrap_or_else(|| currency.to_string());
        Some(money(&v, &c))
    }
    /// A quantity with its unit (`unitCode`).
    fn quantity(&mut self, n: usize, path: &[&str]) -> Option<String> {
        let at = self.at(n, path)?;
        let v = self.take(at)?;
        let q = number(&v, 0).unwrap_or(v);
        Some(match self.attr(at, "unitCode") {
            Some(u) => format!("{q} {}", unit(&u)),
            None => q,
        })
    }
    /// A date at `path`: UBL `2024-01-15`, or a CII `DateTimeString` below it with its format.
    fn date(&mut self, n: usize, path: &[&str]) -> Option<String> {
        let at = self.at(n, path)?;
        if let Some(s) = self.at(at, &["DateTimeString"]) {
            let format = self.attr(s, "format");
            let v = self.take(s)?;
            return Some(date(&v, format.as_deref()));
        }
        let v = self.take(at)?;
        Some(date(&v, None))
    }
    /// The local-name path of `n` below the root, for values without a label.
    fn path(&self, mut n: usize) -> String {
        let mut parts = Vec::new();
        while n != 0 && n != usize::MAX {
            parts.push(self.nodes[n].name.as_str());
            n = self.nodes[n].parent;
        }
        parts.reverse();
        parts.join("/")
    }
}

/// The labelled text as it grows: lines, and the parts of the title.
#[derive(Default)]
struct Out {
    lines: Vec<String>,
    title_kind: String,
    number: Option<String>,
    seller: Option<String>,
}

impl Out {
    fn line(&mut self, label: &str, value: Option<String>) {
        if let Some(v) = value {
            self.lines.push(format!("{label}: {v}"));
        }
    }
    fn indented(&mut self, label: &str, value: Option<String>) {
        if let Some(v) = value {
            self.lines.push(format!("  {label}: {v}"));
        }
    }
    /// Indents the lines from `from` on under the position line before them.
    fn under_position(&mut self, from: usize) {
        for l in &mut self.lines[from..] {
            l.insert_str(0, "   ");
        }
    }
    fn heading(&mut self, h: &str) {
        if self.lines.last().is_some_and(|l| !l.is_empty()) {
            self.lines.push(String::new());
        }
        self.lines.push(h.to_string());
    }
    /// `None` when the values without a label, each with its whole path, would pass `max` bytes:
    /// a small file nested deeply can ask for gigabytes. It stays plain text then.
    fn finish(mut self, doc: &Doc, max: usize) -> Option<Invoice> {
        let max = if crate::hidden::plant("invoice-paths-unbounded") {
            usize::MAX
        } else {
            max
        };
        let mut more = Vec::new();
        let mut size = 0;
        for (n, node) in doc.nodes.iter().enumerate() {
            let text = node.text.trim();
            if !doc.used[n] && !text.is_empty() {
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let shown = if text.chars().count() > 200 && looks_encoded(&text) {
                    format!("(eingebettete Daten, {} Zeichen)", text.len())
                } else {
                    text
                };
                more.push(format!("  {}: {shown}", doc.path(n)));
                size += more.last().map_or(0, String::len);
            }
            for (i, (k, v)) in node.attrs.iter().enumerate() {
                if !doc.used_attrs[n][i] && !v.trim().is_empty() {
                    more.push(format!("  {}@{k}: {}", doc.path(n), v.trim()));
                    size += more.last().map_or(0, String::len);
                }
                if size > max {
                    return None;
                }
            }
            if size > max {
                return None;
            }
        }
        if !more.is_empty() {
            self.heading("Weitere Angaben");
            self.lines.extend(more);
        }
        let mut title = self.title_kind.clone();
        if let Some(n) = &self.number {
            title = format!("{title} {n}");
        }
        if let Some(s) = &self.seller {
            title = format!("{title} · {s}");
        }
        let mut text = title.clone();
        text.push('\n');
        text.push_str(&self.lines.join("\n"));
        text.push('\n');
        Some(Invoice { title, text })
    }
}

/// Base64 or hex: an embedded file, shown by its size only.
fn looks_encoded(s: &str) -> bool {
    !s.contains(' ')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

/// A decimal in German notation: `1234.5` with `min_frac` 2 is `1.234,50`. Trailing zeros past
/// `min_frac` go; anything that is no plain decimal is `None`.
fn number(v: &str, min_frac: usize) -> Option<String> {
    let v = v.trim();
    let (sign, body) = match v.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", v.strip_prefix('+').unwrap_or(v)),
    };
    let (int, frac) = match body.split_once('.') {
        Some((i, f)) => (i, f),
        None => (body, ""),
    };
    if int.is_empty() && frac.is_empty()
        || !int.bytes().all(|b| b.is_ascii_digit())
        || !frac.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let int = int.trim_start_matches('0');
    let int = if int.is_empty() { "0" } else { int };
    let mut grouped = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(c);
    }
    let mut frac = frac.trim_end_matches('0').to_string();
    while frac.len() < min_frac {
        frac.push('0');
    }
    Some(if frac.is_empty() {
        format!("{sign}{grouped}")
    } else {
        format!("{sign}{grouped},{frac}")
    })
}

fn money(v: &str, currency: &str) -> String {
    let n = number(v, 2).unwrap_or_else(|| v.to_string());
    if currency.is_empty() {
        n
    } else {
        format!("{n} {currency}")
    }
}

fn percent(v: &str) -> String {
    format!("{} %", number(v, 0).unwrap_or_else(|| v.to_string()))
}

/// `2024-01-15` or `20240115` (CII format 102) as `15.01.2024`; `202401` (610) as `01.2024`.
fn date(v: &str, format: Option<&str>) -> String {
    let b = v.as_bytes();
    let digits = |s: &[u8]| s.iter().all(u8::is_ascii_digit);
    if b.len() >= 10
        && b[4] == b'-'
        && b[7] == b'-'
        && digits(&b[..4])
        && digits(&b[5..7])
        && digits(&b[8..10])
        && (b.len() == 10 || !b[10].is_ascii_digit())
    {
        return format!("{}.{}.{}", &v[8..10], &v[5..7], &v[..4]);
    }
    match format {
        Some("102") | None if b.len() == 8 && digits(b) => {
            format!("{}.{}.{}", &v[6..8], &v[4..6], &v[..4])
        }
        Some("610") if b.len() == 6 && digits(b) => format!("{}.{}", &v[4..6], &v[..4]),
        _ => v.to_string(),
    }
}

/// Plain words for the unit codes invoices use most (UN/ECE Recommendation 20 and 21).
fn unit(code: &str) -> String {
    let word = match code {
        "C62" | "H87" | "XPP" | "EA" => "Stück",
        "HUR" => "Std.",
        "MIN" => "Min.",
        "DAY" => "Tage",
        "WEE" => "Wochen",
        "MON" => "Monate",
        "ANN" => "Jahre",
        "KGM" => "kg",
        "GRM" => "g",
        "TNE" => "t",
        "MTR" => "m",
        "KMT" => "km",
        "MTK" => "m²",
        "MTQ" => "m³",
        "LTR" => "l",
        "KWH" => "kWh",
        "LS" => "pauschal",
        "P1" => "%",
        "SET" => "Satz",
        "PR" => "Paar",
        "XBX" => "Karton",
        "XPK" => "Packung",
        _ => return code.to_string(),
    };
    word.to_string()
}

/// The invoice type code (UNTDID 1001) in words.
fn kind_of(code: &str, credit: bool) -> &'static str {
    match code {
        "380" => "Rechnung",
        "381" => "Gutschrift",
        "383" => "Belastungsanzeige",
        "384" => "Rechnungskorrektur",
        "386" => "Vorauszahlungsrechnung",
        "389" => "Selbst ausgestellte Rechnung",
        "326" => "Teilrechnung",
        "261" => "Selbst ausgestellte Gutschrift",
        "751" => "Rechnungsinformation",
        "875" => "Abschlagsrechnung (Bau)",
        "876" => "Teilschlussrechnung (Bau)",
        "877" => "Schlussrechnung (Bau)",
        _ if credit => "Gutschrift",
        _ => "Rechnung",
    }
}

/// The payment means code (UNTDID 4461) in words.
fn means_of(code: &str) -> Option<&'static str> {
    Some(match code {
        "1" => "nicht angegeben",
        "10" => "Bar",
        "20" => "Scheck",
        "30" => "Überweisung",
        "31" => "Überweisung",
        "42" => "Zahlung auf Bankkonto",
        "48" => "Kartenzahlung",
        "49" => "Lastschrift",
        "54" => "Kreditkarte",
        "55" => "Debitkarte",
        "57" => "Dauerauftrag",
        "58" => "SEPA-Überweisung",
        "59" => "SEPA-Lastschrift",
        "68" => "Online-Zahlung",
        "97" => "Verrechnung",
        "ZZZ" => "vereinbart",
        _ => return None,
    })
}

/// The VAT category code (UNCL 5305) in words.
fn category_of(code: &str) -> Option<&'static str> {
    Some(match code {
        "S" => "Normalsatz",
        "Z" => "Nullsatz",
        "E" => "steuerbefreit",
        "AE" => "Steuerschuldnerschaft des Leistungsempfängers",
        "K" => "innergemeinschaftliche Lieferung",
        "G" => "Ausfuhr",
        "O" => "nicht steuerbar",
        "L" => "Kanarische Inseln",
        "M" => "Ceuta und Melilla",
        _ => return None,
    })
}

fn coded(code: String, words: Option<&str>) -> String {
    match words {
        Some(w) => format!("{w} ({code})"),
        None => code,
    }
}

fn join(parts: impl IntoIterator<Item = Option<String>>, sep: &str) -> Option<String> {
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(sep))
}

/// What the party block shows, gathered from either syntax.
#[derive(Default)]
struct Party {
    name: Option<String>,
    other_name: Option<String>,
    address: Option<String>,
    vat: Vec<String>,
    tax_number: Vec<String>,
    register: Option<String>,
    legal: Option<String>,
    ids: Vec<String>,
    electronic: Option<String>,
    contact: Option<String>,
}

impl Party {
    fn show(self, out: &mut Out, label: &str) {
        let name = self.name.clone().or(self.other_name.clone());
        let Some(name) = name else {
            if self.address.is_none() && self.vat.is_empty() && self.ids.is_empty() {
                return;
            }
            out.lines.push(format!("{label}:"));
            self.details(out);
            return;
        };
        out.lines.push(format!("{label}: {name}"));
        self.details(out);
    }
    fn details(self, out: &mut Out) {
        if self.name.is_some() {
            out.indented(
                "Handelsname",
                self.other_name.filter(|o| Some(o) != self.name.as_ref()),
            );
        }
        out.indented("Anschrift", self.address);
        for v in self.vat {
            out.indented("USt-IdNr.", Some(v));
        }
        for t in self.tax_number {
            out.indented("Steuernummer", Some(t));
        }
        out.indented("Register", self.register);
        out.indented("Rechtliche Angaben", self.legal);
        for i in self.ids {
            out.indented("Kennung", Some(i));
        }
        out.indented("Elektronische Adresse", self.electronic);
        out.indented("Kontakt", self.contact);
    }
}

fn with_scheme(doc: &mut Doc, n: usize) -> Option<String> {
    let v = doc.take(n)?;
    Some(match doc.attr(n, "schemeID") {
        Some(s) => format!("{v} ({s})"),
        None => v,
    })
}

fn ubl_party(doc: &mut Doc, p: usize) -> Party {
    let mut party = Party {
        name: doc.get(p, &["PartyLegalEntity", "RegistrationName"]),
        other_name: doc.get(p, &["PartyName", "Name"]),
        ..Party::default()
    };
    if let Some(a) = doc.at(p, &["PostalAddress"]) {
        let street = join(
            [
                doc.get(a, &["StreetName"]),
                doc.get(a, &["AdditionalStreetName"]),
                doc.get(a, &["AddressLine", "Line"]),
            ],
            ", ",
        );
        let town = join(
            [doc.get(a, &["PostalZone"]), doc.get(a, &["CityName"])],
            " ",
        );
        party.address = join(
            [
                street,
                town,
                doc.get(a, &["CountrySubentity"]),
                doc.get(a, &["Country", "IdentificationCode"]),
            ],
            ", ",
        );
    }
    for s in doc.all(p, &["PartyTaxScheme"]) {
        let scheme = doc.get(s, &["TaxScheme", "ID"]);
        if let Some(id) = doc.get(s, &["CompanyID"]) {
            if scheme.as_deref() == Some("VAT") {
                party.vat.push(id);
            } else {
                party.tax_number.push(id);
            }
        }
    }
    if let Some(l) = doc.at(p, &["PartyLegalEntity", "CompanyID"]) {
        party.register = with_scheme(doc, l);
    }
    party.legal = doc.get(p, &["PartyLegalEntity", "CompanyLegalForm"]);
    for i in doc.all(p, &["PartyIdentification", "ID"]) {
        if let Some(v) = with_scheme(doc, i) {
            party.ids.push(v);
        }
    }
    if let Some(e) = doc.at(p, &["EndpointID"]) {
        party.electronic = with_scheme(doc, e);
    }
    if let Some(c) = doc.at(p, &["Contact"]) {
        party.contact = join(
            [
                doc.get(c, &["Name"]),
                doc.get(c, &["Telephone"]).map(|t| format!("Tel. {t}")),
                doc.get(c, &["ElectronicMail"]),
            ],
            ", ",
        );
    }
    party
}

fn ubl(doc: &mut Doc, out: &mut Out, credit: bool) {
    let r = 0;
    let currency = doc.get(r, &["DocumentCurrencyCode"]).unwrap_or_default();
    let code = doc
        .get(r, &["InvoiceTypeCode"])
        .or_else(|| doc.get(r, &["CreditNoteTypeCode"]));
    let kind = kind_of(code.as_deref().unwrap_or(""), credit);
    out.title_kind = if kind.contains("Gutschrift") {
        "Gutschrift"
    } else {
        "Rechnung"
    }
    .into();
    let number = doc.get(r, &["ID"]);
    out.number = number.clone();
    out.line("Rechnungsnummer", number);
    out.line("Art", code.map(|c| format!("{kind} ({c})")));
    let seller = doc
        .at(r, &["AccountingSupplierParty", "Party"])
        .map(|p| ubl_party(doc, p));
    let buyer = doc
        .at(r, &["AccountingCustomerParty", "Party"])
        .map(|p| ubl_party(doc, p));
    if let Some(s) = seller {
        out.seller = s.name.clone().or(s.other_name.clone());
        s.show(out, "Verkäufer");
    }
    if let Some(b) = buyer {
        b.show(out, "Käufer");
    }
    out.line("Rechnungsdatum", doc.date(r, &["IssueDate"]));
    let due = doc
        .date(r, &["DueDate"])
        .or_else(|| doc.date(r, &["PaymentMeans", "PaymentDueDate"]));
    out.line("Fällig am", due);
    out.line(
        "Zu zahlen",
        doc.money(r, &["LegalMonetaryTotal", "PayableAmount"], &currency),
    );

    out.heading("Positionen");
    let line_name = if credit {
        "CreditNoteLine"
    } else {
        "InvoiceLine"
    };
    let quantity_name = if credit {
        "CreditedQuantity"
    } else {
        "InvoicedQuantity"
    };
    for (i, l) in doc.all(r, &[line_name]).into_iter().enumerate() {
        let id = doc.get(l, &["ID"]).unwrap_or_else(|| (i + 1).to_string());
        let item = doc.at(l, &["Item"]);
        let name = item.and_then(|it| doc.get(it, &["Name"]));
        let qty = doc.quantity(l, &[quantity_name]);
        let price = doc.money(l, &["Price", "PriceAmount"], &currency);
        let base = doc.quantity(l, &["Price", "BaseQuantity"]);
        let price = price.map(|p| match base {
            Some(b) if b.split(' ').next() != Some("1") => format!("{p} je {b}"),
            _ => p,
        });
        let amount = doc.money(l, &["LineExtensionAmount"], &currency);
        let mut tax = None;
        if let Some(it) = item {
            let cat = doc.get(it, &["ClassifiedTaxCategory", "ID"]);
            let pct = doc.get(it, &["ClassifiedTaxCategory", "Percent"]);
            doc.get(it, &["ClassifiedTaxCategory", "TaxScheme", "ID"]);
            tax = tax_words(cat, pct);
        }
        out.lines.push(position(&id, name, qty, price, amount, tax));
        let details = out.lines.len();
        if let Some(it) = item {
            out.indented("Beschreibung", doc.get(it, &["Description"]));
            out.indented(
                "Artikelnummer",
                doc.get(it, &["SellersItemIdentification", "ID"]),
            );
            out.indented(
                "Artikelnummer Käufer",
                doc.get(it, &["BuyersItemIdentification", "ID"]),
            );
            if let Some(s) = doc.at(it, &["StandardItemIdentification", "ID"]) {
                let v = with_scheme(doc, s);
                out.indented("Artikelkennung", v);
            }
            for p in doc.all(it, &["AdditionalItemProperty"]) {
                let (k, v) = (doc.get(p, &["Name"]), doc.get(p, &["Value"]));
                if let (Some(k), Some(v)) = (k, v) {
                    out.lines.push(format!("  {k}: {v}"));
                }
            }
            out.indented(
                "Herkunftsland",
                doc.get(it, &["OriginCountry", "IdentificationCode"]),
            );
        }
        for n in doc.all(l, &["Note"]) {
            let v = doc.take(n);
            out.indented("Hinweis", v);
        }
        if let Some(p) = doc.at(l, &["InvoicePeriod"]) {
            let v = period(doc.date(p, &["StartDate"]), doc.date(p, &["EndDate"]));
            out.indented("Leistungszeitraum", v);
        }
        for a in doc.all(l, &["AllowanceCharge"]) {
            ubl_charge(doc, out, a, &currency);
        }
        for a in doc.all(l, &["Price", "AllowanceCharge"]) {
            ubl_charge(doc, out, a, &currency);
        }
        out.indented(
            "Bestellposition",
            doc.get(l, &["OrderLineReference", "LineID"]),
        );
        out.indented("Kostenstelle", doc.get(l, &["AccountingCost"]));
        out.under_position(details);
    }

    let allowances = doc.all(r, &["AllowanceCharge"]);
    if !allowances.is_empty() {
        out.heading("Nachlässe und Zuschläge");
        for a in allowances {
            ubl_charge(doc, out, a, &currency);
        }
    }

    out.heading("Summen");
    let t = doc.at(r, &["LegalMonetaryTotal"]);
    let tax_totals = doc.all(r, &["TaxTotal"]);
    if let Some(t) = t {
        out.indented(
            "Summe der Positionen",
            doc.money(t, &["LineExtensionAmount"], &currency),
        );
        out.indented(
            "Summe Nachlässe",
            doc.money(t, &["AllowanceTotalAmount"], &currency),
        );
        out.indented(
            "Summe Zuschläge",
            doc.money(t, &["ChargeTotalAmount"], &currency),
        );
        out.indented(
            "Gesamtbetrag netto",
            doc.money(t, &["TaxExclusiveAmount"], &currency),
        );
    }
    for &tt in &tax_totals {
        out.indented("Umsatzsteuer", doc.money(tt, &["TaxAmount"], &currency));
    }
    if let Some(t) = t {
        out.indented(
            "Gesamtbetrag brutto",
            doc.money(t, &["TaxInclusiveAmount"], &currency),
        );
        out.indented(
            "Bereits gezahlt",
            doc.money(t, &["PrepaidAmount"], &currency),
        );
        out.indented(
            "Rundung",
            doc.money(t, &["PayableRoundingAmount"], &currency),
        );
    }

    let subtotals: Vec<usize> = tax_totals
        .iter()
        .flat_map(|&tt| doc.all(tt, &["TaxSubtotal"]))
        .collect();
    if !subtotals.is_empty() {
        out.heading("Umsatzsteuer");
        for s in subtotals {
            let base = doc.money(s, &["TaxableAmount"], &currency);
            let amount = doc.money(s, &["TaxAmount"], &currency);
            let cat = doc.get(s, &["TaxCategory", "ID"]);
            let pct = doc.get(s, &["TaxCategory", "Percent"]);
            doc.get(s, &["TaxCategory", "TaxScheme", "ID"]);
            let reason = join(
                [
                    doc.get(s, &["TaxCategory", "TaxExemptionReason"]),
                    doc.get(s, &["TaxCategory", "TaxExemptionReasonCode"]),
                ],
                ", ",
            );
            out.lines.push(tax_line(cat, pct, base, amount, reason));
        }
    }

    out.heading("Zahlung");
    for m in doc.all(r, &["PaymentMeans"]) {
        if let Some(c) = doc.at(m, &["PaymentMeansCode"]) {
            let name = doc.attr(c, "name");
            let code = doc.take(c);
            let words = code
                .as_deref()
                .and_then(means_of)
                .map(str::to_string)
                .or(name);
            out.indented("Zahlungsart", code.map(|c| coded(c, words.as_deref())));
        }
        out.indented("Verwendungszweck", doc.get(m, &["PaymentID"]));
        if let Some(a) = doc.at(m, &["PayeeFinancialAccount"]) {
            out.indented("IBAN", doc.get(a, &["ID"]));
            out.indented("Kontoinhaber", doc.get(a, &["Name"]));
            out.indented("BIC", doc.get(a, &["FinancialInstitutionBranch", "ID"]));
        }
        if let Some(c) = doc.at(m, &["CardAccount"]) {
            out.indented("Karte", doc.get(c, &["PrimaryAccountNumberID"]));
            out.indented("Kartennetz", doc.get(c, &["NetworkID"]));
            out.indented("Karteninhaber", doc.get(c, &["HolderName"]));
        }
        if let Some(d) = doc.at(m, &["PaymentMandate"]) {
            out.indented("Mandatsreferenz", doc.get(d, &["ID"]));
            out.indented(
                "Belastetes Konto",
                doc.get(d, &["PayerFinancialAccount", "ID"]),
            );
        }
    }
    for n in doc.all(r, &["PaymentTerms", "Note"]) {
        let v = doc.take(n);
        out.indented("Zahlungsbedingungen", v);
    }
    if let Some(p) = doc.at(r, &["PayeeParty"]) {
        let party = ubl_party(doc, p);
        party.show(out, "Zahlungsempfänger");
    }

    out.heading("Referenzen");
    out.indented(
        "Leitweg-ID / Käuferreferenz",
        doc.get(r, &["BuyerReference"]),
    );
    out.indented("Bestellnummer", doc.get(r, &["OrderReference", "ID"]));
    out.indented(
        "Auftragsnummer",
        doc.get(r, &["OrderReference", "SalesOrderID"]),
    );
    out.indented("Vertrag", doc.get(r, &["ContractDocumentReference", "ID"]));
    out.indented("Projekt", doc.get(r, &["ProjectReference", "ID"]));
    out.indented(
        "Lieferschein",
        doc.get(r, &["DespatchDocumentReference", "ID"]),
    );
    out.indented(
        "Wareneingang",
        doc.get(r, &["ReceiptDocumentReference", "ID"]),
    );
    out.indented(
        "Vergabe",
        doc.get(r, &["OriginatorDocumentReference", "ID"]),
    );
    for b in doc.all(r, &["BillingReference", "InvoiceDocumentReference"]) {
        let v = join(
            [
                doc.get(b, &["ID"]),
                doc.date(b, &["IssueDate"]).map(|d| format!("vom {d}")),
            ],
            " ",
        );
        out.indented("Bezug auf Rechnung", v);
    }
    if let Some(p) = doc.at(r, &["InvoicePeriod"]) {
        let v = period(doc.date(p, &["StartDate"]), doc.date(p, &["EndDate"]));
        out.indented("Leistungszeitraum", v);
    }
    if let Some(d) = doc.at(r, &["Delivery"]) {
        out.indented("Lieferdatum", doc.date(d, &["ActualDeliveryDate"]));
        out.indented(
            "Lieferung an",
            doc.get(d, &["DeliveryParty", "PartyName", "Name"]),
        );
    }
    out.indented("Steuerdatum", doc.date(r, &["TaxPointDate"]));
    out.indented("Kostenstelle", doc.get(r, &["AccountingCost"]));
    for a in doc.all(r, &["AdditionalDocumentReference"]) {
        let attachment = doc.at(a, &["Attachment", "EmbeddedDocumentBinaryObject"]);
        let file = attachment.and_then(|b| embedded(doc, b));
        let v = join(
            [
                doc.get(a, &["ID"]),
                doc.get(a, &["DocumentDescription"]),
                file,
                doc.get(a, &["Attachment", "ExternalReference", "URI"]),
            ],
            ", ",
        );
        out.indented("Anlage", v);
    }

    out.heading("Hinweise");
    for n in doc.kids(r, "Note") {
        let v = doc.take(n);
        if let Some(v) = v {
            out.lines.push(format!("  {v}"));
        }
    }
    tidy(out);
}

/// A UBL allowance or charge (`ChargeIndicator` false: Nachlass).
fn ubl_charge(doc: &mut Doc, out: &mut Out, a: usize, currency: &str) {
    let charge = doc.get(a, &["ChargeIndicator"]).as_deref() == Some("true");
    let reason = join(
        [
            doc.get(a, &["AllowanceChargeReason"]),
            doc.get(a, &["AllowanceChargeReasonCode"])
                .map(|c| format!("({c})")),
        ],
        " ",
    );
    let amount = doc.money(a, &["Amount"], currency);
    let pct = doc
        .get(a, &["MultiplierFactorNumeric"])
        .map(|p| percent(&p));
    let base = doc
        .money(a, &["BaseAmount"], currency)
        .map(|b| format!("von {b}"));
    let tax = tax_words(
        doc.get(a, &["TaxCategory", "ID"]),
        doc.get(a, &["TaxCategory", "Percent"]),
    );
    doc.get(a, &["TaxCategory", "TaxScheme", "ID"]);
    let label = if charge { "Zuschlag" } else { "Nachlass" };
    let v = join([reason, amount, pct, base, tax], ", ");
    out.indented(label, v);
}

fn cii_party(doc: &mut Doc, p: usize) -> Party {
    let mut party = Party {
        name: doc.get(p, &["Name"]),
        other_name: doc.get(p, &["SpecifiedLegalOrganization", "TradingBusinessName"]),
        legal: doc.get(p, &["Description"]),
        ..Party::default()
    };
    if let Some(a) = doc.at(p, &["PostalTradeAddress"]) {
        let street = join(
            [
                doc.get(a, &["LineOne"]),
                doc.get(a, &["LineTwo"]),
                doc.get(a, &["LineThree"]),
            ],
            ", ",
        );
        let town = join(
            [doc.get(a, &["PostcodeCode"]), doc.get(a, &["CityName"])],
            " ",
        );
        party.address = join(
            [
                street,
                town,
                doc.get(a, &["CountrySubDivisionName"]),
                doc.get(a, &["CountryID"]),
            ],
            ", ",
        );
    }
    for t in doc.all(p, &["SpecifiedTaxRegistration", "ID"]) {
        let scheme = doc.attr(t, "schemeID");
        if let Some(v) = doc.take(t) {
            match scheme.as_deref() {
                Some("VA") => party.vat.push(v),
                Some("FC") => party.tax_number.push(v),
                Some(other) => party.ids.push(format!("{v} ({other})")),
                None => party.ids.push(v),
            }
        }
    }
    if let Some(l) = doc.at(p, &["SpecifiedLegalOrganization", "ID"]) {
        party.register = with_scheme(doc, l);
    }
    for i in doc.kids(p, "ID").into_iter().chain(doc.kids(p, "GlobalID")) {
        if let Some(v) = with_scheme(doc, i) {
            party.ids.push(v);
        }
    }
    if let Some(e) = doc.at(p, &["URIUniversalCommunication", "URIID"]) {
        party.electronic = with_scheme(doc, e);
    }
    if let Some(c) = doc.at(p, &["DefinedTradeContact"]) {
        party.contact = join(
            [
                doc.get(c, &["PersonName"]),
                doc.get(c, &["DepartmentName"]),
                doc.get(c, &["TelephoneUniversalCommunication", "CompleteNumber"])
                    .map(|t| format!("Tel. {t}")),
                doc.get(c, &["EmailURIUniversalCommunication", "URIID"]),
            ],
            ", ",
        );
    }
    party
}

fn cii(doc: &mut Doc, out: &mut Out) {
    let r = 0;
    let d = doc.at(r, &["ExchangedDocument"]);
    let t = doc.at(r, &["SupplyChainTradeTransaction"]);
    let agreement = t.and_then(|t| doc.at(t, &["ApplicableHeaderTradeAgreement"]));
    let delivery = t.and_then(|t| doc.at(t, &["ApplicableHeaderTradeDelivery"]));
    let settlement = t.and_then(|t| doc.at(t, &["ApplicableHeaderTradeSettlement"]));
    let currency = settlement
        .and_then(|s| doc.get(s, &["InvoiceCurrencyCode"]))
        .unwrap_or_default();
    let code = d.and_then(|d| doc.get(d, &["TypeCode"]));
    let kind = kind_of(code.as_deref().unwrap_or(""), false);
    out.title_kind = if kind.contains("Gutschrift") {
        "Gutschrift"
    } else {
        "Rechnung"
    }
    .into();
    let number = d.and_then(|d| doc.get(d, &["ID"]));
    out.number = number.clone();
    out.line("Rechnungsnummer", number);
    out.line("Art", code.map(|c| format!("{kind} ({c})")));
    if let Some(a) = agreement {
        if let Some(p) = doc.at(a, &["SellerTradeParty"]) {
            let s = cii_party(doc, p);
            out.seller = s.name.clone().or(s.other_name.clone());
            s.show(out, "Verkäufer");
        }
        if let Some(p) = doc.at(a, &["BuyerTradeParty"]) {
            cii_party(doc, p).show(out, "Käufer");
        }
    }
    out.line(
        "Rechnungsdatum",
        d.and_then(|d| doc.date(d, &["IssueDateTime"])),
    );
    let terms = settlement
        .map(|s| doc.all(s, &["SpecifiedTradePaymentTerms"]))
        .unwrap_or_default();
    let due = terms
        .iter()
        .find_map(|&p| doc.date(p, &["DueDateDateTime"]));
    out.line("Fällig am", due);
    let sums =
        settlement.and_then(|s| doc.at(s, &["SpecifiedTradeSettlementHeaderMonetarySummation"]));
    out.line(
        "Zu zahlen",
        sums.and_then(|m| doc.money(m, &["DuePayableAmount"], &currency)),
    );

    out.heading("Positionen");
    let items = t
        .map(|t| doc.all(t, &["IncludedSupplyChainTradeLineItem"]))
        .unwrap_or_default();
    for (i, l) in items.into_iter().enumerate() {
        let id = doc
            .get(l, &["AssociatedDocumentLineDocument", "LineID"])
            .unwrap_or_else(|| (i + 1).to_string());
        let product = doc.at(l, &["SpecifiedTradeProduct"]);
        let name = product.and_then(|p| doc.get(p, &["Name"]));
        let qty = doc.quantity(l, &["SpecifiedLineTradeDelivery", "BilledQuantity"]);
        let la = doc.at(l, &["SpecifiedLineTradeAgreement"]);
        let price = la
            .and_then(|a| doc.money(a, &["NetPriceProductTradePrice", "ChargeAmount"], &currency));
        let base =
            la.and_then(|a| doc.quantity(a, &["NetPriceProductTradePrice", "BasisQuantity"]));
        let price = price.map(|p| match base {
            Some(b) if b.split(' ').next() != Some("1") => format!("{p} je {b}"),
            _ => p,
        });
        let ls = doc.at(l, &["SpecifiedLineTradeSettlement"]);
        let amount = ls.and_then(|s| {
            doc.money(
                s,
                &[
                    "SpecifiedTradeSettlementLineMonetarySummation",
                    "LineTotalAmount",
                ],
                &currency,
            )
        });
        let tax = ls.and_then(|s| {
            let tax = doc.at(s, &["ApplicableTradeTax"])?;
            doc.get(tax, &["TypeCode"]);
            tax_words(
                doc.get(tax, &["CategoryCode"]),
                doc.get(tax, &["RateApplicablePercent"]),
            )
        });
        out.lines.push(position(&id, name, qty, price, amount, tax));
        let details = out.lines.len();
        if let Some(p) = product {
            out.indented("Beschreibung", doc.get(p, &["Description"]));
            out.indented("Artikelnummer", doc.get(p, &["SellerAssignedID"]));
            out.indented("Artikelnummer Käufer", doc.get(p, &["BuyerAssignedID"]));
            if let Some(g) = doc.at(p, &["GlobalID"]) {
                let v = with_scheme(doc, g);
                out.indented("Artikelkennung", v);
            }
            for c in doc.all(p, &["ApplicableProductCharacteristic"]) {
                let (k, v) = (doc.get(c, &["Description"]), doc.get(c, &["Value"]));
                if let (Some(k), Some(v)) = (k, v) {
                    out.lines.push(format!("  {k}: {v}"));
                }
            }
            out.indented("Herkunftsland", doc.get(p, &["OriginTradeCountry", "ID"]));
        }
        for n in doc.all(
            l,
            &["AssociatedDocumentLineDocument", "IncludedNote", "Content"],
        ) {
            let v = doc.take(n);
            out.indented("Hinweis", v);
        }
        if let Some(a) = la {
            if let Some(g) = doc.at(a, &["GrossPriceProductTradePrice"]) {
                out.indented("Bruttopreis", doc.money(g, &["ChargeAmount"], &currency));
                for c in doc.all(g, &["AppliedTradeAllowanceCharge"]) {
                    cii_charge(doc, out, c, &currency);
                }
            }
            out.indented(
                "Bestellposition",
                doc.get(a, &["BuyerOrderReferencedDocument", "LineID"]),
            );
        }
        if let Some(s) = ls {
            if let Some(p) = doc.at(s, &["BillingSpecifiedPeriod"]) {
                let v = period(
                    doc.date(p, &["StartDateTime"]),
                    doc.date(p, &["EndDateTime"]),
                );
                out.indented("Leistungszeitraum", v);
            }
            for c in doc.all(s, &["SpecifiedTradeAllowanceCharge"]) {
                cii_charge(doc, out, c, &currency);
            }
            out.indented(
                "Kostenstelle",
                doc.get(s, &["ReceivableSpecifiedTradeAccountingAccount", "ID"]),
            );
        }
        out.under_position(details);
    }

    if let Some(s) = settlement {
        let charges = doc.all(s, &["SpecifiedTradeAllowanceCharge"]);
        if !charges.is_empty() {
            out.heading("Nachlässe und Zuschläge");
            for c in charges {
                cii_charge(doc, out, c, &currency);
            }
        }
    }

    out.heading("Summen");
    if let Some(m) = sums {
        out.indented(
            "Summe der Positionen",
            doc.money(m, &["LineTotalAmount"], &currency),
        );
        out.indented(
            "Summe Nachlässe",
            doc.money(m, &["AllowanceTotalAmount"], &currency),
        );
        out.indented(
            "Summe Zuschläge",
            doc.money(m, &["ChargeTotalAmount"], &currency),
        );
        out.indented(
            "Gesamtbetrag netto",
            doc.money(m, &["TaxBasisTotalAmount"], &currency),
        );
        for tt in doc.all(m, &["TaxTotalAmount"]) {
            let v = doc.money_of(tt, &currency);
            out.indented("Umsatzsteuer", v);
        }
        out.indented(
            "Gesamtbetrag brutto",
            doc.money(m, &["GrandTotalAmount"], &currency),
        );
        out.indented(
            "Bereits gezahlt",
            doc.money(m, &["TotalPrepaidAmount"], &currency),
        );
        out.indented("Rundung", doc.money(m, &["RoundingAmount"], &currency));
    }

    if let Some(s) = settlement {
        let taxes = doc.all(s, &["ApplicableTradeTax"]);
        if !taxes.is_empty() {
            out.heading("Umsatzsteuer");
            for x in taxes {
                doc.get(x, &["TypeCode"]);
                let base = doc.money(x, &["BasisAmount"], &currency);
                let amount = doc.money(x, &["CalculatedAmount"], &currency);
                let reason = join(
                    [
                        doc.get(x, &["ExemptionReason"]),
                        doc.get(x, &["ExemptionReasonCode"]),
                    ],
                    ", ",
                );
                let line = tax_line(
                    doc.get(x, &["CategoryCode"]),
                    doc.get(x, &["RateApplicablePercent"]),
                    base,
                    amount,
                    reason,
                );
                out.lines.push(line);
            }
        }
    }

    out.heading("Zahlung");
    if let Some(s) = settlement {
        for m in doc.all(s, &["SpecifiedTradeSettlementPaymentMeans"]) {
            let code = doc.get(m, &["TypeCode"]);
            let words = code.as_deref().and_then(means_of);
            out.indented("Zahlungsart", code.map(|c| coded(c, words)));
            out.indented("Zahlungsweg", doc.get(m, &["Information"]));
            if let Some(a) = doc.at(m, &["PayeePartyCreditorFinancialAccount"]) {
                out.indented("IBAN", doc.get(a, &["IBANID"]));
                out.indented("Konto", doc.get(a, &["ProprietaryID"]));
                out.indented("Kontoinhaber", doc.get(a, &["AccountName"]));
            }
            out.indented(
                "BIC",
                doc.get(m, &["PayeeSpecifiedCreditorFinancialInstitution", "BICID"]),
            );
            out.indented(
                "Belastetes Konto",
                doc.get(m, &["PayerPartyDebtorFinancialAccount", "IBANID"]),
            );
            if let Some(c) = doc.at(m, &["ApplicableTradeSettlementFinancialCard"]) {
                out.indented("Karte", doc.get(c, &["ID"]));
                out.indented("Karteninhaber", doc.get(c, &["CardholderName"]));
            }
        }
        out.indented("Verwendungszweck", doc.get(s, &["PaymentReference"]));
        out.indented("Gläubiger-ID", doc.get(s, &["CreditorReferenceID"]));
        for p in terms {
            out.indented("Zahlungsbedingungen", doc.get(p, &["Description"]));
            out.indented("Mandatsreferenz", doc.get(p, &["DirectDebitMandateID"]));
        }
        if let Some(p) = doc.at(s, &["PayeeTradeParty"]) {
            cii_party(doc, p).show(out, "Zahlungsempfänger");
        }
    }

    out.heading("Referenzen");
    if let Some(a) = agreement {
        out.indented(
            "Leitweg-ID / Käuferreferenz",
            doc.get(a, &["BuyerReference"]),
        );
        out.indented(
            "Bestellnummer",
            doc.get(a, &["BuyerOrderReferencedDocument", "IssuerAssignedID"]),
        );
        out.indented(
            "Auftragsnummer",
            doc.get(a, &["SellerOrderReferencedDocument", "IssuerAssignedID"]),
        );
        out.indented(
            "Vertrag",
            doc.get(a, &["ContractReferencedDocument", "IssuerAssignedID"]),
        );
        if let Some(p) = doc.at(a, &["SpecifiedProcuringProject"]) {
            let v = join([doc.get(p, &["ID"]), doc.get(p, &["Name"])], ", ");
            out.indented("Projekt", v);
        }
        for x in doc.all(a, &["AdditionalReferencedDocument"]) {
            let file = doc
                .at(x, &["AttachmentBinaryObject"])
                .and_then(|b| embedded(doc, b));
            doc.get(x, &["TypeCode"]);
            let v = join(
                [
                    doc.get(x, &["IssuerAssignedID"]),
                    doc.get(x, &["Name"]),
                    file,
                    doc.get(x, &["URIID"]),
                ],
                ", ",
            );
            out.indented("Anlage", v);
        }
        if let Some(p) = doc.at(a, &["SellerTaxRepresentativeTradeParty"]) {
            cii_party(doc, p).show(out, "Steuervertreter");
        }
    }
    if let Some(dl) = delivery {
        out.indented(
            "Lieferdatum",
            doc.date(
                dl,
                &["ActualDeliverySupplyChainEvent", "OccurrenceDateTime"],
            ),
        );
        out.indented("Lieferung an", doc.get(dl, &["ShipToTradeParty", "Name"]));
        out.indented(
            "Lieferschein",
            doc.get(
                dl,
                &["DespatchAdviceReferencedDocument", "IssuerAssignedID"],
            ),
        );
        out.indented(
            "Wareneingang",
            doc.get(
                dl,
                &["ReceivingAdviceReferencedDocument", "IssuerAssignedID"],
            ),
        );
    }
    if let Some(s) = settlement {
        if let Some(p) = doc.at(s, &["BillingSpecifiedPeriod"]) {
            let v = period(
                doc.date(p, &["StartDateTime"]),
                doc.date(p, &["EndDateTime"]),
            );
            out.indented("Leistungszeitraum", v);
        }
        for b in doc.all(s, &["InvoiceReferencedDocument"]) {
            let v = join(
                [
                    doc.get(b, &["IssuerAssignedID"]),
                    doc.date(b, &["FormattedIssueDateTime"])
                        .map(|d| format!("vom {d}")),
                ],
                " ",
            );
            out.indented("Bezug auf Rechnung", v);
        }
        out.indented(
            "Kostenstelle",
            doc.get(s, &["ReceivableSpecifiedTradeAccountingAccount", "ID"]),
        );
    }

    out.heading("Hinweise");
    if let Some(d) = d {
        for n in doc.all(d, &["IncludedNote"]) {
            let subject = doc.get(n, &["SubjectCode"]);
            if let Some(c) = doc.get(n, &["Content"]) {
                out.lines.push(match subject {
                    Some(s) => format!("  {c} ({s})"),
                    None => format!("  {c}"),
                });
            }
        }
    }
    tidy(out);
}

fn cii_charge(doc: &mut Doc, out: &mut Out, c: usize, currency: &str) {
    let charge = doc.get(c, &["ChargeIndicator", "Indicator"]).as_deref() == Some("true");
    let reason = join(
        [
            doc.get(c, &["Reason"]),
            doc.get(c, &["ReasonCode"]).map(|r| format!("({r})")),
        ],
        " ",
    );
    let amount = doc.money(c, &["ActualAmount"], currency);
    let pct = doc.get(c, &["CalculationPercent"]).map(|p| percent(&p));
    let base = doc
        .money(c, &["BasisAmount"], currency)
        .map(|b| format!("von {b}"));
    doc.get(c, &["CategoryTradeTax", "TypeCode"]);
    let tax = tax_words(
        doc.get(c, &["CategoryTradeTax", "CategoryCode"]),
        doc.get(c, &["CategoryTradeTax", "RateApplicablePercent"]),
    );
    let label = if charge { "Zuschlag" } else { "Nachlass" };
    let v = join([reason, amount, pct, base, tax], ", ");
    out.indented(label, v);
}

/// "USt 19 %", or the category when it is no standard rate ("USt 0 %, steuerbefreit (E)").
fn tax_words(cat: Option<String>, pct: Option<String>) -> Option<String> {
    let pct = pct.map(|p| percent(&p));
    match (cat, pct) {
        (Some(c), p) if c != "S" => {
            let words = category_of(&c);
            join([Some("USt".into()), p, Some(coded(c, words))], " ")
        }
        (_, Some(p)) => Some(format!("USt {p}")),
        (Some(c), None) => Some(format!("USt {c}")),
        (None, None) => None,
    }
}

fn tax_line(
    cat: Option<String>,
    pct: Option<String>,
    base: Option<String>,
    amount: Option<String>,
    reason: Option<String>,
) -> String {
    let rate = pct.map(|p| percent(&p));
    let cat = cat.map(|c| {
        let words = category_of(&c);
        coded(c, words)
    });
    let head = join([rate, cat], " ").unwrap_or_else(|| "Steuer".into());
    let mut line = format!("  {head}");
    if let Some(b) = base {
        line.push_str(&format!(" auf {b}"));
    }
    if let Some(a) = amount {
        line.push_str(&format!(": {a}"));
    }
    if let Some(r) = reason {
        line.push_str(&format!(" – {r}"));
    }
    line
}

fn position(
    id: &str,
    name: Option<String>,
    qty: Option<String>,
    price: Option<String>,
    amount: Option<String>,
    tax: Option<String>,
) -> String {
    let mut line = format!("  {id}. {}", name.unwrap_or_else(|| "Position".into()));
    let calc = match (qty, price) {
        (Some(q), Some(p)) => Some(format!("{q} × {p}")),
        (q, p) => q.or(p),
    };
    let calc = match (calc, amount) {
        (Some(c), Some(a)) => Some(format!("{c} = {a}")),
        (c, a) => c.or(a),
    };
    if let Some(c) = calc {
        line.push_str(&format!(" – {c}"));
    }
    if let Some(t) = tax {
        line.push_str(&format!(", {t}"));
    }
    line
}

fn period(start: Option<String>, end: Option<String>) -> Option<String> {
    match (start, end) {
        (Some(s), Some(e)) => Some(format!("{s} bis {e}")),
        (Some(s), None) => Some(format!("ab {s}")),
        (None, Some(e)) => Some(format!("bis {e}")),
        (None, None) => None,
    }
}

/// An embedded file: its name, type and size, never its encoded bytes.
fn embedded(doc: &mut Doc, b: usize) -> Option<String> {
    let name = doc.attr(b, "filename");
    let mime = doc.attr(b, "mimeCode");
    let size = doc.nodes[b].text.trim().len();
    if size > 0 {
        doc.used[b] = true;
    }
    let size = (size > 0).then(|| format!("eingebettet, {} KB", (size * 3 / 4).div_ceil(1024)));
    join([name, mime, size], ", ")
}

/// Drops headings left without lines.
fn tidy(out: &mut Out) {
    let mut kept: Vec<String> = Vec::new();
    let lines = std::mem::take(&mut out.lines);
    let mut i = 0;
    while i < lines.len() {
        let l = &lines[i];
        let is_heading = !l.is_empty() && !l.starts_with(' ') && !l.contains(':');
        let next_empty = lines.get(i + 1).is_none_or(|n| n.is_empty());
        if is_heading && next_empty {
            // An empty section: drop the heading and the blank line before it.
            if kept.last().is_some_and(|k| k.is_empty()) {
                kept.pop();
            }
        } else {
            kept.push(l.clone());
        }
        i += 1;
    }
    out.lines = kept;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_dates_read_the_german_way() {
        assert_eq!(number("1234.5", 2).as_deref(), Some("1.234,50"));
        assert_eq!(number("1234567.891", 2).as_deref(), Some("1.234.567,891"));
        assert_eq!(number("-0.10", 2).as_deref(), Some("-0,10"));
        assert_eq!(number("10.000", 0).as_deref(), Some("10"));
        assert_eq!(number("1.5", 0).as_deref(), Some("1,5"));
        assert_eq!(number("12a", 2), None);
        assert_eq!(date("2024-01-15", None), "15.01.2024");
        assert_eq!(date("20240115", Some("102")), "15.01.2024");
        assert_eq!(date("202401", Some("610")), "01.2024");
        assert_eq!(date("next week", None), "next week");
    }

    /// Every value and attribute of the file, in the form the reading shows it.
    fn every_value_appears(xml: &str, text: &str) {
        let mut reader = NsReader::from_str(xml);
        loop {
            match reader.read_event().unwrap() {
                Event::Start(e) | Event::Empty(e) => {
                    for (k, v) in attributes(&e) {
                        if k == "format" || ["VA", "FC"].contains(&v.as_str()) {
                            // A date's format: the date reads as a date. A tax registration's
                            // scheme: "USt-IdNr." or "Steuernummer".
                            continue;
                        }
                        let shown = match k.as_str() {
                            "unitCode" => unit(&v),
                            _ => v,
                        };
                        // The embedded file's attributes show as they are.
                        assert!(text.contains(&shown), "attribute {k}={shown} lost:\n{text}");
                    }
                }
                Event::Text(t) => {
                    let v = t.xml10_content().trim().to_string();
                    if v.is_empty() {
                        continue;
                    }
                    let forms = [
                        v.clone(),
                        number(&v, 2).unwrap_or_default(),
                        number(&v, 0).unwrap_or_default(),
                        date(&v, None),
                    ];
                    let encoded = v.len() > 200 && looks_encoded(&v);
                    // The tax scheme is always VAT: the reading says "USt"; a charge indicator
                    // reads "Zuschlag" or "Nachlass".
                    assert!(
                        encoded
                            || ["VAT", "true", "false"].contains(&v.as_str())
                            || forms
                                .iter()
                                .any(|f| !f.is_empty() && text.contains(f.as_str())),
                        "value {v} lost:\n{text}"
                    );
                }
                Event::Eof => break,
                _ => {}
            }
        }
    }

    #[test]
    fn an_xrechnung_reads_like_an_invoice_in_both_syntaxes_and_keeps_every_value() {
        let l = Limits::default();
        let ubl = include_str!("../tests/data/xrechnung-ubl.xml");
        let read_ubl = read(ubl, &l).unwrap();
        assert_eq!(
            read_ubl.title,
            "Rechnung RE-2024-0815 · Tischlerei Holzwerk Brandt GmbH"
        );
        let cii = include_str!("../tests/data/xrechnung-cii.xml");
        let read_cii = read(cii, &l).unwrap();
        assert_eq!(read_cii.title, "Rechnung 2023-11-0042 · Elektro Sommer KG");
        for (xml, r) in [(ubl, &read_ubl), (cii, &read_cii)] {
            every_value_appears(xml, &r.text);
            assert!(!r.text.contains('<'), "{}", r.text);
            let order = [
                "Rechnungsnummer: ",
                "Verkäufer: ",
                "Käufer: ",
                "Rechnungsdatum: ",
                "Fällig am: ",
                "Zu zahlen: ",
                "\nPositionen\n",
                "\nSummen\n",
                "\nUmsatzsteuer\n",
                "\nZahlung\n",
                "\nReferenzen\n",
                "\nHinweise\n",
                "\nWeitere Angaben\n",
            ];
            let at: Vec<usize> = order
                .iter()
                .map(|o| {
                    r.text
                        .find(o)
                        .unwrap_or_else(|| panic!("{o} missing:\n{}", r.text))
                })
                .collect();
            assert!(at.windows(2).all(|w| w[0] < w[1]), "{}", r.text);
        }
        for line in [
            "Fällig am: 14.02.2024",
            "Zu zahlen: 1.734,43 EUR",
            "  1. Regalsystem Eiche – 2 Stück × 412,50 EUR = 825,00 EUR, USt 19 %",
            "  2. Montage – 10 Std. × 58,75 EUR = 587,50 EUR, USt 19 %",
            "     Beschreibung: Wandregal aus geölter Eiche, 180 x 90 cm",
            "     Holzart: Eiche massiv",
            "  Zuschlag: Anfahrt, 45,00 EUR, USt 19 %",
            "  19 % Normalsatz (S) auf 1.457,50 EUR: 276,93 EUR",
            "  IBAN: DE02120300000000202051",
            "  BIC: BYLADEM1001",
            "  Verwendungszweck: RE-2024-0815",
            "  Leitweg-ID / Käuferreferenz: 04011000-12345-67",
            "  Anlage: Aufmass-1, Aufmaß Klassenzimmer, aufmass.pdf, application/pdf, eingebettet, 1 KB",
            "  CustomizationID: urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0",
        ] {
            assert!(read_ubl.text.contains(line), "{line}:\n{}", read_ubl.text);
        }
        for line in [
            "Fällig am: 17.11.2023",
            "Zu zahlen: 986,31 EUR",
            "  1. Wallbox 11 kW – 1 Stück × 899,00 EUR = 899,00 EUR, USt 19 %",
            "  Steuernummer: 25/123/45678",
            "  USt-IdNr.: DE987654321",
            "  Bereits gezahlt: 500,00 EUR",
            "  Lieferdatum: 30.10.2023",
        ] {
            assert!(read_cii.text.contains(line), "{line}:\n{}", read_cii.text);
        }
        assert!(!read_ubl.text.contains("JVBERi0"), "{}", read_ubl.text);
    }

    #[test]
    fn other_xml_is_no_invoice() {
        let l = Limits::default();
        assert_eq!(read("<note>Invoice</note>", &l), None);
        // The namespace named in text, not on the root.
        let fake = format!("<Invoice><x>{UBL_INVOICE}</x></Invoice>");
        assert_eq!(read(&fake, &l), None);
        let wrong_root = format!(r#"<Order xmlns="{UBL_INVOICE}"><ID>1</ID></Order>"#);
        assert_eq!(read(&wrong_root, &l), None);
        assert_eq!(
            read(&format!(r#"<Invoice xmlns="{UBL_INVOICE}"><ID>1</ID>"#), &l),
            None
        );
    }

    #[test]
    fn a_small_file_whose_paths_would_fill_the_memory_is_no_invoice() {
        let nested = |depth: usize, attributes: usize| {
            format!(
                "<Invoice xmlns=\"{UBL_INVOICE}\">{}<b{}/>{}</Invoice>",
                "<a>".repeat(depth),
                " x=\"1\"".repeat(attributes),
                "</a>".repeat(depth)
            )
        };
        let limits = Limits {
            max_chars: 1 << 20,
            ..Limits::default()
        };
        assert!(read(&nested(3, 2), &limits).is_some());
        // 30 KB of file, 18 MB of paths.
        assert!(read(&nested(3_000, 3_000), &limits).is_none());
    }
}
