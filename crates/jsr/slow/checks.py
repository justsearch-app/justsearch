"""Real-process checks, with fixed sample/full counts."""
import collections, hashlib, json, os, random, re, resource, shutil, signal, subprocess, sys, time, traceback
from pathlib import Path
from support import STAMP, QUERIES, small_folder, write
class Unverified(Exception): pass
class CheckFailure(Exception): pass
def require(v,msg):
 if not v: raise CheckFailure(msg)
def same(a,b,msg): require(a==b,msg+f': {str(a)[:180]} != {str(b)[:180]}')
class Suite:
 def __init__(self,repo,tmp,full=False):
  self.repo=Path(repo).resolve();self.tmp=Path(tmp).resolve();self.full=full
  self.logs=self.tmp/'logs';self.logs.mkdir()
  self.jsr=self.tmp/'build/release/jsr';self.store=self.tmp/'build/release/examples/storetool'
  self.plant=os.environ.get('JSR_PLANT');self.caseid=None;self.log=None
 def call(self,args,input=None,expect=0,env=None):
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
    stdout,stderr=p.communicate(input,timeout=600)
    r=subprocess.CompletedProcess(cmd,p.returncode,stdout,stderr)
   finally:
    try:os.killpg(p.pid,signal.SIGKILL)
    except ProcessLookupError:pass
    p.wait()
  except subprocess.TimeoutExpired as x: raise Unverified('watchdog stopped command (no timing verdict): '+repr(cmd)) from x
  except FileNotFoundError as x: raise CheckFailure('missing contracted executable: '+str(x.filename)) from x
  if self.log:self.log.write(f'exit {r.returncode}\n{r.stdout}\n{r.stderr}\n'); self.log.flush()
  if expect is not None:require(r.returncode==expect,f'{cmd[1:3]} exit {r.returncode}, expected {expect}: {(r.stderr or r.stdout)[:250]}')
  return r
 def js(self,*a,**kw):return self.call([self.jsr,*a],**kw)
 def run(self,folders,ix,opts=(),small=False):
  r=self.js('index',*folders,ix,*opts,*(['--small'] if small else []))
  return json.loads(r.stdout.splitlines()[-1][7:])
 def listing(self,ix):return [json.loads(l) for l in self.js('list',ix).stdout.splitlines()]
 def places(self,ix):return [r for r in self.listing(ix) if r['type']=='place']
 def query(self,ix,qs):
  r=self.js('search',ix,'-','-n','10',input='\n'.join(qs)+'\n')
  rows=[json.loads(l) for l in r.stdout.splitlines()];same(len(rows),len(qs),'query count');return rows
 def hits(self,ix,q):return [h['path'] for h in self.query(ix,[q])[0]['hits']]
 def clean(self,name):
  p=self.tmp/name;shutil.rmtree(p,ignore_errors=True);p.mkdir();return p
 def compare(self,a,b):
  same(self.listing(a),self.listing(b),'listings differ')
  same(self.js('dump',a).stdout,self.js('dump',b).stdout,'stored words differ')
  def rows(ix):return [[(h['path'],h['score']) for h in r['hits']] for r in self.query(ix,QUERIES)]
  same(rows(a),rows(b),'answers differ')
 def B4(self):
  b=self.clean('B4');f=b/'folder';ix=b/'ix';small_folder(f)
  for i in range(40):write(f/f'{i:02d}-alpha.txt','alpha beta beta '+str(i))
  q=b/'queries';q.write_text('\n'.join(x for x in QUERIES if x)+'\n')
  self.run([f],ix,opts=['--commit-every','1'])
  piece_counts=[]
  for phase in ('before','after'):
   if self.store.exists():
    out=self.call([self.store,ix,'reader'],input='pieces\n').stdout
    piece_counts.append(sum(l.startswith('piece ') for l in out.splitlines()))
   self.call([sys.executable,'-I','-B',self.repo/'tools/oracle.py',self.jsr,ix,q,b/(phase+'.json')])
   require(all(x['path'].endswith(('.txt','.md','.pdf','.docx')) for x in self.js_dump(ix)),'unread kinds in ranking dump')
   if phase=='before':
    old=self.query(ix,['alpha','"alpha beta"']);write(f/'unknown.zzz','alpha alpha')
    self.run([f],ix,small=True)
    new=self.query(ix,['alpha','"alpha beta"'])
    same([[(h['path'],h['score']) for h in r['hits']] for r in old],[[(h['path'],h['score']) for h in r['hits']] for r in new],'unsupported kind changed scores')
  print('B4 observed piece counts before/after small upkeep:',piece_counts,file=self.log)
  if len(piece_counts)!=2 or not piece_counts[1]<piece_counts[0]:raise Unverified('oracle passed but no merge confirmed by fewer pieces; need deterministic upkeep control')
 def js_dump(self,ix):return [json.loads(l) for l in self.js('dump',ix).stdout.splitlines()]
 def prefixed(self,text,prefix):
  ls=[l for l in text.splitlines() if l.startswith(prefix)];require(len(ls)==1,'missing '+prefix+' JSON');return json.loads(ls[0][len(prefix):])
 def P5(self):
  # Generated texts of many lengths and wordings: the two drivers copy, change and damage them.
  b=self.clean('P5');small_folder(b/'source');rng=random.Random(5);words=[f'word{i}' for i in range(300)]
  for i in range(90):write(b/'source'/f'{i:02d}-text.{"md" if i%3 else "txt"}','\n'.join(' '.join(rng.choices(words,k=rng.randint(1,12))) for _ in range(rng.randint(1,60)))+'\n')
  last_d,last_e=(30,100) if self.full else (3,10)
  print(f'P5 seeds D=1..{last_d}, E=1..{last_e}',file=self.log)
  self.call([sys.executable,'-I','-B',self.repo/'tools/changes.py',self.jsr,b/'source',b/'changes','1',str(last_d)])
  self.call([sys.executable,'-I','-B',self.repo/'tools/killtest.py',self.jsr,b/'source',b/'kills','1',str(last_e)])
 def coverage(self,ix,report=None):
  rows=self.listing(ix);ps=[p for p in rows if p['type']=='place'];fs=[p for p in rows if p['type']=='folder']
  counts=dict(collections.Counter(p['outcome'] for p in ps if p['outcome']!='full'))
  counts.update(folders_not_seen=sum(not f['seen'] for f in fs),folders_incomplete=sum(f['seen'] and f['walk']=='incomplete' for f in fs),exact=True)
  for r in self.query(ix,['alpha','nohitnonexistent','']):
   same(r['searched'],['words'],'search kinds');same({k:v for k,v in r['not_covered'].items() if v},{k:v for k,v in counts.items() if v},'coverage counts')
   for h in r['hits']: same(h['commit'],r['commit'],'hit from another commit')
  if report:
   same(report['places'],len(ps),'report places');same({k:v for k,v in report['outcomes'].items() if v},dict(collections.Counter(p['outcome'] for p in ps)),'report outcomes')

 def mixed(self,d):
     rng=random.Random(91473);fs=[d/'one',d/'two']; ix=d/'ix'
     for root in fs:write(root/'sentinel.zzz','never indexed')
     for n in range(45):write(fs[n%2]/f'd{n%3}/file{n}.txt','alpha beta '+str(n)+' '+('gamma '*rng.randint(1,5)))
     run(fs,ix,'--helpers','1','--commit-every','1')
     for n in range(45):
         p=fs[n%2]/f'd{n%3}/file{n}.txt';op=n%9
         if op==0:write(p,'delta revised '+str(n))
         elif op==1:os.utime(p,ns=(1600000001000000000,1600000001000000000))
         elif op==2:p.unlink()
         elif op==3:p.rename(p.with_name(f'renamed{n}.txt'))
         elif op==4:p.rename(fs[(n+1)%2]/f'moved{n}.txt')
         elif op==5:shutil.copy2(p,fs[(n+1)%2]/f'copy{n}.txt')
         elif op==6:write(p,'')
         elif op==7:write(p,'\0broken binary')
         else:write(fs[n%2]/f'added{n}.md','alpha epsilon '+str(n))
     r=run(fs,ix,'--helpers','7','--commit-every','11');run(fs,d/'fresh','--helpers','2','--commit-every','3')
     assert rows(ix)==rows(d/'fresh');assert call('dump',ix).stdout==call('dump',d/'fresh').stdout
     # An independent filesystem inventory/hash check prevents two equally-wrong indexes passing.
     expected={(str(root),str(p.relative_to(root))):p for root in fs for p in root.rglob('*') if p.is_file()}
     actual={(p['folder'],p['path']):p for p in places(ix)};assert set(actual)==set(expected)
     for key,p in expected.items():
         row=actual[key];assert row['size']==p.stat().st_size and row['mtime']==p.stat().st_mtime_ns
         if p.suffix in ['.txt','.md']:assert row['fingerprint']==hashlib.sha256(p.read_bytes()).hexdigest()
     dump={x['path']:x for x in map(json.loads,call('dump',ix).stdout.splitlines())}
     readable={path:p for (_,path),p in expected.items() if p.suffix in ['.txt','.md']};assert set(dump)==set(readable)
     for path,p in readable.items():
         text=p.read_text();body=[] if '\0' in text else re.findall(r'\w+',text.lower())
         assert dump[path]['body']==body,(path,dump[path]['body'],body)
         assert dump[path]['name']==re.findall(r'\w+',p.stem.lower())
         expected_status='failed binary content' if '\0' in text else 'full' if text.strip() else 'no-text'
         assert dump[path]['status']==expected_status
     for q in ['alpha','delta','gamma','epsilon','"alpha beta"','file20','broken','']:
         def compact(ix):return [(h['folder'],h['path'],h['score'],h['fingerprint'],h['record']) for h in query(ix,q)['hits']]
         assert compact(ix)==compact(d/'fresh')
     coverage(ix,r);call('check',ix)

 def pin_forget(self,d):
  f=d/'folder';g=d/'other';ix=d/'ix';phrase='unique_forget_payload_d56ad629'
  write(f/'one.txt',phrase);write(g/'two.txt',phrase);write(f/'stay.txt','alpha stays');self.run([f,g],ix)
  pin=subprocess.Popen([str(self.jsr),'search',str(ix),'-'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
  try:
   pin.stdin.write(phrase+'\n');pin.stdin.flush();first=json.loads(pin.stdout.readline());same(len(first['hits']),2,'shared content setup')
   (f/'one.txt').unlink();self.js('drop',g,ix);r=self.run([f],ix);require(r['held']['records']>=1,'drop/run discarded retained content')
   rr=self.js('forget',ix,expect=4);require(self.prefixed(rr.stdout,'forgot ')['still_held_bytes']>0,'pin did not retain bytes')
   pin.stdin.write(phrase+'\n');pin.stdin.flush();second=json.loads(pin.stdout.readline());same(second['commit'],first['commit'],'search pin changed commit');same(second['hits'],first['hits'],'pinned answers changed')
  finally:
   pin.stdin.close();pin.wait(timeout=30);pin.stdout.close();pin.stderr.close()
  rr=self.js('forget',ix);same(self.prefixed(rr.stdout,'forgot ')['still_held_bytes'],0,'released bytes still pinned')
  require(not any(phrase.encode() in p.read_bytes() for p in ix.rglob('*') if p.is_file()),'forgot phrase remains in index bytes')
  same(self.hits(ix,'stays'),['stay.txt'],'forget removed referenced content');self.js('check',ix)
  write(f/'shared-a.txt','sharedword');write(f/'shared-b.txt','sharedword');self.run([f],ix)
  (f/'shared-a.txt').unlink();self.run([f],ix);self.js('forget',ix)
  same(self.hits(ix,'sharedword'),['shared-b.txt'],'forget removed a shared live record');self.js('check',ix)

 def memory(self,d):
     p=write(d/'large.txt','alpha '*400000)
     with p.open('rb') as f:
         proc=subprocess.run([str(J),'helper','text','memory-bytes=1048576','ms=10000'],stdin=f,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=30)
     assert proc.returncode!=0 or b'over memory-bytes' in proc.stdout,'real helper read 2.4 MB under 1 MB allocator limit'
     root=d/'source';root.mkdir();shutil.copyfile(p,root/'large.txt');write(root/'good.txt','alpha')
     r=run([root],d/'ix','--bound','memory-bytes=1048576');assert next(x for x in places(d/'ix') if x['path']=='good.txt')['outcome']=='full';coverage(d/'ix',r)

 def B3_seeded(self):
  b=self.clean('B3-seeded');rng=random.Random(73);rounds=20 if self.full else 3
  for phase in ('first','rerun','forget'):
   killed=0
   for n in range(rounds):
    d=b/f'{phase}-{n}';f=d/'folder';ix=d/'ix'
    for i in range(40):write(f/f'{i}.txt',f'alpha original{i}')
    if phase!='first':
     self.run([f],ix)
     for i in range(40):write(f/f'{i}.txt',f'beta replacement{i}',STAMP+100+i)
    if phase=='forget':self.run([f],ix)
    command=[self.jsr,'forget',ix] if phase=='forget' else [self.jsr,'index',f,ix,'--commit-every','1','--helpers','2']
    log=d/'killed.log'
    with log.open('w') as out:
     p=subprocess.Popen(list(map(str,command)),stdout=out,stderr=subprocess.STDOUT,start_new_session=True)
     try:
      time.sleep(rng.uniform(0.002,0.025))
      if p.poll() is None:p.kill();killed+=1
      p.wait(timeout=60)
     finally:
      try:os.killpg(p.pid,signal.SIGKILL)
      except ProcessLookupError:pass
      p.wait()
    # The first committed snapshot may not exist yet after a very early first-run kill.
    reported=[int(l.split()[1]) for l in log.read_text().splitlines() if l.startswith('committed ')]
    c=self.js('check',ix,expect=None)
    if reported:
     same(c.returncode,0,'reported snapshot not recoverable');require(int(c.stdout.split()[2])>=max(reported),'reported generation lost')
    if c.returncode==0:self.query(ix,['alpha','beta','missing'])
    self.run([f],ix);self.run([f],d/'fresh');self.compare(ix,d/'fresh');self.js('check',ix)
   require(killed>0,'no '+phase+' process killed; check is vacuous')
   print(f'B3 seed=73 phase={phase} rounds={rounds} killed={killed}',file=self.log)
 def B3_all(self):
  self.B3_seeded()
 def real_observations(self):
  b=self.clean('B7-observations')
  # Real helper observations are printed, never a verdict based on elapsed time.
  d=b/'real-memory';write(d/'folder/large.txt','alpha '*1_000_000)
  rr=self.js('index',d/'folder',d/'ix','--bound','memory-bytes=1048576',expect=None)
  print('OBSERVATION real low-memory helper:',rr.returncode,rr.stdout[-1000:],file=self.log)

 def B2_all(self):
  self.mixed(self.clean('seed-91473'))
 def B9(self): self.pin_forget(self.clean('B9'))
 def B7_all(self):
  self.real_observations();self.memory(self.clean('real-memory-limit'))

def call(*args,input=None,code=0):return active.js(*args,input=input,expect=code)
def rows(ix):return active.listing(ix)
def places(ix):return active.places(ix)
def query(ix,q='alpha'):return active.query(ix,[q])[0]
def run(fs,ix,*opts):return active.run(fs,ix,opts=opts)
def coverage(ix,report=None):return active.coverage(ix,report)

def main():
 global active, J
 active=Suite(sys.argv[1],sys.argv[2], '--full' in sys.argv[3:]);ok=True
 J=active.jsr
 cases={'B2':active.B2_all,'B3':active.B3_all,'B4':active.B4,'B7':active.B7_all,'B9':active.B9,'P5':active.P5}
 for id,check in cases.items():
  active.caseid=id
  with (active.logs/(id+'.log')).open('w',buffering=1) as log:
   active.log=log
   try:check();print('PASS '+id,flush=True)
   except Exception as e:
    ok=False;traceback.print_exc(file=log);print('FAIL '+id+' '+(str(e) or str(traceback.extract_tb(e.__traceback__)[-1])).replace('\n',' ')[:500],flush=True)
 active.log=None
 print('counts B2 seed=91473 mixed-files=45; B3 seed=73 seeded-rounds-per-phase='+str(20 if active.full else 3)+' phases=3; B7 real-memory-fixtures=2; B9 pins=1; P5 changes='+str(30 if active.full else 3)+' kills='+str(100 if active.full else 10),flush=True)
 return 0 if ok else 1
if __name__=='__main__':sys.exit(main())
