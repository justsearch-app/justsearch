'use strict';
// What two files say differently: what only one of them says, what was changed, and what stands at
// another place. Words count, not lines or pages: a line that ends elsewhere, another length of the
// page or another type of file is no difference. It reads what the views say of themselves and
// touches nothing on the screen; it comes in steps, so that the window goes on between them.
{
const WORDS=1500000,TURN=4000,EDGE=4,DEEP=700,SMALL=600,ALIKE=.15;
const TEXTUAL=['code','json'],SAME=['text','note','plain','plain-note','html','web','mhtml'];
// ---- a file as a row of words
const WORD=/\p{N}+(?:[.,:'’]\p{N}+)+|[\p{L}\p{M}\p{N}_\u00ad\u200b-\u200d]+(?:['’][\p{L}\p{M}\p{N}]+)*|[\p{Sc}%‰§&@=<>×÷±+°☐-☒✓✔✗✘]/gu;
const SIGNS=new RegExp(WORD.source+'|\\S','gu');
const PACKED=/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}]/u;
// "3." or "b)" before a line: some files write it, others only show it.
const NUMBERED=/^(?:\d{1,3}(?:\.\d{1,3})*|\p{L}|[ivxlcIVXLC]{1,6})[.)]?$/u;
const PLAIN=/[\u00ad\u200b-\u200d]/g;
const keyOf=(word,loose)=>{let k=/^[\x20-\x7e]*$/.test(word)?word:word.normalize('NFKC').replace(PLAIN,'').replace(/’/g,"'").replace(/−/g,'-');return loose?k.toLowerCase():k};
// The marks between two words. Quotes and dashes of another shape, bullets and rows of dots don't count.
const marksIn=gap=>gap.replace(/[“”„‟«»]/g,'"').replace(/[‘’‚‛‹›`´]/g,"'").replace(/\.{3,}|…|[^\s.,;:!?()[\]{}"'/]/gu,'');
class Row{
 constructor(){this.n=0;this.room=0;this.grow(4096)}
 grow(room){
  for(const [k,T] of [['id',Int32Array],['part',Int32Array],['from',Int32Array],['to',Int32Array],['after',Int32Array],['edge',Uint8Array],['soft',Uint8Array]]){const next=new T(room);if(this[k])next.set(this[k]);this[k]=next}
  this.room=room;
 }
 add(id,part,from,to,edge,soft){if(this.n===this.room)this.grow(this.room*2);const i=this.n++;this.id[i]=id;this.part[i]=part;this.from[i]=from;this.to[i]=to;this.edge[i]=edge;this.soft[i]=soft;return i}
}
const GAP=2; // `soft` of what stands for a part that was not read
const linesOf=text=>{const all=[];let from=0;for(const line of text.split('\n')){if(/\S/.test(line))all.push([from,from+line.length,line]);from+=line.length+1}return all};
const keyLine=line=>line.replace(/\p{N}+/gu,'#').replace(/\s+/gu,' ').trim().toLowerCase();
const PAGE=/^\W*(?:(?:page|seite|p\.|s\.)\s*#(?:\s*(?:of|von|\/|-|–|\|)\s*#)?|#\s*(?:of|von|\/|\|)\s*#)\W*$/u;
// Lines at the upper and lower edge of page after page: they are said once, and never the number of a
// page. A Word file says itself which of its lines these are (`rim`).
function edges(parts){
 const at=parts.map((p,n)=>{
  if(p.gap)return [];const all=linesOf(p.text),body=p.rim===undefined?null:all.filter(l=>l[0]>=p.rim);
  return (body||(all.length>2*EDGE?[...all.slice(0,EDGE),...all.slice(-EDGE)]:all)).map(l=>({n,from:l[0],to:l[1],line:l[2],key:keyLine(l[2]),own:!!body}));
 });
 const seen=new Map();for(const own of at)for(const k of new Set(own.map(l=>l.key)))seen.set(k,(seen.get(k)||0)+1);
 // A bare number is that of the page where it goes up with the pages.
 const counts=new Map();for(const own of at)for(const l of own)if(/^\W*#\W*$/.test(l.key)){const by=+/\d+/.exec(l.line)?.[0]-l.n;counts.set(by,(counts.get(by)||0)+1)}
 const by=[...counts].sort((x,y)=>y[1]-x[1])[0],up=by&&by[1]>=2&&by[1]>=parts.length*.4?by[0]:null;
 return {at,seen,up};
}
function runningOf(own,other){
 const known=new Set();for(const e of [own,other])if(e)for(const l of e.at.flat())if(l.own)known.add(l.key);
 const skip=new Map(),once=new Map();
 for(const l of own.at.flat()){
  const page=PAGE.test(l.key)||own.up!==null&&/^\W*#\W*$/.test(l.key)&&+/\d+/.exec(l.line)[0]-l.n===own.up;
  if(!page&&!l.own&&!(/\p{L}{2}/u.test(l.key)&&(own.seen.get(l.key)>1||known.has(l.key))))continue;
  const list=skip.get(l.n);if(list)list.push(l);else skip.set(l.n,[l]);
  if(page)continue;const first=once.get(l.key);if(!first)once.set(l.key,l);else if(first.line!==l.line)first.varies=true;
 }
 return {skip,once:[...once.values()]};
}
// `ids`: the same number for the same word in both files.
function* read(said,ids,how,running){
 const row=new Row(),re=how.exact?SIGNS:WORD;let spent=0,last=-1;
 const id=k=>{let n=ids.get(k);if(n===undefined)ids.set(k,n=ids.size+1);return n};
 const note=(i,gap)=>{if(how.loose||how.exact||gap===' '||!gap)return;const all=marksIn(gap);if(all.trim()){const [post]=all.split(/\s/u,1);if(post)row.after[i]=id('\0'+post)}};
 function words(text,n,from,to,edge,bare){
  let end=from,first=true,open=edge;re.lastIndex=0;const own=from||to<text.length?text.slice(from,to):text;
  for(const m of own.matchAll(re)){
   const word=m[0],a=from+m.index,b=a+word.length,gap=text.slice(end,a),turned=gap.includes('\n');
   if(!first)note(last,gap);
   if(!first)open=turned?(how.lines||/[.!?:;]\s*$/u.test(gap)?2:1):/[.!?]\s/u.test(gap)?1:0;
   end=b;if(bare&&/^\p{N}/u.test(word)){first=false;continue}
   if(!how.exact&&PACKED.test(word)){let at=a;for(const c of word){last=row.add(id(keyOf(c,how.loose)),n,at,at+=c.length,open,0);open=0}first=false;continue}
   // A minus belongs to its number.
   const less=/^\p{N}/u.test(word)&&/(?:^|[^\p{L}\p{N}])[-−]$/u.test(text.slice(Math.max(from,a-2),a))&&!/[-−]$/u.test(gap.slice(0,-1));
   const soft=!how.exact&&(open>0)&&NUMBERED.test(word)&&/^[.)](?:\s|$)/u.test(text.slice(b,b+2))?1:0;
   last=row.add(id((less?'-':'')+keyOf(word,how.loose)),n,less?a-1:a,b,open,soft);first=false;
  }
  if(!first)note(last,text.slice(end,to));
 }
 for(let n=0;n<said.parts.length;n++){
  const p=said.parts[n];
  if(p.gap){row.add(id('\0gap'+ids.size),n,0,0,4,GAP);continue}
  const skip=running?.skip.get(n);
  if(skip){let from=0;for(const l of [...skip].sort((a,b)=>a.from-b.from)){if(l.from>from)words(p.text,n,from,l.from,p.edge??1);from=Math.max(from,l.to)}if(from<p.text.length)words(p.text,n,from,p.text.length,1)}
  else words(p.text,n,0,p.text.length,p.edge??3);
  if((spent+=p.text.length)>TURN*8){spent=0;if(row.n>WORDS)return row;yield}
 }
 if(how.once&&running?.once.length){row.add(id('\0once'),said.parts.length-1,said.parts.at(-1).text?.length||0,said.parts.at(-1).text?.length||0,4,GAP);for(const l of running.once)words(said.parts[l.n].text,l.n,l.from,l.to,3,l.varies)}
 return row;
}

// ---- which words are the same ones
// Between two places that say the same there is less to look through: words that both have only once
// come first, several in a row before single ones, then the shortest way from one text to the other.
function* match(a,b,n,m){
 const to=new Int32Array(n).fill(-1),rest=[[0,n,0,m]];let spent=0;
 while(rest.length){
  let [a0,a1,b0,b1]=rest.pop();const from=a0;
  while(a0<a1&&b0<b1&&a[a0]===b[b0])to[a0++]=b0++;
  while(a0<a1&&b0<b1&&a[a1-1]===b[b1-1])to[--a1]=--b1;
  spent+=a0-from+10;if(spent>TURN){spent=0;yield}
  if(a0===a1||b0===b1)continue;
  if(a1-a0+b1-b0>SMALL){
   let found=null;
   for(const k of [6,2,1]){found=yield* pairs(a,b,a0,a1,b0,b1,k);if(found.length)break}
   if(found.length){
    let x=a0,y=b0;for(const [i,j,k] of found){if(i<x||j<y)continue;rest.push([x,i,y,j]);for(let q=0;q<k;q++)to[i+q]=j+q;x=i+k;y=j+k}
    rest.push([x,a1,y,b1]);continue;
   }
  }
  spent+=shortest(a,b,a0,a1,b0,b1,to);
 }
 return to;
}
const rolled=(a,i,k)=>{let h=17;for(let q=0;q<k;q++)h=Math.imul(h^a[i+q],0x01000193)+(h>>>13)|0;return h};
// Words in a row that stand in both once, in the order both have them.
function* pairs(a,b,a0,a1,b0,b1,k){
 const own=[];let spent=0;
 for(const [t,from,end] of [[a,a0,a1],[b,b0,b1]]){const all=new Map();for(let i=from;i+k<=end;i++){const h=rolled(t,i,k);all.set(h,all.has(h)?-1:i);if(++spent>TURN){spent=0;yield}}own.push(all)}
 const found=[];
 for(const [h,i] of own[0]){if(++spent>TURN*2){spent=0;yield}if(i<0)continue;const j=own[1].get(h);if(j===undefined||j<0)continue;let same=true;for(let q=0;q<k&&same;q++)same=a[i+q]===b[j+q];if(same)found.push([i,j,k])}
 return yield* rising(found);
}
// The longest part of a list in which the second place rises with the first.
function* rising(list){
 const ends=[],back=new Int32Array(list.length);
 for(let n=0;n<list.length;n++){if(n%TURN===TURN-1)yield;const j=list[n][1];let x=0,y=ends.length;while(x<y){const q=(x+y)>>1;if(list[ends[q]][1]<j)x=q+1;else y=q}back[n]=x?ends[x-1]:-1;ends[x]=n}
 const out=[];for(let n=ends.at(-1)??-1;n>=0;n=back[n])out.push(list[n]);return out.reverse();
}
function shortest(a,b,a0,a1,b0,b1,to){
 const n=a1-a0,m=b1-b0,most=Math.min(n+m,DEEP),mid=most+1,v=new Int32Array(2*most+3),trace=[];
 for(let d=0;d<=most;d++){
  trace.push(v.slice(mid-d-1,mid+d+2));
  for(let k=-d;k<=d;k+=2){
   let x=k===-d||k!==d&&v[mid+k-1]<v[mid+k+1]?v[mid+k+1]:v[mid+k-1]+1,y=x-k;
   while(x<n&&y<m&&a[a0+x]===b[b0+y]){x++;y++}
   v[mid+k]=x;
   if(x>=n&&y>=m){
    for(let e=d,X=n,Y=m;e>0;e--){
     const w=trace[e],at=q=>w[q+e+1],q=X-Y,down=q===-e||q!==e&&at(q-1)<at(q+1),K=down?q+1:q-1,px=at(K),py=px-K;
     while(X>px&&Y>py&&X>0&&Y>0&&a[a0+X-1]===b[b0+Y-1]&&(down?X>px:X>px+1)){X--;Y--;to[a0+X]=b0+Y}
     X=px;Y=py;
     if(e===1)while(X>0&&Y>0){X--;Y--;to[a0+X]=b0+Y}
    }
    return d*d+n+m;
   }
  }
 }
 return most*most;
}
const hunksOf=(to,n,m)=>{const all=[];let i=0,j=0;while(i<n||j<m){if(i<n&&to[i]===j){i++;j++;continue}const h=[i,i,j,j];while(i<n&&to[i]<0)i++;j=i<n?to[i]:m;h[1]=i;h[3]=j;all.push(h)}return all};

// ---- as a person would tell it
// A new sentence can begin a word earlier or later, by what stands around it: it is told from its beginning.
function* slid(A,B,to){
 const edge=(row,i)=>i>=row.n?4:row.edge[i];let done=0;
 for(const h of hunksOf(to,A.n,B.n)){
  if(++done%1000===0)yield;
  const [i0,i1,j0,j1]=h,ins=i0===i1;if(!ins&&j0!==j1)continue;
  const T=ins?B:A,s=ins?j0:i0,e=ins?j1:i1,own=ins?i0:j0,O=ins?A:B;let best=0,most=edge(T,s)*2+edge(T,e);
  // Matched on the way there, `by` words before or after.
  const paired=(x,y)=>ins?to[x]===y:to[y]===x;
  for(let by=1;by<400&&own-by>=0&&s-by>=0&&paired(own-by,s-by)&&T.id[s-by]===T.id[e-by];by++){const p=edge(T,s-by)*2+edge(T,e-by);if(p>most){most=p;best=-by}}
  for(let by=1;by<400&&own+by-1<O.n&&e+by-1<T.n&&paired(own+by-1,e+by-1)&&T.id[s+by-1]===T.id[e+by-1];by++){const p=edge(T,s+by)*2+edge(T,e+by);if(p>most){most=p;best=by}}
  const put=(x,y)=>{if(ins)to[x]=y;else to[y]=x};
  if(best<0)for(let q=1;q<=-best;q++){if(!ins)to[s-q]=-1;put(own-q,e-q)}
  else for(let q=0;q<best;q++){if(!ins)to[e+q]=-1;put(own+q,s+q)}
 }
}
// A few words that are the same by chance between two larger changes belong to one change, unless they
// are a line of their own in both.
function* calmer(A,B,to){
 let p=null,done=0;const size=h=>Math.max(h[1]-h[0],h[3]-h[2]);
 const whole=(row,i,j)=>{for(let q=i;q<=j&&q<row.n;q++)if(row.edge[q]>=3)return false;return true};
 for(const h of hunksOf(to,A.n,B.n)){
  if(++done%2000===0)yield;const r=p?h[0]-p[1]:0;
  if(p&&r<=4&&r<=Math.min(size(p),size(h))&&size(p)+size(h)>2&&(whole(A,p[1],h[0])||whole(B,p[3],h[2]))){for(let i=p[1];i<h[0];i++)to[i]=-1;p=[p[0],h[1],p[2],h[3]]}else p=h;
 }
}
// What is gone here and new there, word for word: it only moved.
const MOVED=8,ALONE=4;
function* moves(A,B,hunks){
 const at=new Map(),k=ALONE;let spent=0;
 const each=function*(x,row,fn){for(const h of hunks)for(let i=h[x];i+k<=h[x+1];i++){fn(rolled(row.id,i,k),i);if(++spent>TURN){spent=0;yield}}};
 yield* each(2,B,(h,i)=>at.set(h,at.has(h)?-1:i));
 const seen=new Map();yield* each(0,A,h=>seen.set(h,(seen.get(h)||0)+1));
 const inside=(x,i)=>{let a=0,b=hunks.length-1;while(a<b){const q=(a+b+1)>>1;if(hunks[q][x]<=i)a=q;else b=q-1}return hunks[a]};
 const out=[];
 for(const h of hunks)for(let i=h[0];i+k<=h[1];){
  const key=rolled(A.id,i,k),j=seen.get(key)===1?at.get(key):undefined;if(j===undefined||j<0){i++;continue}
  const g=inside(2,j);let x=i,y=j,e=0;while(x>h[0]&&y>g[2]&&A.id[x-1]===B.id[y-1]){x--;y--}
  while(x+e<h[1]&&y+e<g[3]&&A.id[x+e]===B.id[y+e])e++;
  const own=A.edge[x]>=2&&(x+e>=A.n||A.edge[x+e]>=2);
  if(e>=MOVED||e>=ALONE&&own){out.push([x,x+e,y,y+e]);i=x+e}else i++;
  if(++spent>TURN){spent=0;yield}
 }
 return out;
}
const without=(from,end,taken)=>{const out=[];for(const [a,b] of taken){if(b<=from||a>=end)continue;if(a>from)out.push([from,a]);from=Math.max(from,b)}if(from<end)out.push([from,end]);return out};
// Where words of a file stand: one stretch for each of its parts.
function places(row,i,j){
 const out=[];for(;i<j;i++){if(row.soft[i]===GAP)continue;const p=out.at(-1);if(p&&p.part===row.part[i]&&row.from[i]>=p.to)p.to=row.to[i];else out.push({part:row.part[i],from:row.from[i],to:row.to[i]})}
 return out;
}
// The place of what only the other one says: behind the word before when it goes on there, else before the next.
const point=(row,i,starts)=>{const last=i>=row.n||row.soft[i]===GAP||i>0&&(row.edge[i]===0||row.edge[i]>starts),q=last?i-1:i;if(q<0||!row.n)return [];const at=last?row.to[q]:row.from[q];return [{part:row.part[q],from:at,to:at}]};

function* words(one,two){
 const kinds=[one.kind,two.kind],like=k=>SAME.includes(k)?'text':k,loose=like(kinds[0])!==like(kinds[1])||!!(one.rough||two.rough);
 const exact=kinds.every(k=>TEXTUAL.includes(k)),ids=new Map(),paged=[one,two].map(s=>s.pages?edges(s.parts):null);
 const run=paged.map((e,n)=>e&&runningOf(e,paged[1-n]));
 // A file without pages has no such lines, or has them in its text.
 const once=!!(run[0]?.once.length&&run[1]?.once.length);
 const A=yield* read(one,ids,{loose,exact,once,lines:!one.pages},run[0]),B=yield* read(two,ids,{loose,exact,once,lines:!two.pages},run[1]);
 if(A.n>WORDS||B.n>WORDS)return {state:'long'};
 const real=row=>{let c=0;for(let i=0;i<row.n;i++)if(row.soft[i]!==GAP)c++;return c},[an,bn]=[real(A),real(B)],part=!!(one.cut||two.cut);
 if(!an||!bn)return {state:'none',part,empty:[!an,!bn]};
 yield;
 const to=yield* match(A.id,B.id,A.n,B.n);yield;yield* slid(A,B,to);yield;yield* calmer(A,B,to);yield;
 const hunks=hunksOf(to,A.n,B.n),taken=yield* moves(A,B,hunks);let same=0;for(let i=0;i<A.n;i++)if(to[i]>=0&&A.soft[i]!==GAP)same++;
 const moved=taken.reduce((s,t)=>s+t[1]-t[0],0);
 const across={from:[],to:[],long:[]};for(let i=0;i<A.n;i++)if(to[i]>=0){const k=across.from.length-1;if(k>=0&&across.from[k]+across.long[k]===i&&across.to[k]+across.long[k]===to[i])across.long[k]++;else{across.from.push(i);across.to.push(to[i]);across.long.push(1)}}
 const map={A,B,runs:across};
 if((same+moved)/Math.min(an,bn)<ALIKE&&Math.min(an,bn)>=3)return {state:'apart',part,map};
 // ---- the differences in the order of the first file
 const all=[],inA=taken.map(t=>[t[0],t[1]]).sort((x,y)=>x[0]-y[0]),inB=taken.map(t=>[t[2],t[3]]).sort((x,y)=>x[0]-y[0]);
 const gap=(row,i,j)=>{for(;i<j;i++)if(row.soft[i]===GAP)return true;return false},bare=(row,i,j)=>{while(i<j&&row.soft[i])i++;while(j>i&&row.soft[j-1])j--;return [i,j]},numbered=(row,i,j)=>{for(;i<j;i++)if(row.soft[i]===1)return true;return false};
 const add=(i0,i1,j0,j1)=>{
  const unread=[gap(A,i0,i1),gap(B,j0,j1)];
  // What was not read of one file is no difference to the other.
  if(unread[0]){j1=j0;while(i0<i1&&A.soft[i1-1]===GAP)i1--}if(unread[1]){i1=i0;while(j0<j1&&B.soft[j1-1]===GAP)j1--}
  if(!numbered(B,j0,j1))[i0,i1]=bare(A,i0,i1);if(!numbered(A,i0,i1))[j0,j1]=bare(B,j0,j1);
  if(i0===i1&&j0===j1)return;all.push({kind:i0===i1||j0===j1?'only':'changed',i:[i0,i1],j:[j0,j1]});
 };
 let taking=0,done=0;
 for(const h of hunks){
  if(++done%500===0)yield;
  while(taking<inA.length&&inA[taking][1]<=h[0])taking++;
  const l=inA.length?without(h[0],h[1],inA.slice(taking,taking+200)):[[h[0],h[1]]],r=inB.length?without(h[2],h[3],inB.filter(t=>t[1]>h[2]&&t[0]<h[3])):[[h[2],h[3]]],x=l.filter(p=>p[0]<p[1]),y=r.filter(p=>p[0]<p[1]);
  if(x.length<=1&&y.length<=1){const p=x[0]||[h[0],h[0]],q=y[0]||[h[2],h[2]];if(x.length||y.length)add(...p,...q)}
  else{for(const p of x)add(...p,h[2],h[2]);for(const q of y)add(h[0],h[0],...q)}
 }
 for(const [i0,i1,j0,j1] of taken)all.push({kind:'moved',i:[i0,i1],j:[j0,j1]});
 // Between the same words other marks: "ten, then" and "ten; then".
 if(!loose&&!exact)for(let i=0;i<A.n;i++){if(i%TURN===0&&i)yield;const j=to[i];if(j>=0&&A.after[i]!==B.after[j]&&(i+1>=A.n||to[i+1]===j+1))all.push({kind:'changed',i:[i,i+1],j:[j,j+1],mark:true})}
 all.sort((x,y)=>x.i[0]-y.i[0]||x.j[0]-y.j[0]);
 // Changes a few words apart are one step for the person.
 let n=0,last=null;const near=(row,x,y)=>y>=x&&y-x<=3&&(()=>{for(let q=x;q<=y&&q<row.n;q++)if(row.edge[q]>=3)return false;return true})();
 for(const d of all){if(!(last&&d.kind!=='moved'&&last.kind!=='moved'&&near(A,last.i[1],d.i[0])&&near(B,last.j[1],d.j[0])))n++;d.n=n;last=d}
 const marks=[[],[]];
 const wide=(list,row,i)=>{const p=row.part[i],text=(row===A?one:two).parts[p].text;list[0].to+=marksWide(text,row.to[i]);return list};
 for(const d of all)for(const [x,row,at,far,first] of [[0,A,d.i,B,d.j[0]],[1,B,d.j,A,d.i[0]]]){const here=at[0]<at[1]?places(row,...at):point(row,at[0],far.edge[first]);if(d.mark)wide(here,row,at[0]);for(const p of here)marks[x].push({...p,n:d.n,kind:at[0]<at[1]?d.kind:'absent'})}
 return {state:n?'differ':'same',count:n,part,marks,map};
}
const marksWide=(text,from)=>/^[^\s\p{L}\p{N}]{0,3}/u.exec(text.slice(from,from+3))[0].length;

// ---- the matching place in the other file
// A place is a part and how many letters into it, with fractions, so that scrolling is smooth.
const least=(n,at,want)=>{let a=0,b=n;while(a<b){const q=(a+b)>>1;if(at(q)<want)a=q+1;else b=q}return a};
function wordAt(row,{part,at}){
 let i=least(row.n,q=>row.part[q],part);const end=least(row.n,q=>row.part[q],part+1);if(i===end)return i;
 let a=i,b=end-1;while(a<b){const q=(a+b+1)>>1;if(row.from[q]<=at)a=q;else b=q-1}
 const next=a+1<end?row.from[a+1]:row.to[a]+1;return a+Math.max(0,Math.min(.999,(at-row.from[a])/Math.max(1,next-row.from[a])));
}
function placeAt(row,w){
 if(!row.n)return null;w=Math.max(0,Math.min(row.n-.001,w));const i=Math.floor(w),next=i+1<row.n&&row.part[i+1]===row.part[i]?row.from[i+1]:row.to[i]+1;
 return {part:row.part[i],at:row.from[i]+(w-i)*Math.max(0,next-row.from[i])};
}
function other(map,side,place){
 const [own,far]=side?[map.B,map.A]:[map.A,map.B],[x,y]=side?[map.runs.to,map.runs.from]:[map.runs.from,map.runs.to],long=map.runs.long,w=wordAt(own,place);
 if(!x.length)return null;let a=0,b=x.length-1;while(a<b){const q=(a+b+1)>>1;if(x[q]<=w)a=q;else b=q-1}
 if(x[a]>w)return placeAt(far,y[a]*w/Math.max(1,x[a]));
 const into=w-x[a];if(into<=long[a])return placeAt(far,y[a]+into);
 // Between two places that are the same, as far along as here.
 const [p,q]=[x[a]+long[a],y[a]+long[a]],[P,Q]=a+1<x.length?[x[a+1],y[a+1]]:[own.n,far.n];
 return placeAt(far,q+(w-p)/Math.max(1,P-p)*(Q-q));
}
// Where a stretch of one text stands in another reading of the same text, such as the page as it is drawn.
function reread(text,again,list){
 if(text===again)return list;
 const run=g=>{for(;;){const {done,value}=g.next();if(done)return value}},ids=new Map(),how={loose:true,exact:false};
 const [a,b]=[text,again].map(t=>run(read({parts:[{text:t}]},ids,how,null))),to=run(match(a.id,b.id,a.n,b.n)),out=[];
 for(const d of list){
  const i=least(a.n,q=>a.to[q],d.from+1),end=d.to>d.from?least(a.n,q=>a.from[q],d.to):i;
  if(d.to===d.from){let q=Math.min(i,a.n-1);while(q>=0&&to[q]<0)q--;if(q>=0){const at=q===i?b.from[to[q]]:b.to[to[q]];out.push({...d,from:at,to:at})}continue}
  let own=null;for(let q=i;q<end;q++){if(to[q]<0)continue;if(own&&to[q]===own.last+1){own.d.to=b.to[to[q]];own.last++}else{own={d:{...d,from:b.from[to[q]],to:b.to[to[q]]},last:to[q]};out.push(own.d)}}
 }
 return out;
}

// ---- two tables: by rows, columns and cells, so that a new row or column moves nothing else
const CELLS=1500000,COMMON=8,SHARE=1/3;
const amount=t=>/^[-−]?\d+(?:\.\d+)?$/.test(t)?String(+t.replace('−','-')):t;
function* rowsOf(sheet,ids,said,loose){
 const all=[];let spent=0;
 for(const r of sheet.numbers){
  if(sheet.gap===r)continue;const own=[];
  for(const c of sheet.rows.get(r)){const t=said.value(c).replace(/\s+/gu,' ').trim();if(!t)continue;const k=loose?amount(t):t;let id=ids.get(k);if(id===undefined)ids.set(k,id=ids.size+1);own.push([c[0],id])}
  if(own.length)all.push({r,cells:own});
  if((spent+=own.length+1)>TURN){spent=0;yield}
 }
 return all;
}
// Which row is which: the same ones first, then those that share what few others say, then by their order.
function* rowPairs(A,B){
 const ids=new Map(),key=row=>{const k=row.cells.map(c=>c[1]).join();let id=ids.get(k);if(id===undefined)ids.set(k,id=ids.size+1);return id},a=Int32Array.from(A,key);yield;const b=Int32Array.from(B,key);yield;
 const to=yield* match(a,b,a.length,b.length),back=new Int32Array(b.length).fill(-1);to.forEach((j,i)=>{if(j>=0)back[j]=i});let spent=0;
 const by=new Map();for(let j=0;j<B.length;j++){if(back[j]>=0)continue;for(const [,id] of B[j].cells){const l=by.get(id);if(!l)by.set(id,[j]);else if(l.length<=COMMON&&l.at(-1)!==j)l.push(j)}if(++spent>TURN){spent=0;yield}}
 const found=[];
 for(let i=0;i<A.length;i++){
  if(to[i]>=0)continue;const score=new Map(),alike=new Map();
  for(const id of new Set(A[i].cells.map(c=>c[1]))){const l=by.get(id);if(!l||l.length>COMMON)continue;for(const j of l){score.set(j,(score.get(j)||0)+1/l.length);alike.set(j,(alike.get(j)||0)+1)}}
  for(const [j,n] of score)if(alike.get(j)>=Math.max(A[i].cells.length,B[j].cells.length)*SHARE)found.push([n,i,j]);
  if(++spent>TURN/8){spent=0;yield}
 }
 found.sort((x,y)=>y[0]-x[0]||Math.abs(x[1]-x[2])-Math.abs(y[1]-y[2]));
 for(const [,i,j] of found)if(to[i]<0&&back[j]<0){to[i]=j;back[j]=i}
 yield;
 // As many rows left here as there between the same neighbours: they are the changed ones.
 const main=yield* rising([...to].flatMap((j,i)=>j<0?[]:[[i,j]]));let x=0,y=0;
 for(const [i,j] of [...main,[A.length,B.length]]){
  const l=[],k=[];for(;x<i;x++)if(to[x]<0)l.push(x);for(;y<j;y++)if(back[y]<0)k.push(y);
  if(l.length===k.length)l.forEach((q,n)=>{to[q]=k[n];back[k[n]]=q});x=i+1;y=j+1;
 }
 return {to,back};
}
// Which column is which, by the rows that are the same.
function* columnPairs(A,B,to,wide){
 const votes=new Map(),step=Math.max(1,Math.floor(A.length/3000));let spent=0;
 for(let i=0;i<A.length;i+=step){
  if(to[i]<0)continue;const own=B[to[i]].cells;
  for(const [c,id] of A[i].cells)for(const [d,other] of own)if(id===other){const k=c*16385+d;votes.set(k,(votes.get(k)||0)+1+(c===d?.01:0))}
  if((spent+=A[i].cells.length*own.length)>TURN*4){spent=0;yield}
 }
 const map=new Map(),taken=new Set();
 for(const [k] of [...votes].sort((x,y)=>y[1]-x[1])){const c=Math.floor(k/16385),d=k%16385;if(!map.has(c)&&!taken.has(d)){map.set(c,d);taken.add(d)}}
 // One in which every cell was changed stands beside the same neighbour as before.
 for(let c=1;c<=wide[0];c++)if(!map.has(c)){const d=c===1?1:(map.get(c-1)??-9)+1;if(d>0&&!taken.has(d)&&(d<=wide[1]||c>wide[1])){map.set(c,d);taken.add(d)}}
 return map;
}
function* tables(one,two){
 const loose=one.kind!==two.kind,ids=new Map(),left=[...two.sheets.keys()],pairs=[],count=s=>s.sheets.reduce((n,x)=>n+[...x.rows.values()].reduce((m,r)=>m+r.length,0),0);
 if(count(one)>CELLS||count(two)>CELLS)return {state:'long'};
 const name=s=>(s.name||'').trim().toLowerCase(),take=fn=>{const k=left.findIndex(fn);return k<0?-1:left.splice(k,1)[0]};
 for(const [n,s] of one.sheets.entries())pairs.push([n,take(m=>name(two.sheets[m])===name(s)&&!!two.sheets[m].notes===!!s.notes)]);
 for(const p of pairs)if(p[1]<0)p[1]=take(m=>!!two.sheets[m].notes===!!one.sheets[p[0]].notes);
 for(const m of left)pairs.push([-1,m]);
 const marks=[[],[]],lines=[],part=!!(one.cut||two.cut);let n=0,same=0,few=[0,0],order=false;
 const mark=(side,s,r1,r2,c1,c2,kind)=>marks[side].push({sheet:s,r1,r2,c1,c2,n,kind});
 for(const [x,y] of pairs){
  const [s,t]=[one.sheets[x],two.sheets[y]],A=s?yield* rowsOf(s,ids,one,loose):[],B=t?yield* rowsOf(t,ids,two,loose):[];few[0]+=A.length;few[1]+=B.length;
  if(!s||!t){const own=s?A:B;if(own.length){n++;mark(s?0:1,s?x:y,own[0].r,own.at(-1).r,1,(s||t).last[1],'only')}continue}
  const {to,back}=yield* rowPairs(A,B),wide=[s.last[1],t.last[1]],columns=yield* columnPairs(A,B,to,wide),main=yield* rising([...to].flatMap((j,i)=>j<0?[]:[[i,j]])),kept=new Set(main.map(p=>p[0]));
  const paired=[...to].reduce((k,j)=>k+(j>=0),0),away=paired-main.length,many=away>Math.max(20,paired*.3);same+=paired;if(many)order=true;
  lines.push({x,y,A,B,main,columns});
  // A new column is one difference, not one in every row.
  const far=new Set(columns.values()),news=new Set(),gone=new Set();for(const row of A)for(const [c] of row.cells)if(!columns.has(c))gone.add(c);for(const row of B)for(const [c] of row.cells)if(!far.has(c))news.add(c);
  yield;const out=[],after=j=>j<B.length?B[j].r:(B.at(-1)?.r||0)+1,before=i=>i<A.length?A[i].r:(A.at(-1)?.r||0)+1;
  const single=[...columns].filter(([,d])=>d).sort((p,q)=>p[0]-q[0]);
  for(const c of [...gone].sort((p,q)=>p-q))out.push({at:0,own:[[0,x,A[0].r,A.at(-1).r,c,c,'only']]});for(const c of [...news].sort((p,q)=>p-q))out.push({at:0,own:[[1,y,B[0].r,B.at(-1).r,c,c,'only']]});
  // Between which rows of the other file one stands that only this one has.
  const spot=new Map(main);let near=0,beside=null,spent=0;
  for(let i=0;i<A.length;i++){
   if(++spent>TURN/4){spent=0;yield}
   if(kept.has(i))near=spot.get(i)+1;const j=to[i];
   if(j<0){if(part&&two.cut&&near>=B.length)continue;if(beside&&beside.end===i){beside.end++;beside.own[0][3]=A[i].r}else out.push(beside={at:i,end:i+1,own:[[0,x,A[i].r,A[i].r,1,wide[0],'only'],[1,y,after(near),after(near),1,wide[1],'absent']]});continue}
   if(!kept.has(i)&&!many){const last=out.at(-1);if(last?.moved===i-1&&to[i-1]===j-1){last.moved=i;last.own[0][3]=A[i].r;last.own[1][3]=B[j].r}else out.push({at:i,moved:i,own:[[0,x,A[i].r,A[i].r,1,wide[0],'moved'],[1,y,B[j].r,B[j].r,1,wide[1],'moved']]})}
   const l=new Map(A[i].cells),r=new Map(B[j].cells);let last=null;
   for(const [c,d] of single){
    if(l.get(c)===r.get(d))continue;
    // What was changed in one row is one difference, however many cells it is.
    if(!last)out.push(last={at:i,own:[]});
    if(last.c===c-1&&last.d===d-1){last.own.at(-2)[5]=c;last.own.at(-1)[5]=d}else last.own.push([0,x,A[i].r,A[i].r,c,c,'changed'],[1,y,B[j].r,B[j].r,d,d,'changed']);
    last.c=c;last.d=d;
   }
  }
  near=0;beside=null;const rowsHere=new Map(main.map(([i,j])=>[j,i]));
  for(let j=0;j<B.length;j++){
   if(rowsHere.has(j))near=rowsHere.get(j)+1;if(back[j]>=0)continue;if(part&&one.cut&&near>=A.length)continue;
   if(beside&&beside.end===j){beside.end++;beside.own[0][3]=B[j].r}else out.push(beside={at:near-.5,end:j+1,own:[[1,y,B[j].r,B[j].r,1,wide[1],'only'],[0,x,before(near),before(near),1,wide[0],'absent']]});
  }
  out.sort((p,q)=>p.at-q.at);for(const d of out){n++;for(const m of d.own)mark(...m)}
 }
 const map={table:true,lines};
 if(!few[0]||!few[1])return {state:'none',part,empty:few.map(k=>!k)};
 if(same/Math.min(...few)<ALIKE&&Math.min(...few)>=3)return {state:'apart',part,map};
 return {state:n?'differ':'same',count:n,part,order,marks,map};
}
// The row that is the same in the other table, and how far down it.
function row(map,side,{sheet,r,share,c}){
 const l=map.lines.find(l=>(side?l.y:l.x)===sheet);if(!l||!l.main.length)return null;
 const own=side?l.B:l.A,far=side?l.A:l.B,at=p=>own[p[side]].r;let a=0,b=l.main.length-1;while(a<b){const q=(a+b+1)>>1;if(at(l.main[q])<=r)a=q;else b=q-1}
 const p=l.main[a],by=r-at(p),next=l.main[a+1],most=next?far[next[1-side]].r-far[p[1-side]].r-1:Infinity;let column=c;for(const [x,y] of l.columns)if((side?y:x)===c)column=side?x:y;
 return {sheet:side?l.x:l.y,r:Math.max(1,far[p[1-side]].r+(by<0?by:Math.min(by,most))),share:by>most?1:share,c:column};
}
// A table beside a text: its cells one after the other.
const cells=said=>{const parts=[];said.sheets.forEach((s,n)=>{if(s.notes)return;for(const r of s.numbers){if(s.gap===r){parts.push({text:'',gap:true});continue}let edge=4;for(const c of s.rows.get(r)){const text=said.value(c);if(text)parts.push({text,edge,cell:[n,r,c[0]]});edge=3}}});return {...said,parts,sheets:null}};
function* compare(one,two){return yield* one.sheets&&two.sheets?tables(one,two):words(...[one,two].map(s=>s.sheets?cells(s):s))}
FileView.differ={compare,other:(map,side,place)=>map.table?row(map,side,place):other(map,side,place),reread,cells};
}
