'use strict';
// A video or a recording is played where it stands. The native side (play.rs) sends finished pictures and bare sound, half
// a second each time it is asked; here they are put together again, by the clock of the sound. `player` is the line at the
// foot of the file: play, the place, the length, and a mark for each place that was found. A video and what nobody has read
// yet stand in `film`; a recording that was heard keeps its words, and `heard` ties them to the line. On a card of the Space
// it is `FileView.card`. One thing plays at a time.
{
const {kit}=FileView,{make,clamp,dots,placed,refused}=kit;
// Samples and pictures a second, how far ahead it asks and unpacks, how far an arrow goes, all in seconds.
const RATE=48000,PICTURES=30,AHEAD=3,UNPACK=.4,STEP=5,MARKS=300,SLOW=500,SHARP=1.25;
const players=new Map();let serial=0,runs=0,sound=null,now=null,lately=null;
const send=ask=>window.ipc.postMessage(JSON.stringify({kind:'play',ask}));
hear('play',data=>players.get(data.player)?.receive(data));
// What lies over the files makes room for such a line (look/draw.css), not for one on a card.
const room=()=>document.documentElement?.classList.toggle('fvPlays',[...players.values()].some(p=>!p.element.hidden&&!p.card));
// For whatever is about to play elsewhere.
FileView.quiet=()=>now?.stop();
// Play or pause, for a key pressed where nothing else would come of it: what plays, else what played last and still is there.
// Of two files that lie over each other the one behind stays still: then it is the one in sight. So does a card under a file.
const behind=n=>!!n.closest?.('.behind,[inert]');
FileView.again=()=>{const one=now||lately&&(behind(lately.element)?[...players.values()].find(p=>!p.element.hidden&&!behind(p.element)):lately);if(!one)return false;one.toggle();return true};
// Where each was left, in seconds, as long as the window is open.
const MOST=200,left=new Map(),keyOf=file=>file.identity||file.handle;
function leave(key,at){left.delete(key);if(at>0)left.set(key,at);if(left.size>MOST)left.delete(left.keys().next().value)}
const two=n=>String(n).padStart(2,'0'),timed=s=>{s=Math.max(0,Math.floor(s));const h=Math.floor(s/3600),m=Math.floor(s/60)%60;return (h?h+':'+two(m):m)+':'+two(s%60)};
const seconds=()=>performance.now()/1000;
// The sound of the computer is woken by the hand that pressed Play, not later: else the page may not.
function wake(){try{sound??=new AudioContext({sampleRate:RATE});sound.resume()}catch(e){console.error(e)}}
// A card that is opened as a file hands over its place, and that it plays.
let card=null,handed=null;
function taken(file){const one=!file.card&&handed?.handle===file.handle?handed:null;if(one)handed=null;return one}

// on: opened(about), pictured(image) for one that is to be seen, moved(at,playing) with every picture of the window while
// it plays and whenever it comes to stand elsewhere, failed({message,why}), wide(): how wide its picture is seen.
function player(file,on){
 const id=++serial;let about=null,at=0,run=null,held=false,closed=false,spent=false,asked=Infinity,most=0,before=0;
 const line=make('div','fvTime grows'),clock=make('span','fvClock'),track=make('div','fvTrack'),bar=make('input'),finds=make('div','fvFinds'),length=make('span','fvClock');
 const press=sign('play',Commands.name('start'),Commands.tip('start',t('Play')),()=>toggle());
 line.setAttribute('role','group');line.setAttribute('aria-label',t('Player'));finds.setAttribute('aria-hidden','true');
 bar.type='range';bar.min=0;bar.step=.1;bar.value=0;bar.setAttribute('aria-label',t('Place',null,'in a recording'));track.append(finds,bar);line.append(press,clock,track,length);line.hidden=true;

 // The place that is heard now, not the one that was sent: so picture and sound can't part.
 const time=r=>r.silent?seconds():sound.currentTime,last=()=>about?.seconds||Infinity;
 const here=()=>run&&run.begin!==null?Math.min(run.from+Math.max(0,time(run)-run.begin),last()):at;
 function show(){
  const place=held?+bar.value:here(),on=!!run,late=on&&run.begin===null&&performance.now()-run.asked>SLOW;
  if(!held)bar.value=place;
  const said=late?t('Opening…'):timed(place);if(clock.textContent!==said){clock.textContent=said;bar.setAttribute('aria-valuetext',timed(place))}
  if(on===(line.dataset.on==='1'))return;
  line.dataset.on=on?'1':'';press.replaceChildren(icon(on?'pause':'play'),make('span','sr',on?t('Pause'):t('Play')));press.dataset.tip=Commands.tip('start',on?t('Pause'):t('Play'));
 }
 const tell=()=>{show();on.moved?.(here(),!!run)};
 function quit(){if(!run)return;at=here();for(const s of run.sources){s.onended=null;try{s.stop()}catch{}}run=null}
 function stop(){if(!run)return;quit();send({op:'stop',player:id});rest();tell()}
 // Nothing keeps the sound of the computer awake while nothing plays.
 function rest(){if(now===me){now=null;sound?.suspend?.()}}
 // Not every file says how long it is: then its end is known only from having been there.
 function play(from=spent?0:here()){
  if(!about||closed)return;if(from>=last()-.2)from=0;spent=false;
  if(now!==me)now?.stop();quit();now=lately=me;at=from;
  if(about.sound)wake();
  run={id:++runs,from,begin:null,until:0,pictures:[],sources:[],asked:performance.now(),waits:false,over:false,silent:!about.sound||!sound};
  begin(from);tell();requestAnimationFrame(tick);
 }
 function begin(at){asked=wide();send({op:'start',player:id,run:run.id,at,wide:asked});feed()}
 const toggle=()=>run?stop():play();
 function go(t){t=clamp(t,0,last());spent=false;if(run)return play(t);at=t;tell();still()}
 const still=()=>{if(about?.pictures&&!run){asked=Infinity;send({op:'still',player:id,at})}};
 // Pictures are made no larger than they are seen, and larger ones once they are seen much larger and that rests. What is in
 // hand plays on, and they join it behind: nothing of the sound is lost.
 const wide=()=>Math.ceil((on.wide?.()||0)*dots());
 function look(){
  const now=wide(),rests=now===before;before=now;if(asked>=most||now<=asked*SHARP)return;
  if(!run)still();else if(rests&&!run.over){run.id=++runs;run.waits=false;begin(run.from+run.until)}
 }
 function feed(){
  const r=run;if(!r||r.over||r.waits||r.begin!==null&&r.until-(time(r)-r.begin)>AHEAD)return;
  r.waits=true;send({op:'more',player:id,run:r.id});
 }
 async function take(data){
  const r=run;if(!r||data.run!==r.id)return;
  const bytes=Uint8Array.from(atob(data.sound),c=>c.charCodeAt(0)),n=bytes.length>>2;
  if(r.begin===null){
   // A computer without anything that makes sound still shows its videos.
   if(!r.silent&&sound.state!=='running'){await Promise.race([sound.resume().catch(()=>{}),new Promise(done=>setTimeout(done,1500))]);if(run!==r||data.run!==r.id)return;r.silent=sound.state!=='running'}
   r.begin=time(r)+.06;
  }
  r.waits=false;
  if(!n&&!data.pictures.length){r.over=true;return}
  const from=r.until;r.until+=Math.max(n/RATE,data.pictures.length/PICTURES);
  // Come too late, all of it moves back, rather than picture and sound parting.
  const gap=time(r)-r.begin-from;if(gap>0)r.begin+=gap+.05;
  if(n&&!r.silent){
   const pcm=new Int16Array(bytes.buffer,0,n*2),part=sound.createBuffer(2,n,RATE);
   for(let k=0;k<2;k++){const own=part.getChannelData(k);for(let i=0;i<n;i++)own[i]=pcm[i*2+k]/32768}
   const s=sound.createBufferSource();s.buffer=part;s.connect(sound.destination);s.start(r.begin+from);r.sources.push(s);
   // The window may be out of sight, and then nothing is painted: the sound itself asks for more.
   s.onended=()=>{r.sources.splice(r.sources.indexOf(s),1);if(run===r){feed();ended()}};
  }
  data.pictures.forEach((p,k)=>r.pictures.push({at:from+k/PICTURES,data:p,image:null}));
  most=data.most||0;look();feed();
 }
 function ended(){
  const r=run;if(!r?.over||time(r)-r.begin<r.until-.02)return false;
  quit();
  // Nothing comes from there on, though something may before it.
  if(!r.until&&r.from&&!about.seconds){play(0);return true}
  at=about.seconds||r.from+r.until;spent=!about.seconds;send({op:'stop',player:id});rest();tell();return true;
 }
 function tick(){
  const r=run;if(!r||closed)return;
  if(r.begin!==null){
   const t=time(r)-r.begin;let next=null;
   for(const p of r.pictures){if(p.at>t+UNPACK)break;if(!p.image){p.image=new Image();p.image.src='data:image/jpeg;base64,'+p.data;p.data='';p.image.decode?.().catch(()=>{})}}
   for(let i=r.pictures.length-1;i>=0;i--)if(r.pictures[i].at<=t&&r.pictures[i].image?.complete){next=r.pictures[i].image;r.pictures.splice(0,i+1);break}
   if(next?.naturalWidth)on.pictured?.(next);
   if(ended())return;
   feed();
  }
  tell();requestAnimationFrame(tick);
 }
 function receive(data){
  if(closed)return;
  if(data.op==='opened'){
   about=data;line.hidden=false;const long=about.seconds||0;bar.max=long;bar.hidden=length.hidden=!long;length.textContent=timed(long);room();
   on.opened(about);
  }else if(data.op==='still'){
   if(run)return;const image=new Image();image.src='data:image/png;base64,'+data.png;
   const done=()=>{if(!run&&!closed)on.pictured?.(image)};if(image.decode)image.decode().then(done,()=>{});else done();
  }else if(data.op==='part')take(data).catch(e=>{console.error(e);stop()});
  else if(data.op==='failed'){quit();rest();about=null;line.hidden=true;players.delete(id);room();on.failed(data)}
 }
 bar.oninput=()=>{held=true;show();if(!run){at=+bar.value;still()}};
 bar.onchange=()=>{if(!held)return;held=false;go(+bar.value)};
 // Space, and the arrows. A button keeps its own Space, a field all its keys.
 function keys(ev){
  const on=ev.target;if(!about||on.localName==='input'&&on!==bar)return false;
  if(Commands.is('start',ev)){if(on.closest?.('button'))return false;if(!ev.repeat)toggle()}
  else if(Commands.is('ahead',ev))go(here()+(ev.key==='ArrowLeft'?-STEP:STEP));
  else return false;
  ev.preventDefault();ev.stopPropagation();ev.stopImmediatePropagation?.();return true;
 }
 const me={
  card:!!file.card,element:line,play,stop,toggle,go,keys,here,look,on:()=>!!run,receive,
  aim(t){at=clamp(t,0,last());spent=false;show();still()},
  found(list){
   const long=about?.seconds;finds.replaceChildren(...(long?list.slice(0,MARKS):[]).map(t=>{const m=make('i');m.style.setProperty('--at',clamp(t/long,0,1).toFixed(5));return m}));
  },
  close(){if(closed)return;quit();rest();closed=true;if(lately===me)lately=null;players.delete(id);room();send({op:'close',player:id});line.remove()},
 };
 players.set(id,me);send({op:'open',player:id,handle:file.handle});return me;
}

// ---- a video, and what can be played though nobody has read it: its picture, or nothing but the sign that plays it
// Its place is kept as a share of its length, on its one page.
// How wide a picture of this shape (its height by its width) is seen that stands whole in there.
const within=(box,shape)=>{const {width,height}=box.getBoundingClientRect();return shape?Math.min(width,height/shape):width};
const PLACE=placed('pages',['page'],0,1);
kit.film=function(host,file,on={}){
 const stage=make('div','fvStage'),canvas=make('canvas'),big=make('button','fvPlay');
 stage.append(canvas,big);big.type='button';big.setAttribute('aria-label',t('Play'));canvas.hidden=big.hidden=true;let own=null;
 const {v,say,root,scroll,note,moved,use,begin}=kit.life(host,file,on,' fvFilm fvTimed',stage,{
  start,receive:()=>false,empty(){away();canvas.hidden=big.hidden=true;note.hidden=true},
  waits:()=>!v.ready,stands:()=>v.ready&&!!own,place:()=>PLACE.at({page:1},v.long?own.here()/v.long:0,0),put:to,
  marks(){},counter(){},differ(){},zoom(){},step(){},counted:()=>({at:0,count:0,more:false}),keys:ev=>own?.keys(ev),
  tells(){v.pair?.said({kind:'video',parts:[]})},ends(){grows.disconnect();away()},gone:false,
 },{long:0});
 const again=()=>{if(v.closed)return;v.failed=false;away();start()};
 const grows=new ResizeObserver(()=>own?.look());grows.observe(stage);
 function away(){if(own&&v.ready)leave(keyOf(file),own.here());own?.close();own=null}
 function to(state){if(own&&PLACE.sound(state)&&v.long)own.go(state.top*v.long)}
 function stand(){if(v.ready)return;v.ready=true;note.hidden=true;root.classList.add('fvReady');say('ready',{pages:1,landed:'exact'});v.pair&&v.pair.said({kind:'video',parts:[]})}
 function start(){
  let back=PLACE.kept(v.last,file.state);const from=taken(file);v.ready=false;
  own=player(file,{
   opened(about){
    v.long=about.seconds||0;const found=about.found;if(found!==null)own.found([found]);
    // A card that was never opened stands where it was found, and that is no place it was left at.
    if(back&&found!==null&&Math.abs(back.top*v.long-found)<.1)back=null;
    own.aim(from?.at??((back||found===null?left.get(keyOf(file)):0)||(back?.top?back.top*v.long:found??0)));big.hidden=false;if(!about.pictures)stand();
    if(from?.on)own.play();
   },
   pictured(image){
    const w=image.naturalWidth,h=image.naturalHeight;if(canvas.width!==w||canvas.height!==h){canvas.width=w;canvas.height=h}
    canvas.getContext('2d').drawImage(image,0,0);canvas.hidden=false;stand();
   },
   moved(at,playing){big.hidden=playing;if(!playing&&v.ready)moved()},
   wide:()=>within(stage,canvas.hidden?0:canvas.height/canvas.width),
   failed(data){v.failed=true;v.ready=false;own=null;canvas.hidden=big.hidden=true;refused(note,data,on.first,again);say('failed',{message:data.message})},
  });
  root.append(own.element);
 }
 big.onclick=canvas.onclick=()=>{use();own?.toggle();scroll.focus({preventScroll:true})};
 return begin({chosen:()=>null,go:to,bring:()=>null,spot:()=>null,stand(){},stop:()=>own?.stop()});
};

// ---- a recording that was heard: its words know when they were said
// text: what the view of its words lends: blocks(), words(i), hits(), at(), line(), node(i), index(node), bring(what), sheet, scroll.
const SENTENCE=30;
kit.heard=function(root,file,on,text){
 let own=null,said=null,long=0,places=null,known=false,from=null,aimed=false,led=false,shown=null,been=false;const key=keyOf(file);
 const words=i=>places[i].words??=[...text.words(i).matchAll(/\S+/gu)].map(m=>[m.index,m.index+m[0].length]);
 // Each block belongs to a minute. Where there are several each has its time above it, else there is only one.
 function know(){
  if(places||!said?.length)return;let m=-1,k=0;const all=text.blocks(),headed=all.some(b=>b[0]==='h');places=[];
  all.forEach((b,i)=>{const head=b[0]==='h';if(head||!headed&&m<0){m++;k=0}places.push({minute:m,first:k,head});if(!head)k+=words(i).length});
  if(places.some(p=>!said[p.minute]))places=null;
 }
 const second=(i,n)=>{const p=places[i],[minute,all]=said[p.minute];return minute*60+(p.head?0:(all[Math.min(p.first+n,all.length-1)]||0)/1000)};
 const wordAt=(i,offset)=>Math.max(0,words(i).findLastIndex(([from])=>from<=offset));
 // The sentence a word stands in, as the first and the last of its words.
 function sentence(i,n){
  const all=words(i),t=text.words(i),ends=k=>/[.?!…]["”’»)]*$/u.test(t.slice(...all[k]));let a=n,b=n;
  while(a>0&&!ends(a-1))a--;while(b<all.length-1&&!ends(b))b++;
  if(b-a>=SENTENCE){a+=Math.floor((n-a)/SENTENCE)*SENTENCE;b=Math.min(b,a+SENTENCE-1)}
  return [a,b];
 }
 const wordOf=([i,k])=>{const hit=text.hits().filter(h=>h[0]===i)[k];return hit?wordAt(i,hit[2]):0};
 // Where to begin to hear a found word: with its sentence, unless that began long before.
 const before=hit=>{const n=wordOf(hit),t=second(hit[0],n),from=second(hit[0],sentence(hit[0],n)[0]);return Math.max(0,t-from>8?t-2:from)};
 // The time above a minute is not said in it.
 const spoken=hit=>!!hit&&!places[hit[0]].head;
 function marks(){if(own&&places)own.found(text.hits().filter(spoken).map(h=>second(h[0],wordAt(h[0],h[2]))))}
 // The first place: that of the chosen match, else where the file stands.
 function ready(){
  if(!own||!known||!text.done())return;know();
  // Words that nobody can tell the time of: a card plays without them.
  if(!places){file.card?.(own,long);return}
  root.classList.add('fvHeard');marks();if(aimed)return;aimed=true;
  if(from){from=null;return}
  const hit=text.hits()[text.at()],i=Math.min(text.line(),places.length)-1,was=been||!file.at?left.get(key)||(PLACE.kept(file.state)?.top||0)*long:0;own.aim(was||(spoken(hit)?before(hit):i>0?second(i,0):0));file.card?.(own,long);
 }
 function mark(ranges){
  if(!globalThis.Highlight||!globalThis.CSS?.highlights)return;
  // Always the same one: WebKit paints anew what goes out of it, but not where a whole one is taken away.
  let h=CSS.highlights.get('fvSaid');if(!h)CSS.highlights.set('fvSaid',h=new Highlight());h.clear();for(const r of ranges||[])h.add(r);
 }
 // The letters a to b of a block, piece by piece. A found word in it keeps its own colour.
 function rangesOf(i,a,b){
  const walk=document.createTreeWalker(text.node(i),4),all=[];
  for(let n,from=0;from<b&&(n=walk.nextNode());from+=n.length)if(a<from+n.length&&!n.parentElement.closest('mark')){const r=document.createRange();r.setStart(n,Math.max(0,a-from));r.setEnd(n,Math.min(n.length,b-from));all.push(r)}
  return all;
 }
 // The sentence that is heard now stands out, and stays in sight unless the hand went elsewhere.
 function follow(t,playing){
  if(!places)return;if(!playing||behind(root)){if(shown){shown=null;mark(null)}return}
  if(shown&&t>=shown.from&&t<shown.to)return;
  const m=said.findIndex(([minute])=>minute===Math.floor(t/60)),k=m<0?-1:said[m][1].findLastIndex(ms=>ms/1000<=t%60+.05);
  if(k<0){shown={from:t,to:m<0?(Math.floor(t/60)+1)*60:Math.floor(t/60)*60+(said[m][1][0]||0)/1000};return mark(null)}
  const i=places.findLastIndex(p=>p.minute===m&&!p.head&&p.first<=k),n=k-places[i].first,[a,b]=sentence(i,n),next=b+1<words(i).length?second(i,b+1):Infinity;
  shown={from:second(i,a),to:Math.min(next,(Math.floor(t/60)+1)*60)};
  const all=rangesOf(i,words(i)[a][0],words(i)[b][1]),r=all[0];mark(all);if(!r||led)return;
  const at=r.getBoundingClientRect(),box=text.scroll.getBoundingClientRect();if(at.top<box.top+8||at.bottom>box.bottom-60)text.bring(r);
 }
 const lead=()=>{led=true},free=()=>{led=false};
 text.scroll.addEventListener('wheel',lead,{passive:true});
 // A press on a sentence, not the end of choosing words.
 text.sheet.addEventListener('click',ev=>{
  if(!own||!places||ev.button||!(getSelection()?.isCollapsed??true)||ev.target.closest?.('button,a,summary'))return;
  const c=document.caretPositionFromPoint?.(ev.clientX,ev.clientY),r=c?null:document.caretRangeFromPoint?.(ev.clientX,ev.clientY),node=c?.offsetNode||r?.startContainer,i=node?text.index(node):-1;if(i<0)return;
  const to=document.createRange();to.selectNodeContents(text.node(i));to.setEnd(node,c?c.offset:r.startOffset);
  free();own.play(places[i].head?second(i,0):second(i,sentence(i,wordAt(i,String(to).length))[0]));
 });
 return {
  open(){
   aimed=known=false;said=places=shown=null;from=taken(file);
   own=player(file,{opened(about){said=about.said;long=about.seconds||0;known=true;own.aim(from?.at??0);if(from?.on)own.play();ready()},moved:follow,
    failed(data){
     own=null;if(file.failed)return file.failed(data);const [words,why]=[told(data.message),told(data.why)],box=make('div','fvTime grows fvMute');unshown(box,words,why,on.first);root.append(box);
    }});
   root.classList.add('fvTimed');root.append(own.element);own.element.addEventListener('pointerdown',free);
  },
  close(){if(own&&aimed){leave(key,own.here());been=true}own?.close();own=null;mark(null);for(const n of [...root.children])if(n.classList.contains('fvMute'))n.remove()},
  // All its words are there; other ones are marked; one of them was gone to.
  ready,redrawn(){places=null;shown=null;ready();},
  chosen(hit){if(own&&places&&aimed&&spoken(hit)){free();own.go(before(hit))}},
  keys:ev=>!!own?.keys(ev),
 };
};

// ---- on a card of the Space (look/cards.js): the same player, smaller. Nothing of it is there before Play is pressed, and one
// card has it at a time. What was read of a recording lies unseen behind its card: by it a found word is heard in its place.
// host: what lies over the card. on: opened(), shaped(ratio) of its pictures, kept(view) where it stands now, closed(why).
FileView.card=function(host,file,on){
 card?.close();handed=null;wake();
 const key=keyOf(file),box=make('div','cardPlayer'),canvas=make('canvas');let own=null,view=null,long=0,closed=false,ready=false,shape=0;
 canvas.hidden=true;box.append(canvas);host.append(box);
 const told=slowly(()=>box.classList.add('late'));
 function begin(){
  if(ready||closed)return;ready=true;told();box.classList.remove('late');box.classList.add('ready');box.append(own.element);on.opened?.();own.play();
 }
 // Where it stands is kept with its card, as if it had been open.
 function keep(){if(!ready)return;leave(key,own.here());if(long)on.kept?.(PLACE.at({page:1},own.here()/long,0))}
 const failed=data=>{if(!closed)me.close({message:data?.message||'',why:data?.why})};
 const me={handle:file.handle,on:()=>!!own?.on()||!ready,resting:()=>!me.on(),here:()=>ready?own.here():null,
  keys:ev=>!!own?.keys(ev),look:()=>own?.look(),
  close(why=null){
   if(closed)return;keep();closed=true;told();if(card===me)card=null;
   if(view)view.close();else own?.close();if(!now)sound?.suspend?.();box.remove();on.closed?.(why);
  }};
 card=me;box.addEventListener('keydown',me.keys);
 if(file.kind==='sound'){
  const back=make('div','cardHeard');back.setAttribute('aria-hidden','true');back.inert=true;box.append(back);
  view=FileView.open(back,{...file,plays:true,level:'live',card(player,seconds){own=player;long=seconds;begin()},failed},{failed,trouble:failed});
 }else{
  own=player({...file,card:true},{
   opened(about){
    long=about.seconds||0;const state=PLACE.kept(file.state);
    own.aim(state&&long?state.top*long:about.found??(left.get(key)||0));if(about.found!==null)own.found([about.found]);begin();
   },
   pictured(image){
    const w=image.naturalWidth,h=image.naturalHeight;if(canvas.width!==w||canvas.height!==h){canvas.width=w;canvas.height=h}
    canvas.getContext('2d').drawImage(image,0,0);canvas.hidden=false;if(shape!==h/w){shape=h/w;on.shaped?.(shape)}
   },
   // One that never was seen gives its card its shape only now: until then only the width of the card is known.
   moved(at,playing){if(ready&&!playing)keep()},wide:()=>within(box,box.closest('.footed')?0:shape),failed,
  });
 }
 return me;
};
FileView.hand=handle=>{if(card?.handle!==handle)return;const at=card.here(),on=card.on();card.close();handed={handle,at,on}};
// The ground is covered: what plays on a card would be heard with nothing there to stop it.
FileView.hush=()=>{if(card&&now?.card)now.stop()};
}
