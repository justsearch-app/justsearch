//! Kind `vectors`, form 1, as described in README.md.
use crate::{Key, NotInForm, Part, Record, checksum, encode, hex, name_ok, plant, version};

/// One group of passage vectors. Each row occupies `numbers` consecutive entries in `vectors`.
#[derive(Debug)]
pub struct Vectors<'a> {
    pub maker: &'a str,
    pub sources: Vec<[u8; 32]>,
    pub numbers: u32,
    pub vectors: Vec<f32>,
    pub tokens: Vec<u32>,
    pub notes: Option<&'a str>,
}

fn check_maker(maker: &str) -> Result<(), NotInForm> {
    let bad = NotInForm("vectors maker serialization");
    let mut fields = maker.split(';');
    if !fields.next().is_some_and(|name| name_ok(name.as_bytes())) {
        return Err(bad);
    }
    for field in ["model=", "tokenizer="] {
        if !fields
            .next()
            .and_then(|s| s.strip_prefix(field))
            .is_some_and(|s| s.len() == 64 && hex(s.as_bytes()))
        {
            return Err(bad);
        }
    }
    if !fields
        .next()
        .and_then(|s| s.strip_prefix("embed="))
        .is_some_and(version)
    {
        return Err(bad);
    }
    let mut previous = "";
    for field in fields {
        let (name, value) = field.split_once('=').ok_or_else(|| bad.clone())?;
        if !name.strip_prefix("setting-").is_some_and(|s| !s.is_empty())
            || !name_ok(name.as_bytes())
            || name <= previous
            || !value.len().is_multiple_of(2)
            || !hex(value.as_bytes())
        {
            return Err(bad);
        }
        previous = name;
    }
    Ok(())
}

fn vector_count(passages: usize, numbers: u32) -> Result<usize, NotInForm> {
    if !(1..=64).contains(&passages) {
        return Err(NotInForm("vectors passage count outside 1..=64"));
    }
    if !(1..=4096).contains(&numbers) {
        return Err(NotInForm("vectors numbers count outside 1..=4096"));
    }
    Ok(passages * numbers as usize)
}

fn check_values(vectors: &[f32], numbers: usize, tokens: &[u32]) -> Result<(), NotInForm> {
    if tokens.iter().any(|&count| count < 2) {
        return Err(NotInForm("vectors token count below 2"));
    }
    let check_norm = !plant("record-vector-norm-unchecked");
    for row in vectors.chunks_exact(numbers) {
        let mut squared_norm = 0.0;
        for &value in row {
            if !value.is_finite() && !plant("meaning-check-nonfinite-unchecked") {
                return Err(NotInForm("vectors number is not finite"));
            }
            let value = f64::from(value);
            squared_norm += value * value;
        }
        if check_norm && (squared_norm.sqrt() - 1.0).abs() > 1e-3 {
            return Err(NotInForm("vectors length outside tolerance"));
        }
    }
    Ok(())
}

impl<'a> Record<'a> {
    /// The validated `vectors` record of form 1; None for another kind or form.
    pub fn vectors(&self) -> Result<Option<Vectors<'a>>, NotInForm> {
        if self.kind != "vectors" || self.form != 1 {
            return Ok(None);
        }
        if self.given.len() != 32 {
            return Err(NotInForm("vectors given must be 32 bytes"));
        }
        if !self.bounds.is_empty() {
            return Err(NotInForm("vectors bounds must be empty"));
        }
        let maker =
            std::str::from_utf8(self.maker).map_err(|_| NotInForm("vectors maker UTF-8"))?;
        check_maker(maker)?;
        let part = |name| self.parts.iter().find(|p| p.name == name).map(|p| p.bytes);
        let sources = part("sources").ok_or(NotInForm("vectors missing sources"))?;
        let (hashes, remainder) = sources.as_chunks::<32>();
        if !remainder.is_empty() {
            return Err(NotInForm("vectors sources width"));
        }
        let numbers = u32::from_le_bytes(
            part("numbers")
                .ok_or(NotInForm("vectors missing numbers"))?
                .try_into()
                .map_err(|_| NotInForm("vectors numbers width"))?,
        );
        let count = vector_count(hashes.len(), numbers)?;
        if self.given != checksum(sources) && !plant("meaning-check-sources-unchecked") {
            return Err(NotInForm("vectors given is not the SHA-256 of sources"));
        }
        let vectors = part("vectors").ok_or(NotInForm("vectors missing vectors"))?;
        let width = if vectors.len() == count * 4 {
            numbers as usize
        } else if plant("meaning-check-number-count-unchecked")
            && vectors.len() >= hashes.len() * 4
            && vectors.len().is_multiple_of(hashes.len() * 4)
        {
            vectors.len() / (hashes.len() * 4)
        } else {
            return Err(NotInForm("vectors data width"));
        };
        let tokens = part("tokens").ok_or(NotInForm("vectors missing tokens"))?;
        if tokens.len() != hashes.len() * 4 {
            return Err(NotInForm("vectors tokens width"));
        }
        let notes = part("notes")
            .map(std::str::from_utf8)
            .transpose()
            .map_err(|_| NotInForm("vectors notes UTF-8"))?;
        let vectors: Vec<_> = vectors
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(f32::from_le_bytes)
            .collect();
        let tokens: Vec<_> = tokens
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(u32::from_le_bytes)
            .collect();
        check_values(&vectors, width, &tokens)?;
        Ok(Some(Vectors {
            maker,
            sources: hashes.to_vec(),
            numbers,
            vectors,
            tokens,
            notes,
        }))
    }
}

