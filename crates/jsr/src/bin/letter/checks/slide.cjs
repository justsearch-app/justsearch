// Slides as they look, with a small stand-in for the page. No browser or test dependency.
// node --test crates/jsr/src/bin/letter/checks/slide.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const read=n=>fs.readFileSync(path.join(__dirname,'..',n),'utf8');
let js=require('./scripts.cjs')('text','slide');
// Fault injection here mutates the test copy in memory, never the shipped asset.
const plants={
 'small-picture-stands-too-early':['held.push(draws(id))','{}'],
 'slide-stands-before-its-pictures':['const built=draws(id());','const built=()=>{};'],
 'small-pictures-in-spite':['!bare&&',''],
 'shadows-without-limit':['shadow:c.shadow<=MOST.shadow','shadow:true'],
 'blur-weighed-as-its-shape':['item,page,3*s.blur','item,page,0'],
 'changed-colours-without-limit':['tone:c.tone<=MOST.tone','tone:true'],
 'dashes-without-limit':['dash:c.dash<=MOST.dash','dash:true'],
 'slide-however-heavy':['c.all<=COST?ease:c.rest<=COST?NONE:null','c.all<=COST?ease:NONE'],
 'lost-shadows-unsaid':['if(data.cut||less||','if(data.cut||'],
 'range-for-every-word':['range??=document.createRange();','range=document.createRange();'],
 'heavy-slide-on-a-card':['p.slide?.spoken||!v.sizes[n]','!v.sizes[n]'],
 'heavy-slide-empty':['slide||kit.spoken(kit.said(data.slide.items,[...data.slide.notes,...data.slide.unseen||[],...more]),data.slide.size,changed)',"slide||kit.spoken([],data.slide.size,changed)"],
 'refused-slide-without-words':["else if((data.lines?.length||more.length)&&v.sizes[n])","else if(false)"],
 'picture-words-lost':['p.words=[...p.slide.words(),...inPicture(p.read,p.slide.photo,p.slide.size)]','p.words=[...p.slide.words()]'],
 'picture-words-lost-in-the-row':['.concat(inPicture(data.read,slide.photo,slide.size))',''],
 'picture-words-anywhere':['const sure=read.every(([,at])=>inside(at))&&!lying.on(photo,size,read)','const sure=true'],
 'picture-words-lost-with-the-look':['...data.slide.unseen||[],...more]','...data.slide.unseen||[]]'],
 'slides-called-pages':["kind==='pptx'?all?","false?all?"],
 'number-of-the-slide-above':['const n=v.at?.[0],y=scroll.scrollTop;return n!==undefined&&','const n=v.at?.[0],y=scroll.scrollTop;return false&&'],
 'cuts-in-cuts-without-end':['.slice(-DEEP)',''],
 'straight-cuts-not-joined':['all.push({box:box?','all.push({box:false?'],
 'cut-away-and-still-drawn':['if(box&&(box[2]<=box[0]||box[3]<=box[1]))continue','if(false)continue'],
 'every-font-looked-for':['const MANY=60;','const MANY=1e9;'],
 'box-after-box-made-to-fit':['of rounds(Infinity)','of rounds(1)'],
 'made-to-fit-without-end':['if(performance.now()>until)break','if(false)break'],
 'many-things-at-once':['let at=0,room=FIRST,','let at=0,room=1e9,'],
 'laid-out-before-it-is-parted':['begin=p.slide&&!p.watched?comes(n,p):null;','begin=p.slide&&!p.watched?()=>comes(n,p)():null;'],
 'slow-at-first-for-good':['if(spent>DEAR)return go(once);','if(spent>DEAR)return go(over);'],
 'slow-known-by-its-row':['const slowly=n=>[v.same||file.handle,n].join();','const slowly=n=>[file.handle,n].join();'],
 'cover-tries-the-slow-one':['if(slow.has([data.same,page-1].join()))return fail(false);',''],
 'row-tries-the-slow-one':['(slow.has(slowly())||mass(data.slide,WHOLE)>WHOLE)','mass(data.slide,WHOLE)>WHOLE'],
 'two-heavy-pages-at-once':['if(holds!==mine||busy())','if(busy())'],
 'every-heavy-page-tried':['slow.get(slowly(-1))>=SEVERAL','false'],
 'long-text-made-to-fit':['if(n.fits?.length&&n.heft<=EASY)ends','if(n.fits?.length)ends'],
 'costly-page-stands-unseen':['?.cost>COSTLY','?.cost>1e9'],
 'words-cut-unsaid':["p.image.append(make('span','fvUnseen low',t('Not everything is shown')));return ended()","return ended()"],
 'standstill-unseen':['if(spent>DEAR)return go(once);',''],
 'late-painting-unseen':['FRAMES=4','FRAMES=1'],
 'slow-slide-drawn-again':['slow.has(slowly(n))||mass(','false||mass('],
 'slide-however-much':['||mass(data.slide,WHOLE)>WHOLE?','?'],
 'row-however-much':['&&heft(slide.element)<=PIECE',''],
 'pen-without-its-width':["Math.max(line?.width||0,.75));reach",'0);reach'],
 'drawn-pen-without-its-width':['extent(p.d,page,sx,sy,wide)','extent(p.d,page,sx,sy)'],
 'picture-loaded-everywhere':['if(++lent.again<=AGAIN&&','if(true&&'],
 'large-picture-loaded-again':['&&(lent.spare-=url.length)>=0',''],
 'repeated-picture-whole':["viewBox:part.join(' ')","viewBox:'0 0 1 1'"],
 'repeated-tile-loaded':['const had=pattern(p.url);','const had=null;'],
 'repeated-pictures-nowhere':['holder.append(lent.defs);host.prepend(holder)',''],
 'repeated-picture-over-its-shape':['const plain=fill.clear>=1000&&','const plain=true||'],
 'lender-of-many-pages-unused':['lent=own||lender();','lent=lender();'],
 'lent-picture-made-anew':['if(own&&p.shown)','if(false)'],
 'switched-off-shape-lost':['...(data.unseen||[]).map(','...[].map('],
 'words-beside-unsaid':['const off=i=>','const off=i=>false&&'],
 'button-for-what-nobody-wrote':["if(!notes.length)b.style.display='none';",''],
 'yellow-lost-in-the-move':['globalThis.StaticRange?new StaticRange(r):r','r'],
 'label-over-the-words':["const free=(x,y)=>!","const free=(x,y)=>true||!"],
 'slides-or-nothing':["else if(data.op==='words'&&instead)instead();",''],
 'fallback-asks-the-same':["!shown.pages?{plain:true}:file.built?","!shown.pages?{plain:true}:false?"],
 'slides-in-spite':["(TEXTS.includes(file.kind)&&!looks||!shown.pages))return kit.text(","TEXTS.includes(file.kind)&&!looks)return kit.text("],
 'broken-word-in-one-box':['[...range.getClientRects()]','[range.getBoundingClientRect()]'],
 'bold-cuts-the-word':["before='';done=m.index","before=' ';done=m.index"],
 'paragraphs-run-together':["['P','BR','TD','text']","['text']"],
 'bullet-is-a-word':["n.classList?.contains('fvSign')","false"],
 'notes-stay-shut':['if(p.found[v.at[1]][0][5]&&!p.slide.notes.isOpen())','if(false)'],
 'marks-over-shut-notes':['m.filter(x=>!x[5]||pane&&x[1]','m.filter(x=>true||pane&&x[1]'],
 'sharper-slide-shuts-notes':['if(had?.slide?.notes?.isOpen())','if(false)'],
 'sharper-slide-loses-marks':['read:data.read,scan:false,plain,','read:data.read,scan:false,plain,watched:!!had&&!image.spoken,'],
 'plain-slide-asked-again':['had.error||had.plain||','had.error||'],
 'all-text-made-small':['if(f.fits&&f.columns<2)','if(f.columns<2)'],
 'wide-text-spills':['if(f.fits&&f.columns<2)','if(false)'],
 'hidden-slide-unsaid':['if(data.hidden)el.append','if(false)el.append'],
 'gap-looks-complete':["const gone=item.missing||","const gone=null&&item.missing||"],
 'lost-picture-unsaid':["!pictures[item.fill.picture]?{kind:'picture',words:[]}:null","false?{kind:'picture',words:[]}:null"],
 'cut-slide-unsaid':['if(data.cut||','if('],
 'missing-words-spill':['if(m.fit)fits.push(m.fit)',''],
 'empty-lines-shrink-it':["const said=full(all);",'const said=all;'],
 'drawn-as-an-icon':["n.style.width=Math.max(w,1)+'px';",''],
 'one-line-broken':["area.className+=' long';",''],
 'drawing-without-its-cuts':['if(p.clip!==last){last=p.clip;','if(false){last=p.clip;'],
 'drawn-word-is-none':["'BR','TD','text']","'BR','TD']"],
 'drawn-word-by-its-range':['stands=n.parentElement.stands','stands=null'],
 'drawn-word-marked-short':['stretched?p.long/','false?p.long/'],
 'letters-without-their-line':['if(r.edge)x.webkit','if(false)x.webkit'],
 'painted-ground-lost':['if(r.mark)x.background','if(false)x.background'],
 'blend-from-the-middle':['cx:far[0]*w,cy:far[1]*h','cx:w/2,cy:h/2'],
 'lost-part-unsaid':['item.drawing&&holed(item.drawing,pictures)||','false||'],
 'tone-lost':['if(all.length&&n.children.length)','if(false)'],
 'size-forgets-the-point':["box?.style.setProperty('--scale',scale(n));",''],
 'row-without-its-notes':['notes(all,file.lines)||',''],
 'found-word-hidden':['for(const r of own){lit.add(r);p.lit.push(r)}',''],
 'found-word-hidden-in-the-row':['for(const r of rs)lit.add(r);',''],
 'cover-keeps-the-helper':["done=true;release();say('ready'","done=true;say('ready'"],
 'cover-other-slide':["else if(data.op==='opened'){page=clamp(file.at?.page||1,1,data.sizes.length);if(slow","else if(data.op==='opened'){if(slow"],
 'cover-however-large':['if(mass(data.slide,fair()/2)>fair()/2)return fail(false);',''],
 'cover-forgets-it-was-slow':['if(took>BUSY)fair=','if(false)fair='],
 'cover-made-to-fit-for-ever':['if(++rounds>ROUNDS)','if(false)'],
 'cover-made-to-fit-at-once':['fitting:()=>rounds(SOME)','fitting:()=>rounds(Infinity)'],
 'cover-fonts-at-once':['n.getBoundingClientRect();setTimeout(next,0);','n.getBoundingClientRect();next();'],
 'cover-silent':["else fail(data.op==='failed'||data.op==='trouble');","else if(data.op==='failed')fail(true);"],
 'found-laid-anew-nothing':['h.clear();for(const r of all)h.add(r)',''],
 'row-shows-nothing':['return instead();\n','return;\n'],
};
if(process.env.JSR_SLIDE_PLANT){
 const [before,after]=plants[process.env.JSR_SLIDE_PLANT]||[];
 assert.ok(before&&js.split(before).length===2,'known, unique control mutation');js=js.replace(before,()=>after);
}
class Text{constructor(data){this.data=data;this.nodeType=3;this.nodeName='#text'}get parentElement(){return this.up||null}get textContent(){return this.data}remove(){if(this.up){this.up.kids.splice(this.up.kids.indexOf(this),1);this.up=null}}}
class Node{
 constructor(name){Object.assign(this,{localName:name,nodeName:name.toUpperCase(),nodeType:1,kids:[],attrs:{},handlers:{},dataset:{},hidden:false,className:'',scrollTop:0,scrollLeft:0,clientWidth:832,clientHeight:700,vars:{}});
  const vars=this.vars;this.style={setProperty(k,v){vars[k]=v}};const has=()=>new Set(this.className.split(/\s+/).filter(Boolean));
  this.classList={contains:c=>has().has(c),add:c=>this.classList.toggle(c,true),remove:c=>this.classList.toggle(c,false),toggle:(c,on)=>{const s=has();on?s.add(c):s.delete(c);this.className=[...s].join(' ')}}}
 get parentElement(){return this.up||null} get textContent(){return this.kids.map(k=>k.textContent).join('')} set textContent(v){this.replaceChildren(String(v))}
 // Letters of a drawing, before anything stretches them: four wide, ten high.
 getExtentOfChar(i){return {x:+this.attrs.x+i*4,y:+this.attrs.y-8,width:4,height:10}}
 // As high as its lines at their size, twenty to a line.
 // Each paragraph of a frame below the last, after its padding.
 get offsetTop(){const at=this.up?this.up.children.indexOf(this):0;return 5+at*parseFloat(this.up?.style.fontSize||12)*1.35}
 get offsetHeight(){Node.asked?.(this);if(this.up?.classList.contains('fvMissing'))return parseFloat(this.up.style.fontSize||12)*1.35;const p=this.all().filter(n=>n.localName==='p');return p.length?p.reduce((a,n)=>a+Math.ceil(n.textContent.length/LINE)*parseFloat(n.style.fontSize)*1.2,0):parseFloat(this.style.height)||0}
 get scrollHeight(){return this.children.length*parseFloat(this.style.fontSize||12)*1.35+10}
 set innerHTML(_){throw Error('markup')} get childNodes(){return this.kids} get children(){return this.kids.filter(k=>k instanceof Node)}
 append(...v){for(let k of v){if(!(k instanceof Node||k instanceof Text))k=new Text(String(k));k.remove();k.up=this;this.kids.push(k)}}
 prepend(...v){const old=[...this.kids];this.kids=[];this.append(...v);this.kids.push(...old)}
 replaceChildren(...v){for(const k of this.kids)k.up=null;this.kids=[];this.append(...v)}
 insertBefore(k,at){k.remove();k.up=this;const i=at?this.kids.indexOf(at):this.kids.length;this.kids.splice(i,0,k)}
 remove(){if(this.up){this.up.kids.splice(this.up.kids.indexOf(this),1);this.up=null}}
 closest(q){let n=this;const is=n=>q[0]==='.'?n.classList.contains(q.slice(1)):n.localName===q;while(n&&!is(n))n=n.up;return n||null}
 all(){return this.children.flatMap(k=>[k,...k.all()])} find(c){return this.all().filter(n=>n.classList.contains(c))}
 contains(n){for(;n;n=n.up)if(n===this)return true;return false} setAttribute(k,v){this.attrs[k]=String(v);if(k==='class')this.className=String(v)} querySelectorAll(n){return this.all().filter(k=>k.localName===n)}
 getBoundingClientRect(){if(this.classList.contains('fvNotes'))return spot(0,400,720,540);const w=parseFloat(this.style.width)||0;return spot(0,0,w,parseFloat(this.style.height)||0)}
 addEventListener(k,f){(this.handlers[k]??=[]).push(f)} fire(k,ev={}){for(const f of this.handlers[k]||[])f({target:this,preventDefault(){},stopPropagation(){},...ev})}
 focus(){} select(){}
}
const LINE=20,spot=(left,top,right,bottom)=>({left,top,right,bottom,width:right-left,height:bottom-top});
// Ten to a letter, twenty letters to a line; every paragraph begins one, those of the notes at 410.
class Range{
 setStart(n,i){this.n=n;this.a=i} setEnd(n,i){this.b=i}
 getClientRects(){
  const p=this.n.up.closest('p')||this.n.up.closest('text'),root=p.closest('.fvNotes')||p.closest('.fvFace'),all=root.all().filter(n=>n.localName===p.localName);
  let top=root.classList.contains('fvNotes')?410:10;for(const q of all){if(q===p)break;top+=20*Math.ceil(q.textContent.length/LINE)}
  let at=0;for(const t of p.all().flatMap(n=>n.kids).filter(k=>k instanceof Text)){if(t===this.n)break;at+=t.data.length}
  const out=[];for(let i=at+this.a;i<at+this.b;){const line=Math.floor(i/LINE),end=Math.min(at+this.b,(line+1)*LINE);out.push(spot((i-line*LINE)*10,top+line*20,(end-line*LINE)*10,top+line*20+20));i=end}
  return out;
 }
 getBoundingClientRect(){const r=this.getClientRects();return r.length?spot(Math.min(...r.map(x=>x.left)),r[0].top,Math.max(...r.map(x=>x.right)),r.at(-1).bottom):spot(0,0,0,0)}
}
function scene(){
 const sent=[],later=[];let frames=[];
 const c=vm.createContext({console:{error(e){throw e}},hear(_,f){c.tells=f},list:{little:null},devicePixelRatio:1,performance,NodeFilter:{SHOW_TEXT:4,SHOW_ELEMENT:1,FILTER_REJECT:2,FILTER_ACCEPT:1},
  document:{body:new Node('body'),createElement:n=>new Node(n),createElementNS:(_,n)=>Object.assign(new Node(n),{nodeName:n}),activeElement:null,addEventListener(){},createRange:()=>new Range(),
   createTreeWalker(root,_,{acceptNode}){const all=[],go=n=>{for(const k of n.kids){if(acceptNode(k)===2)continue;all.push(k);if(k.kids)go(k)}};go(root);return {nextNode:()=>all.shift()||null}}},
  Image:class extends Node{constructor(){super('img')}},ResizeObserver:class{observe(){}disconnect(){}},requestAnimationFrame:f=>frames.push(f),
  setTimeout:f=>later.push(f),clearTimeout:i=>{if(i)later[i-1]=null},queueMicrotask:f=>f()});
 c.window=c;c.ipc={postMessage:t=>sent.push(JSON.parse(t).ask)};vm.runInContext(js,c);
 const draw=()=>{while(frames.length){const now=frames;frames=[];now.forEach(f=>f())}};
 const tell=async(view,op,data)=>{c.tells({view,op,...JSON.parse(JSON.stringify(data))});await new Promise(setImmediate);draw()};
 const last=op=>sent.findLast(a=>a.op===op);
 return {c,sent,draw,tell,last,turn(){const i=later.findIndex(f=>f);if(i<0)return;const f=later[i];later[i]=null;f()},rest(){for(let i=0;i<later.length;i++){const f=later[i];later[i]=null;f?.()}draw()},
  async open(file={},pages=1){
   const host=new Node('div'),v=c.FileView.open(host,{handle:'s:1',name:'a.pptx',kind:'pptx',words:['fähre'],...file},{}),id=last('open').view;
   await tell(id,'opened',{pages,same:file.same,sizes:Array.from({length:pages},()=>[720,540])});
   const f={host,v,id,scroll:host.find('fvScroll')[0],marks:()=>host.find('fvMarks').flatMap(m=>m.kids),
    page:(slide,pictures={},page=1)=>tell(id,'page',{page,asked:last('want').pages.find(p=>p.page===page)?.width||832,slide,pictures})};
   return f}};
}
const run=(t,more={})=>({t,size:20,color:null,font:'Arial',bold:false,italic:false,under:false,struck:false,caps:0,raise:0,apart:0,...more});
const says=(...runs)=>({align:'left',left:0,first:0,line:null,before:0,after:0,back:false,size:20,bullet:null,runs:runs.map(r=>typeof r==='string'?run(r):r)});
const frame=(more={})=>({inset:[0,0,0,0],anchor:'top',middle:false,wrap:true,turn:0,tilt:0,columns:1,gap:0,scale:1,tighter:0,fits:false,...more});
const thing=(paragraphs,more={},item={})=>({at:[0,0,400,200],turn:0,flip:[false,false],paths:[],fill:null,line:null,text:{frame:frame(more),box:[0,0,400,200],paragraphs},...item});
const slide=(items,more={})=>({size:[720,540],ground:null,items,hidden:false,cut:false,notes:[],...more});
const boxes=(f,by=720)=>f.marks().map(m=>['left','top','width','height'].map((k,i)=>Math.round(parseFloat(m.style[k])*(i%2?540:by)/100)));

