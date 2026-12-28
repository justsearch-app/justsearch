'use strict';
// The parts every area uses instead of making its own: Escape, what floats over the ground, pulling with the hand,
// a small menu, a line of news with a way back, a field for a name, saying late that something takes long.
// How they look is in parts.css. Owner: shared.

// ---- Escape: what was opened last closes first. add() gives back what takes it off again.
// run: closes; false means it had nothing to close. within: only while the keyboard is in there.
const Escape=(()=>{
 const open=[];
 function add(run,within=null){const it={run,within};open.push(it);return ()=>{const i=open.indexOf(it);if(i>=0)open.splice(i,1)}}
 window.addEventListener('keydown',e=>{
  if(e.key!=='Escape'||e.isComposing||e.keyCode===229)return;
  for(const it of [...open].reverse()){
   if(it.within&&!it.within.contains(e.target))continue;
   // Held down it closes one thing, not everything.
   if(!e.repeat&&it.run()===false)continue;
   e.preventDefault();e.stopImmediatePropagation?.();return;
  }
 },true);
 // Nothing was open: who minds it then. run(e) gives back false if it had nothing to do either.
 const last=run=>window.addEventListener('keydown',e=>{if(e.key==='Escape'&&run(e)!==false)e.preventDefault()});
 return {add,last};
})();

// ---- What lies over the ground of the Space: the search bar, open files, a note, a menu.
// node: an element, or a function that gives those there are now. covers: nothing can be put down under it.
// search: using it leaves the results open. Where it stands above the others is a layer in values.css.
const Float=(()=>{
 const all=[];
 const nodes=f=>typeof f.node==='function'?f.node():[f.node];
 const add=(node,{covers=true,search=false}={})=>{all.push({node,covers,search})};
 // What covers the ground at this place of the window, or nothing.
 const at=(x,y)=>all.filter(f=>f.covers).flatMap(nodes).find(n=>{const b=n.getBoundingClientRect();return x>=b.left&&x<b.right&&y>=b.top&&y<b.bottom})||null;
 // So does the field that copies (copyText), which is there for a moment.
 const keepsSearch=target=>!!target.closest('dialog,.spaceMenu,.popup,#message,#tip,textarea.sr')||all.filter(f=>f.search).flatMap(nodes).some(n=>n.contains(target));
 // A menu or a dialog waits for an answer: nothing under it moves or takes keys.
 const waits=()=>!!document.querySelector('dialog[open],.spaceMenu,.popup');
 // One press puts away one thing. What closes something on a press elsewhere says so with use(e); who acts on a press on
 // bare ground asks used(e) first.
 const spent=new WeakSet(),use=e=>{spent.add(e)},used=e=>spent.has(e);
 return {add,at,keepsSearch,waits,use,used};
})();

