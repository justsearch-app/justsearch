#!/usr/bin/env python3
"""slow_computer.py <folder of programs> [--files N] [--keep FOLDER]

What everyday work costs with a large collection, counted: files looked at, files opened and
processor time. A count is the same on a fast and on a slow computer, a clock is not; so this finds
work that grows with the whole collection where only little changed. The programs run at a quarter
of one core (systemd, where there is one), so that limits by the clock are met as well.

Needs jsr and jsr-run in the folder, strace and Linux. Everything lies in a folder of its own that
is removed at the end; the person's folders, settings and index are never touched.
"""
import argparse
import json
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

LOOKED = {"stat", "lstat", "newfstatat", "statx", "access", "faccessat", "faccessat2", "readlink", "readlinkat"}
OPENED = {"open", "openat", "openat2"}
# What a case may cost with 40,000 files in the collection. Set from measurements with room for
# another file system, never to make a change pass: a raised number needs its reason in the commit.
LIMITS = {
    "status, nothing changed": dict(looked=1_000, opened=200, cpu=1.0),
    "check, nothing changed": dict(looked=150_000, opened=45_000, cpu=4.0),
    "most of it taken out": dict(looked=400_000, opened=6_000, cpu=25.0),
    "status, small collection": dict(looked=1_000, opened=200, cpu=1.0),
}
WORDS = "invoice garden river contract summer kitchen letter train window paper music doctor school insurance holiday recipe".split()


