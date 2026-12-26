//! Change one field in the documented JSON config without serialising somebody else's values.
use super::{Action, Client, Edit, State};
use serde::de::DeserializeOwned;
use serde_json::{Value, json, value::RawValue};
use std::{collections::BTreeSet, path::Path};

struct Field {
    name: String,
    from: usize,
    value: std::ops::Range<usize>,
}
struct Fields {
    entries: Vec<Field>,
    close: usize,
}
fn white(src: &[u8], mut at: usize) -> usize {
    while src.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}
fn item<T: DeserializeOwned>(src: &str, at: usize) -> Option<(T, usize)> {
    let mut s = serde_json::Deserializer::from_str(src.get(at..)?).into_iter::<T>();
    let v = s.next()?.ok()?;
    Some((v, at + s.byte_offset()))
}
impl Fields {
    fn parse(src: &str) -> Option<Self> {
        let b = src.as_bytes();
        let start = white(b, 0);
        if b.get(start) != Some(&b'{') {
            return None;
        }
        let mut i = white(b, start + 1);
        let mut entries = vec![];
        let mut names = BTreeSet::new();
        if b.get(i) != Some(&b'}') {
            loop {
                let from = i;
                let (name, end) = item::<String>(src, i)?;
                if !names.insert(name.clone()) {
                    return None;
                }
                let colon = white(b, end);
                if b.get(colon) != Some(&b':') {
                    return None;
                }
                let start = white(b, colon + 1);
                let (_, end) = item::<Box<RawValue>>(src, start)?;
                entries.push(Field {
                    name,
                    from,
                    value: start..end,
                });
                i = white(b, end);
                match b.get(i) {
                    Some(b',') => i = white(b, i + 1),
                    Some(b'}') => break,
                    _ => return None,
                }
            }
        }
        (white(b, i + 1) == b.len() && b.get(i) == Some(&b'}'))
            .then_some(Self { entries, close: i })
    }
    fn find(&self, key: &str) -> Option<&Field> {
        self.entries.iter().find(|f| f.name == key)
    }
    fn add(&self, src: &str, key: &str, value: &str) -> String {
        let mut out = src.to_owned();
        let comma = if self.entries.is_empty() { "" } else { "," };
        let at = self
            .entries
            .last()
            .map_or(self.close, |field| field.value.end);
        out.insert_str(at, &format!(r#"{comma}"{key}":{value}"#));
        out
    }
    fn drop(&self, src: &str, key: &str) -> Option<String> {
        let i = self.entries.iter().position(|f| f.name == key)?;
        let f = &self.entries[i];
        let range = if let Some(next) = self.entries.get(i + 1) {
            f.from..next.from
        } else if i > 0 {
            self.entries[i - 1].value.end..f.value.end
        } else {
            f.from..f.value.end
        };
        let mut out = src.to_owned();
        out.replace_range(range, "");
        Some(out)
    }
}
/// Where this person keeps settings and data, if not in the usual places. Claude Desktop hands a
/// program it starts none of its own surroundings but the home, and the index would not be found.
const PLACES: [&str; 3] = ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME"];
fn places() -> Value {
    let set = PLACES.into_iter().filter_map(|key| {
        let value = std::env::var(key).ok()?;
        Path::new(&value)
            .is_absolute()
            .then(|| (key.to_owned(), Value::String(value)))
    });
    if jsr_engine::plant("desktop-connection-forgets-places") {
        return json!({});
    }
    Value::Object(set.collect())
}
fn only_places(env: &Value) -> bool {
    env.as_object().is_some_and(|all| {
        all.iter().all(|(key, value)| {
            PLACES.contains(&key.as_str())
                && value.as_str().is_some_and(|at| Path::new(at).is_absolute())
        })
    })
}
/// Copilot CLI offers its model only the tools its entry names. All of ours: naming some of them
/// once kept `gather` and `show` from it.
fn copilot_tools() -> Value {
    if jsr_engine::plant("copilot-gets-three-tools") {
        return json!(EARLIER_COPILOT_TOOLS);
    }
    json!(["*"])
}
/// What an entry named before there were more. Still ours, so it can be taken out.
const EARLIER_COPILOT_TOOLS: [&str; 3] = ["search", "read", "state"];
pub(super) fn edit(
    client: Client,
    src: &str,
    exe: &str,
    action: Action,
    new: Option<&str>,
) -> Result<Edit, &'static str> {
    let issue = "The assistant's user settings are damaged or ambiguous; the assistant’s settings file was not changed.";
    let obj = Fields::parse(src).ok_or(issue)?;
    let fields = obj.find("mcpServers");
    let base = fields.map_or("{}", |f| &src[f.value.clone()]);
    let servers = Fields::parse(base).ok_or(issue)?;
    let args = super::role_arguments(client, new);
    let our = match client {
        Client::Claude => json!({"type":"stdio","command":exe,"args":args,"env":{}}),
        Client::ClaudeDesktop => {
            json!({"type":"stdio","command":exe,"args":args,"env":places()})
        }
        Client::Copilot => {
            json!({"type":"local","command":exe,"args":args,"env":{},"tools":copilot_tools()})
        }
        Client::Codex => return Err(issue),
    };
    let current = servers.find("justsearch");
    let mut instance = None;
    let state = if let Some(f) = current {
        let matching = &base[f.value.clone()];
        let body = Fields::parse(matching).ok_or(issue)?;
        let existing: Value = serde_json::from_str(matching).map_err(|_| issue)?;
        let mut norm = existing;
        if let Some(o) = norm.as_object_mut() {
            if !o.contains_key("env") {
                o.insert("env".into(), json!({}));
            }
            if !o.contains_key("type") {
                o.insert("type".into(), our["type"].clone());
            }
        }
        let saved = norm
            .get("args")
            .and_then(Value::as_array)
            .and_then(|v| v.iter().map(Value::as_str).collect::<Option<Vec<_>>>());
        let Some(saved) = saved else {
            return Ok(Edit {
                state: State::Conflict,
                text: None,
                instance: None,
            });
        };
        let (kind, token) = super::recognise(client, &saved);
        let mut expected = our.clone();
        expected["args"] = norm["args"].clone();
        if client == Client::ClaudeDesktop && only_places(&norm["env"]) {
            expected["env"] = norm["env"].clone();
        }
        if client == Client::Copilot
            && norm["tools"] == json!(EARLIER_COPILOT_TOOLS)
            && !jsr_engine::plant("copilot-earlier-entry-unknown")
        {
            expected["tools"] = norm["tools"].clone();
        }
        if !body.entries.is_empty() && norm == expected {
            instance = token;
            kind
        } else {
            State::Conflict
        }
    } else {
        State::Available
    };
    let next = match (state, action) {
        (State::Available, Action::Connect) => {
            Some(servers.add(base, "justsearch", &our.to_string()))
        }
        (State::Connected | State::Manual, Action::Disconnect) => servers.drop(base, "justsearch"),
        _ => None,
    };
    let text = next.map(|changed| {
        if let Some(f) = fields {
            let mut all = src.to_owned();
            all.replace_range(f.value.clone(), &changed);
            all
        } else {
            obj.add(src, "mcpServers", &changed)
        }
    });
    Ok(Edit {
        state,
        text,
        instance,
    })
}
