//! How far an axis goes and in which steps, and how wide words are about.

/// Where an axis begins and ends, and the step between its lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub from: f64,
    pub to: f64,
    pub step: f64,
    /// Lines at each power of this instead.
    pub power: Option<f64>,
}
/// What the file says itself: beginning, end and step.
#[derive(Clone, Copy, Default)]
pub struct Fixed {
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub step: Option<f64>,
    pub power: Option<f64>,
}

/// The next step of 1, 2 or 5 that leaves no more than so many of them.
fn step(long: f64, most: f64) -> f64 {
    let least = long / most.max(1.0);
    let ten = 10f64.powf(least.log10().floor());
    for by in [1.0, 2.0, 5.0] {
        if ten * by >= least * 0.999_999 {
            return ten * by;
        }
    }
    ten * 10.0
}

impl Scale {
    /// As the usual programs choose it where the file leaves it to them. `most` is how many steps
    /// there is room for.
    pub fn chosen(low: f64, high: f64, fixed: Fixed, most: f64) -> Self {
        let mut fixed = fixed;
        if fixed.from.zip(fixed.to).is_some_and(|(a, b)| a >= b) {
            fixed.to = None;
        }
        if let Some(power) = fixed.power.filter(|p| *p > 1.0) {
            let at = |v: f64| v.max(1e-12).log(power);
            let from = fixed
                .from
                .unwrap_or_else(|| power.powf((at(low) + 1e-9).floor()));
            let to = fixed
                .to
                .unwrap_or_else(|| power.powf((at(high) - 1e-9).ceil()));
            let (from, to) = (from.max(1e-12), to.max(1e-12));
            let to = if to > from { to } else { from * power };
            let step = 1.0;
            return Self {
                from,
                to,
                step,
                power: Some(power),
            };
        }
        let (mut low, mut high) = (low.min(high), high.max(low));
        if low == 0.0 && high == 0.0 {
            high = 1.0;
        }
        // Values that differ little are not shown from nothing on.
        let near = high - low < (high.abs().max(low.abs())) / 6.0 && high > low;
        if !near {
            low = low.min(0.0);
            high = high.max(0.0);
        } else if low > 0.0 {
            low -= (high - low) / 2.0;
        } else if high < 0.0 {
            high += (high - low) / 2.0;
        }
        let long = high - low;
        let from = fixed
            .from
            .unwrap_or(if low < 0.0 { low - long * 0.05 } else { low });
        let to = fixed
            .to
            .unwrap_or(if high > 0.0 { high + long * 0.05 } else { high });
        let to = if to > from { to } else { from + 1.0 };
        let own = fixed.step.filter(|s| *s > 0.0 && (to - from) / s <= 500.0);
        let mut step_ = own.unwrap_or_else(|| step(to - from, most));
        loop {
            let a = fixed.from.unwrap_or((from / step_ + 1e-9).floor() * step_);
            let b = fixed.to.unwrap_or((to / step_ - 1e-9).ceil() * step_);
            if own.is_some() || (b - a) / step_ <= most.max(2.0) + 0.001 {
                return Self {
                    from: a,
                    to: b,
                    step: step_,
                    power: None,
                };
            }
            // Whole steps at both ends may be one more than there is room for.
            step_ = step((b - a) * 1.000_01, most).max(step_ * 1.5);
            step_ = step(step_, 1.0);
        }
    }
    /// The values its lines stand at.
    pub fn marks(&self) -> Vec<f64> {
        if let Some(power) = self.power {
            let mut all = vec![self.from];
            while let Some(last) = all.last().filter(|v| **v * power <= self.to * 1.000_1)
                && all.len() < 100
            {
                all.push(last * power);
            }
            return all;
        }
        let count = ((self.to - self.from) / self.step + 1e-6)
            .floor()
            .clamp(0.0, 500.0);
        (0..=count as u32)
            .map(|i| {
                let v = self.from + f64::from(i) * self.step;
                // Not a hair beside nothing.
                if v.abs() < self.step * 1e-9 { 0.0 } else { v }
            })
            .collect()
    }
    /// Which share of the axis lies before a value.
    pub fn share(&self, v: f64) -> f64 {
        match self.power {
            Some(_) => (v.max(1e-300) / self.from).ln() / (self.to / self.from).ln(),
            None => (v - self.from) / (self.to - self.from),
        }
    }
}

