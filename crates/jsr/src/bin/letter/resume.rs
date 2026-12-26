//! A bookmark for one running window only. No history file, document contents,
//! paths, tickets of a search, projected actions or settings drafts are retained.
use crate::search::Route;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Bookmark {
    question: String,
    route: Route,
    #[serde(default)]
    clues: crate::clues::Clues,
    scope: String,
    choice: Option<Choice>,
    /// The file that stands large, by its handle in the Space, and how far it was read.
    #[serde(default)]
    open: Option<Open>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Open {
    handle: String,
    view: Option<jsr_settings::spaces::View>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    identity: String,
    version: Option<String>,
    at: String,
    position: u32,
}
#[derive(Default)]
pub struct Session {
    after: u32,
    lost: bool,
    /// Settings stood open, or something changed there was not handed over yet.
    settings: bool,
    saved: Option<Bookmark>,
    /// The page had to be ended and no file can be named for it: small pictures, which come
    /// without being asked for, stay away until the next start.
    bare: bool,
    /// Said once: the file that was or may have been too heavy, and whether that is certain.
    heavy: Option<(String, bool)>,
    /// The page was asked to come again, in another language: nothing went wrong.
    anew: bool,
    /// What was opened again after the last loss.
    again: Option<String>,
}
impl Session {
    pub fn observe(&mut self, serial: u32) {
        self.after = self.after.max(serial);
    }
    pub fn remember(&mut self, view: Option<Bookmark>) {
        if self.lost {
            return;
        }
        self.saved = view.filter(|b| {
            b.clues.valid()
                && b.question.len() <= 32 * 1024
                && b.scope.len() <= 128
                && b.open.as_ref().is_none_or(|o| {
                    crate::shelf::is_handle(&o.handle) && o.view.is_none_or(|v| v.valid())
                })
                && b.choice.as_ref().is_none_or(|c| {
                    c.identity.len() == 64
                        && c.identity.bytes().all(|v| v.is_ascii_hexdigit())
                        && c.version.as_ref().is_none_or(|v| v.len() <= 128)
                        && c.at.len() <= 128
                })
        });
    }
    pub fn settings(&mut self, open: bool) {
        if !self.lost && !jsr_engine::plant("desktop-restart-forgets-settings") {
            self.settings = open;
        }
    }
    pub fn lost(&mut self, lost: crate::heavy::Lost) {
        self.lost = true;
        self.anew = false;
        self.bare =
            lost.unknown || self.bare && !jsr_engine::plant("desktop-small-pictures-come-back");
        self.heavy = lost.name.map(|name| (name, lost.certain));
        let open = self.saved.as_mut().and_then(|b| b.open.take());
        // The same file twice, and nobody knows why: it stays closed.
        let open = open.filter(|o| self.heavy.is_some() || self.again.as_ref() != Some(&o.handle));
        self.again = open.as_ref().map(|o| o.handle.clone());
        if let Some(saved) = &mut self.saved
            && !jsr_engine::plant("desktop-open-file-stays-closed")
        {
            saved.open = open;
        }
    }
    /// The person chose another language. All comes back as it stood, the settings too if they were
    /// open, and no file is blamed. Nothing is held in them now (look/choices.js, speakAnew).
    pub fn anew(&mut self) {
        (self.lost, self.anew) = (true, true);
        self.heavy = None;
    }
    pub fn ready(&mut self) -> Value {
        let resumed = std::mem::take(&mut self.lost);
        let settings = std::mem::take(&mut self.settings) && resumed;
        let heavy = self.heavy.take().filter(|_| resumed);
        let heavy = heavy.map(|(name, certain)| json!({"name":name,"certain":certain}));
        json!({"kind":"session","after":self.after,"resumed":resumed,"anew":std::mem::take(&mut self.anew),"settings":settings,"covers":!self.bare,"heavy":heavy,
            "view": if resumed { self.saved.as_ref() } else {None} })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heavy::Lost;
    fn named(known: bool) -> Lost {
        Lost {
            name: known.then(|| "deck".into()),
            certain: known,
            unknown: !known,
        }
    }
    #[test]
    fn the_open_file_comes_back_once_and_the_heavy_one_is_named() {
        let mut s = Session::default();
        let open = |s: &mut Session, handle: &str| {
            let view = json!({"v":1,"form":"pages","page":4,"top":0.5,"zoom":0});
            let all = json!({"question":"fern","scope":"aa","route":"files","choice":null,"open":{"handle":handle,"view":view}});
            s.remember(serde_json::from_value(all).ok());
        };
        open(&mut s, "s:7");
        s.lost(named(true));
        let v = s.ready();
        assert_eq!(v["heavy"], json!({"name":"deck","certain":true}));
        assert_eq!(v["view"]["open"]["view"]["page"], 4);
        assert!(s.ready()["heavy"].is_null(), "said once");
        // The page ends again and nobody knows why: the same file is not tried for ever.
        open(&mut s, "s:7");
        s.lost(named(false));
        assert!(s.ready()["view"]["open"].is_null());
        open(&mut s, "s:7");
        s.lost(named(false));
        assert_eq!(s.ready()["view"]["open"]["handle"], "s:7");
        open(&mut s, "t:7");
        s.lost(named(true));
        assert!(s.ready()["view"].is_null(), "no ticket of a search");
    }
    #[test]
    fn another_language_brings_everything_back_and_blames_nothing() {
        let mut s = Session::default();
        let view = json!({"question":"fern","scope":"aa","route":"files","choice":null,"open":{"handle":"s:7","view":null}});
        s.remember(serde_json::from_value(view).ok());
        s.settings(true);
        s.anew();
        s.remember(None);
        let v = s.ready();
        assert_eq!(v["view"]["question"], "fern");
        assert_eq!(v["view"]["open"]["handle"], "s:7");
        assert_eq!(
            (&v["resumed"], &v["anew"], &v["settings"], &v["covers"]),
            (&json!(true), &json!(true), &json!(true), &json!(true))
        );
        assert!(v["heavy"].is_null());
        assert_eq!(s.ready()["anew"], false, "said once");
        // Chosen, and the settings closed before it was saved: they stay closed.
        s.settings(true);
        s.settings(false);
        s.anew();
        let v = s.ready();
        assert_eq!((&v["anew"], &v["settings"]), (&json!(true), &json!(false)));
        // A page that then stops is told as any other.
        s.anew();
        s.lost(named(true));
        assert_eq!(s.ready()["anew"], false);
    }
    #[test]
    fn first_start_has_no_history_and_recovery_never_reuses_request_ids() {
        let mut s = Session::default();
        assert_eq!(s.ready()["resumed"], false);
        s.observe(50);
        s.observe(12);
        s.remember(
            serde_json::from_value(
                json!({"question":"fern","scope":"aa","route":"files","choice":null}),
            )
            .ok(),
        );
        s.lost(named(true));
        s.remember(None);
        let v = s.ready();
        assert_eq!(v["after"], 50);
        assert_eq!(v["view"]["question"], "fern");
        assert!(s.ready()["view"].is_null());
    }
    #[test]
    fn small_pictures_stay_away_when_nobody_knows_what_stopped_the_window() {
        let mut s = Session::default();
        s.lost(named(true));
        assert_eq!(s.ready()["covers"], true);
        s.lost(named(false));
        assert_eq!(s.ready()["covers"], false);
        s.lost(named(true));
        assert_eq!(s.ready()["covers"], false, "until the next start");
    }
    #[test]
    fn a_restart_knows_whether_settings_stood_open() {
        let mut s = Session::default();
        s.settings(true);
        s.lost(named(true));
        s.settings(false);
        assert_eq!(s.ready()["settings"], true);
        assert_eq!(s.ready()["settings"], false);
        s.settings(true);
        s.settings(false);
        s.lost(named(true));
        assert_eq!(s.ready()["settings"], false);
    }
}
