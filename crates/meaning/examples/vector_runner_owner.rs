//! JSON-lines entry into the same vector exchanges used by the meaning stage.
use jsr_meaning::{ExchangeError, VectorRunner};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    io::{BufRead, Write},
    time::{Duration, Instant},
};

fn duration(input: &Value, key: &str) -> Result<Duration, String> {
    input[key]
        .as_u64()
        .filter(|&n| n > 0)
        .map(Duration::from_millis)
        .ok_or_else(|| format!("expected positive milliseconds in {key}"))
}

fn exchange_failure(error: ExchangeError, start: bool) -> Value {
    let outcome = match error {
        ExchangeError::Timeout => "timeout",
        ExchangeError::Refused(_) if start => "unavailable",
        ExchangeError::Refused(_) => "request_failure",
        _ => "died",
    };
    let reason = match error {
        ExchangeError::Refused(reason) => reason,
        _ => error.to_string(),
    };
    json!({"outcome": outcome, "reason": reason})
}

fn hex(bytes: impl IntoIterator<Item = u8>) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let bytes = bytes.into_iter();
    let mut hex = String::with_capacity(bytes.size_hint().0 * 2);
    for value in bytes {
        hex.push(char::from(DIGITS[usize::from(value >> 4)]));
        hex.push(char::from(DIGITS[usize::from(value & 15)]));
    }
    hex
}

fn run() -> Result<(), String> {
    let mut active = None::<VectorRunner>;
    let mut survived = false;
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let start = Instant::now();
        let result = (|| -> Result<Value, String> {
            let input: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
            Ok(match input["op"].as_str() {
                Some("start") if active.is_some() || survived => {
                    json!({"outcome":"unavailable", "reason":"a runner is already active or survived cleanup"})
                }
                Some("start") => {
                    let argv = input["argv"]
                        .as_array()
                        .ok_or("expected argv array")?
                        .iter()
                        .map(|arg| {
                            arg.as_str()
                                .map(OsString::from)
                                .ok_or("runner argv must be strings")
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    match VectorRunner::start(
                        &argv,
                        duration(&input, "startup_ms")?,
                        duration(&input, "request_ms")?,
                        duration(&input, "close_ms")?,
                    ) {
                        // A startup failure frame (kind 1) comes back as the first frame:
                        // the stage reads its reason later; this entry reports it as the
                        // start's outcome and ends the runner.
                        Ok((runner, ready)) if ready.first() == Some(&1) => {
                            let closing = runner.close(true);
                            survived = closing
                                .as_ref()
                                .is_some_and(|closing| closing.status.is_none());
                            if let Some(reason) = closing.and_then(|closing| closing.error) {
                                eprintln!("{reason}");
                            }
                            let reason = String::from_utf8_lossy(&ready[1..]).into_owned();
                            json!({"outcome": "unavailable", "reason": reason})
                        }
                        Ok((runner, ready)) => {
                            active = Some(runner);
                            json!({"outcome": "ready", "frame": hex(ready)})
                        }
                        Err(error) => {
                            survived = error
                                .closing
                                .as_ref()
                                .is_some_and(|closing| closing.status.is_none());
                            if let Some(reason) = error.closing.and_then(|closing| closing.error) {
                                eprintln!("{reason}");
                            }
                            exchange_failure(error.error, true)
                        }
                    }
                }
                Some("vectors" | "confirm") => {
                    let passages = if input["op"] == "confirm" {
                        Vec::new()
                    } else {
                        input["passages"]
                            .as_array()
                            .ok_or("expected passages array")?
                            .iter()
                            .map(|p| p.as_str().ok_or("passages must be strings"))
                            .collect::<Result<Vec<_>, _>>()?
                    };
                    match active
                        .as_mut()
                        .ok_or(ExchangeError::Died)
                        .and_then(|runner| runner.vectors(&passages))
                    {
                        Ok(vectors) => {
                            let vectors = vectors
                                .into_iter()
                                .map(|vector| {
                                    let bytes =
                                        hex(vector.numbers.into_iter().flat_map(f32::to_le_bytes));
                                    json!({"count": vector.tokens, "vector": bytes})
                                })
                                .collect::<Vec<_>>();
                            json!({"outcome": "vectors", "vectors": vectors})
                        }
                        Err(error) => {
                            if let Some(closing) = active.take().and_then(|r| r.close(true)) {
                                survived = closing.status.is_none();
                                if let Some(reason) = closing.error {
                                    eprintln!("{reason}");
                                }
                            }
                            exchange_failure(error, false)
                        }
                    }
                }
                Some("close") => match active.take().and_then(|runner| runner.close(false)) {
                    Some(closed) if closed.status.is_none() => {
                        survived = true;
                        json!({"outcome":"close_unreaped", "reason":closed.error, "pid":closed.pid})
                    }
                    Some(closed) if closed.error.is_some() => {
                        json!({"outcome":"close_error", "reason":closed.error})
                    }
                    Some(closed) if closed.violation => {
                        json!({"outcome":"close_error", "reason":"unsolicited or malformed output at closing"})
                    }
                    Some(closed) if closed.killed => {
                        json!({"outcome":"close_timeout", "reason":"runner needed a kill at closing"})
                    }
                    Some(closed) if closed.status.is_some_and(|s| !s.success()) => {
                        json!({"outcome":"close_error", "reason":"runner exited unsuccessfully at closing"})
                    }
                    _ => json!({"outcome":"closed"}),
                },
                _ => return Err("unknown vector owner operation".into()),
            })
        })();
        let mut output = result.unwrap_or_else(|reason| json!({"outcome":"died", "reason":reason}));
        output["elapsed_ms"] = json!(start.elapsed().as_secs_f64() * 1000.0);
        println!("{output}");
        std::io::stdout().flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
