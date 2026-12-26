use std::{
    collections::{HashMap, HashSet},
    fmt,
};

use serde::de::{
    Deserialize, DeserializeSeed, Deserializer, Error as _, IgnoredAny, MapAccess, SeqAccess,
    Visitor,
};
use serde_json::{Value, json};

#[derive(serde::Deserialize)]
pub(super) struct Spec {
    #[serde(deserialize_with = "added_tokens")]
    pub(super) added_tokens: Vec<AddedToken>,
    #[serde(deserialize_with = "model")]
    pub(super) model: Model,
    #[serde(flatten, deserialize_with = "pipeline_settings")]
    _settings: (),
}

#[derive(serde::Deserialize)]
pub(super) struct AddedToken {
    #[serde(deserialize_with = "added_token_id")]
    pub(super) id: u32,
    #[serde(deserialize_with = "added_token_content")]
    pub(super) content: String,
    #[serde(flatten, deserialize_with = "added_token_flags")]
    _flags: (),
}

#[derive(serde::Deserialize)]
pub(super) struct Model {
    #[serde(deserialize_with = "vocab")]
    pub(super) vocab: HashMap<String, u32>,
    #[serde(deserialize_with = "merges")]
    pub(super) merges: Vec<[String; 2]>,
    #[serde(flatten, deserialize_with = "model_settings")]
    _settings: (),
}

fn added_tokens<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<AddedToken>, D::Error> {
    named("added_tokens", input)
}

fn added_token_id<'de, D: Deserializer<'de>>(input: D) -> Result<u32, D::Error> {
    named("id", input)
}

fn added_token_content<'de, D: Deserializer<'de>>(input: D) -> Result<String, D::Error> {
    named("content", input)
}

fn model<'de, D: Deserializer<'de>>(input: D) -> Result<Model, D::Error> {
    named("model", input)
}

fn vocab<'de, D: Deserializer<'de>>(input: D) -> Result<HashMap<String, u32>, D::Error> {
    struct Vocab;

    impl<'de> Visitor<'de> for Vocab {
        type Value = HashMap<String, u32>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("an object mapping tokens to unsigned IDs")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Self::Value, A::Error> {
            let mut vocab = HashMap::new();
            while let Some((token, id)) = entries.next_entry()? {
                if vocab.insert(token, id).is_some() {
                    return Err(A::Error::custom("duplicate vocabulary token"));
                }
            }
            Ok(vocab)
        }
    }

    input
        .deserialize_map(Vocab)
        .map_err(|error| D::Error::custom(format_args!("vocab: {error}")))
}

fn merges<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<[String; 2]>, D::Error> {
    named("merges", input)
}

fn named<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    field: &str,
    input: D,
) -> Result<T, D::Error> {
    T::deserialize(input).map_err(|error| D::Error::custom(format_args!("{field}: {error}")))
}

fn pipeline_settings<'de, D: Deserializer<'de>>(input: D) -> Result<(), D::Error> {
    let expected = json!({
        "version": "1.0",
        "truncation": {
            "direction": "Right", "max_length": 8192, "strategy": "LongestFirst", "stride": 0
        },
        "padding": {
            "strategy": "BatchLongest", "direction": "Right", "pad_to_multiple_of": null,
            "pad_id": 0, "pad_type_id": 0, "pad_token": "<pad>"
        },
        "normalizer": {"type": "Replace", "pattern": {"String": " "}, "content": "▁"},
        "pre_tokenizer": {
            "type": "Metaspace", "replacement": "▁", "prepend_scheme": "always", "split": true
        },
        "post_processor": {
            "type": "TemplateProcessing",
            "single": [
                {"SpecialToken": {"id": "<bos>", "type_id": 0}},
                {"Sequence": {"id": "A", "type_id": 0}},
                {"SpecialToken": {"id": "<eos>", "type_id": 0}}
            ],
            "pair": [
                {"SpecialToken": {"id": "<bos>", "type_id": 0}},
                {"Sequence": {"id": "A", "type_id": 0}},
                {"SpecialToken": {"id": "<eos>", "type_id": 0}},
                {"Sequence": {"id": "B", "type_id": 0}},
                {"SpecialToken": {"id": "<eos>", "type_id": 0}}
            ],
            "special_tokens": {
                "<bos>": {"id": "<bos>", "ids": [2], "tokens": ["<bos>"]},
                "<eos>": {"id": "<eos>", "ids": [1], "tokens": ["<eos>"]}
            }
        },
        "decoder": {
            "type": "Sequence",
            "decoders": [
                {"type": "Replace", "pattern": {"String": "▁"}, "content": " "},
                {"type": "ByteFallback"},
                {"type": "Fuse"}
            ]
        }
    });
    Settings {
        expected: &expected,
        flags: false,
    }
    .deserialize(input)
    .map_err(|error| D::Error::custom(format_args!("tokenizer settings: {error}")))
}

