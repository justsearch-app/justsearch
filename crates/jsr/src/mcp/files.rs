//! The codes of `gather` as the files they stand for.
use super::output;
use super::tools::{Failure, read_failure, search_failure};
use jsr_api::{Name, ReadRequest, SearchIndex, Window, gather};
use jsr_engine::{MailsAsked, plant};
use serde_json::Value;
use std::collections::BTreeSet;

/// So many files are looked into at once.
pub(super) const GLANCES: usize = 40;

pub(super) struct Placed {
    pub folder: Vec<u8>,
    pub path: Vec<u8>,
    /// The mail of a mailbox.
    pub mail: Option<u64>,
}

/// Each code's place, in the order given. The first one that is no file is said, with the same
/// words whether it is not there or was left out of Search.
pub(super) fn places(index: &SearchIndex, codes: &[String]) -> Result<Vec<Placed>, Failure> {
    let split = |code: &str| -> Option<(String, Option<u64>)> {
        match code.trim().split_once('#') {
            Some((file, mail)) => Some((file.to_owned(), Some(mail.parse().ok()?))),
            None => Some((code.trim().to_owned(), None)),
        }
    };
    let unknown = |code: &str| {
        let shown: String = code.chars().take(24).collect();
        Failure::Arguments(format!(
            "no file has the code {shown:?}. Codes come from gather"
        ))
    };
    let mut wanted = BTreeSet::new();
    let mut parts = Vec::new();
    for code in codes {
        let part = split(code).ok_or_else(|| unknown(code))?;
        wanted.insert(part.0.clone());
        parts.push(part);
    }
    let found = gather::find_code(index, &wanted).map_err(search_failure)?;
    parts
        .into_iter()
        .zip(codes)
        .map(
            |((file, mail), code)| match found.get(&file).map(Vec::as_slice) {
                Some([(folder, path)]) => Ok(Placed {
                    folder: folder.clone(),
                    path: path.clone(),
                    mail,
                }),
                Some([_, _, ..]) => Err(Failure::Arguments(format!(
                    "two files share the code {file:?}. Give folder and path for this one"
                ))),
                _ => Err(unknown(code)),
            },
        )
        .collect()
}

pub(super) fn codes(args: &Value) -> Result<Vec<String>, Failure> {
    let refused = || {
        Failure::Arguments(format!(
            "files takes 1 to {GLANCES} codes or whole paths, and nothing beside it"
        ))
    };
    let alone = args.as_object().is_some_and(|args| args.len() == 1);
    let codes: Option<Vec<String>> = args["files"].as_array().and_then(|codes| {
        let codes = codes.iter().map(|code| code.as_str().map(str::to_owned));
        codes.collect()
    });
    codes
        .filter(|codes| alone && (1..=GLANCES).contains(&codes.len()))
        .ok_or_else(refused)
}

/// The beginning of each of several files, enough to see whose it is and what it is about.
pub(super) fn glances(index: &SearchIndex, codes: &[String]) -> Result<String, Failure> {
    let codes = &gather::codes(index, codes).map_err(search_failure)?;
    let room = output::glance_room(codes.len());
    let mut rows = String::new();
    let mut before = Vec::new();
    for (place, code) in places(index, codes)?.into_iter().zip(codes) {
        let shown = String::from_utf8_lossy(&place.path).into_owned();
        let folder = Some(Name::Bytes(place.folder));
        let mut request = ReadRequest::new(folder, Name::Bytes(place.path));
        let mut mail = None;
        if let Some(number) = place.mail {
            let asked = MailsAsked::Number(number);
            let list = jsr_api::mails(index, &request, asked).map_err(read_failure)?;
            let entry = list.and_then(|list| list.mails.into_iter().next());
            let entry = entry.ok_or_else(|| {
                Failure::Arguments(format!("{code:?} is no mail. Codes come from gather"))
            })?;
            if !plant("glance-mail-from-the-top") {
                request.window = Some(Window::Lines(entry.lines.0, entry.lines.1));
            }
            mail = Some(entry);
        }
        let answer = jsr_api::read(index, &request).map_err(read_failure)?;
        let row = output::glance(code, &shown, mail.as_ref(), &answer, room, &mut before);
        rows.push_str(&row);
    }
    Ok(output::glanced(codes.len(), &rows))
}
