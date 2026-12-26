//! What a helper may say about a slide. It has taken a stranger's file apart: only numbers within
//! their limits, colours, words and the names of fonts pass, each at its place.
use crate::shapes_wire::{Fill, Item, N, Words, sound};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Letters and shapes of one slide; the reader itself stops earlier.
const LETTERS: usize = 400_000;
const THINGS: usize = 5000;
/// Letters shown of a slide that can't be.
const HEARD: usize = 60_000;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Slide {
    size: (N, N),
    ground: Option<Fill>,
    items: Vec<Item>,
    hidden: bool,
    /// More stands on it than one slide may hold here.
    cut: bool,
    notes: Vec<Words>,
    /// What shapes say that are switched off.
    #[serde(default)]
    unseen: Vec<Words>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    pub high: usize,
    pub clear: bool,
    pub size: (u32, u32),
}

/// The words of a slide whose description is refused: they are shown instead of it. Only what
/// stands where words do, as lines without any other sign.
pub fn heard(said: &str) -> Vec<String> {
    fn go(v: &serde_json::Value, words: bool, left: &mut usize, out: &mut Vec<String>) {
        use serde_json::Value::{Array, Object, String as Text};
        match v {
            Text(t) if words && *left > 0 => {
                let line: String = t
                    .chars()
                    .take(*left)
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect();
                *left = left.saturating_sub(line.len() + 1);
                if !line.trim().is_empty() {
                    out.push(line);
                }
            }
            Array(all) => all.iter().for_each(|v| go(v, words, left, out)),
            Object(all) => {
                if let Some(Array(runs)) = all.get("runs") {
                    let line: String = runs.iter().filter_map(|r| r["t"].as_str()).collect();
                    go(&Text(line), true, left, out);
                }
                for (name, v) in all.iter().filter(|(n, _)| *n != "runs") {
                    let named = ["t", "words", "notes", "unseen"].contains(&name.as_str());
                    go(v, named, left, out);
                }
            }
            _ => {}
        }
    }
    let (mut left, mut out) = (HEARD, Vec::new());
    if let Ok(v) = serde_json::from_str(said)
        && !jsr_engine::plant("desktop-slide-words-lost")
    {
        go(&v, false, &mut left, &mut out);
    }
    out
}
impl Slide {
    pub fn read(said: &str) -> Option<Self> {
        Self::sized(said, 72.0, 5000.0)
    }
    /// What lies on a worksheet comes in the same form: as small as a sign or as long as the sheet.
    pub fn on_sheet(said: &str) -> Option<Self> {
        Self::sized(said, 1.0, 100_000.0)
    }
    fn sized(said: &str, least: f64, most: f64) -> Option<Self> {
        let slide: Self = serde_json::from_str(said).ok()?;
        if jsr_engine::plant("desktop-slide-unchecked") {
            return Some(slide);
        }
        slide.sound(least, most).then_some(slide)
    }

    fn sound(&self, least: f64, most: f64) -> bool {
        let beside = self.notes.iter().chain(&self.unseen);
        let mut letters = beside.map(|n| n.0.len() + 1).sum::<usize>();
        let size = |n: N| (least..=most).contains(&n.0);
        size(self.size.0)
            && size(self.size.1)
            && self.items.len() <= THINGS
            && sound(&self.items, &mut letters)
            && letters <= LETTERS
    }

