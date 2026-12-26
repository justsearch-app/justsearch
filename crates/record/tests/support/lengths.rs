use jsr_record::{Key, Part, checksum, encode};

/// A11: walk every length in the lasting form, independently of its reader.
pub fn hostile_records() -> Vec<(String, Vec<u8>)> {
    let raw = encode(
        &Key {
            fingerprint: [7; 32],
            kind: "unknown",
            form: 19,
            given: b"given",
            maker: b"maker",
            bounds: b"bounds",
        },
        &[
            Part {
                name: "alpha",
                bytes: b"one",
            },
            Part {
                name: "omega",
                bytes: b"two",
            },
        ],
    )
    .unwrap();
    let mut fields = vec![(0, 8, "outer".to_owned()), (40, 1, "kind".to_owned())];
    let mut at = 41 + 7 + 4;
    for (name, len) in [("given", 5), ("maker", 5), ("bounds", 6)] {
        fields.push((at, 4, name.to_owned()));
        at += 4 + len;
    }
    for name in ["alpha", "omega"] {
        fields.push((at, 1, format!("{name} name")));
        at += 1 + name.len();
        fields.push((at, 8, format!("{name} content")));
        at += 8 + 3;
    }
    assert_eq!(at, raw.len() - 32);
    fields
        .into_iter()
        .map(|(at, width, name)| {
            let mut broken = raw.clone();
            broken[at..at + width].fill(255);
            let end = broken.len() - 32;
            let sum = checksum(&broken[..end]);
            broken[end..].copy_from_slice(&sum);
            (name, broken)
        })
        .collect()
}
