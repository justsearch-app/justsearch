#!/usr/bin/env python3
"""Run, without a fault, the tests that exist only in the planted build and that no fault names.

The fast check never builds them and the planted check runs only what its table names, so
without this a test such as "a drive that is away is not called gone" is written and never run.
"""

import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import checks  # noqa: E402

TEST = re.compile(r"((?:^[ \t]*#\[[^\n]*\]\n)+)[ \t]*(?:pub )?fn (\w+)", re.M)
MODULE = re.compile(r'^#\[cfg\((?!not)[^\n]*"planted"[^\n]*\]\n(?:#\[[^\n]*\]\n)*mod \w+ \{\n(.*?)^\}', re.M | re.S)
ONLY_PLANTED = re.compile(r'#\[cfg\((?!not)[^\n]*"planted"')


def only_planted(source):
    """The names of the tests a source file has only in the planted build."""
    names = {name for marks, name in TEST.findall(source) if "#[test]" in marks and ONLY_PLANTED.search(marks)}
    for body in MODULE.findall(source):
        names |= {name for marks, name in TEST.findall(body) if "#[test]" in marks}
    return names


def self_test():
    source = """#[cfg(feature = "planted")]
#[test]
fn seen() {}
#[test]
fn ordinary() {}
#[cfg(not(feature = "planted"))]
#[test]
fn other_build() {}
#[cfg(feature = "planted")]
fn helper() {}
#[cfg(all(feature = "planted", target_os = "linux"))]
mod inner {
    #[test]
    fn inside() {}
    fn helper() {}
}
#[test]
#[cfg(feature = "planted")]
fn marked_after() {}
"""
    found = only_planted(source)
    if found != {"seen", "inside", "marked_after"}:
        raise RuntimeError(f"planted_only.py reads its own example wrongly: {sorted(found)}")


def main():
    self_test()
    named = set(re.findall(r"\w+", Path("tools/planted.sh").read_text()
                           + Path("crates/jsr/src/bin/letter/checks/plants.sh").read_text()))
    # No test needs a screen, and none may reach the one of whoever works here.
    env = {name: value for name, value in os.environ.items() if name not in ("JSR_PLANT", "DISPLAY", "WAYLAND_DISPLAY")}
    own = []
    wanted = set()
    for part in checks.workspace_parts()[1].values():
        home = Path(part["manifest_path"]).parent
        names = set()
        for file in [*home.glob("src/**/*.rs"), *home.glob("tests/**/*.rs")]:
            names |= only_planted(file.read_text()) - named
        if names:
            own.append(part)
            wanted |= names
    # A test's file can stand in one part and be built into the tests of another.
    ran = set()
    for part in own:
        home = Path(part["manifest_path"]).parent
        for exe in checks.test_binaries([part], "--features", "planted")[part["id"]]:
            listing = checks.capture([exe, "--list", "--format", "terse"], cwd=home, env=env)
            listing.check_returncode()
            tests = [line.removesuffix(": test") for line in listing.stdout.splitlines() if line.endswith(": test")]
            tests = sorted(name for name in tests if name.split("::")[-1] in wanted)
            if not tests:
                continue
            result = checks.capture([exe, *tests, "--exact", "--color", "never"], cwd=home, env=env)
            print(result.stdout, flush=True)
            if result.returncode or f"test result: ok. {len(tests)} passed; 0 failed; 0 ignored;" not in result.stdout:
                raise RuntimeError(f"{part['name']}: a test of the planted build fails without a fault")
            ran |= {name.split("::")[-1] for name in tests}
    if wanted - ran:
        raise RuntimeError(f"not in any test program: {sorted(wanted - ran)}")
    print(f"tests only the planted build has and no fault names: {len(ran)} passed")


if __name__ == "__main__":
    try:
        main()
    except RuntimeError as error:
        sys.exit(str(error))
