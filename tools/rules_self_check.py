#!/usr/bin/env python3
"""Prove the check of rule 8 accepts clean copies and reject planted faults; never edit the checkout."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def check(script, copy, rule=None):
    result = subprocess.run([sys.executable, "-I", "-B", str(script), str(copy)],
                            capture_output=True, text=True)
    output = result.stdout + result.stderr
    if rule is None:
        ok = result.returncode == 0 and "rule 8:" in output
    else:
        failures = [line for line in output.splitlines() if line.startswith("RULE BROKEN:")]
        ok = result.returncode == 1 and failures and all(f"rule {rule}:" in line for line in failures)
    if not ok:
        raise RuntimeError(f"unexpected rules result (exit {result.returncode}, expected rule {rule}):\n{output}")


def main():
    if len(sys.argv) > 2:
        sys.exit("usage: rules_self_check.py [checkout]")
    repo = Path(sys.argv[1] if len(sys.argv) == 2 else ".").resolve()
    script = repo / "tools/rules_check.py"
    with tempfile.TemporaryDirectory(prefix="rules-self-") as temporary:
        copy = Path(temporary)
        # Copy only the inputs this checker reads, not build products, vendor or saved data.
        shutil.copyfile(repo / "Cargo.toml", copy / "Cargo.toml")
        for source in (repo / "crates").rglob("*"):
            if source.is_file() and source.name == "Cargo.toml":
                target = copy / source.relative_to(repo)
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(source, target)
        check(script, copy)
        print("rules self-check 8: clean copy accepted", flush=True)

        # Each independent plant is removed before checking the clean copy again.
        cases = [
            (2, "unsafe in another part", "crates/sys/src/second.rs", "unsafe fn fault() {}\n"),
            (2, "unsafe outside the binding", "crates/confine/src/second.rs", "fn fault() { unsafe {} }\n"),
            (2, "test exemption", "crates/sys/tests/permission.rs", "#![allow(\n unsafe_code)]\n"),
            (8, "same layer", "crates/tokenize/Cargo.toml", "\n[build-dependencies]\njsr-sys.workspace = true\n"),
            (8, "higher layer", "crates/tokenize/Cargo.toml", "\n[dev-dependencies]\njsr-engine.workspace = true\n"),
            (8, "target dependency", "crates/tokenize/Cargo.toml", '\n[target.\'cfg(windows)\'.dependencies]\njsr-extract.workspace = true\n'),
            (8, "target dev dependency", "crates/tokenize/Cargo.toml", '\n[target.\'cfg(windows)\'.dev-dependencies]\njsr-store.workspace = true\n'),
            (8, "renamed target build dependency", "crates/tokenize/Cargo.toml", '\n[target.\'cfg(unix)\'.build-dependencies]\nother = { package = "jsr-office", version = "0.1" }\n'),
            (8, "unplaced part", "crates/unplaced/Cargo.toml", '[package]\nname = "jsr-unplaced"\n'),
            (9, "reader creates files", "crates/extract/src/rule_fault.rs", 'fn fault() { std::fs::write("outside", b""); }\n'),
            (9, "CLI without an owner appends", "crates/jsr/src/rule_fault.rs", 'fn fault() { std::fs::OpenOptions::new().append(true).open("outside"); }\n'),
            (9, "reader takes a place", "crates/walk/src/rule_fault.rs", 'fn fault() { jsr_sys::owned::ensure(path, kind); }\n'),
            (9, "imported by name", "crates/extract/src/rule_fault.rs", 'use std::fs::write; fn fault() { write("outside", b""); }\n'),
            (9, "renamed import", "crates/extract/src/rule_fault.rs", 'use std::{path::Path, fs::{rename as move_file, File}}; fn fault() { move_file("from", "to"); }\n'),
            (9, "directory builder", "crates/extract/src/rule_fault.rs", 'use std::fs::DirBuilder; fn fault() { let mut dirs = DirBuilder::new(); dirs.recursive(true); dirs.create("outside"); }\n'),
        ]
        for rule, name, relative, plant in cases:
            target = copy / relative
            original = target.read_text() if target.exists() else None
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text((original or "") + plant)
            check(script, copy, rule)
            if original is None:
                target.unlink()
                if relative.startswith("crates/unplaced/"):
                    target.parent.rmdir()
            else:
                target.write_text(original)
            check(script, copy)
            print(f"rules self-check {rule}: {name} rejected; clean copy accepted", flush=True)

    print("rules self-check passed")


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError) as error:
        sys.exit(f"CHECK FAILED: {error}")
