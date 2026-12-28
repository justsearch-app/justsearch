'use strict';
// What fills the window: the files that stay, the Spaces they stay in, and one file being read. What is kept lives on the native side (shelf.rs), which also decides whether a file
// may be shown; here is only what of it is on the screen.
window.Space=(()=>{
 const {S,files,whole,nameOf,mine,say,typing,kept,MOST,changed,known,ask,el,open,hold,node,act,asked,OPEN}=Shelf;
 const {dressHead,pass,present,original,openPassage,openFile,overview,release,settle,closeView,dress,again,steps,leave,front,mark,show,closePassing,keepPassage,lostNote}=Files;
 let ready=false,trouble=null,heard=null,shut=null;
 let naming=0,made=0,following=false,undoing=true,reopen=null,groups=[],links=[],turns={undo:false,redo:false},showing=null,fresh=false,returning=0;
 const status=()=>({passing:files.get(S.passing)?.identity??null,kept:whole().map(f=>f.identity).filter(Boolean),shown:S.shown.map(h=>files.get(h)?.identity).filter(Boolean),
  // Kept in another Space only: its name.
  other:new Map([...files.values()].filter(f=>f.space!=null&&f.space!==S.current&&!f.excerpt&&f.identity).map(f=>[f.identity,nameOf(f.space)]))});

 // ---- keeping
 // fit: what makes room for a new card. A card that is found again stays where it lay.
 function place(f,space,spot,group=null,more=[],day=null,fit=[]){
  f.space=space;f.spot=spot;mine.set(f.handle,{space,until:performance.now()+1500});
  together([...(day?[{op:'day',handle:f.handle,day}]:[]),{op:'keep',handle:f.handle,space,spot},...(group?[{op:'join',group,cards:[f.handle]}]:[]),...(fit.length?[{op:'fit',actions:fit}]:[]),...more.map(one=>one.card?{...one,space}:one)]);
  // What the card shows of it: where the words were found, if they are what is looked at or it is still being opened, else its beginning.
  const seen=!f.face&&f.v?.shot?.(true);if(seen)f.face=Cards.faceOf(f,seen);else if(!f.v?.shot?.()&&f.at)f.found={page:f.at.page||1,words:f.words,lines:f.at.lines};
  if(f.face)face(f,f.face);
  const view=f.v?.state()||f.view||(f.at?.page?{v:1,form:'pages',page:f.at.page,top:0,zoom:0}:null);
  if(view){f.view=view;say({op:'view',handle:f.handle,view})}
 }
 // Played on its card: as if it had been open there. It may close because the card goes, and then there is none to tell of.
 const stood=(f,view)=>{f.view=view;if(files.get(f.handle)?.space!=null)say({op:'view',handle:f.handle,view})};
 const face=(f,face)=>{if(f.space!=null&&f.read)say({op:'face',handle:f.handle,read:f.read,face})};
 // The day the paper itself says, as its row told it, or its mail: never the one it was changed.
 const dayOfFile=f=>f.excerpt?null:f.said?.day||f.mail?.date||f.about?.mail?.date||f.day||null;
 // more: what is done with it in the same step. False: there is no room for it.
 function keepFile(f,spot=null,group=null,more=[]){
  if(f.space===S.current)return true;
  if(kept().length>=MOST){S.host.tell(t('This Space is full. Take a card out first.'));return false}
  // Where the cards show their days, as in a collection, it shows its own too.
  const all=kept(),day=!f.said?.day&&all.length&&all.filter(o=>o.said?.day).length*2>=all.length?dayOfFile(f):null;if(day)f.said={...f.said,day};
  // A Space that goes by its months takes a file up under its own, unless the hand says where it goes.
  const month=!spot&&!group&&!Guide.here()&&Made.month(dayOfFile(f),groups.filter(g=>g.space===S.current)),at=month&&Surface.below(f,month.cards);
  const fit=at?[{op:'join',group:month.id,cards:[f.handle]},...at.moves.map(([handle,spot])=>({op:'spot',handle,spot}))]:[];
  if(at){
   spot=at.spot;
   for(const [h,spot] of at.moves)if(files.has(h))files.get(h).spot=spot;
  }
  place(f,S.current,{...(Guide.spot(f)||Surface.free(f)),...spot},group,more,day,fit);
  if(f.handle===S.passing)S.passing=null;
  if(f.pane)dressHead(f);
  paint();if(S.shown[0]===f.handle)Steps.note();changed();redress(f);
  S.host.announce(t('Kept in {space}.',{space:nameOf(S.current)}));return true;
 }
 // A mail leafed to is kept or taken out in the frame of the one that was opened.
 const redress=but=>{for(const h of S.shown){const f=files.get(h);if(f?.pane&&f!==but)dressHead(f)}};
 function keep({ticket,identity=null,at=null,words=[],mail=null,day=null,spot=null,group=null}){
  const had=known(identity);
  if(had){if(had.space==null)keepFile(had,spot,group);else point(had);return}
  ask({ticket,at,words,mail,day,keep:true,spot,group});
 }
 // What a person changes is a step that can be taken back; the native side keeps the steps.
 // An offer to undo names the change before this one, so it ends here.
 function did(action){met();decided();quiet();fresh=true;S.count++;say(action);turns={undo:true,redo:false};paintTurns()}
 const together=actions=>{if(actions.length)did(actions.length===1?actions[0]:{op:'many',actions})};
 function turnBack(undo=true){
  if(!turns[undo?'undo':'redo'])return;decided();
  quiet();fresh=true;S.count++;returning=performance.now()+1500;undoing=undo;mine.clear();say({op:undo?'undo':'redo'});S.host.announce(undo?t('Undone.'):t('Done again.'));
 }
 // The search field has the keyboard most of the time. Until something is typed there, the keys
 // for undo still mean the last change in the Space.
 function turnKey(redo){if(!fresh||!turns[redo?'redo':'undo'])return false;turnBack(!redo);return true}
 const quiet=()=>Notice.close();
 function paintTurns(){Surface.turns?.(turns.undo||turns.redo);for(const [id,on] of [['canvasUndo',turns.undo],['canvasRedo',turns.redo],['drawUndo',turns.undo],['drawRedo',turns.redo]])el(id)?.setAttribute('aria-disabled',String(!on))}
 function takeOutFile(...list){
  list=list.filter(f=>f&&f.space!=null);if(!list.length)return;
  const marked=list.some(f=>f.strokes?.length);
  for(const f of list){f.space=null;if(f.strokes?.length){f.strokes=null;f.v?.strokes?.([])}mine.set(f.handle,{space:null,until:performance.now()+1500})}
  together(list.map(f=>({op:'takeOut',handle:f.handle})));
  for(const f of list)if(S.shown.includes(f.handle)){if(open(f)){pass(f.handle);dressHead(f)}else present(S.shown.filter(h=>h!==f.handle))}
  redress();paint();changed();hold();
  offer(marked?many(list.length,'Taken out, with its drawings','{n} cards taken out, with their drawings'):many(list.length,'Taken out','{n} cards taken out'),turnBack);S.host.announce(t('Taken out of the Space. Undo is offered.'));
 }
 function takeOut(identity){const f=whole().find(f=>f.identity===identity);if(f)takeOutFile(f)}
 // What was done last can be taken back for some seconds; a next one takes its place.
 function offer(text,back,end=null,more=null){Notice.offer(text,[...(more?[more]:[]),[t('Undo'),back]],{end,field:S.host.field})}
 function arrange(){const back=Surface.arrange();offer(t('Arranged'),()=>{turnBack();back()});S.host.announce(t('Arranged. Undo is offered.'))}
 // Groups by topic are there at once and as one step; they look suggested until the person has
 // decided. Whatever is done next takes them as they are.
 let suggested=false;
 function decided(){if(!suggested)return;suggested=false;window.Ties?.suggest(false);quiet()}
 const sort=()=>say({op:'topics',space:S.current});
 function sorted({space,groups:found}){
  if(space!==S.current)return;
  const fresh=found.map(({name,cards})=>({name,cards:cards.filter(h=>files.get(h)?.space===S.current&&!window.Ties.of(h))})).filter(g=>g.cards.length>1);
  if(!fresh.length){S.host.tell(t('No topics stand out among these cards.'));return}
  Surface.unpick();window.Ties.suggest(true);const back=Surface.arrange(fresh);suggested=true;
  Notice.offer(t('Suggested groups'),[[t('Put everything back'),()=>{turnBack();back()}],[t('Use these'),decided]],{ms:0,field:S.host.field});
  S.host.announce(t('Suggested groups: {names}. Use these, or put everything back.',{names:fresh.map(g=>g.name).join(', ')}));
 }
 // A passage of a file is no second file of that name.
 const labels=space=>new Map([...Item.names(kept(space).filter(f=>f.excerpt)),...Item.names(whole(space))]);
 // New places, of one card or of several at once.
 function moved(list,more=[]){
  const all=list.filter(([h])=>files.has(h));for(const [h,spot] of all)files.get(h).spot=spot;
  together([...all.map(([handle,spot])=>({op:'spot',handle,spot})),...more]);
 }
 function moveTo(list,space){
  const all=list.map(h=>files.get(h)).filter(f=>f&&f.space!==space);if(!all.length)return;
  if(kept(space).length+all.length>MOST){S.host.tell(t('There is not enough room in {space}.',{space:nameOf(space)}));return}
  // A group whose cards all go comes along, and so does a link between what goes.
  const goes=new Set(all.map(f=>f.handle));
  for(const g of groups)if(g.cards.every(h=>goes.has(h))){g.space=space;goes.add(g.id)}
  for(const l of links)if(goes.has(l.from)&&goes.has(l.to))l.space=space;
  const spots=Surface.among(all,kept(space),groups.filter(g=>g.space===space).map(g=>g.cards),labels(space));
  for(const [i,f] of all.entries()){f.space=space;f.spot=spots[i];mine.set(f.handle,{space,until:performance.now()+1500})}
  together(all.map(f=>({op:'keep',handle:f.handle,space,spot:f.spot})));
  Surface.unpick();paint();changed();offer(t('Moved to {space}',{space:nameOf(space)}),turnBack);
 }
 // The last way leads into a new one, once the native side has made it. The guide's own papers stay in the guide.
 const elsewhere=list=>[...S.spaces.filter(s=>s.id!==S.current&&!Guide.apart(s.id,S.current)).map(s=>[nameOf(s.id),()=>moveTo(list,s.id)]),...(Guide.here()?[]:[[t('New Space'),()=>addSpace(list),true]])];
 const quote=f=>!f.excerpt?f.name:f.passage?.page?t('“{words}” ({file}, page {page})',{words:f.passage.words,file:f.name,page:f.passage.page}):t('“{words}” ({file})',{words:f.passage?.words,file:f.name});
 const passages=list=>list.every(h=>!files.has(h)||files.get(h).excerpt);
 function copy(list){
  list=Surface.reading(list);
  // Files go as files, and several cards under their headings: the native side has both, the page only names the cards.
  if(list.length>1||!passages(list)){say({op:'copy',cards:list});return}
  const f=files.get(list[0]),text=f?.name&&quote(f);if(!text)return;
  copyText(text,t('Copied, with its file'),t('Copying didn’t work'));
 }
 // What did not come along, by why.
 const WHY={changing:t('Changed while it was copied'),full:t('No room left there'),large:t('Too large for that drive'),lost:t('The place to save it can’t be reached'),failed:t('Couldn’t be read')},capital=said=>said[0].toUpperCase()+said.slice(1);
 function left({missing,leftOut}){
  const lost={};for(const [state,name] of missing)(lost[state]??=[]).push(name);
  const few=names=>names.length>3?t('{names} and {n} more',{names:names.slice(0,3).join(', '),n:num(names.length-3)}):names.join(', ');
  return [...Object.entries(lost).map(([state,names])=>(WHY[state]||(Item.STATES[state]||Item.STATES.gone)[0])+': '+few(names)),
   ...(leftOut?[Item.STATES['left-out'][0]+': '+many(leftOut,'{n} file','{n} files')]:[])];
 }
 // What came of it: of a mail in a mailbox and of a passage only the words are on the clipboard.
 function copied({ok,count,mails=0,passages=0,...rest}){
  const files=count-mails-passages,what=inTurn([files&&many(files,'{n} file','{n} files'),mails&&many(mails,'the text of {n} mail','the text of {n} mails'),passages&&many(passages,'the text of {n} passage','the text of {n} passages')].filter(Boolean));
  const said=[...(!ok?[t('Copying didn’t work')]:count?[count===1?t('Copied'):capital(t('{what} copied',{what}))]:[]),...left(rest)];
  if(said.length)S.host.tell(said.join('. '));
 }

 // ---- the Space as a folder, for somebody else. The native side asks where, copies and says how far it is.
 let saving=null;
 const folder=ask=>S.host.send({kind:'folder',ask});
 function savedSoFar({on,over,refused,...end}){
  if(refused||over){saving?.off();saving=null}
  if(refused){S.host.tell(told(refused));return}
  if(over){savedAll(end);return}
  const words=()=>t('Saving the folder, {n} %',{n:num(saving.on)});
  if(saving){saving.on=on;saving.say?.(words());return}
  // What takes a moment only is not announced.
  const now=saving={on,off:slowly(()=>{
   now.off=Notice.offer(words(),[[t('Stop'),()=>folder({op:'stop'})]],{stays:true,next:true,live:say=>{now.say=say},field:S.host.field});S.host.announce(t('Saving the folder.'));
  })};
 }
 function savedAll({kept,as,count,of,stopped,...rest}){
  const what=count?many(count,'{n} file','{n} files'):t('the overview');
  const all=stopped?[kept?many(count,'Stopped. Only {n} of {all} files is in the folder','Stopped. Only {n} of {all} files are in the folder',{all:num(of)}):t('Stopped. Nothing was saved')]
   :[kept?as?t('Saved {what} in “{folder}”',{what,folder:as}):t('Saved {what}',{what}):as?t('Nothing was saved in “{folder}”',{folder:as}):t('Nothing was saved')];
  if(!kept&&stopped){S.host.tell(all[0]);return}
  const words=[...all,...left(rest)].join('. ');S.host.announce(words+'.');
  Notice.offer(words,[...(kept?[[t('Show folder'),()=>folder({op:'show'})]]:[]),[t('Close'),()=>{}]],{stays:true,next:true,field:S.host.field});
 }
 function cardMenu(handle,list,x,y){
  const f=files.get(handle),spot={x,y};
  if(!f){Menu.open(spot,[...(kept().length?[[t('Arrange'),arrange],...(el('canvasSort').hidden?[]:[[t('Sort by topic'),sort]]),[t('Choose all'),()=>Surface.all()]]:[]),[t('New Space'),addSpace]]);return}
  if(list.length>1){const compare=Files.both(list);Menu.open(spot,[...(compare?[[t('Compare'),compare]]:[]),...(window.Ties?[[t('Group'),()=>Ties.group(list)],...(list.length===2?[[t('Link'),()=>Ties.link(...list)]]:[])]:[]),[passages(list)?t('Copy with sources'):t('Copy'),()=>copy(list)],...elsewhere(list).map(([n,fn,fresh])=>[Item.movedTo(n,fresh),fn]),null,[t('Take out {n} cards',{n:num(list.length)}),()=>takeOutFile(...list.map(h=>files.get(h)))]]);return}
  Menu.open(spot,Item.actions({...Files.can(f,spot),takeOut:()=>takeOutFile(f),move:elsewhere([handle]),...(window.Ties&&!window.Ties.of(handle)?{group:()=>window.Ties.group([handle])}:{}),...(f.excerpt&&f.name?{quote:()=>copy([handle])}:{})},{passage:f.excerpt,elsewhere:f.elsewhere,keys:['open','original','folder','compare','takeOut']}));
 }
 // What plays on it goes on in its file.
 const openCard=handle=>{const f=files.get(handle);S.came=handle;FileView.hand?.(handle);if(f)f.excerpt?openPassage(f):openFile(handle)};
 function key(e){
  if(el('work')?.hidden||el('panel')?.open||e.target?.closest?.('input,textarea,[contenteditable=true],dialog'))return;
  const card=e.target?.closest?.('.spaceCard')?.dataset.handle,chosen=Surface.picked().length?Surface.picked():card?[card]:[];
  const is=id=>Commands.is(id,e),ground=!S.shown.length||el('canvasGround').contains(e.target);
  // One file is meant: the open one that has the keyboard, else the chosen card. The same keys as on a result.
  const read=S.shown.map(h=>files.get(h)).find(f=>f?.pane?.contains(e.target)),one=read||ground&&chosen.length===1&&files.get(chosen[0]);
  const wish=one&&['original','folder','compare',...(read?['find']:[])].find(is),run=wish&&Files.acts(one,read?.head.querySelector('[data-act=menu]')||e.target)[wish];
  if(is('undo')){const redo=e.shiftKey||e.key.toLowerCase()==='y';if(!turns[redo?'redo':'undo'])return;turnBack(!redo)}
  else if(run){if(!e.repeat)run()}
  else if(ground&&is('every'))Surface.all();
  else if(ground&&is('copy')&&chosen.length)copy(chosen);
  else if(ground&&is('group')&&window.Ties&&Surface.picked().length)Ties.group(Surface.picked());
  else return;
  e.preventDefault();e.stopPropagation();
 }
 function choose(id,step=true){
  if(!S.spaces.some(s=>s.id===id))return;
  if(step){Steps.touch();S.turn++}
  const apart=Guide.apart(id,S.current);returning=0;if(id!==S.current){S.current=id;say({op:'choose',space:id})}
  // Nothing of the guide is kept among the person's own files, and nothing of theirs there.
  if(apart&&S.passing){const old=S.passing;S.passing=null;present([]);release(old)}
  // The file being read stays at hand, so it can be kept in the Space just chosen.
  const large=files.get(S.shown[0]);if(!large||large.handle!==S.passing)present([]);else{dressHead(large);paint()}
  changed();Guide.look();if(step)Steps.note();
 }
 let along=null;
 function addSpace(list){
  let n=S.spaces.length+1;while(S.spaces.some(s=>s.name===t('Space {n}',{n})))n++;
  did({op:'add',name:t('Space {n}',{n})});following=true;along=Array.isArray(list)?list:null;
 }
 function dropSpace(id){
  const inside=kept(id);
  for(const f of inside){if(S.shown.includes(f.handle))present(S.shown.filter(h=>h!==f.handle));files.delete(f.handle)}
  const name=nameOf(id);did({op:'remove',space:id});S.spaces=S.spaces.filter(s=>s.id!==id);
  if(S.current===id){S.current=S.spaces[0]?.id||0;present([])}
  paint();changed();Guide.look();hold();offer(t('{space} removed',{space:name}),turnBack);S.host.announce(t('{space} removed. Undo is offered.',{space:name}));
 }
 function menuOfSpaces(anchor){
  const here=S.current,inside=kept(here),taken=inside.filter(f=>f.excerpt).length,count=inside.length-taken;
  const drawings=window.Strokes?.count(here),all=[count&&many(count,'{n} file','{n} files'),taken&&many(taken,'{n} passage','{n} passages'),drawings&&many(drawings,'{n} drawing','{n} drawings')].filter(Boolean),held=inTurn(all);
  Menu.open(anchor,[...S.spaces.map(s=>[nameOf(s.id),()=>choose(s.id),{on:s.id===here}]),null,
   [t('New Space'),addSpace],[t('Rename'),()=>{naming=here;paint()}],...(inside.length&&!saving&&!Guide.stands()?[[t('Save as folder…'),()=>folder({op:'save',space:here})]]:[]),...(Guide.stands()?[[t('Start over'),Guide.restart]]:[]),
   ...(S.spaces.length>1?[[t('Remove {space}',{space:nameOf(here)}),()=>{
    if(!held)return dropSpace(here);
    Menu.open(anchor,[[t('Remove it with {what}',{what:held}),()=>dropSpace(here)],[t('Keep it'),()=>{}]],{note:t('The files themselves stay where they are.')});
   }]]:[])]);
 }

 // ---- the Space's name in the bar
 function renameField(){
  const id=naming,rename=name=>({op:'rename',space:id,name});
  return nameField({value:nameOf(id),name:t('Name of this Space'),cls:'spaceName',typing:typing(rename),done(name,key){
   naming=0;const s=S.spaces.find(s=>s.id===id);if(name&&s){s.name=name;did(rename(name))}
   // In a new Space the next thing is a search; who only gave another name is where they came from.
   paint();if(key)if(id===made)S.host.field?.();else el('spaceTabs').querySelector('.home')?.focus();
   made=0;
  }});
 }
 function paint(){
  const bar=el('spaceTabs'),now=JSON.stringify([naming,nameOf(S.current),S.spaces.length<2]);if(!bar||!ready)return;
  // The button stays the same as long as its words do: a press on it is not lost.
  if(bar.dataset.now!==now&&!(naming&&bar.querySelector('.spaceName'))){
   bar.dataset.now=now;
   const held=bar.contains(document.activeElement);let home;
   if(naming)home=renameField();
   else{
    home=act('',e=>menuOfSpaces(e.currentTarget),'spaceTab home');const name=node('bdi','cut',nameOf(S.current));S.host.keepEnd?.(name,nameOf(S.current));home.append(name,S.host.icon('down'));
    home.dataset.tip=t('Your Spaces');home.onpointerenter=home.onfocus=()=>{home.dataset.tip=shortened(name)?nameOf(S.current):t('Your Spaces')};home.dataset.act='home';home.setAttribute('aria-haspopup','menu');home.setAttribute('aria-label',t('Space: {space}',{space:nameOf(S.current)}));
   }
   bar.classList.toggle('oneSpace',S.spaces.length<2&&!naming);bar.replaceChildren(home);
   if(naming){home.focus();home.select()}else if(held)home.focus({preventScroll:true});
  }
  paintTrouble();paintTurns();
  const heading=new Map(groups.flatMap(g=>g.cards.map(h=>[h,g.name])));const made=S.spaces.find(s=>s.id===S.current)?.by;
  for(const g of groups)g.shown=made?Made.heading(g.name):g.name;
  for(const f of kept()){if(made)f.said||={};f.group=f.said?heading.get(f.handle)||'':undefined}
  Surface.draw({space:S.current,returns:returning>performance.now(),open:S.shown.map(h=>(files.has(h)&&Files.cardOf(files.get(h))?.handle)||h),files:kept(),labels:labels(),groups:groups.filter(g=>g.space===S.current),links:links.filter(l=>l.space===S.current)});
  meet();window.Draw?.changed();offerFound();
 }
 // ---- files of lost cards that lie elsewhere now (shelf/moved.rs). One line offers them all, until it was answered: then only
 // others are asked about. An earlier version is offered on its card alone.
 const answered=new Set(),foundKey=f=>f.handle+' '+f.elsewhere.full;
 let line={key:''},spoken='',taking=[];
 function offerFound(){
  const all=kept().filter(f=>f.state==='gone'&&f.elsewhere&&!f.elsewhere.earlier&&!answered.has(foundKey(f))),key=all.map(foundKey).sort().join('\n');
  if(line.key===key)return;line.close?.();line={key};if(!all.length)return;
  const {n,words,tip}=Item.foundSaid(all);
  line.close=Notice.offer(words,[[n===1?t('Use it there'):t('Use them there'),()=>follow(all)],[t('Not now'),()=>{for(const f of all)answered.add(foundKey(f));line={key:''}}]],{stays:true,field:S.host.field,tip});
  if(spoken!==key)S.host.announce(words+'.');spoken=key;
 }
 // These cards go on with their files where those are now: one step.
 function follow(list){taking=list.filter(f=>f.elsewhere).map(f=>({f,key:foundKey(f)}));for(const {key} of taking)answered.add(key);did({op:'follow',cards:list.map(f=>f.handle)});offerFound()}
 function followed({cards}){
  const of=is=>taking.filter(({f})=>files.get(f.handle)===f&&(f.state==='gone')===is),stay=of(true),count=list=>new Set(list.map(({f})=>f.full+(f.mail?.print||''))).size;
  const lost=stay.length?many(count(stay),'{n} file has changed or moved since','{n} files have changed or moved since'):'';
  // What did not go on is asked about again once it is found anew.
  for(const {key} of stay)answered.delete(key);
  if(!cards){if(lost)S.host.tell(lost);say({op:'list'});return}
  const done=many(count(of(false)),'Found again: {n} file','Found again: {n} files');offer([done,lost].filter(Boolean).join('. '),turnBack);S.host.announce([done,lost,t('Undo is offered.')].filter(Boolean).join('. '));
 }
 // What an assistant put together is laid out when the person first sees it.
 function meet(){
  const s=S.spaces.find(s=>s.id===S.current),due=s?.new&&kept().length&&Surface.stands();
  // Until its letters are there nothing can be measured, and cards that jump help nobody.
  const early=due&&document.fonts&&document.fonts.status!=='loaded';el('canvasWorld').classList.toggle('unlaid',!!early&&!laid);
  if(early)document.fonts.ready.then(paintOften);if(early||!due)return;
  // Looking at the files takes a moment, and how high a card is depends on what is in it.
  if(meeting)cancelAnimationFrame(meeting);const wait=kept().some(f=>f.state==='checking');
  if(!laid||!wait)lay(s,wait);else meeting=requestAnimationFrame(()=>lay(s,true));
 }
 let meeting=0,laid=false;
 // What came since the last drawing has to be drawn before anything is measured.
 function sized(){if(S.spaces.find(s=>s.id===S.current)?.new)paintOften()}
 function lay(s,wait){
  meeting=0;if(!s.new||s.id!==S.current)return;
  const spots=Surface.byDays(true);laid=wait;for(const [h,spot] of spots)files.get(h).spot=spot;
  if(!wait){s.new=false;say({op:'met',space:s.id,spots})}
 }
 // The person's own change comes after it.
 function met(){const s=S.spaces.find(s=>s.id===S.current);if(s?.new&&laid){s.new=false;say({op:'met',space:s.id,spots:kept().map(f=>[f.handle,f.spot])})}}
 // Many kept files are looked at one after another.
 const paintOften=Move.often(paint);
 const TROUBLE={
  damaged:[t('Saved Spaces couldn’t be read'),t('The damaged list, with the passages you kept, is put aside with the next change. Your own files are not affected.')],
  'set-aside':[t('Saved Spaces couldn’t be read'),t('The damaged list, with the passages you kept, is in JustSearch’s data folder. Your own files are not affected.')],
  newer:[t('Changes in the Space are not saved'),t('A newer JustSearch saved these Spaces. This version leaves them untouched.')],
  'not-saved':[t('The Space couldn’t be saved'),t('The disk may be full. It is tried again with the next change.')],
  'too-much':[t('Too much in your Spaces to save. Take some cards out.'),''],
  unreachable:[t('Saved Spaces can’t be read now'),t('What you do here is not saved until JustSearch is opened again.')],
 };
 function paintTrouble(){
  const box=el('spaceTrouble'),said=heard!==trouble?TROUBLE[trouble]:null,key=said?trouble:'';
  if((box.dataset.now||'')===key)return;
  box.dataset.now=key;box.hidden=!said;box.replaceChildren();if(!said)return;
  const words=node('span','',said[0]);words.dataset.tip=said[1];
  box.append(words,trouble==='not-saved'?act(t('Try again'),()=>say({op:'choose',space:S.current})):act(t('OK'),()=>{heard=trouble;paintTrouble();hold()}));
 }

 // ---- from the native side
 function merge(f,{strokes,...data},drew){
  window.Strokes?.file(f,data.state==='left-out'?null:strokes,drew);
  // What was seen of these contents a moment ago the native side may not have heard yet.
  const view=f.view,seen=data.read===f.read?f.face:null;Object.assign(f,data);f.view=view||data.view||null;f.face=data.face||seen||null;
  if(data.about===undefined&&!open(f))f.about=null;
  if(data.state==='left-out')f.identity=f.name=f.parent=f.full=f.passage=null;
  if(!data.mail)f.mail=null;
  // What an assistant put there without a day is no card like the person's own, also until the next drawing.
  if(!f.said&&f.space!=null&&S.spaces.find(s=>s.id===f.space)?.by)f.said={};
 }
 function received(data){
  if(data.topics){sorted(data.topics);return}
  if(data.followed){followed(data.followed);return}
  if(data.copied){copied(data.copied);return}
  if(data.folder){savedSoFar(data.folder);return}
  if(data.refused){window.Strokes?.refused();S.host.tell(told(data.refused));mine.clear();following=false;along=null;quiet();say({op:'list'});return}
  if(data.error){const wish=asked.get(data.id);asked.delete(data.id);Flight.off();if(wish&&(wish.keep||wish.turn===S.turn)&&!wish.again)S.host.tell(told(data.error));return}
  const got=data.file;if(!got)return;
  const wish=data.id!==undefined&&asked.get(data.id);asked.delete(data.id);
  let f=files.get(got.handle);
  if(!f){
   if(!wish){return}
   f={handle:got.handle,words:wish.words,asked:wish.asked,at:wish.at,apart:wish.apart,day:wish.day,space:null};files.set(f.handle,f);
   merge(f,{...got,space:null},data.drew);if(wish.view)f.view=wish.view;
   if(wish.leaf){
    // It is a card already, or it can be kept.
    const h=files.get(wish.leaf),card=h&&known(f.identity),here=h?.leaf&&!h.leaf.handle&&h.leaf.print===wish.mail.print&&open(f);
    if(here)h.leaf.handle=card&&card!==f?card.handle:f.handle;
    if(h?.leaf?.handle!==f.handle)release(f.handle);if(here&&h.pane)dressHead(h);return;
   }
   if(wish.passage){
    Object.assign(f,{space:got.space,spot:got.spot});paint();changed();
    if(S.shown.length&&wish.count===S.count)offer(t('Kept in {space}',{space:nameOf(got.space)}),turnBack,()=>{},[t('Show'),()=>{overview();Surface.reveal(f.handle)}]);
    S.host.announce(t('Passage kept in {space}.',{space:nameOf(got.space)}));return;
   }
   if(wish.keep){
    if(!open(f)||known(f.identity)!==undefined&&known(f.identity)!==f){if(!open(f))S.host.tell((Item.STATES[f.state]||Item.STATES.gone)[0]+': '+(f.name||t('this file'))+'.');files.delete(f.handle);say({op:'drop',handle:f.handle})}
    else keepFile(f,wish.spot,wish.group);
    return;
   }
   // Something else was opened while this one was looked for.
   if(wish.turn!==S.turn){release(f.handle);return}
   if(wish.come){wish.come(f);return}
   S.found=wish.found?f.handle:null;pass(f.handle);if(wish.again)Layout.fold();present([f.handle]);settle(wish.again);return;
  }
  const before=f.state,{space,spot,view,...now}=got;
  // With each new index all kept files are looked at again, those of other Spaces too: only what changed in sight is drawn.
  const sight=()=>(f.space===S.current||f.pane)&&JSON.stringify(['about','mail',...Object.keys(now)].map(k=>f[k])),was=sight();
  const ink=f.strokes;merge(f,now,data.drew);if(ink!==f.strokes)window.Strokes?.paint({f});
  // An open menu can still name it.
  if(f.state==='left-out'&&before!==f.state)Menu.close();
  if(!OPEN.includes(before)&&open(f))f.triedAt=0;
  if(f.pane){
   // New contents under an open view: it starts anew, at the place that was read.
   if(open(f)&&f.v&&before!==f.state&&f.state==='changed')closeView(f);
   dress(f);
  }
  if(before!==f.state)Surface.stale(f.handle);if(sight()!==was)paintOften();
  if(before!==f.state)changed();
 }
 function listing(data){
  const now=performance.now(),first=!ready;ready=true;S.spaces=data.spaces;S.guide=data.guide;trouble=data.trouble||null;
  groups=data.groups||[];links=data.links||[];turns={undo:!!data.undo,redo:!!data.redo};
  window.Strokes?.listed(data);const inked=new Map([...files.values()].map(f=>[f,f.strokes]));
  const here=new Set();
  for(const got of data.files){
   here.add(got.handle);
   let f=files.get(got.handle);const own=mine.get(got.handle);
   if(!f){f={handle:got.handle,words:[],at:null};files.set(got.handle,f)}
   const {space,spot,...rest}=got;merge(f,rest,data.drew);
   if(!(own&&own.until>now)){f.space=space;f.spot=spot}
  }
  for(const {from,to} of data.mended||[])swap(files.get(from),files.get(to));
  for(const f of [...files.values()])if(f.space!=null&&!here.has(f.handle)&&!((mine.get(f.handle)?.until||0)>now)){
   f.space=null;if(f.strokes?.length)f.strokes=[];if(S.shown.includes(f.handle))pass(f.handle);else release(f.handle);
  }
  const laid=Guide.arrives(data.current);let brought=null;
  if(laid==='again')offer(t('Started over'),turnBack);else if(laid)Notice.close();
  if(data.collected){
   fresh=true;S.count++;returning=0;following=false;
   Layout.fold();overview();offer(t('Space created'),turnBack);S.host.field?.();
  }
  if(data.collected||laid||first||following||returning>now||!S.spaces.some(s=>s.id===S.current)){
   const moved=!first&&S.current!==data.current;S.current=data.current;
   if(following)naming=made=S.current;
   if(following||moved){const large=files.get(S.shown[0]);if(!large||large.handle!==S.passing)present([])}
   if(following&&along&&moved)brought=along;
   following=false;along=null;
   if(moved)Steps.note(laid==='first');
   // Nothing of it was to be seen in the Space that was in front.
   if(moved&&returning>now)S.host.tell(undoing?t('Undone in {space}',{space:nameOf(S.current)}):t('Done again in {space}',{space:nameOf(S.current)}));
  }
  for(const h of S.shown)if(files.get(h)?.pane)dress(files.get(h));
  for(const [f,was] of inked)if(was!==f.strokes)window.Strokes?.paint({f});
  const back=first&&reopen;reopen=null;if(back)again(back);
  const stay={stays:true,field:S.host.field};
  Made.heard(S.spaces,S.current,{choose,offer:(words,run)=>{if(words){shut?.();shut=Notice.offer(words,[[t('Show'),run],[t('Later'),()=>{}]],stay)}else shut?.()}});
  Made.added(data.added||[],S.spaces,{offer:(words,acts)=>Notice.offer(words,acts,stay),done:id=>say({op:'heard',id}),name:nameOf,undo:a=>takeOutFile(...a.cards.map(h=>files.get(h)).filter(f=>f?.space===a.space)),
   show:a=>{if(a.space!==S.current)choose(a.space);overview();Surface.reveal(...a.cards)}});
  if(brought)moveTo(brought,S.current);
  paint();changed();Guide.look();if(first){Layout.known();S.host.opened?.(kept().length)}
 }
 // The lost card took this file over: what is read of it goes on as the card.
 function swap(file,card){
  if(!file||!card)return;mine.delete(file.handle);file.space=null;
  if(S.passing===file.handle)S.passing=null;
  const view=file.v?.state()||file.view;if(view&&!card.mail)card.view=view;
  if(S.shown.includes(file.handle)){present(S.shown.map(h=>h===file.handle?card.handle:h));Steps.note()}
  release(file.handle);offer(t('Found again: {file}',{file:card.name}),turnBack);S.host.announce(t('The card has its file again.'));
 }
 // A name in the list that is here already: it is pointed at, not added twice.
 function point(f){S.host.tell(t('Already kept in {space}.',{space:nameOf(f.space)}));if(!Layout.room().covered)Surface.reveal(f.handle)}
 function init(given){
  S.host=given;document.addEventListener('input',()=>{fresh=false},true);Steps.init(steps);Steps.listen();
  const out=e=>{if(e.key!=='Escape'||e.defaultPrevented)return;e.preventDefault();e.stopPropagation();if(!leave())S.host.field?.()};
  el('canvasShell').addEventListener('keydown',out);document.addEventListener('keydown',key);
  el('canvasUndo').onclick=()=>turnBack();el('canvasRedo').onclick=()=>turnBack(false);el('canvasArrange').onclick=arrange;el('canvasSort').onclick=sort;
 }
 const api={init,overview,takeOutFile,keepFile,point,choose,leave,file:h=>files.get(h),front,any:()=>!ready?false:kept().length>0||S.shown.length>0||!!window.Strokes?.any(S.current),mark,again:open=>{reopen=open},check:handle=>say({op:'check',handle}),show,keep,takeOut,closePassing,status,openFile,openCard,moved,arrange,turnBack,turnKey,copy,cardMenu,keepPassage,face,stood,did,together,offer,follow,
  elsewhere:(list,anchor)=>{Menu.open(anchor,elsewhere(list).map(([n,fn])=>[n,fn]))},
  sized,chosen:()=>{for(const h of S.shown){const f=files.get(h),p=f?.v?.chosen?.();if(p&&open(f))return {f,...p}}return null},lostNote:h=>lostNote(files.get(h),true),
  frame:()=>files.get(S.shown[0])?.body||null,place:page=>files.get(S.shown[0])?.v?.place?.(page)||null,out:(...list)=>takeOutFile(...list.map(h=>files.get(h))),list:()=>say({op:'list'}),paint,onchange:null,onstand:null};
 hear('space',received);hear('spaces',listing);hear('spaceTrouble',data=>{trouble=data.trouble||null;heard=null;paint()});
 return api;
})();
