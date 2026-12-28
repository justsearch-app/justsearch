'use strict';
// The search field and its results: asking, answering, drawing the rows, choosing one.
// Owner: search bar and results. The list is written here; others read it.
const results=$('results'), stage=$('work');
const list={id:0,question:'',route:'files',rows:[],index:0,pattern:null,data:null,
  waiting:false,paging:false,more:false,dirty:false,mounted:new Map(),floor:null,
  frame:0,at:'',held:null,holdNext:null,asking:false,stamp:'',timer:null,
  // Enter was pressed before the rows stood: it counts for the first answer to these words.
  enter:false,
  error:'',scope:'',anchor:null,presentedRoute:null,previous:false,
  // How the results stand (look/results.js): the answers in their rank, how many of them are images on top.
  ranked:[],alike:[],looks:null,steady:false,chosen:false,tiles:0,cols:6,room:6,way:null,pictures:false,all:false,peek:null,hand:null,steered:false,lastTile:0,
  tileHeight:144,rowHeight:136,wide:0,told:'',opened:null,shutting:null};
asking(()=>list);
const stampOf=data=>[data.index?.number,data.index?.commit,data.index?.last_commit,data.index?.found].join(':');
let joined=!window.letterNativeBoot, incomingView=null, recoverChoice=null, chooseAgain=false, lastBookmark='';
const current=()=>chooseAgain?null:list.rows[list.index];
const returningToChoice=()=>recoverChoice?.fromClue===true;
function abandonClueChoice(){if(returningToChoice())recoverChoice=null}
function rememberView(){
 if(!window.letterNativeBoot||!joined||!status||incomingView||recoverChoice)return;
 const row=!list.waiting&&!list.asking&&current();
 const question=input.value;
 const view=new TextEncoder().encode(question).length<=32768?{
    question,scope:searched().scope,route:list.route,clues:deskClues.applied(),
    choice:row?{identity:row.file.identity,version:row.file.version??null,at:list.data?.at||'',position:list.index}:null,
    open:Space.front()
 }:null;
 const signature=JSON.stringify(view);
 if(signature!==lastBookmark){lastBookmark=signature;send({kind:'remember',view})}
}
function recoveredSelection(data){
 const c=recoverChoice;
 if(!c)return;
 for(let i=0;i<list.rows.length;i++){
   const row=list.rows[i];
   if(row.file.identity===c.identity&&row.file.version===c.version&&(c.version!=null||data.at===c.at)){
      recoverChoice=null;chooseAgain=false;select(i);Space.mark(identityOf(row),Layout.wish(row).words);return;
   }
 }
 // Fetch only the known previous depth, not the whole collection. If the
 // identity changed or vanished, the first different file is not its replacement.
 if(list.more&&list.rows.length<=Math.min(c.position,4096)&&data.at===c.at){more();return}
 recoverChoice=null;chooseAgain=true;
 list.mounted.get(list.index)?.setAttribute('aria-selected','false');
 input.removeAttribute('aria-activedescendant');
 if(c.fromClue)tell(t('The chosen result has changed. Choose one again.'),'search');
 else tell(t('Your search is back. The chosen result has changed; choose one again.'));
}
const same=(a,b)=>a&&b&&a.file.identity===b.file.identity&&a.file.version===b.file.version;
const routeName=()=>list.route==='names'?t('Names only'):list.route==='locations'?t('With all copies'):'';
const visible=()=>{
  const selected=list.mounted.get(list.index);
  if(!selected)return false;
  // Its middle decides, so that a row a little under the edge, or taller than the list, can still
  // be opened.
  const r=selected.getBoundingClientRect(),box=results.getBoundingClientRect(),middle=(r.top+r.bottom)/2;
  return middle>=box.top&&middle<=box.bottom;
};
// What Enter does with the chosen result: first the part under the row, then the file large. An image has no part: it is one.
function enter(){
 const row=current();if(!row)return;
 if(list.held&&!isHeld(row))inspect(row,true);
 else if(list.index<list.tiles)inspect(row);
 else if(Opened.holds(row))Opened.large(row);
 else Opened.open(list.index);
}
const countAnnouncement=()=>[$('count').textContent,$('explain').textContent,!list.rows.length&&results.querySelector('h1')?.textContent].filter(Boolean).join('. ');
hear('settled',data=>{if(data.id===list.id){list.settled=data.id;explain()}});
function explain(){
 window.Collect?.follow();
 sayAbove();
 $('allResults').hidden=!list.images;
 $('explain').parentNode?.classList.toggle('said',!!$('explain').textContent||['allResults','filter','callout'].some(id=>!$(id).hidden)||!!list.error);
 Waiting.sync();
}
// What the list can't show by itself: that no file has a word, that nothing really fits, and what isn't read. Said once
// nothing more is coming; without any result the page in place of the list says it.
function missed(data){
 if(!data||list.waiting||list.error||!list.ranked.length||searching()||list.images)return [];
 const words=(data.nowhere||[]).map(words=>t('“{words}”',{words})),far=!!list.rows[0]?.less,out=[];
 if(words.length&&words.length<4)out.push(t('No file read here has {words}.',{words:oneOf(words)}));
 if(far)out.push(out.length?t('These are the closest.'):t('Nothing really fits. These are the closest.'));
 const cover=data.content?.not_covered,bad=out.length&&cover?.exact===true?cover.recognition?.failed||0:0;
 if(bad)out.push(many(bad,'{n} page couldn’t be read','{n} pages couldn’t be read')+'.');
 const part=out.length&&partlyRead(data);if(part)out.push(part);
 return out;
}
// Of a very large file only a part is read, of a mailbox the newest mails. Which files that are is asked for only
// once it is to be said; until the answer is there, and without one, it is said how many. That number is of all
// folders: with a filter it waits for the answer, or it would count what the search leaves aside.
const partly={key:'',id:0,told:null,none:false};
// Nothing is null; empty is what is asked for and not known yet.
function partlyRead(data){
 const covered=data?.content?.not_covered,clues=deskClues.applied();
 if(list.route==='names'||data?.withheld||covered?.exact!==true||clues.kind==='pictures')return null;
 const count=Object.entries(covered).reduce((n,[k,v])=>k.startsWith('cut ')?n+v:n,0);if(!count)return null;
 const key=JSON.stringify([data.at,list.scope,clues,clues.space?list.id:0]);
 if(partly.key!==key){Object.assign(partly,{key,id:++request,told:null,none:false});send({kind:'partly',ask:{id:partly.id,scope:list.scope,clues}})}
 const all=n=>many(n,'Only part of {n} file was read, the rest is not found.','Only part of {n} files was read, the rest is not found.'),{told}=partly;
 if(!told)return partly.none||!(clues.kind||clues.folder!=null||clues.space||clues.start||clues.end)?all(count):'';
 return [...told.mails.map(m=>m.since?t('Only mails from {day} on were read in “{file}”.',{day:mailDay(m.since),file:m.name}):t('Only the newest mails were read in “{file}”.',{file:m.name})),
  told.alone?t('Only part of “{file}” was read.',{file:told.alone}):!told.others?'':told.mails.length?t('Only part of {n} other files was read.',{n:num(told.others)}):all(told.others)].filter(Boolean).join(' ')||null;
}
hear('partly',data=>{
 if(data.id!==partly.id)return;
 if(data.mails)partly.told=data;else partly.none=true;
 explain();
 const line=[...results.querySelector('.none')?.children||[]].find(n=>n.querySelector('.partlyRead'));
 if(line){line.querySelector('.partlyRead').textContent=partlyRead(list.data);line.hidden=!line.textContent.trim();Layout.later()}
});
const searching=()=>list.waiting||!!list.data?.follows&&list.settled!==list.id&&!list.error;
function sayAbove(){
 window.Notes?.draw();
 clueTrialButtons();
 const data=list.data, showing=list.question.length>0;
 const corrected=showing&&!list.waiting&&!list.error&&data?.wordCorrections;
 const also=corrected?.length?t('Also searched {words}.',{words:corrected.map(([from,to])=>t('“{to}” for “{from}”',{from,to})).join('; ')}):'';
 const correction=$('searchedInstead'),description=[also,...showing?missed(data):[]].filter(Boolean).join(' ');
 // What isn't read yet is a sign of its own: pressed, it says when that is ready and searches again by then.
 const cover=data?.content?.not_covered,gaps=description&&showing&&missed(data).length?unreadOf(cover,{lost:false}):[],unread=gaps.length?gaps.reduce((a,b)=>t('{a} and {b}',{a,b})):'';
 if(correction.dataset.said!==description+'\n'+unread+'\n'+list.id){
  correction.dataset.said=description+'\n'+unread+'\n'+list.id;
  correction.replaceChildren(description,...unread?[' ',Waiting.gap(unread,{files:cover.waiting||0,pages:cover.recognition?.waiting||0})]:[]);
 }
 correction.hidden=!description;
 // Nothing moves for reading in the background (the still ring says it); only this search, when slow,
 // until its last results are here: those by meaning and the pictures come after the words.
 $('meter').hidden=!(list.slow&&searching());
 $('clear').hidden=!input.value;
 const meaningReady=list.meaning==='ready';
 $('incoming').hidden=!(list.dirty||meaningReady)||!showing;
 $('incoming').textContent=list.dirty?t('Show new results'):t('Show results by meaning');
 $('filter').hidden=list.route==='files';
 $('filter').textContent=routeName()+' ×';
 $('callout').hidden=true;
 $('count').textContent='';
 $('explain').textContent='';
 if(!showing)return;
 if(list.waiting){
   $('count').textContent=t('Searching…');
   return;
 }
 if(!data||list.error){$('count').textContent=$('explain').textContent=list.error?t('Search stopped'):t('Checking folders…');return}
 const limited=!!data.limited;
 const copies=data.locations>data.total;
 // If this question already checked names and found none, the Names route
 // would just show an empty list. Keep the person's question and results.
 // Search by meaning always fills the list. Too many are only what the words or names bring.
 const crowded=limited&&!(data.meaning_eligible>0&&Math.max(data.word_matches,data.name_matches)<=data.locations);
 const refine=list.route==='files'&&crowded&&!copies&&!data.withheld&&data.names_searched===true&&data.name_matches===0;
 // In sight only what changes the next step. How the search was made is told where the list
 // goes on ("12 more"), and to a screen reader with the count.
 const act=[],told=[];
 if(refine)act.push(t('Too many results. Add a word.'));
 if(data.content?.question_cut)act.push(t('Only part of the question was searched'));
 if(limited&&deskClues.applied().newest)told.push(t('Newest of the first results only. Add a word to have them all in order'));
 if(data.daysFollow)told.push(t('Some files still stand by the day they were changed'));
 if(data.wordForms)told.push(t('Similar words were searched too'));
 if(data.wordStarts==='used')told.push(t('Longer words that begin the same were searched too'));
 if(data.wordStarts==='more')told.push(t('Type another letter to search longer words too'));
 // Typing is answered by words; with the meaning model its results follow when typing
 // pauses, unless the model fails or takes longer than a few seconds (search.rs MEANING_WAIT).
 if(data.content?.fallback||data.meaningFollows&&list.meaning==='late')told.push(t('Search by meaning did not answer'));
 if(list.alike.length)told.push(many(list.alike.length,'Includes {n} picture by how it looks','Includes {n} pictures by how they look'));
 $('count').textContent=[data.withheld?many(list.ranked.length,'{n} result shown','{n} results shown'):limited?many(data.total,'{n} result kept','{n} results kept'):many(data.total,'{n} result','{n} results'),...told].join('. ');
 if(list.alike.length&&!list.ranked.length)act.push(list.alike.length===1?t('No file holds these words. This picture looks like it.'):t('No file holds these words. These pictures look like it.'));
 list.told=told.join('\n');
 $('explain').textContent=act.join('. ');
 // Every place of copied files is a question of the whole list, not of its first rows.
 if(list.route==='files'&&!refine&&(copies?list.all||list.way==='page':crowded)){
   $('callout').hidden=false;
   $('callout').textContent=copies?t('Show all copies'):t('Search names only');
 }
 paintMeaningOffer();paintMore();
}
// A same-question index refresh removes the empty actions while its answer is in flight.
// Park focus on the field. Typing, clicking it or leaving it cancels any return to the action.
let returningEmptyAction=null;
function resultSurface(previous=list.previous){
 list.previous=previous;
 results.classList.toggle('previous',previous);
 results.inert=list.waiting||list.asking;
 if(list.waiting)results.setAttribute('aria-busy','true');
 else results.removeAttribute('aria-busy');
}
function detach(keepPaint=false){
 window.Collect?.clear();
 list.floor=null;list.peek=null;moreRows.hidden=morePlaces.hidden=unmet.hidden=partlyEnd.hidden=true;rowTools.remove();
 list.mounted.clear();
 if(!keepPaint){
   results.replaceChildren();
   results.scrollTop=0;
   list.presentedRoute=null;
 }
 input.removeAttribute('aria-activedescendant');
 input.setAttribute('aria-expanded','false');
 resultSurface(keepPaint);
}
// Routes and deliberate one-clue trials need no pause for more keystrokes.
// Stay asynchronous so recovery state is set before this request can answer.
// What stood in the field, step by step. The web view's own undo mixes up the words once the program has
// written there too: Escape, a step back, a word put in from elsewhere.
const fieldSteps={all:[''],at:0,when:0,grew:false};
function noteField(){
 const w=fieldSteps,now=input.value,was=w.all[w.at],grew=now.length>was.length;if(now===was)return;
 // Letters typed or deleted one after the other are one step.
 const on=was&&now&&(grew?now.startsWith(was):was.startsWith(now))&&grew===w.grew&&performance.now()-w.when<1000;
 w.all.splice(on?w.at:w.at+1,Infinity,now);if(w.all.length>100)w.all.shift();
 w.at=w.all.length-1;w.when=performance.now();w.grew=grew;
}
function turnField(redo){
 const to=fieldSteps.at+(redo?1:-1);if(list.asking||!(to in fieldSteps.all))return;
 fieldSteps.at=to;fieldSteps.when=0;input.value=fieldSteps.all[to];askAnew();
}
function askNow(){ask(false,0)}
function ask(refresh=false,delay=refresh?0:42) {
 // A refresh nobody typed waits while a result is dragged to the Space; it runs after the drop.
 if(refresh&&Surface.holding()){Surface.afterDrag(()=>ask(refresh,delay));return}
 noteField();
 if(refresh)abandonClueChoice();
 if(!refresh)clearResultsOpenIssue();
 if(refresh)Surface.cancelDrag();
 else Surface.queryChanged();
 Layout.asked(refresh);
 if(!refresh&&!incomingView){recoverChoice=null;chooseAgain=false}
 cancelOpen();
 if($('message').dataset.scope==='search'){$('message').hidden=true;clearTimeout(notice)}
 if(!searchable())return;
 const at=searched(),question=input.value.trimStart(); // A trailing space finishes the last word.
 const ready=at.index?.found==='ok'&&at.index?.commit>0;
 // An edit may retain the painted list, not its actions. No reuse across
 // removed scope, incompatible routes, blank queries or unavailable indexes.
 const keepPaint=!!(question&&ready&&list.scope===at.scope&&(list.presentedRoute===list.route||list.presentedRoute==='locations'&&list.route==='files')&&
    (list.previous||list.floor?.childElementCount));
 const keep=refresh&&question===list.question&&current();
 const label=refresh&&question&&question===list.question&&ready&&list.data&&!list.rows.length&&list.scope===at.scope?focusedEmptyAction():null;
 returningEmptyAction=null;
 if(label){input.focus({preventScroll:true});returningEmptyAction=label}
 // A list nobody touched has no row to stay at: the new one starts at its best answer. A choice
 // taken along once counts as one the next time too.
 list.chosen=refresh&&question===list.question&&(list.handled||list.chosen||results.scrollTop>0);
 list.anchor=keep&&list.chosen?{row:keep,index:list.index,offset:results.scrollTop-rowTop(list.index),top:results.scrollTop<=0}:null;
 clearTimeout(list.timer);
 forgetPages();if(delay)restPages(TYPING);
 Opened.leave(!!keep);
 const slow=refresh&&question===list.question&&list.slow&&searching();
 list.enter=false;
 list.id=++request;
 const all=refresh&&question===list.question&&list.all;
 list.question=question;
 list.rows=[];list.ranked=[];list.alike=[];list.looks=list.early=null;list.steady=false;list.tiles=0;list.way=null;list.beyond=0;list.images=false;list.little=null;list.pictures=false;list.all=all;list.steered=false;list.lastTile=0;list.told='';
 list.index=0;list.more=false;list.paging=false;list.data=null;deskClues.matches(list.rows);
 list.meaning=null;list.handled=false;list.meaningAsk=false;
 list.pattern=regexFor(question);
 list.error='';list.dirty=false;list.scope=at.scope;list.stamp=stampOf(at);
 list.waiting=!!question&&ready;list.slow=slow&&list.waiting;
 if(list.waiting){const epoch=list.id;slowly(()=>{if(epoch===list.id&&searching()){list.slow=true;explain()}})}
 stage.classList.toggle('home',!question);Layout.fit();
 detach(keepPaint);
 if(!question||!ready){
   send({kind:'search',job:{id:list.id,scope:list.scope,stamp:list.stamp,question:''}});
   if(question)missing();
 }else{
   const epoch=list.id;
   list.timer=setTimeout(()=>{if(epoch===list.id)fetchPage(0)},delay);
 }
 explain();commands();
}
function fetchPage(from){
 if(from)list.paging=true;
 send({kind:'search',job:{id:list.id,question:list.question,scope:list.scope,stamp:list.stamp,route:list.route,from,
       restore_selection:!from&&!!(list.anchor||recoverChoice),
       at:from?list.data.at:null,mode:from?list.data.content?.mode:list.meaningAsk?'both':null,clues:deskClues.applied()}});
}
function more(){
 if(!list.more||list.paging||list.waiting)return;
 fetchPage(list.data.next);
}
// New words are a new question: asking for every copy was meant for the last one.
// Asked by the person, which leads out of the settings.
function askAnew(){if(panel.open)closePanel();if(list.route==='locations')list.route='files';ask()}
function setRoute(route){
 list.route=route;input.focus({preventScroll:true});askNow();
}
const attachQuestion=row=>Object.assign(row,{query:list.question,evidenceQuery:list.evidenceQuery,little:list.little});
// The empty list the results stand in.
function raiseFloor(){
 list.floor=make('div','floor');list.floor.id='result-options';list.floor.setAttribute('role','listbox');list.floor.setAttribute('aria-label',t('Search results'));
 results.replaceChildren(list.floor,moreRows,morePlaces,unmet,partlyEnd);
 results.scrollTop=0;
 list.presentedRoute=list.route;
 input.setAttribute('aria-expanded','true');
}
hear('answer',accept);hear('searchError',accept);
function accept(response) {
 if(response.id!==list.id||!status||searched().scope!==list.scope||list.asking)return;
 const data=response.data;
 if(data?.from&&(!list.data||data.from!==list.data.next||data.at!==list.data.at))return;
 // The first few answers come alone. Whether images belong on top shows in the first dozen,
 // so ask for the rest at once and keep the earlier results until then: nothing jumps.
 if(response.kind!=='searchError'&&!data.from&&data.more&&!list.anchor&&!recoverChoice&&data.hits.length<12){
   list.early=data;list.data=data;list.more=true;
   fetchPage(data.next);return;
 }
 const early=list.early;list.early=null;
 if(early&&response.kind!=='searchError'){
   Object.assign(data,{hits:[...early.hits,...data.hits],from:0,withheld:early.withheld||data.withheld,meaningFollows:early.meaningFollows||data.meaningFollows,pictures:early.pictures});
   for(const [k,v] of Object.entries(early))if(!(k in data))data[k]=v;
 }else if(early){accept({kind:'answer',id:list.id,data:{...early,more:false}});tell(told(response.message),'search');return}
 const entered=list.enter;list.waiting=list.paging=list.enter=false;
 resultSurface(false);
 if(response.kind==='searchError'){
   const returning=returningToChoice();
   abandonClueChoice();
   list.error=told(response.message);
   if(!list.rows.length){results.scrollTop=0;list.presentedRoute=null;missing()}
   else {
     list.more=false;
     tell(returning?t('Couldn’t finish restoring the previous selection. Choose a result to continue.'):list.error,'search');
   }
   explain();commands();Layout.settled();return
 }
 if(data.from){data.withheld||=list.data.withheld;data.meaningFollows||=list.data.meaningFollows;data.follows||=list.data.follows}
 list.data=data;list.more=data.more;list.pictures||=!!data.pictures;
 // Keep the literal question for reopening a reading; its row and reader
 // share the searched words for evidence, including a disclosed correction.
 // Other spellings searched too (Málaga for "malaga") are marked as the file writes them.
 const evidenceQuery=[list.question,...(data.wordCorrections||[]).map(pair=>pair[1]),...(data.wordSpellings||[])].join(' ');
 if(!data.from)list.little=new Set(data.little||[]);
 if(list.little.size||data.wordCorrections?.length||data.wordSpellings?.length)list.pattern=regexFor(evidenceQuery);
 list.evidenceQuery=evidenceQuery;
 for(const row of data.hits){attachQuestion(row);row.copies?.forEach(attachQuestion)}
 list.ranked.push(...data.hits);
 const looks=list.looks;list.looks=null;
 if(data.alike||looks?.at===data.at)list.alike=(data.alike||looks.rows).map(attachQuestion);
 arrange();if(data.from)list.dry=data.hits.some(list.images?isSure:isImage)?0:(list.dry||0)+1;deskClues.matches(list.ranked);
 if(!list.rows.length){results.scrollTop=0;list.presentedRoute=null;missing()}
 else if(!list.floor) {
   raiseFloor();
   Opened.comeBack();
   if(list.anchor) {
     // Reading makes another version of what wasn't read: still the same row.
     const was=list.anchor.row,read=Item.wordless(was,false)?.sign==='clock',next=list.rows.findIndex(row=>same(row,was)||read&&row.file.identity===was.file.identity);
     if(next>=0){list.index=next;if(next>=shownRows())list.all=true}
     else tell(t('The previous selection isn’t in this part of the new list.'));
   }
   measure();
   // A line of images that is new here is not hidden above a list that stood at its top.
   if(list.anchor)results.scrollTop=list.anchor.top&&list.tiles&&underRow(list.index)<=results.clientHeight?0:Math.max(0,rowTop(list.index)+list.anchor.offset);
   list.anchor=null;draw();
 }else {
   // A later page can bring another file of the same name.
   for(const [i,node] of list.mounted){
     if(isPile(i))continue;
     const row=list.rows[i],f=labelFor(row),folder=folderTail(row);
     const label=namedResult(row,f,folder);
     if(node.getAttribute('aria-label')===label)continue;
     node.setAttribute('aria-label',label);
     node.querySelector('.naming')?.replaceWith(nameOf(row,f,folder));
   }
   measure();draw();
 }
 const restore=returningEmptyAction;returningEmptyAction=null;
 if(restore&&!list.rows.length&&document.activeElement===input&&!panel.open)restoreEmptyAction(restore);
 recoveredSelection(data);
 explain();commands();
 announce((meaningAdded&&!data.from?t('Results by meaning added.')+' ':'')+countAnnouncement(),'results');
 if(!data.from)Layout.settled();
 if(!data.from)meaningAdded=false;
 // The bar opens first, so that the row has its place.
 if(entered&&classicUsable()&&!panel.open){Layout.fit();enter()}
}
// The meaning model was starting when this search was answered by words. Once it answers,
// a list nobody has touched is asked again in place; otherwise the newer results are only
// offered, so no row moves under the person's hands. Said once, and focus stays.
let meaningAdded=false;
hear('meaning',meaningArrived);
function meaningArrived(m){
 if(m.id!==list.id||!list.data?.meaningFollows||list.meaning)return;
 if(!m.ready){list.meaning='late';explain();return}
 if(!list.handled&&!panel.open&&!list.paging&&input.value.trimStart()===list.question){
   meaningAdded=true;ask(true);list.meaningAsk=true;return;
 }
 list.meaning='ready';explain();
 announce(t('Results by meaning are ready. Choose Show results by meaning to see them.'),'results');
}
const drawnRows=[];
function mount(i){
 if(list.mounted.has(i))return list.mounted.get(i);
 const row=list.rows[i];if(!row||!list.floor)return;
 const node=rowNode(row,i);
 putRow(node,i);Opened.dress(node,i);
 // Absolute rows still follow their result order in the accessibility tree,
 // even when measure() starts with an existing selection partway down the list.
 let following=Infinity;
 for(const index of list.mounted.keys())if(index>i&&index<following)following=index;
 list.floor.insertBefore(node,list.mounted.get(following)||null);
 list.mounted.set(i,node);drawnRows.push(node);
 return node;
}
function measure(){
 if(!list.floor)return;
 layOut();
 floorHigh();
 for(const [i,n] of list.mounted)putRow(n,i);
 if(rowTools.parentNode===results)placeTools(list.toolsAt);
 Opened.refit();
}
function draw(){
 if(!list.floor)return;
 const top=withoutGap(results.scrollTop),bottom=withoutGap(results.scrollTop+(results.clientHeight||0)),shown=shownRows();
 const spare=i=>i<list.tiles?list.cols:4;
 let first=indexAt(top),last=indexAt(bottom);
 first=Math.max(0,first-spare(first));last=Math.min(shown-1,last+spare(last)+list.cols);
 for(const [i,node] of list.mounted)if(i!==list.index&&i!==list.opened?.index&&i!==list.shutting?.index&&(i<first||i>last)){node.remove();list.mounted.delete(i)}
 for(let i=first;i<=last;i++)mount(i);
 const selected=mount(list.index);
 settleRows(drawnRows.splice(0));
 if(selected&&!chooseAgain)input.setAttribute('aria-activedescendant',selected.id);
 if(list.more&&(list.ranked.length<PORTION||last>=list.rows.length-3&&(list.all||list.way==='page')&&!(list.images&&list.dry>1)))more();
 schedulePictures();Covers.settle();
}
// `placed` when the person pressed the row itself: it stays where the hand is.
function select(i,placed=false){
 if(i!==list.index){cancelOpen();list.handled=true}
 if(!list.floor)return;
 recoverChoice=null;chooseAgain=false;
 if(i>=shownRows())showAll();
 if(i>=list.rows.length)more();
 i=Math.max(0,Math.min(i,list.rows.length-1));
 list.mounted.get(list.index)?.setAttribute('aria-selected','false');
 list.index=i;if(i<list.tiles)list.lastTile=i;
 const row=mount(i);row.setAttribute('aria-selected','true');
 if(!placed)bringIn(i);
 draw();explain();commands();Layout.rested();
}
function bringIn(i){
 const y=rowTop(i),end=FLOOR_TOP+y+heightOf(i)+(list.opened?.index===i?list.opened.gap:0);
 // The first row brings the line above it back into view too.
 if(y<results.scrollTop)results.scrollTop=i===list.tiles&&list.way==='line'?0:y;
 if(end>results.scrollTop+results.clientHeight)results.scrollTop=Math.min(y,end-results.clientHeight);
}
function resizeDesk(){
 if(list.floor){measure();draw();commands()}
}

