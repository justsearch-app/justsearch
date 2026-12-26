'use strict';
// A file shown whole, wherever a frame places it. It gets a
// handle and asks the native side for pages; it holds no path, stores nothing, and changes
// nothing outside its host.
{
const kit=FileView.kit,{shown,make,clamp,send,dots,placed,joined,parted,found,CALM,clock,busy,picture,limits,draws,ruler,upright,inPicture,inked,standing,wordsOn,boxes,lights,lettersIn,notes,sides,saying,shownIn,DEAR,AIM,FRAME,COSTLY,SEVERAL,slow,EASY,PRICE,FEW,FIRST,heft,units,painted,WHOLE,mass,looks,byPart,differs,nowOf}=kit;
const GAP=14,SIDE=16,READ=980,SOME=250,LEAST=.2,MOST=8,LARGE=2,LIVE=2,TRIES=2,PAUSE=3000,SMALL=300,
 // Kinds shown as documents: from the file itself, or from the text the index holds of it.
 TEXTS=['html','text','code','json','csv','tsv','docx','doc','odt','rtf','pages','xlsx','xls','ods','numbers','keynote','ppt','odp','mail','msg','epub','zip','onenote','mbox','pst','sound','calendar','contact','notebook','mhtml','plain-note'];
const PAGED=['pdf','picture','video'],BUILT=['pptx','docx'],KEPT=12;
const PLACE=placed('pages',['page'],LEAST,MOST),{sound}=PLACE;
const awake=[],drop=(list,x)=>{const i=list.indexOf(x);if(i>=0)list.splice(i,1)};
// The words of one passage are one mark for each line.
function strips(all){
 const out=[];
 for(const x of all){
  const o=out.at(-1),high=o?Math.min(o[3]-o[1],x[3]-x[1]):0;
  if(o&&o[4]===x[4]&&o[5]===x[5]&&Math.min(o[3],x[3])-Math.max(o[1],x[1])>high*.5&&x[0]>=o[0]&&x[0]-o[2]<high*1.5){o[1]=Math.min(o[1],x[1]);o[2]=Math.max(o[2],x[2]);o[3]=Math.max(o[3],x[3])}
  else out.push([...x]);
 }
 return out;
}
// Of pages that come in pieces only one at a time does.
let holds=null;

// Slides and Word files are built here from what the native side says of them.
const leafOf=(kind,n,all)=>kind==='pptx'?all?t('Slide {n} of {all}',{n,all}):t('Slide {n}',{n}):all?t('Page {n} of {all}',{n,all}):t('Page {n}',{n});
const builds=kind=>BUILT.includes(kind)&&(kind!=='docx'||!!kit.paper);
function open(host,file,on={}){
 // Of a file that is gone only its words are left.
 if(file.left)return kit.text(host,file,on);
 // What is played has a player; a recording that was heard has its words, and the player below them.
 if(file.plays&&kit.film&&!TEXTS.includes(file.kind))return kit.film(host,file,on);
 // Standing still, a video shows the moment it was found by, wherever it was played to.
 if(file.kind==='video')file={...file,state:null};
 if(kit.sheet&&shown.pages&&kit.sheets.includes(file.kind))return orWords(kit.sheet,host,file,on);
 // With page previews switched off, the words of a file stand for its pages.
 const looks=builds(file.kind);
 if(kit.text&&(TEXTS.includes(file.kind)&&!looks||!shown.pages))return kit.text(host,file,on);
 return looks?orWords(pages,host,file,on):pages(host,file,on);
}
// Shown as it looks; where that can't be, its words in the same place, and the frame never knows.
function orWords(form,host,file,on){
 let place=host,beside=null,closed=false;
 let inner=form(host,file,on,()=>{
  if(closed)return;const level=inner.is(),keys=inner.element.contains(document.activeElement);inner.close();
  inner=kit.text(place,{...file,level,built:true,state:null},on);if(keys)inner.focus();if(beside)inner.pair(beside);
 });
 const own={move(to){place=to;inner.move(to)},pair(on){beside=on;inner.pair(on)},close(){closed=true;inner.close()}};
 return new Proxy(own,{get:(own,key)=>own[key]||inner[key]});
}
function pages(host,file,on={},instead){
 const sheet=make('div','fvSheet'),{v,say,root,scroll,bar,note,id,link,unlink,use,moved,jump,field,show,api,begin}=kit.life(host,file,on,'',sheet,{
   start,receive,empty,place:()=>place(),put(at){lay();put(at);soon()},marks:recount,counter,tells,differ:other1,zoom,step,
   counted:()=>({at:rank(),count:total(),more:!v.counted||!v.all}),
   waits:()=>!v.ready,stands:()=>v.sizes.length>0,used:wake,unlinked(){drop(awake,v);v.wanted=''},
   // Its place is kept for when it comes after all.
   fails(){if(v.sizes.length)v.back=place();empty()},
   off(){if(v.sizes.length)v.back=v.last;else v.last=v.back||null;v.ready=false;v.sizes=[];tells()},
   levelled(name){
    if(name==='live')for(const [n,p] of v.pictures)if(p.again){v.pictures.delete(n);dress(n)}
    if(name==='live'&&!v.linked)start();else{release();soon();counter()}
   },
   ends(){if(!holds?.ok())holds=null;watch.disconnect();hand=null;document.removeEventListener?.('mousemove',drags);document.removeEventListener?.('mouseup',drops);for(const t of [settle,ahead,counting,laying])clearTimeout(t)},
   acts:{all:()=>{getSelection()?.selectAllChildren(sheet);if(!paper&&!v.counted&&v.ready)seek()},turn,fit:true,end:()=>{scroll.scrollTop=sheet.offsetHeight}},
  },{sizes:[],pages:0,top:[],zoom:0,shown:new Map(),pictures:new Map(),again:new Set(),slow:0,texts:new Map(),
   counts:new Map(),turns:new Map(),upright:new Map(),counted:false,all:false,at:null,wanted:'',first:null,now:0,due:null,rims:new Map()});
 const slowly=n=>[v.same||file.handle,n].join();

 // ---- a picture or a scan that lies on its side: its page is turned as a whole, here only
 const flat=n=>v.turns.get(n)%2?[v.sizes[n][1],v.sizes[n][0]]:v.sizes[n];
 // As the page is drawn for the window: before it was turned upright, too.
 const raw=n=>(v.upright.get(n)||0)%2?[...flat(n)].reverse():flat(n);
 // How large a page stands, from its size in the file.
 const stood=([w,h],n)=>((v.turns.get(n)||0)+(v.upright.get(n)||0))%2?[h,w]:[w,h];
 // Where a box of the page stands on the turned one, in shares of its width and height.
 function lies(n,p,[l,t,r,b]){
  [l,t,r,b]=[l/p.w,t/p.h,r/p.w,b/p.h];const k=v.turns.get(n)||0;
  return k===1?[1-b,l,1-t,r]:k===2?[1-r,1-b,1-l,1-t]:k===3?[t,1-r,b,1-l]:[l,t,r,b];
 }
 // What holds the picture, the marks and the words of a page.
 function face(n){
  const box=v.shown.get(n),k=v.turns.get(n)||0;if(!box||!k)return box;
  let el=[...box.children].find(x=>x.classList.contains('fvTurned'));if(!el){el=make('div','fvTurned');box.replaceChildren(el)}
  const [w,h]=v.sizes[n],[a,b]=flat(n);
  Object.assign(el.style,{width:a/w*100+'%',height:b/h*100+'%',transform:'translate(-50%,-50%) rotate('+90*k+'deg)'});
  return el;
 }
 const scan=n=>file.kind==='picture'||!!v.pictures.get(n)?.scan;
 function turn(){
  const n=reading();if(!v.sizes.length||!scan(n))return;
  const [w,h]=v.sizes[n];v.sizes[n]=[h,w];v.turns.set(n,((v.turns.get(n)||0)+1)%4);
  lay();v.wanted='';for(const k of v.shown.keys())if(k!==n)ink(k);
  scroll.scrollTop=v.top[n]-GAP;paint();v.shown.get(n)?.replaceChildren();dress(n);
  if(v.at?.[0]===n){v.pick=v.at[1];landOn(n)}
  moved();
 }

 // ---- geometry: points to screen
 // Fitted, every page has the width of the place: one wide table must not make the rest too
 // small to read. A small slip is not blown up beyond LARGE. A photo has all the room there is, in the middle; a card is as wide as its page.
 const photo=['picture','video'].includes(file.kind),room=()=>(photo||v.level==='still'?scroll.clientWidth:Math.min(scroll.clientWidth,READ+2*SIDE))-2*SIDE;
 const cutAt=()=>clamp(v.cut.page,1,v.sizes.length)-1;
 const scale=n=>{
  if(v.cut)return v.cut.wide/v.sizes[cutAt()][0];
  if(v.zoom)return v.zoom;
  const [w,h]=v.sizes[n],wide=room()/w;
  return clamp(v.whole?Math.min(wide,(scroll.clientHeight-2*GAP)/h):wide,.05,LARGE);
 };
 let wideWas=0,highWas=0;
 // On a card the room goes on below what is seen of it: there a photo begins at the top.
 function lay(){
  let y=GAP,wide=0;v.top=[];
  highWas=scroll.clientHeight;if(photo&&v.sizes.length===1&&v.level!=='still')y=Math.max(GAP,(highWas-v.sizes[0][1]*scale(0))/2);
  v.sizes.forEach(([w,h],n)=>{const s=scale(n);v.top.push(y);y+=h*s+GAP;wide=Math.max(wide,w*s)});
  v.width=v.cut?wide:Math.max(scroll.clientWidth,wide+2*SIDE);sheet.style.marginLeft=v.cut?-v.cut.x+'px':'';
  sheet.style.width=v.width+'px';sheet.style.height=y+'px';
 }
 function pageAt(y){let a=0,b=v.top.length-1;while(a<b){const m=(a+b+1)>>1;if(v.top[m]<=y)a=m;else b=m-1}return a}
 // The page being read, and the place to come back to: the page at the upper edge and how far down it.
 const reading=()=>pageAt(scroll.scrollTop+scroll.clientHeight*.25),leaf=(n,all)=>leafOf(file.kind,n,all);
 // Of several whole pages in sight the number says the one with the match.
 const numbered=()=>{const n=v.at?.[0],y=scroll.scrollTop;return n!==undefined&&v.top[n]>=y-1&&v.top[n]+v.sizes[n][1]*scale(n)<=y+scroll.clientHeight+1?n:reading()};
 const top=()=>pageAt(scroll.scrollTop+GAP+1); // the gap above a page belongs to it, also where the browser rounds the place down
 // Out of sight it has no width and says it stands at its start: what counts is where it stood.
 const seen=()=>!v.hid&&scroll.clientWidth>0,start0=n=>PLACE.at({page:n+1},0,v.zoom);
 // A photo and a slide are seen whole, unless somebody sized them: whole again too in a smaller place.
 const itself=()=>file.kind!=='pdf'&&(photo||v.sizes[0][0]>v.sizes[0][1]);
 const place=()=>{if(!seen()&&v.stood)return v.stood;const y=scroll.scrollTop+1,n=top();
  return PLACE.at({page:n+1},(y-v.top[n])/(v.sizes[n][1]*scale(n)),v.zoom||v.whole!==itself()?scale(n):0)};
 function put(state){
  if(!seen()){v.stood=state;return}
  if(v.cut){scroll.scrollTop=Math.round(v.top[cutAt()]+v.cut.y);return}
  const n=clamp(state.page,1,v.sizes.length)-1;
  scroll.scrollTop=state.top?v.top[n]+state.top*v.sizes[n][1]*scale(n)-1:v.top[n]-GAP;
 }

 // ---- a Word file: its text comes whole, and its sheets are laid out here (view/paper.js)
 const HOLD=700,SEEK=30,LOOK=400,SOME_WORDS=8,WANTS=24;
 let paper=null;v.cut=file.cut||null;
 // Its pages are set one after the other; it counts as being drawn until the last one is.
 function leave(){paper?.kit.close();paper?.stands()}
 function sheets(data){
  limits(root,data.limits);
  // Opened once more for its pictures only: its text is all here.
  if(paper?.fed)return;
  leave();v.texts.clear();v.counts.clear();
  paper={fed:false,full:false,begun:false,owes:false,looked:0,read:0,born:clock(),asked:new Map(),lacks:false,look:null,hunt:0,dirty:new Set(),stands:draws(id()),
   kit:kit.paper(document.body,data.paper,{busy,more:grown,done(){paper.full=true;grown(paper.kit.pages.length);paper.stands()}})};
 }
 const textOf=n=>{let text=v.texts.get(n);if(text===undefined){const all=paper.kit.show(n).words(),{text:own,from}=joined(all),rim=from.findIndex(at=>at&&all[at[0]].rim);text=own;v.rims.set(n,rim<0?own.length:rim);v.texts.set(n,text)}return text};
 // Page after page: is it the one with the match that the list shows? If none is for certain, the
 // one most like it, then one that says another of the lines, then the first with a match.
 function looking(lines){
  const wants=sides(lines,v.re),lead=lines?.slice(0,1);let like=null,other=null,first=null;
  return {
   at(n){
    const text=textOf(n);if(!wants){if(notes({text},lead))return true;if(other===null&&notes({text},lines))other=n}
    const all=found(text,v.re),it=wants&&saying(text,all,wants);if(all.length&&first===null)first=n;
    if(it&&(!like||it.score>like.score))like={n,score:it.score};return !!it?.sure;
   },
   best:()=>like?.n??other??first??0};
 }
 // The page to begin with: the one that was left, or the one that says what was found. To ask a
 // sheet for its words takes a while, so some are asked at a time; null while it is not known.
 function wanted(){
  const back=v.back||file.state,ready=paper.kit.pages.length-(paper.full?0:1);
  if(v.cut&&!v.re&&!file.at?.lines?.length)return v.cut.page<=ready||paper.full?clamp(v.cut.page,1,ready)-1:null;
  if(sound(back))return back.page<=ready||paper.full?back.page-1:null;
  if(!v.re&&!file.at?.lines?.length)return 0;
  const until=clock()+SEEK,later=()=>{clearTimeout(paper.hunt);paper.hunt=setTimeout(()=>{if(paper)grown(paper.kit.pages.length-(paper.full?0:1))},busy()?60:8);return null};
  const look=paper.look||=looking(file.at?.lines);
  for(;paper.looked<ready;paper.looked++){if(clock()>until)return later();if(look.at(paper.looked))return paper.looked}
  return paper.full?look.best():null;
 }
 function grown(ready){
  if(v.closed||!paper)return;
  const at=paper.begun&&!paper.owes?null:wanted(),late=at===null&&!paper.begun;
  if(late&&clock()-paper.born<HOLD)return;
  const sizes=paper.kit.pages.slice(0,ready).map(p=>p.size);
  if(!paper.begun){
   paper.begun=true;paper.owes=late;
   opened({pages:sizes.length,sizes},late?0:at,late);
  }else{
   const put0=place();v.pages=sizes.length;v.sizes=sizes.map((s,n)=>v.sizes[n]||s);lay();put(put0);
   // It was shown from its start meanwhile: on to the wanted page, unless somebody reads already.
   if(paper.owes&&at!==null){paper.owes=false;if(v.used)v.back=null;else opened({pages:sizes.length,sizes},at)}
   // How many pages there are is known only now.
   if(paper.full)for(const [n,p] of v.pictures)if(p.slide?.counts)paper.dirty.add(n);
   soon();
  }
  seek();
 }
 // Its words for the search in the file, as long as nothing else is to do.
 function read(){
  clearTimeout(counting);if(v.closed||!paper?.begun)return;
  if(busy()){counting=setTimeout(read,CALM/2);return}
  for(const until=clock()+SOME_WORDS;paper.read<v.sizes.length&&clock()<until;paper.read++){textOf(paper.read);if(!v.pictures.get(paper.read)?.found)match(paper.read)}
  if(paper.read<v.sizes.length)counting=setTimeout(read,8);else if(paper.full&&!v.counted){v.counted=v.all=true;tells()}
  counter();
 }
 function stand(n){
  const form=slow.get(slowly(n))||0,size=paper.kit.pages[n].size;
  stands({page:n+1,slide:true,pictures:{}},form>1?kit.spoken(textOf(n).split('\n'),size,()=>{match(n);ink(n)},'page'):paper.kit.show(n,form>0));
  // Pictures of pages that are far away are let go.
  const near=new Set([...v.pictures.values()].flatMap(p=>[...p.slide?.wants.keys()||[]]));
  for(const k of Object.keys(paper.kit.pictures))if(!near.has(+k)){delete paper.kit.pictures[k];paper.asked.delete(+k)}
 }
 // One page after the other, those in sight first; then the pictures on them, as sharp as they are shown.
 function lays(order,seen){
  for(const n of [...paper.dirty]){paper.dirty.delete(n);if(!v.pictures.has(n))continue;if(v.shown.has(n))stand(n);else v.pictures.delete(n)}
  const next=order.find(n=>!v.pictures.has(n));
  if(next!==undefined){paper.lacks=true;stand(next);soon();if(seen.includes(next))return}
  if(v.zooming)return;
  const fine=dots()*(file.small||1),pages=[];
  for(const n of order)for(const [page,wide] of v.pictures.get(n)?.slide?.wants||[]){
   const width=clamp(Math.ceil(wide*scale(n)*fine),8,4096),had=paper.asked.get(page);
   if(had&&(had.width>=width||had.width>=had.wide)||pages.some(p=>p.page===page&&p.width>=width))continue;
   pages.push({page,width});
  }
  paper.lacks=pages.length>0;
  if(!pages.length)return release();
  if(!v.linked)return start();
  const some=pages.slice(0,WANTS),key=JSON.stringify(some);if(key!==v.wanted){v.wanted=key;send({op:'want',view:id(),pages:some})}
 }
 // Another place of the same file: the page that says it.
 function whereabouts(at){
  const until=clock()+LOOK,look=looking(at?.lines);
  return [...v.sizes.keys()].find(n=>(v.texts.has(n)||clock()<until)&&look.at(n))??look.best();
 }
 function pictured({page,asked,picture:p}){
  if(!paper)return;const {kit:{pictures}}=paper;v.wanted='';paper.asked.set(page,{width:asked,wide:p?.wide||0});
  const here=()=>{if(v.closed||!paper)return;for(const [n,q] of v.pictures)if(q.slide?.wants.has(page))paper.dirty.add(n);soon()};
  if(!p){pictures[page]=null;here();return}
  picture(p,(_,url)=>{pictures[page]={url,wide:p.wide,high:p.high};here()});
 }

 // ---- pages in sight
 let frame=0,settle=0,ahead=0,counting=0;
 const soon=()=>{if(!frame)frame=requestAnimationFrame(()=>{frame=0;paint()})};
 function paint(){
  if(v.closed||v.failed||!v.sizes.length||v.level==='off'||!seen())return;
  const y=scroll.scrollTop,h=scroll.clientHeight,a=top(),b=pageAt(y+h);
  const near=new Set();for(let n=Math.max(0,a-2);n<=Math.min(v.sizes.length-1,b+3);n++)near.add(n);
  for(const [n,box] of v.shown)if(!near.has(n)){box.remove();v.shown.delete(n)}
  for(const n of near){
   let box=v.shown.get(n);
   // What costs much stands only while it is in sight: all that stands is laid out again and again.
   if((n<a||n>b)&&v.pictures.get(n)?.cost>COSTLY){box?.remove();v.shown.delete(n);continue}
   if(!box){
    box=make('section','fvPage');box.setAttribute('aria-label',leaf(n+1));
    v.shown.set(n,box);
    const after=[...v.shown.keys()].filter(k=>k>n).sort((x,z)=>x-z)[0];
    sheet.insertBefore(box,after===undefined?null:v.shown.get(after));
    dress(n);
   }
   const [w,t]=v.sizes[n],s=scale(n);
   Object.assign(box.style,{left:Math.round((v.width-w*s)/2)+'px',top:v.top[n]+'px',width:w*s+'px',height:t*s+'px'});
  }
  v.stood=place();if(v.pictures.size)readies();want(a,b);counter();
 }
 // Pages in sight that are not there, or not of the file as it is now.
 const lacks=(a=top(),b=pageAt(scroll.scrollTop+scroll.clientHeight))=>{for(let n=a;n<=b;n++)if(!v.pictures.has(n)||v.pictures.get(n).old)return true;return false};
 function want(a,b){
  if(paper)return lays([...Array(b-a+1).keys()].map(k=>a+k).concat(v.level==='live'&&!busy()?[b+1,a-1].filter(n=>n>=0&&n<v.sizes.length):[]),[...Array(b-a+1).keys()].map(k=>a+k));
  // At rest, but never with an empty page in sight; one that is compared goes along with the other, with the keyboard elsewhere.
  if(!v.linked){if(v.ready&&lacks(a,b)){if(v.level==='still')start();else if(v.pair)wake()}return}
  const order=[];for(let n=a;n<=b;n++)order.push(n);
  // Ahead of the hand: two pages the way it goes, one behind once it rests.
  if(v.level==='live'&&(busy()||!order.every(n=>v.pictures.has(n)))){clearTimeout(ahead);ahead=setTimeout(soon,CALM/2)}
  else if(v.level==='live')for(const n of v.up?[a-1,a-2,...(v.moving?[]:[b+1])]:[b+1,b+2,...(v.moving?[]:[a-1])])if(n>=0&&n<v.sizes.length)order.push(n);
  // What took too long on a card is asked for smaller: rather that than nothing.
  const fine=dots()*(file.small||1),pages=[],least=w=>v.level==='live'?w:Math.max(Math.min(w,SMALL),w>>v.slow);
  for(const n of order){
   const width=clamp(least(Math.round(raw(n)[0]*scale(n)*fine)),40,file.kind==='pdf'?3000:4096),had=v.pictures.get(n);
   // One a little larger is only made smaller, not drawn again.
   if(had&&!had.old&&(had.error||had.plain||had.asked>=width&&had.asked<=width*1.2))continue;
   if(had&&v.zooming)continue;
   pages.push({page:n+1,width});
  }
  const key=JSON.stringify(pages);
  if(key!==v.wanted&&(pages.length||v.wanted!=='[]')){v.wanted=key;send({op:'want',view:id(),pages:pages.map(p=>v.again.has(p.page)?{...p,again:true}:p)});v.again.clear()}
 }
 function arrived(data){
  const n=data.page-1,changed=()=>{if(!v.closed&&v.pictures.has(n)){match(n);ink(n)}};
  const more=file.kind==='pptx'?(data.read||[]).map(l=>l[0]):[];
  if(data.slide){const built=draws(id());(slow.has(slowly(n))||mass(data.slide,WHOLE)>WHOLE?Promise.resolve(null):kit.built(data,changed)).then(slide=>{if(!v.closed)stands(data,slide||kit.spoken(kit.said(data.slide.items,[...data.slide.notes,...data.slide.unseen||[],...more]),data.slide.size,changed))}).finally(built)}
  else if((data.lines?.length||more.length)&&v.sizes[n])stands({...data,error:null,slide:true,pictures:{}},kit.spoken([...data.lines||[],...more],v.sizes[n],changed));
  else if(data.error)stands(data);else picture(data,image=>{if(!v.closed)stands(data,image)});
 }
 function stands(data,image){
  const n=data.page-1;if(!v.sizes[n]||v.level==='off')return;
  v.wanted='';
  // On a card it is asked for again a little later, once others had their turn.
  if(data.error&&data.again&&v.level!=='live'&&v.slow<TRIES){v.slow++;unlink();setTimeout(()=>{if(!v.closed&&v.level!=='off'&&!v.linked&&lacks())start()},PAUSE);return}
  if(data.error)v.pictures.set(n,{error:data.error,asked:data.asked,again:data.again});
  else if(data.slide){
   // Without a picture on it a slide is as sharp at every size.
   const had=v.pictures.get(n),plain=!Object.keys(data.pictures||{}).length;v.pictures.delete(n);
   v.pictures.set(n,{image:image.element,slide:image,read:data.read,scan:false,plain,asked:data.asked,w:image.size[0],h:image.size[1],words:[],text:'',from:[]});
   if(had?.slide?.notes?.isOpen())image.notes?.open(true);
  }else{
   v.pictures.delete(n);const up=upright(data,image,v.upright.get(n));image=up.image;data={...up.data,scan:!data.words.some(w=>w.seen)};
   if(!v.upright.has(n)&&data.scan){
    v.upright.set(n,up.k);
    if(up.k%2){const at=place();v.sizes[n]=[v.sizes[n][1],v.sizes[n][0]];lay();if(at.page!==n+1)put(at)}
   }
   const all=wordsOn(data),{text,from}=joined(all);
   v.pictures.set(n,{image,scan:data.scan,asked:data.asked,w:data.width,h:data.height,words:all,text,from});
   match(n);
  }
  const here=pageAt(scroll.scrollTop);
  if(v.pictures.size>KEPT)for(const k of [...v.pictures.keys()].sort((x,z)=>Math.abs(z-here)-Math.abs(x-here)).slice(0,v.pictures.size-KEPT))if(!v.shown.has(k))v.pictures.delete(k);
  dress(n);
  if(v.cut)lands(n);
  readies();
  lands(n);
  release();
  soon();
 }
 // The file stands as soon as the page to be read does: another one, drawn before it, is not what is in sight.
 function readies(){
  if(v.ready)return;const a=top(),b=pageAt(scroll.scrollTop+scroll.clientHeight),n=v.first!==null&&v.first>=a&&v.first<=b?v.first:reading();
  if(seen()&&!v.pictures.has(n))return;
  v.ready=true;note.hidden=true;root.classList.add('fvReady');say('ready',{pages:v.pages,landed:v.landed||'exact'});if(v.re||v.pair)seek();
 }
 // The page to begin with: once all of it is there, to the match in it.
 function lands(n){
  const p=v.pictures.get(n);if(v.first===null||n!==v.first||p?.coming)return;
  v.first=null;if(p.found?.length)v.pick=shownIn(p,p.spans,p.found,file.at?.lines,v.re);landOn(n);
 }
 // Standing still needs no helper: it goes back as soon as the pages in sight are there, and all its words where it is compared.
 function release(){
  if(!v.linked||!v.sizes.length||(v.level==='live'&&(!v.rest||!paper&&v.pair&&!v.counted))||paper&&!paper.fed)return;
  if(!seen()||!(paper?paper.lacks:lacks()))unlink();
 }
 // Everything a page shows: its picture, its marks, its words.
 function dress(n){
  const box=v.shown.get(n),p=v.pictures.get(n);if(!box)return;
  if(!p){box.replaceChildren();return}
  if(p.error){
   // Where it only took too long: asked for by hand it has all its time once more. A file of one page has its other way too.
   const again=p.again&&(()=>{v.pictures.delete(n);v.again.add(n+1);dress(n);scroll.focus({preventScroll:true});v.wanted='';if(v.linked)soon();else wake()}),live=v.level==='live';
   box.replaceChildren(unshown(make('div','fvNote'+(p.again?' slow':'')),told(p.error),'',live&&v.pages===1&&on.first,live&&again&&{name:t('Try again'),run:again}));
   return;
  }
  // What is much is put out of sight before it stands anywhere: else all of it is laid out here at once.
  const marks=make('div','fvMarks'),begin=p.slide&&!p.watched?comes(n,p):null;p.marks=marks;
  face(n).replaceChildren(p.image,marks);drawnOver(n);
  if(p.slide){
   // Its words can be measured only here, where it stands.
   v.shown.get(n).style.setProperty('--scale',scale(n));
   if(begin)begin();else if(p.goes)p.goes();else if(!p.found)match(n);
  }else covers();
  // A video that can't be played here stands as one still moment; its own program plays it.
  if(file.kind==='video'&&on.first?.id==='original'){
   [...box.children].find(x=>x.classList.contains('fvPlay'))?.remove();
   const b=make('button','fvPlay');b.type='button';b.setAttribute('aria-label',t('Play'));b.dataset.tip=t('Play in your video program');b.onclick=()=>on.first.run();box.append(b);
  }
  ink(n);
 }
 // What a page costs is weighed before (see slide.js). For what nobody thought of it is measured
 // too. A page with much on it comes in pieces, each as large as the last one was quick. Once they
 // have held the window for longer than DEAR, all that stands is measured once more by itself: a
 // busy computer, or a font looked for the first time, is no reason. If it is as slow again, the
 // page is shown simpler, and in the end as its words, now and whenever the file is shown.
 function comes(n,p){
  const root=[...p.image.children].find(x=>x.classList.contains('fvFace'))||p.image,parts=[],ends=[],now=()=>performance.now();
  const easy=heft(root)<=EASY&&(p.slide.price||0)<=PRICE&&(p.slide.things?.length||0)<=FEW;
  let at=0,room=FIRST,spent=0,tries=0,free=()=>{};p.watched=true;p.coming=!easy;
  if(!easy){for(const x of root.children)units(x,parts,ends);for(const x of parts){x.stood=x.style.display||'';x.style.display='none'}p.found=[];p.spans=[];p.words=[];p.from=[];p.text=''}
  // Its words can be measured only where they stand.
  const whole=()=>{p.words=[...p.slide.words(),...inPicture(p.read,p.slide.photo,p.slide.size)];Object.assign(p,joined(p.words));match(n)};
  const gone=()=>v.closed||v.pictures.get(n)!==p,flush=()=>root.getBoundingClientRect();
  const mine={ok:()=>!gone()&&v.shown.has(n)&&seen()},done=()=>{if(holds===mine)holds=null};
  const ended=()=>{done();p.goes=null;p.cost=spent;free();if(p.coming){p.coming=false;whole();ink(n);lands(n);counter()}};
  // Out of sight nothing can be measured: it goes on when it is shown again.
  const go=f=>{p.goes=null;if(gone())return void free();if(!v.shown.has(n)||!seen()){free();p.goes=()=>{free=draws(id());go(f)};return}if(p.coming){if(!holds?.ok())holds=mine;if(holds!==mine||busy())return void setTimeout(()=>go(f),60)}f()};
  const over=()=>{done();
   if(p.slide.spoken){slow.set(slowly(n),Math.max(slow.get(slowly(n))||0,2));for(const x of parts.slice(at))x.remove();p.image.append(make('span','fvUnseen low',t('Not everything is shown')));return ended()}
   const plain=paper&&!slow.has(slowly(n))&&root.querySelectorAll('.fvThing').length>0;slow.set(slowly(n),plain?1:2);slow.set(slowly(-1),(slow.get(slowly(-1))||0)+1);free();
   if(paper)stand(n);else stands({page:n+1,slide:true,pictures:{},asked:p.asked},kit.spoken([...kit.saidIn(p.image),...(p.read||[]).map(l=>l[0])],[p.w,p.h],()=>{match(n);ink(n)}));
  };
  const once=()=>{root.style.display='none';flush();const from=now();root.style.display='';flush();const took=now()-from;painted(most=>{const cost=took+Math.max(0,most-FRAME);if(cost>DEAR/2||tries++>2)return gone()?free():over();spent=cost;at<parts.length?go(next):ended()})};
  function next(){
   const from=now();let some=0;
   if(easy)p.slide.fit();
   else{do{const x=parts[at++];x.style.display=x.stood;some+=x.heft}while(at<parts.length&&some+parts[at].heft<=room);while(ends[0]?.[0]<=at)kit.fitting(ends.shift()[1]).fit()}
   flush();let took=now()-from;if(easy)whole();
   painted(most=>{
    took+=Math.max(0,most-FRAME);spent+=took;if(gone())return free();
    room=some*clamp(AIM/Math.max(took,1),.2,2);if(spent>DEAR)return go(once);
    if(at>=parts.length)return ended();
    go(next);
   });
  }
  // A file of which some pages were too slow already is not tried again with the next heavy one.
  const hopeless=parts.some(x=>x.heft>EASY*2)||!easy&&!p.slide.spoken&&slow.get(slowly(-1))>=SEVERAL;
  // The empty page is painted first: its pictures are loaded before anything asks for them.
  return ()=>{free=draws(id());if(hopeless)go(over);else if(easy)next();else painted(()=>go(next))};
 }
 // The words to select are many small pieces: they wait until the hand rests and nobody types,
 // and come for the pages in sight, some at a time. Under the pointer they come at once.
 // What a person drew on the page (look/ink.js) lies over all of it, and is no part of the file.
 v.strokes=file.strokes||[];
 function drawnOver(n){
  const box=v.shown.get(n),p=v.pictures.get(n);if(!box||!paperOf(n))return;p.ink?.remove();p.ink=null;
  const own=v.strokes.filter(one=>one.page===n+1);if(!own.length)return;
  const [w,h]=raw(n);p.ink=Ink.page(own,{turn:v.upright.get(n)||0,ratio:h/w});p.marks.after(p.ink);
 }
 // A page that stands as it looks can be drawn on. Its words alone, set for the width there is, can't.
 const paperOf=n=>{const p=v.pictures.get(n);return !!p&&!p.error&&!p.slide?.spoken&&!paper&&!!v.sizes[n]};
 // Where a page stands in the window and how it lies there; its lines of words with `lines`, in shares of it.
 function sheetAt(n,lines){
  if(!v.shown.has(n)||!paperOf(n)||!seen())return null;const s=scale(n),r=scroll.getBoundingClientRect(),[w,h]=v.sizes[n],[a,b]=raw(n),p=v.pictures.get(n);
  return {page:n+1,x:r.left+(v.width-w*s)/2-scroll.scrollLeft,y:r.top+v.top[n]-scroll.scrollTop,w:w*s,h:h*s,turn:((v.upright.get(n)||0)+(v.turns.get(n)||0))%4,ratio:b/a,
   ...(lines?{words:(p.words||[]).filter(x=>x.seen!==false).map(x=>lies(n,p,x.rect))}:{})};
 }
 const bare=n=>{const p=v.pictures.get(n);return v.level!=='still'&&v.shown.has(n)&&!!p?.marks&&!p.slide&&(p.layer?.parentElement!==face(n)||p.laid<p.words.length)};
 function cover(n,most=Infinity){
  if(!bare(n))return;const p=v.pictures.get(n),box=face(n);
  if(!p.layer){p.layer=make('div','fvWords');p.laid=0}
  if(p.laid<p.words.length){p.layer.append(...words(p,p.words.slice(p.laid,p.laid+most)));p.laid=Math.min(p.words.length,p.laid+most)}
  if(p.layer.parentElement!==box)box.append(p.layer);
 }
 let laying=0;
 function covers(wait=250){
  clearTimeout(laying);laying=setTimeout(()=>{
   if(v.closed||v.moving||v.level==='off'||!v.sizes.length)return;
   if(busy())return covers();
   for(let n=top(),b=pageAt(scroll.scrollTop+scroll.clientHeight);n<=b;n++)if(bare(n)){cover(n,SOME);return covers(30)}
  },wait);
 }
 const under=ev=>{const box=ev.target.closest?.('.fvPage');if(box&&!v.moving)for(const [n,b] of v.shown)if(b===box)cover(n)};
 scroll.addEventListener('pointerdown',under);scroll.addEventListener('pointermove',ev=>{if(!busy())under(ev)},{passive:true});
 function words(p,some){
  const layer=[];
  const pc=(a,b)=>(a/b*100).toFixed(3)+'%';
  for(const w of some){
   const [l,t,r,b]=w.rect,s=make('span','',w.text);
   s.dataset.gap=w.before;
   s.style.left=pc(l,p.w);s.style.top=pc(t,p.h);s.style.width=pc(r-l,p.w);s.style.height=pc(b-t,p.h);
   // Sizes in shares of the page's width, so zooming needs no new layer.
   s.style.fontSize='calc(var(--page) * '+((b-t)*.92/p.w).toFixed(6)+')';
   if(ruler&&w.edges.length>1){
    ruler.font='100px sans-serif';
    const own=ruler.measureText(w.text).width*(b-t)*.92/100;
    if(own>0)s.style.transform='scaleX('+((r-l)/own).toFixed(4)+')';
   }
   layer.push(s);
  }
  return layer;
 }
 function ink(n){
  const p=v.pictures.get(n);if(!p?.marks)return;
  const box=v.shown.get(n);box?.style.setProperty('--page',flat(n)[0]*scale(n)+'px');box?.style.setProperty('--scale',scale(n));
  // Marks in the notes of a slide show only in the part of them that is open.
  const notes=p.slide?.notes,pane=notes?.isOpen()&&insides(p,notes.panel);
  const lit=p.slide&&lights();for(const r of p.lit||[])lit?.delete(r);p.lit=[];
  p.marks.classList.toggle('quoted',!!v.re?.exact&&!v.re.typed);
  p.marks.replaceChildren(...(p.found||[]).flatMap((m,k)=>{const own=lit?lettersIn(p.words,p.from,p.spans[k]):[];for(const r of own){lit.add(r);p.lit.push(r)}return m.filter(x=>!x[5]||pane&&x[1]>=pane[1]-1&&x[3]<=pane[3]+1).map(([l,t,r,b,dark])=>{
   const i=make('i',(v.at&&v.at[0]===n&&v.at[1]===k?'here':'')+(dark?' dark':'')+(own.length?' lit':''));
   i.style.left=l/p.w*100+'%';i.style.top=t/p.h*100+'%';i.style.width=(r-l)/p.w*100+'%';i.style.height=(b-t)/p.h*100+'%';
   return i;
  })}),...otherwise(n,p));
  if(v.due?.part===n&&!p.coming){const {n:no,down}=v.due;v.due=null;bring1(no,down);v.pair?.stood()}else if(v.pair&&p.text!==undefined&&!p.met){p.met=true;v.pair.stood()}
 }

 // ---- beside another file: what this one says, page by page, and what is different in it
 function tells(){
  if(!v.pair)return;if(v.failed||file.kind==='video')return v.pair.said({kind:file.kind,parts:[]});if(!v.counted||!v.sizes.length)return v.pair.said(null);
  const cut=!v.all;v.pair.said({kind:file.kind,pages:true,cut,rough:file.kind==='picture'||[...v.pictures.values()].some(p=>p.scan),
   parts:[...v.sizes.map((_,n)=>({text:v.texts.get(n)??v.pictures.get(n)?.text??'',...v.rims.has(n)?{rim:v.rims.get(n)}:{}})),...cut?[{text:'',gap:true}]:[]]});
 }
 // The same words as they are drawn: a page can say them in another order, or a few of them not at all.
 const drawnAs=(n,p)=>{const own=v.others?.get(n);if(!own||p.coming)return [];if(p.others?.of!==own||p.others.text!==p.text)p.others={of:own,text:p.text,list:FileView.differ.reread(v.texts.get(n)??p.text,p.text,own)};return p.others.list};
 function boxOf(p,d){
  if(d.to>d.from)return strips(boxes(p.words,p.from,[d.from,d.to]));
  for(const [at,x] of [[d.from,0],[d.from-1,2]]){if(at<0||!p.from[at])continue;const b=boxes(p.words,p.from,[at,at+1])[0];if(b)return [[b[x],b[1],b[x],b[3],false,b[5]]]}
  return [];
 }
 function otherwise(n,p){
  const notes=p.slide?.notes,open=notes?.isOpen();
  return drawnAs(n,p).flatMap(d=>boxOf(p,d).filter(b=>!b[5]||open).map(([l,t,r,b])=>{const i=differs(d,v.now,'i');Object.assign(i.style,{left:l/p.w*100+'%',top:t/p.h*100+'%',width:(r-l)/p.w*100+'%',height:(b-t)/p.h*100+'%'});return i}));
 }
 function other1(list){v.others=byPart(list);v.now=0;v.due=null;for(const n of v.shown.keys())ink(n)}
 function bring1(no,down){
  if(!v.others||!v.sizes.length)return null;v.now=no;nowOf(sheet,no);let n=null;for(const [p,own] of v.others)if(own.some(d=>d.n===no)&&(n===null||p<n))n=p;if(n===null||!v.sizes[n])return null;
  const p=v.pictures.get(n),d=v.others.get(n).find(d=>d.n===no),there=p&&!p.error&&!p.coming&&p.marks?.isConnected!==false&&p.text!==undefined;let box=null;
  if(there){const own=drawnAs(n,p).filter(d=>d.n===no),notes=p.slide?.notes;box=own.flatMap(d=>boxOf(p,d))[0];if(box?.[5]&&!notes.isOpen())notes.open(true)}
  const [w,h]=v.sizes[n],s=scale(n),[l,t,r]=box?lies(n,p,box):[0,share(n,d.from),0];if(!there)v.due={part:n,n:no,down};
  scroll.scrollTop=v.top[n]+t*h*s-down;const left=(v.width-w*s)/2;if(box&&(left+r*w*s>scroll.scrollLeft+scroll.clientWidth||left+l*w*s<scroll.scrollLeft))scroll.scrollLeft=left+l*w*s-scroll.clientWidth*.3;
  soon();return v.top[n]+t*h*s-scroll.scrollTop;
 }
 // How far down a page some of its letters stand, and the other way round: by its words once they
 // are here, else about. Of several columns the first one that goes on downwards counts.
 function steps(n){
  const p=v.pictures.get(n);if(!p||p.error||p.coming||!p.words?.length||v.turns.get(n)||!v.shown.has(n))return null;if(p.steps?.text===p.text)return p.steps;
  const at=new Map();p.from.forEach((f,i)=>{if(f&&!at.has(f[0]))at.set(f[0],i)});const all=[];let low=-1;
  p.words.forEach((w,i)=>{if(!w.seen||w.aside||!at.has(i))return;const [,t,,b]=w.rect;if(t>low){all.push([t/p.h,at.get(i),b/p.h]);low=t+(b-t)*.6}});
  if(all.length)all.push([all.at(-1)[2],p.text.length,1]);return p.steps={text:p.text,all,long:p.text.length};
 }
 const long=n=>(v.texts.get(n)??v.pictures.get(n)?.text??'').length;
 const between=(all,x,y,want)=>{let a=0,b=all.length-1;while(a<b){const q=(a+b+1)>>1;if(all[q][x]<=want)a=q;else b=q-1}const p=all[a],q=all[a+1];return !q||want<=p[x]?p[y]:p[y]+(want-p[x])/((q[x]-p[x])||1)*(q[y]-p[y])};
 function share(n,at){const s=steps(n),own=long(n)||1;return s?.all.length?between(s.all,1,0,at/own*s.long):clamp(at/own,0,1)}
 function spot(down){
  if(!v.sizes.length||!seen())return null;const at=scroll.scrollTop+down,n=pageAt(at),y=clamp((at-v.top[n])/(v.sizes[n][1]*scale(n)),0,1),s=steps(n),own=long(n);
  return {part:n,at:s?.all.length?between(s.all,0,1,y)/(s.long||1)*own:y*own};
 }
 function standAt(to,down){
  if(!v.sizes[to.part]||!seen())return;scroll.scrollTop=v.top[to.part]+share(to.part,to.at)*v.sizes[to.part][1]*scale(to.part)-down;soon();
 }
 // Of a picture: how large it stands beside its place, and what of it is in the middle.
 const fits=n=>{const [w,h]=v.sizes[n];return Math.min(room()/w,(scroll.clientHeight-2*GAP)/h,LARGE)};
 function framing(to){
  if(file.kind!=='picture'||!v.sizes.length||!seen())return null;const n=to?clamp(to.page,0,v.sizes.length-1):reading();
  if(to){const z=clamp(to.zoom*fits(n),LEAST,MOST);v.whole=to.zoom===1;v.zoom=v.whole?0:z;lay()}
  const [w,h]=v.sizes[n],s=scale(n),left=(v.width-w*s)/2,W=scroll.clientWidth,H=scroll.clientHeight;
  if(!to)return {page:n,zoom:s/fits(n),x:(scroll.scrollLeft+W/2-left)/(w*s),y:(scroll.scrollTop+H/2-v.top[n])/(h*s)};
  scroll.scrollLeft=left+to.x*w*s-W/2;scroll.scrollTop=v.top[n]+to.y*h*s-H/2;for(const k of v.shown.keys())ink(k);v.zooming=true;clearTimeout(settle);settle=setTimeout(()=>{v.zooming=false;v.wanted='';soon();moved()},140);paint();return to;
 }

 // The page as it stands, for a card that shows a part of it: its size, its words, what was found there and which of it is
 // meant, where anything stands on it, and the picture where it is nothing but one. `near`: only with that in sight.
 function shot(near){
  const n=v.at?.[0]??(v.cut?cutAt():top()),p=v.pictures.get(n);if(!p||p.error||p.coming||p.slide?.spoken||!v.sizes[n]||v.turns.get(n))return null;
  const [w,h]=v.sizes[n],hit=v.at?.[0]===n?p.found?.[v.at[1]]:null;
  if(near){
   if(!hit||hit[0][5])return null;const s=scale(n),y=v.top[n]+hit[0][1]/p.h*h*s;
   if(y<scroll.scrollTop||y>scroll.scrollTop+scroll.clientHeight)return null;
  }
  return {page:n+1,ratio:h/w,w:p.w,h:p.h,up:v.upright.get(n)||0,image:p.slide?null:p.image,words:(p.words||[]).filter(x=>x.seen!==false&&!x.aside).map(x=>x.rect),found:p.found||[],at:hit?v.at[1]:-1,box:p.slide?standing(p.image):inked(p.image)};
 }

 // Where a part of a slide stands on it, in its own measure.
 function insides(p,el){const o=p.image.getBoundingClientRect(),k=o.width/p.w||1,r=el.getBoundingClientRect();return [r.left-o.left,r.top-o.top,r.right-o.left,r.bottom-o.top].map(x=>x/k)}

 // ---- matches
 function match(n){
  const p=v.pictures.get(n);
  if(p&&!p.error){const all=found(p.text,v.re).map(m=>[boxes(p.words,p.from,m),m]).filter(([b])=>b.length);p.found=all.map(([b])=>v.re?.exact?strips(b):b);p.spans=all.map(([,m])=>m);v.counts.set(n,p.found.length)}
  else if(v.texts.has(n))v.counts.set(n,found(v.texts.get(n),v.re).length);
 }
 function seek(){
  if(v.level==='still')return;
  v.counted=false;clearTimeout(counting);if(paper)return void((v.re||v.pair)&&read());if(v.closed||!v.sizes.length)return;if(!v.linked)return v.pair&&wake();
  if(busy()){counting=setTimeout(seek,CALM/2);return}
  send({op:'seek',view:id(),from:pageAt(scroll.scrollTop)+1});
 }
 function recount(){
  v.counts.clear();v.at=null;
  for(const n of new Set([...v.texts.keys(),...v.pictures.keys()]))match(n);
  for(const n of v.shown.keys())ink(n);
  if(v.re&&(paper||!v.texts.size)&&v.ready)seek();
  counter();
 }
 const total=()=>{let sum=0;for(const c of v.counts.values())sum+=c;return sum};
 function rank(){if(!v.at)return 0;let sum=v.at[1]+1;for(const [n,c] of v.counts)if(n<v.at[0])sum+=c;return sum}
 function landOn(n){
  if(v.cut){v.at=[n,v.pick??0];return}
  const p=v.pictures.get(n);if(!p?.found?.length)return;
  if(!seen()){v.owed=[n,v.pick];return}
  v.at=[n,clamp(v.pick??0,0,p.found.length-1)];v.pick=null;
  if(v.pickLast){v.at[1]=p.found.length-1;v.pickLast=false}
  if(p.found[v.at[1]][0][5]&&!p.slide.notes.isOpen())p.slide.notes.open(true);
  if(p.found[v.at[1]][0][5]){const pane=p.slide.notes.panel,[,a,,c]=insides(p,pane),[,t]=p.found[v.at[1]][0];if(t<a||t>c-20){pane.scrollTop+=t-a-30;match(n)}}
  ink(n);
  const [l,t,r,b]=lies(n,p,p.found[v.at[1]][0]),s=v.sizes[n][1]*scale(n),y=v.top[n]+t*s;
  const from=scroll.scrollTop,h=scroll.clientHeight;
  if(y<from+40||y+(b-t)*s>from+h-70||v.fresh)scroll.scrollTop=y-h*.3;
  v.fresh=false;
  const sx=v.sizes[n][0]*scale(n),left=(v.width-v.sizes[n][0]*scale(n))/2;
  if(left+r*sx>scroll.scrollLeft+scroll.clientWidth||left+l*sx<scroll.scrollLeft)scroll.scrollLeft=left+l*sx-scroll.clientWidth*.3;
  counter();
 }
 function step(by){
  wake();
  const pages=[...v.counts].filter(([,c])=>c).map(([n])=>n).sort((a,b)=>a-b);if(!pages.length)return;
  let [n,k]=v.at||[reading(),by>0?-1:0];
  const count=v.counts.get(n)||0;
  if(k+by>=0&&k+by<count)k+=by;
  else{
   const next=by>0?pages.find(p=>p>n)??pages[0]:[...pages].reverse().find(p=>p<n)??pages.at(-1);
   n=next;k=by>0?0:-1;
  }
  const was=v.at?.[0];
  v.pick=Math.max(0,k);v.pickLast=k<0;
  const there=v.pictures.get(n);jump(()=>{if(!there?.found||there.coming){v.first=n;v.at=null;scroll.scrollTop=v.top[n]-GAP}else landOn(n)});
  if(was!==undefined&&was!==n)ink(was);
  soon();
 }

 function counter(){
  if(v.failed||!v.sizes.length)return;bar.hidden=v.level!=='live';
  show({page:v.pages>1?leaf(numbered()+1,paper&&!paper.full?0:v.pages):'',any:!!v.re&&(total()||v.counted&&field.value),count:total(),at:v.at?rank():0,more:!v.counted||!v.all,scan:scan(reading())});
 }

 // ---- zoom keeps the point under the hand, or the middle, where it is
 // Without a pointer the chosen match stays where it is, if it is in sight.
 function middle(){
  const p=v.at&&v.pictures.get(v.at[0]),box=p?.found?.[v.at[1]]?.[0];
  if(box){
   const n=v.at[0],s=scale(n),[w,h]=v.sizes[n],[l,t,r,b]=lies(n,p,box),x=(v.width-w*s)/2+(l+r)/2*w*s-scroll.scrollLeft,y=v.top[n]+(t+b)/2*h*s-scroll.scrollTop;
   if(x>=0&&x<=scroll.clientWidth&&y>=0&&y<=scroll.clientHeight)return [x,y];
  }
  return [scroll.clientWidth/2,scroll.clientHeight/3];
 }
 function zoom(how,x,y){
  if(!v.sizes.length)return;
  if(x===undefined)[x,y]=middle();
  const n=pageAt(scroll.scrollTop+y),old=scale(n),dy=(scroll.scrollTop+y-v.top[n])/old,dx=(scroll.scrollLeft+x-v.width/2)/old;
  const factor=how==='in'?1.15:how==='out'?1/1.15:typeof how==='number'?how:0;
  // Fit goes to the width first, and from there to the whole page and back.
  v.whole=!factor&&!v.zoom&&!v.whole;v.zoom=factor?clamp(old*factor,LEAST,MOST):0;
  lay();scroll.scrollTop=v.top[n]+dy*scale(n)-y;scroll.scrollLeft=v.width/2+dx*scale(n)-x;
  v.zooming=true;clearTimeout(settle);settle=setTimeout(()=>{v.zooming=false;v.wanted='';soon();moved()},140);
  for(const k of v.shown.keys())ink(k);
  paint();v.pair?.moved();
 }
 let stillMoving=0;
 let lastY=0;
 scroll.addEventListener('scroll',()=>{if(!seen())return;if(!v.linked&&v.level==='live'&&v.ready&&document.activeElement&&root.contains(document.activeElement))wake();v.up=scroll.scrollTop<lastY;lastY=scroll.scrollTop;v.moving=true;clearTimeout(stillMoving);stillMoving=setTimeout(()=>{v.moving=false;covers(0);soon()},120);soon();moved();v.pair?.moved()},{passive:true});
 // Between the words of a page there is nothing to take hold of, and the browser would jump to its
 // beginning there. So the hand holds on to the nearest word, and to the nearest letter in it.
 function nearest(x,y){
  let best=null;
  for(const [n,box] of v.shown){
   const p=v.pictures.get(n);if(!p?.layer||!p.laid||p.layer.parentElement!==face(n))continue;
   const r=p.layer.getBoundingClientRect(),off=Math.max(r.top-y,0,y-r.bottom);if(!r.width||best&&off>best.off)continue;
   const px=(x-r.left)/r.width*p.w,py=(y-r.top)/r.height*p.h;
   for(let i=0;i<p.laid;i++){
    const [l,t,rr,b]=p.words[i].rect,dx=Math.max(l-px,0,px-rr),dy=Math.max(t-py,0,py-b),d=dx+dy*3;
    if(!best||off<best.off||d<best.d)best={off,d,p,i,px};
   }
  }
  const text=best?.p.layer.children[best.i]?.firstChild;if(!text)return null;
  const {text:said,edges,rect:[l,,r]}=best.p.words[best.i],cuts=edges.length>1?edges:[l,r];let k=0,at=0;
  for(const c of said){const a=cuts[k],b=cuts[k+1]??r;if(best.px<(a+b)/2)break;at+=c.length;k++}
  return {node:text,at:Math.min(at,text.length)};
 }
 let hand=null,rolling=0;
 function reach(){
  const to=hand&&nearest(hand.x,hand.y);if(!to)return;
  getSelection().setBaseAndExtent(hand.from.node,hand.from.at,to.node,to.at);
 }
 function rolls(){
  const r=scroll.getBoundingClientRect(),by=hand?.moved?Math.min(0,hand.y-r.top)+Math.max(0,hand.y-r.bottom):0;
  if(by)scroll.scrollTop+=Math.max(-40,Math.min(40,by*.4));
  if(hand){rolling=requestAnimationFrame(rolls);if(by)reach()}
 }
 scroll.addEventListener('mousedown',ev=>{
  if(ev.button||ev.detail>1||ev.ctrlKey||ev.altKey||v.level!=='live'||paper||!ev.target.closest('.fvWords')||ev.target.closest('a,button'))return;
  const from=nearest(ev.clientX,ev.clientY);if(!from)return;
  const pick=getSelection(),old=ev.shiftKey&&pick.anchorNode&&scroll.contains(pick.anchorNode)?{node:pick.anchorNode,at:pick.anchorOffset}:null;
  ev.preventDefault();scroll.focus({preventScroll:true});
  hand={from:old||from,x:ev.clientX,y:ev.clientY,moved:!!old};if(old)reach();else pick.removeAllRanges();
  cancelAnimationFrame(rolling);rolling=requestAnimationFrame(rolls);
 });
 const drags=ev=>{if(!hand)return;if(!(ev.buttons&1)){hand=null;return}hand.moved=true;hand.x=ev.clientX;hand.y=ev.clientY;reach()},drops=()=>{hand=null};
 document.addEventListener?.('mousemove',drags);document.addEventListener?.('mouseup',drops);
 // The selected words, with those beside them and the page they begin on.
 function chosen(){
  const range=getSelection()?.rangeCount&&getSelection().getRangeAt(0);if(!range||range.collapsed)return null;
  let words='',before='',after='',page=null;
  for(const s of scroll.querySelectorAll('.fvWords span')){
   if(!s.firstChild)continue;const all=s.textContent,gap=s.dataset.gap||'';
   if(!range.intersectsNode(s)){if(!words)before=(before+gap+all).slice(-200);else if(after.length<200)after+=gap+all;else break;continue}
   const a=range.startContainer===s.firstChild?range.startOffset:0,b=range.endContainer===s.firstChild?range.endOffset:all.length;
   if(!words)before+=gap+all.slice(0,a);
   if(b>a){if(!words){const box=s.closest('.fvPage');for(const [n,o] of v.shown)if(o===box)page=n+1}words+=(words?gap:'')+all.slice(a,b)}
   if(words&&b<all.length)after+=all.slice(b);
  }
  if(words)return {words:parted(words),before:parted(before),after:parted(after),page};
  // Pages built from their own letters are selected as they are.
  const from=range.startContainer.parentElement?.closest('.fvPage');if(!from||!scroll.contains(from))return null;
  for(const [n,o] of v.shown)if(o===from)page=n+1;
  words=String(getSelection()).trim();return words?{words,before,after,page}:null;
 }
 root.addEventListener('copy',ev=>{
  if(ev.target===field)return;
  // Everything chosen: also the pages that are not drawn just now.
  const range=getSelection()?.rangeCount&&getSelection().getRangeAt(0),all=!paper&&v.counted&&range&&range.startContainer===sheet&&range.endContainer===sheet;
  const text=all?[...v.sizes.keys()].map(n=>v.texts.get(n)??v.pictures.get(n)?.text??'').join('\n\n'):!paper&&chosen()?.words;if(text){ev.preventDefault();ev.clipboardData.setData('text/plain',text)}
 });
 const watch=new ResizeObserver(()=>{
  if(!scroll.clientWidth){v.hid=true;return}
  if(v.hid){
   v.hid=false;if(v.closed||!v.sizes.length)return;
   wideWas=scroll.clientWidth;lay();if(v.stood)put(v.stood);for(const k of v.shown.keys())ink(k);
   if(v.owed){const n=v.owed[0];v.pick=v.owed[1];v.owed=null;v.fresh=true;landOn(n)}
   if(!v.linked&&!paper&&lacks())start();v.wanted='';paint();release();return;
  }
  if(v.closed||!v.sizes.length||scroll.clientWidth===wideWas&&(!v.whole&&!photo||scroll.clientHeight===highWas))return soon();
  wideWas=scroll.clientWidth;const at=place();lay();put(at);for(const k of v.shown.keys())ink(k);v.zooming=true;clearTimeout(settle);settle=setTimeout(()=>{v.zooming=false;v.wanted='';soon()},160);paint();
 });

 // ---- from the native side
 v.yield=()=>{v.rest=true;release()};
 function receive(data){
  if(data.op==='opened')v.same=data.same;
  if(data.op==='opened'&&data.paper)sheets(data);
  else if(data.op==='piece'){if(!paper.fed)paper.kit.add(data.blocks)}
  else if(data.op==='beside'){if(!paper.fed){paper.fed=true;paper.kit.end(data.lines)}release()}
  else if(data.op==='picture')pictured(data);
  else if(data.op==='opened')opened(data);
  else if(data.op==='page')arrived(data);
  else if(data.op==='texts'){
   for(const [page,text] of data.texts){const n=page-1,{text:one}=joined([{text,before:'',rect:[],edges:[]}]);v.texts.set(n,one.replace(/(\p{L})-\n(?=\p{Ll})/gu,'$1'));if(!v.pictures.get(n)?.found)match(n)}
   if(data.done){v.counted=true;v.all=data.all;tells();release()}
   // Found by its name alone, a file read meanwhile is opened at its first match, unless somebody reads it already.
   if(v.sought){
    const first=v.at||v.used?undefined:data.texts.map(([page])=>page-1).find(n=>v.counts.get(n));
    if(first!==undefined){v.first=first;v.fresh=true;scroll.scrollTop=v.top[first]-GAP;soon()}
    v.sought=first===undefined&&!data.done;
   }
   counter();
  }else if(data.op==='words'&&instead)instead();
  else return false;
 }
 // `at` is the page to begin with, where the file itself says which.
 function opened(data,at,only){
   note.hidden=true;v.failed=false;
   if(!paper)limits(root,data.limits);const again=at===undefined&&v.sizes.length>0;if(again)v.back=place();
   v.pages=data.pages;v.sizes=data.sizes.map(stood);
   const back=v.back||file.state;
   if(sound(back)){v.zoom=back.zoom;v.whole=!back.zoom&&v.level!=='still'&&itself();v.landed=back.page>v.sizes.length?'near':'exact'}
   // Upright pages, and what was read in a photo, are large enough to read.
   if(!again&&!sound(back))v.whole=itself()&&!(v.re&&file.at?.lines?.length);
   if(!scroll.clientWidth)v.hid=true;
   wideWas=scroll.clientWidth;lay();
   if(sound(back)&&!only)put(back);
   if(!only)v.back=null;
   if(v.cut&&at!==undefined)v.cut={...v.cut,page:at+1};
   if(!sound(back)||only){const n=at??clamp(file.at?.page||1,1,v.sizes.length)-1;put(start0(n));if(v.re&&!only){v.first=n;v.fresh=true}}
   if(again&&(v.re||v.pair))seek();if(v.pair&&(!paper||!v.counted))tells();
   watch.observe(scroll);paint();
 }
 function empty(){leave();paper=null;sheet.replaceChildren();v.shown.clear();v.pictures.clear();v.texts.clear();v.counts.clear();v.rims.clear();v.others=v.due=null;v.counted=false;bar.hidden=true;note.hidden=true}
 // Two files have a helper. A further one takes that of the file used longest ago, which keeps
 // its pages and gets a helper again as soon as somebody uses it.
 function wake(){
  if(v.closed||v.level!=='live')return;
  v.rest=false;if(!v.linked)return start();
  if(awake.at(-1)!==v){drop(awake,v);awake.push(v)}
 }
 function start(){
  awake.push(v);for(const old of awake.slice(0,-LIVE))old.yield();
  v.rest=false;v.wanted='';if(!paper)for(const p of v.pictures.values())p.old=true;link({...(file.pdf?{pdf:file.pdf,...file.within}:{}),...(v.level==='still'?{still:true}:{})})}
 const own={...api};
 return begin({
  // The index holds another reading of the file: its pages stay until they come anew, with the
  // words that are known now. One that could not be shown is asked for again.
  renew(){
   if(v.closed||v.level==='off')return;
   if(v.sizes.length&&!paper){unlink();return start()}
   own.renew();
   v.sought=!!v.re&&!file.at&&!sound(v.back)&&!sound(file.state);
  },
  go(at){
   wake();
   if(!v.sizes.length){v.back=sound(at)?at:null;if(!v.back)file.at=at;return}
   if(sound(at)){v.zoom=at.zoom;v.whole=!at.zoom&&itself();lay();put(at)}
   else{const n=paper?whereabouts(at):clamp(at?.page||1,1,v.sizes.length)-1;put(start0(n));if(v.re){const p=v.pictures.get(n);file.at=at;if(p?.found){v.pick=shownIn(p,p.spans,p.found,at?.lines,v.re);landOn(n)}else v.first=n}}
   v.wanted='';soon();
  },
  chosen,
  // Where a whole page stands in the window, for a movement that carries it from one place to another.
  place(page){
   const n=Number.isInteger(page)?page-1:reading(),p=v.pictures.get(n);if(!v.sizes[n]||!p||p.error)return null;
   const s=scale(n),r=scroll.getBoundingClientRect(),[w,h]=v.sizes[n];
   return {page:n+1,scale:s,left:r.left+(v.width-w*s)/2-scroll.scrollLeft,top:r.top+v.top[n]-scroll.scrollTop,width:w*s,height:h*s};
  },
  strokes(list){v.strokes=list||[];for(const n of v.shown.keys())if(v.pictures.get(n)?.marks)drawnOver(n)},
  // For a hand that draws: the page at a place of the window, or this one; and how the pages are pushed and sized by it.
  sheet:(page,lines)=>sheetAt(page-1,lines),
  under(x,y){for(const n of v.shown.keys()){const b=sheetAt(n);if(b&&x>=b.x&&y>=b.y&&x<b.x+b.w&&y<b.y+b.h)return b.page}return null},
  push(dx,dy){scroll.scrollLeft-=dx;scroll.scrollTop-=dy},
  pinch(factor,x,y){const r=scroll.getBoundingClientRect();zoom(factor,x-r.left,y-r.top)},
  pair(on){own.pair(on);if(on&&!v.counted&&v.ready)seek()},shot,
  // Only a part of a page: `cut` is {page, wide, x, y}, how wide the page is and what of it lies left and above.
  cut(to){v.cut=to;if(!v.sizes.length||!seen())return;lay();put(null);for(const n of v.shown.keys())ink(n);paint()},bring:bring1,spot,stand:standAt,frame:framing,
 });
}

// The kinds a frame can show as they look; for any other it shows something of its own.
const shows=kind=>PAGED.includes(kind)||builds(kind)||!!kit.text&&TEXTS.includes(kind);
Object.assign(kit,{LARGE,PAGED,BUILT,TEXTS,builds,leafOf});
Object.assign(FileView,{open,shows});
}