// ---- Pulling with the hand. on(node,…) for a thing of its own, from(event,…) out of a pointerdown.
// may(e): whether this press can become a pull. start(e): the first few pixels are done; false means no.
// go(dx,dy,e): on the way. end(e): put down. back(): Escape or the system took it away, all is as before.
// press(e): it was no pull at all. first: how many pixels are none yet. No tip shows meanwhile (going), and the press that ends a pull is no click.
const Drag=(()=>{
 const FIRST=5;let now=null,way=false;
 function from(d,{start,go,end,back,press,node=d.currentTarget,first=FIRST}){
  now?.(true,d);
  let pulled=false,off=()=>{};
  const mine=e=>e.pointerId===undefined||e.pointerId===d.pointerId;
  function stop(away,e){
   if(now!==stop)return;now=null;way=false;off();
   for(const [t,f] of hears)window.removeEventListener(t,f);
   if(!pulled){if(!away)press?.(e);return}
   // The release that ends a pull is no click, also when Escape ended the pull before the hand let go.
   const no=c=>{c.preventDefault();c.stopPropagation()},free=()=>setTimeout(()=>window.removeEventListener('click',no,true),50);
   const ends=['pointerup','pointercancel','pointerdown'],over=()=>{for(const t of ends)window.removeEventListener(t,over,true);free()};
   window.addEventListener('click',no,true);
   if(e)free();else for(const t of ends)window.addEventListener(t,over,true);
   if(away)back?.();else end?.(e);
  }
  function move(e){
   if(!mine(e))return;
   // The button was let go outside the window.
   if(e.buttons===0){stop(true,e);return}
   const dx=e.clientX-d.clientX,dy=e.clientY-d.clientY;
   if(!pulled){
    if(Math.hypot(dx,dy)<first)return;
    if(start?.(e)===false){now=null;off();for(const [t,f] of hears)window.removeEventListener(t,f);return}
    pulled=way=true;node?.setPointerCapture?.(d.pointerId);showTip(null);off=Escape.add(()=>stop(true));
   }
   go?.(dx,dy,e);
  }
  const hears=[['pointermove',move],['pointerup',e=>{if(mine(e))stop(false,e)}],['pointercancel',e=>{if(mine(e))stop(true,e)}]];
  now=stop;for(const [t,f] of hears)window.addEventListener(t,f);
 }
 // What it comes over on its way is not marked as text.
 document.addEventListener('selectstart',e=>{if(now)e.preventDefault()});
 const on=(node,does)=>node.addEventListener('pointerdown',d=>{if(d.button!==0||does.may&&!does.may(d))return;d.preventDefault();from(d,{node,...does})});
 // What was pulled goes back, whatever the hand does.
 const cancel=()=>now?.(true);
 return {on,from,cancel,going:()=>way};
})();

// Whether less of this name is seen than there is; its end always is (keepNameEnd).
const shortened=name=>{const n=name.querySelector('.nameHead')||name;return n.scrollWidth>n.clientWidth};

// ---- A small menu, at a button (below it) or at a place {x,y}. One at a time.
// items: [words, what it does, {key: 'Ctrl + H', on: chosen of several}], or nothing for a line.
// name: what it belongs to, for a screen reader. note: a line above the items. place: that line is where a file lies.
// back: what has the keyboard afterwards, if not what had it before.
const Menu=(()=>{
 const EDGE=8;let now=null;
 function close(focus=true){
  if(!now)return;const {box,back,off}=now;now=null;off();
  document.removeEventListener('pointerdown',outside,true);window.removeEventListener('blur',gone);
  box.remove();if(focus)(back.find(n=>n?.isConnected&&n!==document.body)||input)?.focus?.({preventScroll:true});
 }
 const outside=e=>{if(now&&!now.box.contains(e.target)){Float.use(e);close(false)}},gone=()=>close(false);
 function open(at,items,{name='',note='',place='',back=null}={}){
  const anchor=at.getBoundingClientRect?at:null,had=document.activeElement;close(false);
  const box=make('div','spaceMenu'+(place?' rowMenu':''));box.setAttribute('role','menu');if(name)box.setAttribute('aria-label',name);
  if(note||place){const p=make('p',place?'menuPlace':'',place||note);p.id='menuNote';box.setAttribute('aria-describedby',p.id);box.append(p)}
  for(const item of items){
   if(!item){box.append(make('hr'));continue}
   const [words,run,{key,on,tip}={}]=item,b=button('',()=>{close();run()});
   b.setAttribute('role',on===undefined?'menuitem':'menuitemradio');b.setAttribute('aria-label',words);{const said=make('span','cut',words);if(words.length>24)keepNameEnd(said,words);b.append(said)}
   if(on!==undefined){b.setAttribute('aria-checked',String(!!on));if(on)b.className='on'}
   if(key){b.append(make('kbd','',key));b.setAttribute('aria-keyshortcuts',Commands.aloud(key))}
   if(tip)explainOn(b,tip);box.append(b);
  }
  front().append(box);for(const b of box.querySelectorAll('button'))if(shortened(b.children[0]))b.dataset.tip=b.getAttribute('aria-label');
  const r=anchor?.getBoundingClientRect(),x=r?r.left:at.x,y=r?r.bottom+4:at.y,s=box.getBoundingClientRect();
  box.style.left=Math.max(EDGE,Math.min(x,innerWidth-s.width-EDGE))+'px';box.style.top=Math.max(EDGE,Math.min(y,innerHeight-s.height-EDGE))+'px';
  const all=[...box.querySelectorAll('button')];
  box.addEventListener('keydown',e=>{
   const i=all.indexOf(document.activeElement),to={ArrowDown:i+1,ArrowUp:i-1+all.length,Home:0,End:all.length-1}[e.key];e.stopPropagation();
   if(to!==undefined){e.preventDefault();all[to%all.length].focus()}else if(e.key==='Tab'){e.preventDefault();close()}
  });
  document.addEventListener('pointerdown',outside,true);window.addEventListener('blur',gone);
  now={box,back:[back,anchor,had],off:Escape.add(()=>close())};
  (all.find(b=>b.className==='on')||all[0])?.focus({preventScroll:true});return true;
 }
 return {open,close,isOpen:()=>!!now};
})();

