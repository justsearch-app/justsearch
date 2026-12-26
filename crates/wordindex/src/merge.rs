use crate::codec::{Cursor, Lengths, Term, Writer, identity, term};
use crate::{DocumentInfo, Limits, Result, Sink, View, invalid};

struct Documents<'a> {
    view: View<'a>,
    next: u32,
    head: Option<(u32, DocumentInfo)>,
    previous: Option<Vec<u8>>,
    lengths: Lengths<'a>,
}
impl Documents<'_> {
    fn advance(&mut self) -> Result<()> {
        self.head = None;
        while self.next < self.view.piece.document_count() {
            let id = self.next;
            self.next += 1;
            let info = DocumentInfo {
                identity: identity(self.view.piece, id)?,
                lengths: self.lengths.get(id)?,
            };
            if self.previous.as_ref().is_some_and(|p| *p >= info.identity) {
                return Err(invalid("input document order"));
            }
            self.previous = Some(info.identity.clone());
            if !self.view.dead.contains(id)? {
                self.head = Some((id, info));
                break;
            }
        }
        Ok(())
    }
}
struct Terms<'a> {
    view: View<'a>,
    next: u32,
    head: Option<Term>,
    previous: Option<String>,
}
impl Terms<'_> {
    fn advance(&mut self) -> Result<()> {
        self.head = None;
        if self.next < self.view.piece.term_count() {
            let t = term(self.view.piece, self.next)?;
            self.next += 1;
            if self.previous.as_ref().is_some_and(|p| *p >= t.word) {
                return Err(invalid("input term order"));
            }
            self.previous = Some(t.word.clone());
            self.head = Some(t);
        }
        Ok(())
    }
}
struct ListMerge<'a> {
    cursors: Vec<(usize, Cursor<'a>)>,
}
impl<'a> ListMerge<'a> {
    fn new(terms: &[Terms<'a>], word: &str, field: usize) -> Result<Self> {
        let mut cursors = Vec::new();
        for (piece, source) in terms.iter().enumerate() {
            if let Some(t) = source.head.as_ref().filter(|t| t.word == word) {
                let mut cursor = Cursor::new(source.view.piece, t.lists[field]);
                cursor.seek(0)?;
                cursors.push((piece, cursor));
            }
        }
        Ok(Self { cursors })
    }
    fn next(
        &mut self,
        maps: &[Vec<Option<u32>>],
        positions: bool,
    ) -> Result<Option<(u32, u32, Vec<u32>)>> {
        for (piece, cursor) in &mut self.cursors {
            while cursor
                .head()
                .is_some_and(|(doc, _)| maps[*piece][doc as usize].is_none())
            {
                // Even discarded input positions are validated by a merge.
                if positions {
                    let doc = cursor.head().ok_or_else(|| invalid("missing posting"))?.0;
                    cursor.all_positions(doc)?;
                }
                cursor.next()?;
            }
        }
        let source = self
            .cursors
            .iter()
            .enumerate()
            .filter_map(|(i, (piece, c))| {
                let (old, _) = c.head()?;
                Some((i, maps[*piece][old as usize]?))
            })
            .min_by_key(|(_, doc)| *doc);
        let Some((i, doc)) = source else {
            return Ok(None);
        };
        let (_, cursor) = &mut self.cursors[i];
        let (old, count) = cursor
            .head()
            .ok_or_else(|| invalid("missing merge posting"))?;
        let values = if positions {
            cursor.all_positions(old)?
        } else {
            Vec::new()
        };
        cursor.next()?;
        Ok(Some((doc, count, values)))
    }
}
/// Stream field counts before positions; no input piece or whole posting list is materialized.
/// Duplicate live identities are an error: callers must retire replaced documents explicitly.
pub fn merge(views: &[View<'_>], sink: &mut dyn Sink, limits: Limits) -> Result<()> {
    let mut writer = Writer::new(sink, limits)?;
    let mut maps = Vec::new();
    let mut documents = Vec::new();
    for view in views {
        view.validate_all()?;
        maps.push(vec![None; view.piece.document_count() as usize]);
        let mut cursor = Documents {
            view: *view,
            next: 0,
            head: None,
            previous: None,
            lengths: Lengths::new(view.piece),
        };
        cursor.advance()?;
        documents.push(cursor);
    }
    let mut next_id = 0u32;
    let mut previous = None;
    while let Some(piece) = documents
        .iter()
        .enumerate()
        .filter(|(_, d)| d.head.is_some())
        .min_by(|(_, a), (_, b)| {
            a.head
                .as_ref()
                .map(|(_, i)| &i.identity)
                .cmp(&b.head.as_ref().map(|(_, i)| &i.identity))
        })
        .map(|(i, _)| i)
    {
        let (old, info) = documents[piece]
            .head
            .take()
            .ok_or_else(|| invalid("missing merge document"))?;
        if previous.as_ref().is_some_and(|p| *p >= info.identity) {
            return Err(invalid("duplicate live document identity"));
        }
        writer.document(&info)?;
        previous = Some(info.identity);
        maps[piece][old as usize] = Some(next_id);
        next_id = next_id
            .checked_add(1)
            .ok_or_else(|| invalid("merged document count"))?;
        documents[piece].advance()?;
    }
    let mut terms = Vec::new();
    for view in views {
        let mut cursor = Terms {
            view: *view,
            next: 0,
            head: None,
            previous: None,
        };
        cursor.advance()?;
        terms.push(cursor);
    }
    loop {
        let word = terms
            .iter()
            .filter_map(|t| t.head.as_ref().map(|t| &t.word))
            .min()
            .cloned();
        let Some(word) = word else {
            break;
        };
        // Count through document blocks only; vanished words have no output record.
        let mut live = false;
        for field in 0..2 {
            let mut counts = ListMerge::new(&terms, &word, field)?;
            if counts.next(&maps, false)?.is_some() {
                live = true;
                break;
            }
        }
        if live {
            let start = writer.begin_term(&word)?;
            let mut lists = [Default::default(); 2];
            for (field, list) in lists.iter_mut().enumerate() {
                let mut counts = ListMerge::new(&terms, &word, field)?;
                let mut positions = ListMerge::new(&terms, &word, field)?;
                *list = writer.list(
                    || {
                        Ok(counts
                            .next(&maps, false)?
                            .map(|(doc, count, _)| (doc, count)))
                    },
                    || {
                        Ok(positions
                            .next(&maps, true)?
                            .map(|(doc, _, values)| (doc, values)))
                    },
                )?;
            }
            writer.end_term(start, lists)?;
        } else {
            // A vanished word still has its positions checked.
            for field in 0..2 {
                let mut positions = ListMerge::new(&terms, &word, field)?;
                while positions.next(&maps, true)?.is_some() {}
            }
        }
        for cursor in &mut terms {
            if cursor.head.as_ref().is_some_and(|t| t.word == word) {
                cursor.advance()?;
            }
        }
    }
    writer.finish()
}
