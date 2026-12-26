"""Shared by the change and kill drivers: subsets of a folder, dumps, comparisons."""
import json, os, random, shutil, subprocess
from pathlib import Path


def files_of(folder):
    return sorted(p for p in Path(folder).rglob("*") if p.is_file() and p.suffix.lower() in (".pdf", ".docx", ".txt", ".md"))


def copy_subset(pool, n, dest, rnd):
    """Copies n files drawn from pool into dest (real copies: the drivers change them)."""
    dest = Path(dest)
    dest.mkdir(parents=True)
    picked = rnd.sample(pool, min(n, len(pool)))
    for i, src in enumerate(picked):
        sub = dest / ("sub%d" % (i % 3)) if i % 4 == 0 else dest
        sub.mkdir(exist_ok=True)
        out = sub / f"{i:03d}-{src.name}"
        shutil.copyfile(src, out)
        os.utime(out, ns=(1_700_000_000_000_000_000 + i, 1_700_000_000_000_000_000 + i))
    return picked


def run(cmd, timeout=900, stdin=None):
    return subprocess.run(cmd, input=stdin, capture_output=True, text=True, timeout=timeout)


def dump(jsr, ix):
    r = run([jsr, "dump", str(ix)])
    if r.returncode != 0:
        raise RuntimeError(f"dump failed ({r.returncode}): {r.stderr[:300]}")
    return {json.loads(l)["path"]: l for l in r.stdout.splitlines()}


def search_lists(jsr, ix, queries):
    r = subprocess.run([jsr, "search", str(ix), "-", "-n", "10"], input="\n".join(queries) + "\n",
                       capture_output=True, text=True, timeout=900)
    if r.returncode != 0:
        raise RuntimeError(f"search failed ({r.returncode}): {r.stderr[:300]}")
    return [[(h["path"], h["score"]) for h in json.loads(l)["hits"]] for l in r.stdout.splitlines()]


def queries_from(d, rnd, k=30):
    """k queries drawn as C draws them (tools/make_queries.py): a third single words, a third
    adjacent word pairs, a third quoted adjacent pairs, from the dumped files' text."""
    docs = [json.loads(line)["body"] for line in d.values()]
    docs = [b for b in docs if len(b) >= 2]
    if not docs:
        return ["x"]
    out = []
    for i in range(k):
        b = rnd.choice(docs)
        j = rnd.randrange(len(b) - 1)
        a, c = b[j], b[j + 1]
        out.append(a if i % 3 == 0 else (f"{a} {c}" if i % 3 == 1 else f'"{a} {c}"'))
    return out


def mutate(folder, pool, rnd, ops=10):
    """A seeded mix of changes; returns what was done."""
    folder = Path(folder)
    done = []
    tick = [1_800_000_000_000_000_000 + rnd.randrange(10**9)]

    def stamp(p):
        tick[0] += 1_000_000_007
        os.utime(p, ns=(tick[0], tick[0]))

    for k in range(ops):
        present = files_of(folder)
        op = rnd.choice(["add", "change", "touch", "remove", "rename", "empty", "damage", "unserved", "newdir"])
        if op in ("change", "touch", "remove", "rename", "empty", "damage") and not present:
            op = "add"
        if op == "add":
            src = rnd.choice(pool)
            out = folder / f"new{k}-{src.name}"
            shutil.copyfile(src, out); stamp(out)
        elif op == "change":
            p = rnd.choice(present)
            same_kind = [q for q in pool if q.suffix.lower() == p.suffix.lower()] or pool
            shutil.copyfile(rnd.choice(same_kind), p); stamp(p)
        elif op == "touch":
            p = rnd.choice(present); stamp(p)
        elif op == "remove":
            rnd.choice(present).unlink()
        elif op == "rename":
            p = rnd.choice(present)
            d = folder / "moved"; d.mkdir(exist_ok=True)
            p.rename(d / f"r{k}-{p.name}")
        elif op == "empty":
            p = rnd.choice(present)
            open(p, "wb").close(); stamp(p)
        elif op == "damage":
            p = rnd.choice(present)
            b = bytearray(p.read_bytes())
            for _ in range(8):
                if b:
                    b[rnd.randrange(len(b))] = rnd.randrange(256)
            p.write_bytes(bytes(b)); stamp(p)
        elif op == "unserved":
            (folder / f"data{k}.csv").write_text("a,b\n1,2\n")
        elif op == "newdir":
            d = folder / f"dir{k}" / "inner"; d.mkdir(parents=True, exist_ok=True)
            src = rnd.choice(pool)
            shutil.copyfile(src, d / src.name); stamp(d / src.name)
        done.append(op)
    return done
