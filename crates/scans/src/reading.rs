//! How the lines recognized on a page follow each other: down one column and then the next, with
//! a word broken at the end of a line put together again. Whole numbers only, so that every
//! computer makes the same text of the same lines.
use crate::plant;

/// The corners of a line: left to right along its top, then back along its foot.
pub(crate) type Corners = [[u32; 2]; 4];
/// Left, top, right and bottom, along the direction the page's own lines run in.
type Place = [i64; 4];

/// A line of what was recognized, by its number there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Next {
    pub line: usize,
    /// It begins with the rest of the word the line before broke off.
    pub goes_on: bool,
}

/// The corners of each line, from the `lines` part of a recognition: eight numbers and how sure it is.
pub(crate) fn corners(rows: &[u8]) -> Option<Vec<Corners>> {
    let (rows, rest) = rows.as_chunks::<36>();
    let number = |c: [u8; 4]| u32::from_le_bytes(c);
    rest.is_empty().then(|| {
        rows.iter()
            .map(|row| {
                let (all, _) = row.as_chunks::<4>();
                [0, 2, 4, 6].map(|i| [number(all[i]), number(all[i + 1])])
            })
            .collect()
    })
}

/// The program's own reader gives lines row by row; Tesseract finds the columns itself.
pub(crate) fn columns_in(maker: &[u8]) -> bool {
    !std::str::from_utf8(maker).is_ok_and(jsr_record::cheap_maker)
}

/// As many lines at least make a column.
const FEW: usize = 4;
/// A page is parted into regions this often within each other at most.
const DEEP: usize = 8;
/// Nobody prints more lines on a page. Beyond, they stay as they were read.
const MOST: usize = 2000;
/// Beside each other these stand for words left out ("Reit- und Fahrverein").
const BETWEEN: [&str; 11] = [
    "und", "oder", "bzw", "sowie", "and", "or", "och", "og", "eller", "и", "или",
];

/// The lines in the order a person reads them. A reader that finds columns itself has its own.
pub(crate) fn follow(texts: &[&str], corners: &[Corners], columns: bool) -> Vec<Next> {
    let all: Vec<usize> = (0..texts.len()).collect();
    let (places, level) = upright(corners);
    let order = if columns && level && (2 * FEW..=MOST).contains(&all.len()) {
        Page::new(&places, texts).in_order(all, DEEP)
    } else {
        all
    };
    let mut before: Option<usize> = None;
    let mut out = Vec::with_capacity(order.len());
    for line in order {
        let goes_on = before.is_some_and(|b| {
            broken(texts[b], texts[line])
                && (beneath(&places[b], &places[line]) || plant("scan-joins-across-columns"))
        });
        out.push(Next { line, goes_on });
        before = Some(line);
    }
    out
}

/// What a page says, a line each, its broken words whole.
pub(crate) fn text(texts: &[&str], corners: &[Corners], columns: bool) -> String {
    let mut out = String::new();
    for next in follow(texts, corners, columns) {
        let mut line = texts[next.line];
        if next.goes_on && !plant("scan-words-stay-broken") {
            let kept = out.trim_end().len();
            out.truncate(kept);
            out.pop();
            line = line.trim_start();
            let (rest, more) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            out += rest;
            out.push('\n');
            line = more.trim_start();
            if line.is_empty() {
                continue;
            }
        }
        out += line;
        out.push('\n');
    }
    out
}

fn broken_off(line: &str) -> bool {
    let word = line.trim_end().strip_suffix(['-', '\u{2010}', '\u{AD}']);
    word.is_some_and(|w| w.ends_with(char::is_alphabetic))
}

/// Whether a word broken off at the end of one line can go on in the other.
fn broken(line: &str, next: &str) -> bool {
    let next = next.trim_start();
    let rest = next.split(|c: char| !c.is_alphabetic()).next();
    broken_off(line)
        && next.starts_with(char::is_lowercase)
        && (!rest.is_some_and(|w| BETWEEN.contains(&w)) || plant("scan-joins-conjunctions"))
}

