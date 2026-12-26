#!/usr/bin/env python3
"""Queries drawn from an index's own words with a fixed seed (docs/building-and-checks.md, measure C).

Usage: python3 -I tools/make_queries.py <jsr> <index-dir> <seed> <count> [extra-queries.txt]
Prints queries, one per line: a third single words, a third adjacent word pairs, a third
quoted adjacent pairs; then the extra queries, if given.
"""
import json, random, subprocess, sys


def main(jsr, index, seed, count, extra=None):
    r = subprocess.run([jsr, "dump", index], capture_output=True, text=True, timeout=3600, check=True)
    docs = [json.loads(l) for l in r.stdout.splitlines()]
    docs = [d for d in docs if len(d["body"]) >= 2]
    rnd = random.Random(int(seed))
    out = []
    for k in range(int(count)):
        d = rnd.choice(docs)
        i = rnd.randrange(len(d["body"]) - 1)
        a, b = d["body"][i], d["body"][i + 1]
        out.append(a if k % 3 == 0 else (f"{a} {b}" if k % 3 == 1 else f'"{a} {b}"'))
    if extra:
        out += [l.rstrip("\n") for l in open(extra, encoding="utf-8") if l.strip()]
    print("\n".join(out))


if __name__ == "__main__":
    main(*sys.argv[1:])
