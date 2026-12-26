'use strict';
// Two shown files beside each other: finds what is different in them (view/differ.js), has both
// views mark it, steps from one difference to the next, and keeps the one at the matching place
// while the other is scrolled. Two pictures have the same size and place instead. A frame puts
// `element` where it likes; nothing here knows where the files came from.
{
const {make,busy,clock}=FileView.kit,{compare,other,cells}=FileView.differ;
// How long it computes at a time, in thousandths of a second, and where in the view a difference comes to stand.
const TURN=8,WAIT=400,LINE=.35,RIM=120;
const SAID={same:t('Same words'),none:t('No words to compare'),apart:t('Hardly anything in common'),long:t('Too long to compare')};
// first: once it is known, the first difference is gone to.
FileView.pair=function(one,two,{first:go=false}={}){
 const views=[one,two],said=[null,null],v={result:null,at:0,lead:-1,follow:0,job:0,late:0,closed:false};
 const element=make('div','fvBar fvPair'),text=make('span'),button=(kind,name,by,n)=>{const b=sign(kind,name,Commands.tip('differ',name,n),()=>step(by));b.dataset.act=kind;return b};
 const up=button('up',t('Previous difference'),-1,1),down=button('down',t('Next difference'),1,0);
 element.setAttribute('role','group');element.setAttribute('aria-label',t('Differences'));text.setAttribute('aria-live','polite');element.append(up,text,down);element.hidden=true;

 const pictures=()=>views.every(x=>x.frame?.());
 const words=()=>{
  const r=v.result;if(!r)return v.late===true?t('Comparing…'):'';
  // Two photos without words are only looked at.
  if(r.state==='none')return pictures()?'':SAID.none;
  if(r.state==='differ')return v.at?t('{at} of {all}',{at:num(v.at),all:num(r.count)}):r.part?many(r.count,'{n} difference in this part','{n} differences in this part'):many(r.count,'{n} difference','{n} differences');
  return r.state!=='same'?SAID[r.state]:r.order?t('Same rows in another order'):r.part?t('Same words in this part'):SAID.same;
 };
 function show(){
  const r=v.result,now=words();element.hidden=!now;up.hidden=down.hidden=r?.state!=='differ';if(text.textContent!==now)text.textContent=now;
  const more=[r?.part&&r.state!=='long'?t('Only the part that is shown was compared.'):'',r?.order&&r.state==='differ'?t('The rows stand in another order.'):''].filter(Boolean);
  if(more.length)text.dataset.tip=more.join(' ');else delete text.dataset.tip;
 }
 // The same once more, as after a search in the file.
 const again=(a,b)=>!!a?.parts&&!!b?.parts&&a.kind===b.kind&&a.cut===b.cut&&a.rough===b.rough&&a.parts.length===b.parts.length&&a.parts.every((p,i)=>p.text===b.parts[i].text&&p.rim===b.parts[i].rim);
 // ---- the comparison, a little at a time
 function begin(){
  clearTimeout(v.job);clearTimeout(v.late);v.result=null;v.at=0;v.late=0;for(const x of views)x.differ(null);
  // Two pictures begin at the same size, unless somebody has moved one already.
  if(v.lead<0&&pictures())views[1].frame(views[0].frame());
  if(said.some(s=>!s))v.late=setTimeout(()=>{v.late=true;show()},WAIT);
  else{
   v.late=setTimeout(()=>{v.late=true;show()},WAIT);const work=compare(...said);let held=0;
   v.job=setTimeout(function go(){
    if(v.closed)return;if(busy())return void(v.job=setTimeout(go,60));
    const until=clock()+TURN;for(;;){let got;try{got=work.next()}catch(e){console.error(e);got={done:true,value:{state:'long'}}}if(got.done)return ended(got.value);if(clock()>=until)break}
    v.job=setTimeout(go,0);
   },0);
  }
  show();
 }
 // A table beside a text is compared as a row of words: its marks go to its cells.
 const own=(side,list)=>{const s=said[side];if(!s.sheets||v.result.map?.table)return list;const at=flat(side);return list.map(d=>{const c=at[d.part]?.cell;return c&&{sheet:c[0],r1:c[1],r2:c[1],c1:c[2],c2:c[2],n:d.n,kind:d.kind}}).filter(Boolean)};
 const flats=[null,null],flat=side=>flats[side]?.of===said[side]?flats[side].parts:(flats[side]={of:said[side],...cells(said[side])}).parts;
 function ended(result){
  clearTimeout(v.late);v.result=result;if(result.state==='differ')views.forEach((x,n)=>x.differ(own(n,result.marks[n])));show();
  const begins=go;go=false;if(begins&&v.lead<0&&result.state==='differ')return step(1,1);
  // One of them was opened at a place of its own: the other one comes there too.
  if(v.lead<0){const away=views.map(x=>scroller(x)?.scrollTop>0||x.spot(0)?.sheet>0);if(away[0]!==away[1])v.lead=away[0]?0:1}
  if(v.lead>=0)soon();
 }
 // ---- from one difference to the next, both files together
 const scroller=x=>x.element.querySelector('.fvScroll');
 // to: straight to this one.
 function step(by,to=0){
  const r=v.result;if(r?.state!=='differ')return;
  v.at=to||(v.at?(v.at-1+by+r.count)%r.count+1:by>0?first():r.count);
  // A file that ends sooner cannot bring its place so far up: then the other one goes along.
  v.lead=-1;const down=Math.min(...views.map(x=>scroller(x).clientHeight))*LINE,at=views.map(x=>x.bring(v.at,down));
  if(at.every(y=>typeof y==='number')&&Math.abs(at[0]-at[1])>2){const n=Math.abs(at[0]-down)>Math.abs(at[1]-down)?0:1;views[1-n].bring(v.at,at[n])}
  show();
 }
 // The first one that stands in sight or further on.
 function first(){
  const side=0,spot=views[side].spot(0),list=v.result.marks[side];if(!spot)return 1;
  const p=spot.part===undefined&&!v.result.map.table?flat(side).findIndex(c=>c.cell&&(c.cell[0]>spot.sheet||c.cell[0]===spot.sheet&&c.cell[1]>=spot.r)):spot.part;
  return list.find(d=>d.part===undefined?d.sheet>spot.sheet||d.sheet===spot.sheet&&d.r2>=spot.r:d.part>p||d.part===p&&d.to>=(spot.at||0))?.n||1;
 }
 // ---- the other one goes along
 const place=(side,s)=>s&&s.part===undefined&&!v.result.map.table?{part:Math.max(0,flat(side).findIndex(c=>c.cell&&(c.cell[0]>s.sheet||c.cell[0]===s.sheet&&c.cell[1]>=s.r))),at:0}:s;
 const back=(side,p)=>{const c=p&&said[side].sheets&&!v.result.map.table?flat(side)[p.part]?.cell:null;return c?{sheet:c[0],r:c[1],share:0}:p};
 function along(){
  v.follow=0;if(v.closed||v.lead<0)return;const from=views[v.lead],to=views[1-v.lead],frame=from.frame?.();
  if(frame&&to.frame?.())return void to.frame(frame);
  if(!v.result?.map||v.result.state==='apart')return;
  // At the beginning the beginnings stand beside each other, at the end the ends.
  const s=scroller(from),H=s.clientHeight,left=s.scrollHeight-H-s.scrollTop,down=Math.min(Math.max(H*LINE,H-left),Math.max(0,s.scrollTop),H);
  const p=other(v.result.map,v.lead,place(v.lead,from.spot(down)));if(!p)return;to.stand(back(1-v.lead,p),down);
  // The white above the first line and below the last is no place in the words.
  const t=scroller(to),rest=t.scrollHeight-t.clientHeight-t.scrollTop;if(s.scrollTop<=0)t.scrollTop=0;else if(left<=1&&rest>0&&rest<RIM)t.scrollTop+=rest;
 }
 const soon=()=>{if(!v.follow)v.follow=requestAnimationFrame(along)};
 // Found words are silent meanwhile (view.css).
 for(const x of views)x.element?.classList.add('fvPaired');
 views.forEach((x,n)=>x.pair({said(s){if(v.closed||!s&&!said[n]&&v.late||again(s,said[n]))return;said[n]=s;begin()},moved(){if(v.lead===n)soon()},stood(){if(v.lead===1-n)soon()}}));
 // Only the file that somebody moves leads.
 const leads=ev=>{const n=views.findIndex(x=>x.element?.contains(ev.target));if(n>=0)v.lead=n};
 // The keys work wherever the keyboard is, as two files beside each other are what stands large.
 const keys=ev=>{if(ev.isComposing||!Commands.is('differ',ev)||v.result?.state!=='differ')return;if(ev.target.closest?.('select,textarea,dialog,#panel,[role=menu]'))return;ev.preventDefault();ev.stopPropagation();step(ev.key==='ArrowDown'?1:-1)};
 for(const k of ['wheel','pointerdown','keydown'])document.addEventListener(k,leads,{capture:true,passive:true});document.addEventListener('keydown',keys,true);
 return {element,next:()=>step(1),previous:()=>step(-1),result:()=>v.result&&{state:v.result.state,count:v.result.count,part:!!v.result.part,order:!!v.result.order,at:v.at},
  close(){
   if(v.closed)return;v.closed=true;clearTimeout(v.job);clearTimeout(v.late);cancelAnimationFrame(v.follow);for(const x of views){x.element?.classList.remove('fvPaired');x.pair(null)}
   for(const k of ['wheel','pointerdown','keydown'])document.removeEventListener(k,leads,true);document.removeEventListener('keydown',keys,true);element.remove();
  }};
};
}
