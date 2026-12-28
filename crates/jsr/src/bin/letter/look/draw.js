'use strict';
// The hand that draws: pen, highlighter, typed text, eraser, and moving what is drawn, on the pages of files and on the
// ground of the Space. It does nothing else with what is drawn. How it looks is look/ink.js, what a stroke was meant to be
// look/shapes.js, and what is kept look/strokes.js. All places here are those of the window. Owner: drawing.
window.Draw=(()=>{
 const {S,files}=Shelf,{dist,long,bounds,even,away,trace,meant,regular,settle,thin,outline,path}=Shapes;
 // Held still so long, a stroke becomes the shape it was meant to be. The bar comes where Draw was pressed: within TWICE the
 // second press of a double click is not meant for what stands there now. Strokes written within WORD of each other are one word.
 const HOLD=430,TWICE=500,TELL=90,WORD=1300,TURN=170,SAMPLES=24,MOSTLY=14,POINTS=1500,NEAR=9,KINDS=['pdf','picture','pptx'];
 const TOOLS={pen:'pen',marker:'marker',text:'letters',rubber:'rubber',move:'hand'},COLOURS=[[t('Black'),t('Blue'),t('Red'),t('Green')],[t('Yellow'),t('Blue'),t('Pink'),t('Green')]];
 // On a page 480 wide, or on the ground as it is.
 const SIZE={pen:[2.6,6],marker:[17,30],text:[17,26]},REACH={pen:[1,24],marker:[6,80]},LETTERS=[9,400];
 let on=false,since=0,tool='pen',ink=2,mark=0,thick=0,hidden=false,chosen=null,edit=null,act=null,penned=false,took=false,told=null,last={t:0};
 const fingers=new Map();
 const shell=()=>$('canvasShell'),over=()=>$('drawOver'),box=()=>$('drawSel'),find=(s,from=$('drawBar'))=>from.querySelector(s);

 // ---- places: a ground is {space}, a page {f,page,way}, and both copies of a page, on its card and opened, have the same drawings
 const same=(a,b)=>!!a&&!!b&&a.space===b.space&&a.f===b.f&&a.page===b.page;
 const can=f=>!!f&&!f.excerpt&&!f.mail&&KINDS.includes(f.type)&&Shelf.open(f);
 function place(at){
  if(!at.f){const g=Surface.ground();return at.space===S.current?{x:g.x,y:g.y,k:g.z/10,unit:10,turn:0,ground:true}:null}
  const b=at.way==='view'?at.f.v?.sheet?.(at.page):Surface.sheet(at.f.handle);if(!b?.w||b.page!==at.page)return null;
  const W=Ink.PAGE,H=W*b.ratio,odd=b.turn%2,w=odd?H:W,h=odd?W:H;return {...b,W,H,k:b.w/w,unit:Math.min(w,.75*h)/480};
 }
 // From the window onto the paper as it lies in the file, and back.
 function into(r,[x,y]){const u=(x-r.x)/r.k,v=(y-r.y)/r.k;return r.turn===1?[v,r.H-u]:r.turn===2?[r.W-u,r.H-v]:r.turn===3?[r.W-v,u]:[u,v]}
 function out(r,[x,y]){const [u,v]=r.turn===1?[r.H-y,x]:r.turn===2?[r.W-x,r.H-y]:r.turn===3?[y,r.W-x]:[x,y];return [u*r.k+r.x,v*r.k+r.y]}
 const inside=(b,[x,y])=>x>=b.left&&x<b.right&&y>=b.top&&y<b.bottom;
 // The opened file at a place, if one lies there.
 const opened=p=>S.shown.map(h=>files.get(h)).find(f=>f?.pane&&!f.pane.classList.contains('behind')&&inside(f.pane.getBoundingClientRect(),p));
 function under(p){
  const f=opened(p);
  if(f){const page=can(f)&&inside(f.body.getBoundingClientRect(),p)&&f.v?.under?.(...p);return page?{f,page,way:'view'}:null}
  const c=Surface.under(...p),card=c?.page&&files.get(c.handle);
  return can(card)?{f:card,page:c.page,way:'card'}:{space:S.current};
 }
 // A stroke belongs to the page most of it lies on. One begun on the ground never goes into the file that lies over it.
 function belongs(P,view){
  const all=[];
  for(const p of even(P,SAMPLES)){const at=under(p);if(!at||(at.way==='view')!==!!view)continue;const had=all.find(one=>same(one.at,at));if(had)had.n++;else all.push({at,n:1})}
  const best=all.filter(one=>one.at.f).sort((a,b)=>b.n-a.n)[0];
  return view?best?.at||null:best?.n>MOSTLY?best.at:{space:S.current};
 }
 const wideOf=(what,r)=>SIZE[what][thick]*r.unit;

 // ---- touching what is drawn
 function hit(at,p,far=NEAR){const r=at&&place(at);if(!r)return null;const q=into(r,p);return Strokes.list(at).findLast(one=>Ink.touches(one,q,far/r.k))||null}
 // Below the hand: what is on the page, else what lies on the ground over it.
 const touched=(p,far)=>{for(const at of [under(p),opened(p)?null:{space:S.current}]){const one=at&&hit(at,p,far);if(one)return {at,one}}return null};
 const mates=(at,one)=>Strokes.list(at).filter(o=>o===one||one.word&&o.word===one.word).map(o=>o.id);
 const picked=()=>chosen?Strokes.list(chosen.at).filter(one=>chosen.ids.includes(one.id)):[];
 // How far some of them reach, as the page lies now.
 function reach(r,some){return bounds(some.flatMap(one=>{const b=Ink.box(one);return [[b.x,b.y],[b.x+b.w,b.y+b.h]].map(q=>out(r,q))}))}

 // ---- what follows the page: the frame around what is chosen, and the field that is typed in
 let until=0,frame=0;
 function follow(){if(!on)return;until=performance.now()+400;frame||=requestAnimationFrame(step)}
 function step(now){frame=0;stand();if(now<until&&(chosen||edit))frame=requestAnimationFrame(step)}
 function stand(){
  if(edit)fit();
  const some=picked(),r=some.length&&place(chosen.at),b=box();if(chosen&&!some.length){chosen=null;paint()}
  b.hidden=!r||hidden||!!act?.lifts;if(b.hidden)return;
  const {x,y,w,h}=reach(r,some),low=y<110;Object.assign(b.style,{left:x-6+'px',top:y-6+'px',width:w+12+'px',height:h+12+'px'});b.classList.toggle('low',low);
 }
 function choose(at,ids){chosen=ids?.length?{at,ids}:null;stand();follow();paint()}
 function drop(){const {at,ids}=chosen;chosen=null;Strokes.change(at,ids,[]);stand();paint();shell().focus?.({preventScroll:true})}
 // Other colours or sizes for what is chosen.
 function dress(how){
  const r=place(chosen.at);if(!r)return;
  Strokes.change(chosen.at,[],picked().map(one=>how(one,r)));stand();paint();
 }

 // ---- a stroke while it is drawn
 const nib=light=>light?'marker':'pen';
 function begin(p,e){
  const f=opened(p),light=tool==='marker';let at=under(p);
  // Beside the pages it can begin, too: it counts where it comes over one.
  if(!at){const b=f.body.getBoundingClientRect(),page=f.v.under(b.left+b.width/2,p[1]);at=page?{f,page,way:'view'}:null}
  const r=at&&place(at);if(!r)return null;
  last=last.t&&performance.now()-last.t<WORD?last:{t:0};
  const now={at,view:!!f,r,light,ink:light?mark:ink,raw:[p],w:wideOf(nib(light),r)*r.k,still:p,straight:e.shiftKey,shape:null,draws:true,id:Strokes.next(),
   move:go,end:finish,cancel:drops,key(shift){if(shift&&!now.shape&&!now.straight&&clean()){now.shape=regular(now.shape);now.base=now.shape.pts;drawn()}}};
  over().className=(f||at.f?'asLight':'')+(light?' marking':'');
  act=now;watch();soon();return now;
 }
 function watch(){clearTimeout(act.timer);act.timer=setTimeout(()=>{if(act?.draws&&!act.shape&&!act.straight)clean()},HOLD)}
 function clear(){clearTimeout(act?.timer);clearTimeout(act?.due);act=null;$('drawLive').replaceChildren();over().className=''}
 function drops(){const n=act;clear();n.told?.(null)}
 // What would be kept if the window closed now, with the stroke still in the hand. A long one is told less often.
 function soon(){
  const n=act;if(n.due)return;
  n.due=setTimeout(()=>{
   if(act!==n)return;const t=performance.now();n.due=0;stick();const got=made(n,true);
   if(got&&!same(n.wished,got.at)){n.wished=got.at;n.wish=Strokes.wish(got.at)}
   n.told=Shelf.typing(n.wish);n.told(got&&got.acts.at(-1));n.rest=(performance.now()-t)*10;
  },Math.max(TELL,n.rest||0));
 }
 // The page may have moved under a held stroke: it stays on what it was drawn on.
 function stick(){
  const n=act,r=place(n.at),o=n.r;if(!r||r.x===o.x&&r.y===o.y&&r.k===o.k&&r.turn===o.turn)return;
  const go=q=>[...out(r,into(o,q)),...q.slice(2)],shape=s=>s&&{kind:s.kind,pts:s.pts.map(go)};
  Object.assign(n,{r,raw:n.raw.map(go),still:go(n.still),shape:shape(n.shape),base:n.base?.map(go),held:n.held&&go(n.held),morph:null,w:n.w*r.k/o.k});
 }
 // It becomes what it was meant to be, while it is still held.
 function clean(){
  const n=act,m=meant(n.raw.map(q=>q.slice(0,2)));if(!m)return false;
  Object.assign(n,{shape:m,base:m.pts,held:n.raw.at(-1),pulled:false});if(!Move.calm())n.morph={from:even(n.raw,64),to:meeting(n.raw,m),t:performance.now()};
  navigator.vibrate?.(8);turns();return true;
 }
 // The outline of the shape, begun and followed the way the hand went.
 function meeting(raw,{kind,pts}){
  const a=even(raw,64),b=even(trace(kind,pts),64);if(!['oval','rect','tri'].includes(kind))return b;
  let least=1/0,best=b;const ring=b.slice(0,63);
  for(const way of [ring,[...ring].reverse()])for(let i=0;i<63;i+=3){const c=[...way.slice(i),...way.slice(0,i)],off=c.reduce((s,q,j)=>s+dist(q,a[j]),0);if(off<least){least=off;best=[...c,c[0]]}}
  return best;
 }
 function turns(){
  if(!act?.morph){drawn();return}
  const {from,to,t}=act.morph,p=Math.min(1,(performance.now()-t)/TURN),e=1-(1-p)**3;if(p===1){act.morph=null;drawn();return}
  live('free',from.map((a,i)=>[0,1].map(k=>a[k]+(to[i][k]-a[k])*e)));requestAnimationFrame(turns);
 }
 function live(kind,pts){
  const {light,ink,w}=act,full=kind==='free'&&!light;
  $('drawLive').replaceChildren(svg('path',{class:'ink'+ink+(full?' full':''),d:full?outline(settle(pts,w),w):path(kind,kind==='free'?settle(pts,w):pts,w),...(full?{}:{'stroke-width':w})}));
 }
 const drawn=Move.often(()=>{if(act?.draws&&!act.morph){act.shape?live(act.shape.kind,act.shape.pts):live('free',act.raw);soon()}});
 function go(p,shift){
  const n=act;stick();
  if(n.straight){n.raw[1]=p;n.shape={kind:'line',pts:[n.raw[0].slice(0,2),p.slice(0,2)]};if(shift)n.shape=regular(n.shape);return drawn()}
  if(n.shape){
   // A hand that only trembles changes nothing.
   const dx=p[0]-n.held[0],dy=p[1]-n.held[1];if(!n.pulled){if(Math.hypot(dx,dy)>=NEAR){n.pulled=true;n.held=p}return}
   const {kind}=n.shape,b=n.base;let pts;
   if(kind==='line'||kind==='arrow')pts=[b[0],[b[1][0]+dx,b[1][1]+dy]];
   else{const o=bounds(trace(kind,b)),c=kind==='curve'?b[0]:[o.x+o.w/2,o.y+o.h/2],f=Math.max(.15,dist(p,c)/(dist(n.held,c)||1));pts=b.map(q=>[c[0]+(q[0]-c[0])*f,c[1]+(q[1]-c[1])*f])}
   n.shape={kind,pts};if(shift)n.shape=regular(n.shape);n.morph=null;return drawn();
  }
  if(dist(n.raw.at(-1),p)<1.2)return;n.raw.push(p);
  if(dist(n.still,p)>5){n.still=p;watch()}
  if(shift&&long(n.raw)>26)n.key(true);else drawn();
 }
 // Scrolling meanwhile makes it thicker or thinner, this one only.
 function widen(by){const n=act,[lo,hi]=REACH[nib(n.light)].map(w=>w*n.r.unit*n.r.k);n.w=clamp(n.w*Math.exp(-clamp(by,-150,150)*.0016),lo,hi);drawn()}
 function finish(shift){
  const n=act;stick();if(shift&&!n.straight)n.key(true);
  clear();const got=made(n);if(got&&(n.light||n.shape))last={t:0};
  // First as it was drawn, then as it was meant: the first Undo gives back the hand's own stroke.
  got?.acts.every(one=>Strokes.change(got.at,[],[one]));n.told?.(null);
 }
 // What a stroke is to the paper, one act after the other. `yet`: it is still in the hand.
 function made(n,yet=false){
  const {shape,raw,light,w,straight}=n;
  const dot=!shape&&long(raw)<3;if(dot&&light||straight&&!shape)return null;
  const at=belongs(shape?trace(shape.kind,shape.pts):raw,n.view),r=at&&place(at);if(!r)return null;
  const make=(kind,pts,wide=w)=>{
   if(kind==='free')pts=dot?[[...raw[0].slice(0,2),1]]:thin(settle(raw,w),.35,w,POINTS);
   return {id:n.id,kind,...(at.f?{page:at.page}:{}),at:pts.flatMap(q=>into(r,q).map(whole)),...(kind==='free'&&!light?{press:pts.map(q=>clamp(Math.round(q[2]*100),1,255))}:{}),ink:n.ink,wide:clamp(Math.round(wide/r.k),1,1e5),...(light?{light:true}:{})};
  };
  if(straight)return {at,acts:[make(shape.kind,shape.pts)]};
  const line=light&&!shape&&along(at,r,raw),first=make('free');
  if(line)return {at,acts:[make('line',line.pts,line.wide)]};
  if(!light&&!shape&&!yet)first.word=wordOf(at,raw);
  return {at,acts:[first,...(shape?[make(shape.kind,shape.pts)]:[])]};
 }
 const whole=n=>clamp(Math.round(n),-1e7,1e7);
 function wordOf(at,raw){
  const b=bounds(raw),t=performance.now(),l=last,near=l.t&&same(l.at,at)&&b.x<l.b.x+l.b.w+45&&b.x+b.w>l.b.x-45&&b.y<l.b.y+l.b.h+30&&b.y+b.h>l.b.y-30;
  last={t,at,b,word:near?l.word:Strokes.next()};return last.word;
 }
 // A highlighter over words runs straight along their line, as high as they are.
 function along(at,r,raw){
  const b=bounds(raw);if(!at.f||b.w<14||b.h>b.w*.35+8)return null;
  const words=(at.way==='view'?at.f.v.sheet(at.page,true):r).words||[],y=b.y+b.h/2,all=words.map(([l,t,e,o])=>({x:r.x+l*r.w,y:r.y+t*r.h,w:(e-l)*r.w,h:(o-t)*r.h}));
  const near=all.filter(q=>q.w>0&&q.x<b.x+b.w&&q.x+q.w>b.x&&Math.abs(q.y+q.h/2-y)<q.h*.75);if(!near.length)return null;
  const row=near.reduce((m,q)=>Math.abs(q.y+q.h/2-y)<Math.abs(m.y+m.h/2-y)?q:m);
  const under=near.filter(q=>Math.abs(q.y+q.h/2-row.y-row.h/2)<row.h*.4&&Math.min(b.x+b.w,q.x+q.w)-Math.max(b.x,q.x)>Math.min(q.w,b.w)*.3);if(!under.length)return null;
  const mid=row.y+row.h/2,high=Math.max(...under.map(q=>q.h));
  return {pts:[[Math.min(...under.map(q=>q.x))-2,mid],[Math.max(...under.map(q=>q.x+q.w))+2,mid]],wide:high*[1.15,1.6][thick]};
 }

 // ---- rubbing out: one act from pressing to letting go, whatever lies on its way
 function rub(p){
  let more=false,at=p;
  const wipe=q=>{for(let t;(t=touched(q,8));more=true)Strokes.change(t.at,[t.one.id],[],more)};
  wipe(p);return {move(q){const n=Math.ceil(dist(at,q)/6);for(let i=1;i<=n;i++)wipe([0,1].map(k=>at[k]+(q[k]-at[k])*i/n));at=q}};
 }

 // ---- carrying and sizing what is drawn. It is lifted off its paper meanwhile, and changed once it is let go of.
 function lift(at,ids){
  const r=place(at),own=Strokes.list(at).filter(one=>ids.includes(one.id)),hold=make('div','inkLift'),inner=r.ground?make('div','ink'):Ink.page(own,r);
  if(r.ground){Ink.ground(inner,own);inner.style.transform='translate('+r.x+'px,'+r.y+'px) scale('+r.k*10+')'}
  else Object.assign(inner.style,{left:r.x+'px',top:r.y+'px',width:r.w+'px',height:r.h+'px'});
  hold.append(inner);over().prepend(hold);Strokes.without(at,ids);return {r,own,hold,down(){hold.remove();Strokes.without(at)}};
 }
 // Put down it is never off its page.
 const kept=(r,b,dx,dy)=>r.ground?[dx,dy]:[clamp(dx,r.x-b.x-b.w/2,r.x+r.w-b.x-b.w/2),clamp(dy,r.y-b.y-b.h/2,r.y+r.h-b.y-b.h/2)];
 function carry(at,ids,p,press){
  let up=null,by=[0,0],b;
  const back=()=>{up?.down();up=null};
  return {get lifts(){return !!up},
   move(q){
    const d=[q[0]-p[0],q[1]-p[1]];if(!up){if(Math.hypot(...d)<4)return;up=lift(at,ids);b=reach(up.r,up.own);stand()}
    by=kept(up.r,b,...d);up.hold.style.transform='translate('+by[0]+'px,'+by[1]+'px)';
   },
   end(){
    if(!up){press?.();return}
    const {r,own}=up,o=into(r,[0,0]),to=into(r,by),dx=to[0]-o[0],dy=to[1]-o[1];back();
    if(by[0]||by[1])Strokes.change(at,[],own.map(one=>({...one,at:one.at.map((n,i)=>whole(n+(i%2?dy:dx)))})));act=null;stand();
   },
   cancel(){back();act=null;stand()}};
 }
 function size(p){
  const {at,ids}=chosen;let up=null,by=1,b,o,most;const back=()=>{up?.down();up=null};
  return {get lifts(){return !!up},
   move(q){
    if(!up){if(dist(p,q)<3)return;up=lift(at,ids);b=reach(up.r,up.own);o=[b.x,b.y];
     most=up.own.reduce(([lo,hi],one)=>one.kind==='text'?[Math.max(lo,LETTERS[0]*up.r.unit/one.wide),Math.min(hi,LETTERS[1]*up.r.unit/one.wide)]:[lo,hi],[.1,20]);stand()}
    by=clamp(dist(q,o)/(dist(p,o)||1),...most);up.hold.style.transformOrigin=o[0]+'px '+o[1]+'px';up.hold.style.transform='scale('+by+')';
   },
   end(){
    if(!up)return;const {r,own}=up,c=into(r,o);back();
    if(by!==1)Strokes.change(at,[],own.map(one=>({...one,at:one.at.map((n,i)=>whole(c[i%2]+(n-c[i%2])*by)),...(one.kind==='text'?{wide:clamp(Math.round(one.wide*by),1,1e5),...(one.most?{most:clamp(Math.round(one.most*by),1,1e5)}:{})}:{})})));
    act=null;stand();
   },
   cancel(){back();act=null;stand()}};
 }
 // A frame around several.
 function enclose(p){
  const at=under(p);let f=null;
  return {move(q){f=bounds([p,q]);$('drawLive').replaceChildren(svg('rect',{class:'drawFrame',x:f.x,y:f.y,width:f.w,height:f.h}))},
   end(){
    $('drawLive').replaceChildren();if(!f)return;
    for(const on of [at,at?.way==='view'?null:{space:S.current}]){
     const r=on&&place(on);if(!r)continue;
     const some=Strokes.list(on).filter(one=>{const b=reach(r,[one]);return b.x<f.x+f.w&&b.x+b.w>f.x&&b.y<f.y+f.h&&b.y+b.h>f.y});
     if(some.length){choose(on,[...new Set(some.flatMap(one=>mates(on,one)))]);return}
    }
   },cancel(){$('drawLive').replaceChildren()}};
 }

 // ---- typing
 function write(at,p,one){
  const r=place(at);if(!r)return;choose(null);
  const own=one||{id:Strokes.next(),kind:'text',...(at.f?{page:at.page}:{}),at:[0,0],ink,wide:Math.round(wideOf('text',r)),text:'',...(r.turn?{turn:r.turn}:{})};
  if(!one){
   // The letters stand where the hand pressed, and go on as far as the page does.
   // At its very edge they begin a little earlier: what runs over the edge can't be read.
   const least=90*r.unit,room=r.ground?300*r.unit:(r.x+r.w-p[0])/r.k-8*r.unit;
   own.at=into(r,[p[0]-Math.min(Math.max(0,least-room)*r.k,Math.max(0,p[0]-r.x)),p[1]-own.wide*r.k*.7]).map(whole);
   own.most=Math.round(Math.max(least,room));
  }
  const t=make('textarea');t.id='drawText';t.rows=1;t.value=own.text;t.maxLength=4000;t.spellcheck=false;t.setAttribute('aria-label',Commands.name('text'));
  edit={at,one:own,fresh:!one,t,was:own};over().className=at.f?'asLight':'';over().append(t);Strokes.without(at,one?[one.id]:[]);
  edit.tell=Shelf.typing(Strokes.wish(at));
  t.oninput=()=>{fit();const said=words();edit.tell(said?said:null)};
  t.onkeydown=e=>{
   if(e.isComposing||Commands.any(e))return;e.stopPropagation();
   if(e.key==='Enter'&&(e.ctrlKey||e.metaKey)){e.preventDefault();done(true)}
  };
  t.onblur=()=>done();fit();t.focus({preventScroll:true});follow();paint();
 }
 const words=()=>{const text=edit.t.value.replace(/\s+$/u,'').replace(/[^\P{Cc}\n]/gu,' ');return text.trim()?{...edit.one,text}:null};
 function fit(){
  const {t,one,at}=edit,r=place(at);t.hidden=!r;if(!r)return;
  const size=one.wide*r.k,most=one.most/one.wide,lines=Ink.broken(t.value||' ',most+.01),wide=lines.length>t.value.split('\n').length?most:Math.min(most,Math.max(...lines.map(Ink.width))+.6),[x,y]=out(r,one.at);
  Object.assign(t.style,{left:x+'px',top:y+'px',width:Math.max(wide,2)*size+2+'px',transform:'rotate('+90*((r.turn-(one.turn||0)+4)%4)+'deg)'});t.className='pen'+one.ink;t.style.setProperty('--size',size+'px');
  t.style.height='0';t.style.height=Math.max(t.scrollHeight,size*Ink.LINE)+'px';
 }
 function done(pick=false){
  if(!edit)return;const {at,was,t,fresh,tell}=edit,one=words();edit=null;t.onblur=null;t.remove();over().className='';Strokes.without(at);
  if(one&&!Ink.same(one,was))Strokes.change(at,[],[one]);else if(!one&&!fresh)Strokes.change(at,[was.id],[]);
  tell(null);if(pick){focus();if(one){tool='move';choose(at,[one.id])}}paint();
 }

 // ---- hands
 const spot=e=>[e.clientX,e.clientY,...(e.pointerType==='pen'&&e.pressure?[e.pressure]:[])];
 // What keeps its own meaning while the pen is out: everything that lies over the ground and the pages.
 const others='#drawBar,.spaceHead,.sheetEdge,.fvBar,.fvSide,.fvLimits,.fvAttached,.fvPlay,#spaceUndo,#spaceTake,#feedback,.popup,.spaceMenu';
 function takes(e){
  const t=e.target;if(!(t instanceof Element)||t.closest(others)||Float.used(e))return false;
  if(t.closest('#drawSel,#drawText')||$('canvasSurface').contains(t))return true;
  const f=opened([e.clientX,e.clientY]);if(!f||!can(f)||!t.closest('.fvScroll'))return false;
  // Its scroll bars stay what they are.
  const s=t.closest('.fvScroll'),b=s.getBoundingClientRect();return !!f.v?.sheet&&e.clientX<b.left+s.clientWidth&&e.clientY<b.top+s.clientHeight;
 }
 function first(p,e){
  const from=e.target;
  if(from.closest('#drawSel i'))return size(p);
  // With a real pen in the hand the fingers only move the page.
  if(e.pointerType==='pen')penned=true;else if(e.pointerType==='touch'&&penned&&tool!=='text'&&tool!=='move')return pushes(p);
  if(edit){done(tool==='text');return {move(){}}}
  if(tool==='pen'||tool==='marker')return begin(p,e);
  if(tool==='rubber')return rub(p);
  const t=touched(p),r=chosen&&place(chosen.at);
  if(tool==='text')return {move(){},end(){if(t?.one.kind==='text')write(t.at,p,t.one);else{const at=under(p);if(at)write(at,p)}}};
  if(r&&!e.shiftKey){const b=reach(r,picked());if(!t&&p[0]>b.x-6&&p[0]<b.x+b.w+6&&p[1]>b.y-6&&p[1]<b.y+b.h+6)return carry(chosen.at,chosen.ids,p)}
  if(!t){if(!e.shiftKey)choose(null);return enclose(p)}
  const mine=mates(t.at,t.one),had=chosen&&same(chosen.at,t.at)&&chosen.ids.includes(t.one.id);
  if(!had)choose(t.at,e.shiftKey&&chosen&&same(chosen.at,t.at)?[...chosen.ids,...mine]:mine);
  return carry(chosen.at,chosen.ids,p,()=>{if(had&&t.one.kind==='text'){tool='text';write(t.at,p,t.one)}});
 }
 // What the fingers move: the file they lie on, else the ground.
 const paper=p=>{const v=opened(p)?.v;return v?.push?v:Surface};
 function pushes(p){const v=paper(p);let at=p;return {move(q){v.push(q[0]-at[0],q[1]-at[1]);at=q;follow()}}}
 function pinches(){
  const two=()=>{const [a,b]=fingers.values();return {c:[(a[0]+b[0])/2,(a[1]+b[1])/2],d:Math.max(1,dist(a,b))}};
  let was=two();const v=paper(was.c);
  return {pinch:true,move(){if(fingers.size<2)return;const now=two();v.push(now.c[0]-was.c[0],now.c[1]-was.c[1]);v.pinch(now.d/was.d,...now.c);was=now;follow()}};
 }
 function stop(e){e.preventDefault();e.stopPropagation()}
 // Dropped: Escape, or a second finger. Everything else that ends it early keeps it as far as it came.
 function call(){const a=act;if(!a)return false;act=null;if(a.draws){act=a;drops()}else a.cancel?.();return true}
 function let_go(e){const a=act;if(!a)return;a.end?.(!!e?.shiftKey);if(act===a)act=null;stand()}
 function down(e){
  took=false;if(e.button===1||e.ctrlKey||e.metaKey)return;
  if(!on){loose(e);return}
  if(!takes(e)||e.button){plain(e);return}
  if(e.target.closest('#drawText')){e.stopPropagation();return}
  if(e.target.closest('#drawSel button'))return;
  stop(e);Float.use(e);took=true;const p=spot(e);if(!edit)focus(opened(p)||null);
  // A pen counts for more than the hand that rests beside it.
  if(act&&e.pointerType==='pen'){call();fingers.clear()}
  fingers.set(e.pointerId,p);shell().setPointerCapture?.(e.pointerId);
  if(fingers.size===2){call();act=pinches();return}
  if(fingers.size===1){const a=first(p,e);act=a}
 }
 // On a file that is read as text nothing can be drawn: that is said once, instead of choosing its words for nothing.
 function plain(e){
  const f=!e.button&&e.target.closest?.('.fvScroll')&&opened([e.clientX,e.clientY]);if(!f||can(f)||told===f)return;
  told=f;S.host.tell(t('You can draw on PDFs, pictures and slides, and beside the cards.'));
 }
 function move(e){
  if(!fingers.has(e.pointerId)){if(on&&!act)dot(e);return}
  if(e.pointerType==='mouse'&&!(e.buttons&1)){up(e);return}
  const p=spot(e);
  if(act?.draws&&!act.shape)for(const one of e.getCoalescedEvents?.()||[])if(act?.draws)go(spot(one),e.shiftKey);
  fingers.set(e.pointerId,p);act?.move?.(p,e.shiftKey);
 }
 function up(e){if(!fingers.delete(e.pointerId))return;if(act?.pinch){if(!fingers.size)act=null;return}if(!fingers.size)let_go(e)}
 // The pen is put away: a drawing on bare ground can still be taken by the hand, or chosen with a press.
 function loose(e){
  if(hidden||e.button||e.shiftKey||e.pointerType==='touch'||!(e.target instanceof Element)||!$('canvasSurface').contains(e.target)||e.target.closest('.spaceCard,header,button,input,.sign,.tieHit,.tieWord,[contenteditable]')||Float.used(e))return;
  const p=spot(e),at={space:S.current},one=hit(at,p,6);if(!one)return;
  stop(e);Float.use(e);took=true;Surface.unpick();fingers.set(e.pointerId,p);shell().setPointerCapture?.(e.pointerId);
  const ids=mates(at,one);act=carry(at,ids,p,()=>{act=null;turn(true);tool='move';choose(at,ids)});
 }
 function wheel(e){
  const by=(e.deltaY||e.deltaX)*(e.deltaMode?33:1);
  if(act?.draws)widen(by);else if(!act?.lifts)return follow();
  stop(e);
 }
 // The keys of the tools hold only while the pen is out, and a letter is no search then.
 function key(e){
  if(e.isComposing||document.querySelector('dialog[open]')||$('work').hidden||panel.open)return;
  if(Commands.is('draw',e)){e.preventDefault();e.stopImmediatePropagation();if(!e.repeat)turn(!on);return}
  // It looks in the file that is drawn on, also while the keyboard is with the tools.
  const find=on&&Commands.is('find',e)&&files.get(S.shown[0])?.v?.find;if(find){stop(e);find();return}
  if(!on||e.target.closest?.('input,textarea,select,[contenteditable=true]'))return;
  if(act){if(e.key==='Shift')act.key?.(true);else stop(e);return}
  if(e.ctrlKey||e.metaKey||e.altKey)return;
  if(chosen&&(e.key==='Delete'||e.key==='Backspace')){stop(e);drop();return}
  if(e.key.length===1&&e.key!==' '){const to=Object.keys(TOOLS).find(id=>Commands.is(id,e));stop(e);if(to&&!e.repeat)take(to)}
 }
 function escape(){
  if(panel.open||document.activeElement===input)return false;
  if(call())return;if(edit)done(true);else if(chosen)choose(null);else turn(false);
 }

 // ---- the bar
 // The keyboard is with the file that is drawn on, to scroll and enlarge it, else with the bar: never where a letter is a search.
 const focus=(f=files.get(S.shown[0]))=>{const b=f?.v?.focus?f.pane:$('drawBar');if(b.contains(document.activeElement))return;if(f?.v?.focus)f.v.focus();else b.focus({preventScroll:true})};
 function take(to){done();tool=to;if(to!=='move')chosen=null;stand();paint()}
 // The keyboard goes back to what is read, else to the search.
 const back=()=>{const v=files.get(S.shown[0])?.v;if(v?.focus)v.focus();else S.host.field?.()};
 let off=null;
 function turn(to){
  if(to===on||to&&(!Surface.stands()||$('work').classList.contains('start')))return;
  // What plays on a card has no Pause while the hand draws.
 if(to){Layout.fold();Surface.unpick();FileView.hush?.();on=true;told=null;since=performance.now();hidden=false;if(tool==='move')tool='pen';off=Escape.add(escape)}
  else{since=performance.now();call();done();const held=document.activeElement!==input;on=false;chosen=null;off?.();off=null;if(held)back()}
  stand();paint();if(to)focus();else Layout.slim?.();announce(to?t('Drawing. Escape ends it.'):t('Drawing ended.'));
 }
 function hide(to=!hidden){if(to&&on)turn(false);call();done();hidden=to;chosen=null;stand();paint();announce(to?t('Drawings hidden.'):t('Drawings shown.'))}
 const light=()=>{const some=picked();return some.length?some.every(one=>one.light):tool==='marker'};
 const sizeOf=(one,r)=>+(one.wide/r.unit>(one.kind==='text'?21:one.light?23:4.2));
 function colour(n){
  if(edit){edit.one={...edit.one,ink:n};fit();ink=n}
  else if(chosen)dress(one=>({...one,ink:n}));else if(light())mark=n;else ink=n;
  paint();
 }
 function width(n){
  thick=n;
  if(edit){const r=place(edit.at);if(r)edit.one={...edit.one,wide:Math.round(wideOf('text',r))};fit()}
  else if(chosen)dress((one,r)=>({...one,wide:Math.round(wideOf(one.kind==='text'?'text':nib(one.light),r))}));
  paint();
 }
 const twice=e=>!!e?.detail&&performance.now()-since<TWICE;
 function build(){
  const bar=$('drawBar'),group=(cls,...all)=>{const g=make('div','drawPart '+cls);g.append(...all);bar.append(g)};
  // Pressed while something is typed, the bar takes nothing away from it.
  bar.addEventListener('pointerdown',e=>{if(edit)e.preventDefault()});bar.addEventListener('mousedown',e=>{if(edit)e.preventDefault()});
  group('tools',...Object.entries(TOOLS).map(([id,kind])=>{const b=sign(kind,Commands.name(id),Commands.tip(id),()=>take(id));b.dataset.tool=id;return b}));
  group('kinds',...[0,1,2,3].map(n=>{const b=button('',()=>colour(n),'drawInk');b.dataset.ink=n;b.append(make('i'),make('span','sr',COLOURS[0][n]));return b}),
   ...[0,1].map(n=>{const b=button('',()=>width(n),'drawWide');b.dataset.wide=n;b.append(make('i'),make('span','sr',[t('Thin'),t('Thick')][n]));return b}));
  // Where Done was, the Space's own bar stands again: the second of two quick presses means none of its buttons.
  $('canvasDock')?.addEventListener('click',e=>{if(!on&&twice(e)){e.stopPropagation();e.preventDefault()}},true);
  const ways=[['drawUndo','undo',t('Undo'),()=>Space.turnBack()],['drawRedo','redo',t('Do it again'),()=>Space.turnBack(false)]].map(([id,kind,name,run])=>{const b=sign(kind,name,name,e=>{if(twice(e))return;if(edit)done();run()});b.id=id;return b});
  group('ends',...ways,button(t('Done'),e=>{if(!twice(e))turn(false)},'drawDone'));
  const bin=sign('bin',t('Remove'),t('Remove ({key})',{key:Commands.key('takeOut')}),()=>{if(chosen)drop()});box().append(make('i'),bin);
 }
 const dark=()=>{const c=document.documentElement.classList;return c.contains('dark')||!c.contains('light')&&matchMedia('(prefers-color-scheme:dark)').matches};
 const named=(b,words)=>{b.lastChild.textContent=words;explainOn(b,words)};
 function paint(){
  const c=shell().classList;c.toggle('drawing',on);c.toggle('inkHidden',hidden);for(const id in TOOLS)c.toggle('tool-'+id,on&&tool===id);
  $('drawBar').hidden=!on;$('work').classList.toggle('drawing',on);
  signs();if(!on)return;
  const some=picked(),lit=!edit&&light(),letters=edit||(some.length?some.every(one=>one.kind==='text'):tool==='text'),none=!edit&&(tool==='rubber'||tool==='move'&&!some.length),r=some.length?place(chosen.at):null;
  for(const b of $('drawBar').querySelectorAll('[data-tool]'))b.setAttribute('aria-pressed',String(b.dataset.tool===tool));
  for(const b of $('drawBar').querySelectorAll('[data-ink]')){
   const n=+b.dataset.ink,is=!none&&(edit?edit.one.ink===n:some.length?some.every(one=>one.ink===n):(lit?mark:ink)===n);
   b.disabled=none;b.setAttribute('aria-pressed',String(is));b.classList.toggle('light',lit);named(b,!n&&!lit&&dark()?t('White, on paper black'):COLOURS[+lit][n]);
  }
  for(const b of $('drawBar').querySelectorAll('[data-wide]')){
   const n=+b.dataset.wide,is=!none&&(r?some.every(one=>sizeOf(one,r)===n):thick===n);
   b.disabled=none;b.setAttribute('aria-pressed',String(is));b.firstChild.textContent=letters?'A':'';b.classList.toggle('letters',!!letters);named(b,letters?[t('Small'),t('Large')][n]:[t('Thin'),t('Thick')][n]);
  }
  dotted='';
 }
 // The buttons of the pen outside its bar: at the ground and in the head of an open file.
 const signOf=(b,name)=>{if(!b)return;b.setAttribute('aria-pressed',String(name==='ink'?hidden:on));if(name==='ink'){const said=hidden?t('Show drawings'):t('Hide drawings');if(b.dataset.tip!==said){b.replaceChildren(icon(hidden?'unseen':'eye'),make('span','sr',said));explainOn(b,said)}}};
 function signs(){
  const eye=$('canvasInk');if(eye){const was=eye.hidden;eye.hidden=!Strokes.count(S.current);signOf(eye,'ink');if(was!==eye.hidden)Layout.slim?.()}signOf($('canvasDraw'),'draw');
  for(const name of ['draw','ink'])for(const b of $('spaceBody').querySelectorAll('[data-act='+name+']'))signOf(b,name);
 }
 function heads(f){
  if(!can(f)||!f.v?.sheet)return [];
  const pen=sign('pen',Commands.name('draw'),Commands.tip('draw'),()=>turn(!on)),eye=sign('eye','','',()=>hide());signOf(pen,'draw');signOf(eye,'ink');
  return [...(f.strokes?.length?[['ink',eye]]:[]),['draw',pen]];
 }
 // The pointer is as thick as what it draws there.
 let dotted='';
 function dot(e){
  if(!['pen','marker','rubber'].includes(tool)||e.pointerType==='touch')return;
  const at=under([e.clientX,e.clientY]),r=at&&place(at);if(!r)return;
  const rub=tool==='rubber',w=rub?16:Math.round(clamp(wideOf(tool,r)*r.k,5,28)),c=getComputedStyle(find(rub?'[data-tool=rubber]':'[data-ink="'+(tool==='marker'?mark:ink)+'"] i')),is=w+tool+c.backgroundColor;if(is===dotted)return;dotted=is;
  const o=w/2+2,plain=getComputedStyle($('drawBar')),fill=rub?plain.backgroundColor:c.backgroundColor,edge=rub?plain.color:plain.backgroundColor;
  shell().style.setProperty('--dot','url("data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="'+2*o+'" height="'+2*o+'"><circle cx="'+o+'" cy="'+o+'" r="'+w/2+'" fill="'+fill+'" stroke="'+edge+'" stroke-width="1.5"/></svg>')+'") '+o+' '+o+',crosshair');
 }
 // Something else changed: the file it was on is gone, another Space, a step back.
 function changed(){
  if(chosen&&(!place(chosen.at)||!picked().length))chosen=null;
  if(edit&&!place(edit.at)&&(edit.at.f?edit.at.f.space==null&&!S.shown.includes(edit.at.f.handle):edit.at.space!==S.current))done();
  if(on&&$('work').classList.contains('start'))turn(false);
  // The button that hides drawings stands in the head of a file as long as it has some.
  for(const f of S.shown.map(h=>files.get(h)))if(f?.pane&&can(f)&&f.v?.sheet&&!f.head.querySelector('[data-act=ink]')!==!f.strokes?.length)Files.dressHead(f);
  stand();follow();paint();
 }
 function init(){
  build();const s=shell();
  s.addEventListener('pointerdown',down,true);window.addEventListener('pointermove',move);window.addEventListener('pointerup',up);window.addEventListener('pointercancel',up);
  // What follows from a press that drew. A button pressed with a key has no press before it.
  for(const type of ['mousedown','click','dblclick'])s.addEventListener(type,e=>{if(took&&(type!=='click'||e.detail)&&!e.target.closest?.('#drawText,#drawSel button'))stop(e)},true);
  document.addEventListener('selectstart',e=>{if(act)e.preventDefault()});
  window.addEventListener('wheel',wheel,{passive:false,capture:true});window.addEventListener('keydown',key,true);
  window.addEventListener('blur',()=>{fingers.clear();let_go()});window.addEventListener('resize',follow);s.addEventListener('scroll',follow,true);
  $('canvasDraw').onclick=()=>turn(true);$('canvasInk').onclick=()=>hide();paint();
 }
 return {init,turn,hide,heads,changed,follow,signs,isOn:()=>on};
})();
