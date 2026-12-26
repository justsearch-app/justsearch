#!/usr/bin/env python3
"""Store slow checks. Stdlib only.
Logs, fixtures, builds and fault trials belong to the supplied empty work folder.
"""
import collections
import copy
import hashlib
import json
import os
from pathlib import Path
import random
import re
import select
import shutil
import struct
import subprocess
import sys
import time
import traceback
import threading
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'record/slow'))
import form2 as f
from record_form import text_record, make_record, parse_record, read_file, sha, MARKER, fixtures
SEEDS=(61453,20261114)
PROCS=set()
LOG=None
def log(s):
    if LOG:
        message=str(s)
        if message.startswith(('< kv ', '< value ', '< rec ', '< key ')):return
        LOG.write(message[:240]+(' ...' if len(message)>240 else '')+'\n')

def need(ok,why):
    if not ok: raise AssertionError(why)

def hx(b): return b.hex() or '-'

def unhex(s): return b'' if s=='-' else bytes.fromhex(s)

def fields(line,prefix):
    p=line.split();need(p and p[0]==prefix,'expected '+prefix+': '+line)
    return dict(x.split('=',1) for x in p[1:] if '=' in x)

def run(args,**kw):
    log('$ '+' '.join(map(str,args)))
    p=subprocess.run(list(map(str,args)),stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=300,**kw)
    log(p.stdout.decode(errors='replace'));log('exit='+str(p.returncode));return p

def inventory(folder):
    return {str(p.relative_to(folder)):('link',os.readlink(p)) if p.is_symlink() else ('file',sha(p.read_bytes()).hex())
            for p in Path(folder).rglob('*') if not p.is_dir()}

class Tool:
    def __init__(self,suite,folder,mode='writer',opts=None,extra=(),allow=False,gate=None):
        self.s=suite;self.folder=Path(folder)
        args=[str(suite.binary),str(folder),mode,'--small']
        for k,v in (suite.options if opts is None else opts).items(): args+=['--set',f'{k}={v}']
        args+=list(map(str,extra));log('$ '+' '.join(args))
        # A Python exec gate permits both real store processes to start from the same release.
        kw={}
        if gate is not None:
            gatefd,readyfd=gate
            args=[sys.executable,'-c','import os,sys; os.write(int(sys.argv[2]),b"r"); os.read(int(sys.argv[1]),1); os.execv(sys.argv[3],sys.argv[3:])',str(gatefd),str(readyfd),*args]
            kw['pass_fds']=(gatefd,readyfd)
        self.allow=allow
        self.err=open(suite.current_log+'.stderr','a')
        self.p=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=self.err,
                                env=suite.env,bufsize=0,**kw)
        PROCS.add(self.p);self.open=None
        if gate is None:self.accept(allow)
    def accept(self,allow=False):
        self.open=self.line();self.number=int(self.open.split()[1]) if self.open.startswith("open ") else 0
        if not allow:need(re.fullmatch(r'open \d+',self.open),'opening: '+self.open)
        return self.open
    def line(self):
        # Watchdog prevents an unavailable protocol from hanging forever; elapsed time never means PASS.
        ready,_,_=select.select([self.p.stdout],[],[],90)
        need(ready,'UNVERIFIED: process stalled waiting for protocol output')
        s=self.p.stdout.readline();need(s!=b'','unexpected EOF exit='+str(self.p.poll()))
        s=s.decode().rstrip('\n');log('< '+s);return s
    def cmd(self,command):
        log('> '+command);self.p.stdin.write((command+'\n').encode());self.p.stdin.flush();a=[self.line()]
        if command.split()[0] in ('range','rec-list','pieces','dump','files','levels'):
            while not a[-1].startswith(('end ','error ')): a.append(self.line())
        return a
    def one(self,cmd,expected=None):
        a=self.cmd(cmd);need(len(a)==1,'expected single answer: '+repr(a))
        if expected is not None:need(a[0]==expected,f'{cmd}: expected {expected!r}, got {a[0]!r}')
        return a[0]
    def stats(self):return {k:int(v) for k,v in fields(self.one('stats'),'stats').items()}
    def close(self,kill=False,killed=False):
        kill = kill or killed
        if self.p.poll() is None:
            if kill:self.p.kill()
            else:self.p.stdin.close()
        rc=self.p.wait(timeout=90);PROCS.discard(self.p);self.p.stdout.close();self.err.close()
        if not kill:
            expected=1 if self.allow and (self.open or '').startswith('error ') else 0
            need(rc==expected,'tool exit '+str(rc))
    def __enter__(self):return self
    def __exit__(self,typ,value,tb):self.close(kill=typ is not None)
    command = cmd
    def kill(self): self.close(kill=True)


