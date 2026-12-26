// Workbooks as they look, with a small stand-in for the page. No browser or test dependency.
// node --test crates/jsr/src/bin/letter/checks/sheet.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const read=n=>fs.readFileSync(path.join(__dirname,'..',n),'utf8');
let js=require('./scripts.cjs')('text','sheet-cells','sheet');
// Fault injection here mutates the test copy in memory, never the shipped asset.
const plants={
 'every-cell-asked':["if(!v.re.test(cells.filter(says).map(wordsOf).join('\\n')))return;",""],
 'later-rows-unmarked':["if(v.rows.length)looks();land();","land();"],
 'end-overtakes-the-rows':["if(v.rows.length)return void(v.after=data);",""],
 'open-sheet-chosen-a-step':["if(Math.abs(scroll.scrollTop-y)>1||to.page!==from.page||to.column!==from.column)say(", "say("],
 'sheet-stays-unread':["const level=v.level;api.level('off');v.failed=false;api.level(level)},",'},'],
 'whole-sheet-built':["s.at(s.ys,y+H*(1+.6*around))","pane.r2"],
 'headings-scroll-away':["v.fixed=[r,c];","r=c=0;v.fixed=[r,c];"],
 'tall-headings-fill-the-window':["if(s.ys[r+1]>high/2)r=0;","if(s.ys[r+1]>high*.7)r=0;"],
 'joined-cells-apart':["if(!says(cell)||covered.has(r*16384+cell[0]))continue;","if(!says(cell))continue;"],
 'found-cell-out-of-sight':["if(move)show1(h.r,h.c,true);","if(false)show1(h.r,h.c,true);"],
 'any-match-will-do':["if(g)k=v.hits.findIndex(h=>isGoal(h,g));else ",""],
 'words-stop-at-their-cell':["while(n<stop&&n<=s.columns&&right-xs[c+1]<more","while(false&&n<=s.columns&&right-xs[c+1]<more"],
 'words-over-full-cells':["for(let k=i+1;k<row.length;k++)if(says(row[k]))return row[k][0];",""],
 'cut-number-looks-whole':["shown??='#'","shown??=text;''??'#'"],
 'hidden-match-stays-hidden':["if(s.stretch(s.about.high,r)?.[2]===0)s.open.add(r);",""],
 'every-part-builds-again':[">=first&&(s.free||!key.includes('r')))",">=0)"],
 'late-rows-stay-out':["const n=v.grew;v.grew=0;grown(n)","v.grew=0"],
 'every-part-builds-by-itself':["more1(from);if(v.rows.length)","grown(from);if(v.rows.length)"],
 'columns-move-under-the-cells':["s.lay(s.z,v.room,s.small);","s.lay(s.z,v.room);"],
 'landing-builds-twice':["v.quiet=k>=0;turn(","turn("],
 'late-rows-while-typing':["if(FileView.busy())return void(v.grows=setTimeout(go,60));",""],
 'late-rows-stand-before-they-do':["v.owes||v.grows||","v.owes||"],
 'place-not-kept':["line:y,column:x","line:1,column:x"],
 'choice-into-hidden-rows':["by[0]?nextShown(s.ys,r,by[0]):r","by[0]?r+by[0]:r"],
 'copied-words-run-together':["rows.push(row.join('\\t'))","rows.push(row.join(' '))"],
 'sheets-or-nothing':["file.cover?say('failed'):instead?.();","file.cover?say('failed'):0;"],
 'sheets-in-spite':["if(kit.sheet&&shown.pages&&","if(kit.sheet&&"],
 'comments-out-of-reach':["  if(data.lines.length){\n    const n=v.sheets.length","  if(false){\n    const n=v.sheets.length"],
 'cut-words-stay-cut':["span.offsetWidth<=n.clientWidth&&span.offsetHeight<=n.clientHeight+3||","true||"],
 'part-as-sheet':["kit.sheets?.includes(file.kind)?{...file,built:true}:file","file"],
 'sheet-wears-a-slide-name':["toggle('fvLoose'","toggle('fvNotes'"],
 'cut-file-unsaid':["v.done&&v.cut&&!v.told?","false&&!v.told?"],
 'left-out-rows-unsaid':["if(this.gap&&row>","if(false&&row>"],
 'list-from-its-beginning':["&&line>=1?{line}:{}","&&line>=1?{}:{}"],
 'line-left-out-stays-out':["(line>=a&&line<=b||line>about.rows)","line>about.rows"],
 'tab-without-a-name':["!v.sheets.some(s=>s.about.name)","!v.sheets.length"],
 'list-as-words':["...LISTS];","];"],
 'cut-file-said-twice':["v.cut&&!v.told?","v.cut?"],
 'middle-words-cut':["  if(k>c+1)w=","  if(k>c+1||look.across===6)w="],
 'far-things-asked-for':["return !(x>s.xs[c2+1]||x+w<s.xs[c1]||","return !("],
 'lost-thing-unsaid':["items:[{at:[0,0,w,h],turn:0,flip:[false,false],paths:[],missing:{kind:'object',words:[]}}],","items:[],"],
 'words-on-things-unfound':["{v.said.set(n,text);lookOn(n,text);","{"],
 'match-on-a-thing-out-of-sight':["{v.owed=h;bring(...where(v.now,thing(h.n)[1]),true,true,true)}","{}"],
 'marks-gone-with-the-old-view':["own.fit();own.inked=null;","own.fit();"],
 'marks-hide-the-letters':["for(const r of letters){lit.add(r);own.lit.push(r)}",""],
 'things-gone-for-good':["return v.gone?undefined:again1();","return;"],
 'quiet-picture-keeps-its-helper':["if(!want.length&&v.level!=='live')unlink();",""],
 'chart-sheet-cut-off':["if(this.about.bare&&this.fits(z,wide,high))return;",""],
 'cover-of-another-sheet':["s.about.name===file.at?.sheet","false"],
 'cover-before-its-rows':["if(!v.done&&last<s.at(s.ys,high)&&last<s.last[0])return;",""],
 'cover-waits-for-all-rows':["if(!v.done&&last<s.at(s.ys,high)&&last<s.last[0])return;","if(!v.done)return;"],
 'cover-without-its-pictures':["!v.late&&[...v.laid.values()].some(el=>!el.children.length)","false"],
 'cover-waits-for-ever':["  laid(){late=setTimeout(()=>view.late(),2500)},\n",""],
 'cover-keeps-its-helper':["   release();host.replaceChildren(box);","   inner.remove();host.replaceChildren(box);"],
 'cover-failure-unsaid':["file.cover?say('failed'):instead?.()","instead?.()"],
 'cells-without-end':["<=(this.crowd||CROWD))break;",">=0)break;"],
 'cells-in-one-turn':["now?TURN/2:v.pace;","Infinity;"],
 'cells-around-without-end':["v.far.length||v.built>CROWD)return;","v.far.length)return;"],
 'cells-while-typing':["if(!now&&FileView.busy()){v.began=0;","if(false){v.began=0;"],
 'long-words-written-whole':["[from,from+most]);","[0,Infinity]);"],
 'long-words-from-their-beginning':["Math.floor(spare*end/2):0;","0:0;"],
 'line-for-every-cell':["if(flat?.[1]===l)flat[1]=q;else{","{"],
 'late-row-keeps-its-height':["if(this.rows.has(r))this.tall.set","this.tall.set"],
 'things-without-end':["if(seenNow.size>=THINGS||load+cost>MASS()||","if("],
 'things-painted-without-end':["s.light&&plain+bare>COST()","false"],
 'things-keep-their-shadows':["if(!s.light&&paint+all>COST())","if(false)"],
 'some-things-with-shadows':["for(const d of v.drawn.values())d.own=[];",""],
 'left-out-asked-again':["if(known?.key===key)return known.paint;",""],
 'first-row-that-begins-alike':["if(!rest&&own>=full*.6)","if(letters(wordsOf(cells.find(says))).startsWith(line.slice(0,30)))"],
 'cells-stand-before-they-do':["if(near.length||far.length)holds();",""],
 'thing-stands-before-it-does':["v.making.add(own);holds();",""],
 'small-sheet-called-gone':['gone:!file.cover,','gone:true,'],
 'closed-sheet-still-drawn':["function empty(){v.held?.();v.held=null;","function empty(){"],
 'picture-forgotten':["if(names.some(([k,name])=>pictures[k].again&&!v.shared.has(name)))","if(false)"],
 'picture-for-each-place':["const p=pictures[k]=v.shared.get(name);","const p=pictures[k]={...v.shared.get(name)};"],
 'pictures-without-end':["full&&(more||!v.dots.has(n))","false"],
 'pictures-asked-without-room':["full&&(more||!v.dots.has(n))","full&&more"],
 'pictures-while-typing':["if(want.length&&FileView.busy())rest1(60);else if(","if("],
 'picture-in-every-size':["2**(Math.ceil(Math.log2(clamp(w*ratio,40,3000))*4)/4)","clamp(w*ratio,40,3000)"],
 'pictures-kept-for-good':["if(v.shared.size>v.drawn.size+20)spare();",""],
 'things-weighed-as-pages':["[wide/z,high/z]","had.slide.size"],
 'things-left-out-unsaid':["page:v.left?t('Not everything on this sheet is shown'):","page:"],
 'things-while-typing':["const wait=v.fitting||FileView.busy()||","const wait=v.fitting||"],
 'things-in-one-turn':["v.spent+mass>SPEND","false"],
 'cover-in-one-turn':["file.cover?TURN/4*swift:","file.cover?Infinity:"],
 'cover-while-typing':["if(file.cover)return FileView.busy()?void calm(land):cover();","if(file.cover)return cover();"],
 'cover-however-full':["if(v.built>WORDS)return say('failed');",""],
 'cover-laid-out-before-its-fonts':["space.style.display='none';say('laid');","say('laid');"],
 'cover-squeezes-its-things':["Math.max(t[1],t[5])+1","0"],
 'only-single-rows-marked':["if(d.r2<r1||d.r1>r2||","if(d.r1!==d.r2||d.r2<r1||d.r1>r2||"],
 'difference-on-another-sheet-lost':["if(v.now.n!==d.sheet)turn(d.sheet);const s=v.now,r=clamp(d.r1","const s=v.now,r=clamp(d.r1"],
 'other-tab-unsaid':["if(again)v.pair?.moved();",""],
 'sheet-not-said-beside':["v.done&&v.landed?{kind:file.kind,cut:v.cut,","false?{kind:file.kind,cut:v.cut,"],
 'standing-words-upside-down':["look.turn>0?'fvUp':'fvDown'","look.turn<0?'fvUp':'fvDown'"],
};
if(process.env.JSR_SHEET_PLANT){
 const [before,after]=plants[process.env.JSR_SHEET_PLANT]||[];
 assert.ok(before&&js.split(before).length===2,'known, unique control mutation');js=js.replace(before,()=>after);
}
class Text{constructor(data){this.data=data;this.nodeType=3;this.nodeName='#text'}get textContent(){return this.data}remove(){if(this.up){this.up.kids.splice(this.up.kids.indexOf(this),1);this.up=null}}}
const LETTER=8;
class Node{
 constructor(name){Object.assign(this,{localName:name,nodeName:name.toUpperCase(),tagName:name.toUpperCase(),nodeType:1,kids:[],attrs:{},handlers:{},dataset:{},hidden:false,className:'',scrollTop:0,scrollLeft:0,vars:{}});
  const vars=this.vars;this.style={setProperty(k,v){vars[k]=v}};const has=()=>new Set(this.className.split(/\s+/).filter(Boolean));
  this.classList={contains:c=>has().has(c),add:(...all)=>all.forEach(c=>this.classList.toggle(c,true)),remove:c=>this.classList.toggle(c,false),toggle:(c,on=!has().has(c))=>{const s=has();on?s.add(c):s.delete(c);this.className=[...s].join(' ')}}}
 get clientWidth(){return this.localName==='span'?0:parseFloat(this.style.width)||WIDE} get clientHeight(){return parseFloat(this.style.height)||HIGH}
 // Eight to a letter, sixteen to a line.
 get offsetWidth(){return Math.max(...this.textContent.split('\n').map(l=>l.length))*LETTER} get offsetHeight(){return this.textContent.split('\n').length*16}
 get parentElement(){return this.up||null} get parentNode(){return this.up||null} get firstChild(){return this.kids[0]||null} get lastChild(){return this.kids.at(-1)||null} get isConnected(){let n=this;while(n.up)n=n.up;return n.host===true}
 get textContent(){return this.kids.map(k=>k.textContent).join('')} set textContent(v){this.replaceChildren(String(v))}
 set innerHTML(_){throw Error('markup')} get childNodes(){return this.kids} get children(){return this.kids.filter(k=>k instanceof Node)}
 append(...v){for(let k of v){if(!(k instanceof Node||k instanceof Text))k=new Text(String(k));k.remove();k.up=this;this.kids.push(k)}}
 prepend(k){k.remove();k.up=this;this.kids.unshift(k)}
 after(k){k.remove();k.up=this.up;this.up.kids.splice(this.up.kids.indexOf(this)+1,0,k)}
 replaceChildren(...v){for(const k of this.kids)k.up=null;this.kids=[];this.append(...v)}
 remove(){if(this.up){this.up.kids.splice(this.up.kids.indexOf(this),1);this.up=null}}
 cloneNode(){const n=new Node(this.localName);n.className=this.className;Object.assign(n.style,this.style);return n}
 all(){return this.children.flatMap(k=>[k,...k.all()])} find(c){return this.all().filter(n=>n.classList.contains(c))}
 matches(all){return all.split(',').some(q=>this.one(q))} one(q){return q.split('.').every((p,i)=>i?this.classList.contains(p):!p||this.localName===p)} querySelectorAll(q){return this.all().filter(k=>k.matches(q))} querySelector(q){return this.querySelectorAll(q)[0]||null}
 contains(n){for(;n;n=n.up)if(n===this)return true;return false} setAttribute(k,v){this.attrs[k]=String(v)} hasAttribute(k){return k in this.attrs}
 getBoundingClientRect(){return {left:0,top:0,right:WIDE,bottom:HIGH,width:WIDE,height:HIGH}}
 addEventListener(k,f){(this.handlers[k]??=[]).push(f)} fire(k,ev={}){let gone=false;for(const f of this.handlers[k]||[]){if(gone)break;f({target:this,preventDefault(){},stopPropagation(){},stopImmediatePropagation(){gone=true},...ev})}}
 focus(){} select(){}
}
const WIDE=832,HIGH=600;
function scene(){
 const sent=[],later=[];let frames=[];
 const c=vm.createContext({console:{error(e){throw e}},hear(_,f){c.tells=f},list:{little:null},devicePixelRatio:1,
  document:{body:Object.assign(new Node('body'),{host:true}),createElement:n=>new Node(n),createElementNS:(_,n)=>new Node(n),activeElement:null,addEventListener(){}},
  ResizeObserver:class{observe(){}disconnect(){}},performance,requestAnimationFrame:f=>frames.push(f),setTimeout:(f,ms)=>{if(f)f.ms=ms||0;return later.push(f)},clearTimeout:i=>{if(i)later[i-1]=null},queueMicrotask:f=>f()});
 c.window=c;c.ipc={postMessage:t=>sent.push(JSON.parse(t).ask)};vm.runInContext(js,c);
 const draw=()=>{while(frames.length){const now=frames;frames=[];now.forEach(f=>f())}},last=op=>sent.findLast(a=>a.op===op);
 const tell=(view,op,data)=>{c.tells({view,op,...JSON.parse(JSON.stringify(data))});draw()};
 return {c,sent,last,tell,draw,late(){for(const f of later.splice(0))f?.()},
  // The turns that follow at once, one after the other; how many there were.
  turns(most=1e4){let n=0;for(;n<most;n++){const i=later.findIndex(f=>f&&f.ms<=60);if(i<0)break;const f=later[i];later[i]=null;f();draw()}return n},
  // What the slide code makes of one thing: its words, eight to a letter, on lines of their own.
  slides(){
   const sum=(all,k)=>all.reduce((a,i)=>a+(i[k]||0),0);
   // What each costs to paint is said by the test: `all` of it, and the `rest` without shadows.
   Object.assign(c.FileView.kit,{COST:600,NONE:{},weighed:items=>({all:sum(items,'all')||sum(items,'rest'),rest:sum(items,'rest'),ease:{}})});
   c.FileView.kit.built=async data=>{const element=new Node('div'),said=data.slide.items.map(i=>i.missing?'missing':i.said);element.append(...said);
    return {element,size:data.slide.size,fit(){},*fitting(){},words:()=>said.flatMap((t,n)=>t.split(' ').map((text,k)=>({text,before:k?' ':'\n',seen:true,edges:[],places:(i,j)=>[[i*8,n*16,(j+1)*8,n*16+16]]})))}};
  },
  // Opens a file and lets the helper answer with these parts of its rows.
  open(about,pieces,file={},lines=[],on={}){
   const host=new Node('div');host.host=true;const v=(about.list?c.FileView.kit.sheet:c.FileView.open)(host,{handle:'s:1',name:'a.xlsx',kind:'xlsx',words:[],...file},on),id=last('open').view;
   const f={host,v,id,part:rows=>tell(id,'sheet',{rows}),end:(l=lines,on=[])=>tell(id,'beside',{lines:l,on}),
    // The helper answers what is wanted; what is built stands after a turn.
    async thing(n,said){tell(last('open').view,'thing',{page:n,asked:last('want').pages.find(p=>p.page===n)?.width||99,...said==null?{error:'x'}:{slide:{size:[96,48],items:[{said}],notes:[]},pictures:{}}});await new Promise(r=>setImmediate(r));draw()},
    get scroll(){return host.find('fvScroll')[0]},cells:()=>host.find('fvCell'),
    cell:text=>host.find('fvCell').find(n=>n.textContent===text),at:text=>{const n=f.cell(text);return n&&['left','top','width','height'].map(k=>parseFloat(n.style[k]))}};
   tell(id,'opened',{book:book(about),cut:about.cut||false,...about.limits?{limits:about.limits}:{}});for(const p of pieces)f.part(p);if(lines)f.end();return f;
  }};
}
// One sheet with columns 64 wide and rows 20 high, unless said.
const sheet=(more={})=>({name:'Kasse',hidden:false,tab:null,width:64,height:20,wide:[],high:[[1,1,20,0]],fixed:[0,0],joined:[],lines:true,right:false,bare:false,things:[],rows:9,columns:5,...more});
const book=({sheets,looks=[],...one})=>({pieces:1,cut:false,first:0,fonts:['Arial'],looks:[{size:110,font:0},...looks],sheets:sheets||[sheet(one)]});
const row=(r,...cells)=>[0,r,cells.map((t,i)=>t==null?null:[i+1,0,typeof t==='number'?'n':'t',String(t)]).filter(Boolean)];
const HEAD=[Math.round(2*7+14),20];