// ---- A few pieces beside their button, over all else, until Escape, their × or a press elsewhere. One at a time. Leaving
// the window doesn't close it: what stands in it may be needed there.
const Popup=(()=>{
 const EDGE=12,GAP=8;let now=null;
 function close(focus=true){
  if(!now)return;const {box,at,off,closed}=now;now=null;off();closed?.(at);
  if(box.open){at.setAttribute('aria-expanded','false');box.close()}
  else{document.removeEventListener('pointerdown',outside,true);for(const k of ['resize','scroll'])window.removeEventListener(k,place,true)}
  box.remove();if(focus&&at.isConnected)at.focus({preventScroll:true});
 }
 const outside=e=>{if(!now||now.box.contains(e.target)||now.at.contains(e.target))return;Float.use(e);close(false)};
 // Above its button where there is room, else below it, and always inside the window. One that is read goes below first:
 // its sign stands high in the window.
 function place(){
  if(!now?.at.isConnected)return;const r=now.at.getBoundingClientRect(),s=now.box.getBoundingClientRect(),up=r.top-GAP-s.height,down=r.bottom+GAP,fits=down+s.height<=innerHeight-EDGE;
  now.box.style.left=Math.max(EDGE,Math.min(r.right-s.width,innerWidth-s.width-EDGE))+'px';
  now.box.style.top=Math.max(EDGE,up>=EDGE&&!(now.still&&fits)?up:Math.min(down,innerHeight-s.height-EDGE))+'px';
 }
 function open(at,name,pieces,{modal=false,still=false,description,closed}={}){
  if(now?.at===at){close();return}
  close(false);const box=make(modal?'dialog':'div','popup'),title=make('h2','',name);title.id='popupTitle';box.setAttribute('role','dialog');box.setAttribute('aria-labelledby',title.id);
  if(description)box.setAttribute('aria-describedby',description);
  box.append(title,sign('clear',t('Close'),'',()=>close()),...pieces);front().append(box);
  now={box,at,closed,still,off:Escape.add(()=>close())};
  // A larger choice stays in the middle. A press outside ends it without pressing through to a result.
  if(modal){
   box.addEventListener('click',e=>{
    if(e.target!==box)return;
    const r=box.getBoundingClientRect();
    if(e.clientX<r.left||e.clientX>=r.right||e.clientY<r.top||e.clientY>=r.bottom)close();
   });
   at.setAttribute('aria-expanded','true');box.showModal();(box.querySelector('.act')||box.querySelector('button')).focus({preventScroll:true});return;
  }
  place();
  document.addEventListener('pointerdown',outside,true);for(const k of ['resize','scroll'])window.addEventListener(k,place,true);
  // still: it is to be read first, so no button has the keyboard yet.
  if(still)box.tabIndex=-1;
  (still?box:box.querySelector('.act')||box.querySelector('button')).focus({preventScroll:true});
  // For who keeps it up to date: another title, its place after a change, and its button where that was drawn anew.
  const mine=now;
  return {box,say:words=>{if(title.textContent!==words)title.textContent=words},place,hang:node=>{if(now===mine){mine.at=node;place()}}};
 }
 return {open,close,isOpen:()=>!!now};
})();

