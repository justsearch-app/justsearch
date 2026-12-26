//! The window's part of "Delete all JustSearch data": show what is kept, then leave the work to
//! `jsr data delete`, which waits until this window and its web view have ended.
use serde_json::{Value, json};
use std::{
    path::Path,
    process::{Command, Stdio},
};

pub fn kept() -> Value {
    let found = jsr_sys::Places::find()
        .map_err(|e| e.to_string())
        .and_then(|p| jsr_api::personal::erase::look(&p).map_err(|e| e.to_string()));
    match found {
        Ok(places) => {
            let bytes: u64 = places.iter().map(|place| place.bytes).sum();
            json!({"kind":"keptData","bytes":bytes})
        }
        Err(error) => json!({"kind":"keptData","error":error}),
    }
}

/// The child reads its input to the end. This process holds the other end and never writes, so
/// the child begins when this process is gone, however it ends.
pub fn start(programs: &Path) -> Result<(), String> {
    let exe = programs.join(format!("jsr{}", std::env::consts::EXE_SUFFIX));
    let child = jsr_sys::no_window(&mut Command::new(exe))
        .args(jsr_sys::installed::arguments())
        .args(["data", "delete", "--after-window"])
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            format!("Nothing was deleted: the jsr program beside this window did not start ({e}).")
        })?;
    std::mem::forget(child.stdin);
    Ok(())
}
