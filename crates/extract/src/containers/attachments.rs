//! A page number in a container is an ordinal in this reading, never a path.
//! Replay the same bounded traversal for drawing. Keep only the requested
//! attachment and following ones that fit in a small read-ahead buffer.
use super::{Context, Dispatch, EXPANDED, encoding, mime, plant};
use crate::{Kind, Limits};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fmt::Write, sync::Arc, time::Instant};

const MAX_PAGES: usize = 256;
const BUFFER: usize = 8 << 20;

pub const LIST_MISMATCH: &str = "attachment list differs";

pub struct Attachment {
    pub bytes: Arc<[u8]>,
    pub page: usize,
    pub pdf: bool,
}

/// A picture, or a page of a PDF that holds no words, as the mail or archive around it names it.
pub struct Pictured {
    pub name: String,
    pub bytes: Arc<[u8]>,
    pub page: usize,
    pub pdf: bool,
}

/// What of a mail or an archive can be seen or opened, and what is locked, each in its order.
#[derive(Default)]
pub struct Inside {
    pub pictures: Vec<Pictured>,
    pub pdfs: Vec<String>,
    /// Files in it that no one reads without their password.
    pub locked: Vec<String>,
}

/// The PDFs of a mail or an archive, by the names they have there. The one that is asked for is
/// taken along.
#[derive(Default)]
struct Books {
    names: Vec<String>,
    wanted: Option<usize>,
    taken: Option<Vec<u8>>,
}

/// Smaller ones are signs and lines of a letter's design, not something that was sent.
const SIGN: u32 = 64;
const SHOWN: usize = 48 << 20;

#[derive(Default)]
pub(super) struct List {
    pub(super) manifest: String,
    pub(super) count: usize,
    pub(super) message: Option<usize>,
    pub(super) expanded: u64,
    labels: BTreeSet<String>,
    start: Option<usize>,
    saved: Vec<Attachment>,
    /// Collects what is to be seen instead of what is to be recognized.
    shown: Option<Vec<Pictured>>,
    books: Books,
    locked: Vec<String>,
    buffered: usize,
}