/// Whether one line can follow the other: under it, or higher up at the head of the next column.
/// Beside it stands the line of another column.
fn beneath(line: &Place, next: &Place) -> bool {
    let down = middle(next) - middle(line);
    let high = (line[3] - line[1]).min(next[3] - next[1]);
    if down.abs() < high {
        return false;
    }
    let both = line[2].min(next[2]) - line[0].max(next[0]);
    if down > 0 {
        2 * both >= wide(line).min(wide(next))
    } else {
        both <= 0 && next[0] > line[0]
    }
}

fn wide(p: &Place) -> i64 {
    p[2] - p[0]
}
/// Twice the height it stands at.
fn middle(p: &Place) -> i64 {
    p[1] + p[3]
}

/// Where the lines stand once the page is turned as most of them run, in units of that turn; and
/// whether enough of them say how they run.
fn upright(corners: &[Corners]) -> (Vec<Place>, bool) {
    let near = corners.iter().flatten().flatten().all(|&v| v < 1 << 20);
    let at = |c: [u32; 2]| c.map(|v| i64::from(v.min(1 << 20)));
    let mut runs: Vec<(i64, i64)> = corners
        .iter()
        .filter_map(|c| {
            let [a, b, d] = [c[0], c[1], c[2]].map(at);
            let (x, y) = (b[0] - a[0], b[1] - a[1]);
            let (u, v) = (d[0] - b[0], d[1] - b[1]);
            (x > y.abs() && x * x + y * y > 9 * (u * u + v * v)).then_some((x, y))
        })
        .collect();
    let level = near && !runs.is_empty() && 2 * runs.len() >= corners.len();
    let mut way = (1, 0);
    if level {
        runs.sort_by(|a, b| (a.1 * b.0).cmp(&(b.1 * a.0)));
        let all: i64 = runs.iter().map(|r| r.0).sum();
        let mut sum = 0;
        for run in runs {
            way = run;
            sum += 2 * run.0;
            if sum >= all {
                break;
            }
        }
    }
    let place = |c: &Corners| {
        let turned = c
            .map(at)
            .map(|[x, y]| [x * way.0 + y * way.1, y * way.0 - x * way.1]);
        let side = |i: usize| turned.map(|p| p[i]);
        let least = |v: [i64; 4]| v.into_iter().min().unwrap_or(0);
        let most = |v: [i64; 4]| v.into_iter().max().unwrap_or(0);
        [least(side(0)), least(side(1)), most(side(0)), most(side(1))]
    };
    (corners.iter().map(place).collect(), level)
}

/// Lines left, right and across.
type Sides = (Vec<usize>, Vec<usize>, Vec<usize>);

/// The lines of a page, with what their words say of how they follow each other.
struct Page<'a> {
    places: &'a [Place],
    /// Begins with a small letter.
    small: Vec<bool>,
    /// Ends in a broken word.
    breaks: Vec<bool>,
    /// Mostly in a script without small letters, as Chinese or Korean.
    caseless: Vec<bool>,
}

impl<'a> Page<'a> {
    fn new(places: &'a [Place], texts: &[&str]) -> Self {
        let each = |f: fn(&str) -> bool| texts.iter().map(|t| f(t)).collect();
        Self {
            places,
            small: each(|t| t.trim_start().starts_with(char::is_lowercase)),
            breaks: each(broken_off),
            caseless: each(|t| {
                let letters = || t.chars().filter(|c| c.is_alphabetic());
                let plain = letters().filter(|c| !c.is_lowercase() && !c.is_uppercase());
                letters().count() >= 2 && 2 * plain.count() > letters().count()
            }),
        }
    }

    fn in_order(&self, lines: Vec<usize>, deep: usize) -> Vec<usize> {
        if deep == 0 || lines.len() < 2 * FEW || plant("scan-columns-read-across") {
            return lines;
        }
        let sides = self.columns(&lines);
        let apart = (lines.len() >= 4 * FEW)
            .then(|| self.strip(&lines))
            .flatten()
            .filter(|&at| {
                let table = |s| self.over_table(s, at) && !plant("scan-table-split-over-columns");
                sides.as_ref().is_none_or(table)
            });
        if let Some(at) = apart {
            // Text in columns can stand under a table or a picture with words of its own.
            let (above, below) = lines
                .into_iter()
                .partition(|&i| middle(&self.places[i]) <= at);
            let mut out = self.in_order(above, deep - 1);
            out.extend(self.in_order(below, deep - 1));
            return out;
        }
        let Some((left, right, mut across)) = sides else {
            return lines;
        };
        // A line across both, a heading, ends what stands above it.
        across.sort_by_key(|&i| middle(&self.places[i]));
        let mut out = Vec::with_capacity(lines.len());
        let mut from = i64::MIN;
        for line in across.into_iter().map(Some).chain([None]) {
            let to = line.map_or(i64::MAX, |i| middle(&self.places[i]));
            for side in [&left, &right] {
                let part = side.iter().copied().filter(|&i| {
                    let at = middle(&self.places[i]);
                    from < at && at <= to
                });
                out.extend(self.in_order(part.collect(), deep - 1));
            }
            out.extend(line);
            from = to;
        }
        out
    }

