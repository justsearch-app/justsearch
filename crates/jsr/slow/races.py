#!/usr/bin/env python3
"""Verifier's D4 attacks on the real `jsr index`: a racer thread swaps a file, its folder,
or a folder two levels up with a link to outside content (or a pipe / a link to a pipe),
over and over while the run goes; several helpers. After each run: the secret is in no
answer, not in the dump, not in the index folder's bytes; the run ended (no hang).
usage: races.py <bin-dir> <work-dir> [runs] [--plant NAME]"""
import json, os, shutil, signal, subprocess, sys, threading, time
from pathlib import Path
B = Path(sys.argv[1]); W = Path(sys.argv[2]); W.mkdir(parents=True, exist_ok=True)
RUNS = int(sys.argv[3]) if len(sys.argv) > 3 and not sys.argv[3].startswith("--") else 300
PLANT = sys.argv[sys.argv.index("--plant") + 1] if "--plant" in sys.argv else None
JSR = B / "jsr"
SECRET = "zqxsecretoutside"
def env():
    e = dict(os.environ); e.pop("JSR_PLANT", None)
    if PLANT: e["JSR_PLANT"] = PLANT
    return e
INSIDE = "innocent inside words " + "a" * 40
PAY = (SECRET + " " + "y" * 100)[:len(INSIDE)]
assert len(PAY) == len(INSIDE)
STAMP = 1_600_000_000_000_000_000
def setup(b):
    shutil.rmtree(b, ignore_errors=True)
    f = b / "folder"
    for i in range(12):
        p = f / f"d{i:02}" / "inner" / "t.txt"; p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(INSIDE.replace("innocent", f"innocent{i}")[:len(INSIDE)]); os.utime(p, ns=(STAMP, STAMP))
    out = b / "outside"; (out / "inner").mkdir(parents=True)
    for p in (out / "t.txt", out / "inner" / "t.txt", b / "outfile"):
        p.write_text(PAY); os.utime(p, ns=(STAMP, STAMP))
    os.mkfifo(b / "pipe")
    return f, out
def racer(kind, f, out, b, stop, count):
    i = 0
    while not stop.is_set():
        d = f / f"d{i % 12:02}"; i += 1
        try:
            if kind in ("file", "pipe", "linkpipe"):
                v = d / "inner" / "t.txt"; keep = d / "inner" / ".keep"
                os.replace(v, keep)
                if kind == "file": os.symlink(b / "outfile", v)
                elif kind == "pipe": os.mkfifo(v)
                else: os.symlink(b / "pipe", v)
                time.sleep(0.0005)
                os.unlink(v); os.replace(keep, v)
            elif kind == "parent":
                v = d / "inner"; keep = d / ".keep"
                os.replace(v, keep); os.symlink(out, v); time.sleep(0.0005); os.unlink(v); os.replace(keep, v)
            elif kind == "grandparent":
                v = d; keep = f / f".keep{d.name}"
                os.replace(v, keep); os.symlink(out, v); time.sleep(0.0005); os.unlink(v); os.replace(keep, v)
            count[0] += 1
        except OSError as e:
            count[1] += 1
def leaked(ix):
    s = subprocess.run([str(JSR), "search", str(ix), "-", "-n", "50"], input=SECRET + "\n", capture_output=True, text=True, env=env())
    hit = bool(s.stdout and json.loads(s.stdout.splitlines()[0])["hits"])
    d = subprocess.run([str(JSR), "dump", str(ix)], capture_output=True, text=True, env=env())
    d = d.stdout
    raw = any(SECRET.encode() in p.read_bytes() for p in ix.iterdir() if p.is_file())
    return hit, SECRET in d, raw
def index_run(args):
    proc=subprocess.Popen(args,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env(),start_new_session=True)
    try:
        out,err=proc.communicate(timeout=60)
        return subprocess.CompletedProcess(args,proc.returncode,out,err)
    finally:
        try:os.killpg(proc.pid,signal.SIGKILL)
        except ProcessLookupError:pass
        proc.wait()
def main():
    print(f'counts D4 runs-per-kind={RUNS} kinds=5 helpers=1,4,8',flush=True)
    results = {}
    total_fail = 0
    for kind in ("file", "parent", "grandparent", "pipe", "linkpipe"):
        for n in (1, 4, 8):
            stats = dict(runs=0, leaks=0, dumpleaks=0, rawleaks=0, hangs=0, unopened_runs=0, errors=0, swaps=0)
            b = W / f"{kind}-{n}"
            per = max(1, RUNS // 3) if n != 4 else RUNS - 2 * max(1, RUNS // 3)
            for r in range(per):
                f, out = setup(b); ix = b / "ix"
                stop = threading.Event(); cnt = [0, 0]
                t = threading.Thread(target=racer, args=(kind, f, out, b, stop, cnt)); t.start()
                try:
                    p = index_run([str(JSR), "index", str(f), str(ix), "--helpers", str(n)])
                    rc = p.returncode
                except subprocess.TimeoutExpired:
                    stats["hangs"] += 1; rc = None
                stop.set(); t.join()
                stats["swaps"] += cnt[0]; stats["runs"] += 1
                if rc != 0:
                    if rc is None:raise AssertionError(f"{kind} N={n} run={r}: index waited on a pipe/watchdog")
                    stats["errors"] += 1
                    if stats["errors"] < 3: print("error", kind, n, rc, p.stderr[:200] if rc is not None else "timeout")
                if ix.exists():
                    h, d, raw = leaked(ix)
                    if h or d or raw:raise AssertionError(f"{kind} N={n} run={r}: outside content hit={h} dump={d} bytes={raw}")
                    stats["leaks"] += h; stats["dumpleaks"] += d; stats["rawleaks"] += raw
                    if rc == 0:
                        rep = next((json.loads(l[7:]) for l in p.stdout.splitlines() if l.startswith("report ")), {})
                        if any(k.startswith("unopened") or k == "waiting" for k in rep.get("outcomes", {})): stats["unopened_runs"] += 1
            results[f"{kind} N={n}"] = stats
            bad = stats["leaks"] + stats["dumpleaks"] + stats["rawleaks"] + stats["hangs"]
            total_fail += bad
            if stats["swaps"] == 0 or stats["unopened_runs"] == 0: total_fail += 1
            print(kind, n, stats, flush=True)
            shutil.rmtree(b, ignore_errors=True)
    print("PLANT", PLANT)
    print("FAIL D4 race leaks, errors, hangs or no reached window" if total_fail else "PASS D4",flush=True)
    return 1 if total_fail else 0
try:
    sys.exit(main())
except Exception as e:
    print('FAIL D4 '+str(e).replace('\n',' ')[:500],flush=True)
    sys.exit(1)
