// A Word file as pages, with a small stand-in for the layout of a browser: every letter is ten
// wide, every line twenty high. No browser or test dependency.
// node --test crates/jsr/src/bin/letter/checks/paper.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const read=n=>fs.readFileSync(path.join(__dirname,'..',n),'utf8');
let js=require('./scripts.cjs')('text','slide','paper-pieces','paper-type','paper');
// Fault injection here mutates the test copy in memory, never the shipped asset.
const plants={
 'found-page-at-one-go':['paper.looked<ready;paper.looked++){if(clock()>until)','paper.looked<ready;paper.looked++){if(false)'],
 'paper-tables-in-tables-kept':['nested([b])>NEST','false'],
 'paper-cell-without-end':['parts<2){','true){'],
 'paper-line-through-a-cell':['q===0&&k||q===2&&k<n-1?null:e','false?null:e'],
 'paper-row-cut-across':["t=piece.kids[i];if(t?.localName!=='table')return false;","t=piece.kids[i];return false;"],
 'paper-pages-after-a-row-empty':["function anew(piece){measure(piece);for(const k of piece.kids)if(k.localName==='table')topsOf(piece,k)}","function anew(piece){measure(piece)}"],
 'paper-beside-a-table-lost':["if(held.length&&n.localName!=='p')bear(i);","if(n.localName!=='p')held=[];"],
 'paper-beside-at-the-end-lost':['  if(held.length)bear(blocks.length);\n',''],
 'paper-beside-on-the-page-before':["if(text()&&(leads(firm(v.at))||breaks(b)))break;","if(text()&&(leads(b)||breaks(b)))break;"],
 'paper-head-as-high-as-its-picture':['high:low&&aside.length?','high:false?'],
 'paper-text-under-the-picture-of-the-head':['  around(piece,from);\n',''],
 'paper-table-under-the-picture-of-the-head':['v.y+=Math.max(...all.map(z=>z.end));','v.y+=0;'],
 'paper-number-under-the-picture':['room(own);hang(own);','room(own);'],
 'paper-every-line-measured':['for(const end of known?.[j]?[from]:piece.ends){','for(const end of mids.map(y=>y-1)){'],
 'paper-narrow-cell-counted-wide':['const SLIM=100,','const SLIM=0,'],
 'paper-endless-things-in-a-head':['if(page.aside.length>6)','if(false)'],
 'paper-signs-of-their-own-font':["SIGNS.test(font)?'Arial':font","font"],
 'paper-cell-beside-too-short':['return by?{...c','return false?{...c'],
 'paper-table-in-one':['||now+each[i]>TABLE','||false'],
 'paper-box-without-end':['blocks:held(tame(b.blocks),BOX,head,rest)','blocks:tame(b.blocks)'],
 'paper-rest-lost':['lines=[...lines,...rest];','lines=[...lines];'],
 'paper-head-without-end':['rims=least(head.heads,HEAD)','rims=least(head.heads,1e9)'],
 'paper-heads-kept-for-ever':['if(heads.size>=RIMS)','if(false)'],
 'paper-every-font':['FONTS=160','FONTS=1e9'],
 'paper-things-however-heavy':['c.all+said<=kit.COST&&c.ease','(c.ease||kit.NONE)'],
 'paper-words-in-boxes-unweighed':['said+=.1+kit.mass(b.blocks,MASS)/SAID','said+=0'],
 'paper-frames-unsaid':["if(built.less=paint(face,fits,wants,page.size,bare))","if((built.less=paint(face,fits,wants,page.size,bare))&&false)"],
 'paper-cover-with-a-gap':['if(some.cut&&paper.pages.length<2)','if(false)'],
 'paper-cover-without-its-things':['if(first.less)return fail(false);',''],
 'paper-line-lost':['return lines[n][0];','return lines[n][1];'],
 'paper-single-line-left':['if(!look.lone){','if(false){'],
 'paper-line-twice':['if(parts.every(q=>q[0]))return;','return;'],
 'paper-heading-alone':["&&head.paras[kids[j-1].dataset.p]?.next)j--","&&false)j--"],
 'paper-break-ignored':['piece.marks.find(m=>m.break&&!m.cell','piece.marks.find(m=>false&&!m.cell'],
 'paper-foot-lost':["if(page.foot!==null)put(","if(false)put("],
 'paper-lines-as-head':['rim<0?own.length:rim','rim'],
 'paper-head-as-text':['map(w=>{w.rim=true;return w})','map(w=>w)'],
 'paper-page-unnumbered':["f.dataset.field==='page'?page.label","f.dataset.field==='page'?'0'"],
 'paper-note-lost':['page.notes.push(...notesIn(piece,begun,to));',''],
 'paper-table-head-once':['if(!n||n===rows.length)return null;','return null;'],
 'paper-row-lost':['tops.findIndex(r=>r[1]>from+.3),b=a','tops.findIndex(r=>r[1]>from+30),b=a'],
 'paper-endless':['SHEETS=6000','SHEETS=1e9'],
 'paper-cut-unsaid':['if((head.cut||v.over)&&','if(false&&'],
 'paper-beside-lost':['lines=[...lines,...rest];','lines=[...rest];'],
 'first-words-are-enough':['const wants=sides(lines,v.re),lead','const wants=null,lead'],
 'nearly-the-same-will-do':['return !!it?.sure;','return !!it;'],
 'most-like-forgotten':['best:()=>like?.n??other','best:()=>other'],
 'only-before-the-match':["score=alike(b,before)+alike(a,after)","score=alike(b,before)"],
 'paper-waits-for-the-end':['clock()-paper.born<HOLD','true'],
 'paper-pages-promised':["paper&&!paper.full?0:v.pages","v.pages"],
 'paper-reader-pulled-away':['if(v.used)v.back=null;else opened(','opened('],
 'paper-picture-not-put':['if(q.slide?.wants.has(page))paper.dirty.add(n)',''],
 'paper-loads-each-picture':['return FileView.kit.lending(face,()=>painting(face,...more))','return painting(face,...more)'],
 'paper-lost-picture-asked-again':['wide:p?.wide||0','wide:p?.wide||1e9'],
 'paper-helper-kept':['paper.lacks=pages.length>0;','paper.lacks=true;'],
 'paper-cover-waits':["busy:()=>busy()||shows,more:sheets,","busy:()=>busy()||shows,more(){},"],
 'paper-cover-while-typing':["busy:()=>busy()||shows,more:sheets,","busy:()=>shows,more:sheets,"],
 'cover-while-typing':['if(busy())return calm(work);',''],
 'cover-fonts-while-typing':['if(busy())return void setTimeout(next,60);',''],
 'paper-cover-however-large':['if(some.heavy)return fail(false);',''],
 'paper-cover-endless-head':['if(left<most/2)return {heavy:true};',''],
 'paper-cover-tables-in-tables':['cost(b,b.t?deep*4:deep)','cost(b,deep)'],
 'paper-cover-tabs-for-nothing':['60*(r[1].split','0*(r[1].split'],
 'paper-cover-past-its-sheet':["if(b.r?.some(r=>r.break==='page'))return taken();",''],
 'paper-cover-without-picture':["if(!left.size)return stand(first);","return stand(first);"],
 'paper-refused-forgets-its-page':["if(v.sizes.length)v.back=place();empty()","empty()"],
 'paper-stands-while-it-is-set':['stands:draws(id())','stands(){}'],
 'paper-piece-however-slow':['took>HELD?pace*AIM/took:','false?0:'],
 'paper-rare-letters-at-once':['||fresh.size>=NEW',''],
 'paper-page-however-slow':['if(spent>DEAR)return go(once);',''],
 'paper-given-up-at-once':["const plain=paper&&!slow.has(slowly(n))&&root.querySelectorAll('.fvThing').length>0;",'const plain=false;'],
 'paper-slow-page-called-a-slide':[",()=>{match(n);ink(n)},'page')",",()=>{match(n);ink(n)})"],
 'paper-shadows-gone-unsaid':['if(ease&&c.less)left=true;',''],
 'paper-or-nothing':["else if(data.op==='words'&&instead)instead();",''],
};
if(process.env.JSR_PAPER_PLANT){
 const [before,after]=plants[process.env.JSR_PAPER_PLANT]||[];
 assert.ok(before&&js.split(before).length===2,'known, unique control mutation');js=js.replace(before,()=>after);
}
let stale=true;
const camel=k=>k.trim().replace(/-(\w)/g,(_,c)=>c.toUpperCase());
const styled=()=>new Proxy({},{get:(o,k)=>k==='setProperty'?(p,v)=>{o[p]=String(v);stale=true}:k==='cssText'?Object.entries(o).map(([k,v])=>k+':'+v).join(';'):o[k]??'',
 set(o,k,v){stale=true;if(k!=='cssText'){o[k]=String(v);return true}for(const q in o)delete o[q];for(const part of v.split(';')){const i=part.indexOf(':');if(i>0)o[camel(part.slice(0,i))]=part.slice(i+1)}return true}});