impl Vectors<'_> {
    /// Encode a form-1 record after checking its typed fields, deriving `given` from the sources.
    pub fn encode(&self, fingerprint: [u8; 32]) -> Result<Vec<u8>, NotInForm> {
        check_maker(self.maker)?;
        let count = vector_count(self.sources.len(), self.numbers)?;
        if self.vectors.len() != count {
            return Err(NotInForm("vectors data width"));
        }
        if self.tokens.len() != self.sources.len() {
            return Err(NotInForm("vectors tokens width"));
        }
        check_values(&self.vectors, self.numbers as usize, &self.tokens)?;
        let sources = self.sources.as_flattened();
        let numbers = self.numbers.to_le_bytes();
        let vectors: Vec<_> = self.vectors.iter().flat_map(|v| v.to_le_bytes()).collect();
        let tokens: Vec<_> = self.tokens.iter().flat_map(|v| v.to_le_bytes()).collect();
        let mut parts = Vec::with_capacity(5);
        if let Some(notes) = self.notes {
            parts.push(Part {
                name: "notes",
                bytes: notes.as_bytes(),
            });
        }
        parts.extend([
            Part {
                name: "numbers",
                bytes: &numbers,
            },
            Part {
                name: "sources",
                bytes: sources,
            },
            Part {
                name: "tokens",
                bytes: &tokens,
            },
            Part {
                name: "vectors",
                bytes: &vectors,
            },
        ]);
        encode(
            &Key {
                fingerprint,
                kind: "vectors",
                form: 1,
                given: &checksum(sources),
                maker: self.maker.as_bytes(),
                bounds: b"",
            },
            &parts,
        )
        .map_err(|err| NotInForm(err.0))
    }
}

#[cfg(test)]
mod length_rule {
    use super::check_values;

    fn bits(hex: &str) -> Vec<f32> {
        (0..hex.len() / 8)
            .map(|i| {
                let b = u32::from_str_radix(&hex[i * 8..i * 8 + 8], 16).unwrap_or(0);
                f32::from_le_bytes(b.to_be_bytes())
            })
            .collect()
    }

    /// The verifier's two vectors near the tolerance's edges (part 1, first verification): the
    /// stored order decides by the README's computation, and that verdict is the same every time.
    #[test]
    fn length_is_judged_by_the_stated_computation_in_stored_order() {
        let terms = bits("7739373d28cc393700000032");
        let mut upper = vec![1.0, terms[0], terms[1]];
        upper.extend(std::iter::repeat_n(terms[2], 4093));
        let lower_terms = bits("76be7f3f7b33a039");
        let mut lower = vec![lower_terms[0], lower_terms[1]];
        lower.extend(std::iter::repeat_n(terms[2], 4094));
        let tokens = [2];
        for row in [upper, lower] {
            let stated = {
                let sum: f64 = row.iter().map(|&v| f64::from(v) * f64::from(v)).sum();
                (sum.sqrt() - 1.0).abs() <= 1e-3
            };
            assert_eq!(check_values(&row, row.len(), &tokens).is_ok(), stated);
            let mut reversed = row.clone();
            reversed.reverse();
            let stated_reversed = {
                let sum: f64 = reversed.iter().map(|&v| f64::from(v) * f64::from(v)).sum();
                (sum.sqrt() - 1.0).abs() <= 1e-3
            };
            assert_eq!(
                check_values(&reversed, reversed.len(), &tokens).is_ok(),
                stated_reversed
            );
        }
    }
}
