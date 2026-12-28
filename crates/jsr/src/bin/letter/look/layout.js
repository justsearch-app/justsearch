'use strict';
// The window as a whole. The Space fills it. Over it lies one bar with the search field, which
// opens into the results and folds back into the bar, and the file being read (look/places.js
// says where). Nothing typed and nothing kept: the field stands large in the middle.
window.Layout=(()=>{
 const WIDE=780,START=720,LEAST=96,REST=400;
 const work=()=>$('work');
 let io={},open=false,whole=false,settle=0,rest=0,coming=null,seen='',frame=0,floor=null,last=0,watch=null,early=true,lone=false;
 const is=name=>work().classList.contains(name),home=()=>is('home');
 const start=()=>home()&&!Space.any()&&!panel.open;
 const listVisible=()=>open||start();

 // ---- the bar and what opens out of it
 function fit(){
  const c=work().classList,first=start(),usable=listVisible();
  c.toggle('start',first);c.toggle('open',open&&!first);c.toggle('early',early);
  for(const id of ['results','incoming','resultsOpenIssue','findFoot'])if($(id))$(id).inert=!usable;
  shape();
  const now=[usable,first].join();
  if(now!==seen){seen=now;io.changed?.()}
 }
 // How much room the results would take, the part that is just unfolding included.
 function need(){
  let bottom=0;for(const n of $('results').children)if(n.offsetHeight&&!n.classList.contains('rowTools')&&!n.classList.contains('opened'))bottom=Math.max(bottom,n.offsetTop+n.offsetHeight);
  if(!bottom&&io.waiting?.())return last||LEAST;
  return bottom&&bottom+18+(io.unfolding?.()||0);
 }
 function shape(){
  const find=$('find'),top=$('findTop')?.offsetHeight;if(!top||work().hidden)return;
  const {W,H}=Places.size(),first=start(),on=open&&!first,set=(k,v)=>find.style.setProperty(k,v);
  Places.over(is('placing')?null:panel.open||panes().length>1?{x:0,w:W}:panes().length?sheet():null);
  const at=Places.rest(),w=Math.min(W-2*Places.EDGE,first?START:on?WIDE:at.w);
  const moved=find.dataset.wide!==String(w);find.dataset.wide=w;set('--wide',w+'px');
  // What stands under the list has 14px of air (margins in search.css and results.css).
  const under=id=>{const h=$(id).offsetHeight;return h?h+14:0};
  const lines=$('findLines').offsetHeight,foot=($('findFoot').offsetHeight||0)+under('resultsOpenIssue')+under('incoming');
  if(!on&&!first)Places.tall(top+lines);
  const most=H-2*Places.TOP-top-lines-foot,tall=on&&!home()?Math.min(most,Math.max(LEAST,need())):0;
  const h=first?top:top+lines+(on&&!home()?foot+tall:0),now=Places.rest();
  const x=first?(W-w)/2:Math.max(Places.EDGE,Math.min(W-Places.EDGE-w,now.x+now.w/2-w/2));
  const y=first?Math.round(H*.33):now.up?Math.max(Places.TOP,now.y+now.h-h):Math.max(Places.TOP,Math.min(now.y,H-Places.TOP-h));
  work().classList.toggle('upward',!first&&now.up);
  Object.assign(find.style,{left:x+'px',top:y+'px',width:w+'px',height:h+'px'});
  if(tall){const grew=tall!==last;last=tall;set('--tall',tall+'px');if(grew||moved)io.wide?.()}
  set('--rest',now.h+'px');sheets();placeBoard();
  const f=$('results').querySelector('.floor');if(watch&&f!==floor){if(floor)watch.unobserve(floor);floor=f;if(f)watch.observe(f)}
 }
 const later=()=>{cancelAnimationFrame(frame);frame=requestAnimationFrame(shape)};
 function seek(on){
  on=!!on;if(on&&panel.open)closePanel();if(on===open){fit();return}
  open=on;if(on)Notice.close();Notice.rest(on);fit();
 }
 const fold=()=>{if(open){deskClues.close();seek(false)}};

 // ---- the files being read, and the ground beside them
 const panes=()=>[...$('spaceBody').children];
 const sheet=(i=0)=>Places.sheet(i,Math.max(1,panes().length),whole,lone);
 // The settings lie over all files: the whole ground is free.
 const room=()=>Places.room(panel.open?0:panes().length,whole,lone);
 function sheets(){
  // Decided when a file opens: what is kept meanwhile moves nothing.
  const all=panes();if(!all.length)lone=!Surface.any();
  const r=room(),s=work().style;
  all.forEach((p,i)=>{const b=sheet(i);Object.assign(p.style,{left:b.x+'px',top:b.y+'px',width:b.w+'px',height:b.h+'px'})});
  if(all.length)s.setProperty('--sheetY',sheet().y+'px');
  s.setProperty('--dockX',(r.l+innerWidth-r.r)/2+'px');document.documentElement.style.setProperty('--dockB',r.low+12+'px');s.setProperty('--free',innerWidth-r.l-r.r+'px');
  slim();work().classList.toggle('covered',r.covered);
  $('canvasGround').inert=r.covered;if(r.covered)FileView.hush?.();Feedback.place();
 }
 // The bar of the Space in the room that is left: what has a second way goes before words lie over each other,
 // sorting (in the menu) first, then the size (the wheel). Of the chosen cards' bar what a key and the menu do too.
 function slim(){
  const r=room(),c=work().classList,bar=$('canvasDock'),over=()=>bar.scrollWidth>bar.clientWidth;c.remove('tight','unsorted');
  if(innerWidth-r.l-r.r>=520&&over())c.add('unsorted');c.toggle('tight',innerWidth-r.l-r.r<520||over());
  const acts=$('canvasActs'),spare=[...acts.children].filter(n=>n.dataset.spare);for(const n of spare)n.hidden=false;
  for(const n of spare){if(acts.scrollWidth<=acts.clientWidth)break;n.hidden=true}
 }
 // One file over the whole window, or back at its place.
 function wide(on){if(on===undefined)return whole;whole=!!on;sheets();return whole}
 // Whether a card can be put down here: nothing lies over it (look/parts.js).
 const bare=(x,y)=>!Float.at(x,y);

 // ---- what a step for back holds of the list, and bringing it back
 const view=()=>({question:list.question||'',route:list.route,clues:deskClues.applied(),chosen:current()?identityOf(current()):null,scroll:results.scrollTop,open});
 const alike=(a,b)=>a.question===(b.question||'')&&a.route===(b.route||'files')&&JSON.stringify(a.clues||{})===JSON.stringify(b.clues||{});
 function choose(v){
  const i=v.chosen?list.rows.findIndex(row=>identityOf(row)===v.chosen):-1;
  if(i>=0&&i!==list.index)select(i);
  if(list.floor)results.scrollTop=v.scroll||0;
 }
 function restore(v){
  coming?.done();coming=null;clearTimeout(settle);
  if(alike(view(),v)&&!list.waiting){seek(v.open);choose(v);return Promise.resolve()}
  return new Promise(done=>{
   coming={v,done};input.value=v.question||'';list.route=v.route||'files';deskClues.restore(v.clues);ask(false,0);
   if(!list.waiting)settled();
  });
 }
 // The rows of a search stand, or it has none.
 function settled(){
  clearTimeout(settle);later();
  if(coming){const {v,done}=coming;coming=null;choose(v);done();return}
  settle=setTimeout(()=>Steps.note(),REST);
 }
 // Something is asked: typed words open the results, a step back knows whether they were open.
 function asked(refresh){
  clearTimeout(settle);clearTimeout(rest);Files.quieten();
  if(coming&&input.value!==(coming.v.question||'')){coming.done();coming=null}
  if(coming)open=!!coming.v.open;else if(!refresh&&input.value.trim()&&!panel.open)open=true; // behind open settings the search is only asked again
 }
 // The chosen row or the scroll position changed: the present step follows once it rests.
 function rested(){clearTimeout(rest);rest=setTimeout(()=>Steps.touch(),200)}
 // What the opened file is told of a row: its place in the file and the words to mark.
 function wish(row){
  const {best,src}=evidence(row),named=row.found_by==='name';
  const at=row.within?{page:null,line:row.within.line,byte:0,jump:null,lines:[]}:named||!src?.page&&!src?.slide&&!best?null:{page:src?.page||src?.slide||null,line:best?.line||null,byte:best?.offset||0,jump:best?.sourceJump||null,
   // Files without pages find the passage by its words.
   lines:[best?.text,...(row.lines||[]).map(l=>l.text)].filter(Boolean).slice(0,4)};
  const words=row.found_by==='meaning'?[]:wordsShown(row).split(/\s+/u).filter(w=>w&&!row.little?.has(w.toLocaleLowerCase())).slice(0,16);
  const mail=foundMail(row);
  // apart: its folder, where the results hold another of its name.
  // Its own day, where it says one and no other: that of the mail is known with the mail.
  const day=row.taken||(row.dated?.days.length===1?row.dated.days[0]:null);
  return {ticket:row.ticket,identity:identityOf(row),at,words,...(day&&!mail?{day}:{}),...(!mail&&sameName(row)?{apart:folderTail(row)}:{}),...(mail?{mail:{print:mail.print}}:{})};
 }
 // Every file opens in the Space, which says of a kind it can't show what else can be done (look/files.js).
 function large(row){
  Flight.carry(row,()=>Space.show({...wish(row),found:true}));return true;
 }

 // ---- hands
 function away(e){
  if(!open||start()||!(e.target instanceof Element)||e.target.closest('.tabWrap')||Float.keepsSearch(e.target))return;
  if(e.type==='pointerdown')Float.use(e);fold();
 }
 function wire(){
  const field=$('findTop'),folded=()=>!open&&!start();
  Places.wireBar(field,e=>!start()&&!e.target.closest('button')&&!(e.target===input&&(open||document.activeElement===input&&!folded()))&&e.target.className!=='spaceName');
  // Folded, the field is a part of the bar: a press opens it, a drag carries the bar.
  field.addEventListener('mousedown',e=>{if(folded()&&e.target===input)e.preventDefault()});
  field.addEventListener('click',e=>{if(!e.target.closest('button')&&e.target.className!=='spaceName'){if(!start())seek(true);input.focus({preventScroll:true})}});
  // Letters typed over the Space are meant for the search.
  document.addEventListener('keydown',e=>{
   if(e.key.length!==1||e.key===' '||e.ctrlKey||e.metaKey||e.altKey||e.isComposing||e.defaultPrevented||work().hidden||Float.waits())return;
   if(e.target===document.body||e.target.closest?.('#canvasGround,#findTop button,#results,#feedbackOpen'))input.focus({preventScroll:true});
  });
  document.addEventListener('pointerdown',away,true);document.addEventListener('focusin',away,true);
 }
 function init(given){
  io=given;wire();Float.add($('find'),{search:true});Float.add(panes);Feedback.init();
  Places.init({placed:shape,save:place=>io.send({kind:'place',place}),carrying:on=>{work().classList.toggle('placing',on);if(!on){shape();Surface.refit()}}});
  window.addEventListener('resize',fit);
  if(typeof ResizeObserver==='function'){watch=new ResizeObserver(later);for(const id of ['findLines','findFoot','incoming','resultsOpenIssue'])if($(id))watch.observe($(id))}
  results.addEventListener('scroll',rested,{passive:true});
  Space.onchange=()=>{fit();io.marked?.()};
  Space.onstand=it=>{if(!Flight.arrive(it))Move.fade(it.frame)};
  // What is kept decides how the window begins: until it is known, nothing stands anywhere.
  setTimeout(known,700);fit();
 }
 function known(){if(!early)return;early=false;fit()}
 function saved(place){if(early){Places.restore(place);fit()}}
 hear('state:first',data=>saved(data.place));
 return {init,fit,later,known,seek,fold,wide,view,restore,settled,asked,rested,large,wish,sheet,room,sheets,slim,bare,listVisible,isOpen:()=>open,
  // Where the open results lie from left to right.
  list:()=>{const s=$('find').style;return open&&!home()?{x:parseFloat(s.left),w:parseFloat(s.width)}:null}};
})();
