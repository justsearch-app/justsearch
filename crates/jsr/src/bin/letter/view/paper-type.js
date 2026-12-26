'use strict';
// How a paragraph and a table of a Word file look: elements from what the native side says of them, the
// width of every tab, and the lines that must not be cut through.
{
const {make,tone,family}=FileView.kit,{FAR,tall,shorter}=FileView.kit.pieces;
// Fonts in their sizes in one file (see `sizes` in slide.js); the most that 36 real files asked for is 56.
const NARROW=9,FONTS=160;

const px=v=>v+'px';
// Words that count on another page: they are not found on this one.
const mute=n=>{n.dataset.mute='1';return n};
const kinds=[,'solid','dotted','dashed','double'];
// The finest line a sheet shows.
const FINE=.6;
const lineOf=([w,kind,color])=>Math.max(w,FINE)+'px '+kinds[kind]+' '+tone(color);
const roman=n=>{let s='';for(const [v,t] of [[1000,'m'],[900,'cm'],[500,'d'],[400,'cd'],[100,'c'],[90,'xc'],[50,'l'],[40,'xl'],[10,'x'],[9,'ix'],[5,'v'],[4,'iv'],[1,'i']])while(n>=v&&s.length<40){s+=t;n-=v}return s};
const numbered=(n,how)=>{
 const letters=()=>n>0?String.fromCharCode(97+(n-1)%26).repeat(Math.min(20,Math.ceil(n/26))):'0';
 return how===1?roman(n):how===2?roman(n).toUpperCase():how===3?letters():how===4?letters().toUpperCase():how===5?'- '+n+' -':String(n);
};
const rounded=v=>Math.round(v*100)/100;

// ---- one paragraph, one table
function setter(head,shared){
 const {runs,paras}=head,things=shared.things,fonts=head.fonts??=FileView.kit.sizes(FONTS);
 function dress(n,look,line){
  // A font of its own for Chinese, Japanese and Korean words, whatever else it would hold.
  const s=n.style,far=look.far&&FAR.test(n.textContent),[f,size]=fonts(far?look.far:look.font,look.size,look.bold,look.italic);
  s.fontFamily=(far&&look.font&&!FAR.test(look.font)?'"'+look.font+'",':'')+family(f);s.fontSize=px(size);
  const natural=tall(f),lift=look.raise!==0;
  // Raised letters do not push the lines apart.
  s.lineHeight=lift?'0':line[0]===1?px(line[1]):line[0]===2?px(Math.max(line[1],natural*look.size)):String(rounded(natural*line[1]));
  if(look.color)s.color=tone(look.color);if(look.mark)s.background=tone(look.mark);
  if(look.bold)s.fontWeight='bold';if(look.italic)s.fontStyle='italic';
  const lines=(look.under?'underline ':'')+(look.struck?'line-through':'');
  if(lines)s.textDecoration=lines+(look.under>1?' '+[,,'double','dotted','dashed','wavy'][look.under]:'');
  if(look.caps===2)s.textTransform='uppercase';else if(look.caps)s.fontVariantCaps='small-caps';
  if(lift)s.verticalAlign=px(look.raise);if(look.apart)s.letterSpacing=px(look.apart);
  if(look.back)n.dir='rtl';
  return n;
 }
 function thing(t,column){
  const free=t.boxes.some(b=>!b.frame),number=things.push(t)-1;let n;
  if(!t.place){
   n=make('span','fvwThing');n.style.width=px(t.size[0]);n.style.height=px(t.size[1]);
  }else n=make('div',t.place.wrap?'fvwFloat':'fvwAt');
  n.dataset.thing=number;
  if(free){
   n.classList.add('fvwFree');n.style.width=t.size[0]?px(t.size[0]):'max-content';n.style.maxWidth=px(4000);if(t.size[1])n.style.minHeight=px(t.size[1]);
   for(const b of t.boxes){const f=flow(b.blocks,t.size[0]||column,null,true);if(!t.size[0])f.style.width='auto';n.append(f)}
  }else if(t.place){n.style.width=px(t.size[0]);n.style.height=px(t.size[1])}
  return n;
 }
 function paragraph(b,column){
  const look=paras[b.p],p=make('p'),s=p.style,exact=look.line[0]===1;
  p.dataset.p=b.p;
  p.dir=look.back?'rtl':'ltr';
  s.textAlign=['start','center','end','justify'][look.align];
  // Colour and frame reach as far as the line that begins further out.
  const out=look.first<0&&(look.fill||look.edges.some(e=>e))?-look.first:0;
  s.marginInlineStart=px(look.left-out);if(out)s.paddingInlineStart=px(out);s.marginInlineEnd=px(look.right);if(look.first)s.textIndent=px(look.first);
  if(look.fill)s.background=tone(look.fill);
  if(b.label){
   const l=dress(make('span','fvwLabel',b.label.t),runs[b.label.r],look.line);
   if(!/[\p{L}\p{N}]/u.test(b.label.t))l.classList.add('fvSign');
   p.append(l);
   if(b.label.then===0){const t=dress(make('i','fvwTab fvSign'),runs[b.label.r],look.line);t.dataset.label=b.label.align;p.append(t)}
   else if(b.label.then===1)l.append(' ');
  }
  let filled=!!b.label;const beside=[];
  b.r.forEach((r,i)=>{
   if(Array.isArray(r)){
    const parts=r[1].split('\t');
    parts.forEach((text,k)=>{
     if(k)p.append(dress(make('i','fvwTab'),runs[r[0]],look.line));
     if(text)p.append(dress(make('span','',text),runs[r[0]],look.line));
    });
    filled=true;
   }else if(r.thing){
    const n=thing(r.thing,column);
    if(r.thing.place)beside.push(n);
    else{if(exact&&r.thing.size[1]>look.line[1]){n.style.marginTop=px(look.line[1]-r.thing.size[1])}filled=true}
    p.append(n);
   }else if(r.field){const n=dress(make('span','','0'),runs[r.r],look.line);n.dataset.field=r.field;p.append(n);filled=true}
   else if('to' in r){const n=dress(make('i','fvwTab'),runs[r.r],look.line);n.dataset.to=r.to;p.append(n);filled=true}
   else if(r.break){
    const n=make('i','fvwMark');n.dataset.break=r.break;p.append(n);
    // What follows a break begins a line of its own.
    if(r.break!=='was'){if(b.r.slice(i+1).some(x=>Array.isArray(x)||x.thing||x.field)){n.dataset.on='1';p.append(make('br'))}}
   }else if('note' in r){const n=make('i','fvwMark');n.dataset.note=r.note;p.append(n)}
  });
  const last=b.r.at(-1);
  if(!filled||Array.isArray(last)&&last[1].endsWith('\n')){const e=dress(make('span'),runs[b.mark],look.line);e.append(make('br'));p.append(e)}
  return p;
 }
 function table(t,column){
  const n=make('table','fvwTable'),group=make('colgroup'),all=t.wide.reduce((a,b)=>a+b,0);
  const want=t.share?t.share*column:all,by=t.share&&Math.abs(want-all)>all*.02?want/all:1;
  for(const w of t.wide){const c=make('col');c.style.width=px(w*by);group.append(c)}
  n.append(group);n.style.width=px(all*by);
  if(t.align)n.style.marginInlineStart=t.align===1?px((column-all*by)/2):px(column-all*by);else n.style.marginInlineStart=px(t.left);
  if(t.back)n.dir='rtl';
  // A row in which no cell begins only makes the one above it higher.
  const bare=t.rows.map((row,i)=>i>0&&!row.cells.length),spare=(i,n)=>{let k=0;for(let j=i+1;j<i+n;j++)if(bare[j])k++;return k};
  for(const [i,own] of t.rows.entries()){
   if(bare[i])continue;
   const row={...own};for(let j=i+1;bare[j];j++)row.high+=t.rows[j].high;
   const tr=make('tr');if(row.high)tr.style.height=px(row.high);if(row.head)tr.dataset.head='1';if(row.whole)tr.dataset.whole='1';
   let at=0;const gap=to=>{if(to>at){const td=make('td');td.colSpan=to-at;tr.append(td)}};
   for(const c of row.cells){
    // Columns before the first cell, or that a cell from above stands in.
    if(!at)gap(Math.min(c.at,row.before));
    const td=make('td'),[top,right,low,left]=c.inset,wide=t.wide.slice(c.at,c.at+c.span[0]).reduce((a,b)=>a+b,0)*by-left-right;
    td.colSpan=c.span[0];const down=c.span[1]-spare(i,c.span[1]);if(down>1)td.rowSpan=down;
    // The room beside the words is counted from the middle of a line, not from its edge.
    // A cell beside it may have begun some rows further up.
    const near=k=>{for(let j=i;j>=0&&j>i-60;j--){const o=t.rows[j].cells.find(o=>j+o.span[1]>i&&(k===1?o.at===c.at+c.span[0]:o.at+o.span[0]===c.at));if(o)return o}return null},half=k=>Math.max(...[c.edges[k],near(k)?.edges[4-k]].map(e=>e?Math.max(e[0],FINE):0))/2;td.style.padding=[top,Math.max(0,right-half(1)),low,Math.max(0,left-half(3))].map(v=>px(rounded(v))).join(' ');td.style.verticalAlign=['top','middle','bottom'][c.anchor];
    if(c.fill)td.style.background=tone(c.fill);
    ['Top','Right','Bottom','Left'].forEach((side,i)=>{if(c.edges[i])td.style['border'+side]=lineOf(c.edges[i])});
    if(c.turn)td.style.writingMode=c.turn===90?'vertical-rl':'sideways-lr';
    const inner=flow(c.blocks,Math.max(wide,NARROW),null,true);inner.style.position='relative';inner.style.width='';
    if(row.exact&&row.high){inner.style.maxHeight=px(Math.max(0,row.high-top-low));inner.style.clipPath='inset(-9px)'}
    td.append(inner);tr.append(td);at=c.at+c.span[0];
   }
   n.append(tr);
  }
  return n;
 }
 const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
 // Blocks below each other, with the room between them. `before` is the paragraph above the first.
 function flow(blocks,column,before=null,shut=false){
  const box=make('div','fvwFlow');box.style.width=px(column);let last=before,held=[];blocks=blocks.flatMap(b=>shorter(b,head));
  // What stands beside the text hangs on the paragraph after it, or without one on a paragraph of its own.
  const bear=i=>{const p=make('p');p.dataset.b=i;p.append(...held.splice(0));box.append(p);return p};
  blocks.forEach((b,i)=>{
   if(b.float){held.push(thing(b.float,column));return}
   let n;
   if('p' in b){
    n=paragraph(b,column);const look=paras[b.p],up=last&&'p' in last?paras[last.p]:null;
    const like=up&&up.style===look.style,above=up?(up.close&&like?0:up.after):0,own=look.close&&like?0:look.before;
    const gap=head.both?above+own:Math.max(above,own),joined=up&&up.left===look.left&&up.right===look.right&&same(up.edges,look.edges)&&same(up.fill,look.fill);
    const edged=look.edges.slice(0,4).some(e=>e);
    // Paragraphs in one frame, or on one colour, have no gap between them.
    if(joined&&(edged||look.fill))n.style.paddingTop=px(gap);else n.style.marginTop=px(gap);
    if(edged){
     const next=blocks.slice(i+1).find(x=>!x.float),down=next&&'p' in next?paras[next.p]:null;
     const goes=down&&down.left===look.left&&down.right===look.right&&same(down.edges,look.edges);
     ['Top','Right','Bottom','Left'].forEach((side,k)=>{
      const e=look.edges[k];if(!e||k===0&&joined||k===2&&goes)return;
      n.style['border'+side]=lineOf(e);
      if(k===0)n.style.paddingTop=px(e[3]);else if(k===2)n.style.paddingBottom=px(e[3]);
      else{const start=(k===3)!==look.back;const out=start&&look.first<0?-look.first:0;n.style[start?'marginInlineStart':'marginInlineEnd']=px((start?look.left-out:look.right)-e[0]-e[3]);n.style[start?'paddingInlineStart':'paddingInlineEnd']=px(e[3]+out)}
     });
     if(joined&&look.edges[4]){n.style.borderTop=lineOf(look.edges[4])}
    }
   }else if(b.t){n=table(b.t,column);const up=last&&'p' in last?paras[last.p]:null;if(up?.after)n.style.marginTop=px(up.after)}
   else if(b.rule){n=make('div','fvwRule');n.style.width='144px';n.style.marginTop='6px'}
   else return;
   n.dataset.b=i;if(held.length&&n.localName!=='p')bear(i);box.append(n);
   if(held.length)n.prepend(...held.splice(0));
   last=b;
  });
  if(held.length)bear(blocks.length);
  // The room after the last paragraph counts too, where nothing follows.
  if(shut&&last&&'p' in last&&paras[last.p].after)box.style.paddingBottom=px(paras[last.p].after);
  return box;
 }
 return {flow,thing};
}

// ---- tabs: each is as wide as it is to its stop
function tabs(root,head){
 const open=[...root.querySelectorAll('p')].map(p=>[p,[...p.children].filter(t=>t.classList.contains('fvwTab'))]).filter(([p,all])=>all.length&&(all.some(t=>!t.style.width)||p.querySelector('[data-field]')));
 for(const [,all] of open)for(const t of all)t.style.width='';
 for(let round=0;round<60;round++){
  const now=open.filter(x=>x[1][round]);if(!now.length)break;
  const done=now.map(([p,all])=>{
   const t=all[round],look=head.paras[p.dataset.p];if(!look)return null;
   const r=p.getBoundingClientRect(),b=t.getBoundingClientRect(),back=look.back;
   const pad=parseFloat(p.style.paddingInlineStart)||0,padEnd=parseFloat(p.style.paddingInlineEnd)||0;
   // From the edge of the text, not of the paragraph.
   const rim=parseFloat(p.style.borderInlineStartWidth||p.style[back?'borderRightWidth':'borderLeftWidth'])||0;
   const start=back?r.right-pad-rim+look.left:r.left+pad+rim-look.left,x=back?start-b.right:b.left-start,wide=r.width-pad-padEnd+look.left;
   const after=()=>{
    const range=document.createRange();range.setStartAfter(t);
    const end=all[round+1];if(end)range.setEndBefore(end);else range.setEndAfter(p.lastChild);
    let n=t.nextSibling,w=0;const text=range.toString(),cut=text.indexOf('\n');
    if(cut<0){for(const q of range.getClientRects())w=Math.max(w,back?b.left-q.left:q.right-b.right);return w}
    for(let left=cut;n&&left>0;n=n.nextSibling){const own=n.textContent;if(own.length<=left)w+=n.getBoundingClientRect().width;else{range.setStart(n.firstChild,0);range.setEnd(n.firstChild,left);w+=range.getBoundingClientRect().width}left-=own.length}
    return w;
   };
   if(t.dataset.to!==undefined){
    const to=+t.dataset.to,full=wide+look.right;return [t,to===2?full-x-after():to===1?full/2-x-after()/2:0,0];
   }
   const stops=look.tabs.filter(s=>s[1]!==4);
   // Where the lines after the first begin is a stop too.
   if(look.first<0)stops.push([look.left,0,0]);
   stops.sort((a,b)=>a[0]-b[0]);
   let stop=stops.find(s=>s[0]>x+.1);
   if(!stop)stop=[(Math.floor((x+.1)/head.tab)+1)*head.tab,0,0];
   const kind=stop[1];let to=stop[0];
   if(kind!==0)to=Math.min(to,wide+look.right);
   const w=kind===0?to-x:kind===1?to-x-after()/2:to-x-after()-.05;
   return [t,Math.max(0,w),stop[2]];
  });
  for(const d of done)if(d){d[0].style.width=px(rounded(Math.min(d[1],4000)));if(d[2])d[0].dataset.lead=d[2]}
 }
 // Where a line fills its width, only what follows its last tab is drawn apart.
 const even=open.filter(([p])=>head.paras[p.dataset.p]?.align===3).map(([p,all])=>{
  const line=all[0].getBoundingClientRect().bottom,last=all.findLast(t=>Math.abs(t.getBoundingClientRect().bottom-line)<1);
  const first=[...p.childNodes].find(n=>!n.classList?.contains('fvwAway')&&!n.classList?.contains('fvwAt')),r=document.createRange();r.setStartBefore(first);r.setEndAfter(last);
  return [...r.getClientRects()].some(b=>b.height&&(b.top>line+1||b.bottom<line-1))?null:r;
 });
 for(const r of even)if(r){const n=make('span','fvwHold');n.append(r.extractContents());r.insertNode(n)}
}

// ---- lines: what must not be cut through
function linesOf(el,base){
 const all=[],range=document.createRange(),walk=document.createTreeWalker(el,NodeFilter.SHOW_ELEMENT|NodeFilter.SHOW_TEXT,{acceptNode:n=>n.nodeType===1&&(n.dataset.thing!==undefined||n.classList.contains('fvwTab'))?NodeFilter.FILTER_REJECT:NodeFilter.FILTER_ACCEPT});let n;
 const add=(t,b)=>{if(b-t>.01)all.push([t-base,b-base])};
 while((n=walk.nextNode())){
  if(n.nodeType===3){
   const half=parseFloat(n.parentElement.style.lineHeight);range.selectNodeContents(n);
   const size=parseFloat(n.parentElement.style.fontSize)||10,h=n.parentElement.style.lineHeight.endsWith('px')?half:half*size;
   for(const r of range.getClientRects()){const m=(r.top+r.bottom)/2,k=Math.max(h||0,1)/2;add(m-k,m+k)}
  }else if(n.localName==='br'){const r=n.getBoundingClientRect();add(r.top,r.bottom)}
 }
 for(const t of el.querySelectorAll('.fvwThing')){const r=t.getBoundingClientRect();add(r.top,r.bottom)}
 all.sort((a,b)=>a[0]-b[0]);
 const lines=[];for(const l of all){const last=lines.at(-1);if(last&&l[0]<last[1]-.35*Math.min(l[1]-l[0],last[1]-last[0]))last[1]=Math.max(last[1],l[1]);else lines.push([...l])}
 return lines;
}

FileView.kit.type={NARROW,px,lineOf,numbered,mute,setter,tabs,linesOf};
}
