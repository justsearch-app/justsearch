// Drawing on the pages of files and on the ground of a Space: what a stroke becomes, where it belongs, and what the
// native side is told. How it feels in the hand is looked at in the window.
const assert=require('node:assert/strict');
const vm=require('node:vm');
const test=require('node:test');
const {Node,page}=require('./dom.cjs');
const {base}=require('./scripts.cjs');
const {read,words}=require('./shipped.cjs');
const text=Object.fromEntries(['look/shapes.js','look/ink.js','look/strokes.js','look/draw.js','look/commands.js'].map(f=>[f,read(f)]));
const plants={
 'draw-writing-made-clean':['shapes','fits.miss>=.045||',''],
 'draw-star-as-a-triangle':['shapes','||far>=D*.14',''],
 'draw-boxes-as-ovals':['shapes',"['rect',box(p)],",''],
 'draw-thinned-too-far':['shapes','if(d>far){far=d;at=i}','if(d>far&&d>by*9){far=d;at=i}'],
 'draw-turned-the-other-way':['ink',"'matrix(0 1 -1 0 '+h+' 0)'","'matrix(0 -1 1 0 0 '+PAGE+')'"],
 'draw-note-runs-over-the-page':['draw','p[0]-Math.min(Math.max(0,least-room)*r.k,Math.max(0,p[0]-r.x))','p[0]'],
 'draw-long-word-runs-on':['ink','if(line&&width(line+c)>most)','if(false)'],
 'draw-numbers-begin-anew':['strokes','last=Math.max(last+1,','last=Math.max((next.n=(next.n||0)+1)>400?0:last+1,'],
 'draw-message-too-long':['strokes','PIECE=48e3','PIECE=48e6'],
 'draw-pieces-as-many-steps':['strokes','more:act||i>0','more:act'],
 'draw-older-news-counts':['strokes','return again===turn;\n','return again===turn||!again;\n'],
 'draw-refused-stays-in-sight':['strokes','const refused=()=>{again=turn}','const refused=()=>{}'],
 'draw-refused-asked-without-end':['strokes','&&asked!==turn',''],
 'draw-refused-takes-the-next-one':['strokes','return again===turn;','return again>0;'],
 'draw-held-stroke-untold':['draw','n.told=Shelf.typing(n.wish);','return;'],
 'draw-dropped-and-kept':['draw','function drops(){const n=act;clear();n.told?.(null)}','function drops(){clear()}'],
 'draw-older-news-not-asked-again':['strokes',"asked=turn;say({op:'list'})",''],
 'draw-on-a-file-not-kept-lost':['strokes','if(on.f&&on.f.space==null){if(!Space','if(false){if(!Space'],
 'draw-typed-on-a-file-not-kept-lost':['strokes','return one=>on.f&&on.f.space==null?','return one=>false?'],
 'draw-clean-at-once':['draw','[first,...(shape?[make(shape.kind,shape.pts)]:[])]','[shape?make(shape.kind,shape.pts):first]'],
 'draw-never-clean':['draw','if(act?.draws&&!act.shape&&!act.straight)clean()',''],
 'draw-clean-too-soon':['draw','HOLD=430','HOLD=200'],
 'draw-wheel-scrolls-too':['draw','if(act?.draws)widen(by);','if(act?.draws){widen(by);return}'],
 'draw-wheel-for-all':['draw',"n.w=clamp(n.w*Math.exp(-clamp(by,-150,150)*.0016),lo,hi);","n.w=clamp(n.w*Math.exp(-clamp(by,-150,150)*.0016),lo,hi);SIZE.pen[thick]=n.w;"],
 'draw-escape-keeps-it':['draw','if(call())return;if(edit)','if(act?.draws){let_go();return}if(call())return;if(edit)'],
 'draw-second-finger-keeps-it':['draw','if(fingers.size===2){call();','if(fingers.size===2){let_go();'],
 'draw-lost-with-the-focus':['draw','fingers.clear();let_go()','fingers.clear();call()'],
 'draw-on-the-first-page-it-meets':['draw','sort((a,b)=>b.n-a.n)[0]','sort((a,b)=>a.n-b.n)[0]'],
 'draw-mostly-beside-the-card':['draw','best?.n>MOSTLY?','best?.n>0?'],
 'draw-place-of-a-turned-page':['draw','r.turn===1?[v,r.H-u]','r.turn===1?[r.H-v,u]'],
 'draw-words-not-followed':['draw','const line=light&&!shape&&along(at,r,raw)','const line=null'],
 'draw-rubbed-in-many-steps':['draw','for(let t;(t=touched(q,8));more=true)','for(let t;(t=touched(q,8));)'],
 'draw-rubber-jumps':['draw','Math.ceil(dist(at,q)/6)','1'],
 'draw-moves-one-letter':['draw','o===one||one.word&&o.word===one.word','o===one'],
 'draw-moved-off-its-page':['draw','r.ground?[dx,dy]:','true?[dx,dy]:'],
 'draw-moved-and-lost':['draw','cancel(){back();act=null;stand()}};\n }\n function size','cancel(){Strokes.change(at,ids,[]);back();act=null;stand()}};\n }\n function size'],
 'draw-typed-word-lost':['draw','if(one&&!Ink.same(one,was))Strokes.change(at,[],[one]);','if(false);'],
 'draw-empty-text-kept':['draw','return text.trim()?','return true?'],
 'draw-half-typed-untold':['draw','edit.tell(said?said:null)','edit.tell(said&&at.f?said:null)'],
 'draw-letters-search':['draw',"stop(e);if(to&&!e.repeat)take(to)","if(to&&!e.repeat)take(to)"],
 'draw-keys-dead-after-a-stroke':['draw',"&&(type!=='click'||e.detail)",''],
 'draw-hand-beside-the-pen':['draw',"&&penned&&tool!=='text'","&&false&&tool!=='text'"],
 'draw-loose-drawing-stuck':['draw','if(!on){loose(e);return}','if(!on)return;'],
 'draw-loose-under-a-card':['draw',".closest('.spaceCard,header",".closest('header"],
 'draw-unseen-and-touched':['draw','if(hidden||e.button','if(e.button'],
 'draw-keyboard-left-behind':['draw','if(held)back()',''],
 'draw-looks-in-all-files':['draw',"if(find){",'if(false){'],
 'draw-keys-not-for-the-file':['draw','focus(opened(p)||null)','focus(null)'],
 'draw-pressed-twice-undoes':['draw','if(twice(e))return;',''],
 'draw-pressed-twice-ends-it':['draw','if(!twice(e))turn(false)','turn(false)'],
 'draw-over-what-plays':['draw','FileView.hush?.();',''],
 'draw-ended-twice-presses-on':['draw','if(!on&&twice(e)){','if(false){'],
 'draw-nothing-and-silent':['draw','told=f;S.host.tell(','told=f;void('],
 'draw-on-every-file':['draw','&&KINDS.includes(f.type)',"&&f.type!=='docx'"],
};
const fault=process.env.JSR_DRAW_PLANT;
if(fault){const [f,a,b]=plants[fault]||assert.fail('unknown fault '+fault),file='look/'+f+'.js';assert.equal(text[file].split(a).length,2,fault);text[file]=text[file].replace(a,()=>b)}

