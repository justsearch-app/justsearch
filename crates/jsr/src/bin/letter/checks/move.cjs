// Things on their way: how they move, and a file between its card, its result, the search bar and where it is open.
// The real parts with a clock of their own; only the page and the ground are stand-ins. JSR_MOVE_PLANT names a fault.
const assert=require('node:assert/strict');
const test=require('node:test');
const vm=require('node:vm');
const {Node,page}=require('./dom.cjs');
const shipped=require('./shipped.cjs');
const plants={
 'move-starts-over':["if(fresh)c.m={x:c.x,v:c.v}","c.v=0;c.m={x:c.x,v:0}",'look/move.js'],
 'move-far-as-quick':["NEAR+(FAR-NEAR)*","NEAR+0*",'look/move.js'],
 'move-farther-without-end':["Math.min(1,Math.abs(d)/LONG)","Math.abs(d)/LONG",'look/move.js'],
 'move-swallowed-by-a-busy-moment':["held=Math.min(c.spare,Math.max(0,ms-STEP))","held=0",'look/move.js'],
 'move-waits-for-every-picture':["c.spare-=held;","",'look/move.js'],
 'move-never-ends':["if(this.spent>this.T*1.6)return true;","",'look/move.js'],
 'move-calm-unasked':["if(calm()){this.set(to);done?.();return this}","",'look/move.js'],
 'move-wave-too-long':["WAVE*i/(n-1)","WAVE*i",'look/move.js'],
 'move-next-one-left-over':["while(running)running()","running?.()",'look/move.js'],
 'move-drawn-each-time':["if(due){more=true;return}","",'look/move.js'],
 'move-last-one-lost':["if(more){more=false;now()}","more=false",'look/move.js'],
 'move-aim-with-more':["const own=o=>Object.fromEntries(Object.entries(o).filter(([k])=>k in this.c))","const own=o=>o",'look/move.js'],
 'move-hand-pulled-back':["stop(){live.delete(this);","stop(){if(!this.aim&&!this.fail&&Object.values(this.c).some(c=>Math.abs(c.x-c.to)>1))return;live.delete(this);",'look/move.js'],
 'travel-empty-on-the-way':["   if(was)add(t,was,1);","   if(was&&(t.still||!awaits))add(t,was,1);",'look/travel.js'],
 'travel-gone-too-soon':["const whole=t=>!t.awaits&&","const whole=t=>",'look/travel.js'],
 'travel-page-kept-back':["t.awaits=false;t.drawn=performance.now();hush(t);draw(t,t.body.at);","t.awaits=false;t.drawn=performance.now();hush(t);if(!t.there)return void setTimeout(()=>{t.drawn=performance.now();draw(t,t.body.at)},2000);draw(t,t.body.at);",'look/travel.js'],
 'travel-stays-where-the-hand-is':["'inset('+t.head+'px 0 0 0)'","''",'look/travel.js'],
 'travel-long-and-silent':["if(awaits)t.quiet=","if(false)t.quiet=",'look/travel.js'],
 'travel-old-look-on-the-way-back':["if(was&&old.drawn)add(old,was,1)","",'look/travel.js'],
 'travel-real-one-left-cut':["Object.assign(t.real.style,BARE);t.node","Object.assign(t.real.style,{opacity:''});t.node",'look/travel.js'],
 'travel-shadow-nobody-sees':["{opacity:0,boxShadow:'none'}","{opacity:0}",'look/travel.js'],
 'travel-shadow-left-off':["clipPath:'',boxShadow:''}","clipPath:''}",'look/travel.js'],
 'page-shadow-for-every-picture':["background:#fff;box-shadow:0 0 0 1px var(--rule)","background:#fff;box-shadow:var(--at-rest),0 0 0 1px var(--rule)",'view/view.css'],
 'travel-cut-goes-back':["transform:'none',clipPath:'none'}","transform:'none'}",'look/travel.js'],
 'travel-for-nobody':["t.still?.()===false","false",'look/travel.js'],
 'travel-to-what-is-gone':["return b&&(b.w||b.h)?last=b:last","return b",'look/travel.js'],
 'move-one-ends-all':["b.stop();setTimeout","b.stop();live.clear();setTimeout",'look/move.js'],
 'travel-stays-when-it-fails':["finally{end(t)}","finally{}",'look/travel.js'],
 'travel-two-of-one':["old=trips.get(key);","old=null;",'look/travel.js'],
 'travel-flashes-first':["l.o=Math.max(l.o,","l.o=1||Math.max(l.o,",'look/travel.js'],
 'travel-words-blown-up':["l.words?t.least*WORDS:1/0","1/0",'look/travel.js'],
 'travel-words-beside-a-hole':["(l.words?at.w/s:l.box.w)","l.box.w",'look/travel.js'],
 'travel-words-over-words':["Math.max(0,1-2*over)","''",'look/travel.js'],
 'travel-words-larger-each-turn':["Math.min(t.least??1/0,t.start.w,to.w)","Math.min(t.start.w,to.w)",'look/travel.js'],
 'flight-back-to-the-bar-only':["to:card?()=>Surface.seen(card):row","to:row",'look/flight.js'],
 'flight-mailbox-to-another-line':["faceOf(f.way)||faceOf(f.identity)","faceOf(f.identity)",'look/flight.js'],
 'flight-result-forgotten':["faceOf(f.way)||faceOf(f.identity)","faceOf(f.way)",'look/flight.js'],
 'flight-sign-blown-up':["['sign','lost'].some(c=>face.classList.contains(c))","false",'look/flight.js'],
 'flight-stays-without-a-file':["if(t&&!t.real)Travel.end(t,true)","",'look/flight.js'],
 'flight-open-one-covered':["||Space.status().shown.some(id=>id===key||partOf(key,{identity:id})))",")",'look/flight.js'],
 'flight-waits-for-another-name':["own=partOf(sent,f)","own=false",'look/flight.js'],
 'flight-still-travels-when-calm':["if(Move.calm()){Move.fade(pane);return}","",'look/flight.js'],
};
const loaded=shipped.some('look/move.js','look/travel.js','look/flight.js','look/places.js',...shipped.speech,'look/base.js','look/parts.js').concat('view/view.css').map(f=>[f,shipped.read(f)]);
if(process.env.JSR_MOVE_PLANT){
 const [before,after,file]=plants[process.env.JSR_MOVE_PLANT]||[],one=loaded.find(([f])=>f===file);
 assert.ok(before&&one[1].split(before).length===2,'known, unique mutation');one[1]=one[1].split(before).join(after);
}
function room({calm=false}={}){
 const {els,document}=page(['ground']),clock={now:1000},frames=[],prints=[],left={calm,open:false,cards:{},faces:{},shown:[],turn:1,wrong:[],mayFail:false};
 // Boxes are given to a node; without one it has none.
 Node.prototype.getBoundingClientRect=function(){const b=this.box||{x:0,y:0,w:0,h:0};return {left:b.x,top:b.y,width:b.w,height:b.h,right:b.x+b.w,bottom:b.y+b.h}};
 Node.prototype.animate=function(k,o){const a={onfinish:null};this.faded=k;frames.push({at:clock.now+o.duration,f:()=>a.onfinish?.()});return a};
 const window={addEventListener(){}};
 const c=vm.createContext({window,document,console,innerWidth:1500,innerHeight:950,performance:{now:()=>clock.now},matchMedia:()=>({matches:left.calm}),
  requestAnimationFrame:f=>{frames.push({at:clock.now+16,f});return frames.length},cancelAnimationFrame(){},getSelection:()=>null,addEventListener(){},
  setTimeout:(f,ms)=>{const x={at:clock.now+ms,f};frames.push(x);return x},clearTimeout:x=>{const i=frames.indexOf(x);if(i>=0)frames.splice(i,1)},identityOf:r=>r.file.identity+(r.mail||left.mail?'#'+(r.mail||left.mail):''),Shelf:{S:{get turn(){return left.turn}}},
  list:left.list={mounted:new Map([[0,{querySelector:()=>left.faces.A}]]),rows:[{file:{identity:'A'}}]},FileView:{receive(){}},Space:{status:()=>({shown:left.shown})},
  Layout:{isOpen:()=>left.open,sheet:()=>({x:600,y:60,w:880,h:870})},
  Surface:{seen:h=>left.cards[h],twin:h=>({node:thing('card '+h),box:left.cards[h],words:left.words}),print:(h,on)=>prints.push([h,on])}});
 for(const [,text] of loaded.slice(0,-1)){vm.runInContext(text,c);if(window.Places)c.Places=window.Places}
 const run=e=>vm.runInContext(e,c);
 function thing(words,box){const n=new Node('div',words);n.box=box;return n}
 // The clock goes on in pictures of 16 ms, or of one long one.
 const pass=(ms,step=16)=>{const end=clock.now+ms;while(clock.now<end){clock.now=Math.min(end,clock.now+step);const due=frames.filter(x=>x.at<=clock.now);for(const x of due)frames.splice(frames.indexOf(x),1);for(const x of due)try{x.f(clock.now)}catch(e){left.wrong.push(e.message)}}
  if(left.wrong.length&&!left.mayFail)throw Error(left.wrong[0])};
 const box=words=>{const n=document.body.querySelector('.travel');if(!n)return null;const [x,y]=n.style.transform.match(/-?[\d.]+(?=px)/g).map(Number);return {x,y,w:parseFloat(n.style.width),h:parseFloat(n.style.height)}};
 const looks=()=>[...document.body.querySelectorAll('.travelLook')].map(n=>[n.textContent,Number(n.style.opacity)]);
 return {Move:run('Move'),Travel:run('Travel'),Flight:run('Flight'),Places:window.Places,document,clock,pass,thing,left,prints,box,looks,trips:()=>document.body.querySelectorAll('.travel').length};
}
const FILE={identity:'A',handle:'f1',name:'A.pdf'},SHEET={x:600,y:60,w:880,h:870},CARD={x:100,y:300,w:150,h:180};
const near=(a,b,by=1)=>['x','y','w','h'].every(k=>Math.abs(a[k]-b[k])<=by);