fn model_settings<'de, D: Deserializer<'de>>(input: D) -> Result<(), D::Error> {
    let expected = json!({
        "type": "BPE", "dropout": null, "unk_token": "<unk>", "continuing_subword_prefix": null,
        "end_of_word_suffix": null, "fuse_unk": true, "byte_fallback": true, "ignore_merges": false
    });
    Settings {
        expected: &expected,
        flags: false,
    }
    .deserialize(input)
}

fn added_token_flags<'de, D: Deserializer<'de>>(input: D) -> Result<(), D::Error> {
    // The flags vary per entry. Encoding sends literal added tokens through BPE.
    let expected = json!({
        "single_word": false, "lstrip": false, "rstrip": false, "normalized": false, "special": false
    });
    Settings {
        expected: &expected,
        flags: true,
    }
    .deserialize(input)
}

// Check the small settings objects as serde visits them so duplicate keys are visible.
// The vocabulary and ranked merges are read separately into their typed tables.
#[derive(Clone, Copy)]
struct Settings<'a> {
    expected: &'a Value,
    flags: bool,
}

impl<'de> DeserializeSeed<'de> for Settings<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, input: D) -> Result<(), D::Error> {
        match self.expected {
            Value::Object(_) => input.deserialize_map(self),
            Value::Array(_) => input.deserialize_seq(self),
            Value::Bool(_) if self.flags => bool::deserialize(input).map(|_| ()),
            expected => {
                if Value::deserialize(input)? != *expected {
                    return Err(D::Error::custom(format_args!("expected {expected}")));
                }
                Ok(())
            }
        }
    }
}

impl<'de> Visitor<'de> for Settings<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.expected.is_array() {
            f.write_str("a B8 settings array")
        } else {
            f.write_str("a B8 settings object")
        }
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<(), A::Error> {
        let fields = self
            .expected
            .as_object()
            .ok_or_else(|| A::Error::custom("expected object"))?;
        let mut missing: HashSet<_> = fields.keys().map(String::as_str).collect();
        while let Some(field) = entries.next_key::<String>()? {
            if !missing.remove(field.as_str()) {
                return Err(A::Error::custom(format_args!(
                    "unexpected or repeated field {field}"
                )));
            }
            let expected = &fields[&field];
            entries
                .next_value_seed(Self { expected, ..self })
                .map_err(|error| A::Error::custom(format_args!("{field}: {error}")))?;
        }
        if let Some(field) = fields.keys().find(|field| missing.contains(field.as_str())) {
            return Err(A::Error::custom(format_args!("{field}: missing field")));
        }
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut entries: A) -> Result<(), A::Error> {
        let items = self
            .expected
            .as_array()
            .ok_or_else(|| A::Error::custom("expected array"))?;
        for (index, expected) in items.iter().enumerate() {
            entries
                .next_element_seed(Self { expected, ..self })
                .map_err(|error| A::Error::custom(format_args!("[{index}]: {error}")))?
                .ok_or_else(|| A::Error::custom(format_args!("[{index}]: missing item")))?;
        }
        if entries.next_element::<IgnoredAny>()?.is_some() {
            return Err(A::Error::custom(format_args!(
                "[{}]: unexpected item",
                items.len()
            )));
        }
        Ok(())
    }
}
