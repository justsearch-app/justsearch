"""Exercise selection and planted tests through checks.py in a tiny offline workspace."""
from pathlib import Path
import os
import shutil
import subprocess
import sys
import tempfile
import unittest


RUNNER = Path(__file__).resolve().with_name("checks.py")
HEADER = """#!/bin/sh
python3 -I -B tools/checks.py plants "$@" <<'FAULTS'
"""
ROW = "leaf first detects\n"


class Checks(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        # A Git hook can pass its own index or worktree even to a command in another cwd.
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
                        CARGO_TARGET_DIR=str(self.root / "target"))
        for name in ("JSR_PLANT", "CARGO_PROFILE_DEV_DEBUG", "CARGO_PROFILE_TEST_DEBUG", "CARGO_INCREMENTAL"):
            self.env.pop(name, None)
        self.write(".gitignore", "/target\n")
        self.write("README.md", "workspace\n")
        self.write("Cargo.toml", '[workspace]\nmembers = ["crates/*"]\nresolver = "2"\n')
        for part, dep in [("leaf", ""), ("mid", "leaf"), ("app", "mid"), ("other", "")]:
            manifest = f'[package]\nname = "{part}"\nversion = "0.1.0"\nedition = "2021"\n[features]\nplanted = []\n'
            if dep:
                manifest += f'[dependencies]\n{dep} = {{ path = "../{dep}" }}\n'
            self.write(f"crates/{part}/Cargo.toml", manifest)
            self.write(f"crates/{part}/src/lib.rs", "")
        self.write("crates/leaf/src/main.rs", 'fn main() { println!("{}", cfg!(feature="planted")); }')
        self.write("crates/leaf/tests/check.rs", """
#[test]
fn detects() {
    let child = std::process::Command::new(env!("CARGO_BIN_EXE_leaf")).output().unwrap();
    let planted = child.stdout == b"true\\n" && cfg!(feature="planted")
        && std::path::Path::new("src/main.rs").exists();
    assert!(!(planted && std::env::var("JSR_PLANT").is_ok()));
}
#[test] #[ignore] fn skipped() { panic!() }
#[test] fn passes() {}
""")
        self.script = self.write("tools/planted.sh", HEADER + ROW + "FAULTS\n")
        self.script.chmod(0o755)
        self.call("cargo", "generate-lockfile", "--offline")
        self.call("git", "init", "--template=", "-q")
        self.commit()

    def write(self, name, data):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(data)
        return path

    def call(self, *args, data=None, success=True):
        p = subprocess.run(args, cwd=self.root, env=self.env, input=data, text=True,
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.assertEqual(p.returncode == 0, success, p.stdout)
        return p.stdout

    def commit(self):
        self.call("git", "add", ".")
        self.call("git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                  "-c", "commit.gpgsign=false", "commit", "-qm", "fixture")

    def check(self, *args, **kwargs):
        return self.call(sys.executable, "-I", "-B", RUNNER, *args, **kwargs)

    def test_selection(self):
        def parts(expected, *base):
            # Another build on this computer makes cargo say first that it waits.
            said = [n for n in self.check("select", *base).splitlines() if "waiting for file lock" not in n]
            self.assertEqual(said[0], "parts: " + expected)
        all_parts = "app, leaf, mid, other"
        parts(all_parts)
        parts("none", "HEAD")
        self.write("README.md", "edited\n")
        parts("none", "HEAD")
        self.write("crates/mid/README.md", "local\n")
        parts("app, mid", "HEAD")
        self.script.write_text(HEADER + ROW + "other prior passes\nFAULTS\n")
        self.commit()
        added = HEADER + ROW + "leaf second detects\nother prior passes\nFAULTS\n"
        self.script.write_text(added)
        parts("app, leaf, mid", "HEAD")
        self.commit()
        parts("app, leaf, mid", "HEAD~")
        for changed in (added.replace("first", "rewrite"), added.replace(ROW, ""),
                        added.replace(ROW, ROW * 2), added + "exit 1\n",
                        added.replace(ROW, ROW + "unknown third detects\n")):
            self.script.write_text(changed)
            parts(all_parts, "HEAD")
            self.call("git", "add", "tools/planted.sh")
            self.script.write_text(added)
            parts(all_parts, "HEAD")
            self.call("git", "reset", "-q", "HEAD", "--", "tools/planted.sh")
        self.script.chmod(0o644)
        parts(all_parts, "HEAD")
        self.script.chmod(0o755)
        self.call("git", "mv", "README.md", "shared.md")
        parts(all_parts, "HEAD")
        self.check("select", "missing-base", success=False)

    def test_focus(self):
        self.script.write_text(HEADER + ROW + "leaf first passes\nleaf second missing\nFAULTS\n")
        self.assertIn("passes", self.check("fault", "first", success=False))
        self.script.write_text(HEADER + ROW + "leaf second missing\nFAULTS\n")
        self.assertIn("first: detects failed", self.check("fault", "first"))
        self.check("fault", "absent", success=False)
        self.check("fault", success=False)

    def test_dispatch(self):
        log = self.root / "calls"
        wrapper = self.write("bin/cargo", f'''#!/bin/sh
echo "$1" >> "{log}"
PATH="$ORIGINAL_PATH" exec cargo "$@"
''')
        wrapper.chmod(0o755)
        self.env["ORIGINAL_PATH"] = self.env["PATH"]
        self.env["PATH"] = str(wrapper.parent) + os.pathsep + self.env["PATH"]
        result = self.check("plants", data=ROW + "leaf second detects\n")
        self.assertEqual(result.count(": detects failed"), 2)
        self.assertEqual(log.read_text().splitlines().count("test"), 1)
        self.call("cargo", "test", "--offline", "-p", "leaf")
        self.check("plants", data=ROW)
        for test in ("passes", "skipped", "missing"):
            self.check("plants", data=f"leaf fault {test}\n", success=False)
        self.check("plants", data="unknown fault detects\n", success=False)
        # A test broken in this build alone would seem to notice any fault.
        self.write("crates/leaf/tests/broken.rs",
                   '#[test] fn broken() { assert!(!cfg!(feature="planted")); }')
        self.assertIn("WITHOUT A FAULT", self.check("plants", data="leaf fault broken\n", success=False))
        # One that fails only beside others counts as it does alone.
        self.write("crates/leaf/tests/crowded.rs", """fn seen() {
            assert!(std::env::var_os("JSR_PLANT").is_none());
        }
        #[test] fn beside() { seen() }
        #[test] fn crowded() { seen(); assert!(!std::env::args().any(|a| a == "beside")); }""")
        self.assertIn("crowded: failed beside the others, passes alone",
                      self.check("plants", data="leaf fault crowded\nleaf fault beside\n"))
        self.write("crates/leaf/tests/duplicate.rs", "#[test] fn detects() { panic!() }")
        self.check("plants", data=ROW, success=False)
        self.write("crates/leaf/tests/duplicate.rs", "compile_error!(\"broken\");")
        self.check("plants", data=ROW, success=False)

    def test_faults_side_by_side(self):
        # A test with a fault takes a place for a moment. Whoever finds it taken ends without a word.
        body = """
fn hold(place: &str) {
    assert!(std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none(), "a screen");
    match std::env::var("JSR_PLANT") { Ok(fault) if fault != "useless" => {} _ => return }
    let place = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(place);
    if std::fs::create_dir(&place).is_err() { std::process::exit(3) }
    std::thread::sleep(std::time::Duration::from_millis(300));
    std::fs::remove_dir(&place).unwrap();
    panic!("noticed");
}
"""
        turns = body + """static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[test] fn three() { let _turn = TURN.lock(); hold("turn") }
#[test] fn four() { let _turn = TURN.lock(); hold("turn") }
"""
        self.write("crates/leaf/tests/check.rs", body + """
#[test] fn one() { hold("one") }
#[test] fn two() { hold("two") }
""")
        self.write("crates/leaf/tests/turns.rs", turns)
        self.env.update(DISPLAY=":77", WAYLAND_DISPLAY="wayland-77")
        # Faults of one test follow each other, and so do tests that take turns by a lock.
        out = self.check("plants", data="leaf a one\nleaf b two\nleaf c one\nleaf d three\nleaf e four\n")
        self.assertEqual(out.count(" failed\n"), 5, out)
        # Without the lock they meet: what is noticed only alone counts, and is named as such.
        self.write("crates/leaf/tests/turns.rs", turns.replace("Mutex<()>", "Mutex<u8>").replace("new(())", "new(0)"))
        self.assertIn(" failed, run alone\n", self.check("plants", data="leaf d three\nleaf e four\n"))
        # What nobody notices is a miss. The first of the list is shown with what its test said.
        out = self.check("plants", data="leaf a three\nleaf useless one\nleaf useless two\n", success=False)
        self.assertIn("test one ... ok", out)
        self.assertTrue(out.rstrip().endswith("PLANT DID NOT FAIL ITS OWN TEST: useless / one"), out)

    def test_built(self):
        options = ("built", "leaf", "--features", "planted", "--test", "check")
        out = self.check(*options, data="first detects\n")
        self.assertIn("first: detects failed", out)
        self.assertNotIn("debuginfo", out, "a planted build writes nothing for a debugger")
        self.assertIn("DID NOT FAIL", self.check(*options, data="first passes\n", success=False))
        self.assertIn("found 0", self.check(*options, data="first absent\n", success=False))
        # Without the switch the fault is not in the build.
        self.assertIn("DID NOT FAIL", self.check("built", "leaf", "--test", "check", data="first detects\n", success=False))
        self.check(*options, data="", success=False)
        self.check("built", "nobody", data="first detects\n", success=False)
        self.write("crates/leaf/tests/check.rs", "compile_error!(\"broken\");")
        self.assertNotIn("detects failed", self.check(*options, data="first detects\n", success=False))

    def test_ordinary_runs(self):
        """Once against a commit, twice without one, not again while nothing it can meet has changed."""
        for script in ("slow_check_time", "rules_self_check", "checks_self_test", "runner/checks/run"):
            self.write(f"tools/{script}.py", f"print('{script} ran')")
        self.write("crates/jsr/Cargo.toml", '[package]\nname = "jsr"\nversion = "0.1.0"\nedition = "2021"\n[features]\nletter = []\n'
                   '[[bin]]\nname = "letter"\npath = "src/bin/letter/main.rs"\nrequired-features = ["letter"]\n')
        self.write("crates/jsr/src/main.rs", "fn main() {}")
        self.write("crates/jsr/src/bin/letter/main.rs", 'fn main() {}\n#[test] fn window() { assert_eq!(include_str!("page.css"), "red") }')
        self.write("crates/jsr/src/bin/letter/page.css", "red")
        runs = self.root / "target/runs"
        self.write("crates/jsr/tests/line.rs", f"""#[test] fn line() {{
            use std::io::Write;
            for name in ["DISPLAY", "WAYLAND_DISPLAY"] {{ assert!(std::env::var_os(name).is_none(), "a screen") }}
            assert_ne!(std::env::var("XDG_RUNTIME_DIR").unwrap(), "/run/real");
            assert_ne!(std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap(), "unix:path=/run/real/bus");
            let mut f = std::fs::File::options().create(true).append(true).open("{runs}").unwrap();
            f.write_all(b"x").unwrap();
            assert!(!std::path::Path::new("data").is_file() || std::fs::read("data").unwrap() != b"bad");
            assert!(!std::path::Path::new("{runs}.bad").exists());
        }}""")
        self.env.update(DISPLAY=":77", WAYLAND_DISPLAY="wayland-77", XDG_RUNTIME_DIR="/run/real",
                        DBUS_SESSION_BUS_ADDRESS="unix:path=/run/real/bus")
        self.call("cargo", "generate-lockfile", "--offline")
        self.commit()
        count = lambda: len(runs.read_text())
        out = self.check("tests")
        self.assertIn("runner/checks/run ran", out)
        self.assertIn("passed in both runs", out)
        self.assertEqual(count(), 2)
        # Unchanged since. Only the window's own program changes with its page.
        self.write("crates/jsr/src/bin/letter/page.css", "blue")
        out = self.check("tests", "HEAD", success=False)
        self.assertIn("jsr line: unchanged since it passed today, 1 tests", out)
        self.assertIn("CHECK FAILED: tests failed: jsr letter+window (101)", out)
        self.assertNotIn("runner/checks/run ran", out)
        self.write("crates/jsr/src/bin/letter/page.css", "red")
        self.check("tests", "HEAD")
        self.assertEqual(count(), 2)
        # A file the program reads while it runs, a program beside it, a variable, another day: it runs again, once.
        self.write("crates/jsr/data", "good")
        self.check("tests", "HEAD")
        self.assertEqual(count(), 3)
        self.write("crates/jsr/src/main.rs", 'fn main() { println!("other") }')
        self.check("tests", "HEAD")
        self.assertEqual(count(), 4)
        self.env["LANG"] = "de_DE.UTF-8"
        self.check("tests", "HEAD")
        self.assertEqual(count(), 5)
        # What failed is no pass, and everything else still runs.
        self.write("crates/jsr/data", "bad")
        self.write("crates/jsr/src/bin/letter/page.css", "blue")
        for more in (6, 7):
            self.assertIn("tests failed: jsr letter+window (101), jsr line (101)", self.check("tests", "HEAD", success=False))
            self.assertEqual(count(), more)
        # Without a commit nothing kept counts.
        self.write("crates/jsr/data", "good")
        self.write("crates/jsr/src/bin/letter/page.css", "red")
        self.check("tests")
        self.assertEqual(count(), 9)
        # A run that failed takes back an earlier pass, also where nothing has changed that the check knows of.
        unknown = self.write("target/runs.bad", "")
        self.assertIn("tests failed: jsr line (101)", self.check("tests", success=False))
        self.assertEqual(count(), 11)
        unknown.unlink()
        self.check("tests", "HEAD")
        self.assertEqual(count(), 12)
        # Two runs that end differently are told.
        self.write("crates/jsr/tests/odd.rs", f"""#[test] fn odd() {{
            let seen = std::path::Path::new("{self.root}/target/seen");
            if !seen.exists() {{ std::fs::write(seen, "").unwrap() }} else {{ panic!() }} }}""")
        self.assertIn("tests failed: jsr odd (101)", self.check("tests", success=False))
        # What looks at the disk itself has its files there in every run, the others where it is quicker.
        for name in ("personal", "quick"):
            self.write(f"crates/jsr/tests/{name}.rs", f"""#[test] fn place_of_{name}() {{
                std::fs::write("{self.root}/target/{name}", std::env::temp_dir().to_str().unwrap()).unwrap();
                assert!(std::env::var("JSR_PLANT").is_err()) }}""")
        self.write("crates/jsr/tests/odd.rs", "")
        self.check("tests", "HEAD")
        where = {name: (self.root / "target" / name).read_text() for name in ("personal", "quick")}
        self.assertNotIn("/dev/shm/jsr-check-", where["personal"])
        if shutil.disk_usage("/dev/shm").free > 5 << 30:
            self.assertIn("/dev/shm/jsr-check-", where["quick"])
        # Also with a fault planted.
        (self.root / "target/personal").unlink()
        self.check("built", "jsr", "--test", "personal", data="fault place_of_personal\n")
        self.assertNotIn("/dev/shm/jsr-check-", (self.root / "target/personal").read_text())
        # What passed with its files in memory says nothing of the disk.
        other = self.write("tools/other.py", f"import sys\nsys.path.insert(0, {str(RUNNER.parent)!r})\n" + RUNNER.read_text().replace('ON_DISK = {"folder_absence"', 'ON_DISK = {"quick", "folder_absence"'))
        said = self.call(sys.executable, "-I", "-B", str(other), "tests", "HEAD")
        self.assertIn("jsr personal: unchanged", said)
        if "/dev/shm/jsr-check-" in where["quick"]:
            self.assertNotIn("jsr quick: unchanged", said)
        # The check runner's own checks come with its files.
        self.write("tools/runner/runner.py", "")
        self.write("crates/jsr/tests/odd.rs", "")
        self.assertIn("runner/checks/run ran", self.check("tests", "HEAD"))


if __name__ == "__main__":
    unittest.main()
