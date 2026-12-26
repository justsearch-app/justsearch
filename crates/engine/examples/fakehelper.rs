//! Hostile helper modes for the engine's process-boundary checks; never used by the product.
use jsr_engine::{Bounds, helper::Answer};
use std::io::{Read, Write};
#[global_allocator]
static ALLOCATOR: cap::Cap<std::alloc::System> = cap::Cap::new(std::alloc::System, usize::MAX);
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut bounds = Bounds::default();
    for a in std::env::args_os().skip(2) {
        bounds.set(a.to_str().ok_or("bound is not text")?)?;
    }
    let ms = bounds.ms;
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(ms));
        std::process::exit(124);
    });
    ALLOCATOR
        .set_limit(bounds.memory_bytes)
        .map_err(|_| "memory bound")?;
    let mut bytes = Vec::new();
    std::io::stdin()
        .take(bounds.file_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;
    let line = bytes.split(|b| *b == b'\n').next().unwrap_or(&bytes);
    let command = String::from_utf8_lossy(line);
    let answer = Answer {
        parts: vec![
            ("outcome".into(), b"full".to_vec()),
            ("text".into(), bytes.clone()),
        ],
    };
    let mut out = std::io::stdout().lock();
    if let Some(mode) = command.strip_prefix("#!fake ") {
        match mode {
            "crash" => std::process::exit(17),
            "hang" => loop {
                std::thread::park();
            },
            "memory" => {
                let mut chunks = Vec::new();
                loop {
                    chunks.push(vec![0u8; 1 << 20]);
                    std::hint::black_box(&chunks);
                }
            }
            "too-much" => loop {
                out.write_all(&[b'x'; 8192])?;
            },
            "malformed" => {
                out.write_all(b"not parts")?;
                return Ok(());
            }
            "incomplete" => {
                out.write_all(b"\x07outcome\x04\x00\x00")?;
                return Ok(());
            }
            "extra" => {
                out.write_all(&answer.wire()?)?;
                out.write_all(b"extra")?;
                return Ok(());
            }
            s if s.starts_with("once ") => {
                let name = s.strip_prefix("once ").ok_or("once name")?;
                if !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                {
                    return Err("unsafe state name".into());
                }
                let root = std::env::var_os("FAKEHELPER_STATE").ok_or("state folder")?;
                let path = std::path::PathBuf::from(root).join(name);
                match std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path)
                {
                    Ok(_) => std::process::exit(18),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e.into()),
                }
            }
            _ => return Err("unknown fake mode".into()),
        }
    }
    out.write_all(&answer.wire()?)?;
    Ok(())
}
