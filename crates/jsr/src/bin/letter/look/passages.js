'use strict';
// Words selected in an open file can be kept as a card of their own: a button beside the
// selection, and the same in the file's menu for the keyboard.
window.Passages=(()=>{
 const MOST=4000,BESIDE=80;
 let shown=null,wait=0,held=false;
 const clean=s=>String(s||'').replace(/[^\P{Cc}\n]/gu,' ').replace(/[ \u00a0]+/gu,' ').replace(/ ?\n ?/gu,'\n').replace(/\n{3,}/gu,'\n\n');
 // A page breaks its lines where it likes: only a paragraph is one.
 const flowing=s=>clean(s).replace(/(\p{L})-\n(?=\p{Ll})/gu,'$1').replace(/([^\n.!?:])\n(?=[\p{Ll}\p{N}(])/gu,'$1 ').trim();
 function take(){
  const p=Space.chosen();if(!p)return null;
  // Words are kept whole, also where the hand stopped inside one.
  const part='[\\p{L}\\p{N}\\p{M}]+',head=new RegExp(part+'$','u').exec(p.before||'')?.[0]||'',tail=new RegExp('^'+part,'u').exec(p.after||'')?.[0]||'';
  if(head&&new RegExp('^'+part,'u').test(p.words)){p.words=head+p.words;p.before=p.before.slice(0,-head.length)}
  if(tail&&new RegExp(part+'$','u').test(p.words)){p.words+=tail;p.after=p.after.slice(tail.length)}
  const words=flowing(p.words);if(!/[\p{L}\p{N}]/u.test(words))return null;
  const passage={words,before:[...flowing(p.before)].slice(-BESIDE).join('').trimStart(),after:[...flowing(p.after)].slice(0,BESIDE).join('').trimEnd()};
  if(p.page)passage.page=p.page;if(p.line)passage.line=p.line;
  return {f:p.f,passage,long:[...words].length>MOST};
 }
 // The press on the button may already have ended the selection.
 function keep(it=take()){
  hide();if(!it)return false;
  if(it.long){tell(t('This passage is too long to keep. Mark a shorter one.'),'space');return true}
  Space.keepPassage(it.f,it.passage);getSelection()?.removeAllRanges();return true;
 }
 const box=()=>$('spaceTake');
 function hide(){shown=null;if(box())box().hidden=true}
 function offer(){
  const b=box();if(!b||held)return;const it=take();if(!it){hide();return}
  const pick=getSelection(),rects=[...pick.getRangeAt(0).getClientRects()].filter(r=>r.width>1&&r.height>1),frame=it.f.body.getBoundingClientRect(),stage=b.parentElement.getBoundingClientRect();
  const last=rects.filter(r=>r.bottom>frame.top&&r.top<frame.bottom).at(-1);if(!last){hide();return}
  shown=it;b.hidden=false;
  const x=Math.max(frame.left+8,Math.min(last.right-b.offsetWidth/2,frame.right-b.offsetWidth-14)),below=last.bottom+8,y=below+b.offsetHeight<frame.bottom-8?below:Math.max(frame.top+8,rects[0].top-b.offsetHeight-8);
  Object.assign(b.style,{left:x-stage.left+'px',top:y-stage.top+'px'});
 }
 const later=(ms=160)=>{clearTimeout(wait);wait=setTimeout(offer,ms)};
 function init(){
  document.addEventListener('selectionchange',()=>later());
  document.addEventListener('pointerdown',e=>{if(box().contains(e.target))return;held=true;hide()},true);
  document.addEventListener('pointerup',()=>{held=false;later(30)},true);
  document.addEventListener('scroll',()=>{if(shown)hide(),later(250)},true);
  box().onpointerdown=box().onmousedown=e=>e.preventDefault();box().onclick=()=>keep(shown||take());
 }
 return {init,keep,any:()=>!!take()};
})();
