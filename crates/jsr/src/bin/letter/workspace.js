'use strict';
// The ground the cards of a Space lie on: its view, the hands and keys that move, choose and
// resize them, and the drag of a result from the list, which lands here. What a card shows is in
// look/cards.js, how cards belong together in look/ties.js, and what is kept in look/space.js.
window.Surface=(()=>{
 const LEAST=.1,OWN=.25,MOST=2.5,GAP=44,COL=172,ROW=16,PAD=26,STEP=22,FAR=9000,LOOSE=5,ACROSS=10;
 const cards=new Map(),cams=new Map(),picked=new Set(),fingers=new Map();
 let cam={x:0,y:0,z:1,auto:true},own=null,drawn=null,brush=null,top=0,before=null,host=null,grab=false,sized=null,grow=0,settle=0,frames=0;
 const node=make;
 const ground=()=>$('canvasSurface'),world=()=>$('canvasWorld');

 // ---- the view of the ground
 const size=()=>({w:ground().clientWidth,h:ground().clientHeight});
 // The part of it nothing lies over.
 const room=()=>{const s=size(),i=host.room?.()||{};return {l:i.l||0,t:i.t||0,r:s.w-(i.r||0),b:s.h-(i.b??56)}};
 function paint(){
  const w=world(),z=cam.z;w.style.transform='translate('+cam.x+'px,'+cam.y+'px) scale('+z+')';
  // Far away the names grow, so that they can still be read.
  const g=Math.round(clamp(.78/z,1,2.6)*25)/25;
  if(g!==grow){
   grow=g;w.style.setProperty('--grow',g);w.style.setProperty('--growpic',clamp(.6/z,1,2.4).toFixed(2));
   w.classList.toggle('far',z<.62);w.classList.toggle('tiny',z<.45);w.classList.toggle('least',z<.38);
  }
  // Only the lines keep their size: said to all cards it would dress each of them anew.
  window.Ties?.scale(clamp(1/z,.6,3).toFixed(2));
  $('canvasScale').textContent=Math.round(z*100)+' %';
  window.Draw?.follow();soon();
 }
 // Once the hand rests, the cards in sight get what they show.
 const soon=()=>{clearTimeout(settle);settle=setTimeout(look,90)};
 const inSight=(c,by=0)=>{const s=size(),x=c.spot.x*cam.z+cam.x,y=c.spot.y*cam.z+cam.y;return x<s.w+by&&x+c.spot.w*cam.z>-by&&y<s.h+by&&y+c.high*cam.z>-by};
 // For a hand that draws: where the ground lies in the window, the card at a place of it with the page it shows, and how it is pushed.
 const lies=()=>{const g=ground().getBoundingClientRect();return {x:g.left+cam.x,y:g.top+cam.y,z:cam.z}};
 const faceOf=c=>c.pic?.paper&&c.face?.isConnected&&!c.f.excerpt?c.pic.paper:null;
 function sheet(handle){const c=cards.get(handle),p=c&&faceOf(c);if(!p)return null;const b=c.pic.page.getBoundingClientRect();return {...p,x:b.left,y:b.top,w:b.width,h:b.height}}
 function under(x,y){
  const g=lies(),q={x:(x-g.x)/g.z,y:(y-g.y)/g.z},c=[...cards.values()].filter(c=>q.x>=c.spot.x&&q.x<c.spot.x+c.spot.w&&q.y>=c.spot.y&&q.y<c.spot.y+c.high).reduce((a,b)=>a&&(a.top||0)>(b.top||0)?a:b,null);
  if(!c)return null;const p=faceOf(c),b=p&&c.face.getBoundingClientRect();return {handle:c.f.handle,page:p&&x>=b.left&&x<b.right&&y>=b.top&&y<b.bottom?p.page:null};
 }
 const push=(dx,dy)=>{still();cam.x+=dx;cam.y+=dy;cam.auto=cam.beside=false;paint()},pinch=(f,x,y)=>{const g=ground().getBoundingClientRect();zoom(f,x-g.left,y-g.top)};
 // What is drawn on the ground lies over the cards; what is drawn on a page is in its card.
 let inkOf=null,inkBox=null;
 function inked(handle=null){
  if(handle!=null){const c=cards.get(handle);if(c)Cards.ink(c);return}
  const all=window.Strokes?.ground();if(!all||all===inkOf&&inkBox)return;if(!inkBox){if(!all.length)return;world().append(inkBox=node('div','ink inkGround'))}
  inkOf=all;Ink.ground(inkBox,all);dock();$('canvasEmpty').hidden=cards.size>0||all.length>0;
 }
 const strokes=()=>window.Strokes?.places()||[];
 function look(){if(!drawn||!size().w||$('canvasGround').inert)return;Cards.fade([...cards.values()].filter(c=>inSight(c,200)));
  // Nearest to the middle first, and nothing nobody sees.
  const r=room(),x=((r.l+r.r)/2-cam.x)/cam.z,y=((r.t+r.b)/2-cam.y)/cam.z,far=c=>Math.hypot(c.spot.x+c.spot.w/2-x,c.spot.y+c.high/2-y);
  Cards.want([...cards.values()].filter(c=>inSight(c)).sort((a,b)=>far(a)-far(b)));
 }
 function zoom(factor,x=size().w/2,y=size().h/2){
  still();const z=clamp(cam.z*factor,LEAST,MOST),px=(x-cam.x)/cam.z,py=(y-cam.y)/cam.z;
  Object.assign(cam,{x:x-px*z,y:y-py*z,z,auto:false,beside:false});paintOften();
 }
 const paintOften=Move.often(()=>paint());
 // The view travels to a place of its own; a hand on the ground stops it where it is. What is decided meanwhile
 // reckons with where it is going.
 const eye=new Move.Body({x:0,y:0,z:1},at=>{Object.assign(cam,at);paint()}),still=()=>eye.stop(),aimed=()=>eye.moving?eye.goal:{x:cam.x,y:cam.y,z:cam.z};
 function glide({x,y,z,auto=false,beside=false}){
  Object.assign(cam,{auto:!!auto,beside:!!beside});
  if(!drawn){Object.assign(cam,{x,y,z});paint();return}
  const s=size(),way=(c,n)=>Math.abs((c-cam[n])/cam.z*z+(n==='x'?x:y)-c);
  eye.from({x:cam.x,y:cam.y,z:cam.z}).go({x,y,z},{ms:Move.time(Math.max(way(0,'x'),way(s.w,'x'),way(0,'y'),way(s.h,'y')))});
 }
 const boxOf=c=>({x:c.spot.x,y:c.spot.y,w:c.spot.w,h:c.high});
 const boxes=(list=cards.values())=>[...list].map(boxOf);
 function around(list){
  if(!list.length)return null;
  const x=Math.min(...list.map(b=>b.x)),y=Math.min(...list.map(b=>b.y));
  return {x,y,w:Math.max(...list.map(b=>b.x+b.w))-x,h:Math.max(...list.map(b=>b.y+b.h))-y};
 }
 const there=({x,y,z})=>Math.abs(cam.x-x)<.5&&Math.abs(cam.y-y)<.5&&Math.abs(cam.z-z)<1e-4;
 // By itself the view never gets smaller than can be read at a glance; asked for all, it shows all.
 function fitted(floor=OWN){
  const all=around([...boxes(),...(window.Ties?.frames()||[]),...(window.Strokes?.around()||[])]),r=room();
  if(!all)return {x:0,y:0,z:1,auto:true};
  const z=clamp(Math.min((r.r-r.l-2*PAD)/all.w,(r.b-r.t-2*PAD+8)/all.h),floor,1);
  return {x:r.l+Math.max(PAD,(r.r-r.l-all.w*z)/2)-all.x*z,y:r.t+18-all.y*z,z,auto:true};
 }
 const fit=(slow=true,floor)=>{if(!size().w)return;const to=fitted(floor);if(slow)glide(to);else{still();Object.assign(cam,to);paint()}};
 // A file lies over part of the ground, which stays as it is: it only makes way as far as the file's own
 // card needs to be seen beside it. Once no file is open it goes back, unless a hand moved it since.
 function beside(handle=own?.card){
  if(!drawn||!size().w)return;
  if(handle==null){const to=own;own=null;if(to&&cam.beside)glide(to.cam.auto?fitted():to.cam);else if(to)look();return}
  const f=host.file?.(handle),mine=cards.get(handle)||[...cards.values()].find(c=>f?.identity&&c.f.identity===f.identity),moved=own&&!cam.beside,covered=host.room?.()?.covered;
  own={cam:own?.cam||{...cam,...aimed()},card:handle};
  if(!moved){cam.beside=true;cam.auto=false}
  if(mine&&!covered)bring(mine);
 }
 // Something that lies over the ground has moved.
 const refit=()=>{if(cam.auto)fit();else if(cam.beside)beside()};
 // Under the open results, and where every card is seen anyway, the ground stays as it is. What was kept
 // meanwhile comes into sight once the results are folded.
 let owed=null;
 const allSeen=(least=2)=>{
  const r=room(),v=aimed(),whole=b=>{const x=b.x*v.z+v.x,y=b.y*v.z+v.y;return x>=r.l-1&&y>=r.t-1&&x+b.w*v.z<=r.r+1&&y+b.h*v.z<=r.b+1};
  return cards.size>=least&&[...boxes(),...(window.Ties?.frames()||[]),...(window.Strokes?.around()||[])].every(whole);
 };
 function follow(c=null){
  if(host.list?.()){owed=c||owed;paint();return}
  if(allSeen())paint();else fit();
 }
 function folded(){
  const c=owed;if(!c||!drawn||host.list?.())return;owed=null;
  if(cam.auto)fit();else if(cards.get(c.f.handle)===c)bring(c);
 }
 const at=(x,y)=>{const r=ground().getBoundingClientRect();return {x:Math.round((x-r.left-cam.x)/cam.z),y:Math.round((y-r.top-cam.y)/cam.z)}};
 // A card comes into sight; where it is already nothing moves.
 function bring(c){
  const r=room(),v=aimed(),l=c.spot.x*v.z+v.x,t=c.spot.y*v.z+v.y,w=c.spot.w*v.z,h=c.high*v.z;let {x,y,z}=v;
  if(l<r.l+8)x+=r.l+20-l;else if(l+w>r.r-8)x-=Math.min(l-r.l-20,l+w-r.r+20);
  if(t<r.t+4)y+=r.t+16-t;else if(t+h>r.b-4)y-=Math.min(t-r.t-16,t+h-r.b+14);
  if(x!==v.x||y!==v.y)glide({x,y,z,beside:cam.beside});
 }
 function pointOut(c){c.node.classList.remove('pointedOut');void c.node.offsetWidth;c.node.classList.add('pointedOut');setTimeout(()=>c.node.classList.remove('pointedOut'),1900)}

 // ---- places
 const clash=(b,others,by=12)=>others.some(o=>b.x<o.x+o.w+by&&b.x+b.w+by>o.x&&b.y<o.y+o.h+by&&b.y+b.h+by>o.y);
 // Without its width every word would stand on a line of its own.
 const probed=c=>{c.node.classList.add('probe');c.node.style.width=c.spot.w+'px';world().append(c.node)};
 // How large the card of a file will be, before it is there.
 function probe(f){
  const c=Cards.make({...f,spot:{x:0,y:0,...Cards.size(f)}});probed(c);
  Cards.fill(c,{name:f.name||t('File'),more:''});Cards.measure([c]);const s={w:c.spot.w,h:Math.max(60,c.high)};Cards.drop(c);return s;
 }
 // The parts beside the open results, from the left.
 function sides(){const r=room(),l=host.list?.();return l?[{...r,r:Math.min(r.r,l.x)},{...r,l:Math.max(r.l,l.x+l.w)}]:null}
 // The first free place in sight, else below everything. Beside the results one card follows below the other.
 function clear(s,others){
  const r=room(),v=aimed();
  for(const p of sides()||[r]){
   const x0=(p.l+18-v.x)/v.z,y0=(p.t+18-v.y)/v.z,x1=(p.r-18-v.x)/v.z-s.w,y1=(p.b-10-v.y)/v.z-s.h,put=(x,y)=>clash({x,y,...s},others)?null:{x:Math.round(x),y:Math.round(y),...s};
   if(p===r){for(let y=y0;y<=y1;y+=ROW)for(let x=x0;x<=x1;x+=ROW){const at=put(x,y);if(at)return at}}
   else for(let x=x0;x<=x1;x+=ROW)for(let y=y0;y<=y1;y+=ROW){const at=put(x,y);if(at)return at}
  }
  return gap(s,others,(r.r-r.l)/Math.max(v.z,.5)-60);
 }
 // The first free place among all of them, no further out than they lie or than this is wide.
 function gap(s,others,least){
  const all=around(others),wide=Math.max(all.w,least);
  for(let y=all.y;;y+=ROW)for(let x=all.x;x<=all.x+Math.max(0,wide-s.w);x+=ROW)if(!clash({x,y,...s},others))return {x:Math.round(x),y:Math.round(y),...s};
 }
 // A new card: beside its own file if there is room.
 function free(f){
  const s=size().w?probe(f):Cards.size(f),others=[...boxes(),...(window.Ties?.frames()||[]),...strokes()];
  if(!others.length){
   const free=sides()?.map(p=>p.r-p.l-36);if(!free)return {x:0,y:0,...s};
   // The ground is empty yet: the first card is as large as it has room beside the results.
   still();Object.assign(cam,{x:0,y:0,z:clamp(Math.max(...free)/s.w,.5,1),auto:true,beside:false});return clear(s,[{x:0,y:0,w:0,h:0}]);
  }
  const kin=[...cards.values()].filter(c=>c.f.identity===f.identity).sort((a,b)=>b.spot.y-a.spot.y);
  for(const c of kin){
   const near=[...boxes(),...(window.Ties?.frames(Ties.of(c.f.handle))||[])];
   for(const [x,y] of [[c.spot.x,c.spot.y+c.high+16],[c.spot.x+c.spot.w+GAP,c.spot.y]])if(!clash({x,y,...s},near))return {x,y,...s};
  }
  return clear(s,others);
 }
 // A new card under those of its group: at the foot of the column with the most room. What then lies in the way goes down
 // as far as it must, a group as a whole. Null where none of them is drawn.
 function below(f,handles){
  const own=handles.map(h=>cards.get(h)).filter(Boolean);if(!own.length||!window.Ties)return null;
  const s=size().w?probe(f):Cards.size(f),over=(a,b)=>a.x<b.x+b.w&&a.x+a.w>b.x,end=c=>c.spot.y+c.high;
  const foot=own.filter(c=>!own.some(o=>o!==c&&end(o)>end(c)&&over(o.spot,c.spot))).sort((a,b)=>end(a)-end(b)||a.spot.x-b.spot.x)[0];
  const spot={x:foot.spot.x,y:Math.round(end(foot)+18),...s},at=new Map([...cards].map(([h,c])=>[h,boxOf(c)])),was=Ties.around(handles,at),grown=Ties.around([...handles,'new'],new Map([...at,['new',spot]]));
  const tied=Ties.groups().filter(g=>!g.some(h=>handles.includes(h))),loose=[...at.keys()].filter(h=>!handles.includes(h)&&!tied.some(g=>g.includes(h)));
  // What lay in the frame before stays there, unless the new card would come to lie on it.
  // Beside the frame, however near, nothing is in the way, nor what lay as near above it.
  const near=(a,b)=>over(a,b)&&a.y<b.y+b.h+12&&a.y+a.h+12>b.y;
  const inside=box=>was&&(clash(box,[was],0)?!clash(box,[spot],0):near(box,was)&&!clash(box,[grown],0));
  const rest=[...tied.map(g=>({cards:g,box:Ties.around(g,at)})),...loose.map(h=>({cards:[h],box:at.get(h)}))].filter(r=>r.box).sort((a,b)=>a.box.y-b.box.y),stay=rest.filter(r=>inside(r.box)).map(r=>r.box),marks=strokes(),there=[grown],moves=[];
  // A drawing means the place it was drawn at: nothing is put on it, and what it lies on or beside is not moved away.
  if(clash(spot,marks))return null;
  for(const {cards:list,box} of rest){
   if(stay.includes(box)||!there.some(b=>near(box,b)))continue;
   const to={...box};for(let hit;(hit=[...there,...stay].find(b=>near(to,b)));)to.y=hit.y+hit.h+28;
   if(clash(box,marks)||clash(to,marks))return null;
   there.push(to);
   for(const h of list){const c=cards.get(h);if(c)moves.push([h,{...saved(c),y:Math.round(c.spot.y+to.y-box.y)}])}
  }
  return {spot,moves};
 }
 // Places in another Space: as these cards lie to each other, where all of them are free among those there.
 // Ones that are not drawn are as high as they would be. `tied`: the cards of each group there or coming along.
 function among(list,there,tied,labels){
  if(!there.length)return list.map(f=>f.spot);
  const all=[...list,...there],high=new Map(all.map(f=>[f,cards.get(f.handle)?.high||f.spot.h])),far=size().w?all.filter(f=>!cards.has(f.handle)).map(f=>[f,Cards.make({...f,spot:{...f.spot}})]):[];
  for(const [f,c] of far){probed(c);Cards.fill(c,labels.get(f)||{name:f.name||t('File'),more:''})}
  Cards.measure(far.map(([,c])=>c));for(const [f,c] of far){high.set(f,c.high);Cards.drop(c)}
  const at=new Map(all.map(f=>[f.handle,{x:f.spot.x,y:f.spot.y,w:f.spot.w,h:high.get(f)}])),mine=new Set(list.map(f=>f.handle));
  const frames=on=>tied.filter(g=>on===mine.has(g[0])).map(g=>window.Ties?.around(g,at)).filter(Boolean),from=around([...list.map(f=>at.get(f.handle)),...frames(true)]);
  const to=gap({w:from.w,h:from.h},[...there.map(f=>at.get(f.handle)),...frames(false)],1100);
  return list.map(f=>({...f.spot,x:Math.round(f.spot.x+to.x-from.x),y:Math.round(f.spot.y+to.y-from.y)}));
 }
 // Cards that lie among others are laid together where there is room for them and their frame.
 function gather(handles,{side,head}){
  const list=handles.map(h=>cards.get(h)).filter(Boolean),to=new Map(),own=lots(whole(list),to),b=board(own,0,0,1.25),others=boxes([...cards.values()].filter(c=>!list.includes(c)));
  for(const g of window.Ties?.groups()||[]){const left=around(boxes(g.filter(h=>!handles.includes(h)).map(h=>cards.get(h)).filter(Boolean)));if(left)others.push({x:left.x-side,y:left.y-head,w:left.w+2*side,h:left.h+head+side})}
  const at=clear({w:b.w+2*side,h:b.h+head+side},others);board(own,at.x+side,at.y+head,1.25);
  travel(to);
  return [...to.keys()].map(c=>[c.f.handle,saved(c)]);
 }
 // In columns of one width: each next one goes where the pile is lowest, in as many columns as
 // make all of it as large as it can be seen.
 function board(items,x,y,shape){
  const run=(n,put)=>{
   const c=Array(n).fill(0);let right=0;
   for(const it of items){
    let best=0,low=Infinity;for(let i=0;i+it.m<=n;i++){const t=Math.max(...c.slice(i,i+it.m));if(t<low-1){low=t;best=i}}
    if(put)it.put(x+best*COL,y+low);for(let i=best;i<best+it.m;i++)c[i]=low+it.h+(it.gap||ROW);right=Math.max(right,best+it.m);
   }
   return {w:right*COL-GAP,h:Math.max(...c)};
  };
  if(!items.length)return {w:0,h:0};
  const least=Math.max(...items.map(i=>i.m)),most=Math.min(60,items.reduce((t,i)=>t+i.m,0));let n=least,far=-1;
  for(let t=least;t<=Math.max(least,most);t++){const r=run(t),z=Math.min(shape*1000/r.w,1000/r.h);if(z>far*1.02){far=z;n=t}}
  return run(n,true);
 }
 const spans=w=>Math.max(1,Math.ceil((w+GAP-2)/COL));
 // As a person reads: row by row, each from the left. What begins beside the upper half of a row's first one is in that row.
 function rows(list){
  const out=[];let rest=[...list].sort((a,b)=>a.y-b.y);
  while(rest.length){
   const first=rest[0],row=new Set(rest.filter(b=>b===first||b.y<first.y+Math.min(first.h,b.h)/2));
   out.push(...[...row].sort((a,b)=>a.x-b.x));rest=rest.filter(b=>!row.has(b));
  }
  return out;
 }
 // The groups there are, each with its cards and the room it takes.
 const grouped=()=>(window.Ties?.groups()||[]).map(of=>({...around(boxes(of.map(h=>cards.get(h)).filter(Boolean))),of})).filter(g=>g.h);
 // These cards in the order they are read: each group as a whole where it lies, among those that are in none.
 function reading(handles){
  const all=grouped(),tied=new Set(all.flatMap(g=>g.of)),single=list=>list.filter(h=>handles.includes(h)&&cards.has(h)).map(h=>({...boxOf(cards.get(h)),of:[h]}));
  return rows([...all,...single(handles.filter(h=>!tied.has(h)))]).flatMap(g=>rows(single(g.of))).flatMap(one=>one.of);
 }
 // Each file with the passages taken from it right below, in the order they lie now.
 function lots(list,to){
  const order=[...list].sort((a,b)=>Math.round((a.spot.y-b.spot.y)/90)||a.spot.x-b.spot.x),all=[],by=new Map();
  for(const c of order){const key=c.f.identity||c.f.handle;if(!by.has(key)){by.set(key,[]);all.push(by.get(key))}by.get(key).push(c)}
  return all.map(own=>{
   own.sort((a,b)=>!!a.f.excerpt-!!b.f.excerpt||(a.f.passage?.page||0)-(b.f.passage?.page||0));
   return {m:Math.max(...own.map(c=>spans(c.spot.w))),h:own.reduce((h,c)=>h+c.high+ROW,-ROW),gap:ROW+4,put(x,y){for(const c of own){to.set(c,{...c.spot,x:Math.round(x),y:Math.round(y)});y+=c.high+ROW}}};
  });
 }
 const shape=()=>{const r=room();return clamp((r.r-r.l-44)/Math.max(300,r.b-r.t),.5,2.6)};
 function block(list,to){
  const own=lots(list,to),b=board(own,0,0,1.25);
  return {m:spans(b.w+28),h:b.h+34,gap:26,put(x,y){board(own,x+14,y+42,1.25)}};
 }
 // By the days of its files, as an assistant's Space is laid out. The first time it just stands so.
 function byDays(first=false){
  const all=[...cards.values()];for(const c of all)c.spot={...c.spot,w:Made.WIDE,own:!first&&c.spot.own};remeasure(all,()=>Made.LIMIT);
  const at=Made.plan(all.map(c=>({handle:c.f.handle,high:c.high,day:c.f.said?.day})),(window.Ties?.groups()||[]).map(cards=>({cards})),shape());
  const to=new Map(all.map(c=>[c,{...c.spot,...at.get(c.f.handle)}]));if(!first)return place(to,[],true);
  // What the hand holds stays in it, and the view with it. Its new place is told, and is where it goes if it is let go of.
  for(const [c,spot] of to)if(inHand(c))(brush.laid??=new Map()).set(c,spot);else{c.spot=spot;put(c)}
  window.Ties?.draw();if(!brush?.laid)fit(false);return all.map(c=>[c.f.handle,saved({...c,spot:to.get(c)})]);
 }
 const inHand=c=>!!brush?.moved&&(!!brush.of?.has(c)||brush.size===c);
 const dated=()=>[...cards.values()].some(c=>c.f.said?.day);
 // With groups that are new, all of it is one change. Answers with the way back to the view as it was.
 function arrange(fresh=[]){
  const was={...cam};if(!fresh.length&&dated()){byDays();fit();return ()=>glide(was)}
  const to=new Map(),groups=[...rows(grouped()).map(g=>g.of),...fresh.map(g=>g.cards)],inside=new Set(groups.flat()),all=[...cards.values()];
  whole(all);board([...groups.map(g=>block(all.filter(c=>g.includes(c.f.handle)),to)).filter(b=>b.h>34),...lots(all.filter(c=>!inside.has(c.f.handle)),to)],0,0,shape());
  place(to,fresh.map(g=>({op:'group',...g})),true);fit();return ()=>glide(was);
 }
 // Cards on their way to new places: from where they are seen now, in a light wave where all are laid out anew.
 // Lines and frames wait until all of them stand. What is never in sight just stands there.
 const flying=new Set();
 function travel(to,wave=false){
  const aim=fitted(),seen=(b,v)=>{const s=size(),x=b.x*v.z+v.x,y=b.y*v.z+v.y;return x<s.w&&x+b.w*v.z>0&&y<s.h&&y+b.h*v.z>0},go=[];
  for(const [c,spot] of to){
   const by=c.way?.moving?c.way.at:{x:0,y:0},old=boxOf(c),dx=old.x+by.x-spot.x,dy=old.y+by.y-spot.y;c.spot=spot;put(c);
   if(Move.calm()||Math.hypot(dx,dy)<2||!drawn)continue;
   if([cam,...(cam.auto||wave?[aim]:[])].some(v=>seen({...old,x:spot.x+dx,y:spot.y+dy},v)||seen(boxOf(c),v)))go.push([c,dx,dy]);else home(c);
  }
  go.sort(([a],[b])=>a.spot.x+a.spot.y-b.spot.x-b.spot.y).forEach(([c,x,y],i)=>{
   c.way??=new Move.Body({x:0,y:0},at=>{c.node.style.translate=at.x||at.y?at.x+'px '+at.y+'px':''});
   if(!c.way.moving)c.way.from({x,y});else c.way.shift({x:x-c.way.at.x,y:y-c.way.at.y});
   flying.add(c);c.way.draw(c.way.at);c.way.go({x:0,y:0},{ms:Move.time(Math.hypot(x,y)*cam.z),wait:wave?Move.wave(i,go.length):0,done:()=>home(c)});
  });
  if(flying.size)world().classList.add('gliding');
 }
 function home(c){c.way?.set({x:0,y:0});if(flying.delete(c)&&!flying.size){world().classList.remove('gliding');window.Ties?.draw()}}
 // The new places of several cards are one change, and one step back.
 function place(to,more,wave){if(wave)travel(to,true);else for(const [c,spot] of to){c.spot=spot;put(c)}window.Ties?.draw();host.moved([...to].map(([c])=>[c.f.handle,saved(c)]),more)}
 // What an assistant put there grows no further than it was laid out for, so that height is the one that is kept.
 const saved=c=>({x:Math.round(c.spot.x),y:Math.round(c.spot.y),w:Math.round(c.spot.w),h:Math.round(c.spot.own?c.spot.h:!c.f.said&&['text','table','lost'].includes(c.kind)?Cards.size(c.f).h:c.high),own:!!c.spot.own});

 // ---- choosing
 function pick(handles,on=true){
  for(const h of handles){const c=cards.get(h);if(!c)continue;if(on)picked.add(h);else picked.delete(h);c.node.classList.toggle('picked',on);c.name.setAttribute('aria-pressed',String(on))}
  dock();window.Ties?.draw();
 }
 const unpick=()=>{if(picked.size)pick([...picked],false)};
 const chosen=c=>c&&!picked.has(c.f.handle)?[c]:[...picked].map(h=>cards.get(h)).filter(Boolean);
 // Sorting is worth a button once enough cards lie about in no group.
 const sortable=()=>!!window.Ties&&[...cards.keys()].filter(h=>!Ties.of(h)).length>=LOOSE;
 let turning=false;
 const turns=any=>{turning=any;dock()};
 function dock(){
  const n=picked.size,box=$('canvasActs'),stood=()=>$('canvasDock').hidden+' '+$('canvasSort').hidden,was=stood();$('canvasDock').hidden=n>0||!cards.size&&!turning&&!inkOf?.length;$('canvasDock').classList.toggle('bare',!cards.size&&!inkOf?.length);$('canvasSort').hidden=!sortable();box.hidden=!n;if(!n){if(was!==stood())host.slim?.();return}
  const b=(text,fn,off)=>{const x=button(text,fn);x.disabled=!!off;return x},spare=x=>{x.dataset.spare='1';return x},list=[...picked],compare=host.both?.(list);
  box.replaceChildren(spare(node('span','',many(n,'{n} card','{n} cards'))),
   ...(compare?[spare(b(t('Compare'),compare))]:[]),...(window.Ties?[spare(b(t('Group'),()=>Ties.group(list))),...(n===2?[spare(b(t('Link'),()=>Ties.link(...list)))]:[])]:[]),
   spare(b(t('Copy'),()=>host.copy(list))),...(Guide.here()?[]:[b(t('Move to …'),e=>host.elsewhere(list,e.currentTarget))]),b(t('Take out'),()=>host.out(...list)),
   sign('clear',t('Choose nothing'),'',()=>{unpick();ground().focus({preventScroll:true})}));host.slim?.();
 }

 // ---- the cards
 // While its file is open, or on its way back, a card is a pale print of itself.
 const prints=new Set(),mark=c=>c.node.classList.toggle('reading',!!drawn?.open?.includes(c.f.handle)||prints.has(c.f.handle));
 function print(handle,on){if(on)prints.add(handle);else prints.delete(handle);const c=cards.get(handle);if(c)mark(c)}
 // Where a card is seen in the window, and what it looks like there.
 const seen=handle=>{const c=cards.get(handle),g=ground().getBoundingClientRect();return c?{x:g.left+c.spot.x*cam.z+cam.x,y:g.top+c.spot.y*cam.z+cam.y,w:c.spot.w*cam.z,h:c.high*cam.z}:null};
 function twin(handle){
  const c=cards.get(handle),w=world(),l=c&&Travel.look(c.node,{w:c.spot.w,h:c.high});if(!l)return null;
  l.node.classList.remove('reading','picked','held','arrive','kin');l.node.style.zIndex='';l.words=!c.pic;
  l.world={ground:'var('+(c.kind==='slip'?'--slip':'--paper')+')',cls:['far','tiny','least'].filter(k=>w.classList.contains(k)).join(' '),vars:{'--grow':w.style.getPropertyValue?.('--grow')||1,'--growpic':w.style.getPropertyValue?.('--growpic')||1}};return l;
 }
 function put(c){Object.assign(c.node.style,{left:c.spot.x+'px',top:c.spot.y+'px',width:c.spot.w+'px',height:c.high+'px'})}
 // The picture of a card comes after its place is known, and may be higher than what was kept: it takes the
 // room there is down to the next card. Over one that lies on its lower half it gets no higher than it was kept.
 // One without a picture of its own opens over the others while it plays: a line has no room for a film.
 function till(c){
  if(c.f.film)return 1200;
  const {x,y,w,h}=c.spot,over=c.face?h/2:64,under=o=>o.x<x+w&&o.x+o.w>x&&o.y>=y+over,below=[...cards.values()].filter(o=>o!==c&&under(o.spot));
  // Where an assistant's groups stand below each other, the frame of the next one ends it, too.
  const own=c.f.said&&drawn.groups?.find(g=>g.cards.includes(c.f.handle)),next=c.f.said&&window.Ties?Ties.frames(own?.id,drawn.groups).filter(under):[];
  return clamp(Math.min(...below.map(o=>o.spot.y-16),...next.map(b=>b.y-(own?28:14)))-y,c.face?h:80,1200);
 }
 // Where all are laid anew each gets the room it needs.
 const whole=list=>{remeasure(list.filter(c=>c.tight),null);return list};
 function remeasure(list,by=till){if(!list.length||!size().w)return;Cards.measure(list,by);for(const c of list)put(c);Cards.fade(list)}
 function drop(c){home(c);Cards.drop(c);cards.delete(c.f.handle);picked.delete(c.f.handle)}
 const nextTo=(c,[dx,dy])=>{
  const o=boxOf(c),mid={x:o.x+o.w/2,y:o.y+o.h/2};let best=null;
  for(const n of cards.values())if(n!==c){
   const b=boxOf(n),x=b.x+b.w/2-mid.x,y=b.y+b.h/2-mid.y,on=x*dx+y*dy,off=Math.abs(x*dy)+Math.abs(y*dx);
   if(on>4){const cost=on+off*2.2;if(!best||cost<best.cost)best={n,cost}}
  }
  return best?.n;
 };
 function keys(e,c){
  const d={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key];
  if(e.key==='ContextMenu'||e.shiftKey&&e.key==='F10'){const r=c.node.getBoundingClientRect();host.menu(c.f.handle,chosen(c).map(o=>o.f.handle),r.left+20,r.top+30)}
  else if(e.ctrlKey&&e.key===' ')pick([c.f.handle],!picked.has(c.f.handle));
  else if(e.altKey||e.ctrlKey||e.metaKey)return;
  else if(d&&e.shiftKey){const to=new Map(chosen(c).map(o=>[o,shifted(o,d[0]*STEP,d[1]*STEP)]));place(to);bring(c)}
  else if(d)nextTo(c,d)?.name.focus({preventScroll:true});
  else if(Commands.is('takeOut',e))host.out(...chosen(c).map(o=>o.f.handle));
  else return;
  e.preventDefault();e.stopPropagation();
 }
 const shifted=(c,dx,dy)=>({...c.spot,x:clamp(Math.round(c.spot.x+dx),-FAR,FAR),y:clamp(Math.round(c.spot.y+dy),-FAR,FAR)});
 function wire(c){
  c.name.onfocus=()=>{if(!brush)bring(c)};
  c.name.onkeydown=e=>keys(e,c);
  // By key or by a reader; the pointer has its own way, because it can also mean to move.
  c.name.onclick=e=>{if(!e.detail)host.open(c.f.handle)};
 }
 function draw(now){
  const anew=before!==now.space;
  // What only made way for an open file is seen again as it was.
  if(anew){cams.set(before,{...(own&&cam.beside?own.cam:{...cam,...aimed()}),of:sized});cam=cams.get(now.space)||{x:0,y:0,z:1,auto:true};own=null;still();before=now.space}
  const here=new Set(now.files.map(f=>f.handle)),held=[...cards.values()].findIndex(c=>c.node.contains(document.activeElement)),old=cards.size;
  for(const c of [...cards.values()])if(anew||!here.has(c.f.handle))drop(c);
  const lost=old>cards.size,fresh=[],built=[],moved=new Map();
  const back=!drawn;drawn=now;
  for(const f of now.files){
   let c=cards.get(f.handle);
   if(!c){c=Cards.make(f);cards.set(f.handle,c);world().append(c.node);if(!back&&!anew)fresh.push(c)}
   const wide=c.spot.w,tall=c.spot.h,own=c.spot.own;c.f=f;
   if(!brush?.of?.has(c)&&brush?.size!==c){if(!anew&&(c.spot.x!==f.spot.x||c.spot.y!==f.spot.y)&&!fresh.includes(c))moved.set(c,{...f.spot});else c.spot={...f.spot}}
   if(filled(c))built.push(c);else if(c.old||c.tight||wide!==c.spot.w||tall!==c.spot.h||own!==c.spot.own||c.face0!==JSON.stringify(f.face||null))built.push(c);
   c.node.classList.toggle('picked',picked.has(f.handle));mark(c);put(c);
  }
  // What was taken back travels. Moved by somebody else they just stand there: again and again on their way, many
  // cards cost more memory than the page has.
  if(moved.size)if(now.returns)travel(moved);else for(const [c,spot] of moved){home(c);c.spot=spot;put(c)}
  remeasure(built);
  for(const c of cards.values())Cards.ink(c);inked();
  $('canvasEmpty').hidden=cards.size>0||!!inkOf?.length;
  window.Ties?.draw(now);dock();
  // A frame needs room of its own.
  const tied=window.Ties?.groups().length||0,framed=tied!==frames;frames=tied;
  const s=size();
  // Come back to, a Space is seen as it was left, as long as everything in it still is.
  if(anew&&cam.auto&&cam.of&&cam.of.w===s.w&&cam.of.h===s.h&&allSeen(1))paint();
  else if(cam.auto&&(anew||back||!sized?.w)){fit(false);sized=s}
  else if(cam.auto&&(fresh.length||framed&&!lost||moved.size))follow(fresh.at(-1));
  else if(cam.beside&&(fresh.length||lost))beside();else paint();
  // The file that is read goes along into the other Space, and there too the view is as wide again once it closes.
  if(anew&&now.open?.length)beside(now.open[0]);
  // The card with the keyboard was taken out: the one that follows has it now.
  const left=[...cards.values()];
  if(held>=0&&left.length&&!left.some(c=>c.node.contains(document.activeElement)))left[Math.min(held,left.length-1)].name.focus({preventScroll:true});
  for(const c of fresh)if(!Move.calm()){c.node.classList.add('arrive');setTimeout(()=>c.node.classList.remove('arrive'),480)}
  if(fresh.length&&!cam.auto&&!cam.beside&&!brush?.moved)if(host.list?.())owed=fresh.at(-1);else requestAnimationFrame(()=>{if(cards.has(fresh.at(-1).f.handle))bring(fresh.at(-1))});
 }

 // ---- hands: cards are moved, the ground is pushed with Ctrl or the middle button, a frame chooses
 const xy=e=>{const r=ground().getBoundingClientRect();return {x:e.clientX-r.left,y:e.clientY-r.top}};
 const pair=()=>{const [a,b]=fingers.values();return {x:(a.x+b.x)/2,y:(a.y+b.y)/2,d:Math.max(1,Math.hypot(a.x-b.x,a.y-b.y))}};
 // The card taken last lies on top.
 const raise=c=>{c.node.style.zIndex=c.top=++top};
 // It lets them be seen again with the next press beside it, once it rests.
 function tuck(e){for(const c of cards.values())if(c.f.film&&c.play?.resting()&&!c.node.contains(e.target)&&clash(boxOf(c),[...cards.values()].filter(o=>o!==c).map(boxOf),0))c.play.close()}
 function down(e){
  tuck(e);
  if(e.button>1||e.button===0&&e.target.closest('.sign,.cardStart,.fvTime,.cardNo,.spaceLost button,.tieHand,[contenteditable=true]'))return;
  const p=xy(e);fingers.set(e.pointerId,p);
  if(fingers.size===2){brush?.off?.();brush={kind:'pinch',from:pair(),cam:{...cam}};return}
  if(fingers.size!==1)return;
  still();
  const card=cards.get(e.target.closest('.spaceCard')?.dataset.handle),touch=e.pointerType==='touch',push=e.button===1||e.ctrlKey||e.metaKey||grab;
  brush={kind:push||!card&&touch?'pan':card?e.target.closest('.cardCorner')?'size':'card':'frame',card,start:p,cam:{...cam},moved:false,many:e.shiftKey||e.ctrlKey||e.metaKey};
  // Whether this press has put something away already: a menu, the results, a choice of cards, a name being typed.
  brush.spent=Float.used(e)||!!picked.size||!!document.activeElement?.matches?.('.nameField,[contenteditable=true]');
  if(brush.kind==='size'){brush.size=card;brush.spot={...card.spot};brush.high=card.high}
  if(card&&brush.kind!=='pan')raise(card);
  if(e.button===1)e.preventDefault();
  if(!e.target.closest('button')||brush.kind==='size')ground().setPointerCapture(e.pointerId);
  if(!card&&!push&&!brush.many)unpick();
 }
 function drag(e){
  if(!brush||!fingers.has(e.pointerId))return;
  if(e.pointerType==='mouse'&&!(e.buttons&5)){lift(e,true);return}
  const p=xy(e);fingers.set(e.pointerId,p);
  if(brush.kind==='pinch'){
   if(fingers.size!==2)return;
   const now=pair(),old=brush.cam,z=clamp(old.z*now.d/brush.from.d,LEAST,MOST);
   Object.assign(cam,{x:now.x-(brush.from.x-old.x)*z/old.z,y:now.y-(brush.from.y-old.y)*z/old.z,z,auto:false,beside:false});paint();return;
  }
  const dx=p.x-brush.start.x,dy=p.y-brush.start.y;
  if(!brush.moved){
   if(Math.hypot(dx,dy)<5)return;
   brush.moved=true;brush.off=Escape.add(letGo);ground().setPointerCapture(e.pointerId);showTip(null);
   if(brush.kind==='pan')ground().classList.add('pushed');
   if(brush.kind==='card'){brush.of=new Map(chosen(brush.card).map(c=>[c,{...c.spot}]));
    // The hand takes a card where it is seen, also on its way.
    brush.lead=new Map([...brush.of.keys()].map(c=>{const at=c.way?.moving?c.way.at:{x:0,y:0};home(c);return [c,at]}));for(const c of brush.of.keys())c.node.classList.add('held');window.Ties?.carry([...brush.of.keys()].map(c=>c.f.handle))}
   if(brush.kind==='frame'){brush.box=node('div','spaceFrame');brush.had=new Set(brush.many?picked:[]);ground().append(brush.box)}
  }
  if(brush.kind==='pan'){Object.assign(cam,{x:brush.cam.x+dx,y:brush.cam.y+dy,auto:false,beside:false});paint()}
  if(brush.kind==='card'){cam.auto=false;for(const [c,from] of brush.of){const by=brush.lead.get(c);c.spot={...c.spot,x:clamp(Math.round(from.x+by.x+dx/cam.z),-FAR,FAR),y:clamp(Math.round(from.y+by.y+dy/cam.z),-FAR,FAR)};put(c)}window.Ties?.over(at(e.clientX,e.clientY))}
  if(brush.kind==='size')resize(brush.card,brush.spot,brush.high,dx,dy);
  if(brush.kind==='frame'){
   const l=Math.min(p.x,brush.start.x),t=Math.min(p.y,brush.start.y),w=Math.abs(dx),h=Math.abs(dy);
   Object.assign(brush.box.style,{left:l+'px',top:t+'px',width:w+'px',height:h+'px'});
   const hit=[...cards.values()].filter(c=>{const x=c.spot.x*cam.z+cam.x,y=c.spot.y*cam.z+cam.y;return x<l+w&&x+c.spot.w*cam.z>l&&y<t+h&&y+c.high*cam.z>t}).map(c=>c.f.handle);
   const now=new Set([...brush.had,...hit]);
   for(const c of cards.values())c.node.classList.toggle('picked',now.has(c.f.handle));brush.hit=now;
  }
 }
 // What it shows depends on what is known of its file.
 const filled=c=>{const anew=Cards.fill(c,drawn.labels.get(c.f));if(anew)wire(c);return anew};
 // Across it gets wider. Down it is as high as the hand says, up to all there is; a hand that only went across leaves
 // that as it was, and near its own height, or once all of it shows, a card is as high as it comes again.
 function resize(c,from,high,dx,dy){
  c.spot={...c.spot,w:clamp(Math.round(from.w+dx/cam.z),160,1100),h:from.h,own:from.own};
  if(Math.abs(dy)>=ACROSS){
   Object.assign(c.spot,{h:clamp(Math.round(high+dy/cam.z),44,1400),own:true});remeasure([c],null);
   const {self,whole}=c,all=self>=whole,near=Math.max(ACROSS,all&&c.at?self*.12:0);
   if(Math.abs(c.spot.h-self)<near||all&&c.spot.h>=self)c.spot.own=false;else c.spot.h=c.high;
  }
  remeasure([c],null);soon();window.Ties?.draw();
 }
 // Escape, or the window went away: all is as before.
 const letGo=()=>{for(const id of [...fingers.keys()])lift({pointerId:id},true)};
 function lift(e,cancel=false){
  if(!fingers.delete(e.pointerId)||!brush)return;
  const {kind,card,moved,of,box,hit,many}=brush,done=brush;
  ground().classList.remove('pushed');box?.remove();for(const c of of?.keys()||[])c.node.classList.remove('held');
  if(!fingers.size){done.off?.();brush=null}
  if(kind==='card'&&moved){
   const ties=window.Ties?.landed(at(e.clientX,e.clientY))||[];
   if(cancel)for(const [c,from] of of){c.spot=done.laid?.get(c)||from;put(c)}else host.moved([...of.keys()].map(c=>[c.f.handle,saved(c)]),ties);
   window.Ties?.draw();
  }
  if(kind==='size'&&moved){if(cancel){card.spot=done.laid?.get(card)||done.spot;remeasure([card])}else{card.spot=saved(card);host.moved([[card.f.handle,{...card.spot}]])}}
  if(kind==='frame'&&moved){picked.clear();for(const c of cards.values())c.node.classList.remove('picked');if(!cancel)pick([...hit||[]]);dock()}
  if(!card&&kind==='frame'&&!moved&&!cancel&&!many&&!done.spent)host.bareGround?.();
  if(moved||cancel||!card||kind==='size')return;
  if(many)pick([card.f.handle],!picked.has(card.f.handle));
  else if(kind==='card'&&e.button===0){unpick();card.name.focus({preventScroll:true});if(card.f.state!=='checking'&&card.kind!=='lost')host.open(card.f.handle)}
 }

 // ---- a result dragged from the list
 // held: the row on its way. after: what waits until it was let go.
 let held=null,after=null;
 const over=(x,y)=>x>=0&&y>=0&&x<innerWidth&&y<innerHeight&&(host.bare?.(x,y)??true);
 function begin(e,row,wish,valid){
  if(e.button!==0||e.target.closest('button')||e.pointerType==='touch'||!valid())return;
  const ghost=$('canvasDrop'),work=$('work').classList;let far=false;
  const done=()=>{held=null;ghost.hidden=true;work.remove('canvasDragging')},release=()=>{const f=after;after=null;f?.()};
  Drag.from(e,{node:$('results'),first:8,start(){if(!valid())return false;held=row},go(dx,dy,{clientX:x,clientY:y}){
   if(!valid())return cancelDrag();
   // Only a hand that means it: the list steps aside, and what lies under it can be reached.
   if(!far&&Math.hypot(dx,dy)<60)return;
   if(!far){far=true;work.add('canvasDragging')}
   ghost.hidden=!drawn||!over(x,y);if(ghost.hidden)return;
   Object.assign(ghost.style,{left:x-18+'px',top:y-15+'px',width:300*cam.z+'px',height:200*cam.z+'px'});ghost.textContent=row.file?.name||t('Result');
  },end({clientX:x,clientY:y}){
   const ok=far&&drawn&&valid()&&over(x,y);done();
   if(ok){cam.auto=false;Space.keep({...wish(),spot:at(x-18,y-15),group:window.Ties?.under(at(x,y))||null})}release();
  },back(){done();release()}});
 }
 const cancelDrag=()=>{if(held)Drag.cancel()};

 function init(given){
  host=given;const g=ground();
  Cards.init({icon:host.icon,pictures:host.pictures,lost:h=>Space.lostNote(h),check:h=>Space.check(h),out:h=>host.out(h),face:host.face,view:host.view,first:host.first,// Larger while its pictures play or it says why not, and as before afterwards.
   anew(c){if(cards.get(c.f.handle)!==c)return;if(c.f.film||c.no)raise(c);filled(c);remeasure([c]);window.Ties?.draw()},
   zoom:()=>aimed().z,seen:c=>cards.get(c.f.handle)===c&&inSight(c,200)},c=>{if(cards.get(c.f.handle)===c){remeasure([c],brush?.size===c?null:till);window.Ties?.draw();
   // The card itself was measured just now. Where the view stays, nothing is to be done for all the others.
   // A look at all of them after each of two hundred pictures costs more than drawing them.
   if(cam.auto&&!eye.moving&&!brush&&!allSeen()&&!there(fitted()))follow()}});
  g.addEventListener('pointerdown',down);g.addEventListener('pointermove',drag);
  g.addEventListener('contextmenu',e=>{
   e.preventDefault();const c=cards.get(e.target.closest('.spaceCard')?.dataset.handle);
   if(c)host.menu(c.f.handle,chosen(c).map(o=>o.f.handle),e.clientX,e.clientY);else host.menu(null,[],e.clientX,e.clientY);
  });
  g.addEventListener('wheel',e=>{
   e.preventDefault();still();const k=e.deltaMode===1?16:1;
   if(e.ctrlKey||e.metaKey){const p=xy(e);zoom(Math.exp(-clamp(e.deltaY*k,-120,120)*.002),p.x,p.y)}
   else{cam.x-=(e.shiftKey?e.deltaY:e.deltaX)*k;cam.y-=(e.shiftKey?0:e.deltaY)*k;cam.auto=cam.beside=false;paint()}
  },{passive:false});
  g.addEventListener('keydown',e=>{
   const d=e.target===g&&!e.altKey&&!e.ctrlKey&&{ArrowLeft:[74,0],ArrowRight:[-74,0],ArrowUp:[0,74],ArrowDown:[0,-74]}[e.key];
   if(d){e.preventDefault();e.stopPropagation();still();cam.x+=d[0];cam.y+=d[1];cam.auto=cam.beside=false;paint()}
  });
  for(const [type,on] of [['keydown',true],['keyup',false]])window.addEventListener(type,e=>{if(e.key==='Control'||e.key==='Meta'){grab=on;g.classList.toggle('grab',on)}});
  $('canvasPlus').onclick=()=>zoom(1.22);$('canvasMinus').onclick=()=>zoom(1/1.22);$('canvasFit').onclick=()=>fit(true,LEAST);
  // Once it rests: a border being moved would lay out all cards again and again.
  let rest=0;new ResizeObserver(()=>{clearTimeout(rest);rest=setTimeout(()=>{
   if(!drawn)return;const s=size(),was=sized;sized=s;if(!s.w)return;host.sized?.();
   if(!was?.w)remeasure([...cards.values()].filter(c=>c.old||!c.inner?.offsetHeight||c.high<=44));
   if(cam.auto&&(!was||was.w!==s.w||was.h!==s.h))fit(!!was?.w);else if(cam.beside)beside();else paint();window.Ties?.draw();
  },120)}).observe(g);
  // As in Drag: a hand on the ground marks no text where it comes over an open file.
  document.addEventListener('selectstart',e=>{if(brush)e.preventDefault()});
  window.addEventListener('pointerup',e=>lift(e));
  window.addEventListener('pointercancel',e=>lift(e,true));
  window.addEventListener('blur',()=>{cancelDrag();grab=false;g.classList.remove('grab');letGo();brush?.off?.();brush=null;fingers.clear()});
  // A name being written closes first.
  Escape.add(()=>{if(!picked.size||document.activeElement?.localName==='input')return false;unpick()},g);
  paint();
 }
 const focus=handle=>{const c=cards.get(handle);if(!c||!drawn)return false;c.name.focus({preventScroll:true});return true};
 // Of several the first is in sight for sure, the others as far as they fit.
 const reveal=(...handles)=>{const all=handles.map(h=>cards.get(h)).filter(Boolean);if(!all.length||!drawn)return false;if(all.length>1)bring(all.at(-1));bring(all[0]);all.forEach(pointOut);return true};
 return {init,draw,ground:lies,sheet,under,push,pinch,inked,seen,twin,print,turns,beside,refit,folded,look,focus,reveal,free,below,bare:b=>!clash(b,boxes(),0),among,gather,reading,arrange,byDays,stands:()=>!!drawn&&size().w>0,fit,pick,unpick,begin,cancelDrag,at,
  // Larger or smaller type: what the words need is measured anew.
  retype(){remeasure([...cards.values()]);window.Ties?.draw()},
  stale(handle){const c=cards.get(handle);if(c)Cards.stale(c)},
  box:handle=>{const c=cards.get(handle);return c?boxOf(c):null},boxes:()=>new Map([...cards].map(([h,c])=>[h,boxOf(c)])),
  node:handle=>cards.get(handle)?.node||null,above:handle=>cards.get(handle)?.top||0,picked:()=>[...picked],all:()=>pick([...cards.keys()]),any:()=>cards.size>0,view:()=>cam,
  glideTo:glide,fitted,bringBox:b=>bring({spot:b,high:b.h}),shift:(list,dx,dy)=>{for(const h of list){const c=cards.get(h);if(c){c.spot=shifted(c,dx,dy);put(c)}}},spotOf:h=>saved(cards.get(h)),
  holding:()=>!!held,afterDrag:f=>{after=f},
  // A search the person typed ends a drag and any refresh that waited for it.
  queryChanged(){after=null;cancelDrag()}};
})();
