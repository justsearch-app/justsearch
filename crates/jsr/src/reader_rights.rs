//! The native reader is trusted until it admits document bytes. Every actual reader route enters here.
use std::fs::File;

/// A spawned pthread may still be inside the platform's startup code after spawn returns.
/// Establish that its Rust entry point is reached before synchronizing the process-wide
/// reader policy. The document is still unopened; no extra syscall permission is needed.
pub(super) fn spawn_watchdog(watch: impl FnOnce() + Send + 'static) -> jsr_engine::Result<()> {
    let (arrived, started) = std::sync::mpsc::sync_channel(0);
    std::thread::Builder::new().spawn(move || {
        if arrived.send(()).is_ok() {
            watch();
        }
    })?;
    started
        .recv()
        .map_err(|_| std::io::Error::other("document reader watchdog did not initialize"))?;
    Ok(())
}

pub(super) fn enter(input: Option<&File>) -> jsr_engine::Result<()> {
    // A test-only refusal exercises the same fail-closed product path without
    // ever weakening the OS policy or executing a malicious document.
    #[cfg(feature = "planted")]
    if std::env::var_os("JSR_TEST_READER_GUARD_REFUSED").is_some() {
        return Err(std::io::Error::other(
            "cannot restrict the built-in document reader: simulated unavailable OS policy",
        )
        .into());
    }
    #[cfg(target_os = "linux")]
    {
        #[cfg(feature = "planted")]
        let trace = jsr_engine::helper::helper_log();
        #[cfg(not(feature = "planted"))]
        let trace = None;
        jsr_sys::reader_rights::restrict(input, trace)?;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = input;
    #[cfg(all(feature = "planted", target_os = "linux"))]
    if let Some(root) = std::env::var_os("JSR_TEST_READER_PERMISSIONS") {
        observe_dummy_permissions(std::path::Path::new(&root));
    }
    Ok(())
}

/// Test binaries only. Ordinary operations on two invented files and a local-only socket.
/// The format/parser cannot select this hook, its path or its executable.
#[cfg(all(feature = "planted", target_os = "linux"))]
fn observe_dummy_permissions(root: &std::path::Path) {
    let results = [
        File::open(root.join("unrelated-invented-note")).map(drop),
        std::fs::write(root.join("permission-probe-mark"), b"dummy"),
        std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).map(drop),
        std::process::Command::new("/usr/bin/true")
            .status()
            .and_then(|s| {
                if s.success() {
                    Ok(())
                } else {
                    Err(std::io::Error::other("no-op did not exit cleanly"))
                }
            }),
    ];
    let denied = results.map(|r| r.err().and_then(|e| e.raw_os_error()).unwrap_or_default());
    eprintln!("reader permission check: {denied:?}");
    jsr_engine::helper::log_helper(format_args!(
        "reader-permissions dummy={denied:?} inherited-parent-marker={}",
        std::env::var_os("JSR_DUMMY_UNRELATED_PARENT_MARKER").is_some()
    ));
}

/// Test builds only: what the process that calls it can reach beside its own file. `name` is an
/// invented file of the test in the person's folder, `port` one that the test listens on.
#[cfg(all(feature = "planted", windows))]
#[doc(hidden)]
pub fn walls(name: &str, port: &str) -> String {
    let home = std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], port.parse().unwrap_or(0)));
    let wait = std::time::Duration::from_secs(2);
    let read = std::fs::read(home.join(name)).is_ok();
    let list = std::fs::read_dir(&home).is_ok();
    let write = std::fs::write(home.join(format!("{name}-new")), "new").is_ok();
    let connect = std::net::TcpStream::connect_timeout(&address, wait).is_ok();
    let start = std::process::Command::new("cmd")
        .args(["/c", "exit"])
        .status()
        .is_ok();
    format!("read {read}, list {list}, write {write}, connect {connect}, start {start}")
}
