// The player of the file view (view/play.js) with a small stand-in for its page, its clock and its sound.
// node --test crates/jsr/src/bin/letter/checks/play.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),vm=require('node:vm');
const {Node,page}=require('./dom.cjs');
let js=require('./scripts.cjs')('play');
// Fault injection here mutates the test copy in memory, never the shipped asset.
const plants={
 'plays-by-itself':['if(found!==null)own.found([found]);','if(found!==null){own.found([found]);own.play(found)}'],
 'found-place-unused':[':found??0)',':left.size&&found!=null?found:0)'],
 'kept-place-unused':['back?.top?back.top*v.long:','false?0:'],
 'two-play':['if(now!==me)now?.stop();',''],
 'picture-by-its-own-clock':['if(gap>0)r.begin+=gap+.05;',''],
 'reads-all-at-once':['||r.begin!==null&&r.until-(time(r)-r.begin)>AHEAD',''],
 'stops-out-of-sight':['if(run===r){feed();ended()}',''],
 'old-run-heard':['||data.run!==r.id',''],
 'plays-beside-its-program':['FileView.quiet=()=>now?.stop();','FileView.quiet=()=>{};'],
 'sound-stays-awake':['now=null;sound?.suspend?.()','now=null'],
 'pause-forgets-the-place':['at=here();for(const s of run.sources)','for(const s of run.sources)'],
 'silent-without-sound':['r.silent=sound.state!==\'running\'}','}'],
 'end-has-no-return':['if(from>=last()-.2)from=0;',''],
 'button-plays-twice':["if(on.closest?.('button'))return false;",''],
 'field-loses-its-keys':["on.localName==='input'&&on!==bar",'false'],
 'pens-over-another-player':['[...players.values()].some(p=>!p.element.hidden)','false'],
 'closed-plays-on':['quit();rest();closed=true','closed=true'],
 'starts-within-the-sentence':['t-from>8?t-2:from','t'],
 'minute-name-is-a-place':['!!hit&&!places[hit[0]].head','!!hit'],
 'click-from-the-word':['sentence(i,wordAt(i,String(to).length))[0]','wordAt(i,String(to).length)'],
 'choosing-words-plays':['!(getSelection()?.isCollapsed??true)','false'],
 'found-word-loses-its-colour':["&&!n.parentElement.closest('mark')",''],
 'film-place-lost-on-return':['(back||found===null?left.get(keyOf(file)):0)','0'],
 'left-film-place-before-the-found-one':['back||found===null?','true?'],
 'one-behind-plays':['behind(lately.element)?','false?'],
 'one-behind-is-marked':['!playing||behind(root)','!playing'],
 'place-lost-on-return':['own.aim(was||(','own.aim(0||('],
 'left-place-before-the-found-one':['been||!file.at?left.get(key):0','left.get(key)'],
 'last-sentence-stays-marked':['h=new Highlight());h.clear();','h=new Highlight());if(!ranges)h.clear();'],
 'last-played-forgotten':['now=lately=me;','now=me;lately??=me;'],
 'next-match-unheard':['free();own.go(before(hit))','free()'],
};
if(process.env.JSR_PLAY_PLANT){
 const [a,b]=plants[process.env.JSR_PLAY_PLANT]||[];
 assert.ok(a&&js.split(a).length===2,'known, unique mutation');js=js.replace(a,()=>b);
}
const up=k=>({configurable:true,get(){return k.call(this)}});
Object.defineProperties(Node.prototype,{parentElement:up(function(){return this.up}),localName:up(function(){return this.name}),length:up(function(){return this.own.length})});
Node.prototype.getContext=function(){return {drawImage:i=>(this.drawn??=[]).push(i.src)}};
const RATE=48000,HALF=RATE/2;