/// About as wide as a line of common letters is, in points.
pub fn wide(text: &str, size: f64) -> f64 {
    let one = |c: char| match c {
        'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' => 0.27,
        'f' | 't' | 'r' | ' ' | '(' | ')' | '[' | ']' | '-' | '/' => 0.34,
        'm' | 'w' | 'M' | 'W' | '%' | '@' => 0.85,
        c if c.is_ascii_digit() => 0.57,
        c if c.is_uppercase() => 0.7,
        c if u32::from(c) >= 0x2E80 => 1.0,
        _ => 0.57,
    };
    text.chars().map(one).sum::<f64>() * size
}
/// Words in lines no wider than this, as far as single words allow.
pub fn broken(text: &str, room: f64, size: f64) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match all.last_mut() {
            Some(line) if wide(line, size) + wide(word, size) + size * 0.32 <= room => {
                line.push(' ');
                line.push_str(word);
            }
            _ => all.push(word.to_owned()),
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_axis_goes_as_far_as_the_usual_programs_take_it() {
        let of = |low, high, most| {
            let s = Scale::chosen(low, high, Fixed::default(), most);
            (s.from, s.to, s.step)
        };
        assert_eq!(of(1.8, 5.0, 10.0), (0.0, 6.0, 1.0));
        assert_eq!(of(12.0, 88.0, 10.0), (0.0, 100.0, 10.0));
        assert_eq!(of(12.0, 88.0, 5.0), (0.0, 100.0, 20.0));
        assert_eq!(of(-30.0, 50.0, 10.0), (-40.0, 60.0, 10.0));
        assert_eq!(of(-9.0, -1.0, 10.0), (-10.0, 0.0, 1.0));
        assert_eq!(of(0.0, 0.0, 10.0).0, 0.0);
        // Values close to each other do not begin at nothing.
        let (from, to, _) = of(95.0, 98.0, 10.0);
        assert!(from > 90.0 && to < 100.1, "{from} {to}");
    }

    #[test]
    fn what_the_file_says_about_an_axis_holds_and_no_axis_is_endless() {
        let fixed = |from, to, step| Fixed {
            from,
            to,
            step,
            power: None,
        };
        let s = Scale::chosen(3.0, 900.0, fixed(Some(5.0), Some(25.0), Some(10.0)), 10.0);
        assert_eq!(s.marks(), [5.0, 15.0, 25.0]);
        let s = Scale::chosen(0.0, 1e9, fixed(None, None, Some(1e-9)), 10.0);
        assert!(s.marks().len() < 12);
        let s = Scale::chosen(5.0, 5.0, fixed(Some(9.0), Some(2.0), None), 10.0);
        assert!(s.to > s.from && s.marks().len() < 20);
        let power = Fixed {
            power: Some(10.0),
            ..Fixed::default()
        };
        assert_eq!(
            Scale::chosen(3.0, 900.0, power, 10.0).marks(),
            [1.0, 10.0, 100.0, 1000.0]
        );
        for low in [-1e14, -3.0, 0.0, 1e-9, 7.0, 1e14] {
            for high in [-1e14, -2.0, 0.0, 1e-8, 7.5, 1e14] {
                for most in [0.0, 1.0, 3.0, 40.0] {
                    let s = Scale::chosen(low, high, Fixed::default(), most);
                    assert!(
                        s.to > s.from && s.step > 0.0 && s.marks().len() < 60,
                        "{s:?}"
                    );
                }
            }
        }
    }
}