impl Context<'_> {
    // The part, name, and (in ZIP) enclosing bytes have already paid the
    // native costs. Only the extra transfer decoding belongs to discovery.
    pub(super) fn mail_picture(&mut self, bytes: &[u8], part: &mime::Part) {
        let Some(list) = &mut self.attachments else {
            return;
        };
        if self.chars_cut {
            return;
        }
        let room = (EXPANDED - list.expanded).min(self.limits.max_input_bytes);
        let (data, broken) =
            encoding::transfer(&bytes[part.body.clone()], &part.transfer, room as usize);
        list.expanded += room.min(data.len() as u64);
        if data.len() as u64 > room {
            if room == self.limits.max_input_bytes {
                self.file_cut();
            } else {
                self.limit("scan-bytes", EXPANDED);
            }
            return;
        }
        if broken {
            self.warnings.add("transfer", "broken base64 tail dropped");
        }
        self.picture(&data, part.name.as_deref(), Some(&part.ty));
    }

    pub(super) fn picture(&mut self, data: &[u8], name: Option<&str>, mime: Option<&str>) {
        if self.attachments.is_none() || self.chars_cut {
            return;
        }
        if data.len() as u64 > self.limits.max_input_bytes {
            self.file_cut();
            return;
        }
        if self.attachments.as_ref().is_some_and(|l| l.shown.is_some()) {
            let sizes = jsr_pictures::sizes(data).unwrap_or_default();
            let seen = |(w, h): &(u32, u32)| *w.min(h) >= SIGN || plant("shown-picture-signs");
            let pages: Vec<_> = (1..).zip(&sizes).filter(|(_, s)| seen(s)).collect();
            let pages: Vec<_> = pages.into_iter().map(|(n, _)| n).collect();
            self.list_pages(data, name, false, &pages);
            return;
        }
        match jsr_pictures::document_pages(data) {
            Ok(pages) => {
                if !pages.is_empty()
                    && let Some(warning) = crate::jpeg_warning(data)
                {
                    self.own("inner");
                    self.warnings.add(
                        "picture",
                        format!("{}: {warning}", name.unwrap_or("Unnamed attachment")),
                    );
                }
                self.list_pages(data, name, false, &pages);
            }
            // MIME image/* includes formats outside picture discovery, e.g.
            // GIF signatures. Still accept a valid picture by its bytes.
            Err(_)
                if super::route(name, None) != Some(Kind::Picture)
                    && mime.is_some_and(|ty| {
                        !matches!(
                            ty.to_ascii_lowercase().as_str(),
                            "image/jpeg" | "image/jpg" | "image/png" | "image/tiff" | "image/webp"
                        )
                    }) => {}
            Err(error) => {
                self.own("inner");
                self.warnings.add(
                    "picture",
                    format!("{}: {error}", name.unwrap_or("Unnamed attachment")),
                );
            }
        }
    }

    /// A PDF that could be read.
    pub(super) fn book(&mut self, data: &[u8], name: Option<&str>) {
        let Some(list) = self.attachments.as_mut().filter(|l| l.shown.is_some()) else {
            return;
        };
        let books = &mut list.books;
        if books.names.len() == MAX_PAGES {
            return;
        }
        books.names.push(encoding::clean(name.unwrap_or("")));
        if books.wanted == Some(books.names.len()) || plant("attached-pdf-is-the-last") {
            books.taken = Some(data.to_vec());
        }
    }

    /// A file that needs its password.
    pub(super) fn locked(&mut self, name: Option<&str>) {
        if let Some(list) = self.attachments.as_mut().filter(|l| l.shown.is_some())
            && list.locked.len() < MAX_PAGES
            && !plant("locked-file-unnamed")
        {
            list.locked.push(encoding::clean(name.unwrap_or("")));
        }
    }

    pub(super) fn list_pages(
        &mut self,
        data: &[u8],
        name: Option<&str>,
        pdf: bool,
        pages: &[usize],
    ) {
        let Some(list) = &mut self.attachments else {
            return;
        };
        if pages.is_empty() {
            return;
        }
        if list.count == MAX_PAGES {
            self.limit("scan-pages", MAX_PAGES as u64);
            return;
        }
        let name = encoding::clean(name.unwrap_or(""));
        let message = list
            .message
            .map(|n| format!("Message {n} · "))
            .unwrap_or_default();
        let label = if name.is_empty() {
            "Unnamed attachment"
        } else {
            &name
        };
        // Reserve a label once per attachment, including all its pages.
        // The message prefix scopes collisions to a single mailbox message.
        let base = format!("{message}{label}");
        let mut label = base.clone();
        let mut ordinal = 1;
        while !list.labels.insert(label.clone()) {
            #[cfg(feature = "planted")]
            if std::env::var("JSR_PLANT").as_deref() == Ok("attachments-same-label") {
                break;
            }
            ordinal += 1;
            label = format!("{base} ({ordinal})");
        }
        let digest = Sha256::digest(data);
        let mut bytes = None;
        for &page in pages {
            if list.count == MAX_PAGES {
                self.limit("scan-pages", MAX_PAGES as u64);
                return;
            }
            list.count += 1;
            if let Some(shown) = &mut list.shown {
                let content = match &bytes {
                    Some(content) => Arc::clone(content),
                    None if list.buffered + data.len() > SHOWN => return,
                    None => {
                        list.buffered += data.len();
                        Arc::clone(bytes.insert(data.into()))
                    }
                };
                shown.push(Pictured {
                    name: label.clone(),
                    bytes: content,
                    page,
                    pdf,
                });
                continue;
            }
            let source = if pdf { "pdf" } else { "picture" };
            let _ = writeln!(list.manifest, "{digest:x} {source} {page} {label}");
            if let Some(first) = list.start
                && list.count == first + list.saved.len()
                && (first == list.count || bytes.is_some() || list.buffered + data.len() <= BUFFER)
            {
                let content = bytes.get_or_insert_with(|| {
                    list.buffered += data.len();
                    Arc::<[u8]>::from(data)
                });
                list.saved.push(Attachment {
                    bytes: content.clone(),
                    page,
                    pdf,
                });
            }
        }
    }
}

/// For use only by the contained drawing helper, after snapshot confirmation.
/// Reject a different traversal (including any different cuts or page order).
pub fn attachments(
    bytes: &[u8],
    kind: Kind,
    limits: &Limits,
    first: usize,
    expected: [u8; 32],
) -> Result<Vec<Attachment>, String> {
    if bytes.len() as u64 > limits.max_input_bytes || first == 0 || first > MAX_PAGES {
        return Err("attachment outside bounds".into());
    }
    let dispatch = Dispatch::new(kind, limits, Instant::now() + limits.time);
    let mut ctx = Context::new(limits, &dispatch);
    let _more = super::encoding::More::enter(matches!(kind, Kind::Mail | Kind::Mbox));
    // The same top-level reading as `read` (level 1): sender lines, newest mails first.
    if !crate::containers::plant("replay-not-top-level") {
        ctx.top = 1;
    }
    ctx.attachments = Some(List {
        start: Some(first),
        ..List::default()
    });
    ctx.container(bytes, kind, 1, true)?;
    ctx.time()?;
    let list = ctx.attachments.ok_or("no attachment list")?;
    if jsr_record::checksum(list.manifest.as_bytes()) != expected || list.saved.is_empty() {
        return Err(LIST_MISMATCH.into());
    }
    Ok(list.saved)
}