test('a new aim goes on from the place and the speed it has',()=>{
 const {Move,pass}=room(),b=new Move.Body({x:0},()=>{});b.go({x:600});pass(160);
 const one=b.at.x;pass(16);const two=b.at.x,speed=two-one;assert.ok(speed>5,'it is on its way');
 b.go({x:-400});assert.equal(b.at.x,two,'no jump');pass(16);assert.ok(b.at.x>two+speed*.4,'it still carries on for a moment');
 pass(1500);assert.equal(b.at.x,-400);assert.equal(b.moving,false);
});
test('what goes farther takes longer, up to a limit',()=>{
 const {Move,pass}=room(),long=d=>{const b=new Move.Body({x:0},()=>{});b.go({x:d});let n=0;while(b.moving){pass(16);n++;assert.ok(n<200)}return n*16};
 assert.ok(Move.time(900)>Move.time(300)&&Move.time(300)>Move.time(30));assert.equal(Move.time(9000),Move.time(1000));
 assert.ok(long(900)>long(40)+100);assert.ok(long(9000)<1300);
});
test('a busy moment is waited for once, if it is short; else a movement goes by the clock',()=>{
 const {Move,pass,clock}=room(),far=()=>{const b=new Move.Body({x:0},()=>{});b.go({x:900});return b};
 const on=step=>{const b=far();pass(32);pass(150,step);b.stop();return b.at.x};assert.ok(on(150)<on(16)*.7,'the next picture is a small step on');let b;
 // Three pictures in a second, as on a very busy computer: as soon over as with sixty.
 for(const go of [far,()=>{const r={moving:true};Move.run(()=>{},()=>{r.moving=false});return r}]){
  const took=step=>{const from=clock.now,b=go();while(b.moving){pass(step,step);assert.ok(clock.now-from<9000)}return clock.now-from},quick=took(16);
  assert.ok(took(300)<=quick+120+300,quick+' and '+took(300));
 }
 // What is aimed at goes on and on.
 b=new Move.Body({x:0},()=>{});let to=900;b.go(()=>({x:to+=9}));pass(1500);assert.equal(b.moving,false);
});
test('the hand always wins',()=>{
 const {Move,pass}=room(),b=new Move.Body({x:0},()=>{});let there=false;b.go({x:900},{done:()=>{there=true}});pass(200);
 b.stop();const x=b.at.x;pass(500);assert.equal(b.at.x,x,'it stays where the hand took it');assert.equal(there,false);
});
test('cards laid out anew set out in a light wave, 120 ms from first to last',()=>{
 const {Move}=room();for(const n of [2,5,200])assert.deepEqual([Move.wave(0,n),Move.wave(n-1,n)],[0,120]);assert.equal(Move.wave(0,1),0);
});
test('what many reasons draw anew is drawn at once, then once for each picture, the last one too',()=>{
 const {Move,pass}=room();let n=0;const draw=Move.often(()=>n++);draw();assert.equal(n,1);
 for(let i=0;i<100;i++)draw();assert.equal(n,1);pass(16);assert.equal(n,2);pass(200);assert.equal(n,2);draw();assert.equal(n,3);
});
test('what starts at the end of a movement that is broken off is over at once too',()=>{
 const {Move,pass}=room(),seen=[];Move.run(p=>seen.push(['first',p]),()=>Move.run(p=>seen.push(['next',p]),()=>seen.push(['over'])));
 pass(32);Move.finish();assert.deepEqual([seen.at(-2),seen.at(-1),Move.running()].map(String),['next,1','over','false']);
 const n=seen.length;pass(500);assert.equal(seen.length,n,'nothing is drawn after it');
});
test('with less movement everything stands at once',()=>{
 const s=room({calm:true}),b=new s.Move.Body({x:0},()=>{});let there=0;b.go({x:900},{wait:120,done:()=>there++});assert.deepEqual([b.at.x,there,b.moving],[900,1,false]);
 const pane=s.thing('the file',SHEET);s.left.cards.k=CARD;s.Flight.enter(FILE,pane,'k',true);
 assert.equal(s.trips(),0);assert.ok(pane.faded,'only a short fade');assert.notEqual(pane.style.opacity,0);s.Flight.leave(FILE,pane,'k');assert.equal(s.trips(),0);
});
test('a closing file goes back to its card, else to its result, else into the search bar',()=>{
 for(const [card,open,to] of [['k',true,CARD],[undefined,true,{x:300,y:200,w:120,h:90}],[undefined,false,null]]){
  const s=room();s.left.cards.k=CARD;s.left.open=open;s.left.faces.A=s.thing('face',{x:300,y:200,w:120,h:90});
  s.Flight.leave(FILE,s.thing('the file',SHEET),card);assert.ok(near(s.box(),SHEET),'it sets out from where it was open');s.pass(16);if(to)assert.ok(s.looks()[1][1]<.3,'what it goes back to comes softly');
  let last=s.box();for(let n=0;n<200&&s.trips();n++){last=s.box();s.pass(16)}
  assert.equal(s.trips(),0,'and nothing of it stays');
  const aim=to||s.Places.rest();assert.ok(near(last,aim,3),JSON.stringify([last,aim]));
  assert.deepEqual(s.prints,card?[['k',true],['k',false]]:[],'its card is pale until it is back');
 }
});
test('a mailbox opened from one of its mails goes back to the line of that mail',()=>{
 const s=room(),here={x:300,y:500,w:120,h:90};s.left.open=true;s.left.faces.A=s.thing('first',{x:300,y:200,w:120,h:90});
 s.left.list.rows=[{file:{identity:'A'},mail:'one'},{file:{identity:'A'},mail:'two'}];s.left.list.mounted.set(1,{querySelector:()=>s.thing('second',here)});
 s.Flight.leave({...FILE,way:'A#two'},s.thing('the file',SHEET));
 let last=s.box();for(let n=0;n<200&&s.trips();n++){last=s.box();s.pass(16)}
 assert.ok(near(last,here,3),JSON.stringify(last));
});
test('what is on its way to a card that is taken out goes to where the card was, and what sets out later arrives',()=>{
 for(const gone of [null,undefined,{x:0,y:0,w:0,h:0}]){
  const s=room(),{Travel}=s;let place=CARD;const go=()=>{Travel.go('A',{from:SHEET,to:()=>place,was:{node:s.thing('the file',SHEET),box:SHEET},done:t=>Travel.end(t)});s.pass(100);place=gone;let last=s.box();for(let n=0;n<200&&s.trips();n++){last=s.box();s.pass(16)}return last};
  assert.ok(near(go(),CARD,3));assert.equal(s.trips(),0);place={...CARD,x:900};assert.ok(near(go(),{...CARD,x:900},3));
 }
});
test('a movement that fails ends alone: it says so once, what moves with it arrives, and so does what sets out later',()=>{
 for(const [aim,draw,done,after] of [[()=>{throw Error('no')},()=>{},()=>{},1],[{x:900},at=>{if(at.x>9)throw Error('no')},()=>{},1],[{x:900},()=>{},()=>{throw Error('no')},0]]){
  const {Move,pass,left}=room();left.mayFail=true;let first=true,over=0,there=0;
  const one=new Move.Body({x:0},draw);one.go(typeof aim==='function'?()=>first?(first=false,{x:900}):aim():aim,{done(){over++;done()},...(draw.length?{fail(){over++}}:{})});
  const b=new Move.Body({x:0},()=>{}).go({x:900},{done:()=>there++});pass(1500);
  assert.deepEqual([b.at.x,there,one.moving,left.wrong],[900,1,false,['no']]);assert.equal(over,1,'what waits for its end goes on');
  const c=new Move.Body({x:0},()=>{}).go({x:300});pass(1500);assert.equal(c.at.x,300);
 }
});
test('nothing of a file stays over the window when its way fails, and its card is no longer pale',()=>{
 for(const at of ['aim','look','end']){
  const s=room(),pane=s.thing('the file',SHEET);s.left.mayFail=true;s.left.cards.k=CARD;s.Flight.leave(FILE,pane,'k');s.pass(100);
  const t=s.Travel.of('A'),no=()=>{throw Error('no')};if(at==='aim')t.aim=t.body.aim=no;else if(at==='look')t.looks[0].place=no;else t.done=no;
  s.pass(1500);assert.equal(s.trips(),0,at);if(at!=='end')assert.deepEqual(s.prints.at(-1),['k',false]);assert.equal(s.left.wrong.length,1,at);
 }
});
const free=n=>[n.style.opacity,n.style.transform,n.style.clipPath].every(v=>!v);
test('a file opened from a card is never empty on its way, nor when it takes long to be drawn',()=>{
 const s=room(),pane=s.thing('the file',SHEET),node=()=>s.document.body.querySelector('.travel');s.left.cards.k=CARD;s.document.body.append(pane);s.Flight.enter(FILE,pane,'k',false);
 assert.ok(near(s.box(),CARD));assert.equal(pane.style.opacity,0,'the real one waits unseen');
 for(let n=0;n<120&&!near(s.box(),SHEET);n++){s.pass(16);assert.deepEqual([s.looks(),Number(node().style.opacity)],[[['card k',1]],1])}
 s.pass(6000);assert.deepEqual([s.looks(),s.trips()],[[['card k',1]],1],'its card is seen until the file is there');assert.ok(drawn(s)[0]>5,'a picture grows with its sheet');
 assert.ok(node().textContent.includes('Opening…'));assert.ok(free(pane));assert.equal(node().style.clipPath,'inset(44px 0 0 0)','its head can be used');
 assert.equal(s.Flight.arrive({identity:'A'}),true);assert.ok(!node().textContent.includes('Opening…'));s.pass(80);assert.ok(node().style.opacity>0&&node().style.opacity<1,'softly');assert.equal(node().style.clipPath,'inset(44px 0 0 0)','nothing comes over its head again');
 s.pass(120);assert.equal(s.trips(),0);assert.ok(free(pane));assert.equal(s.Flight.arrive({identity:'A'}),false,'it is on no way any more');
});
// How large the look seen last is drawn, and how wide its ground is then.
const drawn=s=>{const h=[...s.document.body.querySelectorAll('.travelLook')].at(-1)?.style;if(!h?.transform)return [1,s.box()?.w];const by=Number(h.transform.match(/scale\((.*)\)/)[1]);return [by,parseFloat(h.width)*by]};
test('a card of words opens as a sheet that grows: its words stay about as large as they are, and give way to those of the file',()=>{
 const s=room(),pane=s.thing('the file',SHEET),each=what=>{for(let n=0;n<120&&s.trips();n++){const [by,wide]=drawn(s);assert.ok(by<1.26,what+' '+by);assert.ok(Math.abs(wide-s.box().w)<1,'its ground fills the sheet');s.pass(16)}};
 s.left.words=true;s.left.cards.k=CARD;s.document.body.append(pane);s.Flight.enter(FILE,pane,'k',false);each('there');
 const words=()=>s.document.body.querySelector('.travelLook')?.children[0].style.opacity||'';assert.equal(words(),'','they are read until the file is there');
 s.Flight.arrive({identity:'A'});s.pass(96);const over=s.document.body.querySelector('.travel');if(over?.querySelector('.travelLook'))assert.deepEqual([words(),over.style.opacity>0],['0',true],'not one text over the other');s.pass(200);
 s.Travel.go('B',{from:SHEET,to:()=>CARD,was:{node:pane,box:SHEET},now:{node:s.thing('card',CARD),box:CARD,words:true},done:t=>s.Travel.end(t)});s.pass(16);each('back');
});
test('a file drawn on its way is seen from that moment on, where it is just then',()=>{
 const s=room(),pane=s.thing('the file',SHEET);s.left.cards.k=CARD;s.document.body.append(pane);s.Flight.enter(FILE,pane,'k',false);s.pass(120);assert.equal(pane.style.opacity,0);
 s.Flight.arrive({identity:'A'});assert.equal(pane.style.opacity,'');const b=s.box(),[x,y]=pane.style.transform.match(/-?[\d.]+(?=px)/g).map(Number);
 assert.ok(Math.abs(SHEET.x+x-b.x)<1&&Math.abs(SHEET.y+y-b.y)<1,'it goes along');assert.match(pane.style.clipPath,/^inset\(0 /);assert.equal(pane.style.boxShadow,'none','no shadow is painted that is cut away');
 assert.match(loaded.at(-1)[1],/\.fvPage\{[^}]*box-shadow:0 0 0 1px var\(--rule\);/,'nor one around the page for every picture');assert.doesNotMatch(pane.style.transform,/scale/,'what is drawn in it can measure itself');
 s.pass(170);assert.equal(Number(s.document.body.querySelector('.travel')?.style.opacity||0),0,'nothing covers it');s.pass(1200);assert.equal(s.trips(),0);assert.ok(free(pane));
 s.Flight.enter(FILE,pane,'k',false);s.pass(120);s.Flight.arrive({identity:'A'});s.Travel.end(s.Travel.of('A'));assert.ok(free(pane),'ended on its way it lies at its place');assert.equal(pane.style.boxShadow,'','with its shadow');
});
test('closing a file that is still opening turns the same thing round',()=>{
 for(const drawn of [false,true]){
  const s=room(),pane=s.thing('the file',SHEET);s.left.cards.k=CARD;s.document.body.append(pane);s.Flight.enter(FILE,pane,'k',drawn);s.pass(200);
  const on=s.box();assert.ok(!near(on,CARD,20)&&!near(on,SHEET,20));s.Flight.leave(FILE,pane,'k');
  assert.equal(s.trips(),1,'one thing, one place');assert.ok(near(s.box(),on));if(drawn)assert.equal(s.document.body.querySelector('.travelLook').children[0].style.clipPath,'none','all of it, not what was seen of it on its way');assert.equal(s.looks()[0][0],drawn?'the file':'card k','what was seen last goes back');
  assert.equal(s.document.body.querySelector('.travel').style.opacity,'1');s.pass(1500);assert.equal(s.trips(),0);assert.deepEqual(s.prints.at(-1),['k',false]);
 }
 // The words of a card get no larger with each turn.
 const large=turn=>{const s=room(),pane=s.thing('the file',SHEET);s.left.words=true;s.left.cards.k=CARD;s.document.body.append(pane);s.Flight.enter(FILE,pane,'k',false);
  if(turn){s.pass(200);s.Flight.leave(FILE,pane,'k');s.pass(60);s.Flight.enter(FILE,pane,'k',false)}s.pass(1500);return drawn(s)[0]};
 assert.ok(large(true)<=Math.max(1.26,large(false)));
});
test('a result sets out with the press; what nobody waits for any more goes away',()=>{
 const start=(open=()=>{},more={})=>{const s=room();Object.assign(s.left,more);s.left.faces.A=s.thing('face',{x:300,y:200,w:120,h:90});s.Flight.carry({file:{identity:'A'}},()=>open(s));return s};
 let s=start();assert.ok(near(s.box(),{x:300,y:200,w:120,h:90}));s.pass(200);assert.ok(s.box().x>320,'before anything is known of the file');
 const on=s.box(),pane=s.thing('the file',SHEET);s.document.body.append(pane);s.Flight.enter(FILE,pane,undefined,false);assert.ok(near(s.box(),on));assert.equal(s.trips(),1);s.Flight.off();assert.equal(s.trips(),1,'it has its file');
 const sign=s=>s.document.body.querySelector('.travelLook').children[0].style;assert.match(s.document.body.querySelector('.travelLook').style.transform||'',/scale/);
 const face=s.thing('PDF',{x:300,y:200,w:120,h:90});face.className='face sign';s=room();s.left.faces.A=face;s.Flight.carry({file:{identity:'A'}},()=>{});s.pass(1500);
 assert.deepEqual([sign(s).width,s.document.body.querySelector('.travelLook').style.transform||''],['880px',''],'a sign for the type grows no larger');
 s=start();s.Flight.off();s.pass(300);assert.equal(s.trips(),0,'it could not be opened');
 s=start();s.pass(2000);assert.equal(s.trips(),1);s.left.turn++;s.pass(300);assert.equal(s.trips(),0,'something else was opened meanwhile');
 assert.equal(start(()=>{},{shown:['A']}).trips(),0,'it is open already');
 const now=s.thing('the file',SHEET);s=start(s=>{s.document.body.append(now);s.left.shown=['A'];s.Flight.enter(FILE,now,undefined,true)});assert.equal(s.trips(),1,'its pane stands at once');s.pass(2000);assert.equal(s.trips(),0);assert.ok(free(now));
});
test('a mail that its mailbox does not show uncovers the few words that say so',()=>{
 for(const at of ['once','later']){
  const s=room(),pane=s.thing('Changed, not read yet',SHEET),f={identity:'A',handle:'s:1'},enter=()=>{s.document.body.append(pane);s.left.shown=['A'];s.Flight.enter(f,pane,undefined,true)};
  s.left.mail=3;s.left.faces.A=s.thing('face',{x:300,y:200,w:120,h:90});s.Flight.carry({file:{identity:'A'}},()=>{if(at==='once')enter()});if(at==='later'){assert.equal(s.trips(),1);s.pass(100);enter()}
  s.pass(2000);assert.equal(s.trips(),0,at);assert.ok(free(pane));
 }
});
