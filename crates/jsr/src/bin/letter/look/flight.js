'use strict';
// A file between its card, its result, the part under its row or the search bar, and the place where it is open. One way
// for all of them (look/travel.js): it sets out with the press, and what it looked like stays until the file is drawn.
// Drawing it waits for nothing here. Every file that closes goes back to its card, else to its result, else into the bar.
const Flight=(()=>{
 const READ=980,SIDE=16,TOP=14,HEAD=44;
 // A mail that is not found in its mailbox comes as that file: it is still what set out.
 const partOf=(key,f)=>!!key&&!!f.identity&&key.startsWith(f.identity+'#'),keyOf=f=>Travel.of(f.way)?f.way:f.identity||f.handle,ground='var(--mat)';
 const faceOf=identity=>list.mounted.get(list.rows.findIndex(r=>r.file&&(r.file.identity===identity||identity?.startsWith(r.file.identity+'#')&&identityOf(r)===identity)))?.querySelector('.face')||null;
 // The page under the row, before anything moves. It travels as a page, to where the file will show it: its paper is
 // exactly on the paper of the file when that is drawn. Nothing where the part is no page.
 function pageOf(row){
  const o=list.opened,at=o?.row===row&&o.part?.place?.(),box=o?.host?.querySelector?.('.fvPart'),sheet=box?.querySelector('.fvPage');
  if(!at||!sheet?.cloneNode)return null;
  const from=Travel.boxOf({getBoundingClientRect:()=>at}),cut=Travel.boxOf(box),node=sheet.cloneNode(true),seen=(cut.y+cut.h*.35-from.y)/from.h;
  Object.assign(node.style,{position:'absolute',left:'0px',top:'0px',transformOrigin:'0 0'});
  // Where the page will stand, as far as can be told before the file is open.
  const guess=()=>{const s=Layout.sheet(),h0=s.h-HEAD,w=Math.min(s.w-2*SIDE,READ),h=from.h*w/from.w;return {x:s.x+(s.w-w)/2,y:Math.min(s.y+HEAD+TOP,s.y+HEAD+h0/3-seen*h),w,h}};
  return {box:cut,look:{node,box:cut,world:{ground},place(n,p,now,real){
   // Once the file is drawn it knows better: exactly there, and not seen beside another page.
   const own=real&&[...real.querySelectorAll('.fvPage')].find(x=>x.getAttribute('aria-label')?.endsWith(' '+at.page)),b=own?Travel.boxOf(own):Move.mixBox(from,guess(),p);
   n.style.visibility=real&&!own?'hidden':'';n.style.transform='translate('+(b.x-now.x)+'px,'+(b.y-now.y)+'px) scale('+b.w/from.w+')';
  }}};
 }
 // What stands for it in the list, else: from where its part is unfolded, if it is. A sign for its type only stays as
 // small as it is, in the middle.
 function signOf(row){
  const face=faceOf(identityOf(row)),look=face&&Travel.look(face);if(!look)return null;
  const o=list.opened,part=o?.row===row&&o.host?.querySelector?.('.fvPart');look.world={ground};
  if(['sign','lost'].some(c=>face.classList.contains(c)))look.place=(n,p,now)=>Object.assign(n.style,{width:now.w+'px',height:now.h+'px'});
  return {box:Travel.boxOf(part||face),look};
 }
 // The press. `open` asks for the file; its pane may stand at once, or some hundred milliseconds later (enter).
 let ahead=null,source=null;
 function carry(row,open){
  off();const key=identityOf(row),from=Move.calm()||!key?null:pageOf(row)||signOf(row);
  source=from?.look?{key,...from}:null;open();const left=source;source=null;
  // It set out already, as its pane stood at once, or it is open and stays.
  if(!left||Travel.of(key)||Space.status().shown.some(id=>id===key||partOf(key,{identity:id})))return;
  const turn=Shelf.S.turn;ahead=setOut(key,from,()=>Shelf.S.turn===turn);
 }
 const setOut=(key,from,still)=>Travel.go(key,{from:from.box,to:()=>Layout.sheet(),was:from.look,awaits:true,still,done:t=>Travel.end(t)});
 // Nothing will come of it: the file could not be opened.
 function off(){const t=ahead;ahead=null;if(t&&!t.real)Travel.end(t,true)}
 // Its pane is there. stands: nothing more will come, such as a few words on why it isn't shown.
 function enter(f,pane,card,stands){
  const sent=source?.key||ahead?.key,own=partOf(sent,f);f.way=own?sent:null;const key=own?sent:keyOf(f);let t=Travel.of(key);ahead=null;
  if(Move.calm()){Move.fade(pane);return}
  if(!t?.awaits){
   const from=source?.key===key?source:card?{box:Surface.seen(card),look:Surface.twin(card)}:null;
   source=null;if(!t&&!from?.look){Move.fade(pane);return}
   t=setOut(key,from||{},null);
  }
  Travel.real(t,pane,HEAD);if(stands)Travel.stands(t);
 }
 // The file is drawn, or says why it can't be. False when it was not on its way here.
 function arrive({identity,handle,way}){const t=Travel.of(way)||Travel.of(identity)||Travel.of(handle);if(!t?.awaits)return false;Travel.stands(t);return true}
 function leave(f,pane,card){
  const key=keyOf(f),going=Travel.of(key),was=!going||going.drawn?Travel.look(pane,undefined,true):null,row=!card&&Layout.isOpen()&&(faceOf(f.way)||faceOf(f.identity)); // a mailbox to the line of the mail it was opened from
  if(was)was.world={ground};
  if(Move.calm()||!was&&!going)return;
  if(card)Surface.print(card,true);
  Travel.go(key,{from:going?null:was.box,to:card?()=>Surface.seen(card):row?()=>Travel.boxOf(row):()=>Places.rest(),was,
   now:card?Surface.twin(card):row?Travel.look(row):null,early:.4,late:.8,into:!card&&!row,done:t=>{Travel.end(t);if(card)Surface.print(card,false)}});
 }
 return {carry,arrive,off,enter,leave};
})();
