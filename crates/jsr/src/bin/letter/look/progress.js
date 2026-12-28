'use strict';
// How far the reading is: the facts of a state put together once, with the few words for them. The ring, the settings,
// the page without results and the help take them from here and only draw. Owner: settings, start page, notices, help.
//
// Only reading has a true total, the files listed. Of scans and of meaning there is what is left, and scans are only
// found while files are read, so a share of them would jump back. What is left of pictures and recordings is counted
// when a check ends: while one looks or listens there is no number. A state never gets a number it doesn't hold.
const Progress=(()=>{
 const NAMES={walking:t('Checking folders'),reading:t('Reading files'),recognition:t('Reading scans and photos'),vectors:t('Preparing search by meaning'),looks:t('Looking at pictures'),listening:t('Listening to recordings'),photos:t('Reading photos more closely'),scenes:t('Looking through long videos'),removing:t('Updating folders')};
 const LONG=['looks','listening','photos','scenes'];
 // A folder just added, until it was once looked through.
 const fresh=f=>(f.look==='never'||f.look==='incomplete'&&!f.last)&&!f.noLongerHere&&!f.excluded&&!f.inside;
 // The saved work a check goes through; a kind without its reader or model waits for something else than time.
 const kinds=(data,w)=>[['reading',w.reading],['recognition',data.readerWait?0:w.recognition],['vectors',data.meaningReady?w.vectors:0]];
 // state: running, paused, waiting (work is left and no check runs) or finished. phase: what is worked on or waits next.
 // done and total only where the total is true, left where only that is known, found while folders are looked through.
 // name: what goes on. count: its number beside the name. alone: the same where the name isn't there.
 function of(data){
  const files=data?.files||{},w=files.waiting||{},folders=data?.folders||[],listed=files.listed??null;
  const paused=data?.work==='paused',running=!!data?.busy&&!paused||!!data?.rebuilding;
  // A folder the check that runs was not started with is looked through by the next one; this one goes on reading.
  const added=!data?.pending&&folders.some(fresh);
  const waits=kinds(data||{},w).find(([,n])=>n>0);
  const state=paused?'paused':running?'running':waits||w.recognition>0||w.looks>0||w.sounds>0||w.photos>0||w.scenes>0||data?.canContinueRebuild?'waiting':'finished';
  let phase=running?data.run?.work||'walking':waits?.[0]||null;
  // The check names its work when it saves. By then it has long been reading what it found in the folders.
  if(phase==='walking'&&w.reading>0&&!added)phase='reading';
  let left=null,done=null,total=null,found=null;
  // While everything is read again, these numbers are of what was read before.
  if(!data?.rebuilding){
   const n=kinds(data||{},w).find(([k])=>k===phase)?.[1];
   if(n>0)left=least(data,phase,n);
   if(phase==='reading'&&left!==null&&listed>=left){total=listed;done=listed-left}
   if(phase==='walking'&&added&&listed>0)found=listed;
  }
  const again=data?.rebuilding?t('Reading everything again'):running&&rereading?t('Reading scans and photos again'):'';
  const unplugged=!paused&&!running&&data?.chain==='mains';
  const name=paused?t('Reading is paused'):running?again||NAMES[phase]||NAMES.walking:
   unplugged?t('Waits for power'):data?.schedule!=='yes'&&data?.chain==='reading'?t('Reading goes on soon'):
   listed!=null?many(listed,'{n} file','{n} files'):t('No files listed yet');
  const alone=total!==null?t('{done} of {all} files',{done:num(done),all:num(total)}):found!==null?many(found,'{n} file so far','{n} files so far'):
   left===null?state==='waiting'&&data.readerWait&&w.recognition>0?many(w.recognition,'{n} scan can’t be read yet','{n} scans can’t be read yet'):'':phase==='recognition'?many(left,'{n} scan left','{n} scans left'):phase==='vectors'?t('Meaning: {n} left',{n:num(left)}):many(left,'{n} file left','{n} files left');
  const count=!alone||!running?alone:total!==null?t('{done} of {all}',{done:num(done),all:num(total)}):found!==null?alone:t('{n} left',{n:num(left)});
  // Beside the ring only what needs a person, or what they chose; how far it is stands in its pop-up (look/waiting.js).
  const said=unplugged?name:paused?t('Paused'):'',moving=running&&!!(alone||again||LONG.includes(phase)||phase==='walking'&&added);
  // No time while nothing goes on: it would not get less.
  const still=paused||unplugged;
  // alive: work that takes its time goes on just now, so the sign for it moves. The short check of known folders doesn't show.
  return {state,alive:moving,phase,done,total,left,found,share:total?done/total:null,listed,read:listed===null?null:listed-(w.reading||0),waiting:w,
   unread:Object.values(files.failed||{}).reduce((a,b)=>a+b,0),name,count,said,still,unplugged,added,rest:rest(data||{},w,running?phase:'')};
 }
 // All that is left, by kind, as sentences. What is left of pictures and recordings is old while they are worked on.
 function rest(data,w,phase){
  if(data.rebuilding)return [];
  return [w.reading>0&&many(w.reading,'{n} file still to read','{n} files still to read'),
   w.recognition>0&&(readerWaitWords(data,w.recognition)||languageWaitWords(data,w.recognition)||many(w.recognition,'{n} scan or photo still to read','{n} scans and photos still to read')),
   data.meaningReady&&w.vectors>0&&many(w.vectors,'{n} file still to prepare for search by meaning','{n} files still to prepare for search by meaning'),
   w.looks>0&&phase!=='looks'&&many(w.looks,'{n} picture still to look at','{n} pictures still to look at'),w.sounds>0&&phase!=='listening'&&many(w.sounds,'{n} recording still to hear','{n} recordings still to hear'),
   w.photos>0&&phase!=='photos'&&many(w.photos,'{n} photo still to read more closely','{n} photos still to read more closely'),
   w.scenes>0&&phase!=='scenes'&&many(w.scenes,'{n} more place in long videos still to look at','{n} more places in long videos still to look at')].filter(Boolean);
 }
 // While the same work goes on over the same files, what is left only gets less: a file changed meanwhile is counted
 // again with the next work, and the number a person watches doesn't jump back.
 const same=(a,b)=>!!a&&a.phase===b.phase&&a.listed===b.listed&&a.revision===b.revision;
 const least=(data,phase,n)=>same(data.least,{phase,listed:data.files.listed,revision:data.revision})?Math.min(data.least.left,n):n;
 hear('state:first',(data,before)=>{
  data.least=null;const {phase,left}=of(data);
  data.kinds=kindsOf(data,before?.kinds);if(!data.busy||left===null)return;
  const now={phase,listed:data.files.listed,revision:data.revision,left};
  data.least=same(before?.least,now)?{...now,left:Math.min(before.least.left,left)}:now;
 });
 const MIN=60;
 // sure: a download, whose end can be told to the minute.
 function words(time,sure=false){
  const m=time/MIN,h=m/60,min=num(m<30?Math.max(5,Math.round(m/5)*5):Math.round(m/10)*10),n=num(Math.round(h));
  const [words,within]=sure&&m<1?[t('less than a minute'),t('in less than a minute')]:m<5?[t('a few minutes'),t('in a few minutes')]:m<55?[t('about {n} min',{n:min}),t('in about {n} min',{n:min})]:h<1.25?[t('about an hour'),t('in about an hour')]:h<1.75?[t('about 1½ hours'),t('in about 1½ hours')]:
   h<5.5?[t('about {n} hours',{n}),t('in about {n} hours',{n})]:h<20?[t('several hours'),t('in several hours')]:[t('more than a day'),t('in more than a day')];
  return {words,within};
 }
 // What a person can find, kind by kind, and only the kinds they have: whether it is ready, and when the rest is. The one
 // place that puts together what waits, what this computer can do (chain.rs able) and what a run measured
 // (crates/engine/src/ahead.rs): the pop-up, the settings, a file and a search that waits all ask here.
 // state: ready, timed, now, later, or lacks (its download isn't here). left: the run knows of some; a kind can
 // be later without, while files that may hold some are unread. open: what is left gets ready by itself in time.
 // failed: its program is here and broke; a later run tries it again, and asking for a file helps nobody.
 const KINDS=[['reading',t('Documents')],['recognition',t('Scans')],['photos',t('Text in photos')],['vectors',t('Search by meaning')],['looks',t('Pictures')],['listening',t('Recordings'),'sounds'],['scenes',t('Long videos')]];
 // While everything is read again no time is told: the note is of what was read before.
 function kindsOf(data,before){
  if(!data)return [];
  const p=of(data),w=p.waiting;
  // While many files are still to be read, nobody knows whether there are scans or pictures among them.
  const early=p.added&&p.phase==='walking'||(w.reading||0)>(p.listed||0)/100;
  return KINDS.flatMap(([kind,name,counted=kind])=>{
   const own=data.ahead?.kinds.find(k=>k.kind===kind),now=p.state==='running'&&p.phase===kind;
   // What is left of the last kinds is counted when a run ends; while one works, only its own note knows.
   const waits=(p.state==='running'&&own&&LONG.includes(kind)?own.waits:w[counted]>0||!!own?.waits)||kind==='reading'&&early;
   // Without its download, search by meaning is nothing a person waits for.
   if(!waits&&!own&&!now||kind==='vectors'&&!data.meaningReady)return [];
   const failed=!!own?.stopped,lacks=waits&&(kind==='recognition'?!!data.readerWait||!!data.languageWait?.missing?.length:!failed&&own?.able===false&&kind!=='reading');
   const time=data.rebuilding?null:timeOf(own?.ready,before?.find(k=>k.kind===kind)?.time);
   const state=!waits&&!now&&!early?'ready':lacks?'lacks':p.still?'later':time?'timed':now?'now':'later';
   return [{kind,name,state,now,failed,time,left:!!own?.waits,able:own?.able!==false,open:!!own?.waits&&!lacks&&!failed,share:kind==='reading'&&now?p.share:null,
    words:{ready:t('ready'),lacks:t('needs a download'),later:t('later'),now:t('now'),timed:time?.within}[state]}];
  });
 }
 // The run gives no time where it can't be known. It only gets its words here, as rough as the measure, and they change
 // only when the time is clearly another, not back and forth at an edge.
 const timeOf=(time,was)=>time==null?null:was&&Math.abs(time-was.time)<was.time*.15?was:{time,...words(time)};
 // Until all that is known to be left is ready. Nothing where a part of it has no time.
 function all(kinds){
  const left=kinds.filter(k=>k.left);
  return left.length&&left.every(k=>k.time)?left.reduce((a,b)=>b.time.time>a.time.time?b:a).time:null;
 }
 // Where a folder just added stands: looked through, in the order of their names, or not yet its turn. Then its files are read.
 function folder(f,data){
  if(!data.busy||data.rebuilding||data.work==='paused')return '';
  if(f.look==='complete'&&!f.last&&data.files?.waiting?.reading>0)return t('Being read');
  if(!fresh(f))return '';
  const next=data.folders.find(x=>x.look==='incomplete'&&fresh(x))||data.folders.filter(fresh).sort((a,b)=>a.name<b.name?-1:1)[0];
  return !data.pending&&(data.run?.work||'walking')==='walking'&&next?.folder===f.folder?t('Looking through it'):t('Waits its turn');
 }
 return {of,folder,all,words,kinds:data=>data?.kinds||kindsOf(data)};
})();