class Computer:
    def __init__(self, programs, home, quota):
        self.programs, self.home = programs, home
        for name in ("config", "data", "state", "cache", "run", "files"):
            (home / name).mkdir(parents=True, exist_ok=True)
        (home / "run").chmod(0o700)
        self.env = dict(PATH="/usr/bin:/bin", LANG="C.UTF-8", HOME=str(home), XDG_CONFIG_HOME=str(home / "config"),
                        XDG_DATA_HOME=str(home / "data"), XDG_STATE_HOME=str(home / "state"),
                        XDG_CACHE_HOME=str(home / "cache"), XDG_RUNTIME_DIR=str(home / "run"))
        self.slow = []
        if quota and shutil.which("systemd-run") and os.environ.get("XDG_RUNTIME_DIR"):
            self.slow = ["systemd-run", "--user", "--scope", "-q", f"--property=CPUQuota={quota}%", "--", "env", "-i"]
            self.slow += [f"{k}={v}" for k, v in self.env.items()]

    def run(self, *words, counted=False, slow=False):
        """One command: seconds, processor seconds and, counted, the calls that ask for files."""
        command = [str(self.programs / "jsr"), *words]
        with tempfile.TemporaryDirectory(dir=self.home) as folder:
            table = Path(folder) / "calls"
            if counted:
                command = ["strace", "-f", "-c", "-S", "calls", "-e", "trace=%file", "-o", str(table), *command]
            env = self.env
            if slow and self.slow:
                command, env = [*self.slow, *command], None
            began, before = time.monotonic(), os.times()
            done = subprocess.run(command, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            after = os.times()
            found = dict(seconds=time.monotonic() - began, code=done.returncode, out=done.stdout, err=done.stderr,
                         cpu=after.children_user + after.children_system - before.children_user - before.children_system)
            if counted:
                calls = {}
                for line in table.read_text().splitlines():
                    parts = line.split()
                    if len(parts) >= 5 and re.fullmatch(r"\d+", parts[3]):
                        calls[parts[-1]] = int(parts[3])
                found["looked"] = sum(n for name, n in calls.items() if name in LOOKED)
                found["opened"] = sum(n for name, n in calls.items() if name in OPENED)
        if done.returncode not in (0, 3):
            raise SystemExit(f"CHECK FAILED: jsr {' '.join(words)} ended with {done.returncode}: {done.stderr[-600:]}")
        return found


def collection(files, many):
    """A person's few files, and beside them the many small ones of programs, in an ordinary folder: a new choice leaves AppData out."""
    chance = random.Random(1317)
    text = lambda n: " ".join(chance.choice(WORDS) for _ in range(n))
    own = files / "Documents"
    own.mkdir(parents=True)
    for n in range(60):
        (own / f"letter {n}.txt").write_text(f"{text(120)} kingfisher{n}\n")
    for n in range(many):
        folder = files / "Programs" / f"program{n % 37}" / f"part{n % 409}"
        folder.mkdir(parents=True, exist_ok=True)
        (folder / f"item{n}.{('js', 'json', 'txt', 'css')[n % 4]}").write_text(f"{text(30)} token{n}\n")


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("programs", type=Path)
    ask.add_argument("--files", type=int, default=40_000)
    ask.add_argument("--keep", type=Path, help="leave the folder here, or use the one that lies here")
    ask.add_argument("--quota", type=int, default=25, help="percent of one core for the timed runs")
    ask.add_argument("--json", type=Path)
    a = ask.parse_args()
    if not shutil.which("strace"):
        raise SystemExit("slow computer: not run, strace is missing")
    root = a.keep or Path(tempfile.mkdtemp(prefix="jsr-slow-"))
    try:
        found = cases(a, root)
    finally:
        if not a.keep:
            shutil.rmtree(root, ignore_errors=True)
    if a.json:
        a.json.write_text(json.dumps(found, indent=1))
    wrong = 0
    for case, cost in found.items():
        over = [f"{name} {cost[name]:g} over {most}" for name, most in LIMITS[case].items() if cost[name] > most]
        wrong += bool(over)
        print(f"{case}: looked at {cost['looked']:,}, opened {cost['opened']:,}, {cost['cpu']:.1f} s of a core, "
              f"{cost['seconds']:.1f} s at {a.quota} %" + (f"  TOO MUCH: {'; '.join(over)}" if over else ""))
    if wrong:
        raise SystemExit("CHECK FAILED: slow computer")
    print("slow computer: passed")


def cases(a, root):
    computer = Computer(a.programs.resolve(), root / "home", a.quota)
    files = root / "home" / "files"
    if not (files / "Documents").is_dir():
        collection(files, a.files)
        computer.run("folders", "add", str(files))
        computer.run("run")
        # The check after a first reading makes sure of the contents once more; those after it are the everyday ones.
        computer.run("run", "--light")
    held = json.loads(computer.run("state", "--json")["out"])["files"]["listed"]
    if held < a.files:
        raise SystemExit(f"CHECK FAILED: slow computer: only {held} of {a.files} files are in the index, nothing was measured")
    found = {}

    def cost(case, *words, before=None):
        """Counted in one run and timed in another, slow one, each from the same state."""
        kept = root / "kept"
        if before:
            shutil.copytree(root / "home" / "data", kept / "data")
            shutil.copytree(root / "home" / "config", kept / "config")
            before()
        counted = computer.run(*words, counted=True)
        if before:
            for name in ("data", "config"):
                shutil.rmtree(root / "home" / name)
                shutil.move(kept / name, root / "home" / name)
            shutil.rmtree(kept)
            before()
        timed = computer.run(*words, slow=True)
        found[case] = dict(looked=counted["looked"], opened=counted["opened"], cpu=timed["cpu"] or counted["cpu"],
                           seconds=timed["seconds"])

    cost("status, nothing changed", "state", "--json")
    cost("check, nothing changed", "run", "--light")

    def narrow():
        computer.run("folders", "add", str(files / "Documents"))
        computer.run("folders", "remove", str(files))

    cost("most of it taken out", "run", before=narrow)
    said = computer.run("search", "mine", "kingfisher7", "--json")["out"]
    answer = sum("path" in json.loads(line) for line in said.splitlines())
    left = json.loads(computer.run("state", "--json")["out"])["files"]["listed"]
    if answer != 1 or left != 60:
        raise SystemExit(f"CHECK FAILED: slow computer: {answer} hits and {left} files after taking out: {said[:300]}")
    computer.run("check", "mine")
    cost("status, small collection", "state", "--json")
    return found


if __name__ == "__main__":
    sys.exit(main())
