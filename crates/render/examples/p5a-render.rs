//! Stdin/stdout adapter for the independent part 5a checks; no file paths or decoder logic.
use jsr_render::{Error, MAX_INPUT, Pixels, Settings, page, page_count};
use std::io::{self, Read, Write};

fn emit(result: Result<Pixels, Error>) -> io::Result<()> {
    let mut out = io::stdout().lock();
    match result {
        Ok(p) => {
            writeln!(
                out,
                "{{\"status\":\"ok\",\"width\":{},\"height\":{}}}",
                p.width, p.height
            )?;
            out.write_all(&p.gray)
        }
        Err(Error::OverPixels) => writeln!(out, "{{\"status\":\"over pixels\"}}"),
        Err(Error::Memory) => Err(io::Error::new(
            io::ErrorKind::OutOfMemory,
            "page allocation",
        )),
        Err(Error::Failed(reason)) => {
            writeln!(out, "{{\"status\":\"failed\",\"reason\":{:?}}}", reason)
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let operation = args.next().ok_or("missing operation")?;
    let mut settings = Settings::default();
    let mut number = 1;
    while let Some(option) = args.next() {
        let value = args.next().ok_or("missing option value")?;
        match option.as_str() {
            "--page" => number = value.parse()?,
            "--max-pixels" => settings.max_pixels = value.parse()?,
            "--dpi" => settings.dpi = value.parse().map_err(|_| "invalid resolution")?,
            _ => return Err("unknown option".into()),
        }
    }
    let mut bytes = Vec::new();
    io::stdin()
        .lock()
        .take(MAX_INPUT as u64 + 1)
        .read_to_end(&mut bytes)?;
    match operation.as_str() {
        "count" => match page_count(&bytes) {
            Ok(pages) => writeln!(
                io::stdout().lock(),
                "{{\"status\":\"ok\",\"pages\":{}}}",
                pages
            )?,
            Err(error) => emit(Err(error))?,
        },
        "page" => emit(page(&bytes, number, settings))?,
        _ => return Err("unknown operation".into()),
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run()
}
