'use strict';
// The small picture of slides, Word files and sheets in their rows: the first page as it looks, or
// the slide or sheet the words were found on. Built once the list has come to rest, one after the other,
// and put where its room was kept, so nothing moves and no row waits. The memory of every small picture
// is here too, of those that are sent as well.
const Covers=(()=>{
 const REST=260,MOST=100,all=new Map();let running=null,timer=0;
 // By the file and its version, not by the ticket of one search: a picture stands there at once when the
 // next letter is typed. What was not looked at for longest goes first, never one that stands in its row.
 // Kept is {face, view} built here, {ticket} not to be built, {image} or {lost} sent, {n, at} to be asked for again.
 const get=key=>{const it=all.get(key);if(it){all.delete(key);all.set(key,it)}return it};
 function keep(key,it){
  all.delete(key);all.set(key,it);
  for(const [k,old] of all){if(all.size<=MOST)break;if(old.face?.isConnected)continue;all.delete(k);old.view?.close()}
 }
 const where=row=>{const src=row.found_by==='name'?null:evidence(row).src;return src?.slide||src?.sheet||0};
 const wide=()=>results.classList.contains('tight')?92:158;
 const keyOf=row=>JSON.stringify([row.file.identity,stateOf(row),row.kind==='docx'?0:where(row),wide()]);
 const known=row=>{const it=get(keyOf(row));return it&&(it.face||!it.ticket||it.ticket===row.ticket)?it:null};
 const faceOf=row=>FileView.covers(row.kind)&&get(keyOf(row))?.face||null;
 // The part of an almost empty page that is shown instead of its top, as shares of the page: what is
 // written there. `lines` are [left,top,right,bottom]. null where the top shows it anyway.
 // Pages of a PDF are cut by the same rule and numbers, before they come (preview/small.rs).
 const SEEN=112/158,MARGIN=.04,NARROWEST=.4;
 function written(lines,w,h){
  const within=top=>lines.filter(r=>r[3]>top&&r[1]<top+w*SEEN),much=top=>within(top).reduce((sum,r)=>sum+(r[2]-r[0])*(r[3]-r[1]),0);
  const bounds=some=>[0,1].map(k=>Math.min(...some.map(r=>r[k]))).concat([2,3].map(k=>Math.max(...some.map(r=>r[k]))));
  if(!lines.length)return null;
  const [l0,t0,r0,b0]=bounds(within(0));if(r0-l0>=w/2&&Math.min(b0,w*SEEN)-t0>=w*SEEN*.4)return null;
  // From the first line, unless little follows it, such as a page number above an empty half.
  const tops=lines.map(r=>r[1]).sort((a,b)=>a-b),most=Math.max(...tops.map(much)),first=tops.find(t=>much(t)*3>=most);
  const [left,,right]=bounds(within(first)),wide=Math.min(w,Math.max(NARROWEST*w,right-left+2*MARGIN*w));
  const x=Math.max(0,Math.min(w-wide,(left+right-wide)/2)),y=Math.max(0,Math.min(h-wide*SEEN,first-MARGIN*w));
  return wide===w&&!y?null:{x:x/w,y:y/h,w:wide/w,h:1-y/h};
 }
 // Only a page with little on it has to be measured to its end.
 function aim(face){
  const sheet=face.querySelector('.fvPage'),page=sheet?.getBoundingClientRect();if(!page?.width||!page.height||!document.createTreeWalker)return;
  const lines=[],walk=document.createTreeWalker(sheet,NodeFilter.SHOW_TEXT|NodeFilter.SHOW_ELEMENT),range=document.createRange();
  for(let n;(n=walk.nextNode());){
   if(n.nodeType===3){if(!n.data.trim())continue;range.selectNodeContents(n)}else if(['IMG','svg','CANVAS'].includes(n.nodeName))range.selectNode(n);else continue;
   for(const r of range.getClientRects())if(r.width&&r.height)lines.push([r.left-page.left,r.top-page.top,r.right-page.left,r.bottom-page.top]);
   if(lines.length>300)return;
  }
  const cut=written(lines,page.width,page.height);if(!cut)return;
  sheet.style.transformOrigin='0 0';sheet.style.transform='scale('+1/cut.w+') translate('+-cut.x*page.width+'px,'+-cut.y*page.height+'px)';face.cut=cut;
 }
 // The rows in sight that still lack theirs, from the top.
 function lacking(){
  if(Opened.waiting()||document.hidden)return [];
  return inSight().filter(i=>i>=list.tiles).map(i=>list.rows[i]).filter(row=>row&&FileView.covers(row.kind)&&!known(row));
 }
 function next(){
  timer=0;if(running)return;if(FileView.busy())return rest();
  const row=lacking()[0];if(!row)return;
  const key=keyOf(row),stage=make('div','coverStage'),face=newFace('cover'),src=where(row),best=evidence(row).best;
  stage.setAttribute('aria-hidden','true');stage.append(face);document.body.append(stage);
  const it=running={key,stage,view:null,over:false};
  const end=()=>{it.over=true;stage.remove();if(running===it)running=null};
  const view=FileView.cover(face,{handle:row.ticket,name:row.file.name,kind:row.kind,wide:wide(),words:wordsOf(row),
    at:{page:Number.isInteger(src)&&src>0?src:1,sheet:typeof src==='string'?src:undefined,line:best?.line,byte:best?.offset||0,jump:best?.sourceJump||null},lines:[best?.text].filter(Boolean)},{
   ready:({high}={})=>{if(it.over)return;if(row.kind==='docx')aim(face);face.classList.toggle('low',high<list.rowHeight-24);end();keep(key,{face,view:it.view});put(key,face);rest(0)},
   // One that can't be built keeps its lines. What stood in the way may be gone with the next search.
   failed:({later}={})=>{if(it.over)return;end();keep(key,{ticket:later?row.ticket:null});rest(0)}});
  it.view=view;if(it.over){const kept=all.get(key);if(kept)kept.view=view}
 }
 // Into its reserved place, once nothing moves.
 function put(key,face){
  if(Move.running()){setTimeout(()=>put(key,face),80);return}
  for(const [i,node] of list.mounted){
   const row=list.rows[i];if(i<list.tiles||!row||!FileView.covers(row.kind)||keyOf(row)!==key)continue;
   const old=node.querySelector('.face');if(old&&old!==face)old.replaceWith(face);return;
  }
 }
 const stop=()=>{const it=running;if(!it)return;it.over=true;running=null;it.view?.close();it.stage.remove()};
 function rest(wait=REST){clearTimeout(timer);timer=setTimeout(next,wait)}
 // The list was drawn anew or scrolled. One being built for a file that has left it is given up.
 function settle(){
  if(running&&!lacking().some(row=>keyOf(row)===running.key))stop();
  rest();
 }
 // An opened row needs the reader of the list itself; the pictures go on after it.
 function yields(){stop();rest()}
 function forget(){stop();clearTimeout(timer);for(const it of all.values())it.view?.close();all.clear()}
 return {faceOf,get,keep,written,settle,yields,forget};
})();
