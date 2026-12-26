#!/usr/bin/env python3
"""Prove each standalone fast-check stage runs and propagates its own failure."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile

STUB = '''#!/usr/bin/env python3
import json, os, sys
from pathlib import Path
args = sys.argv[1:]
log = Path(os.environ["OCR_CHECK_LOG"])
previous = [json.loads(s) for s in log.read_text().splitlines()] if log.exists() else []
with log.open("a") as f:
    f.write(json.dumps(args) + "\\n")
if args[0] == "test":
    stage = "test" + str(1 + sum(a[0] == "test" for a in previous))
elif args[0] == "clippy":
    stage = "windows" if "--target" in args else "clippy"
else:
    stage = args[0]
failed = stage == os.environ.get("OCR_CHECK_FAULT")
if args[0] == "test":
    print("test check_fixture ... " + ("FAILED" if failed else "ok"))
sys.exit(1 if failed else 0)
'''


def main():
    repo = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    program = sys.argv[2] if len(sys.argv) > 2 else "jsr-ocr"
    with tempfile.TemporaryDirectory(prefix="ocr-check-plants-") as temporary:
        root = Path(temporary)
        cargo = root / "cargo"
        cargo.write_text(STUB)
        cargo.chmod(0o755)
        for stage in ("", "build", "clippy", "test1", "test2", "fmt", "windows"):
            log = root / "calls.jsonl"
            log.unlink(missing_ok=True)
            result = subprocess.run(["sh", str(repo / "tools/ocr_check.sh"), *sys.argv[2:]], cwd=root,
                                    env={**os.environ, "PATH": str(root) + os.pathsep + os.environ["PATH"],
                                         "OCR_CHECK_LOG": str(log), "OCR_CHECK_FAULT": stage},
                                    capture_output=True, text=True)
            calls = [json.loads(s) for s in log.read_text().splitlines()]
            if (result.returncode != 0) != bool(stage):
                raise RuntimeError(f"standalone check lost failure {stage!r}:\n{result.stdout}{result.stderr}")
            if [a[0] for a in calls] != ["build", "clippy", "test", "test", "fmt", "clippy"]:
                raise RuntimeError("standalone fast-check stage absent: " + repr(calls))
            if any(f"programs/{program}/Cargo.toml" not in a for a in calls):
                raise RuntimeError("standalone manifest not checked")
            if "x86_64-pc-windows-msvc" not in calls[-1] or any("--offline" not in a for a in calls if a[0] != "fmt"):
                raise RuntimeError("Windows or offline check absent")
            print(f"standalone {program} fast-check plant {stage or 'clean control'}: {'failure propagated' if stage else 'passed'}", flush=True)


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError) as error:
        sys.exit(f"CHECK FAILED: {error}")
