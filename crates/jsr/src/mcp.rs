//! The assistant role's line transport and protocol envelopes.
mod arranged;
mod files;
mod gathered;
pub(crate) mod output;
mod tools;

use jsr_engine::{Result, plant};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    io::{self, BufRead, Write},
};

const CURRENT: &str = "2026-07-28";
const LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CLIENT_KEY: &str = "io.modelcontextprotocol/clientInfo";
const MAX_LINE_BYTES: usize = 1 << 20;
pub(super) const USAGE: &str = "mcp";
/// What an assistant reads before it knows any tool: some see only this and the tools' names until
/// they look one up. The same words for everybody, as connecting sends nothing of the person's.
const INTRODUCTION: &str = "JustSearch searches the files in the folders this person chose on their computer: documents, scans, photos, mail and spreadsheets, already read, so their text is found at once. Use it first, before shell commands or opening files one by one, when their own files may hold the answer, or when they want files found, collected, sorted by date or shown. search finds a fact or a file, gather lists everything about a client, person, project or topic, show puts files in front of them. For source code, and for files already named or open, use your own tools.";

pub(super) fn command(args: &[OsString]) -> Result<u8> {
    if args.iter().any(|a| crate::personal::model_path(a)) {
        return Err(crate::usage(crate::personal::MODEL_USAGE));
    }
    let managed = crate::assistants::Managed::from_args(args)?;
    if plant("mcp-logs-to-stdout") {
        println!("starting the assistant role");
    }
    match serve(
        io::stdin().lock(),
        io::stdout().lock(),
        tools::Tools::new(),
        managed.as_ref(),
    ) {
        Ok(()) => Ok(0),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(0),
        Err(error) => Err(error.into()),
    }
}

fn serve(
    mut input: impl BufRead,
    mut out: impl Write,
    mut tools: tools::Tools,
    managed: Option<&crate::assistants::Managed>,
) -> io::Result<()> {
    let mut line = Vec::new();
    while let Some(oversized) = message_line(&mut input, &mut line)? {
        let reply = if oversized {
            Some(error(&Value::Null, -32700, "message exceeds 1 MiB", None))
        } else if line.iter().all(u8::is_ascii_whitespace) {
            None
        } else {
            match serde_json::from_slice::<Value>(&line) {
                Ok(message)
                    if message
                        .get("method")
                        .and_then(Value::as_str)
                        .is_some_and(|m| m.starts_with("tools/"))
                        && managed.is_some_and(|m| !m.approved()) =>
                {
                    Some(error(
                        message.get("id").unwrap_or(&Value::Null),
                        -32001,
                        "JustSearch was disconnected. No index data was read for this request.",
                        None,
                    ))
                }
                Ok(message) => {
                    if message["method"] == "tools/call"
                        && let Some(managed) = managed
                    {
                        managed.note_use();
                    }
                    handle(&message, &mut tools)
                }
                Err(_) => Some(error(&Value::Null, -32700, "parse error", None)),
            }
        };
        if let Some(reply) = reply {
            serde_json::to_writer(&mut out, &reply)?;
            out.write_all(b"\n")?;
            out.flush()?;
        }
    }
    Ok(())
}

/// Keep memory bounded, consuming the whole line even when it will be refused.
fn message_line(input: &mut impl BufRead, line: &mut Vec<u8>) -> io::Result<Option<bool>> {
    line.clear();
    let mut oversized = false;
    loop {
        let bytes = input.fill_buf()?;
        if bytes.is_empty() {
            return Ok((oversized || !line.is_empty()).then_some(oversized));
        }
        let newline = bytes.iter().position(|&b| b == b'\n');
        let end = newline.unwrap_or(bytes.len());
        oversized |= end > MAX_LINE_BYTES - line.len();
        if !oversized {
            line.extend_from_slice(&bytes[..end]);
        }
        input.consume(end + usize::from(newline.is_some()));
        if newline.is_some() {
            return Ok(Some(oversized));
        }
    }
}

