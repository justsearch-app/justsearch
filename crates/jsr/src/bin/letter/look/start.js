'use strict';
// The start screen: choosing folders, what is offered there, how far the reading is.
// Owner: settings, start page, notices, help.
let pickingInstead=null;
// One save at a time where the first folders are chosen; in the settings what comes meanwhile waits its turn.
const firstSave=()=>saving&&!editing&&!status?.folders.length;
function pick(){pickFolder(null)}
function pickFolder(instead){
  if(picking||firstSave())return;
  pickingInstead=instead;picking=++request;
  send({kind:'pick',id:picking});
}
function apply(changes,seen=status.revision,display=null) {
  if(saving||(!changes.length&&!display))return;
  const payload={kind:'apply',id:++request,seen,changes,display};
  if(new TextEncoder().encode(JSON.stringify(payload)).length>65536){
    const message=t('Too many changes at once. Try fewer.');
    if(editing)reportEdits(message);else tell(message);
    return;
  }
  saving=payload.id;savingLanguages=changes.some(c=>c.op==='languages');
  send(payload);
}
hear('applied',data=>{
 if(edits.rules.has(data.id)){ruleSaved(data.id,data);speakAnew();return}
 if(saving!==data.id)return;
 saving=0;edits.sent=null;
 if(data.error){
  const message=data.saved?many(data.saved,'{n} change saved. {why}','{n} changes saved. {why}',{why:told(data.error)}):told(data.error);
  if(editing)refreshPanel(message);
  else{tell(message);if(status&&!status.folders.length)first()}
 }else{
  draft=[];alsoKept=false;places=null;placesPending=false;if(editing)refreshPanel();
  if(savingLanguages&&status?.busy){rereading=true;paintRing(status)}
 }
 flushEdits();speakAnew();
});
hear('picked',data=>{
 if(picking!==data.id)return;
 picking=0;
 if(pickingInstead){const target=pickingInstead;pickingInstead=null;stageNewLocation(target,data.folders)}
 else if(data.folders.length)stageFolders(data.folders);
});
hear('dropped',data=>{
 if(firstSave()||picking||!status)return;
 stageFolders(data.folders);
 if(data.skipped)tell(t('Only folders can be added. The rest was left out.'));
});
// Native suggestions and native drops only stage opaque, bounded choices.
// No path from a DOM drop, pasted string, or choice label crosses back to Rust.
let places=null,placesPending=false;
function requestPlaces(){
 if(!placesPending){placesPending=true;send({kind:'places'})}
}
hear('places',data=>{
 placesPending=false;places=data.folders;mailPlaces=Array.isArray(data.mail)?data.mail:[];
 for(const n of document.querySelectorAll('.places'))n.replaceWith(offerPlaces());
 for(const n of document.querySelectorAll('.startChoices')){
  const had=n.contains(document.activeElement),next=startChoices();n.replaceWith(next);
  if(had)next.querySelector('button')?.focus({preventScroll:true});
 }
 paintMailOffer();
});
// A place a chosen folder already holds is not offered: a press would add it a second time.
const holds=(f,name)=>{const base=String(f.name).replace(/[\\/]+$/,'');return name===base||name.startsWith(base+'/')||name.startsWith(base+'\\')};
function offerPlaces(){
 const box=make('div','places');
 box.setAttribute('aria-label',t('Suggested folders'));
 const chosen=[...(draft||[]),...(editing?.folders||[])].filter(f=>!f.remove);
 for(const p of places||[]){
    if(chosen.some(f=>holds(f,p.name)))continue;
    box.append(explainOn(button('+ '+told(p.label),()=>stageFolders([p])),p.name));
 }
 // With every place already held, the start screen shows no row of them.
 if(!editing&&!box.childElementCount){box.hidden=true;return box}
 // In the settings: Thunderbird mail no chosen folder covers, added only by the press.
 if(editing)for(const m of uncoveredMail(editing.folders))box.append(explainOn(button(t('+ Thunderbird mail'),()=>stageFolders(m.folders)),t('Found in {name}.',{name:m.name})));
 return box;
}
// The first choice. Home holds what most people want found (their Documents, Downloads and Desktop
// with it), so it is the one press offered first; another folder, or only one of those, stays close.
// The promise stands under the first buttons in one quiet line; the rest is on pointing.
const STAYS=t('Search stays on this computer.'),STAYS_REST=t('Nothing moves or changes in your folders.');
const promise=()=>make('p','promise',STAYS);
function startChoices(){
 const box=make('div','startChoices'),bar=make('div','bar');
 const home=(places||[]).find(p=>p.label==='Home'),others=(places||[]).filter(p=>p!==home);
 const names=others.map(p=>told(p.label));
 if(home){
    // What the home folder holds, and the promise, are said on pointing; the press stays one word away.
    const b=explainOn(button(t('Your home folder'),()=>stageFolders([home]),'primary'),home.name+'\n'+(names.length?t('Holds your {folders}.',{folders:inTurn(names)}):t('Where your own files are kept.'))+' '+t('Right for most people.')+'\n'+STAYS_REST);
    bar.append(b,explainOn(button(t('Choose another folder'),pick),t('Or drop a folder into this window.')));
    box.append(bar,promise());
 }else{
    bar.append(explainOn(button(t('Choose a folder'),pick,'primary'),t('Or drop a folder into this window.')+'\n'+STAYS_REST));
    box.append(bar,promise());
 }
 if(home&&others.length){
    const more=make('div','onlyPlaces');
    for(const p of others)more.append(explainOn(button(told(p.label),()=>stageFolders([p])),p.name));
    box.append(more);
 }
 return box;
}
// Thunderbird folders the desk found and no chosen folder holds, as opaque choices (as Home is).
let mailPlaces=[];
function uncoveredMail(folders){
 // A home folder without what programs store doesn't hold the mail among it.
 const read=(f,name)=>!f.remove&&(f.name===name||holds(f,name)&&!f.omitted?.includes(PROGRAM_FILES));
 return mailPlaces.filter(m=>Array.isArray(m.folders)&&m.folders.some(x=>!folders.some(f=>read(f,x.name))));
}
// Said once on the start screen.
function paintMailOffer(){
 if(places===null&&status?.folders?.length)requestPlaces();
 const m=status?.folders?.length&&!saving&&!refused('thunderbird')?uncoveredMail(status.folders)[0]:null;
 sayLine('mailOffer',m?m.name:'',()=>[t('Add Thunderbird mail?'),t('Thunderbird mail found in {name}.',{name:m.name}),
  button(t('Yes'),()=>{answered.add('thunderbird');apply(m.folders.map(f=>({op:'add',choice:f.choice})));paintMailOffer()}),
  refuse('thunderbird',paintMailOffer)]);
}
// A few questions this person's own files answer well, on the start screen. examples.rs
// asks each of the index first and sends only those whose first results keep their promise.
// A press types the question; nothing else changes. Asked for each new index from the start
// screen, and only while no check is running, so that it never takes the machine from the
// reading; a search typed meanwhile stops them (examples.rs).
const examples={scope:'',commit:null,items:[]};
function askExamples(data){
 if(data.busy||list.question||data.index?.found!=='ok'||!(data.index.commit>0)||!data.scope)return;
 if(examples.scope===data.scope&&examples.commit===data.index.commit)return;
 if(examples.scope!==data.scope)examples.items=[];
 Object.assign(examples,{scope:data.scope,commit:data.index.commit});
 send({kind:'examples',scope:data.scope});
}
hear('examples',examplesArrived);
// Stopped by a search: asked again once the start screen is there again.
hear('turn',data=>{if(data.folders.length)askExamples(data)});
function examplesArrived(data){
 if(data.scope!==examples.scope)return;
 // A search typed meanwhile stopped them: ask again from the start screen.
 if(data.stopped===true){examples.commit=null;return}
 examples.items=(Array.isArray(data.items)?data.items:[]).filter(s=>typeof s==='string'&&s&&s.length<=80).slice(0,3);
 paintExamples();
}
function paintExamples(){
 const box=$('examples');if(!box)return;
 const items=status?.scope===examples.scope?examples.items:[];
 const key=items.join('\n');
 if(box.dataset.key===key)return;
 box.dataset.key=key;box.hidden=!items.length;
 box.replaceChildren(...(items.length?[...items.map(words=>{
    const b=button(words,()=>tryExample(words));b.setAttribute('aria-label',t('Search for {words}',{words}));return b;
 })]:[]));
}
function tryExample(text){
 if(!status?.folders?.length)return;
 Guide.leave();input.value=text;input.focus({preventScroll:true});input.setSelectionRange(text.length,text.length);
 ask(false,0);
}
// What programs keep in a home folder (kept.rs) stays out of a new choice until this says otherwise.
let alsoKept=false;
const keptCounts=new Map();
hear('kept',data=>{keptCounts.set(data.choice,data);$('intro').querySelector('.keptFiles')?.sync()});
const adding=f=>({op:'add',choice:f.choice,...f.kept?.length&&{without:true}});
const allNames=folders=>[...new Set(folders.flatMap(f=>f.kept))].map(n=>n.replace(/\/$/,'')).sort((a,b)=>(b==='AppData')-(a==='AppData'));
// Mail among it is known by its program; its path says little.
const MAIL_PLACE=/(?:(Thunderbird)[\\/]Profiles|[.](thunderbird)|(evolution)[\\/]mail|(Windows Live Mail)|Microsoft[\\/](Outlook))[\\/]?$/i;
const mailProgram=name=>String(name).match(MAIL_PLACE)?.slice(1).find(Boolean)?.replace(/^./,c=>c.toUpperCase());
const mailOf=f=>f.of&&mailProgram(f.name);
function keptLine(folders){
 const names=allNames(folders),some=names.length>4?[...names.slice(0,3),t('{n} more',{n:num(names.length-3)})]:names;
 for(const f of folders)if(!keptCounts.has(f.choice)){keptCounts.set(f.choice,null);send({kind:'kept',choice:f.choice})}
 const line=switchRow(t('Also search what programs store'),{on:alsoKept,say:'…',tip:[t('Mostly settings and copies made by programs, hardly ever your own files.'),names.length>4?names.join(', '):''].filter(Boolean).join('\n'),
  run:on=>{alsoKept=on;for(const row of $('intro').querySelectorAll('.ofKept'))row.classList.toggle('within',on)}});
 line.classList.add('keptFiles');
 line.sync=()=>{
  const counts=folders.map(f=>keptCounts.get(f.choice)),n=counts.reduce((sum,c)=>sum+(c?.files||0),0),where=inTurn(some);
  line.say(counts.includes(null)||!n?t('In {folders}',{folders:where}):counts.every(c=>c.all)?many(n,'{n} file in {folders}','{n} files in {folders}',{folders:where}):
   t('More than {n} files in {folders}',{n:num(n),folders:where}));
 };
 line.sync();return line;
}
function stageNewLocation(target,selected){
 // The settings may have been drawn anew while the folder was looked for.
 const f=editing?.folders.find(f=>f.name===target.name&&!f.choice&&!f.remove);
 if(!f||!selected.length)return;
 if(selected.length!==1){reportEdits(t('Choose one new place for this folder.'));return}
 const [to]=selected;
 if(editing.folders.some(x=>x.name===to.name||x.replacement?.name===to.name)){
    reportEdits(t('That place is already chosen. Nothing was changed.'));return;
 }
 f.replacement=to;reportEdits('');
 drawFolders();
 $('relocate-'+f.folder)?.focus({preventScroll:true});
 announce(t('New place chosen. It is searched when you close settings.'));
}
function stageFolders(folders){
 if(!status||firstSave()||picking)return;
 // Mail among what programs store is a folder of its own, so that it stays in.
 folders=folders.flatMap(f=>[f,...(f.mail||[]).map(m=>({...m,of:f.choice}))]);
 Guide.leave();
 if(!editing&&status.folders.length)showPanel('files');
 const target=editing?editing.folders:draft;
 for(const f of folders){
    const same=target.find(one=>one.name===f.name);
    if(same){if(same.remove)same.remove=false}
    else target.push(f);
 }
 if(editing){
    const fresh=folders.filter(f=>f.choice&&editing.folders.includes(f));
    if(fresh.length)commitNow(fresh.map(adding));
    toCard('files');
    drawFolders();
    panel.querySelector('.places')?.replaceWith(offerPlaces());
 }else first();
}
hear('state:first',(data,before)=>{
 if(!data.busy)rereading=false;
 if(otherFolders(data,before))draft=[];
 delete $('intro').dataset.problem;
});
hear('state:page',(data,before)=>{
 paintFolderGone();paintMailOffer();askExamples(data);paintExamples();
 // The ring is not live: say once, on the start page, that a check ended and how things stand.
 if(before?.busy&&!data.busy&&!list.question&&!panel.open)announce([t('Folder check finished'),readyLine(data)].filter(Boolean).join('. ')+'.','status');
});
hear('state:last',(data,before)=>{
 // A notice is said by the line under the search and the ring's mark, not a second time in a toast.
 if(!data.folders.length&&!Guide.covers()&&(!before||!stage.hidden||otherFolders(data,before)))first();
 if(before&&data.last?.rebuild==='published'&&before.last?.rebuild!=='published')tell(t('Your files were read again.'));
});
hear('blocked',data=>{
 if(editing)closePanel();
 forget();status=null;draft=[];
 if($('launch').hidden||$('intro').dataset.problem!==data.message){$('intro').dataset.problem=data.message;first(data.message)}
});
function first(problem){
  $('work').hidden=true;
  $('launch').hidden=false;
  const intro=$('intro');
  const bar=make('div','bar');
  const chosen=draft.length;
  const emptyChoice=!!status?.chosen&&!chosen;
  $('launch-title').textContent=problem?t('Search couldn’t start'):chosen?t('Search here?'):emptyChoice?t('No folders selected'):t('Choose where to search');
  if(problem){
    const newer=/newer (version|index)|index-refused/i.test(problem);
    const settings=/settings[.]json|could not read settings|settings-unreadable/i.test(problem);
    const reason=newer?t('A newer JustSearch was used here before. Open that version.'):
      settings?t('JustSearch couldn’t read its settings. Nothing was reset. Check that you may read them, then try again.'):told(problem);
    const retry=button(t('Try again'),()=>send({kind:'status'}),'primary');
    intro.replaceChildren(make('p','',reason),retry);
    if(newer||settings)intro.append(technical(problem));
    retry.focus({preventScroll:true});
    return;
  }
  // Only the choices and the start; what they mean is said on pointing.
  intro.replaceChildren();
  explainOn($('launch-title'),emptyChoice&&!chosen?t('You stopped searching your folders. Your files haven’t been changed.'):'');
  if(emptyChoice&&!chosen)$('launch-title').tabIndex=0;else $('launch-title').removeAttribute('tabindex');
  for(const entry of draft){
    const row=make('div','bar pick'),mail=mailOf(entry);
    // With all of it, the mail is in anyway: its row stays where it is, only not to be removed.
    if(entry.of){row.classList.add('ofKept');row.classList.toggle('within',alsoKept)}
    const remove=button(t('Remove'),()=>{
      draft=draft.filter(f=>f.choice!==entry.choice&&f.of!==entry.choice);
      first();
    });
    remove.setAttribute('aria-label',t('Remove folder {folder}',{folder:mail?t('Mail from {program}',{program:mail}):entry.name}));
    // Cut where it is long, but never the folder itself: only that tells it from the next one.
    const at=make('bdi','path',mail?t('Mail from {program}',{program:mail}):entry.name),own=!mail&&entry.name.match(/[\\/][^\\/]+[\\/]?$/u)?.[0];
    if(own&&own.length<entry.name.length){at.replaceChildren(make('span','nameHead',entry.name.slice(0,-own.length)),make('span','nameTail',own));at.classList.add('keepEnd')}
    explainOn(at,entry.name);row.append(at,remove);
    intro.append(row);
  }
  const kept=draft.filter(f=>f.kept?.length);
  if(kept.length)intro.append(keptLine(kept));
  if(!chosen&&!status?.chosen){
    // The very first choice: one press that suits most people, and what it holds.
    intro.append(startChoices(),...wayBack());
    if(places===null)requestPlaces();
    intro.querySelector('.startChoices button')?.focus({preventScroll:true});
    return;
  }
  if(chosen){
    bar.append(explainOn(button(t('Start searching'),()=>apply(draft.filter(f=>!(alsoKept&&f.of)).map(f=>alsoKept?{op:'add',choice:f.choice}:adding(f))),'primary'),STAYS_REST),
        explainOn(button(t('Add another folder'),pick),t('Or drop a folder into this window.')));
  } else bar.append(explainOn(button(t('Choose a folder'),pick,'primary'),t('Or drop a folder into this window.')+'\n'+STAYS_REST));
  if(status?.chosen)bar.append(button(t('Settings'),showPanel));
  intro.append(bar,...(status?.chosen?[]:[promise()]),offerPlaces(),...(chosen?[]:wayBack()));
  if(places===null)requestPlaces();
  bar.firstChild.focus({preventScroll:true});
}
// To the Space that shows how it is used, also after it was removed.
const wayBack=()=>status?[button(t('How it works'),Guide.open,'act quiet')]:[];
// A folder no longer at its saved location: said once on the start screen, with the way
// straight to its row in the settings, where a new location can be chosen.
function paintFolderGone(){
 const gone=(status?.folders||[]).filter(f=>f.noLongerHere),first=gone[0];
 // The check that found it gone has taken its files out of the results.
 sayLine('folderGone',gone.map(f=>f.folder+':'+f.name).join('|'),()=>[many(gone.length,'{folder} is no longer there, so its files can’t be found.','{n} folders are no longer there, so their files can’t be found.',{folder:folderTail({file:{parent:first.name}})}),
  gone.map(f=>f.name).join('\n'),
  button(t('Find it'),()=>{
   showPanel('files');
   const row=Array.from(panel.querySelectorAll('button')).find(b=>b.id==='relocate-'+first.folder);
   if(row){row.scrollIntoView?.({block:'center'});row.focus({preventScroll:true})}
  })]);
}
// The same news as the ring's, said as a sentence on an empty result page.
function underWay(data){
 return data.busy&&data.work!=='paused'?t('{what} is still under way.',{what:Progress.of(data).name}):'';
}
function readyParts(data){
 const p=Progress.of(data);
 if(data.rebuilding)return [p.name];
 if(data.busy)return [p.name,...p.rest];
 if(data.canContinueRebuild)return [t('Reading everything again isn’t finished'),...p.rest];
 const missed=data.index?.found==='ok'&&data.work!=='paused'?data.folders.filter(f=>!f.noLongerHere&&f.look!=='complete'&&f.look!=='left-out').length:0;
 return [...p.rest,missed&&many(missed,'{n} folder not fully checked','{n} folders not fully checked')].filter(Boolean);
}
// What is said aloud when a check ends: only what is still going on. What asks for a press has its own line.
const readyLine=data=>needsOf(data)?'':readyParts(data).join(', ');
// What is true when the window closes (desk.rs closing): its own run stops; a run it chained,
// or one of the schedule, finishes the part under way; more parts start only while it is open.
// The ring and the settings say it on pointing. A schedule reads on by its own rules.
function closingDetail(data){
 if(data.schedule==='yes'||data.chain!=='reading'&&(data.chain!=='mains'||data.busy))return '';
 if(data.chain==='mains')return t('Reading waits until the computer is plugged in, and goes on while this window is open.');
 if(!data.busy)return t('Reading goes on in about a minute, while this window is open.');
 if(data.closing==='stops')return t('Reading stops when you close this window, and goes on when you open it again.');
 if(data.closing==='finishes')return t('Closing this window stops the reading within 15 minutes. It goes on when you open it again.');
 if(data.closing==='goes on')return t('Closing this window stops the reading after the part under way. It goes on when you open it again.');
 return '';
}
