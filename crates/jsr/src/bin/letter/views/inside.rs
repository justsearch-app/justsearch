//! The pictures in a mail or an archive, seen under their names beside its saved words. The
//! contained helper takes them out of the file; nothing in it is run, followed or loaded.
use super::found::Found;
use super::turns::within;
use super::wire::told;
use super::{LOAD, PAGE_MS, Stop, TURN, Tries, Work, begin, load};
use crate::{identity::Item, support::program};
use jsr_scans::drawing::{ASK_DRAW, ASK_SIZES, Drawing, Viewed};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

/// In points of the screen: as wide as a text gets, twice for a fine one.
const WIDE: u32 = 1500;
const MOST: usize = 256;

/// What each is called, and which page of it. Then what its PDFs are called,
/// and the files that need a password.
#[derive(Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Listed {
    inside: Vec<(String, u32)>,
    #[serde(default)]
    pdfs: Vec<String>,
    #[serde(default)]
    locked: Vec<String>,
}
impl Listed {
    /// The helper read a foreign file: what it says is looked at before it is used.
    fn read(notes: &str) -> Option<Self> {
        let all: Self = serde_json::from_str(notes).ok()?;
        let plain = |name: &String| name.len() <= 2200 && !name.chars().any(char::is_control);
        let few = all.inside.len() <= MOST && all.pdfs.len().max(all.locked.len()) <= MOST;
        let pages = all
            .inside
            .iter()
            .all(|(name, page)| *page > 0 && plain(name));
        (few && pages && all.pdfs.iter().chain(&all.locked).all(plain)).then_some(all)
    }
}

impl Work {
    /// First what there is, then each as the window comes near it. Between two requests no
    /// helper is kept. What can't be had leaves its name in the text.
    pub(super) fn pictured(
        &self,
        item: &Arc<Item>,
        verified: &Arc<Found>,
    ) -> std::result::Result<(), Stop> {
        let mail = verified.mail_number();
        let ready = |ms| {
            let (found, exe) = (verified.clone(), program(verified.mine.programs())?);
            let loaded = within(LOAD, move || load(&found, &exe));
            let mut draw = loaded?.ok()?.with_whole_view();
            draw.allow(ms);
            // A mailbox grows by every mail: its pictures then wait for the next check.
            begin(&mut draw).ok()?;
            let list = Listed::read(&told(&mut draw, ASK_SIZES, mail)?)?;
            Some((draw, list))
        };
        let turn = || self.short.wait(TURN, || self.desk.lock().closed);
        let first = turn().and_then(|_turn| ready(PAGE_MS));
        let Some((draw, list)) = first else {
            return Ok(());
        };
        drop::<Drawing>(draw);
        self.confirm(item, verified)?;
        if list != Listed::default() {
            let told = json!({"list":list.inside,"pdfs":list.pdfs,"locked":list.locked});
            self.tell("inside", told);
        }
        if list.inside.is_empty() {
            return Ok(());
        }
        let (mut tries, mut times, mut ms) = (Tries::default(), 0, PAGE_MS);
        while self.desk.wanted() {
            let Some(_turn) = turn() else { continue };
            let Some((mut draw, again)) = ready(ms).filter(|_| tries.over().is_none()) else {
                break;
            };
            if again != list {
                break;
            }
            while let Some(want) = self.wished() {
                let answer = draw.view(ASK_DRAW, want.page, WIDE);
                let mut more = None;
                match answer {
                    Ok(Viewed::Timeout) => {
                        more = tries.late(&mut times, self.desk.waits(Some(want.page)));
                    }
                    Err(_) | Ok(Viewed::Died) => tries.died(),
                    _ => {}
                }
                ms = more.unwrap_or(PAGE_MS);
                if more.is_some() {
                    self.desk.lock().pages.insert(0, want);
                    break;
                }
                times = 0;
                let lost = matches!(answer, Err(_) | Ok(Viewed::Died | Viewed::Timeout));
                let picture = match answer {
                    Ok(Viewed::Answer {
                        width, height, rgb, ..
                    }) => crate::preview::encode(&rgb, width as usize, height as usize, true)
                        .ok()
                        .map(|png| json!({"png":png,"width":width,"height":height})),
                    _ => None,
                };
                self.confirm(item, verified)?;
                self.tell("picture", json!({"page":want.page,"image":picture}));
                if lost {
                    break;
                }
            }
        }
        self.tell("picture", json!({"page":0,"image":null}));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Listed;

    #[test]
    fn the_list_of_a_foreign_file_is_bounded_and_plain() {
        let read = |notes: &str| Listed::read(notes).map(|l| l.inside);
        let two = r#"{"inside":[["boat.jpg",1],["scan.pdf",3]]}"#;
        assert_eq!(read(two).map(|l| l.len()), Some(2));
        assert!(read(r#"{"inside":[["boat.jpg",0]]}"#).is_none());
        assert!(read(r#"{"inside":[["a\u0007",1]]}"#).is_none());
        assert!(read(r#"{"inside":[],"more":1}"#).is_none());
        let many = vec![("a", 1); 257];
        assert!(read(&serde_json::json!({ "inside": many }).to_string()).is_none());
        let long = serde_json::json!({"inside":[("a".repeat(2201), 1)]}).to_string();
        assert!(read(&long).is_none());
        let pdfs = |names: &[&str]| {
            let notes = serde_json::json!({ "inside": [], "pdfs": names }).to_string();
            Listed::read(&notes).map(|l| l.pdfs.len())
        };
        assert_eq!(pdfs(&["a.pdf", "a.pdf"]), Some(2));
        assert_eq!(pdfs(&["a\u{7}.pdf"]), None);
        assert_eq!(pdfs(&["a"; 257]), None);
        let locked = |name: &str| {
            let notes = serde_json::json!({ "inside": [], "locked": [name] }).to_string();
            Listed::read(&notes).map(|l| l.locked)
        };
        assert_eq!(locked("a.csv"), Some(vec!["a.csv".into()]));
        assert_eq!(locked("a\u{7}.csv"), None);
    }
}