class Model:
    def __init__(self):self.table={};self.records={};self.pieces={};self.number=0
    def stage(self,t,verb,*args):
        t.one(' '.join([verb,*[hx(v) if isinstance(v,bytes) else str(v) for v in args]]),'ok')
        if verb=='put':self.table[args[0]]=args[1]
        if verb=='del':self.table.pop(args[0],None)
        if verb=='rec-add':self.records.setdefault(parse_record(args[0]).key,args[0])
        if verb=='rec-del':self.records.pop(args[0],None)
        if verb=='piece-add':self.pieces[args[0]]=args[1]
        if verb=='piece-del':self.pieces.pop(args[0],None)
    def commit(self,t):self.number+=1;t.one('commit',f'committed {self.number}')
    def dump(self):
        return ([f'kv {hx(k)} {hx(v)}' for k,v in sorted(self.table.items())]+
                ['rec '+hx(v) for k,v in sorted(self.records.items())]+
                [f'piece {k} {len(v)} {sha(v).hex()}' for k,v in sorted(self.pieces.items())]+[f'end {self.number}'])
    def assert_all(self,t):
        need(t.cmd('dump')==self.dump(),'whole committed state differs')
        t.one('check',f'ok {self.number}')
        keys=sorted(self.table)
        probes=keys if t.s.full else [keys[i] for i in (0,len(keys)//2,-1) if keys]
        for k in sorted(set(probes)|{b'',b'\x00',b'\xff',b'absent'}):
            t.one('get '+hx(k),'value '+hx(self.table[k]) if k in self.table else 'none')
        ks=sorted(self.table)
        candidates=[None,b'\x00',b'\xff',b'absent']+[ks[i] for i in (0,len(ks)//2,-1) if ks]
        if not t.s.full:candidates=[None,b'\x00',b'\xff']+[ks[len(ks)//2]] if ks else [None,b'\x00',b'\xff']
        if t.s.full:
            ranges=[(a,b,limit) for a in candidates for b in candidates if b!=b'' for limit in (None,0,1,7)]
        else:
            middle=ks[len(ks)//2] if ks else b'absent'
            ranges=[(None,None,None),(None,None,1),(b'\x00',b'\xff',7),
                    (middle,None,1),(middle,middle,None),(b'\xff',b'\x00',0)]
        for a,b,limit in ranges:
            rows=[(k,v) for k,v in sorted(self.table.items()) if (a is None or k>=a) and (b is None or k<b)]
            if limit is not None:rows=rows[:limit]
            command=f'range {hx(a or b"")} {hx(b or b"")}' + ('' if limit is None else ' '+str(limit))
            need(t.cmd(command)==[f'kv {hx(k)} {hx(v)}' for k,v in rows]+[f'end {len(rows)}'],'range bounds/limit: '+command)
        for k,raw in sorted(self.records.items()):t.one('rec-get '+hx(k),'rec '+hx(raw))
        t.one('rec-get '+hx(parse_record(text_record('absent-record')).key),'none')
        prefixes={b'',b'\x00',b'\xff',sha(b'absent-record')}
        for k in (self.records if t.s.full else sorted(self.records)[:2]):prefixes.update((k[:31],k[:32],k[:33],k,k+b'\x00'))
        for p in prefixes:
            rows=['key '+hx(k) for k in sorted(self.records) if k.startswith(p)]
            need(t.cmd('rec-list '+hx(p))==rows+[f'end {len(rows)}'],'record prefix '+hx(p))
        rows=[f'piece {k} {len(v)}' for k,v in sorted(self.pieces.items())]
        need(t.cmd('pieces')==rows+[f'end {len(rows)}'],'piece listing')
        for k,v in self.pieces.items():
            for off,n in ((0,len(v)),(len(v),0),(len(v)//2,len(v)-len(v)//2)):
                t.one(f'piece-read {k} {off} {n}','bytes '+hx(v[off:off+n]))
    def upkeep(self, tool):
        line = tool.one('upkeep')
        need(line.startswith('upkeep '), 'upkeep: '+line)
        number = int(line.split()[1])
        need(number in (self.number, self.number+1), 'upkeep commit number')
        self.number = number


class Suite:
    def __init__(self,root,tmp,full=False):
        self.root=Path(root).resolve();self.work=Path(tmp).resolve();self.full=full
        self.logs=self.work/'logs';self.logs.mkdir();self.serial=0;self.results={};self.current_log=''
        self.env=os.environ.copy()
        self.binary=self.work/'build/release/examples/storetool'
        self.options={'block-bytes':128,'run-fanout':3,'table-file-bytes':512,'upkeep-bytes':1800,
                      'cache-bytes':1,'record-file-bytes':1024,'rewrite-dead-bytes':1}
        self.history_result=None
        self.valid,self.bad,self.not_form=fixtures(self.work/'fixtures')
    def require(self): pass
    def folder(self,label):
        self.serial+=1;p=self.work/f'{self.serial:05d}-{label}';p.mkdir();return p
    def tool(self,folder,mode='writer',flags=(),**kw):
        if 'allow_error' in kw:kw['allow']=kw.pop('allow_error')
        if flags:kw['extra']=flags
        return Tool(self,folder,mode,**kw)
    def case(self,name,fn):
        global LOG
        self.current_log=str(self.logs/(name+'.log'))
        start=time.monotonic()
        with open(self.current_log,'w') as LOG:
            log('seeds='+repr(SEEDS))
            try:fn()
            except Exception as e:
                detail=str(e).splitlines()[0];log(traceback.format_exc());self.results[name]=False
            else:detail='';self.results[name]=True
            finally:
                for p in list(PROCS):
                    if p.poll() is None:p.kill()
                    p.wait(timeout=90);PROCS.discard(p)
        LOG=None
        print(('PASS ' if self.results[name] else 'FAIL ')+name+' '+(detail or f'seconds={time.monotonic()-start:.3f}'),flush=True)
    def protocol(self):
        folder=self.folder('protocol')
        with self.tool(folder) as w:
            need(w.one('cache').startswith('cache bytes='),'cache protocol absent')
            need('largest-read' in w.stats(),'stats lacks largest-read')
            need(w.cmd('levels')==['end 0'],'empty levels')
            d=fields(w.one('upkeep'),'upkeep');need(d.get('step')=='none' and d.get('more')=='0','idle upkeep answer')
    def file_audit(self,w,m,settled=False):
        c=f.load(w.folder,m.number)
        expected=[f"table {r['level']} {r['name']} {r['length']} {r['entries']} {r['deletions']} {hx(r['first'])} {hx(r['last'])}" for r in c['runs']]
        need(w.cmd('levels')==expected+[f'end {len(expected)}'],'levels does not match commit list')
        need({k[1:]:v for k,v in c['table'].items() if k.startswith(b'\x00')}==m.table,'independent table/model')
        need({k[1:] for k in c['table'] if k.startswith(b'\x01')}==set(m.records),'independent record keys/model')
        for recfile in c['records']:
            records=list(read_file(w.folder/recfile['name']))
            dead=sum(len(r.raw) for r in records if r.key not in m.records)
            need(dead==recfile['dead'],'record-file dead byte count differs')
        st=w.stats();need('largest-read' in st,'stats lacks largest-read')
        log('observed largest-read='+str(st['largest-read']))
        cache={k:int(v) for k,v in fields(w.one('cache'),'cache').items()}
        sizes=[r['run']['index_length'] for r in c['runs']]
        need(cache['bound']==self.options['cache-bytes'],'cache bound ignored')
        need(cache['bytes']<=cache['bound']+max(sizes,default=0),'cache bytes exceeds bound plus one index')
        if cache['bytes']>cache['bound']:need(cache['indexes']==1,'more than current index retained over bound')
        if settled:
            need(sum(r['level']==0 for r in c['runs'])<self.options['run-fanout'],'more=0 with level0 trigger')
            for level in range(1,64):
                need(sum(r['length'] for r in c['runs'] if r['level']==level)<=self.options['table-file-bytes']*self.options['run-fanout']**level,'more=0 over target')
            need(all(2*r['deletions']<r['entries'] for r in c['runs']),'more=0 deletion-heavy file')
            actual={}
            for r in c['records']:
                for rec in read_file(w.folder/r['name']):need(rec.key not in actual,'duplicate record');actual[rec.key]=rec.raw
            need(actual==m.records,'more=0 retains removed/missing record bytes')
        return c
    def snapshot(self,w,m):
        m.assert_all(w);c=self.file_audit(w,m)
        original=inventory(w.folder)
        with self.tool(w.folder,'reader') as r:
            if self.full:m.assert_all(r)
            else:
                need(r.cmd('dump')==m.dump(),'reopened reader/model differs')
                r.one('check',f'ok {m.number}')
        need(inventory(w.folder)==original,'reader changed folder')
        return c
    def due(self,c):
        rs=c['runs'];fan=self.options['run-fanout'];target=self.options['table-file-bytes']
        for n in range(1,63):
            a=[r for r in rs if r['level']==n]
            if sum(r['length'] for r in a)>target*fan**n:return 'push',n
        zero=[r for r in rs if r['level']==0]
        if len(zero)>=fan or any(2*r['deletions']>=r['entries'] for r in zero):return 'level0',0
        for n in range(1,63):
            if any(r['level']==n and 2*r['deletions']>=r['entries'] for r in rs):return 'deletions',n
        if any(r['dead']>=self.options['rewrite-dead-bytes'] for r in c['records']):return 'records',None
        return 'none',None
    def step(self,w,m,c=None,audit=True):
        c=c or f.load(w.folder,m.number);kind,level=self.due(c)
        line=w.one('upkeep');d=fields(line,'upkeep');number=int(line.split()[1]);
        need(set(d)>={'more','step','from','inputs','outputs','input-bytes','read-bytes','written-bytes','merged-runs','rewritten-records'},'incomplete upkeep fields: '+line)
        need(d.get('step')==kind,'priority/step kind: '+line)
        need(d.get('from')==('-' if level is None else str(level)),'step source level')
        need(number==m.number+(kind!='none'),'step commit number');m.number=number
        after=f.load(w.folder,m.number);need(int(d['more'])==int(self.due(after)[0]!='none'),'more not exact')
        old={r['name']:r for r in c['runs']};new={r['name']:r for r in after['runs']}
        removed=[r for name,r in old.items() if name not in new];added=[r for name,r in new.items() if name not in old]
        if kind in ('push','deletions','level0'):
            need(int(d['merged-runs'])==len(removed),'merged-runs differs from inputs')
            source=[r for r in removed if r['level']==level];dest=[r for r in removed if r['level']==level+1]
            need(int(d['inputs'])==len(removed) and int(d['outputs'])==len(added),'reported input/output counts')
            need(int(d['input-bytes'])==sum(r['length'] for r in removed),'reported input bytes')
            budget=self.options['upkeep-bytes']
            if kind=='level0':
                zero=[r for r in c['runs'] if r['level']==0]
                n=1;total=zero[0]['length']
                while n<len(zero) and total+zero[n]['length']<=budget:total+=zero[n]['length'];n+=1
                need([r['name'] for r in source]==[r['name'] for r in zero[:n]],'level0 did not take oldest budget prefix')
                need(sum(r['length'] for r in c['runs'] if r['level']==1)<=self.options['table-file-bytes']*self.options['run-fanout'],'level0 starts while level1 over target')
            else:
                need(len(source)==1,'push must take one source file')
                possible=[r for r in c['runs'] if r['level']==level+1 and r['last']>=source[0]['first'] and r['first']<=source[0]['last']]
                n=0;total=0
                while n<len(possible) and (n==0 or total+possible[n]['length']<=budget):total+=possible[n]['length'];n+=1
                need([r['name'] for r in dest]==[r['name'] for r in possible[:n]],'push destination budget prefix differs')
                if kind=='push':
                    def overlap_bytes(x):return sum(r['length'] for r in c['runs'] if r['level']==level+1 and r['last']>=x['first'] and r['first']<=x['last'])
                    candidates=[r for r in c['runs'] if r['level']==level]
                    wanted=min(candidates,key=lambda r:(overlap_bytes(r),r['first']))
                    need(source[0]['name']==wanted['name'],'push did not choose least overlap / key tie break')
                else:
                    wanted=next(r for r in c['runs'] if r['level']==level and 2*r['deletions']>=r['entries'])
                    need(source[0]['name']==wanted['name'],'deletion push not first heavy file')
                if n<len(possible):
                    remainder=[r for r in added if r['level']==level]
                    need(len(remainder)==1,'cut push lost source remainder')
                    want=[e for e in source[0]['run']['entries'] if e[0]>=possible[n]['first']]
                    need(remainder[0]['run']['entries']==want,'cut remainder content differs')
                    d['cut']='1'
            for r in added:
                if r['level']>=1:
                    largest=max(8+len(k)+(len(v) if v is not None else 0) for k,v in r['run']['entries'])
                    # Literal physical block bytes and encoded entry size.
                    blocks=sum(b['length'] for b in r['run']['blocks'])
                    need(blocks<=self.options['table-file-bytes']+largest,'output block bytes exceed target plus one encoded entry')
        if kind in ('records','none'):need(int(d['merged-runs'])==0,'non-table step reports merged runs')
        if kind=='none':need(all(int(d[k])==0 for k in ('inputs','outputs','input-bytes','written-bytes','rewritten-records')),'none step reports work')
        if audit:self.snapshot(w,m)
        if audit and d['more']=='0':self.file_audit(w,m,settled=True)
        return after,d
    def drain(self,w,m,audit=False,observer=None,capture=None):
        for i in range(3000):
            template=None;before_model=copy.deepcopy(m)
            if capture is not None:
                before=f.load(w.folder,m.number);kind,_=self.due(before)
                if kind!='none' and (kind not in capture or 'multiple' not in capture or 'cut' not in capture):
                    template=self.folder('pre-drain-step');shutil.copytree(w.folder,template,dirs_exist_ok=True)
            c,d=self.step(w,m,audit=audit)
            if template:
                labels=[d['step']]
                if d['step']=='push' and int(d['outputs'])>1:labels.append('multiple')
                if d.get('cut')=='1':labels.append('cut')
                kept=False
                for label in labels:
                    if label not in capture:capture[label]=(template,before_model,self.options.copy());kept=True
                if not kept:shutil.rmtree(template)
            if observer:observer(c,d)
            if d['more']=='0':return c
        raise AssertionError('upkeep never settled within finite fixture step range 0..2999')
    def history(self):
        if self.history_result is not None:
            log('shared workload evidence: logs/C1.log and logs/step-counts.json');return self.history_result
        folder=self.folder('history');m=Model();rngs=[random.Random(seed) for seed in SEEDS];counts=collections.Counter();flags=set();templates={}
        def observe(c,d):
            counts[d['step']]+=1
            if d.get('cut')=='1':counts['cut']+=1
            if int(d['outputs'])>1:counts['multiple']+=1
            if len({r['level'] for r in c['runs']})>=3:flags.add('three-levels')
        w=self.tool(folder)
        try:
            # Dense older data, then sparse small replacements: pushes overlap many lower files.
            for turn in range(72 if self.full else 40):
                rng=rngs[turn%len(rngs)]
                old=copy.deepcopy(m)
                if turn<24:
                    for j in range(16):
                        i=turn*16+j;m.stage(w,'put',i.to_bytes(4,'big'),rng.randbytes(100))
                else:
                    for j in range(14):
                        i=rng.randrange(384);key=i.to_bytes(4,'big')
                        if (turn+j)%5==0:m.stage(w,'del',key)
                        else:m.stage(w,'put',key,rng.randbytes(8 if turn%2 else 80))
                if turn%9==0:
                    raw=text_record('history-'+str(turn),text=b'z'*300);m.stage(w,'rec-add',raw)
                    # Same fingerprint, another full key; additional prefix hashes counted per key.
                    other=text_record('history-'+str(turn),text=b'q',maker=b'other 1');m.stage(w,'rec-add',other)
                if turn%9==4 and m.records:m.stage(w,'rec-del',sorted(m.records)[0])
                if turn%12==0:m.stage(w,'piece-add','piece-'+str(turn),rng.randbytes(301))
                if turn%12==7 and m.pieces:m.stage(w,'piece-del',sorted(m.pieces)[0])
                need(w.cmd('dump')==old.dump(),'staged mutations became visible')
                m.commit(w);self.snapshot(w,m)
                for j in range(4 if turn<24 else 8):
                    before=f.load(folder,m.number);kind,lev=self.due(before)
                    # Keep an exact pre-step snapshot for real-disk stop enumeration.
                    before_model=copy.deepcopy(m);template=None
                    if kind!='none' and (kind not in templates or 'multiple' not in templates or 'cut' not in templates):
                        template=self.folder('pre-step');shutil.copytree(folder,template,dirs_exist_ok=True)
                    c,d=self.step(w,m,before);observe(c,d)
                    labels=[kind]
                    if kind=='push' and int(d['outputs'])>1:labels.append('multiple')
                    if d.get('cut')=='1':labels.append('cut')
                    kept=False
                    if template:
                        for label in labels:
                            if label!='none' and label not in templates:
                                templates[label]=(template,before_model,self.options.copy());kept=True
                        if not kept:shutil.rmtree(template)
                    if d['more']=='0':break
                if turn%8==0:
                    # End writer process, then reopen it; same checks after cache loss.
                    w.close();w=self.tool(folder);self.snapshot(w,m)
            self.drain(w,m,audit=True,observer=observe,capture=templates)
        finally:w.close()
        # Additional deletion-heavy passes after stable deep state force tombstones through levels.
        with self.tool(folder) as w:
            for i in range(350):m.stage(w,'del',i.to_bytes(4,'big'))
            m.commit(w);self.snapshot(w,m);self.drain(w,m,audit=True,observer=observe,capture=templates)
        need('three-levels' in flags,'fixture never reached three occupied levels')
        for k in ('level0','push','deletions','records','multiple','cut'):
            need(counts[k]>0,'required step shape never happened: '+k+'; counts='+repr(dict(counts)))
        log('upkeep counts='+repr(dict(counts)))
        (self.logs/'step-counts.json').write_text(json.dumps(dict(counts),indent=2)+'\n')
        self.history_result=(folder,m,counts,templates);return self.history_result
    def c1(self):
        _,_,counts,_=self.history()
        print('counts C1 C2 C3 steps='+json.dumps(dict(counts),sort_keys=True),flush=True)
    def c5(self):
        # The source fixture's read-count assertions, with blocks of several entries: with one entry
        # per block an absent key falls between blocks and reads none, filter or not.
        folder=self.folder('filters');m=Model();opts=self.options.copy();opts.update({'block-bytes':512,'table-file-bytes':1024,'upkeep-bytes':4096,'cache-bytes':16*1024*1024})
        saved=self.options;self.options=opts
        try:
            with self.tool(folder) as w:
                for turn in range(30 if self.full else 12):
                    for j in range(40):
                        i=turn*40+j;m.stage(w,'put',i.to_bytes(4,'big')+b'P',b'v'*100)
                        raw=text_record('filter-'+str(i),text=b'a');m.stage(w,'rec-add',raw)
                    m.commit(w);self.drain(w,m)
                c=f.load(folder,m.number)
                need(len(c['runs'])>=24 and len({r['level'] for r in c['runs']})>=3,'C5 fixture lacks 24 files / three levels')
                self.lookup_counts(w,m,c,'writer')
                with self.tool(folder,'reader') as r:
                    st=r.stats();log('reader opening stats='+repr(st)+'; commit bytes='+str(c['path'].stat().st_size))
                    need(st['read-bytes']<=2*c['path'].stat().st_size,'reader opening read more than two passes over commit list')
                    self.lookup_counts(r,m,c,'apart reader')
            with self.tool(folder) as w:self.lookup_counts(w,m,c,'reopened writer')
        finally:self.options=saved
    def lookup_counts(self,t,m,c,label):
        # Warm every index (not answers); the bound holds all indexes for this scenario.
        t.cmd('range - -');t.cmd('rec-list -')
        queries=1000 if self.full else 128
        absent_records=[parse_record(text_record('absent-filter-'+str(i))).key for i in range(queries)]
        kinds={'table':[f'get {hx((i%1200).to_bytes(4,"big")+b"Q")}' for i in range(queries)],
               'record':['rec-get '+hx(k) for k in absent_records],
               'prefix32':['rec-list '+hx(k[:32]) for k in absent_records],
               'prefix33':['rec-list '+hx(k[:33]) for k in absent_records]}
        for kind,commands in kinds.items():
            zero=0
            for command in commands:
                before=t.stats();got=t.cmd(command);after=t.stats()
                need(got==(['end 0'] if command.startswith('rec-list') else ['none']),'absent query wrong answer')
                zero+=after['read-bytes']==before['read-bytes']
            log(f'{label} {kind} no-block-read={zero}/{queries} (warm indexes)')
            need(zero*100>=95*queries,f'{label} {kind}: only {zero}/{queries} avoid block reads')
        for key in (min(m.table),sorted(m.table)[len(m.table)//2],max(m.table)):
            stored=b'\x00'+key
            lengths=[b['length'] for r in c['runs'] for b in r['run']['blocks'] if any(k==stored for k,v in b['entries'])]
            need(len(lengths)==1,'C5 present key fixture not single-version')
            a=t.stats();t.one('get '+hx(key),'value '+hx(m.table[key]));b=t.stats()
            need(b['read-bytes']-a['read-bytes']==lengths[0],label+' present get did not read exactly one block')
    def corruption(self,source,model,filename,mutated,label,expected='damaged'):
        trial=self.folder('damage-'+label);shutil.copytree(source,trial,dirs_exist_ok=True);(trial/filename).write_bytes(mutated)
        original=inventory(trial)
        try:
            with self.tool(trial,'reader',allow=True) as r:
                if r.open.startswith('error '):need(r.open.startswith('error '+expected+' '),'wrong opening error: '+r.open)
                else:
                    if expected=='form':
                        # Unknown run form may be found lazily by a reader, but never passed as valid.
                        dump=r.cmd('dump');need(dump[-1].startswith('error form '),'unknown table form read without form error')
                        need(dump[:-1]==model.dump()[:len(dump)-1],'wrong prefix handed out before form error')
                        a=r.one('check');need(a.startswith('error form '),'unknown table form not reported: '+a)
                    else:
                        queries=['get '+hx(k) for k in model.table]+['rec-get '+hx(k) for k in model.records]
                        queries += [f'piece-read {name} 0 {len(data)}' for name,data in model.pieces.items()]
                        queries+=['range - -','rec-list -','pieces','dump']
                        for command in queries:
                            if command=='dump':expected_rows=model.dump()
                            elif command.startswith('get '):
                                key=unhex(command.split()[1]);expected_rows=['value '+hx(model.table[key])]
                            elif command.startswith('rec-get '):
                                key=unhex(command.split()[1]);expected_rows=['rec '+hx(model.records[key])]
                            elif command.startswith('piece-read '):
                                name=command.split()[1];expected_rows=['bytes '+hx(model.pieces[name])]
                            elif command=='pieces':expected_rows=[f'piece {name} {len(data)}' for name,data in sorted(model.pieces.items())]+[f'end {len(model.pieces)}']
                            elif command=='range - -':expected_rows=[f'kv {hx(k)} {hx(v)}' for k,v in sorted(model.table.items())]+[f'end {len(model.table)}']
                            else:expected_rows=['key '+hx(k) for k in sorted(model.records)]+[f'end {len(model.records)}']
                            got=r.cmd(command)
                            if got[-1].startswith('error damaged '):
                                need(got[:-1]==expected_rows[:len(got)-1],'wrong prefix handed out before damage: '+command)
                            elif not label.startswith('lying-'):need(got==expected_rows,'corruption handed out wrong answer: '+command)
                        need(r.one('check').startswith('error damaged '),'full check accepted '+label)
            need(inventory(trial)==original,'reader changed damaged/unknown-form folder')
            if expected=='form':
                with self.tool(trial,allow=True) as w:need(w.open.startswith('error form '),'writer accepted unknown form')
                need(inventory(trial)==original,'unknown-form writer changed folder')
        finally:shutil.rmtree(trial)
    def small_store(self,label):
        folder=self.folder(label);m=Model()
        with self.tool(folder) as w:
            for turn in range(3):
                for j in range(8):m.stage(w,'put',bytes([turn,j]),bytes([j])*35)
                m.stage(w,'rec-add',text_record(label+str(turn),text=b'keep'))
                m.commit(w)
            m.stage(w,'piece-add','part',b'piece'*70);m.commit(w);self.drain(w,m)
            self.file_audit(w,m,settled=True)
        return folder,m
    def stop_sweeps(self):
        _,_,_,templates=self.history()
        need(set(templates)>={'level0','push','multiple','cut','deletions','records'},'missing exact pre-step templates: '+repr(sorted(templates)))
        source,old=self.small_store('stop-commit');new=copy.deepcopy(old)
        new.table[b'new-commit']=b'complete';new.number+=1
        tasks=[('commit',source,old,new,['put '+hx(b'new-commit')+' '+hx(b'complete'),'commit'])]
        tasks += [(k,p,m,None,['upkeep']) for k,(p,m,opts) in templates.items()]
        for label,source,old,new,commands in tasks:
            trial=self.folder('count-stop');shutil.copytree(source,trial,dirs_exist_ok=True)
            args=[self.binary,trial,'writer','--small']
            for k,v in self.options.items():args+=['--set',f'{k}={v}']
            p=run(args,input=('\n'.join(commands+['stats'])+'\n').encode(),env=self.env)
            need(p.returncode==0,'uncut stop fixture failed')
            match=re.search(rb'disk-ops=(\d+)',p.stdout);need(match,'no disk operation count')
            bound=int(match[1]);shutil.rmtree(trial)
            if new is None:new=copy.deepcopy(old);new.number+=1
            stopped=0
            for at in range(1,bound+2):
                trial=self.folder('stop-'+label);shutil.copytree(source,trial,dirs_exist_ok=True)
                args=[self.binary,trial,'writer','--small','--stop-after-disk-ops',str(at)]
                for k,v in self.options.items():args+=['--set',f'{k}={v}']
                p=run(args,input=('\n'.join(commands)+'\n').encode(),env=self.env)
                if p.returncode==0:
                    shutil.rmtree(trial);need(stopped>0,'stop hook never fired');log(f'{label}: stopped at every changing disk call 1..{stopped}');print(f'counts C6 {label} stopped-operations={stopped}',flush=True);break
                need(b'error ' not in p.stdout,'stop trial returned protocol error instead of abrupt stop')
                stopped+=1
                with self.tool(trial) as w:
                    got=w.cmd('dump');need(got in (old.dump(),new.dump()),'stop recovery not whole old/new commit')
                    # An acknowledged update must not revert.
                    if re.search(rb'^(committed|upkeep) ',p.stdout,re.M):need(got==new.dump(),'reported commit lost')
                    w.one('check','ok '+got[-1].split()[1])
                first=inventory(trial)
                with self.tool(trial):pass
                need(inventory(trial)==first,'second recovery changes disk')
                # All data files left after recovery must be named by retained commit lists.
                named=set()
                for cp in trial.glob('commit-*'):
                    if re.fullmatch(r'commit-\d{20}',cp.name):
                        cc=f.parse_commit(cp.read_bytes());named.update(r['name'] for r in cc['runs']+cc['records']+cc['pieces'])
                actual={p.name for p in trial.iterdir() if p.name.startswith(('run-','rec-','piece-'))}
                need(actual<=named,'orphan data not removed by next writer')
                shutil.rmtree(trial)
            else:raise AssertionError('stop enumeration exceeded all-operation count')
    def c8(self):
        # Hold successful process(es) open while both answers arrive: no serial writer success counts as a collision.
        for turn in range(64 if self.full else 8):
            folder=self.folder('first-create');rd,wr=os.pipe();readyrd,readywr=os.pipe();children=[]
            try:
                for i in range(2):children.append(self.tool(folder,opts={},allow=True,gate=(rd,readywr)))
                os.close(readywr);readywr=None
                need(os.read(readyrd,1)==b'r' and os.read(readyrd,1)==b'r','creation readiness gate')
                os.close(readyrd);readyrd=None
                os.close(rd);rd=None;os.write(wr,b'xx');os.close(wr);wr=None
                answers=[t.accept(allow=True) for t in children];good=[t for t in children if t.open.startswith('open ')]
                need(len(good)<=1,'both first-creation writers succeeded: '+repr(answers))
                for t in children:
                    if t in good:t.one('check','ok 0');t.close()
                    else:need(t.open.startswith('error locked '),'loser not locked: '+t.open);t.close(kill=True)
                with self.tool(folder,opts={}) as later:later.one('check','ok 0')
                log(f'first-creation round={turn} answers={answers}; later open/check clean')
            finally:
                if rd is not None:os.close(rd)
                if wr is not None:os.close(wr)
                if readyrd is not None:os.close(readyrd)
                if readywr is not None:os.close(readywr)
                for t in children:
                    if t.p in PROCS:t.close(kill=True)

    def initial(self, folder):
        state = Model()
        with self.tool(folder,opts={}) as w:
            state.stage(w, 'put', b'old', b'old-value')
            state.stage(w, 'rec-add', self.valid['full'])
            state.stage(w, 'piece-add', 'old-piece', b'0123456789')
            state.commit(w)
        return state
    def raw(self, folder, commands, flags=()):
        return run([self.binary, folder, 'writer', '--small', *map(str, flags)],
                       input=('\n'.join(commands) + '\n').encode(), env=self.env)
    def recovery_matches(self, folder, models):
        # Writer recovery must remove unreferenced files, without losing named ones.
        with self.tool(folder,opts={}) as w:
            got = w.command('dump')
            need(any(got == m.dump() for m in models), 'recovery produced partial/foreign commit: ' + repr(got))
            w.one('check', 'ok ' + got[-1].split()[1])
        with self.tool(folder, 'reader', opts={}) as r:
            need(r.command('dump') == got, 'recovery/reopen disagree')
            r.one('check', 'ok ' + got[-1].split()[1])
        first = inventory(folder)
        with self.tool(folder,opts={}):
            pass
        need(inventory(folder) == first, 'second recovery still changes folder; cleanup not idempotent')
    def a4(self):
        self.require()
        cases = []
        empty = self.folder('empty-template')
        zero = Model()
        initial_commands = ['put 61 62', 'rec-add ' + hx(self.valid['full']), 'piece-add new 010203', 'commit']
        one = Model()
        one.table[b'a'] = b'b'
        one.records[parse_record(self.valid['full']).key] = self.valid['full']
        one.pieces['new'] = b'\x01\x02\x03'
        one.number = 1
        cases.append(('creation', empty, initial_commands, [zero, one]))
        ordinary = self.folder('ordinary-template')
        old = self.initial(ordinary)
        new = copy.deepcopy(old)
        new.table.pop(b'old')
        new.table[b'new'] = b'complete'
        new.records.pop(parse_record(self.valid['full']).key)
        raw = self.valid['unknown-kind']
        new.records[parse_record(raw).key] = raw
        new.pieces.pop('old-piece')
        new.pieces['new-piece'] = b'new-data'
        new.number += 1
        commands = ['del ' + hx(b'old'), 'put ' + hx(b'new') + ' ' + hx(b'complete'),
                    'rec-del ' + hx(parse_record(self.valid['full']).key), 'rec-add ' + hx(raw),
                    'piece-del old-piece', 'piece-add new-piece ' + hx(b'new-data'), 'commit']
        cases.append(('ordinary', ordinary, commands, [old, new]))
        upkeep = self.folder('upkeep-template')
        source, state = self.small_store('upkeep-seed')
        shutil.copytree(source, upkeep, dirs_exist_ok=True)
        with self.tool(upkeep, opts={}) as w:
            state.stage(w, 'rec-del', next(iter(state.records)))
            state.commit(w)
        updated = copy.deepcopy(state)
        updated.number += 1
        cases.append(('upkeep', upkeep, ['upkeep'], [state, updated]))
        for label, source, commands, models in cases:
            trial = self.folder('count-' + label)
            shutil.copytree(source, trial, dirs_exist_ok=True)
            p = self.raw(trial, commands + ['stats'])
            need(p.returncode == 0, 'uncut workload failed')
            match = re.search(rb'disk-ops=(\d+)', p.stdout)
            need(match is not None, 'stats missing disk-ops')
            bound = int(match[1])
            need(bound > 0, 'no disk operations counted')
            stopped = 0
            # disk-ops counts all operations, so bounds the changing operations counted by stop.
            for operation in range(1, bound + 2):
                trial = self.folder('stop-' + label)
                shutil.copytree(source, trial, dirs_exist_ok=True)
                p = self.raw(trial, commands, ['--stop-after-disk-ops', operation])
                if p.returncode == 0:
                    log(f'{label}: all {stopped} changing operations stopped; first normal N={operation}')
                    print(f'counts A4 {label} stopped-operations={stopped} kill-seeds={2 if self.full else 1} kills-per-seed={5 if self.full else 2}',flush=True)
                    need(stopped > 0, 'stop hook never terminated the program')
                    shutil.rmtree(trial)
                    break
                need(b'error damaged' not in p.stdout, 'stop workload reported damage')
                stopped += 1
                self.recovery_matches(trial, models)
                shutil.rmtree(trial)
            else:
                raise AssertionError('stop enumeration exceeded all-operation count')
            # Seeded SIGKILLs at protocol boundaries and while an unacknowledged commit is queued.
            for seed in ((1701,91021) if self.full else (1701,)):
                rng = random.Random(seed)
                for case in range(5 if self.full else 2):
                    trial = self.folder('kill-' + label)
                    shutil.copytree(source, trial, dirs_exist_ok=True)
                    w = self.tool(trial,opts={})
                    boundary = rng.randrange(len(commands) + 1)
                    for command in commands[:boundary]:
                        w.command(command)
                    if boundary < len(commands):
                        log('> queued before SIGKILL: ' + commands[boundary])
                        w.p.stdin.write((commands[boundary] + '\n').encode())
                        w.p.stdin.flush()
                    w.kill()
                    self.recovery_matches(trial, models)
                    shutil.rmtree(trial)
    def a7(self):
        self.require()
        folder = self.folder('pin')
        initial = self.initial(folder)
        initial_names = {n for n, v in inventory(folder).items() if v[0] == 'file' and v[1]}
        pinned = self.tool(folder, 'reader', opts={})
        no_pin = self.tool(folder, 'reader', ['--no-pin'], opts={})
        current = copy.deepcopy(initial)
        try:
            for turn in range(100 if self.full else 12):
                with self.tool(folder,opts={}) as w:
                    current.stage(w, 'put', b'old', str(turn).encode())
                    if turn % 2:
                        current.stage(w, 'del', b'changing')
                        current.stage(w, 'rec-del', parse_record(self.valid['full']).key)
                    else:
                        current.stage(w, 'put', b'changing', b'here')
                        current.stage(w, 'rec-add', self.valid['full'])
                    current.commit(w)
                    current.upkeep(w)
                    initial.assert_all(pinned)
                    with self.tool(folder, 'reader', opts={}) as fresh:
                        current.assert_all(fresh)
            initial.assert_all(no_pin)  # protected incidentally by the pinned reader
            pinned.close()
            old_names = initial_names
            removed_old = False
            for _ in range(100 if self.full else 12):
                with self.tool(folder,opts={}) as w:
                    current.stage(w, 'put', b'after-unpin', b'new')
                    current.commit(w)
                    current.upkeep(w)
                if old_names - set(inventory(folder)):
                    removed_old = True
                    break
            need(removed_old, 'unverified: no retired file deletion observed in 100 upkeep rounds')
            answer = no_pin.command('dump')
            need(answer[0].startswith('error gone '), 'unpinned retired reader did not report commit gone')
            no_pin.close()
            with self.tool(folder, 'reader', opts={}) as r:
                current.assert_all(r)
            # Open readers with a publication in flight. No time-based pass condition.
            with self.tool(folder,opts={}) as w:
                for turn in range(16 if self.full else 4):
                    before = copy.deepcopy(current)
                    current.stage(w, 'put', b'race', str(turn).encode())
                    log('> commit (in flight)')
                    w.p.stdin.write(b'commit\n')
                    w.p.stdin.flush()
                    with self.tool(folder, 'reader', opts={}) as r:
                        current.number += 1
                        got = r.command('dump')
                        need(got in (before.dump(), current.dump()), 'reader opened mixed publication')
                    need(w.line() == f'committed {current.number}', 'publication acknowledgement')
        finally:
            pinned.kill()
            no_pin.kill()

    def c12(self):
        folder = str(self.folder('syscall'))
        self.populate_audit(Path(folder))
        tr = str(self.logs/'strace.txt')
        cmds = ['put 0a0b 0c0d', 'rec-add ' + text_record('st').hex(), 'piece-add zz 0102', 'commit'] + ['upkeep'] * 8 + ['check', 'dump']
        for mode in ('writer', 'reader'):
            if os.path.exists(tr):
                os.remove(tr)
            p = subprocess.run(['strace', '-f', '-qq', '-o', tr, '-e', 'trace=open,openat,openat2,creat',
                                str(self.binary), folder, mode, '--small'], input=('\n'.join(cmds if mode == 'writer' else ['check', 'dump']) + '\n').encode(),
                               capture_output=True, timeout=300)
            lines = open(tr).read().splitlines()
            inside = []
            for l in lines:
                m = re.search(r'open(?:at2?)?\((?:AT_FDCWD|\d+(?:<[^>]*>)?), "([^"]*)", ([A-Z_|]+)', l) or re.search(r'open\("([^"]*)", ([A-Z_|]+)', l)
                if not m:
                    continue
                path, flags = m.group(1), m.group(2)
                rel = not path.startswith('/')
                if path.startswith(folder + '/') or (rel and 'AT_FDCWD' not in l and path not in ('.',)):
                    inside.append((path, flags, l))
            bad = [l for path, flags, l in inside if 'O_NOFOLLOW' not in flags and not ('O_CREAT' in flags and 'O_EXCL' in flags)]
            shutil.copyfile(tr, str(self.logs/('strace-%s.txt' % mode)))
            need(p.returncode==0, 'strace failed: '+p.stderr.decode(errors='replace'))
            need(inside and not bad, f'{mode} opens-inside={len(inside)} without-nofollow={len(bad)} first={bad[:1]}')
            log(f'{mode} audited-opens={len(inside)}')
    def populate_audit(self, folder):
        with self.tool(folder) as w:
            for turn in range(8):
                for i in range(40): w.one(f'put {hx(f"k{i:03d}-{turn}".encode())} {hx(b"v"*60)}','ok')
                w.one('rec-add '+hx(text_record('audit-'+str(turn),text=b'x'*900)),'ok')
                w.one(f'piece-add piece{turn} 010203','ok')
                w.one('commit');
                for _ in range(6): w.one('upkeep')
    def damage(self):
        # One sweep for A6 and C6: every current data role, table blocks/index/filter and
        # checksum-correct lying metadata. No second invocation of A6's overlapping suite.
        folder,m=self.small_store('damage-source');c=f.load(folder,m.number)
        runs={r['name']:r for r in c['runs']}
        mutations=0;roles=collections.Counter()
        names=[r['name'] for r in c['runs']+c['records']+c['pieces']]+[c['path'].name]
        for name in names:
            data=(folder/name).read_bytes()
            points={0,len(data)//2,len(data)-1}
            if name in runs:
                info=runs[name]['run'];block=info['blocks'][0]
                points.update((block['offset']+(block['length']-32)//2, info['index_offset']+4,info['filter_offset']+8))
            for pos in sorted(points):
                d=bytearray(data);d[pos]^=1
                self.corruption(folder,m,name,d,'flip-'+name+f'-{pos}')
                self.corruption(folder,m,name,data[:pos],'cut-'+name+f'-{pos}')
                mutations+=2;roles[name.split('-')[0]]+=2
        raw=c['path'].read_bytes()
        for name in ('entries','deletions','first-key','last-key'):
            d=bytearray(raw);fd=next(x for x in c['fields'] if x['name']=='table[0].'+name)
            at=fd['offset']+(4 if name.endswith('key') else 0);d[at]^=1;d[-32:]=sha(d[:-32])
            self.corruption(folder,m,c['path'].name,d,'lying-'+name)
            mutations+=1
        r=c['runs'][0];info=r['run'];d=bytearray((folder/r['name']).read_bytes())
        d[info['filter_offset']+8]^=1;d[-32:]=sha(d[info['index_offset']:-32])
        self.corruption(folder,m,r['name'],d,'lying-filter');mutations+=1
        need(set(roles)>={'run','rec','piece','commit'},'damage sweep missed a role')
        print(f'counts A6 mutations={mutations} roles={dict(roles)}',flush=True)
    def readers_through_steps(self):
        folder,m=self.small_store('step-pinned')
        with self.tool(folder,'reader') as pinned:
            old=copy.deepcopy(m)
            with self.tool(folder) as w:
                for i in range(100 if self.full else 12):
                    m.stage(w,'put',b'new'+i.to_bytes(2,'big'),b'x'*30);m.commit(w)
                    self.step(w,m,audit=False)
                    need(pinned.cmd('dump')==old.dump(),'pinned reader changed commit through step')
                    pinned.one('check',f'ok {old.number}')
        self.stop_sweeps()
    def replacing_readers(self):
        # P4 through the current public interface: two independent reader processes open
        # and close during replacing commits. A gate ensures actual reader/writer overlap.
        folder=self.folder('replacing');rounds=200 if self.full else 16
        failures=[];reads=[0,0];barrier=threading.Barrier(3,timeout=90)
        with self.tool(folder) as w:
            w.one('put 6b 00','ok');w.one('commit','committed 1')
            def reader(who):
                try:
                    for _ in range(rounds):
                        barrier.wait()
                        with self.tool(folder,'reader') as r:
                            rows=r.cmd('range - -')
                            need(len(rows)==2 and rows[0].startswith('kv 6b '),'replacing reader got wrong state')
                            r.one('check','ok '+str(r.number));reads[who]+=1
                        barrier.wait()
                except BaseException as exc:
                    failures.append(str(exc));barrier.abort()
            threads=[threading.Thread(target=reader,args=(i,)) for i in range(2)]
            for t in threads:t.start()
            try:
                for i in range(rounds):
                    w.one('put 6b '+hx(i.to_bytes(4,'big')),'ok')
                    barrier.wait();w.one('commit');w.one('upkeep');barrier.wait()
            finally:
                if failures:barrier.abort()
                for t in threads:t.join(timeout=95)
            need(not any(t.is_alive() for t in threads),'reader worker stalled')
            need(not failures,'replacing reader: '+repr(failures))
        need(reads==[rounds,rounds],'reader rounds incomplete')
        print(f'counts P4 replacing-commits={rounds} reader-opens={sum(reads)}',flush=True)
    def index_bound(self):
        folder=self.folder('index-bound');commands=[]
        rounds=8 if self.full else 4
        for c in range(rounds):
            for n in range(22000):
                k=("key-%08d-%02d-pad-pad-pad"%(n,c)).encode()
                v=(("value-%d-%d-"%(c,n))*4).encode()
                commands.append(f'put {hx(k)} {hx(v)}')
            commands+=['commit']+['upkeep']*4
        commands+=['check']
        p=run([self.binary,folder,'writer','--small','--set','table-file-bytes=16777216'],input=('\n'.join(commands)+'\n').encode(),env=self.env)
        lines=p.stdout.decode().splitlines();bad=next((x for x in lines if x.startswith('error ')),None)
        need(p.returncode==0 and bad is None,'accepted bound failed: '+str(bad or p.returncode))
        need(sum(x.startswith('committed ') for x in lines)==rounds and lines[-1].startswith('ok '),'index-bound commits/check incomplete')
        longest=max(struct.unpack_from('<Q',p.read_bytes(),20)[0] for p in folder.glob('run-*'))
        need(longest<=1048576,f'index-section={longest} exceeds accepted bound')
        print(f'counts index_bound commits={rounds} rows-per-commit=22000 longest-index={longest}',flush=True)
    def figures(self):
        for n in ([10000,100000,1000000] if self.full else [10000,100000]):
            folder=self.folder('figures');rss=self.logs/f'figures-{n}.rss'
            p=run(['/usr/bin/time','-f','peak-rss-kib=%M','-o',rss,self.binary,folder,'figures',n],env=self.env)
            need(p.returncode==0 and b'error ' not in p.stdout,'figures command failed')
            # The figures are reported, never judged; each kind must be there.
            for pattern in (rb'^level \d+ files=\d+ bytes=\d+$',rb'^largest-step read-bytes=\d+ written-bytes=\d+$',rb'^open-reader .*read-bytes=\d+',rb'^get .*read-bytes=\d+',rb'^range .*read-bytes=\d+'):
                need(re.search(pattern,p.stdout,re.M),f'{n} entries: figures lack {pattern.decode()}')
            print(f'measure C10 entries={n} {rss.read_text().strip()}\n'+p.stdout.decode(),flush=True)
    def hostile(self):
        import hostile
        hostile.check(self)


def main():
    started=time.monotonic();s=None
    try:
        need(len(sys.argv) in (2,3) and (len(sys.argv)==2 or sys.argv[2]=='--full'), 'usage: run.sh EMPTY-TEMP [--full]')
        root=Path(__file__).resolve().parents[3];work=Path(sys.argv[1]).resolve()
        need(work!=root and root not in work.parents,'temporary folder must be outside repository')
        work.mkdir(parents=True,exist_ok=True);need(not any(work.iterdir()),'temporary folder must be empty')
        s=Suite(root,work,len(sys.argv)==3)
        env=s.env.copy();env.pop('JSR_PLANT',None);s.env=env.copy()
        env['CARGO_TARGET_DIR']=str(work/'build')
        with open(work/'build.log','w') as log:
            p=subprocess.run(['cargo','build','--offline','--release','-p','jsr-store','--example','storetool'],cwd=root,env=env,stdout=log,stderr=subprocess.STDOUT,timeout=300)
        need(p.returncode==0,'offline build failed: '+str(work/'build.log'))
        print('counts seeds='+repr(SEEDS)+' history-rounds='+str(72 if s.full else 40)+' pin-commits='+str(100 if s.full else 12)+' creation-runs='+str(64 if s.full else 8),flush=True)
        checks=[('A4',s.a4),('A6',s.damage),('A7',lambda:(s.a7(),s.replacing_readers())),
                ('C1',s.c1),('C2',s.c1),('C3',s.c1),('C5',s.c5),('C6',s.readers_through_steps),
                ('C8',s.c8),('G2',s.hostile),('index_bound',s.index_bound),('C12',s.c12),('C10',s.figures)]
        for name,fn in checks:s.case(name,fn)
        return int(not all(s.results.values()))
    except Exception as e:
        print('FAIL store '+str(e).splitlines()[0],flush=True)
        return 1
    finally:
        for p in list(PROCS):
            if p.poll() is None:p.kill()
            p.wait(timeout=90)
        print(f'total seconds={time.monotonic()-started:.3f}',flush=True)
if __name__=='__main__':sys.exit(main())
