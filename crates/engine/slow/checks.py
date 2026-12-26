import contextlib
import fcntl
import resource
import random
import collections
import json
import os
import select
import shutil
import signal
import subprocess
import sys
import time
import traceback
from pathlib import Path

EV = Path(__file__).resolve().parent
STAMP = 1_600_000_000_000_000_000  # ns; well in the past, so the "fingerprint again" 2s rule never fires
QUERIES = ["alpha", "beta", "alpha beta", '"alpha beta"', "shared", "unique3", "nomatchxyz", ""]


def conc_state(state):
    """(live, max) of helper_conc.py, read under the lock its helpers write them under."""
    def num(path):
        try:
            return int(path.read_text() or "0")
        except (FileNotFoundError, ValueError):
            return 0
    fd = os.open(state / "lock", os.O_CREAT | os.O_RDWR, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        return num(state / "live"), num(state / "max")
    finally:
        os.close(fd)


class Fail(Exception):
    pass


class Unverified(Exception):
    pass


def need(cond, msg):
    if not cond:
        raise Fail(msg)


def same(a, b, msg):
    need(a == b, f"{msg}: {str(a)[:200]} != {str(b)[:200]}")


CONTRACT_QUERIES=['alpha', 'alpha alpha', '"alpha beta"', '"beta alpha"', 'onlyfilename', 'report', 'annual report', 'document', '', ' '.join(('word' + str(i) for i in range(40))), '"word30 word31 word32 word33"', 'ＨＥＬＬＯ', 'alpha "unclosed']

class Suite:
    def __init__(self,repo,tmp,full=False):
        self.repo=Path(repo).resolve();self.tmp=Path(tmp).resolve();self.full=full;self.plant=os.environ.get('JSR_PLANT');self.runs=300 if full else 30;self.caseid=None;self.log=None
        b=self.tmp/'build/release';self.jsr=b/'jsr';self.engine=b/'examples/enginetool';self.fake=b/'examples/fakehelper';self.store=b/'examples/storetool'
    def call(self,args,input=None,expect=0,env=None,timeout=600):
     e=os.environ.copy(); e['CARGO_TARGET_DIR']=str(self.tmp/'build'); e['PYTHONDONTWRITEBYTECODE']='1'
     if self.plant:e['JSR_PLANT']=self.plant
     else:e.pop('JSR_PLANT',None)
     if env:e.update({k:str(v) for k,v in env.items()})
     cmd=list(map(str,args))
     if self.log:self.log.write('$ '+repr(cmd)+'\n'); self.log.flush()
     def limits():
      if self.caseid=='B7':resource.setrlimit(resource.RLIMIT_AS,(512*1024*1024,512*1024*1024))
     try:
      p=subprocess.Popen(cmd,stdin=subprocess.PIPE if input is not None else subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,errors='replace',cwd=self.repo,env=e,start_new_session=True,preexec_fn=limits if self.caseid=='B7' else None)
      try:
       stdout,stderr=p.communicate(input,timeout=timeout)
       r=subprocess.CompletedProcess(cmd,p.returncode,stdout,stderr)
      finally:
       try:os.killpg(p.pid,signal.SIGKILL)
       except ProcessLookupError:pass
       p.wait()
     except subprocess.TimeoutExpired as x: raise Unverified('watchdog stopped command (no timing verdict): '+repr(cmd)) from x
     except FileNotFoundError as x: raise Fail('missing contracted executable: '+str(x.filename)) from x
     if self.log:self.log.write(f'exit {r.returncode}\n{r.stdout}\n{r.stderr}\n'); self.log.flush()
     if expect is not None:need(r.returncode==expect,f'{cmd[1:3]} exit {r.returncode}, expected {expect}: {(r.stderr or r.stdout)[:250]}')
     return r
    def write(self, path, data, stamp=STAMP):
        path = Path(path)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data.encode() if isinstance(data, str) else data)
        os.utime(path, ns=(stamp, stamp))
        return path
    def clean(self, name):
        p = self.tmp / "d" / name
        shutil.rmtree(p, ignore_errors=True)
        p.mkdir(parents=True)
        return p
    def run_engine(self, folders, ix, helper=None, opts=(), expect=0, timeout=600):
        helper = helper if helper is not None else str(self.fake)
        cmd = [self.engine, "run", ix, *folders, "--helper-cmd", helper, *opts]
        p = self.call(cmd, expect=expect, timeout=timeout)
        committed = [l for l in p.stdout.splitlines() if l.startswith("committed ")]
        report = None
        for l in p.stdout.splitlines():
            if l.startswith("report "):
                report = json.loads(l[7:])
        return report, committed, p
    def listing(self, ix):
        return [json.loads(l) for l in self.call([self.jsr, "list", ix]).stdout.splitlines()]
    def places(self, ix):
        return [r for r in self.listing(ix) if r["type"] == "place"]
    def dump(self, ix):
        return self.call([self.jsr, "dump", ix]).stdout
    def answers(self, ix, queries=QUERIES):
        p = self.call([self.jsr, "search", ix, "-", "-n", "10"], input="\n".join(queries) + "\n")
        rows = [json.loads(l) for l in p.stdout.splitlines()]
        same(len(rows), len(queries), "answer count")
        return rows
    def hit_sets(self, ix, queries=QUERIES):
        return [[(h["path"], round(h["score"], 6)) for h in r["hits"]] for r in self.answers(ix, queries)]
    def store_lines(self, ix, command):
        p = self.call([self.store, ix, "reader"], input=command + "\n")
        return p.stdout.splitlines()
    def pieces(self, ix):
        return [l.split()[1] for l in self.store_lines(ix, "pieces") if l.startswith("piece ")]
    def history(self,mode,name):
        p=self.call([sys.executable,'-B',EV/'histories.py',self.tmp/'build/release',self.clean(name),mode,*(['--full'] if self.full else [])],timeout=7200)
        print(p.stdout,end='',flush=True)

    def D1a_concurrency(self):
        nfiles = 8
        for N in (1, 2, 4, 8, 16):
            b = self.clean(f"D1a-{N}")
            folder = b / "folder"
            for i in range(nfiles):
                self.write(folder / f"f{i}.txt", f"word{i} alpha unique{i}")
            state = b / "state"
            state.mkdir()
            (state / "hold").write_text("x")
            helper = f"{sys.executable} {EV}/helper_conc.py {state}"
            cmd = [self.engine, "run", b / "ix", folder, "--helper-cmd", helper, "--helpers", str(N)]
            env = os.environ.copy()
            if self.plant:
                env["JSR_PLANT"] = self.plant
            proc = subprocess.Popen(list(map(str, cmd)), stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                    text=True, cwd=self.repo, env=env, start_new_session=True)
            target = min(N, nfiles)
            deadline = time.monotonic() + 12
            try:
                while time.monotonic() < deadline:
                    if proc.poll() is not None:
                        break
                    # helper_conc.py writes live, then max, under its lock: read both under it.
                    live, observed = conc_state(state)
                    if live >= target:
                        break
                    time.sleep(0.01)
                observed = conc_state(state)[1]
                (state / "hold").unlink(missing_ok=True)
                out, err = proc.communicate(timeout=120)
            finally:
                if proc.poll() is None:
                    try:
                        os.killpg(proc.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    proc.wait()
            need(proc.returncode == 0, f"N={N}: engine exit {proc.returncode}: {err[-200:]}")
            same(observed, target, f"N={N}: greatest helpers alive at once (want min(N,files))")
    def _equal_over_n(self, make, label, with_committed=True):
        """make(folder) builds a deterministic folder; run it at N=1,2,4,8 and require that
        the listing, dump, answers, report counts and committed lines agree. One shared source
        folder is used for every N so the folder's own absolute path is identical across runs."""
        b = self.clean(label)
        folder = b / "folder"
        make(folder)
        ref = None
        for N in (1, 2, 4, 8):
            ix = b / f"ix{N}"
            report, committed, _ = self.run_engine([folder], ix, opts=["--helpers", str(N)])
            snap = {
                "list": self.listing(ix),
                "dump": self.dump(ix),
                "answers": self.hit_sets(ix),
                "fingerprinted": report["fingerprinted"],
                "readers_run": report["readers_run"],
                "outcomes": report["outcomes"],
            }
            if with_committed:
                snap["committed"] = committed
            if ref is None:
                ref = snap
            else:
                for k in snap:
                    same(snap[k], ref[k], f"{label}: {k} differs between N=1 and N={N}")
        return ref
    def D1b_equal_distinct_and_dedup(self):
        def make(folder):
            for i in range(8):
                self.write(folder / f"f{i}.txt", f"word{i} alpha beta unique{i}")
            for i in range(3):  # same content at several paths -> read once
                self.write(folder / f"dup{i}.txt", "shared shared content identical here")
        ref = self._equal_over_n(make, "D1b")
        # dedup: 8 distinct + 3 identical = 11 places, but only 9 readers run (identical read once)
        same(ref["readers_run"], 9, "same content at several paths must run one reader")
    def D1d_equal_failures(self):
        def make(folder):
            self.write(folder / "good.txt", "alpha healthy unique0")
            self.write(folder / "crash.txt", "#!fake crash\n")
            self.write(folder / "malformed.txt", "#!fake malformed\n")
            self.write(folder / "toomuch.txt", "#!fake too-much\n")
        self._equal_over_n(make, "D1d")
        self.history("equal", "D1d-history")
    def D1c_equal_after_kill(self):
        # A kill at a disk operation, then a run to completion: the result must not depend on N.
        b = self.clean("D1c")
        folder = b / "folder"
        for i in range(12):
            self.write(folder / f"f{i}.txt", f"word{i} alpha unique{i}")
        ref = None
        for N in (1, 2, 4, 8):
            ix = b / f"ix{N}"
            # stop partway (engine ends abruptly); ignore its exit, then a full run.
            self.run_engine([folder], ix, opts=["--helpers", str(N), "--stop-after-disk-ops", "3"],
                            expect=None)
            report, committed, _ = self.run_engine([folder], ix, opts=["--helpers", str(N)])
            snap = {
                "list": self.listing(ix),
                "dump": self.dump(ix),
                "answers": self.hit_sets(ix),
                "outcomes": report["outcomes"],
            }
            if ref is None:
                ref = snap
            else:
                for k in snap:
                    same(snap[k], ref[k], f"D1c: {k} differs between N=1 and N={N} after a kill")
        self.history("kill", "D1c-history")

    def D6_merge_bound(self):
        # Many small commits with a low merge bound: merging is bounded, re-runs equal fresh,
        # and answers do not depend on how many pieces hold the index.
        # Each file carries many distinct words, so the indexed content (far above the low bound)
        # cannot be held in one piece once the merge bound forbids it.
        def build(folder, n):
            for i in range(n):
                words = " ".join(f"w{i}_{j}" for j in range(40)) + f" alpha beta common{i % 5}"
                self.write(folder / f"f{i}.txt", words)

        LOW = "4096"
        b = self.clean("D6")
        folder = b / "folder"
        build(folder, 40)
        low = b / "low"
        self.run_engine([folder], low, opts=["--commit-every", "2", "--piece-merge-bytes", LOW])
        self.call([self.engine, "upkeep", low, "--piece-merge-bytes", LOW])
        pieces_low = self.pieces(low)
        total = sum(int(l.split()[2]) for l in self.store_lines(low, "pieces") if l.startswith("piece "))
        need(total > int(LOW), "test setup: indexed content must exceed the merge bound")
        need(len(pieces_low) >= 2, f"a low --piece-merge-bytes must leave more than one piece (got {len(pieces_low)})")

        # High bound on the same folder: answers must match the many-piece index.
        high = b / "high"
        self.run_engine([folder], high, opts=["--piece-merge-bytes", "268435456"])
        self.call([self.engine, "upkeep", high, "--piece-merge-bytes", "268435456"])
        same(self.hit_sets(low), self.hit_sets(high),
             "answers depend on whether the index holds one piece or many")

        # Re-run equals a fresh index (listing, dump, answers).
        fresh = b / "fresh"
        build(fresh / "folder", 40)
        self.run_engine([fresh / "folder"], fresh / "ix", opts=["--piece-merge-bytes", LOW, "--commit-every", "2"])
        self.call([self.engine, "upkeep", fresh / "ix", "--piece-merge-bytes", LOW])
        self.run_engine([folder], low, opts=["--piece-merge-bytes", LOW])  # re-run over the existing index
        self.call([self.engine, "upkeep", low, "--piece-merge-bytes", LOW])
        same(self.hit_sets(low), self.hit_sets(fresh / "ix"), "re-run answers differ from a fresh index")

    def D4(self):
        import hashlib
        secret='secretoutsidepayload';inside='innocent inside content alpha';payload=secret+' '+'y'*(len(inside)-len(secret)-1)
        for kind in ('file','parent','grandparent','pipe','linkpipe'):
            for rnd in range(self.runs):
                b=self.clean(f'D4-{kind}');f=b/'folder';ix=b/'ix';state=b/'state';state.mkdir()
                self.write(f/'decoy.txt','decoy alpha');deep=f/'mid/inner';self.write(deep/'target.txt',inside)
                if kind=='parent':outside=b/'outside';self.write(outside/'target.txt',payload);victim=deep
                elif kind=='grandparent':outside=b/'outside';self.write(outside/'inner/target.txt',payload);victim=f/'mid'
                else:outside=self.write(b/'outside',payload);victim=deep/'target.txt'
                helper=f'{sys.executable} {EV}/swap_helper.py {state}'
                cmd=[self.engine,'run',ix,f,'--helper-cmd',helper,'--helpers','1']
                env=dict(os.environ)
                if self.plant:env['JSR_PLANT']=self.plant
                proc=subprocess.Popen(list(map(str,cmd)),stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env,start_new_session=True)
                try:
                    deadline=time.monotonic()+30
                    while not (state/'ready').exists():
                        if proc.poll() is not None:raise Fail('engine exited before decoy gate: '+proc.communicate()[1][:300])
                        if time.monotonic()>deadline:raise Fail('decoy gate not reached (watchdog)')
                        time.sleep(.001)
                    if kind in ('parent','grandparent'):victim.rename(victim.with_name(victim.name+'.original'))
                    else:victim.unlink()
                    if kind=='pipe':os.mkfifo(victim)
                    elif kind=='linkpipe':os.mkfifo(b/'fifo');victim.symlink_to(b/'fifo')
                    else:victim.symlink_to(outside)
                    (state/'release').touch()
                    out,err=proc.communicate(timeout=30);same(proc.returncode,0,'swapped '+kind+' run failed: '+err[:200])
                    self.call([self.jsr,'check',ix])
                    need(all(not a['hits'] for a in self.answers(ix,[secret])),'outside answer '+kind)
                    need(secret not in self.dump(ix),'outside dump '+kind)
                    need(all(p.get('fingerprint')!=hashlib.sha256(payload.encode()).hexdigest() for p in self.places(ix)),'outside file listed '+kind)
                    need(not any(secret.encode() in p.read_bytes() for p in ix.iterdir() if p.is_file()),'outside bytes stored '+kind)
                finally:
                    (state/'release').touch()
                    if proc.poll() is None:
                        try:os.killpg(proc.pid,signal.SIGKILL)
                        except ProcessLookupError:pass
                        proc.wait()
            print(f'D4 kind={kind} runs={self.runs} reached={self.runs}',flush=True)

    def B12(self):
        print('B12 load='+str(os.getloadavg())+' figures only; no thresholds',flush=True)
        for n in ([100000,1000000] if self.full else [1000,10000]):
            p=self.call([sys.executable,'-B',EV/'measure.py',self.engine,'figures',n],timeout=3600,env={'TMPDIR':self.tmp})
            print('B12 files='+str(n)+' '+p.stdout.replace('\n','; '),flush=True)
    def D19(self):
        b=self.clean('D19');f=b/'folder';ix=b/'ix'
        for i in range(1100):self.write(f/f'f{i:04}.txt',(' '.join(f'u{i}v{j}' for j in range(30))+f' all{i%7} common') if self.full else 'common shared body')
        for r in range(2):
            if r:
                for i in range(300):self.write(f/f'f{i:04}.txt',(' '.join(f'u{i}v{j}r0' for j in range(30))+' common') if self.full else 'common revised body')
            print(f'D19 round={r+1}/2 documents=1100 distinct-words-per-file={30 if self.full else 3}',flush=True)
            self.call([self.engine,'run',ix,f,'--helper-cmd',str(self.jsr)+' helper','--small'],timeout=1800)
        self.call([self.engine,'upkeep',ix,'--small']);self.call([self.jsr,'check',ix]);need(len(self.pieces(ix))>=2,'D19 did not exercise multiple bounded pieces')
        for a in self.answers(ix,['common','u1099v3','u5v0r0'] if self.full else ['common','shared','revised']):need(a['hits'],'D19 expected words missing')
    def D11(self):
        import itertools
        b=self.clean('D11');f=b/'folder';ix=b/'ix';state=b/'state';state.mkdir()
        seqs=[''.join(s) for s in itertools.product('DT',repeat=4)];hist={s:[] for s in seqs}
        for s in seqs:self.write(f/f'q{s}.txt',s)
        helper=f'{sys.executable} {EV}/sequence_helper.py {state}'
        for _ in range(5):
            self.run_engine([f],ix,helper=helper,opts=['--helpers','16','--bound','ms=1500'])
            ps={p['path']:p for p in self.places(ix)}
            for s in seqs:hist[s].append(ps[f'q{s}.txt']['outcome'])
        for s in seqs:
            d=t=0;done=None;expected=[]
            for c in s+'A':
                if not done:
                    if c=='D':
                        d+=1
                        if d==2:done='died'
                    elif c=='T':
                        t+=1
                        if t==3:done='failed time bound'
                    else:done='full'
                expected.append(done or 'waiting')
            same(hist[s],expected,'death/timeout sequence '+s)

    def hits(self,ix,q):return [h['path'] for h in self.answers(ix,[q])[0]['hits']]
    def js(self,*args,**kw):return self.call([self.jsr,*args],**kw)
    def index(self,folders,ix,opts=(),helper=None,maker=None,now=None,small=False,env=None):
     helper=helper if helper is not None else str(self.jsr)+' helper'
     cmd=[self.engine,'run',ix,*folders,'--helper-cmd',helper,*opts]
     if maker:cmd+=['--maker',maker]
     if now is not None:cmd+=['--now',str(now)]
     if small:cmd+=['--small']
     r=self.call(cmd,env=env);return json.loads(r.stdout.splitlines()[-1][7:])

    def compare(self,a,b):
     same(self.listing(a),self.listing(b),'listings differ')
     same(self.js('dump',a).stdout,self.js('dump',b).stdout,'stored words differ')
     def rows(ix):return [[(h['path'],h['score']) for h in r['hits']] for r in self.answers(ix,CONTRACT_QUERIES)]
     same(rows(a),rows(b),'answers differ')

    def coverage(self,ix,report=None):
     rows=self.listing(ix);ps=[p for p in rows if p['type']=='place'];fs=[p for p in rows if p['type']=='folder']
     counts=dict(collections.Counter(p['outcome'] for p in ps if p['outcome']!='full'))
     counts.update(folders_not_seen=sum(not f['seen'] for f in fs),folders_incomplete=sum(f['seen'] and f['walk']=='incomplete' for f in fs),exact=True)
     for r in self.answers(ix,['alpha','nohitnonexistent','']):
      same(r['searched'],['words'],'search kinds');same({k:v for k,v in r['not_covered'].items() if v},{k:v for k,v in counts.items() if v},'coverage counts')
      for h in r['hits']: same(h['commit'],r['commit'],'hit from another commit')
     if report:
      same(report['places'],len(ps),'report places');same({k:v for k,v in report['outcomes'].items() if v},dict(collections.Counter(p['outcome'] for p in ps)),'report outcomes')

    def fake_run(self,f,ix,opts=(),**kw):return self.index([f],ix,opts=opts,helper=str(self.fake),**kw)

    def outcome(self,ix,name):return next(p['outcome'] for p in self.places(ix) if p['path']==name)

    @contextlib.contextmanager
    def gated(self,b,f,ix,maker=None):
     """Block helper at a protocol boundary, no timing-selected correctness event."""
     ready=b/'ready';release=b/'release';os.mkfifo(ready);os.mkfifo(release)
     need(self.engine.exists(),'Part B enginetool not built')
     rfd=os.open(ready,os.O_RDONLY|os.O_NONBLOCK)
     # O_RDWR keeps the FIFO usable until the helper opens its read end.
     wfd=os.open(release,os.O_RDWR|os.O_NONBLOCK)
     env=os.environ.copy();env.update(CHECK_READY=str(ready),CHECK_RELEASE=str(release))
     if self.plant:env['JSR_PLANT']=self.plant
     cmd=[str(self.engine),'run',str(ix),str(f),'--helper-cmd',f'{sys.executable} {self.repo}/crates/jsr/tests/gate_helper.py {ready} {release}','--helpers','1','--commit-every','1','--bound','ms=60000']
     if maker:cmd+=['--maker',maker]
     output=open(b/'process.log','w');p=subprocess.Popen(cmd,stdout=output,stderr=subprocess.STDOUT,env=env,start_new_session=True)
     try:
      # An infrastructure deadline does not decide product correctness.
      import time
      deadline=time.monotonic()+60;got=False
      while time.monotonic()<deadline:
       readable,_,_=select.select([rfd],[],[],1)
       if readable and os.read(rfd,1)==b'R':got=True;break
       if p.poll() is not None:raise Fail('engine exited before controlled helper gate: '+(b/'process.log').read_text()[:400])
      if not got:raise Unverified('helper gate not reached; watchdog; see '+str(b/'process.log'))
      yield p,wfd
     finally:
      if p.poll() is None:p.kill();p.wait()
      # Stop every test helper too; this process group belongs entirely to this check.
      try:os.killpg(p.pid,signal.SIGKILL)
      except ProcessLookupError:pass
      os.close(rfd);os.close(wfd);output.close()

    def prefixed(self,text,prefix):
     ls=[l for l in text.splitlines() if l.startswith(prefix)];need(len(ls)==1,'missing '+prefix+' JSON');return json.loads(ls[0][len(prefix):])

    def B2(self):
     b=self.clean('B2');f=b/'folder';g=b/'other';ix=b/'ix';g.mkdir()
     names=['add','change','touch','remove','rename','move','copy','empty','damage']
     for n in names:self.write(f/(n+'.txt'),'alpha '+n)
     self.write(f/'bad.pdf','broken before')
     self.index([f,g],ix,helper=str(self.fake),now=STAMP+10_000_000_000)
     print('B2 mutation seed 1729',file=self.log)
     order=names[:];random.Random(1729).shuffle(order)
     for n in order:
      p=f/(n+'.txt')
      if n=='add':self.write(f/'added.txt','beta added')
      elif n=='change':self.write(p,'beta replacement',STAMP+1)
      elif n=='touch':os.utime(p,ns=(STAMP+2,STAMP+2))
      elif n=='remove':p.unlink()
      elif n=='rename':p.rename(f/'renamed.txt')
      elif n=='move':p.rename(g/'moved.txt')
      elif n=='copy':shutil.copy2(p,g/'copied.txt')
      elif n=='empty':self.write(p,'',STAMP+3)
      elif n=='damage':self.write(p,b'ASCII damaged content',STAMP+4)
     for helpers,batch in ((1,1),(3,7)):
      out=b/f'rerun-{helpers}';# independent initial history with same bytes
      self.index([f,g],out,helper=str(self.fake),now=STAMP+10_000_000_000,opts=['--helpers',str(helpers),'--commit-every',str(batch)])
      self.index([f,g],ix,helper=str(self.fake),now=STAMP+10_000_000_000,opts=['--helpers',str(helpers),'--commit-every',str(batch)])
      self.compare(ix,out)
     p=self.write(f/'hidden.txt','alpha');self.index([f,g],ix,helper=str(self.fake),now=STAMP+10_000_000_000)
     self.write(p,'bravo');self.index([f,g],ix,helper=str(self.fake),now=STAMP+10_000_000_000)
     need('hidden.txt' in self.hits(ix,'alpha'),'ordinary run unexpectedly found same-size/time edit')
     self.index([f,g],ix,helper=str(self.fake),now=STAMP+10_000_000_000,opts=['--fingerprint-all'])
     need('hidden.txt' not in self.hits(ix,'alpha'),'old words retained after fingerprint-all');need('hidden.txt' in self.hits(ix,'bravo'),'new words absent')
     # The same final folders also pass through the real jsr/helper path.
     self.index([f,g],b/'real-history');self.write(f/'real-change.txt','alpha before')
     self.index([f,g],b/'real-history');self.write(f/'real-change.txt','beta after',STAMP+5)
     self.index([f,g],b/'real-history',opts=['--fingerprint-all']);self.index([f,g],b/'real-fresh')
     self.compare(b/'real-history',b/'real-fresh')
     # Chosen time, no clock: a recent stamp gets fingerprinted once more.
     h=b/'fresh-time';self.write(h/'fresh.txt','alpha',STAMP)
     self.index([h],b/'fresh-time-ix',helper=str(self.fake),now=STAMP+1_000_000_000)
     r=self.index([h],b/'fresh-time-ix',helper=str(self.fake),now=STAMP+10_000_000_000);same(r['fingerprinted'],1,'recent stamp not fingerprinted again');same(r['readers_run'],0,'fresh timestamp reran reader')
     r=self.index([h],b/'fresh-time-ix',helper=str(self.fake),now=STAMP+10_000_000_000);same(r['fingerprinted'],0,'recent-stamp flag never cleared')

    def B3(self):
     b=self.clean('B3');print('B3 fixed seed 73; stop at helper admission after walk commit',file=self.log)
     for rerun in (False,True):
      d=b/('rerun' if rerun else 'first');f=d/'folder';ix=d/'ix';p=self.write(f/'one.txt','alpha old')
      before=[]
      if rerun:
       self.index([f],ix);before=self.places(ix);self.write(p,'beta replacement',STAMP+100)
      self.index([f],d/'reference');after=self.places(d/'reference')
      with self.gated(d,f,ix) as (proc,release):
       text=(d/'process.log').read_text();reported=[int(l.split()[1]) for l in text.splitlines() if l.startswith('committed ')]
       need(reported,'helper started before walk commit was reported')
       # Search and check both use real processes during the run and after SIGKILL.
       self.coverage(ix);proc.kill();proc.wait()
       c=self.js('check',ix);generation=int(c.stdout.split()[2]);need(generation>=max(reported),'reported commit lost')
       for r in self.places(ix):
        need((r['size'],r['mtime']) in {(x['size'],x['mtime']) for x in before+after},'post-kill file version never existed')
       self.coverage(ix)
      # killed helper's process group is cleaned before restart; stale output cannot be admitted.
      self.index([f],ix);self.compare(ix,d/'reference')

    def B7(self):
     b=self.clean('B7')
     for mode in ('crash','malformed','incomplete','extra','too-much','memory','hang'):
      d=b/mode;f=d/'folder';ix=d/'ix';self.write(f/'good.txt','alpha healthy');self.fake_run(f,ix)
      self.write(f/'bad.txt','#!fake '+mode+'\n')
      opts=['--bound','memory-bytes=16777216','--bound','ms='+('50' if mode=='hang' else '60000'),'--bound','chars=1000']
      for attempt in range(1,5):
       r=self.fake_run(f,ix,opts=opts)
       out=self.outcome(ix,'bad.txt');need(self.outcome(ix,'good.txt')=='full','other file affected by '+mode)
       need(self.hits(ix,'healthy')==['good.txt'],'healthy record corrupted')
       bad=next(p for p in self.places(ix) if p['path']=='bad.txt')
       self.coverage(ix,r)
       if mode=='hang':same(out,'waiting' if attempt<3 else 'failed time bound','timeout retry outcome');need(not bad['record'],'timeout stored as costly record')
       else:
        same(out,'waiting' if attempt==1 else 'died',mode+' retry outcome')
        if attempt==1:need(not bad['record'],'first helper death became a record')
       if attempt==4:same(r['readers_run'],0,'terminal helper failure retried')
      r=self.fake_run(f,ix,opts=opts if mode=='hang' else ['--bound','memory-bytes=33554432','--bound','ms=60000','--bound','chars=1000'],maker='txt retry-version')
      same(self.outcome(ix,'bad.txt'),'waiting','reader change did not reset failure attempts')
     # once remembers only its own temporary state; first death is retried, then reused.
     f=b/'once/folder';ix=b/'once/ix';self.write(f/'once.txt','#!fake once chosen-name\nalpha')
     env={'FAKEHELPER_STATE':b/'once/state'};Path(env['FAKEHELPER_STATE']).mkdir()
     self.fake_run(f,ix,env=env);same(self.outcome(ix,'once.txt'),'waiting','once first death')
     self.fake_run(f,ix,env=env);same(self.outcome(ix,'once.txt'),'full','once retry')
     # Changed during a read: size/time mismatch invalidates even a whole helper answer.
     d=b/'changing';f=d/'folder';ix=d/'ix';p=self.write(f/'changing.txt','alpha old')
     with self.gated(d,f,ix) as (proc,release):
      self.write(p,'beta new longer',STAMP+99);os.write(release,b'G');proc.wait(timeout=60)
      need(proc.returncode==0,'controlled run failed')
      same(self.outcome(ix,'changing.txt'),'waiting','changed-during-read admitted');need(not self.hits(ix,'alpha'),'discarded words searchable')
     # Unopened must retry; no sleep, restore permission explicitly before the second run.
     if os.geteuid()==0:raise Unverified('cannot enforce unreadability as root')
     d=b/'unopened';f=d/'folder';p=self.write(f/'locked.txt','alpha lock');p.chmod(0)
     try:
      self.index([f],d/'ix');need(self.outcome(d/'ix','locked.txt').startswith('unopened '),'not unopened')
     finally:p.chmod(0o600)
     r=self.index([f],d/'ix');same(r['readers_run'],1,'unopened not retried');same(self.outcome(d/'ix','locked.txt'),'full','unopened retry not read')

def main():
 suite=Suite(sys.argv[1],sys.argv[2],'--full' in sys.argv[3:]);ok=True
 cases={'B2':suite.B2,'B3':suite.B3,'B7':suite.B7,'B12':suite.B12,'D1a':suite.D1a_concurrency,'D1b':suite.D1b_equal_distinct_and_dedup,'D1c':suite.D1c_equal_after_kill,'D1d':suite.D1d_equal_failures,'D4':suite.D4,'D6':suite.D6_merge_bound,'D11':suite.D11,'D19':suite.D19}
 logs=suite.tmp/'logs';logs.mkdir()
 for id,check in cases.items():
  suite.caseid=id
  with (logs/(id+'.log')).open('w',buffering=1) as log:
   suite.log=log
   try:check();print('PASS '+id,flush=True)
   except Exception as ex:
    ok=False;log.write(traceback.format_exc());print('FAIL '+id+' '+str(ex).replace('\n',' ')[:500],flush=True)
  suite.log=None
 print('counts B2 seed=1729; B3 seed=73 controlled-gates=2; B7 modes=7 attempts-per-mode=4; B12 sizes='+str([100000,1000000] if suite.full else [1000,10000])+'; D1 gate=1,2,4,8,16 equality=1,2,4,8; D4 runs-per-kind='+str(suite.runs)+' kinds=5; D6 documents=40; D11 sequences=16 events=4 rounds=5; D19 documents=1100 rounds=2',flush=True)
 return 0 if ok else 1
if __name__=='__main__':sys.exit(main())
