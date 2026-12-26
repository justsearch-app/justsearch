'use strict';
// A thing (a file, a card, a passage) on its way from one place in the window to another, as itself. It is a stand-in:
// nothing in it can be pressed, and the real thing stands unseen at its place meanwhile, ready for the hand and the
// keyboard. What it looked like stays under what it will look like until that covers it, so it is never empty.
// Boxes are {x,y,w,h} in pixels of the window. Owner: shared.
const Travel=(()=>{
 const trips=new Map(),LARGE=6000,SOFT=160,LATE=1000,WORDS=1.25,OPENING=t('Opening…');
 const BARE={opacity:'',transform:'',clipPath:'',boxShadow:''};
 const soft=(p,a,b)=>{const t=Math.max(0,Math.min(1,(p-a)/(b-a)));return t*t*(3-2*t)};
 const boxOf=n=>{const r=n.getBoundingClientRect();return {x:r.left,y:r.top,w:r.width,h:r.height}};
 // A picture of a node as it stands: scrolled as it is, without names of its own. None of what is too large to copy at
 // once. Its `world` says what it needs of where it stood: classes, style values, the ground below it.
 // last: the node goes away now. Its pictures go with the copy, which would else have to take them in anew.
 function look(node,box=node&&boxOf(node),last=false){
  if(!node?.cloneNode||!(box.w>0&&box.h>0)||(node.querySelectorAll('*').length||0)>LARGE)return null;
  const twin=node.cloneNode(true),was=[node,...node.querySelectorAll('*')],now=[twin,...twin.querySelectorAll('*')],rolled=[];
  now.forEach((n,i)=>{n.removeAttribute('id');const o=was[i];if(o.scrollTop||o.scrollLeft)rolled.push([n,o.scrollLeft,o.scrollTop])});
  if(last)now.forEach((n,i)=>{if(n.localName==='img'){const o=was[i];n.replaceWith(o)}});
  Object.assign(twin.style,{position:'absolute',left:'0',top:'0',right:'auto',bottom:'auto',margin:'0',width:box.w+'px',height:box.h+'px',opacity:'',translate:'none',transform:'none',clipPath:'none'});
  return {node:twin,box,rolled};
 }
 // A look with `words` is made of words alone.
 // key: whose way it is. A second way of the same thing goes on from where the first one is, as fast as it is.
 // from: a box. to: a box or a function. was, now: looks. early, late: between which shares of the way the new look
 // comes. into: it goes into something and is gone there. done: it is there, end() takes it away.
 // awaits: what it will be is not drawn yet. The real thing (real) is given when it exists and goes along unseen; from
 // the moment it is drawn (stands) it is seen, wherever it is by then. Until then the look that travelled stays, also at
 // the end of the way, and after a while a few words with it. still: whether somebody waits for a real thing to come.
 function go(key,{from,to,was=null,now=null,early=.08,late=.42,into=false,awaits=false,still=null,done=null}){
  const old=trips.get(key);
  // Where it goes may be gone meanwhile (its card taken out, another Space): then to where that was last.
  let last=old?old.body.at:from;const aim=()=>{const b=typeof to==='function'?to():to;return b&&(b.w||b.h)?last=b:last};
  const t=old||{key,node:make('div','travel'),looks:[],o:1};
  // The one that was seen last goes with it, no older picture of it.
  if(old){free(old);if(old.drawn)old.looks.splice(0).forEach(l=>l.hull.remove());if(was&&old.drawn)add(old,was,1)}
  Object.assign(t,{start:old?old.body.at:from,aim,early,late,into,awaits,still,done,there:false,drawn:0,real:null,quiet:null});
  if(!old){
   t.node.setAttribute('aria-hidden','true');t.node.inert=true;document.body.append(t.node);trips.set(key,t);
   t.body=new Move.Body(from,at=>draw(t,at));
   if(was)add(t,was,1);
  }
  if(now)add(t,now,0);
  if(awaits)t.quiet=slowly(()=>t.node.append(make('p','travelSaid',OPENING)),LATE);
  t.body.go(aim,{ms:Move.time(Move.apart(t.body.at,aim())),done:()=>{t.there=true;settle(t)},fail:()=>fail(t)});draw(t,t.body.at);
  return t;
 }
 // The real thing exists: it goes along unseen. It is only moved and cut, never made smaller, as what is drawn in it
 // measures itself. Its shadow would be cut away and still be painted for every picture: it comes when it stands.
 function real(t,node,head=0){t.real=node;t.head=head;Object.assign(node.style,{opacity:0,boxShadow:'none'});draw(t,t.body.at)}
 // It is drawn, or says why it can't be.
 function stands(t){if(!t||trips.get(t.key)!==t||t.drawn)return;t.awaits=false;t.drawn=performance.now();hush(t);draw(t,t.body.at);if(t.there)settle(t)}
 const hush=t=>{t.quiet?.();t.node.querySelector('.travelSaid')?.remove()};
 const free=t=>{if(t.real)Object.assign(t.real.style,BARE);t.node.style.clipPath='';hush(t)};
 // At the end of its way: what is still to come over it does, by the clock.
 function settle(t){
  if(trips.get(t.key)!==t||!t.there)return;
  if(t.real?.isConnected===false||t.awaits&&!t.real&&t.still?.()===false){end(t,!t.real);return}
  try{t.body.set(t.aim());if(whole(t)||Move.calm())t.done?.(t);else requestAnimationFrame(()=>settle(t))}catch(e){fail(t);throw e}
 }
 // Something in it went wrong: nothing of it stays over the window.
 const fail=t=>{try{t.done?.(t)}finally{end(t)}};
 function add(t,look,o){
  const world=look.world;if(t.looks.some(l=>l.node===look.node))return;
  const hull=make('div','travelLook'+(world?.cls?' '+world.cls:''));for(const [k,v] of Object.entries(world?.vars||{}))hull.style.setProperty(k,v);
  if(world?.ground)hull.style.background=world.ground;
  hull.append(look.node);t.node.append(hull);for(const [n,x,y] of look.rolled||[]){n.scrollLeft=x;n.scrollTop=y}
  t.looks.push({...look,hull,o,since:performance.now()});if(t.looks.length>3)t.looks.shift().hull.remove();
 }
 function draw(t,at){
  const to=t.aim(),way=Move.apart(t.start,to)||1,p=t.there?1:Math.max(0,Math.min(1,1-Move.apart(at,to)/way)),now=performance.now();
  const over=t.drawn?Math.min(1,(now-t.drawn)/SOFT):0;t.over=over;t.least=Math.min(t.least??1/0,t.start.w,to.w);
  if(t.real)follow(t,at,to);
  write(t.node,{transform:'translate('+at.x+'px,'+at.y+'px)',width:Math.max(0,at.w)+'px',height:Math.max(0,at.h)+'px',opacity:t.into?1-soft(p,.55,.98):t.real?1-over:1});
  for(const l of t.looks){
   // One that came late comes as softly as one that was there from the start.
   if(l.o<1&&l===t.looks.at(-1))l.o=Math.max(l.o,Math.min(soft(p,t.early,t.late),(now-l.since)/SOFT));
   if(l.place){write(l.hull,{width:at.w+'px',height:at.h+'px',opacity:l.o});l.place(l.node,p,at,over>0?t.real:null);continue}
   // Words are read, not looked at: they get hardly larger than at the smaller end of the way. The
   // ground below them grows on without them, and they fade twice as fast as the file comes.
   const s=Math.min(at.w,l.words?t.least*WORDS:1/0)/l.box.w||1;if(l.words)write(l.node,{opacity:t.awaits||!t.real?'':Math.max(0,1-2*over)});
   write(l.hull,{transform:'scale('+s+')',width:(l.words?at.w/s:l.box.w)+'px',height:Math.max(0,at.h)/s+'px',opacity:l.o});
  }
 }
 // Only what is different: a look that stands and waits costs nothing.
 function write(n,styles){for(const k in styles){const v=String(styles[k]);if((n.wrote??={})[k]!==v){n.wrote[k]=v;n.style[k]=v}}}
 function follow(t,at,to){
  const s=t.real.style;
  if(t.there){Object.assign(s,BARE);t.node.style.clipPath='inset('+t.head+'px 0 0 0)';return}
  s.opacity=t.drawn?'':0;if(!t.drawn)return;
  s.transform='translate('+(at.x-to.x)+'px,'+(at.y-to.y)+'px)';
  s.clipPath='inset(0 '+Math.max(0,to.w-at.w)+'px '+Math.max(0,to.h-at.h)+'px 0 round var(--corner-sheet))';
 }
 // Whether what it will look like covers what it looked like.
 const whole=t=>!t.awaits&&(t.real?t.over>=1:!(t.looks.at(-1)?.o<1));
 // The real thing stands there now. softly: its look was still on its way.
 function end(t,softly=false){
  if(!t||trips.get(t.key)!==t)return;
  trips.delete(t.key);t.body.stop();free(t);const f=softly&&Move.fade(t.node,false);if(f)f.onfinish=()=>t.node.remove();else t.node.remove();
 }
 return {go,look,real,stands,end,of:key=>trips.get(key)||null,boxOf,any:()=>trips.size>0};
})();
