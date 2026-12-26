//! Which lines the readers of further scripts get to see, and which of their readings count.
//!
//! The first reader knows no Cyrillic and no Korean: it answers such a line unsurely, with a few
//! lookalikes, or surely with little but blanks and full stops. The Cyrillic reader knows plain
//! Latin letters too but turns some short Latin words into lookalikes ("Mexico" to "Мехісо"), so
//! a short reading counts only on a page that has its script beyond doubt.
use crate::{Dictionary, Line, Network, pixels::Image, read_lines};

/// A script that the first reader does not know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    Cyrillic,
    Korean,
}

/// The reader of one further script and its labels.
pub struct Second<'a> {
    pub script: Script,
    pub reader: &'a mut dyn Network,
    pub dictionary: &'a Dictionary,
}

/// Below this the first reader is not sure of a line.
const SURE: f32 = 0.95;
/// A line's text and how surely it was read.
pub(crate) type Reading = (String, f32);

fn plant(name: &str) -> bool {
    cfg!(feature = "planted") && std::env::var("JSR_PLANT").ok().as_deref() == Some(name)
}

impl Script {
    /// Letters of this script, and all letters.
    fn letters(self, text: &str) -> (usize, usize) {
        text.chars()
            .filter(|c| c.is_alphabetic())
            .fold((0, 0), |(own, all), c| {
                let is = match self {
                    Self::Cyrillic => {
                        matches!(c, '\u{400}'..='\u{52f}' | '\u{2de0}'..='\u{2dff}' | '\u{a640}'..='\u{a69f}')
                    }
                    Self::Korean => matches!(c, '\u{ac00}'..='\u{d7a3}'),
                };
                (own + usize::from(is), all + 1)
            })
    }
    /// Has a letter no Latin one, digit or worn capital looks like. "MAX TEMP" on a scan is read
    /// as Cyrillic just as surely as "МОСКВА", so letters of shared shapes prove nothing, however
    /// many.
    fn distinct(self, text: &str) -> bool {
        let own = "БДЖЙЛФЦЧШЩЪЫЭЮЯЂЉЊЋЏЄЇҐЃЌбжйлфцчшщъыэюяђљњћџєїґѓќ";
        match self {
            Self::Cyrillic => {
                text.chars().any(|c| own.contains(c)) || plant("cyrillic-shared-shapes-prove")
            }
            Self::Korean => self.letters(text).0 > 0,
        }
    }
    /// Whether an answer of at least this many letters shows by itself that the page has the
    /// script. `first` is what the first reader made of the line: it knows Chinese and Japanese,
    /// which the Korean reader turns into syllables, some of them surely.
    fn proves(self, first: &str, (text, confidence): &Reading, letters: usize) -> bool {
        let known = |c: char| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}');
        self.letters(text).0 >= letters
            && self.distinct(text)
            && match self {
                Self::Cyrillic => *confidence >= 0.9,
                Self::Korean => {
                    plant("korean-from-chinese") && *confidence >= 0.9
                        || *confidence >= SURE && !first.contains(known)
                }
            }
    }
    /// Letters of a line that prove the script for a page, and of a word that counts by itself, as
    /// on a label or a sign. A Korean letter is a syllable.
    fn enough(self) -> (usize, usize) {
        match self {
            Self::Cyrillic => (8, 4),
            Self::Korean => (4, 2),
        }
    }
}
fn seen(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphanumeric()).count()
}
/// Letters only of shapes that Cyrillic has as well, as in "MOCKBA".
fn lookalike(text: &str) -> bool {
    let mut n = 0;
    text.chars().filter(|c| c.is_alphabetic()).all(|c| {
        n += 1;
        "ABCEHKMOPTXYaceopxy".contains(c)
    }) && n > 1
}

/// Whether the first reader's answer leaves room for another script. `ratio` is the line's width by its
/// height: print has about two letters to each height.
pub(crate) fn doubtful(text: &str, confidence: f32, ratio: f32) -> bool {
    confidence < SURE
        || (seen(text) as f32) < 0.8 * ratio && !plant("cyrillic-blanks-are-sure")
        || lookalike(text)
}

