// The file view with a small stand-in for its page. No browser or test dependency.
// node --test crates/jsr/src/bin/letter/checks/view.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const read=n=>fs.readFileSync(path.join(__dirname,'..',n),'utf8');
let js=require('./scripts.cjs')('text','differ'),css=read('view/view.css');
// Fault injection here mutates the test copy in memory, never the shipped asset.
const plants={
 'typed-words-without-frame':['!!v.re?.exact&&!v.re.typed','!!v.re?.exact','view/view.js'],
 'typed-words-one-by-one':['.length>1){const re=phrase','.length>99){const re=phrase','view/kit.js'],
 'typed-figure-in-a-longer-one':['re.typed&&inFigure(text,m)','false','view/kit.js'],
 'sign-not-looked-for':["return pattern([text])||new RegExp(","return pattern([text])||null&&new RegExp(",'view/kit.js'],
 'rest-of-the-file-on-pointing-only':["[t('Only part of this file was read, the rest is not found')]","['Only part of this file was read','Words in the rest of the file are not found.']",'view/kit.js'],
 'part-narrower-than-its-row':['if(free>0){','if(false){'],
 'part-shrinks-to-fit-all':['if(narrow&&clear(all))','if(narrow&&(clear(all)||room<500))'],
 'every-page-asked':['const order=[];for(let n=a;n<=b;n++)','const order=[];for(let n=a;n<(busy()?b+1:v.sizes.length);n++)'],
 'hidden-word-marked':['if(!w.seen)continue;',''],
 'broken-word-lost':["if(w.before==='\\n'&&",'if(false&&'],
 'wide-page-shrinks-all':['wide=room()/w;','wide=room()/Math.max(...v.sizes.map(q=>q[0]));'],
 'zoom-forgets-the-hand':['v.top[n]+dy*scale(n)-y','v.top[n]'],
 'foreign-place-taken':["&&s.top>=0&&s.top<=1&&(","&&(s.form==='pages'||s.top>=0&&s.top<=1)&&("],
 'foreign-text-place-taken':["&&s.top>=0&&s.top<=1&&(","&&(s.form==='text'||s.top>=0&&s.top<=1)&&("],
 'still-keeps-helper':['else{release();soon()','else{soon()'],
 'compared-loses-its-helper':['!paper&&v.pair&&!v.counted','false'],
 'compared-without-helper-unread':['return v.pair&&wake();','return;'],
 'compared-page-stays-empty':["else if(v.pair)wake()",""],
 'third-file-waits':['for(const old of awake.slice(0,-LIVE))old.yield();',''],
 'close-leaves-helper':['unlink(own.gone!==false);own.empty()','own.empty()'],
 'next-stays-on-page':['pages.find(p=>p>n)??pages[0]','n'],
 'part-takes-a-file-helper':["&&shown.pages)release=asks(id,receive,{handle:file.handle,part:true})","&&shown.pages)release=asks(id,receive,{handle:file.handle})"],
 'part-shows-both-columns':['const own=runs.find(','const own=near.length<4?[runs[0][0],runs.at(-1)[1]]:runs.find('],
 'part-measures-in-picture-dots':['wide()*perPoint)','wide()/perPoint)'],
 'part-one-column-beside-empty-room':['else if(narrow)for(','else if(false)for('],
 'part-cuts-long-lines':['right-left<=most?[left,right]:[a,right]','[a,c]'],
 'passage-in-one-block-only':['for(const within of [true,false])','for(const within of [])'],
 'part-silent-without-match':['if(!here)return plain();','if(!here)return release();'],
 'place-without-scroll':['top:r.top+v.top[n]-scroll.scrollTop,width','top:r.top+v.top[n],width'],
 'file-names-the-element':["kind==='li'?'div':'p';","kind==='li'?'div':kind;"],
 'match-ends-at-bold':[' at+=text.length;\n','\n'],
 'hidden-words-always':['node.hidden=!say(p,spans)','say(p,spans)'],
 'nearest-line-leads':['.sort((a,b)=>b[1]-a[1])',''],
 'first-of-the-block-leads':['h[0]===i&&h[2]>=line','h[0]===i'],
 'long-text-built-whole':['>s.top+2*H)break','>Infinity)break'],
 'guess-moves-the-reader':['scroll.scrollTop+=move',''],
 'text-place-loses-its-depth':['+s.top*el.getBoundingClientRect().height',''],
 'text-next-stops-at-the-end':['choose((k+v.hits.length)%v.hits.length)','choose(clamp(k,0,v.hits.length-1))'],
 'silent-about-the-rest':['if(i<0&&v.cut&&v.want.length)','if(false)'],
 'copy-misses-the-unseen':['if(want.length)steady(want','if(false)steady(want'],
 'width-moves-the-text':['if(wide&&wide!==now&&v.here)put(v.here);else ',''],
 'text-zoom-forgets-the-match':['return scroll.scrollTop+now.top+part*now.height-line','return scroll.scrollTop'],
 'scan-words-unplaced':['const flat=r-l>(b-t)*.8||text.length<3','const flat=false'],
 'title-always':["v.named=!!v.title&&!v.hits.length&&","v.named=!!v.title&&"],
 'title-counted':["if(v.named)sheet.prepend(","if(false)sheet.prepend("],
 'hidden-loses-its-page':["if(v.stood)put(v.stood);",""],
 'rest-stays-empty':["if(v.level==='still')start();else if(v.pair)","if(v.pair)"],
 'small-sheet-large':["scroll.clientWidth/SHEET:1","1:1"],
 'long-table-uneven':["all+=w*.62+1.4;g.append(c)","all+=w*.62+1.4"],
 'all-takes-the-window':["{all:()=>{getSelection()?.selectAllChildren(sheet);","{_:()=>{"],
 'all-is-what-is-drawn':["const text=all?","const text=false?"],
 'frame-for-every-hand':["classList.toggle('fvByKey',keys)","classList.toggle('fvByKey',true)"],
 'photo-in-a-small-box':["(photo||v.level==='still'?scroll.clientWidth:Math.min(scroll.clientWidth,READ+2*SIDE))","(v.level==='still'?scroll.clientWidth:Math.min(scroll.clientWidth,READ+2*SIDE))"],
 'photo-sticks-to-the-top':["if(photo&&v.sizes.length===1&&v.level!=='still')y=","if(false)y="],
 'photo-hangs-down-on-its-card':["v.sizes.length===1&&v.level!=='still'","v.sizes.length===1"],
 'page-number-cut-below':['.fvBar .fvWhere{line-height:1.4;','.fvBar .fvWhere{','view/view.css'],
 'photo-colours-the-room-below':['.fvScroll:has(>.fvSheet)::selection,','','view/view.css'],
 'photo-stays-where-it-was':["(!v.whole&&!photo||scroll.clientHeight===highWas)","true"],
 'photo-comes-back-too-large':['v.whole!==itself()','v.whole'],
 'photo-at-page-width':["(photo||v.sizes[0][0]","(v.sizes[0][0]"],
 'word-page-tiny':["||v.sizes[0][0]>v.sizes[0][1]);","||true);"],
 'mail-keeps-its-dot':["?blocks.map(sentOn):blocks","?blocks:blocks"],
 'mail-day-loses-the-place':["bare.set(shown,letters(text));return shown;","return shown;"],
 'mail-row-keeps-its-dot':["blocks.push(...dated(data.blocks.filter(b=>b[0]!=='title'),kind,mail))","blocks.push(...data.blocks.filter(b=>b[0]!=='title'))"],
 'video-without-play':["if(file.kind==='video'&&on.first?.id==='original'){",'if(false){'],
 'video-card-as-far-as-played':["if(file.kind==='video')file={...file,state:null};",''],
 'photo-says-no-match':["v.counted&&field.value","v.counted"],
 'page-drawn-again':["had.asked>=width&&had.asked<=width*1.2","had.asked===width"],
 'match-far-in-its-line-missed':['return (wants&&saying(p.text,spans,wants)?.k)??','return '],
 'lands-on-the-first':["if(p.found?.length)v.pick=shownIn(p,p.spans,p.found,file.at?.lines,v.re);landOn(n);","landOn(n);"],
 'renewed-page-goes-first':['if(v.sizes.length&&!paper){unlink();return start()}',''],
 'refused-stays-refused':["own.renew();\n",'\n'],
 'read-late-at-its-start':["v.sought=!!v.re&&","v.sought=false&&"],
 'read-late-moves-the-reader':["v.at||v.used?undefined:",""],
 'text-stays-unread':["const level=v.level;api.level('off');v.failed=false;api.level(level)},",'},'],
 'refusal-without-again':["first,data.again&&{","first,false&&{"],
 'refusal-without-a-way':["told(data.why)||more,first,","told(data.why)||more,null,"],
 'broken-page-without-a-way':["live&&v.pages===1&&on.first","null"],
 'page-of-many-with-a-way':["live&&v.pages===1&&on.first","live&&on.first"],
 'mailbox-from-its-start':["...lineOf(v.back||file.at),asked:","...lineOf(v.back||(file.at?.line>99?null:file.at)),asked:"],
 'mail-read-again-by-its-line':["file.mail=v.mail.print||null;",""],
 'mail-under-its-row-by-its-line':["...(file.mail?{mail:file.mail}:{}),",""],
 'mail-of-a-gone-mailbox-unnamed':["const itsMail=()=>file.mail?","const itsMail=()=>file.mail&&MAILBOX.includes(file.kind)?"],
 'mail-gone-to-by-its-line':["to.mail?to.mail!==v.mail.print:",""],
 'mail-beside-it-taken-for-it':["other({line},mail);say('mail',null);","other({line},mail);"],
 'mail-beside-it-by-its-line':["beside(near.line,near.print)","beside(near.line)"],
 'mail-leafed-to-by-its-line':["beside(line,v.mail.beside?.[by<0?0:1])","beside(line)"],
 'mail-beside-it-gone-ends-the-view':["data.why==='gone'&&v.leaving?.mail","false"],
 'way-back-by-its-line':["v.mail?.print?{...told(),mail:v.mail.print}:told()","told()"],
 'mail-kept-by-its-block':["v.mail?{...at,line:v.mail.line,top:0}:at","at"],
 'mails-of-the-last-search':["if(v.mail&&asked&&v.landed)","if(false)"],
 'mail-steps-nowhere':["b.disabled=!mail?.[i?'after':'before']","b.disabled=true"],
 'other-mail-not-a-step':["say('jumped',from,left())}\n","}\n"],
 'pages-in-spite':["||!shown.pages)",")"],
 'every-slide-asked':['!v.photos.has(n)).slice(0,24)',"!v.photos.has(n)).concat(v.blocks.map(slideOf).filter(Boolean)).slice(0,24)"],
 'slide-photo-lost':["if(n===data.page)drawn(","if(n===data.page&&v.inside)drawn("],
 'photo-moves-the-reader':['scroll.scrollTop+=by','0'],
 'jump-without-moving':["if(Math.abs(scroll.scrollTop-y)>1||to.page!==from.page||to.column!==from.column)say(","say("],
 'words-painted-while-typing':["root?.add('fvHush')","root?.remove('fvHush')"],
 'words-while-typing':['if(busy())return covers();',''],
 'pages-while-typing':["v.level==='live'&&(busy()||","v.level==='live'&&("],
 'count-while-typing':['if(busy()){counting=setTimeout(seek','if(false){counting=setTimeout(seek'],
 'words-of-unseen-pages':['for(let n=top(),b=pageAt(scroll.scrollTop+scroll.clientHeight);n<=b;n++)if(bare(n))','for(const n of v.shown.keys())if(bare(n))'],
 'scan-words-twice':['.filter(w=>!said(w.rect))',''],
 'still-file-counts-as-opened':["...(v.level==='still'?{still:true}:{})",''],
 'tried-again-without-the-keys':["own.start();scroll.focus({preventScroll:true})","own.start()"],
 'refused-pages-stay-empty':["v.back=place();empty()}","v.back=place();bar.hidden=true;sheet.replaceChildren()}"],
 'closed-file-goes-on-standing':['unlink(own.gone!==false)','unlink(own.gone)'],
 'put-away-called-gone':['unlink();own.empty();own.off?.()','unlink(true);own.empty();own.off?.()'],
 'standstill-unsaid':['held:longest.get(id)','held:0'],
 'heavy-unsaid':['if(l.heavy)out','if(false)out'],
 'stands-before-painted':["requestAnimationFrame(()=>requestAnimationFrame(()=>setTimeout(()=>{telling","(f=>f())(()=>(f=>f())(()=>(f=>f())(()=>{telling"],
 'stands-while-it-builds':['if(!drawing.get(id)){send','if(true){send'],
 'limits-unsaid':["if(!paper)limits(root,data.limits);const again",'const again'],
 'part-silent-about-limits':["if(data.op==='opened'){say('limits',data.limits);count=","if(data.op==='opened'){count="],
 'turning-offered-always':["file.kind==='picture'||!!v.pictures.get(n)?.scan","true"],
 'turned-page-keeps-its-shape':['v.sizes[n]=[h,w];v.turns','v.turns'],
 'turning-loses-the-match':['return k===1?[1-b,l,1-t,r]','return k===1?[l,t,r,b]'],
 'turned-page-back-on-its-side':['data.sizes.map(stood)','data.sizes'],
 'sideways-scan-as-it-lies':['return best>=.6&&best>=1.5*as?turned.indexOf(best)+1:0','return 0'],
 'any-photo-turned':['best>=.6&&best>=1.5*as','best>=as'],
 'upright-page-keeps-its-shape':['if(up.k%2){const at','if(false){const at'],
 'part-as-it-lies':['if(up.k%2)size=[size[1],size[0]];',''],
 'cut-line-copied-in-pieces':["(text&&!joined?'\\n':'')","(text?'\\n':'')"],
 'everything-in-the-window':["is('all')&&act.all","is('all')&&false"],
 'empty-file-still-opening':['()=>!v.ready&&!v.blocks.length','()=>!v.blocks.length'],
 'cover-only-with-words':['if(!v.chunks.length)return pictures(0);','if(!v.chunks.length)return;'],
 'cover-below':["if(v.beside==='cover')sheet.prepend","if(v.beside==='cover')sheet.append"],
 'cover-in-spite':["||!shown.pages?{plain","?{plain"],
 'long-text-from-its-start':["slice(0,500)}:lineOf(file.at))})","slice(0,500)}:{})})"],
 'row-from-its-start':["{}),...lineOf(file.at)})","{})})"],
 'lines-that-begin-alike':['holds(b,want.core)','holds(b,want[0].slice(0,60))','view/text.js'],
 'place-out-of-reach':["passage(v.blocks,want,v.re,!far)","passage(v.blocks,want,v.re,true)"],
 'left-out-unmarked':["v.blocks.some(b=>b[0]==='gap')","false"],
 'text-part-leaves-the-column':['if(table&&m.right>r.right-12&&by>0)','if(false)'],
 'view-first-page-above':['pageAt(scroll.scrollTop+GAP+1)','pageAt(scroll.scrollTop+GAP)'],
 'view-stands-with-another-page':['if(seen()&&!v.pictures.has(n))return;',''],
 'view-waits-for-a-page-left':['if(v.pictures.size)readies();',''],
 'text-part-keeps-helper':['  release();\n  const most','  const most'],
};
Object.assign(plants,{
 'passage-word-by-word':['v.re?.exact?strips(b):b','b'],
 'passage-any-word':['if(words?.passage)return phrase(words.passage);','if(words?.passage)words=words.passage.split(" ");'],
 'broken-word-joined-with-any-line':['&&!w.apart','','view/kit.js'],
 'broken-scan-word-lost':['apart:!goesOn','apart:true','view/words.js'],
 'joined-letters-unknown':['const all=JOINED[c]||c;','const all=c;'],
 'selection-line-below':['d=dx+dy*3;','d=dx*3+dy*.1;'],
 'selection-whole-words':['if(best.px<(a+b)/2)break;',''],
 'difference-unmarked-on-a-page':['}),...otherwise(n,p));','}),...p.found?.length?[]:otherwise(n,p));'],
 'missing-words-without-a-place':['for(;o<others.length;o++)','for(;false;o++)'],
 'page-that-comes-late-stays-off':['if(v.due?.part===n&&!p.coming){','if(false){'],
 'pages-not-said-beside':['own.pair(on);if(on&&!v.counted&&v.ready)seek()}','own.pair(on);if(on&&!v.linked)seek()}'],
 'part-of-the-pages-as-all':["const cut=!v.all;",'const cut=false;'],
 'text-difference-unmarked':['others:v.others?.get(v.parts.of.get(spans))','others:hits.length?[]:v.others?.get(v.parts.of.get(spans))'],
 'text-difference-out-of-sight':["reach(()=>y(el)-down);\n","\n"],
 'text-not-said-beside':["v.done&&v.landed?{kind:v.kind,parts:parts().list,cut:v.cut}:null)}","null)}"],
 'slow-page-stays-away':["v.again.has(p.page)?{...p,again:true}:p","p"],
 'slow-card-keeps-its-helper':["v.slow++;unlink();","v.slow++;"],
 'card-wider-than-its-page':["photo||v.level==='still'?scroll","photo?scroll"],
 'slow-card-asks-the-same-again':["Math.max(Math.min(w,SMALL),w>>v.slow)","w"],
 'slow-card-smaller-than-it-is':["Math.max(Math.min(w,SMALL),w>>v.slow)","w>>v.slow"],
 'slow-card-for-ever':["&&v.slow<TRIES","&&true"],
 'slow-card-stays-so':["if(p.again){v.pictures.delete(n);dress(n)}",";"],
 'broken-page-asked-again':["const again=p.again&&(","const again=(p.again||p.error.includes('can’t'))&&("],
 'mail-list-shows-another':["aside.now((v.mail?.at||0)-1)","aside.now(0)"],
 'mail-list-with-addresses':["[senderName(m.from),mailDay(m.date)].filter(Boolean).join(', '),tip","[m.from,mailDay(m.date)].filter(Boolean).join(', '),tip"],
 'mail-list-stays-over':["clearTimeout(late);late=0;shut();","clearTimeout(late);late=0;"],
 'list-over-leads-away':["if(!over())late=","late="],
 'archive-counts-what-it-does-not-know':["v.hits.length<MATCHES?v.hits","true?v.hits"],
 'archive-list-stands-still':["if(v.files&&v.landed)turned();",""],
 'picture-under-the-first-of-its-name':["n>1?name+' ('+n+')':name","name"],
 'picture-without-a-name-lost':["  below();near();\n }","  near();\n }"],
 'locked-inside-unsaid':['if(v.locked?.some(p=>p.at===i+1))','if(false)'],
 'attached-opens-the-first':['if(i>=0)from=i+1',''],
 'attached-without-its-mail':[',...file.within',''],
 'attached-keeps-its-helper':['open=null;view.close();','open=null;'],
 'attached-shares-the-keys':["&&!attached.view(),leaf",",leaf"],
 'attached-passage-on-a-page':['{...c,page:null,line:null}','c'],
 'attached-over-a-comparison':['if(on)attached.shut(false);',''],
 'picture-that-never-comes':["if(!data.page){for(const p of v.inside||[])if(!v.photos.has(p.n))picture({page:p.n,image:null});return}","if(!data.page)return;"],
 'locked-without-the-sentence':["told(data.why)||more,first","told(data.why),first"],
 'bar-sign-that-hides-its-key':["Commands.name(id),Commands.tip(id)","Commands.name(id),''"],
 'words-instead-without-the-keys':["if(keys)inner.focus();",""],
 'picture-place-as-it-is':['if(to){const z=clamp(to.zoom*fits(n),LEAST,MOST)','if(false){const z=clamp(to.zoom*fits(n),LEAST,MOST)'],
});
if(process.env.JSR_VIEW_PLANT){
 const [before,after,file]=plants[process.env.JSR_VIEW_PLANT]||[],style=file==='view/view.css',text=style?css:js;
 assert.ok(before&&text.split(before).length===2,'known, unique control mutation');const planted=text.replace(before,()=>after);if(style)css=planted;else js=planted;
}
class Node{
 constructor(name){Object.assign(this,{name,kids:[],attrs:{},handlers:{},dataset:{},hidden:false,className:'',scrollTop:0,scrollLeft:0,clientWidth:832,clientHeight:700});
  this.style={setProperty(){}};const has=()=>new Set(this.className.split(/\s+/).filter(Boolean));
  this.classList={contains:c=>has().has(c),add:c=>this.classList.toggle(c,true),remove:c=>this.classList.toggle(c,false),toggle:(c,on)=>{const s=has();on?s.add(c):s.delete(c);this.className=[...s].join(' ')}}}
 get parentElement(){return this.up||null} get isConnected(){return !!this.up} get offsetHeight(){return parseFloat(this.style.height)||0}
 get textContent(){return this.kids.map(k=>typeof k==='string'?k:k.textContent).join('')} set textContent(v){this.kids=[String(v)]}
 own(k){if(k instanceof Node){k.remove();k.up=this}return k}
 append(...v){for(const k of v)this.kids.push(this.own(k))} replaceChildren(...v){for(const k of this.kids)if(k.up)k.up=null;this.kids=[];this.append(...v)}
 prepend(...v){for(const k of v)k.remove?.();this.kids.unshift(...v.map(k=>this.own(k)))}
 get firstChild(){const k=this.kids[0];return typeof k==='string'?(this.letters??={of:this,length:k.length}):k||null}
 get children(){return this.kids.filter(k=>k instanceof Node)} get tagName(){return this.name.toUpperCase()}
 is(q){return q[0]==='.'?this.classList.contains(q.slice(1)):this.name===q} closest(q){let n=this;while(n&&!n.is(q))n=n.up;return n||null}
 insertBefore(k,at){this.own(k);const i=at?this.kids.indexOf(at):this.kids.length;this.kids.splice(i,0,k)}
 remove(){if(this.up){this.up.kids.splice(this.up.kids.indexOf(this),1);this.up=null}}
 all(){return this.kids.flatMap(k=>k instanceof Node?[k,...k.all()]:[])} find(c){return this.all().filter(n=>n.classList.contains(c))}
 contains(n){return n===this||this.all().includes(n)} setAttribute(k,v){this.attrs[k]=v} removeAttribute(k){delete this.attrs[k]} getBoundingClientRect(){return this.flow?.(this)||{left:0,top:0}} querySelectorAll(q){return this.all().filter(k=>k.is(q))} querySelector(q){const n=/^\[data-differ="(\d+)"\]$/.exec(q)?.[1];return this.all().find(k=>n?k.dataset.differ==n:k.is(q))||null}
 addEventListener(k,f){(this.handlers[k]??=[]).push(f)} fire(k,ev={}){for(const f of this.handlers[k]||[])f({target:this,preventDefault(){},stopPropagation(){},...ev})}
 focus(){Node.front=this} select(){}
}
function scene(){
 const sent=[],later=[],wide=[],typing=[],hands={};let frames=[];Node.front=null;
 const c=vm.createContext({console:{error(e){throw e}},hear(_,f){c.tells=f},list:{little:null},devicePixelRatio:1,
  document:{createElement:n=>new Node(n),createElementNS:(_,n)=>new Node(n),get activeElement(){return Node.front},documentElement:new Node('html'),addEventListener:(k,f)=>{if(k==='input')typing.push(f);(hands[k]??=[]).push(f)},removeEventListener(){}},cancelAnimationFrame(){},Image:class extends Node{constructor(){super('img')}},
  ResizeObserver:class{constructor(f){this.f=f}observe(){wide.push(this.f)}disconnect(){}},requestAnimationFrame:f=>frames.push(f),
  setTimeout:f=>later.push(f),clearTimeout:i=>{if(i)later[i-1]=null},queueMicrotask:f=>f(),getComputedStyle:()=>({position:'absolute'})});
 c.window=c;c.ipc={postMessage:t=>sent.push(JSON.parse(t).ask)};vm.runInContext(js,c);
 const draw=()=>{while(frames.length){const now=frames;frames=[];now.forEach(f=>f())}},rest=()=>{for(let i=0;i<later.length;i++){const f=later[i];later[i]=null;f?.()}draw()};
 // A word stands at the given place, ten pixels to a letter.
 const word=(text,x,y,more={})=>({text,before:' ',rect:[x,y,x+text.length*10,y+12],edges:Array.from({length:text.length+1},(_,i)=>x+i*10),seen:true,...more});
 const tell=(view,op,data)=>{c.tells({view,op,...JSON.parse(JSON.stringify(data))});draw()};
 const tick=()=>{for(let i=0,n=later.length;i<n;i++){const f=later[i];later[i]=null;f?.()}draw()};
 return {c,hands,sent,wide,draw,tick,typed:()=>typing.forEach(f=>f()),rest,word,tell,take:op=>{const got=sent.filter(a=>a.op===op);sent.length=0;return got},
  open(file={},on={},pages=[[600,800]]){
   const host=new Node('div'),v=c.FileView.open(host,{handle:'s:1',name:'a.pdf',kind:'pdf',words:['induktion'],...file},on),id=sent.findLast(a=>a.op==='open')?.view;
   if(id&&pages)tell(id,'opened',{pages:pages.length,sizes:pages});
   return {host,v,id,scroll:host.find('fvScroll')[0],marks:()=>host.find('fvMarks').flatMap(m=>m.kids),
    page:(n,list=[],width=600,height=800)=>tell(id,'page',{page:n,asked:sent.findLast(a=>a.op==='want'&&a.pages.some(p=>p.page===n))?.pages.find(p=>p.page===n).width??width,width,height,png:'AA==',words:list})}},
 };
}
const many=(n,size=[600,800])=>Array.from({length:n},()=>size);

