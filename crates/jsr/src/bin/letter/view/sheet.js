'use strict';
// A workbook as it looks: columns and rows with their letters and numbers, colours, borders, joined
// cells and tabs. The native side sends numbers, colours and words only (jsr_office::sheet, checked
// by sheet_wire.rs). All of them are known here; only the part in sight is built.
{
const {MATCHES,make,svg,clamp,send,teller,placed,joined:lined,found,limits,boxes,lights,lettersIn,wanted,letters,differs,nowOf}=FileView.kit;
const {MOST,ROWS,COLUMNS,PAD,SPARE,CROWD,Sheet,colour,lettersOf,wordsOf,says,worded,least,news,px,measure,letter,write,fitted}=FileView.kit.cells;
const LEAST=.3,SHOWN=700,LOOK=6,COVERED=[300,560],
 SMALL=2500,WORDS=900,TURN=1200,SLOW=250,BUSY=50,THINGS=600,LOAD=600000,SPEND=6000,PIXELS=16e6,LETTERS=300,PAGE=[960,540];
const PLACE=placed('sheet',['page','line','column'],LEAST,MOST),{sound}=PLACE;
const LISTS=['csv','tsv'],KINDS=['xlsx','xls','ods',...LISTS];
// How fast small pictures are built here.
let swift=1;

const EDGES=[null,[1,'1 1'],[1],[1,'2 1'],[1,'4 2'],[2],[2,'6 3'],[3],[1,null,1]];

FileView.kit.sheets=KINDS;
FileView.kit.sheet=function(host,file,on={},instead){
 const space=make('div','fvBook'),tabs=make('div','fvTabs'),said=make('div','fvSaid'),{v,say,root,scroll,bar,note,id,link,unlink,use,moved,jump,counted,field,show,begin}=FileView.kit.life(host,file,on,' fvSheets',space,{
   start,receive,empty,place,put:put1,choose,counter,tells,differ:other1,zoom,keys,gone:!file.cover,
   waits:()=>!v.landed&&v.level!=='off',stands:()=>!!v.now&&!!v.landed,ends(){watch.disconnect()},
   marks(){if(v.book){again();if(v.landed)redo()}counter()},
   levelled(){const here=v.now&&place();if(here){lay();put1(here)}names();counter()},
   after:(hit,k,at)=>hit.s>v.now.n||hit.s===v.now.n&&hit.r>=at.line,
   acts:{all:()=>{if(v.now){v.pick=[1,1,Math.max(1,v.now.last[0]),Math.max(1,v.now.last[1])];chosen()}},
    end:()=>{const s=v.now;if(s){scroll.scrollTop=Math.max(0,s.ys[Math.min(s.last[0]+2,s.count+1)]-s.ys[v.fixed[0]+1]-(scroll.clientHeight-v.head[1]-s.ys[v.fixed[0]+1]));paint()}}},
  },{book:null,sheets:[],now:null,rows:[],looking:0,after:null,zoom:1,done:false,said:new Map(),marked:0,owed:null,tiles:new Map(),panes:[],pick:null,count:0,places:new Map(),drawn:new Map(),shared:new Map(),fresh:new Set(),dots:new Map(),lent:null,laid:new Map(),wanted:new Set(),only:false,costs:new Map(),burdens:new Map(),meets:new Set(),now1:0,jobs:[],far:[],work:0,built:0,began:0,pace:TURN/2,spent:0,rest:0,owes:false,left:false,making:new Set(),held:null});
 said.setAttribute('aria-live','polite');
 tabs.setAttribute('role','tablist');tabs.setAttribute('aria-label',t('Sheets'));tabs.hidden=true;
 root.append(scroll,tabs,bar,note,said);

 // ---- the parts of the window: what stays, and what scrolls under it
 const small=()=>v.level!=='live'&&!file.cover&&scroll.clientWidth&&scroll.clientWidth<480?scroll.clientWidth/SHOWN:1;
 const size=()=>v.zoom*small();
 function lay(){
  const s=v.now;if(!s)return;const z=size(),notes=s.about.notes;
  v.head=s.plain?[0,0]:[Math.round((String(Math.max(99,s.last[0])).length*7+14)*Math.max(.75,z)),Math.round(20*Math.max(.8,z))];
  const wide=scroll.clientWidth||800,high=scroll.clientHeight||600;
  v.room=[wide,high];s.lay(z,v.room);
  // What stays in sight may take half of it: with more, hardly anything of the sheet is left.
  let [r,c]=s.about.fixed;r=Math.min(r,s.count);c=Math.min(c,s.columns);
  if(s.ys[r+1]>high/2)r=0;if(s.xs[c+1]>wide/2)c=0;v.fixed=[r,c];
  const x=v.head[0]+s.xs[c+1],y=v.head[1]+s.ys[r+1];
  for(const t of v.tiles.values())t.remove();v.tiles.clear();idle();space.replaceChildren();v.near='';v.laid.clear();
  space.style.gridTemplateColumns=x+'px '+(s.xs.at(-1)-s.xs[c+1])+'px';space.style.gridTemplateRows=y+'px '+(s.ys.at(-1)-s.ys[r+1])+'px';
  // Each pane: its class, first and last row and column, and whether it holds letters and numbers.
  v.panes=[['fvCorner',1,r,1,c,true,true],['fvTop',1,r,c+1,s.columns,true,false],['fvLeft',r+1,s.count,1,c,false,true],['fvBody',r+1,s.count,c+1,s.columns,false,false]].map(([cls,r1,r2,c1,c2,top,left])=>{
   const el=make('div',cls);space.append(el);
   if(cls==='fvCorner')Object.assign(el.style,{gridArea:'1/1'});
   if(!top)el.style.gridRow=2;if(!left)el.style.gridColumn=2;
   const pane={el,r1,r2,c1,c2,top,left,dx:(left?v.head[0]:0)-s.xs[c1],dy:(top?v.head[1]:0)-s.ys[r1],joined:new Map()};
   pane.ground=make('div','fvLayer');pane.words=make('div','fvLayer');pane.things=make('div','fvLayer fvThings');el.append(pane.ground,pane.words,pane.things);
   if(r&&top)el.classList.add('fvCutBelow');if(c&&left)el.classList.add('fvCutBeside');
   return pane;
  });
  space.dir='ltr';root.classList.toggle('fvLoose',!!notes);
  chosen();
 }
 // The stretch of a pane that is in sight, and a little around it.
 function seen(pane,around=file.cover?0:1){
  const s=v.now,H=scroll.clientHeight,W=scroll.clientWidth,x=pane.left?s.xs[pane.c1]:scroll.scrollLeft+s.xs[pane.c1],y=pane.top?s.ys[pane.r1]:scroll.scrollTop+s.ys[pane.r1];
  const r=[pane.top?pane.r1:s.at(s.ys,y-H*.6*around),pane.top?pane.r2:s.at(s.ys,y+H*(1+.6*around))],c=[pane.left?pane.c1:s.at(s.xs,x-W*.4*around),pane.left?pane.c2:s.at(s.xs,x+W*(1+.4*around))];
  return [Math.max(pane.r1,r[0]),Math.min(pane.r2,r[1]),Math.max(pane.c1,c[0]),Math.min(pane.c2,c[1])];
 }
 function paint(){
  const s=v.now;if(!s||!scroll.clientHeight||v.level==='off'||v.quiet)return;
  const want=new Set(),near=[],far=[];
  v.panes.forEach((pane,p)=>{
   const [r1,r2,c1,c2]=seen(pane),[R1,R2,C1,C2]=seen(pane,0);
   heads(pane,p,want,[r1,r2,c1,c2]);
   if(r2<r1||c2<c1||pane.r2<pane.r1||pane.c2<pane.c1)return tidy(pane,new Set());
   const keep=new Set();
   for(let a=Math.floor((r1-1)/ROWS);a<=Math.floor((r2-1)/ROWS);a++){
    const y1=Math.max(pane.r1,a*ROWS+1),y2=Math.min(pane.r2,(a+1)*ROWS,file.cover?r2:Infinity);if(s.ys[y1]===s.ys[y2+1])continue;
    for(let b=Math.floor((c1-1)/COLUMNS);b<=Math.floor((c2-1)/COLUMNS);b++){
     const x1=Math.max(pane.c1,b*COLUMNS+1),x2=Math.min(pane.c2,(b+1)*COLUMNS,file.cover?c2:Infinity);for(const j of s.block(a,b))if(j[0]<=y2&&j[1]>=y1&&j[2]<=x2&&j[3]>=x1)keep.add(j);if(s.xs[x1]===s.xs[x2+1])continue;
     const key=p+':'+a+':'+b,had=v.tiles.get(key);want.add(key);
     if(!had||had.job)(y1<=R2&&y2>=R1&&x1<=C2&&x2>=C1?near:far).push(()=>{const t=v.tiles.get(key)||tile(pane,y1,y2,x1,x2);v.tiles.set(key,t);return t.job});
    }
   }
   if([...keep].some(j=>!pane.joined.has(j))){
    const job=function*(){for(const j of keep)if(!pane.joined.has(j)){const el=joined(pane,j);pane.joined.set(j,el);if(el){pane.words.append(el);yield el.cost}}}();near.push(()=>job);
   }
   tidy(pane,keep);
  });
  for(const [key,t] of v.tiles)if(!want.has(key)){t.remove();v.tiles.delete(key)}
  idle();v.jobs=near;v.far=far;if(near.length||far.length)holds();work(true);things();stood1();
 }
 const idle=()=>{clearTimeout(v.work);v.work=v.began=0;v.jobs=[];v.far=[]};
 // While something is built here the native side knows by which file the window would be stopped.
 const holds=()=>{v.held??=FileView.kit.draws(id())};
 function stood1(){if(v.work||v.owes||v.grows||v.making.size)return;v.held?.();v.held=null}
 // One turn of building: at once for what is in sight, what stands around it only in later ones and
 // only while there are not too many words already.
 function work(now){
  v.work=0;if(v.closed||!v.now)return;
  if(!now&&FileView.busy()){v.began=0;return void(v.work=setTimeout(work,60))}
  // With every turn all that stands is laid out again: turns grow until one takes about SLOW.
  const start=performance.now();if(v.began)v.pace=clamp(v.pace*clamp(SLOW/(start-v.began),.4,2),TURN/8,TURN*4);
  let left=file.cover?TURN/4*swift:now?TURN/2:v.pace;
  const go=()=>{
   while(left>0){
    if(!v.jobs.length){if(now||!v.far.length||v.built>CROWD)return;v.jobs=[v.far.shift()]}
    const job=v.jobs[0]();for(;;){if(left<=0)return;const {done,value}=job?.next()||{done:true};if(done)break;left-=value}
    v.jobs.shift();
   }
  };
  go();
  // The next small picture is built in smaller turns where this one's took too long.
  if(file.cover)swift=clamp(swift*(performance.now()-start>BUSY?.7:1.1),.1,1);
  v.began=0;if(v.jobs.length||v.far.length&&v.built<=CROWD){v.began=start;v.work=setTimeout(work,0)}
  if(!v.jobs.length){whole();if(file.cover)stood()}
  stood1();
 }
 function tidy(pane,keep){for(const [j,el] of pane.joined)if(!keep.has(j)){el?.remove();pane.joined.delete(j)}}

 // ---- what lies on the cells: pictures, text boxes, shapes and charts, each like a small slide
 function where(s,[,r,down,c,right,r2,down2,c2,right2]){
  const at=(list,n,into)=>{const a=list[Math.min(n,list.length-1)],b=list[Math.min(n+1,list.length-1)];return a+Math.min(into*s.z,b-a)};
  const x=at(s.xs,c,right),y=at(s.ys,r,down);
  return r2?[x,y,at(s.xs,c2,right2)-x,at(s.ys,r2,down2)-y]:[x,y,right2*s.z,down2*s.z];
 }
 function things(){
  const s=v.now,want=[],keep=new Set(),seenNow=new Set(),stretch=v.panes.map(pane=>pane.r2<pane.r1||pane.c2<pane.c1?null:seen(pane));
  let load=0,paint=0,plain=0,pixels=0,left=false,full=false;const inside=new Set(),ratio=globalThis.devicePixelRatio||1;
  // As many dots of pictures as three windows have, all as large as they are shown.
  const most=Math.max(PIXELS,3*scroll.clientWidth*scroll.clientHeight*ratio*ratio);
  for(const t of s.about.things||[]){
   const n=t[0],[x,y,w,h]=where(s,t);if(w<1&&h<1)continue;
   const on=v.panes.filter((pane,p)=>{if(!stretch[p])return false;const [r1,r2,c1,c2]=stretch[p];return !(x>s.xs[c2+1]||x+w<s.xs[c1]||y>s.ys[r2+1]||y+h<s.ys[r1])});
   if(!on.length)continue;const had=v.drawn.get(n);
   // Each is cheap enough by itself; all in sight have a limit together: in what is built, and in
   // what they cost to paint. Over that all of them come without shadows, and then some not at all.
   const cost=v.costs.get(n)||0,[all,bare]=burden(n,had,w,h);
   if(!s.light&&paint+all>COST()){s.light=true;for(const d of v.drawn.values())d.own=[];return things()}
   // A picture on several places counts once: it is kept once.
   const [key,dots]=v.dots.get(n)||['',0],more=inside.has(key)?0:dots;full||=pixels+more>most;
   // With no room for one more picture nobody asks what else there is.
   if(seenNow.size>=THINGS||load+cost>MASS()||full&&(more||!v.dots.has(n))||s.light&&plain+bare>COST()){left=true;continue}
   load+=cost;pixels+=more;inside.add(key);paint+=all;plain+=bare;seenNow.add(n);
   on.forEach(pane=>{
    const p=v.panes.indexOf(pane),key=p+':'+n;keep.add(key);
    let el=v.laid.get(key);if(!el){el=make('div','fvOnCells');el.style.zIndex=n;v.laid.set(key,el);pane.things.append(el)}
    const at=[x+pane.dx,y+pane.dy,w,h].join();if(el.at!==at){el.at=at;Object.assign(el.style,{left:x+pane.dx+'px',top:y+pane.dy+'px',width:w+'px',height:h+'px'})}
    if(had)dressed(el,had,p,w,h,s.z);
   });
   // In steps, so that one picture in many sizes comes in a few.
   const width=Math.round(2**(Math.ceil(Math.log2(clamp(w*ratio,40,3000))*4)/4));
   if(!had||width>had.width*1.5)want.push({page:n,width,...v.fresh.has(n)?{fresh:true}:{}});
  }
  for(const [key,el] of v.laid)if(!keep.has(key)){el.remove();v.laid.delete(key)}
  if(left&&file.cover)return say('failed');if(left!==v.left){v.left=left;counter()}
  if(v.drawn.size>80)for(const n of [...v.drawn.keys()])if(!seenNow.has(n)&&v.drawn.size>40)v.drawn.delete(n);
  if(v.shared.size>v.drawn.size+20)spare();
  if(!v.done||v.only)return;
  if(want.length&&!v.linked)return v.gone?undefined:again1();
  // A few at a time, and no more while somebody types: large pictures hold the whole window.
  if(want.length>6)want.length=6;if(want.length&&FileView.busy())rest1(60);else if(want.some(w=>!v.wanted.has(w.page+':'+w.width))){v.wanted=new Set(want.map(w=>w.page+':'+w.width));send({op:'want',view:id(),pages:want})}
  // A quiet picture of a file needs no helper once all of it stands.
  if(!want.length&&v.level!=='live')unlink();
  if(file.cover)stood();
 }
 // A picture on many places is one for all of them: each place paints it from the pattern kept here.
 function lends(){
  if(!v.lent){v.lent=FileView.kit.lender?.();if(v.lent){const s=svg('svg',{class:'fvLent',width:0,height:0});s.append(v.lent.defs);root.append(s)}}
  return v.lent;
 }
 // Lets go of the pictures that nothing here shows any more.
 function spare(){
  v.shared.clear();for(const d of v.drawn.values())for(const p of Object.values(d.pictures))v.shared.set(p.name,p);
  const here=new Set([...v.shared.values()].map(p=>p.shown?.url)),gone=new Set();if(!v.lent)return;
  for(const [url,id] of v.lent.held)if(!here.has(url)){v.lent.held.delete(url);gone.add(id)}
  for(const p of [...v.lent.defs.childNodes])if(gone.has(p.id))p.remove();
 }
 function dressed(el,had,p,w,h,z){
  const all=had.own,own=all[p],kit=FileView.kit,light=v.now.light;
  if(!own){
   if(!may(had.heavy))return;all[p]='…';
   const own={};v.making.add(own);holds();const stands=one=>{v.making.delete(own);all[p]=one||kit.slide(lost(had.n),{});v.fitting=false;soon1()};
   const lent=lends();
   if(!file.cover)return void kit.built(had,undefined,undefined,light,lent).then(stands);
   // For a small picture each comes in steps: its shapes, its fonts, its words made to fit.
   v.fitting=true;
   return void kit.built(had,undefined,kit.brief,light,lent).then(one=>{
    if(!one)return stands();const steps=one.fitting();one.fit=()=>{};let rounds=0;v.stage?.remove();v.stage=make('div','fvOnCells');v.stage.style.visibility='hidden';v.stage.append(one.element);v.stage.style.display='none';root.append(v.stage);
    (function go(){
     if(++rounds>100)return say('failed');
     fonts1(v.stage,()=>calm(()=>{
      v.stage.style.display='';const end=kit.brief(()=>{const {done}=steps.next();v.stage.getBoundingClientRect();return done});
      if(end)return stands(one);v.stage.style.display='none';go();
     }));
    })();
   });
  }
  if(own==='…')return;const [wide,high]=own.size,px=z*96/72;
  // A slide is set sixteen times as large as it is drawn.
  own.element.style.transform='scale('+(w<1?px:w/wide)/16+','+(h<1?px:h/high)/16+')';
  if(own.element.parentNode!==el){
   el.replaceChildren(own.element);own.fit();own.inked=null;
   const less=own.element.querySelector('.fvUnseen');if(less)less.textContent=t('Not everything here is shown');
  }
  if(own.inked!==v.marked){own.inked=v.marked;ink(el,own,had.n)}
 }
 // Many things are built one after the other, a few at once: in between the window answers, and
 // while somebody types none is.
 function may(mass){
  const wait=v.fitting||FileView.busy()||v.spent&&(file.cover||v.spent+mass>SPEND);
  if(!wait)v.spent+=mass+1;
  if(wait&&v.fitting){v.owes=true;holds()}else rest1(wait?60:0,wait);
  return !wait;
 }
 // Looks at all of them again after a while.
 function rest1(ms,owes=true){
  if(owes){v.owes=true;holds()}
  v.rest||=setTimeout(()=>{v.rest=0;v.spent=0;if(v.owes&&!v.closed){v.owes=false;things();stood1()}},ms);
 }
 // Of many that come together the sheet is looked through once.
 const soon1=()=>{if(!v.stir)v.stir=requestAnimationFrame(()=>{v.stir=0;if(v.now&&!v.closed&&v.level!=='off'){things();stood1()}})};
 const MASS=()=>file.cover?FileView.kit.fair()/2:LOAD,COST=()=>FileView.kit.COST/(file.cover?4:1);
 // What a thing costs to paint as large as it stands here, with its shadows and without them.
 // Remembered also when it was let go, or one that is left out would be asked for without end.
 function burden(n,had,w,h){
  const wide=Math.max(PAGE[0],scroll.clientWidth||0),high=Math.max(PAGE[1],scroll.clientHeight||0),key=[w,h,wide,high].join(),known=v.burdens.get(n);
  if(known?.key===key)return known.paint;if(!had)return [0,0];
  const [a,b]=had.slide.size,z=w<1?h/b:w/a,c=FileView.kit.weighed(had.slide.items,[wide/z,high/z],had.slide.ground),more=wide*high/PAGE[0]/PAGE[1],paint=[(c.ease&&c.ease!==FileView.kit.NONE?c.all:c.rest)*more,c.rest*more];
  v.burdens.set(n,{key,paint});return paint;
 }
 // One step of a small picture, in a turn of its own.
 const calm=work=>setTimeout(()=>{if(v.closed)return;if(FileView.busy())return calm(work);work()},FileView.busy()?60:0);
 // The fonts of something that stands but is not laid out yet, one after the other.
 function fonts1(node,go){const kit=FileView.kit,some=kit.looksIn(node);if(some.length>kit.LOOKS)return say('failed');let stop=null;stop=kit.meet(some,()=>{v.meets.delete(stop);if(!v.closed)go()});v.meets.add(stop)}
 // The marks on its words, as on a slide.
 function ink(el,own,n){
  const hits=v.places.get('on:'+n),lit=lights();own.marks?.remove();for(const r of own.lit||[])lit?.delete(r);own.lit=[];if(!hits)return;
  if(!own.text){const all=own.words();own.text={all,...lined(all)}}
  const marks=own.marks=make('div','fvMarks'),{all,text,from}=own.text,[w,h]=own.size;
  found(text,v.re).forEach((m,k)=>{const letters=lit?lettersIn(all,from,m):[];for(const r of letters){lit.add(r);own.lit.push(r)}for(const [l,t,r,b] of boxes(all,from,m)){
   const here=v.hits[v.at]===hits[k],i=make('i',[here&&'here',letters.length&&'lit'].filter(Boolean).join(' '));Object.assign(i.style,{left:l/w*100+'%',top:t/h*100+'%',width:(r-l)/w*100+'%',height:(b-t)/h*100+'%'});marks.append(i);
   if(here&&v.owed===hits[k]){v.owed=null;const [x,y,W,H]=where(v.now,thing(n)[1]);queueMicrotask(()=>bring(x+l/w*W,y+t/h*H,(r-l)/w*W,(b-t)/h*H,true,true,true))}
  }});
  el.append(marks);
 }
 // One that can't be shown says so at its place.
 function lost(n){
  const s=v.now,own=s?.about.things?.find(t=>t[0]===n),[w,h]=own?where(s,own).slice(2).map(k=>Math.max(1,k/s.z*.75)):[90,60];
  return {size:[w,h],ground:null,items:[{at:[0,0,w,h],turn:0,flip:[false,false],paths:[],missing:{kind:'object',words:[]}}],hidden:false,cut:false,notes:[]};
 }
 // One thing by its number, and the sheet it lies on.
 function thing(n){for(const s of v.sheets){const all=s.about.things||[];if(all.length&&n>=all[0][0]&&n<=all.at(-1)[0])return [s,all[n-all[0][0]]]}return null}
 // The helper was let go: it is asked once more, only for what lies on the cells.
 const quietly=()=>v.level==='still'&&!file.cover?{still:true}:{};
 function again1(){v.only=true;v.wanted=new Set();send({op:'close',view:id(),gone:true});link(quietly(),true)}

 // Letters above the columns and numbers beside the rows.
 function heads(pane,p,want,[r1,r2,c1,c2]){
  const s=v.now,z=Math.max(.8,size());if(s.plain)return;
  const strip=(key,make1)=>{want.add(key);if(!v.tiles.has(key))v.tiles.set(key,make1())};
  const one=(cls,text,x,y,w,h,shut)=>{const n=make('div','fvHead '+cls,text);Object.assign(n.style,{left:x+'px',top:y+'px',width:w+'px',height:h+'px',fontSize:11.5*z+'px'});if(shut)n.classList.add('fvShut');return n};
  if(pane.top)for(let b=Math.floor((c1-1)/COLUMNS);c2>=c1&&b<=Math.floor((c2-1)/COLUMNS);b++)strip(p+':c'+b,()=>{
   const box=make('div','fvHeads');for(let c=Math.max(pane.c1,b*COLUMNS+1);c<=Math.min(pane.c2,(b+1)*COLUMNS);c++){const w=s.xs[c+1]-s.xs[c];if(w)box.append(one('fvLetter',lettersOf(c),s.xs[c]+pane.dx,0,w,v.head[1],s.open.has(-c)))}
   pane.el.append(box);return box;
  });
  if(pane.left)for(let a=Math.floor((r1-1)/ROWS);r2>=r1&&a<=Math.floor((r2-1)/ROWS);a++)strip(p+':r'+a,()=>{
   const box=make('div','fvHeads');for(let r=Math.max(pane.r1,a*ROWS+1);r<=Math.min(pane.r2,(a+1)*ROWS);r++){const h=s.ys[r+1]-s.ys[r];if(h)box.append(one('fvNumber',r===s.about.gap?.[0]?'':r,0,s.ys[r]+pane.dy,v.head[0],h,s.open.has(r)))}
   pane.el.append(box);return box;
  });
  if(pane.top&&pane.left)strip(p+':x',()=>{const n=one('fvAll','',0,0,...v.head);pane.el.append(n);return n});
 }

 // ---- a block of cells: colours, lines and borders as one drawing, the words above it
 function tile(pane,r1,r2,c1,c2){
  const own={job:null,n:0,remove(){own.job=null;v.built-=own.n;art.remove();words.remove()}},words=make('div','fvTile'),art=svg('svg',{class:'fvGround'});
  words.append(...differing(pane,r1,r2,c1,c2));pane.ground.append(art);pane.words.append(words);own.job=fill1(own,art,words,pane,r1,r2,c1,c2);return own;
 }
 // Gives back what it cost after each step, so that a turn can end there.
 function*fill1(tile,art,words,pane,r1,r2,c1,c2){
  const s=v.now,z=s.z,{xs,ys,about}=s,x0=xs[c1],y0=ys[r1],w=xs[c2+1]-x0,h=ys[r2+1]-y0;
  const own=s.block(Math.floor((r1-1)/ROWS),Math.floor((c1-1)/COLUMNS)).filter(j=>j[0]<=r2&&j[1]>=r1&&j[2]<=c2&&j[3]>=c1);
  const covered=new Map();for(const j of own)for(let r=Math.max(r1,j[0]);r<=Math.min(r2,j[1]);r++)for(let c=Math.max(c1,j[2]);c<=Math.min(c2,j[3]);c++)covered.set(r*16384+c,j);
  const hush=new Set(),put1=n=>{if(n){words.append(n);tile.n++;v.built++}return n?.cost||.05};
  for(let r=r1;r<=r2;r++){
   if(ys[r]===ys[r+1])continue;const row=s.rows.get(r);if(!row)continue;
   let i=least(row.length,k=>row[k][0],c1);
   // Words can reach in from before the first column of a pane.
   if(c1===pane.c1&&c1>1){for(let k=i-1;k>=0;k--)if(says(row[k])){if(!s.join(r,row[k][0])){const n=words1(pane,r,row[k],hush,true);if(n&&n.reach>=c1){n.setAttribute('aria-hidden','true');yield put1(n)}}break}}
   for(;i<row.length&&row[i][0]<=c2;i++){const cell=row[i];if(!says(cell)||covered.has(r*16384+cell[0]))continue;yield put1(words1(pane,r,cell,hush))}
  }
  art.setAttribute('width',w+3);art.setAttribute('height',h+3);Object.assign(art.style,{left:x0+pane.dx-1+'px',top:y0+pane.dy-1+'px',width:w+3+'px',height:h+3+'px'});
  const fills=new Map(),lines=new Map(),upright=[];let grid='';
  const fill=(c,l,t,r,b)=>fills.set(c,(fills.get(c)||'')+'M'+(l-x0)+' '+(t-y0)+'H'+(r-x0+1)+'V'+(b-y0+1)+'H'+(l-x0)+'Z');
  const line=(edge,across,x,y,to)=>{
   const [e,c]=edge,[thick,dash,twice]=EDGES[e]||EDGES[2],key=e+' '+c,back=thick===1?.5:thick/2-.5,p=lines.get(key)||[c,thick,dash,''];
   for(const by of twice?[-1,1]:[0]){const X=x-x0+(across?0:.5+by),Y=y-y0+(across?.5+by:0);p[3]+='M'+X+' '+Y+(across?'H'+(to-x0+1):'V'+(to-y0+1))}
   lines.set(key,p);
  };
  const edges=(r,c)=>s.look(s.lookAt(r,c)).edges,up=([t,b],q)=>'M'+(q-x0+.5)+' '+(t-y0)+'V'+(b-y0+1);
  for(let r=r1;r<=r2;r++){
   const t=ys[r],b=ys[r+1];if(t===b)continue;const row=s.rows.get(r),below=about.high.length||about.wide.length;
   let run=null;const end=()=>{if(run)fill(run[0],run[1],t,run[2],b);run=null};let from=x0;
   const plain=!row&&!below;let flat=null;const level=()=>{if(flat)grid+='M'+(flat[0]-x0)+' '+(b-y0+.5)+'H'+(flat[1]-x0+1);flat=null};
   for(let c=c1;c<=c2;c++){
    const l=xs[c],q=xs[c+1];if(l===q)continue;
    const j=covered.size?covered.get(r*16384+c):null,look=plain&&!j?s.look(0):s.look(j?s.lookAt(j[0],j[2]):s.lookAt(r,c));
    if(look.fill!=null){if(run?.[0]===look.fill)run[2]=q;else{end();run=[look.fill,l,q]}}else end();
    const inside=j&&c<j[3],under=j&&r<j[1];
    // Neighbours share one stroke: a line for each cell would be thousands.
    if(about.lines&&!inside&&!hush.has(r*16384+c)){const u=upright[c-c1];if(u&&u[1]===t)u[1]=b;else{if(u)grid+=up(u,q);upright[c-c1]=[t,b]}}
    if(about.lines&&!under){if(flat?.[1]===l)flat[1]=q;else{level();flat=[l,q]}}else level();
    // Two neighbours share one edge: the heavier of what both say is drawn.
    const E=edges(r,c),beside=(own,other)=>{const a=own?.[0]?own:null,b=other?.[0]?other:null;return a&&b?(weight(b)>weight(a)?b:a):a||b};
    if(!inside){const e=beside(E?.[1],c<s.columns?edges(r,nextShown(xs,c,1))?.[0]:null);if(e)line(e,false,q,t,b)}
    if(!under){const e=beside(E?.[3],r<s.count?edges(nextShown(ys,r,1),c)?.[2]:null);if(e)line(e,true,l,b,q)}
    if(c===1&&E?.[0]?.[0])line(E[0],false,l,t,b);if(r===1&&E?.[2]?.[0])line(E[2],true,l,t,q);
   }
   end();level();yield (c2-c1+1)*.02;
  }
  upright.forEach((u,i)=>grid+=up(u,xs[c1+i+1]));
  if(grid)art.append(svg('path',{d:grid,class:'fvLines'}));
  for(const [c,d] of fills)art.append(svg('path',{d,fill:colour(c)}));
  for(const [c,thick,dash,d] of lines.values())art.append(svg('path',{d,stroke:colour(c),'stroke-width':thick*Math.max(1,Math.round(z)),...(dash?{'stroke-dasharray':dash}:{}),fill:'none'}));
  tile.job=null;
 }
 const weight=e=>[0,1,3,2,2,5,4,7,6][e[0]]||0;
 // The next row or column that is not hidden.
 const nextShown=(list,n,by)=>{let k=n+by;while(k>0&&k<list.length-2&&list[k]===list[k+1])k+=by;return k};

 // The words of one cell where it stands. Too long, they reach over empty neighbours, as in Excel.
 function words1(pane,r,cell,hush,only){
  const s=v.now,{xs,ys}=s,z=s.z,look=s.look(cell[1]),c=cell[0],w=xs[c+1]-xs[c];if(!w)return null;over=hush;
  return put(pane,r,cell,look,xs[c],ys[r],w,ys[r+1]-ys[r],(need,side)=>{
   // Where the neighbours are empty, as far as the words need.
   const row=s.rows.get(r),i=least(row.length,k=>row[k][0],c);let left=xs[c],right=xs[c+1];
   const free=(k,by)=>{const x=row[k];return !x||!says(x)};
   if(side!=='right'){const more=side==='middle'?(need-w)/2:need-w,stop=(()=>{for(let k=i+1;k<row.length;k++)if(says(row[k]))return row[k][0];return s.columns+1})();
    let n=c+1;while(n<stop&&n<=s.columns&&right-xs[c+1]<more&&!s.join(r,n)){hush.add(r*16384+n-1);right=xs[n+1];n++}}
   if(side!=='left'){const more=side==='middle'?(need-w)/2:need-w,stop=(()=>{for(let k=i-1;k>=0;k--)if(says(row[k]))return row[k][0];return 0})();
    let n=c-1;while(n>stop&&n>=1&&xs[c]-left<more&&!s.join(r,n)){hush.add(r*16384+n);left=xs[n];n--}}
   return [left,right];
  });
 }
 function joined(pane,j){
  const s=v.now,{xs,ys}=s,cell=s.cell(j[0],j[2]);if(!cell||!says(cell)||cell[0]!==j[2])return null;
  const r=Math.min(j[1],s.count),c=Math.min(j[3],s.columns),w=xs[c+1]-xs[j[2]],h=ys[r+1]-ys[j[0]];if(!w||!h)return null;
  const el=put(pane,j[0],cell,s.look(cell[1]),xs[j[2]],ys[j[0]],w,h,null);
  if(j[0]<pane.r1||j[2]<pane.c1)el.setAttribute('aria-hidden','true');return el;
 }
 function put(pane,r,cell,look,x,y,w,h,reach){
  // Too small to read: nothing is drawn for it.
  const high=px(look)*v.now.z;if(h<3||high<1||w<high*.45&&(cell[2]!=='t'||!reach))return null;
  const s=v.now,z=s.z,c=cell[0],n=make('div','fvCell'),span=make('span'),pad=PAD*z,indent=(look.indent||0)*9*z;
  const side=[cell[2]==='t'?'left':cell[2]==='m'?'middle':'right','left','middle','right','left','left','middle'][look.across||0];
  let text=wordsOf(cell);const turned=!!look.turn,wrap=look.wrap&&(cell[2]==='t'||cell[2]==='m')||s.about.notes;let shown=null;
  const long=!wrap&&!turned&&text.length*px(look)*z*1.1>w-2*pad-indent||cell[4]?measure(text,look)*z:0,room=w-(cell[2]==='t'?2*pad:pad)-indent;
  // In the middle of all the empty cells that say the same; without any, as in the middle of its own.
  let k=c+1;if(look.across===6&&reach)while(k<=s.columns&&!says(s.cell(r,k)||[0,0,0])&&s.look(s.lookAt(r,k)).across===6){hushOver(r,k-1);k++}
  if(k>c+1)w=s.xs[k]-x;
  else if(!cell[4]&&long>room){
   if(cell[2]==='t'&&reach&&look.across!==4){
    const [a,b]=reach(long+2*pad+indent,side);n.reach=s.at(s.xs,b-1);
    if(side==='left')w=b-x;else if(side==='right'){w=x+w-a;x=a}else{const m=x+w/2;n.style.setProperty('--shift',((a+b)/2-m)*-1+'px');w=b-a;x=a}
   }else if(cell[2]!=='t'&&!look.shrink){shown=cell[2]==='g'?fitted(text,look,room/z):null;shown??='#'.repeat(Math.max(1,Math.floor(room/z/(measure('#',look)||8))))}
  }
  Object.assign(n.style,{left:x+pane.dx+'px',top:y+pane.dy+'px',width:w+'px',height:h+'px'});
  n.classList.add(side==='left'?'fvL':side==='right'?'fvR':'fvM');if(look.down)n.classList.add(look.down===1?'fvT':'fvC');if(wrap)n.classList.add('fvWrap');
  letter(n,look,z);
  if(look.across===4)span.className='fvFull';
  if(look.shrink&&long>room)n.style.fontSize=px(look)*z*Math.max(.3,room/long)+'px';
  if(indent)n.style[side==='right'?'paddingRight':'paddingLeft']=pad+indent+'px';
  if(turned){if(look.turn===255)span.className='fvStack';else if(Math.abs(look.turn)===90)n.classList.add(look.turn>0?'fvUp':'fvDown');else span.style.transform='rotate('+-look.turn+'deg)'}
  const key=n.at=s.n+':'+r+':'+c,hits=v.places.get(key)||[];
  if(cell[4]){const sign=make('i','fvBefore',cell[4]);n.append(sign)}
  if(shown!=null){n.dataset.tip=text;n.setAttribute('aria-label',text);if(hits.length){const m=make('mark','',shown);m.hits=hits;span.append(m);marks.set(m,hits)}else span.append(shown)}
  else{
   // Of words much longer than their place only the letters around the part in it are written.
   const each=Math.max(px(look)*z,2),most=Math.max(60,Math.ceil((w+(turned?h:0))/each*6))*(wrap||turned?Math.ceil(h/each)+1:1),spare=text.length-most,end=wrap?look.down===1?0:look.down===2?1:2:side==='left'?0:side==='middle'?1:2;
   // From the beginning, the middle or the end, by where the cell lets them stand.
   const from=spare>0?Math.floor(spare*end/2):0;
   write(span,cell,look,v.book,z,hits.map(h=>h.span),(hit,m)=>{const h=hits.find(h=>h.span===hit);m.classList.toggle('here',v.hits[v.at]===h);m.hit=h},!wrap,[from,from+most]);
  }
  if(shown!=null&&hits.includes(v.hits[v.at]))span.firstChild.classList?.add('here');
  n.cost=1+Math.min(text.length,2000)/100+news(look);n.append(span);return n;
 }
 const marks=new WeakMap();let over=null;
 const hushOver=(r,c)=>over?.add(r*16384+c);

 // ---- which cell is chosen: a frame around it, told aloud, copied as text
 const frame=make('div','fvPick');frame.hidden=true;
 const area=()=>{if(!v.pick)return null;let [r1,c1,r2,c2]=v.pick;[r1,r2]=[Math.min(r1,r2),Math.max(r1,r2)];[c1,c2]=[Math.min(c1,c2),Math.max(c1,c2)];
  for(let turn=0;turn<3;turn++)for(const r of [r1,r2])for(const c of [c1,c2]){const j=v.now.join(r,c);if(j){r1=Math.min(r1,j[0]);r2=Math.max(r2,j[1]);c1=Math.min(c1,j[2]);c2=Math.max(c2,j[3])}}return [r1,c1,r2,c2]};
 function chosen(){
  const s=v.now,a=area();for(const p of v.panes)p.pick?.remove();if(!a||!s)return whole();
  for(const p of v.panes){
   const r1=Math.max(a[0],p.r1),r2=Math.min(a[2],p.r2,s.count),c1=Math.max(a[1],p.c1),c2=Math.min(a[3],p.c2,s.columns);if(r2<r1||c2<c1)continue;
   const f=p.pick=make('div','fvPick'+(a[0]===a[2]&&a[1]===a[3]||s.join(a[0],a[1])?'':' fvMany'));
   Object.assign(f.style,{left:s.xs[c1]+p.dx-1+'px',top:s.ys[r1]+p.dy-1+'px',width:s.xs[c2+1]-s.xs[c1]+1+'px',height:s.ys[r2+1]-s.ys[r1]+1+'px'});p.el.append(f);
  }
  whole();
 }
 // The chosen cell with all its words, where they are cut on the sheet: over its place, and as far
 // beyond it as they need.
 let full=null;
 function whole(){
  const s=v.now,a=v.pick&&area(),one=a&&(a[0]===a[2]&&a[1]===a[3]||s?.join(a[0],a[1])),key=one?s.n+':'+a[0]+':'+a[1]+':'+v.at+':'+v.zoom:'';
  const gone=()=>{full?.el.remove();full=null};
  if(!one||s.plain||v.level!=='live'||scroll.clientWidth<300)return gone();
  if(full?.key!==key){
   gone();const cell=s.cell(a[0],a[1]);if(!cell||!says(cell))return;
   let n=null;for(const p of v.panes)for(const el of p.words.querySelectorAll('.fvCell'))if(el.at===key.split(':',3).join(':')&&!el.hasAttribute('aria-hidden'))n=el;
   if(!n)return;const span=n.lastChild;
   if(!n.dataset.tip?.length&&span.offsetWidth<=n.clientWidth&&span.offsetHeight<=n.clientHeight+3||!/#/.test(span.textContent)&&n.dataset.tip)return;
   const el=make('div','fvWhole'),look=s.look(cell[1]);letter(el,look,s.z);if(look.fill!=null)el.style.background=colour(look.fill);el.setAttribute('aria-hidden','true');
   const hits=v.places.get(s.n+':'+a[0]+':'+a[1])||[];if(cell[4])el.append(cell[4]);
   write(el,cell,look,v.book,s.z,hits.map(h=>h.span),(hit,m)=>m.classList.toggle('here',v.hits[v.at]?.span===hit));
   full={key,el,fresh:true};
  }
  const [fr,fc]=v.fixed,x=v.head[0]+s.xs[a[1]]-(a[1]>fc?scroll.scrollLeft:0),y=v.head[1]+s.ys[a[0]]-(a[0]>fr?scroll.scrollTop:0),W=scroll.clientWidth,H=scroll.clientHeight,w=s.xs[a[3]+1]-s.xs[a[1]],h=s.ys[a[2]+1]-s.ys[a[0]];
  const {el}=full,left=v.head[0]+(a[1]>fc?s.xs[fc+1]:0),top=v.head[1]+(a[0]>fr?s.ys[fr+1]:0);
  el.hidden=x+w<=left||y+h<=top||x>=W||y>=H;if(el.hidden)return;
  Object.assign(el.style,{minWidth:Math.min(w+1,W-left)+'px',minHeight:Math.min(h+1,H*.5)+'px',maxWidth:Math.min(W-left-8,Math.max(w+1,460))+'px',maxHeight:Math.round(H*.55)+'px',width:'max-content',left:'0px',top:'0px'});
  if(!el.isConnected)scroll.after(el);
  el.style.left=clamp(x-1,left-1,Math.max(left-1,W-el.offsetWidth-4))+'px';el.style.top=clamp(y-1,top-1,Math.max(top-1,H-el.offsetHeight-4))+'px';
  if(full.fresh){full.fresh=false;const m=el.querySelector('mark.here');if(m)el.scrollTop=m.offsetTop-el.clientHeight*.4}
 }
 const saidCell=(r,c)=>{const x=v.now.cell(r,c);return x&&says(x)?lettersOf(c)+r+', '+(x[4]||'')+wordsOf(x):t('{cell}, empty',{cell:lettersOf(c)+r})};
 function choose1(r,c,more){
  const s=v.now;r=clamp(r,1,s.count);c=clamp(c,1,s.columns);v.pick=more&&v.pick?[v.pick[0],v.pick[1],r,c]:[r,c,r,c];chosen();said.textContent=saidCell(r,c);
 }
 // The cell under a point of the window.
 function hitAt(x,y){
  const s=v.now,b=scroll.getBoundingClientRect(),[hx,hy]=v.head;x-=b.left;y-=b.top;if(x<hx||y<hy||x>scroll.clientWidth||y>scroll.clientHeight)return null;
  x-=hx;y-=hy;const [r,c]=v.fixed;if(x>=s.xs[c+1])x+=scroll.scrollLeft;if(y>=s.ys[r+1])y+=scroll.scrollTop;
  return [s.at(s.ys,y),s.at(s.xs,x)];
 }
 let drag=null;
 scroll.addEventListener('pointerdown',ev=>{
  if(v.level!=='live'||ev.button||!v.now||v.now.plain)return;
  // The words of a text box are chosen as words anywhere.
  if(ev.target.closest?.('.fvOnCells')){v.pick=null;return chosen()}
  const at=hitAt(ev.clientX,ev.clientY);if(!at)return;
  drag=ev.pointerId;choose1(...at,ev.shiftKey);scroll.setPointerCapture?.(ev.pointerId);
 });
 scroll.addEventListener('pointermove',ev=>{if(drag!==ev.pointerId)return;const at=hitAt(ev.clientX,ev.clientY);if(at&&v.pick&&(at[0]!==v.pick[2]||at[1]!==v.pick[3])){v.pick=[v.pick[0],v.pick[1],...at];chosen()}});
 for(const end of ['pointerup','pointercancel'])scroll.addEventListener(end,()=>{drag=null});
 function step1(ev){
  const by={ArrowUp:[-1,0],ArrowDown:[1,0],ArrowLeft:[0,-1],ArrowRight:[0,1]}[ev.key],s=v.now;if(!by||!v.pick||!s)return false;
  let r=v.pick[2],c=v.pick[3];const j=ev.shiftKey?null:s.join(r,c);if(j){if(by[0]>0)r=j[1];if(by[1]>0)c=j[3];if(by[0]<0)r=j[0];if(by[1]<0)c=j[2]}
  choose1(by[0]?nextShown(s.ys,r,by[0]):r,by[1]?nextShown(s.xs,c,by[1]):c,ev.shiftKey);show1(v.pick[2],v.pick[3]);return true;
 }
 // As text, with a tab between the cells: what other programs take over as cells again.
 function text(){
  const s=v.now,a=area();if(!a)return '';const rows=[];
  for(let r=a[0];r<=Math.min(a[2],s.last[0]);r++){
   if(s.ys[r]===s.ys[r+1])continue;const row=[];
   for(let c=a[1];c<=Math.min(a[3],Math.max(s.last[1],a[1]));c++){if(s.xs[c]===s.xs[c+1])continue;const x=s.cell(r,c),t=x&&says(x)?((x[4]||'')+wordsOf(x)).trim():'';row.push(/[\t\n"]/.test(t)?'"'+t.replace(/"/g,'""')+'"':t)}
   rows.push(row.join('\t'));if(rows.length>200000)break;
  }
  return rows.join('\n');
 }
 root.addEventListener('copy',ev=>{if(ev.target.tagName==='INPUT'||!v.pick)return;const t=text();if(t){ev.preventDefault();ev.clipboardData.setData('text/plain',t)}});

 // ---- places
 // Moves only as far as needed for the cell to be seen whole, or puts it a third from the top.
 function show1(r,c,third){
  const s=v.now,[fr,fc]=v.fixed,j=s.join(r,c),R=j?Math.min(j[1],s.count):r,C=j?Math.min(j[3],s.columns):c;if(j){r=j[0];c=j[2]}
  bring(s.xs[c],s.ys[r],s.xs[C+1]-s.xs[c],s.ys[R+1]-s.ys[r],r>fr,c>fc,third);
 }
 function bring(x,y,w,h,down,across,third){
  const s=v.now,[fr,fc]=v.fixed,W=scroll.clientWidth-v.head[0]-s.xs[fc+1],H=scroll.clientHeight-v.head[1]-s.ys[fr+1];
  x-=s.xs[fc+1];y-=s.ys[fr+1];w=Math.min(w,W*.8);h=Math.min(h,H*.8);
  if(down&&y>=0){const top=scroll.scrollTop;if(third&&(y<top||y+h>top+H-60))scroll.scrollTop=y-H*.3;else if(y<top)scroll.scrollTop=y;else if(y+h>top+H)scroll.scrollTop=y+h-H}
  if(across&&x>=0){const left=scroll.scrollLeft;if(x<left||x+w>left+W)scroll.scrollLeft=x+w<=W?0:third?x-W*.3:x<left?x:x+w-W}
  paint();
 }
 function place(){
  const s=v.now,[r,c]=v.fixed;const y=s.at(s.ys,scroll.scrollTop+s.ys[r+1]),x=s.at(s.xs,scroll.scrollLeft+s.xs[c+1]),h=s.ys[y+1]-s.ys[y];
  return PLACE.at({page:s.n+1,line:y,column:x},h?(scroll.scrollTop+s.ys[r+1]-s.ys[y])/h:0,v.zoom===1?0:v.zoom);
 }
 function put1(to){
  const s=v.now,[r,c]=v.fixed,y=clamp(to.line,1,s.count),x=clamp(to.column,1,s.columns);
  scroll.scrollTop=y>r?s.ys[y]-s.ys[r+1]+to.top*(s.ys[y+1]-s.ys[y]):0;scroll.scrollLeft=x>c?s.xs[x]-s.xs[c+1]:0;paint();
 }
 // Another sheet; each keeps the place it was left at.
 function turn(n,to){
  const s=v.sheets[n];if(!s)return;if(v.now&&v.now!==s){v.now.here=place();v.pick=null}
  const again=v.now!==s;v.now=s;if(again||!v.panes.length)lay();
  scroll.setAttribute('aria-label',[file.name||t('File'),s.about.name].filter(Boolean).join(', '));
  if(to)put1(to);else if(again){scroll.scrollTop=scroll.scrollLeft=0;if(s.here)put1(s.here)}
  marked();paint();if(again)v.pair?.moved();
 }
 const shut=n=>v.sheets[n].about.hidden;
 function marked(){for(const b of tabs.children){const on=+b.dataset.n===v.now?.n;b.setAttribute('aria-selected',on);b.tabIndex=on?0:-1;if(on){b.hidden=false;b.scrollIntoView?.({block:'nearest',inline:'nearest'})}}}
 function names(){
  tabs.replaceChildren(...v.sheets.map(s=>{
   const b=make('button','fvTab'+(s.about.notes?' fvOther':''),s.about.name);b.type='button';b.dataset.n=s.n;b.setAttribute('role','tab');b.hidden=s.about.hidden;
   if(s.about.hidden)b.dataset.tip=t('Hidden in the file');if(s.about.notes)b.dataset.tip=t('Comments and headers of this file');
   if(s.about.tab!=null)b.style.setProperty('--tab',colour(s.about.tab));
   b.onclick=()=>{use();jump(()=>turn(s.n));counter()};return b;
  }));
  // A list of values is one sheet that has no name.
  tabs.hidden=v.level!=='live'||!v.sheets.some(s=>s.about.name);root.classList.toggle('fvTabbed',!tabs.hidden);marked();
 }
 tabs.addEventListener('keydown',ev=>{const by={ArrowLeft:-1,ArrowRight:1}[ev.key];if(!by)return;ev.preventDefault();ev.stopPropagation();beside(by);[...tabs.children].find(b=>+b.dataset.n===v.now.n)?.focus()});
 function beside(by){let n=v.now.n+by;while(v.sheets[n]&&shut(n))n+=by;if(v.sheets[n]){jump(()=>turn(n));counter()}}

 // ---- matches
 function look(s,r,cells){
  // The whole row first: few rows of a long table hold a word, and asking each cell takes long.
  if(!v.re)return;v.re.lastIndex=0;if(!v.re.test(cells.filter(says).map(wordsOf).join('\n')))return;
  for(const c of cells)if(says(c)&&v.hits.length<MATCHES)for(const span of found(wordsOf(c),v.re)){const h={s:s.n,r,c:c[0],span},key=s.n+':'+r+':'+c[0];v.hits.push(h);const l=v.places.get(key);if(l)l.push(h);else v.places.set(key,[h])}
 }
 // What comes once the table stands is looked through beside it, a little at a time: its marks come as they are found.
 function looks(){
  clearTimeout(v.looking);const until=performance.now()+LOOK,n=v.hits.length;let from=0,i=0;
  while(i<v.rows.length&&(!i||performance.now()<until)){const [s,r,cells]=v.rows[i++],had=v.hits.length;look(s,r,cells);if(v.hits.length>had&&s===v.now)from||=r}
  v.rows.splice(0,i);if(v.hits.length>n){more1(from);counter()}
  if(v.rows.length)v.looking=setTimeout(function go(){if(FileView.busy())v.looking=setTimeout(go,60);else looks()},0);
  else if(v.after){const data=v.after;v.after=null;receive(data)}
 }
 // The same for the words of what lies on the cells, in the row and column it begins in.
 function lookOn(n,text){
  const at=v.re&&thing(n);if(!at)return;const own=[];
  for(const span of found(text,v.re))if(v.hits.length<MATCHES){const h={s:at[0].n,r:at[1][1],c:at[1][3],n,span};v.hits.push(h);own.push(h)}
  if(own.length)v.places.set('on:'+n,own);
 }
 const order=()=>v.hits.sort((a,b)=>a.s-b.s||a.r-b.r||a.c-b.c||(a.n||0)-(b.n||0)||a.span[0]-b.span[0]);
 function again(){v.rows=[];v.marked++;v.hits=[];v.places.clear();v.at=-1;for(const s of v.sheets)for(const r of s.numbers)look(s,r,s.rows.get(r));for(const [n,text] of v.said)lookOn(n,text);order()}
 function choose(k,move=true){
  const h=v.hits[k];v.at=k;v.marked++;if(!h)return counter();
  if(!h.n)reveal(h.s,h.r,h.c);if(v.now.n!==h.s)turn(h.s);v.pick=h.n?null:[h.r,h.c,h.r,h.c];
  for(const t of v.tiles.values())t.remove();v.tiles.clear();for(const p of v.panes)tidy(p,new Set());
  chosen();
  if(h.n&&move){v.owed=h;bring(...where(v.now,thing(h.n)[1]),true,true,true)}else if(move)show1(h.r,h.c,true);else paint();
  said.textContent=h.n?v.said.get(h.n).trim().slice(0,300):saidCell(h.r,h.c);counter();
 }
 // What the file hides is shown when the search found something there, and named as such.
 function reveal(n,r,c){
  const s=v.sheets[n],before=s.open.size;
  if(s.stretch(s.about.high,r)?.[2]===0)s.open.add(r);if(s.stretch(s.about.wide,c)?.[2]===0)s.open.add(-c);
  if(s.open.size>before&&v.now===s)lay();
 }
 // The row the search found, by its words: of the lines it tells, the one with the most of the
 // searched words. Many rows of a list begin alike, so it is the row whose cells say most of that
 // line; one that says all of it is taken at once. Then the cell with the match.
 function seek(s,r,cells,all){
  if(v.goal||!v.want.length)return;const hit=cells.filter(c=>says(c)&&v.places.has(s.n+':'+r+':'+c[0]));if(!hit.length&&!all)return;
  // Numbers are written in more than one way: only words count.
  const line=v.want[0],full=worded(line).length,has=new Map();let own=0,rest=false;
  for(const c of cells)if(says(c)){
   const t=letters((c[4]||'')+wordsOf(c));if(!t)continue;
   const n=t.includes(v.want.core)?full:line.includes(t)?worded(t).length:0;has.set(c,n);own+=n;if(!n&&worded(t))rest=true;
  }
  if(!own)return;const most=list=>list.reduce((a,c)=>(has.get(c)||0)>(has.get(a)||0)?c:a,list[0]),goal=[s.n,r,(hit.length?most(hit):cells.find(says))[0]];
  if(!rest&&own>=full*.6)v.goal=goal;else if(own>(v.like?.own||0))v.like={own,goal};
 }
 // Another line to find, also among the rows that are here already.
 function aim(lines){
  v.want=wanted(lines,v.re);v.goal=v.like=null;for(const [n,text] of v.said)seekOn(n,text);for(const s of v.sheets)for(const r of s.numbers)seek(s,r,s.rows.get(r));
 }
 // With all rows here: the row most like it, one without a match only where no cell has any.
 function sought(){
  if(!v.goal&&!v.like&&v.want.length&&!v.hits.some(h=>!h.n))for(const s of v.sheets)for(const r of s.numbers)seek(s,r,s.rows.get(r),true);
  v.goal||=v.like?.goal||null;
 }
 function seekOn(n,text){
  const hit=v.places.get('on:'+n)?.[0];if(hit&&!v.goal&&v.want.length&&letters(text).includes(v.want[0].slice(0,60)))v.goal=[hit.s,hit.r,hit.c,n];
 }
 const isGoal=(h,g)=>h.s===g[0]&&h.r===g[1]&&h.c===g[2]&&(h.n||0)===(g[3]||0);
 function land(){
  if(v.landed||!v.book)return;if(file.cover)return FileView.busy()?void calm(land):cover();
  if(v.back){
   const s=v.sheets[v.back.page-1];if(!v.done&&(!s||(s.numbers.at(-1)||0)<Math.min(v.back.line+60,s.last[0])))return;
   v.zoom=v.back.zoom||1;v.landed=s&&s.last[0]+SPARE[0]>=v.back.line?'exact':'near';v.now=null;turn(s?s.n:v.book.first,v.back);
  }else{
   if(!v.goal&&!v.done&&(v.want.length||!v.hits.length))return;
   v.landed='exact';const g=v.goal;let k=-1;
   if(g)k=v.hits.findIndex(h=>isGoal(h,g));else if(v.hits.length&&!v.want.length)k=0;else if(v.hits.length)k=0;
   // What is chosen at once is built once, with its mark.
   v.quiet=k>=0;turn(g?g[0]:k>=0?v.hits[k].s:v.book.first);v.quiet=false;
   if(k>=0)choose(k);else if(g){reveal(...g);v.pick=[g[1],g[2],g[1],g[2]];chosen();show1(g[1],g[2],true)}
  }
  note.hidden=true;v.ready=true;names();say('ready',{pages:null,landed:v.landed});counter();
 }

 // Only its upper left, small: of the sheet the search found or of the first one, as soon as its
 // rows are here. What lies on them comes after all rows and is waited for.
 function cover(){
  const s=v.sheets.find(s=>s.about.name&&s.about.name===file.at?.sheet)||v.sheets[v.book.first],last=s?.numbers.at(-1)||0;
  if(v.now||!s||!v.done&&!last)return;s.crowd=SMALL;
  // As wide as its columns need: a narrow sheet is shown larger than a wide one.
  s.lay(1,[COVERED[1],COVERED[1]]);const wide=s.plain?SHOWN:Math.round(clamp(s.xs[Math.min(s.last[1],s.columns)+1]+30,...COVERED)),high=wide*(s.plain?.7:file.cover);
  if(!v.done&&last<s.at(s.ys,high)&&last<s.last[0])return;
  // Not laid out before its fonts are there.
  Object.assign(host.style,{width:wide+'px',height:high+'px'});space.style.display='none';say('laid');turn(s.n);
 }
 // It is given away as it stands: letting the file go would clear it.
 const stood=late=>{
  v.late||=late;if(!v.now||v.jobs.length||!v.tiles.size&&!v.laid.size)return;
  if(v.built>WORDS)return say('failed');
  if(!v.shown){
   if(v.shown==null){v.shown=false;fonts1(space,()=>calm(()=>{space.style.display='';v.shown=true;stood()}))}
   return;
  }
  if(!v.late&&[...v.laid.values()].some(el=>!el.children.length))return;const own=space.cloneNode(false);own.append(...space.childNodes);v.tiles.clear();v.laid.clear();say('stands',own)};

 // ---- beside another file: its cells, and which of them are different there
 // One mark for each row of such a stretch. Joined cells are one place, a hidden row has none.
 function differing(pane,r1,r2,c1,c2){
  const s=v.now,own=v.others?.get(s.n),out=[];if(!own)return out;
  for(const d of own){
   if(d.r2<r1||d.r1>r2||d.c2<c1||d.c1>c2)continue;
   for(let r=Math.max(r1,d.r1);r<=Math.min(r2,d.r2);r++){
    const j=d.c1===d.c2?s.join(r,d.c1):null;if(j&&(r!==Math.max(r1,j[0])||d.c1!==j[2]))continue;
    const from=s.xs[Math.max(c1,d.c1)],to=s.xs[Math.min(d.c2>=s.last[1]?Math.max(d.c2,s.last[1]):d.c2,j?s.columns:c2,j?j[3]:Infinity)+1],top=s.ys[r],low=s.ys[(j?Math.min(j[1],s.count):r)+1];if(to<=from||low<=top)continue;
    const n=differs(d,v.now1,'i');Object.assign(n.style,{left:from+pane.dx+'px',top:top+pane.dy+'px',width:to-from-1+'px',height:(d.kind==='absent'?0:low-top-1)+'px'});out.push(n);
   }
  }
  return out;
 }
 const alone=s=>({name:s.about.name,notes:!!s.about.notes,rows:s.rows,numbers:s.numbers,last:s.last,gap:s.about.gap?.[0]});
 function tells(){v.pair?.said(v.failed?{kind:file.kind,parts:[]}:v.done&&v.landed?{kind:file.kind,cut:v.cut,sheets:v.sheets.map(alone),value:c=>(c[4]||'')+wordsOf(c)}:null)}
 function other1(list){
  const had=v.others;v.now1=0;v.others=null;if(list?.length){v.others=new Map();for(const d of list){const own=v.others.get(d.sheet);if(own)own.push(d);else v.others.set(d.sheet,[d])}}
  if((had||v.others)&&v.now)redo();
 }
 const steady=(s,r,down)=>{scroll.scrollTop=s.ys[r]-s.ys[v.fixed[0]+1]-Math.max(0,down-v.head[1]-s.ys[v.fixed[0]+1]);paint()};
 function bring1(n,down){
  v.now1=n;nowOf(space,n);if(!v.now||!v.others)return null;let d=null;for(const own of v.others.values())d||=own.find(d=>d.n===n);if(!d)return null;
  if(v.now.n!==d.sheet)turn(d.sheet);const s=v.now,r=clamp(d.r1,1,s.count);reveal(d.sheet,r,d.c1);v.pick=null;chosen();
  if(d.c1>v.fixed[1]&&d.c2-d.c1<s.last[1]-1)bring(s.xs[d.c1],s.ys[r],s.xs[d.c2+1]-s.xs[d.c1],s.ys[r+1]-s.ys[r],false,true,true);else if(d.c1===1){scroll.scrollLeft=0}
  if(r>v.fixed[0])steady(s,r,down);else{scroll.scrollTop=0;paint()}
  return v.head[1]+s.ys[r]-(r>v.fixed[0]?scroll.scrollTop:0);
 }
 function spot(down){
  const s=v.now;if(!s||!v.landed)return null;const top=s.ys[v.fixed[0]+1],y=scroll.scrollTop+top+Math.max(0,down-v.head[1]-top),r=s.at(s.ys,y);
  return {sheet:s.n,r,c:s.at(s.xs,scroll.scrollLeft+s.xs[v.fixed[1]+1]),share:clamp((y-s.ys[r])/((s.ys[r+1]-s.ys[r])||1),0,1)};
 }
 function stand(to,down){
  if(!v.now||!v.landed||!v.sheets[to.sheet])return;if(v.now.n!==to.sheet)turn(to.sheet);const s=v.now,r=clamp(to.r,1,s.count),top=s.ys[v.fixed[0]+1];
  scroll.scrollTop=s.ys[r]+to.share*(s.ys[r+1]-s.ys[r])-top-Math.max(0,down-v.head[1]-top);if(to.c)scroll.scrollLeft=to.c>v.fixed[1]+1?s.xs[clamp(to.c,1,s.columns)]-s.xs[v.fixed[1]+1]:0;
 }

 // ---- size
 function zoom(how,x,down){
  const s=v.now;if(!s)return;const [r,c]=v.fixed,X=(x??v.head[0]+s.xs[c+1])-v.head[0]-s.xs[c+1],Y=(down??v.head[1]+s.ys[r+1])-v.head[1]-s.ys[r+1];
  // What lies under the pointer, or at the upper left corner, stays where it is.
  const px=scroll.scrollLeft+s.xs[c+1]+Math.max(0,X),py=scroll.scrollTop+s.ys[r+1]+Math.max(0,Y),cx=s.at(s.xs,px),cy=s.at(s.ys,py),part=(l,n,p)=>(p-l[n])/((l[n+1]-l[n])||1),ax=part(s.xs,cx,px),ay=part(s.ys,cy,py);
  v.zoom=how==='fit'?1:PLACE.nearer(v.zoom,how,1.1);if(Math.abs(v.zoom-1)<.02)v.zoom=1;lay();
  const [r2,c2]=v.fixed;scroll.scrollLeft=s.xs[cx]+ax*(s.xs[cx+1]-s.xs[cx])-s.xs[c2+1]-Math.max(0,X);scroll.scrollTop=s.ys[cy]+ay*(s.ys[cy+1]-s.ys[cy])-s.ys[r2+1]-Math.max(0,Y);paint();moved();
 }

 let wide=0,high=0;
 let soon=0;scroll.addEventListener('scroll',()=>{if(!soon)soon=requestAnimationFrame(()=>{soon=0;if(!v.closed)paint()});moved();v.pair?.moved()},{passive:true});
 const watch=new ResizeObserver(()=>{const w=scroll.clientWidth,h=scroll.clientHeight;if(v.closed||!v.landed||!w||!v.now||w===wide&&h===high)return;const here=wide?v.here:null;wide=w;high=h;lay();if(here&&here.page===v.now.n+1)put1(here);else paint()});
 watch.observe(scroll);
 // The keys that move from cell to cell and from sheet to sheet.
 function keys(ev){
  if(v.level!=='live'||ev.isComposing||ev.target.tagName==='INPUT'||!v.now)return;const mod=ev.ctrlKey||ev.metaKey;let mine=true;
  if(mod&&(ev.key==='PageDown'||ev.key==='PageUp'))beside(ev.key==='PageDown'?1:-1);
  else if(mod&&ev.key==='Home'){scroll.scrollTop=scroll.scrollLeft=0;if(v.pick)choose1(1,1);paint()}
  else if(!mod&&!ev.altKey&&ev.target===scroll&&step1(ev));
  else mine=false;
  if(mine){use();ev.preventDefault();ev.stopImmediatePropagation()}
 }
 function redo(){for(const t of v.tiles.values())t.remove();v.tiles.clear();for(const p of v.panes)tidy(p,new Set());paint()}
 function counter(){bar.hidden=v.level!=='live'||!v.now;show({page:v.left?t('Not everything on this sheet is shown'):v.done&&v.cut&&!v.told?v.sheets.some(s=>s.about.gap)?t('Only a part is shown'):t('Only the beginning is shown'):'',any:!!v.re&&(v.hits.length||v.done&&(file.at||field.value)),...counted()})}

 function receive(data){
  if(v.only&&['opened','sheet','beside','words','failed'].includes(data.op)){
   // What the cells say is known already.
   if(data.op==='beside'){v.only=false;things()}else if(data.op==='words'||data.op==='failed'){unlink();v.gone=true}
  }else if(data.op==='opened'){
   limits(root,data.limits);v.cut=data.cut;v.told=!!data.limits?.cut;v.book=data.book;
   const book=v.book;v.sheets=book.sheets.map((about,n)=>new Sheet(about,book,n));v.others=null;v.now1=0;tells();v.said.clear();v.hits=[];v.places.clear();
  }else if(data.op==='sheet'){
   let from=0;
   for(const [n,r,cells] of data.rows){const s=v.sheets[n];s.add(r,cells);if(v.landed)v.rows.push([s,r,cells]);else{look(s,r,cells);seek(s,r,cells)}if(s===v.now)from||=r}
   more1(from);if(v.rows.length)looks();land();
  }else if(data.op==='beside'){
   if(v.rows.length)return void(v.after=data);
   for(const [n,text] of data.on||[]){v.said.set(n,text);lookOn(n,text);seekOn(n,text)}
   v.marked++;
   if(data.lines.length){
    const n=v.sheets.length,book=v.book,plain=book.looks.push({size:105,wrap:true,family:'Inter,sans-serif',down:1})-1;
    const s=new Sheet({name:t('Comments and more'),hidden:false,notes:true,tab:null,width:680,height:24,wide:[],high:[],fixed:[0,0],joined:[],lines:false,right:false,rows:data.lines.length,columns:1},book,n);
    v.sheets.push(s);data.lines.forEach((t,i)=>{const cells=[[1,plain,'t',t]];s.add(i+1,cells);look(s,i+1,cells);seek(s,i+1,cells)});if(v.ready)names();
   }
   finish();
  }else if(data.op==='thing'){
   // A picture that is here already is not sent again, and one that was let go is asked for anew.
   const {page:n,asked,slide,pictures={}}=data,names=Object.keys(pictures).map(k=>[k,k+':'+(pictures[k].again||pictures[k].asked)]);
   v.fresh.delete(n);if(names.some(([k,name])=>pictures[k].again&&!v.shared.has(name))){v.fresh.add(n);v.wanted.clear();return soon1()}
   let letters=0,dots=0,key=n;
   for(const [k,name] of names){
    if(!pictures[k].again)letters+=pictures[k].png.length;
    if(!v.shared.has(name))v.shared.set(name,Object.assign(pictures[k],{name}));
    const p=pictures[k]=v.shared.get(name);key=name;dots+=Math.min(asked,p.wide)**2*p.high/p.wide;
   }
   const own=slide||lost(n),mass=FileView.kit.mass(own,LOAD);v.costs.set(n,mass);v.burdens.delete(n);
   v.dots.set(n,[key,dots]);v.drawn.set(n,{n,width:asked,own:[],pictures,slide:own,mass,heavy:mass+letters/LETTERS});
   if(v.now)soon1();
  }else if(data.op==='words')file.cover?say('failed'):instead?.();
  else return false;
 }
 // More rows came for the sheet in sight, `from` this one on. All above them stays as it stands.
 // They come in many parts: what is in sight is built again once for those that came meanwhile.
 function more1(from){
  if(!v.now||!v.landed||!from)return;v.grew=Math.min(v.grew||from,from);holds();
  if(!v.grows)v.grows=setTimeout(function go(){v.grows=0;if(v.closed||!v.grew)return;if(FileView.busy())return void(v.grows=setTimeout(go,60));const n=v.grew;v.grew=0;grown(n)},0);
 }
 function grown(from){
  const s=v.now;if(!s)return;const first=Math.floor((from-1)/ROWS),fixed=v.fixed[0];
  if(s.free){s.lay(s.z,v.room,s.small);space.style.gridTemplateRows=v.head[1]+s.ys[fixed+1]+'px '+(s.ys.at(-1)-s.ys[fixed+1])+'px';for(const p of v.panes)if(!p.top)p.r2=s.count}
  for(const [key,t] of v.tiles)if(!/[cx]/.test(key)&&+key.split(/:r?/)[1]>=first&&(s.free||!key.includes('r'))){t.remove();v.tiles.delete(key)}
  for(const p of v.panes)for(const [j,el] of p.joined)if(j[1]>=from){el?.remove();p.joined.delete(j)}
  paint();counter();
 }
 function finish(){const h=v.hits[v.at];order();if(h)v.at=v.hits.indexOf(h);v.done=true;if(!v.sheets.some(s=>s.about.things?.length))unlink();
  if(!v.landed)sought();
  land();counter();if(v.now)things();tells()}
 function start(){
  v.back=PLACE.kept(v.last,file.state);v.want=wanted(file.lines||file.at?.lines,v.re);
  Object.assign(v,{landed:null,goal:null,like:null,done:false,failed:false,only:false,gone:false,wanted:new Set()});v.drawn.clear();v.costs.clear();v.burdens.clear();v.dots.clear();v.fresh.clear();v.shared.clear();tells();
  // Of a list that is too long, the part around this line comes.
  const line=(v.back||file.at)?.line;link({...quietly(),...(file.cover?{part:true}:LISTS.includes(file.kind)&&Number.isInteger(line)&&line>=1?{line}:{})},true);
 }
 // A line of a list that did not come: then the part around it is fetched.
 function away(line){
  const about=v.sheets[0]?.about,[a,b]=about?.gap||[0,0];
  return LISTS.includes(file.kind)&&v.done&&v.cut&&Number.isInteger(line)&&(line>=a&&line<=b||line>about.rows);
 }
 function empty(){v.held?.();v.held=null;v.making.clear();clearTimeout(v.looking);v.rows=[];v.after=null;v.last=v.now&&v.landed?place():v.last;for(const t of v.tiles.values())t.remove();v.tiles.clear();idle();clearTimeout(v.rest);clearTimeout(v.grows);v.grows=v.grew=0;for(const stop of v.meets)stop();v.meets.clear();v.stage?.remove();space.replaceChildren();Object.assign(v,{others:null,now1:0,rest:0,spent:0,owes:false,left:false,fitting:false,book:null,sheets:[],now:null,panes:[],hits:[],at:-1,here:null,pick:null});v.places.clear();v.drawn.clear();v.shared.clear();v.lent=null;root.querySelector('.fvLent')?.remove();v.laid.clear();tabs.hidden=true;bar.hidden=true;note.hidden=true}
 return begin({
  go(to){
   if(!v.landed){if(sound(to))v.back=to;else if(to?.lines)aim(to.lines);return}
   if(away(to?.line)){unlink();empty();v.last=null;file.state=sound(to)?to:null;if(!file.state){file.at=to;file.lines=null}return start()}
   if(sound(to)){const z=to.zoom||1,s=v.sheets[to.page-1];if(!s)return;if(z!==v.zoom){v.zoom=z;if(v.now===s)lay();else v.panes=[]}turn(s.n,to)}
   else{aim(to?.lines);sought();const g=v.goal;if(!g)return;const k=v.hits.findIndex(h=>isGoal(h,g));if(k>=0)choose(k);else{reveal(...g);turn(g[0]);v.pick=[g[1],g[2],g[1],g[2]];chosen();show1(g[1],g[2],true)}}
  },
  bring:bring1,spot,stand,
  late:()=>stood(true),
 });
};
// The first cells of a workbook or list, small and still, `file.wide` points wide: for the row of a
// result. `ready` says that they stand and how high they are, `failed` whether asking again may help.
FileView.kit.sheetCover=function(host,file,on={}){
 const wide=file.wide||160,high=file.high||Math.max(wide,140),inner=make('div'),say=teller(on);let done=false,late=0,view=null;
 const release=()=>{clearTimeout(late);view?.close();inner.remove()};
 const failed=later=>{if(done)return;done=true;release();say('failed',{later})};
 host.replaceChildren(inner);
 view=FileView.kit.sheet(inner,{...file,words:[],lines:null,state:null,level:'still',cover:high/wide},{failed:why=>failed(!!why),trouble:()=>failed(true),
  // What lies on the cells is not waited for longer than this.
  laid(){late=setTimeout(()=>view.late(),2500)},
  stands(book){
   if(done)return;done=true;
   const w=parseFloat(inner.style.width),h=parseFloat(inner.style.height),s=wide/w,tall=Math.round(h*s),box=make('div','fvPage fvSheets fvCover');
   for(const n of book.querySelectorAll('.fvCell,.fvHead'))if(parseFloat(n.style.left)>w||parseFloat(n.style.top)>h)n.remove();
   book.style.transform='scale('+s+')';Object.assign(box.style,{width:wide+'px',height:tall+'px'});box.append(book);
   release();host.replaceChildren(box);say('ready',{page:1,high:tall});
  }});
 return {close(){done=true;release();host.replaceChildren()}};
};
}
