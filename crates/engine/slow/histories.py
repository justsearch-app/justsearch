"""Independent D1 histories; no external helper is needed."""
import errno,fcntl,json,os,shutil,subprocess,sys,signal
from pathlib import Path
B=Path(sys.argv[1]);W=Path(sys.argv[2]);W.mkdir(parents=True,exist_ok=True)
MODE=sys.argv[3];FULL='--full' in sys.argv[4:];PLANT=os.environ.get('JSR_PLANT');NS=[1,2,4,8]
HELPER=Path(__file__).with_name('history_helper.py');JSR=B/'jsr';ET=B/'examples/enginetool'
HELPER.read_bytes()  # Missing/unreadable fixtures must fail before the product is invoked.
if len(Path('/proc/self/stat').read_text().rsplit(')',1)[1].split()) < 20:raise RuntimeError('Linux process identity fields are unavailable')
STAMP=1600000000000000000
QUERIES=['alpha','beta','shared','unique3','word7','changed','"alpha beta"','zeta']
fails=[]
def env():
    e = dict(os.environ); e.pop("JSR_PLANT", None)
    if PLANT: e["JSR_PLANT"] = PLANT
    return e

def call(cmd, expect=0, inp=None, timeout=300, state=None):
    args=[str(c) for c in cmd]
    proc=subprocess.Popen(args,stdin=subprocess.PIPE if inp is not None else subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env(),start_new_session=True)
    try:
        out,err=proc.communicate(inp,timeout=timeout)
        left=alive_helpers(state) if state is not None else []
        p=subprocess.CompletedProcess(args,proc.returncode,out,err)
        p.observed_helpers=left
    finally:
        try:os.killpg(proc.pid,signal.SIGKILL)
        except ProcessLookupError:pass
        proc.wait()
    if expect is not None and p.returncode != expect:
        raise SystemExit(f"FATAL {cmd[:3]} exit {p.returncode}: {p.stderr[:300]}")
    return p

def write(p, s):
    p.parent.mkdir(parents=True, exist_ok=True); p.write_bytes(s.encode()); os.utime(p, ns=(STAMP, STAMP))

def fresh(p):
    shutil.rmtree(p, ignore_errors=True); p.mkdir(parents=True); return p

def alive_helpers(state):
    out = []
    for f in state.glob("pid.*"):
        pid = int(f.name[4:])
        try:
            st = Path(f"/proc/{pid}/stat").read_text()
            fields=st.rsplit(")",1)[1].split()
            if fields[0] != "Z" and fields[19] == f.read_text(): out.append(pid)
        except OSError as e:
            if e.errno not in (errno.ENOENT,errno.ESRCH):raise
    return out

def kill_left(state):
    for pid in alive_helpers(state):
        try: os.kill(pid, signal.SIGKILL)
        except ProcessLookupError: pass

def engine(ix, folders, state, n, extra=(), expect=0):
    cmd = [ET, "run", ix, *folders, "--helper-cmd", f"python3 -I {HELPER} {state}", "--helpers", n, "--now", str(STAMP + 10**12), *extra]
    p = call(cmd, expect=expect, state=state)
    left = p.observed_helpers
    lines = p.stdout.splitlines()
    rep = next((json.loads(l[7:]) for l in lines if l.startswith("report ")), None)
    return {"rc": p.returncode, "committed": [l for l in lines if l.startswith("committed")],
            "report": rep, "left": left, "err": p.stderr.strip()[-200:] if p.returncode else ""}

def snap(ix):
    l = call([JSR, "list", ix], expect=None); d = call([JSR, "dump", ix], expect=None)
    s = call([JSR, "search", ix, "-", "-n", "20"], expect=None, inp="\n".join(QUERIES) + "\n")
    ans = []
    for line in s.stdout.splitlines():
        r = json.loads(line); r.pop("commit", None); r.pop("at", None); r.pop("ms", None)
        for h in r.get("hits", []): h.pop("commit", None)
        ans.append(r)
    c = call([JSR, "check", ix], expect=None)
    return {"list": (l.returncode, l.stdout), "dump": (d.returncode, d.stdout), "answers": (s.returncode, ans), "check": (c.returncode, c.stdout.split(" generation")[0])}

def difference(a,b,path):
    if type(a)!=type(b):return path,a,b
    if isinstance(a,dict):
        if a.keys()!=b.keys():return path+'/keys',list(a),list(b)
        for k in a:
            if a[k]!=b[k]:return difference(a[k],b[k],path+'/'+str(k))
    elif isinstance(a,(list,tuple)):
        if len(a)!=len(b):return path+'/length',len(a),len(b)
        for i,(x,y) in enumerate(zip(a,b)):
            if x!=y:return difference(x,y,path+'/'+str(i))
    elif isinstance(a,str):
        i=next((i for i,(x,y) in enumerate(zip(a,b)) if x!=y),min(len(a),len(b)))
        return path+f'/character{i}',a[max(0,i-40):i+120],b[max(0,i-40):i+120]
    return path,a,b

def compare(label,a,b,n):
    for k in a:
        if a[k]!=b[k]:
            path,x,y=difference(a[k],b[k],k)
            fails.append(f"{label}: N=1 vs N={n} {path}: {x!r} != {y!r}")
            return False
    return True

