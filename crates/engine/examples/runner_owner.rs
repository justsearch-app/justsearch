//! JSON-lines check entry into recognition's page owner and its shared runner transport.
use jsr_scans::runner::{PageResult, Runner};
use serde_json::{Value, json};
use std::{
    io::{BufRead, Write},
    time::Duration,
};
fn number(v: &Value, name: &str) -> Result<u64, String> {
    v[name]
        .as_u64()
        .ok_or_else(|| format!("missing number {name}"))
}
fn caller_error(_owner: Runner) -> Result<(), String> {
    Err("test caller failed between pages".into())
}
fn run() -> Result<(), String> {
    let mut owner: Option<Runner> = None;
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        let result = match v["op"].as_str().ok_or("missing op")? {
            "configure" => {
                let argv = v["runner_argv"]
                    .as_array()
                    .ok_or("missing runner argv")?
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .map(std::ffi::OsString::from)
                            .ok_or("runner argv must be strings")
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                owner = Some(Runner::new(
                    argv,
                    Duration::from_millis(number(&v, "deadline_ms")?),
                    usize::try_from(number(&v, "pixel_ceiling")?)
                        .map_err(|_| "pixel ceiling overflow")?,
                )?);
                json!({"configured": true})
            }
            "page" => {
                let path = v["gray8"].as_str().ok_or("missing gray8")?;
                let pixels = std::fs::read(path).map_err(|e| e.to_string())?;
                let result = owner.as_mut().ok_or("owner not configured")?.recognize(
                    u32::try_from(number(&v, "width")?).map_err(|_| "width overflow")?,
                    u32::try_from(number(&v, "height")?).map_err(|_| "height overflow")?,
                    &pixels,
                )?;
                match result {
                    PageResult::Lines(lines) => {
                        json!({"status":"lines", "lines":lines.iter().map(|l|
                        json!({"text":l.text,"corners":l.corners,"confidence":l.confidence})).collect::<Vec<_>>()})
                    }
                    PageResult::Timeout => json!({"status":"time-out"}),
                    PageResult::Stopped => json!({"status":"stopped"}),
                    PageResult::Died => json!({"status":"died"}),
                    PageResult::Unavailable(reason) => {
                        json!({"status":"unavailable","reason":reason})
                    }
                }
            }
            "close" => {
                if let Some(mut runner) = owner.take() {
                    runner.close()?;
                }
                json!({"closed":true})
            }
            "drop" => {
                drop(owner.take());
                json!({"closed":true})
            }
            "caller-error" => {
                let runner = owner.take().ok_or("owner not configured")?;
                if caller_error(runner).is_ok() {
                    return Err("test caller error did not occur".into());
                }
                json!({"closed":true})
            }
            "unwind" => {
                let runner = owner.take().ok_or("owner not configured")?;
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                    let _owner = runner;
                    std::panic::resume_unwind(Box::new("test caller unwinds through runner"));
                }));
                if result.is_ok() {
                    return Err("test caller did not unwind".into());
                }
                json!({"closed":true})
            }
            op => return Err(format!("unknown owner check operation {op}")),
        };
        println!("{result}");
        std::io::stdout().flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