test('of a thousand pages only those in sight and the next two are asked for, the ones in sight first',()=>{
 const s=scene();s.open({at:{page:500}},{},many(1000));
 const [ask]=s.take('want').slice(-1);assert.deepEqual(ask.pages.map(p=>p.page).slice(0,1),[500]);
 assert.ok(ask.pages.length<=5,JSON.stringify(ask.pages));assert.ok(ask.pages.every(p=>Math.abs(p.page-500)<=3));
});
test('a file stands when the page to be read does, not when another one comes first, and that page is asked for first',()=>{
 const s=scene(),said=[],f=s.open({at:{page:2}},{ready:()=>said.push('ready')},null);
 // The browser keeps whole pixels only: the place of a page may be a little less than its beginning.
 let y=0;Object.defineProperty(f.scroll,'scrollTop',{get:()=>y,set:v=>{y=Math.floor(v)}});
 s.tell(f.id,'opened',{pages:9,sizes:many(9,[613,797])});
 assert.equal(s.sent.findLast(a=>a.op==='want').pages[0].page,2);
 f.page(1);assert.deepEqual(said,[],'nothing of it is in sight');
 f.page(2,[s.word('Induktion',50,50)]);assert.deepEqual(said,['ready']);
 // Whoever goes elsewhere before it came waits for what is there.
 const g=s.open({handle:'s:2',at:{page:2}},{ready:()=>said.push('other')},many(9));
 g.page(6);assert.deepEqual(said,['ready']);g.v.go({page:6});s.rest();
 assert.deepEqual(said,['ready','other']);
});
test('every place of a word is marked, also painted in pieces, broken at a line end or inside a longer word, but none that cannot be seen',()=>{
 const s=scene(),f=s.open();
 f.page(1,[s.word('Induktion',50,50),s.word('Selbstinduktion',50,80),s.word('Induk-',50,110),s.word('tion',50,130,{before:'\n'}),s.word('INDUKTION',50,200,{seen:false}),s.word('Leiter',50,230)]);
 const at=f.marks().map(m=>[m.style.left,m.style.width].map(x=>Math.round(parseFloat(x)*6)));
 assert.deepEqual(at,[[50,90],[110,90],[50,50],[50,40]],'whole, inside, and both halves of the broken word');
 assert.equal(f.marks()[0].className,'here');assert.equal(f.v.matches().count,3);
 const c=s.open({words:['fahrverein']}),width=s.sent.findLast(q=>q.op==='want').pages[0].width;
 s.tell(c.id,'page',{page:1,asked:width,width:600,height:800,png:'AA==',words:[],read:[['und Fahrver-',[50,80,250,100]],['ein',[50,110,100,130],true]]});
 assert.equal(c.v.matches().count,1);assert.equal(c.marks().length,2,'both halves in a scan');
});
test('a word of a scan is marked where text recognition read it, and only that word of its line',()=>{
 const s=scene(),a=s.open({words:['rezept']}),want=s.sent.findLast(q=>q.op==='want').pages[0].width;
 s.tell(a.id,'page',{page:1,asked:want,width:600,height:800,png:'AA==',words:[],read:[['Dr. Muster',[100,40,200,60]],['Ein Rezept hier',[100,100,250,120]],['Rezept',[20,300,40,460]]]});
 assert.deepEqual(a.marks().map(m=>[m.style.left,m.style.top,m.style.width].map(parseFloat).map(Math.round)),[[23,13,10],[3,38,3]]);
});
test('a line of a scan that ends in a hyphen is not joined with one that does not go on with it',()=>{
 const s=scene(),a=s.open({words:['und']}),width=s.sent.findLast(q=>q.op==='want').pages[0].width;
 s.tell(a.id,'page',{page:1,asked:width,width:600,height:800,png:'AA==',words:[],read:[['Reit-',[50,50,150,70]],['und Fahrverein',[50,80,250,100]]]});
 assert.equal(a.v.matches().count,1,'a word of its own, not Reitund');
});
test('of a kept passage exactly its words are marked, one strip for each line, whatever breaks them',()=>{
 const s=scene(),f=s.open({words:Object.assign([],{passage:'natural language classification'})});
 f.page(1,[s.word('natural',50,20),s.word('We',50,50),s.word('natural',80,50),s.word('language',100,70,{before:'\n'}),s.word('classiﬁcation.',190,70)]);
 assert.deepEqual(f.marks().map(m=>[m.style.left,m.style.top,m.style.width].map((x,i)=>Math.round(parseFloat(x)*[6,8,6][i]))),[[80,50,70],[100,70,220]]);
 assert.ok(f.host.find('fvMarks')[0].classList.contains('quoted'));
});
test('of words typed into the bar the one the reader stands at keeps its frame, as with one word',()=>{
 const s=scene(),f=s.open({words:[]}),field=f.host.all().find(n=>n.name==='input');f.page(1,[s.word('see',50,20),s.word('the',90,20),s.word('sea',130,20),s.word('the',50,50),s.word('sea',90,50)]);
 f.v.find();field.value='the sea';field.oninput();s.typed();s.rest();
 assert.equal(f.host.find('fvMarks')[0].classList.contains('quoted'),false);assert.ok(f.marks().some(m=>m.className==='here'));
});
test('between the words the selection holds on to the nearest letter, also beyond the end of a line',()=>{
 const s=scene(),f=s.open(),picks=[];
 s.c.getSelection=()=>({anchorNode:null,removeAllRanges(){},setBaseAndExtent:(a,i,b,j)=>picks.push([a.of.textContent,i,b.of.textContent,j])});
 f.page(1,[s.word('Lost',50,50),s.word('card',110,50),s.word('today',50,80,{before:'\n'}),s.word('Beside',400,50)]);
 const box=f.host.find('fvPage')[0];f.scroll.fire('pointerdown',{target:box});const layer=f.host.find('fvWords')[0];
 layer.flow=()=>({left:0,top:0,right:600,bottom:800,width:600,height:800});f.scroll.flow=layer.flow;
 const hand=(x,y)=>{for(const g of s.hands.mousemove)g({buttons:1,clientX:x,clientY:y})};
 f.scroll.fire('mousedown',{button:0,detail:1,target:layer,clientX:72,clientY:56});
 hand(99,56);hand(155,70);hand(200,200);hand(20,56);for(const g of s.hands.mouseup)g({});hand(130,56);
 assert.deepEqual(picks,[['Lost',2,'Lost',4],['Lost',2,'card',4],['Lost',2,'today',5],['Lost',2,'Lost',0]]);
});
test('one wide page does not make the others small',()=>{
 const s=scene(),f=s.open({},{},[[600,800],[2400,800],[600,800]]);
 const width=n=>parseFloat(f.host.find('fvPage')[n].style.width);
 assert.equal(width(0),800);assert.equal(width(1),800);
});
test('zooming keeps the point under the pointer where it is',()=>{
 const s=scene(),f=s.open({words:[]},{},many(9));f.scroll.scrollTop=2300;s.draw();
 const under=()=>{const all=f.host.find('fvPage').map(b=>[parseFloat(b.style.top),parseFloat(b.style.height)]),y=f.scroll.scrollTop+350,p=all.find(([t,h])=>y>=t&&y<=t+h);return (y-p[0])/p[1]};
 const before=under();f.host.find('fileView')[0].fire('wheel',{ctrlKey:true,deltaY:-120,deltaMode:0,clientX:400,clientY:350});
 assert.ok(f.v.state().zoom>1.5);assert.ok(Math.abs(under()-before)<.002,before+' '+under());
});
test('a place kept comes back as it was; one that is damaged counts as none',()=>{
 const s=scene(),first=s.open({words:[]},{},many(20));first.scroll.scrollTop=5000;const kept=first.v.state();
 assert.deepEqual(Object.keys(kept).sort(),['form','page','top','v','zoom']);assert.ok(kept.top>=0&&kept.top<=1);
 assert.ok(Math.abs(s.open({words:[],state:{...kept}},{},many(20)).scroll.scrollTop-5000)<2);
 for(const bad of [{...kept,top:7},{...kept,page:1.5},{...kept,v:9},{...kept,zoom:1e9},'x',{}])
  assert.equal(s.open({words:[],state:bad},{},many(20)).scroll.scrollTop,0,JSON.stringify(bad));
});
test('a file standing still gives its helper back, keeps its pages, and gets one again when it is live',()=>{
 const s=scene(),f=s.open();f.page(1,[s.word('Induktion',50,50)]);s.take('');
 f.v.level('still');assert.deepEqual(s.take('close'),[{op:'close',view:f.id}]);
 assert.equal(f.host.find('fvPage')[0].kids[0].name,'img');
 f.v.level('live');assert.equal(s.take('open').length,1);
});
test('a third file takes the helper of the one used longest ago, which keeps its pages and wakes when it is used',()=>{
 const s=scene(),open=n=>{const f=s.open({handle:'s:'+n});f.page(1);return f};
 const [one,two]=[open(1),open(2)];one.host.find('fileView')[0].fire('pointerdown');s.take('');
 const three=open(3);assert.deepEqual(s.take('close').map(a=>a.view),[two.id],'the first was used after the second');
 assert.equal(two.host.find('fvPage')[0].kids[0].name,'img');
 two.host.find('fileView')[0].fire('pointerdown');
 const said=[...s.sent];assert.deepEqual(said.filter(a=>a.op==='open').map(a=>a.handle),['s:2']);assert.deepEqual(said.filter(a=>a.op==='close').map(a=>a.view),[one.id]);
 assert.ok(three.v);
 // Of two that are compared each keeps its helper until all its words are there, and gets one for them,
 const t=scene(),file=(n,pages)=>{const f=t.open({handle:'s:'+n,words:[]},{},pages);f.page(1);return f},all=f=>t.tell(f.id,'texts',{texts:[[1,'Words.']],done:true,all:true}),on={said(){},stood(){},moved(){}};
 const [a,b]=[file(1,many(40)),file(2)];a.v.pair(on);t.take('');file(3);file(4);assert.deepEqual(t.take('close').map(x=>x.view),[b.id]);all(a);assert.deepEqual(t.take('close').map(x=>x.view),[a.id]);
 b.v.pair(on);assert.deepEqual(t.take('open').map(x=>x.handle),['s:2']);t.tell(b.id,'opened',{pages:1,sizes:[[600,800]]});assert.equal(t.take('seek').length,1);
 // and for a page that a step brings into sight, though the keyboard is elsewhere.
 a.scroll.scrollTop=9000;a.scroll.fire('scroll');t.draw();assert.deepEqual(t.take('open').map(x=>x.handle),['s:1']);
});
const shows=f=>f.host.find('fvPage').filter(b=>b.find('fvMarks').length).map(b=>+b.attrs['aria-label'].slice(5));
const answer=(s,f)=>{for(let i=0;i<9;i++){const ask=s.take('want').at(-1);if(!ask?.pages.length)return;for(const p of ask.pages)s.tell(f.id,'page',{page:p.page,asked:p.width,width:600,height:800,png:'AA==',words:[]});s.tick()}};
test('a page out of sight for a while stands there again, whether the window was made narrow or another file was in front',()=>{
 for(const level of ['still','live'])for(const width of [280,320]){
  const s=scene(),f=s.open({words:[],level,state:{v:1,form:'pages',page:23,top:.1,zoom:0}},{},many(40));answer(s,f);
  assert.ok(shows(f).includes(23),level);
  Object.assign(f.scroll,{clientWidth:0,clientHeight:0,scrollTop:0});s.wide.forEach(w=>w());f.scroll.fire('scroll');s.rest();
  assert.equal(f.v.state().page,23,'also while it is hidden');
  Object.assign(f.scroll,{clientWidth:width,clientHeight:300});f.scroll.fire('scroll');s.wide.forEach(w=>w());s.draw();answer(s,f);
  assert.deepEqual([f.v.state().page,f.v.state().top,shows(f).includes(23)],[23,.1,true],level+' '+width);
 }
});
test('at rest, a page that comes into sight empty is asked for',()=>{
 const s=scene(),f=s.open({words:[],level:'still'},{},many(40));answer(s,f);s.take('');
 f.scroll.scrollTop=9000;f.scroll.fire('scroll');s.draw();assert.equal(s.take('open').length,1);
});
test('a file that is closed gives its helper back',()=>{
 const s=scene(),f=s.open();s.take('');f.v.close();assert.deepEqual(s.take('close'),[{op:'close',view:f.id,gone:true}]);assert.equal(f.host.kids.length,0);
 // A text gave it back when all of it had come; what stood of it goes only now.
 const d=paper({},{},[lines(100)]).all();assert.deepEqual(d.s.take('close'),[{op:'close',view:d.id}]);d.v.close();assert.deepEqual(d.s.take('close'),[{op:'close',view:d.id,gone:true}]);
});
test('what is only put away is not called gone',()=>{
 const d=paper({},{},[lines(100),lines(100)]);d.give(0);d.s.take('');d.v.level('off');assert.deepEqual(d.s.take('close'),[{op:'close',view:d.id}]);
 const s=scene(),f=s.open();s.take('');f.v.level('off');assert.deepEqual(s.take('close'),[{op:'close',view:f.id}]);
});
test('next goes from match to match over the pages and round to the first, and says where it came from',()=>{
 const s=scene(),jumps=[],f=s.open({},{jumped:(a,b)=>jumps.push([a.page,b.page])},many(9));
 f.page(1,[s.word('Induktion',50,50)]);s.tell(f.id,'texts',{texts:[[1,'Induktion'],[7,'Die Induktion']],done:true,all:true});
 assert.deepEqual({...f.v.matches()},{at:1,count:2,all:true});
 f.v.next();f.page(7,[s.word('Induktion',50,50)]);assert.equal(f.v.matches().at,2);assert.equal(jumps[0][0],1);assert.ok(jumps[0][1]>=6);
 f.v.next();assert.equal(f.v.matches().at,1);
 const seen=[],g=s.open({handle:'s:9'},{jumped:()=>seen.push(1)},many(1));
 g.page(1,[s.word('Induktion',50,300),s.word('Induktion',50,330)]);s.tell(g.id,'texts',{texts:[[1,'Induktion Induktion']],done:true,all:true});
 g.v.next();g.v.next();assert.equal(g.v.matches().at,1);assert.equal(seen.length,0,'on one screen nothing moves, so there is nothing to go back to');
 // So with a file in an archive of which everything is in sight, but not with one further on.
 const a=archive([0,0],100,{},{jumped:(x,y)=>seen.push([x.line,y.line])});let y=0;const top=max=>Object.defineProperty(a.scroll,'scrollTop',{configurable:true,get:()=>y,set:v=>{y=Math.max(0,Math.min(v,max))}});
 top(0);a.buttons()[1].onclick();assert.equal(seen.length,0);top(1e6);a.buttons()[1].onclick();assert.equal(seen.length,1);assert.ok(seen[0][1]>seen[0][0]);
});
test('the opened row shows its match in its own column and never takes the helper of an open file',()=>{
 const s=scene();s.open({handle:'s:1'});s.open({handle:'s:2'});s.take('');
 const host=new Node('div'),ready=[];host.clientWidth=460;
 const part=s.c.FileView.part(host,{handle:'7:0:0',kind:'pdf',words:['induktion'],at:{page:3},lines:['Die Induktion']},{ready:r=>ready.push(r)});
 const [ask]=s.sent.filter(a=>a.op==='open');assert.equal(ask.part,true);assert.deepEqual(s.take('close'),[],'both files keep theirs');
 s.tell(ask.view,'opened',{pages:9,sizes:many(9)});assert.deepEqual(s.take('want')[0].pages.map(p=>p.page),[3]);
 s.tell(ask.view,'page',{page:3,asked:1000,width:600,height:800,png:'AA==',words:[s.word('Nachbarspalte',20,300),s.word('Induktion',320,300),s.word('Leiter',420,300)]});
 const box=host.find('fvPart')[0],sheet=host.find('fvPage')[0],scale=parseFloat(sheet.style.width)/600;
 assert.ok(-parseFloat(sheet.style.left)/scale>160,'the other column is outside the cut');assert.ok(parseFloat(box.style.height)<=340);
 assert.equal(host.find('here').length,1);assert.equal(ready[0].page,3);
 const whole=part.place();assert.deepEqual([whole.page,whole.left,whole.top],[3,parseFloat(sheet.style.left),parseFloat(sheet.style.top)],'the whole page, with what the cut leaves out');
 assert.ok(Math.abs(whole.width-600*scale)<1e-6);assert.equal(s.take('close').length,1,'its helper goes back at once');
});
test('an opened row fills its width: with the columns beside where they can be read, else with the empty page around',()=>{
 const cut=(wide,words)=>{const s=scene(),host=new Node('div');host.clientWidth=wide;s.c.FileView.part(host,{handle:'7:0:0',kind:'pdf',words:['induktion'],at:{page:1}},{});
  const ask=s.sent.findLast(a=>a.op==='open');s.tell(ask.view,'opened',{pages:1,sizes:[[600,800]]});s.tell(ask.view,'page',{page:1,asked:1000,width:600,height:800,png:'AA==',words:words(s)});
  const sheet=host.find('fvPage')[0].style,box=host.find('fvPart')[0].style,scale=parseFloat(sheet.width)/600,left=-parseFloat(sheet.left)/scale;return [Math.round(parseFloat(box.width)),left,left+parseFloat(box.width)/scale,scale]};
 const three=s=>[s.word('Links',30,300),s.word('Induktion',220,300),s.word('Rechts',500,300)];
 const [w,l,r,scale]=cut(828,three);assert.equal(w,828);assert.ok(l<=30&&r>=550,'all three columns');assert.ok(scale>=1.15,'large enough to read');
 const one=cut(700,s=>[s.word('Induktion',220,300)]);assert.equal(one[0],700);assert.equal(one[3],2);
});
test('an opened row too narrow for all columns of its page shows as many whole ones as can be read',()=>{
 // The picture is drawn finer than the page is large.
 const cut=(wide,at,fine)=>{const s=scene(),host=new Node('div');host.clientWidth=wide;s.c.FileView.part(host,{handle:'7:0:0',kind:'pdf',words:['induktion'],at:{page:1}},{});
  const ask=s.sent.findLast(a=>a.op==='open');s.tell(ask.view,'opened',{pages:1,sizes:[[600,800]]});
  s.tell(ask.view,'page',{page:1,asked:1000,width:600*fine,height:800*fine,png:'AA==',words:[20,215,410].flatMap((x,i)=>[s.word(i===at?'Induktion':'Nachbar',x,300),s.word('Zeile bis zum Rand',x,330)]).map(w=>({...w,rect:w.rect.map(v=>v*fine),edges:w.edges.map(v=>v*fine)}))});
  const sheet=host.find('fvPage')[0].style,box=host.find('fvPart')[0].style,scale=parseFloat(sheet.width)/600,left=-parseFloat(sheet.left)/scale;return [Math.round(parseFloat(box.width)),left,left+parseFloat(box.width)/scale,scale]};
 const ends=[20,215,410].map(x=>x+scene().word('Zeile bis zum Rand',x,330).rect[2]-x);
 for(const at of [0,1,2])for(const fine of [1,2]){
  const [w,l,r,scale]=cut(560,at,fine);assert.equal(w,560,'the whole width');assert.ok(scale>=1.15,'large enough to read');
  const seen=[20,215,410].map((x,i)=>l<=x&&r>=ends[i]);assert.ok(seen[at]);assert.equal(seen.filter(Boolean).length,2,'two whole columns');
  [20,215,410].forEach((x,i)=>assert.ok(seen[i]||r<=x+1||l>=ends[i]-1,'none cut'));
 }
});
test('no line of an opened row ends in the middle because the match stands in a shorter one',()=>{
 const s=scene(),host=new Node('div');host.clientWidth=560;
 s.c.FileView.part(host,{handle:'7:0:0',kind:'pdf',words:['induktion'],at:{page:1}},{});
 const ask=s.sent.findLast(a=>a.op==='open');s.tell(ask.view,'opened',{pages:1,sizes:[[600,800]]});
 s.tell(ask.view,'page',{page:1,asked:1000,width:600,height:800,png:'AA==',words:[s.word('Die',40,300),s.word('Induktion in diesem Satz',75,300),s.word('Die letzte Zeile reicht weit hinaus',40,440)]});
 const sheet=host.find('fvPage')[0],scale=parseFloat(sheet.style.width)/600,box=host.find('fvPart')[0];
 assert.ok((parseFloat(box.style.width)-parseFloat(sheet.style.left))/scale>=390,'as far as the long line');
});
test('an opened row whose words cannot be placed on the page gives its lines instead',()=>{
 const s=scene(),host=new Node('div'),ready=[];
 s.c.FileView.part(host,{handle:'7:0:0',kind:'pdf',words:['induktion'],at:{page:1},lines:['Die Induktion','im Leiter']},{ready:r=>ready.push(r)});
 const id=s.sent.at(-1).view;s.tell(id,'opened',{pages:1,sizes:[[600,800]]});s.tell(id,'page',{page:1,asked:9,width:600,height:800,png:'AA==',words:[]});
 assert.deepEqual(ready.map(r=>r.text),['Die Induktion\nim Leiter']);assert.equal(host.kids.length,0);
});

