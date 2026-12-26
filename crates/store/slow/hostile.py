"""G2: checksum-correct hostile lengths, with a real-disk and allocation observer.
The walker follows the documented current commit/table forms via form2's single decoder.
Record and piece offsets follow their lasting forms; no Rust implementation imports.
"""
from pathlib import Path
import hashlib
import json
import os
import shutil
import subprocess
import struct
import form2

U=(1<<64)-1
BYTES=['block_bytes','record_file_bytes','rewrite_dead_bytes','upkeep_bytes','max_item_bytes','max_file_bytes','max_manifest_bytes','max_index_bytes']
COUNTS=['run_fanout','max_files','open_attempts']
CEIL={**{k:1<<48 for k in BYTES},**{k:1<<32 for k in COUNTS},'block_bytes':(1<<32)-2,'max_item_bytes':(1<<32)-2,'max_files':(1<<32)-1}
def need(ok,why):
    if not ok:raise AssertionError(why)
def u(b,p,n):return int.from_bytes(b[p:p+n],'little')
def endblob(b,p):return p+4+u(b,p,4)
def coordinated(k,v):
    d={k:v}
    if k=='block_bytes':d['max_item_bytes']=max(v,64<<20)
    if k=='record_file_bytes':d.update(max_file_bytes=max(v,16<<30),upkeep_bytes=max(v,128<<20))
    return d

def fields(base):
    result=[]
    def add(n,label,p,w,start,end,ops):result.append((n,label,p,w,start,end,ops))
    for n,b in base.items():
        if n.startswith('commit-'):
            for f in form2.parse_commit(b)['fields']:
                if f['kind'] in ('length','count'):
                    add(n,f['name'],f['offset'],f['width'],0,len(b),['full'] if f['name'].endswith(('.entries','.deletions')) else ['reader'])
        elif n.startswith('run-'):
            r=form2.parse_run(b)
            for f in r['fields']:
                p=f['offset']
                if p<28:start,end=0,60
                elif p>=r['index_offset']:start,end=r['index_offset'],len(b)
                else:
                    block=next(x for x in r['blocks'] if x['offset']<=p<x['offset']+x['length'])
                    start,end=block['offset'],block['offset']+block['length']
                add(n,f['name'],p,f['width'],start,end,['range','get','record'])
            for block in r['blocks']:
                at=block['offset'];end=at+block['length']
                while at<end-32:
                    ns=b[at+4];at=endblob(b,at);size=u(b,at,4)
                    if size!=0xffffffff:
                        if ns==1:
                            q=at+4;add(n,'pointer.filename',q,4,block['offset'],end,['record']);q=endblob(b,q)
                            add(n,'pointer.offset',q,8,block['offset'],end,['record'])
                            add(n,'pointer.length',q+8,8,block['offset'],end,['record'])
                        at+=4+size
                    else:at+=4
                need(at==end-32,'row walker boundary')
        elif n.startswith('piece-'):
            add(n,'piece-logical-bytes',12,8,0,56,['piece0','piece','piece-tail'])
            add(n,'piece-block-bytes',20,4,0,56,['piece0','piece','piece-tail'])
        elif n.startswith('rec-'):
            p=8;ri=0
            while p<len(b):
                end=p+8+u(b,p,8)
                add(n,f'record{ri}.outer',p,8,p,end,['record']);q=p+8+32
                add(n,f'record{ri}.kind',q,1,p,end,['record']);q+=1+b[q]+4
                for label in ['given','maker','bounds']:
                    add(n,f'record{ri}.{label}',q,4,p,end,['record']);q=endblob(b,q)
                while q<end-32:
                    add(n,f'record{ri}.part-name',q,1,p,end,['record']);q+=1+b[q]
                    add(n,f'record{ri}.part-content',q,8,p,end,['record']);q+=8+u(b,q,8)
                need(q==end-32,'record walker boundary');p=end;ri+=1
            need(p==len(b),'record file boundary')
    return result

