use std::{env, fs, io, path::Path, process::Command};

pub fn install(destination: &Path) -> io::Result<()> {
    // tools/windows.sh supplies the cross-built fixture on the test disc.
    if cfg!(windows)
        && let Some(tool) = option_env!("JSR_TEST_MODEL_CURL")
    {
        return fs::copy(tool, destination).map(|_| ());
    }
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../api/tests/data/model_curl.rs");
    let output = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .arg("--edition=2024")
        .arg(source)
        .arg("-o")
        .arg(destination)
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}