    fn usual_height(&self, lines: &[usize]) -> i64 {
        let mut all: Vec<i64> = lines
            .iter()
            .map(|&i| self.places[i][3] - self.places[i][1])
            .collect();
        all.sort_unstable();
        all.get(all.len() / 2).copied().unwrap_or(0)
    }

    /// The lines left and right of the gap that parts running text into two, and those across it.
    fn columns(&self, lines: &[usize]) -> Option<Sides> {
        let high = self.usual_height(lines);
        let mut edges: Vec<i64> = lines.iter().map(|&i| self.places[i][0]).collect();
        edges.sort_unstable();
        edges.dedup();
        let mut best: Option<((usize, usize), Sides)> = None;
        for edge in edges {
            let (mut left, mut right, mut across) = (Vec::new(), Vec::new(), Vec::new());
            for &i in lines {
                if 10 * (edge - self.places[i][0]) <= 3 * high {
                    right.push(i);
                } else if 2 * (edge - self.places[i][2]) >= high {
                    left.push(i);
                } else {
                    across.push(i);
                }
            }
            let less = left.len().min(right.len());
            let rank = (across.len(), usize::MAX - less);
            if less < FEW
                || 20 * across.len() > 7 * lines.len()
                || best.as_ref().is_some_and(|(b, _)| rank >= *b)
                || !self.running(&left, high)
                || !self.running(&right, high)
            {
                continue;
            }
            let (few, many) = if left.len() <= right.len() {
                (&left, &right)
            } else {
                (&right, &left)
            };
            // Rows of a list stand at one height, and their cells end where they like.
            let rows = self.paired(few, many, high)
                && !(self.filled(&left) && self.filled(&right))
                && !plant("scan-lists-read-as-columns");
            if 2 * self.beside(few, many) >= few.len() && !rows {
                best = Some((rank, (left, right, across)));
            }
        }
        best.map(|(_, sides)| sides)
    }

    /// Whether what stands above or below an empty strip is a table whose cells only happen to keep to
    /// the two columns of the rest.
    fn over_table(&self, (left, right, _): &Sides, at: i64) -> bool {
        [true, false].into_iter().any(|above| {
            let here = |side: &[usize]| -> Vec<usize> {
                let there = |i: &usize| (middle(&self.places[*i]) <= at) == above;
                side.iter().copied().filter(there).collect()
            };
            let (left, right) = (here(left), here(right));
            let all: Vec<usize> = left.iter().chain(&right).copied().collect();
            let high = self.usual_height(&all);
            left.len().min(right.len()) >= FEW
                && !(self.running(&left, high) && self.running(&right, high))
                && 2 * self.beside(&left, &right) >= left.len()
        })
    }

    /// Lines of a paragraph: most about as long as the longest, close under each other, and sentences
    /// go on from one to the next. The cells of a table and the entries of a form or a list do not.
    fn running(&self, lines: &[usize], high: i64) -> bool {
        if plant("scan-tables-read-as-columns") {
            return true;
        }
        let full = self.full(lines);
        let long = |&&i: &&usize| 10 * wide(&self.places[i]) >= 7 * full;
        if full < 7 * high || 2 * lines.iter().filter(long).count() < lines.len() {
            return false;
        }
        let mut down = lines.to_vec();
        down.sort_by_key(|&i| middle(&self.places[i]));
        let pairs = || down.windows(2).map(|w| (w[0], w[1]));
        let close = |&(a, b): &(usize, usize)| self.places[b][1] - self.places[a][3] <= 2 * high;
        2 * pairs().filter(close).count() >= lines.len()
            && (self.goes_on(&down, high) || plant("scan-forms-read-as-columns"))
    }

