// Behavior adapted from PaddleX, Copyright (c) 2024 PaddlePaddle Authors.
// Licensed under Apache-2.0; see ../LICENSE-PADDLEX.
/// CTC labels read from PostProcess.character_dict in the reader's inference.yml.
/// The accepted YAML subset is a block sequence of scalar strings, as exported by Paddle.
/// Unsupported YAML constructs are errors, never guessed labels.
pub struct Dictionary {
    labels: Vec<String>,
}
impl Dictionary {
    pub fn from_inference_yml(yml: &str) -> Result<Self, String> {
        if yml.len() > 10_000_000 {
            return Err("dictionary YAML exceeds 10000000 bytes".into());
        }
        let mut post = false;
        let mut chars = false;
        let mut labels = vec![String::new()];
        for line in yml.lines() {
            if !line.starts_with(' ') && !line.trim().is_empty() {
                post = line == "PostProcess:";
            }
            if post && line == "  character_dict:" {
                chars = true;
                continue;
            }
            if !chars {
                continue;
            }
            if let Some(raw) = line.strip_prefix("  - ") {
                let label = scalar(raw)?;
                if label.is_empty() || label.len() > 64 || labels.len() >= 100_000 {
                    return Err("invalid dictionary label or label count".into());
                }
                labels.push(label);
            } else if !line.trim().is_empty() {
                break;
            }
        }
        if !chars || labels.len() < 2 {
            return Err("missing PostProcess.character_dict block sequence".into());
        }
        labels.push(" ".into());
        Ok(Self { labels })
    }
    pub fn len(&self) -> usize {
        self.labels.len()
    }
    pub fn is_empty(&self) -> bool {
        self.labels.is_empty()
    }
    pub fn decode(&self, values: &[f32]) -> Result<(String, f32), String> {
        if !values.len().is_multiple_of(self.labels.len()) || values.iter().any(|v| !v.is_finite())
        {
            return Err("CTC output does not match dictionary or is nonfinite".into());
        }
        let mut text = String::new();
        let mut sum = 0.;
        let mut count = 0;
        let mut previous = 0;
        for row in values.chunks_exact(self.labels.len()) {
            let mut index = 0;
            for i in 1..row.len() {
                if row[i] > row[index] {
                    index = i;
                }
            }
            if index != 0 && index != previous {
                text.push_str(&self.labels[index]);
                sum += row[index];
                count += 1;
            }
            previous = index;
        }
        // All-blank CTC output is valid: it has no recognized text or confidence.
        Ok((text, if count == 0 { 0. } else { sum / count as f32 }))
    }
}
fn scalar(raw: &str) -> Result<String, String> {
    if let Some(s) = raw.strip_prefix('\'') {
        if let Some(s) = s.strip_suffix('\'') {
            return Ok(s.replace("''", "'"));
        }
        return Err("unterminated single-quoted dictionary scalar".into());
    }
    if let Some(s) = raw.strip_prefix('"') {
        let s = s
            .strip_suffix('"')
            .ok_or("unterminated double-quoted dictionary scalar")?;
        let mut chars = s.chars();
        let mut out = String::new();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next().ok_or("unterminated dictionary escape")? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '0' => out.push('\0'),
                'a' => out.push('\x07'),
                'b' => out.push('\x08'),
                'v' => out.push('\x0b'),
                'f' => out.push('\x0c'),
                'e' => out.push('\x1b'),
                ' ' => out.push(' '),
                'N' => out.push('\u{85}'),
                '_' => out.push('\u{a0}'),
                'L' => out.push('\u{2028}'),
                'P' => out.push('\u{2029}'),
                e @ ('x' | 'u' | 'U') => {
                    let n = match e {
                        'x' => 2,
                        'u' => 4,
                        _ => 8,
                    };
                    let mut value = 0;
                    for _ in 0..n {
                        value = value * 16
                            + chars
                                .next()
                                .and_then(|c| c.to_digit(16))
                                .ok_or("invalid dictionary unicode escape")?;
                    }
                    out.push(char::from_u32(value).ok_or("invalid dictionary unicode scalar")?);
                }
                _ => return Err("unsupported dictionary YAML escape".into()),
            }
        }
        return Ok(out);
    }
    if raw.is_empty()
        || raw.starts_with(['[', '{', '&', '*', '!', '|', '>', '#'])
        || raw.contains(" #")
        || raw.ends_with(':')
    {
        return Err("unsupported dictionary YAML scalar".into());
    }
    Ok(raw.into())
}
