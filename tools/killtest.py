#!/usr/bin/env python3
"""Kill safety (docs/building-and-checks.md, measure E).

Usage: python3 -I -B tools/killtest.py <jsr> <source-folder> <work-dir> <first-seed> <last-seed>
Per seed: 60 files copied to <work-dir>/<seed>/folder. Even seeds kill a first run; odd seeds
index first, change the folder, then kill the re-run. `jsr index --commit-every 7` is killed
(SIGKILL) at a seeded moment, up to twice, then runs to the end. Each seed measures an
unkilled run from the same starting index and folder to set its kill window. After every kill:
- the index folder may be missing only if it did not exist before that run;
- `jsr check` passes, and its generation is at least the last one any run reported committed;
- `jsr search` answers (exit 0);
- every file in the index equals that file's record in a fresh index of the folder before or
  after the changes, and every path present both before and after is in the index;
- if nothing was cut: every file of a dump taken right after the run's last "committed" line is
  still in the index, in that version or the version after the changes (a file the changes
  removed may be gone).
At the end the index equals the fresh one after, with the same first 10 for 5 queries.
Seeds with seed % 4 == 3 (a stand-in for power loss): after each kill, if the `finished` record
still names the last generation reported (in this run or before it), files the index directory
gained since that report are each cut to half or removed; files of a generation the record names
finished are durable and left alone. The directory listing is taken when the driver reads the
"committed" line, so a file written just after it is never cut.
This power-loss stand-in applies only to the old form, not a folder with the new marker;
the new store flushes content before publishing names and tests unsaved writes in its disk model.
Seeds with seed % 10 == 9: after the end, one byte in a file holding a live record is changed:
check must report damage (exit 2); search must either report damage or return the right answer.
Only <work-dir> is written. Exit status 1 if any seed fails.
"""
import json, os, random, shutil, signal, struct, subprocess, sys, threading, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import common
import workers


def finished_generation(ix):
    """The generation in <ix>/finished (magic, u64 LE, CRC); 0 if missing or unreadable."""
    try:
        b = (Path(ix) / "finished").read_bytes()
    except OSError:
        return 0
    return struct.unpack_from("<Q", b, 8)[0] if len(b) == 20 else 0


