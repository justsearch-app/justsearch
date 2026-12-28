// The whole shipped window with a small stand-in for its page. No browser or test dependency.
// `require('./scene.cjs')(plants)` gives a test file its scene and plants the fault that JSR_LETTER_PLANT names.
// Owner: shared.
'use strict';
const assert=require('node:assert/strict'),vm=require('node:vm');
const shipped=require('./shipped.cjs');
// given: the words of a file that a test puts in place of the shipped ones.
module.exports=(plants,given={})=>{
const changed={...given};
if(process.env.JSR_LETTER_PLANT){
 const [before,after,file]=plants[process.env.JSR_LETTER_PLANT]||[];
 assert.ok(before&&shipped.read(file).split(before).length===2,'known, unique control mutation');
 changed[file]=shipped.read(file).replace(before,after);
}
// A shipped file as the test sees it: with the planted fault, if one is planted there.
const text=f=>changed[f]??shipped.read(f),html=text('index.html');
// The views of single kinds have their own tests; without them a row shows its words, which is what the tests here read.
const KINDS=/^view\/(text|slide|sheet|paper)/;
const loaded=shipped.scripts.filter(f=>!KINDS.test(f)).map(f=>new vm.Script(text(f),{filename:f}));
class Node {
 constructor(name='#text',value=''){Object.assign(this,{name,value,kids:[],attrs:{},handlers:{},dataset:{},hidden:false,className:'',
   clientHeight:600,scrollTop:0,options:[],offsetHeight:0,offsetWidth:0,offsetTop:0});
  this.style={setProperty(k,v){this[k]=v}};
  const names=()=>this.className.split(/\s+/).filter(Boolean),put=v=>{this.className=[...new Set(v)].join(' ')};
  this.classList={contains:c=>names().includes(c),add:(...c)=>put([...names(),...c]),remove:(...c)=>put(names().filter(n=>!c.includes(n))),
   toggle:(c,on=!names().includes(c))=>{put(on?[...names(),c]:names().filter(n=>n!==c));return on}}}
 get children(){return this.kids} get childElementCount(){return this.kids.length} get firstChild(){return this.kids[0]}
 get firstElementChild(){return this.kids.find(n=>n.name!=='#text')} get lastElementChild(){return this.kids.findLast(n=>n.name!=='#text')}
 get childNodes(){return this.kids} get parentElement(){return this.up}
 get textContent(){return this.name==='#text'?this.value:this.kids.map(k=>k.textContent).join('')}
 set textContent(v){this.kids=v===''?[]:[new Node('#text',String(v))]}
 get selectedOptions(){return []} get selectedIndex(){return 0}
 append(...v){for(const k of v)this.kids.push(...(k instanceof Node?k.name==='#fragment'?k.kids:[k]:[new Node('#text',String(k))]));this.own()}
 // Rows are replaced and taken away again; everything else keeps the simple stand-in above.
 own(){for(const k of this.kids)Object.defineProperty(k,'up',{value:this,writable:true,configurable:true})}
 prepend(...v){this.kids.unshift(...v)} before(){} remove(){const i=/^(div|section|body)$/.test(this.up?.name)?this.up.kids.indexOf(this):-1;if(i>=0)this.up.kids.splice(i,1)}
 replaceWith(v){const i=this.up?this.up.kids.indexOf(this):-1;if(i>=0){this.up.kids.splice(i,1,v);this.up.own()}}
 replaceChildren(...v){this.kids=[];this.append(...v)} insertBefore(v){this.kids.push(v);this.own()} getAttribute(k){return this.attrs[k]??null}
 addEventListener(k,f){(this.handlers[k]??=[]).push(f)} removeEventListener(k,f){this.handlers[k]=(this.handlers[k]||[]).filter(g=>g!==f)} setAttribute(k,v){this.attrs[k]=String(v)} removeAttribute(k){delete this.attrs[k]}
 click(){for(const f of this.handlers.click||[])f({target:this,stopPropagation(){},preventDefault(){}})}
 all(){return this.kids.flatMap(k=>[k,...k.all()])}
 querySelector(q){return this.querySelectorAll(q)[0]||null}
 querySelectorAll(q){const any=q.split(',');return this.all().filter(n=>any.some(q=>q[0]==='.'?n.classList.contains(q.slice(1)):n.name===q))}
 getBoundingClientRect(){return {top:0,bottom:60,left:0,right:600,height:60}}
 closest(){return null} contains(){return false} focus(){} select(){} setSelectionRange(){} scrollBy(){} showModal(){this.open=true} close(){this.open=false}
}
// `before` is said ahead of the first state, and `told` stands in it.
function scene({wide=1200,before=[],told={}}={}){
 const els=Object.fromEntries(Array.from(html.matchAll(/\bid="([^"]+)"/g),m=>[m[1],new Node('div')]));
 const input=new Node('input'),document=new Node('document'),sent=[],clock={now:1000};
 Object.assign(document,{body:new Node('body'),documentElement:new Node('html'),getElementById:id=>els[id],createElement:n=>new Node(n),createElementNS:(_,n)=>new Node(n),
  createDocumentFragment:()=>new Node('#fragment'),createTextNode:t=>new Node('#text',String(t)),querySelector:q=>q==='.search input'?input:null});
 const window={ipc:{postMessage:t=>sent.push(JSON.parse(t))},addEventListener(k,f){(window.on??={})[k]=[...(window.on[k]||[]),f]},removeEventListener(k,f){window.on[k]=window.on[k].filter(g=>g!==f)},letterNativeBoot:true,
  matchMedia:()=>({matches:false,addEventListener(){}})};
 const c=vm.createContext({window,document,console,Date,Intl,TextEncoder,TextDecoder,performance:clock,innerWidth:wide,innerHeight:800,Element:Node,
  performance:{now:()=>clock.now},matchMedia:()=>({addEventListener(){}}),ResizeObserver:class{constructor(f){this.f=f}observe(n){(window.sized??=[]).push([n,this.f])}unobserve(){}disconnect(){}},
  setTimeout:()=>0,clearTimeout(){},clearInterval(){},setInterval:(f,ms)=>{window.every=[...(window.every||[]),[f,ms]];return 0},requestAnimationFrame(){},cancelAnimationFrame(){}});
 // As the window does: all of them, in the order of the page.
 for(const script of loaded){script.runInContext(c);for(const name in window)if(/^[A-Z]/.test(name))c[name]=window[name]} // In a page every window property is also a global.
 const status={kind:'state',scope:'s',revision:'1',folders:[{folder:0,name:'/h/Docs',look:'complete',omitted:[]}],look:{appearance:'system',larger:false,previews:true},
  index:{found:'ok',commit:3,number:1},files:{listed:9,waiting:{reading:0,recognition:0}},work:'on',last:{reason:'done'},busy:false,pending:false,global:[],...told};
 window.letter({kind:'session',after:0,resumed:false});for(const m of before)window.letter(m);window.letter(status);
 let id=0;
 const answer=(hits,more={})=>window.letter({kind:'answer',id:vm.runInContext('list.id',c),data:{hits,from:0,at:'a',next:hits.length,more:false,total:hits.length,locations:hits.length,names_searched:true,content:{mode:'words'},...more}});
 const ask=q=>{input.value=q;vm.runInContext('ask(false,0)',c)};
 const row=(full,more={})=>{const at=full.lastIndexOf('/');return {ticket:'t'+id,ranks:{},lines:[],sources:[],found_by:'words',kind:'text',changed:'2025-03-02T10:00:00Z',
  file:{name:full.slice(at+1),full,parent:full.slice(0,at),identity:'i'+id++,version:'v',opens:true},...more}};
 // A key as the search field gets it: at the end of the typed words, unless the caret is elsewhere.
 const key=(name,more={})=>{input.selectionStart=input.selectionEnd=more.caret??input.value.length;for(const f of window.on.keydown)f({key:name,target:input,preventDefault(){},stopPropagation(){},...more})};
 // The page's own clock moves on by its shortest step, and no status comes.
 const turn=()=>window.every.filter(e=>e[1]===2000).forEach(e=>e[0]());
 return {els,sent,clock,window,status,turn,ask,answer,row,key,input,run:t=>vm.runInContext(t,c),
  rows:()=>els.results.querySelectorAll('.row').map(n=>({name:n.querySelector('.topic'),lead:n.querySelector('.lead').textContent,aside:n.querySelector('.apart')?.textContent??null,
   tip:n.querySelector('.topic').dataset.tip,sign:n.querySelector('.state')?.dataset.tip??null,said:n.attrs['aria-label']})),
  // The buttons of the chosen result: on its row.
  tools:()=>vm.runInContext('rowTools',c),
  // The name of the result that was last asked for large, if any was.
  large:()=>{const ticket=sent.findLast(m=>m.kind==='space'&&m.action.op==='show')?.action.ticket;return vm.runInContext('list.rows',c).find(r=>r.ticket===ticket)?.file.name??null}};
}
// What a line says, with what it says on pointing (its tooltip, also its accessible description).
const tipOf=n=>n?.dataset?.tip||'';
const unread=(outcome,recognition={waiting:0,failed:0},text=null)=>({opening:{outcome,recognition,text}});
// How the results stand: images in one line on top, a few large rows below.
const photo=(s,name)=>s.row('/h/Fotos/'+name+'.jpg',{kind:'picture'}),paper=(s,name)=>s.row('/h/Akten/'+name+'.txt');
// A letter says what stands at each place of the engine's order: P a photo, T a text.
const mixed=(s,order)=>Array.from(order,(c,i)=>(c==='P'?photo:paper)(s,c+i));
const nowFrames=(s,f)=>{s.run('requestAnimationFrame=f=>{f();return 0}');try{f()}finally{s.run('requestAnimationFrame=()=>0')}};
const homeSpace=(files=[])=>({kind:'spaces',current:1,trouble:null,files,spaces:[{id:1,name:'Home'}]});
const keptFile=(identity,more={})=>({handle:'s:1',identity,name:'Kept.pdf',parent:'/h',full:'/h/Kept.pdf',canOpen:true,type:'pdf',state:'same',space:1,spot:{x:0,y:0,w:300,h:330},view:null,...more});
// The window as a whole: the bar, what opens out of it, the open file, and what stays.
const paperRow=(s,name,more={})=>s.row('/h/'+name,{kind:'pdf',lines:[{line:9,text:'Hafen',sourceJump:'j',matchedByte:0}],sources:[{jump:'j',line:9,page:3}],...more});
const later=s=>{s.run('globalThis.waits=[];globalThis.setTimeout=(f,ms)=>waits.push({f,ms});globalThis.clearTimeout=i=>{if(i)waits[i-1]=null}');
 return ms=>s.run('for(const w of waits.splice(0))if(w){if(w.ms<='+ms+')w.f();else waits.push(w)}')};
const NONE={closest:()=>null};
// A window with a bar as high as in the real one, and a page to press on.
const laid=(more={},files=[keptFile('x')])=>{
 const s=scene(more);s.els.findTop.offsetHeight=46;s.els.clueDrawer.hidden=true;if(files)s.window.letter(homeSpace(files));
 const document=s.run('document'),tell=(k,e)=>{for(const f of document.handlers[k]||[])f({preventDefault(){},...e})},off=[];
 s.window.removeEventListener=(k,f)=>{off.push(k);s.window.on[k]=s.window.on[k].filter(g=>g!==f)};
 // From one place to another on a thing that can be carried.
 const pull=(n,from,to,target=null)=>{n.setPointerCapture=()=>{};const t=target||Object.assign(s.run("document.createElement('i')"),{closest:()=>null}),e=(x,y)=>({button:0,pointerId:1,clientX:x,clientY:y,target:t});
  for(const f of n.handlers.pointerdown)f(e(...from));if(to)for(const f of [...s.window.on.pointermove])f(e(...to));for(const f of [...s.window.on.pointerup])f(e(...(to||from)))};
 const rect=n=>{const [x,y,w,h]=['left','top','width','height'].map(k=>parseFloat(n.style[k]));return {x,y,w,h}};
 const press=()=>tell('pointerdown',{target:Object.assign(s.run("document.createElement('i')"),NONE)});
 return Object.assign(s,{pull,rect,press,tell,bar:()=>rect(s.els.find),pane:(i=0)=>rect(s.els.spaceBody.children[i]),c:s.els.work.classList,places:()=>s.sent.filter(m=>m.kind==='place').map(m=>m.place)});
};
const inside=(b,W,H)=>b.x>=0&&b.y>=0&&b.x+b.w<=W+.01&&b.y+b.h<=H+.01;
// A drag to the Space against what refreshes the list behind it, its tips and its words.
const pressTile=(s,i,id)=>{
 const n=s.run('list').mounted.get(i);
 for(const f of n.handlers.pointerdown)f({button:0,pointerType:'mouse',pointerId:id,clientX:5,clientY:5,target:n,preventDefault(){}});
 for(const f of [...s.window.on.pointermove])f({pointerId:id,buttons:1,clientX:900,clientY:300});
 return ()=>{for(const f of s.window.on.pointerup)f({pointerId:id,button:0,clientX:900,clientY:300})};
};
const openSpace=s=>{s.window.letter({kind:'spaces',current:1,trouble:null,files:[],spaces:[{id:1,name:'Home'}]})};
return {scene,html,text,Node,tipOf,unread,photo,paper,mixed,nowFrames,homeSpace,keptFile,paperRow,later,NONE,laid,inside,pressTile,openSpace};
};