    /// The pictures it shows, each once, and how wide the widest place for it is in points.
    pub fn pictures(&self) -> Vec<(u32, f64)> {
        let mut seen = BTreeSet::new();
        let mut all: Vec<(u32, f64)> = Vec::new();
        let mut add = |picture: u32, wide: f64| {
            if seen.insert(picture) {
                all.push((picture, wide));
            } else if let Some(had) = all.iter_mut().find(|h| h.0 == picture) {
                had.1 = had.1.max(wide);
            }
        };
        if let Some(ground) = &self.ground {
            ground.picture(self.size.0.0, &mut add);
        }
        self.items.iter().for_each(|i| i.fills(&mut add));
        self.items.iter().for_each(|i| i.drawn(&mut add));
        all
    }
    pub fn wide(&self) -> f64 {
        self.size.0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn item() -> Value {
        json!({"at":[0,0,10,10],"turn":0,"flip":[false,false],"paths":[{"d":[0,1,1,1,2,2,3],"fill":true,"light":0,"line":true}],"fill":{"color":[1,2,3,1000]},"line":null,"text":null})
    }
    fn slide(item: &Value) -> Value {
        json!({"size":[720,540],"ground":null,"items":[item],"hidden":false,"cut":false,"notes":[]})
    }

    #[test]
    fn only_numbers_colours_and_words_of_a_slide_pass() {
        assert!(Slide::read(&slide(&item()).to_string()).is_some());
        let refused = |change: &dyn Fn(&mut Value)| {
            let mut it = item();
            change(&mut it);
            Slide::read(&slide(&it).to_string()).is_none()
        };
        assert!(refused(
            &|i| i["fill"] = json!({"color":"url(http://a.example)"})
        ));
        assert!(refused(
            &|i| i["fill"] = json!({"color":[1, 2, 3, 1000], "href": "x"})
        ));
        assert!(refused(&|i| i["html"] = json!("<b>")));
        assert!(!refused(
            &|i| i["missing"] = json!({"kind":"chart","words":["<b>"]})
        ));
        assert!(refused(&|i| i["missing"] = json!({"kind":"<b>","words":[]})));
        assert!(refused(&|i| i["paths"][0]["d"] = json!([0, 1])));
        assert!(refused(&|i| i["paths"][0]["d"] = json!([7, 1, 1])));
        assert!(refused(&|i| i["at"] = json!([0, 0, -1, 1])));
        assert!(refused(&|i| i["at"] = json!([0, 0, 1e9, 1])));
        assert!(Slide::read("{}").is_none());
    }

    #[test]
    fn a_drawing_is_lines_words_and_pictures_and_no_cut_lies_in_itself() {
        let label = json!({"t":"a","x":1,"y":1,"size":9,"long":0,"anchor":0,"turn":0,"color":[0,0,0,1000],"font":"Arial","bold":false,"italic":false,"under":false,"struck":false,"clip":null});
        let area = json!({"d":[0,1,1,1,2,2],"fill":null,"even":true,"line":{"color":[0,0,0,1000],"width":1,"dash":0},"clip":0});
        let image = json!({"picture":7,"at":[0,0,50,50],"over":[false,false],"cut":[0,0,1,1],"mix":0,"clip":1});
        let drawing = json!({"view":[0,0,100,100],"parts":[label,area,image],"clips":[{"d":[0,1,1],"within":null},{"d":[0,1,1],"within":0}]});
        let read = |change: &dyn Fn(&mut Value)| {
            let mut it = item();
            it["drawing"] = drawing.clone();
            change(&mut it["drawing"]);
            Slide::read(&slide(&it).to_string())
        };
        assert_eq!(read(&|_| ()).map(|s| s.pictures()), Some(vec![(7, 5.0)]));
        assert!(read(&|d| d["clips"][0]["within"] = json!(0)).is_none());
        assert!(read(&|d| d["clips"][0]["within"] = json!(1)).is_none());
        assert!(read(&|d| d["parts"][1]["clip"] = json!(2)).is_none());
        assert!(read(&|d| d["parts"][1]["d"] = json!([0, 1])).is_none());
        assert!(read(&|d| d["parts"][0]["font"] = json!("a;b")).is_none());
        assert!(read(&|d| d["parts"][2]["href"] = json!("x")).is_none());
        assert!(read(&|d| d["view"][2] = json!(0)).is_none());
    }

    #[test]
    fn a_picture_shown_twice_is_asked_for_once_at_its_largest() {
        let mut it = item();
        it["fill"] = json!({"picture":4,"cut":[0.25,0,0.25,0],"clear":1000,"tile":false});
        let mut two = slide(&it);
        it["at"][2] = json!(40);
        two["items"]
            .as_array_mut()
            .into_iter()
            .for_each(|i| i.push(it.clone()));
        let read = Slide::read(&two.to_string());
        assert_eq!(read.map(|s| s.pictures()), Some(vec![(4, 80.0)]));
    }

    #[test]
    fn of_a_refused_slide_its_words_are_left() {
        let mut it = item();
        it["at"] = json!([0, 0, 1e9, 1]);
        it["text"] = json!({"paragraphs":[{"runs":[{"t":"Ti","font":"Arial"},{"t":"de\u{7}s"}]}]});
        it["missing"] = json!({"kind":"chart","words":["<b>", 5, " "]});
        let mut said = slide(&it);
        said["notes"] = json!(["Slowly"]);
        assert!(Slide::read(&said.to_string()).is_none());
        let mut words = heard(&said.to_string());
        words.sort();
        assert_eq!(words, ["<b>", "Slowly", "Tide s"]);
        said["notes"] = json!(vec!["Slowly"; 50_000]);
        let long = heard(&said.to_string())
            .iter()
            .map(String::len)
            .sum::<usize>();
        assert!(long <= HEARD, "{long}");
        assert!(heard("no slide").is_empty());
    }
}
