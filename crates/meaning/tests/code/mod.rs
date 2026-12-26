#![allow(clippy::unwrap_used)]

use super::*;
use serde_json::Value;

fn fixture() -> Value {
    serde_json::from_str(include_str!("../code-fixtures.json")).unwrap()
}

fn unhex<const N: usize>(text: &str) -> [u8; N] {
    assert_eq!(text.len(), 2 * N);
    std::array::from_fn(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
}

fn bits(value: &Value) -> u64 {
    u64::from_str_radix(value.as_str().unwrap(), 16).unwrap()
}

fn index(value: &Value) -> usize {
    usize::try_from(value.as_u64().unwrap()).unwrap()
}

fn vector(value: &Value) -> [f32; DIMENSIONS] {
    let bytes = unhex::<{ DIMENSIONS * 4 }>(value.as_str().unwrap());
    std::array::from_fn(|i| f32::from_le_bytes(bytes.as_chunks::<4>().0[i]))
}

fn fixture_constants(recipe: &Value) -> Constants {
    let mut centre = [0.0; DIMENSIONS];
    let mut rotation = vec![0.0; ROTATION_LEN];
    if recipe["rotation_base"] == "identity" {
        for i in 0..DIMENSIONS {
            rotation[i * DIMENSIONS + i] = 1.0;
        }
    }
    for change in recipe["centre"].as_array().unwrap() {
        centre[index(&change[0])] = f64::from_bits(bits(&change[1]));
    }
    for change in recipe["rotation"].as_array().unwrap() {
        rotation[index(&change[0]) * DIMENSIONS + index(&change[1])] =
            f64::from_bits(bits(&change[2]));
    }
    Constants::new(centre, rotation.into_boxed_slice()).unwrap()
}

fn arithmetic_cases(mut check: impl FnMut(&Value, &Constants)) {
    let pinned = Constants::from_le_bytes(B8_CENTRE_BYTES, B8_ROTATION_BYTES).unwrap();
    for case in fixture()["arithmetic"].as_array().unwrap() {
        let recipe = &case["constants"];
        if recipe.is_null() {
            check(case, &pinned);
        } else {
            check(case, &fixture_constants(recipe));
        }
    }
}

#[test]
fn passage_codes_match_fixture() {
    arithmetic_cases(|case, constants| {
        assert_eq!(
            encode(&vector(&case["passage"]), constants).unwrap(),
            unhex::<CODE_BYTES>(case["code"].as_str().unwrap()),
            "{}",
            case["case"],
        );
    });
}

#[test]
fn question_sides_match_fixture() {
    arithmetic_cases(|case, constants| {
        let question = question(&vector(&case["question"]), constants).unwrap();
        let coefficients = unhex::<32>(case["side"].as_str().unwrap());
        let levels = case["levels"].as_str().unwrap();
        assert_eq!(
            question.coefficients().map(f64::to_le_bytes).as_slice(),
            coefficients.as_chunks::<8>().0,
            "{}",
            case["case"],
        );
        assert_eq!(levels.len(), DIMENSIONS);
        for (j, (level, expected)) in question.levels().iter().zip(levels.chars()).enumerate() {
            assert_eq!(
                u32::from(*level),
                expected.to_digit(16).unwrap(),
                "{}: k_{j}",
                case["case"]
            );
        }
    });
}

#[test]
fn estimates_match_fixture() {
    arithmetic_cases(|case, constants| {
        let question = question(&vector(&case["question"]), constants).unwrap();
        let code = unhex::<CODE_BYTES>(case["code"].as_str().unwrap());
        assert_eq!(
            estimate(&question, &code, constants).unwrap().to_bits(),
            bits(&case["estimate"]),
            "{}",
            case["case"],
        );
    });
}

#[test]
fn absolute_value_clears_sign() {
    for case in fixture()["abs"].as_array().unwrap() {
        assert_eq!(
            abs(f64::from_bits(bits(&case["input"]))).to_bits(),
            bits(&case["output"])
        );
    }
}

#[test]
fn extrema_keep_first_tie() {
    for case in fixture()["extrema"].as_array().unwrap() {
        let input: Vec<_> = case["input"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| f64::from_bits(bits(value)))
            .collect();
        let (low, high) = extrema(&input);
        assert_eq!(low.to_bits(), bits(&case["low"]));
        assert_eq!(high.to_bits(), bits(&case["high"]));
    }
}

#[test]
fn pinned_constants_match_sha256() {
    assert_eq!(
        jsr_record::checksum(B8_CENTRE_BYTES),
        unhex::<32>(B8_CENTRE_SHA256),
        "b8-centre.f64"
    );
    assert_eq!(
        jsr_record::checksum(B8_ROTATION_BYTES),
        unhex::<32>(B8_ROTATION_SHA256),
        "b8-rotation.f64"
    );
}

#[test]
fn contiguous_projection_preserves_the_bits_of_each_increasing_row_sum() {
    fn reference(
        values: &[f64; DIMENSIONS],
        coefficient: impl Fn(usize, usize) -> f64,
    ) -> [u64; DIMENSIONS] {
        std::array::from_fn(|column| {
            let mut answer = 0.0;
            for (row, &value) in values.iter().enumerate() {
                let product = value * coefficient(row, column);
                answer += product;
            }
            answer.to_bits()
        })
    }
    let input = |pattern: u32| {
        std::array::from_fn(|row| {
            let n = row as u32;
            match (n + pattern) % 17 {
                0 => -0.0,
                1 => f64::from_bits(1),
                2 => -f64::from_bits(3),
                3 => 1.0,
                4 => -1.0,
                _ => {
                    let bits = (n + pattern * 173).wrapping_mul(2_960_901_217);
                    f64::from(bits as i32) / f64::from(i32::MAX)
                }
            }
        })
    };
    let file = B8_ROTATION_BYTES.as_chunks::<8>().0;
    let owned = Constants::from_le_bytes(B8_CENTRE_BYTES, B8_ROTATION_BYTES).unwrap();
    let pinned = b8().unwrap();
    for pattern in 0..32 {
        let values = input(pattern);
        let expect = reference(&values, |row, column| {
            f64::from_le_bytes(file[row * DIMENSIONS + column])
        });
        assert_eq!(project(&values, &pinned.rotation).map(f64::to_bits), expect);
        assert_eq!(project(&values, &owned.rotation).map(f64::to_bits), expect);
    }
}
