'use strict';
// How far the reading is: the facts of a state put together once, with the few words for them. The ring, the settings,
// the page without results and the help take them from here and only draw. Owner: settings, start page, notices, help.
//
// Only reading has a true total, the files listed. Of scans and of meaning there is what is left, and scans are only
// found while files are read, so a share of them would jump back. What is left of pictures and recordings is counted
// when a check ends: while one looks or listens there is no number. A state never gets a number it doesn't hold.
const Progress=(()=>{
 const NAMES={walking:t('Checking folders'),reading:t('Reading files'),recognition:t('Reading scans and photos'),vectors:t('Preparing search by meaning'),looks:t('Looking at pictures'),listening:t('Listening to recordings'),removing:t('Updating folders')};
 const LONG=['looks','listening'];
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
  const state=paused?'paused':running?'running':waits||w.recognition>0||w.looks>0||w.sounds>0||data?.canContinueRebuild?'waiting':'finished';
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
  const name=paused?t('Reading is paused'):running?again||NAMES[phase]||NAMES.walking:
   data?.schedule!=='yes'&&data?.chain==='mains'?t('Waits for power'):data?.schedule!=='yes'&&data?.chain==='reading'?t('Reading goes on soon'):
   listed!=null?many(listed,'{n} file','{n} files'):t('No files listed yet');
  const alone=total!==null?t('{done} of {all} files',{done:num(done),all:num(total)}):found!==null?many(found,'{n} file so far','{n} files so far'):
   left===null?state==='waiting'&&data.readerWait&&w.recognition>0?many(w.recognition,'{n} scan can’t be read yet','{n} scans can’t be read yet'):'':phase==='recognition'?many(left,'{n} scan left','{n} scans left'):phase==='vectors'?t('Meaning: {n} left',{n:num(left)}):many(left,'{n} file left','{n} files left');
  const count=!alone||!running?alone:total!==null?t('{done} of {all}',{done:num(done),all:num(total)}):found!==null?alone:t('{n} left',{n:num(left)});
  // What stands beside the ring: the number, or what goes on for long without one. A short check of known folders says nothing.
  const said=running?alone||(again||LONG.includes(phase)||phase==='walking'&&added?name:''):
   state==='waiting'&&data.chain==='mains'&&data.schedule!=='yes'?name:paused||data?.chain==='reading'?alone:'';
  // alive: work that takes its time goes on just now, so the sign for it moves. The short check of known folders doesn't show.
  return {state,alive:running&&!!said,phase,done,total,left,found,share:total?done/total:null,listed,read:listed===null?null:listed-(w.reading||0),waiting:w,
   unread:Object.values(files.failed||{}).reduce((a,b)=>a+b,0),name,count,alone,said,rest:rest(data||{},w,running?phase:'')};
 }
 // All that is left, by kind, as sentences. What is left of pictures and recordings is old while they are worked on.
 function rest(data,w,phase){
  if(data.rebuilding)return [];
  return [w.reading>0&&many(w.reading,'{n} file still to read','{n} files still to read'),
   w.recognition>0&&(readerWaitWords(data,w.recognition)||languageWaitWords(data,w.recognition)||many(w.recognition,'{n} scan or photo still to read','{n} scans and photos still to read')),
   data.meaningReady&&w.vectors>0&&many(w.vectors,'{n} file still to prepare for search by meaning','{n} files still to prepare for search by meaning'),
   w.looks>0&&phase!=='looks'&&many(w.looks,'{n} picture still to look at','{n} pictures still to look at'),w.sounds>0&&phase!=='listening'&&many(w.sounds,'{n} recording still to hear','{n} recordings still to hear')].filter(Boolean);
 }
 // While the same work goes on over the same files, what is left only gets less: a file changed meanwhile is counted
 // again with the next work, and the number a person watches doesn't jump back.
 const same=(a,b)=>!!a&&a.phase===b.phase&&a.listed===b.listed&&a.revision===b.revision;
 const least=(data,phase,n)=>same(data.least,{phase,listed:data.files.listed,revision:data.revision})?Math.min(data.least.left,n):n;
 hear('state:first',(data,before)=>{
  data.least=null;if(!data.busy)return;
  const {phase,left}=of(data);if(left===null)return;
  const now={phase,listed:data.files.listed,revision:data.revision,left};
  data.least=same(before?.least,now)?{...now,left:Math.min(before.least.left,left)}:now;
 });
 // Where a folder just added stands: looked through, in the order of their names, or not yet its turn. Then its files are read.
 function folder(f,data){
  if(!data.busy||data.rebuilding||data.work==='paused')return '';
  if(f.look==='complete'&&!f.last&&data.files?.waiting?.reading>0)return t('Being read');
  if(!fresh(f))return '';
  const next=data.folders.find(x=>x.look==='incomplete'&&fresh(x))||data.folders.filter(fresh).sort((a,b)=>a.name<b.name?-1:1)[0];
  return !data.pending&&(data.run?.work||'walking')==='walking'&&next?.folder===f.folder?t('Looking through it'):t('Waits its turn');
 }
 return {of,folder};
})();
