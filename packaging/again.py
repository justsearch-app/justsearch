#!/usr/bin/env python3
"""again.py <older.deb> <newer.deb> <folder of documents>... [--news FILE]

Whether the newer version reads the files again that the older one has read, and whether packaging/news.json says so.
People agree to such an update separately, so its `again_before` has to be right. The older program makes an index in
a home of its own, the newer one goes on with it. Give documents of every kind: each has a reader of its own."""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent


def number(version):
    return tuple(int(part) for part in version.split("."))


def main():
    ask = argparse.ArgumentParser(usage=__doc__)
    ask.add_argument("older", type=Path)
    ask.add_argument("newer", type=Path)
    ask.add_argument("documents", type=Path, nargs="+")
    ask.add_argument("--news", type=Path, default=REPO / "packaging/news.json")
    a = ask.parse_args()
    news = json.loads(a.news.read_text(encoding="utf-8"))
    with tempfile.TemporaryDirectory(prefix="justsearch-again-") as work:
        work = Path(work)
        home = work / "home"
        for i, folder in enumerate(a.documents):
            shutil.copytree(folder, home / "Documents" / str(i))
        env = dict(PATH="/usr/bin:/bin", HOME=str(home), LC_ALL="C.UTF-8")

        def jsr(program, *words):
            return subprocess.run([program, "--installed", *words], env=env, capture_output=True, text=True, check=True).stdout

        def read(program):
            """How many files its readers opened until nothing was left."""
            total = 0
            for _ in range(20):
                report = [line for line in jsr(program, "run").splitlines() if line.startswith("report ")]
                now = sum(json.loads(line[7:])["readers_run"] for line in report)
                total += now
                if not now:
                    return total
            sys.exit("the runs come to no end")

        programs = []
        for name, package in [("older", a.older), ("newer", a.newer)]:
            subprocess.run(["dpkg-deb", "-x", package, work / name], check=True)
            programs.append(work / name / "usr/lib/justsearch-desktop/jsr")
        jsr(programs[0], "folders", "add", home / "Documents")
        first, again = read(programs[0]), read(programs[1])
        older = subprocess.run(["dpkg-deb", "-f", a.older, "Version"], check=True, capture_output=True, text=True).stdout.strip()
    said = bool(news.get("again_before")) and number(older) < number(news["again_before"])
    print(f"{older} read {first} files, {news['version']} reads {again} of them again; news.json says {'so' if said else 'nothing of it'}")
    if not first:
        sys.exit("the older version read nothing, so this says nothing")
    if bool(again) != said:
        sys.exit("packaging/news.json has to say in again_before what is true")


os.umask(0o077)
main()
