'use strict';
// One result opens under its own row: the part of the file that was found, large enough to read.
// It stands beside the listbox, not inside the option, and takes a measured gap in the list.
const Opened=(()=>{
 const HIGH=340,PATIENCE=160,END=13,BEFORE=4,LINES=16;
 // The one being got ready; the open one is list.opened, the one that closes list.shutting.
 let waiting=null,settle=null;
 const rect=n=>n.getBoundingClientRect();
 const inside=(n,o)=>{const a=rect(n),b=rect(o);return {x:a.left-b.left,y:a.top-b.top,w:a.right-a.left,h:a.bottom-a.top}};
 const kept=(row,size)=>look.previews&&drawable(row)?Covers.get(smallKey(row,size)):null;

 // ---- what is shown: the part of a page, the picture, the saved words, or why there is none
 const room=o=>{const r=make('div','openedRoom');r.style.visibility='hidden';o.panel.append(r);return r};
 // A page cut to a box, as FileView.part builds it: its sheet lies larger than the box in it.
 function sheetOf(host,image,wide,high){
  const box=make('div','fvPart'),sheet=make('div','fvPage'),w=host.clientWidth||600;
  const s=Math.min(w/wide,2),h=Math.round(Math.min(HIGH,high*s));
  Object.assign(sheet.style,{width:wide*s+'px',height:high*s+'px',left:'0px',top:'0px'});
  Object.assign(box.style,{width:Math.round(wide*s)+'px',height:h+'px'});
  sheet.append(image);box.append(sheet);host.replaceChildren(box);return box;
 }
 function shot(host,data,film){
  // A photo is shown whole; a page from its top, as wide as the row.
  const {width:w,height:h}=data.image,photo=!data.image.cut&&(w>h*.9||h<HIGH),s=photo?Math.min(HIGH/h,(host.clientWidth||600)/w):1;
  const image=imageOf(data);image.cut=data.image.cut;
  if(!photo){sheetOf(host,image,(host.clientWidth||600),(host.clientWidth||600)*h/w);return}
  const box=sheetOf(host,image,w*s,h*s);if(film)box.classList.add('film');
 }
 function words(host,o,body){
  const row=o.row,re=regexFor(wordsShown(row),row.little),box=make('div','openedWords'+(['code','json'].includes(row.kind)?' code':''));
  if(Item.STATES[row.now]){const note=unshown(make('div','openedNow above'),...become(o,!!body.text));note.setAttribute('role','note');box.append(note)}
  const table=savedCells(body.sheet);
  if(table){box.classList.add('cells');box.append(table);o.aim=table.querySelector('.citedCell')}
  else{
   const at=o.line,enc=new TextEncoder();let offset=0,seen=0,last='';
   for(const [i,line] of (body.text||'').split('\n').entries()){
    const end=offset+enc.encode(line).length,hid=(body.hidden||[]).some(([a,b])=>b>offset&&a<end);offset=end+1;
    const shown=row.kind==='docx'?line.replace(/^#{1,6} (?=\S)/u,''):line;
    // A title saved twice is said once.
    if(!line.trim()||shown===last&&body.from+i!==at)continue;
    if(++seen>LINES)break;
    last=shown;const n=make('p',body.from+i===at?'here':'');
    n.append(paint(shown,re));n.classList.toggle('hidden-text',hid);n.classList.toggle('heading',shown!==line);box.append(n);
    if(body.from+i===at)o.aim=n.querySelector('mark')||n;
   }
  }
  host.replaceChildren(box);
  return !!(table||box.querySelector('p'));
 }
 // What became of the file since the search saw it, and the one act that helps. The words saved then are
 // still worth reading, but never as if they were the file now.
 function become(o,below=false){
  const now=o.row.now,[words,more]=Item.STATES[now],checks=status.work!=='paused'&&!status.busy;
  return [words,more+(below?' '+t('Below is its text from the last check.'):''),
   now==='gone'?{name:t('Search for it'),run(){if(checks)send({kind:'refresh'});return Layout.restore(Item.sought(o.row.file)).then(()=>Steps.note())}}:
   now==='away'?{name:t('Try again'),run(){became(o.row,null);fill(o)}}:now==='waiting'&&checks&&{name:t('Check now'),run(b){b.remove();send({kind:'refresh'})}}];
 }
 function said(host,o,text){
  o.said=true;host.replaceChildren(unshown(make('div','openedSaid'),...(Item.STATES[o.row.now]?become(o):[...toldOf(text),Item.wordless(o.row,false)?.sign==='clock'&&Waiting.readNext(o.row),o.row.file.plays?{name:t('Play'),run:()=>Layout.large(o.row)}:firstAct(o.row)])));
 }
 // A mailbox found by its name under a filter by days unfolds a mail of those days, not its first one.
 function daysOf(row){
  const {start,end}=deskClues.applied();
  return mailbox(row)&&!evidence(row).src?.mail&&(start||end)?[start||null,end||null]:null;
 }
 function askWords(o){
  const src=o.ev.src,mail=src?.mail?.number??null,days=mail==null?daysOf(o.row):null,line=src?.line||o.ev.best?.line||1;
  o.line=line;o.read=++request;
  // A mail never shows its neighbours in the mailbox: it begins at its own line.
  send({kind:'read',job:{id:o.read,ticket:o.row.ticket,line:mail==null?Math.max(1,line-BEFORE):line,jump:mail==null&&src?.jump||null,mail,...(days?{days}:{})}});
 }
 function receive(data){
  const o=[waiting,list.opened].find(x=>x&&x.read===data.id&&x.row.ticket===data.ticket);if(!o)return;
  o.read=0;o.limits=data.body?.limits;if(daysOf(o.row))o.row.within=data.body?.mail;if(data.body?.since)became(o.row,data.body.since);const host=room(o);
  if(data.error)said(host,o,data.error);
  else if(!words(host,o,data.body))said(host,o,nameOnly(o.row));
  ready(o,host);
 }
 hear('reading',receive);
 const wordless=row=>!(row.lines?.some(l=>compact(l.text))||row.opening?.text||['words','meaning'].includes(row.found_by)||row.opening?.outcome==='full');
 function askPicture(o){o.wants=smallJob(o.row,'part');schedulePictures(true)}
 function picture(data){
  const o=[waiting,list.opened].find(x=>x?.wants&&x.row.ticket===data.ticket);if(!o)return;
  o.wants=null;resaid(o.row,data);if(data.state)became(o.row,data.state);
  if(data.image){o.limits=data.image.limits;const host=room(o);shot(host,data,o.row.kind==='video');ready(o,host)}else other(o);
 }
 const other=o=>{if(wordless(o.row)){const host=room(o);said(host,o,nameOnly(o.row));ready(o,host)}else askWords(o)};
 function fill(o){
  const row=o.row,ev=o.ev;
  // What was still on its way, or never had its turn, is overtaken.
  for(const n of [o.next,o.due])n?.remove();
  o.next=o.due=null;o.wide=o.panel.clientWidth||600;o.said=false;o.limits=null;o.aim=null;o.wants=null;o.read=0;o.part?.close();o.part=null;
  if(!look.previews||daysOf(row)||!(drawable(row)||FileView.shows(row.kind))){other(o);return}
  // Found by its name only, or a photo: the picture itself, from its top.
  if(drawable(row)&&(row.found_by==='name'||!compact(ev.best?.text))){askPicture(o);return}
  Covers.yields();const host=o.due=room(o);
  const file={handle:row.ticket,name:row.file.name,kind:row.kind,height:HIGH,at:{page:ev.src?.page||ev.src?.slide||1,line:ev.best?.line,byte:ev.best?.offset||0,jump:ev.best?.sourceJump||null},
   words:wordsOf(row),mail:ev.src?.mail?.print,
   lines:[ev.best?.text,...(row.lines||[]).map(l=>l.text)].filter(Boolean)};
  const part=FileView.part(host,file,{limits:l=>{o.limits=l},
   ready:r=>{if(o.part!==part&&o.part)return;if(r.text!=null){host.remove();other(o)}else ready(o,host)},
   trouble:({why})=>{
    // The words the search read are shown as such, except of a folder that was left out.
    became(row,why);if(['gone','away','waiting'].includes(row.now)&&!wordless(row)){host.remove();askWords(o)}
    else{host.replaceChildren();said(host,o,Item.STATES.failed[0]);ready(o,host)}}});
  o.part=part;
 }
 // Something to show has come: open with it, or put it in the place kept for it.
 function ready(o,host){
  if(o.gone){host.remove();return}
  if(!o.said)FileView.limits(host,o.limits);
  if(o.due===host)o.due=null;
  o.next=host;
  if(waiting===o)begin(o);
  else if(list.opened===o&&!Move.running())change(o);
 }
 // Nothing came quickly: the small picture grows meanwhile, or an empty sheet stands there.
 function meanwhile(o){
  const host=room(o),small=kept(o.row,'thumb'),f=o.wants&&o.row.kind==='picture';
  if(small?.image)shot(host,small);
  else host.append(make('div','openedBlank'));
  if(f&&!small?.image)host.firstChild.style.height='220px';
  return host;
 }

 // ---- places
 const headOf=node=>{const was=node.style.height;node.style.height='auto';const h=node.offsetHeight||66;node.style.height=was;return h};
 const contentHigh=o=>(o.host?.offsetHeight||HIGH)+END;
 const gapFor=o=>Math.max(0,o.head+contentHigh(o)-list.rowHeight);
 // The sign of what isn't read yet is reached with the keyboard while its row is open.
 const reach=(node,on)=>{const s=node?.querySelector('.state[data-waits]');if(s)s.tabIndex=on?0:-1};
 function dress(node,i){
  const o=list.opened;if(o?.index!==i||o.row!==list.rows[i])return;
  node.classList.add('open');reach(node,true);node.style.height=list.rowHeight+o.gap+'px';node.style.setProperty('--head',o.head+'px');
 }
 const under=o=>{o.panel.style.top=rowTop(o.index)+FLOOR_TOP+o.head+'px'};
 // What is shown of the file, below a line on what was not read.
 const shownIn=o=>[...o.host?.children||[]].find(n=>!n.classList.contains('fvLimits'));
 // The button stands in the lower right corner of what is shown, however small that is.
 function corner(o){
  const it=shownIn(o),b=o.button;if(!it)return;
  const w=it.offsetWidth||0,h=it.offsetHeight||HIGH;
  b.style.left=12+w-42+'px';b.style.top=(it.offsetTop||0)+Math.max(4,h-42)+'px';
 }
 // Everything that hangs on the height of the open part, in one stroke.
 function place(){
  for(const [i,n] of list.mounted)putRow(n,i);
  for(const o of [list.opened,list.shutting])if(o){under(o);const n=list.mounted.get(o.index);if(n)n.style.height=list.rowHeight+o.gap+'px'}
  floorHigh();
  if(rowTools.parentNode===results)placeTools(list.toolsAt);
 }
 // After the list was laid out anew: a new width gives the row and the part new heights.
 function refit(){
  const o=list.opened;if(!o||Move.running())return;
  const node=mount(o.index);if(!node)return;
  node.classList.add('open');o.head=headOf(node);node.style.setProperty('--head',o.head+'px');o.gap=gapFor(o);corner(o);place();
  const wide=o.panel.clientWidth||o.wide;
  if(Math.abs(wide-o.wide)>24){clearTimeout(settle);settle=setTimeout(()=>{if(list.opened===o)fill(o)},180)}
 }
 // Where the found line stands: a third from the top, never cut away above.
 function aim(o){const box=o.aim&&shownIn(o);if(box){box.scrollTop=Math.max(0,inside(o.aim,box).y+box.scrollTop-HIGH*.33)}}

 // ---- opening and closing
 // How a row stands now, before it changes: its height, its name and the picture or part in it.
 function standing(o,node){
  const face=o.host?.querySelector('.fvPart')||node.querySelector('.face'),sheet=o.host?.querySelector('.fvPage');
  return {h:node.offsetHeight||list.rowHeight,name:inside(node.querySelector('.naming'),node),box:inside(face,node),part:face.cut,cut:sheet&&inside(sheet,face)};
 }
 // In the small picture the page, or the written part of it, fills the box from its top.
 const fit=(box,cut,part)=>{part||={x:0,y:0,w:1,h:1};const w=cut.w*part.w,s=Math.max(box.w/w,box.h/(cut.h*part.h));return {x:(box.w-w*s)/2-cut.w*part.x*s,y:-cut.h*part.y*s,s}};
 // The page travels between the small picture and the part: one sheet, moved, never drawn twice.
 function flight(node,from,to,sheet,part){
  // The grown small picture is that part already.
  const cut=to.cut||from.cut,piece=sheet.firstElementChild?.cut,a=from.cut?{x:from.cut.x,y:from.cut.y,s:1}:fit(from.box,cut,piece?null:from.part),b=to.cut?{x:to.cut.x,y:to.cut.y,s:1}:fit(to.box,cut,piece?null:to.part);
  const fly=make('div','flight'),old=sheet.style.cssText,left=inside(node,results).x;
  results.append(fly);fly.append(sheet);sheet.style.left=sheet.style.top='0px';sheet.style.transformOrigin='0 0';
  return {
   draw(p,top){
    const r=Move.mixBox(from.box,to.box,p),m=k=>Move.mix(a[k],b[k],p);
    Object.assign(fly.style,{transform:'translate('+(left+r.x)+'px,'+(top+r.y)+'px)',width:r.w+'px',height:r.h+'px'});
    sheet.style.transform='translate('+m('x')+'px,'+m('y')+'px) scale('+m('s')+')';
   },
   done(){sheet.style.cssText=old;part.append(sheet);fly.remove()}};
 }
 function half(o,node,before,after,opening){
  const words=node.querySelector('.lead'),text=node.querySelector('.words'),face=node.querySelector('.face');
  const part=o.host?.querySelector('.fvPart'),sheet=part?.querySelector('.fvPage');
  const fly=sheet&&before.box.w&&after.box.w?flight(node,before,after,sheet,part):null;
  if(fly)part.style.visibility='hidden';
  o.panel.classList.add('moving');
  let leaving;if(opening){leaving=words.cloneNode?.(true);if(leaving){leaving.classList.add('leaving');Object.assign(leaving.style,{left:before.name.x+'px',top:before.name.y+before.name.h+3+'px',width:Math.max(0,before.box.x?before.name.w:rect(node).width-before.name.x-24)+'px'});node.append(leaving)}}
  const G=o.full;if(fly&&!opening)face.style.visibility='hidden';
  return {
   draw(p){
    const q=opening?p:1-p;o.gap=G*q;
    // Name, folder and day travel together.
    // Ahead of the page when it opens, behind it when it closes: the page never covers them.
    const n=1-(opening?Math.min(1,p*1.7):Math.max(0,(p-.35)/.65));
    text.style.transform='translate('+(before.name.x-after.name.x)*n+'px,'+(before.name.y-after.name.y)*n+'px)';
    if(leaving)leaving.style.opacity=Math.max(0,1-p*2.6);
    if(!opening){words.style.opacity=Math.max(0,p*1.6-.6);if(!fly)face.style.opacity=p}
    o.panel.style.opacity=fly?1:Math.min(1,q*1.8);
    // What the row has not reached yet stays covered.
    o.panel.style.clipPath='inset(-2px -2px '+Math.max(-2,G*(1-q))+'px -2px)';
   },
   follow(p){fly?.draw(p,rowTop(o.index)+FLOOR_TOP)},
   done(){
    if(fly){fly.done();part.style.visibility=''}
    o.panel.classList.remove('moving');leaving?.remove();text.style.transform=words.style.opacity=face.style.visibility=face.style.opacity='';o.panel.style.opacity=o.panel.style.clipPath='';
   }};
 }
 function shift(opening,closing,time){
  const lead=opening||closing,node=list.mounted.get(lead.index),parts=[];
  const y0=rowTop(lead.index)-results.scrollTop;
  const all=[closing,opening].filter(Boolean).map(o=>({o,node:mount(o.index)})).filter(x=>x.node);
  for(const x of all)x.before=standing(x.o===opening?{}:x.o,x.node);
  if(closing){
   list.shutting=closing;closing.full=closing.gap;list.opened=null;
   const n=list.mounted.get(closing.index);n?.classList.remove('open');reach(n,false);
  }
  if(opening){
   list.opened=opening;const n=all.at(-1).node;n.classList.add('open');reach(n,true);opening.head=headOf(n);n.style.setProperty('--head',opening.head+'px');opening.gap=opening.full=gapFor(opening);
   opening.panel.style.height='';opening.host.style.visibility='';aim(opening);corner(opening);
  }
  place();
  for(const x of all)x.after=standing(x.o===opening?x.o:{},x.node);
  // The row stays under the hand, unless its part would end below the window.
  const high=results.clientHeight||600,shut=closing&&plainTop(closing.index)<plainTop(lead.index)?closing.full:0;
  let y1=y0;
  if(opening){const over=y0+FLOOR_TOP+list.rowHeight+opening.full+6-high;if(over>0)y1=Math.max(2,y0-over)}
  y1=Math.min(y1,rowTop(lead.index)-shut);
  const move=time&&!document.hidden?time:0;
  if(move)for(const x of all)parts.push(half(x.o,x.node,x.before,x.after,x.o===opening));
  Move.run(p=>{
   for(const x of parts)x.draw(p);
   if(!parts.length&&closing)closing.gap=0;
   place();results.scrollTop=rowTop(lead.index)-Move.mix(y0,y1,p);
   for(const x of parts)x.follow(p);
  },()=>{
   for(const x of parts)x.done();
   if(closing){list.shutting=null;discard(closing)}
   if(opening)opening.gap=opening.full;
   place();draw();refit();commands();
   if(opening?.next)change(opening);
  },move);
 }
 function discard(o){o.gone=true;clearTimeout(o.timer);o.part?.close();o.panel.remove();o.wants=null}
 function give(o,host){
  // The one that stood there meanwhile goes only when the new one covers it.
  const old=o.host;o.host=host;if(o.next===host)o.next=null;
  host.style.visibility='';return old;
 }
 function begin(o){
  clearTimeout(o.timer);waiting=null;
  give(o,o.next||meanwhile(o));
  o.panel.classList.remove('coming');
  shift(o,list.opened,o.still?0:Move.LONG);
  const src=o.ev.src,page=src?.page?t('Page {page}',{page:src.page})+'. ':src?.slide?t('Slide {slide}',{slide:src.slide})+'. ':'';
  announce(t('{file} opened.',{file:o.row.file.name})+' '+page+labelFor(o.row).lead);
 }
 // The real part takes the place of what stood there meanwhile.
 function change(o){
  const from=o.gap,old=give(o,o.next);aim(o);
  corner(o);o.host.classList.add('fresh');old?.classList.add('old');
  o.full=gapFor(o);
  Move.run(p=>{o.gap=Move.mix(from,o.full,p);place()},()=>{old?.remove();o.host.classList.remove('fresh');place();draw();if(o.next&&list.opened===o)change(o)},Move.SHORT);
 }
 function open(i,still=false){
  const row=list.rows[i];if(!row||!list.floor||i<list.tiles)return;
  Move.finish();if(waiting){discard(waiting);waiting=null}
  if(list.opened?.row===row)return;
  const o={index:i,row,ev:labelFor(row).ev,gap:0,full:0,head:0,panel:make('section','opened coming'),host:null,next:null,still};
  o.panel.setAttribute('role','region');o.panel.setAttribute('aria-label',t('Found in {file}',{file:row.file.name}));
  o.panel.style.top=rowTop(i)+FLOOR_TOP+'px';
  const b=sign('zoom',Commands.name('open'),Commands.tip('open'),()=>{},'openLarge');o.button=b;
  o.panel.append(b);o.panel.addEventListener('click',()=>{if(list.opened===o&&!list.asking&&!o.said)large()});
  o.panel.addEventListener('pointerdown',ev=>{if(ev.button===0&&!ev.target.closest?.('button'))ev.preventDefault()});
  waiting=o;list.handled=true;results.append(o.panel);
  o.timer=setTimeout(()=>{if(waiting===o)begin(o)},PATIENCE);
  fill(o);
 }
 function close(still=false){
  Move.finish();if(waiting){discard(waiting);waiting=null}
  const o=list.opened;if(!o)return false;
  shift(null,o,still?0:Move.SHORT+80);announce(t('Closed.'));return true;
 }
 const toggle=i=>{
  if(waiting?.index===i){discard(waiting);waiting=null;return}
  if(list.opened?.index===i&&list.opened.row===list.rows[i])close();else open(i);
 };
 const holds=row=>!!row&&(list.opened?.row===row||waiting?.row===row);
 const large=(row=list.opened?.row)=>{if(row)inspect(row)};

 // ---- the list changes under it
 let left=null;
 // A new question closes it. The same question asked again (new files, meaning) keeps it, where
 // its file still is as it was.
 function leave(again){
  Move.finish();if(waiting){discard(waiting);waiting=null}
  if(left){discard(left);left=null}
  const o=list.opened;list.opened=null;if(o){clearTimeout(settle);if(again)left=o;else{o.gone=true;o.part?.close();o.wants=null}}
 }
 // A part that has drawn its page or its text stays; one still waiting asks with the new row.
 const drawn=host=>!!(host.querySelector('.fvPage')||host.querySelector('.fvDoc')?.firstChild);
 function comeBack(){
  const o=left;left=null;if(!o)return;
  const i=list.rows.findIndex(r=>same(r,o.row));
  if(i<list.tiles||!o.host){discard(o);return}
  if(i>=shownRows())list.all=true;
  o.row=list.rows[i];o.index=i;list.opened=o;results.append(o.panel);
  // What it waited for came in between.
  if(o.next){give(o,o.next).remove();aim(o)}
  if(o.read||o.wants||o.part&&!drawn(o.host))fill(o);
 }
 // Rows found their places anew: it goes with its own, also one still being got ready.
 function follow(){
  Move.finish();
  if(waiting){const i=list.rows.indexOf(waiting.row);if(i<list.tiles){discard(waiting);waiting=null}else waiting.index=i}
  const o=list.opened;if(!o)return;
  const i=list.rows.indexOf(o.row);if(i<list.tiles)drop();else o.index=i;
 }
 function drop(){
  Move.finish();const o=list.opened;list.opened=null;
  if(o){const n=list.mounted.get(o.index);n?.classList.remove('open');reach(n,false);if(n)n.style.height='';discard(o)}
 if(waiting){discard(waiting);waiting=null}}
 const sayAgain=()=>{const o=list.opened;if(o?.said)fill(o)};
 const job=()=>waiting?.wants||list.opened?.wants||null;
 return {open,close,toggle,holds,large,leave,comeBack,follow,fit,sayAgain,drop,dress,refit,picture,job,waiting:()=>waiting};
})();
// Only authoritatively mapped cell values arrive here. The table gives positions, not
// original formatting; missing intersections aren't claims about empty cells.
function savedCells(grid){
 if(!grid?.cells?.length||typeof grid.name!=='string')return null;
 const column=n=>{let s='';while(n>0){n--;s=String.fromCharCode(65+n%26)+s;n=Math.floor(n/26)}return s};
 const cells=grid.cells,rr=[...new Set(cells.map(c=>c.r))].sort((a,b)=>a-b),cc=[...new Set(cells.map(c=>c.c))].sort((a,b)=>a-b);
 const by=new Map(cells.map(c=>[c.r+':'+c.c,c]));
 const figure=make('figure','cellExcerpt'),holder=make('div','cellViewport'),table=make('table','cellTable');
 const cited=cells.find(c=>c.cited),title=grid.name,caption=make('caption','',title);
 table.setAttribute('aria-label',title);
 const head=make('thead',''),labels=make('tr','');
 const corner=make('th','cellCorner',t('Row'));corner.scope='col';labels.append(corner);
 for(const c of cc){const th=make('th','',column(c));th.scope='col';labels.append(th)}
 head.append(labels);const body=make('tbody','');
 for(const r of rr){
    const tr=make('tr',''),th=make('th','',String(r));th.scope='row';tr.append(th);
    for(const c of cc){
      const cell=by.get(r+':'+c),td=make('td',cell?.cited?'citedCell':'');
      if(cell){td.textContent=cell.v;if(cell.cited)td.setAttribute('aria-label',t('Cited cell {cell}: {value}',{cell:column(c)+r,value:cell.v}))}
      else td.setAttribute('aria-label',t('No saved value shown'));
      tr.append(td);
    }
    body.append(tr);
 }
 table.append(caption,head,body);holder.append(table);
 const description=(cited?t('Cited cell {cell}.',{cell:column(cited.c)+cited.r})+' ':'')+(grid.whole===true?t('All cells. Original formatting and formulas are not shown.'):t('Selected rows and columns. Original formatting and formulas are not shown.'));
 const said=make('figcaption','');
 // Which cells and that formulas are missing stay in words; the sentence comes on pointing.
 const shown=make('span','',grid.whole===true?t('All cells, without formulas'):t('Some rows and columns, without formulas'));
 shown.setAttribute('aria-hidden','true');explainOn(shown,description);said.append(shown,make('span','sr',description));
 figure.append(holder,said);
 return figure;
}