    /// Whether sentences go on from line to line. Without small letters only full lines tell.
    fn goes_on(&self, down: &[usize], high: i64) -> bool {
        if 2 * down.iter().filter(|&&i| self.caseless[i]).count() > down.len() {
            let mut ends: Vec<i64> = down.iter().map(|&i| self.places[i][2]).collect();
            ends.sort_unstable();
            let end = ends.get(ends.len() * 9 / 10).copied().unwrap_or(0);
            let there = ends.iter().filter(|&&e| 2 * (end - e).abs() <= 3 * high);
            return 2 * there.count() >= down.len();
        }
        let on = down
            .windows(2)
            .filter(|w| self.small[w[1]] || self.breaks[w[0]]);
        4 * on.count() + 1 >= down.len()
    }

    /// The length of a full line among them.
    fn full(&self, lines: &[usize]) -> i64 {
        let mut long: Vec<i64> = lines.iter().map(|&i| wide(&self.places[i])).collect();
        long.sort_unstable();
        long.get(long.len() * 9 / 10).copied().unwrap_or(0)
    }
    /// Whether most lines reach the end of the column.
    fn filled(&self, lines: &[usize]) -> bool {
        let full = self.full(lines);
        let whole = lines
            .iter()
            .filter(|&&i| 10 * wide(&self.places[i]) >= 9 * full);
        10 * whole.count() >= 6 * lines.len()
    }
    /// Whether nearly every line has one of the others at its very height.
    fn paired(&self, lines: &[usize], others: &[usize], high: i64) -> bool {
        let mut rows: Vec<i64> = others.iter().map(|&i| middle(&self.places[i])).collect();
        rows.sort_unstable();
        let even = |&&i: &&usize| {
            let at = middle(&self.places[i]);
            let next = rows.partition_point(|&row| 2 * row < 2 * at - high);
            rows.get(next).is_some_and(|&row| 2 * (row - at) <= high)
        };
        10 * lines.iter().filter(even).count() >= 9 * lines.len()
    }

    /// How many of the lines have one of the others at their height.
    fn beside(&self, lines: &[usize], others: &[usize]) -> usize {
        let mut rows: Vec<(i64, i64)> = others
            .iter()
            .map(|&i| (self.places[i][1], self.places[i][3]))
            .collect();
        rows.sort_unstable();
        let mut low = i64::MIN;
        for row in &mut rows {
            low = low.max(row.1);
            row.1 = low;
        }
        lines
            .iter()
            .filter(|&&i| {
                let at = middle(&self.places[i]);
                let n = rows.partition_point(|r| 2 * r.0 < at);
                n > 0 && 2 * rows[n - 1].1 > at
            })
            .count()
    }

