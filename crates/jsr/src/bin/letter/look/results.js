'use strict';
// How the results stand: images in one line on top, when enough good answers are images, and
// below them a few large rows, each with its page. A question for pictures gives them the whole page.
const FLOOR_TOP=4,TILE_GAP=12,ROWS=8,PORTION=32,LINE_LEAST=3,TIGHT=420;
// A photo or video that no program here can show keeps its name in sight, as a row.
const isImage=row=>row?.kind==='video'||row?.kind==='picture'&&!row.opening?.recognition?.no_photo_reader;
// One that only the meaning of a few words on it brings is a row like any paper, unless the
// person asked for pictures. Looking like the question too makes it certain.
// A row in sight or in use when the line comes stays a row (`stays`).
const isCertain=row=>isImage(row)&&!row.meant&&!row.less,isSure=row=>isCertain(row)&&!row.stays,isProven=row=>row.meant===false&&!row.stays;
const rowHeight=()=>look.larger?160:136;
// Decided once per search from its first dozen, so that nothing jumps when more arrive.
function wayFor(ranked){
 if(!look.previews)return 'rows';
 const front=ranked.slice(0,12);
 if(list.pictures&&isImage(front[0])&&front.filter(isImage).length*2>=front.length)return 'page';
 return front.filter(isSure).length>=LINE_LEAST?'line':'rows';
}
// Every result keeps a place: images beyond the line stand below the other files.
function placed(ranked){
 list.way??=wayFor(ranked);
 // One picture that looks like the question is enough for the line, whenever it comes.
 if(list.way==='rows'&&(list.alike.length||ranked.some(isProven))&&look.previews)list.way='line';
 if(list.way==='line'&&(!list.more||ranked.length>=PORTION)&&ranked.slice(0,PORTION).every(r=>isImage(r)&&!r.stays))list.way='page';
 list.beyond=0;
 const near=ranked.filter(r=>!r.less).length;
 if(list.way==='rows')return [[],[...ranked.slice(0,near),...list.alike,...ranked.slice(near)]];
 const images=[...ranked.filter(isSure),...list.alike],others=ranked.filter(r=>!isSure(r));
 if(list.images)return [[...ranked.filter(isCertain),...list.alike],[]];
 if(list.way==='page'){
  const all=ranked.filter(isImage);
  // From the first that only its words' meaning brings, those that look like it come before.
  const at=list.steady?-1:all.findIndex(r=>r.meant);
  if(at>=0)all.splice(at,0,...list.alike);
  // Certain images still to come would push the others away.
  return list.more?[all,[]]:[at>=0?all:[...all,...list.alike],ranked.filter(r=>!isImage(r))];
 }
 list.beyond=Math.max(0,images.length-list.room);
 return [images.slice(0,list.room),others];
}
// Pictures offered only because of what they show stand after every certain one, and one that
// was also found by its words, its town or its day is certain.
function lookAlikes(rows){
 if(!rows.length)return rows;
 const certain=new Set(),like=new Set(rows.map(r=>r.file.identity));
 for(const row of list.ranked){
  const same=[row,...(row.copies||[])].map(r=>r.file?.identity);same.forEach(i=>certain.add(i));
  if(row.meant&&same.some(i=>like.has(i)))row.meant=false;
 }
 return rows.filter(r=>!certain.has(r.file.identity));
}
// While a button is held down, or a menu or a dialog stands open, nothing moves.
let pressed=false;
const holdsStill=()=>pressed||Surface.holding()||panel.open||Float.waits();
hear('looks',looksArrived);
function looksArrived(m){
 if(m.id!==list.id||list.error)return;
 if(!list.data||list.early){list.looks=m;return}
 if(holdsStill()){setTimeout(()=>looksArrived(m),100);return}
 if(m.at!==list.data.at||!m.rows.length||list.alike.length)return;
 const empty=!list.rows.length;
 // Someone reading why nothing was found, or about to press a button there, is left alone.
 if(empty&&(list.handled||results.contains(document.activeElement)))return;
 while(Move.running())Move.finish();
 const stay=empty?()=>{}:keepSight(),aimed=empty?null:standingNow();
 // A page of images someone uses gets them at its end.
 list.steady=!empty&&!!(list.handled||list.peek!=null||results.scrollTop>0);
 list.alike=m.rows.map(attachQuestion);arrange();
 if(!list.alike.length&&!list.ranked.some(isProven))return;
 if(empty)raiseFloor();
 measure();stay();if(aimed)slideFrom(aimed);draw();explain();commands();
 if(list.alike.length)announce(many(list.alike.length,'{n} picture by how it looks added.','{n} pictures by how they look added.'),'results');
}
// Rows can go down just as someone presses. For as long as a hand needs to notice, a press counts
// for what stood there before: every kind of press on a row, and one on anything else is for nothing.
const NOTICE=500;
let slid=null;
const heightNow=row=>rowTop(list.rows.indexOf(row))-results.scrollTop;
function standingNow(){
 const box=results.getBoundingClientRect(),at=[];
 const add=(node,row)=>{if(node)at.push({node,row,rect:node.getBoundingClientRect(),y:row&&heightNow(row)})};
 add(rowTools);add(list.opened?.panel);
 for(const [i,node] of list.mounted)add(node,list.rows[i]);
 const own=at.find(x=>x.row&&x.row===list.rows[list.index]);
 return {at,tiles:list.tiles,until:performance.now()+NOTICE,inSight:!!own&&!list.opened&&own.rect.top>=box.top&&own.rect.bottom<=box.bottom};
}
function slideFrom(was){
 // A row chosen in sight stays in sight, though it goes down.
 if(was.inSight&&list.index>list.tiles)bringIn(list.index);
 slid=was.at.some(x=>x.row&&Math.abs(heightNow(x.row)-x.y)>1)||was.tiles&&was.tiles!==list.tiles?was:null;
}
function pressedBefore(ev){
 const was=slid,{type,clientX:x,clientY:y}=ev,now=performance.now();
 if(!was||type==='click'&&!ev.detail)return;
 // The second press of a double-click belongs to the first.
 if(type==='pointerdown')was.pressed=now<=was.until||!!was.last&&now<=was.last.until&&Math.hypot(x-was.last.x,y-was.last.y)<8;
 if(!was.pressed){if(now>was.until)slid=null;return}
 const hit=was.at.find(({rect:r})=>x>=r.left&&x<r.right&&y>=r.top&&y<r.bottom),row=hit?.row;
 if(type==='pointerdown'){was.last={x,y,until:now+NOTICE};was.from=row}
 if(!hit&&ev.target===results)return;
 const on=[...list.mounted].find(([,node])=>node.contains(ev.target)),aside=[rowTools,list.opened?.panel].some(n=>n?.contains(ev.target));
 if(row?!aside&&on&&list.rows[on[0]]===row:hit&&hit.node===list.opened?.panel&&hit.node.contains(ev.target))return;
 ev.preventDefault();ev.stopPropagation();list.handled=true;
 const i=row&&row===was.from?list.rows.indexOf(row):-1,epoch=list.id;if(i<0)return;
 if(type==='pointerdown')Surface.begin({button:ev.button,pointerType:ev.pointerType,pointerId:ev.pointerId,clientX:x,clientY:y,target:mount(i)},row,()=>Layout.wish(row),()=>epoch===list.id&&list.rows.includes(row)&&!list.asking);
 else if(type==='contextmenu')RowMenu.open(i,x,y);
 else if(ev.detail>1)Opened.large(row);
 else mount(i).click();
}
// The line comes in above. At the top of the list it is seen at once and the rows go down; further
// down the list moves along, so that no row in sight does.
function keepSight(){
 const y=results.scrollTop,before=list.rows,from=Math.max(list.tiles,indexAt(withoutGap(y))),to=indexAt(withoutGap(y+results.clientHeight));
 const first=before[from],top=rowTop(from);
 if(list.way!=='page')for(const [i,row] of before.entries())if(i>=list.tiles&&(y>0&&i>=from&&i<=to||Opened.holds(row)))row.stays=true;
 return ()=>{
  const at=list.rows.indexOf(first);
  if(y>0&&at>=list.tiles)results.scrollTop=y+rowTop(at)-top;
 };
}
// The last place of a full line stands for its own image and all beyond it. It opens them as a
// page of images; Back returns to the line.
const isPile=i=>list.beyond>0&&i===list.tiles-1;
const pileWords=()=>t('Show all {n} images',{n:num(list.tiles+list.beyond)});
function showImages(open=true){
 if(!!list.images===open)return;
 list.images=open;list.way=open?'page':'line';list.dry=0;
 redrawRows();list.handled=true;const chosen=list.rows[list.index];arrange();
 if(!open&&list.rows[list.index]!==chosen)list.index=list.tiles-1;
 results.scrollTop=0;measure();select(list.index);explain();input.focus({preventScroll:true});
}
function arrange(){
 const before=list.rows,chosen=before[list.index];
 const pile=list.beyond?list.tiles-1:-1,beyond=list.beyond;
 list.alike=lookAlikes(list.alike);
 // In a list by days as well, what has little to do with the question comes last.
 const ranked=[...list.ranked.filter(r=>!r.less),...list.ranked.filter(r=>r.less)];
 const [tiles,rows]=placed(ranked);
 list.tiles=tiles.length;list.rows=[...tiles,...rows];
 const stale=i=>beyond!==list.beyond&&(i===pile||isPile(i));
 for(const [i,node] of list.mounted)if(list.rows[i]!==before[i]||stale(i)){node.remove();list.mounted.delete(i)}
 // The file that waits to be compared is no answer to what goes with it: the first other one is.
 list.index=Math.max(0,list.rows.indexOf(chosen||ranked.find(r=>!isHeld(r))||ranked[0]));
 // An image that has to do with the question folds away what hardly has: no row in there stays the
 // chosen one unseen. The first that is seen is chosen instead, or all stay where a hand was on them.
 const shown=shownRows();
 if(shown&&list.index>=shown){const first=list.rows.findIndex(r=>!isHeld(r));if(list.handled||first<0||first>=shown)list.all=true;else list.index=first}
 Opened.follow();
 list.peek=null;
}
// First the best few, then all that have to do with the question, then those that have little: each a press further.
// Where nothing has more to do with it, the closest stand there at once.
function shownRows(){
 const n=list.rows.length;if(list.all===true)return n;
 const less=list.rows.findIndex((r,i)=>i>=list.tiles&&r.less),near=less>0?less:n;
 return list.all?near:Math.min(near,list.tiles+ROWS);
}
function redrawRows(){for(const n of list.mounted.values())n.remove();list.mounted.clear();commandState=[]}
function columns(width){return Math.max(3,Math.floor((width+TILE_GAP)/(172+TILE_GAP)))}
function layOut(){
 results.style.setProperty('--bar',Math.max(0,results.offsetWidth-results.clientWidth||0)+'px');
 const here=results.clientWidth||innerWidth,room=columns(here);
 if(room!==list.room){list.room=room;if(list.way==='line')arrange()}
 const cols=list.cols=list.way==='line'?Math.max(columns(here),Math.min(room,list.tiles)):columns(here);
 // The matching line is cut to the width it was drawn for.
 if(Math.abs(here-list.wide)>60)redrawRows();
 list.wide=here;
 // Too little room for a name and a line, as with very large text: the name has it all.
 results.classList.toggle('tight',here<TIGHT);
 const wide=(here-TILE_GAP*(cols-1))/cols;
 list.tileHeight=Math.round(Math.max(46,Math.min(150,wide*.72)))+TILE_GAP;
 list.rowHeight=rowHeight();
 list.floor.style.setProperty('--cols',cols);
 list.floor.style.setProperty('--tile',list.tileHeight-TILE_GAP+'px');
 list.floor.style.setProperty('--line',list.rowHeight+'px');
}
const tilesHeight=()=>list.tiles?Math.ceil(list.tiles/list.cols)*list.tileHeight+4:0;
const heightOf=i=>i<list.tiles?list.tileHeight:list.rowHeight;
const plainTop=i=>i<list.tiles?Math.floor(i/list.cols)*list.tileHeight:tilesHeight()+(i-list.tiles)*list.rowHeight;
function indexAt(y){
 const n=list.rows.length-1;
 if(y<tilesHeight())return Math.max(0,Math.min(n,list.tiles-1,Math.floor(Math.max(0,y)/list.tileHeight)*list.cols));
 return Math.max(0,Math.min(n,list.tiles+Math.floor((y-tilesHeight())/list.rowHeight)));
}
// A place in the list that survives another width: a result and how far into it.
function placeAt(y){const i=indexAt(y);return {i,part:(y-plainTop(i))/heightOf(i)}}
const topOf=place=>plainTop(place.i)+place.part*heightOf(place.i);
const underRow=i=>plainTop(i)+heightOf(i);
// What stands open under a row takes a gap in the list. While one part closes and another opens there are two.
const gaps=()=>[list.opened,list.shutting].filter(Boolean);
function rowTop(i){
 const y=plainTop(i);let top=y;
 for(const g of gaps())if(plainTop(g.index)<y)top+=g.gap;
 return top;
}
function withoutGap(y){
 for(const g of gaps().sort((a,b)=>a.index-b.index)){
  const end=underRow(g.index);if(y<=end)return y;
  y=Math.max(end,y-g.gap);
 }
 return y;
}
function floorHigh(){
 const last=shownRows()-1;
 list.floor.style.height=Math.max(0,last<list.tiles?tilesHeight():underRow(last))+gaps().reduce((sum,g)=>sum+(g.gap||0),0)+'px';
}