test('where a whole page stands in the window is known once its picture is there',()=>{
 const s=scene(),a=s.open({words:[]},{},[[600,800],[600,800]]);
 assert.equal(a.v.place(1),null);
 a.page(1);a.page(2);a.scroll.scrollTop=500;
 const p=a.v.place(2),q=a.v.place(1);
 assert.equal(p.page,2);assert.ok(Math.abs(p.width/p.height-.75)<1e-9&&Math.abs(p.scale*600-p.width)<1e-9);
 assert.equal(p.top-q.top,q.height+14);assert.equal(q.top,14-500);
});

// ---- files without pages. Lines are 20 high; blocks stand below each other, as in a browser.
const blocks={line:text=>['plain',null,0,0,[[text,0]]]};
function flow(scroll){
 const zoom=()=>parseFloat(scroll.kids[0].style.fontSize||'100')/100,leaf=n=>['pre','p','h1','h2','h3','h4','h5','h6','td','th','summary'].includes(n.name)||n.classList.contains('fvItem');
 const high=n=>{
  if(!(n instanceof Node)||n.hidden)return 0;
  if(n.name==='mark')return 20*zoom();
  if(n.name==='img')return n.height||0;
  if(n.style.height)return parseFloat(n.style.height)*14*zoom();
  if(leaf(n))return n.textContent.split('\n').length*20*zoom()*(scroll.wraps||1);
  if(n.name==='details'&&!n.open)return 20*zoom();
  return n.name==='tr'?Math.max(...n.kids.map(high)):n.kids.reduce((s,k)=>s+high(k),0);
 };
 const top=n=>{
  if(n===scroll)return 0;const up=n.up;if(!up)return 0;
  if(n.name==='mark'){let b=n.up;while(b&&!leaf(b))b=b.up;const text=[];const walk=k=>{if(k===n)return true;if(typeof k==='string'){text.push(k);return false}return k.kids.some(walk)};walk(b);return top(b)+(text.join('').split('\n').length-1)*20*zoom()*(scroll.wraps||1)}
  let y=up===scroll?-scroll.scrollTop:top(up);for(const k of up.kids){if(k===n)break;if(up.name!=='tr')y+=high(k)}return y;
 };
 Node.prototype.flow=function(n){
  let root=n;while(root.up&&root!==scroll)root=root.up;if(root!==scroll)return null;
  if(n===scroll)return {left:0,top:0,bottom:scroll.clientHeight,width:832,height:scroll.clientHeight};
  const t=top(n),h=high(n);return {left:0,top:t,bottom:t+h,width:832,height:h};
 };
 let y=0;Object.defineProperty(scroll,'scrollHeight',{get:()=>high(scroll.kids[0])});
 Object.defineProperty(scroll,'scrollTop',{get:()=>y,set:to=>{y=Math.max(0,Math.min(to,Math.max(0,high(scroll.kids[0])-scroll.clientHeight)))}});
}
function paper(file={},on={},parts=[],cut=false,kind='text'){
 const s=scene(),host=new Node('div'),v=s.c.FileView.open(host,{handle:'s:1',name:'a.log',kind,words:['induktion'],...file},on),id=s.sent.findLast(a=>a.op==='open').view,scroll=host.find('fvScroll')[0];
 flow(scroll);s.tell(id,'opened',{text:kind,pieces:parts.length,cut});
 const give=n=>s.tell(id,'form',{piece:n+1,blocks:parts[n]});
 return {s,v,id,host,scroll,give,all(){parts.forEach((_,n)=>give(n));return this},marks:()=>host.all().filter(n=>n.name==='mark'),
  chosen:()=>host.find('here')[0],y:n=>n.getBoundingClientRect().top};
}
const lines=(n,text=i=>'Zeile '+i,size=100)=>Array.from({length:n/size},(_,b)=>['plain',null,0,0,[[Array.from({length:size},(_,i)=>text(b*size+i)).join('\n'),0]]]);

