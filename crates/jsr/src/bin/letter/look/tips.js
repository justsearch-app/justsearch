'use strict';
// The quiet shell around the search (look-brief, part 1). An explanation shows on pointing and
// on keyboard focus, in one shared tooltip, and is also the element's accessible description,
// so a screen reader still gets all of it. What the person must act on stays in a few words.
// Loaded before letter.js: nothing here runs at load time except the listeners.
const tipBox=document.getElementById('tip');
// The words reach a screen reader through aria-describedby to a hidden element: WebKitGTK does
// not expose aria-description, and describedby alone keeps Windows from reading them twice.
// Each described element owns one hidden span, kept in the open dialog it sits in (a modal
// dialog hides everything outside it), else in #tipWords; a span whose element left is swept.
const tipWords=new Map();let tipWordsCount=0,tipSweep=0;
function wordsHost(node){
 const dialog=node.closest?.('dialog');
 if(!dialog)return document.getElementById('tipWords');
 if(dialog.tipWords?.parentElement!==dialog){const box=document.createElement('div');box.className='tipWords';box.hidden=true;dialog.append(box);dialog.tipWords=box}
 return dialog.tipWords;
}
function describedIds(node){return (node.getAttribute('aria-describedby')||'').split(/\s+/).filter(Boolean)}
function describe(node,text){
 let w=node.tipWordsSpan;
 if(!text){
  if(!w)return;
  w.remove();tipWords.delete(w.id);node.tipWordsSpan=null;
  const ids=describedIds(node).filter(id=>id!==w.id);
  if(ids.length)node.setAttribute('aria-describedby',ids.join(' '));else node.removeAttribute('aria-describedby');
  return;
 }
 if(!w){w=document.createElement('span');w.id='tip-words-'+(++tipWordsCount);node.tipWordsSpan=w}
 if(w.textContent!==text)w.textContent=text;
 const host=wordsHost(node);if(host&&w.parentElement!==host)host.append(w);
 tipWords.set(w.id,node);
 const ids=describedIds(node);if(!ids.includes(w.id))node.setAttribute('aria-describedby',ids.concat(w.id).join(' '));
}
function sweepTipWords(){
 tipSweep=0;
 for(const [id,node] of tipWords)if(!node.isConnected){node.tipWordsSpan?.remove();tipWords.delete(id)}
}
function explainOn(node,text){
 if(!node)return node;
 if(text){node.dataset.tip=text}else{delete node.dataset.tip}
 describe(node,text);
 return node;
}
let tipWait=0,tipFor=null;
// Its words changed while they are read: the open tip says the new ones.
function refreshTip(node){if(tipFor===node&&!tipBox.hidden)tipBox.textContent=node.dataset.tip||''}
function showTip(node){
 if(Drag.going())node=null;
 if(node===tipFor)return;
 clearTimeout(tipWait);tipFor=node;tipBox.hidden=true;
 if(!node?.dataset?.tip)return;
 tipWait=setTimeout(()=>{
  if(tipFor!==node||!node.isConnected||!node.dataset.tip)return;
  // A modal dialog sits in the top layer: the tooltip must live inside it to be seen.
  const host=node.closest('dialog[open]')||document.body;
  if(tipBox.parentNode!==host)host.append(tipBox);
  tipBox.textContent=node.dataset.tip;tipBox.hidden=false;
  // Inside a dialog the tip may be placed from the dialog's corner, not the window's: measure
  // where 0,0 lands (and any zoom), then place it beside its item in window coordinates.
  tipBox.style.left='0px';tipBox.style.top='0px';
  const o=tipBox.getBoundingClientRect(),k=tipBox.offsetWidth&&o.width?o.width/tipBox.offsetWidth:1;
  const r=node.getBoundingClientRect(),w=o.width||tipBox.offsetWidth,h=o.height||tipBox.offsetHeight;
  const x=Math.max(8,Math.min(innerWidth-w-8,r.left)),y=r.bottom+h+12>innerHeight?r.top-h-8:r.bottom+8;
  tipBox.style.left=(x-o.left)/k+'px';tipBox.style.top=(y-o.top)/k+'px';
 },300);
}
// Words written straight into data-tip (in the page or by another part) are the accessible
// description too, so a screen reader gets what pointing shows.
function describeTips(root){
 for(const n of root.querySelectorAll?.('[data-tip]')||[])describe(n,n.dataset.tip);
}
const tipPart=k=>k===tipBox||k.classList?.contains('tipWords')||k.parentElement?.classList?.contains('tipWords')||k.contains?.(tipBox);
if(typeof MutationObserver==='function'){
 describeTips(document);
 new MutationObserver(changes=>{for(const c of changes){
  const n=c.target;
  if(c.type==='attributes')describe(n,n.dataset?.tip);
  else if(!tipPart(n)){
   if(Array.from(c.addedNodes).concat(Array.from(c.removedNodes)).some(k=>k.nodeType===1&&!tipPart(k))){pointerFresh=false;if(tipFor&&!tipFor.isConnected)showTip(null)}
   // An element moved into a dialog takes its words along; one taken away leaves none behind.
   for(const k of c.addedNodes)if(k.nodeType===1){if(k.dataset?.tip)describe(k,k.dataset.tip);describeTips(k)}
   if(c.removedNodes.length&&!tipSweep)tipSweep=setTimeout(sweepTipWords,0);
  }
 }}).observe(document.documentElement,{subtree:true,childList:true,attributes:true,attributeFilter:['data-tip']});
}
const tipTarget=e=>e.target?.closest?.('[data-tip]')||null;
// Pointing counts only when the mouse itself moved since the last key or redraw: a row that
// slides under a resting pointer while the person types shows nothing.
let pointerAt='',pointerFresh=false;
document.addEventListener('mousemove',e=>{
 const at=e.clientX+','+e.clientY;if(at===pointerAt)return;
 pointerAt=at;if(!pointerFresh){pointerFresh=true;showTip(tipTarget(e))}
},true);
document.addEventListener('mouseover',e=>{if(pointerFresh)showTip(tipTarget(e))});
// Focus shows its explanation only when the person moves it there with the keyboard, not when the
// window places it (at the start, after Enter or Escape) or a click does.
const MOVING=['Tab','ArrowUp','ArrowDown','ArrowLeft','ArrowRight','Home','End'];
let moving=false;
// The web view decides by the first focus whether a frame is drawn; moved on by keys, a card shows it in any case.
const byKeys=(on,key)=>{moving=MOVING.includes(key);document.documentElement.classList.toggle('keys',on)};
// Pressed, its words are read: they would cover what opens. They are back when it is pointed at anew.
document.addEventListener('mousedown',()=>{byKeys(false);clearTimeout(tipWait);tipBox.hidden=true},true);
document.addEventListener('focusin',e=>{if(moving)showTip(tipTarget(e))});
document.addEventListener('focusout',()=>showTip(null));
document.addEventListener('keydown',e=>{pointerFresh=false;byKeys(true,e.key);if(tipFor)showTip(null)},true);
document.addEventListener('scroll',()=>showTip(null),true);
