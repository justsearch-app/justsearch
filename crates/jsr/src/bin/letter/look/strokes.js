'use strict';
// What is drawn, as the window has it: on the pages of each kept file and on the ground of each Space. A change is shown
// at once and said afterwards; the native side (shelf/drawn.rs) keeps it, with the steps back, and tells it again with
// each list. Which of the two knows more is decided here. Owner: drawing.
window.Strokes=(()=>{
 const {S,files,say}=Shelf,FIRST=2**52,PIECE=48e3,MANY=2000;
 const grounds=new Map(),boxes=new WeakMap();
 // turn: how many changes were said. again: the native side refused one when so many were said; until the next one what
 // it tells counts, whatever it is. asked: the change it was asked about, once: one it refused it may never count.
 let turn=0,first=true,again=0,asked=0,last=0,out=new Set(),outside=new WeakMap();
 // Later ones are higher, also in another window and after a restart.
 const next=()=>last=Math.max(last+1,FIRST+(Date.now()-Date.UTC(2026,0,1))*1024+Math.floor(Math.random()*1024));

 // `on` is {space}, a ground, or {f,page}, a page of a file.
 const whole=on=>(on.f?on.f.strokes:grounds.get(on.space))||[],list=on=>on.f?whole(on).filter(one=>one.page===on.page):whole(on);
 // Without those the hand carries just now.
 function seen(all){
  if(!out.size||!all?.some(one=>out.has(one.id)))return all||[];
  let left=outside.get(all);if(!left)outside.set(all,left=all.filter(one=>!out.has(one.id)));return left;
 }
 function paint(on){if(on.f){on.f.v?.strokes?.(seen(on.f.strokes));Surface.inked(on.f.handle)}else if(on.space===S.current)Surface.inked()}
 function without(on,ids=[]){out=new Set(ids);outside=new WeakMap();paint(on)}
 function put(on,all){if(on.f)on.f.strokes=all;else grounds.set(on.space,all)}

 // One act may be more than one message can carry (65,536 bytes): the pieces of it are one step back.
 function pieces(on,gone,more,act){
  const rest=gone.filter(id=>!more.some(one=>one.id===id)),out=[];let now={gone:rest.splice(0,MANY),put:[]},size=now.gone.length*18;
  const send=()=>{out.push(now);now={gone:[],put:[]};size=0};
  while(rest.length){send();now.gone=rest.splice(0,MANY);size=now.gone.length*18}
  for(const one of more){const own=JSON.stringify(one).length+(one.text?.length||0)*5;if(size&&size+own>PIECE)send();now.put.push(one);size+=own}
  send();return out.map((piece,i)=>({op:'draw',card:on.f?on.f.handle:null,space:on.f?.space??S.current,turn:++turn,more:act||i>0,...piece}));
 }
 let just=null;const tell=steps=>Space.offer(t('Kept in {space}',{space:Shelf.nameOf(S.current)}),()=>{for(let k=0;k<steps;k++)Space.turnBack()});
 // more: it belongs to the act before. False: it can't be kept.
 function change(on,gone,more,act=false){
  const own=new Set([...gone,...more.map(one=>one.id)]);if(!own.size)return true;
  const says=pieces(on,gone,more,act),was=whole(on);
  // Drawing on a file keeps it, as one step with what was drawn.
  if(on.f&&on.f.space==null){if(!Space.keepFile(on.f,null,null,says))return false;put(on,[...more]);paint(on);tell(1);just=on.f;setTimeout(()=>just=null);window.Draw?.changed();return true}
  put(on,[...was.filter(one=>!own.has(one.id)),...more].sort((a,b)=>a.id-b.id));
  for(const one of says)Space.did(one);
  // The clean shape follows the stroke that kept the file at once: one Undo there takes back all of it.
  if(just&&just===on.f)tell(2);
  paint(on);window.Draw?.changed();return true;
 }

 // What would be kept if the window closed while this is typed or drawn.
 function wish(on){
  const own=()=>({op:'draw',card:on.f?on.f.handle:null,space:on.f?.space??S.current,turn,gone:[]});let spot=null;
  return one=>on.f&&on.f.space==null?{op:'many',actions:[{op:'keep',handle:on.f.handle,space:S.current,spot:spot??=Surface.free(on.f)},{...own(),put:[one]}]}:{...own(),put:[one]};
 }

 // ---- told by the native side. What it says before it heard of the last change is older than what stands here.
 function knows(drew){
  if(drew===undefined)return true;
  if(first){first=false;turn=Math.max(turn,drew);return true}
  if(drew>=turn){again=0;return true}
  return again===turn;
 }
 function file(f,strokes,drew){if(strokes!==undefined&&(knows(drew)||!f.strokes)){const now=Ink.taken(strokes||[],f.strokes);if(now.length||f.strokes?.length)f.strokes=now}}
 function listed(data){
  const known=knows(data.drew);
  if(known){
   const now=new Map((data.grounds||[]).map(({space,strokes})=>[space,Ink.taken(strokes,grounds.get(space))]));
   grounds.clear();for(const [space,all] of now)grounds.set(space,all);
  }
  // Something was drawn before this was heard: what it says beyond that is asked for once more.
  if(data.drew<turn&&asked!==turn){asked=turn;say({op:'list'})}
  return known;
 }
 const refused=()=>{again=turn};
 const any=space=>!!grounds.get(space)?.length;
 // How much is drawn in a Space, on its ground and on its files.
 const count=space=>(grounds.get(space)?.length||0)+[...files.values()].filter(f=>f.space===space).reduce((n,f)=>n+(f.strokes?.length||0),0);
 // Where something lies on the ground, in its own measure, as few boxes: rows of cells that are touched.
 const CELL=80;
 function places(space=S.current){
  const all=grounds.get(space);if(!all?.length)return [];
  if(!boxes.has(all)){
   const cells=new Map();
   for(const one of all){const b=Ink.box(one);for(let y=Math.floor(b.y/10/CELL);y<=(b.y+b.h)/10/CELL;y++){if(!cells.has(y))cells.set(y,[]);cells.get(y).push([b.x/10,(b.x+b.w)/10])}}
   const found=[];
   for(const [y,spans] of cells){let now=null;for(const [a,b] of spans.sort((p,q)=>p[0]-q[0])){if(now&&a<now.x+now.w+CELL)now.w=Math.max(now.w,b-now.x);else found.push(now={x:a,y:y*CELL,w:b-a,h:CELL})}}
   const x=all.map(Ink.box),l=Math.min(...x.map(b=>b.x))/10,t=Math.min(...x.map(b=>b.y))/10;
   boxes.set(all,{found,around:{x:l,y:t,w:Math.max(...x.map(b=>b.x+b.w))/10-l,h:Math.max(...x.map(b=>b.y+b.h))/10-t}});
  }
  return boxes.get(all).found;
 }
 const around=(space=S.current)=>places(space).length?[boxes.get(grounds.get(space)).around]:[];
 return {next,list,whole,seen,without,change,wish,paint,file,listed,refused,any,count,places,around,ground:()=>seen(grounds.get(S.current)),turn:()=>turn};
})();
