#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use jsr_sys::Places;
use serde_json::Value;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

#[cfg(unix)]
pub mod runnable;

static NEXT: AtomicU64 = AtomicU64::new(0);

pub struct Home {
    pub root: PathBuf,
    pub places: Places,
}

impl Home {
    pub fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "jsr-personal-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let root = fs::canonicalize(root).unwrap();
        let home = root.join("home");
        fs::create_dir(&home).unwrap();
        let places = if cfg!(windows) {
            jsr_sys::windows_places(
                Some(home.join("config").into_os_string()),
                Some(home.join("data").into_os_string()),
            )
            .unwrap()
        } else {
            // Expected Linux layout. The command itself computes these paths.
            let data = home.join("data/justsearch");
            Places {
                settings: home.join("config/justsearch"),
                models: data.join("models"),
                data,
                run: home.join("state/justsearch"),
            }
        };
        Self { root, places }
    }

    pub fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    pub fn command(&self, args: &[&str]) -> Command {
        let home = self.home();
        let mut command = Command::new(env!("CARGO_BIN_EXE_jsr"));
        command
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_STATE_HOME", home.join("state"))
            .env("USERPROFILE", &home)
            .env("APPDATA", home.join("config"))
            .env("LOCALAPPDATA", home.join("data"))
            // Removal and deletion look into assistants' settings and ask the desktop: never
            // those of whoever runs the tests.
            .env("CLAUDE_CONFIG_DIR", "")
            .env("CODEX_HOME", "")
            .env("COPILOT_HOME", "")
            .env("XDG_CURRENT_DESKTOP", "")
            .current_dir(&self.root)
            .args(args);
        command
    }

    /// The window's language, as if the person had chosen it.
    #[allow(dead_code)]
    pub fn speaks(&self, language: &str) {
        let look = format!(
            r#"{{"form":1,"change":1,"look":{{"appearance":"system","larger":false,"previews":true,"language":"{language}"}}}}"#
        );
        fs::write(self.places.settings.join("window.json"), look).unwrap();
    }

    pub fn jsr(&self, args: &[&str]) -> Output {
        finish(&mut self.command(args))
    }

    pub fn ok(&self, args: &[&str]) -> String {
        success(self.jsr(args), args)
    }

    #[allow(dead_code)]
    pub fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.ok(args)).unwrap()
    }

    #[allow(dead_code)]
    pub fn report(&self, flags: &[&str]) -> Value {
        let args = ["run"]
            .into_iter()
            .chain(flags.iter().copied())
            .collect::<Vec<_>>();
        let output = self.ok(&args);
        let report = output
            .lines()
            .find_map(|line| line.strip_prefix("report "))
            .unwrap();
        serde_json::from_str(report).unwrap()
    }

    pub fn registry(&self) -> Value {
        serde_json::from_slice(&fs::read(self.places.data.join("indexes.json")).unwrap()).unwrap()
    }

    pub fn index(&self) -> PathBuf {
        PathBuf::from(self.registry()["indexes"][0]["path"].as_str().unwrap())
    }

    pub fn folder(&self, name: &str) -> PathBuf {
        let folder = self.root.join(name);
        fs::create_dir_all(&folder).unwrap();
        folder
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Copies a program so that it can be started at once. A process another test forks inherits every
/// file open here, and Linux starts no program that is still open for writing. A process of its
/// own makes the copy, so this one never has it open.
#[allow(dead_code)]
pub fn copy_program(from: impl AsRef<Path>, to: impl AsRef<Path>) {
    if cfg!(unix) {
        // `-p`: a file already there takes the mode of the program, as with `fs::copy`.
        let made = Command::new("cp")
            .arg("-p")
            .arg(from.as_ref())
            .arg(to.as_ref())
            .status();
        assert!(made.unwrap().success());
    } else {
        fs::copy(from, to).unwrap();
    }
}

/// Far longer than any command here takes, however busy the computer is.
const HUNG: Duration = Duration::from_secs(300);

/// As `Command::output`, but a command that never ends is stopped and fails the test.
pub fn finish(command: &mut Command) -> Output {
    fn all(mut from: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
        let (send, receive) = mpsc::channel();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            from.read_to_end(&mut bytes).unwrap();
            let _ = send.send(bytes);
        });
        receive
    }
    let end = Instant::now() + HUNG;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let outputs = [
        all(child.stdout.take().unwrap()),
        all(child.stderr.take().unwrap()),
    ]
    .map(|bytes| bytes.recv_timeout(end.saturating_duration_since(Instant::now())));
    // Both outputs end with the command, so it is rarely waited for here.
    let status = loop {
        match child.try_wait().unwrap() {
            Some(status) => break status,
            None if Instant::now() < end => thread::sleep(Duration::from_millis(1)),
            None => {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("still running after {HUNG:?}: {command:?}");
            }
        }
    };
    let [stdout, stderr] = outputs.map(|bytes| bytes.expect("the outputs end with the command"));
    Output {
        status,
        stdout,
        stderr,
    }
}

pub fn name(path: &Path) -> &str {
    path.to_str().unwrap()
}

pub fn success(output: Output, args: &[&str]) -> String {
    assert!(
        output.status.success(),
        "{args:?}: {}\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[allow(dead_code)]
pub fn lines(text: &str) -> Vec<Value> {
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// Tiny model bytes pinned by the engine's planted build. All other catalogue
/// identities, change detection and launch paths are the ordinary ones.
#[cfg(all(feature = "planted", target_os = "linux"))]
impl Home {
    #[allow(dead_code)]
    pub fn fixture_model(&self) -> PathBuf {
        assert_eq!(
            self.jsr(&["models", "check", "bekko-a8m"]).status.code(),
            Some(1)
        );
        let listing = self.json(&["models", "--json"]);
        let entry = &listing["models"][0];
        let files = entry["files"].as_array().unwrap();
        let stamps = files
            .iter()
            .zip([b"fixture vector model\n".as_slice(), b"fixture tokenizer\n"])
            .map(|(f, bytes)| {
                let path = Path::new(f["path"].as_str().unwrap());
                fs::write(path, bytes).unwrap();
                let t = path
                    .metadata()
                    .unwrap()
                    .modified()
                    .unwrap()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap();
                serde_json::json!({"size":bytes.len(),"modified":[t.as_secs(),t.subsec_nanos()]})
            })
            .collect::<Vec<_>>();
        let note = serde_json::json!({"form":1,"digest":entry["digest"],"result":{"state":"usable","files":stamps}});
        fs::write(self.places.models.join("bekko-a8m.json"), note.to_string()).unwrap();
        let path = Path::new(files[1]["path"].as_str().unwrap())
            .parent()
            .unwrap();
        let (program, here) = (env!("CARGO_BIN_EXE_jsr"), path.join("jsr"));
        if fs::hard_link(program, &here).is_err() {
            copy_program(program, here);
        }
        fs::write(
            path.join("libonnxruntime.so.1.31.1"),
            b"runner reports the admitted hash",
        )
        .unwrap();
        path.to_owned()
    }

    #[allow(dead_code)]
    pub fn model_command(&self, path: &Path, args: &[&str]) -> Command {
        let template = self.command(&[]);
        let mut command = Command::new(path.join("jsr"));
        command
            .envs(template.get_envs().filter_map(|(k, v)| Some((k, v?))))
            .current_dir(&self.root)
            .env("JSR_TEST_MEANING_FIXTURE", "1")
            .args(args);
        command
    }
}