// sound: 'running', 'none' where the computer has nothing that makes any, 'stuck' where it never begins.
function scene(sound='running'){
 const {document}=page([]),sent=[],hears={},s={now:0,sent,document,played:[],stopped:0};let frames=[],waits=[],context=null;
 class Audio{
  constructor(){if(sound==='none')throw Error('no sound');context=s.context=this;this.state=sound==='stuck'?'suspended':'running';this.destination={}}
  get currentTime(){return this.state==='running'?s.now:0} resume(){if(sound!=='stuck')this.state='running';return Promise.resolve()} suspend(){this.state='suspended'}
  createBuffer(_,n){const d=[new Float32Array(n),new Float32Array(n)];return {seconds:n/RATE,getChannelData:k=>d[k]}}
  createBufferSource(){const one={connect(){},start(at){one.at=at;s.played.push(one)},stop(){s.stopped++},ended:false};return one}
 }
 const text=n=>n.name==='#text'?[n]:n.kids.flatMap(text);
 class Range{setStart(n,o){this.a=[n,o]}setEnd(n,o){this.b=[n,o]}selectNodeContents(n){this.of=n}getBoundingClientRect(){return {top:100,bottom:120}}
  toString(){let out='';for(const t of text(this.of||this.a[0])){if(t===this.b[0])return out+t.own.slice(this.a?.[0]===t?this.a[1]:0,this.b[1]);out+=t.own}return out}}
 Object.assign(document,{createRange:()=>new Range(),createTreeWalker(n){const all=text(n);return {nextNode:()=>all.shift()||null}},caretPositionFromPoint:()=>s.caret});
 const c=vm.createContext({console:{error(e){if(sound==='running')throw e}},document,hear:(k,f)=>{hears[k]=f},devicePixelRatio:1,atob,performance:{now:()=>s.now*1000},AudioContext:Audio,
  Image:class{constructor(){this.complete=true;this.naturalWidth=640;this.naturalHeight=360}},requestAnimationFrame:f=>frames.push(f),cancelAnimationFrame(){},
  setTimeout:f=>waits.push(f),clearTimeout(){},queueMicrotask:f=>f(),getComputedStyle:()=>({position:'absolute'}),ResizeObserver:class{observe(){}disconnect(){}},
  Highlight:class extends Set{get said(){return this.size?[...this].map(String):null}},CSS:{highlights:new Map()},getSelection:()=>({isCollapsed:!s.chosen}),Event:class{constructor(type){this.type=type}}});
 c.window=c;c.ipc={postMessage:t=>{const m=JSON.parse(t);if(m.kind==='play')sent.push(m.ask)}};vm.runInContext(js,c);
 const draw=()=>{const all=frames;frames=[];all.forEach(f=>f())};
 return Object.assign(s,{c,draw,
  asked:op=>sent.filter(a=>a.op===op),last:op=>sent.findLast(a=>a.op===op),
  tell:(player,op,data)=>hears.play({player,op,...data}),
  // The clock goes on, in steps as the window paints; whatever sound is over says so. Out of sight nothing is painted.
  pass(seconds,seen=true){for(let i=0;i<Math.round(seconds*20);i++){s.now+=.05;if(seen)draw();for(const p of s.played)if(!p.ended&&p.onended&&p.at+p.buffer.seconds<=s.now){p.ended=true;p.onended()}}},
  // The native side: a part for each that was asked for, until the file is over.
  serve(player,{pictures=true,until=Infinity,run=s.last('start').run}={}){
   s.served??={};const start=s.last('start');
   for(let most=99;;most--){const n=s.served[run]??0;if(!most||s.sent.filter(a=>a.op==='more'&&a.run===run).length<=n)return n;s.served[run]=n+1;
    const at=start.at+n/2,over=at>=until;s.tell(player,'part',{run,pictures:over||!pictures?[]:Array.from({length:15},(_,k)=>n+'.'+k),sound:over?'':QUIET})}
  },
  wait:()=>{const all=waits;waits=[];all.forEach(f=>f())},
 });
}
const QUIET=Buffer.alloc(HALF*4).toString('base64');
const settle=()=>new Promise(done=>setImmediate(done));
function film(s,about={},file={},on={}){
 const host=new Node('div');s.document.body.append(host);
 const v=s.c.FileView.open(host,{handle:'s:1',name:'a.mp4',kind:'video',plays:true,words:[],level:'live',...file},on),id=s.last('open').player,find=c=>host.querySelectorAll('.'+c);
 if(about)s.tell(id,'opened',{seconds:100,pictures:true,sound:true,found:null,said:null,...about});
 const line=find('fvTime')[0],bar=line?.querySelector('input'),press=line?.querySelector('button');
 return {host,v,id,find,line,bar,press,clock:()=>find('fvClock')[0].textContent,drawn:()=>find('fvStage')[0].kids[0].drawn||[],big:find('fvPlay')[0],
  still:()=>s.tell(id,'still',{at:0,png:'AA=='}),key:(key,target=host.querySelector('.fvScroll'),more={})=>host.kids[0].fire('keydown',{key,target,...more}),
  go(t){bar.value=String(t);bar.oninput();bar.onchange()},
  marks:()=>find('fvFinds')[0].kids.map(m=>+m.style['--at'])};
}

