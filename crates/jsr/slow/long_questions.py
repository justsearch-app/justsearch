#!/usr/bin/env python3
"""Long-question contracts through the real CLI, with an independent dump/tokens oracle."""
from collections import Counter, defaultdict
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import sys


def run(program, *args, stdin=None, okay=True):
    p = subprocess.run([str(program), *map(str,args)], input=stdin, text=True,
                       encoding='utf-8', stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if okay and p.returncode:
        # Never include stdin/query text, even on a failed held-out run.
        raise RuntimeError(f'{args[0]} exited {p.returncode}; stderr sha256={hashlib.sha256(p.stderr.encode()).hexdigest()}')
    return p

def rows(text):
    return [json.loads(l) for l in text.split('\n') if l]

def search(program, index, queries):
    got = rows(run(program,'search',index,'-','-n','10',stdin='\n'.join(queries)+'\n').stdout)
    assert len(got)==len(queries), 'missing batch answers'
    assert all(g['query']==q for g,q in zip(got,queries)), 'batch reordered queries'
    return got

def dump(program,index):
    return rows(run(program,'dump',index).stdout)

def write_docs(folder, docs):
    folder.mkdir(parents=True,exist_ok=True)
    for name,text in docs.items():
        p=folder/name
        p.write_text(text,encoding='utf-8')
        os.utime(p,(1_000_000_000,1_000_000_000))

def index(program,folder,path):
    run(program,'index',folder,path,'--helpers','1')
    run(program,'check',path)

def without_time(value):
    if isinstance(value,dict):
        return {k:without_time(v) for k,v in value.items() if k != 'ms'}
    if isinstance(value,list): return [without_time(v) for v in value]
    return value

def semantic(value):
    # History checks alone remove commit generation; equality between two fresh indexes does not.
    if isinstance(value,dict): return {k:semantic(v) for k,v in without_time(value).items() if k not in ('commit','at')}
    if isinstance(value,list): return [semantic(v) for v in value]
    return value

def parse(program, queries, docs, new):
    parts=[q.split('"') for q in queries]
    tokenized=rows(run(program,'tokens',stdin='\n'.join(p for ps in parts for p in ps)+'\n').stdout)
    n=len(docs)
    df=Counter(w for d in docs for w in set(d['body']))
    out=[]; cursor=0
    for ps in parts:
        chunks=tokenized[cursor:cursor+len(ps)]; cursor+=len(ps)
        all_words=[]; freq=Counter(); quoted=[]
        for i,ts in enumerate(chunks):
            for w in ts:
                if w not in all_words:
                    if new and len(all_words)>=256: continue
                    all_words.append(w)
                freq[w]+=1
                if i%2 and i+1<len(chunks) and w not in quoted: quoted.append(w)
        if new and len(all_words)>32:
            quote=quoted
            rest=[w for w in all_words if w not in quoted]
            def importance(w):
                return freq[w]*math.log(1+(n-df[w]+0.5)/(df[w]+0.5)) if df[w] else -1
            chosen=set((quote+sorted(rest,key=lambda w:-importance(w)))[:32])
            selected=[w for w in all_words if w in chosen]
        else: selected=all_words[:32]
        phrases=[]
        for i,ts in enumerate(chunks):
            if not (i%2 and i+1<len(chunks)): continue
            keep=[]
            for w in ts:
                if w not in selected: break
                keep.append(w)
            if len(keep)>=2: phrases.append(keep)
        out.append((selected,phrases))
    return out

def prepare(docs):
    n=len(docs)
    tf=[{f:Counter(d[f]) for f in ('name','body')} for d in docs]
    df={f:Counter(w for t in tf for w in t[f]) for f in ('name','body')}
    avg={f:sum(len(d[f]) for d in docs)/n if n else 0 for f in ('name','body')}
    return tf,df,avg

def oracle(docs, selected, phrases, stats=None):
    n=len(docs)
    tf,df,avg=prepare(docs) if stats is None else stats
    def phrase_ok(d,p):
        for f in ('name','body'):
            pos=defaultdict(set)
            for w,x in zip(d[f],d[f+'_pos']): pos[w].add(x)
            if any(all(x+j in pos[w] for j,w in enumerate(p)) for x in pos[p[0]]): return True
        return False
    hits=[]
    for i,d in enumerate(docs):
        score=0.; any_word=False
        for w in selected:
            for f in ('name','body'):
                count=tf[i][f][w]
                if not count:continue
                any_word=True
                idf=math.log(1+(n-df[f][w]+0.5)/(df[f][w]+0.5))
                score+=idf*count/(count+1.2*(.25+.75*len(d[f])/avg[f]))
        if any_word and all(phrase_ok(d,p) for p in phrases): hits.append((d['path'],score))
    hits.sort(key=lambda x:(-x[1],x[0].encode()))
    return hits[:10]

def agrees(answer, expected):
    have=[(h['path'],h['score']) for h in answer['hits']]
    return [h[0] for h in have]==[h[0] for h in expected] and all(abs(a[1]-b[1])<1e-9 for a,b in zip(have,expected))

def synthetic(args):
    folder=args.work/'files'; after=args.work/'candidate'
    vocab=[f'w{i:03}' for i in range(280)]
    docs={}
    # Decisive late words have small df; early words are common. Empty text documents count in N.
    for i in range(80):
        common=' '.join(vocab[:32]) if i<60 else ''
        extras=' '.join(w for j,w in enumerate(vocab[32:],32) if i==(j%13))
        docs[f'd{i:05}.txt']=common+' '+extras+' padding '*((i%5)+1)
    docs['empty.txt']=''
    # A logarithm-vs-reciprocal discriminator: rarer w031 repeated 2x beats common w030 4x by log,
    # while 1/df makes w030 win. Extra phrase documents alter both dfs; assert actual weights below.
    for i in range(40,60):docs[f'd{i:05}.txt']=docs[f'd{i:05}.txt'].replace('w031','padding')
    docs['d00075.txt']='w033 w034 w035 w036 w030 w031 w030 w031 padding'
    docs['d00076.txt']=' '.join(vocab[:37])+' padding padding'
    docs['d00077.txt']=' '.join(reversed(vocab[:34]))
    write_docs(folder,docs);index(args.candidate,folder,after)
    data=dump(args.candidate,after)
    first=lambda n:' '.join(vocab[:n])
    cases=[('31',first(31)),('32',first(32)),('33',first(33)),
           ('late-repeated','"'+first(31)+'" w038 '+'w031 '*20),
           ('equal-weight-order','"'+first(30)+'" w038 w039 w040'),
           ('name-only-last',first(32)+' d00001'),
           ('several-phrases',first(33)+' "w033 w034" "w035 w036"'),
           ('over32-quoted','"'+first(34)+'"'),
           ('quote-order-overrides-earlier-mention',first(33)+' "'+' '.join(reversed(vocab[:34]))+'"'),
           ('unclosed',first(33)+' "w033 w034'),
           ('log-not-reciprocal','"'+first(30)+'" '+'w030 '*4+'w031 '*2+'w032'),
           ('256th',first(255)+' '+'w255 '*100),('257th',first(256)+' '+'w256 '*100),
           ('absent-tail',first(32)+' absentword'),
           ('quoted-late-repeat',first(33)+' "w030 w031"')]
    # Additional case: a closed earlier phrase followed by an unclosed quote.
    cases.append(('closed-then-unclosed','"w000 w001" '+first(33)+' "w033 w034'))
    qs=[q for _,q in cases]; new=search(args.candidate,after,qs)
    parsed=parse(args.candidate,qs,data,True); failures=[]
    # Check test discriminates the logarithm rule, independently of search output.
    log_index=[name for name,_ in cases].index('log-not-reciprocal')
    chosen=parsed[log_index][0]
    assert 'w031' in chosen and 'w030' not in chosen and 'w032' in chosen,'bad logarithm fixture'
    df=Counter(w for d in data for w in set(d['body']))
    assert 4/df['w030'] > 2/df['w031'],'reciprocal must choose the other word'
    assert df['w038']==df['w039']==df['w040'], 'tie fixture weights differ'
    assert df['d00001']==0 and any('d00001' in d['name'] for d in data), 'filename fixture not telling'
    late=parsed[[n for n,_ in cases].index('late-repeated')][0]
    assert 'w031' in late and 'w038' not in late,'repetition fixture not telling'
    tied=parsed[[n for n,_ in cases].index('equal-weight-order')][0]
    assert 'w038' in tied and 'w039' in tied and 'w040' not in tied,'tie fixture not telling'
    assert 'w255' in parsed[[n for n,_ in cases].index('256th')][0],'256th fixture not telling'
    assert 'w256' not in parsed[[n for n,_ in cases].index('257th')][0],'257th escaped cap'
    for (name,question),(words,phrases),c in zip(cases,parsed,new):
        ok=agrees(c,oracle(data,words,phrases))
        print(f'W10/{name} build2 {"PASS" if ok else "FAIL"} oracle-selected={len(words)}',flush=True)
        if not ok:failures.append(name)
    # W11: changed and removed files carry terms that must no longer affect live rarity.
    history=args.work/'history'; fresh=args.work/'fresh'
    index(args.candidate,folder,history)
    for i in range(35): (folder/f'd{i:05}.txt').unlink()
    for i in range(35,60): docs[f'd{i:05}.txt']='w032 '*3+' w033 w034 '+first(25)
    write_docs(folder,{k:v for k,v in docs.items() if not(k.startswith('d') and int(k[1:6])<35)})
    index(args.candidate,folder,history);index(args.candidate,folder,fresh)
    a=search(args.candidate,history,qs);b=search(args.candidate,fresh,qs)
    history_ok=semantic(a)==semantic(b)
    live_data=dump(args.candidate,fresh)
    live_parsed=parse(args.candidate,qs,live_data,True)
    # Ensure this history actually changes a selection, rather than checking a harmless history.
    assert any(x[0]!=y[0] for x,y in zip(parsed,live_parsed)), 'history fixture did not change selection'
    stale=[d for d in data if d['path'].startswith('d') and int(d['path'][1:6])<60]
    counted_stale=parse(args.candidate,qs,live_data+stale,True)
    assert any(x[0]!=y[0] for x,y in zip(live_parsed,counted_stale)), 'counting stale documents would not change selection'
    oracle_ok=all(agrees(g,oracle(live_data,*p)) for g,p in zip(a,live_parsed))
    print(f'W11 build2 {"PASS" if history_ok and oracle_ok else "FAIL"} history=fresh:{history_ok} live-oracle:{oracle_ok}',flush=True)
    if not history_ok or not oracle_ok:failures.append('W11')
    # Observable effect of cap, not proof of the number of lookups (needs instrumentation).
    cap_q=first(256); tail=cap_q+' '+'w256 '*100+' "w257 w258"'
    cap=search(args.candidate,fresh,[cap_q,tail])
    cap_ok=semantic(cap[0]['hits'])==semantic(cap[1]['hits'])
    print(f'W14/output-cap build2 {"PASS" if cap_ok else "FAIL"}; lookup-count UNVERIFIED',flush=True)
    if not cap_ok:failures.append('W14-output')
    assert not failures,'synthetic scenarios differ from specified live-count oracle: '+','.join(failures)


def unmerged_history(program, work):
    """Keep 90/100 documents live and bound merging to one byte (W11)."""
    work.mkdir()
    folder=work/'files';history=work/'history';fresh=work/'fresh'
    anchors=' '.join(f'anchor{i:03}' for i in range(31))
    docs={f'd{i:03}.txt':anchors+(' red' if i<25 else ' blue' if i<45 else ' padding') for i in range(100)}
    write_docs(folder,docs)
    def bounded_index(where):
        run(program,'index',folder,where,'--helpers','1','--commit-every','1000','--piece-merge-bytes','1')
        run(program,'check',where)
    bounded_index(history)
    q='"'+anchors+'" red blue'
    original=dump(program,history)
    for i in range(10): (folder/f'd{i:03}.txt').unlink()
    bounded_index(history);bounded_index(fresh)
    live=dump(program,fresh)
    selected=parse(program,[q],live,True)[0]
    stale=parse(program,[q],original,True)[0]
    assert selected[0][-1]=='red' and stale[0][-1]=='blue', 'fixture must change chosen 32nd word'
    a=search(program,history,[q])[0];b=search(program,fresh,[q])[0]
    same=semantic(a)==semantic(b)
    expected=oracle(live,*selected)
    good=agrees(a,expected) and agrees(b,expected)
    print(json.dumps(dict(check='W11-unmerged-retired-postings',initial_documents=100,removed=10,live_documents=len(live),fresh_32nd='red',stale_32nd='blue',history_equals_fresh=same,live_oracle=good,pass_=same and good)),flush=True)
    assert same and good, 'W11: retired postings affected the query choice/score'

def main():
    from types import SimpleNamespace
    if len(sys.argv) != 3:
        sys.exit('usage: long_questions.py PROGRAM EMPTY_WORK')
    program=Path(sys.argv[1]).resolve(); work=Path(sys.argv[2]).resolve()
    work.mkdir(exist_ok=True)
    assert not any(work.iterdir()), 'work directory must be empty'
    synthetic_work=work/'synthetic'; synthetic_work.mkdir()
    synthetic(SimpleNamespace(candidate=program, work=synthetic_work))
    unmerged_history(program, work/'unmerged-history')

if __name__=='__main__':main()
