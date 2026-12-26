'use strict';
// Four files, one for each way of searching: what is found of each is marked once it is (look/finds.js). Drawings only, in
// the colours of the window. And the small windows the look is chosen by. Owner: settings, start page, notices, help.
const Drawn=(()=>{
 const n=(tag,set,...kids)=>{const e=svg(tag,set);for(const k of kids.flat(3))e.append(k);return e};
 const lines=(x,all)=>all.map(([y,w])=>n('rect',{x,y,width:w,height:2,class:'line'}));
 const said=(x,y,cls,words,size=11)=>{const t=n('text',{x,y,class:cls,'font-size':size});t.textContent=words;return t};
 // The part of each drawing that shows, and a rim for what has no words to mark.
 const CUT={scans:'86 40 128 108',meaning:'84 58 132 84',pictures:'68 44 164 96',recordings:'36 54 224 86'};
 const found={
  scans:()=>[n('g',{transform:'rotate(-3 150 104)'},n('rect',{x:92,y:48,width:116,height:92,rx:2,class:'sheet'}),n('rect',{x:103,y:59,width:78,height:11,class:'hit'}),said(105,68,'old',t('Birth certificate'),9),
   lines(104,[[79,90],[88,82],[97,88],[106,60],[115,74]]),n('circle',{cx:190,cy:122,r:9,class:'stamp'}),n('rect',{x:92,y:48,width:116,height:92,rx:2,class:'rim'}))],
  meaning:()=>[n('rect',{x:88,y:62,width:124,height:76,rx:5,class:'sheet'}),said(101,84,'name',t('Energy bill 2025'),13),lines(101,[[96,98],[105,80],[114,90],[123,58]])],
  pictures:()=>{
   const cut=n('clipPath',{id:'drawnPhoto'},n('rect',{x:70,y:46,width:160,height:92,rx:5}));
   return [cut,n('g',{'clip-path':'url(#drawnPhoto)'},n('rect',{x:70,y:46,width:160,height:92,class:'sky'}),n('circle',{cx:196,cy:68,r:9,class:'sun'}),n('path',{d:'M60 138 112 70l30 38 26-30 72 60Z',class:'hill'}),
    n('path',{d:'M112 70l-15 20 9-3 7 6 6-7 9 3ZM168 78l-11 13 7-2 6 5 5-5 8 2Z',class:'snow'}),n('path',{d:'M60 138c40-22 70-18 100-8s50 2 80-6v20H60Z',class:'near'})),n('rect',{x:70,y:46,width:160,height:92,rx:5,class:'rim'})];
  },
  recordings:()=>[n('rect',{x:122,y:58,width:58,height:76,rx:4,class:'hit'}),Array.from({length:44},(_,i)=>{const h=8+Math.abs(Math.sin(i*1.7)*Math.cos(i*.43))*54;return n('rect',{x:40+i*5,y:(96-h/2).toFixed(1),width:2.6,height:h.toFixed(1),rx:1.3,class:i>16&&i<27?'wave on':'wave'})})],
 };
 const kind=id=>n('svg',{viewBox:CUT[id],class:'drawn','aria-hidden':'true'},found[id]());
 // A window small enough to choose by: light, dark, or half of each. It is cut to the room there is, from its top.
 const small=(cls,cut)=>n('g',{class:cls,...cut?{'clip-path':'url(#drawnHalf)'}:{}},n('rect',{width:200,height:200,class:'desk'}),n('rect',{x:20,y:9,width:60,height:12,rx:4,class:'sheet'}),n('rect',{x:28,y:14,width:24,height:2,rx:1,class:'line'}),
  [[7,32,40,40],[53,32,40,28],[7,80,40,30],[53,68,40,42]].map(([x,y,w,h])=>[n('rect',{x,y,width:w,height:h,rx:3.5,class:'sheet'}),n('rect',{x:x+6,y:y+7,width:w*.5,height:3,rx:1.5,class:'word'}),n('rect',{x:x+6,y:y+14,width:w*.7,height:2,rx:1,class:'line'}),n('rect',{x:x+6,y:y+19,width:w*.55,height:2,rx:1,class:'line'})]));
 const look=id=>n('svg',{viewBox:'0 0 100 118',preserveAspectRatio:'xMidYMin slice',class:'drawn drawnWindow','aria-hidden':'true'},id==='system'?[n('clipPath',{id:'drawnHalf'},n('path',{d:'M68 0H200V200H12L32 118Z'})),small('asLight'),small('asDark',true)]:small(id==='dark'?'asDark':'asLight'));
 return {kind,look};
})();