test('an opened video stands at the place that was found, with a mark, and plays only when it is asked to',()=>{
 const s=scene(),f=film(s,{found:37.5});f.still();s.pass(1);
 assert.deepEqual(s.asked('start'),[]);assert.equal(s.context,undefined);
 assert.equal(s.last('still').at,37.5);assert.equal(f.clock(),'0:37');assert.deepEqual(f.marks(),[.375]);assert.equal(f.big.hidden,false);
 f.big.click();assert.equal(s.last('start').at,37.5);assert.equal(f.big.hidden,true);assert.equal(f.press.textContent,'Pause');
});
test('it opens where it stood before, as a share of its length',()=>{
 const s=scene(),f=film(s,{},{state:{v:1,form:'pages',page:1,top:.8,zoom:0}});f.still();
 assert.equal(f.clock(),'1:20');assert.deepEqual({...f.v.state()},{v:1,form:'pages',page:1,top:.8,zoom:0});
});
test('the pictures follow the sound, and a part that comes late moves both',()=>{
 const s=scene(),f=film(s);f.still();f.press.click();s.serve(f.id);
 const begin=s.played[0].at;while(s.now<begin+1)s.pass(.05);s.serve(f.id);
 const shown=()=>{const [n,k]=f.drawn().at(-1).split(',')[1].split('.').map(Number);return n/2+k/30};
 assert.ok(Math.abs(shown()-(s.now-begin))<.07,shown()+' at '+(s.now-begin));
 // Nothing comes for a long while, then it goes on.
 s.pass(6);const n=s.played.length;s.serve(f.id);const late=s.played[n];assert.ok(late.at>=s.now,'not in the past');s.pass(.3);
 const spoken=n/2+(s.now-late.at);assert.ok(Math.abs(shown()-spoken)<.09,shown()+' beside '+spoken);
});
test('it asks a little ahead only, and goes on where nobody looks',()=>{
 const s=scene(),f=film(s);f.still();f.press.click();
 assert.ok(s.serve(f.id)<=8,'about three seconds');
 for(let i=0;i<40;i++){s.pass(.25,false);s.serve(f.id)}
 assert.ok(s.served[s.last('start').run]>=20,'ten seconds later there is more');
});
test('one plays at a time, and nothing keeps the sound awake afterwards',()=>{
 const s=scene(),a=film(s),b=film(s,{},{handle:'s:2'});a.still();b.still();
 a.press.click();s.serve(a.id);s.pass(1);b.press.click();
 assert.equal(s.last('stop').player,a.id);assert.equal(a.press.textContent,'Play');assert.equal(b.press.textContent,'Pause');assert.equal(s.context.state,'running');
 b.press.click();assert.equal(b.press.textContent,'Play');assert.equal(s.context.state,'suspended');
});
test('what is opened in its own program is not heard here as well',()=>{
 const s=scene(),f=film(s);s.c.FileView.quiet();f.still();f.press.click();s.serve(f.id);s.pass(1);s.c.FileView.quiet();
 assert.equal(s.last('stop').player,f.id);assert.equal(f.press.textContent,'Play');assert.equal(f.clock(),'0:00');
});
test('paused it stands where it was heard, and goes on from there',()=>{
 const s=scene(),f=film(s);f.still();f.go(20);f.press.click();s.serve(f.id);s.pass(2);f.press.click();
 assert.equal(f.clock(),'0:21');const n=s.asked('start').length;f.press.click();assert.equal(s.asked('start').length,n+1);assert.ok(Math.abs(s.last('start').at-21.94)<.1,s.last('start').at);
});
test('what still comes of an earlier place is not played',()=>{
 const s=scene(),f=film(s);f.still();f.press.click();const old=s.last('start').run;s.serve(f.id);s.pass(.5);
 f.bar.value='60';f.bar.oninput();assert.equal(f.clock(),'1:00','the hand leads');f.bar.onchange();
 assert.equal(s.last('start').at,60);const n=s.played.length;s.tell(f.id,'part',{run:old,pictures:[],sound:QUIET});assert.equal(s.played.length,n);
});
test('at its end it stands still, and Play begins anew',()=>{
 const s=scene(),f=film(s,{seconds:1});f.still();f.press.click();
 for(let i=0;i<10;i++){s.serve(f.id,{until:1});s.pass(.2)}
 assert.equal(f.press.textContent,'Play');assert.equal(f.clock(),'0:01');f.press.click();assert.equal(s.last('start').at,0);
});
test('a computer without sound still shows its videos',async()=>{
 for(const kind of ['none','stuck']){
  const s=scene(kind),f=film(s);f.still();const n=f.drawn().length;f.press.click();s.serve(f.id);await settle();s.wait();await settle();s.pass(.5);
  assert.ok(f.drawn().length>n,kind);assert.equal(f.press.textContent,'Pause');
 }
});
test('the keys play, stop and go five seconds on; a button and a field keep theirs',()=>{
 const s=scene(),f=film(s);f.still();f.go(50);
 f.key('ArrowRight');assert.equal(f.clock(),'0:55');f.key('ArrowLeft');f.key('ArrowLeft');assert.equal(f.clock(),'0:45');
 f.key(' ');assert.equal(s.asked('start').length,1);f.key(' ',undefined,{repeat:true});assert.equal(f.press.textContent,'Pause');f.key(' ');assert.equal(f.press.textContent,'Play');
 f.key(' ',f.press);assert.equal(s.asked('start').length,1,'the button does it itself');
 const field=new Node('input');f.host.kids[0].append(field);f.key(' ',field);f.key('ArrowRight',field);assert.equal(s.asked('start').length,1);assert.equal(f.clock(),'0:45');
});
test('closed or put away it is silent, and its helper goes',()=>{
 for(const leave of [f=>f.v.close(),f=>f.v.level('off')]){
  const s=scene(),f=film(s);f.still();f.press.click();s.serve(f.id);s.pass(.3);const n=s.played.filter(p=>!p.ended).length;leave(f);
  assert.equal(s.stopped,n);assert.equal(s.last('close').player,f.id);s.sent.length=0;s.pass(1);assert.deepEqual(s.sent,[]);
 }
});
test('what lies over the files knows whether the line of a player is there',()=>{
 const s=scene(),there=()=>s.document.documentElement.classList.contains('fvPlays');assert.equal(there(),false);
 const f=film(s);assert.equal(there(),true);f.v.close();assert.equal(there(),false);
 const g=film(s,null);assert.equal(there(),false,'not before it can be played');s.tell(g.id,'failed',{message:'No'});assert.equal(there(),false);
});
test('what cannot be played says so and offers its own program',()=>{
 const s=scene(),ran=[],f=film(s,null,{},{first:{id:'original',name:'Open original',run:()=>ran.push(1)}});
 s.tell(f.id,'failed',{message:'This can’t be played here'});
 const note=f.find('fvNote')[0];assert.equal(note.hidden,false);assert.match(note.textContent,/This can’t be played here/);assert.equal(f.big.hidden,true);
 note.querySelectorAll('button').find(b=>b.textContent==='Open original').click();assert.deepEqual(ran,[1]);
});
test('a sound that nobody has read has the line alone',()=>{
 const s=scene(),said=[],f=film(s,{pictures:false},{name:'a.wma',kind:'other',handle:'s:3'},{ready:()=>said.push('ready')});
 assert.deepEqual(said,['ready']);assert.deepEqual(s.asked('still'),[]);assert.equal(f.big.hidden,false);
});