test('the marks stand on the words of a slide, also on one in two forms and on both lines of a broken one',async()=>{
 const s=scene(),f=await s.open();
 await f.page(slide([thing([says('Die ',run('Fäh',{bold:true}),'re'),says('Neunzehn Zeichen Fähre')])]));
 assert.deepEqual(boxes(f),[[40,10,30,20],[70,10,20,20],[170,30,30,20],[0,50,20,20]]);
 assert.equal(f.v.matches().count,2);
});
test('two paragraphs are two words, and the sign before a line is none',async()=>{
 const s=scene(),f=await s.open({words:['fähre']}),dot={...says('ähre'),bullet:{t:'f',size:20,color:null}};
 await f.page(slide([thing([says('F'),dot])]));
 assert.equal(f.v.matches().count,0);
});
test('markup in a slide stays text, and a font name stays a name',async()=>{
 const s=scene(),f=await s.open();await f.page(slide([thing([says(run('<img src=x onerror=1>',{font:'Arial'}))])],{notes:['<b>Fähre</b>']}));
 assert.equal(f.host.find('fvSays')[0].textContent,'<img src=x onerror=1>');assert.equal(f.host.find('fvFace')[0].querySelectorAll('img').length,0);
 assert.equal(f.host.find('fvNotes')[0].textContent,'<b>Fähre</b>');
});
test('a match in the notes opens them; those of closed notes show no mark',async()=>{
 const s=scene(),deck=notes=>slide([thing([says('Fähre')])],{notes}),f=await s.open();await f.page(deck(['Zur Fähre']));
 assert.deepEqual(boxes(f),[[0,10,50,20]]);assert.equal(f.v.matches().count,2);
 f.v.next();assert.ok(f.host.find('fvAside')[0].classList.contains('open'));
 assert.deepEqual(boxes(f),[[0,10,50,20],[40,410,50,20]]);
});
test('a slide that comes again for its pictures keeps its marks and its open notes',async()=>{
 const s=scene(),deck=slide([thing([says('Fähre')])],{notes:['Zur Fähre']}),f=await s.open();await f.page(deck,{4:{png:'AA==',wide:9,high:9}});
 f.host.find('fvAside')[0].kids[0].onclick({stopPropagation(){}});await f.page(deck,{4:{png:'AA==',wide:9,high:9}});
 assert.ok(f.host.find('fvAside')[0].classList.contains('open'),'open');assert.equal(boxes(f).length,2,'marks');
});
test('a slide without a picture is asked for once, however large it is shown',async()=>{
 const s=scene(),f=await s.open();await f.page(slide([thing([says('Fähre')])]));s.sent.length=0;
 f.host.find('fileView')[0].fire('wheel',{ctrlKey:true,deltaY:-400,deltaMode:0,clientX:400,clientY:350});s.rest();
 assert.ok(f.v.state().zoom>1);assert.deepEqual((s.last('want')?.pages||[]).filter(p=>p.page===1),[]);
});
test('a slide grows with its page',async()=>{
 const s=scene(),f=await s.open();await f.page(slide([thing([says('Fähre')])]));const box=f.host.find('fvPage')[0],before=box.vars['--scale'];
 f.host.find('fileView')[0].fire('wheel',{ctrlKey:true,deltaY:-400,deltaMode:0,clientX:400,clientY:350});s.draw();
 assert.ok(box.vars['--scale']>before*1.2,before+' '+box.vars['--scale']);
});
test('only text that was made to fit is made smaller where the letters are wider',async()=>{
 const long=Array.from({length:12},()=>says('Zwanzig Buchstaben..')),size=async fits=>{const s=scene(),f=await s.open();await f.page(slide([thing(long,{fits})]));return parseFloat(f.host.find('fvSays')[0].all().find(n=>n.localName==='p').style.fontSize)};
 assert.equal(await size(false),20,'as it was written');assert.ok(await size(true)<17,'made to fit');
});
test('empty lines at the end of a text do not make it smaller',async()=>{
 const s=scene(),f=await s.open(),lines=Array.from({length:9},(_,i)=>says(i<3?'Zwanzig Buchstaben..':' '));lines[2].runs.push(run('\n \n'));
 await f.page(slide([thing(lines,{fits:true},{text:{frame:frame({fits:true}),box:[0,0,400,100],paragraphs:lines}})]));
 const all=f.host.find('fvSays')[0].all().filter(n=>n.localName==='p');assert.equal(parseFloat(all[0].style.fontSize),20);assert.equal(all.length,9,'they stay');
});
test('text written on one line stays on it however narrow its frame is',async()=>{
 const s=scene(),f=await s.open();await f.page(slide([thing([says('Fähre')],{wrap:false}),thing([says('Fähre')])]));
 assert.deepEqual(f.host.find('fvSays').map(n=>n.className),['fvSays long','fvSays']);assert.match(read('view/slide.css'),/\.fvSays\.long p\{white-space:pre\}/);
});
const lost=(kind,words,at=[0,0,300,200])=>({at,turn:0,flip:[false,false],paths:[],missing:{kind,words}});
test('what cannot be drawn stands at its place with what it is, and its words are found there',async()=>{
 const s=scene(),f=await s.open();await f.page(slide([lost('chart',['Umsatz','Fähre und Bus']),lost('diagram',[],[0,0,20,10])]));
 const [chart,small]=f.host.find('fvMissing');assert.equal(chart.textContent,'ChartUmsatzFähre und Bus');assert.equal(small.textContent,'');
 assert.equal(f.v.matches().count,1);
 // Of many only those that fit.
 const g=await scene().open();await g.page(slide([lost('chart',Array.from({length:60},(_,i)=>'Reihe '+i))]));
 const n=g.host.find('fvMissing')[0].children.length;assert.ok(n>10&&n<20,n);
});
test('a picture that could not be painted leaves its frame, a painted one does not',async()=>{
 const s=scene(),f=await s.open(),fill={picture:3,cut:[0,0,0,0],clear:1000,tile:false},item={at:[0,0,300,200],turn:0,flip:[false,false],paths:[{d:[0,0,0,1,300,0,1,300,200,3],fill:true,light:0,line:false}],fill,line:null};
 await f.page(slide([item]));assert.deepEqual(f.host.find('fvMissing').map(n=>n.textContent),['Picture']);
 const g=await scene().open();await g.page(slide([item]),{3:{png:'AA==',wide:4,high:4}});assert.equal(g.host.find('fvMissing').length,0);
});
// A picture over a part of the slide, and what text recognition read there.
const photo=(at,more={})=>({at,turn:0,flip:[false,false],paths:[{d:[0,0,0,1,300,0,1,300,200,3],fill:true,light:0,line:false}],fill:{picture:3,cut:[0,0,0,0],clear:1000,tile:false},line:null,...more}),PAINTED={3:{png:'AA==',wide:4,high:4}};
const READ=[['Abfahrt heute',[100,220,230,240]],['Fähre im Hafen',[100,260,240,280]]];
test('words in the picture of a slide are found and marked where they were read, and the whole picture where that is not sure',async()=>{
 const deck=slide([thing([says('Am Kai')]),photo([80,200,400,150])]);
 const look=async(read,turned,deck_=deck)=>{const s=scene();if(turned)s.c.FileView.kit.lying.on=()=>1;const f=await s.open();await s.tell(f.id,'page',{page:1,asked:832,slide:deck_,pictures:PAINTED,read});return f};
 const f=await look(READ);assert.equal(f.v.matches().count,1);assert.deepEqual(boxes(f),[[100,260,50,20]]);
 for(const g of [await look([READ[1],['Rand',[500,220,560,240]]]),await look(READ,true)])assert.deepEqual(boxes(g),[[80,200,400,150]]);
 assert.equal((await look(READ,false,slide([photo([80,200,400,150]),thing([says('Am Kai')])]))).v.matches().count,0,'only the picture on top was read');
});
test('a slide is called a slide, and of several in sight the one with the match is named',async()=>{
 const s=scene(),f=await s.open({at:{page:2}},3);f.host.find('fvScroll')[0].clientHeight=3000;
 await f.page(slide([thing([says('Am Kai')])]));await f.page(slide([thing([says('Die Fähre')])]),{},2);
 assert.deepEqual(f.host.find('fvPage').map(p=>p.attrs['aria-label']),['Slide 1','Slide 2','Slide 3']);
 assert.match(f.host.find('fvBar')[0].textContent,/Slide 2 of 3/);
});
const inked={font:'Arial',bold:false,italic:false,under:false,struck:false};
const square=(l,t,r,b)=>[0,l,t,1,r,t,1,r,b,1,l,b,3],drawing={view:[0,0,100,50],clips:[{d:[0,0,0,1,9,9],within:null},{d:[0,0,0,1,8,9],within:0}],parts:[
 {d:[0,0,0,1,50,0,1,50,20,3],fill:[1,2,3,1000],even:true,line:null,clip:1},
 {t:'Fähre',x:5,y:20,size:8,long:30,anchor:0,turn:-90,color:[0,0,0,1000],...inked,clip:null},{t:'Bu',x:5,y:40,size:8,long:0,anchor:2,turn:0,color:[0,0,0,1000],...inked,clip:null},
 {t:'s',x:9,y:40,size:8,long:0,anchor:0,turn:0,color:[0,0,0,1000],...inked,clip:null},
 {picture:3,at:[10,10,20,20],over:[true,false],cut:[.5,0,.5,1],mix:1,clip:null}]};
