'use strict';
// The files that are open: each in its frame, what stands large, two beside each other, back and forward.
// What lies in the Space is space.js; it is asked by name (Space.paint), as it loads after this.
const Files=(()=>{
 const {S,say,node,act,open,files,nameOf,hold:refocus,whole,el,changed,known,ask,kept,live,MOST,asked}=Shelf;
 const soon=run=>Promise.resolve().then(run);
 const MATES=12;let opening=null;
 // ---- one file in its frame
 function remember(f){
  const now=f.v?.state();if(!now)return;
  const same=JSON.stringify(now)===JSON.stringify(f.view);f.view=now;
  if(!same&&f.space!=null)say({op:'view',handle:f.handle,view:now});
 }
 const stand=f=>{if(S.shown.length===1&&S.shown[0]===f.handle)Space.onstand?.({identity:f.identity,handle:f.handle,way:f.way,frame:f.body});else Flight.arrive(f)};
 const unsave=f=>{f.saved?.close();f.saved=null};
 function closeView(f){f.stands=false;unsave(f);if(f.v&&(pair?.a===f.v||pair?.b===f.v))unpair();if(f.v){f.keys=f.body.contains(document.activeElement);if(f.v.state())f.at=null;remember(f);f.v.close();f.v=null}unleaf(f)}
 // Two that stand beside each other are compared: their differences, both going along, one line that steps through them.
 // `side`: the one that is seen where both have no room.
 let pair=null,side=0,first=false;
 const over=()=>S.shown.length===2&&!Places.pair();
 function unpair(){pair.close();pair=null}
 function paired(){
  const two=S.shown.map(h=>files.get(h)),[a,b]=two.map(f=>f?.v);
  if(pair&&(two.length!==2||pair.a!==a||pair.b!==b))unpair();
  if(two.length===2&&a&&b&&!pair){pair=Object.assign(FileView.pair(a,b,{first}),{a,b});first=false;pair.element.classList.add('grows');seat()}
 }
 // The line of the differences stands between the two heads, or in the head of the one that is seen.
 function seat(){
  const lies=over();
  S.shown.forEach((h,i)=>{const f=files.get(h);f.pane?.classList.toggle('behind',lies&&i!==side);if(f.pane)dressHead(f)});FileView.relight?.();
  if(pair&&!lies)el('spacePair').append(pair.element);
 }
 function turnTo(n){side=n;seat();files.get(S.shown[n]).head.querySelector('[data-act=side'+n+']')?.focus({preventScroll:true})}
 window.addEventListener('resize',()=>{if(S.shown.length===2&&over()!==files.get(S.shown[0]).head.classList.contains('lies'))seat()});
 // Another mail of the mailbox stands there now: it is asked for by its print, so that Keep means it.
 function unleaf(f){const h=f.leaf?.handle;f.leaf=null;if(h)release(h)}
 function leafed(f,print){
  if(!f.mail||(f.leaf?f.leaf.print:f.mail.print)===print)return;
  unleaf(f);if(print!==f.mail.print){f.leaf={print};if(print)ask({ticket:f.handle,mail:{print},leaf:f.handle})}
  dressHead(f);
 }
 function shut(f){closeView(f);f.keys=false;f.triedAt=0;f.pane?.remove();f.pane=f.head=f.body=null}
 const firstOf=f=>{const k=S.host.keeper?.(f);return Item.first(f.canOpen,k,{original:()=>original(f,false),folder:()=>original(f,true),subject:()=>copySubject(k.subject)})};
 // A kind the view can't show: the way to its own program.
 function otherNote(f){
  return unshown(node('div','spaceLost spaceOther'),...Item.STATES.never,firstOf(f));
 }
 // Found words are marked while they are what is searched for; a passage that was opened keeps its mark.
 const wish=()=>input?.value?.trim()||'';
 const quieten=()=>{for(const h of S.shown){const f=files.get(h);f?.v?.element?.classList.toggle('fvUnasked',!f.words?.passage&&f.asked!==wish())}};
 // Where it opens: at the place asked for, else at its own mail, else where it stood.
 const placeOf=f=>({at:f.at||(f.mail?.line?{page:null,line:f.mail.line,lines:[]}:null),state:f.at||f.mail?null:f.view||null});
 function openView(f){
  if(!FileView.shows(f.type)&&!f.plays){if(!f.body.querySelector('.spaceOther'))f.body.replaceChildren(otherNote(f));Flight.arrive(f);return}
  unsave(f);f.body.replaceChildren();f.drawn=f.read;
  f.v=FileView.open(f.body,{handle:f.handle,identity:f.identity,name:f.name,kind:f.type,plays:!!f.plays,words:f.words||[],mail:f.mail?.print,...placeOf(f),level:'live',strokes:window.Strokes?.seen(f.strokes)},{
   // The page stands: a movement from the list can end on it.
   ready(){f.stands=true;if(f.pane&&window.Draw?.heads(f).length)dressHead(f);stand(f)},
   used(){if(f.state==='changed'&&f.space!=null)say({op:'seen',handle:f.handle})},
   moved(state){if(!f.v)return;f.view=state;if(f.space!=null)say({op:'view',handle:f.handle,view:state});Steps.touch();S.host.front?.()},
   mail(print){leafed(f,print)},
   jumped(before,after){Steps.jumped(before,after,f.handle)},
   trouble(){
    // It noticed something while drawing: one check says what, and once it is tried again.
    const now=performance.now(),again=!f.triedAt||now-f.triedAt>10000;
    closeView(f);f.again=again;if(again)f.triedAt=now;
    say({op:'check',handle:f.handle});
   },
   first:firstOf(f),
   leave:()=>step(f),
  });
 }
 function lostNote(f,card){
  const [state,more]=Item.STATES[f.state]||Item.STATES.failed,when=(is,name,run)=>is&&{name,run},found=f.state==='gone'&&f.elsewhere;
  const words=state+(found?.earlier?'. '+Item.foundSaid([f],true).words:'');
  // That it will be gone is said where it stands, not only on pointing.
  return unshown(node('div','spaceLost'),words+(f.state==='left-out'&&f.space!=null?'. '+(f.marked?t('It leaves the Space when JustSearch closes, with its drawings.'):t('It leaves the Space when JustSearch closes.')):''),more,
   found&&{name:found.earlier?t('Use the earlier version'):t('Use it there'),run:()=>Space.follow([f]),tip:found.full},
   when(f.state==='waiting',t('Check now'),()=>S.host.send({kind:'refresh'})),
   when(f.state==='gone'&&f.name&&(!f.mail||f.mail.subject||f.mail.from),t('Search for it'),()=>{Layout.restore(Item.sought(f)).then(()=>Steps.note());S.host.field?.()}),
   when(f.state==='away'||!Item.STATES[f.state],t('Try again'),()=>{f.triedAt=0;f.again=true;say({op:'check',handle:f.handle})}),
   // A card has its own sign for that.
   when(f.space!=null&&!card,t('Take out'),()=>Space.takeOutFile(f)));
 }
 // Of a file that is gone the search may still hold the words: what was read the last time, and called that.
 function lastRead(f,note){
  const room=node('div','spaceSaved'),said=node('p','',t('Its text from the last check:'));
  f.saved=FileView.open(room,{handle:f.handle,name:f.name,kind:f.type||'text',words:f.words||[],mail:f.mail?.print,...placeOf(f),level:'live',left:true},{
   ready(){note.append(said);note.classList.add('above')},
   trouble:()=>room.remove(),failed:()=>room.remove(),leave:()=>step(f),
  });
  f.body.append(room);
 }
 // The file as its state allows: the view, a few words, or nothing yet. Opened anew, it has the keyboard again if it had it.
 function dress(f){
  if(!f.pane)return;
  dressHead(f);fill(f);paired();
 }
 function fill(f){
  if(open(f)&&(f.again||!f.triedAt||f.v)){f.again=false;if(!f.v){openView(f);quieten();if(f.keys&&document.activeElement===document.body)f.v?.focus();f.keys=false}else if(f.read!==f.drawn){f.drawn=f.read;f.v.renew()}return}
  if(f.state==='checking')return;
  closeView(f);const note=lostNote(f);f.body.replaceChildren(note);if(['gone','away'].includes(f.state))lastRead(f,note);Flight.arrive(f);
 }
 function dressHead(f){
  const alone=S.shown.length<2,line=f.head;
  const held=line.contains(document.activeElement)?document.activeElement.dataset.act:null;
  // Every time: a file left out of Search since then has no name any more.
  const now=live(f)||{name:t('Mail')},{name:called,...told}=Item.names([...S.shown.map(h=>files.get(h)).filter(x=>x!==f),now]).get(now),more=told.more||f.apart;f.pane.setAttribute('aria-label',called);
  const is=now.space!=null,keep=act('',()=>{const it=live(f);if(it)is?Space.takeOutFile(it):Space.keepFile(it)},'spaceKeep'+(is?' on':''));
  keep.append(S.host.icon('pin'),node('span',is?'sr':'',is?t('Kept'):t('Keep')));keep.setAttribute('aria-pressed',String(is));
  keep.dataset.tip=is?t('Take out of {space}',{space:nameOf(now.space)}):t('Stays in {space} until you take it out',{space:nameOf(S.current)});
  // A mail inside a mailbox opens only in its own program: which one, instead of the button.
  // One that is not there now can still be taken out, but no longer be kept.
  const parts=[...(is||!Item.lost({now:now.state})?[['keep',keep]]:[]),...(open(f)&&window.Draw?.heads(f)||[])],way=open(f)&&live(f)&&firstOf(now);if(!live(f))keep.disabled=true;
  if(open(f)){
   if(way){const said=way.name+(way.more?'\n'+way.more:'');parts.push(['open',sign(way.icon,said,way.id==='original'?Commands.tip('original',said):'',way.run)])}
   const more=sign('more',t('More for this file'),'',e=>{const at=e.currentTarget;Menu.open(at,moreFor(f,at),{note:S.host.keeper?.({...f,name:now.name,mail:now.mail})?.words})});
   more.setAttribute('aria-haspopup','menu');parts.push(['menu',more]);
  }
  if(alone){const all=Layout.wide();parts.push(['wide',sign(all?'list':'wide',all?t('Show the Space beside it'):t('Use the whole window'),'',()=>{Layout.wide(!all);dressHead(f);Surface.look();Surface.refit()})])}
  parts.push(['close',sign('clear',t('Close'),'',()=>{closeFile(f);refocus()})]);
  for(const [name,b] of parts)b.dataset.act=name;
  const chip=f.state==='changed'&&is?[node('span','spaceChip',t('Changed'))]:[];
  if(chip[0])chip[0].dataset.tip=t('The file has new contents since you last read it here.');
  // Two that lie on each other: their names switch between them.
  const lies=over(),own=S.shown.indexOf(f.handle);line.classList.toggle('lies',lies);
  const title=(tag,f,{name,more})=>{const n=node(tag,'cut',name);S.host.keepEnd?.(n,name);if(more)n.append(node('span','',' ('+more+')'));if(f.full)n.dataset.tip=f.full;return n};
  const names=lies?node('div','spaceSides'):title('h2',f,{name:called,more});
  if(lies){
   const both=S.shown.map(h=>files.get(h)),all=Item.names(both);names.setAttribute('role','group');names.setAttribute('aria-label',t('File that is shown'));
   names.append(...both.map((x,i)=>{const b=title('button',x,all.get(x));b.type='button';b.dataset.act='side'+i;b.onclick=()=>turnTo(i);b.setAttribute('aria-pressed',String(i===own));return b}));
  }
  line.replaceChildren(names,...chip,...(lies&&own===side&&pair?[pair.element]:[]),...parts.map(p=>p[1]));
  if(held)(line.querySelector('[data-act="'+held+'"]')||line.querySelector('[data-act="close"]'))?.focus({preventScroll:true});
 }
 // What can be done with a file or a passage of the Space (Item gives the words and the order), as far as it is there.
 const others=f=>[...whole(),...(S.passing&&files.has(S.passing)?[files.get(S.passing)]:[])].filter(x=>x!==f&&x.identity!==f.identity&&open(x));
 // The page that is read now, or that the passage is from.
 const pageOf=f=>{const page=f.excerpt?f.passage?.page:f.v?.state()?.page;return !page?null:f.type==='pdf'?{page}:/^(pptx?|odp|key)$/u.test(f.type)?{slide:page}:null};
 function can(f,at){
  const there=open(f),way=there&&firstOf(f),place=Item.place(f.full||'',pageOf(f)),info={ticket:f.handle,kind:f.type,file:{full:f.full}};
  return {
   ...(f.state==='gone'&&f.elsewhere&&f.space!=null?{there:()=>Space.follow([f])}:{}),
   ...(there?{open:()=>Space.openCard(f.handle)}:{}),...(way?.id==='original'?{folder:()=>original(f,true)}:{}),...(way?{[way.id]:way.run}:{}),
   ...(f.full?{path:()=>copyText(f.full,t('Path copied'),t('Could not copy the path'))}:{}),...(place?{place:()=>copyText(place,t('Copied: {path}',{path:place}),t('Could not copy the path'))}:{}),
   ...(there&&!f.excerpt&&Properties.has(info)?{properties:()=>Properties.open(info,()=>files.has(f.handle))}:{}),
   ...(there&&!f.excerpt&&(S.shown.length<2||!S.shown.includes(f.handle))?{compare:()=>mates(f,at)}:{}),
  };
 }
 // With one that is at hand, or with one the search finds. Those most like it stand first: more words of the name, then the kind.
 function mates(f,at){
  const words=x=>stemOf(x.name||'').toLocaleLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean),own=new Set(words(f)),like=x=>words(x).filter(w=>own.has(w)).length+(x.type===f.type)/2;
  const all=others(f).map(x=>[like(x),x]).sort((a,b)=>b[0]-a[0]).slice(0,MATES).map(([,x])=>x),names=Item.names(all),it=live(f)||f,search=()=>{hold({ticket:it.handle,kind:it.type,lines:[],sources:it.mail?[{mail:it.mail}]:[],file:{identity:it.mail?it.identity.replace(/#[^#]*$/u,''):it.identity,name:it.name,full:it.full,parent:it.parent,opens:it.canOpen}},true);Layout.seek(true);S.host.field?.()};
  if(!all.length)return search();
  Menu.open(at,[[t('Search for another file'),search],null,...all.map(x=>{const {name,more}=names.get(x);return [name+(more?' ('+more+')':''),()=>beside(f,x)]})],{note:t('Compare with')});
 }
 // Of a mailbox the mail that is read now is meant, by whatever leads to one mail.
 function acts(f,at){const {original,folder,subject}=can(live(f)||f,at);return {...can(f,at),original,folder,subject,...(f.v?{find:()=>f.v.find()}:{})}}
 // What its head has no button for.
 function moreFor(f,at){
  const {open,original,...rest}=acts(f,at);
  return Item.actions({...(Passages.any()?{words:()=>Passages.keep()}:{}),...rest},{elsewhere:f.elsewhere,keys:['folder','find','compare']});
 }
 function original(f,show){
  if(!show)FileView.quiet?.();
  opening={id:S.host.next(),handle:f.handle};S.host.send({kind:'open',job:{id:opening.id,ticket:f.handle,show}});
 }
 function handoff(data){
  if(opening?.id!==data.id)return;
  const f=files.get(opening.handle);opening=null;
  if(data.error){S.host.tell(told(data.error));if(f)say({op:'check',handle:f.handle})}
 }
 hear('handoff',handoff);

 // ---- what stands large
 // The card a file goes back to: the one it was opened from, else its own.
 const cardOf=f=>{const all=kept();return !f.identity?all.find(o=>o===f)||null:all.find(o=>o.handle===S.came&&o.identity===f.identity)||all.find(o=>!o.excerpt&&o.identity===f.identity)||null};
 // still: it stands there again, as after a restart; nothing travels.
 function present(next,still=false){
  const alone=S.shown.length===1,had=new Set(S.shown);
  for(const h of S.shown)if(!next.includes(h)&&files.has(h)){
   const f=files.get(h),card=cardOf(f);
   // A file that takes the place of one without a card: only one of them travels.
   if(alone&&f.pane&&(card||!next.length))Flight.leave(f,f.pane,card?.handle);
   shut(f);soon(()=>release(h));
  }
  if(S.shown.join()!==next.join())side=next.length>1?Math.max(0,next.findIndex(h=>!had.has(h))):0;
  S.shown=next.filter(h=>files.has(h));
  const body=el('spaceBody');
  for(const h of S.shown){
   const f=files.get(h);
   if(!f.pane){
    f.pane=node('article','spacePane');
    f.head=node('div','spaceHead grows');f.body=node('div','spaceFile');f.body.addEventListener('refused',()=>Flight.arrive(f));f.pane.append(f.head,f.body);
    Places.wireSheet(f.pane,f.head,()=>S.shown.length<2&&!Layout.wide(),()=>Layout.sheet());
    if(!open(f))say({op:'check',handle:h});
   }
   if(body.children[S.shown.indexOf(h)]!==f.pane)body.append(f.pane);
  }
  if(S.shown.length!==1)Layout.wide(false);else Layout.sheets();
  for(const h of S.shown)dress(files.get(h));
  quieten();
  if(S.shown.length>1){seat();for(const h of S.shown)if(!still&&!had.has(h))Move.fade(files.get(h).pane)}
  else files.get(S.shown[0])?.pane.classList.remove('behind');
  Space.paint();
  if(!still&&S.shown.length===1&&!had.has(S.shown[0])){const f=files.get(S.shown[0]);Flight.enter(f,f.pane,cardOf(f)?.handle,!f.v&&f.state!=='checking')}
  Surface.beside(S.shown[0]??null);
 }
 // A passing file that nothing names any more is given back.
 function release(handle){
  const f=files.get(handle);
  if(!f||handle===S.passing||[...files.values()].some(x=>x.leaf?.handle===handle)||f.space!=null||S.shown.includes(handle)||Steps.holds(handle))return;
  files.delete(handle);say({op:'drop',handle});
 }
 function pass(handle){const old=S.passing;S.passing=handle;if(old&&old!==handle)soon(()=>release(old))}
 function settle(again){Steps.note();if(!again)files.get(S.shown[side])?.v?.focus();changed()}

 // The list hands over a result: into the passing place, or to the file that is here already.
 function show({ticket,identity=null,at=null,words=[],mail=null,apart='',found=false}){
  Steps.touch();S.turn++;Layout.fold();
  const had=known(identity);
  if(!had){ask({ticket,at,words,mail,apart,found});return}
  S.found=found?had.handle:null;
  had.words=words;had.asked=wish();had.apart=apart;
  // Leafed on from this mail since: it stands there anew.
  if(had.leaf)closeView(had);
  if(had.v&&S.shown.includes(had.handle)){had.v.words(words);if(at)had.v.go(had.mail?{...at,mail:had.mail.print}:at);if(had.stands)stand(had)}
  else{if(at){had.at=at}present([had.handle])}
  quieten();settle();
 }
 // What stands large, and the same once more after the window had to
 // begin anew. It takes the keyboard from nothing.
 const front=()=>{const f=files.get(S.shown[0]);return f?{handle:f.handle,view:f.v?.state()||f.view||null}:null};
 function again({handle,view}){
  const f=files.get(handle);S.turn++;
  if(f){f.view=view||f.view;Layout.fold();present([handle],true);settle(true)}
  else ask({ticket:handle,at:null,words:[],again:true,view});
 }
 // Its words to mark are known only once the search is back.
 function mark(identity,words){const f=files.get(S.shown[0]);if(f&&f.identity===identity){f.words=words;f.asked=wish();f.v?.words(words);quieten()}}
 function openFile(handle){
  const f=files.get(handle);if(!f)return;
  S.found=null;Steps.touch();S.turn++;
  Layout.fold();present([handle]);settle();
 }
 function beside(f,other){
  Steps.touch();S.turn++;Layout.fold();first=true;
  present([f.handle,other.handle]);settle();
 }
 // Two that are named anywhere: a card, a result, an open file. What isn't here yet is asked for; both come at once.
 function compare(...two){
  Steps.touch();S.turn++;Layout.fold();const got=[];
  const come=(f,i)=>{got[i]=f;if(got[0]&&got[1])beside(...got);else if(f.space==null&&f.handle!==S.passing)pass(f.handle)};
  two.forEach(({ticket,identity,mail},i)=>{const had=files.get(ticket)||known(identity);if(had)come(had,i);else ask({ticket,at:null,words:[],mail,come:f=>come(f,i)})});
 }
 // Two chosen cards, if both are files that can be read.
 const both=list=>{const two=list.map(h=>files.get(h));return two.length===2&&two.every(f=>f&&!f.excerpt&&open(f)&&FileView.shows(f.type))?()=>compare(...list.map(ticket=>({ticket}))):null};
 // The files go, the Space is there. The search stays folded.
 function overview(){Steps.touch();S.turn++;const old=S.passing;S.passing=null;present([]);Steps.note();if(old)release(old);changed()}
 // One that was opened from the results leads back to them; bare ground was pressed for what lies there.
 function closeFile(f,ground=false){
  if(S.shown.length>1){
   // The other one stays, and what isn't kept of it is what passes now.
   Steps.touch();S.turn++;const left=files.get(S.shown.find(h=>h!==f.handle));present([left.handle]);
   if(left.space==null)pass(left.handle);else if(f.handle===S.passing)pass(null);
   Space.paint();Steps.note();left.v?.focus();changed();return;
  }
  const back=!ground&&S.found===f.handle&&!!Layout.view().question;S.found=null;overview();
  if(back)Layout.seek(true);
  return back;
 }
 const closePassing=()=>{const f=files.get(S.passing);if(f)closeFile(f)};

 // ---- passages: words taken out of a file that is open here
 function keepPassage(f,passage){
  if(!(f=live(f)))return;
  if(kept().length>=MOST){S.host.tell(t('This Space is full. Take a card out first.'));return}
  const same=kept().find(o=>o.excerpt&&o.identity===f.identity&&o.passage?.words===passage.words);if(same){Space.point(same);return}
  const id=++S.serial,own=whole().find(o=>o.identity===f.identity),spot=Guide.spot({...f,excerpt:true,passage})||Surface.free({...f,excerpt:true,passage,state:'same'});asked.set(id,{passage:true,turn:S.turn,count:S.count+1});
  Space.did({op:'excerpt',id,handle:f.handle,space:S.current,spot,passage,group:own&&window.Ties?.reach(own.handle,spot)||null});
 }
 // The file opens where the words are, and they are marked in it.
 function openPassage(f){
  if(!open(f)){S.host.tell((Item.STATES[f.state]||Item.STATES.gone)[0]+'.');return}
  const words=[];words.passage=f.passage.words;
  const {page,line}=f.passage,own=whole().find(o=>o.identity===f.identity)||(files.get(S.passing)?.identity===f.identity?files.get(S.passing):null);
  show({ticket:own?own.handle:f.handle,identity:own?.identity||null,at:{page:page||null,line:line||null,lines:[f.passage.words]},words});
 }

 // ---- back and forward
 const pause=ms=>new Promise(done=>setTimeout(done,ms));
 const steps={
  list:()=>Layout.view(),space:()=>S.current,
  passing(){
   const f=files.get(S.shown[0]),two=files.get(S.shown[1]),at=x=>{const view=x.v?.state()||x.view||null,mail=view&&x.v?.which?.();return mail?{...view,mail}:view};
   return f?{handle:f.handle,identity:f.identity,state:at(f),beside:two?{handle:two.handle,state:at(two)}:null}:null;
  },
  leave:()=>S.host.leave?.(),
  uncover:()=>!!files.get(S.shown[0])?.v?.back?.(),
  drop:handle=>soon(()=>release(handle)),
  changed:()=>S.host.steps?.(),
  async restore(step,wanted){
   // Held down, the key runs through the steps; only where it stops is anything opened.
   await pause(40);if(!wanted())return;
   S.turn++;
   const f=files.get(step.passing?.handle);
   if(step.space!==S.current)Space.choose(step.space,false);
   if(f){
    const two=files.get(step.passing.beside?.handle);
    const list=[[f,step.passing.state],...(two?[[two,step.passing.beside.state]]:[])];
    // What stands already stays and only goes to its place; the rest opens there.
    const stood=list.filter(([x])=>x.v);
    // Which mail it was is for the open view alone; a place that is kept is numbers only.
    for(const [x,state] of list){x.at=null;if(state){const {mail,...view}=state;x.view=view}}
    const loose=list.find(([x])=>x.space!==S.current);if(loose)pass(loose[0].handle);
    present(list.map(([x])=>x.handle));
    for(const [x,state] of stood)x.v?.go(state||x.view);
   }else{pass(null);present([])}
   changed();
   await Layout.restore(f?.identity?{...step.list,chosen:f.identity}:step.list);
  },
 };
 // One step out: the file that has the keyboard closes, else the search field has it.
 function leave(ground=false){
  Flight.off();
  const f=files.get(S.shown.find(h=>files.get(h).pane.contains(document.activeElement))||S.shown[side]);
  if(f)step(f,ground);return !!f;
 }
 // A press on the empty ground beside the one open file closes it, as Escape does. Of two both stay: which was meant isn't known.
 const leaveOne=()=>{if(S.shown.length===1)leave(true)};
 function step(f,ground=false){
  const own=cardOf(f),back=closeFile(f,ground);
  if(back||!own||S.shown.length||!Surface.focus(own.handle))S.host.field?.();
 }
 return {cardOf,can,acts,compare,both,quieten,dressHead,pass,present,original,openPassage,openFile,overview,release,settle,closeView,dress,again,steps,leave,leaveOne,front,mark,show,closePassing,keepPassage,lostNote,firstOf};
})();

// ---- a result is opened, or compared with the file that waits for one
function inspect(row,compare=false){
 if(!row||$('panel').open)return;
 if(!compare||!list.held||isHeld(row)){Layout.large(row);return}
 const one=list.held;Files.compare(...[one,row].map(Layout.wish));hold(one);
}
// The file that waits for another one to be compared with it: the next result chosen with Compare.
// always: it isn't let go when it is held already, and the list opens at another file than this one.
function hold(row,always=false){
 if(!row||list.holdNext)return;
 const release=isHeld(row);if(release&&always){passOver();return}
 list.holdNext={row:release?null:row,always};
 send({kind:'hold',ticket:release?null:row.ticket});
}
// Its row stays where it is, but folded and no longer the chosen one: that is the next other file, else the first.
function passOver(){
 if(!isHeld(list.rows[list.index]))return;
 const other=from=>list.rows.findIndex((r,i)=>i>=from&&!isHeld(r)&&!isPile(i)),next=other(list.index+1),at=next<0?other(0):next;
 if(at<0)return;
 Opened.close(true);select(at);
}
hear('held',held);
function held(data){
 if(!list.holdNext||data.ticket!==(list.holdNext.row?.ticket??null))return;
 if(data.error)tell(told(data.error));
 else {
   list.held=list.holdNext.row;if(list.holdNext.always)passOver();
   announce(list.held?t('Pick the file to compare with {file}.',{file:calledOf(list.held)}):t('No longer comparing.'));
 }
 list.holdNext=null;commands();
}
