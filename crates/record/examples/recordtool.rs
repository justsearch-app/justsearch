use jsr_record::{DEFAULT_BOUND, RecordFile, checksum};
use std::{
    fs::OpenOptions,
    io::{Read, Write},
    process::ExitCode,
};
fn hex(b: &[u8]) -> String {
    if b.is_empty() {
        return "-".into();
    }
    b.iter().map(|v| format!("{v:02x}")).collect()
}
fn run() -> Result<u8, Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() < 3 {
        return Err("usage: recordtool read FILE | copy FILE NEW".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&args[2])?
        .take(1024 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 1024 * 1024 * 1024 {
        return Err("record file exceeds example tool's 1 GiB bound".into());
    }
    let mut records = match RecordFile::read(&bytes, DEFAULT_BOUND) {
        Ok(r) => r,
        Err(e) => {
            println!("damaged 0 {e}");
            return Ok(2);
        }
    };
    let mut count = 0;
    loop {
        let offset = records.offset;
        let Some(result) = records.next() else {
            break;
        };
        let r = match result {
            Ok(r) => r,
            Err(e) => {
                println!("damaged {offset} {e}");
                return Ok(2);
            }
        };
        count += 1;
        if args[1] == "read" {
            println!(
                "record {offset} {} {} {} {}",
                hex(r.key),
                r.kind,
                r.form,
                hex(&checksum(r.bytes))
            );
            match r.validate() {
                Ok(false) => println!("unknown"),
                Err(e) => println!("not-in-form {e}"),
                Ok(true) => {
                    for p in &r.parts {
                        if r.known_part(p.name) {
                            println!("part {} {}", p.name, hex(p.bytes));
                        } else {
                            println!("skipped {}", p.name);
                        }
                    }
                }
            }
        }
    }
    match args[1].as_str() {
        "read" => println!("end {count}"),
        "copy" if args.len() == 4 => OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&args[3])?
            .write_all(&bytes)?,
        _ => return Err("usage: recordtool read FILE | copy FILE NEW".into()),
    }
    Ok(0)
}
fn main() -> ExitCode {
    match run() {
        Ok(c) => ExitCode::from(c),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