/// Lines without a word of its script after which a reader is not asked again on a page. Reading
/// has a limit of time: a worn Chinese page with 600 doubtful lines took three times as long.
const PATIENCE: usize = 60;
/// Of those, the longest come first. The others are taken from all over the page, so that a few
/// lines in another script under a long text are met too.
const LONGEST: usize = 24;

/// The doubtful lines, each with its width by its height, in the order they are shown to the
/// further readers: long ones say most about a page's script.
pub(crate) fn in_turn(mut open: Vec<(usize, f32)>) -> Vec<usize> {
    let long = |all: &mut Vec<(usize, f32)>| all.sort_by(|a, b| b.1.total_cmp(&a.1));
    long(&mut open);
    let mut rest = open.split_off(open.len().min(LONGEST));
    if !plant("further-readers-see-long-lines-only") {
        rest.sort_by_key(|line| line.0);
    }
    let step = if plant("further-readers-see-long-lines-only") {
        1
    } else {
        rest.len().div_ceil(PATIENCE - LONGEST).max(1)
    };
    let (mut some, mut last) = (Vec::new(), Vec::new());
    for (n, line) in rest.into_iter().enumerate() {
        if n % step == 0 { &mut some } else { &mut last }.push(line);
    }
    long(&mut some);
    long(&mut last);
    let all = open.into_iter().chain(some).chain(last);
    all.map(|line| line.0).collect()
}