class Text{
 constructor(data){this.data=data;this.nodeType=3;this.nodeName='#text'}
 get parentElement(){return this.up||null}get textContent(){return this.data}get length(){return this.data.length}
 cloneNode(){return new Text(this.data)}
 remove(){if(this.up){stale=true;this.up.kids.splice(this.up.kids.indexOf(this),1);this.up=null}}
 replaceWith(...v){const {up}=this,i=up.kids.indexOf(this);this.remove();up.put(i,v)}
}
class Node{
 constructor(name){Object.assign(this,{localName:name,nodeName:name.toUpperCase(),nodeType:1,kids:[],attrs:{},handlers:{},dataset:{},hidden:false,className:'',scrollTop:0,scrollLeft:0,clientWidth:832,clientHeight:700,style:styled(),colSpan:1,rowSpan:1});
  const has=()=>new Set(this.className.split(/\s+/).filter(Boolean));
  this.classList={contains:c=>has().has(c),add:c=>this.classList.toggle(c,true),remove:c=>this.classList.toggle(c,false),replace:(a,b)=>{this.classList.remove(a);this.classList.add(b)},toggle:(c,on)=>{stale=true;const s=has();on?s.add(c):s.delete(c);this.className=[...s].join(' ')}}}
 cloneNode(deep){
  const n=new Node(this.localName);Object.assign(n.dataset,this.dataset);Object.assign(n.attrs,this.attrs);n.className=this.className;n.colSpan=this.colSpan;n.rowSpan=this.rowSpan;if(this.dir)n.dir=this.dir;
  n.style.cssText=this.style.cssText;if(deep)n.append(...this.kids.map(k=>k.cloneNode(true)));return n}
 get parentElement(){return this.up||null}get childNodes(){return this.kids}get children(){return this.kids.filter(k=>k instanceof Node)}
 get firstChild(){return this.kids[0]||null}get lastChild(){return this.kids.at(-1)||null}
 get textContent(){return this.kids.map(k=>k.textContent).join('')}set textContent(v){this.replaceChildren(String(v))}
 set innerHTML(_){throw Error('markup')}
 put(i,v){stale=true;for(let k of v){if(!(k instanceof Node||k instanceof Text))k=new Text(String(k));k.remove();k.off=false;k.up=this;this.kids.splice(i++,0,k)}}
 append(...v){for(const k of v)this.put(this.kids.length,[k])}prepend(...v){for(const k of v)k.remove?.();this.put(0,v)}
 before(...v){for(const k of v)k.remove?.();this.up.put(this.up.kids.indexOf(this),v)}
 replaceChildren(...v){for(const k of this.kids)k.up=null;this.kids=[];this.append(...v)}
 insertBefore(k,at){k.remove();this.put(at?this.kids.indexOf(at):this.kids.length,[k])}
 remove(){this.off=true;if(this.up){stale=true;this.up.kids.splice(this.up.kids.indexOf(this),1);this.up=null}}
 get nextElementSibling(){const all=this.up?.children||[];return all[all.indexOf(this)+1]||null}
 is(q){const m=q.match(/^\[data-(\w+)(?:=(\w+))?\]$/);return m?m[1] in this.dataset&&(!m[2]||this.dataset[m[1]]===m[2]):q[0]==='.'?this.classList.contains(q.slice(1)):this.localName===q}
 closest(q){for(let n=this;n;n=n.up)if(n.is(q))return n;return null}
 all(){return this.children.flatMap(k=>[k,...k.all()])}find(c){return this.all().filter(n=>n.classList.contains(c))}
 querySelectorAll(q){return this.all().filter(n=>n.is(q))}querySelector(q){return this.querySelectorAll(q)[0]||null}
 contains(n){for(;n;n=n.up)if(n===this)return true;return false}setAttribute(k,v){this.attrs[k]=String(v)}
 // What was taken out of the page has no size.
 getBoundingClientRect(){let top=this;while(top.up)top=top.up;if(top.off)return spot(0,0,0,0);settle(this);return this.box||spot(0,0,0,0)}
 addEventListener(k,f){(this.handlers[k]??=[]).push(f)}fire(k,ev={}){for(const f of this.handlers[k]||[])f({target:this,preventDefault(){},stopPropagation(){},...ev})}
 focus(){}select(){}
}
const spot=(left,top,right,bottom)=>({left,top,right,bottom,width:right-left,height:bottom-top});
// ---- the layout: blocks below each other, letters in lines, cells beside each other
let laid=null;
function settle(n){while(n.up)n=n.up;if(!stale&&laid===n)return;stale=false;laid=n;place(n,0,0,832)}
const num=v=>parseFloat(v)||0,FREE=['fvwAt','fvwCut','fvwEdge','fvwBox','fvwBench','fvwStage','fvUnseen'],pad=(n,i)=>num(n.style.padding.split(' ')[i]);
function place(n,x,y,w){
 const s=n.style,out=FREE.some(c=>n.classList.contains(c))||s.top||s.position==='absolute';
 x+=num(s.left);y+=num(s.top);w=num(s.width)||w;let h=0;
 if(n.localName==='p')h=lines(n,x,y+num(s.paddingTop),w)+num(s.paddingTop);
 else if(n.localName==='table')for(const r of n.children.filter(r=>r.localName==='tr')){
  const wide=n.firstChild.children.map(c=>num(c.style.width));let at=0,high=num(r.style.height);
  for(const c of r.children){const own=wide.slice(at,at+c.colSpan).reduce((a,b)=>a+b,0);c.at=[x+wide.slice(0,at).reduce((a,b)=>a+b,0),own];high=Math.max(high,place(c,c.at[0],y+h,own));at+=c.colSpan}
  for(const c of r.children)c.box=spot(c.at[0],y+h,c.at[0]+c.at[1],y+h+high);r.box=spot(x,y+h,x+w,y+h+high);h+=high;
 }else{
  let at=pad(n,0);
  for(const k of n.children){const m=num(k.style.marginTop),got=place(k,x+pad(n,3),y+at+m,w-pad(n,1)-pad(n,3));if(got!==null)at+=m+got}
  h=Math.max(num(s.height),num(s.minHeight),at+pad(n,2)+num(s.paddingBottom));
  // As high as what stands beside its words.
  if(n.classList.contains('fvwFlow'))for(const q of n.children)for(const k of q.children)if(k.classList.contains('fvwAway'))h=Math.max(h,q.box.top-y+num(k.style.height));
 }
 n.box=spot(x,y,x+w,y+h);return out?null:h;
}
// Where a line begins beside what stands at the left of its paragraph, or below what leaves it no room.
function beside(p,down,w){
 let at=0;
 for(const k of p.children)if(k.classList.contains('fvwAway')&&k.style.cssText.includes('float:left')){
  const all=k.style.shapeOutside.match(/-?[\d.]+px -?[\d.]+px/g).slice(1,-1).map(t=>t.split(' ').map(num));
  for(let i=0;i+1<all.length;i+=2)if(all[i][1]<down+20&&all[i+1][1]>down){if(all[i][0]>w-10)return {below:all[i+1][1]};at=Math.max(at,Math.ceil(all[i][0]/10))}
 }
 return {at};
}
function lines(p,x,y,w){
 const most=Math.max(1,Math.floor(w/10));let line=0,col=0,used=false,start=0;const tall=[20],more=[],top=()=>y+tall.slice(0,line).reduce((a,b)=>a+b,0)+more.reduce((a,b)=>a+b,0),begin=()=>{let k;while((k=beside(p,top()-y,w)).below!==undefined)more.push(k.below-top()+y);col=start=k.at},next=()=>{line++;tall[line]=20;begin()};
 const go=n=>{for(const k of n.kids){
  if(k instanceof Text){k.spots=[];for(const c of k.data){if(c==='\n'){k.spots.push([line,col,top()]);next()}else{if(col>=most)next();k.spots.push([line,col,top()]);col++}used=true}k.x=x;continue}
  const own=k.classList;if(own.contains('fvwAt')){place(k,x,y,w);continue}
  if(k.localName==='br'){k.box=spot(x+col*10,top(),x+col*10,top()+20);used=true;next();continue}
  if(own.contains('fvwThing')){place(k,x+col*10,top(),num(k.style.width));tall[line]=Math.max(tall[line],num(k.style.height));used=true;continue}
  const from=[top(),col];go(k);k.box=spot(x+from[1]*10,from[0],x+col*10,top()+20);
 }};
 begin();go(p);if(!used)return 0;if(col===start&&line)line--;return top()+tall[line]-y;
}
class Range{
 setStart(n,i){this.n=n;this.a=i}setEnd(n,i){this.b=i}selectNodeContents(n){this.n=n;this.a=0;this.b=n.length}
 getClientRects(){Range.asked++;settle(this.n);const out=[];for(const [line,col,top] of (this.n.spots||[]).slice(this.a,this.b)){const last=out.at(-1),x=this.n.x+col*10;if(last&&last.line===line)Object.assign(last,spot(last.left,top,x+10,top+20));else out.push({line,...spot(x,top,x+10,top+20)})}return out}
 getBoundingClientRect(){const r=this.getClientRects();return r.length?spot(Math.min(...r.map(x=>x.left)),r[0].top,Math.max(...r.map(x=>x.right)),r.at(-1).bottom):spot(0,0,0,0)}
}
function scene(){
 const sent=[],later=[];let frames=[],now=1e6,typing=null;
 class Day extends Date{static now(){return now}}
 const c=vm.createContext({console:{error(e){throw e}},hear(_,f){c.tells=f},list:{little:null},devicePixelRatio:1,performance,Date:Day,NodeFilter:{SHOW_TEXT:4,SHOW_ELEMENT:1,FILTER_REJECT:2,FILTER_ACCEPT:1},
  document:{body:new Node('body'),createElement:n=>new Node(n),createElementNS:(_,n)=>Object.assign(new Node(n),{nodeName:n}),createTextNode:t=>new Text(t),activeElement:null,addEventListener:(k,f)=>{if(k==='input')typing=f},createRange:()=>new Range(),
   createTreeWalker(root,_,{acceptNode}){const all=[],go=n=>{for(const k of n.kids){if(acceptNode(k)===2)continue;all.push(k);if(k.kids)go(k)}};if(root.kids)go(root);return {nextNode:()=>all.shift()||null}}},
  Image:class extends Node{constructor(){super('img')}},ResizeObserver:class{observe(){}disconnect(){}},requestAnimationFrame:f=>frames.push(f),
  setTimeout:f=>later.push(f),clearTimeout:i=>{if(i)later[i-1]=null},queueMicrotask:f=>f()});
 c.window=c;c.ipc={postMessage:t=>sent.push(JSON.parse(t).ask)};vm.runInContext(js,c);
 // Whatever waits is done, one after the other, until nothing waits any more.
 const rest=(most=1e6)=>{for(let k=0;k<most;k++){const i=later.findIndex(f=>f);if(i>=0){const f=later[i];later[i]=null;f()}else if(frames.length){const all=frames;frames=[];all.forEach(f=>f())}else return}};
 const last=op=>sent.findLast(a=>a.op===op);
 return {c,sent,last,rest,pass(ms){now+=ms},type(){typing()},async open(blocks,{file={},on={},whole=true,lines=[],...head}={}){
  const host=new Node('div'),v=c.FileView.open(host,{handle:'s:1',name:'a.docx',kind:'docx',words:['fähre'],...file},on),id=last('open').view;
  const tell=(op,data)=>c.tells({view:id,op,...JSON.parse(JSON.stringify(data))});
  tell('opened',{paper:{...HEAD,...head},limits:null});
  const f={host,v,id,tell,end(){tell('beside',{lines})},scroll:host.find('fvScroll')[0],marks:()=>host.find('fvMarks').flatMap(m=>m.kids),shown:()=>host.find('fvBuilt').map(seen),
   // Every page, by scrolling to it.
   async pages(){const all=[];for(let n=1;n<=v.count();n++)all.push(await f.at(n));return all},
   async at(n){v.go({v:1,form:'pages',page:n,top:0,zoom:0});rest();await new Promise(setImmediate);rest();const box=host.find('fvPage').find(p=>p.attrs['aria-label']==='Page '+n);return box&&seen(box)}};
  v.count=()=>Math.round(host.find('fvPage').length&&f.sizes());f.sizes=()=>{const label=host.find('fvPage').at(-1);return +label.attrs['aria-label'].slice(5)};
  if(blocks.length)tell('piece',{blocks});if(whole){f.end();rest()}return f}};
}
// What somebody sees of a page: not what belongs to the one before or after.
const seen=n=>{let out='';const go=k=>{if(k instanceof Text)out+=k.data;else if(!['fvwGone','fvMarks','fvUnseen'].some(c=>k.classList.contains(c))){if(k.localName==='p'&&out&&!out.endsWith('|'))out+='|';k.kids.forEach(go)}};go(n);return out};
const RUN={font:'Arial',far:'',size:10,color:null,bold:false,italic:false,under:0,struck:false,caps:0,raise:0,apart:0,mark:null,back:false};
const PARA={align:0,left:0,right:0,first:0,before:0,after:0,line:[1,20],close:false,next:false,whole:false,page:false,lone:false,fill:null,edges:[null,null,null,null,null],back:false,tabs:[],style:0};
// Ten lines of twenty letters.
const SHEET={size:[300,300],margin:[50,50,50,50],head:10,foot:10,kind:0,columns:[[200,0]],rule:false,heads:[[null,null,null],[null,null,null]],first:false,start:null,count:0,edges:[null,null,null,null],from_page:false,stands:0};
const HEAD={pieces:1,cut:false,tab:36,both:false,sides:false,mirrored:false,ground:null,runs:[RUN],paras:[PARA,{...PARA,next:true},{...PARA,page:true}],sections:[SHEET],heads:[],notes:[]};
const p=(...r)=>({p:0,mark:0,label:null,r:r.map(t=>typeof t==='string'?[0,t]:t)}),END={end:0};
const count=n=>Array.from({length:n},(_,i)=>p('Zeile '+(i+1)));
const cell=(at,...blocks)=>({at,span:[1,1],fill:null,edges:[null,null,null,null],inset:[0,0,0,0],anchor:0,turn:0,blocks});
const row=(cells,more={})=>({high:0,exact:false,head:false,whole:false,before:0,cells,...more});
const table=rows=>({t:{wide:[100,100],share:0,left:0,align:0,back:false,rows}});
// A file as the pages somebody turns over.
async function paged(blocks,more={}){
 const s=scene(),f=await s.open([...blocks,END],more),all=[];let n=1;
 for(let page;(page=await f.at(n))!==undefined&&n<60;n++)all.push(page);
 return {s,f,all};
}
test('the text goes on from page to page, each line once',async()=>{
 const {all}=await paged(count(25));
 assert.deepEqual(all.map(t=>t.split('|').length),[10,10,5]);
 assert.equal(all.join('|'),count(25).map(b=>b.r[0][1]).join('|'));
});
const long=n=>Array.from({length:n},(_,i)=>'wort'+String(i+1).padStart(2,'0')+' abcd efgh ij ').join('');
test('a paragraph is cut between its lines, and neither its first nor its last line stands alone',async()=>{
 // What belongs to another page keeps its room, line by line: as a sign it would stand in one.
 const s=scene(),root=new Node('body'),kit=s.c.FileView.kit.paper(root,JSON.parse(JSON.stringify(HEAD)),{more(){},done(){}});kit.add([...count(5),p(long(8)),END]);kit.end();s.rest();
 const gone=kit.show(1).element.find('fvwGone');assert.ok(gone.length&&gone.every(n=>n.className==='fvwGone'&&n.dataset.mute));
 const cut=await paged([...count(5),p(long(8))]);
 assert.deepEqual(cut.all.map(t=>(t.match(/wort/g)||[]).length),[5,3]);assert.equal(cut.all.map(t=>t.split('|').at(-1)).join(''),long(8));
 const last=await paged([...count(6),p(long(5))]);assert.deepEqual(last.all.map(t=>(t.match(/wort/g)||[]).length),[3,2]);
 const first=await paged([...count(9),p(long(5))]);assert.deepEqual(first.all.map(t=>(t.match(/wort/g)||[]).length),[0,5]);
});
test('a heading goes with the text below it, and a break ends its page',async()=>{
 const {all}=await paged([...count(9),{...p('Kopf'),p:1},p('Text'),p({break:'page'}),p('Ende')]);
 assert.deepEqual(all.map(t=>t.split('|').filter(x=>x).at(-1)),['Zeile 9','Text','Ende']);assert.match(all[1],/^Kopf/);
});
test('a text that began a page when it was printed begins one here',async()=>{
 const was=p({break:'was'},'Neu');
 assert.deepEqual((await paged([...count(7),p({break:'column'},'x'),was])).all.length,2);
 const full=await paged([...count(127),was,...count(3)]);
 assert.ok(full.all.some(t=>t.startsWith('Neu')),'also where a new part of the text begins');
});
test('every page has its head and its foot, with its own number and that of all pages',async()=>{
 const foot=[p('Seite ',{field:'page',r:0},' von ',{field:'pages',r:0})],sections=[{...SHEET,heads:[[0,null,null],[1,null,null]]}];
 const {all}=await paged(count(15),{heads:[[p('Hafen')],foot],sections});
 assert.deepEqual(all.map(t=>[t.includes('Hafen'),t.match(/Seite \d von \d/)?.[0]]),[[true,'Seite 1 von 2'],[true,'Seite 2 von 2']]);
});
test('a note stands at the foot of the page that names it',async()=>{
 const {all}=await paged([...count(12),p('Ebbe',{note:0}),...count(3)],{notes:[[p('Bei Niedrigwasser')]]});
 assert.deepEqual(all.map(t=>t.includes('Niedrigwasser')),[false,true]);
});
test('a long table goes on over the pages, each row once and its head on every page',async()=>{
 const rows=Array.from({length:22},(_,i)=>row([cell(0,p('R'+(i+1)+';')),cell(1,p('x'))]));
 const {all}=await paged([table([row([cell(0,p('Kopf')),cell(1,p('y'))],{head:true}),...rows])]);
 assert.ok(all.every(t=>t.includes('Kopf')));
 assert.deepEqual(all.join('').match(/R\d+/g),rows.map((_,i)=>'R'+(i+1)));
});
test('markup in a file stays text',async()=>{
 const {all}=await paged([p('<img src=x onerror=alert(1)>')]);assert.deepEqual(all,['<img src=x onerror=alert(1)>']);
});
test('a file without end has an end, and says that more is in it',async()=>{
 const s=scene(),root=new Node('body');let done=0;
 const kit=s.c.FileView.kit.paper(root,JSON.parse(JSON.stringify(HEAD)),{more(){},done(){done++}});
 kit.add(Array.from({length:6500},()=>({...p('x'),p:2})));kit.add([END]);kit.end();s.rest();
 assert.ok(done===1&&kit.pages.length<=6001,String(kit.pages.length));
 const said=n=>kit.show(n).element.find('fvUnseen').length;assert.deepEqual([said(0),said(kit.pages.length-1)],[0,1]);
});
test('what no page shows stands on a page of its own at the end',async()=>{
 const {all}=await paged([p('Text')],{lines:[['Bitte prüfen',false],['Weiß auf weiß',true]]});
 assert.deepEqual(all,['Text','Also in this file|Bitte prüfen|Hidden text|Weiß auf weiß']);
});
const FERRY='Die Fähre legt ab',ferry=[p('Fähre'),...count(25),p(FERRY),...count(5),END],LAST={words:['fähre'],at:{lines:[FERRY]}};
const opened=f=>f.host.find('fvMarks').flatMap(m=>m.kids).length;
test('it opens at the page that says what was found',async()=>{
 const s=scene(),f=await s.open(ferry,{file:LAST});
 assert.equal(f.v.state().page,3);assert.equal(opened(f),1);
 const apart=[1,2].map(i=>({...p('Seite '+i),p:2}));
 const later=async(line,all)=>(await scene().open([...all,END],{file:{words:['fähre'],at:{lines:[line]}}})).v.state().page>1;
 const start='In diesem langen Satz steht am Anfang immer dasselbe und erst danach etwas Neues,',line=start+' nämlich dass die Fähre heute früher ablegt';
 assert.ok(await later(line,[p(start+' oder auch nicht'),...apart,p(line)]),'its first words stand twice');
 const other=w=>'Um acht Uhr legt die Fähre '+w+' ab, weil der Wind zu stark ist und die Wellen zu hoch sind';
 assert.ok(await later(other('heute doch'),[p(other('morgen nicht')),...apart,p(other('heute doch'))]),'nearly the same stands before');
 assert.ok(await later(line+' und auch morgen wohl nicht im Hafen bleibt',[p('Eine Fähre'),...apart,p(start+' nämlich dass die Fähre'),...count(3)]),'only a part of it is on the page');
});
test('a document counts as being drawn until its last page is set, or it is closed',async()=>{
 const said=s=>s.sent.filter(a=>a.op==='stands').length;
 for(const close of [false,true]){
  const s=scene(),f=await s.open(count(400),{whole:false});for(let i=0;i<4000;i++)s.rest(1);assert.equal(said(s),0,'the end is not here yet');
  if(close)f.v.close();else{f.tell('piece',{blocks:[END]});f.end()}s.rest();assert.ok(said(s)>0);
 }
});
test('to look for the page that says what was found many sheets are not asked at one go',async()=>{
 const s=scene(),make=s.c.FileView.kit.paper;let shows=0;
 // Each sheet takes a while to say its words.
 s.c.FileView.kit.paper=(...a)=>{const kit=make(...a),show=kit.show;return {...kit,ended:kit.ended,show(n){shows++;s.pass(12);return show(n)}}};
 const f=await s.open([...count(400),p('Fähre'),END],{whole:false});f.end();let most=0;for(let i=0;i<4000;i++){const had=shows;s.rest(1);most=Math.max(most,shows-had)}
 assert.ok(most>0&&most<9,'at one go: '+most);assert.equal(opened(f),1);assert.ok(f.v.state().page>30);
});
test('a long file is shown before its last page is known, and does not promise how many there are',async()=>{
 const s=scene(),f=await s.open(count(125),{file:{words:['fähre'],at:{lines:[FERRY]}},whole:false});s.rest();
 assert.equal(f.host.find('fvBuilt').length,0,'the place may still come');
 s.pass(800);f.tell('piece',{blocks:count(125)});s.rest();
 assert.ok(f.host.find('fvBuilt').length>0);const label=()=>f.host.all().map(n=>n.kids.length===1&&n.textContent).find(t=>/^Page \d/.test(t||''));
 assert.match(label(),/^Page 1$/);
 f.tell('piece',{blocks:[p(FERRY),END]});f.end();s.rest();assert.equal(opened(f),1);assert.match(label(),/^Page \d+ of 26$/);assert.ok(f.v.state().page>20);
 // Somebody who reads already is not taken away from there.
 await stays();
});
const stays=async()=>{
 const s=scene(),f=await s.open(count(125),{file:LAST,whole:false});s.pass(800);f.tell('piece',{blocks:count(125)});s.rest();
 f.host.find('fileView')[0].fire('pointerdown');f.tell('piece',{blocks:[p(FERRY),END]});f.end();s.rest();
 assert.equal(f.v.state().page,1);
};
const shot={size:[100,50],items:[{at:[0,0,100,50],turn:0,flip:[false,false],paths:[{d:[0,0,0,1,9,9],fill:true,light:0,line:false}],fill:{picture:4,cut:[0,0,0,0],clear:1000,tile:false},line:null,text:null}],boxes:[],place:null};
const asks=s=>s.sent.filter(a=>a.op==='want').flatMap(a=>a.pages);
test('a picture is asked for once, as wide as it is shown, and one that cannot be read never again',async()=>{
{
 const s=scene(),f=await s.open([p('Text',{thing:shot,r:0}),END]);
 assert.deepEqual(asks(s).map(a=>a.page),[4]);assert.ok(asks(s)[0].width>=100);
 assert.equal(f.host.all().filter(n=>n.attrs.href?.startsWith('data:image/png')).length,0);
 f.tell('picture',{page:4,asked:asks(s)[0].width,picture:{png:'AAAA',wide:800,high:400}});s.rest();
 assert.equal(f.host.all().filter(n=>Object.values(n.attrs).some(a=>a.startsWith('data:image/png'))).length,1);
 assert.equal(asks(s).length,1);
}
{
 // One that a sheet shows many times is loaded a few times.
 const s=scene(),f=await s.open([p('Text',...Array.from({length:20},()=>({thing:{...shot,size:[9,9],items:Array.from({length:10},()=>shot.items[0])},r:0}))),END]);
 f.tell('picture',{page:4,asked:asks(s)[0].width,picture:{png:'AAAA',wide:800,high:400}});s.rest();
 const n=f.host.all().filter(n=>Object.values(n.attrs).some(a=>a.startsWith('data:image/png'))).length;assert.ok(n&&n<40,'loaded '+n);
}
{
 // One that cannot be read leaves its frame, also when it is looked at more closely.
 const s=scene(),f=await s.open([p('Text',{thing:shot,r:0}),END]);
 f.tell('picture',{page:4,asked:asks(s)[0].width,picture:null});s.rest();f.v.zoom(2);s.rest();
 assert.equal(asks(s).length,1);assert.match(seen(f.host.find('fvBuilt')[0]),/Picture/);
}
});
test('a view that stands still gives its helper back once its pictures are there',async()=>{
 const s=scene(),f=await s.open([p('Text',{thing:shot,r:0}),END]);f.v.level('still');s.rest();
 assert.equal(s.last('close'),undefined);
 f.tell('picture',{page:4,asked:asks(s)[0].width,picture:{png:'AAAA',wide:800,high:400}});s.rest();
 assert.equal(s.last('close')?.view,f.id);assert.equal(f.host.find('fvBuilt').length,1);
});
test('a Word file whose pictures were asked for anew and refused comes with Try again, at the page that was read',async()=>{
 const pages=[...Array(40)].flatMap((_,i)=>p('Zeile '+i)),all=[...pages,p('Text',{thing:shot,r:0}),END],s=scene(),f=await s.open(all,{file:{words:[]}});
 await f.at(3);const {page}=f.v.state();assert.equal(page,3);f.tell('failed',{message:'It broke',again:true});s.rest();
 assert.equal(f.host.find('fvPage').length,0);assert.equal(f.v.state().page,3);
 f.host.all().find(n=>n.localName==='button'&&n.textContent==='Try again').fire('click');const view=s.last('open').view,tell=(op,data)=>s.c.tells({view,op,...JSON.parse(JSON.stringify(data))});
 tell('opened',{paper:HEAD,limits:null});tell('piece',{blocks:all});tell('beside',{lines:[]});s.rest();
 assert.ok(f.host.find('fvBuilt').length>0);assert.equal(f.v.state().page,3);
});
test('for its row the first page is built small with its pictures, before the rest of the file has come',async()=>{
 const s=scene(),host=new Node('span'),said=[];s.c.FileView.cover(host,{handle:'s:1',name:'a.docx',kind:'docx',wide:150},{ready:r=>said.push(r.high),failed(){said.push('failed')}});
 const id=s.last('open').view,tell=(op,data)=>s.c.tells({view:id,op,...JSON.parse(JSON.stringify(data))});
 tell('opened',{paper:HEAD,limits:null});tell('piece',{blocks:[p('Text',{thing:shot,r:0}),...count(400)]});
 for(let i=0;i<200&&!asks(s).length;i++)s.rest(1);
 assert.deepEqual(asks(s).map(a=>a.page),[4]);assert.ok(asks(s)[0].width<=150,'small');assert.deepEqual(said,[]);
 tell('picture',{page:4,asked:9,picture:{png:'AAAA',wide:800,high:400}});await new Promise(setImmediate);s.rest();
 assert.deepEqual(said,[150]);assert.equal(s.last('close')?.view,id);const text=seen(host.find('fvBuilt')[0]);assert.match(text,/Zeile 1[|]/);assert.doesNotMatch(text,/Zeile 12/);
 assert.equal(host.all().filter(n=>Object.values(n.attrs).some(a=>String(a).startsWith('data:image/png'))).length,1);
});
// A Word file in its row, step by step; what was made is counted.
function covered(blocks,more={}){
 const s=scene(),host=new Node('span'),said=[],made=[],make=s.c.document.createElement;s.c.document.createElement=n=>{made.push(n);return make(n)};
 s.c.FileView.cover(host,{handle:'s:1',name:'a.docx',kind:'docx',wide:150},{ready(){said.push('ready')},failed(r){said.push(r.later?'later':'never')}});
 const id=s.last('open').view,tell=(op,data)=>s.c.tells({view:id,op,...JSON.parse(JSON.stringify(data))});
 tell('opened',{paper:{...HEAD,...more},limits:null});tell('piece',{blocks});tell('beside',{lines:[]});return {s,host,said,made};
}
test('while somebody types nothing is made for a small picture, wherever it stands; it goes on after that',()=>{
 let steps=0;
 for(let at=0;at<60;at++){
  const {s,said,made}=covered([...count(30),END]);s.rest(at);if(said.length){steps=at;break}
  s.type();const had=made.length;s.rest(40);assert.equal(made.length,had,'after '+at+' steps');assert.deepEqual(said,[]);
  s.pass(700);s.rest();assert.deepEqual(said,['ready'],'after '+at+' steps');
 }
 assert.ok(steps>5,'in pieces: '+steps);
});
test('a small picture that would hold the window is not made, and of a long file only the first sheet',()=>{
 const cell=blocks=>({t:{wide:[100],share:0,left:0,align:0,back:false,rows:[{high:0,exact:false,head:false,whole:false,before:0,cells:[{at:0,span:[1,1],fill:null,edges:[null,null,null,null],inset:[0,0,0,0],anchor:0,turn:0,blocks}]}]}});
 let deep=cell([p('x')]);for(let i=0;i<9;i++)deep=cell([deep]);
 for(const [name,blocks,more] of [['tables in tables',[deep,END]],['an endless head',[p('Text'),END],{sections:[{...SHEET,heads:[[0,null,null],[null,null,null]]}],heads:[count(300)]}]]){
  const {s,said}=covered(blocks,more);s.rest();assert.deepEqual(said,['never'],name);
 }
 const {s,said}=covered([p('a\t'.repeat(3000)),END]);s.rest();assert.deepEqual(said,['ready']);
 const tabs=JSON.stringify(s.c.FileView.kit.paperStart(Array.from({length:9},()=>p('a\t'.repeat(200))),JSON.parse(JSON.stringify(HEAD)),30000,true).blocks).split('\\t').length;assert.ok(tabs>50&&tabs<700,'tabs: '+tabs);
 const long=covered([...count(370),END]);long.s.rest();assert.deepEqual(long.said,['ready']);const set=long.made.filter(n=>n==='p').length;assert.ok(set<100,'paragraphs: '+set);
 const two=covered([p('Eins',{break:'page'}),deep,END]);two.s.rest();assert.deepEqual(two.said,['ready'],'what stands on the next sheet counts for nothing');
});
// How many paragraphs are made at one go, step by step.
const goes=async(blocks,each)=>{
 const s=scene();let now=0,made=0;const was=s.c.document.createElement;s.c.performance={now:()=>now};s.c.document.createElement=n=>{if(n==='p'){made++;now+=each}return was(n)};
 const f=await s.open([...blocks,END],{whole:false}),all=[];f.end();for(let i=0;i<3000;i++){const before=made;s.rest(1);if(made>before)all.push(made-before)}
 s.rest();return {all,pages:await f.pages()};
};
test('where text takes long to be set, less of it is set at one go, and the pages stay the same',async()=>{
 const quick=await goes(count(500),0),slow=await goes(count(500),20);assert.ok(Math.max(...quick.all)>99,'at one go '+quick.all);
 assert.ok(Math.max(...slow.all.slice(2,-1))<20,'at one go '+slow.all);assert.deepEqual(slow.pages,quick.pages);
});
test('of letters that have to be looked for only some come at one go',async()=>{
 let k=0x4e00;const rare=Array.from({length:120},()=>p(String.fromCodePoint(...Array.from({length:100},()=>k++)))),known=rare.map(()=>p('一'.repeat(100)));
 const [first]=(await goes(rare,1)).all;assert.ok(first>30&&first<70,'at one go '+first);assert.ok((await goes(known,1)).all[0]>100,'the same ones again cost nothing');
});
test('a page that holds the window is shown without its things, or as its words',async()=>{
 const wide={...SHEET,size:[20100,1100],columns:[[20000,0]]};
 const look=async(blocks,cost,more={})=>{
  const s=scene(),f=await s.open([],{whole:false,sections:[wide],...more});let now=0;s.c.performance={now:()=>now};const was=s.c.requestAnimationFrame;s.c.requestAnimationFrame=g=>was(()=>{g();now+=cost(f.host.find('fvBuilt')[0])});s.c.document.hidden=false;
  f.tell('piece',{blocks:[...blocks,END]});f.end();for(let i=0;i<60;i++){s.rest();await new Promise(setImmediate)}return f};
 const text=Array.from({length:30},()=>p('Die Fähre '+'legt ab '.repeat(200)));
 const f=await look(text,()=>900),[words]=f.host.find('fvSpoken');assert.match(words?.textContent||'',/^This page can’t be shown as it looks\. These are its words\.Die Fähre/);assert.ok(f.v.matches().count>0);
 const quick=await look(text,()=>16);assert.deepEqual([quick.host.find('fvSpoken').length,quick.v.matches().count],[0,30]);
 const shape={at:[0,0,30,30],turn:0,flip:[false,false],paths:[{d:[0,0,0,1,30,0,1,30,30,3],fill:true,light:0,line:false}],fill:{color:[1,2,3,1000]},line:null,text:null},place={x:{from:'page',by:0,to:0},y:{from:'page',by:0,to:0},wrap:0,under:true,z:1};
 const some=Array.from({length:12},()=>p('Die Fähre',{thing:{size:[30,30],items:[shape],boxes:[],place},r:0})),x=await look([...some,...text],n=>n?.find('fvThing').some(k=>k.style.display!=='none')?900:16);assert.equal(x.host.find('fvSpoken').length,0);assert.ok(x.host.find('fvMissing').length>9);
});
test('where the pages cannot be made, its words stand in the same place',async()=>{
 const s=scene(),f=await s.open([],{whole:false});f.tell('words',{});s.rest();
 const again=s.last('open');assert.notEqual(again.view,f.id);assert.ok(again.words);
});
test('a paragraph without end goes on in further ones, from a line or a word, and loses no letter',async()=>{
 const s=scene(),root=new Node('body'),text=Array.from({length:9000},(_,i)=>i%700===0?'reihe\n':'wort'+i+' ').join('');
 const kit=s.c.FileView.kit.paper(root,JSON.parse(JSON.stringify(HEAD)),{more(){},done(){}});kit.add([p(text),END]);kit.end();s.rest();
 let all='',most=0;for(let n=0;n<kit.pages.length;n++){const {element}=kit.show(n);all+=seen(element);most=Math.max(most,element.textContent.length)}
 const each=t=>[...new Set(t.match(/wort\d+/g))];assert.deepEqual(each(all),each(text));assert.ok(most<30000,'a page holds '+most);
});