// As far as this side asks for it: #id, .class, [name] and [name=value], one inside the other.
const one=(n,q)=>(q.match(/[#.]?[\w-]+|\[[^\]]+\]/gu)||[]).every(p=>{
 if(p[0]==='#')return n.id===p.slice(1);if(p[0]==='.')return n.classList.contains(p.slice(1));
 if(p[0]!=='[')return n.name===p;const [,k,,v]=p.match(/^\[([\w-]+)(="?([^"\]]*)"?)?\]$/u),has=k.startsWith('data-')?n.dataset[k.slice(5)]:n.attrs[k]??n[k];return v===undefined?has!==undefined:String(has)===v;
});
Node.prototype.matches=function(q){return q.split(',').some(s=>{const [last,...up]=s.trim().split(/\s+/u).reverse();if(!one(this,last))return false;let n=this.up;return up.every(u=>{while(n&&!one(n,u))n=n.up;const is=!!n;n=n?.up;return is})})};
Object.defineProperties(Node.prototype,{firstChild:{get(){return this.kids[0]||null}},lastChild:{get(){return this.kids.at(-1)||null}},scrollHeight:{get(){return 20}}});

const LIES={x:0,y:0,z:1};
// A page 1000 wide and 1400 high, so that a point of the window is ten of its measure.
const paper=(x,y,more={})=>({page:1,x,y,w:1000,h:1400,turn:0,ratio:1.4,words:[],...more});
function room({cards=[],shown=[]}={}){
 let now=0;const timers=[],sent=[],news=[],on={},ids=['canvasShell','canvasSurface','drawOver','drawLive','drawSel','drawBar','canvasInk','canvasDraw','canvasDock','work','spaceBody'];
 const {els,document,root}=page(ids);for(const id of ids)els[id].id=id;els.canvasShell.append(els.canvasSurface,els.drawOver,els.drawBar,els.canvasDraw,els.canvasInk);els.drawOver.append(els.drawLive,els.drawSel);
 const files=new Map(),S={current:1,host:{field(){els.fielded=(els.fielded||0)+1}},shown:shown.map(f=>f.handle)};
 for(const f of [...cards,...shown]){
  files.set(f.handle,f);if(!f.sheet)continue;
  f.v={sheet:n=>f.sheet.page===n?f.sheet:null,under:(x,y)=>x>=f.sheet.x&&y>=f.sheet.y&&x<f.sheet.x+f.sheet.w&&y<f.sheet.y+f.sheet.h?1:0,strokes(){},push(){f.pushed=(f.pushed||0)+1},pinch(){}};
 }
 for(const f of shown){f.pane=new Node('div');f.head=new Node('div');f.body=new Node('div');f.body.className='fvScroll';f.pane.append(f.body);els.canvasShell.append(f.pane);const b=f.sheet;for(const n of [f.pane,f.body])n.getBoundingClientRect=()=>({left:b.x-50,top:b.y-50,right:b.x+b.w+50,bottom:b.y+b.h+50,width:b.w+100,height:b.h+100})}
 const window={addEventListener:(k,f)=>(on[k]??=[]).push(f)},pushes=[],undone=[],hushed=[];
 const c={window,document,console,Element:Node,Node,Map,Set,WeakMap,performance:{now:()=>now},requestAnimationFrame:f=>timers.push({at:now+16,f}),setTimeout:(f,ms=0)=>timers.push({at:now+ms,f}),clearTimeout:id=>{if(id)timers[id-1]=null},
  navigator:{},matchMedia:()=>({matches:false}),getComputedStyle:()=>({backgroundColor:'red',color:'black'}),encodeURIComponent,panel:{open:false},input:new Node('input'),announce(){},
  make:(name,cls,value)=>{const n=new Node(name);if(cls)n.className=cls;if(value!=null)n.textContent=value;return n},svg:(name,set)=>{const n=new Node(name);for(const k in set)n.setAttribute(k,set[k]);return n},$:id=>els[id]||root.all().find(n=>n.id===id)||null,
  clamp:(n,a,b)=>Math.max(a,Math.min(b,n)),icon:kind=>new Node('svg'),explainOn(){},sign:(kind,name,tip,run)=>{const b=new Node('button');b.append(new Node('svg'),new Node('span',name));b.addEventListener('click',run);return b},
  button:(label,run,cls)=>{const b=new Node('button',label);b.className=cls||'';b.addEventListener('click',run);return b},
  Move:{calm:()=>true,often:f=>f},Float:{use(){},used:()=>false},Layout:{fold(){}},FileView:{hush:()=>hushed.push(1)},Escape:{add:f=>{c.escape=f;return()=>c.escape=null}},Files:{dressHead(){}},Shelf:{S,files,open:()=>true,nameOf:()=>'Home',say:m=>sent.push(m),typing:wish=>said=>c.typing=said?wish(said):null},
  Surface:{ground:()=>LIES,sheet:h=>cards.find(f=>f.handle===h)?.card||null,under:(x,y)=>{const f=cards.find(({card:b})=>b&&x>=b.x&&y>=b.y&&x<b.x+b.w&&y<b.y+b.h);return f?{handle:f.handle,page:1}:null},stands:()=>true,unpick(){},inked(){},push:(...d)=>pushes.push(d),pinch(){},free:()=>({x:5,y:6})},
  Space:{did:m=>sent.push(m),keepFile:(f,_,__,more)=>{if(f.full)return false;sent.push({op:'many',actions:[{op:'keep',handle:f.handle},...more]});f.space=S.current;return true},offer:(said,back)=>news.push([said,back]),turnBack:()=>undone.push(1)}};
 vm.createContext(c);vm.runInContext(words,c);for(const [f,js] of Object.entries(text))vm.runInContext(js.replace(/^window\.(\w+)=/mu,'var $1=window.$1='),c,{filename:f});
 c.window.Draw.init();
 const tick=ms=>{const end=now+ms;for(;;){const next=timers.filter(t=>t&&t.at<=end).sort((a,b)=>a.at-b.at)[0];if(!next)break;timers[timers.indexOf(next)]=null;now=Math.max(now,next.at);next.f()}now=end};
 const event=(x,y,more)=>{const e={clientX:x,clientY:y,pointerId:1,pointerType:'mouse',button:0,buttons:1,detail:1,shiftKey:false,ctrlKey:false,target:els.canvasSurface,stopped:false,preventDefault(){this.prevented=true},stopPropagation(){this.stopped=true},stopImmediatePropagation(){this.stopped=true},...more};
  if(!more?.target){const f=shown.find(f=>{const b=f.pane.getBoundingClientRect();return x>=b.left&&x<b.right&&y>=b.top&&y<b.bottom});if(f)e.target=f.body}return e};
 const shell=(k,e)=>{for(const f of els.canvasShell.on[k]||[])f(e);return e};
 const down=(x,y,more)=>{return shell('pointerdown',event(x,y,more))};
 const go=(k,e)=>{for(const f of on[k]||[])f(e);return e},move=(x,y,more)=>go('pointermove',event(x,y,more)),up=(x,y,more)=>go('pointerup',event(x,y,{...more,buttons:0})),press=(key,more)=>go('keydown',event(0,0,{key,code:key.length===1?'Key'+key.toUpperCase():key,...more}));
 const stroke=(P,{hold=0,shift=false,meanwhile,...more}={})=>{down(...P[0],{shiftKey:shift,...more});for(const p of P.slice(1)){tick(8);move(...p,{shiftKey:shift,...more})}if(hold)tick(hold);meanwhile?.();up(...P.at(-1),{shiftKey:shift,...more})};
 return {c,els,S,files,sent,news,undone,hushed,pushes,tick,shell,down,move,up,press,stroke,event,go,on:to=>c.window.Draw.turn(to??true),tool:k=>press(k),ground:()=>c.window.Strokes.list({space:1}),of:f=>c.window.Strokes.list({f,page:1}),Shapes:vm.runInContext('Shapes',c),Ink:c.window.Ink,Strokes:c.window.Strokes,Draw:c.window.Draw};
}
const plain=v=>JSON.parse(JSON.stringify(v));
const file=(n,more={})=>({handle:'s:'+n,type:'pdf',space:1,strokes:[],...more});
// A hand that is not steady, the same each time.
function hand(seed=7,shake=1.5){let s=seed;const r=()=>{s=(s*48271)%2147483647;return s/2147483647-.5};return (P,n=48)=>Array.from({length:n},(_,i)=>{const t=i/(n-1)*(P.length-1),k=Math.min(P.length-2,Math.floor(t)),f=t-k;return [0,1].map(j=>P[k][j]+(P[k+1][j]-P[k][j])*f+r()*2*shake)})}
const ring=(x,y,r,q,n=40)=>Array.from({length:n},(_,i)=>[x+Math.cos(i/(n-1)*6.2)*r,y+Math.sin(i/(n-1)*6.2)*q]);
const straight=[[100,100],[300,160]];

test('a shaky line, arrow, oval, box, triangle and curve become what they were meant to be',()=>{
 const {Shapes}=room(),shapes={line:[[0,0],[200,90]],arrow:[[0,0],[200,0],[165,-25]],rect:[[0,0],[180,0],[180,100],[0,100],[0,2]],tri:[[100,0],[200,160],[0,160],[98,4]],oval:ring(0,0,100,60)};
 for(let seed=1;seed<30;seed++)for(const [kind,P] of Object.entries(shapes))assert.equal(Shapes.meant(hand(seed*911)(P))?.kind,kind,kind+' '+seed);
 assert.equal(Shapes.meant(hand(5)(Array.from({length:30},(_,i)=>[i*7,60*Math.sin(i/29*Math.PI)])))?.kind,'curve');
});
test('writing and scribbling stay as they were drawn',()=>{
 const {Shapes}=room(),wave=Array.from({length:60},(_,i)=>[i*3,20*Math.sin(i*.9)]),eight=Array.from({length:60},(_,i)=>[50*Math.sin(i/59*6.28),40*Math.sin(i/59*12.56)]);
 const loops=Array.from({length:70},(_,i)=>[i*2.2+18*Math.cos(i*.6),18*Math.sin(i*.6)]),heart=Array.from({length:60},(_,i)=>{const t=i/59*6.28;return [64*Math.sin(t)**3,-52*Math.cos(t)+20*Math.cos(2*t)+8*Math.cos(3*t)]}),moon=[...ring(0,0,60,60).slice(0,30),...ring(28,0,44,52).slice(3,27).reverse()],house=[[0,100],[0,40],[50,0],[100,40],[100,100],[60,100],[60,60],[40,60],[40,100],[2,100]];
 for(const [name,P] of Object.entries({wave,eight,loops,heart,moon,house}))assert.equal(Shapes.meant(hand(3,1)(P,70)),null,name);
});
test('what comes close to a shape as a whole, but not everywhere, stays as it was drawn',()=>{
 const {Shapes}=room(),star=[0,2,4,1,3,0].map(k=>[60*Math.sin(k*1.2566),-60*Math.cos(k*1.2566)]);for(let seed=1;seed<20;seed++)assert.equal(Shapes.meant(hand(seed*77)(star,70)),null,String(seed));
});
test('a long stroke is told in few points, and none of it moves',()=>{
 const {Shapes}=room(),P=hand(9,.4)(ring(0,0,300,200,200),3000).map(p=>[...p,1]),few=Shapes.thin(P,.6,5,1500);
 assert.ok(few.length<1500&&few.length>20,String(few.length));for(const p of P)assert.ok(Shapes.away(p,few)<=.61);
});
test('what is drawn stands on a turned page where it was drawn, for the eye and for the hand',()=>{
 // The same point of the window on a page that lies in each of the four ways, and back over the layer that shows it.
 for(let turn=0;turn<4;turn++){
  const f=file(1,{sheet:paper(100,0,{w:turn%2?1400:1000,h:turn%2?1000:1400,turn})}),r=room({shown:[f]});r.on();r.stroke([[300,200],[500,200]],{shift:true});
  const [d]=r.of(f),spots=[[d.at[0],d.at[1]],[d.at[2],d.at[3]]];
  const layer=r.Ink.page([d],{turn,ratio:1.4}),g=layer.kids[0].kids[0],m=(g.attrs.transform||'matrix(1 0 0 1 0 0)').match(/-?[\d.]+/gu).map(Number);
  const seen=spots.map(([x,y])=>[100+(m[0]*x+m[2]*y+m[4])/10,(m[1]*x+m[3]*y+m[5])/10]);
  assert.deepEqual(seen.map(p=>p.map(Math.round)),[[300,200],[500,200]],'turned '+turn);
  if(turn===1)assert.deepEqual(plain(d.at),[2000,12000,2000,10000],'told as it stands in the file');
 }
});
test('typed words go on in the next line at the same letters everywhere, also a word too long for one',()=>{
 const {Ink}=room();
 assert.deepEqual(plain(Ink.broken('ab cd ef\ngh',.55*5+.01)),['ab cd',' ef'.trim(),'gh'].map((l,i)=>i===1?'ef':l));
 assert.deepEqual(plain(Ink.broken('abcdefgh',.55*3+.01)),['abc','def','gh']);
});
test('each one has a number of its own that is higher than all before it',()=>{
 const {Strokes}=room(),all=Array.from({length:500},()=>Strokes.next());
 assert.ok(all.every((n,i)=>Number.isSafeInteger(n)&&n>=2**52&&(!i||n>all[i-1])));
});
test('no message is longer than the window takes, and one act stays one step back',()=>{
 const r=room(),long=n=>({id:r.Strokes.next(),kind:'free',at:Array.from({length:2400},(_,i)=>1e6+i),press:Array(1200).fill(100),ink:1,wide:20});
 const all=Array.from({length:12},long);assert.ok(r.Strokes.change({space:1},[],all));
 const told=r.sent.filter(m=>m.op==='draw');assert.ok(told.length>1&&told.every(m=>Buffer.byteLength(JSON.stringify({kind:'space',action:m}))<65536));
 assert.deepEqual(told.map(m=>m.put.length).reduce((a,b)=>a+b),12);
});
test('the pieces of one act belong together',()=>{
 const r=room();r.Strokes.change({space:1},Array.from({length:5000},(_,i)=>i+1),[]);
 assert.deepEqual(r.sent.map(m=>[m.more,m.gone.length]),[[false,2000],[true,2000],[true,1000]]);assert.deepEqual(r.sent.map(m=>m.turn),[1,2,3]);
});
test('news from before the last stroke takes nothing away',()=>{
 const r=room();r.Strokes.listed({grounds:[],drew:0});r.on();r.stroke(straight);assert.equal(r.ground().length,1);
 r.Strokes.listed({grounds:[],drew:0});assert.equal(r.ground().length,1);
 r.Strokes.listed({grounds:[],drew:1});assert.equal(r.ground().length,0,'and what comes after it counts');
});
test('older news is asked for once more',()=>{
 const r=room();r.Strokes.listed({grounds:[],drew:0});r.on();r.stroke(straight);r.sent.length=0;
 r.Strokes.listed({grounds:[],drew:0});assert.deepEqual(plain(r.sent),[{op:'list'}]);r.sent.length=0;
 r.Strokes.listed({grounds:[],drew:1});assert.deepEqual(r.sent,[]);
});
test('a stroke that was refused goes from sight',()=>{
 const r=room();r.Strokes.listed({grounds:[],drew:0});r.on();r.stroke(straight);r.tick(2000);r.stroke(straight);
 r.Strokes.refused();r.Strokes.listed({grounds:[{space:1,strokes:[plain(r.ground()[0])]}],drew:1});assert.equal(r.ground().length,1);
});
test('a file that is not kept is kept with the first stroke on it, and the news says so',()=>{
 const f=file(1,{space:null,sheet:paper(0,0)}),r=room({shown:[f]});r.on();r.stroke([[200,200],[400,260]]);
 assert.deepEqual(r.sent[0].actions?.map(a=>a.op),['keep','draw']);assert.equal(f.space,1);assert.equal(r.of(f).length,1);assert.equal(r.news[0][0],'Kept in Home');
});
test('a refused stroke that was never counted is asked for once, not again and again',()=>{
 const r=room();r.Strokes.listed({grounds:[],drew:0});r.on();r.stroke(straight);r.sent.length=0;
 for(let i=0;i<5;i++){r.Strokes.refused();r.Strokes.listed({grounds:[],drew:0})}assert.ok(r.sent.length<2);
});
test('what is drawn after a refused stroke stays in sight until it was heard of',()=>{
 const r=room();r.Strokes.listed({grounds:[],drew:0});r.on();r.stroke(straight);r.Strokes.refused();r.tick(2000);r.stroke(straight);
 r.Strokes.listed({grounds:[],drew:0});assert.equal(r.ground().length,2);r.Strokes.listed({grounds:[{space:1,strokes:[plain(r.ground()[1])]}],drew:2});assert.equal(r.ground().length,1);
});
test('what is typed on a file that is not kept would keep it, too, if the window closed now',()=>{
 const f=file(1,{space:null,sheet:paper(0,0)}),r=room({shown:[f]});r.on();r.tool('t');r.down(200,200);r.up(200,200);
 const t=r.c.$('drawText');t.value='Ask';t.oninput();assert.deepEqual(plain(r.c.typing.actions||[]).map(a=>a.op),['keep','draw']);
});
test('held still a stroke becomes clean, as an act of its own',()=>{
 const r=room();r.on();r.stroke(hand()(ring(300,300,80,50)),{hold:600});
 assert.deepEqual(r.sent.map(m=>[m.put[0].kind,m.more]),[['free',false],['oval',false]]);assert.equal(r.sent[0].put[0].id,r.sent[1].put[0].id);assert.equal(r.ground()[0].kind,'oval');
});
test('let go of soon it stays as it was drawn',()=>{
 const r=room();r.on();r.stroke(hand()(ring(300,300,80,50)));assert.equal(r.ground()[0].kind,'free');
 r.down(100,100);for(const p of hand()([[100,100],[300,160]])){r.tick(8);r.move(...p)}r.tick(300);assert.equal(r.els.drawLive.kids[0].classList.contains('full'),true);r.up(300,160);assert.equal(r.ground()[1].kind,'free');
});
test('scrolling while a stroke is held never scrolls',()=>{
 const r=room();r.on();r.down(100,100);r.move(200,130);const e=r.go('wheel',r.event(200,130,{deltaY:-200}));assert.ok(e.prevented&&e.stopped);r.up(200,130);
 const free=r.go('wheel',r.event(200,130,{deltaY:-200}));assert.ok(!free.prevented,'and without one it does');
});
test('scrolling makes the held stroke thicker, and only that one',()=>{
 const r=room();r.on();r.stroke(straight);r.stroke(straight,{meanwhile:()=>r.go('wheel',r.event(300,160,{deltaY:-150}))});r.stroke(straight);
 const [a,b,c]=r.ground().map(d=>d.wide);assert.ok(b>a*1.2,a+' '+b);assert.equal(c,a);
});
test('Escape drops the stroke, then the choice, then ends drawing',()=>{
 const r=room();r.on();r.down(100,100);r.move(200,130);r.c.escape();r.move(240,150);r.up(240,150);assert.equal(r.ground().length,0);assert.ok(r.Draw.isOn());r.c.escape();assert.ok(!r.Draw.isOn());
});
test('what plays on a card stops when drawing begins, since its Pause is away until it ends',()=>{
 const r=room();r.on();assert.equal(r.hushed.length,1);r.on(false);assert.equal(r.hushed.length,1);
});
test('a second finger drops the stroke and moves the paper',()=>{
 const r=room(),t={pointerType:'touch'};r.on();r.down(100,100,t);r.move(110,100,t);r.down(300,300,{...t,pointerId:2});r.move(130,120,t);r.move(320,320,{...t,pointerId:2});r.up(130,120,t);r.up(320,320,{...t,pointerId:2});
 assert.equal(r.ground().length,0);assert.ok(r.pushes.length);
});
test('a stroke under way when the window loses the keyboard is kept as far as it came',()=>{
 const r=room();r.on();r.down(100,100);r.move(200,130);r.go('blur',{});r.move(400,300,{buttons:0});assert.equal(r.ground().length,1);
});
test('a stroke belongs to the page most of it lies on',()=>{
 const a=file(1,{card:paper(0,0,{w:200,h:280})}),b=file(2,{card:paper(220,0,{w:200,h:280})}),r=room({cards:[a,b]});r.on();r.stroke([[170,100],[400,110]]);
 assert.deepEqual([r.of(a).length,r.of(b).length,r.ground().length],[0,1,0]);
});
test('a stroke mostly beside a card lies on the ground',()=>{
 const a=file(1,{card:paper(0,0,{w:200,h:280})}),r=room({cards:[a]});r.on();r.stroke([[150,100],[400,110]]);assert.deepEqual([r.of(a).length,r.ground().length],[0,1]);
});
test('mails, tables, texts and passages are not drawn on, the ground over them is',()=>{
 for(const more of [{type:'xlsx'},{type:'text'},{mail:{}},{excerpt:true}]){
  const f=file(1,{card:paper(0,0,{w:200,h:280}),...more}),r=room({cards:[f]});r.on();r.stroke([[20,100],[180,110]]);assert.deepEqual([f.strokes.length,r.ground().length],[0,1],JSON.stringify(more));
 }
});
test('the highlighter runs straight along the words it was drawn over',()=>{
 const words=[0,1,2,3].map(k=>[.1+k*.1,.1,.18+k*.1,.12]),f=file(1,{sheet:paper(0,0,{words})}),r=room({shown:[f]});r.on();r.tool('h');r.stroke(hand(4,2)([[205,155],[385,153]]));
 const [d]=r.of(f);assert.deepEqual([d.kind,d.light,d.at[1]===d.at[3]],['line',true,true]);assert.deepEqual(plain(d.at),[1980,1540,3820,1540]);
 r.stroke([[205,600],[385,640]]);assert.equal(r.of(f)[1].kind,'free','where no words are it stays as drawn');
});
test('rubbed out in one go is one step back',()=>{
 const r=room();r.on();for(const x of [100,150,200]){r.stroke([[x,100],[x,200]]);r.tick(2000)}r.sent.length=0;r.tool('e');r.stroke([[80,150],[100,150],[150,150],[200,150]]);
 assert.equal(r.ground().length,0);assert.deepEqual(r.sent.map(m=>[m.gone.length,m.more]),[[1,false],[1,true],[1,true]]);
});
test('a quick hand rubs out what lies between two places of it',()=>{
 const r=room();r.on();r.stroke([[100,100],[100,200]]);r.tool('e');r.stroke([[40,150],[300,150]]);assert.equal(r.ground().length,0);
});
test('a word written in several strokes is moved as one',()=>{
 const r=room();r.on();for(const x of [100,112,124])r.stroke([[x,100],[x+4,130]]);const was=plain(r.ground()).map(d=>d.at[0]);r.tool('v');r.stroke([[102,115],[120,115],[152,115]]);
 assert.deepEqual(plain(r.ground()).map((d,i)=>d.at[0]-was[i]),[500,500,500]);
});
test('nothing is moved off its page',()=>{
 const f=file(1,{sheet:paper(0,0)}),r=room({shown:[f]});r.on();r.stroke([[200,200],[300,220]]);r.tool('v');r.stroke([[250,210],[600,210],[5000,210]]);
 const b=r.Ink.box(r.of(f)[0]);assert.ok(b.x+b.w/2<=10001&&b.x>5000,JSON.stringify(b));
});
test('a move that is broken off leaves it where it lay',()=>{
 const r=room();r.on();r.stroke(straight);const was=plain(r.ground());r.tool('v');r.down(200,130);r.move(260,200);r.c.escape();r.up(260,200);assert.deepEqual(plain(r.ground()),was);
});
const typed=(r,said,{x=200,y=200}={})=>{r.tool('t');r.down(x,y);r.up(x,y);const t=r.c.$('drawText');t.value=said;t.oninput();return t};
test('typed words are kept as they stand, and taken up again',()=>{
 const r=room();r.on();const t=typed(r,'Ask Ines\nsoon  ');t.onkeydown(r.event(0,0,{key:'Enter',ctrlKey:true}));assert.deepEqual(plain(r.ground()).map(d=>[d.kind,d.text]),[['text','Ask Ines\nsoon']]);
 r.c.escape();const again=(r.tool('t'),r.down(210,200),r.up(210,200),r.c.$('drawText'));assert.equal(again.value,'Ask Ines\nsoon');
});
test('a note begun at the very edge of a page stays whole on it, and one in the middle begins where the hand pressed',()=>{
 for(const x of [195,150,60]){
  const f=file(1,{card:paper(0,0,{w:200,h:280})}),r=room({cards:[f]});r.on();typed(r,'WHY: rent 25,858.95',{x,y:120}).onblur();
  for(const one of r.of(f)){const {x:l,w}=r.Ink.box(one);assert.ok(l+w<=1e4,x+': '+(l+w));if(x===60)assert.equal(one.at[0],3000)}
 }
});
test('a text without a word is none, and one that was emptied is gone',()=>{
 const r=room();r.on();typed(r,' \n ').onblur();assert.equal(r.ground().length,0);assert.equal(r.sent.length,0);
 typed(r,'Ask').onblur();const t=typed(r,' ',{x:210});t.onblur();assert.equal(r.ground().length,0);
});
test('what is being typed is told as it stands, for a window that closes meanwhile',()=>{
 const r=room();r.on();typed(r,'As');assert.equal(r.c.typing?.put[0].text,'As');
});
test('a stroke still held is told as it stands, for a window that closes meanwhile',()=>{
 const r=room();r.on();const [a,...P]=hand()(ring(300,300,80,50));r.down(...a);for(const p of P){r.tick(8);r.move(...p)}r.tick(120);
 const held=plain(r.c.typing.put[0]);assert.equal(held.kind,'free');assert.equal(r.sent.length,0,'nothing is done yet');
 r.tick(600);const told=plain(r.c.typing.put[0]);
 r.up(...P.at(-1));assert.equal(r.c.typing,null);assert.equal(r.ground().length,1);assert.equal(r.ground()[0].id,held.id,'one stroke, however it ends');
 assert.deepEqual([r.ground()[0].kind,plain(r.ground()[0].at)],[told.kind,told.at],'also the clean shape');
});
test('a stroke that is dropped is not kept by a window that closes',()=>{
 for(const drop of [r=>r.c.escape(),r=>r.down(400,400,{pointerId:2,pointerType:'touch'})]){const r=room();r.on();r.down(100,100);r.tick(8);r.move(300,160);r.tick(200);drop(r);r.tick(200);assert.ok(!r.c.typing)}
});
test('a letter while drawing chooses a tool and is no search',()=>{
 const r=room();r.on();for(const k of ['h','q','7'])assert.ok(r.press(k).stopped,k);assert.ok(r.els.canvasShell.classList.contains('tool-marker'));
 r.Draw.turn(false);assert.ok(!r.press('h').stopped);
});
test('a button pressed with a key works also after a stroke',()=>{
 const r=room();r.on();r.stroke(straight);const by=detail=>{return r.shell('click',r.event(0,0,{detail,target:r.els.canvasDraw})).stopped};
 assert.ok(!by(0));assert.ok(by(1),'what follows from the stroke itself is taken');
});
test('beside a real pen the fingers only move the paper',()=>{
 const r=room();r.on();r.stroke(straight,{pointerType:'pen',pressure:.5});r.stroke([[100,300],[200,320]],{pointerType:'touch'});assert.equal(r.ground().length,1);assert.ok(r.pushes.length);
});
test('with the pen put away a drawing on bare ground is still taken by the hand',()=>{
 const r=room();r.on();r.stroke(straight);r.Draw.turn(false);const was=r.ground()[0].at[0];r.stroke([[200,130],[230,130],[250,130]]);assert.equal(r.ground()[0].at[0]-was,500);assert.ok(!r.Draw.isOn());
 assert.ok(!r.down(600,600).stopped,'elsewhere the press is what it was');
});
test('a card over a drawing is the one that is pressed',()=>{
 const r=room();r.on();r.stroke(straight);r.Draw.turn(false);const card=new Node('div');card.className='spaceCard';r.els.canvasSurface.append(card);assert.ok(!r.down(200,130,{target:card}).stopped);
});
test('hidden drawings are not touched, and drawing shows them again',()=>{
 const r=room();r.on();r.stroke(straight);r.Draw.hide();assert.ok(!r.Draw.isOn());assert.ok(!r.down(200,130).stopped);assert.ok(r.els.canvasShell.classList.contains('inkHidden'));r.on();assert.ok(!r.els.canvasShell.classList.contains('inkHidden'));
});
test('after drawing the keyboard is with the file that is read, else with the search',()=>{
 const r=room();r.on();r.Draw.turn(false);assert.equal(r.els.fielded,1);
 const f=file(1,{sheet:paper(0,0)}),q=room({shown:[f]});let there=0;f.v.focus=()=>there++;q.on();there=0;q.Draw.turn(false);assert.deepEqual([there,q.els.fielded],[1,undefined]);
});
test('while a file is drawn on Ctrl+F looks in it, wherever the keyboard is, and in all files when none is open',()=>{
 const f=file(1,{sheet:paper(0,0)}),r=room({shown:[f]});let looked=0;f.v.find=()=>looked++;
 assert.ok(!r.press('f',{ctrlKey:true}).prevented);r.on();const e=r.press('f',{ctrlKey:true,target:r.els.drawBar});assert.deepEqual([looked,e.prevented,e.stopped],[1,true,true]);
 const bare=room();bare.on();assert.ok(!bare.press('f',{ctrlKey:true}).prevented);
});
test('while a file is drawn on the keys scroll and enlarge it',()=>{
 const f=file(1,{sheet:paper(0,0)}),r=room({shown:[f]});let there=0;r.on();f.v.focus=()=>there++;r.stroke([[200,200],[400,260]]);assert.equal(there,1);
});
test('a double press on Draw takes nothing back, though Undo comes to stand there',()=>{
 const r=room(),undo=()=>r.els.drawBar.all().find(n=>n.id==='drawUndo');r.on();undo().fire('click',{detail:2});assert.equal(r.undone.length,0);
 undo().fire('click',{detail:0});assert.equal(r.undone.length,1,'by the keyboard it is meant');r.tick(600);undo().fire('click',{detail:1});assert.equal(r.undone.length,2);r.Draw.turn(false);
 r.on();const end=()=>r.els.drawBar.all().find(n=>n.classList.contains('drawDone'));end().fire('click',{detail:2});assert.ok(!r.els.drawBar.hidden,'nor does it end at once where Done comes to stand there');r.tick(600);end().fire('click',{detail:1});assert.ok(r.els.drawBar.hidden);
});
test('a double press on Done presses nothing of the bar that comes back there',()=>{
 const r=room(),press=detail=>{let held=false;r.els.canvasDock.fire('click',{detail,stopPropagation(){held=true}});return held};
 r.tick(600);assert.equal(press(1),false,'before it anything can be pressed');r.on();r.tick(600);r.Draw.turn(false);assert.equal(press(2),true);assert.equal(press(0),false,'by the keyboard it is meant');r.tick(600);assert.equal(press(1),false);
 r.on();let measured=0;r.c.Layout.slim=()=>measured++;r.Draw.turn(false);assert.equal(measured,1,'whether its words fit is measured once it stands there again');
});
test('on a file that is read as text the pen says once that nothing can be drawn there',()=>{
 const f=file(1,{type:'docx',sheet:paper(0,0)}),r=room({shown:[f]}),told=[];r.S.host.tell=t=>told.push(t);r.on();
 assert.ok(!r.down(200,200).stopped);r.down(210,200);assert.equal(told.length,1);assert.match(told[0],/^You can draw on PDFs, pictures and slides/);r.Draw.turn(false);r.down(200,200);assert.equal(told.length,1);
});
