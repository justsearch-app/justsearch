//! The product's reader roles need only the fields they receive explicitly and standard I/O.
use std::{
    ffi::{OsStr, OsString},
    process::Command,
};

pub fn document_helper_command(program: &OsStr, before_role: &[OsString]) -> Command {
    let mut command = Command::new(program);
    command.args(before_role);
    // Every built-in route is [absolute jsr or jsr-run, "helper", role, ...].
    // An explicitly substituted external tool is trusted code, not our built-in reader.
    if matches!(before_role,[word] if word=="helper") {
        command.env_clear();
        #[cfg(windows)]
        for name in [
            "ALLUSERSPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "ProgramData",
            "ProgramFiles",
            "PUBLIC",
            "SystemDrive",
            "SystemRoot",
            "TEMP",
            "TMP",
            "USERPROFILE",
            "windir",
        ] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        // Only a test build knows these controls. Do not copy the host's whole environment,
        // even in tests: the real run has a regression for an unrelated fake secret.
        #[cfg(feature = "planted")]
        for name in [
            "JSR_PLANT",
            "JSR_FRESH_FAULT",
            "JSR_STREAM_FAULT",
            "JSR_HELPER_LOG",
            "JSR_TEST_HELPER_MS",
            "JSR_TEST_READER_PERMISSIONS",
            "JSR_TEST_READER_GUARD_REFUSED",
        ] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
    }
    super::no_window(&mut command);
    command
}

use std::{
    fs::File,
    io,
    process::{Child, Stdio},
};

#[cfg(not(windows))]
pub type ReaderChild = Child;
#[cfg(windows)]
pub use win::ReaderChild;

/// The command already contains the role and bounds. An absent file means a
/// request pipe. Substituted tools keep the ordinary Command contract.
pub fn spawn_reader(command: &mut Command, file: Option<File>) -> io::Result<ReaderChild> {
    #[cfg(windows)]
    if command.get_args().next().is_some_and(|a| a == "helper") {
        return win::spawn(command, file, jsr_confine::Rights::None).map_err(|why| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("cannot restrict the built-in document reader: {why}"),
            )
        });
    }
    // Windows refuses any other word. Nobody would see it here.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    debug_assert!(
        command.get_args().next().is_none_or(|a| a != "helper")
            || command.get_args().all(jsr_confine::reader_argument),
        "{command:?}"
    );
    let child = command
        .stdin(file.map_or_else(Stdio::piped, Stdio::from))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    #[cfg(windows)]
    let child = ReaderChild::from(child);
    Ok(child)
}

/// As `spawn_reader`, for the helper that plays a file with the system's own media parts.
#[cfg(windows)]
pub fn spawn_player(command: &Command, file: File) -> io::Result<ReaderChild> {
    win::spawn(command, Some(file), jsr_confine::Rights::Media)
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::{
        io::{Read, Write},
        os::windows::io::OwnedHandle,
        process::ExitStatus,
    };

    enum Owner {
        External(Child),
        Reader(jsr_confine::Process),
    }

    pub struct ReaderChild {
        owner: Owner,
        pub stdin: Option<Box<dyn Write + Send>>,
        pub stdout: Option<Box<dyn Read + Send>>,
    }

    impl From<Child> for ReaderChild {
        fn from(mut child: Child) -> Self {
            Self {
                stdin: child.stdin.take().map(|p| Box::new(p) as _),
                stdout: child.stdout.take().map(|p| Box::new(p) as _),
                owner: Owner::External(child),
            }
        }
    }

    impl ReaderChild {
        pub fn id(&self) -> u32 {
            match &self.owner {
                Owner::External(c) => c.id(),
                Owner::Reader(c) => c.id(),
            }
        }
        pub fn kill(&mut self) -> io::Result<()> {
            match &mut self.owner {
                Owner::External(c) => c.kill(),
                Owner::Reader(c) => c.kill(),
            }
        }
        pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
            match &mut self.owner {
                Owner::External(c) => c.try_wait(),
                Owner::Reader(c) => c.try_wait(),
            }
        }
        pub fn wait(&mut self) -> io::Result<ExitStatus> {
            self.stdin.take();
            match &mut self.owner {
                Owner::External(c) => c.wait(),
                Owner::Reader(c) => c.wait(),
            }
        }
    }

    pub(super) fn spawn(
        command: &Command,
        file: Option<File>,
        rights: jsr_confine::Rights,
    ) -> io::Result<ReaderChild> {
        let (input, stdin) = if let Some(file) = file {
            (OwnedHandle::from(file), None)
        } else {
            let (r, w) = io::pipe()?;
            (OwnedHandle::from(r), Some(Box::new(w) as _))
        };
        let (r, w) = io::pipe()?;
        let err = File::options().write(true).open(r"\\.\NUL")?;
        let process = jsr_confine::launch(command, [input, w.into(), err.into()], rights)?;
        Ok(ReaderChild {
            owner: Owner::Reader(process),
            stdin,
            stdout: Some(Box::new(r)),
        })
    }
}

#[cfg(windows)]
pub fn relay_reader(args: &[OsString]) -> io::Result<Option<u8>> {
    // A direct invocation of the internal helper protocol must also cross
    // the boundary. Forward its answer without parsing the input here.
    if jsr_confine::confined()? {
        return Ok(None);
    }
    let exe = std::env::current_exe()?;
    let mut command = document_helper_command(exe.as_os_str(), &["helper".into()]);
    let mut child = spawn_reader(command.args(args), Some(super::stdin_file()?))?;
    let mut output = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("reader output"))?;
    // A caller can wait for a binary acknowledgement before sending more.
    use io::{Read, Write};
    let mut buffer = [0; 8192];
    let mut out = io::stdout().lock();
    loop {
        let n = output.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        out.write_all(&buffer[..n])?;
        out.flush()?;
    }
    Ok(Some(
        child
            .wait()?
            .code()
            .and_then(|v| u8::try_from(v).ok())
            .unwrap_or(70),
    ))
}

/// Windows can report loader failure only after successful CreateProcessW.
#[cfg(windows)]
pub fn reader_loader_failure(status: std::process::ExitStatus) -> Option<String> {
    let code = status.code()? as u32;
    matches!(
        code,
        0xc0000022 | 0xc000007b | 0xc0000135 | 0xc0000138 | 0xc0000139 | 0xc0000142 | 0xc0000428
    )
    .then(|| format!("cannot restrict the built-in document reader: Windows loader {code:#x}"))
}
