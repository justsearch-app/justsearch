'use strict';
// What it costs to draw something, and drawing it so that the window goes on answering.
{
const {make,busy}=FileView.kit;
// How long the window stands still for the picture it paints next.
// In thousandths of a second: what a page may cost, what a piece should, and what every frame takes.
const DEAR=700,AIM=120,FRAME=40,COSTLY=250,SEVERAL=3,FRAMES=4,slow=new Map();
// At once comes what holds no more than this: things, letters and corners, and what it costs to paint.
const EASY=30000,PRICE=130,FEW=150,FIRST=3000,UNIT=4000,ODD=/[^\x00-\u052f\u2000-\u22ff]/gu;
// How much is in something that is built. A letter most fonts lack has to be looked for.
function heft(n){
 if(n.nodeType===3)return n.data.length+4*(n.data.match(ODD)||[]).length;
 let all=6+(n.getAttribute?.('d')?.length||0)/8;for(const k of n.childNodes)all+=heft(k);return n.heft=all;
}
// The pieces it can be shown in one after the other, and after which of them a text can be made to fit.
function units(n,parts,ends){
 if(n.localName==='defs')return;
 if(n.heft<=(n.localName==='p'?3*UNIT:UNIT)||!n.children.length||n.localName==='tr')parts.push(n);else for(const k of n.children)units(k,parts,ends);
 // To fit a text it is laid out many times over: a very long one keeps the size its file says.
 if(n.fits?.length&&n.heft<=EASY)ends.push([parts.length,n.fits]);
}
// It may be painted a frame or two later than asked: the longest of the next few counts.
function painted(then){let left=FRAMES,last,most=0;const took=()=>{const now=performance.now();most=Math.max(most,now-last);last=now};requestAnimationFrame(function next(){last===undefined?last=performance.now():took();if(left--)requestAnimationFrame(next);else setTimeout(()=>{took();then(document.hidden?0:most)},0)})}

// Nobody asked for it, so the window must never stand still for it: what would take longer than
// BUSY at once is not built, by the number of words and things in it. A computer that needs
// longer than that for one gets smaller ones from then on.
const BUSY=50,FAIR=30000;let fair=FAIR;
// A slide somebody opened may hold more, in the row less than large: there it is painted at once.
// The heaviest of eight hundred real ones has 52,000.
const WHOLE=250000,PIECE=60000;
function mass(what,most){
 let all=0;const rest=[what];
 while(rest.length&&all<=most){
  // The corners of a drawn line cost little.
  const x=rest.pop();if(Array.isArray(x)&&x.length>9&&typeof x[0]==='number')all+=x.length/6;else if(typeof x==='string')all+=1+x.length;else if(x&&typeof x==='object'){all+=2;for(const k in x)rest.push(x[k])}else all++;
 }
 return all;
}
function brief(work){const from=performance.now(),got=work(),took=performance.now()-from;if(took>BUSY)fair=Math.max(FAIR/20,fair*Math.max(.3,BUSY/took));return got}
// The first letters in a font cost the most: the computer looks for it then. So they come one by
// one before the page is built, and the window answers in between. Each is asked for once.
const met=new Set(),LOOKS=80;
// Each with its first letters and those another font may have to lend.
function looks(){
 const all=new Map();
 return {add(family,size,bold,italic,text){
   const key=[family,size,!!bold,!!italic].join();let l=all.get(key);if(!l)all.set(key,l={key,family,size,bold,italic,text:text.slice(0,4),odd:new Set()});
   for(const c of text.slice(0,4000).match(/[^\x00-\u024f]/gu)||[]){if(l.odd.size>11)break;l.odd.add(c)}
  },list:()=>[...all.values()].map(l=>{const odd=[...l.odd].join('');return {...l,text:l.text+odd,key:l.key+odd}})};
}
// Those of something built and not yet in the document.
function looksIn(root){
 const all=looks(),go=(n,f)=>{
  const s=n.style;if(!s)return;f={family:s.fontFamily||f.family,size:parseFloat(s.fontSize)||f.size,bold:s.fontWeight?s.fontWeight==='bold':f.bold,italic:s.fontStyle?s.fontStyle==='italic':f.italic};
  if(f.family&&f.size&&(s.fontSize||s.fontFamily))all.add(f.family,f.size,f.bold,f.italic,n.textContent);
  for(const k of n.children)go(k,f);
 };
 go(root,{});return [{key:'own',text:'Aa'},...all.list()];
}
function meet(wanted,go){
 const stage=make('div','fvBuilt');stage.style.visibility='hidden';stage.setAttribute('aria-hidden','true');let ended=false;
 const all=wanted.filter(l=>{if(met.has(l.key))return false;if(met.size>4000)met.clear();met.add(l.key);return true});
 const next=()=>{
  if(ended)return;if(busy())return void setTimeout(next,60);
  const l=all.shift();if(!l){stage.remove();return go()}
  if(!stage.isConnected)document.body.append(stage);
  if(l.ask){l.ask();return void setTimeout(next,0)}
  const n=make('span','',l.text);Object.assign(n.style,{fontFamily:l.family||'',fontSize:l.size?l.size+'px':'',fontWeight:l.bold?'bold':'',fontStyle:l.italic?'italic':''});
  stage.replaceChildren(n);n.getBoundingClientRect();setTimeout(next,0);
 };
 next();return ()=>{ended=true;stage.remove();for(const l of all)met.delete(l.key)};
}

Object.assign(FileView.kit,{DEAR,AIM,FRAME,COSTLY,SEVERAL,slow,EASY,PRICE,FEW,FIRST,heft,units,painted,FAIR,fair:()=>fair,WHOLE,PIECE,mass,brief,LOOKS,looks,looksIn,meet});
}
