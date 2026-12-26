'use strict';
// Where the bar with the search field and an open file lie in the window, and carrying them to
// another place. Only places: what is open, and why, is in look/layout.js.
window.Places=(()=>{
 const EDGE=8,GAP=12,TOP=10,BAR=520,LEAST=420,LOW=220,NEAR=22,SMALL=760,PAIR=1300;
 // Shares of the room there is, so that a place survives another size of the window. No width or
 // height of the file means: as much as suits the window.
 const FIRST={bar:{x:.5,y:0},file:{x:null,y:0,w:null,h:null}};
 let bar={...FIRST.bar},file={...FIRST.file},tall=46,io={},over=null;
 const size=()=>({W:innerWidth,H:innerHeight});
 const small=()=>innerWidth<SMALL;
 // Whether two files have room beside each other. Else they lie on each other, and one is seen at a time (look/files.js).
 const pair=()=>innerWidth>=PAIR;

 // The bar at rest, and which edge of the window it stands at.
 function rest(){
  const {W,H}=size(),w=Math.min(W-2*EDGE,BAR),x=EDGE+bar.x*(W-2*EDGE-w),down=Math.max(0,H-2*TOP-tall);let y=TOP+bar.y*down;
  // In the middle of an open file it would lie over the text: it waits at the nearer edge.
  if(over&&x<over.x+over.w&&x+w>over.x&&y>TOP+tall&&y<TOP+down-tall)y=TOP+(bar.y<.5?0:down);
  return {x,y,w,h:tall,top:y<70,low:y+tall>H-70,up:y+tall/2>H*.55};
 }
 // What the bar takes away above and below from something as wide as this.
 function ends(x,w){
  const b=rest(),{H}=size(),meet=b.x<x+w&&b.x+b.w>x;
  return {t:meet&&b.top?b.y+b.h+EDGE:GAP,b:meet&&b.low?H-b.y+EDGE:GAP};
 }
 // Beside the cards at the right; with nothing beside it in the middle, and larger.
 const usual=lone=>{const {W}=size();return lone?Math.min(W-2*GAP,1080):W<1000?Math.round(W*.62):clamp(W-560,650,900)};
 const wide=lone=>{const {W}=size();return Math.round(clamp(file.w||usual(lone),Math.min(LEAST,W-2*GAP),W-2*GAP))};
 // Where an open file lies: always whole inside the window. Two of them share it.
 function sheet(i=0,of=1,whole=false,lone=false){
  const {W,H}=size();
  if(of>1&&pair()){
   const w=(W-3*GAP)/2,x=i?W-w-GAP:GAP,a=ends(GAP,w),b=ends(W-w-GAP,w),t=Math.max(a.t,b.t);
   return {x,y:t,w,h:H-t-Math.max(a.b,b.b)};
  }
  const all=whole||small()||of>1,w=all?W-2*EDGE:wide(lone),x=all?EDGE:GAP+(file.x??(lone?.5:1))*(W-2*GAP-w),e=ends(x,w),most=H-e.t-e.b,h=all||!file.h?most:clamp(file.h,Math.min(LOW,most),most);
  return {x,y:e.t+(most-h)*(all?0:file.y),w,h};
 }
 // The larger part of the ground that no file lies on, as what is cut off at each side.
 function room(of=0,whole=false,lone=false){
  const {W,H}=size(),b=rest(),t=b.top?b.y+b.h+EDGE:GAP,low=b.low?H-b.y+EDGE:0;let l=0,r=0,covered=of>1||!!of&&(whole||small());
  if(of&&!covered){const s=sheet(0,1,false,lone);if(s.x>=W-s.x-s.w)r=W-s.x;else l=s.x+s.w;if(W-l-r<200){covered=true;l=r=0}}
  return {l,r,t,b:low+56,low,covered};
 }

 // ---- carrying
 // Escape on the way gives it back to where it was.
 function carry(node,may,start,go){
  node.addEventListener('pointerdown',d=>{
   if(d.button!==0||!may(d))return;let from;const was=[bar,file],set=on=>io.carrying?.(on);
   Drag.from(d,{node,start(){from=start();set(true)},go(dx,dy){go(from,dx,dy);io.placed?.()},end(){set(false);io.save?.(saved())},back(){[bar,file]=was;set(false)}});
  });
 }
 // Near an edge or the middle it stands exactly there.
 const share=(n,all,mid)=>all<=0?0:n<NEAR?0:all-n<NEAR?1:mid&&Math.abs(n-all/2)<NEAR?.5:clamp(n/all,0,1);
 function putBar(x,y){const {W,H}=size(),b=rest();over=null;bar={x:W-2*EDGE-b.w>0?share(x-EDGE,W-2*EDGE-b.w,true):.5,y:share(y-TOP,H-2*TOP-tall)}}
 function putSheet(x,y,w,h){
  const {W,H}=size();w=Math.round(clamp(w,Math.min(LEAST,W-2*GAP),W-2*GAP));x=clamp(x,GAP,W-GAP-w);
  const e=ends(x,w),most=H-e.t-e.b,full=h>most-NEAR;
  file={x:share(x-GAP,W-2*GAP-w,true),y:full?0:share(y-e.t,most-h),w,h:full?null:Math.round(Math.max(LOW,h))};
 }
 const wireBar=(node,may)=>carry(node,may,rest,(b,dx,dy)=>putBar(b.x+dx,b.y+dy));
 function wireSheet(pane,head,free,lies){
  const may=e=>free()&&!small()&&!e.target.closest('button,input');
  carry(head,may,lies,(b,dx,dy)=>putSheet(b.x+dx,b.y+dy,b.w,b.h));
  const {W}=size();
  for(const [side,go] of [
   ['l',(b,dx)=>{const w=clamp(b.w-dx,Math.min(LEAST,W-2*GAP),b.x+b.w-GAP);putSheet(b.x+b.w-w,b.y,w,b.h)}],
   ['r',(b,dx)=>putSheet(b.x,b.y,Math.min(b.w+dx,innerWidth-GAP-b.x),b.h)],
   ['b',(b,dx,dy)=>putSheet(b.x,b.y,b.w,b.h+dy)]]){
   const edge=document.createElement('div');edge.className='sheetEdge '+side;pane.append(edge);carry(edge,may,lies,go);
  }
 }
 // ---- kept: shares in thousandths, sizes in pixels
 const part=n=>Math.round(n*1000);
 const saved=()=>({bar:[part(bar.x),part(bar.y)],file:[part(file.x??1),part(file.y)],wide:file.w,high:file.h});
 function restore(p){
  if(!p)return;
  bar={x:p.bar[0]/1000,y:p.bar[1]/1000};file={x:p.file[0]/1000,y:p.file[1]/1000,w:p.wide||null,h:p.high||null};
 }
 function init(given){io=given}
 return {EDGE,TOP,size,small,pair,rest,sheet,room,wireBar,wireSheet,restore,saved,init,tall:h=>{if(h)tall=h},over:box=>{over=box}};
})();
