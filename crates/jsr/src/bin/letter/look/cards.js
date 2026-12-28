'use strict';
// What a card on the ground shows: its file as it looks, by itself as high as what is in it, or as high as a hand made it.
// Pages, slides, tables, photos and videos are drawn, only for the cards in sight and no larger than they are seen; until
// then, and for every other file, there stand its words. Which part of a page it is, is a handful of numbers (view/cutout.js)
// that the native side keeps, so that a card is as high at once as it will be, and shows a found place again.
window.Cards=(()=>{
 const STILL=2,HELD=60,WIDE=300,WIDER=472,HIGH=236,LEAST=44,MOST=1400,TALLEST=2.2,SIDE=18,BELOW=14,SHARP=1.25,TWICE=2,LATER=3e4;
 const LOST=['gone','away','waiting','left-out'],open=f=>f.state==='same'||f.state==='changed',{FULL}=FileView.kit;
 const SLIDES=['pptx','ppt','odp'],PAGED=['pdf','docx',...SLIDES],HEAVY=['docx',...SLIDES],SHEETS=()=>FileView.kit.sheets||[];
 const waiting=[],standing=[],silent=new Set();let late=null,busy=0,host=null,resized=()=>{};
 // `f.film`: how high the pictures are of a video that plays on its card though nobody looked at it before.
 const photo=f=>f.type==='picture'||f.type==='video'||!!f.film,whole=f=>photo(f)||SLIDES.includes(f.type),sheet=f=>SHEETS().includes(f.type);
 const plays=f=>!!f.plays&&!f.excerpt&&open(f);
 const pictured=f=>!f.excerpt&&open(f)&&!f.film&&host.pictures()&&(sheet(f)?FileView.covers(f.type):FileView.shows(f.type)&&(photo(f)||PAGED.includes(f.type)));
 const tabled=f=>!f.excerpt&&!!f.about?.rows?.length;
 // Read before and changed since: its last words stand there until it is read again.
 const worded=f=>!!(f.about?.head||f.about?.says||f.about?.rows?.[0]),speaks=f=>worded(f)&&!f.said?.note,waits=f=>f.state==='waiting'&&worded(f);
 const kindOf=f=>f.excerpt?'slip':!open(f)&&LOST.includes(f.state)&&!waits(f)?'lost':f.film?'photo':pictured(f)?photo(f)?'photo':'look':tabled(f)?'table':'text';
 const size=f=>({w:!f.said&&tabled(f)&&f.about.rows[0].length>3?WIDER:WIDE,h:HIGH});

 // ---- names: the ending says only what kind it is
 // A mail is called by its subject, also one that was saved as a file of its own.
 // Of a film or a recording that says nothing yet its folder says no more than its name.
 const HEARD=/\.(?:mp[34]|m4[av]|mov|mkv|webm|avi|mpe?g|wmv|3gp|wav|flac|og[agv]|opus|aac|aiff?|wma)$/iu,mailIn=f=>f.mail||f.about?.mail||null,saved=f=>!f.mail&&!!f.about?.mail,nameOf=(f,label)=>saved(f)?subjectOf(f.about.mail):label.name;
 const mailOf=f=>{const m=mailIn(f);return [senderName(m.from),mailDay(m.date)].filter(Boolean).join(', ')};
 function named(name,mail){
  const at=name.lastIndexOf('.'),end=!mail&&at>0&&name.length-at<=6?name.slice(at):'',says=make('bdi','cardName');
  says.append(make('span','',end?name.slice(0,at):name));if(end)says.append(make('small','',end));return says;
 }
 function title(f,label,small){
  if(f.said)return about(f,label,small);
  const mail=mailIn(f);
  const t=make('button','spaceGrip'+(small?' small':''));t.type='button';
  t.append(named(nameOf(f,label),mail));
  if(label.more)t.append(make('small','cardMore',label.more));
  if(mail)t.append(make('small','cardMore',mailOf(f)));
  return t;
 }
 // What an assistant says of a file: its day, what it is, and below that its name, unless it begins with it.
 const noted=(f,label)=>!!f.said?.note&&!f.said.note.startsWith(nameOf(f,label));
 function about(f,label,small){
  const t=make('button','spaceGrip told'+(small?' small':'')),day=Made.day(f.said,f.group);t.type='button';
  if(day)t.append(make('small','cardDay',day));
  t.append(named(f.said.note||nameOf(f,label),f.said.note||mailIn(f)));
  if(noted(f,label))t.append(make('small','cardMore',nameOf(f,label)));
  return t;
 }
 function table(rows){
  const box=make('div','cardRows'),t=make('table');
  const number=x=>/^[-+(]?[€$£]?\s?[\d.,'’ ]+\s?[%€$£)]?$/u.test(x);
  const many=Math.max(...rows.map(r=>r.length));
  rows.forEach((row,i)=>{const r=make('tr');Array.from({length:many},(_,k)=>row[k]||'').forEach((x,k)=>{const c=make(i?'td':'th','',x);if(number(x)||!i&&rows.slice(1).some(o=>o[k])&&rows.slice(1).every(o=>!o[k]||number(o[k])))c.className='num';r.append(c)});t.append(r)});
  box.append(t);return box;
 }
 function from(f,label){
  const page=f.passage?.page,said=make('span','cardFrom'),name=make('bdi','cut',f.mail?label.name:label.name.replace(/\.[^.]{1,5}$/u,''));
  said.append(name);if(page)said.append(make('span','',t('Page {page}',{page})));return said;
 }
 // What the card is called where it can't be seen.
 const called=(f,label)=>f.excerpt?t('“{words}” from {file}',{words:(f.passage?.words||t('Passage')).slice(0,160),file:f.passage?.page?t('{file}, page {page}',{file:label.name,page:f.passage.page}):label.name}):(f.said?.note?f.said.note:'')+(noted(f,label)?', ':'')+(noted(f,label)||!f.said?.note?nameOf(f,label):'')+(label.more?', '+label.more:'')+(mailIn(f)?', '+mailOf(f):'')+(f.said?.day?', '+Made.day(f.said):'')+(f.state==='changed'||!f.excerpt&&waits(f)?', '+t('changed'):'');

 // Only what it shows decides whether a card is built anew.
 const sign=(f,label)=>JSON.stringify([kindOf(f),f.state,label.name,label.more,f.about,f.passage,f.mail,f.read,f.state==='changed',host.pictures(),f.said,f.group,f.elsewhere,plays(f),f.film]);
 function fill(c,label){
  const f=c.f;if(c.play&&!plays(f))hush(c);
  const now=sign(f,label);if(c.sign===now)return false;
  c.sign=now;c.face=null;c.cut=false;empty(c);
  const kind=c.kind=kindOf(f),inner=make('div','cardIn');
  c.node.className='spaceCard '+kind+(f.state==='changed'?' changed':'')+(c.node.classList.contains('picked')?' picked':'');
  if(kind==='slip'){
   c.name=make('button','spaceGrip');c.name.type='button';c.name.append(make('span','cardWords',f.passage?.words||(f.state==='checking'?'':t('Left-out passage'))));
   inner.append(c.name);if(LOST.includes(f.state))inner.append(note(f,true));if(f.name)inner.append(from(f,label));
  }else{
   c.name=title(f,label,kind==='photo');
   if(kind==='photo'||kind==='look'){c.face=make('div','cardFace');empty(c);inner.append(...(kind==='photo'?[c.face,c.name]:[c.name,c.face]))}
   else{
    inner.append(c.name);
    if(kind==='lost')inner.append(note(f,true));
    if(speaks(f))inner.append(said(f));
    else if(!f.said?.note&&open(f)&&f.parent&&!mailIn(f)&&!HEARD.test(f.name))inner.append(make('div','cardSays',f.parent));
   }
  }
  const words=called(f,label);c.name.setAttribute('aria-label',words);
  c.name.setAttribute('aria-keyshortcuts','Enter ArrowLeft ArrowRight ArrowUp ArrowDown Delete');
  c.name.dataset.tip=f.excerpt?label.name:f.full||'';
  const out=make('button','sign cardOut');out.type='button';out.append(host.icon('clear'));out.dataset.tip=t('Take out of the Space');out.setAttribute('aria-label',f.excerpt?t('Take this passage out of the Space'):t('Take {file} out of the Space',{file:words}));
  out.onclick=e=>{e.stopPropagation();host.out(f.handle)};
  const corner=make('span','cardCorner');corner.dataset.tip=t('Drag to resize');corner.setAttribute('aria-hidden','true');
  if((f.state==='changed'||waits(f))&&!f.excerpt){const word=make('small','cardNew',t('Changed'));word.dataset.tip=waits(f)?Item.STATES.waiting[1]:t('The file has new contents since you last read it here.');c.name.append(word)}
  const over=player(c,words),held=over?.contains(document.activeElement)?document.activeElement:null;
  c.node.replaceChildren(inner,...(over?[over]:[]),out,corner);held?.focus({preventScroll:true});c.inner=inner;c.old=true;return true;
 }

 // ---- a video or a recording plays on its card (view/play.js). Over a picture lies the sign that plays it; any other card has
 // that sign in a line at its foot. What plays stays as it is while the card around it is built anew.
 function player(c,words){
  if(!plays(c.f)){c.over=null;return null}
  if(!c.over){
   c.over=make('div','cardPlays');const b=c.start=make('button','cardStart');b.type='button';b.append(host.icon('play'));b.dataset.tip=t('Play');b.onclick=()=>start(c);
   c.over.append(b,make('div','cardTrack'));
  }
  c.start.setAttribute('aria-label',t('Play')+': '+words);return c.over;
 }
 const hush=c=>{const one=c.play;c.play=null;delete c.f.film;one?.close()},bare=c=>!!c.failed&&!c.f.film;
 function start(c){
  const f=c.f,box=c.over,held=()=>box.contains(document.activeElement);
  c.no?.remove();c.no=null;
  c.play=FileView.card(box,{handle:f.handle,identity:f.identity,name:f.name,kind:f.type,words:f.words||f.found?.words||[],at:f.at||null,state:f.at?null:f.view||null},{
   // From now on it goes on where it was left, no longer where it was found.
   opened(){const on=held();c.f.at=null;box.classList.add('on');if(on)box.querySelector('.fvTime button')?.focus({preventScroll:true})},
   shaped(ratio){if(c.pic||c.kind==='photo'&&!bare(c))return;c.f.film=ratio;host.anew(c)},
   kept(view){host.view(c.f,view)},
   closed(why){
    if(!c.play)return;const on=held(),shown=c.f.film;c.play=null;box.classList.remove('on');delete c.f.film;
    // A card has room for what is wrong. The reason stands in its tip, and in the opened file.
    if(why){const [words,more]=toldOf(why.message),[,short,rest]=words.match(/^(.+?)\. (.+)$/su)||[,words,more];c.no=make('div','cardNo');unshown(c.no,short,rest,host.first(f.handle));box.append(c.no);host.check(f.handle)}
    if(on)c.start.focus({preventScroll:true});if(shown||why)host.anew(c);
   }});
 }
 function said(f){if(tabled(f))return table(f.about.rows);const says=make('div','cardSays'+(f.type==='code'?' lines':''));if(f.about.head)says.append(make('b','',f.about.head));if(f.about.says)says.append(make('span','',f.about.says));return says}
 function note(f,short){const box=host.lost(f.handle);if(short)box.classList.add('short');return box}

 // ---- one rule for how high: as high as what is in it, at most as much as is taken in at a glance; or as a hand made it,
 // up to all there is. A photo and a slide are whole by themselves.
 // Of a page only that part shows on which something stands, in line with the name above it.
 function place(c){
  const f=c.f,w=c.spot.w,s=f.film?{ratio:f.film}:f.face;
  if(sheet(f)){const high=w*(s?.ratio||.7);return {wide:w,x:0,y:0,high,all:high,own:high}}
  if(whole(f)){
   // One that is very high stands whole in the middle, and a small one is not blown up.
   const ratio=s?.ratio||(photo(f)?.7:.6),high=w*Math.min(ratio,TALLEST),wide=Math.min(high/ratio,(c.pic?.least||1/0)*TWICE);
   return {wide,x:(wide-w)/2,y:(wide*ratio-high)/2,high:wide*ratio,all:high,own:high};
  }
  // Not seen yet: about as most pages are.
  const [l,t,r,b]=s?.cut||[.12,.08,.88,.92],ratio=s?.ratio||1.41;
  const part=(l,r,beside)=>{
   const full=l<=0&&r>=1,[wide,left]=full?[w,0]:broad(w,l,r,beside),high=wide*ratio;
   const x=full?0:clamp(l*wide-left,0,wide-w),y=t*high,all=Math.max(40,Math.min(high,b*high+BELOW)-y);
   return {wide,x,y,high,all,own:Math.min(all,w*FULL)};
  };
  let now=part(l,r,s?.beside);
  // What the person drew or typed in the margin beside it is not cut. More of the page is seen then, and maybe one more note.
  const drawn=drawnOn(c),lie=drawn.length?Ink.lie(drawn,{turn:c.pic?.paper?.turn,ratio}):[];
  for(let i=0,a=l,d=r;lie.length&&i<3;i++){
   const till=(now.y+(c.spot.own?Math.min(c.spot.h,now.all):now.own))/now.high,seen=lie.filter(m=>m[3]>t&&m[1]<till);
   const left=clamp(Math.min(a,...seen.map(m=>m[0])),0,1),right=clamp(Math.max(d,...seen.map(m=>m[2])),0,1);
   if(left===a&&right===d)break;
   [a,d]=[left,right];now=part(a,d);
  }
  return now;
 }
 const drawnOn=c=>(c.f.strokes||[]).filter(one=>one.page===(c.f.face?.page||c.pic?.paper?.page));
 // Room at both sides, but of a column no more than is empty there: nothing of the next one is seen.
 function broad(w,l,r,beside){
  const [a,b]=beside||[1,1],of=wide=>[Math.min(SIDE,a*wide),Math.min(SIDE,b*wide)];let wide=(w-2*SIDE)/(r-l),sides=of(wide);
  for(let i=0;i<4;i++){wide=(w-sides[0]-sides[1])/(r-l);sides=of(wide)}
  return [Math.max(w,wide),sides[0]];
 }
 // With less room below it a picture is smaller, and still whole.
 const smaller=(p,tall,w)=>{const k=tall/p.all;return {...p,wide:p.wide*k,x:(p.wide*k-w)/2,y:p.y*k,high:p.high*k,all:tall}};
 // The part of its page behind the card, and what was found on it.
 function lay(c){
  const p=c.at;if(!c.pic||!p)return;
  Object.assign(c.pic.page.style,{left:-p.x+'px',top:-p.y+'px',width:p.wide+'px',height:p.high+'px'});
  c.pic.lay?.(p);
  if(c.pic.marked===c.f.face)return;
  c.pic.marked=c.f.face;const pc=n=>n*100+'%';
  c.pic.marks.replaceChildren(...(c.f.face?.marks||[]).map(([l,t,r,b,dark])=>{const i=make('i',dark?'dark':'');Object.assign(i.style,{left:pc(l),top:pc(t),width:pc(r-l),height:pc(b-t)});return i}));
 }
 // `free`: how high the card of a picture may get for the cards below it.
 function measure(list,free){
  // The names grow with the distance: measured is what stands at full size.
  for(const c of list){uncut(c);c.node.classList.add('measured');c.node.classList.toggle('footed',!!c.over&&(!c.face||bare(c)));c.face?.classList.toggle('bare',bare(c));c.node.classList.toggle('noFace',!!c.face&&bare(c));if(c.face)c.face.style.height=bare(c)?'':'0px'}
  // Larger type takes no room from the cards below: a name gets what it needs, the words after it end sooner.
  const larger=look.larger?new Map(list.filter(c=>c.kind==='text'||c.kind==='table').map(c=>[c,c.name.offsetHeight+12])):new Map();
  for(const c of larger.keys())c.node.classList.add('plain');
  const inner=list.map(c=>c.inner.offsetHeight);
  list.forEach((c,i)=>{
   const drawn=!!c.face&&!bare(c);c.at=drawn?place(c):null;c.face0=JSON.stringify(c.f.face||null);
   const all=inner[i]+(c.at?.all||0),own=drawn?inner[i]+c.at.own:c.kind==='slip'?all:Math.min(all,HIGH);
   // What says that its file is gone or changed says it above the next card, not under it.
   // A picture an assistant put there stays as high as it was laid out for, whatever comes to be known of it.
   const most=c.f.said&&c.face?Made.LIMIT*Math.max(1,c.spot.w/Made.WIDE):MOST,room=Math.min(most,(c.face||c.kind==='lost'||!c.f.excerpt&&waits(c.f))&&free?.(c)||most),high=c.spot.own&&!c.f.film?Math.min(c.spot.h,all):Math.min(Math.max(own,larger.get(c)||0),room);
   c.node.classList.remove('measured','plain');c.high=Math.max(c.f.said&&!c.spot.own?Made.low(c.f.said):LEAST,Math.round(high));c.old=false;c.whole=all;c.self=Math.min(own,most);
   c.tight=!c.spot.own&&c.self>room;
   if(c.at){const tall=Math.max(0,c.high-inner[i]);if(whole(c.f)&&!c.spot.own&&tall<c.at.all-1)c.at=smaller(c.at,tall,c.spot.w);c.face.style.height=tall+'px';lay(c)}
  });
 }

 // ---- a name with no room for all of it keeps its end, by which it differs from the next one
 // The line at the foot is no room for words.
 const below=c=>c.high-(c.node.classList.contains('footed')&&c.over?.offsetHeight||0);
 const says=c=>c.name.querySelector('.cardName'),end=name=>{const last=nameEnd(name),more=last.length<5?nameEnd(name.slice(0,-last.length)):'';return more.length+last.length<=12?more+last:last};
 // In how many lines it has to be told, or 0 where all of it is there.
 function lines(c){
  const s=says(c);c.full=false;if(!s)return 0;if(c.name.classList.contains('small'))return !c.f.said?.note&&s.scrollWidth>s.clientWidth+1?1:0;
  const {lineHeight,paddingTop}=getComputedStyle(c.name),line=parseFloat(lineHeight),day=c.name.querySelector('.cardDay')?.offsetHeight||0,room=Math.floor((below(c)-parseFloat(paddingTop)-day)/line+.1),fit=clamp(room,1,parseInt(getComputedStyle(s).webkitLineClamp)||4);
  // Near by the name of its file stands below it, and is not pushed out.
  const more=c.name.querySelector('.cardMore')?.offsetHeight;if(more)s.style.setProperty('--above',clamp(Math.floor((c.high-parseFloat(paddingTop)-day-more-3)/line+.1),1,4));
  // From afar a note has as many lines as its card has room for, and none that its edge cuts through.
  if(c.f.said?.note)s.style.setProperty('--room',clamp(room,1,3));
  // A name that fills its card has all of it. What an assistant says ends where its room ends.
  c.full=c.f.said?room<=Math.round(s.offsetHeight/line):room<4;if(c.f.said?.note)return 0;
  // The letters hang a little over their line, and that is no line more.
  return s.offsetHeight>fit*line+2||s.scrollHeight>s.clientHeight+line/2?fit:0;
 }
 function cut(c,n){
  const s=says(c),name=s.children[0],all=name.textContent,last=end(all);if(!last)return false;
  name.replaceChildren(make('span','nameHead',all.slice(0,-last.length)),make('span','nameTail',last));name.classList.add('keepEnd');s.classList.add('ends');s.classList.toggle('one',n<2);s.style.setProperty('--lines',n-1);c.cut=true;return c.full;
 }
 function uncut(c){if(!c.cut)return;const s=says(c),name=s.children[0];c.cut=false;name.textContent=name.textContent;name.classList.remove('keepEnd');s.classList.remove('ends','one');c.node.classList.remove('named')}

 // What no longer fits at this distance fades away below.
 function fade(cards){
  // From afar a name is larger, and the picture it stands below smaller.
  for(const c of cards)if(c.over){c.over.style.height=c.at?c.face.offsetHeight+'px':'';if(c.at)c.over.style.setProperty('--named',c.name.offsetHeight+'px')}
  const all=cards.filter(c=>c.inner),list=all.filter(c=>!c.face);all.forEach(uncut);
  for(const c of list)c.node.classList.remove('more','named');
  // A page simply ends where its card does: only words fade, and a name alone does not.
  const over=new Set(list.filter(c=>c.inner.offsetHeight>c.high+2)),short=all.map(lines);
  for(const c of over)c.node.classList.add(c.inner.children.length<2?'named':'more');
  // Then the name has all of the card.
  all.forEach((c,i)=>{if((short[i]?cut(c,short[i]):c.f.said&&c.full&&over.has(c))&&!c.face){c.node.classList.remove('more');c.node.classList.add('named')}});
 }

 // ---- pictures of the cards in sight, two at a time, the nearest to the middle first. `c.pic` is the one that stands,
 // `c.next` the one being drawn: it is seen only once it is there. Until then there stands what the card has.
 function want(cards){
  waiting.length=0;for(const c of cards)c.play?.look();
  for(const c of cards)if(c.face&&!c.f.film&&(!c.pic||c.shown!==shows(c.f)||needs(c)>c.sharp*SHARP)&&!c.failed&&!c.next)waiting.push(c);
  next();
 }
 const shows=f=>JSON.stringify([f.read,f.face?.page||null]);
 // How many dots of the screen its page is wide.
 const needs=c=>(c.at?.wide||c.spot.w)*host.zoom();
 function next(){
  while(busy<STILL&&waiting.length){
   const c=waiting.shift();if(!c.node.isConnected||!c.face||!c.at)continue;
   const f=c.f,box=make('div','cardPage coming'),mine={end(){if(c.next===mine){c.next=null;busy--;next()}},close(){mine.v?.close();box.remove();mine.end()}};
   busy++;c.next=mine;c.shown=shows(f);c.sharp=needs(c);c.face.append(box);
   const failed=(why,slow)=>{
    // The picture it has says more than a reason.
    if(c.pic?.v===mine.v&&mine.v)empty(c);else mine.close();
    if(!c.pic){c.failed=true;comes(c);const says=make('div','cardSays',told(why?.message)||Item.STATES.failed[0]);c.face?.replaceChildren(...(speaks(f)?[said(f)]:[]),says);resized(c)}
    if(!c.asked){c.asked=true;host.check(f.handle)}
    // A busy computer is no reason for good: once more, when that may be over.
    if(slow&&!c.pic&&!c.again){c.again=true;slowly(()=>{if(!c.failed||!c.node.isConnected)return;c.failed=false;empty(c);resized(c);if(host.seen(c)){waiting.push(c);next()}},LATER)}
   };
   // `page`: what is as large as the page, with the marks over it. `v`: what has to be closed later, if anything.
   const stands=(page,more,face)=>{
    c.pic?.close();for(const n of [...c.face.children])if(n!==box)n.remove();
    const marks=make('div','fvMarks');c.inked=null;c.pic={page,marks,close(){this.v?.close();box.remove()},...more};page.append(marks);box.classList.remove('coming');comes(c);
    if(face&&JSON.stringify(face)!==JSON.stringify(f.face)){f.face=face;c.shown=shows(f);host.face(f,face)}
    standing.splice(0,standing.length,...standing.filter(o=>o!==c),c);
    for(const old of standing.slice(0,-HELD))if(!host.seen(old))empty(old);
    resized(c);ink(c);mine.end();
   };
   if(sheet(f)){
    const wide=WIDER,stage=make('div','cardSheet');box.append(stage);
    mine.v=FileView.cover(stage,{handle:f.handle,name:f.name,kind:f.type,wide,high:wide,words:[],lines:[],at:null},{
     ready({high}){stands(box,{v:mine.v,lay(p){stage.style.transform='scale('+p.wide/wide+')'}},{page:1,ratio:round(high/wide),cut:[0,0,1,1],marks:[]})},failed:()=>failed({message:''})});
    continue;
   }
   const cut={page:f.face?.page||f.found?.page||1,wide:c.at.wide,x:0,y:0},frame=make('div','cardView');box.append(frame);
   mine.v=FileView.open(frame,{handle:f.handle,name:f.name,kind:f.type,words:f.face?[]:f.found?.words||[],at:f.face?null:f.found||null,state:null,level:'still',small:host.zoom(),cut},{
    ready(){
     // What took too long was asked for again by the view itself.
     const no=box.querySelector('.fvPage>.fvNote');if(no)return failed({message:no.textContent},no.classList.contains('slow'));
     // Too heavy to be shown as it looks: its words say more than a page of them would.
     const s=mine.v.shot?.();if(!s)return failed({message:worded(f)?'':undefined});
     // What was kept is of no such page as this: then the beginning.
     if(f.face&&(f.face.page!==s.page||Math.abs(f.face.ratio/s.ratio-1)>.02)){f.face=f.found=null;mine.close();resized(c);waiting.push(c);return next()}
     const face=f.face||faceOf(f,s);
     // A picture needs nothing behind it. What is built of letters is laid out by its view.
     if(s.image){box.replaceChildren(s.image);mine.v.close();stands(box,{paper:paperOf(s,s.up),least:photo(f)?dotsOf(s.image)/host.zoom()/FileView.kit.dots():0},face)}
     else{const over=make('div','cardOver');box.append(over);stands(over,{paper:paperOf(s,0),v:mine.v,lay(p){mine.v.cut({page:face.page,wide:p.wide,x:p.x,y:p.y})}},face)}
    },failed,trouble:failed});
  }
 }
 const round=n=>Math.round(n*1e4)/1e4,dotsOf=image=>image.naturalWidth||0;
 // What a card shows of a page that stands: all of a photo or a slide, of any other page the part that says something.
 function faceOf(f,s){
  const all=whole(f),{cutout,marksOf}=FileView.kit,hit=s.found[s.at]?.[0]||null,part=all?{cut:[0,0,1,1]}:cutout({...s,hit});
  return {page:s.page,ratio:round(s.ratio),cut:part.cut.map(round),...(part.beside?{beside:part.beside.map(round)}:{}),marks:(hit?marksOf(s.found,s.at,s.w,s.h):[]).map(m=>m.map(round))};
 }
 const comes=c=>{c.face?.classList.remove('waits','late');silent.delete(c.face)};
 // How the page of a card lies there: which one, how often it was turned to stand upright, and where its words are.
 const paperOf=(s,turn)=>({page:s.page,turn,ratio:turn%2?1/s.ratio:s.ratio,words:s.words.map(([l,t,r,b])=>[l/s.w,t/s.h,r/s.w,b/s.h])});
 // What the person drew on that page, as it is on the opened one.
 function ink(c){
  const all=c.f.strokes?Strokes.seen(c.f.strokes):null;if(!c.pic||c.inked===all)return;c.inked=all;c.pic.ink?.remove();c.pic.ink=null;
  const own=(all||[]).filter(one=>one.page===c.pic.paper?.page);if(own.length)c.pic.page.append(c.pic.ink=Ink.page(own,c.pic.paper));
  // Something in the margin came or went: another part of the page is shown.
  if(c.at&&!whole(c.f)&&!sheet(c.f)&&c.f.face&&place(c).wide!==c.at.wide)resized(c);
 }
 // Without a picture there stand its words, or that it is being opened. Words that were read off a scan or a
 // photo may be nonsense, and its page says the same: they stand there only if no picture comes.
 function empty(c){
  const i=standing.indexOf(c);if(i>=0)standing.splice(i,1);
  const was=c.pic;c.pic=null;was?.close();c.next?.close();
  if(!c.face)return;
  const words=speaks(c.f)&&!c.f.scanned&&!photo(c.f);c.face.replaceChildren(...(words?[said(c.f)]:[]));c.face.classList.add('waits');
  // One clock for all of them: a hundred cards that each wait by themselves cost a picture each.
  if(!words){silent.add(c.face);late||=slowly(()=>{late=null;for(const face of silent)face.classList.add('late');silent.clear()},1000)}
 }
 function card(f){
  const c={f,node:make('article','spaceCard'),spot:{...f.spot},high:f.spot.h,sign:null,pic:null,next:null};
  c.node.dataset.handle=f.handle;return c;
 }
 function drop(c){hush(c);const i=waiting.indexOf(c);if(i>=0)waiting.splice(i,1);empty(c);c.node.remove()}
 return {init(given,changed){host=given;resized=changed},make:card,fill,measure,fade,want,drop,size,faceOf,ink,stale(c){c.sign=null;c.failed=c.asked=c.again=false}};
})();