    /// Twice the height of the widest empty strip across, when a line would fit in.
    fn strip(&self, lines: &[usize]) -> Option<i64> {
        let high = self.usual_height(lines);
        let mut rows: Vec<(i64, i64)> = lines
            .iter()
            .map(|&i| (self.places[i][1], self.places[i][3]))
            .collect();
        rows.sort_unstable();
        let mut end = rows.first()?.1;
        let mut best: Option<(i64, i64)> = None;
        for (top, bottom) in rows {
            let gap = top - end;
            if gap >= high.max(1) && best.is_none_or(|(widest, _)| gap > widest) {
                best = Some((gap, top + end));
            }
            end = end.max(bottom);
        }
        best.map(|(_, at)| at)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// A line of that length at a place, 20 high.
    fn at(x: u32, y: u32, wide: u32) -> Corners {
        [[x, y], [x + wide, y], [x + wide, y + 20], [x, y + 20]]
    }
    /// As the program's own reader gives a page: row by row, each from the left.
    fn page(lines: &[(&'static str, Corners)]) -> (Vec<&'static str>, Vec<Corners>) {
        lines.iter().copied().unzip()
    }
    fn two_columns() -> Vec<(&'static str, Corners)> {
        let mut all = vec![("The heading goes over both", at(40, 10, 620))];
        let left = [
            "Down the left",
            "column it goes",
            "and comes to a",
            "stop with agree-",
        ];
        let right = [
            "ment about all",
            "of the right",
            "column up to",
            "its own foot",
        ];
        for (i, (l, r)) in left.into_iter().zip(right).enumerate() {
            let y = 60 + 30 * i as u32;
            all.extend([(l, at(40, y, 280)), (r, at(360, y, 290))]);
        }
        all.push(("Under both stands a line", at(40, 200, 620)));
        all
    }
    const DOWN: &str = "The heading goes over both\nDown the left\ncolumn it goes\nand comes to a\n\
        stop with agreement\nabout all\nof the right\ncolumn up to\nits own foot\nUnder both stands a line\n";

    #[test]
    fn a_page_in_two_columns_is_read_down_one_and_then_the_other() {
        let (texts, corners) = page(&two_columns());
        assert_eq!(text(&texts, &corners, true), DOWN);
        // Photographed at a slant either way.
        for slant in [-1, 1] {
            let turned = corners.iter().map(|c| {
                c.map(|[x, y]| {
                    [
                        (x as i32 - slant * y as i32 / 8 + 200) as u32,
                        (y as i32 + slant * x as i32 / 8 + 200) as u32,
                    ]
                })
            });
            assert_eq!(
                text(&texts, &turned.collect::<Vec<_>>(), true),
                DOWN,
                "{slant}"
            );
        }
        // Under a list that keeps to the same two columns, whose rows stay.
        let mut all = Vec::new();
        for i in 0..5 {
            let y = 10 + 30 * i;
            all.extend([
                ("Heike Osterkamp", at(40, y, 260)),
                ("Muehlenweg 17", at(360, y, 250)),
            ]);
        }
        for i in 0..12 {
            let y = 220 + 30 * i;
            all.extend([
                ("on it goes down the left", at(40, y, 280)),
                ("and then down the right", at(360, y + 8, 290)),
            ]);
        }
        let (texts, corners) = page(&all);
        let list = "Heike Osterkamp\nMuehlenweg 17\n".repeat(5);
        let (left, right) = (texts[10], texts[11]);
        let below = format!("{left}\n").repeat(12) + &format!("{right}\n").repeat(12);
        assert_eq!(text(&texts, &corners, true), list + &below);
        // Tesseract has found the columns before.
        let given: Vec<usize> = follow(&texts, &corners, false)
            .iter()
            .map(|n| n.line)
            .collect();
        assert_eq!(given, (0..texts.len()).collect::<Vec<_>>());
    }

    #[test]
    fn a_table_a_form_and_a_plain_page_keep_their_rows() {
        let rows = |cells: [(&'static str, u32, u32); 2], n: u32| {
            let all: Vec<_> = (0..n)
                .flat_map(|i| cells.map(|(t, x, wide)| (t, at(x, 10 + 30 * i, wide))))
                .collect();
            page(&all)
        };
        // Of all lengths.
        let entries = |said: &[&'static str]| {
            let all: Vec<_> = (0..24)
                .map(|i| {
                    let x = 40 + 300 * (i as u32 % 2);
                    let at = at(x, 10 + 30 * (i as u32 / 2), 160 + i as u32 * 37 % 90);
                    (said[(i + i / 3) % said.len()], at)
                })
                .collect();
            page(&all)
        };
        for (texts, corners) in [
            rows(
                [
                    ("Milk, one litre from the farm", 40, 400),
                    ("2.10", 600, 50),
                ],
                12,
            ),
            rows(
                [("Name:", 40, 70), ("Marta Example of Hanover", 200, 300)],
                12,
            ),
            // Entries about as long as each other, close under each other.
            rows(
                [
                    ("Heike Osterkamp", 40, 210),
                    ("Muehlenweg 17, Celle", 330, 260),
                ],
                12,
            ),
            rows(
                [("Date of birth", 40, 200), ("14 March 1984", 330, 190)],
                14,
            ),
            entries(&[
                "Baking cakes",
                "neues Dach",
                "offene Fragen",
                "Wahl des Vorstands",
            ]),
            entries(&["das Haus am Meer", "the house by the sea"]),
            entries(&["참가자 명단", "행사장 안내와 접수"]),
            // Sides far apart from line to line, as the head and the foot of a page.
            page(
                &(0..8)
                    .flat_map(|i| {
                        [
                            ("Left head", at(40, 10 + 200 * i, 200)),
                            ("Right head", at(600, 10 + 200 * i, 200)),
                        ]
                    })
                    .collect::<Vec<_>>(),
            ),
            page(
                &(0..30)
                    .map(|i| {
                        (
                            "a line over the whole page",
                            at(40 + i % 3 * 20, 10 + 30 * i, 600),
                        )
                    })
                    .collect::<Vec<_>>(),
            ),
        ] {
            let given: Vec<usize> = follow(&texts, &corners, true)
                .iter()
                .map(|n| n.line)
                .collect();
            assert_eq!(given, (0..texts.len()).collect::<Vec<_>>(), "{}", texts[0]);
        }
    }

    #[test]
    fn a_sender_beside_a_recipient_stays_beside_them() {
        let said = [
            ("Charlotte Ellerbrock", "Hagedorn Insurance"),
            ("Kastanienallee 17", "Claims department"),
            ("31134 Hildesheim", "Hafenstrasse 210"),
            ("Telephone 05121 4482", "30159 Hannover"),
        ];
        let mut all = Vec::new();
        for (y, (l, r)) in (10..).step_by(30).zip(said) {
            // A little lower: no rows of a table.
            all.extend([(l, at(40, y, 260)), (r, at(700, y + 8, 240))]);
        }
        all.push(("Dear Sir or Madam,", at(40, 200, 250)));
        for (y, t) in (260..).step_by(30).zip([
            "on the evening of 4 January a branch of the old chestnut tree in",
            "front of our house fell on the roof of the garage. The tiles on",
            "the left side are broken and rain has been coming in since then.",
        ]) {
            all.push((t, at(40, y, 920)));
        }
        let (texts, corners) = page(&all);
        assert_eq!(text(&texts, &corners, true), texts.join("\n") + "\n");
    }

    #[test]
    fn a_word_broken_at_the_end_of_a_line_is_whole_again() {
        let said = |lines: &[&'static str]| {
            let all = lines
                .iter()
                .zip(0..)
                .map(|(&t, i)| (t, at(40, 10 + 30 * i, 300)));
            let (texts, corners) = page(&all.collect::<Vec<_>>());
            text(&texts, &corners, true)
        };
        assert_eq!(
            said(&["a timely agree-", "ment, he said"]),
            "a timely agreement,\nhe said\n"
        );
        assert_eq!(
            said(&["Подписано заключе- ", "ние"]),
            "Подписано заключение\n"
        );
        assert_eq!(
            said(&["Donau-", "dampf-", "schiff fährt"]),
            "Donaudampfschiff\nfährt\n"
        );
        assert_eq!(said(&["im Über\u{2010}", "blick"]), "im Überblick\n");
        for apart in [
            ["Reit-", "und Fahrverein"],
            ["short-", "and long-term"],
            ["одно-", "и двухэтажный"],
            ["Baden-", "Württemberg"],
            ["the years 1914-", "eighteen"],
            ["a dash -", "stands alone"],
            ["the end-", ""],
        ] {
            assert_eq!(said(&apart), format!("{}\n{}\n", apart[0], apart[1]));
        }
        assert_eq!(said(&["Reit-", "undicht"]), "Reitundicht\n");
    }

    #[test]
    fn a_broken_word_does_not_go_on_beside_itself() {
        // Two lines at one height, whose columns are too short to be found.
        let (texts, corners) = page(&[
            ("this dis-", at(40, 10, 200)),
            ("with all", at(300, 10, 200)),
            ("tricts lie", at(40, 40, 200)),
        ]);
        assert_eq!(
            text(&texts, &corners, true),
            "this dis-\nwith all\ntricts lie\n"
        );
    }

    #[test]
    fn no_lines_and_impossible_corners_are_only_passed_on() {
        assert_eq!(text(&[], &[], true), "");
        let texts = ["one"; 12];
        for c in [
            [[0; 2]; 4],
            [[u32::MAX; 2]; 4],
            [[u32::MAX, 0], [0, u32::MAX], [5, 5], [0, 0]],
        ] {
            assert_eq!(text(&texts, &[c; 12], true), "one\n".repeat(12));
        }
        assert!(corners(&[0; 35]).is_none());
    }
}
