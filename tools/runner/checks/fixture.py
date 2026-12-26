"""A suite that builds a small artifact, reports cases and can leave a child running."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import time


def write(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content)


def main():
    parser = argparse.ArgumentParser()
    for key in ("checkout", "evidence", "tmp", "suite", "old", "observer", "data", "gate", "delay-file", "nested-command"):
        parser.add_argument("--" + key, type=Path)
    parser.add_argument("--value", default="")
    parser.add_argument("--case", default="sample")
    parser.add_argument("--mode", default="normal")
    parser.add_argument("--exit", type=int, default=0)
    parser.add_argument("--sleep", type=float, default=0)
    args = parser.parse_args()
    repo, evidence = args.checkout, args.evidence
    assert Path.cwd().resolve() == args.suite.resolve(), "wrong suite working directory"
    assert not any(evidence.iterdir()), "evidence folder was not empty"
    if args.tmp:
        assert not any(args.tmp.iterdir()), "temporary folder was not empty"
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repo, text=True).strip()
    status = subprocess.check_output(["git", "status", "--porcelain"], cwd=repo, text=True)
    assert not status, status
    assert not (repo / "untracked-input").exists()
    if args.tmp:
        assert Path(os.environ["TMPDIR"]).resolve() == args.tmp.resolve()
    build = (repo / "input.txt").read_text()
    write(repo / "target/release/sample-program", "program built from " + build)
    write(repo / "target/release/examples/sample-example", "example built from " + build)
    write(repo / "target/own-dir/release/sample-other", "other built from " + build)
    write(repo / "build-output/release/examples/sample-custom", "custom built from " + build)
    write(repo / "target/x86_64-unknown-linux-gnu/release/deps/sample-deps", "deps built from " + build)
    old = (args.old / "target/release/old-program").read_text() if args.old else None
    child = None
    if args.mode in ("stall", "stall-first"):
        if args.mode == "stall" or not list(args.observer.glob("run-*.json")):
            child = subprocess.Popen([sys.executable, "-I", "-B", "-c", "import time; time.sleep(25)",
                                      str(args.observer)])
    event = {"pid": os.getpid(), "child": child.pid if child else None, "checkout": str(repo),
             "evidence": str(evidence), "tmp": str(args.tmp), "old_checkout": str(args.old),
             "head": head, "input": build, "old": old, "argument": args.value, "case": args.case,
             "named": os.getenv("RUNNER_CHECK_NAMED"), "extra": os.getenv("RUNNER_CHECK_EXTRA"),
             "path": bool(os.getenv("PATH")), "home": bool(os.getenv("HOME")),
             "data": args.data.read_text() if args.data else None}
    if args.observer:
        pending = args.observer / f".{os.getpid()}.json"
        write(pending, json.dumps(event))
        pending.rename(args.observer / f"run-{os.getpid()}.json")
    print("fixture stdout: unique stream marker", flush=True)
    print("fixture stderr: another stream marker", file=sys.stderr, flush=True)
    if args.gate:
        deadline = time.monotonic() + 16
        while not args.gate.is_file() and time.monotonic() < deadline:
            time.sleep(0.025)
        assert args.gate.is_file(), "fixture did not receive its gate"
    if child:
        child.wait()
    time.sleep(float(args.delay_file.read_text()) if args.delay_file else args.sleep)
    if args.nested_command:
        subprocess.run(["sh", args.nested_command], check=True)
    rows = {
        "normal": [{"scenario": "alpha", "case": args.case, "status": "OK", "elapsed": 1.234}],
        "mixed": [
            {"scenario": "alpha", "case": "short", "status": "pAsS", "elapsed": 1.234},
            {"scenario": "alpha", "case": "long", "status": "PASSED", "elapsed": 9.876},
            {"scenario": "beta", "case": "medium", "status": "ok", "elapsed": 4.567}],
        "failure": [
            {"scenario": "alpha", "case": "good", "status": "pass"},
            {"scenario": "alpha", "case": "broken", "status": "ERROR"},
            {"scenario": "alpha", "case": "unclear", "status": "skipped"}],
        "uncertain": [
            {"scenario": "alpha", "case": "good", "status": "pass"},
            {"scenario": "alpha", "case": "missing"},
            {"scenario": "alpha", "case": "unknown", "status": "mystery"}],
        "empty": [],
    }.get(args.mode, [{"scenario": "alpha", "case": "recovered", "status": "pass"}])
    write(evidence / "results.json", json.dumps({"rows": rows, "observation": event}))
    write(evidence / "kept/small.txt", "retained fixture")
    write(evidence / "not-selected.txt", "unselected fixture")
    if args.mode == "oversize":
        write(evidence / "kept/large.bin", "Z" * 8192)
    if args.mode == "links":
        os.symlink(args.suite / "fixture.py", evidence / "kept/link.txt")
    return args.exit


if __name__ == "__main__":
    sys.exit(main())
