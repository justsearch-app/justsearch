#[path = "../../../../tests/data/model_tool.rs"]
mod model_tool;

use super::*;
use crate::personal::models::Observation;
use sha2::{Digest, Sha256};
use std::{
    env,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const BODY: &[u8] = b"the exact model bytes";
const OTHER: &[u8] = b"the exact other file";
const ROOT: &str = "JSR_FETCH_TEST_ROOT";
const STEP: &str = "JSR_FETCH_TEST_STEP";

fn entry(pair: bool) -> Entry {
    let file = |name: &str, data: &[u8]| InputFile {
        name: name.into(),
        url: format!("https://example.test/{name}"),
        size: data.len() as u64,
        sha256: format!("{:x}", Sha256::digest(data)),
    };
    let mut files = vec![file("model", BODY)];
    if pair {
        files.push(file("nested/other", OTHER));
    }
    let mut entry = Entry {
        name: "stand-in".into(),
        purpose: "test recognition".into(),
        licence: "MIT".into(),
        hosts: vec!["example.test".into(), "*.hf.co".into()],
        total_size: files.iter().map(|file| file.size).sum(),
        files,
        digest: String::new(),
    };
    entry.digest = entry.digest();
    entry
}

struct Fixture {
    root: PathBuf,
    places: Places,
    entry: Entry,
    owns_root: bool,
}

impl Fixture {
    fn new(name: &str, pair: bool) -> io::Result<Self> {
        let root = env::temp_dir().join(format!("jsr-fetch-{name}-{}", std::process::id()));
        fs::create_dir(&root)?;
        Ok(Self::at(root.canonicalize()?, pair, true))
    }

    fn at(root: PathBuf, pair: bool, owns_root: bool) -> Self {
        let data = root.join("data");
        Self {
            entry: entry(pair),
            places: Places {
                settings: root.join("settings"),
                models: data.join("models"),
                data,
                run: root.join("run"),
            },
            root,
            owns_root,
        }
    }

    fn prepare(&self) {
        let checked =
            super::super::check(
                &self.places,
                &self.entry,
                |_| Err("unexpected probe".into()),
            );
        assert_eq!(checked.exit_code, 1, "{checked:?}");
        assert!(
            checked
                .status
                .why
                .is_some_and(|why| why.contains("missing files"))
        );
    }

    fn script(&self, script: &str) -> io::Result<()> {
        fs::write(self.root.join("script"), script)?;
        fs::write(self.root.join("body"), BODY)?;
        fs::write(self.root.join("other"), OTHER)?;
        fs::write(self.root.join("wrong"), vec![b'x'; BODY.len()])?;
        fs::write(self.root.join("oversize"), vec![b'x'; BODY.len() + 1])?;
        Ok(())
    }

    fn tool(&self) -> PathBuf {
        self.root
            .join(if cfg!(windows) { "curl.exe" } else { "curl" })
    }

    fn install_tool(&self) -> io::Result<()> {
        model_tool::install(&self.tool())
    }

    fn fetch(&self, probe: impl FnOnce(&Path) -> Result<(), String>) -> ModelCheck {
        self.run(&self.entry.digest, u64::MAX, Some(&self.tool()), probe)
    }

    fn run(
        &self,
        yes: &str,
        free: u64,
        tool: Option<&Path>,
        probe: impl FnOnce(&Path) -> Result<(), String>,
    ) -> ModelCheck {
        run_with(
            &self.places,
            &self.entry,
            yes,
            |_| Ok(free),
            || tool.map(Path::to_owned),
            probe,
        )
    }

    fn target(&self) -> PathBuf {
        self.entry.folder(&self.places.models).join("model")
    }

    fn part(&self) -> PathBuf {
        self.entry.partial(&self.entry.files[0], &self.target())
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.root.join("calls"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn wait_for(&self, name: &str) -> bool {
        let start = Instant::now();
        while !self.root.join(name).exists() {
            // Only so that a stand-in that never starts ends the test.
            if start.elapsed() >= Duration::from_secs(120) {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
        true
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.owns_root {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

fn code(result: ModelCheck, expected: u8) -> Option<String> {
    assert_eq!(result.exit_code, expected, "{result:?}");
    result.status.why
}

fn no_probe(_: &Path) -> Result<(), String> {
    Err("probe called unexpectedly".into())
}

#[test]
fn each_fetch_needs_the_current_digest_for_its_entry() -> io::Result<()> {
    let f = Fixture::new("consent", false)?;
    f.install_tool()?;
    f.script("fail|unapproved download\n")?;
    for wrong in ["", "yes", &entry(true).digest] {
        let result = f.run(wrong, u64::MAX, Some(&f.tool()), no_probe);
        assert!(f.calls().is_empty());
        code(result, 1);
        assert!(!f.places.data.exists());
    }
    code(f.run(&f.entry.digest, u64::MAX, None, no_probe), 10);
    let consent = f.places.models.join("agreed.json");
    let saved = fs::read(&consent)?;
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&saved)?,
        serde_json::json!({
            "form": 1, "agreed": {"stand-in": f.entry.digest}
        })
    );
    assert!(!f.places.settings.exists());
    assert!(!f.places.data.join("indexes.json").exists());
    assert_eq!(
        jsr_sys::place_marker(&f.places.models)?,
        Some(jsr_sys::PlaceKind::Models)
    );
    code(f.run("", u64::MAX, None, no_probe), 1);
    assert_eq!(fs::read(consent)?, saved);
    Ok(())
}

#[test]
fn a_wrong_file_never_takes_the_target_name() -> io::Result<()> {
    let f = Fixture::new("wrong", false)?;
    f.prepare();
    f.install_tool()?;
    f.script("write|wrong\nwrite|oversize\n")?;
    for manual in [None, Some(b"wrong file supplied by hand".as_slice())] {
        if let Some(bytes) = manual {
            fs::write(f.target(), bytes)?;
        }
        let result = f.fetch(no_probe);
        assert_eq!(fs::read(f.target()).ok().as_deref(), manual);
        assert!(!f.part().exists());
        code(result, 13);
    }
    Ok(())
}

#[test]
fn a_stand_in_reaches_tool_failed_and_resumes_cuts_and_short_success() -> io::Result<()> {
    let f = Fixture::new("status", false)?;
    f.prepare();
    f.install_tool()?;
    f.script("fail|last line\ncut|body\ntoo-big|size limit\nshort|body\nwrite|body\n")?;
    let why = code(f.fetch(no_probe), 11).unwrap_or_default();
    assert!(why.ends_with("curl diagnostic fail: last line"), "{why}");
    let why = code(f.fetch(no_probe), 11).unwrap_or_default();
    assert!(why.ends_with("transfer cut short"), "{why}");
    let half = fs::metadata(f.part())?.len();
    assert!(half > 0 && half < BODY.len() as u64);
    let why = code(f.fetch(no_probe), 11).unwrap_or_default();
    assert!(
        why.ends_with("curl diagnostic too-big: size limit"),
        "{why}"
    );
    assert_eq!(fs::metadata(f.part())?.len(), half);
    code(f.fetch(no_probe), 12);
    assert!(fs::metadata(f.part())?.len() > half);
    assert!(!f.target().exists());
    let outcome = f.fetch(|folder| {
        assert!(!f.target().exists());
        assert_eq!(fs::read(folder.join("model")).ok().as_deref(), Some(BODY));
        assert_eq!(
            Observation::new(&f.places).status(&f.entry).0.state,
            "checking"
        );
        Ok(())
    });
    assert_eq!(outcome.status.state, "fetched");
    code(outcome, 0);
    assert_eq!(fs::read(f.target())?, BODY);
    assert!(!f.part().exists());
    assert!(f.calls()[3].ends_with(&format!(" {} {half}", BODY.len() as u64 - half)));
    let present = f.run(&f.entry.digest, 0, None, no_probe);
    assert_eq!(present.status.state, "already there");
    code(present, 0);
    Ok(())
}

#[test]
fn files_wait_for_the_probe_and_old_revisions_wait_for_a_usable_entry() -> io::Result<()> {
    let f = Fixture::new("probe", true)?;
    f.prepare();
    f.install_tool()?;
    f.script("write|body\nwrite|other\n")?;
    let old = f.places.models.join("stand-in-00112233");
    fs::create_dir(&old)?;
    fs::write(old.join("model"), b"old bytes")?;
    let manual = b"wrong, supplied by hand";
    fs::write(f.target(), manual)?;
    code(
        f.fetch(|folder| {
            assert_eq!(fs::read(folder.join("model")).ok().as_deref(), Some(BODY));
            assert_eq!(
                fs::read(folder.join("nested/other")).ok().as_deref(),
                Some(OTHER)
            );
            assert_eq!(
                fs::read(f.target()).ok().as_deref(),
                Some(manual.as_slice())
            );
            Err("the consumer did not answer".into())
        }),
        14,
    );
    assert_eq!(fs::read(f.target())?, manual);
    assert_eq!(f.entry.old(&f.places.models), ["stand-in-00112233"]);
    assert_eq!(fs::read(f.part())?, BODY);
    code(
        f.run(&f.entry.digest, u64::MAX, None, |folder| {
            fs::write(folder.join("nested/other"), b"modified during the probe")
                .map_err(|e| e.to_string())?;
            Ok(())
        }),
        13,
    );
    assert_eq!(fs::read(f.target())?, manual);
    // A folder that only looks like an earlier revision, or holds more than one, stays.
    let mine = f.places.models.join("stand-in-20261218");
    fs::create_dir(&mine)?;
    fs::write(mine.join("diary.txt"), b"mine")?;
    code(f.run(&f.entry.digest, u64::MAX, None, |_| Ok(())), 0);
    assert_eq!(fs::read(f.target())?, BODY);
    assert!(!old.exists());
    assert_eq!(fs::read(mine.join("diary.txt"))?, b"mine");
    assert_eq!(f.calls().len(), 2);
    code(f.run("wrong digest", u64::MAX, None, no_probe), 1);
    assert_eq!(
        Observation::new(&f.places).status(&f.entry).0.state,
        "usable"
    );
    Ok(())
}

#[test]
fn a_failed_upgrade_preserves_the_previous_revisions_admission() -> io::Result<()> {
    let f = Fixture::new("upgrade", true)?;
    f.prepare();
    fs::write(f.target(), BODY)?;
    fs::write(f.entry.folder(&f.places.models).join("nested/other"), OTHER)?;
    code(super::super::check(&f.places, &f.entry, |_| Ok(())), 0);
    let mut newer = entry(true);
    newer.files[0].url.push_str("?revision=two");
    newer.digest = newer.digest();
    assert_ne!(f.entry.digest, newer.digest);
    code(
        run_with(
            &f.places,
            &newer,
            &newer.digest,
            |_| Ok(u64::MAX),
            || None,
            no_probe,
        ),
        10,
    );
    let view = Observation::new(&f.places);
    assert_eq!(view.status(&f.entry).0.state, "usable");
    assert_eq!(view.status(&newer).0.state, "failed");
    assert_eq!(fs::read(f.target())?, BODY);
    Ok(())
}

#[test]
fn an_unlisted_redirect_does_not_start_a_child() -> io::Result<()> {
    let f = Fixture::new("redirect-host", false)?;
    f.prepare();
    f.install_tool()?;
    f.script("redirect|https://elsewhere.test/model\nwrite|body\n")?;
    let why = code(f.fetch(no_probe), 15).unwrap_or_default();
    assert_eq!(
        why,
        "redirected to a host that is not listed: elsewhere.test"
    );
    assert_eq!(f.calls().len(), 1);
    Ok(())
}

#[test]
fn a_wildcard_requires_the_dot_before_its_domain() -> io::Result<()> {
    let f = Fixture::new("redirect-suffix", false)?;
    f.prepare();
    f.install_tool()?;
    f.script("redirect|https://pretendhf.co/model\nwrite|body\n")?;
    code(f.fetch(no_probe), 15);
    assert_eq!(f.calls().len(), 1);
    Ok(())
}

#[test]
fn a_listed_redirect_preserves_resume_and_only_three_are_followed() -> io::Result<()> {
    let f = Fixture::new("redirect-chain", false)?;
    f.prepare();
    f.install_tool()?;
    f.script(concat!(
        "redirect|https://Us.Aws.Cdn.HF.Co/model\n",
        "ignore|old range\n",
        "redirect|https://example.test/1\n",
        "redirect|https://example.test/2\n",
        "redirect|https://example.test/3\n",
        "write|body\n",
    ))?;
    fs::write(f.part(), &BODY[..2])?;
    assert_eq!(
        code(f.fetch(no_probe), 15).as_deref(),
        Some("too many redirects")
    );
    assert_eq!(f.calls().len(), 5);
    assert_eq!(
        f.calls()[1],
        format!("https://Us.Aws.Cdn.HF.Co/model {} 2", BODY.len() - 2)
    );
    assert_eq!(
        f.calls()[2],
        format!("https://Us.Aws.Cdn.HF.Co/model {} 0", BODY.len())
    );
    assert!(!f.target().exists());
    Ok(())
}

#[test]
fn no_request_starts_without_room_for_the_remaining_bytes_and_reserve() -> io::Result<()> {
    let f = Fixture::new("room", false)?;
    f.prepare();
    f.install_tool()?;
    f.script("write|body\n")?;
    fs::write(f.part(), &BODY[..2])?;
    let old = f.target().with_file_name("model.12345678.part");
    let unrelated = f.target().with_file_name("other.12345678.part");
    fs::write(&old, b"superseded partial")?;
    fs::write(&unrelated, b"belongs to another entry")?;
    let need = RESERVE + BODY.len() as u64 - 2;
    let why = code(
        f.run(&f.entry.digest, need - 1, Some(&f.tool()), no_probe),
        1,
    )
    .unwrap_or_default();
    assert!(why.contains(&format!("need {need} bytes")) && why.contains(&(need - 1).to_string()));
    assert!(f.calls().is_empty());
    assert_eq!(fs::read(f.part())?, &BODY[..2]);
    assert!(!old.exists());
    assert_eq!(fs::read(unrelated)?, b"belongs to another entry");
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_linked_partial_cannot_send_the_tool_outside_the_models_place() -> io::Result<()> {
    let f = Fixture::new("symlink", false)?;
    f.prepare();
    f.install_tool()?;
    f.script("write|body\n")?;
    let outside = f.root.join("outside");
    fs::write(&outside, b"")?;
    std::os::unix::fs::symlink(&outside, f.part())?;
    let result = f.fetch(|_| Ok(()));
    assert!(f.calls().is_empty());
    assert_eq!(fs::read(&outside)?, b"");
    code(result, 1);
    fs::remove_file(f.part())?;
    fs::hard_link(&outside, f.part())?;
    code(f.fetch(no_probe), 1);
    fs::remove_file(f.part())?;
    std::os::unix::fs::symlink(&outside, f.target())?;
    code(f.fetch(no_probe), 1);
    let moved = f.root.join("moved models");
    fs::rename(&f.places.models, &moved)?;
    std::os::unix::fs::symlink(moved, &f.places.models)?;
    code(f.fetch(no_probe), 1);
    assert!(f.calls().is_empty());
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_junction_cannot_lead_the_tool_outside_the_models_place() -> io::Result<()> {
    let f = Fixture::new("junction", false)?;
    f.prepare();
    f.install_tool()?;
    f.script("write|body\n")?;
    let outside = f.root.join("outside");
    fs::create_dir(&outside)?;
    let folder = f.entry.folder(&f.places.models);
    fs::remove_dir(&folder)?;
    let output = Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&folder)
        .arg(&outside)
        .output()?;
    assert!(output.status.success(), "{output:?}");
    code(f.fetch(no_probe), 1);
    assert_eq!(fs::read_dir(outside)?.count(), 0);
    assert!(f.calls().is_empty());
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_held_target_or_partial_can_be_retried_without_curl() -> io::Result<()> {
    use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt};
    for held in ["target", "partial"] {
        let f = Fixture::new(held, false)?;
        f.prepare();
        fs::write(f.target(), b"manually supplied wrong file")?;
        fs::write(f.part(), BODY)?;
        let path = if held == "target" {
            f.target()
        } else {
            f.part()
        };
        let handle = OpenOptions::new().read(true).share_mode(3).open(path)?;
        let why = code(f.run(&f.entry.digest, u64::MAX, None, |_| Ok(())), 16).unwrap_or_default();
        assert!(
            why.contains(if held == "target" { "model" } else { ".part" }),
            "{why}"
        );
        assert_eq!(fs::read(f.target())?, b"manually supplied wrong file");
        assert_eq!(fs::read(f.part())?, BODY);
        drop(handle);
        code(f.run(&f.entry.digest, u64::MAX, None, |_| Ok(())), 0);
        assert_eq!(fs::read(f.target())?, BODY);
        assert!(!f.part().exists());
        assert!(f.calls().is_empty());
    }
    Ok(())
}

#[test]
fn another_fetch_of_the_same_entry_starts_no_child() -> io::Result<()> {
    let f = Fixture::new("lock", false)?;
    f.prepare();
    f.install_tool()?;
    f.script("pause|body\nfail|second child\n")?;
    let (observed, second, first) = thread::scope(|scope| {
        let first = scope.spawn(|| f.fetch(no_probe));
        let ready = f.wait_for("paused");
        let observed = Observation::new(&f.places).status(&f.entry);
        let second = ready.then(|| f.fetch(no_probe));
        fs::write(f.root.join("release"), b"")?;
        Ok::<_, io::Error>((observed, second, first.join().ok()))
    })?;
    assert_eq!(observed.0.state, "fetching");
    assert_eq!(observed.1, Some((BODY.len() / 2) as u64));
    assert_eq!(f.calls().len(), 1);
    assert_eq!(second.map(|result| result.exit_code), Some(3));
    assert_eq!(first.map(|result| result.exit_code), Some(12));
    Ok(())
}

#[cfg(unix)]
#[test]
fn releasing_a_model_lock_does_not_wait_for_an_inherited_descriptor() -> io::Result<()> {
    let f = Fixture::new("lock-release", false)?;
    f.prepare();
    let held = f.entry.take_lock(&f.places.models)?;
    let inherited = held.0.try_clone()?;
    let path = f.entry.lock(&f.places.models);
    assert!(owned::lock_held(&path)?);
    drop(held);
    assert!(!owned::lock_held(&path)?);
    drop(inherited);
    Ok(())
}

#[test]
fn a_killed_fetch_can_continue_during_a_transfer_or_the_probe() -> io::Result<()> {
    for step in ["paused", "probe"] {
        let f = Fixture::new(&format!("interrupted-{step}"), false)?;
        f.prepare();
        f.install_tool()?;
        let once = if step == "paused" {
            "orphan|body"
        } else {
            "write|body"
        };
        f.script(&format!("{once}\nwrite|body\n"))?;
        let mut child = Command::new(env::current_exe()?)
            .args([
                "--exact",
                "personal::models::fetch::tests::interruption_worker",
            ])
            .env(ROOT, &f.root)
            .env(STEP, step)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()?;
        let reached = f.wait_for(step);
        let running = Observation::new(&f.places).status(&f.entry);
        let target_while_running = f.target().exists();
        let killed = child.kill();
        let _ = child.wait()?;
        killed?;
        assert!(reached, "{step} was not reached: {:?}", f.calls());
        assert!(!target_while_running);
        assert_eq!(
            running.0.state,
            if step == "paused" {
                "fetching"
            } else {
                "checking"
            }
        );
        let after = Observation::new(&f.places).status(&f.entry);
        assert_eq!(after.0.why.as_deref(), Some("interrupted"));
        let recovered = f.fetch(|_| {
            if step == "paused" {
                fs::write(f.root.join("release"), b"").map_err(|e| e.to_string())?;
                assert!(f.wait_for("released"));
                assert_eq!(
                    fs::metadata(f.part()).ok().map(|m| m.len()),
                    Some(BODY.len() as u64 + 1)
                );
            }
            Ok(())
        });
        if step == "paused" {
            fs::write(f.root.join("release"), b"")?;
            assert!(f.wait_for("released"));
        }
        code(recovered, 0);
        assert_eq!(fs::read(f.target())?, BODY);
        assert_eq!(f.calls().len(), if step == "paused" { 2 } else { 1 });
    }
    Ok(())
}

#[test]
fn interruption_worker() -> io::Result<()> {
    let Some(root) = env::var_os(ROOT) else {
        return Ok(());
    };
    let f = Fixture::at(root.into(), false, false);
    let result = f.fetch(|_| {
        fs::write(f.root.join("probe"), b"").map_err(|e| e.to_string())?;
        assert!(
            f.wait_for("release"),
            "fixture owner did not terminate this process"
        );
        Ok(())
    });
    assert!(env::var(STEP).is_ok(), "{result:?}");
    Err(io::Error::other(
        "fixture owner should have killed the fetch",
    ))
}