fn versions() -> impl Iterator<Item = &'static str> {
    std::iter::once(CURRENT).chain(LEGACY)
}

fn error(id: &Value, code: i32, message: &str, data: Option<Value>) -> Value {
    let mut reply = json!({"code": code, "message": message});
    if let Some(data) = data {
        reply["data"] = data;
    }
    json!({"jsonrpc": "2.0", "id": id, "error": reply})
}

/// The name a person knows the program by.
fn client(name: &str) -> String {
    let low = name.to_ascii_lowercase();
    for (part, known) in [
        ("claude", "Claude"),
        ("codex", "Codex"),
        ("chatgpt", "ChatGPT"),
        ("copilot", "Copilot"),
        ("gemini", "Gemini"),
    ] {
        if low.contains(part) {
            return known.into();
        }
    }
    name.trim().into()
}

fn handle(message: &Value, tools: &mut tools::Tools) -> Option<Value> {
    let id = message.get("id").unwrap_or(&Value::Null);
    let valid_id = id.is_null() || id.is_string() || id.is_i64() || id.is_u64();
    let method = message["method"].as_str();
    if message["jsonrpc"] != "2.0" || method.is_none() || !valid_id {
        return Some(error(&Value::Null, -32600, "invalid request", None));
    }
    message.get("id")?;
    let params = &message["params"];
    if !params.is_null() && !params.is_object() {
        return Some(error(id, -32602, "params must be an object", None));
    }
    let version = params["_meta"].get(VERSION_KEY);
    if let Some(requested) = version
        && requested != CURRENT
    {
        let supported: Vec<_> = versions().collect();
        return Some(error(
            id,
            -32022,
            "unsupported protocol version",
            Some(json!({"supported": supported, "requested": requested})),
        ));
    }
    let current = version.is_some();
    // Named once in the older protocols, and with each request in the newest.
    let own = params["_meta"]
        .get(CLIENT_KEY)
        .unwrap_or(&params["clientInfo"]);
    if let Some(name) = own["title"].as_str().or(own["name"].as_str()) {
        tools.client = client(name);
    }
    let server = json!({"name": "justsearch", "version": env!("CARGO_PKG_VERSION")});
    let mut result = match method? {
        "initialize" => {
            let want = params["protocolVersion"].as_str();
            let version = LEGACY
                .iter()
                .find(|&&v| Some(v) == want)
                .unwrap_or(&LEGACY[0]);
            json!({
                "protocolVersion": version, "capabilities": {"tools": {}}, "serverInfo": server,
                "instructions": INTRODUCTION,
            })
        }
        "ping" => json!({}),
        "server/discover" => {
            let supported: Vec<_> = versions().collect();
            json!({
                "supportedVersions": supported, "capabilities": {"tools": {}},
                "instructions": INTRODUCTION,
                "_meta": {"io.modelcontextprotocol/serverInfo": server},
                "ttlMs": 0, "cacheScope": "private",
            })
        }
        "tools/list" => {
            let mut list = json!({"tools": tools::schemas()});
            if current {
                list["ttlMs"] = json!(0);
                list["cacheScope"] = json!("private");
            }
            list
        }
        "tools/call" => {
            let Some(name) = params["name"].as_str().and_then(tools::Tool::named) else {
                return Some(error(id, -32602, "unknown tool", None));
            };
            let (mut text, failed) = tools.call(name, params.get("arguments"));
            if plant("mcp-oversized-result") {
                text = "x".repeat(60_000);
            }
            let mut result = json!({"content": [{"type": "text", "text": text}]});
            if failed {
                result["isError"] = json!(true);
            }
            result
        }
        _ => {
            if plant("mcp-exits-on-unknown-method") {
                std::process::exit(1);
            }
            return Some(error(id, -32601, "method not found", None));
        }
    };
    if plant("mcp-greets-without-introduction")
        && let Some(result) = result.as_object_mut()
    {
        result.remove("instructions");
    }
    if current {
        result["resultType"] = json!("complete");
    }
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}
