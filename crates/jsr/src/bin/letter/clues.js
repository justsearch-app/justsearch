'use strict';
// A clue is local to this search window. The native side translates a folder
// choice under the current scope; a display path is never sent as authority.
const deskClues=(()=>{
 const toggle=$('narrowSearch'), drawer=$('clueDrawer'), summary=$('clueTags');
 const kind=$('clueKind'),folder=$('clueFolder'),when=$('clueWhen'),order=$('clueOrder');
 const sub=$('clueSub'),without=$('clueWithout'),omit=$('clueOmit');
 const from=$('clueFrom'),to=$('clueTo'), custom=$('clueDates'),clear=$('clearClues');
 let onChange=()=>{}, off=()=>{}, signature='',last='',shown=[];
 // The Space the person looks at, whichever that is: with another one in front, that one is searched.
 const inSpace=()=>folder.value==='space',inFolder=()=>folder.value!==''&&!inSpace();
 const option=(value,text)=>{const o=document.createElement('option');o.value=value;o.textContent=text;return o};
 // Use precisely the same local calendar as the timestamp printed in a result.
 // Build *both* midnights: a local day can last 23, 24 or 25 hours.
 const pad=n=>String(n).padStart(2,'0');
 const civil=d=>[String(d.getFullYear()).padStart(4,'0'),pad(d.getMonth()+1),pad(d.getDate())].join('-');
 function midnight(label,following=false){
  if(!label)return null;
  const [y,m,d]=label.split('-').map(Number), t=new Date(0);
  t.setHours(0,0,0,0);t.setFullYear(y,m-1,d+Number(following));
  return t.getTime()/1000;
 }
 function dates(){
  const now=new Date(), y=now.getFullYear(),m=now.getMonth();
  if(when.value==='spring'){const year=m>=5?y:y-1;return [year+'-03-01',year+'-05-31']}
  if(when.value==='yesterday'){const d=new Date(now);d.setDate(d.getDate()-1);return [civil(d),civil(now)]}
  if(when.value==='month'){const d=new Date(now);d.setDate(d.getDate()-29);return [civil(d),civil(now)]}
  if(when.value==='custom')return [from.value||null,to.value||null];
  return [null,null];
 }
 function values(){
  const [start,end]=dates();
  return {kind:kind.value||null,folder:inFolder()?Number(folder.value):null,subfolder:inFolder()?sub.value||null:null,...(inFolder()&&omit.checked?{omitFolder:true}:{}),...(inSpace()?{space:Shelf.S.current}:{}),without:without.value.trim()||null,start,end,startSecond:midnight(start),afterSecond:midnight(end,true),newest:order.value==='newest',when:when.value||null};
 }
 // It stands above the results it changes and stays until the button or Escape closes it.
 function close(focus=false){drawer.hidden=true;off();off=()=>{};toggle.setAttribute('aria-expanded','false');if(focus)toggle.focus()}
 function open(){drawer.hidden=false;off=Escape.add(()=>close(true));toggle.setAttribute('aria-expanded','true');kind.focus()}
 // The chosen token, dropdown, and spoken description keep the full
 // path. A compact chip keeps the other clues visible; equal leaf names
 // keep as many parents as needed to tell the two choices apart.
 const pathParts=path=>path.split(path.startsWith('/')?'/':/[\\/]/u).filter(Boolean);
 function folderCaption(selected){
  const path=selected.textContent, parts=pathParts(path);
  const others=Array.from(folder.options,o=>o!==selected&&o.value?pathParts(o.textContent):null).filter(Boolean);
  for(let n=1;n<parts.length;n++){
   const tail=parts.slice(-n);
   if(!others.some(parts=>tail.every((v,i)=>v===parts[parts.length-n+i])))return tail.join(' / ');
  }
  return path;
 }
 // quiet: nobody asked for it here, so results that are closed stay closed.
 function paint(ask=true,quiet=false){
  const clue=values(), {start,end,without:term,subfolder:child}=clue;
  custom.hidden=clue.when!=='custom';$('clueSubBox').hidden=clue.folder===null;$('clueOmitBox').hidden=clue.folder===null;
  const invalidDate=start&&end&&start>end;
  const invalidWord=term&&!/^[\p{Letter}\p{Number}][\p{Letter}\p{Number}\p{Mark}]*$/u.test(term);
  const invalidPath=child&&(/^[\\/]|^[A-Za-z]:/u.test(child)||child.split(/[\\/]/u).some(p=>p==='.'||p==='..'));
  const alert=$('clueInvalid');
  alert.hidden=!invalidDate&&!invalidWord&&!invalidPath;
  alert.textContent=[invalidDate&&t('Dates not applied. The end must be on or after the start.'),invalidWord&&t('Word not applied. Enter one whole word to leave out.'),invalidPath&&(clue.omitFolder?t('Folder not left out. Choose a valid subfolder inside this folder.'):t('Subfolder not applied. Choose a subfolder inside this folder.'))].filter(Boolean).join(' ');
  from.setAttribute('aria-invalid',String(!!invalidDate));to.setAttribute('aria-invalid',String(!!invalidDate));
  without.setAttribute('aria-invalid',String(!!invalidWord));sub.setAttribute('aria-invalid',String(!!invalidPath));
  // Keep the invalid entry available for repair; send and label only valid
  // constraints. A bad exclusion must not discard the file type, or vice versa.
  if(invalidDate){clue.start=null;clue.end=null;clue.startSecond=null;clue.afterSecond=null;clue.when=null}
  if(invalidWord)clue.without=null;
  if(invalidPath){clue.subfolder=null;if(clue.omitFolder){clue.folder=null;delete clue.omitFolder}}
  const tags=[];
  for(const field of [kind,folder,when,order])if(field.value&&!(field===when&&invalidDate)){
    if(field===folder&&inSpace()){const text=t('In “{space}”',{space:Shelf.nameOf(clue.space)});tags.push({text,full:text});continue}
    if(field===folder&&clue.folder===null)continue;
    const selected=field.selectedOptions[0];
    const inside=field===folder&&clue.subfolder?' / '+clue.subfolder:'';
    const full=field===when&&when.value==='custom'?[start&&t('From {day}',{day:daySaid(start)}),end&&t('To {day}',{day:daySaid(end)})].filter(Boolean).join(', '):selected.textContent+inside;
    if(field===folder&&clue.omitFolder)tags.push({full:t('Leave out: {folder}',{folder:full}),text:t('Leave out: {folder}',{folder:folderCaption(selected)+inside}),removes:full});
    else if(full)tags.push({full,text:field===folder?folderCaption(selected)+inside:full});
  }
  if(clue.without){const text=t('Without “{word}”',{word:term});tags.push({text,full:text})}
  summary.replaceChildren(...tags.map(({text,full,removes})=>{
   const s=document.createElement(removes?'button':'span');s.textContent=text;if(text!==full)s.dataset.tip=full;
   if(removes){s.type='button';s.textContent+=' ×';s.setAttribute('aria-label',t('Remove folder omission: {folder}',{folder:removes}));
    s.addEventListener('click',()=>{folder.value='';sub.value='';omit.checked=false;paint();toggle.focus()})}
   return s;
  }));
  toggle.classList.toggle('on',tags.length>0);
  toggle.setAttribute('aria-label',tags.length?t('Filter (on: {tags})',{tags:tags.map(tag=>tag.full).join('; ')}):t('Filter'));
  clear.hidden=!tags.length&&!invalidDate&&!invalidWord&&!invalidPath;
  const now=JSON.stringify(clue),different=now!==last;
  last=now;if(ask&&different)onChange(quiet);
 }
 // A day in the form of the page's language; English shows it as the field of the browser hands it over.
 const daySaid=iso=>LANGUAGE.code==='en'?iso:dateLabel(iso+'T12:00:00');
 // What leaves files out of the present search: how the page without results names it, and the way out. names: only names
 // were searched.
 function narrowed(names){
  const c=JSON.parse(last),day=c.start||c.end,set=[c.kind,c.folder!==null||c.space,day,c.without].filter(Boolean).length;
  if(!set)return null;
  if(set===1&&c.kind){const place=kind.selectedOptions[0].textContent;return {title:names?t('No file or folder of that name in {place}',{place},'type'):t('Nothing found in {place}',{place},'type'),out:t('Search all types')}}
  if(set===1&&c.folder!==null&&!c.omitFolder){const place=folderCaption(folder.selectedOptions[0])+(c.subfolder?' / '+c.subfolder:'');return {title:names?t('No file or folder of that name in {place}',{place}):t('Nothing found in {place}',{place}),out:t('Search all folders')}}
  if(set===1&&c.space){const place=t('“{words}”',{words:Shelf.nameOf(c.space)});return {title:names?t('No file or folder of that name in {place}',{place}):t('Nothing found in {place}',{place}),out:t('Search all folders')}}
  // Other days written in a file don't count.
  const why=day?t('The filter goes by the day of a document, mail or photo, or the day the file was last changed.'):'';
  return set===1?{title:names?t('No file or folder of that name with this filter'):t('Nothing found with this filter'),out:t('Search without the filter'),why}:
   {title:names?t('No file or folder of that name with these filters'):t('Nothing found with these filters'),out:t('Search without the filters'),why};
 }
 // The order leaves nothing out, so it stays.
 function widen(){const kept=order.value;reset(false,kept);onChange()}
 function reset(ask=true,ordered=''){
  kind.value='';folder.value='';sub.value='';omit.checked=false;without.value='';when.value='';order.value=ordered;from.value='';to.value='';paint(ask);
 }
 function suggestions(){
  const root=folder.selectedOptions[0]?.textContent||'', sep=!root.startsWith('/')&&root.includes('\\')?'\\':'/';
  const prefix=root.endsWith(sep)?root:root+sep, typed=sub.value, leaf=typed.toLowerCase();
  const first=new Set(), exact=new Set();let literal='';
  if(inFolder()) for(const row of shown){
   const parent=row.file?.parent;
   if(typeof parent!=='string'||!parent.startsWith(prefix))continue;
   const rel=parent.slice(prefix.length);if(!rel)continue;
   if(first.size<16)first.add(rel);
   if(leaf){
    if(rel===typed)literal=rel;
    else if(exact.size<16&&rel.slice(rel.lastIndexOf(sep)+1).toLowerCase()===leaf)exact.add(rel);
    if(literal&&exact.size===16)break;
   } else if(first.size===16)break;
  }
  // An exact remembered leaf may belong to more than one previously listed
  // parent. Offer their real relative paths; never pick one on the user's behalf.
  const paths=new Set([...(literal?[literal]:[]),...exact,...first]);
  $('subSuggestions').replaceChildren(...Array.from(paths).slice(0,16).map(s=>option(s,s)));
 }
 function folders(items){
  const next=JSON.stringify(items.map(f=>[f.folder,f.name,!!f.excluded]));
  if(next===signature)return;signature=next;
  const prior=folder.value;
  folder.replaceChildren(option('',t('All folders')),...(items.length?[option('space',t('This Space'))]:[]),...items.filter(f=>!f.excluded).map(f=>option(String(f.folder),f.name)));
  folder.value=prior;if(folder.selectedIndex<0)folder.value='';paint(false);
 }
 function restore(v){
  reset(false);if(!v)return;
  kind.value=v.kind||'';folder.value=v.space?'space':v.folder==null?'':String(v.folder);
  sub.value=v.subfolder||'';omit.checked=v.omitFolder===true;without.value=v.without||'';
  when.value=v.when||((v.start||v.end)?'custom':'');
  if(when.value==='custom'){from.value=v.start||'';to.value=v.end||''}
  order.value=v.newest?'newest':'';
  for(const f of [kind,folder,when,order])if(f.selectedIndex<0)f.value='';
  paint(false);
 }
 toggle.addEventListener('click',()=>drawer.hidden?open():close(true));
 clear.addEventListener('click',()=>{reset();close(true)});
 sub.addEventListener('input',e=>{if(!e.isComposing)suggestions()});
 drawer.addEventListener('change',e=>{if(e.target===folder){sub.value='';omit.checked=false;suggestions()}paint()});
 // WebKit tells of a typed day only once its field is left. The list follows as soon as the year stands there.
 let typing;
 for(const day of [from,to])day.addEventListener('input',()=>{clearTimeout(typing);if(!day.value||day.value>='1000')typing=setTimeout(paint,600)});
 // The native menu commits its highlighted path on Return. Remember an ordinary
 // keydown: an IME can finish composing between this keydown and its keyup.
 let submitSub=false;
 drawer.addEventListener('keydown',e=>{
  if(e.key!=='Enter')return;
  if(e.target===sub)submitSub=!e.isComposing&&e.keyCode!==229;
  else if(e.target===without&&!e.isComposing){e.preventDefault();paint();close(true)}
 });
 drawer.addEventListener('keyup',e=>{
  if(e.key!=='Enter'||e.target!==sub)return;
  const submit=submitSub;submitSub=false;
  if(submit&&!e.isComposing){paint();close(true)}
 });
 // Another Space is in front, or it has another name.
 function follow(){if(inSpace())paint(true,true)}
 function applied(){return last?JSON.parse(last):{}}
 paint(false);
 return {applied,folders,follow,restore,reset,narrowed,widen,close,matches:rows=>{shown=rows;suggestions()},bind:f=>{onChange=f}};
})();
// A deliberate, one-step alternate clue. No new query syntax or history.
let clueTrial=null;
const clueContext=()=>JSON.stringify([status?.scope,list.route,deskClues.applied()]);
function selectedClue(){
 const from=input.selectionStart,to=input.selectionEnd;
 if(from==null||to==null||from===to)return null;
 const text=input.value.slice(from,to).trim();
 if(!text||text===input.value.trim()||((text.match(/"/g)?.length||0)%2!==0))return null;
 return {text,from,to};
}
function clueTrialButtons(){
 if(clueTrial&&(input.value!==clueTrial.tried||clueTrial.context!==clueContext()))clueTrial=null;
 const allowed=!!status?.scope&&!list.asking;
 const choices=[['tryClue',allowed&&!list.waiting&&!clueTrial&&!!selectedClue()],['undoClue',allowed&&!!clueTrial]];
 for(const [id,show] of choices){const b=$(id);if(b.hidden===show)b.hidden=!show}
}
function tryClue(){
 const part=selectedClue();
 if($('tryClue').hidden||!part)return;
 tryAlternateClue(part);
}
function tryAlternateClue(part){
 const row=current();
 clueTrial={before:input.value,tried:part.text,from:part.from,to:part.to,context:clueContext(),
   choice:row&&list.data?{identity:row.file.identity,version:row.file.version??null,at:list.data.at,position:list.index}:null};
 input.value=part.text;
 input.focus({preventScroll:true});
 input.setSelectionRange(part.text.length,part.text.length);
 askNow();
}
function undoClue(){
 if($('undoClue').hidden||!clueTrial)return;
 const old=clueTrial;clueTrial=null;
 input.value=old.before;
 input.focus({preventScroll:true});
 input.setSelectionRange(old.from,old.to);
 askNow();
 if(list.waiting&&old.choice){
   recoverChoice={...old.choice,fromClue:true};
   chooseAgain=true;
   explain();
 }
}
