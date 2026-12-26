"""Say how long the fast check took beside what it usually takes, so that slow growth is seen. Fails nothing.

Usage: check_time.py <seconds> <passed: 1 or 0> [the commit given to check.sh] | --self-test
Keeps a line per passed run in $JSR_DATA/check-times.tsv, only where that folder already exists.
"""
import os
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

DAY = 86400


def size(chosen, every):
    """Only checks of about the same reach compare. A part's name would lose its past when it is renamed."""
    return "one part" if chosen == 1 else "most parts" if 2 * chosen > every else "some parts"


def usual(book, reach, now):
    """What this reach took in the last week, and two to four weeks ago. Too few runs say nothing."""
    recent, before = [], []
    for line in book.read_text(errors="replace").splitlines() if book.is_file() else []:
        try:
            at, seconds, kind = line.split("\t")
            age, seconds = (now - int(at)) / DAY, int(seconds)
        except (ValueError, OverflowError):
            continue
        if kind == reach and 0 <= age:
            (recent if age <= 7 else before if 14 <= age <= 28 else []).append(seconds)
    return [f"{statistics.median(found):.0f} s {when}" for found, when in
            ((recent, "this past week"), (before, "two to four weeks ago")) if len(found) >= 3]


def compare(data, seconds, passed, chosen, every, now):
    """The line to print, if there is one. Keeps this run if it passed and checked anything."""
    if not chosen:
        return ""
    book, reach = data / "check-times.tsv", size(chosen, every)
    told = usual(book, reach, now)
    if passed and data.is_dir() and (book.is_file() or not book.exists()):
        with book.open("a") as file:
            file.write(f"\n{now}\t{seconds}\t{reach}")  # On a line of its own, whatever stands before it.
    return f"usual for {reach}: {', '.join(told)}" if told else ""


def self_test():
    with tempfile.TemporaryDirectory() as folder:
        data, now = Path(folder), 100 * DAY
        book = data / "check-times.tsv"
        assert compare(data / "none", 9, True, 1, 20, now) == "" and not (data / "none").exists()
        rows = [(1, 300), (2, 320), (3, 900), (10, 5), (15, 180), (20, 200), (27, 190), (40, 5), (-1, 5)]
        kept = "damaged\n" + "".join(f"{now - age * DAY}\t{seconds}\tone part\n" for age, seconds in rows) + f"{now}\t7\tsome pa"
        book.write_text(kept)
        line = "usual for one part: 320 s this past week, 190 s two to four weeks ago"
        assert compare(data, 9, False, 1, 20, now) == line and compare(data, 9, True, 0, 20, now) == ""
        assert book.read_text() == kept, "only a passed run that checked something is kept"
        assert compare(data, 9, True, 1, 20, now) == line and book.read_text() == f"{kept}\n{now}\t9\tone part"
        assert compare(data, 9, True, 2, 20, now) == ""
    assert [size(n, 20) for n in (1, 2, 10, 11, 20)] == ["one part", "some parts", "some parts"] + ["most parts"] * 2
    print("check times passed")


def main():
    select = [sys.executable, "-I", "-B", "tools/checks.py", "select", *sys.argv[3:]]
    chosen = subprocess.run(select, check=True, capture_output=True, text=True).stdout.count("\n  ")
    data = Path(os.environ.get("JSR_DATA") or Path.home() / "dev/justsearch-rs-data")
    every = len(list(Path("crates").glob("*/Cargo.toml")))
    line = compare(data, int(sys.argv[1]), sys.argv[2] == "1", chosen, every, int(time.time()))
    if line:
        print(line)


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        self_test()
    else:
        try:
            main()
        except (OSError, ValueError, IndexError, subprocess.CalledProcessError) as error:
            print(f"check times: not compared ({error})")