def check(s):
    work=s.folder('hostile');package=work/'probe';(package/'src').mkdir(parents=True)
    for src,dest in [(s.root/'crates/store/slow/hostile.rs','main.rs'),(s.root/'crates/store/tests/support/real_disk.rs','real_disk.rs')]:
        shutil.copyfile(src,package/'src'/dest)
    manifest='''[package]
name="store-hostile-check"
version="0.0.0"
edition="2024"
[workspace]
[dependencies]
jsr-store={path=%s, features=["planted"]}
jsr-record={path=%s}
cap={path=%s, features=["stats"]}
[profile.release]
overflow-checks=false
panic="unwind"
'''
    (package/'Cargo.toml').write_text(manifest%tuple(json.dumps(str(s.root/p)) for p in ['crates/store','crates/record','vendor/cap']))
    binaries=[]
    for profile in ['debug','release']:
        target=work/'build';env=s.env.copy();env['CARGO_TARGET_DIR']=str(target)
        with open(work/f'build-{profile}.log','w') as out:
            p=subprocess.run(['cargo','build','--offline','--manifest-path',str(package/'Cargo.toml')]+(['--release'] if profile=='release' else []),cwd=s.root,env=env,stdout=out,stderr=subprocess.STDOUT,timeout=300)
        need(p.returncode==0,f'G2 {profile} allocation probe build failed: {work}/build-{profile}.log')
        binaries.append((profile,target/profile/'store-hostile-check'))
    fixture=work/'fixture';fixture.mkdir()
    p=subprocess.run([binaries[0][1],'fixture',fixture],capture_output=True,timeout=90)
    need(p.returncode==0,'hostile fixture: '+p.stderr.decode(errors='replace'))
    base={p.name:p.read_bytes() for p in fixture.iterdir()};case=work/'case';case.mkdir()
    fs=fields(base)
    (work/'field-inventory.json').write_text(json.dumps([dict(file=n,label=l,offset=p,width=w,seal_start=a,seal_end=b,operations=ops) for n,l,p,w,a,b,ops in fs],indent=2))
    def install(img):
        for p in case.iterdir():p.unlink()
        for n,b in img.items():(case/n).write_bytes(b)
    def image():return {p.name:p.read_bytes() for p in case.iterdir()}
    def invoke(binary,cmd,opts):
        p=subprocess.run([binary,cmd,case,','.join(f'{k}={v}' for k,v in opts.items())],capture_output=True,text=True,timeout=90,env=s.env)
        need(p.returncode==0,f'{cmd}: allocation guard, panic or process failure exit={p.returncode} {p.stderr[:200]}')
        return p.stdout.strip()
    allbytes={k:CEIL[k] for k in BYTES}
    variants=[('default',{})]+[(k,coordinated(k,CEIL[k])) for k in BYTES]+[('all-byte-ceilings',allbytes),('all-ceilings',dict(allbytes,**{k:CEIL[k] for k in COUNTS}))]
    if not s.full:variants=[variants[0],variants[-1]]
    trials=0
    for profile,binary in binaries:
        for label,opts in variants:
            install(base);out=invoke(binary,'reader',opts)
            need(out.startswith('ok|') and '|bad=false|' in out,f'{profile} options-control {label}: {out}')
        for n,label,p,w,start,end,ops in fs:
            values=([U,1<<63,7*(1<<61)+224,1<<61] if w==8 else [(1<<32)-1,(1<<32)-2,1<<31] if w==4 else [255,128,65])
            if label.endswith('.value'):values=[v for v in values if v!=0xffffffff]
            if not s.full:values=values[:1]
            for v in values:
                changed=bytearray(base[n]);changed[p:p+w]=v.to_bytes(w,'little')
                changed[end-32:end]=hashlib.sha256(changed[start:end-32]).digest()
                img={**base,n:bytes(changed)}
                for variant,opts in variants:
                    for cmd in dict.fromkeys(ops+['full']):
                        install(img);out=invoke(binary,cmd,opts);trials+=1
                        valid=label=='piece-block-bytes' and v<=opts.get('max_item_bytes',64<<20)
                        need(out.startswith(('ok|' if valid else 'damaged:')) and '|bad=false|' in out and image()==img,f'{profile} {n} {label} value={v} {variant} {cmd}: {out}')
        # Preserve the original wraparound reproducer, not just all-ones lengths.
        n=next(n for n in base if n.startswith('piece-'));changed=bytearray(base[n]);changed[12:20]=(7*(1<<61)+224).to_bytes(8,'little');changed[20:24]=(224).to_bytes(4,'little');changed[24:56]=hashlib.sha256(changed[:24]).digest()
        for cmd in ['piece0','piece','full']:
            install({**base,n:bytes(changed)});out=invoke(binary,cmd,{'max_file_bytes':U});trials+=1
            need(out.startswith('usage:') and '|calls=0|' in out,'legacy overflow bound: '+out)
    print(f'counts G2 fields={len(fs)} mutations-and-operations={trials} profiles=debug,release variants={len(variants)} allocation-limit=1048576',flush=True)