// The type of a file that has no picture here: its own ending on a small page.
const ending=name=>/\.([\p{L}\p{N}]{1,5})$/u.exec(name)?.[1]?.toUpperCase()||'';
const newFace=how=>{const face=make('span','face '+how);face.setAttribute('aria-hidden','true');return face};
function typeSign(row){
 const face=newFace('sign'),mail=['mail','mbox','pst','msg'].includes(row.kind),said=mail?'':ending(row.file.name);
 face.append(said?make('b','',said.slice(0,4)):icon(mail?'mail':'file'));
 return face;
}
function faceOf(row,size){
 const kept=look.previews&&drawable(row)&&Covers.get(smallKey(row,size));
 if(size==='tile'&&kept?.lost)return lostFace(row,kept);
 return kept?.image?pictureFace(kept,row.kind==='video'):size==='thumb'&&look.previews&&!drawable(row)&&(Covers.faceOf(row)||linesFace(row))||typeSign(row);
}
// How the saved text of a mail names its sender: "From: Ada <ada@x> · 2025-11-27".
const FROM=/^From: ([^<…]*[^\s<…])\s*<[^>]*>(?: · [\d-]+)?/u;
// No picture of it can be drawn: a small sheet with the lines it was found by.
function linesFace(row){
 const bare=words=>row.kind==='docx'?plainLine(row,words):words.replace(FROM,(_,person)=>t('From {person}',{person})),best=evidence(row).best;
 const lines=[...new Set([best,...(row.lines||[]).filter(l=>l!==best)].map(l=>bare(compact(l?.text))).filter(Boolean))];
 if(!lines.length&&row.opening?.text)lines.push(...row.opening.text.split(/\n| … /u));
 if(!lines.length)return null;
 const face=newFace('lines');
 FileView.small(face,{kind:row.kind,lines,words:wordsOf(row)});
 // What the name's own ending does not say.
 if(!ending(row.file.name)||mailSubject(row)){const kind=typeSign(row);kind.className='kindSign sign';face.append(kind)}
 return face;
}
const wordsOf=row=>wordsIn(wordsShown(row)).filter(w=>!row.little?.has(w.toLocaleLowerCase()));
function pictureFace(data,film){
 const face=newFace('shot'+(film?' film':''));face.append(imageOf(data));face.cut=data.image.cut;return face;
}
// An image that can't be shown stands in the line with its name, and says why.
function lostFace(row,data){
 const face=newFace('lost'),name=make('bdi','',shortName(row.file.name,22));
 const why={large:t('Too large to show here'),sound:t('Only sound, no picture'),program:Item.STATES.never[0]}[data.lost]||t('Could not be read');
 face.append(name,make('span','',why));return face;
}
// Why a file shows no words, as a small sign, with two words where the person can do something; its sentence stands in the tooltip.
function stateSign(row,f){
 const why=Item.wordless(row,f.worded);if(!why)return null;
 if(why.sign==='clock')return Waiting.sign(row);
 const sign=make('span','state');sign.append(icon(why.sign),why.words);sign.dataset.tip=why.more;return sign;
}
// A picture came, or none can be drawn: what its row says may change.
function resaid(row,data){
 if(!drawnOrNot(row,data))return;
 const i=list.rows.indexOf(row),node=list.mounted.get(i);if(!node||i<list.tiles)return;
 const sign=node.querySelector('.state');if(sign)sign.dataset.tip=nameOnly(row);
 node.setAttribute('aria-label',namedResult(row,labelFor(row),folderTail(row)));
}
const lettersOf=s=>wordsIn(compact(s).toLocaleLowerCase());
// The line that answers, as much of it as a row can show. One that only says the name again
// tells nothing new.
// The file inside an archive the words stand in: its name, or its whole path where only a folder in there was found.
function insideOf(f){
 const path=f.ev.src?.members?.at(-1)?.name||'',name=path.split('/').at(-1);
 return holdsFound(path)&&!holdsFound(name)?path:name;
}
// Packed program text tells nobody anything.
const packed=text=>(text.match(/[{}()[\];=<>*&|]/gu)||[]).length>text.length*.1;
function leadOf(row,f,room){
 const lead=make('span','lead'),byName=row.found_by==='name',meant=row.found_by==='meaning';
 if(!room)return lead;
 const matched=Number.isInteger(f.ev.best?.matchedByte)&&!byName&&!meant;
 const cells=f.ev.best?.cellRowClue,wrapped=f.wrapped;
 if(cells&&!wrapped&&(meant||!folderFound(row,cells.map(c=>c[1]).join(' ')))){
   for(const [i,[address,value]] of cells.entries()){
     if(i)lead.append('; ');
     lead.append(address+': ',matched?paint(compact(value)):compact(value));
   }
   return lead;
 }
 let text=wrapped?wrapped.lines.join(wrapped.pages?' → ':' ↵ '):f.lead;
 if(!wrapped&&!f.mail&&!f.worded)text=plainLine(row,row.opening?.text)||(meant?f.lead:'');
 const inside=insideOf(f),named=new Set(lettersOf(f.topic+' '+inside)),tells=part=>lettersOf(part).some(w=>!named.has(w));
 // The dotted lines of a table of contents are no words.
 text=text.replace(/(?:\s*[.…_]){4,}\s*/gu,' … ').split(' … ').filter(tells).join(' … ');
 // The heading is the name again: the next line the file was found by says more.
 if(!text&&f.worded&&!f.mail)text=(row.lines||[]).map(l=>plainLine(row,l.text)).find(tells)||'';
 // The file name of a saved mail is a date or a number; its subject and sender say what it is.
 if(row.kind==='mail'||row.kind==='msg'){
   text=text.replace(FROM,'$1');
   if(f.detail&&!text.includes(f.detail)&&tells(f.detail))text=f.detail+(text&&' … ')+text;
 }
 if(inside&&packed(text))text='';
 // Neither name nor line holds a searched word, but a folder does: which one, or the row
 // would not say why it is here.
 const by=f.mail||meant?'':folderFound(row,text);
 if(by){lead.append(paint(by));return lead}
 if(row.alike)text=t('Looks like it');
 // A photo found by its name or place says which place, not the stray letters read in it.
 else if((row.near||row.taken)&&!f.worded)text=row.near?t('Near {place}',{place:row.near}):'';
 if(!text)return lead;
 if(matched&&!wrapped)text=fromMatch(text,room);
 lead.append(matched?paint(text):text);
 return lead;
}
function folderFound(row,text){
 if(holdsFound(row.file.name)||holdsFound(text))return '';
 const parts=String(row.file.parent||'').split(/[\\/]/).filter(Boolean),at=parts.findLastIndex(holdsFound);
 return at<0?'':parts.slice(at).join(' / ');
}
// Begins where the file's line begins, unless the found word would then stand past the room;
// the end is cut by the row itself.
function fromMatch(text,room){
 const m=list.pattern&&text.search(list.pattern),long=m>=0?/^[^\s]+/u.exec(text.slice(m))?.[0].length||0:0;
 if(!(m+long>room))return text;
 let from=Math.max(0,Math.min(m,m+long+2-room));
 const gap=text.indexOf(' ',from);if(from&&gap>=0&&gap<m)from=gap+1;
 return from?'… '+text.slice(from).replace(/^… /u,''):text;
}
// About as many letters as fit into one line of a row beside its picture: of its name, of its words.
function rowRoom(){
 const wide=(results.clientWidth||innerWidth),room=wide-(wide<TIGHT?92+12:158+18)-24,big=look.larger;
 return {name:Math.max(10,Math.floor(room/(big?10.4:9.4))),lead:Math.max(16,Math.floor(room/(big?8.3:7.4)))};
}
// The matching words have two lines, beside a name of two lines one.
const leadRoom=f=>{const r=rowRoom();return Math.floor(r.lead*(f.topic.length>r.name?1:1.85))};
// The rows drawn anew, measured once all of them stand: how many lines the name takes, and whether
// the found word is in sight. Where it is not, what stands before it gives way.
function settleRows(nodes){
 const all=nodes.filter(n=>n.isConnected).map(n=>n.querySelector('.words')).filter(Boolean);
 for(const [w,long] of all.map(w=>{const t=w.querySelector('.topic');return [w,t.offsetHeight>1.5*parseFloat(getComputedStyle(t).lineHeight)]}))if(w.classList.contains('long')!==long)w.classList.toggle('long',long);
 // Wide letters need more room than was counted: the middle gives way further, so the end stays in sight.
 for(const t of all.map(w=>w.querySelector('.topic')).filter(t=>t.whole))for(let room=t.textContent.length-3;room>12&&t.scrollHeight>t.clientHeight+3;room-=3)t.replaceChildren(...t.write(shortName(t.whole,room)).childNodes);
 const hidden=lead=>{
  const mark=lead.querySelector('mark'),m=mark?.getBoundingClientRect(),l=lead.getBoundingClientRect();if(!m||!l.height)return false;
  return m.bottom>l.bottom+3||lead.scrollHeight>lead.clientHeight+3&&m.bottom>l.bottom-6&&m.right>l.right-18;
 };
 for(const lead of all.map(w=>w.querySelector('.lead')).filter(Boolean).filter(hidden)){
  const kids=[...lead.childNodes],at=kids.indexOf(lead.querySelector('mark')),before=kids.slice(0,at).map(n=>n.textContent).join('');
  for(let keep=before.length>>1;;keep>>=1){
   const cut=before.slice(before.length-keep),gap=cut.indexOf(' ');
   lead.replaceChildren('… '+(keep&&gap>=0?cut.slice(gap+1):'').replace(/^(?:…\s*)+/u,''),...kids.slice(at));if(!keep||!hidden(lead))break;
  }
 }
}
// A name too long for its two lines loses its middle, never its end.
function shortName(name,room=Math.floor(rowRoom().name*1.8)){
 if(name.length<=room)return name;
 const end=nameEnd(name)||name.slice(-10);
 return name.slice(0,Math.max(4,room-end.length-2)).trimEnd()+' … '+end.replace(/^[\s_-]+/u,'');
}
const sameName=row=>list.rows.some(r=>r!==row&&r.file.name===row.file.name);
// What tells results of one name apart, beside the name: the folder, or of a mail its sender. A mail always says its
// day. That of a file also stands there when the search asked for it, but not beside the day a document says of itself.
function asideOf(row,f,folder,below){
 // The day a saved mail's file was changed is not the day it was sent.
 const date=!f.mail&&row.kind!=='mail'&&row.kind!=='msg'||f.mail?.date?f.date:'',own=ownDayOf(row,f,below),listed=listedDay(row);
 const day=listed?listed.own?'':listed.said:askedDay(f.when)&&!own?saidDay(row,f,date):'';
 if(!f.mail)return [insideOf(f),sameName(row)&&folder,day].filter(Boolean).join(', ');
 const alike=list.rows.some(r=>r!==row&&mailSubject(r)===f.topic);
 return [alike&&!below.includes(f.mail.sender||'-')&&f.mail.sender,date?!below.includes(date)&&date:!own&&day].filter(Boolean).join(', ');
}
// The day a file was changed is said as that, so that nobody takes it for the day of what is written in it.
const saidDay=(row,f,date)=>date&&!f.mail&&!row.taken?t('Changed {day}',{day:date}):date;
// The day a document says of itself, unless its words below say it already; in a list by days the one it is listed by.
function ownDayOf(row,f,below){
 const listed=listedDay(row),own=listed?listed.own&&!f.mail?.date?listed.said:'':writtenDay(row,f.mail);
 return own&&![own,!listed&&compact(row.dated.line||'')].some(said=>said&&below.includes(said))?own:'';
}
// Where it was taken from is said on pointing.
function ownDayNode(row,own){
 const n=make('bdi','apart own',own),line=compact(row.dated?.line);
 n.dataset.tip=line?t('In the file: “{words}”',{words:line}):row.taken?t('Taken {day}',{day:own}):t('From {day}',{day:own},'a file');return n;
}
// The day the search asked for is never cut.
function apartOf(text,day){const n=make('bdi',day?'apart day':'apart cut');n.append(paint(text));return n}
function nameOf(row,f,folder,below=''){
 const topic=make('bdi','topic'),name=f.mail?f.topic:shortName(f.topic);
 const write=text=>{const n=make('span');n.append(paint(text));return n};
 topic.append(...write(name).childNodes);if(!f.mail){topic.whole=f.topic;topic.write=write}
 topic.dataset.tip=[row.file.full,f.detail,f.phrase].filter(Boolean).join('\n');
 const box=make('span','naming'),aside=asideOf(row,f,folder,below),own=ownDayOf(row,f,below),sign=stateSign(row,f);
 box.append(topic,...(aside?[apartOf(aside,[f.date,saidDay(row,f,f.date),listedDay(row)?.said].includes(aside))]:[]),...(own?[ownDayNode(row,own)]:[]),...(sign?[sign]:[]));
 return box;
}
// The name of an image stands at its lower edge while it is chosen or pointed at, and what else is known of it.
function captionOf(row,f,folder){
 const box=make('span','caption'),name=make('bdi','topic cut'),aside=[asideOf(row,f,folder,''),ownDayOf(row,f,'')].filter(Boolean).join(', '),lead=leadOf(row,f,Math.max(12,Math.floor(list.wide/list.cols/7)));
 box.setAttribute('aria-hidden','true');name.append(paint(f.topic));keepNameEnd(name,f.topic);box.append(name);
 if(aside)lead.prepend(aside+(lead.textContent?', ':''));if(lead.textContent)box.append(lead);
 return box;
}
function rowNode(row,i){
 const f=labelFor(row),folder=folderTail(row),tile=i<list.tiles;
 const cell=make('div',tile?'row tile':'row');
 cell.id='choice-'+list.id+'-'+i;
 cell.setAttribute('role','option');cell.setAttribute('aria-selected',!chooseAgain&&i===list.index);
 cell.setAttribute('aria-posinset',i+1);
 cell.setAttribute('aria-setsize',list.data.withheld?-1:list.data.total+list.alike.length);
 cell.setAttribute('aria-label',namedResult(row,f,folder));
 cell.append(faceOf(row,sizeOf(i)));
 if(isPile(i)){
   cell.classList.add('pile');cell.setAttribute('aria-label',pileWords());
   const more=make('span','beyond','+'+num(list.beyond+1)),said=make('span','caption',pileWords());for(const n of [more,said])n.setAttribute('aria-hidden','true');cell.append(more,said);
 }else if(tile)cell.append(captionOf(row,f,folder));
 if(!tile){
   const words=make('span','words'),lead=leadOf(row,f,leadRoom(f));
   words.classList.toggle('long',f.topic.length>rowRoom().name);
   if(['code','json'].includes(row.kind))lead.classList.add('mono');
   words.append(nameOf(row,f,folder,lead.textContent),lead);cell.append(words);
 }
 // Both have their place in every row, whether something stands there or not: nothing moves for them.
 const pin=make('span','pinned'),note=make('span','note');pin.append(icon('pin'));note.append(make('span','heldIn cut'));
 if(!tile&&row.copies?.length)note.append(make('span','',copiesOf(row)));
 (cell.querySelector('.words')||cell).append(note);cell.append(pin);
 markRow(cell,row);
 const epoch=list.id,active=()=>epoch===list.id&&list.rows[i]===row&&!list.asking;
 let touched=false,spent=false;
 // Rows and the images in the line alike can be dragged onto an open Space.
 cell.addEventListener('pointerdown',e=>{
   touched=e.pointerType==='touch';
   // A press that closes a pop-up over the list does nothing more.
   spent=Float.used(e);if(spent)return;
   if(!isPile(i))Surface.begin(e,row,()=>Layout.wish(row),active);
   if(e.button===0){
    e.preventDefault();
    // The list has the keyboard then, not a button pressed on the right before.
    if(!touched&&![input,results].includes(document.activeElement))input.focus({preventScroll:true});
   }
 });
 cell.addEventListener('click',ev=>{
   if(spent){spent=false;return}
   if(!active())return;
   // A finger cannot point first: its first tap on an image shows the words, the second reads.
   if(isPile(i)){showImages();return}
   // While a file is held, the next one pressed is what it is compared with.
   if(list.held&&!isHeld(row)){select(i,!tile);inspect(row,true);return}
   const first=tile&&touched&&i!==list.index;
   select(i,!tile);
   if(!tile){if(ev?.detail>1)Opened.large(row);else Opened.toggle(i)}
   else if(!first)inspect(row);
 });
 return cell;
}
const copiesOf=row=>many(row.copies.length+1,'{n} copy','{n} copies');
// The mail a mailbox was found by, and what the Space knows the row by: that mail, or the file.
// Its print never means another mail; its number soon does, in a list older than the mailbox.
const foundMail=row=>{const m=row.kind==='mbox'||row.kind==='pst'?evidence(row).src?.mail:null;return m?.print?m:null};
const identityOf=row=>{const m=foundMail(row);return row.file.identity+(m?'#'+m.print:'')};
// Of a file that is gone or out of reach there is nothing to do first.
const firstAct=row=>{const k=keptMail(row);return Item.lost(row)&&!k?null:Item.first(row.file.opens!==false,k,{original:()=>openOriginal(row),folder:()=>openOriginal(row,true),subject:()=>copySubject(k.subject)})};
const calledOf=row=>foundMail(row)?mailSubject(row):row.file.name;
// Whether it is the one that waits for another to be compared with: two mails of one mailbox are two.
const isHeld=row=>!!row&&!!list.held&&identityOf(row)===identityOf(list.held);
// Kept in the Space: a pin says it, with a name when it is another Space. Shown there now: a
// screen reader hears it.
const isKept=row=>Space.status().kept.includes(identityOf(row));
function markRow(node,row){
 if(!row)return;const now=Space.status(),id=identityOf(row),here=now.kept.includes(id),other=here?'':now.other?.get(id)||'';
 node.classList.toggle('kept',here);node.classList.toggle('elsewhere',!!other);
 const name=node.querySelector('.heldIn');if(name)name.textContent=other&&t('In {space}',{space:other});
 const said=now.shown.includes(id)?t('Open now'):other?t('Kept in {space}',{space:other}):here?t('Kept'):'';
 if(said)node.setAttribute('aria-description',said);else node.removeAttribute('aria-description');
 if(here&&outgoing?.id===id)carryOut();
}
// A card comes out of the picture of its result, so that one sees where it went; it is there once the Space has it.
let outgoing=null;
function keepRow(row){
 const id=identityOf(row);if(isKept(row)){Space.takeOut(id);return}
 const face=list.mounted.get(list.rows.indexOf(row))?.querySelector('.face');
 outgoing=face&&{id,box:Travel.boxOf(face),look:Travel.look(face),until:performance.now()+3000};
 Space.keep(Layout.wish(row));
}
function carryOut(){
 const {id,box,look,until}=outgoing,card=Shelf.whole().find(f=>f.identity===id)?.handle,to=()=>Surface.seen(card)||box;outgoing=null;
 if(!look||performance.now()>until||Move.calm()||!Surface.seen(card))return;
 const at=to(),x=at.x+at.w/2,y=at.y+at.h/2,unseen=x<0||y<0||x>innerWidth||y>innerHeight||!!Float.at(x,y);
 Surface.print(card,true);
 Travel.go(id,{from:box,to,was:look,now:Surface.twin(card),early:.3,late:.8,into:unseen,done:t=>{Travel.end(t);Surface.print(card,false)}});
}
function putRow(node,i){
 node.style.top=rowTop(i)+'px';
 if(i<list.tiles)node.style.setProperty('--at',i%list.cols);
}
// Below the rows: how many more there are. It opens the whole list.
// The last word is the person's: what the list should have held.
let moreRows,morePlaces,unmet,partlyEnd;
const expectedButton=()=>button(t('Say what you expected'),()=>Feedback.expected(),'expected');
function showAll(){if(list.all===true)return;const n=shownRows();list.all='near';if(shownRows()===n)list.all=true;list.handled=true;measure();draw();explain()}
function paintMore(){
 const known=list.rows.length-shownRows(),left=list.data?.withheld?known:Math.max(known,(list.data?.total||0)+list.alike.length-shownRows()-list.beyond);
 moreRows.hidden=!list.floor||known<=0;unmet.hidden=!list.floor||!(list.question||'').trim()||list.images||Guide.here();
 const less=(list.data?.less||0)-list.rows.slice(0,shownRows()).filter(r=>r.less).length,near=left-less,only=less>0&&near<=0;
 const some=num(only?less:near)+(list.data?.withheld&&list.more?'+':''),number=make('span','many',some);
 // Where the number stands in the sentence is the language's.
 moreRows.replaceChildren(...only?t('Show {n} less related').split('{n}').flatMap((part,i)=>i?[number,part]:[part]):[t('Show more')+' ',number]);
 moreRows.setAttribute('aria-label',only?some==='1'?t('Show 1 less related result'):t('Show {n} less related results',{n:some}):some==='1'?t('Show more, 1 result'):t('Show more, {n} results',{n:some}));
 if(list.told)moreRows.dataset.tip=list.told;else delete moreRows.dataset.tip;
 // Every place of copied files; once all rows stand there, the button above them says it.
 const places=list.data?.locations||0;
 morePlaces.hidden=!list.floor||list.route!=='files'||places<=(list.data?.total||0)||!$('callout').hidden;
 const copies=places-(list.data?.total||0);morePlaces.replaceChildren(t('Show copies')+' ',make('span','many',num(copies)));
 morePlaces.setAttribute('aria-label',t('Show copies, all {n} locations',{n:num(places)}));morePlaces.dataset.tip=t('Show the copies too, each at its place');
 // Whoever has come to the end and not found it learns what was not searched.
 const end=!unmet.hidden&&moreRows.hidden&&!list.more&&!searching()&&!missed(list.data).length&&partlyRead(list.data)||'';
 // It can take two lines where one stood: the panel grows with it.
 if(partlyEnd.textContent!==end){partlyEnd.textContent=end;Layout.later()}partlyEnd.hidden=!end;
}

