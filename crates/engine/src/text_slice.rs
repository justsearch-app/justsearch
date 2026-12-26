use std::ops::RangeInclusive;

const MAX_SLICE_BYTES: usize = 65_536;
const AROUND_RADIUS: usize = 20;

/// Line numbers in a file's original served text, starting at 1.
pub enum TextWindow {
    Lines(RangeInclusive<usize>),
    Around(usize),
}

/// A window's raw text and the bounds of the lines that contributed to it.
#[derive(Default)]
pub struct TextSlice {
    pub text: String,
    pub first: usize,
    pub last: usize,
    pub total: usize,
    pub clipped: bool,
}

impl TextWindow {
    pub fn select(self, text: &str) -> TextSlice {
        let total = text.split_inclusive('\n').count();
        let mut result = TextSlice {
            total,
            ..TextSlice::default()
        };
        let (start, end, center) = match self {
            Self::Lines(lines) => ((*lines.start()).max(1), (*lines.end()).min(total), None),
            Self::Around(line) => {
                if line > total {
                    return result;
                }
                (
                    line.saturating_sub(AROUND_RADIUS).max(1),
                    line.saturating_add(AROUND_RADIUS).min(total),
                    Some(line),
                )
            }
        };
        if start > end {
            return result;
        }
        let lines = (start..=end).zip(text.split_inclusive('\n').skip(start - 1));
        let cap = if crate::plant("text-slice-ignores-byte-cap") {
            usize::MAX
        } else {
            MAX_SLICE_BYTES
        };
        if let Some(center) = center {
            let lines: Vec<_> = lines.collect();
            if lines.iter().map(|(_, line)| line.len()).sum::<usize>() > cap {
                result.clipped = true;
                result.append_prefix(
                    around(&lines, center.saturating_sub(start), cap)
                        .iter()
                        .copied(),
                    cap,
                );
                return result;
            }
            result.append_prefix(lines, cap);
        } else {
            result.append_prefix(lines, cap);
        }
        result
    }
}

impl TextSlice {
    fn append_prefix<'a>(&mut self, lines: impl IntoIterator<Item = (usize, &'a str)>, cap: usize) {
        for (number, line) in lines {
            let remaining = cap - self.text.len();
            if line.len() > remaining {
                self.clipped = true;
                if self.first == 0 {
                    self.first = number;
                    self.last = number;
                    self.text
                        .push_str(&line[..line.floor_char_boundary(remaining)]);
                }
                break;
            }
            if self.first == 0 {
                self.first = number;
            }
            self.last = number;
            self.text.push_str(line);
        }
    }
}

/// Pick the contiguous group of lines around the requested line.
fn around<'a, 'text>(
    lines: &'a [(usize, &'text str)],
    anchor: usize,
    cap: usize,
) -> &'a [(usize, &'text str)] {
    let (mut lo, mut hi) = (anchor, anchor);
    let mut remaining = cap.saturating_sub(lines[anchor].1.len());
    loop {
        let (previous_lo, previous_hi) = (lo, hi);
        if lo > 0 && lines[lo - 1].1.len() <= remaining {
            lo -= 1;
            remaining -= lines[lo].1.len();
        }
        if let Some((_, line)) = lines.get(hi + 1)
            && line.len() <= remaining
        {
            hi += 1;
            remaining -= line.len();
        }
        if (previous_lo, previous_hi) == (lo, hi) {
            return &lines[lo..=hi];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn around_past_the_end_returns_an_empty_slice() {
        for line in [4, usize::MAX] {
            let slice = TextWindow::Around(line).select("one\ntwo\nthree\n");
            assert!(slice.text.is_empty());
            assert_eq!((slice.first, slice.last, slice.total), (0, 0, 3));
            assert!(!slice.clipped);
        }
    }

    #[test]
    fn around_keeps_the_requested_line_within_the_byte_cap() {
        let long = "x".repeat(65_536);
        let text = format!("{long}\nanchor\nlast");
        let slice = TextWindow::Around(1).select(&text);
        assert_eq!(slice.text, long);
        assert_eq!((slice.first, slice.last, slice.total), (1, 1, 3));
        assert!(slice.clipped);

        let slice = TextWindow::Around(2).select(&text);
        assert_eq!(slice.text, "anchor\nlast");
        assert_eq!((slice.first, slice.last, slice.total), (2, 3, 3));
        assert!(slice.clipped);
    }
}