/// What the further readers answered on one page, by line.
pub(crate) struct Asking {
    /// The readers still asked. The script last read surely goes first, so that a page mostly asks
    /// one of them.
    turn: Vec<usize>,
    /// Lines each reader has seen since the last word of its script; not counted any more once a
    /// whole line proved it to be there.
    seen: Vec<Option<usize>>,
    pub answers: Vec<Vec<(usize, Reading)>>,
}
impl Asking {
    pub fn new(readers: usize) -> Self {
        Self {
            turn: (0..readers).collect(),
            seen: vec![Some(0); readers],
            answers: vec![Vec::new(); readers],
        }
    }
    /// Whether no reader is asked any more.
    pub fn over(&self) -> bool {
        self.turn.is_empty()
    }
    /// Shows lines, each with its number and the first reader's text, to each reader in turn, less
    /// those an earlier one settled.
    pub fn ask(
        &mut self,
        seconds: &mut [Second<'_>],
        lines: Vec<(usize, &str, Image)>,
    ) -> Result<(), String> {
        let (mut which, mut crops): (Vec<_>, Vec<_>) = (lines.into_iter())
            .map(|(line, first, image)| ((line, first), image))
            .unzip();
        for n in self.turn.clone() {
            let second = &mut seconds[n];
            let script = second.script;
            let read = read(crops.clone(), second)?;
            let (proof, word) = script.enough();
            let shows = |letters| {
                (which.iter().zip(&read)).any(|((_, first), a)| script.proves(first, a, letters))
            };
            self.seen[n] = match self.seen[n] {
                Some(_) if shows(proof) => None,
                // One short word can be a misreading: the count only begins again.
                Some(_) if shows(word) => Some(0),
                seen => seen.map(|lines| lines + read.len()),
            };
            let open: Vec<bool> = (read.iter().zip(&crops))
                .map(|(answer, crop)| {
                    let ratio = crop.width as f32 / crop.height.max(1) as f32;
                    !settled(script, answer, ratio)
                })
                .collect();
            if open.contains(&false) {
                self.turn.retain(|&other| other != n);
                self.turn.insert(0, n);
            }
            self.answers[n].extend(which.iter().map(|(line, _)| *line).zip(read));
            keep(&mut crops, &open);
            keep(&mut which, &open);
        }
        let seen = &self.seen;
        self.turn.retain(|&n| {
            seen[n].is_none_or(|lines| lines < PATIENCE) || plant("further-readers-never-give-up")
        });
        Ok(())
    }
}
fn keep<T>(all: &mut Vec<T>, kept: &[bool]) {
    let mut kept = kept.iter();
    all.retain(|_| kept.next().copied().unwrap_or(false));
}

/// The second reader's better answer for each line, tried as it stands on the page and turned
/// round: the orientation network takes many upright Cyrillic lines for upside-down ones.
fn read(mut crops: Vec<Image>, second: &mut Second<'_>) -> Result<Vec<Reading>, String> {
    let mut best = vec![(String::new(), 0f32); crops.len()];
    let mut open: Vec<usize> = (0..crops.len()).collect();
    for turned in [false, true] {
        if turned {
            if plant("cyrillic-one-way-up") {
                break;
            }
            for image in &mut crops {
                image.pixels.reverse();
            }
        }
        if crops.is_empty() {
            break;
        }
        let read = read_lines(&crops, second.reader, second.dictionary, true)?;
        for (answer, &n) in read.into_iter().zip(&open) {
            if answer.1 > best[n].1 {
                best[n] = answer;
            }
        }
        let unsure: Vec<bool> = open.iter().map(|&n| best[n].1 < SURE).collect();
        keep(&mut crops, &unsure);
        keep(&mut open, &unsure);
    }
    Ok(best)
}

/// Whether an answer leaves nothing for a reader of another script.
fn settled(script: Script, answer: &Reading, ratio: f32) -> bool {
    let whole = script == Script::Cyrillic
        || only_korean(&answer.0).is_some_and(|n| 2. * n as f32 >= 0.8 * ratio)
        || plant("korean-over-cyrillic");
    answer.1 >= SURE && script.distinct(&answer.0) && whole
}
/// The number of letters if all are Korean: a line in two languages has Latin lookalikes where the
/// Korean reader met Cyrillic, or nothing.
fn only_korean(text: &str) -> Option<usize> {
    let (own, all) = Script::Korean.letters(text);
    (own == all && own > 0).then_some(own)
}

/// Puts the readings in this script that count in the place of what stood there.
pub(crate) fn choose(lines: &mut [Option<Line>], script: Script, answers: Vec<(usize, Reading)>) {
    let (proof, word) = script.enough();
    // A quarter is enough for a line in two languages: these readers know plain Latin letters.
    let better = |line: &Line, answer: &Reading| {
        let (own, all) = script.letters(&answer.0);
        own * 4 > all
            && (answer.1 > line.confidence
                || own * 2 > all
                    && seen(&answer.0) >= 2 * seen(&line.text).max(1)
                    && answer.1 >= 0.6)
    };
    // Neither reader knows the other's script, so a line in both keeps its Cyrillic.
    let keeps = |line: &Line, answer: &Reading| {
        script == Script::Korean
            && Script::Cyrillic.letters(&line.text).0 > 0
            && only_korean(&answer.0).is_none_or(|n| 2 * n <= seen(&line.text))
            && !plant("korean-over-cyrillic")
    };
    let of = |n: &usize| lines.get(*n).and_then(Option::as_ref);
    let proved = answers
        .iter()
        .any(|(n, a)| of(n).is_some_and(|l| script.proves(&l.text, a, proof) && better(l, a)));
    for (n, answer) in answers {
        let Some(Some(line)) = lines.get_mut(n) else {
            continue;
        };
        if keeps(line, &answer) {
            continue;
        }
        let counts = better(line, &answer)
            && (proved
                || script.proves(&line.text, &answer, word)
                || plant("cyrillic-counts-everywhere"))
            || script == Script::Cyrillic
                && proved
                && lookalike(&line.text)
                && script.letters(&answer.0) == (seen(&line.text), seen(&line.text))
                && answer.1 >= 0.9;
        if counts {
            (line.text, line.confidence) = answer;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Array;

    fn line(text: &str, confidence: f32) -> Option<Line> {
        Some(Line {
            text: text.into(),
            corners: [[0.; 2]; 4],
            confidence,
        })
    }
    /// The page's texts after the Cyrillic reader answered each of its lines.
    fn page(lines: &[(&str, f32, &str, f32)]) -> Vec<String> {
        page_in(Script::Cyrillic, lines)
    }
    fn page_in(script: Script, lines: &[(&str, f32, &str, f32)]) -> Vec<String> {
        let mut first: Vec<_> = lines.iter().map(|l| line(l.0, l.1)).collect();
        let answers = lines.iter().map(|l| (l.2.to_string(), l.3)).enumerate();
        choose(&mut first, script, answers.collect());
        first.into_iter().flatten().map(|l| l.text).collect()
    }

    // Texts and figures as both readers gave them for real pages (25 December 2026).
    #[test]
    fn a_line_of_blanks_and_full_stops_is_doubtful_however_sure_it_is() {
        assert!(doubtful(" (. 45). 1899. 680 .", 0.995, 22.));
        assert!(doubtful("Co     e   b", 0.73, 20.));
        assert!(doubtful("MOCKBA", 0.99, 5.));
        assert!(!doubtful("Statutom. Gradska skupština ima 48", 0.991, 16.));
        assert!(!doubtful("合计金额：1250.00元", 0.99, 10.));
    }
    #[test]
    fn cyrillic_lines_replace_what_the_first_reader_made_of_them() {
        let read = page(&[
            (
                "Seller: Harbour Trading",
                1.,
                "Seller: Harbour Trading",
                0.98,
            ),
            (
                " (. 45). 1899. 680 .",
                0.995,
                "Лисовского (кн. 45). 1899. 680 с.",
                0.99,
            ),
            ("MOCKBA", 0.99, "МОСКВА", 0.95),
            ("Peuc", 0.7, "Рейс", 0.85),
        ]);
        let wanted = [
            "Seller: Harbour Trading",
            "Лисовского (кн. 45). 1899. 680 с.",
            "МОСКВА",
            "Рейс",
        ];
        assert_eq!(read, wanted);
        assert_eq!(page(&[("MOROKO", 0.8, "МОЛОКО", 0.99)]), ["МОЛОКО"]);
    }
    #[test]
    fn latin_words_stay_latin_on_a_page_without_cyrillic() {
        let read = page(&[
            ("Mexico", 1., "Мехісо", 0.92),
            ("Bicep", 0.8, "Вісер", 0.88),
            ("\u{b0}C.", 0.81, "\u{b0}С.", 0.94),
            ("EIGHDDAYS", 0.74, "еіснт Das", 0.78),
            ("MAP", 1., "МАР", 0.99),
        ]);
        assert_eq!(read, ["Mexico", "Bicep", "\u{b0}C.", "EIGHDDAYS", "MAP"]);
    }
    // Worn scans of capitals: the check of 25 December 2026.
    #[test]
    fn capitals_that_both_scripts_have_prove_no_cyrillic() {
        let read = page(&[
            ("MAX TEMP", 0.9, "МАХ ТЕМР", 0.97),
            ("CAMP", 0.92, "САМР", 0.96),
            ("TOMATE XAPTA KOMETA", 0.9, "ТОМАТЕ ХАРТА КОМЕТА", 0.98),
        ]);
        assert_eq!(read, ["MAX TEMP", "CAMP", "TOMATE XAPTA KOMETA"]);
    }
    #[test]
    fn a_line_in_two_languages_is_read_in_both() {
        let read = page(&[
            ("Passport / acopt", 0.8, "Passport / Паспорт", 0.96),
            ("       ", 0.9, "Российская Федерация", 0.99),
        ]);
        assert_eq!(read, ["Passport / Паспорт", "Российская Федерация"]);
    }
    #[test]
    fn korean_lines_replace_what_the_first_reader_made_of_them() {
        let read = page_in(
            Script::Korean,
            &[
                ("Total 12,345", 1., "Total 12,345", 0.99),
                ("37H 12,345", 0.7, "공급가액 12,345원", 0.98),
                ("Name / 01", 0.8, "Name / 이름", 0.96),
                ("MAX", 0.9, "MAX", 0.99),
            ],
        );
        let wanted = ["Total 12,345", "공급가액 12,345원", "Name / 이름", "MAX"];
        assert_eq!(read, wanted);
        assert_eq!(
            page_in(Script::Korean, &[("A5", 0.6, "서울", 0.97)]),
            ["서울"]
        );
        assert_eq!(page_in(Script::Korean, &[("01", 0.9, "이", 0.95)]), ["01"]);
    }
    // Forms and menus in both languages: the check of 25 December 2026.
    #[test]
    fn a_line_in_cyrillic_and_korean_keeps_its_cyrillic() {
        let read = page_in(
            Script::Korean,
            &[
                ("서류 접수", 0.7, "서류 접수", 0.98),
                ("Договор аренды", 0.94, "AoroBop apeHAb 임대차 계약서", 0.96),
                ("Меню / ", 0.9, "식 / 어", 0.95),
                ("Оел", 0.6, "대한민국", 0.99),
            ],
        );
        let wanted = ["서류 접수", "Договор аренды", "Меню / ", "대한민국"];
        assert_eq!(read, wanted);
    }
    // Chinese and Japanese pages of MDPBench as the Korean reader answered them.
    #[test]
    fn chinese_and_japanese_prove_no_korean() {
        let read = page_in(
            Script::Korean,
            &[
                (
                    "[答案]:C [解析]: 解: 1 亿",
                    0.91,
                    "[쯤기]:C [와꾸]: 온꾸: 1 Z",
                    0.94,
                ),
                ("新增 34 个", 0.91, "추게 34 수", 0.98),
                ("れい", 0.85, "치니", 0.9),
                ("五", 0.38, "벼되", 0.97),
                ("π|3", 0.67, "3의", 0.98),
            ],
        );
        let wanted = [
            "[答案]:C [解析]: 解: 1 亿",
            "新增 34 个",
            "れい",
            "五",
            "π|3",
        ];
        assert_eq!(read, wanted);
    }
    #[test]
    fn a_sure_reading_in_a_script_leaves_nothing_for_another() {
        let settled = |script, text: &str, confidence, ratio| {
            settled(script, &(text.to_string(), confidence), ratio)
        };
        assert!(settled(Script::Cyrillic, "Рейс Берлин", 0.97, 6.));
        assert!(!settled(Script::Cyrillic, "Рейс Берлин", 0.9, 6.));
        assert!(!settled(Script::Cyrillic, "САМР 12", 0.99, 4.));
        assert!(settled(Script::Korean, "서울", 0.97, 2.5));
        assert!(!settled(Script::Korean, "Seoul", 0.99, 3.));
        assert!(!settled(Script::Korean, "NacnopT / 여권 번호", 0.97, 9.));
        assert!(!settled(Script::Korean, "    / 여권", 0.97, 9.));
    }

    /// Answers "Б" surely for a line that starts dark, and unsurely for any other.
    struct Upright;
    impl Network for Upright {
        fn run(&mut self, input: Array) -> Result<Array, String> {
            let (lines, width) = (input.shape()[0], input.shape()[3]);
            if width != 640 {
                return Err(format!("{width} pixels wide: no room behind the line"));
            }
            let each = input.values().len() / lines;
            let sure = input.values().chunks(each).flat_map(|line| {
                let sure = if line[0] < 0. { 1. } else { 0.5 };
                [0., sure, 0.]
            });
            Array::new(vec![lines, 1, 3], sure.collect())
        }
    }
    /// Answers its one letter surely for a line of its shade, and unsurely for any other.
    struct Shade(f32);
    impl Network for Shade {
        fn run(&mut self, input: Array) -> Result<Array, String> {
            let lines = input.shape()[0];
            let each = input.values().len() / lines;
            let sure = input.values().chunks(each).flat_map(|line| {
                let own = (line[0] - self.0).abs() < 0.1;
                [0., if own { 1. } else { 0.5 }, 0.]
            });
            Array::new(vec![lines, 1, 3], sure.collect())
        }
    }
    #[test]
    fn each_reader_answers_for_the_lines_left_to_it() -> Result<(), String> {
        let labels = |letter: &str| {
            Dictionary::from_inference_yml(&format!(
                "PostProcess:\n  character_dict:\n  - {letter}\n"
            ))
        };
        let (cyrillic, korean) = (labels("ББББ")?, labels("서서")?);
        let mut seconds = [
            Second {
                script: Script::Cyrillic,
                reader: &mut Shade(-1.),
                dictionary: &cyrillic,
            },
            Second {
                script: Script::Korean,
                reader: &mut Shade(1.),
                dictionary: &korean,
            },
        ];
        let image = |shade: u8| Image {
            width: 96,
            height: 48,
            pixels: vec![shade; 96 * 48],
        };
        let mut asking = Asking::new(2);
        let shades = [(7, 0), (3, 255), (5, 128), (9, 255)];
        let lines = shades.map(|(line, shade)| (line, "", image(shade)));
        asking.ask(&mut seconds, lines.into())?;
        let read = |n: usize| -> Vec<(usize, &str, f32)> {
            (asking.answers[n].iter())
                .map(|(line, (text, sure))| (*line, text.as_str(), *sure))
                .collect()
        };
        assert_eq!(
            read(0),
            [
                (7, "ББББ", 1.),
                (3, "ББББ", 0.5),
                (5, "ББББ", 0.5),
                (9, "ББББ", 0.5)
            ]
        );
        assert_eq!(
            read(1),
            [(3, "서서", 1.), (5, "서서", 0.5), (9, "서서", 1.)]
        );
        assert_eq!(asking.turn, [1, 0]);

        // A page of Korean and of lines in neither script: only the reader that found its own
        // stays, and on a page without either none does.
        let mut asking = Asking::new(2);
        let six = |shade| (0..6).map(|n| (n, "", image(shade))).collect::<Vec<_>>();
        asking.ask(&mut seconds, six(255))?;
        for _ in 1..PATIENCE / 6 {
            asking.ask(&mut seconds, six(128))?;
        }
        assert_eq!(asking.turn, [1]);
        // One short word is no proof for good.
        asking.ask(&mut seconds, six(128))?;
        assert!(asking.over());
        let mut asking = Asking::new(2);
        for _ in 0..PATIENCE / 6 {
            assert!(!asking.over());
            asking.ask(&mut seconds, six(128))?;
        }
        assert!(asking.over());
        Ok(())
    }
    #[test]
    fn a_few_lines_under_a_long_text_in_another_script_are_met() {
        // As long as a page has no more lines than that, every one is seen.
        let page: Vec<_> = (0..PATIENCE)
            .map(|n| (n, if n < 54 { 20. } else { 4. }))
            .collect();
        assert_eq!(in_turn(page.clone()), (0..PATIENCE).collect::<Vec<_>>());
        // A dense page of longer lines with twenty short ones at its foot, or its head.
        for foot in [580..600, 0..20] {
            let ratio = |n: usize| {
                if foot.contains(&n) {
                    4.
                } else {
                    20. + n as f32 / 100.
                }
            };
            let turn = in_turn((0..600).map(|n| (n, ratio(n))).collect());
            assert!(turn[..PATIENCE].iter().any(|n| foot.contains(n)));
            assert_eq!(
                turn[..2],
                [599, 598].map(|n| if foot.contains(&n) { n - 20 } else { n })
            );
            let mut all = turn;
            all.sort_unstable();
            assert_eq!(all, (0..600).collect::<Vec<_>>());
        }
        assert!(in_turn(Vec::new()).is_empty());
    }
    #[test]
    fn a_line_is_read_both_ways_up() -> Result<(), String> {
        let dictionary =
            Dictionary::from_inference_yml("PostProcess:\n  character_dict:\n  - Б\n")?;
        let image = |dark_first: bool| {
            let mut pixels = vec![255; 96 * 48];
            pixels[..48 * 48].fill(0);
            if !dark_first {
                pixels.reverse();
            }
            Image {
                width: 96,
                height: 48,
                pixels,
            }
        };
        let mut second = Second {
            script: Script::Cyrillic,
            reader: &mut Upright,
            dictionary: &dictionary,
        };
        let read = read(vec![image(true), image(false)], &mut second)?;
        assert_eq!(read, [("Б".into(), 1.), ("Б".into(), 1.)]);
        Ok(())
    }
}
