'use strict';
// How cards belong together: groups with a name, links a person drew, and the lines from a
// passage to its file, which are worked out and never saved. The cards themselves are in
// workspace.js; what is kept, and every step back, is in shelf.rs.
window.Ties=(()=>{
 const SIDE=14,HEAD=44,MOST=6;
 const node=make,world=()=>$('canvasWorld');
 const line=(tag,cls)=>svg(tag,cls&&{class:cls});
 const shownGroups=new Map(),shownLinks=new Map();
 let host=null,groups=[],links=[],open=[],files=new Map(),layer=null,held=null,hover=null,hot=null,pull=null,wanted=null,idea=null,port=null,sized='',warm=0,near=0;

 // ---- groups
 function around(cards,boxes){
  let x=Infinity,y=Infinity,r=-Infinity,b=-Infinity;
  for(const h of cards){const c=boxes.get(h);if(c){x=Math.min(x,c.x);y=Math.min(y,c.y);r=Math.max(r,c.x+c.w);b=Math.max(b,c.y+c.h)}}
  return r<x?null:{x:x-SIDE,y:y-HEAD,w:r-x+2*SIDE,h:b-y+HEAD+SIDE};
 }
 const frames=(but,all=groups)=>{const at=Surface.boxes();return all.filter(g=>g.id!==but).map(g=>around(g.cards,at)).filter(Boolean)};
 const of=handle=>groups.find(g=>g.cards.includes(handle))?.id||null;
 // The group of this card, for another one that comes to lie at this place: none where its frame would run
 // over cards of others to get there.
 function reach(handle,spot){
  const g=groups.find(g=>g.cards.includes(handle));if(!g)return null;
  const at=Surface.boxes(),old=around(g.cards,at),next=around([...g.cards,'new'],new Map([...at,['new',spot]])),on=(b,f)=>!!f&&b.x<f.x+f.w&&b.x+b.w>f.x&&b.y<f.y+f.h&&b.y+b.h>f.y;
  return [...at].some(([h,b])=>!g.cards.includes(h)&&on(b,next)&&!on(b,old))?null:g.id;
 }
 const inside=(p,b)=>p.x>b.x&&p.x<b.x+b.w&&p.y>b.y&&p.y<b.y+b.h;
 // The group whose frame lies at this place.
 const under=p=>{const at=Surface.boxes();return groups.find(g=>{const b=around(g.cards,at);return b&&inside(p,b)})?.id||null};
 const middle=b=>({x:b.x+b.w/2,y:b.y+b.h/2});
 // While cards are carried every other frame stays as it was, so it can be aimed at.
 function carry(list){
  const at=Surface.boxes();
  held={list,frames:new Map(groups.filter(g=>g.cards.some(h=>!list.includes(h))).map(g=>[g.id,around(g.cards,at)]).filter(e=>e[1]))};
 }
 const aim=(handle,at,hand)=>{const b=at.get(handle);for(const [id,f] of held.frames)if(hand&&inside(hand,f)||b&&inside(middle(b),f))return id;return null};
 function over(hand){
  if(!held)return;const at=Surface.boxes(),aims=new Set(held.list.map(h=>aim(h,at,hand)));
  for(const [id,s] of shownGroups)s.box.classList.toggle('aim',aims.has(id));draw();
 }
 // Let go: what lies in a frame belongs to it, what was carried out of its own does not any more.
 function landed(hand){
  if(!held)return [];
  const at=Surface.boxes(),into=new Map(),out=[];
  for(const h of held.list){
   const own=of(h);if(own&&!held.frames.has(own))continue;
   const to=aim(h,at,hand);if(to===own)continue;
   if(to)into.set(to,[...(into.get(to)||[]),h]);else out.push(h);
  }
  held=null;for(const s of shownGroups.values())s.box.classList.remove('aim');
  return [...[...into].map(([group,cards])=>({op:'join',group,cards})),...(out.length?[{op:'leave',cards:out}]:[])];
 }
 function group(list){
  list=list.filter(h=>Surface.box(h));if(!list.length)return;
  const at=Surface.boxes(),frame=around(list,at),mixed=[...at].some(([h,b])=>!list.includes(h)&&b.x<frame.x+frame.w&&b.x+b.w>frame.x&&b.y<frame.y+frame.h&&b.y+b.h>frame.y);
  const to=mixed?Surface.gather(list,{side:SIDE,head:HEAD}):[];
  wanted={first:list[0],known:new Set(groups.map(g=>g.id))};Surface.unpick();
  host.moved(to,[{op:'group',cards:list,name:t('Group',null,'its first name')}]);Surface.refit();host.announce(t('Grouped.'));
 }
 // Groups that are new from here on are only suggested, until the person has decided.
 function suggest(on){idea=on?new Set(groups.map(g=>g.id)):null;draw()}
 function frameNode(g){
  const box=node('section','cardGroup'),head=node('header','tieHand'),name=node('button','groupName'),off=sign('clear',t('Undo the group, the cards stay'),'',()=>{host.did({op:'ungroup',group:g.id});host.offer(t('Group undone, the cards stay'))});
  name.type='button';box.dataset.group=g.id;head.append(name,off);box.append(head);world().prepend(box);
  const s={box,head,name,off,id:g.id};
  name.onclick=e=>{if(!e.detail)rename(s)};
  head.addEventListener('pointerdown',e=>{
   if(e.button||e.target.closest('input,.sign'))return;e.stopPropagation();
   const cards=groups.find(o=>o.id===s.id)?.cards||[];let went={x:0,y:0};
   const shift=to=>{Surface.shift(cards,to.x-went.x,to.y-went.y);went=to;draw()};
   Drag.from(e,{node:head,go(dx,dy){const {z}=Surface.view();shift({x:dx/z,y:dy/z})},end(){host.moved(cards.map(h=>[h,Surface.spotOf(h)]));draw()},back(){shift({x:0,y:0})},press(){rename(s)}});
  });
  return s;
 }
 // A line to write in, in place of what it changes.
 function write(old,value,label,change,done){
  const field=nameField({value,name:label,typing:host.typing(change),cls:old.className+' tieField tieHand',grow:true,done(said,key){field.replaceWith(old);done(said);if(key)old.focus({preventScroll:true})}});
  old.replaceWith(field);field.focus({preventScroll:true});field.select();
 }
 // `shown`: a heading of the program itself, in the language of the window.
 const called=g=>g?.shown??g?.name;
 function rename(s){
  const g=groups.find(o=>o.id===s.id);if(!g||!s.name.isConnected)return;
  const change=name=>({op:'nameGroup',group:s.id,name});
  write(s.name,called(g),t('Name of this group'),change,said=>{if(said&&said!==called(g)){g.name=g.shown=said;host.did(change(said))}draw()});
 }
 function drawGroups(at){
  const here=new Set(groups.map(g=>g.id));for(const [id,s] of shownGroups)if(!here.has(id)){s.box.remove();shownGroups.delete(id)}
  for(const g of groups){
   const b=held?.frames.get(g.id)||around(g.cards,at);let s=shownGroups.get(g.id);
   if(!s){s=frameNode(g);shownGroups.set(g.id,s)}
   s.box.hidden=!b;s.box.classList.toggle('idea',!!idea&&!idea.has(g.id));if(!b)continue;
   Object.assign(s.box.style,{left:b.x+'px',top:b.y+'px',width:b.w+'px',height:b.h+'px'});
   const own=called(g);if(s.name.textContent!==own){s.name.textContent=own;s.name.setAttribute('aria-label',t('Group {name}, rename',{name:own}));s.name.dataset.tip=t('Rename, or drag to move the group');s.box.setAttribute('aria-label',t('Group {name}',{name:own}))}
  }
 }

 // ---- links
 const SIDES=[[1,0],[-1,0],[0,1],[0,-1]];
 // The way with the least of it hidden behind other cards; else the short and plain one.
 function bend(a,b,others=[]){
  const along=(lo,hi,c)=>{const e=Math.min(26,(hi-lo)/2);return clamp(c,lo+e,hi-e)};
  const leave=(r,o,[x,y])=>{const c=middle(r),d=middle(o);return x?[x>0?r.x+r.w:r.x,along(r.y,r.y+r.h,c.y*.6+d.y*.4)]:[along(r.x,r.x+r.w,c.x*.6+d.x*.4),y>0?r.y+r.h:r.y]};
  let best=null;
  for(const u of SIDES)for(const v of SIDES){
   const p=leave(a,b,u),q=leave(b,a,v),dx=q[0]-p[0],dy=q[1]-p[1],far=Math.hypot(dx,dy),away=Math.max(0,-(dx*u[0]+dy*u[1]))+Math.max(0,dx*v[0]+dy*v[1]);
   const k=u===v?clamp(far*.22,34,90):Math.max(16,Math.min(far*.42,260))+Math.min(away,40),c=[p[0]+u[0]*k,p[1]+u[1]*k],e=[q[0]+v[0]*k,q[1]+v[1]*k];
   const at=t=>[0,1].map(i=>(1-t)**3*p[i]+3*(1-t)**2*t*c[i]+3*(1-t)*t*t*e[i]+t**3*q[i]);
   let long=0,hidden=0,own=0,o=p;
   for(let i=1;i<=24;i++){
    const n=at(i/24),s=Math.hypot(n[0]-o[0],n[1]-o[1]),x=(n[0]+o[0])/2,y=(n[1]+o[1])/2,on=(r,g)=>x>r.x-g&&x<r.x+r.w+g&&y>r.y-g&&y<r.y+r.h+g;
    long+=s;if(others.some(r=>on(r,3)))hidden+=s;if(on(a,-2)||on(b,-2))own+=s;o=n;
   }
   const cost=long+hidden*5+own*8+away*1.5+(hidden>0?60:0);
   if(!best||cost<best.cost)best={cost,at,p,q,d:'M'+p+'C'+c+' '+e+' '+q,turn:Math.atan2(-v[1],-v[0])*180/Math.PI};
  }
  return best;
 }
 // What counts as looked at: under the pointer, chosen, reached by keyboard, or open.
 function looked(){
  const on=document.activeElement?.closest?.('.spaceCard')?.dataset.handle,all=new Set([...Surface.picked(),...open].filter(h=>files.has(h)));
  if(hover)all.add(hover);if(on&&files.has(on))all.add(on);return all;
 }
 function linkNode(l){
  const g=line('g','tie'),hit=line('path','tieHit tieHand'),way=line('path','tieWay'),ends=['from','to'].map(c=>{const e=line('g',c),tip=line('path','tip');tip.setAttribute('d','M1 0L-11 -5.5L-8.5 0L-11 5.5Z');e.append(line('circle'),tip);return e});
  g.append(hit,way,...ends);layer.mine.append(g);
  const word=node('div','tieWord tieHand'),name=node('button','tieName'),off=sign('clear',t('Remove this link'),'',()=>{hot=null;host.did({op:'unlink',link:l.id});host.offer(t('Link removed'))});
  name.type='button';word.append(name,off);layer.words.append(word);
  const s={g,hit,way,ends,word,name,off,id:l.id};
  hit.addEventListener('pointerenter',()=>heat(l.id));hit.addEventListener('pointerleave',cool);hit.addEventListener('click',()=>say(l.id));
  word.addEventListener('pointerenter',()=>heat(l.id));word.addEventListener('pointerleave',cool);
  name.addEventListener('focus',()=>heat(l.id));name.addEventListener('blur',cool);name.onclick=()=>say(l.id);
  return s;
 }
 function heat(id){clearTimeout(warm);if(hot===id||pull||held)return;hot=id;draw()}
 function cool(){clearTimeout(warm);warm=setTimeout(()=>{if(layer.words.querySelector('.tieField'))return;hot=null;draw()},420)}
 function say(id){
  const l=links.find(o=>o.id===id),s=shownLinks.get(id);if(!l||!s||!s.name.isConnected)return;clearTimeout(warm);hot=id;draw();
  const change=word=>({op:'wordLink',link:id,word});
  write(s.name,l.word,t('A word for this link'),change,said=>{hot=null;if(said!=null&&said!==l.word){l.word=said;host.did(change(said))}draw()});
 }
 const same=(a,b)=>links.find(l=>l.from===a&&l.to===b||l.from===b&&l.to===a);
 function link(from,to){
  const had=same(from,to);if(had){host.tell(t('These are linked already.'));heat(had.id);cool();return}
  const known=new Set(links.map(l=>l.id));host.did({op:'link',from,to,word:''});
  host.offer(t('Linked'),[t('Add a word'),()=>{const l=links.find(l=>!known.has(l.id)&&same(from,to)===l);if(l)say(l.id)}]);
 }
 function drawLinks(at){
  const all=new Map(at);for(const g of groups){const b=held?.frames.get(g.id)||around(g.cards,at);if(b)all.set(g.id,b)}
  const looking=looked(),kin=new Set(),here=new Set(links.map(l=>l.id)),others=(a,b)=>[...at].filter(([h])=>h!==a&&h!==b&&![a,b].includes(of(h))).map(e=>e[1]);
  for(const [id,s] of shownLinks)if(!here.has(id)){s.g.remove();s.word.remove();shownLinks.delete(id)}
  layer.over.replaceChildren();const grow=parseFloat(world().style.getPropertyValue?.('--grow'))||1;
  for(const l of links){
   const a=all.get(l.from),b=all.get(l.to);let s=shownLinks.get(l.id);if(!s){s=linkNode(l);shownLinks.set(l.id,s)}
   const there=!!a&&!!b;s.g.style.display=there?'':'none';s.word.hidden=!there;if(!there)continue;
   const way=bend(a,b,others(l.from,l.to)),lit=looking.has(l.from)||looking.has(l.to),name=h=>files.get(h)?.name||called(groups.find(g=>g.id===h))||t('a card');
   if(lit){kin.add(l.from).add(l.to);const p=line('path','tieWay');p.setAttribute('d',way.d);layer.over.append(p)}
   s.g.setAttribute('class','tie'+(lit?' lit':'')+(hot===l.id?' hot':'')+(l.word?' said':''));
   s.hit.setAttribute('d',way.d);s.way.setAttribute('d',way.d);s.ends[0].setAttribute('transform','translate('+way.p+')');s.ends[1].setAttribute('transform','translate('+way.q+') rotate('+way.turn+')');
   const word=l.word||t('Add a word');if(s.name.textContent!==word)s.name.textContent=word;
   const said=t('Link from {a} to {b}',{a:name(l.from),b:name(l.to)})+(l.word?': '+l.word:'');if(s.name.getAttribute('aria-label')!==said)s.name.setAttribute('aria-label',said);
   // The word stands on its line where no card is in the way; else it waits until it is looked at.
   const wide=((l.word||'').length*3.6+8)*grow,high=11*grow,boxes=[...at.values()];
   const free=[.5,.42,.58,.34,.66,.25,.75,.18,.82].map(way.at).find(([x,y])=>!boxes.some(c=>x+wide>c.x&&x-wide<c.x+c.w&&y+high>c.y&&y-high<c.y+c.h)),[x,y]=free||way.at(.5);
   s.word.style.left=x+'px';s.word.style.top=y+'px';
   s.word.className='tieWord tieHand'+(l.word?'':' empty')+(free?'':' tucked')+(lit?' lit':'')+(hot===l.id?' hot':'');
  }
  // A passage, its file, and what else was taken from it: known by itself.
  layer.own.replaceChildren();const drawn=new Set();
  if(looking.size<=MOST)for(const h of looking){
   const f=files.get(h);if(!f?.identity)continue;
   const all=[...files.values()].filter(o=>o.identity===f.identity&&at.has(o.handle));if(all.length<2)continue;
   const hub=all.find(o=>!o.excerpt)||f;
   for(const o of all)if(o!==hub&&!drawn.has(o.handle)&&at.has(hub.handle)){
    drawn.add(o.handle);kin.add(o.handle).add(hub.handle);
    const p=line('path','tieOwn');p.setAttribute('d',bend(at.get(hub.handle),at.get(o.handle),others(hub.handle,o.handle)).d);layer.own.append(p);
   }
  }
  world().classList.toggle('looking',looking.size>0);
  for(const h of at.keys())Surface.node(h)?.classList.toggle('kin',kin.has(h)&&!looking.has(h));
 }

 // ---- a small dot at the edge of the card pointed at, or of a group; a link is pulled out of it
 function dot(e){
  if(pull||e.buttons||e.pointerType==='touch'||e.target===port)return;
  const n=e.target.closest?.('.spaceCard,.cardGroup');
  if(!n||e.target.closest('.cardCorner,.cardOut,.sign')){if(!port.hidden){const r=port.getBoundingClientRect();if(Math.hypot(e.clientX-r.left-r.width/2,e.clientY-r.top-r.height/2)>26)port.hidden=true}return}
  const r=n.getBoundingClientRect(),card=!!n.dataset.handle;let [side,far]=[['l',e.clientX-r.left],['r',r.right-e.clientX],['t',e.clientY-r.top],['b',r.bottom-e.clientY]].sort((p,q)=>p[1]-q[1])[0];
  // Pointing at a card is enough to find it: at the side with room for it, until another edge is near.
  if(far>30){if(!card){port.hidden=true;return}side=r.right+24<innerWidth?'r':'l'}
  Object.assign(port,{owner:n.dataset.handle||n.dataset.group,side,hidden:false});seat();
 }
 // It stands at its card wherever that is now, and goes with it.
 function seat(){
  if(port.hidden)return;const b=ends().get(port.owner);if(!b){port.hidden=true;return}
  // The edge in the Space, and the way out from it on the screen: a nearer or farther view keeps both.
  const [x,y]={l:[-1,0],r:[1,0],t:[0,-1],b:[0,1]}[port.side];
  port.style.left=b.x+b.w*(x+1)/2+'px';port.style.top=b.y+b.h*(y+1)/2+'px';port.style.setProperty('--outX',x*13+'px');port.style.setProperty('--outY',y*13+'px');
 }
 function ends(){const all=Surface.boxes();for(const g of groups){const b=around(g.cards,all);if(b)all.set(g.id,b)}return all}
 function pulled(e){
  if(e.button)return;e.stopPropagation();e.preventDefault();
  const from=port.owner,all=ends(),ground=$('canvasSurface').classList;let to=null;
  const mark=id=>{for(const n of world().querySelectorAll('.linkTo'))n.classList.remove('linkTo');if(id)(Surface.node(id)||shownGroups.get(id)?.box)?.classList.add('linkTo')};
  const over=()=>{layer.pull.removeAttribute('d');mark(null);ground.remove('linking');port.hidden=true;pull=null;hover=null};
  Drag.from(e,{node:port,start(){pull=from;hover=files.has(from)?from:null;ground.add('linking')},go(dx,dy,m){
   const p=Surface.at(m.clientX,m.clientY);
   // The card on top first, and cards before the frames they lie in.
   to=[...all].filter(([id,b])=>id!==from&&inside(p,b)).sort(([a],[b])=>Surface.above(b)-Surface.above(a))[0]?.[0]||null;
   mark(to);layer.pull.setAttribute('d',bend(all.get(from),to?all.get(to):{x:p.x-1,y:p.y-1,w:2,h:2}).d);
  },end(){over();if(to)link(from,to);draw()},back(){over();draw()}});
 }

 function draw(now){
  if(!host)return;
  if(now){
   groups=now.groups||[];links=now.links||[];open=now.open||[];files=new Map(now.files.map(f=>[f.handle,f]));
   if(hover&&!files.has(hover))hover=null;
  }
  const at=Surface.boxes();drawGroups(at);drawLinks(at);seat();
  // The group just made asks for its name.
  if(now&&wanted){const g=groups.find(g=>!wanted.known.has(g.id)&&g.cards.includes(wanted.first));if(g){wanted=null;rename(shownGroups.get(g.id))}}
 }
 function init(given){
  host=given;const w=world(),below=line('svg','ties'),above=line('svg','ties over');
  layer={below,own:line('g','own'),mine:line('g','mine'),pull:line('path','tiePull'),over:above,words:node('div','tieWords')};
  below.append(layer.own,layer.mine,layer.pull);for(const s of [below,above])s.setAttribute('aria-hidden','true');
  port=node('button','tiePort tieHand');port.type='button';port.tabIndex=-1;port.hidden=true;port.setAttribute('aria-hidden','true');port.setAttribute('aria-label',t('Link to another card'));port.dataset.tip=t('Pull to another card to link them');
  w.append(below,above,layer.words,port);port.addEventListener('pointerdown',pulled);
  const g=$('canvasSurface'),look=h=>{clearTimeout(near);near=setTimeout(()=>{if(hover===h||pull||held)return;hover=h;draw()},h?90:160)};
  g.addEventListener('pointermove',dot);g.addEventListener('pointerdown',e=>{if(e.target!==port)port.hidden=true},true);g.addEventListener('pointerover',e=>{if(!e.buttons)look(e.target.closest?.('.spaceCard')?.dataset.handle||null)});g.addEventListener('pointerleave',()=>look(null));
  for(const t of ['focusin','focusout'])g.addEventListener(t,()=>setTimeout(()=>draw(),0));
 }
 // The dots and ends of the lines are as large from far as from near.
 function scale(inv){if(inv===sized||!layer)return;sized=inv;for(const n of [layer.below,layer.over,port])n.style.setProperty('--inv',inv)}
 return {init,draw,scale,around,frames,under,groups:()=>groups.map(g=>[...g.cards]),of,reach,group,link,suggest,carry,over,landed,bend};
})();
