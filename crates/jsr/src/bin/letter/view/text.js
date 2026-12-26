'use strict';
// Files without pages, shown as documents: web pages, notes, plain text and code. The native
// side sends a flat list of blocks (jsr_office::form); this builds elements from them with
// textContent only. No address, style, id or class of the file ever arrives here.
{
// A mailbox is shown as one mail: the one that was found, else its first. Its place in the file
// is that mail's first line.
const MAILBOX=['mbox','pst'],lineOf=at=>Number.isInteger(at?.line)&&at.line>=1?{line:at.line}:{};
const {MATCHES,shown,next,make,clamp,send,teller,asks,placed,pattern,found,limits,byPart,nowOf,marked}=FileView.kit;
const LEAST=.5,MOST=4;
const PLACE=placed('text',['line'],LEAST,MOST),{sound}=PLACE;
const slideOf=block=>block[0]==='h'&&block[1]===6?+(/^Slide (\d+)$/.exec(wordsOf(block[4]))?.[1]||0):0;
// A photo from a slide, or the cover a letter was saved with; never the slide or letter as laid out.
// Of a mail or an archive it is called what the file calls it; its name stands above it already.
function figure({page,image},kind,own){
 const node=make('figure','fvBeside'),img=make('img');
 if(own&&!image){node.append(make('figcaption','',own.apart?t('{file} can’t be shown here',{file:own.name}):t('Can’t be shown here')));return node}
 const name=own?own.page>1?t('{file}, page {n}',{file:own.name,n:own.page}):own.name:kind==='cover'?t('Saved cover'):t('Picture on slide {n}',{n:page});
 img.alt=name;img.width=image.width;img.height=image.height;img.draggable=false;img.src='data:image/png;base64,'+image.png;
 if(own){node.classList.add('fvInside');node.append(img,...(own.apart||own.page>1?[make('figcaption','',own.apart?name:t('Page {n}',{n:own.page}))]:[]));return node}
 node.append(img,make('figcaption','',kind==='cover'?name:(image.color?name:t('Picture on slide {n} in grey',{n:page}))+'. '+t('Other slide contents are not shown.')));return node;
}
const styles=[[1,'strong'],[2,'em'],[4,'code'],[8,'span','fvLink'],[16,'s'],[32,'span','fvPicture']];
const wordsOf=spans=>spans.map(s=>s[0]).join('');
// A long line comes as several blocks: each but the last says that it goes on.
const goesOn=block=>!!(block?.[4]?.at(-1)?.[1]&64);

// What words stand in for their emphasis.
const dressed=style=>style&&(into=>{for(const [bit,tag,cls] of styles)if(style&bit){const n=make(tag,cls);into.append(n);into=n}return into});

// One block as an element; `mark` finds the matches in its words and is told their elements.
function build([kind,more,level,quote,spans],mark){
 let node;
 const say=(parent,spans)=>{const {hits,put,others,here}=mark(wordsOf(spans),spans);marked(parent,spans.map(([text,style])=>[text,dressed(style)]),{hits,put,others,here});return hits.length+(others?.length||0)};
 if(kind==='hr')node=make('hr');
 else if(kind==='table'){
  node=make('div','fvTable');const table=make('table');node.append(table);
  // The parts of a long table stand below each other as one.
  if(more?.wide?.length){
   table.className='fvLong';const g=make('colgroup');let all=0;for(const w of more.wide){const c=make('col');c.style.width=w*.62+1.4+'em';all+=w*.62+1.4;g.append(c)}
   table.style.width=all+'em';table.append(g);
  }
  const across=Math.max(0,...(more?.rows||[]).map(r=>r.length));
  (more?.rows||[]).forEach((row,n)=>{const tr=make('tr');table.append(tr);
   for(let i=0;i<across;i++){const cell=row[i]||[],c=make(more.head&&n===0?'th':'td',/^[-+(]?[\p{Sc}\s]*\d[\d.,'\s]*[)%\p{Sc}\s]*$/u.test(wordsOf(cell))?'fvNumber':'');c.dir='auto';say(c,cell);tr.append(c)}});
 }else if(kind==='hidden'){
  // Words the file hides from its reader are named as such, and only when they matter.
  node=make('details','fvHidden');node.append(make('summary','',t('Hidden in the file')));const p=make('p');p.dir='auto';node.append(p);node.hidden=!say(p,spans);
 }else{
  const tag=kind==='h'?'h'+clamp(more||1,1,6):kind==='code'||kind==='plain'?'pre':kind==='li'?'div':'p';
  node=make(tag,kind==='li'?'fvItem':kind==='gap'?'fvCut':kind==='title'?'fvTitle':kind==='plain'?'fvPlain':kind==='code'?'fvCode':'');node.dir='auto';
  if(kind==='li'){node.setAttribute('role','listitem');node.dataset.sign=Number.isInteger(more)?more+'.':'•'}
  say(node,spans);
 }
 if(level)node.style.marginInlineStart=level*1.7+'em';
 if(!quote)return node;
 const q=make('blockquote');q.append(node);return q;
}

// Where the passage the search found stands. The answer brings several lines, with those
// around them: the one with the most of the searched words leads. When none is found as it was
// read (a note writes its links longer than it shows them), the block with most of them does.
const bare=new WeakMap(),letters=t=>t.toLowerCase().replace(/[^\p{L}\p{N}]+/gu,'');
const blockWords=block=>block[0]==='table'?wordsOf((block[1]?.rows||[]).flat(2)):wordsOf(block[4]);
const holds=(block,want)=>{let text=bare.get(block);if(text===undefined){text=letters(blockWords(block));bare.set(block,text)}return text.includes(want)};
// The saved text of a mail ends its sender's line with a dot and "2025-08-03". Shown as people write a
// day; for the place the search found the line stays what it was.
const SENT=/ \u00b7 (\d{4}-\d\d-\d\d)$/;
const sentOn=block=>{
 const text=blockWords(block),spans=block[4],day=text.startsWith('From: ')&&SENT.exec(spans?.at(-1)?.[0]||'')?.[1];if(!day)return block;
 const shown=[...block.slice(0,4),[...spans.slice(0,-1),[spans.at(-1)[0].replace(SENT,', '+(mailDay(day)||day)),...spans.at(-1).slice(1)]],...block.slice(5)];
 bare.set(shown,letters(text));return shown;
};
const dated=(blocks,kind,mail)=>mail||kind==='mail'||kind==='msg'?blocks.map(sentOn):blocks;
const several=(text,re)=>new Set(found(text,re).map(([a,b])=>text.slice(a,b).toLocaleLowerCase())).size;
// In a log or a list many lines begin alike: the letters around the first searched word tell which.
const core=(l,all,re)=>{const at=found(l,re)[0]?.[0]||0,from=Math.max(0,Math.min(letters(l.slice(0,at)).length-25,all.length-60));return all.slice(from,from+60)};
const wanted=(lines,re)=>{
 const best=(lines||[]).map(l=>String(l||'')).map(l=>[letters(l),several(l,re),l]).filter(w=>w[0].length>=8).sort((a,b)=>b[1]-a[1]);
 return Object.assign(best.map(w=>w[0]),{core:best.length?core(best[0][2],best[0][0],re):''});
};
function passage(blocks,want,re,done){
 if(!want.length)return -1;
 let i=blocks.findIndex(b=>holds(b,want.core));if(i>=0||!done)return i;
 i=blocks.findIndex(b=>holds(b,want[0].slice(0,60)));if(i>=0)return i;
 // A line of the search can reach over a heading and what follows it.
 let best=-1,most=0;
 for(const within of [true,false]){
  blocks.forEach((b,i)=>{if(within&&!(holds(b,'')&&bare.get(b).length>3&&want[0].includes(bare.get(b))))return;const n=re?several(blockWords(b),re):+within;if(n>most){best=i;most=n}});
  if(best>=0)return best;
 }
 return best;
}

// In a block of many lines, where the found one begins.
function lineIn(block,want){
 if(want.length&&(block[0]==='code'||block[0]==='plain'))for(const part of [want.core,want[0].slice(0,60)]){
  let from=0;for(const line of blockWords(block).split('\n')){if(letters(line).includes(part))return from;from+=line.length+1}
 }
 return 0;
}

// Roughly how high a block stands, in the letter size of the sheet, before it is laid out.
const rows=(text,wide)=>{let n=0,from=0;for(;;){const end=text.indexOf('\n',from);n+=Math.max(1,Math.ceil(((end<0?text.length:end)-from)/wide));if(end<0)return n;from=end+1}};
function guess(block,wide){
 const [kind,more]=block;
 if(kind==='table')return (more?.rows||[]).length*2.15+1.5;
 if(kind==='hr')return 2.9;
 const lines=rows(wordsOf(block[4]),wide);
 return kind==='plain'?lines*1.55:kind==='code'?lines*1.43+(wide>150?0:2):kind==='h'?lines*2+1.5:kind==='li'?lines*1.55+.3:lines*1.55+.75;
}
const CHUNK=60,WHOLE=3e5,SHEET=700;

Object.assign(FileView.kit,{wanted,letters});
FileView.kit.text=function(host,file,on={}){
 let heard=null;const sheet=make('article','fvDoc'),{v,say,root,scroll,bar,note,id,link,unlink,told,moved,jump,counted,field,show,api,begin}=FileView.kit.life(host,file,on,' fvText',sheet,{
   start,receive,empty,place,put:to=>put(to),marks,counter,tells,differ:other1,zoom,choose,dress:scale,
   waits:()=>!v.ready&&!v.blocks.length&&v.level!=='off',stands:()=>v.blocks.length>0&&!!v.landed,ends(){aside.close();watch.disconnect();heard?.close()},off(){heard?.close()},keys:ev=>heard?.keys(ev),
   // For whoever keeps it: of a mailbox, which mail it is.
   told:at=>v.mail?{...at,line:v.mail.line,top:0}:at,
   after:([i],k,at)=>i>=at.line||i===at.line-1&&y(els(k)[0])>=scroll.scrollTop,
   acts:{all:()=>getSelection()?.selectAllChildren(sheet),live:()=>v.level==='live'&&!attached.view(),leaf,list:()=>aside.open(),end:()=>{for(let n=0;n<3;n++){scroll.scrollTop=scroll.scrollHeight;near()}}},
  },{blocks:[],chunks:[],marks:new Map(),beside:null,inside:null,pdfs:null,locked:null,files:null,photos:new Map(),asked:new Set(),zoom:1,size:0,done:false,now:0,parts:null});

 // ---- blocks: all of them are known, those near the visible part are built
 // Each picture belongs under the heading that names it, several of one name in their order; what no heading
 // names stands below. The first heading of a mail is its subject.
 function named(){
  const names=new Map(),free=new Map(v.inside.map(p=>[p,p.at=0]));
  v.blocks.forEach((block,i)=>{
   if(block[0]!=='h'||!i&&v.kind!=='zip')return;
   const name=wordsOf(block[4]).trim(),n=(names.get(name)||0)+1;names.set(name,n);
   for(const p of free.keys())if(p.name===(n>1?name+' ('+n+')':name)){p.at=i+1;free.delete(p)}
  });
  for(const p of free.keys())p.apart=true;
  // Its PDFs, and what is locked, each in their order.
  for(const list of [v.pdfs,v.locked]){
   let from=v.kind==='zip'?0:1;
   for(const p of list){const i=v.blocks.findIndex((b,i)=>i>=from&&b[0]==='h'&&wordsOf(b[4]).trim()===p.name);p.at=i+1;if(i>=0)from=i+1}
  }
 }
 const attached=FileView.kit.attached(root,file,on),opener=p=>attached.button(p,()=>v.mail&&{line:v.mail.line,...(v.mail.print?{mail:v.mail.print}:{})});
 function inside(list,pdfs=[],locked=[]){
  v.inside=list.map(([name,page],n)=>({n:n+1,name,page}));[v.pdfs,v.locked]=[pdfs,locked].map(all=>all.map((name,n)=>({n:n+1,name})));named();
  for(const c of v.chunks)if(c.built)for(let i=c.from;i<=c.to;i++){const el=c.el.children[i-c.from],to=housed(c,i,el);if(to!==el){c.el.insertBefore(to,c.el.children[i-c.from]||null)}}
  loose();
  below();near();
 }
 // A block with the pictures that belong to it.
 function housed(chunk,i,el){
  const pdf=v.pdfs?.find(p=>p.at===i+1);if(pdf)el.append(opener(pdf));
  if(v.locked?.some(p=>p.at===i+1)){const box=make('div','fvSlide'),said=make('p','fvCut',LOCKED[0]);said.dataset.tip=LOCKED[1];box.append(el,said);return box}
  const n=v.beside==='slides'?slideOf(v.blocks[i]):0,own=v.inside?.filter(p=>p.at===i+1)||[];if(!n&&!own.length)return el;
  const box=make('div','fvSlide');box.append(el);chunk.slides??=[];if(n)place1(chunk.slides,n,box);
  for(const p of own){const room=make('div');box.append(room);place1(chunk.slides,p.n,room)}return box;
 }
 function below(){for(const p of v.inside||[])if(p.apart){const room=make('div');sheet.append(room);place1(v.rest,p.n,room)}}
 function loose(){for(const p of v.pdfs||[])if(!p.at){const line=make('p','',p.name);line.append(opener(p));sheet.append(line)}}
 function add(blocks){
  // What a page is called stands in its tab, not on it.
  v.title??=blocks.find(b=>b[0]==='title');blocks=blocks.filter(b=>b[0]!=='title');
  const from=v.blocks.length,wide=['text','html','web','word'].includes(v.kind)?95:160;let chunk=null,high=0;
  const close=()=>{if(chunk){chunk.el.style.height=high+'em';sheet.append(chunk.el);v.chunks.push(chunk)}chunk=null;high=0};
  blocks=dated(blocks,v.kind,v.mail);
  blocks.forEach((block,n)=>{
   const i=from+n;v.blocks.push(block);v.size+=80;
   const file=v.files?.[v.heads.length];if(file!==undefined&&block[0]==='h'&&wordsOf(block[4])===file)v.heads.push(i);
   let k=0;
   for(const spans of block[0]==='table'?(block[1]?.rows||[]).flat():[block[4]]){
    const text=wordsOf(spans);v.size+=text.length;
    for(const [begin] of found(text,v.re)){if(v.hits.length<MATCHES)v.hits.push([i,k,begin]);k++}
   }
   chunk??={from:i,to:i,el:make('section'),built:false};chunk.to=i;
   const need=block[0]==='hidden'&&!k?0:guess(block,wide);high+=need;
   if(high>=CHUNK)close();
  });
  close();
 }
 function build1(chunk){
  if(chunk.built)return;chunk.built=true;
  for(let i=chunk.from;i<=chunk.to;i++){
   const all=[];v.marks.set(i,all);
   let el=build(v.blocks[i],(text,spans)=>{
    const hits=found(text,v.re),own=new Map(hits.map(h=>{const list=[];all.push(list);return [h,list]}));
    return {hits,put:(hit,el)=>own.get(hit).push(el),others:v.others?.get(v.parts.of.get(spans)),here:v.now};
   });
   el=housed(chunk,i,el);
   el.classList.toggle('fvOn',goesOn(v.blocks[i]));el.classList.toggle('fvMore',goesOn(v.blocks[i-1]));
   chunk.el.append(el);
  }
  chunk.el.style.height='';
 }
 // Where a picture goes; one that is here already stands there at once.
 const drawn=(p,room)=>{const own=v.inside?.find(x=>x.n===p.page);if(own||p.image)room.append(figure(p,v.beside,own))};
 function place1(list,n,room){list.push([n,room]);const p=v.photos.get(n);if(p)drawn(p,room)}
 const at=i=>{let a=0,b=v.chunks.length-1;while(a<b){const m=(a+b+1)>>1;if(v.chunks[m].from<=i)a=m;else b=m-1}return v.chunks[a]};
 const node=i=>{const c=at(i);if(!c)return null;build1(c);return c.el.children[i-c.from]};
 // The last of `list` that begins at or above a line of the window.
 const above=(list,line)=>{let a=0,b=list.length-1;while(a<b){const m=(a+b+1)>>1;if((list[m].el||list[m]).getBoundingClientRect().top<=line)a=m;else b=m-1}return a};
 // Build what is near. A guessed height that was wrong must not move what is being read.
 function near(){
  const H=scroll.clientHeight;if(!H)return;if(!v.chunks.length)return pictures(0);
  for(let turn=0;turn<4;turn++){
   const s=scroll.getBoundingClientRect(),first=above(v.chunks,s.top-H),want=[];
   for(let n=first;n<v.chunks.length;n++){const c=v.chunks[n];if(n>first&&c.el.getBoundingClientRect().top>s.top+2*H)break;if(!c.built)want.push(c)}
   if(!want.length)return pictures(first);
   steady(want,s.top);
  }
 }
 // Pictures beside the text are asked for when the reader comes near them.
 function pictures(first){
  if(!v.beside||!v.linked||!v.landed)return;
  const H=scroll.clientHeight,s=scroll.getBoundingClientRect().top,near=[];
  if(v.beside==='cover')near.push(1);
  else for(const [n,slide] of [...v.chunks.slice(first,first+20).flatMap(c=>c.slides||[]),...v.rest||[]]){const y=slide.getBoundingClientRect().top-s;if(y>-H&&y<2*H)near.push(n)}
  const open=near.filter(n=>!v.photos.has(n)).slice(0,24);
  if(open.some(n=>!v.asked.has(n))){v.asked=new Set(open);send({op:'want',view:id(),pages:open.map(page=>({page,width:0}))})}
 }
 function picture(data){
  // None of those that are still missing will come.
  if(!data.page){for(const p of v.inside||[])if(!v.photos.has(p.n))picture({page:p.n,image:null});return}
  v.photos.set(data.page,data);if(data.image||v.inside){
   // The match, or what stands at the top, stays where it is while the picture comes in.
   const s=scroll.getBoundingClientRect(),el=els(v.at)?.[0],r=el?.getBoundingClientRect(),hold=r&&r.bottom>s.top&&r.top<s.bottom?el:scroll.scrollTop>0?under(s.top+1)[1]:null,from=hold?.getBoundingClientRect().top;
   if(v.beside==='cover')sheet.prepend(figure(data,v.beside));
   else for(const [n,slide] of [...v.chunks.flatMap(c=>c.slides||[]),...v.rest||[]])if(n===data.page)drawn(data,slide);
   if(hold){const by=hold.getBoundingClientRect().top-from;if(Math.abs(by)>=1)scroll.scrollTop+=by}
   if(v.landed&&v.blocks.length)v.here=place();
  }
  if([...v.asked].every(n=>v.photos.has(n))){v.asked=new Set;near()}
 }
 function steady(want,line){
  const mid=v.chunks[above(v.chunks,line)].el,r=mid.getBoundingClientRect(),part=clamp((line-r.top)/(r.height||1),0,1);
  for(const c of want)build1(c);
  const q=mid.getBoundingClientRect(),move=q.top+part*q.height-(r.top+part*r.height);
  if(scroll.scrollTop>0&&Math.abs(move)>=1)scroll.scrollTop+=move;
 }
 // An ordinary file is completed at leisure: for a screen reader, and for selecting all.
 function rest(){
  clearTimeout(v.later);if(!v.done||v.closed||v.size>WHOLE)return;
  v.later=setTimeout(()=>{const c=v.chunks.find(c=>!c.built);if(!c||v.level==='off')return;steady([c],scroll.getBoundingClientRect().top);rest()},40);
 }
 function redraw(){
  const blocks=v.blocks;Object.assign(v,{blocks:[],chunks:[],hits:[],at:-1,size:0,heads:[],rest:[]});v.marks.clear();sheet.replaceChildren();sheet.dataset.kind=v.kind||'';
  add(blocks);if(v.done)ending();const cover=v.beside==='cover'&&v.photos.get(1);if(cover?.image)sheet.prepend(figure(cover,'cover'));
 }
 function ending(){
  if(v.cut)sheet.append(make('p','fvCut',v.blocks.some(b=>b[0]==='gap')?t('Only parts of this file are shown.'):t('Only the beginning is shown.')));
  if(!v.blocks.length)sheet.append(make('p','fvCut',t('No readable words.')));
  loose();below();
  v.named=!!v.title&&!v.hits.length&&found(wordsOf(v.title[4]),v.re).length>0;
  if(v.named)sheet.prepend(build(v.title,text=>({hits:found(text,v.re),put(){}})));
  rest();
 }

 // ---- the list beside it
 const aside=FileView.kit.aside(root,scroll,n=>{
  if(v.files)return jump(()=>put({line:v.heads[n]+1,top:0}));
  const near=v.mail?.list?.[n];if(near&&v.landed)beside(near.line,near.print)
 });
 const fileAt=()=>{const [i]=under(scroll.getBoundingClientRect().top+1);let n=-1;while(v.heads[n+1]<=i)n++;return Math.max(0,n)};
 function listed(){
  if(v.level!=='live')return;
  if(v.files){
   // Where not every match is known, no file is said to have so many.
   const counts=v.heads.map((h,n)=>v.hits.length<MATCHES?v.hits.filter(([i])=>i>=h&&!(i>=v.heads[n+1])).length:0);
   aside.fill(t('Files inside'),null,v.heads.map((_,n)=>({name:v.files[n],more:counts[n]?many(counts[n],'{n} match','{n} matches'):'',tip:v.files[n]})));
  }else aside.fill(t('Found mails'),t('Best first'),(v.mail?.list||[]).map(m=>({name:subjectOf(m),more:[senderName(m.from),mailDay(m.date)].filter(Boolean).join(', '),tip:[m.subject.trim(),m.from].filter(Boolean).join('\n')})));
  turned();
 }
 function turned(){if(!v.files)return aside.now((v.mail?.at||0)-1);if(!v.heads.length||!v.chunks.length)return;const n=fileAt();if(n!==v.file){v.file=n;counter()}aside.now(n)}

 // ---- places
 const y=el=>el.getBoundingClientRect().top-scroll.getBoundingClientRect().top+scroll.scrollTop;
 function under(line){
  const c=v.chunks[above(v.chunks,line)];build1(c);
  const n=above(c.el.children,line);return [c.from+n,c.el.children[n]];
 }
 function place(){
  near();const top=scroll.getBoundingClientRect().top+1,[i,el]=under(top),r=el.getBoundingClientRect();
  return PLACE.at({line:i+1},scroll.scrollTop>0?(top-r.top)/(r.height||1):0,v.zoom===1?0:v.zoom);
 }
 // For a way back: which mail it was, not only where it stood.
 const left=()=>v.mail?.print?{...told(),mail:v.mail.print}:told();
 // Building what is around a place may move it, so it is gone to twice.
 const reach=aim=>{for(let n=0;n<2;n++){scroll.scrollTop=aim();near()}scroll.scrollTop=aim();v.here=place()};
 const put=s=>{const i=Math.min(s.line,v.blocks.length)-1;if(i<0)return;const el=node(i);reach(()=>i===0&&!s.top?0:y(el)+s.top*el.getBoundingClientRect().height-1)};
 const bring=el=>reach(()=>y(el)-scroll.clientHeight*.3);
 const els=k=>{const h=v.hits[k];if(!h)return null;node(h[0]);return v.marks.get(h[0])?.[h[1]]};
 function choose(k,move=true){
  for(const el of els(v.at)||[])el.classList.remove('here');
  v.at=k;const all=els(k);if(!all?.length)return counter();
  for(const el of all)el.classList.add('here');
  const box=all[0].closest?.('details');if(box)box.open=true;
  if(move){const r=all[0].getBoundingClientRect(),s=scroll.getBoundingClientRect();if(r.top<s.top+40||r.bottom>s.bottom-70||!r.height||v.fresh)bring(all[0])}
  if(!v.fresh&&v.landed&&v.ready)heard?.chosen(v.hits[k]);
  v.fresh=false;counter();
 }
 // The first place to show: a kept one, the line the search found, else the first match.
 function land(){
  if(v.landed||!v.blocks.length&&!v.done)return;
  if(v.back){
   if(v.back.line>v.blocks.length&&!v.done)return;
   v.zoom=v.back.zoom||1;scale();v.landed=v.back.line>v.blocks.length?'near':'exact';put(v.back);
  }else{
   const i=v.want.length?passage(v.blocks,v.want,v.re,v.done):-1;
   if(i<0&&!v.done&&(v.want.length||!v.hits.length))return;
   v.landed='exact';v.fresh=true;
   const line=i<0?0:lineIn(v.blocks[i],v.want),first=v.hits.findIndex(h=>h[0]===i),k=i<0?0:Math.max(first,v.hits.findIndex(h=>h[0]===i&&h[2]>=line));
   if(v.hits.length&&k>=0)choose(k);else if(i>=0)bring(node(i));else near();
   if(i<0&&v.cut&&v.want.length)sheet.prepend(make('p','fvCut',t('This file is very long and only its beginning is shown. What was found stands further on.')));
  }
  v.ready=true;note.hidden=true;say('ready',{pages:null,landed:v.landed});
  if(v.leaving){const from=v.leaving;v.leaving=null;say('jumped',from,left())}
  counter();
 }

 // ---- beside another file: what this one says, part by part, and what is different in it
 // A part is a block, or a cell of a table.
 function parts(){
  if(v.parts)return v.parts;const list=[],of=new Map(),first=[];
  for(const [i,b] of v.blocks.entries()){
   first.push(list.length);const edge=goesOn(v.blocks[i-1])?0:3;
   if(b[0]!=='table'){of.set(b[4],list.length);list.push({text:b[0]==='gap'?'':wordsOf(b[4]),edge,block:i,...b[0]==='gap'?{gap:true}:{}});continue}
   (b[1]?.rows||[]).forEach((row,r)=>row.forEach((cell,c)=>{of.set(cell,list.length);list.push({text:wordsOf(cell),edge:c?3:4,block:i,row:r})}));
   if(first.at(-1)===list.length)list.push({text:'',edge,block:i});
  }
  if(v.cut&&!list.some(p=>p.gap))list.push({text:'',gap:true,block:v.blocks.length-1});
  return v.parts={list,of,first};
 }
 function tells(){v.pair?.said(v.failed?{kind:v.kind,parts:[]}:v.done&&v.landed?{kind:v.kind,parts:parts().list,cut:v.cut}:null)}
 function other1(list){
  if(!v.landed||!v.blocks.length)return;
  const had=v.others;v.others=byPart(list);v.now=0;if(!had&&!v.others)return;const all=parts().list,has=new Set([had,v.others].flatMap(o=>[...o?.keys()||[]].map(p=>all[p]?.block))),here=place();
  for(const c of v.chunks)if(c.built)for(let i=c.from;i<=c.to;i++)if(has.has(i)){c.built=false;c.slides=null;c.el.replaceChildren();build1(c);break}
  for(const el of els(v.at)||[])el.classList.add('here');
  put(here);
 }
 // The difference as far below the upper edge as asked, as near as the file allows.
 function bring1(n,down){
  if(!v.others||!v.landed)return null;v.now=n;nowOf(sheet,n);let one=null;for(const [p,own] of v.others)if(own.some(d=>d.n===n)&&(one===null||p<one))one=p;if(one===null)return null;
  const {block}=parts().list[one],find=()=>node(block)?.querySelector('[data-differ="'+n+'"]')||node(block),el=find();if(!el)return null;
  const box=el.closest?.('details');if(box)box.open=true;reach(()=>y(el)-down);
  const wide=el.closest?.('.fvTable');if(wide){const r=el.getBoundingClientRect(),w=wide.getBoundingClientRect();if(r.left<w.left||r.right>w.right)wide.scrollLeft+=r.left-w.left-w.width*.3}
  return el.getBoundingClientRect().top-scroll.getBoundingClientRect().top;
 }
 const rowOf=(el,r)=>el.localName==='div'||el.localName==='blockquote'?el.querySelectorAll('tr')[r]:null;
 function spot(down){
  if(!v.landed||!v.blocks.length)return null;const line=scroll.getBoundingClientRect().top+down,[i,el]=under(line),{list,first}=parts();let p=first[i],on=el;
  if(v.blocks[i][0]==='table'){const all=el.querySelectorAll('tr');if(all.length){const r=above(all,line);on=all[r];while(list[p+1]?.block===i&&list[p].row<r)p++}}
  const r=on.getBoundingClientRect();return {part:p,at:clamp((line-r.top)/(r.height||1),0,1)*list[p].text.length};
 }
 function stand(to,down){
  const p=v.landed&&parts().list[to.part];if(!p)return;const el=node(p.block);if(!el)return;const on=p.row===undefined?el:rowOf(el,p.row)||el;
  const aim=()=>y(on)+(p.text.length?clamp(to.at/p.text.length,0,1):0)*on.getBoundingClientRect().height-down;scroll.scrollTop=aim();near();scroll.scrollTop=aim();
 }

 // ---- size
 // Standing still in a small place, such as a card, the sheet is a small picture of itself.
 function scale(){const small=v.level!=='live'&&scroll.clientWidth&&scroll.clientWidth<480?scroll.clientWidth/SHEET:1;sheet.style.fontSize=v.zoom*small*100+'%'}
 function zoom(how,x,down){
  if(!v.blocks.length)return;
  const s=scroll.getBoundingClientRect(),el=els(v.at)?.[0],r=el?.getBoundingClientRect(),seen=down===undefined&&r&&r.top>=s.top&&r.bottom<=s.bottom;
  const line=s.top+(seen?r.top-s.top:down??scroll.clientHeight/3),hold=seen?el:under(line)[1];
  const before=hold.getBoundingClientRect(),part=clamp((line-before.top)/(before.height||1),0,1);
  v.zoom=how==='fit'?1:PLACE.nearer(v.zoom,how,1.1);scale();
  reach(()=>{const now=hold.getBoundingClientRect();return scroll.scrollTop+now.top+part*now.height-line});moved();
 }

 let wide=0;
 scroll.addEventListener('scroll',()=>{near();moved();if(v.files&&v.landed)turned();v.pair?.moved()},{passive:true});
 // A frame made wider or narrower breaks the lines anew: what stood at the top stays there.
 const watch=new ResizeObserver(()=>{const now=scroll.clientWidth;if(v.closed||!v.landed||!now)return;if(v.level!=='live')scale();if(wide&&wide!==now&&v.here)put(v.here);else near();wide=now});
 watch.observe(scroll);
 // Other words to mark: what is read stays where it is.
 function marks(){if(v.blocks.length&&(v.landed||field.value)){const here=place();redraw();put(here);listed();heard?.redrawn()}counter()}
 function counter(){bar.hidden=v.level!=='live'||!v.blocks.length&&!v.leaving;const files=v.files&&v.heads.length>1?v.heads.length:0;show({mail:v.mail?.of>1?v.mail:null,list:files||v.mail?.list?.length>1,page:v.mail?.of>1?v.mail.found?t('Found mail {at} of {all}',{at:v.mail.at,all:v.mail.of}):t('Mail {at} of {all}',{at:v.mail.at,all:v.mail.of}):files?v.files[v.file||0]:'',any:!!v.re&&(v.hits.length||v.done&&!v.named&&field.value),...counted()})}
 // What is selected, as text. The parts of one line are put together as they stand in the file;
 // the window itself would begin a new line with each.
 function picked(pick,range){
  const parts=[];
  for(const c of v.chunks)if(c.built&&range.intersectsNode(c.el))for(let i=c.from;i<=c.to;i++)if(goesOn(v.blocks[i])||goesOn(v.blocks[i-1])){const el=c.el.children[i-c.from];if(range.intersectsNode(el))parts.push([i,el,[c.el,i-c.from],[c.el,i-c.from+1]])}
  if(!parts.length)return String(pick);
  const {anchorNode,anchorOffset,focusNode,focusOffset}=pick,rangeOf=(from,to)=>{const r=document.createRange();r.setStart(...from);r.setEnd(...to);return r};
  const start=[range.startContainer,range.startOffset],end=[range.endContainer,range.endOffset];
  // Between them, what the window makes of it.
  const between=(from,to)=>{const r=rangeOf(from,to);if(r.collapsed)return '';pick.removeAllRanges();pick.addRange(r);return String(pick).replace(/^\n+|\n+$/g,'')};
  let text='',from=start;const put=(more,joined)=>{if(more)text+=(text&&!joined?'\n':'')+more};
  for(const [i,el,before,after] of parts){
   const all=document.createRange();all.selectNodeContents(el);
   const a=range.comparePoint(all.startContainer,all.startOffset)<0?start:[all.startContainer,all.startOffset],b=range.comparePoint(all.endContainer,all.endOffset)>0?end:[all.endContainer,all.endOffset];
   const joined=goesOn(v.blocks[i-1])&&a!==start;
   if(!joined&&a!==start)put(between(from,before));
   put(String(rangeOf(a,b)),joined);from=after;
   if(b===end){from=null;break}
  }
  if(from)put(between(from,end));
  pick.setBaseAndExtent(anchorNode,anchorOffset,focusNode,focusOffset);
  return text;
 }
 // The words and nothing else of what is selected: no formatting taken from the file.
 root.addEventListener('copy',ev=>{
  if(ev.target.tagName==='INPUT')return;const pick=getSelection();if(!pick?.rangeCount)return;
  const range=pick.getRangeAt(0),want=v.chunks.filter(c=>!c.built&&range.intersectsNode(c.el));
  if(want.length)steady(want,scroll.getBoundingClientRect().top);
  const text=picked(pick,range);if(text){ev.preventDefault();ev.clipboardData.setData('text/plain',text)}
 });

 function receive(data){
  if(data.op==='opened'){limits(root,data.limits);v.kind=data.text;v.cut=data.cut;v.mail=data.mail||null;if(v.mail){file.mail=v.mail.print||null;say('mail',file.mail)}v.count=data.pieces;v.beside=data.pictures||null;v.files=data.files||null;v.file=0;v.inside=v.pdfs=v.locked=null;v.photos.clear();v.asked=new Set;v.blocks=[];v.title=undefined;v.parts=v.others=null;v.now=0;tells();redraw();if(!data.pieces)finish()}
  else if(data.op==='form'){add(data.blocks);if(data.piece===v.count)finish();else{land();counter()}}
  else if(data.op==='inside')inside(data.list,data.pdfs,data.locked);
  else if(data.op==='picture')picture(data);
  // The one that was asked for beside this one is gone: this one again, beside what is there now.
  else if(data.op==='trouble'&&data.why==='gone'&&v.leaving?.mail){const was=v.leaving;v.leaving=null;other(was,was.mail)}
  else{v.leaving=null;return false}
 }
 function finish(){v.done=true;if(!v.beside)unlink();ending();land();listed();counter();tells();heard?.ready()}
 // Of a file that is gone nobody knows any more that it is a mailbox: its mail is named all the same.
 const itsMail=()=>file.mail?{mail:file.mail}:{};
 function start(){
  v.back=PLACE.kept(v.last,file.state);v.want=wanted(file.lines||file.at?.lines,v.re);
  Object.assign(v,{landed:null,done:false,failed:false,count:0});tells();
  link({...(file.left?{left:true}:['pdf','picture'].includes(file.kind)||!shown.pages?{plain:true}:file.built?{words:true}:{}),...itsMail(),...(MAILBOX.includes(file.kind)?{...lineOf(v.back||file.at),asked:(file.words||[]).join(' ').slice(0,500)}:lineOf(file.at))});
  if(v.back&&MAILBOX.includes(file.kind))v.back={...v.back,line:1,top:0};
  heard?.open();
 }
 // Another mail of this mailbox, by its print: by now another one can stand at its line.
 function other(to,mail=null){unlink();empty();v.last=null;file.mail=mail;file.state=sound(to)?to:null;file.at=to;start()}
 // Until it stands there nobody knows which mail that is.
 function beside(line,mail){v.leaving=left();other({line},mail);say('mail',null);}
 function leaf(by){
  const line=v.mail?.[by<0?'before':'after'];if(!line||!v.landed)return;
  beside(line,v.mail.beside?.[by<0?0:1]);
 }
 function empty(){attached.shut(false);clearTimeout(v.later);sheet.replaceChildren();Object.assign(v,{blocks:[],chunks:[],hits:[],at:-1,here:null,parts:null,others:null,now:0});v.marks.clear();bar.hidden=!v.leaving;note.hidden=true}
 // A recording is heard where it is read (view/play.js).
 if(file.plays&&!file.left&&v.level==='live')heard=FileView.kit.heard?.(root,file,on,{
  blocks:()=>v.blocks,words:i=>blockWords(v.blocks[i]),hits:()=>v.hits,at:()=>v.at,line:()=>v.landed?place().line:1,done:()=>v.done,node,bring,sheet,scroll,
  index(n){for(const c of v.chunks)if(c.built&&c.el.contains(n))for(let i=c.from;i<=c.to;i++)if(c.el.children[i-c.from]?.contains(n))return i;return -1},
 });
 // A PDF that lies over the words is what the keys and the bar are for.
 const own={...api},over={};for(const name of ['next','previous','matches','zoom','find','focus'])over[name]=(...a)=>(attached.view()||own)[name](...a);
 return begin({...over,
  chosen(){
   // Its words stand in the text of this file too, but not on that page.
   const own=attached.view();if(own){const c=own.chosen();return c&&{...c,page:null,line:null}}
   const pick=getSelection(),range=pick?.rangeCount&&pick.getRangeAt(0);if(!range||range.collapsed||!sheet.contains(range.startContainer))return null;
   const raw=picked(pick,range),words=raw.trim();if(!words)return null;
   const {startContainer:a,endContainer:b}=range,before=a.nodeType===3&&!/^\s/u.test(raw)?a.data.slice(0,range.startOffset).slice(-200):'',after=b.nodeType===3&&!/\s$/u.test(raw)?b.data.slice(range.endOffset).slice(0,200):'';
   let line=null;for(const c of v.chunks)if(c.built&&c.el.contains(range.startContainer))for(let i=c.from;i<=c.to;i++)if(c.el.children[i-c.from]?.contains(range.startContainer))line=i+1;
   return {words,before,after,line};
  },
  words(list){
   const asked=(file.words||[]).join(' ')!==(list||[]).join(' ');attached.view()?.words(list);
   // Which mails hold the words is another question now; this one stays.
   if(v.mail&&asked&&v.landed){file.words=list;v.re=pattern(list);return other(told(),file.mail)}
   own.words(list);
  },
  go(to){
   attached.shut();
   if(!v.landed){if(sound(to))v.back=to;else if(to?.lines)v.want=wanted(to.lines,v.re);return}
   if(!v.blocks.length)return;
   if(v.mail&&Number.isInteger(to?.line)){
    if(to.mail?to.mail!==v.mail.print:to.line!==v.mail.line)return other(to,to.mail);
    if(sound(to))to={...to,line:1};
   }
   if(sound(to)){v.zoom=to.zoom||1;scale();put(to)}
   else{
    // A long file is shown around the place it was opened at: now around this one, unless it stands there as it was read.
    const want=wanted(to?.lines,v.re),far=v.cut&&!v.mail&&Number.isInteger(to?.line)&&to.line!==file.at?.line,i=want.length?passage(v.blocks,want,v.re,!far):-1;
    if(i>=0)bring(node(i));else if(want.length&&far)other(to)}
  },
  // One step out of what lies over it; false where nothing does.
  back:()=>attached.shut(),
  which:()=>v.landed&&v.mail?.print||null,
  pair(on){if(on)attached.shut(false);own.pair(on)},bring:bring1,spot,stand,
 });
};

// The matching part under a result: the blocks around the match, as they look in the document.
FileView.kit.textPart=function(host,file,on={}){
 const id=next(),root=make('div','fvPart fvText'),sheet=make('div','fvDoc'),re=pattern(file.words),want=wanted(file.lines,re),blocks=[];
 let closed=false,count=0,kind='',mail=null;
 const say=teller(on);
 const plain=()=>{release();root.remove();say('ready',{text:(file.lines||[]).join('\n')})};
  root.append(sheet);root.onclick=()=>say('open');host.replaceChildren(root);
 function show(i){
  release();
  const most=file.height||340,mark=text=>({hits:found(text,re),put:(hit,el)=>el});
  let from=i;while(from>0&&i-from<2&&blocks[from-1][0]!=='hidden')from--;
  root.style.maxHeight=most+'px';sheet.dataset.kind=kind;
  let to=i,high=0;while(to<blocks.length&&high<60)high+=guess(blocks[to++],80);
  const nodes=blocks.slice(from,to).map(b=>build(b,mark));sheet.append(...nodes);
  if(nodes[i-from].tagName==='DETAILS')nodes[i-from].open=true;
  // Long blocks, such as a hundred lines of a log: the match itself a third from the top.
  const before=found(blockWords(blocks[i]),re).filter(m=>m[0]<lineIn(blocks[i],want)).length,all=nodes[i-from].querySelectorAll('mark');
  const at=all[before]||all[0]||nodes[i-from],top=at.getBoundingClientRect().top-sheet.getBoundingClientRect().top;
  const shift=Math.max(0,Math.min(top-most*.35,sheet.getBoundingClientRect().height-most));if(shift>1)sheet.style.marginTop=-Math.round(shift)+'px';
  // In a wide table the match may stand beyond the right edge. The parts of a long one move together.
  const table=at.closest?.('.fvTable'),r=root.getBoundingClientRect(),m=at.getBoundingClientRect(),by=Math.round(m.left-r.left-r.width*.35);
  if(table&&m.right>r.right-12&&by>0){table.scrollLeft=by;for(const long of sheet.querySelectorAll('.fvLong'))long.style.marginLeft=-by+'px'}
  say('ready',{page:null});
 }
 const release=asks(id,data=>{
  if(closed)return;
  if(data.op==='opened'){say('limits',data.limits);count=data.pieces;kind=data.text;mail=data.mail;if(!count)plain()}
  else if(data.op==='form'){
   blocks.push(...dated(data.blocks.filter(b=>b[0]!=='title'),kind,mail));const last=data.piece===count;
   let i=passage(blocks,want,re,last);if(i<0&&!want.length&&last)i=Math.max(0,blocks.findIndex(b=>re&&several(blockWords(b),re)>0));if(!blocks.length)i=-1;
   if(i>=0&&(last||i<blocks.length-24||blocks.length-i>6))show(i);else if(last)plain();
  }
  else if(data.op==='trouble'){release();root.remove();say('trouble',{why:data.why})}
  else if(data.op==='failed')plain();
 },{handle:file.handle,part:true,...(file.built?{words:true}:{}),...(file.mail?{mail:file.mail}:{}),...lineOf(file.at)});
 return {place:()=>null,close(){if(closed)return;closed=true;release();root.remove()}};
};
}
