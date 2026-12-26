'use strict';
// Back and forward through searches, opened files, jumps inside a file and Spaces. A step holds
// what the person searched for, so steps live in memory only and end with the window.
window.Steps=(()=>{
 const MOST=100,PATIENCE=8000;
 let steps=[],at=-1,host=null,turn=0,going=false;
 const now=()=>({list:host.list(),passing:host.passing(),space:host.space()});
 const place=step=>JSON.stringify([step.list?.question??'',step.list?.route??null,step.list?.clues??null,
  step.passing?.handle??null,step.passing?.beside?.handle??null,step.space??null]);
 const handles=()=>new Set(steps.flatMap(step=>[step.passing?.handle,step.passing?.beside?.handle]).filter(Boolean));
 // Files only steps still named are given back.
 function cut(next,to){
  const before=handles();steps=next;at=to;
  const left=handles();for(const handle of before)if(!left.has(handle))host.drop(handle);
 }
 // The step the person is on follows them: how far they scrolled, the page they reached.
 function touch(){
  if(!host||going||at<0)return;
  const seen=now();if(place(seen)===place(steps[at]))steps[at]={...seen,jump:steps[at].jump};
 }
 function add(step){
  const kept=[...steps.slice(0,at+1),step].slice(-MOST);cut(kept,kept.length-1);host.changed();
 }
 // Called once something new stands. The same thing again is no new step.
 // Taken in place of the one before, where that was only the way here.
 function note(instead){
  if(!host||going)return;
  const seen=now();if(instead&&at>=0){steps[at]=seen;host.changed();return}
  if(at>=0&&place(seen)===place(steps[at])){touch();return;}
  add(seen);
 }
 // A jump inside a file, also in the one beside: back returns to where it was read before. Several
 // in a row, from match to match, are one step: one press leads out of them.
 function jumped(before,after,handle){
  const put=(p,state)=>handle&&p.beside?.handle===handle?{...p,beside:{...p.beside,state}}:{...p,state};
  if(!host||going)return;
  const seen=now(),there=handle??null;if(!seen.passing)return;
  if(at>=0&&steps[at].jump===there&&place(seen)===place(steps[at])){steps[at]={...seen,passing:put(seen.passing,after),jump:there};return}
  if(at>=0&&place(seen)===place(steps[at]))steps[at]={...steps[at],passing:put(seen.passing,before)};
  else add({...seen,passing:put(seen.passing,before)});
  add({...seen,passing:put(seen.passing,after),jump:there});
 }
 const can=()=>({back:at>0,forward:at<steps.length-1});
 async function go(by){
  if(!host)return false;
  // The settings lie over everything: back only leaves them.
  if(host.leave?.()&&by<0)return true;
  if(!steps[at+by])return false;
  // What lies over an open file goes first; behind it is the file.
  if(by<0&&host.uncover?.())return true;
  touch();at+=by;going=true;const mine=++turn;host.changed();
  // Pressed again before it stands: only the last one is brought back.
  let timer;const enough=new Promise(done=>{timer=setTimeout(done,PATIENCE)});
  try{await Promise.race([host.restore(steps[at],()=>mine===turn),enough]);}
  catch{/* The step stays; the frame or the list says what is wrong. */}
  clearTimeout(timer);
  if(mine===turn){going=false;host.changed();}
  return true;
 }
 const back=()=>go(-1),forward=()=>go(1);
 // Both ways from everywhere in the window: the mouse's own buttons, Alt with an arrow, two signs.
 const busy=()=>!!document.querySelector('dialog[open]');
 function listen(){
  window.addEventListener('keydown',e=>{
   if(e.isComposing||!Commands.is('steps',e))return;
   e.preventDefault();e.stopImmediatePropagation();
   if(!busy())(e.key==='ArrowLeft'?back:forward)();
  },true);
  for(const type of ['mousedown','mouseup'])window.addEventListener(type,e=>{
   if(e.button!==3&&e.button!==4)return;
   e.preventDefault();e.stopImmediatePropagation();
   if(type==='mouseup'&&!busy())(e.button===3?back:forward)();
  },true);
 }
 // The way that is closed stays in place and keeps the focus; it only does nothing.
 function signs(toBack,toForward){
  return ()=>{const open=can();toBack.setAttribute('aria-disabled',String(!open.back));toForward.setAttribute('aria-disabled',String(!open.forward));};
 }
 function init(given){host=given;steps=[];at=-1;going=false;turn++;note();}
 return {init,note,touch,jumped,can,back,forward,listen,signs,holds:handle=>handles().has(handle)};
})();