test('a document is built from its words alone: nothing in it becomes an element, an attribute or an address',()=>{
 const text='<img src=x onerror=steal()>';
 const d=paper({kind:'html'},{},[[['p',null,0,0,[[text,8]]],['script',{src:'//x.test'},0,0,[[text,255]]],['h',99,0,0,[['Titel',0]]],['table',{head:true,rows:[[[[text,0]],[['b',1]]]]},0,0,[]],['li',3,9,1,[['c',0]]]]],false,'html').all();
 const names=new Set(d.host.find('fvDoc')[0].all().map(n=>n.name));
 for(const n of names)assert.ok(['section','p','h6','div','table','tr','th','td','blockquote','strong','em','code','span','s'].includes(n),n);
 assert.equal(d.host.find('fvDoc')[0].textContent.split(text).length,4);
 for(const n of d.host.find('fvDoc')[0].all())assert.deepEqual(Object.keys(n.attrs).filter(k=>k!=='role'),[]);
});
test('a mail names its sender and day as people write them, and still opens at that line',()=>{
 const from='From: Ida <ida@x.example> \u00b7 2025-08-03',parts=[[['h',2,0,0,[['Grüße von Ida',0]]],['p',null,0,0,[[from,0]]]]];
 const d=paper({kind:'mail',at:{lines:[from]},words:['ida']},{},parts,false,'mail'),said=()=>d.host.find('fvDoc')[0].textContent;
 d.s.c.dateLabel=()=>'3 August 2025';d.all();
 assert.match(said(),/From: Ida <ida@x\.example>, 3 August 2025$/);assert.equal(d.chosen()?.textContent,'Ida');assert.equal(d.v.matches().at,2,'the line found, not the first that names her');
 const s=scene(),host=new Node('div');s.c.dateLabel=()=>'3 August 2025';s.c.FileView.part(host,{handle:'t',kind:'mail',words:['ida'],lines:[from]},{});
 const id=s.sent.at(-1).view;s.tell(id,'opened',{text:'mail',pieces:1});s.tell(id,'form',{piece:1,blocks:parts[0]});
 assert.match(host.textContent,/, 3 August 2025$/,'and so does the opened row');
 const note=paper({},{},parts).all();assert.ok(note.host.find('fvDoc')[0].textContent.endsWith(from),'only in a mail');
});
test('a word that changes to bold in its middle is one match',()=>{
 const d=paper({},{},[[['p',null,0,0,[['Die In',0],['duk',1],['tion und ',0],['Induktion',8]]]]]).all();
 assert.deepEqual({...d.v.matches()},{at:1,count:2,all:true});
 assert.deepEqual(d.marks().map(m=>m.textContent),['In','duk','tion','Induktion']);
 assert.deepEqual(d.host.find('here').map(m=>m.textContent),['In','duk','tion']);
});
test('words a page hides are shown as hidden, and only when they matter',()=>{
 const d=paper({kind:'html'},{},[[['hidden',null,0,0,[['Werbung',0]]],['hidden',null,0,0,[['Induktion',0]]]]],false,'html').all();
 assert.deepEqual(d.host.find('fvHidden').map(n=>!!n.hidden),[true,false]);assert.equal(d.host.find('fvHidden')[1].open,true);
});
test('a file opens at the line the search found, not at the first match or at a line beside it',()=>{
 const said=['Zeile daneben eins','Die Induktion hängt an der Spule'];
 const d=paper({words:['induktion','spule'],lines:said},{},[[...lines(300),blocks.line('Induktion'),blocks.line(said[0])],[...lines(300),blocks.line(said[1]),...lines(300)]]);
 d.give(0);assert.equal(d.host.find('here').length,0);d.give(1);
 assert.equal(d.chosen().up.textContent,said[1]);assert.ok(Math.abs(d.y(d.chosen())-210)<2);
});
test('a found line that reaches over a heading and its paragraph leads to the part with most of its words',()=>{
 const d=paper({words:['bestellung','lieferung'],lines:['Vielen Dank für Ihre Bestellung Guten Tag, die Bestellung ist da und die Lieferung folgt']},{},[[['title',null,0,0,[['Titel Bestellung',0]]],['h',1,0,0,[['Vielen Dank für Ihre Bestellung',0]]],['p',null,0,0,[['Guten Tag, die Bestellung ist da und die Lieferung folgt',0]]]]]).all();
 assert.match(d.chosen().up.textContent,/^Guten Tag/);
});
test('in a log the match on the found line is chosen, not the first one near it',()=>{
 const d=paper({at:{lines:['Zeile 40 Induktion aus']}},{},[lines(300,i=>i%20===0?'Zeile '+i+(i===40?' Induktion aus':' Induktion an'):'Zeile '+i)]).all();
 assert.equal(d.v.matches().at,3);
});
test('of a long text only what is near is built',()=>{
 const d=paper({words:[]},{},[lines(20000)]).all(),built=()=>d.host.all().filter(n=>n.name==='pre').length;
 assert.ok(built()>0&&built()<6,String(built()));
 d.scroll.scrollTop=200000;d.scroll.fire('scroll');assert.ok(built()<12);
 assert.ok(d.host.all().some(n=>n.name==='pre'&&d.y(n)<=0&&d.y(n)+2000>=700));
});
test('a height guessed wrong does not move what is being read',()=>{
 const d=paper({words:[]},{},[lines(20000)]).all();
 d.v.go({v:1,form:'text',line:120,top:.5,zoom:0});
 const held=d.host.all().filter(n=>n.name==='pre').find(n=>d.y(n)<=0&&d.y(n)+2000>0),line=()=>{const pre=held;return pre.up?d.y(pre):null};
 let y=line();
 for(let i=0;i<8;i++){d.scroll.scrollTop-=200;d.scroll.fire('scroll');assert.ok(Math.abs(line()-(y+200))<=1,line()+' after '+y);y=line()}
});
test('a place in a text comes back as it was; one that is damaged counts as none',()=>{
 const d=paper({words:[]},{},[lines(3000)]).all();d.scroll.scrollTop=20730;d.scroll.fire('scroll');
 const kept=d.v.state();assert.deepEqual(Object.keys(kept).sort(),['form','line','top','v','zoom']);
 let landed;const e=paper({words:[],state:kept},{ready:x=>landed=x.landed},[lines(3000)]).all();
 assert.equal(landed,'exact');assert.deepEqual([e.v.state().line,Math.round(e.v.state().top*100)],[kept.line,Math.round(kept.top*100)]);
 const f=paper({words:[],state:{...kept,top:7}},{},[lines(3000)]).all();assert.equal(f.scroll.scrollTop,0);
});
test('next reaches a match far away in a text, goes round, and says where it came from',()=>{
 const steps=[],d=paper({},{jumped:(a,b)=>steps.push([a.line,b.line])},[lines(9000,i=>i===10||i===8000?'Induktion':'Zeile '+i)]).all();
 d.v.next();assert.equal(d.chosen()?.textContent,'Induktion');assert.ok(d.y(d.chosen())>0&&d.y(d.chosen())<700);assert.equal(steps[0][1],80);
 d.v.next();assert.equal(d.v.matches().at,1);assert.equal(steps[1][1],1);
});
test('a file too long to be shown whole says so where the search found something further on',()=>{
 const d=paper({lines:['ERROR Induktion verloren']},{},[lines(300)],true).all();
 assert.match(d.host.find('fvCut')[0].textContent,/further on/);assert.match(d.host.find('fvCut').at(-1).textContent,/Only the beginning/);assert.equal(d.v.matches().all,false);
});
test('a file too long to be shown whole is opened around the place that was found, and again around another',()=>{
 const gap=['gap',null,0,0,[['Rows 301 to 7000 are not shown.',0]]],at=(line,text)=>({page:null,line,lines:[text]});
 const s=scene(),host=new Node('div'),v=s.c.FileView.open(host,{handle:'s:1',name:'a.csv',kind:'csv',words:['spule'],at:at(7100,'Die lange Spule 7100')},{});flow(host.find('fvScroll')[0]);
 const show=(from)=>{const ask=s.sent.findLast(a=>a.op==='open');s.tell(ask.view,'opened',{text:'table',pieces:1,cut:true});s.tell(ask.view,'form',{piece:1,blocks:[...lines(300),gap,...lines(300,i=>'Die lange Spule '+(from+i))]});return ask};
 const first=show(7001);assert.equal(first.line,7100);
 assert.ok(host.find('fvCut').some(n=>/301 to 7000/.test(n.textContent)));assert.match(host.find('fvCut').at(-1).textContent,/Only parts/);
 v.go(at(7050,'Die lange Spule 7050'));assert.equal(s.sent.findLast(a=>a.op==='open'),first,'it stands there already');
 v.go(at(90010,'Die lange Spule 90010'));const second=show(90001);assert.notEqual(second,first);assert.equal(second.line,90010);
 assert.ok(!host.find('fvCut').some(n=>/further on/.test(n.textContent)));
 s.c.FileView.part(new Node('div'),{handle:'s:1',name:'a.csv',kind:'csv',words:['spule'],at:at(7100,'x'),lines:['Die lange Spule 7100']},{});
 const part=s.sent.findLast(a=>a.op==='open');assert.ok(part.part&&part.line===7100,'the row as well');
});
test('copying a selection takes the words that were not built yet as well',()=>{
 const d=paper({words:[]},{},[lines(20000)]).all(),sheet=d.host.find('fvDoc')[0];let got='';
 d.s.c.getSelection=()=>({rangeCount:1,getRangeAt:()=>({intersectsNode:()=>true}),toString:()=>sheet.textContent});
 d.host.kids[0].fire('copy',{target:sheet,clipboardData:{setData:(_,t)=>got=t}});
 assert.ok(got.includes('Zeile 0')&&got.includes('Zeile 19999'));
});
test('of many lines that begin alike the file opens at the one that was found',()=>{
 const same='2026-12-23 12:00:01 INFO shop.orders.worker Request handled for the customer number and the basket ',line=i=>same+(i===10?'Induktion 7':i===2500?'Induktion 9 Spule':i);
 const d=paper({lines:[line(2500)]},{},[lines(3000,line)]).all();
 assert.deepEqual([d.v.matches().at,d.v.matches().count],[2,2]);
});
test('a frame made narrower keeps the line at its top',()=>{
 const d=paper({words:[]},{},[lines(3000)]).all();d.scroll.scrollTop=2000;d.scroll.fire('scroll');d.s.rest();d.s.wide.forEach(f=>f());
 const kept=d.v.state();d.scroll.clientWidth=400;d.scroll.wraps=2;d.s.wide.forEach(f=>f());
 assert.equal(d.v.state().line,kept.line);assert.ok(Math.abs(d.v.state().top-kept.top)<.01);
});
test('zooming a text keeps the chosen match where it is',()=>{
 const d=paper({},{},[lines(3000,i=>i===1500?'Induktion':'Zeile '+i)]).all(),y=d.y(d.chosen());
 d.v.zoom('in');d.v.zoom('in');assert.ok(Math.abs(d.y(d.chosen())-y)<2);assert.ok(d.v.state().zoom>1.2);
});
test('the opened row of a text shows its passage and gives its helper back',()=>{
 const s=scene(),host=new Node('div');let ready;
 s.c.FileView.part(host,{handle:'t',kind:'text',words:['induktion'],lines:['Die Induktion der Spule']},{ready:x=>ready=x});
 const ask=s.sent.findLast(a=>a.op==='open');assert.equal(ask.part,true);
 s.tell(ask.view,'opened',{text:'text',pieces:1,cut:false});
 s.tell(ask.view,'form',{piece:1,blocks:[blocks.line('Induktion zuerst'),...lines(500),blocks.line('Die Induktion der Spule'),blocks.line('danach')]});
 assert.equal(ready?.page,null);assert.match(host.textContent,/der Spule/);assert.doesNotMatch(host.textContent,/zuerst/);
 assert.ok(s.sent.some(a=>a.op==='close'&&a.view===ask.view));
});
test('the opened row of a wide table shows the column with the match',()=>{
 const before=Node.prototype.flow;Node.prototype.flow=n=>n.name==='mark'?{left:1500,right:1580,top:20,bottom:40,width:80,height:20}:{left:0,right:900,top:0,bottom:0,width:900,height:0};
 try{for(const wide of [undefined,[4,40]]){
  const s=scene(),host=new Node('div'),table=text=>['table',{head:false,rows:[[[['a',0]],[[text,0]]]],...wide&&{wide}},0,0,[]];s.c.FileView.part(host,{handle:'t',kind:'xlsx',words:['induktion'],lines:['a Induktion']},{});
  const {view}=s.sent.findLast(a=>a.op==='open');s.tell(view,'opened',{text:'xlsx',pieces:1,cut:false});s.tell(view,'form',{piece:1,blocks:[table('Induktion'),table('danach')]});
  if(wide){const moved=host.find('fvLong').map(t=>t.style.marginLeft);assert.ok(moved.length>1&&moved.every(m=>m==='-1185px'),String(moved))}else assert.equal(host.find('fvTable')[0].scrollLeft,1185);
 }}finally{Node.prototype.flow=before}
});
test('what a page calls itself is shown only when the match stands nowhere else, and is never counted',()=>{
 const title=['title',null,0,0,[['Alles zur Induktion',0]]],named=d=>d.host.find('fvTitle').length;
 const d=paper({kind:'html'},{},[[title,['p',null,0,0,[['Die Induktion',0]]]]],false,'html').all();
 assert.equal(named(d),0);assert.equal(d.v.matches().count,1);
 const e=paper({kind:'html'},{},[[title,['p',null,0,0,[['Die Spule',0]]]]],false,'html').all();
 assert.equal(named(e),1);assert.equal(e.marks().length,1);assert.equal(e.v.matches().count,0);
});
test('standing still in a small place a text is a small picture of its sheet, and live it is not',()=>{
 const d=paper({level:'still'},{},[lines(300)]).all(),size=()=>parseFloat(d.host.find('fvDoc')[0].style.fontSize);
 d.scroll.clientWidth=280;d.s.wide.forEach(f=>f());assert.equal(size(),40);
 d.v.level('live');assert.equal(size(),100);
});
test('the parts of a long table share the widths of their columns',()=>{
 const row=[[['a',0]],[['b',0]]],part=['table',{head:false,rows:[row],wide:[4,40]},0,0,[]];
 const d=paper({kind:'xlsx'},{},[[part,part]],false,'xlsx').all(),wide=d.host.all().filter(n=>n.name==='colgroup').map(g=>g.kids.map(c=>c.style.width));
 assert.equal(wide.length,2);assert.equal(wide[0].length,2);assert.deepEqual(wide[0],wide[1]);
});
test('a page opens at the match on the line that was found, not at its first one',()=>{
 const s=scene(),f=s.open({at:{page:1,lines:['Die Induktion der Spule']}});
 f.page(1,[s.word('Induktion',50,50),s.word('Die',50,300),s.word('Induktion',90,300),s.word('der',190,300),s.word('Spule',230,300)]);
 assert.equal(f.v.matches().at,2);
 const line='Ganz am Anfang dieser sehr langen Zeile steht noch lange nichts von dem was man sucht und dann kommt die Induktion der Spule';
 const far=s.open({at:{page:1,lines:[line]}});
 far.page(1,[s.word('Induktion',50,50),...line.split(' ').map((w,i)=>s.word(w,50+i%8*60,300+(i>>3)*30))]);
 assert.equal(far.v.matches().at,2,'the match stands far in its line');
});
test('a photo is seen whole, a scan with the found words at the width of the place, and one page has no number',()=>{
 const s=scene(),wide=f=>Math.round(parseFloat(f.host.find('fvPage')[0].style.width));
 const photo=s.open({kind:'picture',at:null},{},[[2400,1800]]);assert.equal(wide(photo),800);
 photo.v.find(); // nothing is typed yet, so nothing is answered
 photo.page(1,[],2400,1800);s.tell(photo.id,'texts',{texts:[[1,'']],done:true,all:true});
 assert.doesNotMatch(photo.host.find('fvBar')[0].children.filter(n=>!n.hidden).map(n=>n.textContent).join(' '),/No match|1 of 1/);
 const tall=s.open({kind:'picture',at:null},{},[[1700,2400]]);assert.equal(wide(tall),476);
 const scan=s.open({kind:'picture',at:{page:1,lines:['Die Induktion']}},{},[[1700,2400]]);assert.equal(wide(scan),800);
});
test('a photo that was left as a whole is whole again in a smaller place, one that was sized keeps its size',()=>{
 const s=scene(),wide=f=>Math.round(parseFloat(f.host.find('fvPage')[0].style.width)),open=state=>s.open({kind:'picture',at:null,state},{},[[1700,1600]]);
 const small=wide(open(null)),f=open(null);Object.assign(f.scroll,{clientWidth:1000,clientHeight:1400});s.wide.at(-1)();s.draw();assert.ok(wide(f)>small+200);
 assert.equal(wide(open(f.v.state())),small);f.v.zoom('in');assert.ok(Math.abs(wide(open(f.v.state()))-wide(f))<4);
});
test('a photo lies in the middle of all the room there is, a small one twice as large at most, also in a frame made higher',()=>{
 const s=scene(),at=f=>{const {left,top,width}=f.host.find('fvPage')[0].style;return [left,top,width].map(x=>Math.round(parseFloat(x)))},open=(w,h,size)=>{const f=s.open({kind:'picture',at:null},{},[size]);Object.assign(f.scroll,{clientWidth:w,clientHeight:h});s.wide.at(-1)();s.draw();return f};
 const small=open(1900,1000,[400,300]);assert.deepEqual(at(small),[550,200,800]);assert.equal(at(open(1900,1000,[4000,1000]))[2],1868,'wider than a page to read');
 small.scroll.clientHeight=700;s.wide.forEach(w=>w());s.draw();assert.deepEqual(at(small),[550,50,800]);
});
test('chosen words are coloured, never the room round the pages',()=>{
 const clear=[...css.matchAll(/([^{}]*)\{background:transparent\}/g)].flatMap(m=>m[1].replace(/\/\*[^]*?\*\//g,'').split(',').map(x=>x.trim()));
 for(const part of ['.fvScroll:has(>.fvSheet)::selection','.fvSheet::selection'])assert.ok(clear.includes(part),part+' fills the room beside a photo that is clicked twice');
 const photo=scene().open({kind:'picture',at:null},{},[[2400,1800]]);assert.ok(photo.scroll.children.some(n=>n.className==='fvSheet'),'the rule finds the pages');
});
test('a photo on a card begins at the upper edge of the card, which cuts off what is below',()=>{
 const s=scene(),f=s.open({kind:'picture',at:null,level:'still'},{},[[600,800]]);Object.assign(f.scroll,{clientWidth:472,clientHeight:720});s.wide.at(-1)();s.draw();
 assert.equal(Math.round(parseFloat(f.host.find('fvPage')[0].style.top)),14);
});
test('an upright page of an Office file opens large enough to read, a slide whole',()=>{
 const s=scene(),wide=f=>Math.round(parseFloat(f.host.find('fvPage')[0].style.width));
 assert.equal(wide(s.open({kind:'pptx',at:null},{},[[600,800]])),800);assert.equal(wide(s.open({kind:'pptx',at:null},{},[[960,900]])),717);
});
test('a video stands as one still picture with a sign that plays it in its own program, where there is one',()=>{
 const s=scene(),plays=[],sign=f=>f.host.find('fvPlay');
 const film=s.open({kind:'video',at:null},{first:{id:'original',run:()=>plays.push(1)}},[[1700,2400]]);assert.equal(sign(film).length,0,'not before the picture');
 film.page(1,[],1700,2400);const [b]=sign(film);assert.equal(b.attrs['aria-label'],'Play');b.onclick();assert.equal(plays.length,1);
 film.page(1,[],1700,2400);assert.equal(sign(film).length,1);
 for(const [kind,on] of [['video',{first:{id:'folder'}}],['picture',{first:{id:'original'}}]]){const f=s.open({kind,at:null},on,[[1700,2400]]);f.page(1,[],1700,2400);assert.equal(sign(f).length,0)}
});
test('a video on a card stands as the moment it was found by, wherever it was played to',()=>{
 const s=scene(),film=s.open({kind:'video',at:null,level:'still',state:{v:1,form:'pages',page:1,top:.5,zoom:0}},{first:{id:'original'}},[[1700,2400]]);film.page(1,[],1700,2400);
 assert.equal(film.scroll.scrollTop,0);
});
test('a page a little larger than its place is not drawn again',()=>{
 const s=scene(),f=s.open();f.page(1);s.sent.length=0;
 f.scroll.clientWidth=800;s.wide.forEach(w=>w());s.rest();
 assert.deepEqual(s.sent.filter(a=>a.op==='want').flatMap(a=>a.pages),[]);
 f.scroll.clientWidth=500;s.wide.forEach(w=>w());s.rest();
 assert.equal(s.sent.filter(a=>a.op==='want').flatMap(a=>a.pages).length,1);
});
test('of a mailbox the one found mail is asked for, and its place is kept as that mail',()=>{
 const jumps=[],s=scene(),host=new Node('div'),v=s.c.FileView.open(host,{handle:'s:1',name:'Inbox',kind:'mbox',words:['induktion'],at:{line:812}},{jumped:(a,b)=>jumps.push(a.line,b.line)}),scroll=host.find('fvScroll')[0],d={s,v,scroll};flow(scroll);
 const ask=()=>s.sent.findLast(a=>a.op==='open');
 assert.equal(ask().line,812);
 const mail=[['h',2,0,0,[['Induktion',0]]],...lines(300),blocks.line('Induktion')],come=first=>{s.tell(ask().view,'opened',{text:'mbox',pieces:1,cut:false,mail:{line:first,at:1,of:1}});s.tell(ask().view,'form',{piece:1,blocks:mail})};
 come(800);d.v.next();d.v.next();
 assert.deepEqual({...d.v.state(),zoom:0},{v:1,form:'text',line:800,top:0,zoom:0});assert.deepEqual(new Set(jumps),new Set([800]));
 d.v.go({v:1,form:'text',line:4000,top:0,zoom:0});assert.equal(ask().line,4000);come(3990);assert.equal(d.v.state().line,3990);assert.equal(d.scroll.scrollTop,0);
 d.v.level('off');d.v.level('live');assert.equal(ask().line,3990);
 // From one found mail to the next, and back as from any jump.
 {
 const jumps=[],s=scene(),host=new Node('div'),v=s.c.FileView.open(host,{handle:'s:1',name:'Inbox',kind:'mbox',words:['induktion','spule'],at:{line:1}},{jumped:(a,b)=>jumps.push([a.line,b.line])});flow(host.find('fvScroll')[0]);
  const ask=()=>s.sent.findLast(a=>a.op==='open'),come=mail=>{s.tell(ask().view,'opened',{text:'mbox',pieces:1,cut:false,mail});s.tell(ask().view,'form',{piece:1,blocks:[blocks.line('Induktion')]})};
  const bar=host.find('fvBar')[0],[before,after]=['Previous mail','Next mail'].map(n=>bar.kids.find(b=>b.textContent===n));
  assert.deepEqual([ask().line,ask().asked],[1,'induktion spule']);
  come({line:1,at:1,of:2,found:true,before:null,after:90});
  assert.deepEqual([before.hidden,before.disabled,after.disabled],[false,true,false]);assert.match(bar.textContent,/Found mail 1 of 2/);
  after.fire('click');assert.equal(ask().line,90);assert.equal(bar.hidden,false);
  come({line:90,at:2,of:2,found:true,before:1,after:null});
  assert.deepEqual([before.disabled,after.disabled],[false,true]);assert.deepEqual(jumps,[[1,90]]);
   v.words(['induktion','spule']);assert.equal(s.sent.filter(a=>a.op==='open').length,2);
   v.words(['fähre']);assert.deepEqual([ask().line,ask().asked],[90,'fähre']);come({line:90,at:7,of:9,found:false,before:80,after:99});
   assert.match(bar.textContent,/Mail 7 of 9/);assert.equal(jumps.length,1);
 }
 // Asked for by its print it stays that one when the mailbox is read again; one beside it says its own.
 {
 const said=[],troubled=[],s=scene(),host=new Node('div'),v=s.c.FileView.open(host,{handle:'s:1',name:'Inbox',kind:'mbox',words:[],mail:'p3',at:{line:30}},{mail:p=>said.push(p),trouble:t=>troubled.push(t.why)});flow(host.find('fvScroll')[0]);
 const ask=()=>s.sent.findLast(a=>a.op==='open'),now=()=>[ask().mail??null,ask().line],come=(print,line)=>{s.tell(ask().view,'opened',{text:'mbox',pieces:1,cut:false,mail:{line,print,at:2,of:3,found:false,before:line-10,after:line+10}});s.tell(ask().view,'form',{piece:1,blocks:[blocks.line('Induktion')]})};
 assert.deepEqual(now(),['p3',30]);come('p3',20);assert.deepEqual(said,['p3']);
 v.level('off');v.level('live');assert.deepEqual(now(),['p3',20]);come('p3',50);
 v.words(['fähre']);assert.deepEqual(now(),['p3',50]);come('p3',50);
 // From a list that is older than the mailbox: the line is another one by now, the mail is not.
 const n=s.sent.length;v.go({line:30,lines:['Induktion'],mail:'p3'});assert.equal(s.sent.slice(n).some(a=>a.op==='open'),false);
 v.go({line:50,lines:[],mail:'p4'});assert.deepEqual(now(),['p4',50]);come('p4',70);
 said.length=0;host.find('fvBar')[0].kids.find(b=>b.textContent==='Next mail').fire('click');
 assert.deepEqual(now(),[null,80]);assert.deepEqual(said,[null],'not known yet');come('p5',80);assert.deepEqual(said,[null,'p5']);
 v.level('off');v.level('live');assert.deepEqual(now(),['p5',80]);s.tell(ask().view,'trouble',{why:'gone'});assert.deepEqual(troubled,['gone']);
 s.c.FileView.kit.textPart(new Node('div'),{handle:'7:0:0',kind:'mbox',mail:'p3',at:{line:30}});assert.equal(ask().mail,'p3','under a result too');
  s.c.FileView.open(new Node('div'),{handle:'s:1',name:'Rent',kind:'text',words:[],mail:'p3',at:null,level:'live',left:true},{});assert.equal(ask().mail,'p3','and of a mailbox that is gone');
 }
});
test('a mail beside another one is asked for by its print, and one that is gone leaves the reader where they were',()=>{
 const jumps=[],troubled=[],s=scene(),host=new Node('div'),v=s.c.FileView.open(host,{handle:'s:1',name:'Inbox',kind:'mbox',words:['induktion'],at:{line:30}},{jumped:(a,b)=>jumps.push([a.mail,b.mail]),trouble:t=>troubled.push(t.why)});flow(host.find('fvScroll')[0]);
 const list=[['p3',30],['p9',90]].map(([print,line])=>({line,print,subject:print,from:'Ada',date:null}));
 const ask=()=>s.sent.findLast(a=>a.op==='open'),now=()=>[ask().mail??null,ask().line],come=(print,line)=>{s.tell(ask().view,'opened',{text:'mbox',pieces:1,cut:false,mail:{line,print,at:1,of:2,found:true,before:null,after:line+10,beside:[null,'p4'],list}});s.tell(ask().view,'form',{piece:1,blocks:[blocks.line('Induktion')]})};
 const side=n=>host.find('fvSide')[0].querySelectorAll('button')[n].onclick();
 come('p3',30);assert.equal(v.which(),'p3');side(1);assert.deepEqual(now(),['p9',90]);
 // It stands at another line by now, and the way back names the mail it leads to.
 come('p9',50);assert.ok(jumps.every(([a,b])=>a==='p3'&&b==='p9'));assert.equal('mail' in v.state(),false,'what is kept is numbers only');
 host.find('fvBar')[0].kids.find(b=>b.textContent==='Next mail').fire('click');assert.deepEqual(now(),['p4',60]);
 s.tell(ask().view,'trouble',{why:'gone'});assert.deepEqual([ask().mail,troubled],['p9',[]]);
 // That one is gone too: now the file says so.
 s.tell(ask().view,'trouble',{why:'gone'});assert.deepEqual(troubled,['gone']);
});
test('a file that cannot be shown says why, and is tried again where that may help',()=>{
 for(const kind of ['pdf','docx']){
  const open=(message,again)=>{
   const s=scene(),host=new Node('div');s.c.FileView.open(host,{handle:'s:1',name:'a.'+kind,kind,words:[]},{});
   const asks=()=>s.sent.filter(a=>a.op==='open');s.tell(asks()[0].view,'failed',{message,why:null,again});
   return {s,asks,note:host.find('fvNote')[0],button:host.find('fvNote')[0].querySelectorAll('button')[0]};
  };
  const locked=open('Locked with a password',false);assert.match(fs.readFileSync(path.join(__dirname,'../views/why.rs'),'utf8'),/LOCKED: &str = "Locked with a password";/,'the native side says it in the same words');
  assert.equal(locked.note.kids[0].dataset.tip,'JustSearch can’t open it, so its words can’t be found.');
  assert.equal(locked.note.hidden,false);assert.match(locked.note.textContent,/password/);assert.equal(locked.button,undefined);
  const {s,asks,note,button}=open('It may be damaged.',true);
  assert.match(note.textContent,/damaged/);button.fire('click');assert.equal(asks().length,2);
  const view=asks()[1].view;s.tell(view,'opened',kind==='pdf'?{pages:1,sizes:[[600,800]]}:{text:'word',pieces:1,cut:false});
  if(kind==='docx')s.tell(view,'form',{piece:1,blocks:[blocks.line('Titel')]});
  assert.equal(note.hidden,true);
 }
 // Pages that stood already and were asked for anew: they come again where they were read.
 for(const [name,kind] of [['a.pdf','pdf'],['a.pptx','pptx']]){
  const s=scene(),f=s.open({name,kind,words:[]},{},many(9)),id=()=>s.sent.findLast(a=>a.op==='open').view,pages=()=>f.host.find('fvPage').length;
  f.page(1);f.scroll.scrollTop=5000;f.scroll.fire('scroll');s.draw();const {page}=f.v.state();assert.ok(page>4);
  if(kind==='pdf')f.v.renew();s.tell(id(),'failed',{message:'It broke',again:true});
  // Nothing of it stands behind the refusal, also when the window is made larger, and what is kept of its place stays.
  s.wide.at(-1)();f.scroll.fire('scroll');s.rest();f.v.words(['b']);assert.equal(pages(),0);assert.equal(f.host.find('fvBar')[0].hidden,true);assert.equal(f.v.state().page,page);
  f.host.all().find(n=>n.name==='button'&&n.textContent==='Try again').fire('click');assert.equal(Node.front,f.scroll,'the keyboard stays in it');s.tell(id(),'opened',{pages:9,sizes:many(9)});
  assert.ok(pages()>1,kind);assert.equal(f.v.state().page,page);assert.ok(s.sent.findLast(a=>a.op==='want').pages.some(p=>p.page===page));
 }
});
test('under what can’t be shown stands what anyone wants first of that file, and at a page only where it is the whole file',()=>{
 const done=[],first={name:'Open original',run:()=>done.push(1)},names=n=>n.querySelectorAll('button').map(b=>b.textContent);
 for(const kind of ['pdf','docx','xlsx']){
  const s=scene(),host=new Node('div');s.c.FileView.open(host,{handle:'s:1',name:'a',kind,words:[]},{first});s.tell(s.sent.findLast(a=>a.op==='open').view,'failed',{message:'Too large to show here.',why:null,again:false});
  const note=host.find('fvNote')[0];assert.deepEqual(names(note),['Open original'],kind);note.querySelectorAll('button')[0].fire('click');
 }
 assert.equal(done.length,3);
 for(const [pages,offered] of [[1,['Open original']],[3,[]]]){const s=scene(),f=s.open({words:[]},{first},many(pages));s.tell(f.id,'page',{page:1,asked:832,error:'This page is broken.',again:false});assert.deepEqual(names(f.host.find('fvPage')[0].find('fvNote')[0]),offered)}
});
test('a file that was not read yet is shown at the found place as soon as it is, without a hand on it',()=>{
 for(const kind of ['pdf','docx']){
  const s=scene(),host=new Node('div'),f=s.c.FileView.open(host,{handle:'s:1',name:'a.'+kind,kind,words:['induktion'],at:{page:2,line:1}},{}),asks=()=>s.sent.filter(a=>a.op==='open'),note=host.find('fvNote')[0];
  s.tell(asks()[0].view,'failed',{message:'This file was not read yet.',why:null,again:false});assert.equal(note.hidden,false);
  f.renew();assert.equal(asks().length,2);const view=asks()[1].view;
  if(kind==='pdf'){s.tell(view,'opened',{pages:3,sizes:many(3)});s.tell(view,'page',{page:2,asked:832,width:600,height:800,png:'AA==',words:[s.word('Induktion',50,500)]});assert.equal(f.state().page,2)}
  else{s.tell(view,'opened',{text:'word',pieces:1,cut:false});s.tell(view,'form',{piece:1,blocks:[blocks.line('Die Induktion')]})}
  assert.equal(note.hidden,true,kind);assert.equal(f.matches().count,1,kind);
 }
});
test('a file found by its name stands at its first match once it is read, unless somebody reads it already',()=>{
 for(const [reads,page] of [[false,7],[true,1]]){
  const s=scene(),f=s.open({},{},null);s.tell(f.id,'failed',{message:'This file was not read yet.',why:null,again:false});
  f.v.renew();s.tell(f.id,'opened',{pages:9,sizes:many(9)});f.page(1);if(reads)f.host.find('fileView')[0].fire('pointerdown');
  s.tell(f.id,'texts',{texts:[[1,'Leiter'],[2,'Spule']],done:false,all:false});s.tell(f.id,'texts',{texts:[[7,'Induktion'],[8,'Induktion']],done:true,all:true});
  if(!reads)f.page(7,[s.word('Induktion',50,300)]);assert.equal(f.v.state().page,page);assert.equal(f.host.find('here').length,reads?0:1);
 }
});
test('a scan whose words come later keeps its pages, its place and its size, and marks what is found then',()=>{
 const s=scene(),f=s.open({},{},many(9));f.scroll.scrollTop=2300;f.v.zoom('in');s.tick();s.draw();
 const seen=()=>s.sent.findLast(a=>a.op==='want').pages,at=f.v.state(),n=at.page;for(const p of seen())f.page(p.page);
 assert.equal(f.marks().length,0);const before=f.scroll.scrollTop,standing=f.host.find('fvPage').map(p=>p.kids[0]?.name);assert.ok(standing.includes('img'));
 s.take('');f.v.renew();assert.deepEqual(s.sent.map(a=>a.op).slice(0,2),['close','open']);
 assert.deepEqual(f.host.find('fvPage').map(p=>p.kids[0]?.name),standing,'nothing goes before the new comes');
 s.tell(f.id,'opened',{pages:9,sizes:many(9)});for(const p of seen())f.page(p.page,p.page===n?[s.word('Induktion',50,400)]:[]);
 assert.equal(f.marks().length,1);assert.equal(f.v.matches().count,1);
 assert.ok(Math.abs(f.scroll.scrollTop-before)<2);assert.deepEqual([f.v.state().page,f.v.state().zoom],[n,at.zoom]);
});
test('without page previews a PDF shows its words',()=>{
 const s=scene(),host=new Node('div');s.c.FileView.pages(false);
 s.c.FileView.open(host,{handle:'s:1',name:'a.pdf',kind:'pdf',words:[]},{});const ask=s.sent.findLast(a=>a.op==='open');
 assert.equal(ask.plain,true);assert.equal(host.find('fvDoc').length,1);
});
test('a photo stands under its slide when the reader comes near it, and what is read stays in place',()=>{
 const s=scene(),host=new Node('div'),v=s.c.FileView.open(host,{handle:'s:1',name:'a.pptx',kind:'pptx',words:['fähre']},{});
 // Its slides could not be drawn: the words stand in the same place, without a word about it.
 s.tell(s.sent.findLast(a=>a.op==='open').view,'words',{});const scroll=host.find('fvScroll')[0];flow(scroll);assert.equal(host.kids.length,1);
 const last=s.sent.findLast(a=>a.op==='open'),id=last.view,deck=[];assert.equal(last.words,true);for(let n=1;n<=200;n++)deck.push(['h',6,0,0,[['Slide '+n,0]]],...lines(4,i=>'Zeile '+i,4));deck.push(blocks.line('Fähre'));
 s.tell(id,'opened',{text:'pptx',pieces:1,cut:false,pictures:'slides'});s.tell(id,'form',{piece:1,blocks:deck});
 const asked=s.sent.findLast(a=>a.op==='want').pages.map(p=>p.page);
 assert.ok(asked.length&&asked.length<=24&&asked.every(n=>n>150),JSON.stringify(asked));
 const seen=()=>host.all().find(n=>n.name==='mark').getBoundingClientRect().top,before=seen();
 s.tell(id,'picture',{page:200,image:{width:40,height:90,png:'AA==',color:false}});
 for(const n of asked)if(n!==200)s.tell(id,'picture',{page:n,image:null});
 assert.equal(seen(),before);
 const [slide]=host.find('fvBeside').map(f=>f.up);assert.equal(slide.kids[0].textContent,'Slide 200');assert.equal(host.find('fvBeside').length,1);
 assert.match(slide.textContent,/in grey[.] Other slide contents are not shown/);
 assert.ok(!s.sent.some(a=>a.op==='close'&&a.view===id));v.level('off');assert.ok(s.sent.some(a=>a.op==='close'&&a.view===id));
});
test('the keyboard stays in a file whose words come instead of its slides, and comes to none it was not in',()=>{
 for(const inside of [true,false]){
  const s=scene(),host=new Node('div'),v=s.c.FileView.open(host,{handle:'s:1',name:'a.pptx',kind:'pptx',words:[]},{}),ask=s.sent.findLast(a=>a.op==='open'),other=new Node('input');
  if(inside)v.focus();else Node.front=other;s.tell(ask.view,'words',{});
  assert.equal(host.find('fvText').length,1);assert.equal(Node.front,inside?host.find('fvScroll')[0]:other);
 }
});
test('the saved cover of a letter without words is there to see, and is not asked for with previews off',()=>{
 const s=scene(),host=new Node('div');s.c.FileView.open(host,{handle:'s:1',name:'a.odt',kind:'odt',words:[]},{});flow(host.find('fvScroll')[0]);
 const id=s.sent.findLast(a=>a.op==='open').view;s.tell(id,'opened',{text:'odt',pieces:0,cut:false,pictures:'cover'});
 assert.deepEqual(s.sent.findLast(a=>a.op==='want').pages.map(p=>p.page),[1]);
 s.tell(id,'picture',{page:1,image:{width:40,height:56,png:'AA==',color:true}});
 const [cover,none]=host.find('fvDoc')[0].kids;assert.ok(cover.classList.contains('fvBeside'));assert.deepEqual([cover.textContent,none.textContent],['Saved cover','No readable words.']);
 s.c.FileView.pages(false);s.c.FileView.open(new Node('div'),{handle:'s:2',name:'a.odt',kind:'odt',words:[]},{});assert.equal(s.sent.findLast(a=>a.op==='open').plain,true);
});
test('a file without words says so, and not that it is opening',()=>{
 const s=scene(),host=new Node('div');s.c.FileView.open(host,{handle:'s:1',name:'a.txt',kind:'text',words:[]},{});
 s.tell(s.sent.findLast(a=>a.op==='open').view,'opened',{text:'plain',pieces:0,cut:false});s.rest();
 assert.equal(host.find('fvNote')[0].hidden,true);assert.equal(host.find('fvDoc')[0].textContent,'No readable words.');
});
test('while somebody types only the pages in sight come, and their words to select wait',()=>{
 const s=scene();let now=1e6;s.c.Date={now:()=>now};s.typed();
 const f=s.open({at:null},{},many(9)),asked=()=>s.sent.filter(a=>a.op==='want').flatMap(a=>a.pages.map(p=>p.page));
 f.page(1,[s.word('Induktion',50,50)]);f.page(2,[s.word('Spule',50,50)]);f.page(3,[s.word('Kern',50,50)]);
 s.tick();assert.deepEqual([...new Set(asked())],[1]);assert.equal(s.sent.filter(a=>a.op==='seek').length,0);assert.equal(f.host.find('fvWords').length,0);
 now+=1000;s.rest();
 assert.ok(asked().includes(2));assert.equal(s.sent.filter(a=>a.op==='seek').length,1);
 assert.deepEqual(f.host.find('fvWords').map(n=>n.textContent),['Induktion']);
 const [,second]=f.host.find('fvPage');f.scroll.fire('pointermove',{target:{closest:()=>second}});
 assert.deepEqual(f.host.find('fvWords').map(n=>n.textContent),['Induktion','Spule']);
});
test('the unseen words rest while somebody types and are back soon after',()=>{
 const s=scene(),still=()=>s.c.document.documentElement.classList.contains('fvHush');
 assert.equal(still(),false);s.typed();s.typed();assert.equal(still(),true);s.rest();assert.equal(still(),false);
 assert.match(css,/\.fvHush \.fvWords\{display:none\}/);
});
test('a word the page has itself is not taken once more from what recognition read there',()=>{
 const s=scene(),a=s.open({words:['rezept']}),want=s.sent.findLast(q=>q.op==='want').pages[0].width;
 s.tell(a.id,'page',{page:1,asked:want,width:600,height:800,png:'AA==',words:[s.word('Rezept',50,50)],read:[['Rezept',[52,48,112,64]]]});
 assert.equal(a.v.matches().count,1);
});
test('a file says in one line what of it is missing, and nothing when all was read',()=>{
 const s=scene(),f=s.open(),line=()=>f.host.find('fvLimits'),again=limits=>s.tell(f.id,'opened',{pages:1,sizes:[[600,800]],limits});
 assert.equal(line().length,0);again({cut:true,waiting:3});
 assert.equal(line().length,1);assert.equal(line()[0].textContent,'Only part of this file was read, the rest is not found, 3 scanned pages not read yet');
 again(null);assert.equal(line().length,0);
 const host=new Node('div');s.c.FileView.limits(host,{mails:{count:40,since:null}});assert.equal(host.kids[0].textContent,'Only 40 mails were read');
 s.c.FileView.limits(host,{heavy:true});assert.equal(host.kids[0].textContent,'This file is too heavy to show as it looks');
 s.c.FileView.limits(host,null);assert.equal(host.kids.length,0);
});
test('a view is said to stand only after what it was sent has been painted, and not while it still builds',()=>{
 const s=scene(),f=s.open({},{},null),said=()=>s.sent.filter(a=>a.op==='stands').map(a=>a.view);
 s.c.tells({view:f.id,op:'opened',pages:1,sizes:[[600,800]]});assert.deepEqual(said(),[]);s.draw();assert.deepEqual(said(),[],'not before the page has had its turn');s.tick();assert.deepEqual(said(),[f.id]);
 // One that builds in steps says itself when it is done; its helper may be gone by then.
 const one=s.c.FileView.kit.draws(f.id),two=s.c.FileView.kit.draws(f.id);s.sent.length=0;s.tell(f.id,'opened',{pages:1,sizes:[[600,800]]});s.tick();s.tick();assert.deepEqual(said(),[]);
 one();one();s.draw();s.tick();assert.deepEqual(said(),[],'the other still builds');f.v.close();two();s.draw();s.tick();assert.deepEqual(said(),[f.id]);
 // What it cost is told with it: how long the window stood still at a time.
 {
 const s=scene(),f=s.open({},{},null),held=()=>s.take('stands').map(a=>a.held);vm.runInContext('var time=0;Date.now=()=>time',s.c);
 const say=()=>s.c.tells({view:f.id,op:'opened',pages:1,sizes:[[600,800]]});
 say();s.draw();s.c.time=1700;s.tick();assert.deepEqual(held(),[1700]);
 // In steps, the longest of them counts and not all together.
 const done=s.c.FileView.kit.draws(f.id);for(const n of [300,500,200]){say();s.draw();s.c.time+=n;s.tick()}
 assert.deepEqual(held(),[]);done();s.draw();s.tick();assert.deepEqual(held(),[500]);
 }
});
test('a file that nobody opened is asked for as such',()=>{
 const s=scene(),still=level=>{s.open({level});return s.take('open')[0].still};
 assert.deepEqual([still('still'),still('live')],[true,undefined]);
});
test('the part under a result hands on what of its file is missing',()=>{
 const s=scene(),host=new Node('div');let said=null;
 s.c.FileView.part(host,{handle:'s:1',name:'a.docx',kind:'docx',words:['kern'],lines:['Kern'],at:{}},{limits:l=>{said=l}});
 const id=s.sent.findLast(a=>a.op==='open').view;s.tell(id,'opened',{text:'docx',pieces:1,cut:false,limits:{unseen:true}});
 assert.deepEqual(said,{unseen:true});
});
test('a scan on its side is turned with its marks, and a page with words of its own offers no turning',()=>{
 const s=scene(),f=s.open({},{},[[600,2400]]),button=()=>f.host.all().find(n=>n.textContent==='Turn to the right'),box=()=>f.host.find('fvPage')[0];
 f.page(1,[s.word('Induktion',50,50)],600,2400);assert.equal(button().hidden,true);
 const h=s.open({handle:'s:3'},{},[[600,2400]]);h.page(1,[],600,2400);assert.equal(h.host.all().find(n=>n.textContent==='Turn to the right').hidden,false);
 const g=s.open({handle:'s:2',kind:'picture'},{},[[600,2400]]),press=()=>{g.host.all().find(n=>n.textContent==='Turn to the right').fire('click');s.draw()},page=()=>g.host.find('fvPage')[0],ratio=()=>parseFloat(page().style.height)/parseFloat(page().style.width);
 s.tell(g.id,'page',{page:1,asked:s.sent.findLast(a=>a.op==='want').pages[0].width,width:600,height:2400,png:'AA==',words:[s.word('Induktion',50,2300)]});
 assert.equal(g.host.all().find(n=>n.textContent==='Turn to the right').hidden,false);
 assert.ok(Math.abs(ratio()-4)<.01);press();assert.ok(Math.abs(ratio()-.25)<.01);
 assert.match(g.host.find('fvTurned')[0].style.transform,/rotate\(90deg\)/);assert.equal(g.host.find('fvTurned')[0].find('fvMarks')[0].kids[0].className,'here');
 press();press();press();assert.equal(g.host.find('fvTurned').length,0);assert.ok(Math.abs(ratio()-4)<.01);
});
test('after turning, the chosen match is where one looks',()=>{
 const s=scene(),f=s.open({kind:'picture'},{},[[2400,2400]]);f.v.zoom(2);s.rest();
 s.tell(f.id,'page',{page:1,asked:s.sent.findLast(a=>a.op==='want').pages[0].width,width:2400,height:2400,png:'AA==',words:[s.word('Induktion',2200,60)]});
 f.host.all().find(n=>n.textContent==='Turn to the right').fire('click');s.draw();
 // What stood at the right end stands at the lower end after a quarter to the right.
 const high=parseFloat(f.host.find('fvPage')[0].style.height),y=14+high*2200/2400-f.scroll.scrollTop;
 assert.ok(y>0&&y<f.scroll.clientHeight,String(y));
});
test('a turned page stays turned when its file is shown again',()=>{
 const s=scene(),f=s.open({kind:'picture',name:'a.jpg',words:[]},{},[[600,1200]]);f.page(1,[],600,1200);
 f.host.all().find(n=>n.textContent==='Turn to the right').fire('click');s.draw();
 f.v.level('off');f.v.level('live');const id=s.sent.findLast(a=>a.op==='open').view;s.tell(id,'opened',{pages:1,sizes:[[600,1200]]});
 const p=f.host.find('fvPage')[0];assert.ok(parseFloat(p.style.width)>parseFloat(p.style.height));
});
// A page of lines as recognition read it, and its ink as the page lies: turned back by k quarters.
const lying=(k,W=140,H=100)=>{
 const lines=[[10,8,120,14],[10,20,60,26],[10,40,130,46],[10,52,90,58],[10,64,40,70]],w=k%2?H:W,h=k%2?W:H,ink=new Uint8Array(w*h);
 for(const [l,t,r,b] of lines)for(let y=t;y<b;y++)for(let x=l;x<r;x++){const [a,c]=k===1?[y,W-1-x]:k===2?[W-1-x,H-1-y]:k===3?[H-1-y,x]:[x,y];ink[c*w+a]=1}
 return [ink,w,h,[w,h],lines.map((r,n)=>['Zeile '+n,r])];
};
test('which way a scan lies is told from where its lines stand on the ink, for every quarter',()=>{
 const {quarter}=scene().c.FileView.kit;
 for(const k of [0,1,2,3])assert.equal(quarter(...lying(k)),k);
});
test('a photo whose lines say nothing about its side stays as it is',()=>{
 const {quarter}=scene().c.FileView.kit,[ink,w,h,size]=lying(0,100,100);ink.fill(0);for(let i=0;i<ink.length;i+=3)ink[i]=1;
 assert.equal(quarter(ink,w,h,size,[['Hafen',[2,2,98,60]],['Fest',[2,50,98,92]]]),0);
});
test('a scan that lies on its side stands upright, and its match is marked there',()=>{
 const s=scene();s.c.FileView.kit.lying.of=()=>1;
 const f=s.open({},{},[[800,600]]);s.tell(f.id,'page',{page:1,asked:s.sent.findLast(a=>a.op==='want').pages[0].width,width:800,height:600,png:'AA==',words:[],read:[['Induktion',[60,80,150,92]]]});
 const p=f.host.find('fvPage')[0];assert.ok(parseFloat(p.style.height)>parseFloat(p.style.width));
 assert.match(p.find('fvTurned')[0].style.transform,/rotate\(90deg\)/);
 const [m]=f.marks();assert.deepEqual([m.style.left,m.style.top].map(parseFloat),[10,10]);assert.equal(f.v.matches().count,1);
});
test('the part of a scan on its side shows the found line upright',()=>{
 const s=scene(),host=new Node('div');host.clientWidth=600;s.c.FileView.kit.lying.of=()=>1;let said=null;
 s.c.FileView.part(host,{handle:'s:1',name:'a.pdf',kind:'pdf',words:['induktion'],lines:['Induktion'],at:{page:1}},{ready:r=>{said=r}});
 const id=s.sent.findLast(a=>a.op==='open').view;s.tell(id,'opened',{pages:1,sizes:[[800,600]]});
 s.tell(id,'page',{page:1,width:1600,height:1200,png:'AA==',words:[],read:[['Induktion',[120,160,300,184]]]});
 assert.equal(said.page,1);const p=host.find('fvPage')[0];
 // The column of 180 of 1200 fills the place, but the page is never drawn larger than twice its size of 600.
 assert.ok(Math.abs(parseFloat(p.style.width)-1200)<1,p.style.width);assert.equal(host.find('fvTurned').length,1);
});
test('a line that comes in several blocks is copied as the one line it is',()=>{
 const one=(text,on)=>['plain',null,0,0,[[text,on?64:0]]],d=paper({words:[]},{},[[one('first'),one('{"a":"long ',1),one('text ',1)],[one('ends"}'),one('last')]]).all(),sheet=d.host.find('fvDoc')[0];
 // All blocks in their order; a place is a block's number.
 const all=()=>sheet.kids.flatMap(c=>c.kids),at=([n,k])=>all().indexOf(n)>=0?all().indexOf(n)+(k?1:0):sheet.kids.slice(0,sheet.kids.indexOf(n)).flatMap(c=>c.kids).length+k;
 const range=()=>{const r={setStart(...p){r.from=p;[r.startContainer,r.startOffset]=p},setEnd(...p){r.to=p;[r.endContainer,r.endOffset]=p},selectNodeContents(n){r.setStart(n,0);r.setEnd(n,1)},
  intersectsNode:()=>true,comparePoint:()=>0,get collapsed(){return at(r.from)>=at(r.to)},toString:()=>all().slice(at(r.from),at(r.to)).map(n=>n.textContent).join('\n')};return r};
 const whole=range(),end=sheet.kids.at(-1);whole.setStart(sheet.kids[0],0);whole.setEnd(end,end.kids.length);let now=whole,got='',back=null;
 d.s.c.document.createRange=range;d.s.c.getSelection=()=>({rangeCount:1,getRangeAt:()=>whole,toString:()=>String(now),removeAllRanges(){},addRange(r){now=r},setBaseAndExtent(...a){back=a},anchorNode:'kept'});
 d.host.kids[0].fire('copy',{target:sheet,clipboardData:{setData:(_,t)=>got=t}});
 assert.equal(got,'first\n{"a":"long text ends"}\nlast');assert.equal(back[0],'kept');
});
test('who opens a file with the keyboard sees a frame around it, who does it by hand does not',()=>{
 const s=scene(),f=s.open(),root=f.host.kids[0],framed=()=>root.classList.contains('fvByKey'),all=(k,e={})=>s.hands[k].forEach(h=>h(e));
 root.fire('focusin');assert.equal(framed(),false);all('keydown');root.fire('focusin');assert.equal(framed(),true);
 root.fire('pointerdown');assert.equal(framed(),false);all('keydown');all('pointerdown');root.fire('focusin');assert.equal(framed(),false);
});
test('Ctrl + A in a file takes its text and nothing around it, and copies also the pages that are not drawn just now',()=>{
 const d=paper({words:[]},{},[lines(100)]).all();let all=null;d.s.c.getSelection=()=>({selectAllChildren:n=>{all=n}});
 d.host.kids[0].fire('keydown',{key:'a',ctrlKey:true,target:d.scroll});assert.equal(all,d.host.find('fvDoc')[0]);
 const s=scene(),f=s.open({words:[]},{},many(40));f.page(1,[s.word('One',0,0)]);s.take('');let got='';all=null;s.c.getSelection=()=>({selectAllChildren:n=>{all=n},rangeCount:1,getRangeAt:()=>({startContainer:all,endContainer:all})});
 const root=f.host.kids[0],sheet=f.host.find('fvSheet')[0];root.fire('keydown',{key:'a',ctrlKey:true,target:f.scroll});assert.equal(all,sheet);assert.equal(s.take('seek').length,1);
 s.tell(f.id,'texts',{texts:many(40).map((_,i)=>[i+1,'Page '+(i+1)]),done:true,all:true});root.fire('copy',{target:sheet,clipboardData:{setData:(_,t)=>got=t}});
 assert.equal(got.split('\n\n').length,40);assert.ok(got.endsWith('Page 40'));
});
// ---- beside another file
const told=(f,list)=>f.v.pair({said(d){list.push(d&&JSON.parse(JSON.stringify(d)))},moved(){},stood(){}});
const look=n=>[n.className,...[n.style.left,n.style.top,n.style.width].map((x,i)=>Math.round(parseFloat(x)*[6,8,6][i]))];
test('what is different on a page is marked where its words stand, in a look of its own beside the found words',()=>{
 const s=scene(),f=s.open();f.page(1,[s.word('Die',50,50),s.word('Induktion',90,50),s.word('kostet',190,50),s.word('850',260,50),s.word('Euro',300,50)]);
 f.v.differ([{part:0,from:22,to:25,n:1,kind:'changed'},{part:0,from:30,to:30,n:2,kind:'absent'}]);
 assert.deepEqual(f.marks().map(look),[['here',90,50,90],['fvDiffer changed',260,50,30],['fvDiffer absent',340,50,0]]);
 f.v.bring(2,200);assert.equal(f.marks()[2].className,'fvDiffer absent now');f.v.differ(null);assert.equal(f.marks().length,1);
});
test('a difference on a page that is not here yet is gone to once the page comes',()=>{
 const s=scene(),f=s.open({words:[]},{},many(9));s.tell(f.id,'texts',{texts:[[7,'Der Preis ist 850 Euro']],done:true,all:true});
 f.v.differ([{part:6,from:14,to:17,n:1,kind:'changed'}]);f.v.bring(1,100);const before=f.scroll.scrollTop;s.draw();
 f.page(7,[s.word('Der',50,700),s.word('Preis',90,700),s.word('ist',150,700),s.word('850',190,700),s.word('Euro',230,700)]);
 const box=f.host.find('fvPage').find(b=>b.find('fvDiffer').length);assert.ok(box);assert.ok(Math.abs(parseFloat(box.style.top)+700/600*800-f.scroll.scrollTop-100)<12,before+' '+f.scroll.scrollTop);
});
test('beside another file the words of all pages are asked for and said, and that more follow where not all came',()=>{
 const s=scene(),f=s.open({words:[]},{},many(3)),got=[];f.page(1);s.take('');told(f,got);assert.deepEqual(got,[null]);assert.equal(s.take('seek').length,1);
 s.tell(f.id,'texts',{texts:[[1,'Eins'],[2,'Zwei']],done:true,all:false});assert.deepEqual(got.at(-1).parts,[{text:'Eins'},{text:'Zwei'},{text:''},{text:'',gap:true}]);
});
test('a difference in a text is marked inside its line and leaves the found word its mark',()=>{
 const f=paper({},{},[[blocks.line('Eins'),blocks.line('Die Induktion kostet 850 Euro')]]).all(),got=[];told(f,got);assert.deepEqual(got.at(-1).parts.map(p=>p.text),['Eins','Die Induktion kostet 850 Euro']);
 f.v.differ([{part:1,from:4,to:17,n:1,kind:'changed'},{part:1,from:21,to:24,n:2,kind:'only'},{part:1,from:29,to:29,n:3,kind:'absent'}]);
 assert.deepEqual(f.host.find('fvDiffer').map(n=>[n.className,n.textContent]),[['fvDiffer changed','Induktion'],['fvDiffer changed',' kos'],['fvDiffer only','850'],['fvDiffer absent','']]);
 assert.equal(f.marks().map(m=>m.textContent).join(),'Induktion');assert.equal(f.host.find('fvDoc')[0].textContent,'EinsDie Induktion kostet 850 Euro');
});
test('a difference far down in a text comes to stand as far from the top as asked',()=>{
 const f=paper({words:[]},{},[lines(3000)]).all(),got=[];told(f,got);f.v.differ([{part:20,from:0,to:5,n:1,kind:'changed'}]);const y=f.v.bring(1,200);assert.ok(Math.abs(y-200)<25,'at '+y);
 assert.ok(f.scroll.scrollTop>30000);assert.equal(f.host.find('now').length,1);
});
test('a picture takes over the size and the place of another',()=>{
 const s=scene(),f=s.open({words:[],kind:'picture',name:'a.jpg'},{},[[1200,900]]);f.v.frame({page:0,zoom:2,x:.5,y:.5});const at=f.v.frame();assert.ok(Math.abs(at.zoom-2)<.01,at.zoom);assert.ok(Math.abs(at.x-.5)<.02);
 assert.equal(s.open({words:[]}).v.frame(),null,'only pictures have it');
});
test('a page that took too long says so and comes when it is asked for by hand; a broken one is not asked for again',()=>{
 const s=scene(),f=s.open({words:[]},{},many(3)),wants=()=>s.sent.filter(a=>a.op==='want'),said=()=>f.host.find('fvPage')[0].find('fvNote')[0];
 f.page(2);s.tell(f.id,'page',{page:1,asked:832,error:'This page takes too long to open.',again:true});
 assert.match(said().textContent,/too long/);const before=wants().length;s.draw();assert.equal(wants().length,before,'not by itself: it was tried enough');
 said().querySelectorAll('button')[0].fire('click');s.draw();assert.equal(said(),undefined,'no word left while it comes');
 assert.deepEqual(wants().at(-1).pages.map(p=>[p.page,p.again]).filter(p=>p[0]===1),[[1,true]]);
 s.tell(f.id,'page',{page:1,asked:832,error:'This page can’t be shown here.',again:false});assert.ok(said());assert.equal(said().querySelectorAll('button').length,0);
});
test('a page that took too long on a card gives others their turn and comes a little later, a few times',()=>{
 const s=scene(),f=s.open({words:[],level:'still'},{}),opens=()=>s.sent.filter(a=>a.op==='open').length,slow=()=>s.tell(s.sent.findLast(a=>a.op==='open').view,'page',{page:1,asked:832,error:'This page takes too long to open.',again:true});
 for(const n of [1,2]){slow();assert.equal(s.sent.filter(a=>a.op!=='stands').at(-1).op,'close');assert.equal(opens(),n);s.rest();assert.equal(opens(),n+1);s.tell(f.id,'opened',{pages:1,sizes:[[600,800]]})}
 slow();s.rest();assert.equal(opens(),3);assert.match(f.host.textContent,/too long/);assert.equal(f.host.find('slow').length,1,'and the card is told that it was only that');
});
test('on a card a page is as wide as the card, also one wider than a page is read at',()=>{
 for(const [level,wide] of [['still',1100],['live',980]]){
  const s=scene(),f=s.open({words:[],level},{},null);Object.assign(f.scroll,{clientWidth:1132,clientHeight:1400});
  s.tell(s.sent.findLast(a=>a.op==='open').view,'opened',{pages:1,sizes:[[600,800]]});assert.equal(s.sent.findLast(a=>a.op==='want').pages[0].width,wide,level);
 }
});
test('a page too heavy for a wide card is asked for smaller, and what comes is kept',()=>{
 const s=scene(),f=s.open({words:[],level:'still'},{},null),asked=()=>s.sent.findLast(a=>a.op==='want').pages.map(p=>p.width),id=()=>s.sent.findLast(a=>a.op==='open').view;
 const opened=()=>s.tell(id(),'opened',{pages:1,sizes:[[600,800]]}),slow=()=>{s.tell(id(),'page',{page:1,asked:asked()[0],error:'This page takes too long to open.',again:true});s.rest();opened()};
 Object.assign(f.scroll,{clientWidth:1012,clientHeight:1400});opened();const [whole]=asked();assert.equal(whole,980);slow();assert.deepEqual(asked(),[whole>>1]);slow();assert.deepEqual(asked(),[300],'no smaller than an ordinary card');
 const wants=()=>s.sent.filter(a=>a.op==='want').length,n=wants();s.tell(id(),'page',{page:1,asked:300,width:300,height:400,png:'AA==',words:[]});s.rest();assert.equal(wants(),n);
});
test('a card that took too long is asked for once more when it is opened',()=>{
 const s=scene(),f=s.open({words:[],level:'still'},{});for(const _ of [1,2,3]){s.tell(f.id,'page',{page:1,asked:832,error:'This page takes too long to open.',again:true});s.rest();s.tell(f.id,'opened',{pages:1,sizes:[[600,800]]})}
 f.v.level('live');assert.doesNotMatch(f.host.textContent,/too long/);
});
// A mailbox with these found mails, the first of them shown; `turn` answers for another one.
const FOUND=[{line:1,subject:'Spule',from:'Ada <ada@x.example>',date:'2025-02-03'},{line:90,subject:'',from:'<ida@x.example>',date:null},{line:40,subject:'Induktion',from:'Bea',date:'2025-02-01'}];
function mailbox(){
 const s=scene(),host=new Node('div');s.c.FileView.open(host,{handle:'s:1',name:'Inbox',kind:'mbox',words:['induktion'],at:{line:1}},{});flow(host.find('fvScroll')[0]);
 const ask=()=>s.sent.findLast(a=>a.op==='open'),come=at=>{s.tell(ask().view,'opened',{text:'mbox',pieces:1,cut:false,mail:{line:FOUND[at-1].line,at,of:3,found:true,before:null,after:null,list:FOUND}});s.tell(ask().view,'form',{piece:1,blocks:[blocks.line('Induktion')]})};
 come(1);const nav=host.find('fvSide')[0],key=(k,n)=>nav.fire('keydown',{key:k,target:n});
 return {s,host,nav,ask,come,key,buttons:()=>nav.querySelectorAll('button'),now:()=>nav.querySelectorAll('button').findIndex(b=>b.attrs['aria-current']),over:()=>host.kids[0].classList.contains('fvSideOver')};
}
test('beside a mail stand the found ones, with sender and day, and the one that is shown is marked',()=>{
 const m=mailbox();assert.deepEqual(m.buttons().map(b=>b.kids.map(k=>k.textContent)),[['Spule','Ada, 3 February 2025'],['(no subject)','ida@x.example'],['Induktion','Bea, 1 February 2025']]);
 assert.equal(m.now(),0);m.buttons()[2].onclick();assert.equal(m.ask().line,40);m.come(3);assert.equal(m.now(),2);
});
test('over a mail its list goes away with a choice and with Escape',()=>{
 const m=mailbox(),open=m.host.find('fvWhere')[0];
 open.onclick();assert.equal(m.over(),true);m.key('Escape',m.buttons()[0]);assert.equal(m.over(),false);
 open.onclick();m.buttons()[1].onclick();assert.equal(m.over(),false);
});
test('the arrow keys show the next mail where the list stands beside it, and only move where it lies over it',()=>{
 for(const over of [false,true]){
  const m=mailbox();m.nav.offsetWidth=300;m.host.kids[0].offsetWidth=over?300:900;const asks=()=>m.s.sent.filter(a=>a.op==='open').length,before=asks();
  m.key('ArrowDown',m.buttons()[0]);assert.equal(Node.front,m.buttons()[1]);m.key('End',m.buttons()[1]);assert.equal(Node.front,m.buttons()[2]);
  m.s.rest();assert.equal(asks()-before,over?0:1);if(!over)assert.equal(m.ask().line,40);
 }
});
// An archive with these files; `each` says how many lines hold the word in each.
function archive(each,size=300,more={},on={}){
 const s=scene(),host=new Node('div'),v=s.c.FileView.open(host,{handle:'s:1',name:'a.zip',kind:'zip',words:['induktion']},on),id=s.sent.findLast(a=>a.op==='open').view,scroll=host.find('fvScroll')[0];
 flow(scroll);const files=each.map((_,i)=>'in/'+i+'.txt');s.tell(id,'opened',{text:'zip',pieces:1,cut:false,files,...more});
 s.tell(id,'form',{piece:1,blocks:each.flatMap((n,i)=>[['h',1,0,0,[[files[i],0]]],...lines(size,j=>j<n?'Induktion':'Zeile')])});
 const nav=host.find('fvSide')[0];return {s,v,host,scroll,y:n=>n.getBoundingClientRect().top,nav,buttons:()=>nav.querySelectorAll('button'),now:()=>nav.querySelectorAll('button').findIndex(b=>b.attrs['aria-current'])};
}
test('an archive says what it holds and where the words are, and leads to each of its files',()=>{
 const a=archive([0,2,1]);assert.equal(a.nav.querySelector('h2').textContent,'Files inside');
 assert.deepEqual(a.buttons().map(b=>b.kids.map(k=>k.textContent)),[['in/0.txt'],['in/1.txt','2 matches'],['in/2.txt','1 match']]);
 a.buttons()[2].onclick();const head=a.host.all().find(n=>n.name==='h1'&&n.textContent==='in/2.txt');assert.ok(Math.abs(a.y(head))<2,String(a.y(head)));
});
test('the list of an archive goes along with what is read',()=>{
 const a=archive([1,0,0]);assert.equal(a.now(),0);const head=n=>a.host.all().find(k=>k.name==='h1'&&k.textContent==='in/'+n+'.txt');
 a.buttons()[1].onclick();a.scroll.scrollTop+=40;a.scroll.fire('scroll');assert.equal(a.now(),1);assert.ok(head(1));
});
test('where not every match is known no file is said to have so many',()=>{
 assert.deepEqual(archive([6000,100],6000).buttons().map(b=>b.kids.length),[1,1]);
});
// A mail with these headings and, some time after its words, the names of its pictures.
function album(names,list){
 const s=scene(),host=new Node('div');s.c.FileView.open(host,{handle:'s:1',name:'a.eml',kind:'mail',words:[]},{});flow(host.find('fvScroll')[0]);
 const id=s.sent.findLast(a=>a.op==='open').view,head=n=>['h',1,0,0,[[n,0]]],image={width:40,height:30,png:'AA=='};
 s.tell(id,'opened',{text:'mail',pieces:1,cut:false,pictures:'inside'});s.tell(id,'form',{piece:1,blocks:[head('Boat'),blocks.line('Look'),...names.map(head)]});s.tell(id,'inside',{list});
 return {s,host,come:(page,ok=true)=>s.tell(id,'picture',{page,image:page&&ok?image:null}),asked:()=>s.sent.findLast(a=>a.op==='want')?.pages.map(p=>p.page),
  under:()=>host.find('fvBeside').map(f=>{const at=f.closest('.fvSlide');return [at?at.kids[0].textContent:null,f.textContent]})};
}
test('a picture of a mail stands under its own name, also where two are called alike',()=>{
 const m=album(['boat.jpg','boat.jpg'],[['boat.jpg',1],['boat.jpg (2)',1]]);assert.deepEqual(m.asked(),[1,2]);
 m.come(2);m.come(1);const [a,b]=m.host.find('fvSlide');assert.deepEqual([a,b].map(x=>x.find('fvBeside').length),[1,1]);
 assert.deepEqual([a,b].map(x=>x.all().find(n=>n.name==='img').alt),['boat.jpg','boat.jpg (2)']);
});
test('a picture that no heading names stands below the mail with its name',()=>{
 const m=album([],[['Boat',1],['jetty.jpg',1]]);m.come(1);m.come(2);assert.deepEqual(m.under(),[[null,'Boat'],[null,'jetty.jpg']]);
});
// A mail with these headings and, some time after its words, the names of its PDFs.
function papers(names,pdfs,file={},mail=null){
 const s=scene(),host=new Node('div'),said=[],v=s.c.FileView.open(host,{handle:'s:1',name:'a.eml',kind:'mail',words:['look'],...file},{leave:()=>said.push('left')});flow(host.find('fvScroll')[0]);
 const asks=()=>s.sent.filter(a=>a.op==='open'),id=asks().at(-1).view;
 s.tell(id,'opened',{text:file.kind||'mail',pieces:1,cut:false,pictures:'inside',mail});s.tell(id,'form',{piece:1,blocks:[['h',1,0,0,[['Papers',0]]],blocks.line('Look'),...names.map(n=>['h',1,0,0,[[n,0]]])]});s.tell(id,'inside',{list:[],pdfs});
 return {s,v,host,said,id,ask:()=>asks().at(-1),opens:()=>host.find('fvOpens'),over:()=>host.find('fvAttached')[0],root:v.element,
  key:(key,target,more={})=>{const ev={key,target,preventDefault(){},stopPropagation(){this.stopped=true},...more};for(let n=target;n&&!ev.stopped;n=n.up)for(const f of n.handlers.keydown||[]){f(ev);if(ev.stopped)break}return !!ev.stopped}};
}
test('each PDF of a mail has a button beside its own name, also where two are called alike',()=>{
 const m=papers(['lease.pdf','notes.docx','lease.pdf'],['lease.pdf','lease.pdf','inner.pdf']);
 assert.deepEqual(m.opens().map(b=>b.parentElement.textContent),['lease.pdfOpen','lease.pdfOpen','inner.pdfOpen']);
 const [,,,two]=m.host.all().filter(n=>n.name==='h1');assert.equal(two.find('fvOpens').length,1);
 for(const [i,b] of m.opens().entries()){b.onclick();const {pdf,handle,line}=m.ask();assert.deepEqual([pdf,handle,line],[i+1,'s:1',undefined])}
 assert.equal(m.host.find('fvAttached').length,1,'one at a time');
});
test('a file in an archive that needs its password says so under its name',()=>{
 const a=archive([0,0,0],0,{pictures:'inside'});a.s.tell(a.s.sent.findLast(x=>x.op==='open').view,'inside',{list:[],locked:['in/1.txt']});
 assert.deepEqual(a.host.find('fvCut').map(n=>n.parentElement.textContent),['in/1.txtLocked with a password']);
});
test('a PDF in a mailbox is asked for with its mail',()=>{
 const m=papers(['lease.pdf'],['lease.pdf'],{kind:'mbox',at:{line:40}},{line:40,print:'b2',at:2,of:3,list:[]});m.opens()[0].onclick();const {line,mail,pdf}=m.ask();assert.deepEqual([line,mail,pdf],[40,'b2',1]);
});
test('a PDF of a mail lies over its text, and one step leads back to its button',()=>{
 const m=papers(['lease.pdf'],['lease.pdf']),b=m.opens()[0],{open}=m.s.c.FileView;let closed=0;m.s.c.FileView.open=(...a)=>{const v=open(...a);return {...v,close(){closed++;v.close()}}};
 b.onclick();assert.ok(m.root.classList.contains('fvCovered'));
 assert.equal(m.over().querySelector('h3').textContent,'lease.pdf');m.over().querySelector('button').onclick();
 assert.equal(m.over(),undefined);assert.equal(Node.front,b);assert.ok(!m.root.classList.contains('fvCovered'));assert.deepEqual(m.said,[]);
 assert.equal(closed,1);assert.equal(m.v.back(),false);b.onclick();assert.equal(m.v.back(),true);
});
test('while a PDF of a mail is open the keys are not those of the mail',()=>{
 const m=papers(['lease.pdf'],['lease.pdf']);m.opens()[0].onclick();const field=m.root.find('fvBar')[0].querySelector('input');
 m.key('f',m.root,{ctrlKey:true});assert.equal(field.hidden,true);
});
test('words kept from a PDF of a mail are looked for in the mail, not on a page',()=>{
 const m=papers(['lease.pdf'],['lease.pdf']);let words=null;m.s.c.FileView.open=()=>({chosen:()=>words&&{words,page:3,line:null},focus(){},close(){}});
 m.opens()[0].onclick();assert.equal(m.v.chosen(),null);words='Lease';const c=m.v.chosen();assert.deepEqual([c.words,c.page,c.line],['Lease',null,null]);
});
test('a PDF of a mail goes before the mail is compared',()=>{
 const m=papers(['lease.pdf'],['lease.pdf']);m.opens()[0].onclick();m.v.pair({said(){},moved(){}});assert.equal(m.over(),undefined);
});
test('a picture that can’t be had says so under its name, also when nothing more comes',()=>{
 const m=album(['boat.jpg','jetty.jpg'],[['boat.jpg',1],['jetty.jpg',1]]);m.come(1,false);m.come(0);
 assert.deepEqual(m.under(),[['boat.jpg','Can’t be shown here'],['jetty.jpg','Can’t be shown here']]);
});
test('the bar of a file has a drawn sign for each act, which names its key on pointing, and the key does the same',()=>{
 const s=scene(),f=s.open({},{},Array(3).fill([600,800])),bar=f.host.find('fvBar')[0],signs=bar.kids.filter(b=>b.name==='button'),zoom=()=>f.v.state().zoom;f.page(1);
 for(const b of signs)assert.ok(b.querySelector('svg')&&b.textContent.length>2&&b.dataset.tip.startsWith(b.textContent),b.textContent);
 for(const [name,key] of [['Larger','+'],['Smaller','−']]){
  const b=signs.find(n=>n.textContent===name),was=zoom();assert.equal(b.dataset.tip,name+' (Ctrl + '+key+')');b.fire('click');const by=zoom();assert.notEqual(by,was);
  bar.up.fire('keydown',{key:'0',ctrlKey:true});s.draw();f.v.go({...f.v.state(),zoom:was});bar.up.fire('keydown',{key:key.replace('−','-'),ctrlKey:true});assert.equal(zoom(),by,name);
 }
});
test('a sign alone is looked for in the file as it is, and is said not to be there',()=>{
 const s=scene(),f=s.open({words:[]},{},many(3)),field=f.host.all().find(n=>n.name==='input'),bar=f.host.find('fvBar')[0],seen=()=>bar.children.filter(n=>!n.hidden&&/match/i.test(n.textContent)).map(n=>n.textContent);
 s.tell(f.id,'texts',{texts:[[1,'Bill of £ 40'],[2,'and £ 60 (net)'],[3,'']],done:true,all:true});
 const find=t=>{f.v.find();field.value=t;field.oninput();s.typed();s.rest();return seen()};
 assert.deepEqual(find('€'),['No match']);assert.deepEqual(find('zebra'),['No match']);
 assert.match(find('£')[0],/2/);assert.match(find('(')[0],/1 match/);assert.deepEqual(find('.*'),['No match']);assert.deepEqual(find(''),[]);
});
test('several words or a figure typed into the bar are looked for as they stand, over the ends of lines too',()=>{
 const s=scene(),f=s.open({words:[]},{},many(3)),field=f.host.all().find(n=>n.name==='input'),bar=f.host.find('fvBar')[0],seen=()=>bar.children.filter(n=>!n.hidden&&/match/i.test(n.textContent)).map(n=>n.textContent);
 s.tell(f.id,'texts',{texts:[[1,'Paid into the suspense\naccount: £3,509.68 of 68 in 3 parts, on page 509'],[2,'The suspense went into it. Paid 13,509.68 and 3,509.685'],[3,'“Into the Suspense” he said; it’s gone']],done:true,all:true});
 const find=t=>{f.v.find();field.value=t;field.oninput();s.typed();s.rest();return seen()[0]};
 assert.match(find('into the Suspense'),/2 matches/);assert.match(find('suspense account'),/1 match$/);assert.match(find('"into the suspense"'),/2 matches/);
 assert.match(find('3,509.68'),/1 match$/,'not every 3, 509 and 68, and not a longer number');assert.match(find('£3,509.68'),/1 match$/);assert.match(find("it's gone"),/1 match$/);
 assert.equal(find('account suspense'),'No match');assert.match(find('susp'),/3 matches/,'one word: its beginning is enough');
});
test('words that end in … in the dark bars keep the lower part of their letters',()=>{
 // The bar sets its lines as low as the letters are, and what is cut at the side is cut below too.
 for(const [sheet,sel] of [[css,'.fvBar .fvWhere'],[read('view/differ.css'),'.fvPair span']]){
  const rule=[...sheet.matchAll(/([^{}]*)\{([^{}]*)\}/g)].find(m=>m[1].trim()===sel&&m[2].includes('overflow:hidden'));
  assert.ok(rule,sel);assert.ok(Number(/line-height:([\d.]+)/.exec(rule[2])?.[1])>=1.3,sel);
 }
});