// ---- a recording with its words: two minutes, each below its time
const FIRST='We met at noon. The boat was late again. Nobody minded.',SECOND='Tickets are sold out. The boat leaves at two.';
function heard(s,hits,at=0,file={}){
 const root=new Node('div'),sheet=new Node('div'),scroll=new Node('div'),said=[0,1].map(m=>[m,[FIRST,SECOND][m].split(' ').map((_,i)=>1000+i*500)]);s.document.body.append(root);root.append(scroll);scroll.append(sheet);
 const texts=['0:00',FIRST,'1:00',SECOND],state={hits,at},nodes=texts.map((t,i)=>{const n=new Node(i%2?'p':'h6'),k=t.indexOf('boat');if(k<0||!i%2)n.append(new Node('#text',t));else{const m=new Node('mark');m.append(new Node('#text','boat'));n.append(new Node('#text',t.slice(0,k)),m,new Node('#text',t.slice(k+4)))}sheet.append(n);return n});
 const h=s.c.FileView.kit.heard(root,{handle:'s:1',name:'talk.mp3',...file},{},{blocks:()=>texts.map((t,i)=>[i%2?'p':'h',t]),words:i=>texts[i],hits:()=>state.hits,at:()=>state.at,line:()=>1,done:()=>true,node:i=>nodes[i],bring(){},sheet,scroll,
  index:n=>nodes.findIndex(k=>k.contains(n))});
 h.open();const id=s.last('open').player;s.tell(id,'opened',{seconds:120,pictures:false,sound:true,found:null,said});
 return {h,id,nodes,sheet,clock:()=>root.querySelector('.fvClock').textContent,marks:()=>root.querySelector('.fvFinds').kids.map(m=>Math.round(m.style['--at']*1200)/10),press:root.querySelector('button'),state,said:()=>s.c.CSS.highlights.get('fvSaid')?.said??null};
}
const hit=(i,t,w)=>{const a=t.indexOf(w);return [i,0,a]};
test('a found word is heard with its sentence, the next match moves there, and the time above a minute is no place',()=>{
 const s=scene(),r=heard(s,[hit(1,FIRST,'boat'),[2,0,0],hit(3,SECOND,'boat')]);
 r.press.click();assert.equal(s.last('start').at,3,'"The boat was late again." begins with the fifth word');
 assert.deepEqual(r.marks(),[3.5,63.5]);r.h.chosen(hit(3,SECOND,'boat'));assert.equal(s.last('start').at,63);
 const n=s.asked('start').length;r.h.chosen([2,0,0]);assert.equal(s.asked('start').length,n);
});
test('a press on a sentence plays it, choosing words does not',()=>{
 const s=scene(),r=heard(s,[]),last=r.nodes[1].kids.at(-1);
 s.caret={offsetNode:last,offset:last.own.indexOf('again')};s.chosen=true;r.sheet.fire('click',{button:0,target:r.nodes[1]});assert.deepEqual(s.asked('start'),[]);
 s.chosen=false;r.sheet.fire('click',{button:0,target:r.nodes[1]});assert.equal(s.last('start').at,3);
});
test('the sentence that is heard stands out, and a found word in it keeps its own colour',()=>{
 const s=scene(),r=heard(s,[hit(1,FIRST,'boat')]);r.press.click();s.serve(r.id,{pictures:false});s.pass(.5);
 assert.equal(r.said().join('|'),'The | was late again.');s.pass(2.2);assert.equal(r.said().join('|'),'Nobody minded.');r.press.click();assert.equal(r.said(),null);
});
test('a recording is come back to where it was left, but a place found in it is where it begins',()=>{
 const s=scene(),file={identity:'i-talk'},one=heard(s,[],0,file);one.press.click();const from=s.last('start').at;s.serve(one.id,{pictures:false,until:9});s.pass(4);const at=one.clock();assert.notEqual(at,'0:00');one.h.close();
 // Another opening of the same file, by whatever number it goes now.
 const two=heard(s,[],0,{...file,handle:'s:2'});assert.equal(two.clock(),at);two.h.close();
 const found=heard(s,[hit(3,SECOND,'boat')],0,{...file,handle:'s:3',at:{line:4}});assert.equal(found.clock(),'1:03');found.h.close();found.h.open();
 s.tell(s.last('open').player,'opened',{seconds:120,pictures:false,sound:true,found:null,said:[0,1].map(m=>[m,[FIRST,SECOND][m].split(' ').map((_,i)=>1000+i*500)])});assert.equal(found.clock(),'1:03','put away for a moment it stays where it was');
 assert.equal(heard(s,[],0,{identity:'i-other'}).clock(),'0:00');assert.ok(Number.isFinite(from));
});
test('a video is come back to where it was left, from wherever it is opened, but a place found in it is where it begins',()=>{
 const s=scene(),one=film(s,{},{identity:'i-sea'});one.go(40);one.still();assert.equal(one.clock(),'0:40');one.v.close();
 const two=film(s,{},{identity:'i-sea',handle:'s:7'});assert.equal(two.clock(),'0:40');two.v.close();
 const found=film(s,{found:12},{identity:'i-sea',handle:'s:8'});assert.equal(found.clock(),'0:12');found.v.close();
 assert.equal(film(s,{},{identity:'i-other'}).clock(),'0:00');
});
test('of two that lie over each other the one behind neither begins to play by a key nor marks its words',()=>{
 const s=scene(),one=film(s),two=film(s),pane=n=>n.host.classList;one.big.click();one.press.click();
 pane(one).add('behind');assert.equal(s.c.FileView.again(),true);assert.deepEqual([one.line.dataset.on,two.line.dataset.on],['','1'],'the one in sight');
 pane(two).add('behind');two.press.click();assert.equal(s.c.FileView.again(),false);
 const r=heard(s,[]);r.press.click();s.serve(r.id,{pictures:false});s.pass(1.5);assert.ok(r.said());
 const over=r.sheet.up.up;over.classList.add('behind');s.pass(.2);assert.equal(r.said(),null);over.classList.remove('behind');s.pass(.2);assert.ok(r.said());
});
test('a key pressed where nothing is typed goes on with what was played last, as long as it is there',()=>{
 const s=scene(),again=()=>s.c.FileView.again();assert.equal(again(),false);const g=film(s),f=film(s);assert.equal(again(),false,'nothing was played yet');
 g.big.click();f.big.click();assert.equal(f.line.dataset.on,'1');f.press.click();assert.equal(f.line.dataset.on,'');assert.equal(again(),true);assert.equal(f.line.dataset.on,'1');assert.equal(again(),true);assert.equal(f.line.dataset.on,'');
 f.v.close();assert.equal(again(),false);
});
test('the words of a recording look like those of any text: no style of another view is used for them',()=>{
 const s=scene(),r=heard(s,[]),own=r.sheet.up.up.className.split(' ').filter(c=>/^fv/.test(c));assert.ok(own.includes('fvHeard'),own.join());
 const {readFileSync,readdirSync}=require('node:fs'),dir=require('node:path').join(__dirname,'../view');
 for(const f of readdirSync(dir).filter(f=>f.endsWith('.css')&&f!=='play.css'))assert.doesNotMatch(readFileSync(dir+'/'+f,'utf8'),/\.fvHeard\b/,f);
 assert.doesNotMatch(readFileSync(dir+'/slide.css','utf8'),new RegExp('\\.(?:'+own.filter(c=>c!=='fvTimed').join('|')+')\\b'));
});
