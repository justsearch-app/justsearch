//! The bounded helper for one minute of a WAV recording.
use super::{ALLOCATOR, reader_rights, text, usage};
use jsr_engine::{Bounds, Result};
use std::{ffi::OsString, io::Write, time::Duration};

/// `minute=<n> ms=<n>`, the recording on standard input.
pub(super) fn helper(args: &[OsString]) -> Result<u8> {
    let mut minute = None;
    let mut bounds = Bounds::default();
    for pair in args {
        let pair = text(pair)?;
        if let Some(value) = pair.strip_prefix("minute=") {
            minute = Some(value.parse().map_err(|_| usage("minute"))?);
        } else {
            bounds.set(pair)?;
        }
    }
    let minute = minute.ok_or_else(|| usage("sound minute=<n> <bound>..."))?;
    let ms = bounds.ms;
    reader_rights::spawn_watchdog(move || {
        std::thread::sleep(Duration::from_millis(ms));
        std::process::exit(124);
    })?;
    ALLOCATOR
        .set_limit(bounds.memory_bytes)
        .map_err(|_| usage("memory bound below current use"))?;
    let mut input = jsr_sys::stdin_file()?;
    let answer = match reader_rights::enter(Some(&input)) {
        Ok(()) => jsr_listen::answer(&mut input, minute),
        Err(why) => jsr_listen::unread(&why.message),
    };
    std::io::stdout().lock().write_all(&answer)?;
    Ok(0)
}