function composing(value){
 list.asking=value;if(value)window.Collect?.clear();
 resultSurface();
 if(value){cancelOpen();stage.classList.add('composing')}
 else stage.classList.remove('composing');
}
// Called once by letter.js, when every part is there.
function wireSearch(){
 wireResults();
 for(const event of ['blur','pointerdown','keydown','input'])input.addEventListener(event,()=>{returningEmptyAction=null});
 // Whatever the person does next, an Enter still waiting is no longer meant. Holding it down is the same press.
 for(const event of ['keydown','pointerdown'])window.addEventListener(event,ev=>{if(!ev.repeat)list.enter=false},true);
 window.addEventListener('blur',()=>{list.enter=false});
 deskClues.bind(quiet=>{recoverChoice=null;chooseAgain=false;ask(quiet)});
 results.addEventListener('scroll',()=>{
  restPages(PASSING);
  if(!list.frame)list.frame=requestAnimationFrame(()=>{list.frame=0;draw();pointAgain();commands()})
 },{passive:true});
 // Embedded WebKit and WebView2 need not deliver window resize at the same
 // point as CSS layout; observe the actual desk as well.
 window.addEventListener('resize',resizeDesk);
 new ResizeObserver(()=>{if(!stage.hidden)resizeDesk()}).observe(stage);
 $('resultsOpenCheck').onclick=()=>{
  if(!classicUsable()||!matchesResultsOpen(current())||$('resultsOpenCheck').getAttribute('aria-disabled')==='true'||panel.open)return;
  resultsOpenIssue.checkRequested=true;updateResultsOpenIssue();send({kind:'refresh',scope:resultsOpenIssue.scope});
 };
 input.before(icon('search'));
 $('clear').append(icon('clear'));
 $('options').append(icon('settings'));$('narrowSearch').append(icon('narrow'));
 $('clear').onclick=()=>{input.value='';input.focus();askAnew()};
 $('options').onclick=()=>panel.open?closePanel():showPanel();
 $('ring').onclick=()=>Waiting.circle();
 $('incoming').onclick=()=>{const meaning=!list.dirty&&list.meaning==='ready';ask(true);if(meaning)list.meaningAsk=true;input.focus({preventScroll:true})};
 $('callout').onclick=()=>setRoute(list.data?.locations>list.data?.total?'locations':'names');
 $('filter').onclick=()=>setRoute('files');
 results.setAttribute('role','region');results.setAttribute('aria-label',t('Results'));
 input.setAttribute('role','combobox');
 input.setAttribute('aria-controls','result-options');
 input.setAttribute('aria-autocomplete','list');
 input.setAttribute('aria-expanded','false');
 input.setAttribute('maxlength','8192');
 input.addEventListener('select',clueTrialButtons);
 $('tryClue').addEventListener('click',tryClue);
 $('undoClue').addEventListener('click',undoClue);
 input.addEventListener('compositionstart',()=>composing(true));
 input.addEventListener('compositionend',()=>{composing(false);askAnew()});
 input.addEventListener('input',ev=>{if(!ev.isComposing&&!list.asking)askAnew()});
}