function wireResults(){
 RowMenu.wire();
 for(const type of ['pointerdown','pointerover','pointerup','pointercancel'])
  document.addEventListener(type,e=>{pressed=type==='pointerdown'||type==='pointerover'&&pressed&&e.buttons>0},{capture:true,passive:true});
 $('allResults').prepend(icon('back'));$('allResults').onclick=()=>showImages(false);
 moreRows=button('',()=>{showAll();input.focus({preventScroll:true})},'moreRows');
 morePlaces=button('',()=>setRoute('locations'),'moreRows');morePlaces.hidden=true;unmet=expectedButton();unmet.hidden=true;partlyEnd=make('p','partlyRead');partlyEnd.hidden=true;
 rowTools=make('div','rowTools');rowTools.setAttribute('role','toolbar');rowTools.setAttribute('aria-label',t('This result'));
 for(const type of ['pointerdown','click','contextmenu'])results.addEventListener(type,pressedBefore,true);
 // Only a hand that moves points. New results arriving under a resting pointer do not.
 results.addEventListener('pointermove',ev=>{
  const at=ev.screenX+' '+ev.screenY,moved=hand&&hand!==at;hand=at;
  if(!moved||ev.pointerType==='touch')return;
  list.hand={x:ev.clientX,y:ev.clientY};
  const node=underHand(ev.target);if(node)pointAt(node);
 });
 results.addEventListener('wheel',ev=>{slid=null;list.hand={x:ev.clientX,y:ev.clientY}},{passive:true});
 results.addEventListener('pointerleave',stopPointing);
}
// Where an arrow leads. The images of one line are one step from the rows; Left and Right move
// among them, but in the field only once the choice was moved, so that a typed word stays editable.
function stepTo(key){
 const i=list.index,tiles=list.tiles,cols=list.cols,n=list.rows.length,page=Math.max(1,Math.floor((results.clientHeight||0)/list.rowHeight)-1);
 if(i<tiles){
   const last=Math.floor((tiles-1)/cols)===Math.floor(i/cols);
   if(key==='ArrowRight'&&atEnd()&&i+1<tiles)return i+1;
   if(key==='ArrowLeft'&&atEnd()&&list.steered&&i>0)return i-1;
   if(key==='ArrowDown')return last?tiles<n?tiles:tiles-1:Math.min(i+cols,tiles-1);
   if(key==='ArrowUp')return i>=cols?i-cols:i;
   if(key==='PageDown')return last?Math.min(n-1,tiles+page-1):Math.min(i+cols*Math.max(1,Math.floor((results.clientHeight||0)/list.tileHeight)),tiles-1);
   if(key==='PageUp')return Math.max(i%cols,i-cols*Math.max(1,Math.floor((results.clientHeight||0)/list.tileHeight)));
   return null;
 }
 if(key==='ArrowDown')return i+1;
 if(key==='ArrowUp')return i>tiles||!tiles?i-1:list.way==='line'?Math.min(list.lastTile||0,tiles-1):Math.floor((tiles-1)/cols)*cols;
 if(key==='PageDown')return i+page;
 if(key==='PageUp')return Math.max(tiles,i-page);
 return null;
}
const atEnd=()=>input.selectionStart===input.value.length&&input.selectionEnd===input.value.length;