def mixed(folder):
    for i in range(8): write(folder / f"a{i}.txt", f"#!h sleep {30 * (8 - i)}\nalpha word{i} unique{i} beta\n")
    for i in range(3): write(folder / f"dup{i}.txt", "#!h sleep 120\nshared shared identical\n")
    write(folder / "b-die.txt", "#!h die\nzeta dies\n")
    write(folder / "b-dieonce.txt", "#!h dieonce x\nzeta dieonce\n")
    write(folder / "b-much.txt", "#!h toomuch\nzeta much\n")
    write(folder / "b-unread.txt", "#!h unread\nzeta unread\n")
    write(folder / "b-hangonce.txt", "#!h hangonce y\nzeta hangonce\n")
    write(folder / "b-seq.txt", "#!h seq q TDTD\nzeta seq\n")
    write(folder / "c-dupdie0.txt", "#!h die\nsame dying content\n")
    write(folder / "c-dupdie1.txt", "#!h die\nsame dying content\n")
    write(folder / "d-touch.txt", f"#!h touchonce {folder}/d-touch.txt\nchanged during reading\n")
    write(folder / "e-dup-late.txt", "#!h sleep 120\nshared shared identical\n")

def t_equal():
    root = fresh(W / "equal"); folder = root / "f"; mixed(folder)
    # the touch file must keep its stamp for the walk; the helper appends, changing size
    ref = None
    for n in (1, 2, 4, 8):
        st = fresh(root / f"st{n}"); ix = root / f"ix{n}"
        seq = []
        for run in range(5):
            r = engine(ix, [folder], st, n, ["--bound", "ms=1500", "--commit-every", "2"])
            if r["left"]: fails.append(f"equal N={n} run {run}: helpers left {r['left']}")
            r.pop("left")
            seq.append({"run": r, **snap(ix)})
            kill_left(st)
        m = int((st / "max").read_text()) if (st / "max").exists() else 0
        if m > n: fails.append(f"equal: N={n} max {m} > N")
        # restore touched file for the next N
        mixed(folder)
        if ref is None: ref = seq
        else:
            for i, (a, b) in enumerate(zip(ref, seq)):
                compare(f"equal run{i}", a, b, n)
        print("equal N", n, "max", m, "runs", [len(s["run"]["committed"]) for s in seq], seq[0]["run"]["report"]["outcomes"] if seq[0]["run"]["report"] else None, flush=True)
    (root / "ref.json").write_text(json.dumps(ref, indent=1))

def kill_folder(folder):
    for i in range(10): write(folder / f"k{i}.txt", f"#!h sleep {8 * (10 - i)}\nalpha word{i} unique{i} beta\n")
    for i in range(2): write(folder / f"kdup{i}.txt", "#!h sleep 20\nshared shared identical\n")
    write(folder / "kdie.txt", "#!h die\nzeta dies\n")
    write(folder / "kunread.txt", "#!h unread\nzeta unread\n")

def t_kill():
    root = fresh(W / "kill"); folder = root / "f"; kill_folder(folder)
    per_n = {}
    for n in NS:
        res = []
        k = 1
        for k in (range(1,402) if FULL else (3,32,128)):
            st = fresh(root / f"st{n}-point{k}"); ix = root / f"ix{n}"
            shutil.rmtree(ix, ignore_errors=True)
            r = engine(ix, [folder], st, n, ["--commit-every", "2", "--stop-after-disk-ops", str(k)], expect=None)
            if r["left"]: print(f"note kill N={n} k={k}: helper alive after the simulated crash (exit 99): {r['left']}")
            kill_left(st)
            done = r["rc"] == 0
            r.pop("left"); r["err"] = r["err"][:80]
            killed = snap(ix) if ix.exists() else "absent"
            r2 = engine(ix, [folder], st, n, ["--commit-every", "2"])
            r2.pop("left")
            after = snap(ix)
            r3 = engine(ix, [folder], st, n, ["--commit-every", "2"]); r3.pop("left")
            res.append({"k": k, "killed_run": r, "killed": killed, "next": r2, "after": after, "third": r3, "third_snap": snap(ix)})
            if done or k > 400: break
        per_n[n] = res
        print("kill N", n, "points", len(res), flush=True)
    ref = per_n[NS[0]]
    for n in NS[1:]:
        if len(per_n[n]) != len(ref): fails.append(f"kill: number of kill points N={n} {len(per_n[n])} != {len(ref)}")
        for a, b in zip(ref, per_n[n]):
            if not compare(f"kill k={a['k']}", a, b, n): break
    (root / "ref.json").write_text(json.dumps(ref, indent=1)[:2_000_000])
    print("counts D1c helpers=1,2,4,8 kill-points-per-helper="+str([len(per_n[n]) for n in NS]),flush=True)

if MODE=='equal':t_equal()
elif MODE=='kill':t_kill()
else:raise ValueError('unknown history check')
for failure in fails:print('FAIL '+failure,file=sys.stderr,flush=True)
print('D1 history result '+('FAIL' if fails else 'PASS'),flush=True)
sys.exit(1 if fails else 0)
