#!/usr/bin/env python3
"""Challenge each new structural check in disposable copies, through actual rules.sh."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def check(root, reason=None):
    result = subprocess.run(["sh", "tools/rules.sh", "--structure-only"], cwd=root,
                            capture_output=True, text=True)
    errors = [line for line in (result.stdout + result.stderr).splitlines() if line.startswith("RULE BROKEN:")]
    if reason is None:
        ok = result.returncode == 0 and not errors
    else:
        ok = result.returncode != 0 and any(reason in line for line in errors)
    if not ok:
        raise RuntimeError(f"structural plant expected {reason!r}, exit {result.returncode}:\n{result.stdout}{result.stderr}")


def main():
    repo = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    with tempfile.TemporaryDirectory(prefix="ocr-rules-") as folder:
        copy = Path(folder)
        shutil.copyfile(repo / "Cargo.toml", copy / "Cargo.toml")
        for base in ("crates", "programs", "tools"):
            for source in (repo / base).rglob("*"):
                if not source.is_file():
                    continue
                if base == "tools" and source.name not in ("rules.sh", "rules_check.py", "ocr_rules.py"):
                    continue
                if base == "crates" and source.name not in ("Cargo.toml", "README.md") and not ({"recognize", "embed"} & set(source.parts)):
                    continue
                if base == "programs" and (source.suffix != ".rs" and source.name != "Cargo.toml"
                                           or "target" in source.relative_to(repo).parts):
                    continue
                dest = copy / source.relative_to(repo)
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(source, dest)
        check(copy)
        print("P4-5 structural control: rules.sh accepts clean copy", flush=True)
        cases = [
            ("runtime dependency", "crates/recognize/Cargo.toml", '\n[target.\'cfg(windows)\'.build-dependencies]\nexecutor = { package = "ort", version = "2" }\n', "recognize names runtime dependency"),
            ("runtime type", "crates/recognize/src/lib.rs", '\nfn planted(_: ort::session::Session) {}\n', "recognize names a runtime type"),
            ("second native file", "programs/jsr-ocr/src/second.rs", 'unsafe fn planted() {}\n', "native code outside"),
            ("embed native code", "programs/jsr-embed/src/second.rs", 'unsafe fn planted() {}\n', "native code outside"),
            ("embed runtime type", "crates/embed/src/lib.rs", '\nfn planted(_: ort::session::Session) {}\n', "embed names a runtime type"),
            ("extra native permission", "programs/jsr-ocr/src/second.rs", '#![allow(unsafe_code)]\n', "native code outside"),
        ]
        for name, relative, text, reason in cases:
            target = copy / relative
            original = target.read_text() if target.exists() else None
            target.write_text((original or "") + text)
            check(copy, reason)
            if original is None:
                target.unlink()
            else:
                target.write_text(original)
            check(copy)
            print(f"P4-5 plant {name}: rules.sh rejected; clean control passed", flush=True)


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError) as error:
        sys.exit(f"CHECK FAILED: {error}")
