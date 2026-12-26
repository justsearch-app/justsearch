"""Independent byte reader: store/README.md, 'The table in levels' only.
Opaque values, including record pointers, are deliberately not decoded here.
Limits below protect this checker, not proposed product limits. No product imports.
"""
import hashlib
import os
import struct
from pathlib import Path

MAX = 64 * 1024 * 1024
MASK = (1 << 64) - 1
class Damage(ValueError): pass
class OtherForm(ValueError): pass

def require(ok, why):
    if not ok: raise Damage(why)
def sha(b): return hashlib.sha256(b).digest()
def u32(n): return struct.pack('<I', n)
def u64(n): return struct.pack('<Q', n)
def blob(b): return u32(len(b)) + b

def checked(path, limit=MAX):
    require(path.stat().st_size <= limit, 'checker fixture bound exceeded')
    return path.read_bytes()

class Cursor:
    def __init__(self, data, offset=0, fields=None):
        self.data, self.pos, self.offset = data, 0, offset
        self.fields = fields if fields is not None else []
    def take(self, n):
        require(0 <= n <= len(self.data)-self.pos, 'field exceeds remaining bytes')
        start=self.pos; self.pos+=n
        return self.data[start:self.pos]
    def number(self, n, label=None, kind='length'):
        if label: self.fields.append(dict(offset=self.offset+self.pos, width=n, name=label, kind=kind))
        return int.from_bytes(self.take(n), 'little')
    def count(self, label, minimum):
        n=self.number(4,label,'count')
        require(n <= (len(self.data)-self.pos)//minimum, 'count exceeds file: '+label)
        return n
    def blob(self,label):
        n=self.number(4,label)
        require(n <= MAX, 'blob bound: '+label)
        return self.take(n)
    def done(self): require(self.pos == len(self.data), 'trailing bytes')
    def desc(self,label):
        raw=self.blob(label+'.filename')
        require(raw and b'/' not in raw and b'\\' not in raw and raw not in (b'.',b'..'), 'filename')
        name=os.fsdecode(raw)
        return dict(name=name,length=self.number(8,label+'.physical-length'))

def parse_commit(data):
    require(len(data)>=64, 'short commit')
    require(data[:8]==b'JSCOM001','commit magic')
    if int.from_bytes(data[8:12],'little') != 2: raise OtherForm('commit form')
    require(sha(data[:-32])==data[-32:],'commit checksum')
    c=Cursor(data[:-32]); c.take(12)
    number=c.number(8,'commit-number','identity')
    runs=[]
    for i in range(c.count('table-count',40)):
        label=f'table[{i}]'; r=c.desc(label)
        r.update(level=c.number(4,label+'.level','level'),entries=c.number(8,label+'.entries','count'),
                 deletions=c.number(8,label+'.deletions','count'),first=c.blob(label+'.first-key'),last=c.blob(label+'.last-key'))
        require(r['level']<=63 and r['entries']>0 and r['deletions']<=r['entries'],'table metadata')
        require(r['first']<=r['last'],'reversed file bounds')
        if runs:
            prev=runs[-1]; require(prev['level']<=r['level'],'level order')
            if prev['level']==r['level'] and r['level']>0: require(prev['last']<r['first'],'overlap/order')
        runs.append(r)
    records=[]
    for i in range(c.count('record-count',20)):
        r=c.desc(f'record[{i}]');r['dead']=c.number(8,f'record[{i}].dead-bytes');records.append(r)
    pieces=[]
    for i in range(c.count('piece-count',24)):
        name=c.blob(f'piece[{i}].name'); p=c.desc(f'piece[{i}]')
        p.update(piece=name,content=c.number(8,f'piece[{i}].content-length'));pieces.append(p)
    c.done()
    return dict(number=number,runs=runs,records=records,pieces=pieces,fields=c.fields)

def filter_hash(item):
    h=0xcbf29ce484222325
    for b in item: h=((h^b)*0x100000001b3)&MASK
    h ^= h>>30;h=(h*0xbf58476d1ce4e5b9)&MASK
    h ^= h>>27;h=(h*0x94d049bb133111eb)&MASK
    return h^(h>>31)

def filter_items(entries):
    for k,v in entries:
        yield k
        if k.startswith(b'\x01') and len(k)>=33: yield k[:33]

def make_filter(entries):
    items=list(filter_items(entries)); m=max(1,16*len(items)); bits=bytearray((m+7)//8)
    for k in items:
        h=filter_hash(k);s=(((h<<32)|(h>>32))&MASK)|1
        for i in range(11):
            b=((h+i*s)&MASK)%m;bits[b//8] |= 1<<(b%8)
    return m,bytes(bits)

def may_contain(m,bits,k):
    h=filter_hash(k);s=(((h<<32)|(h>>32))&MASK)|1
    return all(bits[(((h+i*s)&MASK)%m)//8] & (1<<((((h+i*s)&MASK)%m)%8)) for i in range(11))

def parse_run(data):
    require(len(data)>=60,'short run');require(data[:8]==b'JSRUN001','run magic')
    if int.from_bytes(data[8:12],'little') != 2: raise OtherForm('run form')
    require(sha(data[:28])==data[28:60],'header checksum')
    fields=[];c=Cursor(data[:28],fields=fields);c.take(12)
    off=c.number(8,'index-offset');length=c.number(8,'index-length')
    require(off>=60 and length>=44 and off<=len(data) and length==len(data)-off,'index extent')
    index=data[off:]; require(sha(index[:-32])==index[-32:],'index checksum')
    c=Cursor(index[:-32],off,fields)
    blocks=[]
    for i in range(c.count('block-count',24)):
        blocks.append(dict(first=c.blob(f'block[{i}].first-key'),last=c.blob(f'block[{i}].last-key'),
                           offset=c.number(8,f'block[{i}].offset'),length=c.number(8,f'block[{i}].physical-length')))
    filter_offset=c.offset+c.pos
    m=c.number(8,'filter-bits','count');require(m>=1 and (m+7)//8<=len(c.data)-c.pos,'filter length')
    bits=c.take((m+7)//8);c.done()
    require(m%8==0 or bits[-1]>>(m%8)==0,'unused filter bits')
    entries=[];expected_offset=60
    for i,b in enumerate(blocks):
        require(b['offset']==expected_offset and b['length']>=32 and b['length']<=off-b['offset'],'block extent')
        raw=data[b['offset']:b['offset']+b['length']]
        require(sha(raw[:-32])==raw[-32:],'block checksum')
        bc=Cursor(raw[:-32],b['offset'],fields);local=[]
        while bc.pos<len(bc.data):
            key=bc.blob(f'block[{i}].entry[{len(local)}].key')
            n=bc.number(4,f'block[{i}].entry[{len(local)}].value')
            value=None if n==0xffffffff else bc.take(n)
            require(not entries or entries[-1][0]<key,'entry order/duplicate')
            local.append((key,value));entries.append((key,value))
        require(local and local[0][0]==b['first'] and local[-1][0]==b['last'],'block bounds')
        b['entries']=local;expected_offset+=b['length']
    require(expected_offset==off,'unindexed block bytes')
    require(make_filter(entries)==(m,bits),'saved filter differs')
    return dict(entries=entries,blocks=blocks,index_offset=off,index_length=length,filter_offset=filter_offset,
                filter_bits=m,filter=bits,fields=fields)

def load(folder,number=None):
    folder=Path(folder)
    if number is None:
        names=sorted(p for p in folder.glob('commit-*') if len(p.name)==27 and p.name[7:].isdigit())
        require(bool(names),'no commit list');path=names[-1]
    else: path=folder/f'commit-{number:020d}'
    commit=parse_commit(checked(path)); require(path.name==f"commit-{commit['number']:020d}",'commit filename/number')
    commit['path']=path
    for r in commit['runs']:
        data=checked(folder/r['name']);require(len(data)==r['length'],'descriptor length')
        run=parse_run(data);e=run['entries']
        require(e and (e[0][0],e[-1][0],len(e),sum(v is None for k,v in e))==
                (r['first'],r['last'],r['entries'],r['deletions']),'commit metadata differs')
        r['run']=run
    for r in commit['records']+commit['pieces']:
        require((folder/r['name']).stat().st_size==r['length'],'physical length')
    table={}
    # Oldest lower-level version first, then increasingly new versions.
    for r in reversed(commit['runs']):
        if r['level'] != 0:
            for k,v in r['run']['entries']: table[k]=v
    for r in commit['runs']:
        if r['level']==0:
            for k,v in r['run']['entries']: table[k]=v
    commit['table']={k:v for k,v in table.items() if v is not None}
    return commit

if __name__=='__main__':
    import json,sys
    c=load(sys.argv[1]);print(json.dumps({k:v for k,v in c.items() if k in ('number',)},indent=2))
    for r in c['runs']: print(r['level'],r['name'],r['length'],r['entries'],r['deletions'])