test('a row is asked before its cells',()=>{
 const s=scene(),word=r=>r%5===1?'two lanterns, a lantern':'bolt',rows=Array.from({length:40},(_,i)=>row(i+1,'n'+(i+1),word(i+1),i%7?'x':'Lantern'));let asked=0;
 const all=vm.runInContext('String.prototype',s.c),was=all.matchAll;all.matchAll=function(re){asked++;return was.call(this,re)};
 const one=s.open({rows:40,columns:3},[rows],{words:['lantern']});assert.ok(asked<=3*13,asked+' cells asked');assert.equal(one.v.matches().count,22);
});
test('of a long sheet only the part in sight is built, also after a jump',()=>{
 const s=scene(),rows=Array.from({length:50000},(_,i)=>row(i+1,'n'+(i+1))),f=s.open({rows:50000,columns:1},[rows]);
 assert.ok(f.cell('n1'),'the beginning');assert.ok(f.cells().length<200,f.cells().length+' cells');
 f.scroll.scrollTop=600000;f.scroll.fire('scroll');s.draw();
 assert.ok(f.cell('n30001')&&!f.cell('n1'),'the middle');assert.ok(f.cells().length<200,f.cells().length+' cells');
 // Around it only while there are not too many.
 const g=scene(),all=g.open({rows:400,columns:400,width:8,high:[[1,400,5,0]]},[dense(400,400,'a','t')]);g.turns();assert.ok(all.cells().length<34000,all.cells().length+' cells');
});
test('letters and numbers stand around the cells, and headings that stay do not scroll',()=>{
 const s=scene(),f=s.open({fixed:[1,1],rows:9,columns:30},[[row(1,'Tag','Summe'),row(2,'Mo',5)]]);
 assert.deepEqual(f.host.find('fvLetter').slice(0,3).map(n=>n.textContent),['A','B','C']);
 assert.deepEqual(f.host.find('fvNumber').slice(0,3).map(n=>n.textContent),['1','2','3']);
 const where=t=>['fvCorner','fvTop','fvLeft','fvBody'].find(p=>f.host.find(p)[0].contains(f.cell(t)));
 assert.deepEqual(['Tag','Summe','Mo','5'].map(where),['fvCorner','fvTop','fvLeft','fvBody']);
});
test('headings higher than half of the window scroll along',()=>{
 const s=scene(),f=s.open({fixed:[1,0],high:[[1,1,340,0]]},[[row(1,'Tag'),row(2,'Mo')]]);
 assert.ok(f.host.find('fvBody')[0].contains(f.cell('Tag')));
});
test('cells that are one stand once, over the place of all',()=>{
 const s=scene(),f=s.open({joined:[[1,2,1,3]]},[[row(1,'Kopf')]]);
 assert.equal(f.cells().filter(n=>n.textContent==='Kopf').length,1);assert.deepEqual(f.at('Kopf'),[0,0,192,40]);
});
test('the found cell stands in sight with its mark and a frame around it',()=>{
 const rows=Array.from({length:3000},(_,i)=>row(i+1,'Zeile '+(i+1),i===2000?'zur Fähre':'nichts'));
 const s=scene(),f=s.open({rows:3000,columns:2},[rows],{words:['fähre'],at:{lines:['Zeile 2001 zur Fähre']}});
 assert.equal(f.v.state().page,1);const y=2000*20,top=f.scroll.scrollTop;
 assert.ok(y>=top&&y<top+HIGH,'in sight: '+top);
 assert.deepEqual([f.v.matches().at,f.v.matches().count],[1,1]);
 const here=f.host.find('here').filter(n=>n.localName==='mark');assert.ok(here.length&&here.every(n=>n.textContent==='Fähre'));
 assert.equal(parseFloat(f.host.find('fvPick')[0].style.top)+1,y);
});
test('words reach over empty neighbours, and never over one that says something',()=>{
 const s=scene(),long='Dreißig Buchstaben sind zu lang',f=s.open({rows:3},[[[0,1,[[1,0,'t',long]]],row(2,long+'!','voll')]]);
 assert.ok(f.at(long)[2]>200,'free: '+f.at(long));assert.equal(f.at(long+'!')[2],64,'taken');
});
test('words in the middle of several cells reach out of their own where no other cell says the same',()=>{
 const s=scene(),long='Dreißig Buchstaben sind zu lang',f=s.open({looks:[{size:110,across:6}],rows:2},[[[0,1,[[3,1,'t',long]]],[0,2,[[2,1,'t','Kopf'],[3,1,3]]]]]);
 assert.ok(f.at(long)[0]<128,'out to the left as well: '+f.at(long));assert.deepEqual(f.at('Kopf'),[64,20,128,20]);
});
test('a number too wide for its column never looks like a shorter one',()=>{
 const s=scene(),f=s.open({wide:[[1,1,30,0]],rows:2},[[row(1,1234567890)]]),n=f.cells()[0];
 assert.match(n.textContent,/^#+$/);assert.equal(n.dataset.tip,'1234567890');
});
test('a hidden row the search found something in is shown, the others stay hidden',()=>{
 const s=scene(),f=s.open({high:[[2,3,0,0]],rows:4},[[row(1,'a'),row(2,'Fähre'),row(3,'geheim'),row(4,'b')]],{words:['fähre']});
 assert.ok(f.cell('Fähre'));assert.ok(!f.cell('geheim'));
 assert.deepEqual(f.host.find('fvShut').map(n=>n.textContent),['2']);
});
test('rows that come later are added, and what stands already is not built again',()=>{
 const rows=(a,b)=>Array.from({length:b-a},(_,i)=>row(a+i,'n'+(a+i))),s=scene(),f=s.open({rows:4000,columns:1},[],{state:{v:1,form:'sheet',page:1,line:1,column:1,top:0,zoom:0}},null);
 f.part(rows(1,70));const n=f.cell('n5');assert.ok(n,'the first rows are shown before the last came');
 f.part(rows(70,2000));s.turns();f.part(rows(2000,4000));s.turns();f.end([]);assert.equal(f.cell('n5'),n,'the same element');
});
test('rows that come later for a part in sight are shown, and marked a little at a time, the same places in the same order',()=>{
 const s=scene(),f=s.open({rows:20,columns:1},[],{words:['fähre'],at:{lines:['die Fähre nach Hause']}},null);
 f.part([row(1,'die Fähre nach Hause')]);assert.ok(f.cell('die Fähre nach Hause'),'found at once');f.part([row(7,'später')]);s.turns();assert.ok(f.cell('später'));
 // Where the file gives no heights they are as high as their words need.
 const g=s.open({rows:60,columns:2,high:[],looks:[{size:400,font:0}]},[[[0,1,[[1,0,'t','a']]]]],{words:['a']},null);assert.ok(g.cell('a'));g.part([[0,3,[[1,1,'t','gross']]]]);s.turns();assert.ok(g.at('gross')[3]>50,String(g.at('gross')));
 // Words found only later get their marks there too.
 const rows=Array.from({length:40},(_,i)=>row(i+1,'n'+(i+1),i%5===1?'two lanterns, a lantern':'Lantern')),one=s.open({rows:40,columns:2},[rows],{words:['lantern']}),k=s.open({rows:40,columns:2},[],{words:['lantern']},null),marks=f=>f.host.find('fvCell').filter(n=>n.children[0]?.children.some(m=>m.localName==='mark')).map(n=>n.textContent);
 // Each look at the clock takes long, so every row waits for a turn of its own.
 let t=0;s.c.performance={now:()=>t+=10};k.part(rows.slice(0,5));k.part(rows.slice(5));k.end([]);
 assert.ok(k.v.matches().count<40,'not all at once');assert.equal(k.v.matches().all,false,'more may follow');s.turns();
 assert.deepEqual({...k.v.matches()},{...one.v.matches()});assert.deepEqual(marks(k),marks(one));assert.ok(marks(k).length>5);
});
// How often a cell with these words was made.
const made=(s,text)=>{const all=[],own=s.c.document.createElement;s.c.document.createElement=n=>{const e=own(n);all.push(e);return e};return ()=>all.filter(n=>n.classList.contains('fvCell')&&n.textContent===text).length};
test('rows that come one part after the other are built once for all of them, and not while somebody types',()=>{
 const s=scene(),f=s.open({rows:30,columns:1},[],{words:['fähre'],at:{lines:['die Fähre']}},null);
 f.part([row(1,'die Fähre')]);const n=made(s,'n2');for(let r=2;r<12;r++)f.part([row(r,'n'+r)]);
 s.c.FileView.busy=()=>true;s.turns(9);assert.equal(n(),0,'while somebody types');
 s.c.FileView.busy=()=>false;s.turns();assert.ok(n()<=1,'built '+n()+' times');
});
test('the place a file opens at is built once, with its mark',()=>{
 const s=scene(),n=made(s,'Fähre'),f=s.open({rows:30,columns:1},[[row(1,'oben'),row(3,'Fähre')]],{words:['fähre'],at:{lines:['Fähre']}});s.turns();
 assert.equal(n(),1);assert.equal(f.host.find('here').filter(n=>n.localName==='mark').length,1);
});
test('columns stay where they are while more rows come',()=>{
 // Rows without a height are high only once their words are here; so many low ones call for wider columns.
 const s=scene(),rows=(a,b)=>dense(b,300,'a','t').slice(a),f=s.open({rows:900,columns:300,width:1,height:1,high:[]},[],{words:['anfang'],at:{lines:['anfang']}},null);
 f.part([row(1,'anfang'),...rows(1,20)]);s.turns();const lefts=()=>[...new Set(f.cells().map(n=>parseFloat(n.style.left)))].sort((a,b)=>a-b).slice(0,40).join(' '),before=lefts();
 f.part(rows(20,900));s.turns();assert.ok(before);assert.equal(lefts(),before);
});
test('a sheet comes back at the place it was left at',()=>{
 const rows=Array.from({length:900},(_,i)=>row(i+1,'n'+(i+1))),s=scene(),f=s.open({rows:900,columns:1},[rows]);
 f.scroll.scrollTop=8000;f.scroll.fire('scroll');s.draw();const left=f.v.state();
 const again=scene().open({rows:900,columns:1},[rows],{state:left});
 assert.equal(again.scroll.scrollTop,8000);assert.ok(!JSON.stringify(left).includes('n4'),'no words in it');
});
test('the arrow keys go from cell to cell and past hidden rows',()=>{
 const s=scene(),f=s.open({high:[[2,3,0,0]],rows:5},[[row(1,'a','b'),row(4,'vier')]]),press=(key,more={})=>f.host.find('fileView')[0].fire('keydown',{key,target:f.scroll,...more});
 f.scroll.fire('pointerdown',{button:0,clientX:HEAD[0]+5,clientY:HEAD[1]+5,pointerId:1});f.scroll.fire('pointerup',{pointerId:1});
 press('ArrowDown');assert.equal(f.host.find('fvSaid')[0].textContent,'A4, vier');press('ArrowUp');press('ArrowRight');assert.equal(f.host.find('fvSaid')[0].textContent,'B1, b');
});
test('chosen cells are copied as cells',()=>{
 const s=scene(),f=s.open({rows:2,columns:2},[[row(1,'Tag','Summe "netto"'),row(2,null,5)]]),view=f.host.find('fileView')[0];let got='';
 view.fire('keydown',{key:'a',ctrlKey:true,target:f.scroll});view.fire('copy',{clipboardData:{setData:(_,t)=>got=t}});
 assert.equal(got,'Tag\t"Summe ""netto"""\n\t5');
});
test('where the sheets cannot be shown, their words stand in the same place',()=>{
 const s=scene(),host=new Node('div');host.host=true;const v=s.c.FileView.open(host,{handle:'s:1',name:'a.xlsx',kind:'xlsx',words:['fähre']},{}),first=s.last('open');
 assert.equal(first.words,undefined);s.tell(first.view,'words',{});
 assert.equal(s.last('open').words,true);assert.equal(host.find('fvText').length,1);assert.equal(host.find('fvSheets').length,0);
 assert.equal(v.element,host.find('fvText')[0]);v.close();assert.equal(host.kids.length,0);
});
test('with previews switched off the words are shown at once',()=>{
 const s=scene(),host=new Node('div');s.c.FileView.pages(false);s.c.FileView.open(host,{handle:'s:1',name:'a.xlsx',kind:'xlsx',words:[]},{});
 assert.equal(host.find('fvText').length,1);assert.equal(s.last('open').plain,true);
});
test('the opened row of a result asks for the words of a workbook',()=>{
 const s=scene();s.c.FileView.part(new Node('div'),{handle:'s:1',name:'a.xlsx',kind:'xlsx',words:[],at:{lines:['x']}},{});assert.equal(s.last('open').words,true);
});
test('comments and other words beside the cells have a tab of their own, and a match leads there',()=>{
 const s=scene(),f=s.open({rows:1},[[row(1,'a')]],{words:['fähre']},['Kim: zur Fähre?']);
 assert.deepEqual(f.host.find('fvTab').map(n=>n.textContent),['Kasse','Comments and more']);
 assert.equal(f.host.find('fvTab')[1].attrs['aria-selected'],'true');assert.ok(f.cell('Kim: zur Fähre?'));
});
test('choosing the sheet that is open is no step to go back from, another one is',()=>{
 const s=scene(),jumps=[],f=s.open({sheets:[sheet(),sheet({name:'Zwei'})]},[[row(1,'a'),[1,1,[[1,0,'t','b']]]]],{},[],{jumped:(a,b)=>jumps.push([a.page,b.page])}),tab=n=>f.host.find('fvTab')[n];
 tab(0).onclick();assert.deepEqual(jumps,[]);tab(1).onclick();tab(1).onclick();assert.deepEqual(jumps,[[1,2]]);
});
test('a chosen cell whose words are cut shows them all, one whose words fit does not',()=>{
 const s=scene(),far='weit '.repeat(6000),long='Zeile eins\nZeile zwei\nZeile drei',f=s.open({looks:[{size:110,wrap:true}],rows:3},[[[0,1,[[1,1,'t',long]]],row(2,'kurz'),row(3,far)]]);
 const press=y=>{f.scroll.fire('pointerdown',{button:0,clientX:HEAD[0]+5,clientY:HEAD[1]+y,pointerId:1});f.scroll.fire('pointerup',{pointerId:1})};
 press(5);assert.equal(f.host.find('fvWhole')[0]?.textContent,long);press(25);assert.equal(f.host.find('fvWhole').length,0);
 // Also those of which the sheet writes only the beginning.
 press(45);assert.equal(f.host.find('fvWhole')[0]?.textContent,far);
});
test('a workbook of which only the beginning came says so',()=>{
 const s=scene(),f=s.open({cut:true,rows:1},[[row(1,'a')]]);assert.match(f.host.find('fvBar')[0].textContent,/Only the beginning is shown/);
 assert.match(s.open(long(),apart).host.find('fvBar')[0].textContent,/Only a part is shown/);
});
const long=(gap=[4,200],more={})=>({sheets:[sheet({name:'',high:[],gap,rows:203,columns:1,...more})],cut:true,list:true}),apart=[[row(1,'Name'),row(2,'b'),row(3,'c')],[row(201,'x'),row(202,'zur Fähre'),row(203,'z')]];
test('rows of a long list that are left out are said to be, and the later ones keep their numbers',()=>{
 const s=scene(),f=s.open(long(),apart);assert.ok(f.cell('Rows 4 to 200 are not shown.'));
 assert.deepEqual(f.host.find('fvNumber').slice(0,6).map(n=>n.textContent),['1','2','3','','201','202']);assert.equal(f.at('x')[1],4*f.at('b')[1]);
});
test('a list of values is a sheet without a tab',()=>{
 const s=scene(),f=s.open(long(null),[apart[0]],{kind:'csv'});assert.equal(f.host.find('fvTabs')[0].hidden,true);assert.equal(f.scroll.attrs['aria-label'],'a.xlsx');
});
test('a file of values between commas opens as a sheet',()=>{
 const s=scene(),host=new Node('div');host.host=true;s.c.FileView.open(host,{handle:'s:1',name:'a.csv',kind:'csv',words:[]},{});assert.equal(host.find('fvSheets').length,1);
});
const found1=(line,text)=>({page:null,line,lines:[text]});
test('of several matches the one the search showed is chosen, also where many rows begin alike',()=>{
 {const s=scene(),f=s.open({rows:3},[[row(1,'Fähre'),row(2,'die Fähre nach Hause')]],{words:['fähre'],at:{lines:['die Fähre nach Hause']}});assert.equal(f.v.matches().at,2)}
 const web='http://example.org/id/district-council/newcastle-staffs/register/of/land',cells=(r,...t)=>[0,r,t.map((x,i)=>typeof x==='number'?[i+1,0,'n',String(x)]:[i*4+1,0,'t',x])];
 const rows=[cells(1,web,'Ferry Lane','alte Fähre'),cells(2,web,'Mill Road','zur Mühle'),cells(3,web,4711,'Harbour','neue Fähre am Hafen'),cells(4,web,'Harbour','keine')];
 const lands=(line,all=rows)=>{const s=scene(),f=s.open({rows:9,columns:20},[],{words:['fähre'],at:found1(9,line)},null);f.part(all);const early=f.cells().length>0;f.end([]);return [f.v.place?.()??null,f.host.find('fvPick').map(n=>[n.style.left,n.style.top].join())[0],early]};
 const at=(column,r)=>[64*(column-1),20*(r-1)];
 const picked=x=>{const [l,t]=x[1].split(',').map(parseFloat);return [Math.round(l/64),Math.round(t/20)]};
 const [first]=[picked(lands(web+'\tFerry Lane\talte Fähre'))],third=lands(web+'\t4,711\tHarbour\tneue Fähre am Hafen');
 assert.equal(picked(third)[1]-first[1],2,'the third row');assert.equal(picked(third)[0]-first[0],4,'its last cell');assert.ok(third[2],'before all rows are here');
 // The same for a file that is open already, or opening, and is sent to another place.
 for(const open of [true,false]){const s=scene(),f=s.open({rows:9,columns:20},[],{words:['fähre'],at:found1(9,web+'\tFerry Lane\talte Fähre')},null);if(!open)f.part([rows[3]]);f.part(open?rows:rows.slice(1,3));if(open)f.end([]);f.v.go(found1(9,web+'\tHarbour\tneue Fähre am Hafen'));if(!open)f.end([]);
  const cell=f.host.find('fvPick').map(n=>Math.round((parseFloat(n.style.top))/20))[0]-first[1];assert.equal(cell,2,open?'open already':'still opening')}
 // Of a line that begins later than its row, as much as it says.
 assert.equal(picked(lands('Harbour\tneue Fähre am Hafen und mehr'))[1]-first[1],2);
 // A line that nothing here says leads to the first match, not to a row without one.
 assert.equal(picked(lands('keine Ahnung '+web))[1]-first[1],0);
});
test('of a long list the part around the found line is asked for',()=>{
 const s=scene();s.c.FileView.kit.sheet(new Node('div'),{handle:'s:1',name:'a.csv',kind:'csv',words:['fähre'],at:found1(202,'zur Fähre')},{});assert.equal(s.last('open').line,202);
});
test('a line of a long list that did not come is fetched when it is jumped to, and one that came is not',()=>{
 const s=scene(),f=s.open(long(),apart,{kind:'csv',words:['fähre'],at:found1(202,'zur Fähre')}),first=s.last('open');
 f.v.go(found1(203,'z'));assert.equal(s.last('open'),first);
 f.v.go(found1(100,'die Fähre'));assert.notEqual(s.last('open'),first);assert.ok(!f.cell('x'));
});
test('where the line above says that the file was read in part, the bar does not say it again',()=>{
 const s=scene(),f=s.open({cut:true,limits:{cut:true},rows:1},[[row(1,'a')]]);
 assert.equal(f.host.find('fvLimits')[0].textContent,'Only part of this file was read, the rest is not found');assert.doesNotMatch(f.host.find('fvBar')[0].textContent,/beginning/);
});
test('standing words are written upwards or downwards, as the cell says',()=>{
 const s=scene(),f=s.open({looks:[{size:110,turn:90},{size:110,turn:-90}],rows:1},[[[0,1,[[1,1,'t','hinauf'],[2,2,'t','hinab']]]]]);
 assert.ok(f.cell('hinauf').classList.contains('fvUp')&&f.cell('hinab').classList.contains('fvDown'));
});
test('what lies on the cells stands at its place, and only what is near is asked for',async()=>{
 const s=scene();s.slides();const f=s.open({columns:300,things:[[1,3,5,2,4,5,0,4,0],[2,2,0,200,0,0,64,0,128]]},[[row(1,'a')]]);
 assert.deepEqual(s.last('want').pages.map(p=>p.page),[1]);await f.thing(1,'Schild');
 const n=f.host.find('fvOnCells');assert.deepEqual(n.map(n=>['left','top','width','height'].map(k=>parseFloat(n.style[k]))),[[68,45,124,35]]);assert.equal(n[0].textContent,'Schild');
 f.scroll.scrollLeft=195*64;f.scroll.fire('scroll');s.draw();assert.deepEqual(s.last('want').pages.map(p=>p.page),[2]);
});
test('a thing that cannot be shown says so at its place',async()=>{
 const s=scene();s.slides();const f=s.open({things:[[1,3,0,2,0,5,0,4,0]]},[[row(1,'a')]]);await f.thing(1,null);assert.equal(f.host.find('fvOnCells')[0].textContent,'missing');
});
test('words on a thing are found where they stand on it',async()=>{
 const s=scene();s.slides();const f=s.open({rows:4000,things:[[1,3000,0,2,0,0,48,0,96]]},[[row(1,'a')]],{words:['fähre']},null);
 f.end([],[[1,'zur Fähre\n']]);assert.deepEqual([f.v.matches().at,f.v.matches().count],[1,1]);assert.equal(f.host.find('fvTab').length,1);
 const y=2999*20,top=f.scroll.scrollTop;assert.ok(y>=top&&y<top+HIGH,'in sight: '+top);
 await f.thing(1,'zur Fähre');const here=f.host.find('fvMarks')[0].children;assert.equal(here.length,1);assert.equal(here[0].className,'here');assert.equal(here[0].style.width,40/96*100+'%');
});
test('found letters on a thing are dark on yellow as in a cell, and forgotten with the thing',async t=>{
 const s=scene();s.slides();const all=new Map();s.c.CSS={highlights:all};s.c.Highlight=Set;const built=s.c.FileView.kit.built;
 s.c.FileView.kit.built=async d=>{const one=await built(d),words=one.words;return {...one,words:()=>words().map(w=>({...w,letters:(i,j)=>({said:w.text.slice(i,j+1),startContainer:one.element})}))}};
 const f=s.open({rows:40,things:[[1,3,0,2,0,0,48,0,96]]},[[row(1,'a')]],{words:['fähre']},null);
 const real=Object.getOwnPropertyDescriptor(Node.prototype,'isConnected');t.after(()=>Object.defineProperty(Node.prototype,'isConnected',real));
 Object.defineProperty(Node.prototype,'isConnected',{configurable:true,get(){return !this.gone}});
 f.end([],[[1,'zur Fähre\n']]);await f.thing(1,'zur Fähre');
 // As many as there are marks: finding the words is another test's business.
 const marks=()=>f.host.find('fvMarks').flatMap(m=>m.children),lit=word=>{const now=[...all.get('fvFound')];assert.equal(now.length,marks().length);assert.ok(marks().every(i=>/\blit\b/.test(i.className))&&now.every(r=>r.said===word));return now};
 lit('Fähre');f.v.words(['zur']);
 for(const r of lit('zur'))r.startContainer.gone=true;f.v.zoom('in');await f.thing(1,'zur Fähre');lit('zur');
});
test('the marks on a thing stay when the view is laid out anew',async()=>{
 const s=scene();s.slides();const f=s.open({rows:40,things:[[1,3,0,2,0,0,48,0,96]]},[[row(1,'a')]],{words:['fähre']},null);
 f.end([],[[1,'zur Fähre\n']]);await f.thing(1,'zur Fähre');
 const marks=()=>f.host.find('fvMarks').flatMap(m=>m.children).length,was=marks();f.v.zoom('in');await f.thing(1,'zur Fähre');f.v.zoom('fit');assert.equal(marks(),was);
});
test('a quiet view lets the helper go once all stands, and asks again when more comes into sight',async()=>{
 const s=scene();s.slides();const f=s.open({sheets:[sheet({things:[[1,3,0,2,0,5,0,4,0]]}),sheet({name:'Alt',things:[[2,3,0,1,0,0,64,0,128]]})]},[[row(1,'a')]],{level:'still'});
 assert.ok(!s.last('close'));await f.thing(1,'Schild');assert.equal(s.last('close').view,f.id);
 f.v.level('live');f.host.find('fvTab')[1].onclick();const id=s.last('open').view;assert.notEqual(id,f.id);
 s.tell(id,'beside',{lines:[],on:[]});assert.deepEqual([s.last('want').view,s.last('want').pages.map(p=>p.page)],[id,[2]]);
});
test('a chart that is a sheet of its own fits into the window',()=>{
 const s=scene();s.slides();const f=s.open({bare:true,things:[[1,1,0,1,0,0,1200,0,1664]]},[]);
 const n=f.host.find('fvOnCells')[0];assert.deepEqual(['width','height'].map(k=>parseFloat(n.style[k])),[WIDE,600]);assert.equal(f.host.find('fvLetter').length,0);
});
test('markup in a cell stays text, and hidden sheets have no tab',()=>{
 const s=scene(),f=s.open({sheets:[sheet({rows:1}),sheet({name:'Alt',hidden:true})]},[[row(1,'<img src=x onerror=1>')]]);
 assert.ok(f.cell('<img src=x onerror=1>'));assert.deepEqual(f.host.find('fvTab').map(n=>n.hidden),[false,true]);
});
test('a sheet wears no name that the look of slides already gives a meaning',()=>{
 const own=new Set(js.slice(js.indexOf('FileView.kit.sheet=')).match(/\bfv[A-Z]\w*/g)),slides=new Set(read('view/slide.css').match(/(?<=\.)fv[A-Z]\w*/g));
 assert.ok(own.size>20&&slides.size>5);// One is the slides' own, meant as they mean it.
 assert.deepEqual([...own].filter(n=>slides.has(n)).sort(),['fvUnseen']);
});
// ---- the first cells, small, in the row of a result
function cover(s,about,file={}){
 const host=new Node('div'),said=[];host.host=true;
 const v=s.c.FileView.kit.sheetCover(host,{handle:'s:1',name:'a.xlsx',kind:'xlsx',wide:150,high:100,...file},{ready:o=>said.push(['ready',o.high]),failed:o=>said.push(['failed',o.later])}),id=s.last('open').view;
 s.tell(id,'opened',{book:book(about),cut:false});
 return {v,host,said,id,part:rows=>{s.tell(id,'sheet',{rows});s.turns()},end:()=>{s.tell(id,'beside',{lines:[],on:[]});s.turns()},has:text=>host.find('fvCell').some(n=>n.textContent===text)};
}
const many=(n,from,to,text)=>Array.from({length:to-from+1},(_,i)=>[n,from+i,[[1,0,'t',text+(from+i)]]]);
test('the small picture of a sheet stands once the rows in it are here, whatever still comes',()=>{
 const s=scene(),f=cover(s,{rows:9000,columns:9});assert.equal(s.last('open').part,true);
 f.part(many(0,1,40,'n'));assert.deepEqual(f.said,[['ready',100]]);assert.ok(f.has('n1')&&!f.has('n40'),'only what is in it');
});
test('the small picture of a sheet waits for the rows that belong into it',()=>{
 const s=scene(),f=cover(s,{rows:9000,columns:9});
 f.part(many(0,1,3,'n'));assert.deepEqual(f.said,[]);f.part(many(0,4,60,'n'));f.end();assert.ok(f.has('n9'),'the rows that came later');
});
test('the small picture shows the sheet the words were found on',()=>{
 const s=scene(),f=cover(s,{sheets:[sheet({name:'Eins'}),sheet({name:'Zwei'})]},{at:{sheet:'Zwei'}});
 f.part([...many(0,1,9,'a'),...many(1,1,9,'b')]);f.end();assert.ok(f.has('b1')&&!f.has('a1'));
});
test('a sheet that was not read yet comes once it is, and one read again keeps its size',()=>{
 const rows=Array.from({length:900},(_,i)=>row(i+1,'n'+(i+1))),s=scene(),f=s.open({rows:900,columns:1},[rows]);
 const come=()=>{const id=s.last('open').view;s.tell(id,'opened',{book:book({rows:900,columns:1}),cut:false});s.tell(id,'sheet',{rows});s.tell(id,'beside',{lines:[],on:[]})},opens=()=>s.sent.filter(a=>a.op==='open').length;
 f.v.zoom('in');const {zoom}=f.v.state();assert.ok(zoom>1);
 f.v.renew();assert.equal(opens(),2);come();assert.equal(f.v.state().zoom,zoom);
 f.v.renew();s.tell(s.last('open').view,'failed',{message:'This file was not read yet.',why:null,again:false});assert.equal(f.host.find('fvNote')[0].hidden,false);
 f.v.renew();come();assert.equal(f.host.find('fvNote')[0].hidden,true);assert.ok(f.cell('n1'));assert.equal(f.v.state().zoom,zoom);
});
test('the small picture stays when its helper goes back, and goes when it is closed',()=>{
 const s=scene(),g=cover(s,{rows:9000});g.part(many(0,1,60,'n'));assert.equal(s.last('close')?.view===g.id,g.said.length===1,'as soon as it stands');g.end();assert.ok(g.has('n1'));g.v.close();assert.equal(g.host.kids.length,0);
});
const ON=[[1,1,0,1,0,3,0,3,0]];
test('a sheet that is closed is told to be gone, a small picture only to need its helper no more',()=>{
 const s=scene(),g=cover(s,{rows:9000});g.part(many(0,1,60,'n'));g.end();assert.ok(g.has('n1'));
 assert.deepEqual(s.sent.filter(a=>a.op==='close'&&a.view===g.id).map(a=>!!a.gone),[false]);
 const f=s.open({rows:9},[[row(1,'x')]]);f.v.close();assert.equal(s.last('close').gone,true);
});
test('the small picture waits for what lies on its cells',async()=>{
 const s=scene();s.slides();const f=cover(s,{things:ON});f.part(many(0,1,9,'n'));f.end();assert.deepEqual(f.said,[]);
 s.tell(f.id,'thing',{page:1,asked:99,slide:{size:[96,48],items:[{said:'Bild'}],notes:[]},pictures:{}});for(let i=0;i<4;i++){s.draw();s.turns();await new Promise(r=>setImmediate(r))}
 assert.deepEqual(f.said,[['ready',100]]);assert.equal(f.host.find('fvOnCells')[0].textContent,'Bild');
});
test('the small picture does not wait for ever for what lies on its cells',()=>{
 const s=scene(),f=cover(s,{things:ON});f.part(many(0,1,9,'n'));f.end();s.late();assert.deepEqual(f.said.map(a=>a[0]),['ready']);
});
test('where no small picture can be made the row is told so',()=>{
 const s=scene();let f=cover(s,{});s.tell(f.id,'words',{});assert.deepEqual(f.said,[['failed',false]]);
 f=cover(s,{});s.tell(f.id,'failed',{message:'x'});assert.deepEqual(f.said,[['failed',true]]);
});
// ---- what a hostile sheet can't ask for
const dense=(rows,columns,text='1',sort='n')=>Array.from({length:rows},(_,i)=>[0,i+1,Array.from({length:columns},(_,k)=>[k+1,0,sort,text])]);
const tiny=(rows,columns,more={})=>({rows,columns,width:1,height:1,high:[[1,rows,1,0]],...more});
test('of a sheet whose cells are dots no more are in sight than a page can hold',()=>{
 const s=scene(),f=s.open(tiny(900,900),[dense(900,900,'a','t')]);s.turns();
 const heads=f.host.find('fvLetter');assert.ok(heads.length>20&&heads.length<500,String(heads.length));
 // As they would stand on one screen.
 const [w,h]=[heads[0],f.host.find('fvNumber')[0]].map((n,i)=>parseFloat(i?n.style.height:n.style.width));assert.ok(WIDE/w*(HIGH/h)<=16500,w+' x '+h);
});
test('many cells are built in turns, those in sight first and none while somebody types',()=>{
 const s=scene(),f=s.open({rows:300,columns:90,width:20,high:[[1,300,8,0]]},[dense(300,90,'ab','t')]);
 const first=f.cells().length;assert.ok(first>300&&first<=1300,'at once '+first);
 s.c.FileView.busy=()=>true;const before=f.cells().length;s.turns(20);assert.equal(f.cells().length,before);
 s.c.FileView.busy=()=>false;s.turns();
 const seen=f.cells().filter(n=>parseFloat(n.style.left)<WIDE&&parseFloat(n.style.top)<HIGH).length;assert.ok(seen>=Math.floor(WIDE/20-2)*Math.floor(HIGH/8-3),'all in sight '+seen);
});
test('of words much longer than their cell only those with room are written',()=>{
 const s=scene(),long='anfang '+'w '.repeat(15000)+'ende',f=s.open({rows:3,columns:3,looks:[{size:110,font:0,across:3}]},[[[0,1,[[1,0,'t',long],[2,0,'t','x']]],[0,2,[[1,1,'t',long],[2,0,'t','x']]]]]);
 const [left,,right]=f.cells().map(n=>n.textContent);assert.ok(left.length<500&&left.startsWith('anfang'));assert.ok(right.length<500&&right.endsWith('ende'));
});
test('the lines between cells are few strokes, however many cells there are',()=>{
 const s=scene(),f=s.open({rows:60,columns:12},[dense(60,12)]);s.turns();
 const strokes=f.host.find('fvLines').length?0:f.host.all().filter(n=>n.attrs.class==='fvLines').map(n=>n.attrs.d.split('M').length-1);
 assert.ok(strokes.length&&strokes.every(n=>n<=32+16),String(strokes));
});
const quiet=async(s,most=12)=>{for(let i=0;i<most;i++){s.turns();await new Promise(r=>setImmediate(r));s.draw()}};
const crowd=n=>Array.from({length:n},(_,i)=>[i+1,1,0,1,0,3,0,3,0]);
test('things on a sheet have a limit together, come in turns, and never while somebody types',async()=>{
 const s=scene();s.slides();const f=s.open({things:crowd(900),rows:9},[[row(1,'a')]]);f.end();s.turns();
 assert.equal(f.host.find('fvOnCells').length,600);assert.ok(f.host.find('fvBar')[0].textContent.includes('Not everything on this sheet is shown'));
 let built=0;const own=s.c.FileView.kit.built;s.c.FileView.kit.built=(...a)=>{built++;return own(...a)};
 s.c.FileView.busy=()=>true;
 for(let n=1;n<=9;n++)s.tell(f.id,'thing',{page:n,asked:99,slide:{size:[96,48],items:[{said:'x'.repeat(2500)}],notes:[]},pictures:{}});
 const quiet=async()=>{for(let i=0;i<6;i++){await new Promise(r=>setImmediate(r));s.draw()}};
 await quiet();assert.equal(built,0);s.c.FileView.busy=()=>false;s.turns(1);await quiet();assert.ok(built>0&&built<9,'in one turn '+built);
 for(let i=0;i<9;i++){s.turns();await quiet()}assert.equal(built,9);
});
test('what things on a sheet cost to paint has a limit together: first none has shadows, then some are left out',async()=>{
 const s=scene();s.slides();const light=[];const own=s.c.FileView.kit.built;s.c.FileView.kit.built=(d,changed,run,bare)=>{light.push(!!bare);return own(d)};
 const see=async(n,item)=>{
  light.length=0;const f=s.open({things:crowd(n),rows:9},[[row(1,'a')]]);f.end();
  for(let k=1;k<=n;k++)s.tell(f.id,'thing',{page:k,asked:99,slide:{size:[96,48],items:[{said:'s',...item}],notes:[]},pictures:{}});
  await quiet(s);
  return [f.host.find('fvOnCells').length,light.at(-1)];
 };
 assert.deepEqual(await see(5,{all:100,rest:10}),[5,false]);
 assert.deepEqual(await see(9,{all:100,rest:10}),[9,true]);assert.ok(light.filter(l=>l).length===9,'all alike');
 // This window is higher than a page, so each costs 111.
 assert.deepEqual(await see(9,{all:100,rest:100}),[5,true]);
 // What was let go again, because there are so many, isn't asked for once more.
 const f=s.open({things:crowd(200),rows:9},[[row(1,'a')]]);f.end();let answers=0,seen=0;
 for(;answers<60;answers++){
  const wants=s.sent.filter(a=>a.op==='want'&&a.view===f.id).slice(seen);if(!wants.length)break;seen+=wants.length;
  for(const {page,width} of wants.at(-1).pages)s.tell(f.id,'thing',{page,asked:width,slide:{size:[96,48],items:[{said:'s',rest:100}],notes:[]},pictures:{}});
  await quiet(s,3);
 }
 assert.ok(answers<45,'asked again and again');
});
// The native side: gives what is wanted, and names a picture it has sent already. `of` says which one a
// thing shows, `side` how many dots it is wide and high.
const gives=(s,f,of,side=600)=>{
 let seen=0;const sent=new Set(),asked=[];s.slides();const kit=s.c.FileView.kit,own=kit.built,shown=[],lent=[];
 kit.lender=()=>({held:new Map(),defs:new Node('defs')});kit.built=(d,changed,run,bare,one)=>{for(const p of Object.values(d.pictures)){shown.push(p);lent.push(one);p.shown??={url:p.png};one.held.set(p.png,'')}return own(d)};
 return {asked,shown,lent,async all(rounds=99){for(let i=0;i<rounds;i++){
  const wants=s.sent.filter(a=>a.op==='want'&&a.view===f.id).slice(seen);seen+=wants.length;
  for(const want of wants.at(-1)?.pages||[]){
   asked.push(want);const n=of(want.page),key=n+':'+want.width,again=sent.has(key)&&!want.fresh;sent.add(key);
   s.tell(f.id,'thing',{page:want.page,asked:want.width,slide:{size:[96,48],items:[{said:'s'}],notes:[]},pictures:{[n]:again?{again:want.width}:{png:key,asked:want.width,wide:side,high:side}}});
  }
  await quiet(s,3);
 }}};
};
test('one picture on many places of a sheet is kept once, also in nearly the same size',async()=>{
 const s=scene();s.slides();const f=s.open({things:Array.from({length:40},(_,i)=>[i+1,1,0,1,0,0,0,40+i%4,300+i%4]),rows:9},[[row(1,'a')]]),g=gives(s,f,()=>7);f.end();await g.all(20);
 assert.equal(f.host.find('fvOnCells').filter(n=>n.children.length).length,40);
 assert.equal(new Set(g.shown).size,1);assert.equal(new Set(g.lent).size,1);assert.ok(f.host.contains(g.lent[0].defs));
});
test('pictures on a sheet have a limit together, and with no room left none is asked for',async()=>{
 const s=scene();s.slides();const f=s.open({things:Array.from({length:90},(_,i)=>[i+1,1,0,1,0,0,0,400,800]),rows:9},[[row(1,'a')]]),g=gives(s,f,n=>n,2000);f.end();await g.all(40);
 const n=f.host.find('fvOnCells').length;assert.ok(n>9&&n*800*800<=16e6,n+' pictures');assert.ok(g.asked.length<n+12,g.asked.length+' asked for');
});
test('while somebody types no more pictures are asked for',async()=>{
 const s=scene();s.slides();const f=s.open({things:crowd(30),rows:9},[[row(1,'fähre')]],{words:['fähre'],at:{lines:['fähre']}},null),g=gives(s,f,n=>n);
 s.c.FileView.busy=()=>true;f.end([]);s.turns(20);assert.ok(!s.last('want'));s.c.FileView.busy=()=>false;await g.all(20);assert.equal(new Set(g.asked.map(w=>w.page)).size,30);
});
test('a picture far away is let go, and asked for anew when it is needed',async()=>{
 const s=scene();s.slides();const f=s.open({things:Array.from({length:300},(_,i)=>[i+1,1+i*4,0,1,0,3+i*4,0,3,0]),rows:1300},[many(0,1,1300,'n')]),g=gives(s,f,n=>n);f.end();await g.all(9);
 for(let y=0;y<24000;y+=900){f.scroll.scrollTop=y;f.scroll.fire('scroll');s.draw();await g.all(6)}
 assert.ok(g.asked.length>=280,'all seen: '+g.asked.length);assert.ok(g.lent[0].held.size<=110+f.host.find('fvOnCells').length,'kept '+g.lent[0].held.size);
 f.scroll.scrollTop=0;f.scroll.fire('scroll');s.draw();await g.all(60);
 const near=f.host.find('fvOnCells').filter(n=>parseFloat(n.style.top)<HIGH);assert.ok(near.length&&near.every(n=>n.children.length)&&g.shown.every(p=>p.png),'there again');
});
test('a thing on a sheet is weighed as large as it stands there',()=>{
 const s=scene();s.slides();const pages=[];const own=s.c.FileView.kit.weighed;s.c.FileView.kit.weighed=(items,page)=>{pages.push([...page]);return own(items)};
 // 192 of its 96 wide, and 60 of its 48 high.
 const f=s.open({things:[[1,1,0,1,0,3,0,3,0]],rows:9},[[row(1,'a')]]);f.end();
 s.tell(f.id,'thing',{page:1,asked:99,slide:{size:[96,48],items:[{said:'s'}],notes:[]},pictures:{}});
 assert.equal(pages.length,1);const [w,h]=pages[0],wide=parseFloat(f.host.find('fvOnCells')[0].style.width);
 assert.ok(Math.abs(w*wide/96-960)<1&&Math.abs(h*wide/96-Math.max(540,HIGH))<1,String([w,h,wide]));
});
test('a sheet counts as being drawn until its cells and what lies on them stand',async()=>{
 const s=scene();s.slides();const f=s.open({rows:60,columns:40,width:20,high:[[1,60,9,0]],things:crowd(1)},[dense(60,40)]);
 const said=()=>s.sent.filter(a=>a.op==='stands'&&a.view===f.id).length;let at=null;
 for(let i=0;i<400&&s.turns(1);i++)if(at===null&&said())at=f.cells().length;
 assert.ok(said()>0&&at===f.cells().length&&at>1500,'said with '+at+' of '+f.cells().length);
 let built=null;const own=s.c.FileView.kit.built;s.c.FileView.kit.built=d=>new Promise(go=>{built=()=>go(own(d))});
 const before=said();s.tell(f.id,'thing',{page:1,asked:99,slide:{size:[96,48],items:[{said:'s'}],notes:[]},pictures:{}});
 s.turns();assert.ok(built);assert.equal(said(),before,'while a thing is built');built();await quiet(s);assert.ok(said()>before);
 // One that is closed meanwhile holds nothing back.
 s.tell(f.id,'thing',{page:1,asked:99,slide:{size:[96,48],items:[{said:'s'}],notes:[]},pictures:{}});s.turns();const last=said();f.v.close();s.draw();s.turns();assert.ok(said()>last);
});
test('while rows that came wait to be built a sheet still counts as being drawn',()=>{
 const s=scene(),f=s.open({rows:60,columns:1},[[row(1,'fähre')]],{words:['fähre'],at:{lines:['fähre']}},null),told=()=>s.sent.filter(a=>a.op==='stands').length;
 // Somebody types and moves the sheet meanwhile.
 s.turns();const then=told();assert.ok(then);s.c.FileView.busy=()=>true;f.part([row(5,'b')]);f.scroll.fire('scroll');s.draw();s.turns(9);assert.equal(told(),then);
});
test('the small picture of a sheet comes in short steps, never while somebody types, or not at all',()=>{
 const s=scene();s.c.FileView.busy=()=>true;const f=cover(s,{rows:60,columns:9,width:30,high:[[1,60,14,0]]});
 s.tell(f.id,'sheet',{rows:dense(60,9,'ab','t')});s.tell(f.id,'beside',{lines:[],on:[]});s.turns(20);assert.equal(f.host.find('fvCell').length,0,'while somebody types');
 s.c.FileView.busy=()=>false;s.turns(1);const book=f.host.find('fvBook')[0],first=f.host.find('fvCell').length;assert.ok(first>0&&first<300,'in one step '+first);assert.equal(book.style.display,'none','not laid out yet');
 s.turns();assert.deepEqual(f.said.map(a=>a[0]),['ready']);
 // More words than one small picture may hold.
 const full=cover(s,{rows:400,columns:90,width:9,high:[[1,400,9,0]]});full.part(dense(400,90,'a','t'));full.end();assert.deepEqual(full.said,[['failed',false]]);
});
test('things in a small picture keep their size, also those that end below it',async()=>{
 const s=scene();s.slides();const f=cover(s,{things:[[1,1,0,1,0,90,0,3,0]],rows:200});f.part(many(0,1,60,'n'));f.end();
 s.tell(f.id,'thing',{page:1,asked:99,slide:{size:[96,48],items:[{said:'Bild'}],notes:[]},pictures:{}});for(let i=0;i<4;i++){s.draw();s.turns();await new Promise(r=>setImmediate(r))}
 assert.equal(parseFloat(f.host.find('fvOnCells')[0].style.height),20*89);
});
// ---- beside another file
test('the cells that are different are marked, one strip for each row, and a missing row as a line',()=>{
 const s=scene(),f=s.open({},[[row(1,'a','b','c'),row(2,'d','e','f'),row(3,'g','h','i')]]);
 f.v.differ([{sheet:0,r1:1,r2:2,c1:2,c2:3,n:1,kind:'changed'},{sheet:0,r1:3,r2:3,c1:1,c2:1,n:2,kind:'absent'}]);
 const all=f.host.find('fvDiffer');assert.deepEqual(all.map(n=>n.className),['fvDiffer changed','fvDiffer changed','fvDiffer absent']);
 assert.deepEqual(all.map(n=>['width','height'].map(k=>parseFloat(n.style[k])<5?0:1).join('')),['11','11','10']);f.v.differ(null);assert.equal(f.host.find('fvDiffer').length,0);
});
test('a difference on a sheet nobody opened yet is gone to there',()=>{
 const s=scene(),f=s.open({sheets:[sheet({name:'Eins'}),sheet({name:'Zwei',rows:90})]},[[row(1,'a')],Array.from({length:90},(_,i)=>[1,i+1,[[1,0,'t','z'+(i+1)]]])]);
 f.v.differ([{sheet:1,r1:70,r2:70,c1:1,c2:1,n:1,kind:'changed'}]);f.v.bring(1,200);s.draw();assert.ok(f.cell('z70'));assert.equal(f.host.find('now').length,1);assert.ok(f.scroll.scrollTop>900);
});
test('beside another file a workbook says its sheets, and that somebody goes to another one',()=>{
 const s=scene(),f=s.open({sheets:[sheet({name:'Eins'}),sheet({name:'Zwei'})]},[[row(1,'a')],[[1,1,[[1,0,'t','b']]]]]),got=[];let moved=0;f.v.pair({said(d){got.push(d)},moved(){moved++},stood(){}});
 assert.deepEqual(Array.from(got[0].sheets,x=>x.name+' '+got[0].value(x.rows.get(1)[0])),['Eins a','Zwei b']);f.host.find('fvTab')[1].onclick();assert.ok(moved>0);
});
