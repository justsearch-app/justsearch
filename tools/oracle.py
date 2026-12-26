#!/usr/bin/env python3
"""Independent ranking check (docs/building-and-checks.md, measure C): BM25 computed in Python from `jsr dump`,
compared with `jsr search`.

Usage: python3 -I tools/oracle.py <jsr> <index-dir> <queries.txt> <report.json>
The oracle reads the stored words through `jsr dump` and splits queries with `jsr tokens`; the
ranking (statistics, BM25, phrases, ties) is computed here without the engine. The query rules
(quotes and selection of at most 32 of the first 256 distinct words) follow the engine's README, not an independent design.
A query counts as identical only with the same paths in the same order and every score within
1e-9. Exit status 1 if any query differs.
"""
import json, math, subprocess, sys
from collections import Counter, defaultdict

K1, B = 1.2, 0.75
FIELDS = ("name", "body")
MAX_WORDS = 32


def run(cmd, stdin=None):
    r = subprocess.run(cmd, input=stdin, capture_output=True, text=True, timeout=3600)
    if r.returncode != 0:
        raise SystemExit(f"{cmd[1]} failed: {r.stderr[:500]}")
    return r.stdout


def parse_queries(jsr, queries, n, body_df):
    parts_per_q = [q.split('"') for q in queries]
    flat = [p for parts in parts_per_q for p in parts]
    toks = [json.loads(l) for l in run([jsr, "tokens"], "\n".join(flat) + "\n").splitlines()]
    out, k = [], 0
    for parts in parts_per_q:
        chunks = toks[k:k + len(parts)]
        k += len(parts)
        candidates, quoted, frequency = [], [], Counter()
        for i, ts in enumerate(chunks):
            for w in ts:
                if w not in candidates:
                    if len(candidates) == 256:
                        continue
                    candidates.append(w)
                frequency[w] += 1
                if i % 2 and i + 1 < len(chunks) and w not in quoted:
                    quoted.append(w)
        if len(candidates) > MAX_WORDS:
            def weight(w):
                df = body_df[w]
                return frequency[w] * math.log(1 + (n - df + 0.5) / (df + 0.5)) if df else -1
            rest = sorted((w for w in candidates if w not in quoted), key=lambda w: -weight(w))
            chosen = set((quoted + rest)[:MAX_WORDS])
            words = [w for w in candidates if w in chosen]
        else:
            words = candidates
        phrases = []
        for i, ts in enumerate(chunks):
            if i % 2 and i + 1 < len(chunks):
                kept = []
                for w in ts:
                    if w not in words:
                        break
                    kept.append(w)
                if len(kept) >= 2:
                    phrases.append(kept)
        out.append((words, phrases))
    return out


def main(jsr, index, qfile, report):
    docs = [json.loads(l) for l in run([jsr, "dump", index]).splitlines()]
    queries = [l.rstrip("\n") for l in open(qfile, encoding="utf-8") if l.strip()]
    n = len(docs)
    tf = [{f: Counter(d[f]) for f in FIELDS} for d in docs]
    pos = []
    for d in docs:
        m = {}
        for f in FIELDS:
            p = defaultdict(set)
            for w, x in zip(d[f], d[f + "_pos"]):
                p[w].add(x)
            m[f] = p
        pos.append(m)
    dl = [{f: len(d[f]) for f in FIELDS} for d in docs]
    avg = {f: (sum(x[f] for x in dl) / n if n else 0.0) for f in FIELDS}
    df = {f: Counter(w for t in tf for w in t[f]) for f in FIELDS}

    def phrase_ok(i, ph):
        for f in FIELDS:
            p = pos[i][f]
            for start in p.get(ph[0], ()):
                if all(start + k in p.get(w, ()) for k, w in enumerate(ph)):
                    return True
        return False

    def oracle(words, phrases):
        if not words or n == 0:
            return []
        hits = []
        for i in range(n):
            s, any_word = 0.0, False
            for w in words:
                for f in FIELDS:
                    c = tf[i][f].get(w, 0)
                    if not c:
                        continue
                    any_word = True
                    d = df[f][w]
                    idf = math.log(1 + (n - d + 0.5) / (d + 0.5))
                    norm = dl[i][f] / avg[f] if avg[f] > 0 else 0.0
                    s += idf * c / (c + K1 * (1 - B + B * norm))
            if any_word and all(phrase_ok(i, ph) for ph in phrases):
                hits.append((-s, docs[i]["path"], s))
        hits.sort()
        return [(p, s) for _, p, s in hits[:10]]

    parsed = parse_queries(jsr, queries, n, df["body"])
    got = [json.loads(l) for l in run([jsr, "search", index, "-", "-n", "10"], "\n".join(queries) + "\n").splitlines()]
    if len(got) != len(queries) or any(g.get("query") != q for g, q in zip(got, queries)):
        raise SystemExit(f"jsr answered {len(got)} of {len(queries)} queries, or not in order")
    same, worst, rows = 0, 0.0, []
    for q, (words, phrases), g in zip(queries, parsed, got):
        want = oracle(words, phrases)
        have = [(h["path"], h["score"]) for h in g["hits"]]
        # Identical: the same paths in the same order (ties by path, as C fixes), and every score
        # within 1e-9 of the oracle's.
        ok = [p for p, _ in want] == [p for p, _ in have]
        for (_, ws), (_, hs) in zip(want, have):
            worst = max(worst, abs(ws - hs))
            ok = ok and abs(ws - hs) <= 1e-9
        same += ok
        if not ok:
            rows.append({"query": q, "oracle": want, "jsr": have})
    res = {"queries": len(queries), "identical_top10": same, "largest_score_difference": worst,
           "files": n, "differences": rows[:20]}
    json.dump(res, open(report, "w"), indent=1, ensure_ascii=False)
    print(json.dumps({k: v for k, v in res.items() if k != "differences"}))
    if same != len(queries):
        sys.exit(1)


if __name__ == "__main__":
    main(*sys.argv[1:5])