test('a drawing kept as orders is drawn in its frame, and its words are found',async()=>{
 const s=scene(),f=await s.open({words:['fähre','bus']});await f.page(slide([{...lost('chart',[]),missing:undefined,drawing}]),{3:{png:'AA==',wide:4,high:4}});
 const face=f.host.find('fvDrawn')[0],[label,right]=face.querySelectorAll('text'),image=face.querySelectorAll('image')[0];
 assert.equal(face.attrs.viewBox,'0 0 100 50');assert.deepEqual([face.style.width,face.style.height],['300px','200px'],'as large as its place');
 assert.equal(face.querySelectorAll('path').at(-1).attrs['fill-rule'],'evenodd');
 assert.equal(label.attrs.textLength,'30');assert.equal(label.attrs.transform,'rotate(-90 5 20)');assert.equal(right.attrs['text-anchor'],'end');
 // Half of the picture fills the place, so the whole is twice as wide, and turned over.
 assert.deepEqual([image.attrs.x,image.attrs.width,image.attrs.transform,image.style.mixBlendMode],['-10','40','translate(40 0) scale(-1 1)','multiply']);
 assert.equal(f.v.matches().count,1,'two words are not one');assert.equal(f.host.find('fvMissing').length,0);
});
test('the mark of a word in a drawing stands on its letters, stretched and turned as they are',async()=>{
 const s=scene(),f=await s.open({words:['fähre']});await f.page(slide([{...lost('chart',[]),missing:undefined,drawing}]),{3:{png:'AA==',wide:4,high:4}});
 // Thirty long and ten high, stood up around its start; three and four times as large on the slide.
 assert.deepEqual(boxes(f),[[-9,-40,30,120]]);
});
test('letters keep the line around them and what is painted behind them, and a blend its middle',async()=>{
 const f=await scene().open(),dress={edge:{color:[1,2,3,1000],width:2},mark:[255,255,0,1000]},fill={blend:[[0,[1,2,3,1000]],[100,[4,5,6,1000]]],angle:0,round:[1,-.5]};
 await f.page(slide([{...lost('chart',[]),missing:undefined,paths:[{d:[0,0,0,1,9,9,3],fill:true,light:0,line:false}],fill,text:{box:[0,0,300,200],frame:frame(),paragraphs:[says(run('Ebbe',dress),'Flut')]}}]));
 const [a,b]=f.host.find('fvSays')[0].all().filter(n=>n.localName==='span').map(n=>n.style);
 assert.deepEqual([a.webkitTextStroke,a.background],['2px rgba(1,2,3,1)','rgba(255,255,0,1)']);assert.deepEqual([b.webkitTextStroke,b.background],[undefined,undefined]);
 const [blend]=f.host.all().filter(n=>n.localName==='radialGradient');assert.deepEqual([blend.attrs.cx,blend.attrs.cy,Math.round(blend.attrs.r)],['300','-100',Math.round(Math.hypot(300,300))]);
});
test('a drawing whose large picture cannot be painted leaves a frame',async()=>{
 const s=scene(),f=await s.open(),of=at=>({...lost('chart',[]),missing:undefined,drawing:{view:[0,0,100,50],clips:[],parts:[{...drawing.parts.at(-1),at}]}});
 await f.page(slide([of([0,0,90,40])]));await f.page(slide([of([0,0,9,4])]));assert.equal(f.host.find('fvMissing').length,0,'a small one leaves none');
 await f.page(slide([of([0,0,90,40])]));assert.deepEqual(f.host.find('fvMissing').map(n=>n.textContent),['Picture']);
});
test('a picture keeps its tone, and a shape without a face casts the shadow of its letters',async()=>{
 const s=scene(),f=await s.open(),shadow={x:3,y:4,blur:2,color:[0,0,0,400]},paths=[{d:[0,0,0,1,9,9],fill:true,light:0,line:false}];
 await f.page(slide([{...lost('chart',[]),missing:undefined,paths,fill:{color:[1,2,3,1000]},tone:[.5,-.5,true],shadow},thing([says('Fähre')],{},{shadow})]));
 const [first,second]=f.host.find('fvThing'),shape=first.children[0];
 assert.match(shape.style.filter,/^grayscale\(1\) url\(#fv\d+\) drop-shadow\(3px 4px 2px rgba\(0,0,0,0.4\)\)$/);
 const by=first.all().find(n=>n.localName==='feFuncR').attrs;assert.deepEqual([by.slope,by.intercept],['0.5','0.75']);
 assert.equal(second.find('fvSays')[0].style.textShadow,'3px 4px 2px rgba(0,0,0,0.4)');
});
test('a slide with more on it than is shown says so',async()=>{
 const s=scene(),f=await s.open();await f.page(slide([],{cut:true}));assert.match(f.host.find('fvUnseen').map(n=>n.textContent).join(),/^Not everything/);
});
test('a slide the show skips says so',async()=>{
 const s=scene(),f=await s.open({},2);await f.page(slide([],{hidden:true}));await f.page(slide([]),{},2);
 assert.deepEqual(f.host.find('fvUnseen').map(n=>n.textContent),['Hidden slide']);
});
test('where the slides cannot be drawn, their words stand in the same place',async()=>{
 const s=scene(),host=new Node('div'),v=s.c.FileView.open(host,{handle:'s:1',name:'a.pptx',kind:'pptx',words:['fähre']},{}),first=s.last('open');
 assert.equal(first.words,undefined);await s.tell(first.view,'words',{});
 const again=s.last('open');assert.notEqual(again.view,first.view,'asked again');assert.equal(host.kids.length,1);assert.equal(v.element,host.kids[0]);
 assert.ok(s.sent.some(a=>a.op==='close'&&a.view===first.view));assert.ok(again.words===true,'for its words');
});
test('with previews switched off a presentation is its words from the start',()=>{
 const s=scene();s.c.FileView.pages(false);s.c.FileView.open(new Node('div'),{handle:'s:1',name:'a.pptx',kind:'pptx',words:[]},{});
 assert.equal(s.last('open').plain,true);
});
const part=async(deck,lines,look)=>{
 const s=scene(),host=new Node('div'),after=look?.(s);s.c.FileView.part(host,{handle:'s:1',name:'a.pptx',kind:'pptx',words:['fähre'],height:300,at:{page:3},lines},{});
 const id=s.last('open').view;await s.tell(id,'opened',{pages:5,sizes:Array.from({length:5},()=>[720,540])});
 assert.deepEqual(s.last('want').pages.map(p=>p.page),[3]);await s.tell(id,'page',{page:3,asked:900,slide:deck,pictures:{}});after?.();return {s,host,id};
};
test('the opened row shows the slide where the line stands',async()=>{
 const {s,host,id}=await part(slide([thing([says('Die Fähre legt ab')])]),['Die Fähre legt ab']);
 assert.equal(host.find('fvBuilt').length,1);assert.equal(s.last('open').view,id,'not asked again');
});
test('the opened row shows the words where the line stands only in the notes, though the slide says one of them',async()=>{
 const {s,host,id}=await part(slide([thing([says('Fähre')])],{notes:['Die Fähre fährt nicht am Montag']}),['Die Fähre fährt nicht am Montag']);
 const again=s.last('open');assert.notEqual(again.view,id);assert.ok(again.words&&again.part);assert.equal(host.find('fvBuilt').length,0);
});
test('the opened row shows the picture that holds the found words, marked',async()=>{
 const s=scene(),host=new Node('div');s.c.FileView.part(host,{handle:'s:1',name:'a.pptx',kind:'pptx',words:['fähre'],height:300,at:{page:3},lines:['Fähre im Hafen','Am Kai']},{});
 const id=s.last('open').view;await s.tell(id,'opened',{pages:5,sizes:Array.from({length:5},()=>[720,540])});
 await s.tell(id,'page',{page:3,asked:900,slide:slide([thing([says('Am Kai')]),photo([80,200,400,150])]),pictures:PAINTED,read:READ});
 const marks=host.find('fvMarks')[0].kids;assert.equal(marks.length,1);assert.equal(parseFloat(marks[0].style.top),260/540*100);
});
test('for its row the found slide is built small, its helper goes back at once, and one that cannot be shown says so',async()=>{
 const cover=()=>{const s=scene(),host=new Node('span'),said=[];s.c.FileView.cover(host,{handle:'s:1',name:'a.pptx',kind:'pptx',wide:158,at:{page:3}},{ready:r=>said.push(r),failed:r=>said.push(r)});return {s,host,said,id:s.last('open').view}};
 const {s,host,said,id}=cover();assert.ok(s.last('open').part);await s.tell(id,'opened',{pages:4,sizes:Array.from({length:4},()=>[720,540])});
 assert.deepEqual(s.last('want').pages,[{page:3,width:158}]);
 await s.tell(id,'page',{page:3,asked:158,slide:slide([thing([says('Fähre')])]),pictures:{}});s.rest();await new Promise(setImmediate);s.rest();
 assert.deepEqual(JSON.parse(JSON.stringify(said)),[{page:3,high:118.5}]);assert.equal(s.last('close')?.view,id);
 const page=host.find('fvPage')[0];assert.equal(page.style.width,'158px');assert.equal(page.vars['--scale'],158/720);assert.equal(host.textContent,'Fähre');
 for(const [op,later] of [['words',false],['failed',true]]){const x=cover();await x.s.tell(x.id,op,{message:'no'});assert.deepEqual(JSON.parse(JSON.stringify(x.said)),[{later}]);assert.equal(x.s.last('close')?.view,x.id)}
});
test('a small picture counts as being drawn until it stands, also after its helper went back',async()=>{
 const s=scene(),host=new Node('span'),open=()=>s.c.FileView.cover(host,{handle:'s:1',name:'a.pptx',kind:'pptx',wide:158},{}),said=()=>s.sent.filter(a=>a.op==='stands').map(a=>a.view);
 open();const id=s.last('open').view;await s.tell(id,'opened',{pages:1,sizes:[[720,540]]});s.rest();s.rest();assert.deepEqual(said(),[]);
 await s.tell(id,'page',{page:1,asked:158,slide:slide([thing([says('Fähre')])]),pictures:{}});assert.deepEqual(said(),[],'not yet built');for(let i=0;i<9;i++){s.rest();await new Promise(setImmediate)}assert.deepEqual(said(),[id]);
 const other=open(),next=s.last('open').view;await s.tell(next,'opened',{pages:1,sizes:[[720,540]]});s.rest();other.close();s.draw();s.rest();assert.deepEqual(said(),[id,next],'one given up is not drawn any more');
});
test('a slide counts as being drawn until its pictures are ready and it stands',async()=>{
 const s=scene(),f=await s.open(),said=()=>s.sent.filter(a=>a.op==='stands').length,make=s.c.FileView.kit.built;s.rest();const before=said();let go;
 s.c.FileView.kit.built=(...a)=>new Promise(r=>{go=()=>r(make(...a))});
 await f.page(slide([thing([says('Fähre')])]));s.rest();s.rest();assert.equal(said(),before);go();await new Promise(setImmediate);await new Promise(setImmediate);for(let i=0;i<4;i++)s.rest();assert.equal(said(),before+1);
});
test('after something unknown stopped the window no small pictures are built',()=>{
 const s=scene();assert.ok(s.c.FileView.covers('pptx'));s.c.FileView.bare();assert.ok(!s.c.FileView.covers('pptx'));assert.ok(s.c.FileView.shows('pptx'));
});
test('a small picture is made in short steps, and not at all where it would hold the window',async()=>{
 // One turn after the other: what each has made. Every look at the clock takes `slow`.
 const cover=async(s,shown,on=()=>{})=>{
  const said=[];s.c.FileView.cover(new Node('span'),{handle:'s:1',name:'a.pptx',kind:'pptx',wide:158,at:{page:1}},{ready(){said.push('ready')},failed:r=>said.push(r.later)});
  const id=s.last('open').view;await s.tell(id,'opened',{pages:1,sizes:[[720,540]]});await s.tell(id,'page',{page:1,asked:158,slide:shown,pictures:{}});
  for(let i=0;i<4000&&!said.length;i++){const had=s.made.length;s.turn();await new Promise(setImmediate);on(s.made.slice(had))}
  return said;
 };
 const watched=()=>{const s=scene(),make=s.c.document.createElement;s.made=[];s.c.document.createElement=n=>{s.made.push(n);return make(n)};return s};
 const lines=n=>Array.from({length:n},()=>says('Zwanzig Buchstaben..')),fitted=n=>slide(Array.from({length:n},()=>thing(lines(12),{fits:true})));
 let laid=0;assert.deepEqual(await cover(watched(),slide(Array.from({length:40},()=>thing([says('Zwanzig Buchstaben..'.repeat(10))],{fits:true}))),made=>{
  const p=made.filter(n=>n==='p').length;if(laid&&p)assert.ok(p<=24,'made to fit some at a time: '+p);if(p)laid++;
 }),['ready']);
 const many=slide([thing([says(...Array.from({length:9},(_,i)=>run('Wort',{font:'Schrift '+i})))])]);let begun=false;
 assert.deepEqual(await cover(watched(),many,made=>{if(begun)assert.ok(made.length<4,'one font at a time: '+made.length);begun||=made.length>9}),['ready']);assert.ok(begun);
 assert.deepEqual(await cover(watched(),slide([thing(lines(2000))])),[false],'too much');
 const never=watched();never.c.FileView.kit.built=async()=>({element:new Node('div'),size:[720,540],*fitting(){for(;;)yield}});
 assert.deepEqual(await cover(never,slide([])),[false],'made to fit without end');
 // What fitted a quick computer is too much for one that has shown to be slow.
 const some=slide([thing(lines(40))]);let now=0,slow=1;const s=watched();s.c.performance={now:()=>now+=slow};
 assert.deepEqual(await cover(s,some),['ready']);slow=400;await cover(s,some);await cover(s,some);assert.deepEqual(await cover(s,some),[false]);
});
test('found letters are dark on yellow on any ground, on the slide and in the opened row',async()=>{
 const lighted=s=>{const all=new Map();s.c.CSS={highlights:all};s.c.Highlight=Set;return ()=>[...all.get('fvFound')||[]].map(r=>r.n.data.slice(r.a,r.b))};
 const range=Object.getOwnPropertyDescriptor(Range.prototype,'startContainer');Object.defineProperty(Range.prototype,'startContainer',{configurable:true,get(){return {isConnected:true}}});
 const s=scene(),now=lighted(s),f=await s.open();await f.page(slide([thing([says('Die Fähre legt ab')])]));
 assert.deepEqual(now(),['Fähre']);assert.ok(f.marks().every(i=>/\blit\b/.test(i.className)));
 f.v.words(['legt']);assert.deepEqual(now(),['legt'],'the words before are forgotten');
 const all=s.c.CSS.highlights.get('fvFound'),was=[...all],did=[];all.clear=()=>{did.push('clear');Set.prototype.clear.call(all)};all.add=r=>{did.push(r);return Set.prototype.add.call(all,r)};
 s.c.FileView.relight();s.rest();assert.deepEqual(did.length,2);assert.equal(did[1],was[0],'the same words, laid anew');assert.deepEqual(now(),['legt']);
 for(const [,sel] of require('fs').readFileSync(__dirname+'/../view/view.css','utf8').matchAll(/([^{}]*)::highlight\(fvFound\)\{/g))assert.match(sel.replace(/\/\*[^]*?\*\//g,'').trim(),/^(:is\(\.fileView,\.fvPart\)|\.fileView)/,'nothing beside a file is coloured');
 const deck=slide([thing([says('Die Fähre legt ab')])]);await part(deck,['Die Fähre legt ab'],s=>{const now=lighted(s);return ()=>assert.deepEqual(now(),['Fähre'])});
 if(range)Object.defineProperty(Range.prototype,'startContainer',range);else delete Range.prototype.startContainer;
});

// ---- what painting costs
const box=(at,more={})=>({...lost('chart',[]),missing:undefined,at,paths:[{d:square(0,0,at[2],at[3]),fill:true,light:0,line:true}],fill:{color:[1,2,3,1000]},...more});
const soft=(blur=20)=>({x:3,y:3,blur,color:[0,0,0,400]}),all=(n,f)=>Array.from({length:n},(_,i)=>f(i)),large=[0,0,700,500];
test('soft shadows, changed colours and dashes go where a slide has too many of them, and the shapes stay',async()=>{
 const look=async items=>{const f=await scene().open();await f.page(slide(items));const filters=f.host.find('fvOwn').map(n=>n.style.filter).join();
  return [f.host.find('fvShape').filter(n=>n.children.length&&n.children[0].localName!=='filter').length,/drop-shadow/.test(filters),/grayscale/.test(filters),f.host.all().some(n=>n.attrs['stroke-dasharray'])]};
 const line=width=>({color:[0,0,0,1000],width,dash:1,round:false,head:[0,0,0],tail:[0,0,0]});
 // Usual ones stay.
 const kept=items=>scene().c.FileView.kit.weighed(items,[720,540]).ease;assert.ok(kept(all(40,i=>box([i*10,0,60,40],{shadow:soft(4)}))).shadow);assert.ok(kept([box(large,{tone:[0,0,true]})]).tone);
 const unsaid=async n=>{const f=await scene().open();await f.page(slide(all(n,()=>box(large,{shadow:soft()}))));return f.host.find('fvUnseen').map(x=>x.textContent)};
 assert.deepEqual([await unsaid(1),await unsaid(30)],[[],['Not everything on this slide is shown']]);
 assert.deepEqual(await look(all(12,()=>box(large,{shadow:soft()}))),[12,false,false,false],'large ones');
 assert.deepEqual(await look(all(8,i=>box([i*10,0,16,16],{shadow:soft(200)}))),[8,false,false,false],'a small shape with a blur as large as the slide');
 assert.deepEqual(await look(all(40,()=>box(large,{tone:[0,0,true]}))),[40,false,false,false]);
 assert.deepEqual(await look([box(large,{line:line(1)})]),[1,false,false,true]);assert.deepEqual(await look([box([0,0,75e3,75e3],{line:line(.01)})]),[1,false,false,false]);
});
test('a slide that costs too much shows its words, and is no picture in its row',async()=>{
 const blend={blend:[[0,[1,2,3,1000]],[100,[4,5,6,1000]]],angle:0,round:null},deck=slide([thing([says('Die Fähre legt ab')]),...all(500,()=>box(large,{fill:blend}))],{notes:['Fähre im Hafen']});
 const f=await scene().open();await f.page(deck);
 const [said]=f.host.find('fvSpoken');assert.match(said.textContent,/^This slide can’t be shown as it looks. These are its words.Die Fähre legt abFähre im Hafen$/);assert.equal(f.host.find('fvShape').length,0);assert.equal(f.v.matches().count,2);
 assert.equal(f.v.shot(),null,'and no picture for a card');
 const g=scene(),h=await g.open();await g.tell(h.id,'page',{page:1,asked:832,slide:deck,pictures:{},read:READ});assert.match(h.host.find('fvSpoken')[0].textContent,/Hafen.*Abfahrt heuteFähre im Hafen$/,'also those in a picture');
 const row=await part(deck,['Die Fähre legt ab']);assert.ok(row.s.last('open').words,'its words in the opened row');
 const s=scene(),told=[];s.c.FileView.cover(new Node('span'),{handle:'s:1',name:'a.pptx',kind:'pptx',wide:158,at:{page:1}},{ready(){told.push('ready')},failed:r=>told.push(r.later)});
 const id=s.last('open').view;await s.tell(id,'opened',{pages:1,sizes:[[720,540]]});await s.tell(id,'page',{page:1,asked:158,slide:slide(all(500,()=>box(large,{fill:blend}))),pictures:{}});
 for(let i=0;i<9;i++){s.rest();await new Promise(setImmediate)}assert.deepEqual(told,[false]);
});
test('a slide with more on it than the window can hold shows its words, in the opened row sooner than large',async()=>{
 const look=async n=>{const deck=slide([thing([says('Die Fähre legt ab')]),...all(n,i=>box([i%90*8,i%60*9,7,7]))]),f=await scene().open();await f.page(deck);
  const row=await part(deck,['Die Fähre legt ab']);return [f.host.find('fvSpoken').length,row.host.find('fvBuilt').length]};
 assert.deepEqual(await look(400),[0,1]);assert.deepEqual(await look(4500),[0,0],'in the row it is painted at once');assert.deepEqual(await look(9000),[1,0]);
});
test('a thick pen on many short strokes costs what it paints, on a shape and in a drawing',async()=>{
 const kit=scene().c.FileView.kit,d=[0,300,200,...all(9000,i=>[1,300+i*37%60,200+i%3]).flat()],pen=width=>({color:[0,0,0,1000],width,dash:0,round:true,head:[0,0,0],tail:[0,0,0]});
 const shape=width=>[box(large,{paths:[{d,fill:false,light:0,line:true}],fill:null,line:pen(width)})],drawn=width=>[{...lost('chart',[]),missing:undefined,at:large,drawing:{view:large,clips:[],parts:[{d,fill:null,even:false,line:pen(width),clip:null}]}}];
 for(const of of [shape,drawn]){assert.ok(kit.weighed(of(1),[720,540]).rest<kit.COST/2,'a thin one');assert.ok(kit.weighed(of(60),[720,540]).rest>kit.COST,'a thick one')}
});
test('a picture shown hundreds of times is loaded a few times, and each place shows its own part of it',async()=>{
 const look=async(items,png='AA==')=>{const f=await scene().open();await f.page(slide(items),{3:{png,wide:40,high:20}});return f.host.find('fvBuilt')[0]};
 const loads=el=>el.querySelectorAll('image').filter(n=>/^data:/.test(n.attrs.href)).length,own=el=>el.querySelectorAll('pattern').filter(p=>p.attrs.href);
 const fill={picture:3,cut:[.25,.5,.25,0],clear:1000,tile:false},on=(n,more,by={})=>all(n,()=>box([0,0,60,40],{fill:{...fill,...more},...by}));
 const few=await look(on(20));assert.deepEqual([loads(few),own(few).length],[20,0],'a logo here and there is painted as it always was');
 const many=await look(on(200)),last=own(many).at(-1),kept=many.querySelectorAll('pattern').find(p=>'#'+p.attrs.id===last?.attrs.href);assert.ok(loads(many)<40,'loaded '+loads(many));
 assert.ok(kept,'the picture itself stands on the slide');assert.equal(many.find('fvThing').length,200);
 assert.deepEqual([last.attrs.viewBox,last.attrs.patternTransform],['0.25 0.5 0.5 0.5','matrix(60 0 0 40 0 0)']);
 // In another shape, or half clear, it keeps its cut.
 const round=await look([...on(60),box([0,0,60,40],{fill:{...fill,clear:500},paths:[{d:[0,0,0,1,60,0,1,30,40,3],fill:true,light:0,line:false}]})]),held=round.find('fvThing').at(-1).querySelectorAll('g').filter(g=>g.attrs['clip-path']);
 assert.deepEqual(held.map(g=>g.attrs.opacity),['0.5']);
 assert.ok(loads(await look(on(200,{tile:true})))<40,'as a tile');
 const parts=all(200,()=>({...drawing.parts.at(-1),mix:0}));assert.ok(loads(await look([{...lost('chart',[]),missing:undefined,drawing:{...drawing,parts}}]))<40,'in a drawing');
 assert.ok(loads(await look(on(20),'A'.repeat(3e6)))<6,'a large one sooner');
 // Many small pages can share the pictures they repeat.
 const s=scene(),{kit}=s.c.FileView,lent=kit.lender(),picture={png:'AA==',wide:40,high:20};let made=0;const was=s.c.Image;s.c.Image=class extends was{constructor(){super();made++}};
 const pages=[];for(let i=0;i<90;i++)pages.push(await kit.built({slide:slide([box([0,0,60,40],{fill:{picture:3,cut:[0,0,0,0],clear:1000,tile:false}})]),pictures:{3:picture}},undefined,undefined,false,lent));
 const loaded=pages.flatMap(p=>p.element.querySelectorAll('image'));assert.ok(loaded.length<40,'loaded '+loaded.length);assert.equal(lent.defs.querySelectorAll('image').length,1);assert.equal(made,1);
});
test('of a slide that is refused its words are shown',async()=>{
 const f=await scene().open();await f.tell?.();const s=scene(),host=new Node('div'),v=s.c.FileView.open(host,{handle:'s:1',name:'a.pptx',kind:'pptx',words:['fähre']},{}),id=s.last('open').view;
 await s.tell(id,'opened',{pages:2,sizes:[[720,540],[720,540]]});await s.tell(id,'page',{page:1,asked:800,error:'no',lines:['Die Fähre']});await s.tell(id,'page',{page:2,asked:800,error:'no',lines:[]});
 assert.match(host.find('fvSpoken')[0].textContent,/Die Fähre$/);assert.equal(v.matches().count,1);assert.deepEqual(host.find('fvNote').map(n=>n.textContent).filter(Boolean),['no']);
});
test('a cut in many cuts is one area, or the last few of another form',async()=>{
 const part=clip=>({d:square(0,0,100,50),fill:[1,2,3,1000],even:false,line:null,clip}),look=async(clips,parts)=>{const f=await scene().open();await f.page(slide([{...lost('chart',[]),missing:undefined,drawing:{view:[0,0,100,50],clips,parts}}]));return f.host.find('fvDrawn')[0]};
 const nested=await look(all(50,i=>({d:square(i,0,100-i,50),within:i?i-1:null})),[part(49),part(49)]);
 assert.deepEqual(nested.querySelectorAll('clipPath').map(c=>c.children[0].attrs.d),['M49 0H51V50H49Z']);assert.equal(nested.querySelectorAll('g').length,1,'both in one');
 const odd=await look(all(50,i=>({d:[0,i,0,1,100,0,1,50,50,3],within:i?i-1:null})),[part(49)]);assert.equal(odd.querySelectorAll('g').length,4);const [outer,inner]=odd.querySelectorAll('g');assert.equal(inner.parentElement,outer,'one in the other');
 const gone=await look([{d:square(0,0,10,10),within:null},{d:square(20,0,30,10),within:0}],[part(1),part(0)]);assert.equal(gone.querySelectorAll('path').filter(p=>p.up.localName==='g').length,1);
});
test('a slide asks for no more fonts and sizes than any deck has',async()=>{
 const f=await scene().open();await f.page(slide([thing([says(...all(300,i=>run('Wort ',{size:5+i/10,font:'Schrift '+i%40})))])]));
 const looks=new Set(f.host.find('fvFace')[0].all().filter(n=>n.style.fontSize).map(n=>n.style.fontFamily+n.style.fontSize));assert.ok(looks.size>20&&looks.size<=60,looks.size);
});
test('the yellow under a found word stays when the sheet around it is moved',async()=>{
 const range=Object.getOwnPropertyDescriptor(Range.prototype,'startContainer');Object.defineProperty(Range.prototype,'startContainer',{configurable:true,get(){return {isConnected:true}}});
 class Fixed{constructor(r){this.of=r;this.startContainer={isConnected:true}}}
 await part(slide([thing([says('Die Fähre legt ab')])]),['Die Fähre legt ab'],s=>{const all=new Map();s.c.CSS={highlights:all};s.c.Highlight=Set;s.c.StaticRange=Fixed;
  return ()=>{const own=[...all.get('fvFound')||[]];for(const r of own)assert.ok(r instanceof Fixed,'a live range forgets its letters when they move')}});
 if(range)Object.defineProperty(Range.prototype,'startContainer',range);else delete Range.prototype.startContainer;
});
test('text is made to fit together, once for all of it in each round, and not for ever',async()=>{
 const deck=slide(all(50,()=>thing(all(14,()=>says('Zwanzig Buchstaben..')),{fits:true},{at:[0,0,400,60]}))),s=scene(),f=await s.open();
 // The page is laid out anew when something is measured after a change.
 let laid=0,seen=0,made=0;const make=s.c.document.createElement;s.c.document.createElement=n=>{made++;return make(n)};Node.asked=()=>{if(made!==seen){laid++;seen=made}};
 try{await f.page(deck);assert.ok(laid<15,'laid out '+laid);
  const slow=scene();let now=0;slow.c.performance={now:()=>now+=200};const g=await slow.open();laid=0;const own=slow.c.document.createElement;slow.c.document.createElement=n=>{made++;return own(n)};await g.page(deck);assert.ok(laid<5,'laid out on a slow computer '+laid);
 }finally{Node.asked=null}
});
// A scene with a clock of its own: `frame` says how long the next frame takes.
const clocked=frame=>{
 const s=scene();let now=0;s.c.performance={now:()=>now};s.c.document.hidden=false;
 const was=s.c.requestAnimationFrame;s.c.requestAnimationFrame=g=>was(()=>{g();now+=frame()});
 return {s,async rest(n=60){for(let i=0;i<n;i++){s.rest();await new Promise(setImmediate)}}};
};
const heavy=(n=400)=>slide([thing([says('Die Fähre')]),...all(n,()=>box([0,0,9,9]))]),stood=(f,k=0)=>(f.host.find('fvPage')[k]?.find('fvThing')||[]).filter(x=>x.style.display!=='none').length;
test('many things come some at a time, and a slide that holds the window goes back to its words',async()=>{
 const look=async(n,cost,again)=>{
  const s=scene(),shown=[],f=await s.open();const seen=()=>f.host.find('fvThing').filter(x=>x.style.display!=='none').length;let now=0;s.c.performance={now:()=>now};s.c.document.hidden=false;
  const frame=s.c.requestAnimationFrame;let paints=0;s.c.requestAnimationFrame=g=>frame(()=>{g();if(shown.at(-1)!==seen()){shown.push(seen())}now+=seen()*cost;paints++});
  await f.page(slide([thing([says('Die Fähre')]),...all(n,()=>box([0,0,9,9]))]));for(let i=0;i<40;i++){s.rest();await new Promise(setImmediate)}
  if(again){await f.page(slide([thing([says('Die Fähre')]),...all(n,()=>box([0,0,9,9]))]));for(let i=0;i<9;i++)s.rest()}
  return {shown,words:f.host.find('fvSpoken').map(x=>x.textContent).join(),all:seen(),count:f.v.matches().count};
 };
 const quick=await look(400,.1);assert.equal(quick.words,'');assert.equal(quick.all,401);assert.ok(quick.shown[0]<200&&quick.shown.length>2,quick.shown.join());
 const slow=await look(400,9);assert.match(slow.words,/Die Fähre$/);assert.ok(Math.max(...slow.shown)<200,slow.shown.join());assert.equal(slow.count,1);
 const few=await look(100,20,true);assert.deepEqual(few.shown,[101,0],'one try, and none when it comes again');assert.match(few.words,/^This slide/);
 // It may be painted some frames later than asked.
 const s=scene(),f=await s.open();let now=0,frames=0;s.c.performance={now:()=>now};s.c.document.hidden=false;
 const frame=s.c.requestAnimationFrame;s.c.requestAnimationFrame=g=>frame(()=>{g();now+=f.host.find('fvThing').length&&++frames%4===0?2000:16});
 await f.page(slide([thing([says('Die Fähre')])]));for(let i=0;i<20;i++){s.rest();await new Promise(setImmediate)}
 assert.match(f.host.find('fvSpoken').map(x=>x.textContent).join(),/Die Fähre$/);
 // What was too slow is known by what is in the file, also in a copy of it.
 {
 const c=clocked(()=>900),f=await c.s.open({same:'ab'});await f.page(heavy());await c.rest();assert.equal(f.host.find('fvSpoken').length,1);
 const again=async(same,handle)=>{const g=await c.s.open({same,handle});let most=0;const was=c.s.c.requestAnimationFrame;c.s.c.requestAnimationFrame=h=>{most=Math.max(most,stood(g));was(h)};await g.page(heavy());await c.rest();c.s.c.requestAnimationFrame=was;return most};
 assert.equal(await again('ab','s:2'),0,'a copy of it');assert.ok(await again('cd','s:1')>0,'another one, or the same after a change');
 }
 // A small picture does not try what was too slow.
 {
 const c=clocked(()=>900),f=await c.s.open({same:'ab'});await f.page(heavy());await c.rest();
 const host=new Node('span'),said=[];c.s.c.FileView.cover(host,{handle:'s:3',name:'a.pptx',kind:'pptx',wide:158},{ready:()=>said.push('ready'),failed:()=>said.push('failed')});
 await c.s.tell(c.s.last('open').view,'opened',{pages:1,same:'ab',sizes:[[720,540]]});assert.deepEqual(said,['failed']);
 }
 // An opened row shows the words of what was too slow.
 {
 const c=clocked(()=>900),f=await c.s.open({same:'ab'});await f.page(heavy(300));await c.rest();
 const look=async same=>{const host=new Node('div');c.s.c.FileView.part(host,{handle:'s:4',name:'a.pptx',kind:'pptx',words:['fähre'],lines:['Die Fähre']},{});const id=c.s.last('open').view;await c.s.tell(id,'opened',{pages:1,same,sizes:[[720,540]]});await c.s.tell(id,'page',{page:1,asked:832,slide:heavy(300),pictures:{}});return host.find('fvBuilt').length};
 assert.deepEqual([await look('cd'),await look('ab')],[1,0]);
 }
 // Of heavy pages one comes after the other.
 {
 let most=0,f;const parted=()=>[0,1].filter(k=>{const n=f?stood(f,k):0;return n>0&&n<401}).length,c=clocked(()=>{most=Math.max(most,parted());return 16});
 f=await c.s.open({},2);await f.page(heavy(),{},1);await f.page(heavy(),{},2);for(let i=0;i<400;i++){c.s.turn();c.s.draw();await new Promise(setImmediate)}assert.deepEqual([stood(f,0),stood(f,1),most],[401,401,1]);
 }
 // Once some pages of a file were too slow, its next heavy one is not tried.
 {
 const c=clocked(()=>900),most=[];
 for(const page of [1,2,3,4,5]){const f=await c.s.open({same:'ab',at:{page}},9);let n=0;const was=c.s.c.requestAnimationFrame,k=f.host.find('fvPage').findIndex(b=>b.attrs['aria-label'].endsWith(' '+page));c.s.c.requestAnimationFrame=h=>{n=Math.max(n,stood(f,k));was(h)};await f.page(heavy(),{},page);await c.rest();c.s.c.requestAnimationFrame=was;most.push(n>0);assert.match(f.host.textContent,/These are its words/)}
 assert.deepEqual(most,[true,true,true,false,false]);
 }
 // Words that are too slow themselves end early, and say so.
 {
 const deck=slide([thing(all(300,()=>says('Die Fähre legt ab. '.repeat(9)))),...all(200,()=>box([0,0,9,9]))]),c=clocked(()=>900),f=await c.s.open();await f.page(deck);await c.rest();
 const [words]=f.host.find('fvSpoken'),lines=words.querySelectorAll('p').length;assert.ok(lines>3&&lines<300,'lines '+lines);assert.match(f.host.textContent,/Not everything is shown/);
 }
});
test('a page that was slow only at first is measured once more and shown as it looks',async()=>{
 let left=2,f;const c=clocked(()=>f&&stood(f)&&left-->0?3000:16);f=await c.s.open();await f.page(heavy());await c.rest();
 assert.deepEqual([stood(f),f.host.find('fvSpoken').length,f.v.matches().count],[401,0,1]);
});
test('a heavy page is parted before anything of it stands in the window',async()=>{
 const c=clocked(()=>16),f=await c.s.open(),was=Node.prototype.replaceChildren,shown=[];
 Node.prototype.replaceChildren=function(...v){for(const b of v)if(b instanceof Node&&b.classList.contains('fvBuilt'))shown.push(b.find('fvThing').filter(x=>x.style.display!=='none').length);return was.apply(this,v)};
 try{await f.page(heavy())}finally{Node.prototype.replaceChildren=was}assert.deepEqual(shown,[0]);
});
test('a very long text keeps the size its file says',async()=>{
 const size=async n=>{const c=clocked(()=>16),f=await c.s.open();await f.page(slide([thing(all(n,()=>says('Zwanzig Buchstaben..'.repeat(20))),{fits:true})]));await c.rest();return f.host.find('fvSays')[0].all().find(n=>n.localName==='p').style.fontSize};
 assert.equal(parseFloat(await size(90)),20);
});
test('a page that costs much stands only while it is in sight',async()=>{
 const look=async cost=>{let left=1,f;const c=clocked(()=>f&&stood(f)&&left-->0?cost:16);f=await c.s.open({},4);await f.page(heavy(20),{},1);await c.rest();const there=()=>f.host.find('fvPage').some(b=>b.attrs['aria-label'].endsWith(' 1'));assert.ok(there());f.scroll.scrollTop=660;f.scroll.fire('scroll');await c.rest();return there()};
 assert.deepEqual([await look(20),await look(400)],[true,false]);
});
test('the words of a slide are measured with one and the same tool',async()=>{
 const s=scene();let made=0;const was=s.c.document.createRange;s.c.document.createRange=()=>{made++;return was()};
 const f=await s.open({words:['zwei']});await f.page(slide([thing(all(40,()=>says('eins zwei drei')))]));assert.equal(f.v.matches().count,40);assert.ok(made<90,'made '+made);const before=made;
 for(const w of s.c.FileView.kit.words(f.host.find('fvFace')[0],()=>1,false))assert.ok(w.rect);assert.ok(made-before<3,'made for every word: '+(made-before));
});
test('words in a shape that is switched off or stands beside the slide are found, and said in its notes',async()=>{
 const deck=slide([thing([says('Ebbe')]),thing([says('Die Fähre')],{},{at:[-500,0,400,200]})],{unseen:['Fähre im Nebel']});
 const f=await scene().open({words:['fähre']});await f.page(deck);assert.equal(f.v.matches().count,2);
 assert.deepEqual(f.host.find('fvNotes')[0].children.map(n=>n.textContent),['Beside the slide: Die Fähre','Hidden on the slide: Fähre im Nebel']);
 const none=await scene().open({words:['ebbe']});await none.page(deck);const [aside]=none.host.find('fvAside');assert.ok(!aside.classList.contains('open'));assert.equal(aside.children[0].style.display,'none','no button for what nobody wrote about it');
});
test('the label of a hidden slide covers no words',async()=>{
 const at=async at=>{const f=await scene().open();await f.page(slide([thing([says('Fähre')],{},{at})],{hidden:true}));return f.host.find('fvUnseen').map(n=>n.className)};
 for(const [place,name] of [[[0,300,400,50],'fvUnseen'],[[0,0,400,200],'fvUnseen right'],[[0,0,720,200],'fvUnseen low']])assert.ok((await at(place)).every(n=>n===name),name);
});
