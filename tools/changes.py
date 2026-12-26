#!/usr/bin/env python3
"""Re-runs pick up changes (docs/building-and-checks.md, measure D).

Usage: python3 -I tools/changes.py <jsr> <source-folder> <work-dir> <first-seed> <last-seed> [questions.txt]
Per seed: 40 files of the source folder are copied into <work-dir>/<seed>, indexed, changed
(tools/common.py mutate), indexed again; the result must equal a fresh index of the final folder:
the same files with the same records (path, size, modification time, title, status) and words
(`jsr dump`), and the same first 10 (paths and scores) for the queries of C: the questions file,
if given, plus 30 queries drawn from the final folder as C draws them.
Only <work-dir> is written; each seed's folder is removed after a pass.
"""
import json, random, shutil, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import common
import workers


def one(jsr, pool, work, seed, questions):
    rnd = random.Random(seed)
    base = Path(work) / str(seed)
    shutil.rmtree(base, ignore_errors=True)
    folder, ix, fresh = base / "folder", base / "ix", base / "fresh"
    common.copy_subset(pool, 40, folder, rnd)
    r = common.run([jsr, "index", str(folder), str(ix)])
    if r.returncode != 0:
        return False, f"first run exit {r.returncode}: {r.stderr[:200]}", []
    ops = common.mutate(folder, pool, rnd)
    r = common.run([jsr, "index", str(folder), str(ix)])
    if r.returncode != 0:
        return False, f"re-run exit {r.returncode}: {r.stderr[:200]}", ops
    r = common.run([jsr, "index", str(folder), str(fresh)])
    if r.returncode != 0:
        return False, f"fresh run exit {r.returncode}: {r.stderr[:200]}", ops
    a, b = common.dump(jsr, ix), common.dump(jsr, fresh)
    if a != b:
        diff = sorted(set(a.items()) ^ set(b.items()))
        return False, f"dump differs: {[json.loads(l)['path'] for _, l in diff][:5]}", ops
    q = common.queries_from(b, rnd) + questions
    if common.search_lists(jsr, ix, q) != common.search_lists(jsr, fresh, q):
        return False, "search differs", ops
    if common.run([jsr, "check", str(ix)]).returncode != 0:
        return False, "check fails", ops
    shutil.rmtree(base, ignore_errors=True)
    return True, "", ops


def main(jsr, source, work, first, last, questions=None):
    count = workers.seed_workers()
    pool = common.files_of(source)
    qs = [l.rstrip("\n") for l in open(questions, encoding="utf-8") if l.strip()] if questions else []
    ok = 0
    fails = []
    ops_seen = {}
    before = workers.load()
    seeds = range(int(first), int(last) + 1)
    args = ((jsr, pool, work, seed, qs) for seed in seeds)
    for seed, (result, error) in zip(seeds, workers.seeds(count, one, args)):
        good, why, ops = result if error is None else (False, error, [])
        for o in ops:
            ops_seen[o] = ops_seen.get(o, 0) + 1
        ok += good
        if not good:
            fails.append((seed, why))
            workers.report(seed, why)
    print(f"seed workers: {count}; load before: {before}; after: {workers.load()}", flush=True)
    print(json.dumps({"seeds": int(last) - int(first) + 1, "equal_to_fresh": ok, "queries_per_seed": 30 + len(qs),
                      "failures": fails, "operations": ops_seen}))
    if fails:
        sys.exit(1)


if __name__ == "__main__":
    main(*sys.argv[1:7])
