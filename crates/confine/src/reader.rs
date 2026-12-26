//! Windows-only process boundary for the built-in document readers.

#[path = "native.rs"]
mod native;
#[cfg(feature = "page")]
pub use native::page;
pub use native::{Process, confined, launch};

use std::{ffi::OsString, io, os::windows::ffi::OsStrExt, path::Path, process::Command};

struct Parameters {
    app: Vec<u16>,
    cmd: Vec<u16>,
    env: Vec<u16>,
    cwd: Vec<u16>,
}

fn terminated(value: &std::ffi::OsStr) -> io::Result<Vec<u16>> {
    let mut v: Vec<_> = value.encode_wide().collect();
    if v.contains(&0) {
        return Err(io::Error::other("embedded NUL in reader parameters"));
    }
    v.push(0);
    Ok(v)
}

fn parameters(command: &Command) -> io::Result<Parameters> {
    let program = Path::new(command.get_program());
    if !program.is_absolute() || program.as_os_str().as_encoded_bytes().contains(&b'"') {
        return Err(io::Error::other("reader needs an absolute executable"));
    }
    let mut line = OsString::from("\"");
    line.push(program);
    line.push("\"");
    for arg in command.get_args() {
        if !crate::reader_argument(arg) {
            return Err(io::Error::other("invalid reader argument"));
        }
        line.push(" ");
        line.push(arg);
    }
    let mut env = Vec::new();
    for (name, value) in command.get_envs() {
        if let Some(value) = value {
            let mut field = name.to_owned();
            field.push("=");
            field.push(value);
            env.extend(terminated(&field)?);
        }
    }
    if env.is_empty() {
        return Err(io::Error::other("empty reader environment"));
    }
    env.push(0);
    let system =
        std::env::var_os("SystemRoot").ok_or_else(|| io::Error::other("missing SystemRoot"))?;
    Ok(Parameters {
        app: terminated(program.as_os_str())?,
        cmd: terminated(&line)?,
        env,
        cwd: terminated(Path::new(&system).join("System32").as_os_str())?,
    })
}

#[test]
fn command_preserves_the_path_and_excludes_ambient_fields() -> io::Result<()> {
    let mut c = Command::new(r"C:\two words\é.exe");
    c.env_clear()
        .env("SystemRoot", "root")
        .args(["helper", "draw", "picture", "ms=25"]);
    let p = parameters(&c)?;
    assert_eq!(
        String::from_utf16_lossy(&p.cmd),
        "\"C:\\two words\\é.exe\" helper draw picture ms=25\0"
    );
    assert_eq!(String::from_utf16_lossy(&p.env), "SystemRoot=root\0\0");
    assert!(parameters(c.arg("two words")).is_err());
    Ok(())
}
