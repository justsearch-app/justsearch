//! Only the named Codex server is ours. Comments, dotted keys and unrelated tables belong to the user.
use super::{Action, Edit, State};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, Value};
pub(super) fn edit(
    src: &str,
    exe: &str,
    action: Action,
    new: Option<&str>,
) -> Result<Edit, &'static str> {
    let issue = "The Codex TOML is damaged, ambiguous or cannot keep its layout; the assistant’s settings file was not changed.";
    let crlf = src.contains("\r\n");
    let lf = src.replace("\r\n", "\n");
    if crlf && lf.replace('\n', "\r\n") != src {
        return Err(issue);
    }
    let mut doc = lf.parse::<DocumentMut>().map_err(|_| issue)?;
    if doc.to_string() != lf {
        return Err(issue);
    }
    let table = doc
        .get("mcp_servers")
        .map(|v| v.as_table_like().ok_or(issue))
        .transpose()?;
    let found = table.and_then(|t| t.get("justsearch"));
    let (state, instance) = if let Some(row) = found {
        let entry = row
            .as_table_like()
            .filter(|t| t.len() == 2 && t.get("command").and_then(Item::as_str) == Some(exe));
        let args = entry
            .and_then(|t| t.get("args"))
            .and_then(Item::as_array)
            .and_then(|a| a.iter().map(Value::as_str).collect::<Option<Vec<_>>>());
        args.map_or((State::Conflict, None), |v| {
            super::recognise(super::Client::Codex, &v)
        })
    } else {
        (State::Available, None)
    };
    match (state, action) {
        (State::Available, Action::Connect) => {
            if !doc.contains_key("mcp_servers") {
                doc.insert("mcp_servers", Item::Table(Table::new()));
            }
            let map = doc
                .get_mut("mcp_servers")
                .and_then(Item::as_table_like_mut)
                .ok_or(issue)?;
            let mut args = Array::new();
            for v in super::role_arguments(super::Client::Codex, new) {
                args.push(v);
            }
            let mut row = InlineTable::new();
            row.insert("command", Value::from(exe));
            row.insert("args", Value::Array(args));
            map.insert("justsearch", Item::Value(Value::InlineTable(row)));
        }
        (State::Connected | State::Manual, Action::Disconnect) => {
            doc.get_mut("mcp_servers")
                .and_then(Item::as_table_like_mut)
                .ok_or(issue)?
                .remove("justsearch");
        }
        _ => {
            return Ok(Edit {
                state,
                text: None,
                instance,
            });
        }
    }
    let text = doc.to_string();
    Ok(Edit {
        state,
        instance,
        text: Some(if crlf {
            text.replace('\n', "\r\n")
        } else {
            text
        }),
    })
}