/// The pictures in a mail or an archive, in the order they stand there. Of a mailbox only those
/// of the mail with this number (its reading's `Message n`). For the contained drawing helper
/// alone: nothing in them is followed or loaded. With them its PDFs and what is locked in it.
pub fn pictures_in(
    bytes: &[u8],
    kind: Kind,
    limits: &Limits,
    mail: Option<usize>,
) -> Result<Inside, String> {
    let list = looked(bytes, kind, limits, mail, None)?;
    Ok(Inside {
        pictures: list.shown.unwrap_or_default(),
        pdfs: list.books.names,
        locked: list.locked,
    })
}

/// One of those PDFs, by its place among their names, counted from one.
pub fn pdf_in(
    bytes: &[u8],
    kind: Kind,
    limits: &Limits,
    mail: Option<usize>,
    number: usize,
) -> Result<Vec<u8>, String> {
    let list = looked(bytes, kind, limits, mail, Some(number))?;
    list.books.taken.ok_or_else(|| "no such attachment".into())
}

fn looked(
    bytes: &[u8],
    kind: Kind,
    limits: &Limits,
    mail: Option<usize>,
    wanted: Option<usize>,
) -> Result<List, String> {
    let deadline = Instant::now() + limits.time;
    let own;
    let (bytes, kind) = if kind == Kind::Mbox {
        let time = || match Instant::now() >= deadline {
            true => Err("time limit reached".into()),
            false => Ok(()),
        };
        let mut file = std::io::Cursor::new(bytes);
        let (messages, header) = (super::MESSAGES as usize, super::HEADER as usize);
        let (places, _) = mime::mailbox_places(&mut file, messages, header, |_| None, time)?;
        let place = mail.and_then(|n| places.get(n.checked_sub(1)?));
        let first = plant("shown-picture-of-another-mail").then(|| places.first());
        let place = first.flatten().or(place);
        let place = place.ok_or("no such mail")?;
        own = mime::mail_at(&mut file, place, limits.max_input_bytes)?.unwrap_or_default();
        (own.as_slice(), Kind::Mail)
    } else {
        (bytes, kind)
    };
    let dispatch = Dispatch::new(kind, limits, deadline);
    let mut ctx = Context::new(limits, &dispatch);
    let _more = super::encoding::More::enter(kind == Kind::Mail);
    ctx.top = 1;
    ctx.attachments = Some(List {
        shown: Some(Vec::new()),
        books: Books {
            wanted,
            ..Books::default()
        },
        ..List::default()
    });
    ctx.container(bytes, kind, 1, true)?;
    Ok(ctx.attachments.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlook_picture_data_is_not_part_of_native_expansion() -> Result<(), String> {
        // Keep the five-byte mini stream of the synthetic MSG but give
        // it an image name. Even a failed probe must cost no native bytes.
        let mut bytes = include_bytes!("../../tests/data/mail.msg").to_vec();
        let name: Vec<_> = "inside.png"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        bytes[5696..5716].copy_from_slice(&name);
        let limits = Limits::default();
        let read = |list| -> Result<_, String> {
            let dispatch = Dispatch::new(Kind::Msg, &limits, Instant::now() + limits.time);
            let mut context = Context::new(&limits, &dispatch);
            context.attachments = list;
            context.container(&bytes, Kind::Msg, 1, true)?;
            Ok((
                context.text,
                dispatch.expanded.get(),
                dispatch.entries.get(),
            ))
        };
        let native = read(None)?;
        assert_eq!(native.0, "Probe\nBody\ninside.png");
        assert_eq!(read(Some(List::default()))?, native);
        Ok(())
    }

    #[test]
    fn picture_transfer_leaves_the_last_native_bytes_available() -> Result<(), String> {
        let photo = include_bytes!("../../../jsr/tests/data/evidence/orchard.png");
        let banner = include_bytes!("../../../pictures/tests/data/color.png");
        for (image, expected) in [(photo.as_slice(), 1), (banner.as_slice(), 0)] {
            let bytes = [
                b"Content-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: image/png\r\n\r\n".as_slice(),
                image,
                b"\r\n--b\r\nContent-Type: text/plain\r\n\r\nOrnithology\r\n--b--\r\n",
            ].concat();
            let limits = Limits::default();
            let dispatch = Dispatch::new(Kind::Zip, &limits, Instant::now() + limits.time);
            // The archive already paid for the whole message. Only its last
            // eleven native bytes still fit in the original expansion budget.
            dispatch.expanded.set(EXPANDED - 11);
            let d = super::super::read(&bytes, Kind::Mail, &limits, &dispatch, 2, true)
                .map_err(|e| e.reason)?;
            assert_eq!(d.text, "Ornithology", "{:?}", d.warnings);
            assert_eq!(d.to_recognize.len(), expected);
            assert_eq!(d.outcome, "full");
            assert_eq!(dispatch.expanded.get(), EXPANDED);
        }
        Ok(())
    }
}
