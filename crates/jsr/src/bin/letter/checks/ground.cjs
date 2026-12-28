// The ground of a Space with its cards, in the little of a page that stands in for a window.
const vm=require('node:vm');
const {Node,page}=require('./dom.cjs');
const type={larger:false,far:1,calm:true};
// As high as its words need: a line for each thirty letters, or for each word where the card has no width yet; with larger type more, except where it is measured plain.
// A name by itself has a line for each fifteen letters, and larger ones from far.
Object.defineProperty(Node.prototype,'offsetHeight',{get(){return this.classList.contains('cardFace')?parseFloat(this.style.height)||0:this.classList.contains('cardName')?Math.ceil(this.textContent.length/15)*20*type.far:this.classList.contains('cardDay')?20*type.far:this.classList.contains('cardMore')?15:Math.round((44+Math.ceil(this.textContent.length/(this.closest('.spaceCard')?.style.width?30:6))*20)*(type.larger&&!this.closest('.plain')?1.15:1))+(parseFloat(this.querySelector('.cardFace')?.style.height)||0)}});
for(const [k,over] of [['clientHeight',0],['scrollHeight',4]])Object.defineProperty(Node.prototype,k,{get(){return this.classList.contains('cardName')?this.offsetHeight+over:this['_'+k]??0},set(v){this['_'+k]=v}});
Object.defineProperty(Node.prototype,'offsetWidth',{get(){return 300}});
const IDS=['work','results','spaceStage','canvasGround','canvasSurface','canvasWorld','canvasScale','canvasEmpty','canvasDock','canvasActs','canvasPlus','canvasMinus','canvasFit','canvasDrop','canvasSort'];
const shipped=require('./shipped.cjs'),shared=shipped.some('look/base.js','look/tips.js','look/parts.js','look/commands.js','look/item.js','look/move.js','look/made.js').map(shipped.read),cutout=shipped.read('view/cutout.js');
module.exports=scripts=>(pictures=true)=>{
 const {els,document}=page(IDS),views=[],did=[],on={},cover={l:0,t:0,r:0,b:56,covered:false},lies={list:null},ties={groups:[],links:[]};let files=[];type.larger=false;type.far=1;type.calm=true;
 els.canvasGround.append(els.canvasSurface,els.canvasDock,els.canvasActs,els.canvasEmpty);els.canvasSurface.append(els.canvasWorld);els.spaceStage.append(els.canvasGround);
 const window={addEventListener(k,f){(on[k]??=[]).push(f)},removeEventListener(k,f){on[k]=(on[k]||[]).filter(g=>g!==f)}};
 const FileView={shows:kind=>kind!=='zip',covers:()=>true,cover(box,file,on){const v={file,on,box,open:true,close(){v.open=false}};views.push(v);return v},open(box,file,on){const v={file,on,box,open:true,close(){v.open=false},cut(to){v.to=to},shot:()=>v.page===undefined?{page:file.cut.page,ratio:.7,w:100,h:70,image:new Node('img'),words:[],found:[],at:-1,box:null}:v.page};box.append(new Node('canvas'));views.push(v);return v}};
 const Space={lostNote:h=>new Node('p','lost '+h),check:h=>did.push(['check',h]),keep:wish=>did.push(['keep',wish])};
 let resized=null,rests=[];
 const c=vm.createContext({Guide:{here:()=>false},window,document,FileView,Space,Travel:{look:(node,box)=>({node,box})},innerWidth:900,innerHeight:700,matchMedia:()=>({matches:type.calm}),getSelection:()=>null,getComputedStyle:()=>({lineHeight:20*type.far+'px',paddingTop:'15px'}),ResizeObserver:class{constructor(f){resized=f}observe(){}},setTimeout:f=>rests.push(f),clearTimeout(n){if(n)rests[n-1]=()=>{}},queueMicrotask:f=>f(),performance:{now:()=>1000},requestAnimationFrame:f=>type.calm?f():1,cancelAnimationFrame(){},Math,Map,Set});
 vm.runInContext(shipped.words+shared[0],c);FileView.kit=vm.runInContext("({make,clamp:(x,a,b)=>Math.min(b,Math.max(a,x)),dots:()=>1,sheets:['xlsx','csv']})",c);
 for(const text of [cutout,...shared.slice(1),...scripts]){vm.runInContext(text,c);for(const n of ['Made','Cards','Surface','Ties'])if(window[n])c[n]=window[n]}
 Object.defineProperty(vm.runInContext('look',c),'larger',{get:()=>type.larger});
 const Surface=window.Surface;
 const bared=[],say=name=>(...a)=>did.push([name,...a]);
 Surface.init({icon:()=>new Node('svg'),face:say('face'),view:say('view'),first:h=>({id:'original',name:'Open original',run:()=>did.push(['original',h])}),on:()=>true,pictures:()=>pictures,open:say('open'),out:say('out'),moved:say('moved'),menu:say('menu'),copy:say('copy'),bareGround:()=>{bared.push(1)},elsewhere:say('elsewhere'),both:list=>list.join()==='s:a,s:b'?()=>did.push(['compare']):null,room:()=>cover,list:()=>lies.list,bare:x=>x<850,file:h=>files.find(f=>f.handle===h)});
 // What waits for a moment of rest.
 const calm=()=>{for(let i=0;i<4;i++){const now=rests;rests=now.map(()=>()=>{});now.forEach(f=>f())}rests=[]};
 const draw=(all,open=[])=>{files=all;Surface.draw({space:1,open,files,groups:ties.groups,links:ties.links,labels:new Map(files.map(f=>[f,{name:f.name||'File',more:''}]))});calm()};
 const all=(k,e)=>{for(const f of [...on[k]||[]])f({key:'',preventDefault(){},stopImmediatePropagation(){},...e})};
 const card=h=>els.canvasWorld.children.find(n=>n.dataset.handle==='s:'+h),grip=h=>card(h).querySelector('.spaceGrip');
 const hand={button:0,buttons:1,pointerId:1,pointerType:'mouse'};
 const zoom=()=>parseFloat(els.canvasScale.textContent)/100;
 const room=(w,h)=>{Object.assign(els.canvasSurface,{clientWidth:w,clientHeight:h});resized();calm()};
 const push=(target,from,to,more={})=>{els.canvasSurface.fire('pointerdown',{...hand,target,clientX:from[0],clientY:from[1],...more});
  if(to)els.canvasSurface.fire('pointermove',{...hand,target,clientX:to[0],clientY:to[1],...more});
  all('pointerup',{...hand,target,clientX:(to||from)[0],clientY:(to||from)[1],...more});calm()};
 // A file opens over the right part of the ground, or the last one closes.
 const cut=(r,handle)=>{cover.r=r;Surface.beside(handle);calm()};
 // The hand at the corner of a card, by so much on the screen.
 const pull=(h,dx,dy,more={})=>push(card(h).querySelector('.cardCorner'),[300,236],[300+dx,236+dy],more);
 return {context:c,bared,moves:on=>{type.calm=!on},type,ties,pull,lies,window,cover,cut,Surface,els,views,did,draw,all,card,grip,hand,document,zoom,room,push,calm,said:()=>JSON.parse(JSON.stringify(did)),live:()=>views.filter(v=>v.open).map(v=>v.file.name),picked:()=>[...Surface.picked()]};
};
