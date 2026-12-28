use crate::codec::Writer;
use crate::{Document, DocumentInfo, Limits, Result, Sink, invalid};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

#[derive(Default)]
struct StagedDocument {
    identity: Vec<u8>,
    fields: [Vec<(u32, u32)>; 2],
}

/// A batch owns each distinct word once, with a term number and position per occurrence.
/// Validation and document numbering happen at build time, in identity order.
#[derive(Default)]
pub struct Batch {
    documents: Vec<StagedDocument>,
    terms: Vec<Arc<str>>,
    numbers: HashMap<Arc<str>, u32>,
}
impl Batch {
    pub fn is_empty(&self) -> bool {
        self.documents.is_empty()
    }
    pub fn clear(&mut self) {
        self.documents.clear();
        self.terms.clear();
        self.numbers.clear();
    }
    /// Calls `words(field, emit)` for the name (0), then body (1). Word text is copied
    /// only on its first occurrence in the batch. A field keeps its first `field_words`
    /// words, so no single document can exceed the bound its piece is built under.
    /// Returns the two field lengths.
    pub fn push(
        &mut self,
        identity: Vec<u8>,
        field_words: u32,
        mut words: impl FnMut(usize, &mut dyn FnMut(&str, u32)),
    ) -> Result<[u64; 2]> {
        let mut doc = StagedDocument {
            identity,
            ..StagedDocument::default()
        };
        let mut overflow = false;
        for (field, output) in doc.fields.iter_mut().enumerate() {
            words(field, &mut |text, position| {
                if output.len() as u64 >= u64::from(field_words) {
                    return;
                }
                let number = if let Some(number) = self.numbers.get(text) {
                    *number
                } else {
                    let Ok(number) = u32::try_from(self.terms.len()) else {
                        overflow = true;
                        return;
                    };
                    let text: Arc<str> = text.into();
                    self.terms.push(text.clone());
                    self.numbers.insert(text, number);
                    number
                };
                output.push((number, position));
            });
        }
        if overflow {
            return Err(invalid("term count bound"));
        }
        let lengths = doc.fields.each_ref().map(|f| f.len() as u64);
        self.documents.push(doc);
        Ok(lengths)
    }
    pub fn build(&self, sink: &mut dyn Sink, limits: Limits) -> Result<()> {
        let documents: Vec<_> = self
            .documents
            .iter()
            .map(|doc| Interned {
                doc,
                terms: &self.terms,
            })
            .collect();
        build_inputs(&documents, sink, limits)
    }
}

trait Input {
    fn identity(&self) -> &[u8];
    fn lengths(&self) -> [usize; 2];
    fn words(&self, field: usize) -> impl Iterator<Item = (&str, u32)>;
}
impl Input for Document {
    fn identity(&self) -> &[u8] {
        &self.identity
    }
    fn lengths(&self) -> [usize; 2] {
        [self.name.len(), self.body.len()]
    }
    fn words(&self, field: usize) -> impl Iterator<Item = (&str, u32)> {
        [&self.name, &self.body][field]
            .iter()
            .map(|word| (word.text.as_str(), word.position))
    }
}
struct Interned<'a> {
    doc: &'a StagedDocument,
    terms: &'a [Arc<str>],
}
impl Input for Interned<'_> {
    fn identity(&self) -> &[u8] {
        &self.doc.identity
    }
    fn lengths(&self) -> [usize; 2] {
        self.doc.fields.each_ref().map(Vec::len)
    }
    fn words(&self, field: usize) -> impl Iterator<Item = (&str, u32)> {
        self.doc.fields[field]
            .iter()
            .map(|(term, position)| (self.terms[*term as usize].as_ref(), *position))
    }
}

/// Build one batch; documents are assigned IDs by byte identity, independently of input order.
pub fn build(documents: &[Document], sink: &mut dyn Sink, limits: Limits) -> Result<()> {
    build_inputs(documents, sink, limits)
}

fn build_inputs(documents: &[impl Input], sink: &mut dyn Sink, limits: Limits) -> Result<()> {
    if documents.len() as u64 > u64::from(limits.documents) {
        return Err(invalid("document count bound"));
    }
    let mut order: Vec<_> = documents.iter().collect();
    order.sort_by(|a, b| a.identity().cmp(b.identity()));
    let mut writer = Writer::new(sink, limits)?;
    let mut terms: BTreeMap<&str, [Vec<(u32, u32)>; 2]> = BTreeMap::new();
    for (id, doc) in order.iter().enumerate() {
        if id > 0 && order[id - 1].identity() == doc.identity() {
            return Err(invalid("duplicate document identity"));
        }
        if doc.identity().len() as u64 > u64::from(limits.identity_bytes) {
            return Err(invalid("identity byte bound"));
        }
        let lengths = doc.lengths();
        if lengths
            .iter()
            .any(|n| *n as u64 > u64::from(limits.field_words))
        {
            return Err(invalid("field word bound"));
        }
        writer.document(&DocumentInfo {
            identity: doc.identity().to_vec(),
            lengths: lengths.map(|n| n as u32),
        })?;
        for field in 0..2 {
            for (word, position) in doc.words(field) {
                if word.is_empty() || word.len() as u64 > u64::from(limits.word_bytes) {
                    return Err(invalid("word byte bound"));
                }
                if !terms.contains_key(word) && terms.len() as u64 == u64::from(limits.terms) {
                    return Err(invalid("term count bound"));
                }
                terms.entry(word).or_default()[field].push((id as u32, position));
            }
        }
    }
    for (word, mut fields) in terms {
        for field in &mut fields {
            field.sort_unstable();
        }
        let start = writer.begin_term(word)?;
        let mut lists = [Default::default(); 2];
        for (field, list) in lists.iter_mut().enumerate() {
            let mut counts = fields[field].chunk_by(|a, b| a.0 == b.0);
            let mut positions = fields[field].chunk_by(|a, b| a.0 == b.0);
            *list = writer.list(
                || Ok(counts.next().map(|p| (p[0].0, p.len() as u32))),
                || {
                    Ok(positions
                        .next()
                        .map(|p| (p[0].0, p.iter().map(|(_, position)| *position).collect())))
                },
            )?;
        }
        writer.end_term(start, lists)?;
    }
    writer.finish()
}
