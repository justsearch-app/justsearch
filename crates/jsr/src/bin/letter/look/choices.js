'use strict';
// Changing the settings: what is read, what is left out, reading everything again, larger type.
// Owner: settings, start page, notices, help. look/settings.js draws the cards.
const panel=$('panel');
let editing=null;
// Pausing throws an unfinished rebuild away: that one question stays, in a few words.
function newFilesRow(){
 const starts=()=>!!(status.canContinueRebuild||status.rebuilding);
 const line=switchRow(t('Read new files'),{run:on=>{
  if(!on&&starts()){editing.confirmPause=true;line.sync();line.ask.ask();return}
  editing.confirmPause=false;editing.work=on?'on':'paused';commitNow([{op:'work',state:editing.work}]);line.sync();
 }});
 const answer=pause=>{editing.confirmPause=false;if(pause){editing.work='paused';commitNow([{op:'work',state:'paused'}])}line.sync();line.knob.focus({preventScroll:true})};
 line.ask=askFirst(t('Pause? Reading everything again then starts over.'),[t('Keep reading'),()=>answer(false)],[t('Pause'),()=>answer(true)]);
 line.sync=()=>{
  // What is asked about stands as it will be.
  line.set(editing.work==='on'&&!editing.confirmPause);line.ask.hidden=!editing.confirmPause;
  const text=t(starts()?'You can still search while reading is paused. Reading everything again then starts over.':'You can still search while reading is paused.');
  if(line.lead.dataset.tip!==text){explainOn(line.lead,text);explainOn(line.knob,text)}
 };
 return line;
}
// Keep this control stable while the live counters above it refresh.
function rebuildControl(){
 const gate=make('section','rebuildControl foot'),open=button(t('Read everything again…'),()=>{editing.confirmRebuild=true;sync();ask.ask()},'act quiet');
 const ask=askFirst(t('Every file is read again from the start. Searching goes on meanwhile. Until it is done, what was read takes twice the space on disk.'),
  [t('Cancel'),()=>{editing.confirmRebuild=false;sync();open.focus()}],
  [t('Read everything again'),()=>{
   if(!editing.confirmRebuild||ask.go.disabled)return;
   editing.confirmRebuild=false;editing.rebuildSent=true;sync();note.focus({preventScroll:true});
   send({kind:'rebuild',seen:status.revision});
  }]);
 const note=make('p');note.tabIndex=-1;note.setAttribute('role','status');
 gate.append(open,ask,note);
 function sync(){
    if(!editing)return;
    const pending=!!status.canContinueRebuild, busy=!!status.rebuilding;
    const blocked=!!status.busy||status.work==='paused'||!status.folders?.length||status.index?.found!=='ok'||!!status.rebuildProblem||editing.rebuildSent;
    open.textContent=pending?t('Go on reading everything again…'):t('Read everything again…');
    open.disabled=!!blocked;ask.go.disabled=!!blocked;
    open.hidden=!!editing.confirmRebuild;ask.hidden=!editing.confirmRebuild;
    const text=busy?t('Reading everything again. You can close settings and keep searching.'):status.rebuildProblem?
      t('Reading everything again can’t go on: {why}',{why:told(status.rebuildProblem)}):status.last?.rebuild==='published'?
      t('Everything was read again.'):pending?
      (told(status.last?.note)||t('Not finished. Go on when your folders can be reached.')):
      status.work==='paused'?t('Resume reading first.'):status.index?.found==='ok'?'':status.folders?.length?t('Your folders need a check first.'):t('Choose a folder first.');
    if(note.textContent!==text)note.textContent=text;
 }
 keepUp(sync);return gate;
}
// Beside it: what was read from files that are gone goes now instead of a week later.
function forgetControl(){
 const gate=make('section','forgetControl'),open=button(t('Forget deleted files…'),()=>{editing.confirmForget=true;sync();ask.ask()},'act quiet');
 const ask=askFirst([t('JustSearch forgets the text of deleted files and earlier versions by itself after one to two weeks, or about a month when many files go at once. Forget now doesn’t wait.'),
   t('Files on a drive that isn’t connected stay searchable. Backups and what an assistant has already received are not changed.')],
  [t('Cancel'),()=>{editing.confirmForget=false;sync();open.focus()}],
  [t('Forget now'),()=>{
   if(!editing.confirmForget)return;
   editing.confirmForget=false;editing.forgetSent=true;status.forgetting='going';sync();note.focus({preventScroll:true});
   send({kind:'forget'});
  }]);
 const note=make('p');note.tabIndex=-1;note.setAttribute('role','status');
 gate.append(open,ask,note);
 const said={going:t('Forgetting…'),done:t('Forgotten.'),later:t('Not everything could go yet. The next checks try again.'),
  room:t('There is not enough free space on the disk to do this.'),failed:t('That didn’t work. The next check tries again.')};
 function sync(){
  if(!editing)return;
  const going=status.forgetting==='going';
  gate.hidden=status.index?.found!=='ok'||!status.folders?.length;
  open.disabled=going;open.hidden=!!editing.confirmForget;ask.hidden=!editing.confirmForget;
  // What the last time ended with says nothing about the question that is open now.
  const text=!editing.confirmForget&&(going||editing.forgetSent)?said[status.forgetting]||'':'';
  if(note.textContent!==text)note.textContent=text;
 }
 keepUp(sync);return gate;
}
// What settings leave out until told otherwise, by what it guards: [['passwords',[…]],…], from crates/settings.
const leftOutByDefault=()=>status?.leftOutByDefault||[],knownNames=()=>leftOutByDefault().flatMap(([,all])=>all);
// All that programs store in a home folder stands there as one (desk.rs PROGRAMS).
const PROGRAM_FILES='/programs',nameLeftOut=v=>v===PROGRAM_FILES?t('What programs store'):v;
// The same in a few words, one for each group: it is named only while all of its names are left out.
function leftOutParts(entries){
 const known=knownNames(),own=entries.filter(v=>!known.includes(v)).map(nameLeftOut),big=w=>w[0].toUpperCase()+w.slice(1);
 const words=leftOutByDefault().flatMap(([name,all])=>{const n=all.filter(v=>entries.includes(v)).length;return n?[big(told(n<all.length?'some '+name:name))]:[]});
 // A few of their own by their names, more of them as a number.
 return [...words,...own.length>3?[words.length?t('{n} more',{n:num(own.length)}):many(own.length,'{n} name','{n} names')]:own];
}
// What was pressed to see a list can lie on one of its names a moment later: a press meant for the first takes out none.
let rulesSeen=-1e4;
const slipped=e=>!!e?.detail&&(e.detail>1||performance.now()-rulesSeen<700);
// What is left out and a field for more. A name taken out stays in its place, struck through, until the settings close,
// and is brought back there. `was`: what is saved. `changed` hears of every change.
function omissionFields({entries,was,folder=null,name=''},example,changed=()=>{}){
 const rules=make('div'),line=make('div','bar'),note=make('p','soft'),had=editing.said[name];
 const entry=make('input','field');
 entry.placeholder=example;entry.maxLength=1024;
 entry.setAttribute('aria-label',t('Name, folder ending in / or *.extension'));
 const plus=button(t('Leave out'),()=>{
    const v=entry.value;
    if(v.trim()){delete editing.said[name];note.hidden=true;leaveOut(v,true);entry.value='';paintRules();entry.focus()}
 },'act offered');
 entry.addEventListener('keydown',e=>{if(e.key==='Enter'&&!e.isComposing){e.preventDefault();plus.click()}});
 line.append(entry,plus);
 if(had){note.textContent=had.words;if(had.typed){entry.value=had.typed;had.typed=''}}note.hidden=!note.textContent;
 // Said to the search at once, so that it holds even if the window closes the next moment.
 function leaveOut(v,typed){
  if(!entries.includes(v))entries.push(v);
  if(typed||!was.includes(v)){if(!was.includes(v))was.push(v);sendRule(folder,name,v,typed)}
 }
 function press(v,b){
  if(entries.includes(v))entries.splice(entries.indexOf(v),1);else leaveOut(v);
  const at=Array.from(rules.querySelectorAll('.chip')).indexOf(b);paintRules();rules.querySelectorAll('.chip')[at]?.focus({preventScroll:true});
 }
 function paintRules(){
   rules.replaceChildren();changed();
   const known=knownNames(),list=(name,names)=>{
      if(!names.length)return;
      const box=make('div','bar');box.setAttribute('role','group');box.setAttribute('aria-label',told(name)||t('Your own'));rules.append(box);
      if(name)box.append(make('span','',told(name).replace(/^./u,c=>c.toUpperCase())));
      for(const v of names){
         const on=entries.includes(v),b=button('',e=>{if(!slipped(e))press(v,b)},'chip'+(on?'':' out'));
         b.append(make('bdi','',nameLeftOut(v)),icon(on?'clear':'undo'));b.setAttribute('aria-label',t(on?'Include {name} again':'Leave out {name} again',{name:nameLeftOut(v)}));
         box.append(b);
      }
   };
   const all=[...new Set([...was,...entries])];
   list('',all.filter(v=>!known.includes(v)));
   // Everywhere, what is left out until told otherwise can always be brought back; one folder has only names of its own.
   for(const [name,names] of leftOutByDefault())list(name,folder==null?names:names.filter(v=>all.includes(v)));
 }
 paintRules();return [line,note,rules];
}
function folderNote(f){
 return f.noLongerHere?t('This folder is no longer there. If you moved it, choose where it is now. If you deleted it, remove it from this list.'):
     f.inside?t('Another folder you chose holds it too, so it is still searched when you remove it here.'):
     f.excluded?t('Left out by {name}',{name:f.excluded}):f.choice?t('New folder.'):
     ({complete:f.last?t('Last checked {when}',{when:localMoment(f.last)}):'',incomplete:t('Not every file in it could be reached.'),
       'leaving':t('No longer searched. {read}',{read:READ_GOES}),
       'not-seen':f.last?t('This folder can’t be reached. Connect its drive, then choose Check now. Its files can still be found.'):
          t('Nothing was found in it yet. If it is on a drive, connect the drive, then choose Check now.'),
       never:t('Not checked yet'),'left-out':t('Left out')})[f.look];
}
function reportEdits(error){
 const note=panel.parts?.error;
 if(note){note.textContent=told(error);note.hidden=!error}
}
function scopeEdits(e){
 const base=e.base,actions=[];
 const diffRules=(folder,old,n)=>{
    for(const entry of n)if(!old.includes(entry))actions.push({op:'exclude',folder,entry,omit:true});
    for(const entry of old)if(!n.includes(entry))actions.push({op:'exclude',folder,entry,omit:false});
 };
 for(const f of e.folders)if(f.remove)actions.push({op:'remove',folder:f.folder});
 diffRules(null,base.global,e.global);
 for(const f of e.folders){
    if(f.remove)continue;
    if(f.choice)actions.push({op:'add',choice:f.choice});
    else {
       diffRules(f.folder,f.was,f.omitted);
       if(f.replacement)actions.push({op:'add',choice:f.replacement.choice,replace:f.folder});
    }
 }
 return actions;
}
hear('state:first',data=>styleLook(data.displayError?{appearance:'system',larger:false,previews:false,language:'system'}:{language:'system',...data.look}));
hear('state:last',(data,before)=>{if(data.displayError&&data.displayError!==before?.displayError)tell(t('Your choices for the look could not be loaded. See Settings.'))});
function styleLook(next){
 if(Object.keys(look).every(k=>look[k]===next[k]))return;
 const wasEnabled=look.previews,typed=look.larger!==next.larger;
 look=next;
 for(const value of ['light','dark'])document.documentElement.classList.toggle(value,look.appearance===value);
 document.documentElement.classList.toggle('larger',look.larger);
 document.documentElement.classList.toggle('without-previews',!look.previews);FileView.pages(look.previews);
 if(typed){Surface.retype();Layout.sheets()}
 if(wasEnabled!==look.previews){
    // A previous paint is only for the existing display choice.
    if(list.previous)detach();
    Covers.forget();forgetPages();
    // Images stand on top only when they can be seen.
   list.way=null;list.images=false;redrawRows();if(list.floor)arrange();
 }
 if(list.floor){
    const top=placeAt(withoutGap(results.scrollTop));
    measure();results.scrollTop=topOf(top);draw();commands();
 }
}
// Larger type and back, as in Settings. Inside a file the same keys are its own zoom.
function typeSize(larger){
 const now=chosenLook();if(!status||now.larger===larger)return;
 commitNow([],{...now,larger});
}
// Another language was chosen here: the page comes again in it, with the settings open at the same card. It waits for
// whatever is still on its way to be saved or held until the settings close, which would be lost with the page.
let speaksAnew=false;
// Words typed into a field of the settings, and not entered yet.
const halfTyped=()=>panel.open?[...panel.querySelectorAll('.field')].find(n=>n.value.trim()&&!n.closest('[hidden]')):undefined;
const holdsBack=()=>!!halfTyped()||!!saving||!!edits.actions.length||!!edits.display||!!edits.rules.size||!!editing&&heldEdits(freshEditing(editing)).length>0;
function speakAnew(){
 if(!speaksAnew||!status?.speaks||holdsBack())return;
 speaksAnew=false;if(status.speaks!==LANGUAGE.code)send({kind:'anew'});
}
function wireSettings(){
 panel.open=false;
 for(const by of ['wheel','touchstart','pointerdown','keydown'])panel.addEventListener(by,()=>{led=null},{passive:true});
 // A frame shows where the keyboard is, once the keyboard is used in here.
 panel.addEventListener('keydown',e=>{if(e.key==='Tab')panel.classList.remove('fresh')});
 // The browser scrolls what the keyboard reaches only into the window, where it can lie under the bar or the feedback.
 panel.addEventListener('focusin',e=>{if(e.target!==panel&&e.target.matches?.(':focus-visible'))e.target.scrollIntoView?.({block:'nearest'})});
 // Whatever else is pressed in the bar leads out of the settings: a Space, the search itself. The steps do so themselves (look/steps.js).
 $('findTop').addEventListener('click',e=>{if(panel.open&&!e.target.closest?.('#options,#ring,.stepSign'))closePanel()},true);
 // A press on the ground beside the cards leaves the settings, as the × does. Between two cards it is a near miss and does
 // nothing, nor does one that pulled or closed a menu. Words half typed would be lost: they get the keyboard instead.
 {let pressed=false;const beside=e=>[panel,panel.firstChild].includes(e.target)&&e.clientX<panel.clientWidth;
  Drag.on(panel,{may:e=>{pressed=false;return beside(e)&&!Float.used(e)},press:()=>{pressed=true}});
  panel.addEventListener('click',()=>{if(!pressed)return;pressed=false;const typed=halfTyped();if(typed)typed.focus();else closePanel()})}
}
