'use strict';
// What every view of a file has in common: the words that are
// marked, the bar, the keys and the wheel, what is missing of a file, and what the native side is told.
{
const STATE=1,WORDS=16,MATCHES=5000;
const views=new Map(),shown={pages:true};let serial=0;
const send=ask=>window.ipc.postMessage(JSON.stringify({kind:'view',ask}));

// ---- matches: the same words the list marks, but across the pieces a page is painted in.
function pattern(words){
 if(words?.passage)return phrase(words.passage);
 const said=(words||[]).filter(w=>typeof w==='string').slice(0,WORDS).join(' ');
 return said?regexFor(said,new Set()):null;
}
// What is typed into the bar is looked for as it is: several words as they stand, 3,509.68 as one figure, also a sign
// that no search would find: £.
function written(text){
 if((text.match(/[\p{L}\p{N}]+/gu)||[]).length>1){const re=phrase(text);re.typed=true;return re}
 return pattern([text])||new RegExp(text.replace(/[\\^$.*+?()[\]{}|/]/gu,'\\$&').replace(/\s+/gu,'\\s+'),'gu');
}
// One passage as it stands, whatever breaks its lines.
function phrase(text){
 const all=String(text).match(/[\p{L}\p{N}]+/gu);if(!all)return null;
 const re=new RegExp(all.join('[^\\p{L}\\p{N}]+'),'giu');re.exact=true;return re;
}
// Letters a printer set as one piece.
const JOINED={'ﬀ':'ff','ﬁ':'fi','ﬂ':'fl','ﬃ':'ffi','ﬄ':'ffl','ﬅ':'st','ﬆ':'st'};
const parted=s=>String(s).replace(/[ﬀ-ﬆ]/gu,c=>JOINED[c]);
// The words of a page as one text, and for each of its characters where it came from.
// A word broken at the end of a line is joined, as the search joined it: not where it is known to stand apart.
function joined(words){
 let text='';const from=[];
 words.forEach((w,n)=>{
  if(w.before==='\n'&&!w.apart&&/\p{L}-$/u.test(text)&&/^\p{Ll}/u.test(w.text)){text=text.slice(0,-1);from.pop()}
  else for(const c of w.before){text+=c;from.push(null)}
  let i=0;for(const c of w.text){const all=JOINED[c]||c;for(let u=0;u<all.length;u++)from.push([n,i]);text+=all;i++}
 });
 return {text,from};
}
// A figure is none inside a longer one: 3,509.68 not in 13,509.68.
const inFigure=(text,m)=>[[m.index-1,m.index],[m.index+m[0].length-1,m.index+m[0].length]].some(two=>two.every(i=>/\p{N}/u.test(text[i]||'')));
function found(text,re){
 const all=[];if(!re)return all;re.lastIndex=0;
 for(const m of text.matchAll(re)){
  if(re.exact?re.typed&&inFigure(text,m):partOfLonger(text,m,re))continue;
  all.push([m.index,m.index+m[0].length]);if(all.length>=MATCHES)break;
 }
 return all;
}
// Tells whoever shows the view; what goes wrong there does not stop it.
const teller=on=>(name,...a)=>{try{on[name]?.(...a)}catch(e){console.error(e)}};
// Asks for a file. What comes back lets its helper go, once.
function asks(id,receive,ask){let on=true;views.set(id,{receive});send({op:'open',view:id,...ask});return ()=>{if(on){on=false;views.delete(id);send({op:'close',view:id})}}}
// Dots of the screen for each point of the window; more than three nobody sees.
const dots=()=>Math.min(window.devicePixelRatio||1,3);

// Whether the last thing a person did was done with the keyboard.
let keys=false;document.addEventListener?.('keydown',()=>{keys=true},true);

// ---- a place in a file, as it is kept: `form` is the kind of view, `counts` what it counts from 1, `top` how far
// down that begins (a share), `zoom` from least to most, 0 where it is as large as it comes.
const placed=(form,counts,least,most)=>{
 const sound=s=>s?.v===STATE&&s.form===form&&counts.every(k=>Number.isInteger(s[k])&&s[k]>=1)&&[s.top,s.zoom].every(Number.isFinite)&&s.top>=0&&s.top<=1&&(s.zoom===0||s.zoom>=least&&s.zoom<=most);
 return {sound,kept:(...all)=>all.find(sound)||null,at:(where,top,zoom)=>({v:STATE,form,...where,top:Math.round(clamp(top,0,1)*1e4)/1e4,zoom:Math.round(zoom*1e3)/1e3}),
  nearer:(zoom,how,step)=>clamp(zoom*(how==='in'?step:how==='out'?1/step:how),least,most)};
};
// Tells once that a hand used it, and where it stands once it rests; `told` gives nothing where it stands nowhere.
function follows(v,say,told){
 let still=0;return {use(){if(!v.used){v.used=true;say('used')}},moved(){clearTimeout(still);still=setTimeout(()=>{const at=!v.closed&&v.ready&&told();if(at)say('moved',at)},500)}};
}

// ---- where every view stands: what scrolls, the bar, and a note while there is nothing to see
function framed(host,file,kind,inner,waits){
 const root=make('div','fileView'+kind),scroll=make('div','fvScroll'),bar=make('div','fvBar grows'),note=make('div','fvNote unshown');
 scroll.setAttribute('role','document');scroll.setAttribute('aria-label',file.name||t('File'));
 scroll.append(inner);root.append(scroll,bar,note);host.replaceChildren(root);note.hidden=true;
 root.addEventListener('focusin',()=>root.classList.toggle('fvByKey',keys));root.addEventListener('pointerdown',()=>root.classList.remove('fvByKey'));
 setTimeout(()=>{if(waits()){note.textContent=t('Opening…');note.hidden=false}},400);
 return {root,scroll,bar,note,level:['still','off'].includes(file.level)?file.level:'live',
  // Only one that is live takes the keys.
  dress(level){root.classList.toggle('fvStill',level!=='live');scroll.tabIndex=level==='live'?0:-1}};
}

// While somebody types, nothing is taken in that nobody looks at yet.
const CALM=600,clock=()=>Date.now();let typed=0;
// The unseen words cost with every letter typed, as the page is painted anew: they rest until a second after the last one.
const HUSH=1000,root=document.documentElement?.classList;let hushed=0;
function speak(){clearTimeout(hushed);hushed=0;root?.remove('fvHush')}
function hush(){if(!hushed)root?.add('fvHush');clearTimeout(hushed);hushed=setTimeout(speak,HUSH)}
document.addEventListener?.('input',()=>{typed=clock();hush()},true);
document.addEventListener?.('pointerdown',()=>{keys=false;if(hushed)speak()},true);
const busy=()=>clock()-typed<CALM;

// ---- differences to another file, told from outside (view/pair.js): a list for each part of the
// file, in the order of its words. `absent` is the place of something that only the other file has.
const byPart=list=>{if(!list?.length)return null;const all=new Map();for(const d of list){const own=all.get(d.part);if(own)own.push(d);else all.set(d.part,[d])}for(const own of all.values())own.sort((a,b)=>a.from-b.from||a.to-b.to);return all};
const differs=(d,here,tag='span')=>{const n=make(tag,'fvDiffer '+d.kind+(d.n===here?' now':''));n.dataset.differ=d.n;return n};
const nowOf=(root,n)=>{for(const el of root.querySelectorAll('.fvDiffer'))el.classList.toggle('now',+el.dataset.differ===n)};

// Taken apart beside the window's own work, so that nothing moving waits for it.
function picture(data,then){
 const image=new Image(),url='data:image/png;base64,'+data.png,here=()=>then(image,url);image.src=url;image.alt='';
 if(image.decode)image.decode().catch(()=>{}).then(here);else here();
}

// ---- the bar, the keys and the wheel, the same for pages and for texts
function controls(root,scroll,bar,act){
 const button=(kind,name,tip,fn)=>sign(kind,name,tip,()=>{act.use();fn()}),size=(id,kind,by)=>button(kind,Commands.name(id),Commands.tip(id),()=>act.zoom(by));
 const pageOf=make(act.list?'button':'span','fvWhere'),matchOf=make('span','fvMatch'),split=()=>make('span','fvSplit'),line=split(),last=split();
 if(act.list){pageOf.type='button';pageOf.onclick=()=>{act.use();act.list()}}
 // To the mail before and after this one.
 const leaves=act.leaf?[button('back',t('Previous mail'),'',()=>act.leaf(-1)),button('forward',t('Next mail'),'',()=>act.leaf(1))]:[];for(const b of leaves)b.hidden=true;
 matchOf.setAttribute('aria-live','polite');
 const up=button('up',t('Previous match'),'',()=>act.step(-1)),down=button('down',t('Next match'),'',()=>act.step(1)),field=make('input');for(const n of [up,down,line])n.classList.add('fvMatch');
 field.type='search';field.placeholder=t('Find in this file');field.setAttribute('aria-label',field.placeholder);field.hidden=true;
 bar.append(field,matchOf,up,down,line,...leaves.slice(0,1),pageOf,...leaves.slice(1),last,size('smaller','minus','out'),size('larger','plus','in'),...(act.fit?[size('fit','fit','fit')]:[]));
 const turn=act.turn&&button('turn',t('Turn to the right'),'',act.turn);if(turn){turn.hidden=true;bar.append(turn)}
 bar.hidden=true;
 // One find needs no counting and no arrows; a word typed here is answered whatever comes.
 function show({page='',list,any,count,at,more,scan,mail}){
  const several=count>1;any=any&&(several||!field.hidden);
  if(turn)turn.hidden=!scan;
  if(leaves.length){pageOf.setAttribute('aria-live','polite');for(const [i,b] of leaves.entries()){b.hidden=!mail;b.disabled=!mail?.[i?'after':'before']}if(mail)pageOf.dataset.tip=mail.found?t('The mails of this mailbox that hold your words, best first'):t('All mails of this mailbox')}
  if(act.list)pageOf.disabled=!list;pageOf.textContent=page;pageOf.hidden=!page;line.hidden=!page||!any;last.hidden=!page&&!any;last.classList.toggle('fvMatch',!page);
  matchOf.hidden=!any;up.hidden=down.hidden=!several;
  const plus=more?'+':'';matchOf.textContent=!count?t('No match'):at&&several?t('{at} of {all}',{at:num(at),all:num(count)+plus}):many(count,'{n}{plus} match','{n}{plus} matches',{plus});
 }
 let typed=0;
 field.oninput=()=>{clearTimeout(typed);typed=setTimeout(()=>act.search(field.value.trim()),180)};
 function find(){act.use();root.classList.add('fvFinding');field.hidden=false;field.focus();field.select()}
 function unfind(){root.classList.remove('fvFinding');field.hidden=true;field.value='';act.search('');scroll.focus({preventScroll:true})}
 root.addEventListener('wheel',ev=>{
  if(!act.live())return;act.use();ev.stopPropagation();
  if(ev.ctrlKey||ev.metaKey){ev.preventDefault();const r=scroll.getBoundingClientRect();
   const lines=ev.deltaMode===1?ev.deltaY*16:ev.deltaY;act.zoom(Math.exp(-clamp(lines,-120,120)*.0016),ev.clientX-r.left,ev.clientY-r.top)}
 },{passive:false});
 root.addEventListener('pointerdown',()=>act.use());
 root.addEventListener('keydown',ev=>{
  if(!act.live()||ev.isComposing)return;
  const mod=ev.ctrlKey||ev.metaKey,key=ev.key,is=id=>Commands.is(id,ev);let mine=true;
  if(is('find'))find();
  else if(is('all')&&act.all&&ev.target!==field)act.all();
  else if(is('larger'))act.zoom('in');
  else if(is('smaller'))act.zoom('out');
  else if(is('fit'))act.zoom('fit');
  else if(ev.target===field&&key==='Enter')act.step(ev.shiftKey?-1:1);
  else if(key==='Escape'){if(!field.hidden)unfind();else act.leave()}
  else if(ev.target===scroll&&!mod&&!ev.altKey&&key==='Home')scroll.scrollTop=0;
  else if(ev.target===scroll&&!mod&&!ev.altKey&&key==='End')act.end();
  else if(ev.target===scroll&&!mod&&!ev.altKey&&['PageUp','PageDown','ArrowUp','ArrowDown','ArrowLeft','ArrowRight',' '].includes(key)){act.use();ev.stopPropagation();return}
  else mine=false;
  if(mine){act.use();ev.preventDefault();ev.stopPropagation()}
 });
 return {find,field,show};
}

// The file can't be shown: why, what anyone wants first of it (Item.first), and trying again where that may help.
function refused(note,data,first,again){
 const [words,more]=toldOf(data.message);
 unshown(note,words,told(data.why)||more,first,data.again&&{name:t('Try again'),run(){note.textContent=t('Opening…');again()}});note.hidden=false;
 // Whoever waits for the file to be drawn waits no longer.
 if(note.dispatchEvent)note.dispatchEvent(new Event('refused',{bubbles:true}));
}

// ---- what of the file is missing: one short line above it, nothing for a file read in full
function missing(l){
 const out=[],since=l?.mails&&mailDay(l.mails.since);if(!l)return out;
 if(l.mails)out.push(since?[t('Only mails from {day} on were read',{day:since}),t('This mailbox holds more text than JustSearch reads from one file. Older mails are not found.')]:
  [many(l.mails.count,'Only {n} mail was read','Only {n} mails were read'),t('This mailbox holds more text than JustSearch reads from one file. The other mails are not found.')]);
 if(l.cut)out.push([t('Only part of this file was read, the rest is not found')]);
 if(l.waiting)out.push([many(l.waiting,'{n} scanned page not read yet','{n} scanned pages not read yet'),t('Words on them are not found until then.')]);
 if(l.failed)out.push([many(l.failed,'{n} scanned page could not be read','{n} scanned pages could not be read'),t('Words on them are not found.')]);
 if(l.heavy)out.push([t('This file is too heavy to show as it looks'),t('It held the window up. These are its words.')]);
 if(l.unseen)out.push([t('Not seen on the last check'),t('This is what was read the last time.')]);
 return out;
}
function limits(root,l){
 for(const k of [...root.children||[]])if(k.classList.contains('fvLimits'))k.remove();
 const all=missing(l);root.classList.toggle('fvLimited',all.length>0);if(!all.length)return;
 const p=make('p','fvLimits',all.map(x=>x[0]).join(', '));p.setAttribute('role','note');
 p.dataset.tip=all.map(x=>x.join('. ')).join('\n');root.prepend(p);
}

// ---- what is being drawn, for the native side: if the window stops meanwhile, it knows by which file.
// A view stands once what it was sent has been painted. One that builds in steps holds this back
// with `kit.draws(id)`, and calls what it got when it is done.
// `held`: how long it kept the window from everything else at a time, in thousandths of a second.
const waits=new Set(),drawing=new Map(),longest=new Map();let telling=false;
function stands(id,from=clock()){
 waits.add(id);if(telling)return;telling=true;
 requestAnimationFrame(()=>requestAnimationFrame(()=>setTimeout(()=>{telling=false;
  const took=Math.max(0,Math.round(clock()-from));for(const id of [...waits,...drawing.keys()])longest.set(id,Math.max(longest.get(id)||0,took));
  for(const id of [...waits]){waits.delete(id);if(!drawing.get(id)){send({op:'stands',view:id,held:longest.get(id)});longest.delete(id)}}},0)));
}
function draws(id){let on=true;drawing.set(id,(drawing.get(id)||0)+1);return ()=>{if(!on)return;on=false;const n=drawing.get(id)-1;if(n)drawing.set(id,n);else{drawing.delete(id);stands(id)}}}
const receive=data=>{const from=clock();try{views.get(data.view)?.receive(data)}finally{stands(data.view,from)}};

hear('view',receive);
window.FileView={busy,limits,pages(on){shown.pages=on},kit:{MATCHES,views,shown,next:()=>++serial,last:()=>serial,make,svg,clamp,send,dots,teller,asks,placed,follows,framed,pattern,written,joined,parted,found,CALM,clock,busy,picture,controls,refused,limits,draws,byPart,differs,nowOf}};
}