// ---- News. tell(words) in base.js says something that needs no answer. offer() stands longer and can be answered:
// acts are [words, what it does]. ms: how long, 0 until it is answered. end: nobody answered.
const Notice=(()=>{
 const LONG=8000;let timer=0,passing=null,shown,rested=false;const staying=[];
 const box=()=>$('spaceUndo');
 // A line of news stands above an offer, never on it.
 function stand(){const b=box(),m=$('message');if(m)m.style.bottom=b.hidden?'':innerHeight-b.getBoundingClientRect().top+8+'px'}
 function paint(){
  const o=passing||!rested&&staying[0]||null;if(o===shown)return;
  const b=box(),on=b.contains(document.activeElement),last=shown;shown=o;b.hidden=!o;
  if(o)b.replaceChildren(make('span','',o.words),...o.acts.map(act=>button(act[0],()=>{
   // One that only shows what it is about leaves the question open.
   if(act[2]){o.acts=o.acts.filter(other=>other!==act);shown={field:o.field};paint()}else drop(o);act[1]()})));
  if(o?.tip)for(const said of [...b.children].slice(0,2))explainOn(said,o.tip);
  stand();if(on)last?.field?.();
 }
 function drop(o){
  if(o===passing){clearTimeout(timer);passing=null}else if(staying.includes(o))staying.splice(staying.indexOf(o),1);
  paint();
 }
 // field: gives the keyboard a place when the offer goes while it is there. stays: a question that is there until it was
 // answered, one after the other. What else is offered passes in front of it. next: it is the first of those that stay.
 // live: is given what changes the words while its buttons stay as they are. tip: more to say of it, on pointing at the
 // words or its first button. Gives back what takes back this offer.
 function offer(words,acts,{ms=LONG,end=null,stays=false,next=false,live=null,tip='',field=()=>input?.focus?.({preventScroll:true})}={}){
  const o={words,acts,field,tip};
  live?.(words=>{o.words=words;if(o===shown)box().children[0].textContent=words});
  if(stays)staying[next?'unshift':'push'](o);
  else{clearTimeout(timer);passing=o;if(ms)timer=setTimeout(()=>{drop(o);end?.()},ms)}
  paint();return ()=>drop(o);
 }
 // While the results are open, what stays is out of their way.
 const rest=on=>{rested=on;paint()};
 return {offer,close:()=>drop(passing),rest};
})();

// ---- A field for a name, in place of what it renames. Enter and leaving it keep the name, Escape doesn't.
// done(said, key): the new name or null; key: whether a key ended it, so the keyboard needs a place.
// typing(said): what would be kept if the window closed now, or null.
function nameField({value,name,done,typing,cls='',grow=false,max=80}){
 const field=make('input','nameField'+(cls?' '+cls:''));field.value=value;field.maxLength=max;field.setAttribute('aria-label',name);
 if(grow){const fit=()=>{field.size=Math.max(6,Math.min(40,field.value.length+1))};fit();field.addEventListener('input',fit)}
 let over=false,told=null;const now=()=>{const said=field.value.trim();return said&&said!==value?said:null},tell=said=>{if(said!==told)typing?.(told=said)};
 const end=(keep,key)=>{if(over)return;over=true;done(keep?now():null,key);tell(null)};
 field.addEventListener('input',()=>tell(now()));
 field.addEventListener('keydown',e=>{e.stopPropagation();if(e.isComposing)return;if(e.key==='Enter'||e.key==='Escape'){e.preventDefault();end(e.key==='Enter',true)}});
 field.addEventListener('blur',()=>end(true,false));return field;
}

// ---- Waiting: what is there within half a second is not announced. Gives back what calls it off.
const slowly=(say,ms=500)=>{const timer=setTimeout(say,ms);return ()=>clearTimeout(timer)};