def killed_run(jsr, folder, ix, delay, rnd, powerloss, acked):
    """Returns (finished, cut files, highest generation reported committed, snapshot).
    `acked`: the generation already reported finished before this run. The snapshot is a dump
    taken right after the last "committed" line (None if none or if the dump failed)."""
    state = {"files": set(os.listdir(ix)) if ix.exists() else set(), "reported": acked, "snap": None}
    p = subprocess.Popen([jsr, "index", str(folder), str(ix), "--commit-every", "7"], stdout=subprocess.PIPE, text=True)

    def reader():
        for line in p.stdout:
            if line.startswith("committed"):
                state["files"] = set(os.listdir(ix))
                state["reported"] = max(state["reported"], int(line.split()[1]))
                try:
                    state["snap"] = common.dump(jsr, ix)
                except (RuntimeError, OSError, subprocess.SubprocessError):
                    state["snap"] = None
    t = threading.Thread(target=reader, daemon=True)
    t.start()
    time.sleep(delay)
    finished = p.poll() is not None
    if not finished:
        os.kill(p.pid, signal.SIGKILL)
    p.wait()
    t.join(timeout=5)
    cut = []
    # The stand-in for power loss cuts or
    # removes files by name and relies on the old form's `finished` record to know what was
    # durable. It is not a possible state of the new store, whose files are flushed before their
    # names are published; an index folder of the new form (known by its marker, the first thing
    # created there) is left as the kill left it.
    new_form = (ix / "justsearch-index").exists() or (ix / "justsearch-index.new").exists()
    if powerloss and ix.exists() and not new_form and finished_generation(ix) <= state["reported"]:
        for name in sorted(set(os.listdir(ix)) - state["files"]):
            f = ix / name
            if name in ("lock", "finished") or not f.is_file():
                continue
            if rnd.random() < 0.5:
                f.unlink()
                cut.append(("removed", name))
            else:
                b = f.read_bytes()
                f.write_bytes(b[: len(b) // 2])
                cut.append(("halved", name))
    return finished, cut, state["reported"], state["snap"]


def generation_of(jsr, ix):
    c = common.run([jsr, "check", str(ix)])
    if c.returncode != 0:
        return None, c
    return int(c.stdout.split()[2]), c


def one(jsr, pool, work, seed, windows, attempts):
    rnd = random.Random(seed)
    base = Path(work) / str(seed)
    shutil.rmtree(base, ignore_errors=True)
    folder, ix = base / "folder", base / "ix"
    common.copy_subset(pool, 60, folder, rnd)
    before = {}
    acked = 0
    if seed % 2 == 1:
        if common.run([jsr, "index", str(folder), str(ix)]).returncode != 0:
            return False, "first run failed"
        before = common.dump(jsr, ix)
        acked, _ = generation_of(jsr, ix)
        common.mutate(folder, pool, rnd)
    # Measure this seed's kind of run, including its exact changes and reusable records.
    # The probe has its own index; it never advances the index that will be interrupted.
    kind = "rerun" if seed % 2 else "first"
    probe = base / "probe"
    if ix.exists():
        shutil.copytree(ix, probe)
    t0 = time.monotonic()
    measured = common.run([jsr, "index", str(folder), str(probe), "--commit-every", "7"])
    typical = time.monotonic() - t0
    if measured.returncode != 0:
        return False, "unkilled timing run failed"
    windows[kind].append(typical)
    print(f"seed {seed}: {kind} kill window 0..{typical:.6f} s", flush=True)
    shutil.rmtree(probe)
    ref = base / "ref"
    if common.run([jsr, "index", str(folder), str(ref)]).returncode != 0:
        return False, "reference run failed"
    after = common.dump(jsr, ref)
    must = {path for path in before if path in after}
    q = common.queries_from(after, rnd, 5)
    powerloss = seed % 4 == 3
    notes = []
    for k in range(2):
        existed = ix.exists()
        finished, cut, reported, snap = killed_run(jsr, folder, ix, rnd.uniform(0, typical), rnd, powerloss, acked)
        attempts[kind].append(finished)
        acked = max(acked, reported)
        notes.append(("finished" if finished else "killed", cut))
        if not ix.exists():
            if existed:
                return False, f"after kill {k}: the index folder vanished {notes}"
            notes[-1] = ("killed before any write", cut)
            continue
        g, c = generation_of(jsr, ix)
        if g is None:
            return False, f"check after kill {k}: exit {c.returncode} {c.stderr[:200]} {notes}"
        if g < acked:
            return False, f"after kill {k}: generation {g} below reported {acked} {notes}"
        s = common.run([jsr, "search", str(ix), q[0]])
        if s.returncode != 0:
            return False, f"search after kill {k}: exit {s.returncode}"
        now = common.dump(jsr, ix)
        for path, line in now.items():
            if line != before.get(path) and line != after.get(path):
                return False, f"after kill {k}: {path} matches neither version {notes}"
        if must - set(now):
            return False, f"after kill {k}: lost {sorted(must - set(now))[:3]} {notes}"
        # What a reported commit held survives (checked when nothing was cut): each file of the
        # snapshot taken after the last "committed" line is still there in that version or a
        # later one (the version after the changes); a file the changes removed may be gone.
        if snap is not None and not cut:
            for path, line in snap.items():
                allowed = {line, after.get(path)} if path in after else {line, None}
                if now.get(path) not in allowed:
                    return False, f"after kill {k}: {path} of a reported commit not kept {notes}"
            notes[-1] = notes[-1] + ("snapshot checked",)
        if finished:
            break
    r = common.run([jsr, "index", str(folder), str(ix)])
    if r.returncode != 0:
        return False, f"final run exit {r.returncode}: {r.stderr[:200]}"
    if common.dump(jsr, ix) != after:
        return False, f"final index differs from a fresh one {notes}"
    if common.search_lists(jsr, ix, q) != common.search_lists(jsr, ref, q):
        return False, "final search differs"
    if seed % 10 == 9:
        if (ix / "justsearch-index").exists():
            listing = common.run([jsr, "list", str(ix)])
            if listing.returncode != 0:
                return False, "cannot list live keys for changed-byte check"
            keys = [bytes.fromhex(p["record"]) for p in map(json.loads, listing.stdout.splitlines())
                    if p.get("type") == "place" and p.get("record")]
            # A whole live record key proves the file carries current committed content.
            files = [p for p in sorted(ix.glob("rec-*")) if p.is_file()
                     and any(k in p.read_bytes() for k in keys)]
        else:
            files = [ix / n for n in sorted(os.listdir(ix))
                     if n.startswith(("seg-", "commit-")) or n == "finished"]
        if not files:
            return False, "no committed record file identified for changed-byte check"
        want = common.search_lists(jsr, ix, q)
        f = rnd.choice(files)
        b = bytearray(f.read_bytes())
        i = rnd.randrange(len(b))
        b[i] ^= 1 << rnd.randrange(8)
        f.write_bytes(bytes(b))
        cc = common.run([jsr, "check", str(ix)]).returncode
        sr = common.run([jsr, "search", str(ix), "-", "-n", "10"], stdin="\n".join(q) + "\n")
        sc = sr.returncode
        right = False
        if sc == 0:
            try:
                got = [[(h["path"], h["score"]) for h in json.loads(line)["hits"]]
                       for line in sr.stdout.splitlines()]
                right = got == want
            except (ValueError, KeyError, TypeError):
                pass
        if cc != 2 or not (sc == 2 or (sc == 0 and right)):
            return False, f"changed byte in {f.name} at {i}: check {cc}, search {sc}, right={right}"
        notes.append(("changed byte", f.name))
    shutil.rmtree(base, ignore_errors=True)
    return True, notes


def run_seed(jsr, pool, work, seed):
    windows = {"first": [], "rerun": []}
    attempts = {"first": [], "rerun": []}
    good, info = one(jsr, pool, work, seed, windows, attempts)
    return good, info, windows, attempts


def main(jsr, source, work, first, last):
    count = workers.seed_workers()
    pool = common.files_of(source)
    windows = {"first": [], "rerun": []}
    attempts = {"first": [], "rerun": []}
    ok, fails, kills, finished, cuts, before_write, snaps = 0, [], 0, 0, 0, 0, 0
    before = workers.load()
    seeds = range(int(first), int(last) + 1)
    args = ((jsr, pool, work, seed) for seed in seeds)
    for seed, (result, error) in zip(seeds, workers.seeds(count, run_seed, args)):
        if error is None:
            good, info, seed_windows, seed_attempts = result
            for kind in windows:
                windows[kind].extend(seed_windows[kind])
                attempts[kind].extend(seed_attempts[kind])
        else:
            good, info = False, error
        if good:
            ok += 1
            kills += sum(1 for n in info if n[0] == "killed")
            finished += sum(1 for n in info if n[0] == "finished")
            before_write += sum(1 for n in info if n[0] == "killed before any write")
            cuts += sum(len(n[1]) for n in info if n[0] != "changed byte")
            snaps += sum(1 for n in info if "snapshot checked" in n)
        else:
            fails.append((seed, info))
            workers.report(seed, info)
    print(f"seed workers: {count}; load before: {before}; after: {workers.load()}", flush=True)
    print(json.dumps({"seeds": int(last) - int(first) + 1, "passed": ok, "kills": kills,
                      "runs_finished_before_kill": finished,
                      "killed_before_any_write": before_write, "powerloss_files_cut": cuts,
                      "runs_with_snapshot_checked": snaps,
                      "kill_window_s": {kind: [round(t, 6) for t in times] for kind, times in windows.items()},
                      "finished_before_kill": {
                          kind: {"runs": len(runs), "finished": sum(runs),
                                 "share": sum(runs) / len(runs) if runs else None}
                          for kind, runs in attempts.items()}, "failures": fails}))
    if fails:
        sys.exit(1)


if __name__ == "__main__":
    main(*sys.argv[1:6])