// ---- what has no end
const paperOf=(blocks,more={})=>{const s=scene(),root=new Node('body'),kit=s.c.FileView.kit.paper(root,JSON.parse(JSON.stringify({...HEAD,...more})),{more(){},done(){}});kit.add(JSON.parse(JSON.stringify(blocks)));kit.end();return {s,root,kit}};
const told=kit=>kit.pages.map((_,n)=>seen(kit.show(n).element)).join('|'),black=[1,'solid',[0,0,0,1000],0];
test('a cell without end goes on in further rows, with no line between them, and no word is lost',()=>{
 const s=scene(),tame=list=>JSON.parse(JSON.stringify(s.c.FileView.kit.paperTame(list,HEAD))),edges=[black,black,black,black,null];
 const [{t}]=tame([table([row([{...cell(0,p('Oben')),span:[1,2]},cell(1,p('Kopf'))]),row([{...cell(1,...count(900)),edges}])])]);
 assert.equal(t.rows.length,4);assert.equal(t.rows[0].cells[0].span[1],4,'the cell beside it reaches as far');
 const cells=t.rows.slice(1).map(r=>r.cells[0]);assert.deepEqual(cells.map(c=>c.edges.slice(0,4).map(e=>e?1:0).join('')),['1101','0101','0111']);
 assert.deepEqual(cells.flatMap(c=>c.blocks.map(b=>b.r[0][1])),count(900).map(b=>b.r[0][1]));
 const all=tame([table(Array.from({length:100},()=>row([cell(0,...count(50))])))]);assert.ok(all.length>3&&all.length<9,all.length+' tables');assert.equal(all.reduce((a,b)=>a+b.t.rows.length,0),100);
 let deep=table([row([cell(0,...count(3))])]);for(let i=0;i<60;i++)deep=table([row([cell(0,deep),...i<59?[]:[cell(1,...Array.from({length:50},()=>table(Array.from({length:50},()=>row([cell(0,p('Tief'))])))))]])]);
 const flat=tame([deep]),tables=JSON.stringify(flat).split('"rows"').length-1;assert.ok(tables<20,'tables in tables: '+tables);assert.equal(JSON.stringify(flat).split('Tief').length-1,2500);
 const usual=[table(Array.from({length:60},()=>row([cell(0,p('a')),cell(1,p('b'))]))),p('Text')];assert.deepEqual(tame(usual),usual,'a usual one stays as it is');
});
test('of a box or a head only as much is set as can be seen, and the rest stands at the end',()=>{
 const inBox={size:[100,50],items:[],place:null,boxes:[{at:[0,0,100,50],turn:0,frame:null,blocks:count(900)}]},{kit,s}=paperOf([p('Text',{thing:inBox,r:0}),END],{heads:[count(400).map(b=>({...b,r:[[0,b.r[0][1].replace('Zeile','Kopf')]]}))],sections:[{...SHEET,heads:[[0,null,null],[null,null,null]]}]});s.rest();
 const first=kit.show(0).element,p1=first.querySelectorAll('p').length;assert.ok(p1<700,'paragraphs on the first sheet: '+p1);
 const text=told(kit);for(const line of ['Zeile 1','Zeile 900','Kopf 1','Kopf 400'])assert.ok(text.includes(line+'|')||text.endsWith(line),line);assert.match(text,/Also in this file/);
});
test('heads that were set are not all kept',()=>{
 const heads=Array.from({length:300},(_,i)=>[p('Kopf '+i)]),sections=heads.map((_,i)=>({...SHEET,heads:[[i,null,null],[null,null,null]]})),blocks=heads.flatMap((_,i)=>[p('Text '+i),{end:i}]);
 const {kit,s}=paperOf(blocks,{heads,sections});s.rest();assert.equal(kit.pages.length,300);assert.ok(kit.kept()<=200,kit.kept());assert.match(seen(kit.show(0).element),/Kopf 0/);
});
test('a file asks for no more fonts and sizes than real ones do',()=>{
 const runs=Array.from({length:400},(_,i)=>({...RUN,size:5+i/10})),{kit,s}=paperOf([...runs.map((_,i)=>({...p(),r:[[i,'Wort']]})),END],{runs});s.rest();
 const sizes=new Set(kit.pages.flatMap((_,n)=>kit.show(n).element.querySelectorAll('span').map(x=>x.style.fontSize)));assert.ok(sizes.size>100&&sizes.size<=160,sizes.size);
});
test('things that cost too much to paint leave a frame, the sheet says so, and it is no picture in a row',()=>{
 const shape=more=>({at:[0,0,300,300],turn:0,flip:[false,false],paths:[{d:[0,0,0,1,300,0,1,300,300,1,0,300,3],fill:true,light:0,line:false}],fill:{color:[1,2,3,1000]},line:null,text:null,...more}),blend={blend:[[0,[1,2,3,1000]],[100,[4,5,6,1000]]],angle:0,round:null};
 const place={x:{from:'page',by:0,to:0},y:{from:'page',by:0,to:0},wrap:0,under:true,z:1},of=(n,more,boxes=[])=>({size:[300,300],items:Array.from({length:n},()=>shape(more)),boxes,place});
 const look=(...things)=>{const {kit,s}=paperOf([p('Text',...things.map(thing=>({thing,r:0}))),END]);s.rest();const el=kit.show(0).element;return [el.find('fvThing').length,el.find('fvMissing').length,el.find('fvUnseen').map(n=>n.textContent).join()]};
 assert.deepEqual(look(of(3,{fill:blend}),of(3,{fill:blend})),[6,0,'']);
 assert.deepEqual(look(...Array.from({length:3},()=>of(180,{fill:blend}))),[0,3,'Not everything on this page is shown'],'together they are too much');
 assert.deepEqual(look(of(30,{shadow:{x:3,y:3,blur:20,color:[0,0,0,400]}})),[30,0,'Not everything on this page is shown'],'without their shadows');
 const frame={inset:[0,0,0,0],anchor:'top',middle:false,wrap:true,turn:0,tilt:0};
 assert.equal(look(...Array.from({length:14},()=>of(0,{},[{at:[0,0,300,300],turn:0,frame,blocks:Array.from({length:390},()=>p('Zwanzig Buchstaben..'.repeat(4)))}])))[1],14,'many words over each other');
 const {s,said}=covered([p('Text',{thing:of(600,{fill:blend}),r:0}),END]);s.rest();assert.deepEqual(said,['never']);
});
test('a small picture stops where its sheet is full, or is none',()=>{
 // What it stops before would have to stand on this sheet.
 const sign={size:[1,1],items:[],boxes:[],place:null},many=Array.from({length:5},()=>p(...Array.from({length:30},()=>({thing:sign,r:0})))),{s,said}=covered([...many,END]);s.rest();assert.deepEqual(said,['never']);
 const full=covered([...count(300),END]);full.s.rest();assert.deepEqual(full.said,['ready']);
});
// ---- what stands beside the text
const at=(from,by,to=0)=>({from,by,to}),aside=(size,more={})=>({size,items:[],boxes:[],place:{x:at('column',0),y:at('text',0),wrap:1,away:[0,0,0,0],side:0,under:false,z:1,...more}});
const texted=(size,words,more)=>({...aside(size,more),boxes:[{at:[0,0,...size],turn:0,frame:null,blocks:[p(words)]}]});
const kept=page=>page.find('fvwAway').map(n=>[parseFloat(n.style.width),parseFloat(n.style.height)]);
test('a row that goes on over the page does so in each cell for itself',()=>{
 const high=n=>({thing:{size:[100,n],items:[],boxes:[],place:null},r:0}),lines=(k,n)=>Array.from({length:n},(_,i)=>p(k+(i+1)+';')),numbers=(k,n)=>lines(k,n).map(b=>b.r[0][1].slice(0,-1));
 const of=(...by)=>{const {kit,s}=paperOf([...count(5),table([row([cell(0,...lines('L',8)),cell(1,...by)]),row([cell(0,p('R1;')),cell(1,p('x'))])]),...lines('T',3),table([row([cell(0,...lines('M',5)),cell(1,p(high(50)),p('Nebenan'))])]),...lines('U',7),END]);s.rest();return [Array.from(kit.pages,(_,n)=>seen(kit.show(n).element)),kit.show(1).element.find('fvwTable')[0].up.style.top]};
 for(const by of [[p(high(90)),p('Daneben')],[p(high(90),'\nDaneben')]]){
  const [all,top]=of(...by);assert.match(all[0],/L4;/);assert.match(all[1],/Daneben/);
  // Every row stands in its place, also where a later one was divided before that page is seen.
  assert.equal(top,'-100px');  assert.match(all[1],/M2;/);assert.match(all[2],/Nebenan/);assert.equal(all.length,3);
  for(const [k,n] of [['L',8],['R',1],['T',3],['M',5],['U',7]])assert.deepEqual([...new Set(all.join('').match(RegExp(k+'\\d+','g')))],numbers(k,n));
 }
});
test('what stands beside the text is kept where no text follows it',()=>{
 const float={float:texted([100,40],'Beiwerk')},on=(...blocks)=>{const {kit,s}=paperOf([...blocks,END]);s.rest();return Array.from(kit.pages,(_,n)=>seen(kit.show(n).element).includes('Beiwerk'))};
 assert.deepEqual(on(p('Text'),float,table([row([cell(0,p('a')),cell(1,p('b'))])])),[true],'before a table');
 assert.deepEqual(on(p('Text'),float),[true],'at the end');assert.deepEqual(on(float),[true],'alone');
 assert.deepEqual(on({float:texted([100,40],'Beiwerk',{y:at('page',100)})}),[true],'alone, with a place on the sheet');
 assert.deepEqual(on(p('Text'),float,{...p('Neu'),p:2}),[false,true],'with the text that begins a page');
});
test('the text of a page goes around what its head has beside it, and what cannot begins below',()=>{
 const more={heads:[[p('Hafen',{thing:aside([80,60]),r:0})]],sections:[{...SHEET,heads:[[0,null,null],[null,null,null]]}]},of=(...blocks)=>{const {kit,s}=paperOf([...blocks,END],more);s.rest();return Array.from(kit.pages,(_,n)=>kit.show(n).element)};
 const rows=t=>seen(t).match(/Zeile \d+|R\d+;/g).length,body=el=>el.find('fvwCut')[0],[one]=of(...count(10));
 assert.equal(rows(one),10,'it makes the head no higher');assert.deepEqual(kept(body(one)),[[80,20]]);
 const [first]=of(table(Array.from({length:20},(_,i)=>row([cell(0,p('R'+(i+1)+';')),cell(1,p('x'))]))));assert.match(seen(first),/R8;/);assert.doesNotMatch(seen(first),/R10;/,'a table');
});
test('beside a thing a paragraph keeps the room its number hangs out by',()=>{
 const paras=[PARA,{...PARA,left:30,first:-20}],{kit,s}=paperOf([{...p('Text',{thing:aside([60,60]),r:0}),p:1},END],{paras});s.rest();
 assert.equal(Math.max(...kept(kit.show(0).element).map(k=>k[0])),80);
});
test('the signs of a sign font are drawn in a font that has them',()=>{
 const {kit,s}=paperOf([{...p('Punkt'),label:{t:'•',r:1,align:0,then:2}},END],{runs:[RUN,{...RUN,font:'Symbol'}]});s.rest();
 assert.doesNotMatch(kit.show(0).element.find('fvwLabel')[0].style.fontFamily,/Symbol/);
});
test('where a page ends is not asked for at every line, and narrow cells count for the lines they make',()=>{
 const wide=Array.from({length:10},()=>20),words='ab '.repeat(200),rows=Array.from({length:3},()=>row(wide.map((_,i)=>cell(i,p(words)))));
 Range.asked=0;const {kit,s}=paperOf([{t:{...table(rows).t,wide}},END]);s.rest();
 assert.ok(kit.pages.length>80,String(kit.pages.length));const each=Range.asked/kit.pages.length;assert.ok(each<200,'asked for each page: '+each);
 assert.ok(told(kit).match(/a/g).length>=3*10*200);
 const partsOf=wide=>JSON.parse(JSON.stringify(s.c.FileView.kit.paperTame(JSON.parse(JSON.stringify([{t:{...table(Array.from({length:3},()=>row(Array.from({length:10},(_,i)=>cell(i,...Array.from({length:8},()=>p('ab '.repeat(100)))))))).t,wide:Array(10).fill(wide)}}])),HEAD))).reduce((a,b)=>a+1+b.t.rows.length,0);
 assert.equal(partsOf(100),4,'one table of three rows');assert.ok(partsOf(10)>4,'parts: '+partsOf(10));
});
test('endless things beside the words of a head count as one on each page',()=>{
 const {kit,s}=paperOf([...count(30),END],{heads:[[p('H',...Array.from({length:100},(_,i)=>({thing:aside([80,60+i/4]),r:0})))]],sections:[{...SHEET,heads:[[0,null,null],[null,null,null]]}]});s.rest();
 for(const n of [0,1])for(const own of kit.show(n).element.find('fvwCut').flatMap(c=>c.find('fvwAway')))assert.equal(own.style.shapeOutside.split(',').length,4)
});
test('beside another file a page without head and foot says that it has none',async()=>{
 const f=await scene().open([...count(15),END],{sections:[SHEET]}),got=[];f.v.pair({said(d){got.push(d)},moved(){},stood(){}});await f.at(1);
 const {parts}=got.at(-1);assert.equal(parts.length,2);for(const x of parts){assert.ok(x.text.trim());assert.equal(x.rim,x.text.length,'its first and last lines are not guessed to be a head')}
});
test('beside another file a page says which of its words are its head and foot',async()=>{
 const sections=[{...SHEET,heads:[[0,null,null],[null,null,null]]}],f=await scene().open([...count(15),END],{heads:[[p('Hafen')]],sections}),got=[];f.v.pair({said(d){got.push(d)},moved(){},stood(){}});await f.at(1);
 const {parts}=got.at(-1);assert.equal(parts.length,2);assert.ok(parts.every(x=>x.text.slice(x.rim).trim()==='Hafen'),JSON.stringify(parts.map(x=>[x.rim,x.text.slice(-20)])));
});
