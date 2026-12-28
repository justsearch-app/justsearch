"""Small CLI regressions migrated from the first-step external checks.
Only generated inputs; fixed timestamps; no clock or network decides a verdict.
"""
import collections, hashlib, io, json, os, pathlib, random, shutil, subprocess, sys, tarfile, zipfile, zlib
from pathlib import Path
STAMP=1_600_000_000_000_000_000

def sha(b): return hashlib.sha256(b).hexdigest()
def write(p,data,stamp=STAMP):
 p=Path(p);p.parent.mkdir(parents=True,exist_ok=True)
 p.write_bytes(data.encode() if isinstance(data,str) else data);os.utime(p,ns=(stamp,stamp));return p

def require(v,msg):
 if not v: raise AssertionError(msg)
def same(a,b,msg): require(a==b,msg+f': {str(a)[:200]} != {str(b)[:200]}')

class Suite:
 def __init__(self,jsr,tmp):
  self.jsr=Path(jsr);self.tmp=Path(tmp)
 def call(self,args,input=None,expect=0,env=None):
  # Without a PATH: no Tesseract reads by default here (default_reading.rs covers that).
  if env is None: env={k:v for k,v in os.environ.items() if k!='PATH'}
  r=subprocess.run(list(map(str,args)),input=input,text=True,errors='replace',capture_output=True,env=env)
  if expect is not None: same(r.returncode,expect,f'{args}: {r.stderr or r.stdout}')
  return r
 def run(self,folders,ix,opts=()):
  r=self.js('index',*folders,ix,*opts);return json.loads(r.stdout.splitlines()[-1][7:])
 def js(self,*a,**kw):return self.call([self.jsr,*a],**kw)
 def listing(self,ix):return [json.loads(l) for l in self.js('list',ix).stdout.splitlines()]
 def places(self,ix):return [r for r in self.listing(ix) if r['type']=='place']
 def query(self,ix,qs):
  r=self.js('search',ix,'-','-n','10',input='\n'.join(qs)+'\n')
  rows=[json.loads(l) for l in r.stdout.splitlines()];same(len(rows),len(qs),'query count');return rows
 def hits(self,ix,q):return [h['path'] for h in self.query(ix,[q])[0]['hits']]
 def clean(self,name):
  p=self.tmp/name;shutil.rmtree(p,ignore_errors=True);p.mkdir();return p
 def B1(self):
  b=self.clean('B1'); f=b/'folder';ix=f/'index';write(f/'alpha.txt','alpha beta');write(f/'empty.txt','');write(f/'unknown.zzz','alpha');write(f/'bad.pdf',b'not a PDF');write(f/'over.txt','x'*20000);write(f/'cut.txt','alpha '*12)
  self.empty_docx(f/'blank.docx');write(f/'locked.txt','locked content');(f/'locked.txt').chmod(0)
  raw=os.fsencode(f)+b'/invalid-\xff.txt';fd=os.open(raw,os.O_CREAT|os.O_WRONLY,0o600);os.write(fd,b'alpha invalid');os.close(fd);os.utime(raw,ns=(STAMP,STAMP))
  os.symlink('alpha.txt',f/'link.txt');os.symlink('../folder',f/'loop')
  # A file named like the marker hides nothing; the index inside the folder is left out.
  write(f/'marked'/'justsearch-index',b'justsearch index folder\n');write(f/'marked'/'secret.txt','found')
  r=self.run([f],ix,opts=['--bound','file-bytes=10000','--bound','chars=30']);ps=self.places(ix);same(len(ps),11,'each regular place listed once')
  paths=[p.get('path_hex',os.fsencode(p['path']).hex()) for p in ps];same(paths,sorted(set(paths)),'listing order/uniqueness by path bytes');require(raw.rsplit(b'/',1)[1].hex() in paths,'non-UTF8 path missing exact bytes')
  for p in ps:
   require(isinstance(p['outcome'],str) and p['outcome'],'one outcome missing')
   if p['path']=='unknown.zzz':same(p['outcome'],'unread-kind','unsupported outcome');require(not p['fingerprint'],'unsupported file fingerprinted')
   elif p['path']=='bad.pdf':require(p['outcome'].startswith('failed '),'damaged PDF not failed')
   elif p.get('path_hex'):same(p['fingerprint'],sha(b'alpha invalid'),'non-UTF8 file not read')
   elif p['path']=='alpha.txt':same(p['outcome'],'full','plain text not full')
   elif p['path']=='over.txt':same(p['outcome'],'over file-bytes','file bound not named')
   elif p['path']=='cut.txt':same(p['outcome'],'cut chars','cut not distinct/named')
   elif p['path']=='locked.txt':require(p['outcome'].startswith('unopened '),'locked file not unopened')
   elif p['path']=='blank.docx':same(p['outcome'],'no-text','blank container not no-text')
  for folders in ([f,f],[f,f/'marked'],[ix],[ix/'inside']):
   (ix/'inside').mkdir(exist_ok=True)
   before=self.tree(ix); rr=self.js('index',*folders,ix,expect=None);require(rr.returncode!=0,'invalid folder relation accepted');same(self.tree(ix),before,'refusal changed index')
  # Own case: byte prefix siblings are not ancestors; same relative name in two roots is two places.
  a=b/'root';c=b/'root-long';write(a/'same.txt','left');write(c/'same.txt','right')
  self.run([a,c],b/'multi');same(len(self.places(b/'multi')),2,'prefix siblings / duplicate relative paths')
  self.coverage(ix,r)
 def empty_docx(self,p):
  p=Path(p);p.parent.mkdir(parents=True,exist_ok=True)
  with zipfile.ZipFile(p,'w') as z:
   z.writestr(zipfile.ZipInfo('[Content_Types].xml',(2000,1,1,0,0,0)),'<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
   z.writestr(zipfile.ZipInfo('_rels/.rels',(2000,1,1,0,0,0)),'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
   z.writestr(zipfile.ZipInfo('word/document.xml',(2000,1,1,0,0,0)),'<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p/></w:body></w:document>')
  os.utime(p,ns=(STAMP,STAMP))
 def tree(self,root):
  return sorted((str(p.relative_to(root)),p.is_symlink(),sha(p.read_bytes()) if p.is_file() and not p.is_symlink() else os.readlink(p) if p.is_symlink() else '') for p in Path(root).rglob('*'))
 def B5(self):
  b=self.clean('B5');f=b/'folder';g=b/'other';ix=b/'ix';write(f/'old.txt','uniquebody');write(f/'sentinel.zzz','nonempty');write(g/'sentinel.zzz','nonempty')
  self.run([f,g],ix)
  for dst in (f/'renamed.txt',g/'moved.txt'):
   src=next(p for root in (f,g) for p in root.glob('*.txt'));old=src.name;src.rename(dst)
   r=self.run([f,g],ix);same(r['fingerprinted'],1,'move fingerprint count');same(r['readers_run'],0,'move reran reader');require(old not in self.hits(ix,Path(old).stem),'old name searchable');require(dst.name in self.hits(ix,dst.stem),'new name missing')
  shutil.copy2(dst,f/'copied.txt');r=self.run([f,g],ix);same(r['fingerprinted'],1,'copy fingerprint');same(r['readers_run'],0,'copy reran reader')
  data=dst.read_bytes();dst.unlink();self.run([f,g],ix);write(dst,data);r=self.run([f,g],ix);same(r['fingerprinted'],1,'return fingerprint');same(r['readers_run'],0,'returned content reread')
 def B8(self):
  b=self.clean('B8');f=b/'folder';g=b/'other';ix=b/'ix';p=write(f/'held.txt','alpha held');write(g/'other.txt','otherword');write(f/'sub/gone.txt','lostsub')
  self.run([f,g],ix);old=self.places(ix);p.unlink();shutil.rmtree(f/'sub')
  r=self.run([f],ix);same(len(self.places(ix)),len(old),'empty root erased listing');require(all(not p['seen'] for p in self.places(ix) if p['folder']==str(f)),'empty root not marked unseen');require('otherword' and self.hits(ix,'otherword'),'omitted folder lost')
  self.coverage(ix,r)
  # A nonempty parent proves a removed subfolder absent, and held records survive.
  write(f/'sentinel.zzz','keep nonempty');r=self.run([f,g],ix);require('sub/gone.txt' not in [p['path'] for p in self.places(ix)],'truly gone subfolder retained');require(r['held']['records']>=2,'run removed costly records');require(r['held']['bytes']>0,'held bytes not reported')
  write(f/'held.txt','alpha held');r=self.run([f,g],ix);same(r['readers_run'],0,'returned retained bytes reread')
  if os.geteuid()==0:raise AssertionError('unreadable folders cannot be tested as root')
  for sub in (False,True):
   d=f/'blocked' if sub else g;write(d/'private.txt','secretword');self.run([f,g],ix);d.chmod(0)
   try:
    r=self.run([f,g],ix);require(self.hits(ix,'secretword'),'unreadable folder lost searchable places')
    fs=[x for x in self.listing(ix) if x['type']=='folder']
    if sub:
     require(next(x for x in fs if x['folder']==str(f))['walk']=='incomplete','unreadable subfolder not incomplete')
     subplace=next((x for x in self.places(ix) if x['folder']==str(f) and x['path']=='blocked/private.txt'),None)
     require(subplace is not None and not subplace['seen'],'unreadable subfolder lost/marked seen place')
    else:require(not next(x for x in fs if x['folder']==str(g))['seen'],'unreadable root not unseen')
   finally:d.chmod(0o700)
  # Own case: depth bound cannot prove absence. Seed an existing deep subtree before moving it.
  # A real depth-65 path exercises incomplete reporting without millions of files.
  deep=f
  for _ in range(66):deep=deep/'d'
  write(deep/'deep.txt','too deep');r=self.run([f,g],ix);require(any(x['walk']=='incomplete' for x in r['folders']),'depth bound not reported incomplete')
 def coverage(self,ix,report=None):
  rows=self.listing(ix);ps=[p for p in rows if p['type']=='place'];fs=[p for p in rows if p['type']=='folder']
  counts=dict(collections.Counter(p['outcome'] for p in ps if p['outcome']!='full'))
  counts.update(folders_not_seen=sum(not f['seen'] for f in fs),folders_incomplete=sum(f['seen'] and f['walk']=='incomplete' for f in fs),exact=True)
  for r in self.query(ix,['alpha','nohitnonexistent','']):
   same(r['searched'],['words'],'search kinds');same({k:v for k,v in r['not_covered'].items() if v},{k:v for k,v in counts.items() if v},'coverage counts')
   for h in r['hits']: same(h['commit'],r['commit'],'hit from another commit')
  if report:
   same(report['places'],len(ps),'report places');same({k:v for k,v in report['outcomes'].items() if v},dict(collections.Counter(p['outcome'] for p in ps)),'report outcomes')

def call(*args,input=None,code=0): return suite.js(*args,input=input,expect=code)
def rows(ix): return suite.listing(ix)
def places(ix): return suite.places(ix)
def query(ix,q='alpha'): return suite.query(ix,[q])[0]
def run(fs,ix,*opts): return suite.run(fs,ix,opts)
def coverage(ix,report=None): return suite.coverage(ix,report)
def multi(d):
    a=d/'a';z=d/'z';write(a/'zeta.txt','alpha');write(z/'alpha.txt','alpha')
    run([z],d/'ix');run([a,z],d/'ix');run([a,z],d/'fresh')
    got=rows(d/'ix');want=rows(d/'fresh')
    assert got==want,'B1/B2: adding folders in different order changes final listing order'

def ties(d):
    a=d/'a';z=d/'z';write(a/'zeta.txt','common');write(z/'alpha.txt','common')
    run([a,z],d/'ix');got=query(d/'ix','common')['hits']
    run([z],d/'history');run([a,z],d/'history');other=query(d/'history','common')['hits']
    LHS=[(h['folder'],h['path'],h['score']) for h in got];RHS=[(h['folder'],h['path'],h['score']) for h in other]
    assert LHS==RHS,'B2/B4: identical final folders and query give different equal-score order after another folder-addition history: '+repr((LHS,RHS))
    assert [h['path'] for h in got]==['alpha.txt','zeta.txt'],'B4: equal-score hits sorted by folder insertion ID before path: '+repr([(h['path'],h['score']) for h in got])

def retention(d):
    root=d/'folder';sub=root/'sub';p=write(sub/'a.txt','alpha retainedunique');write(root/'sentinel.zzz','keep');ix=d/'ix'
    run([root],ix)
    sub.chmod(0)
    try:r=run([root],ix);assert r['folders'][0]['walk']=='incomplete';assert query(ix,'retainedunique')['hits']
    finally:sub.chmod(0o755)
    r=run([root],ix);assert r['readers_run']==0
    p.unlink();sub.rmdir();r=run([root],ix);assert r['held']['records']==1;assert not query(ix,'retainedunique')['hits']
    write(root/'back.txt','alpha retainedunique');r=run([root],ix);assert r['readers_run']==0 and r['fingerprinted']==1
    call('check',ix);coverage(ix,r)

def readonly(d):
    root=d/'folder';p=write(root/'a.txt','alpha');p.chmod(0o444);root.chmod(0o555)
    def snapshot():return [(str(p.relative_to(root)),p.stat().st_mode,p.stat().st_size,p.stat().st_mtime_ns,hashlib.sha256(p.read_bytes()).hexdigest()) for p in [root,*root.rglob('*')] if p.is_file()] + [('.',root.stat().st_mode,root.stat().st_size,root.stat().st_mtime_ns,'directory')]
    before=snapshot()
    try:run([root],d/'ix');call('check',d/'ix');query(d/'ix');assert before==snapshot()
    finally:root.chmod(0o755);p.chmod(0o644)
def bounds(d):
    root=d/'folder';ix=d/'ix'
    for name in ['a.txt','sub/a.txt','submarine/a.txt','z.txt']:write(root/name,'alpha '+name)
    run([root],ix);original=places(ix)
    for bound in ['entries=0','entries=1','depth=0']:
        r=run([root],ix,'--bound',bound);assert {p['path'] for p in places(ix)}=={p['path'] for p in original};assert r['held']['records']==0
        r=run([root],ix);assert r['readers_run']==0
    call('check',ix)

def legacy(d):
 ix=d/'legacy';ix.mkdir()
 with tarfile.open(Path(__file__).with_name('legacy-index.tar')) as t:t.extractall(ix,filter='data')
 write(d/'folder/new.txt','alpha new');before=suite.tree(ix)
 r=call('index',d/'folder',ix,code=1)
 same(suite.tree(ix),before,'legacy refusal changed bytes')
 require(str(ix) in r.stderr and ('empty' in r.stderr.lower() or 'new' in r.stderr.lower()),'missing new-folder guidance')

def chars(d):
 f=d/'f';ix=d/'ix';write(f/'small.txt','alpha');write(f/'long.txt','alpha '*100)
 run([f],ix,'--bound','chars=30');same(places(ix)[0]['outcome'],'cut chars','char bound setup')
 r=run([f],ix,'--bound','chars=1000');same(r['readers_run'],1,'raise only rereads cut');same(places(ix)[0]['outcome'],'full','cut not replaced')
 same(run([f],ix,'--bound','chars=3')['readers_run'],0,'lower bound reread full')

def incomplete(d):
 f=d/'f';g=d/'g';ix=d/'ix';sub=f/'sub';write(sub/'b.txt','alpha');write(f/'a.txt','alpha top');write(g/'g.txt','gamma');run([f,g],ix)
 sub.chmod(0);g.chmod(0)
 try:
  r=run([f,g],ix);same(r['folders'][0]['walk'],'incomplete','incomplete setup')
  for a in suite.query(ix,['alpha','missing','']):
   same(a['not_covered']['folders_incomplete'],1,'incomplete folder count');same(a['not_covered']['folders_not_seen'],1,'omitted folder count')
 finally:sub.chmod(0o700);g.chmod(0o700)

def noop(d):
 f=d/'f';ix=d/'ix'
 for i in range(40):write(f/f'{i}.txt',f'alpha unique{i}')
 run([f],ix,'--commit-every','1');before=call('check',ix).stdout
 r=call('index',f,ix);require(not any(l.startswith('committed ') for l in r.stdout.splitlines()),'unchanged run committed')
 report=json.loads(r.stdout.splitlines()[-1][7:]);same(report['readers_run'],0,'noop reader');same(report['fingerprinted'],0,'noop fingerprint');same(call('check',ix).stdout,before,'noop generation')

def equal_row(d):
 f=d/'f';ix=d/'ix';write(f/'a.txt','alpha words');p=write(f/'locked.txt','secret');p.chmod(0)
 try:
  first=run([f],ix)
  for _ in range(3):
   r=call('index',f,ix);require(not any(l.startswith('committed ') for l in r.stdout.splitlines()),'refused opening committed unchanged row')
   rep=json.loads(r.stdout.splitlines()[-1][7:]);same(rep['commit'],first['commit'],'unchanged generation');require(any(p['outcome'].startswith('unopened') for p in places(ix)),'permission was not enforced')
 finally:p.chmod(0o600)

def missing_variants(d):
 f=d/'f';g=d/'g';ix=d/'ix';write(f/'a.txt','alpha');write(g/'b.txt','beta');run([f,g],ix);shutil.rmtree(g);g.symlink_to(d/'nowhere')
 run([f,g],ix);g.unlink();run([f,str(f/'..'/'g')+'/'],ix)
 same(suite.hits(ix,'beta'),['b.txt'],'gone folder result lost');suite.coverage(ix)

def docx_with_author(author):
    b = io.BytesIO()
    with zipfile.ZipFile(b, "w") as z:
        z.writestr(zipfile.ZipInfo("[Content_Types].xml",(2000,1,1,0,0,0)), '<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>')
        z.writestr(zipfile.ZipInfo("_rels/.rels",(2000,1,1,0,0,0)), '<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>')
        z.writestr(zipfile.ZipInfo("word/document.xml",(2000,1,1,0,0,0)), '<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>chi docx body words</w:t></w:r></w:p></w:body></w:document>')
        z.writestr(zipfile.ZipInfo("docProps/core.xml",(2000,1,1,0,0,0)), f'<?xml version="1.0"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Chi Title</dc:title><dc:creator>{author}</dc:creator></cp:coreProperties>')
    return b.getvalue()

def pdf_with_author(author):
    objs = [b"<< /Type /Catalog /Pages 2 0 R >>", b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>"]
    stream = b"BT /F1 12 Tf 20 200 Td (phi pdf body words) Tj ET"
    objs.append(b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"\nendstream")
    objs.append(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
    objs.append(b"<< /Title (Phi Title) /Author (" + author + b") >>")
    out = b"%PDF-1.4\n"; offs = []
    for i, o in enumerate(objs):
        offs.append(len(out)); out += b"%d 0 obj\n" % (i + 1) + o + b"\nendobj\n"
    x = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)
    for o in offs: out += b"%010d 00000 n \n" % o
    out += b"trailer\n<< /Size %d /Root 1 0 R /Info 6 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, x)
    return out

def authors(d):
 f=d/'f';ix=d/'ix'
 for n,a in [('short','Omega Writer'),('long','L'*5000)]:write(f/(n+'.docx'),docx_with_author(a))
 write(f/'long.pdf',pdf_with_author(b'L'*5000))
 paths=''.join(str(f/n)+'\n' for n in ['short.docx','long.docx','long.pdf'])
 def read(extra):
  rr=[json.loads(l) for l in call('read',*extra,input=paths).stdout.splitlines()]
  for r in rr:r.pop('ms',None)
  return rr
 direct=read([]);same(read(['--through-helper']),direct,'author helper differs');same(direct[0]['author'],'Omega Writer','docx author');same(direct[1]['author'],'L'*512,'docx author cap');same(direct[2]['author'],'L'*5000,'long PDF author')
 run([f],ix);dump={r['path']:r for r in map(json.loads,call('dump',ix).stdout.splitlines())}
 for n,a in [('short.docx',direct[0]['author']),('long.docx',direct[1]['author']),('long.pdf',direct[2]['author'])]:
  require({'name':'field-author','bytes':len(a),'sha256':sha(a.encode())} in dump[n]['parts'],'author part not stored')

def pdf(repeats):
    content=b'BT /F1 12 Tf 20 700 Td (baselinevisible) Tj ET\n'+b'/E Do\n'*repeats+b'/T Do\n'
    target=b'BT /F1 12 Tf 20 680 Td (uniqueboundlost) Tj ET\n'
    def stream(attrs,data):return attrs+b' /Length '+str(len(data)).encode()+b' >>\nstream\n'+data+b'\nendstream'
    objs=[b'<< /Type /Catalog /Pages 2 0 R >>',b'<< /Type /Pages /Kids [3 0 R] /Count 1 >>',b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << /Font << /F1 4 0 R >> /XObject << /E 6 0 R /T 7 0 R >> >> /Contents 5 0 R >>',b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',stream(b'<< /Filter /FlateDecode',zlib.compress(content)),stream(b'<< /Type /XObject /Subtype /Form /BBox [0 0 1 1] /Resources << >>',b''),stream(b'<< /Type /XObject /Subtype /Form /BBox [0 0 600 800] /Resources << /Font << /F1 4 0 R >> >>',target)]
    out=bytearray(b'%PDF-1.4\n');offsets=[0]
    for n,o in enumerate(objs,1):offsets.append(len(out));out+=str(n).encode()+b' 0 obj\n'+o+b'\nendobj\n'
    start=len(out);out+=b'xref\n0 8\n0000000000 65535 f \n'
    for offset in offsets[1:]:out+=f'{offset:010d} 00000 n \n'.encode()
    out+=b'trailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n'+str(start).encode()+b'\n%%EOF\n';return out

def form_bound(d):
 f=d/'f';ix=d/'ix';write(f/'capped.pdf',pdf(100000));run([f],ix)
 p=places(ix)[0];require(p['outcome'].startswith('cut '),'form cap reported full: '+p['outcome']);same(suite.hits(ix,'uniqueboundlost'),[],'text beyond bound searchable');same(suite.hits(ix,'baselinevisible'),['capped.pdf'],'text before bound lost')

def lower_died(d):
 f=d/'f';ix=d/'ix';write(f/'a.txt','alpha real helper')
 for _ in range(2):run([f],ix,'--bound','memory-bytes=1','--bound','chars=1000')
 same(places(ix)[0]['outcome'],'died','real helper death setup')
 same(run([f],ix,'--bound','memory-bytes=1','--bound','chars=100')['readers_run'],0,'lowered bound retried death')

CASES={'lower-died-bound':lower_died,'B1':'B1','B5':'B5','B8':'B8','root-addition-order':multi,'cross-root-ties':ties,'unreadable-return':retention,'readonly-source':readonly,'walk-bound-retention':bounds,'B13':legacy,'B11-chars':chars,'D2':incomplete,'D7':noop,'equal-row':equal_row,'D14':missing_variants,'D15-author':authors,'pdf-form-bound':form_bound}
if __name__=='__main__':
 import tempfile
 with tempfile.TemporaryDirectory(prefix='jsr-port-',dir=os.environ.get('TMPDIR')) as t:
  suite=Suite(sys.argv[1],t);case=CASES[sys.argv[2]]
  if isinstance(case,str):getattr(suite,case)()
  else:
   d=Path(t)/sys.argv[2];d.mkdir();case(d)
