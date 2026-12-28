'use strict';
// The settings and the help: a place in the window, as the Space is one. The cards of the Space step back and those of the
// settings lie there instead, all at once; the search bar stays. Leaving is Escape, the ×, the gear, or searching.
// A change takes effect at once; there is no Apply. What would cost reading again after a slip
// (removing a folder, taking a leave-out rule out, a folder's new location, scan languages) stays marked with
// Undo and is sent only when the settings close. If the window closes first, nothing of it is sent:
// those choices come back unmarked, nothing half done. Leaving something out more is sent at once, beside
// every other save: who types it and closes the window must not find it in the search again.
// The cards in their order. help is there before the search has told its state, and where it couldn't start.
const CARDS={files:filesCard,finds:()=>Finds.card(),look:lookCard,assistants:assistantCard,help:helpCard,keys:keysCard,delete:deleteCard};
const NAMES={files:t('Files'),finds:t('What a search can find'),look:t('Look'),assistants:t('AI assistants'),help:t('Keys and help')};
// What stands inside a card and is asked for by its own name from elsewhere (showPanel): a check that stopped, a download offered.
const INSIDE={reading:'files',scans:'finds',meaning:'finds',pictures:'finds',recordings:'finds'};
// sent: the look on its way to be saved.
const edits={actions:[],display:null,sent:null,rules:new Map()};
// The look as it was last chosen, saved already or not.
const chosenLook=()=>({...look,...edits.sent,...edits.display});
// One save at a time; what comes meanwhile waits. Each says which state it was chosen in: its folder numbers are of then.
function commitNow(actions,display=null){
 edits.actions.push(...actions.map(a=>[status.revision,a]));if(display){edits.display=display;if(editing)Object.assign(editing,display)}
 // What was refused is said until something else is pressed.
 reportEdits('');flushEdits();
}
// A name to leave out, of one folder or everywhere. `typed`: the search looks what here has that name, and saves it as that.
function sendRule(folder,name,entry,typed){
 const id=++request;edits.rules.set(id,{folder,name,entry});reportEdits('');
 send({kind:'apply',id,seen:status.revision,changes:[{op:'exclude',folder,entry,omit:true,typed:!!typed}],display:null});
}
function ruleSaved(id,data){
 const {name,entry}=edits.rules.get(id);edits.rules.delete(id);
 const words=data.error?'':data.nothing?nothingCalled(entry):'';
 if(!editing){if(data.error||words)tell(told(data.error)||t('Left out. {why}',{why:words}));return}
 if(data.error||words){editing.said[name]={words,typed:data.error?entry:''};if(words)announce(words)}
 // What else is being saved shows itself when it is.
 if(saving){if(data.error)reportEdits(data.error)}else refreshPanel(data.error||'');
}
// A folder's name counts for the folder only with its /, so a name nothing has yet says so.
const nothingCalled=v=>v.startsWith('*')?t('Nothing here ends in {name} so far.',{name:v.slice(1)}):t(v.endsWith('/')?'Nothing here is called {name} so far.':'Nothing here is called {name} so far. The name of a folder ends in /.',{name:v});
function flushEdits(){
 sendEdits();tellSettings();
}
// So that a restarted window can say that changes made here may be missing.
let settingsTold=false;
function tellSettings(){
 const open=!!(editing||edits.actions.length||edits.display);
 if(open!==settingsTold){settingsTold=open;send({kind:'settings',open})}
}
function sendEdits(){
 if(saving||!status||(!edits.actions.length&&!edits.display))return;
 const seen=edits.actions[0]?.[0],n=edits.actions.findIndex(([at])=>at!==seen),actions=edits.actions.splice(0,n<0?edits.actions.length:n),display=edits.display;edits.display=null;
 apply(actions.map(([,a])=>a),seen,display&&!status.displayError?{seen:status.displayRevision,look:display}:null);
 edits.sent=saving?display:null;
}
function commitDisplay(){commitNow([],{appearance:editing.appearance,larger:editing.larger,previews:editing.previews,language:editing.language})}
// The held choices, as the actions sent when the panel closes.
function heldEdits(e){
 const actions=scopeEdits(e).filter(a=>!(a.op==='add'&&!a.replace));
 if(JSON.stringify(e.languages)!==JSON.stringify(e.base.languages||[]))actions.push({op:'languages',languages:e.languages});
 return actions;
}
// What a person changed in a list, done again on what the list is now. What was added to it or taken out of it elsewhere
// stays so, and a list nobody touched here is just the one of now.
const redone=(mine,was,now)=>JSON.stringify(mine)===JSON.stringify(was)?[...now]:
 [...mine.filter(v=>now.includes(v)||!was.includes(v)),...now.filter(v=>!was.includes(v)&&!mine.includes(v))];
// The panel's own copy of the settings, from the latest state; held choices carry over.
function freshEditing(old){
 // What is on its way to be left out is as good as saved.
 const going=[...edits.rules.values()],kept=(list,folder)=>[...list,...going.filter(r=>r.folder===folder&&!list.includes(r.entry)).map(r=>r.entry)];
 const e={base:{...status,global:kept(status.global,null)},...chosenLook(),work:status.work,pace:status.pace,said:old?.said||{},
   global:old?redone(old.global,old.base.global,kept(status.global,null)):kept(status.global,null),
   languages:old?redone(old.languages,old.base.languages||[],status.languages||[]):[...(status.languages||[])],
   folders:status.folders.map(f=>{
     // Its number is another one once a folder before it was taken out elsewhere.
     const named=old?.folders.filter(o=>!o.choice&&o.name===f.name)||[],was=named.find(o=>o.folder===f.folder)||(named.length===1?named[0]:null);
     return {...f,leaving:!!was?.leaving,was:kept(f.omitted,was?.folder??f.folder),omitted:was?redone(was.omitted,was.was,kept(f.omitted,was.folder)):[...f.omitted],remove:!!was?.remove,replacement:was?.replacement};
   })};
 if(old){e.confirmRebuild=old.confirmRebuild;e.confirmForget=old.confirmForget;e.forgetSent=old.forgetSent;e.confirmPause=old.confirmPause}
 return e;
}
const cardsNow=()=>Object.keys(CARDS).filter(c=>c==='help'||c==='keys'||status&&(status.installed||!['assistants','delete'].includes(c)));
// What follows the state while the settings are open: each is asked again with every news of it.
let keptUp=[];
const keepUp=f=>{keptUp.push(f);f();};
const setCard=name=>panel.parts?.cards[name];
function showPanel(card){
 const cards=cardsNow();if(!cards.includes(INSIDE[card]||card))card='';
 cancelOpen();
 if(card!=='help'&&!panel.open&&picking)return;
 if(!panel.open)openPanel(cards);
 if(card)toCard(card);
}
// One card in sight, with the keyboard. The help shows its keys at once. The cards grow when their answers come, so it is
// brought there again each time, until something in the settings is pressed or scrolled.
let led=null;
const keepLed=()=>led?.card.scrollIntoView?.({block:led.block});
function toCard(name){
 if(name==='help')setCard('help')?.keys?.(true);
 if(INSIDE[name]==='finds')Finds.choose(name);
 const card=setCard(name);if(!card)return;
 card.focus({preventScroll:true});led={card,block:name==='help'?'start':'nearest'};keepLed();
}
function openPanel(cards){
 const from=document.activeElement;$('message').hidden=true;window.FileView?.quiet?.();
 panel.open=true;panel.hidden=false;panel.classList.add('fresh');panel.classList.toggle('only',!status);
 editing=status?freshEditing(null):null;keptUp=[];folderList={all:false,held:new Set(),were:status?.folders?.length||0};if(editing){requestPlaces();tellSettings()}
 const inside=make('div','boardIn'),top=make('div','boardTop'),title=make('h1','',status?t('Settings'):t('Help')),board=make('div','board comes'+(status?.installed?' installed':'')),error=make('p','boardError');
 led=null;new ResizeObserver(keepLed).observe(board);
 title.id='panel-title';error.hidden=true;error.setAttribute('role','alert');
 top.append(title,sign('clear',t('Close'),'',()=>closePanel()));inside.append(top,board,error);
 // What had the keyboard gets it back, unless it was the bar: there the search field has it.
 panel.parts={board,error,cards:{},from:from&&from!==document.body&&!$('findTop').contains(from)?from:null,off:Escape.add(()=>closePanel())};
 for(const [i,name] of cards.entries()){const card=drawCard(name);card.style.animationDelay=Move.wave(i,cards.length)+'ms';board.append(card)}
 panel.replaceChildren(inside);panel.scrollTop=0;stepBack(true);
 if(editing)askComputer();panel.focus({preventScroll:true});
}
// The Space steps back, with all its keys, and comes again.
function stepBack(on){
 $('app').classList.toggle('settingsOpen',on);if(!on)FileView.relight?.();
 for(const id of ['canvasShell','launch'])$(id).inert=on;
 const gear=$('options');gear.setAttribute('aria-expanded',String(on));gear.setAttribute('aria-pressed',String(on));
 if(on)Layout.fold();Layout.fit();placeBoard();
}
// Their head stays in sight, beside the bar where there is room for its name and the ×, else below it; the cards roll away
// under it. Where the bar stands at the lower edge the settings end above it.
function placeBoard(){
 if(!panel.open)return;
 const free=$('work').hidden,b=free?null:Places.rest(),top=b&&!b.low,side=top&&Math.min(b.x,innerWidth-b.x-b.w)>200;
 panel.classList.toggle('wide',Places.pair());
 panel.style.setProperty('--above',(!b||!top?16:side?b.y:b.y+b.h+8)+'px');
 panel.style.setProperty('--foot',(b&&!top?innerHeight-b.y+8:0)+'px');
}
// A card, drawn anew in its place. What is held in it is in `editing`, so nothing is lost.
function drawCard(name){
 const was=setCard(name),card=was||make('section','setCard c-'+name),said=NAMES[name];
 const draw=()=>{const head=said?make('h2','',said):null;if(head){head.id='card-'+name;card.setAttribute('aria-labelledby',head.id)}
  card.replaceChildren(...[head,...CARDS[name](card)].flat().filter(Boolean))};
 card.tabIndex=-1;if(!was)panel.parts.cards[name]=card;
 if(was)keepKeyboard(card,draw,card);else draw();
 return card;
}
// What is drawn again keeps the keyboard on the same control: by its id, else the same kind at the same place, else on `last`.
function keepKeyboard(box,draw,last){
 const at=document.activeElement,kind=at&&(at.tagName?.toLowerCase()||at.name),of=()=>Array.from(box.querySelectorAll(kind));
 const had=at&&at!==box&&box.contains(at),index=had?of().indexOf(at):-1;
 // What is half typed stays too: a folder's line has one field, and so has what is never read.
 const fields=()=>[...Array.from(box.querySelectorAll('.folder')).map(n=>[n.folder,n.querySelector('.omissions')?.querySelector('input')]),['never',$('opens-never')?.querySelector('input')]].filter(([,n])=>n);
 const written=fields().filter(([,n])=>n.value).map(([f,n])=>[f,n.value]);
 draw();
 for(const [f,v] of written){const field=fields().find(([g])=>g===f)?.[1];if(field)field.value=v}
 if(!had||box.contains(at))return;
 (at.id&&$(at.id)||of()[index]||last)?.focus({preventScroll:true});
}
function closePanel(){
 if(!panel.open)return;
 // Its button has the keyboard again, so that it goes on from here to where it was.
 Popup.close();
 // What came while a save was under way counts too.
 const e=editing&&freshEditing(editing),held=e?heldEdits(e):[],{from,off}=panel.parts,had=panel.contains(document.activeElement)||document.activeElement===document.body;
 off();stopModels();editing=null;led=null;keptUp=[];panel.open=false;panel.hidden=true;panel.replaceChildren();panel.parts=null;stepBack(false);
 if(held.length)commitNow(held);else tellSettings();
 speakAnew();
 if(!had)return;
 if(from?.isConnected&&!from.closest?.('[hidden]'))from.focus({preventScroll:true});
 else if(!$('work').hidden)input.focus({preventScroll:true});
}
// Changed elsewhere: the settings show it; choices held here stay held.
hear('state:page',data=>{
 if(!panel.open)return;
 // The search has started meanwhile: now there is more than the help.
 if(!editing){closePanel();showPanel('help');return}
 editing.rebuildSent=false;for(const f of keptUp)f();refreshFolderNotes(data);
 if((editing.base.revision!==data.revision||editing.base.displayRevision!==data.displayRevision)&&!saving)refreshPanel();
});
// After a save, or a change made elsewhere: the settings show the saved state, held choices kept.
function refreshPanel(message=''){
 if(!editing)return;
 editing=freshEditing(editing);
 drawFolders();panel.querySelector('.never')?.say();drawCard('look');for(const f of keptUp)f();
 if(message)reportEdits(message);
}
// The state of the folders in a few words, beside it how far the reading is or the check to start; the rest on pointing.
// Its parts stay and only what changed is written: a check reports three times a second, and what is drawn anew loses
// its tip and the keyboard.
function coverage(){
 const box=make('div','coverage'),said=make('strong'),count=make('span','readCount'),also=make('span','soft'),failed=failuresLead(),rows=make('ul','waitRows');said.tabIndex=0;
 const refresh=button(t('Check now'),()=>{send({kind:'refresh'});refresh.disabled=true;said.focus({preventScroll:true})},'act');
 box.sync=()=>{
  const p=Progress.of(status),f=status.files;
  const failure=told(status.notice)||(status.last?.reason==='failed'&&!status.busy?told(status.last.why)||t('The last check failed. Connect the folders’ drives and try again.'):'');
  const trouble=status.index?.found==='damaged'?t('What was read can’t be used'):failure||(!status.busy&&status.last?.reason==='died'?t('Last check stopped early'):'');
  const words=trouble||p.name,had=box.contains(document.activeElement);
  if(said.textContent!==words)said.textContent=words;
  const beside=trouble&&p.state!=='running'?'':p.count;
  if(count.textContent!==beside)count.textContent=beside;
  const meanwhile=status.index?.found==='damaged'?t('Your own files are not affected'):trouble||status.index?.found!=='ok'?'':p.state==='running'?t('You can search meanwhile'):p.state==='paused'?t('New files are not found meanwhile'):'';
  if(also.textContent!==meanwhile)also.textContent=meanwhile;
  const lines=readyParts(status).filter(l=>l!==words);
  if(f?.listed!=null){
   if(f.not_on_this_machine)lines.push(many(f.not_on_this_machine,'{n} not on this computer','{n} not on this computer'));
  }
  if(status.index?.found==='damaged')lines.unshift(t('JustSearch’s saved reading of your files is damaged.'));
  const closing=closingDetail(status);if(closing)lines.push(closing);
  if((said.dataset.tip||'')!==lines.join('\n')){explainOn(said,lines.join('\n'));refreshTip(said)}
  box.classList.toggle('warning',!!trouble);
  refresh.hidden=p.state==='running';refresh.disabled=status.work==='paused'||!status.chosen;
  failed.sync(p.unread);
  // The same rows as in the ring's pop-up, for as long as something waits.
  const left=status.index?.found==='damaged'?[]:Waiting.rows(status);Waiting.draw(rows,left.some(r=>r.state!=='ready')?left:[]);
  if(had&&refresh.hidden&&document.activeElement===document.body)said.focus({preventScroll:true});
 };
 box.append(said,count,also,make('span','spare'),refresh);box.failed=failed;box.rows=rows;return box;
}
// What became of the files, in numbers that together are all of them. What waits to be read comes from the check; a file
// without words is one that was read and has none, one of a kind that isn't read, or one that is not on this computer. Scans that wait are
// among them, counted by their pages, so they get no number of files here.
function filesBy(state){
 const p=Progress.of(state),f=state.files||{},all=p.listed||0,most=(n,left)=>Math.max(0,Math.min(n||0,left));
 const wait=most(p.waiting.reading,all),bad=most(p.unread,all-wait),named=most((f.without_text||0)+(f.unread_kind||0)+(f.not_on_this_machine||0),all-wait-bad);
 return {all,read:all-wait-bad-named,named,wait,bad,scans:p.waiting.recognition||0};
}
// The same as n squares, each the same share of the files. The few get at least one, and all squares are read only when all files are.
function squaresBy(by,n){
 const share=v=>v>0?Math.max(1,Math.round(v/by.all*n)):0,rest=['bad','wait','named'].map(k=>[k,by.all?share(by[k]):0]),used=rest.reduce((a,[,v])=>a+v,0);
 // Where rounding leaves none for those that are read, or takes more than there are, the largest part gives some back.
 // Where none are read, it takes what rounding left over.
 const over=used-n+(by.read>0?1:0);if(over>0||by.all&&!by.read)rest.sort((a,b)=>b[1]-a[1])[0][1]-=over;
 const {bad,wait,named}=Object.fromEntries(rest);
 return by.all?{read:n-bad-wait-named,named,wait,bad}:{read:0,named:0,wait:0,bad:0};
}
// The files as a field of squares in the room there is, and under it what the colours mean.
function filesField(failed){
 const SIZE=11.4,box=make('div','squares'),pic=svg('svg',{'aria-hidden':'true'}),key=make('div','key');let grid='';box.append(pic);
 const say=(cls,...more)=>{const n=make('span',cls),words=make('span');n.append(make('i'),words,...more);n.hidden=true;n.say=(text,tip='')=>{n.hidden=!text;if(words.textContent!==text)words.textContent=text;if((n.dataset.tip||'')!==tip)explainOn(n,tip)};key.append(n);return n};
 const read=say('read'),wait=say('wait'),named=say('named'),bad=say('bad',failed);named.tabIndex=0;
 box.sync=()=>{
  const by=filesBy(status),{clientWidth:w,clientHeight:h}=box;
  read.say(by.wait||by.named||by.bad?t('Read',null,'done'):'');wait.say(by.wait?t('{n} still to read',{n:num(by.wait)}):'');bad.hidden=!by.bad;
  named.say(!by.named?'':t(by.wait||by.scans?'{n} without words so far':'{n} without words',{n:num(by.named)}),
   t(kindViews.pictures?.stands==='on'?'JustSearch found no words in them, for example in photos, programs and archives. They are found by their name, photos and videos also by what they show.':'JustSearch found no words in them, for example in photos, programs and archives. They are found by their name.'));
  if(!w)return;
  const cols=Math.round(w/SIZE),step=w/cols,rows=Math.max(4,Math.floor(h/step)),n=cols*rows,part=squaresBy(by,n);
  if(grid!==cols+'x'+rows+'x'+w){grid=cols+'x'+rows+'x'+w;pic.replaceChildren(...Array.from({length:n},(_,i)=>svg('rect',{x:Math.floor(i/rows)*step+1,y:(i%rows)*step+1,width:step-3,height:step-3,rx:2.2})))}
  let i=0;for(const kind of ['read','named','wait','bad'])for(let k=0;k<part[kind];k++,i++)if(pic.children[i].getAttribute('class')!==kind)pic.children[i].setAttribute('class',kind);
  for(;i<n;i++)pic.children[i].setAttribute('class','');
 };
 box.key=key;new ResizeObserver(()=>{if(panel.open&&status)box.sync()}).observe(box);return box;
}
// A short word for a folder's state; the whole note on pointing.
function folderWord(f){
 if(f.replacement)return t('New place: {name}',{name:f.replacement.name});
 if(f.remove)return t('Removed when you close settings, your files stay'); // not yet saved: closing the window first keeps it
 if(f.noLongerHere)return t('No longer there');
 if(f.inside)return t('Inside another folder');
 if(f.excluded)return t('Left out');
 if(f.choice)return t('Adding');
 const step=Progress.folder(f,status);if(step)return step;
 return ({incomplete:t('Not fully checked'),leaving:t('Leaving'),'not-seen':f.last?t('Can’t be reached'):t('Nothing found in it'),never:t('Not checked yet'),'left-out':t('Left out')})[f.look]||'';
}
// The search leaves it out at once; a later check takes its saved words off the disk (crates/engine, forgetting.rs).
const READ_GOES=t('What was read from it is forgotten in one of the next checks.');
function folderTip(f){
 if(f.remove)return t('It is no longer searched once you close settings. {read} Your files stay where they are. If you close the whole window first, the folder stays.',{read:READ_GOES});
 if(f.replacement)return t('Searched at {name} once you close settings. No files are moved.',{name:f.replacement.name});
 return Progress.folder(f,status)?'':folderNote(f)||'';
}
function refreshFolderNotes(data){
 if(!editing||editing.base.revision!==data.revision)return;
 for(const f of editing.folders){
   if(f.choice)continue;
   const now=data.folders.find(v=>v.folder===f.folder&&v.name===f.name);
   if(now)Object.assign(f,{look:now.look,last:now.last,noLongerHere:now.noLongerHere});
 }
 for(const line of panel.querySelectorAll('.folder'))line.sync();
 $('folderChoices')?.fold();
}
const lastPart=name=>String(name).replace(/[\\/]+$/,'').split(/[\\/]/).pop()||String(name);
// Each name by its last part; names that would look alike take parents until they differ.
function distinctNames(names){
 const parts=names.map(n=>String(n).replace(/[\\/]+$/,'').split(/[\\/]/).filter(Boolean));
 const sep=names.map(n=>/\\/.test(n)&&!/\//.test(n)?'\\':'/');
 const take=parts.map(()=>1),shown=i=>parts[i].slice(-take[i]).join(sep[i]);
 for(;;){
  const alike=parts.map((p,i)=>take[i]<p.length&&parts.some((_,j)=>j!==i&&shown(j)===shown(i)));
  if(!alike.includes(true))break;
  alike.forEach((a,i)=>{if(a)take[i]++});
 }
 return parts.map((p,i)=>p.length?shown(i):String(names[i]));
}
// A folder with what became of it under its name, beside it the one step that helps, and all else in its menu.
// Of many only the first are seen until all are asked for. Always seen: what can't be reached, what is not saved yet, what was
// touched here, and all of them once one was added.
const FOLDERS_FIRST=5;let folderList={all:false,held:new Set(),were:0};
const drawFolders=()=>keepKeyboard(setCard('files'),()=>$('folderChoices')?.replaceWith(folderChoices()),setCard('files'));
function folderChoices(){
 const node=make('div','groups'),folders=editing.folders;node.id='folderChoices';
 const shortNames=distinctNames(folders.map(f=>f.name));
 // The mail of a program by that program, as it was chosen; two of the same by their folders.
 const mails=folders.map(f=>mailProgram(f.name));
 mails.forEach((program,i)=>{if(program&&mails.indexOf(program)===mails.lastIndexOf(program))shortNames[i]=t('Mail from {program}',{program})});
 const again=(i,said)=>{
  folderList.held.add(folders[i].name);drawFolders();
  const lines=$('folderChoices').querySelectorAll('.folder'),line=lines[Math.min(i,lines.length-1)];
  (Array.from(line?.querySelectorAll('button')||[]).find(b=>!b.hidden)||$('addFolder'))?.focus({preventScroll:true});announce(said);
 };
 for(const [i,f] of folders.entries()){
   // Its line as it is drawn now: what is held changes with every save, also while its menu is open.
   const now=()=>[...$('folderChoices').children].find(n=>n.folder===f.name)||line;
   // Two folders of the same name show the parents that tell them apart; the whole path on pointing.
   const line=formRow('',{cls:'folder'}),name=make('bdi','path',shortNames[i]),said=line.said;
   name.id='choice-path-'+i;name.tabIndex=0;said.id='choice-note-'+i;line.lead.replaceWith(name);line.prepend(icon('folder'));
   const act=button('',()=>line.act?.(),'act'),more=sign('more',t('What can be done with {name}',{name:shortNames[i]}),'',()=>Menu.open(more,[[t('Leave something out here…'),()=>now().leave(true)],null,[t('Remove'),()=>now().takeOut()]],
    {name:shortNames[i],back:{isConnected:true,focus:how=>now().more.focus(how)}}));
   act.setAttribute('aria-describedby',name.id+' '+said.id);
   const box=make('div','omissions left'),leave=on=>{f.leaving=on;folderList.held.add(f.name);box.hidden=!on;if(on){rulesSeen=performance.now();box.querySelector('input').focus()}};
   const remove=()=>{f.remove=true;again(i,t('Removed when you close settings. Your files stay in place.'))};
   // The one step that fits: back, find it, look for it again.
   const step=()=>f.remove?[t('Undo'),()=>{f.remove=false;again(i,t('Removal undone. This folder stays selected.'))}]:
     f.replacement?[t('Keep the old place'),()=>{delete f.replacement;again(i,t('The old place stays.'))}]:
     f.choice?null:f.noLongerHere?[t('Find it'),()=>pickFolder({name:f.name}),t('Choose where this folder is now.')]:
     f.look==='not-seen'&&f.last&&!status.busy&&status.work!=='paused'?[t('Check again'),()=>send({kind:'refresh'}),t('Connect its drive first.')]:null;
   line.sync=()=>{
    const word=folderWord(f),lost=!f.remove&&!f.replacement&&(f.noLongerHere||f.look==='not-seen'&&!!f.last)&&!f.choice,tip=folderTip(f),next=step(),had=document.activeElement===act;
    line.say(word||(f.omitted.length?many(f.omitted.length,'{n} left out here','{n} left out here'):''),lost);
    line.classList.toggle('away',lost);line.classList.toggle('removing',f.remove);
    explainOn(said,word?tip:'');explainOn(name,f.name+(word||!tip?'':'\n'+tip));
    act.hidden=!next;act.id=f.noLongerHere||f.replacement?'relocate-'+f.folder:'folder-act-'+i;line.act=next?.[1];
    if(next&&act.textContent!==next[0]){act.textContent=next[0];explainOn(act,next[2]||'')}
    more.hidden=f.remove||!!f.choice||!!f.replacement;if(had&&act.hidden)more.focus({preventScroll:true});
   };
   Object.assign(line,{folder:f.name,leave,takeOut:remove,more});line.append(act,more);
   if(!f.remove&&!f.choice){box.append(...omissionFields({entries:f.omitted,was:f.was,folder:f.folder,name:f.name},t('Old drafts/ or *.bak'),()=>line.sync()));box.hidden=!f.leaving;line.append(box)}
   line.sync();node.append(line);
 }
 const lines=[...node.children],more=button('',()=>{folderList.all=true;node.fold();lines[FOLDERS_FIRST].more.focus({preventScroll:true})},'act');
 node.fold=()=>{
  const all=folderList.all||lines.length<=FOLDERS_FIRST+1||status.folders.length>folderList.were;let away=0;
  for(const [i,line] of lines.entries()){const f=folders[i],seen=all||i<FOLDERS_FIRST||['away','removing'].some(c=>line.classList.contains(c))||!!f.choice||!!f.replacement||f.leaving||folderList.held.has(f.name);line.hidden=!seen;if(!seen)away++}
  node.classList.toggle('long',lines.length-away>FOLDERS_FIRST+3);more.hidden=!away;if(away)more.textContent=t('Show {n} more',{n:num(away)});
 };
 node.append(more);node.fold();return node;
}
function filesCard(){
 const now=coverage(),field=filesField(now.failed),two=make('div','filesBoth'),left=make('div'),line=make('div','addRow'),add=button('',pick,'act add');add.id='addFolder';
 add.append(icon('plus'),t('Add folder'));explainOn(add,t('Or drop a folder into this window.'));line.append(add,offerPlaces());
 left.append(folderChoices(),line);two.append(left,readingPart());keepUp(()=>{now.sync();field.sync()});
 return [field,now,field.key,now.failed.box,now.rows,two,neverRead()];
}
// What is left out everywhere, in a few words; its names when they are to be changed.
function neverRead(){
 const line=make('div','never'),chips=make('div','chips'),say=()=>chips.replaceChildren(...leftOutParts(editing.global).map(w=>make('span','chip',w)));
 const change=opens(t('Change'),'never',()=>omissionFields({entries:editing.global,was:editing.base.global},t('*.bak or Private/'),say));change.addEventListener('click',()=>{rulesSeen=performance.now()});change.className='act';change.setAttribute('aria-label',t('Change what is never read'));change.box.classList.add('left');
 line.say=()=>{say();if(!change.box.hidden)keepKeyboard(change.box,()=>change.show(true),change)};
 say();line.append(make('span','',t('Never read')),chips,change,change.box);return line;
}
// A command to type stands apart from the words around it and has its copy button.
function command(text){
 const code=make('code','command',text);code.tabIndex=0;
 return [code,button(t('Copy'),()=>copyText(text,t('Command copied'),t('Could not copy. Select the line instead.')),'act')];
}
function readerLine(){
 const wait=status.readerWait,install=wait?.install;
 if(!wait||wait.windows||!install?.command)return null;
 const row=make('div','item installItem'),[code,copy]=command(install.command);
 explainOn(copy,t('This command installs {name}, which reads scans and photos. Or download a reader below.',{name:install.package}));
 row.append(make('span','itemName',t('Scans can’t be read yet')),code,copy);
 return row;
}
// How the files are read stands beside them.
function readingPart(){
 const part=make('section'),fresh=newFilesRow(),fast=switchRow(t('Read faster'),{say:t('Other programs get slower'),run:on=>{editing.pace=on?'full':'gentle';commitNow([{op:'pace',pace:editing.pace}])}});
 part.tabIndex=-1;part.setAttribute('aria-label',t('Reading'));panel.parts.cards.reading=part;keepUp(()=>{fresh.sync();fast.set(editing.pace==='full')});
 part.append(...[fresh,fresh.ask,backgroundSection(),fast,rebuildControl(),forgetControl()].filter(Boolean));return part;
}
function lookCard(){
 if(status.displayError)return [make('p','warning',t('Display choices are unavailable. {why}',{why:told(status.displayError)}))];
 const looks=make('div','looks'),own=(name,words)=>switchRow(words,{on:!!editing[name],run:on=>{editing[name]=on;commitDisplay()}});looks.setAttribute('role','group');looks.setAttribute('aria-label',t('Colours'));
 for(const [id,words] of [['system',t('Automatic')],['light',t('Light')],['dark',t('Dark')]]){
  const b=button('',()=>{editing.appearance=id;for(const x of looks.children)x.setAttribute('aria-pressed',String(x===b));commitDisplay()});
  if(id==='system')explainOn(b,t('Light or dark, as your computer is set.'));b.append(Drawn.look(id),make('span','',words));b.setAttribute('aria-pressed',String(editing.appearance===id));looks.append(b);
 }
 return [looks,own('larger',t('Larger text')),own('previews',t('Pictures of pages in the results')),languageRow()];
}
// Each language by its own name, so that whoever chose a wrong one finds back.
function languageRow(){
 const choice=make('select'),line=formRow(t('Language'),{acts:[choice]}),one=(value,words)=>{const o=make('option','',words);o.value=value;return o};
 choice.append(one('system',t('Automatic')),...Object.entries(LANGUAGES).map(([code,name])=>one(code,name)));
 choice.id='language';choice.setAttribute('aria-label',t('Language'));choice.value=editing.language||'system';
 const say=()=>line.say(speaksAnew&&editing.language!==LANGUAGE.code&&held()?t('Changes when you close settings'):''),held=()=>!!halfTyped()||heldEdits(editing).length>0;
 choice.onchange=()=>{editing.language=choice.value;speaksAnew=true;say();commitDisplay()};
 say();return line;
}
