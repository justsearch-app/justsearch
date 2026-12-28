'use strict';
// What stands in the place of the results when there are none: what was found out, and the one act that helps.
function empty(title,details,actions=[],more=null,rest=null){
 const box=make('section','none');
 box.append(make('h1','',title));
 // Which files were read only in part (rest) can come a moment later, into its place.
 if(details||rest!=null){const p=make('p','',details);if(rest!=null)p.append(details?' ':'',make('span','partlyRead',rest));p.hidden=!details&&!rest;box.append(p)}
 if(more)box.append(more);
 if(actions.length){const bar=make('div','bar');bar.append(...actions);box.append(bar)}
 results.replaceChildren(box);
}
function focusedEmptyAction(){
 const f=document.activeElement;
 return f?.tagName==='BUTTON'&&results.contains(f)?f.textContent:null;
}
function restoreEmptyAction(label){
 if(label)([...results.querySelectorAll('button')].find(b=>!b.hidden&&!b.disabled&&b.textContent===label)||input).focus({preventScroll:true});
}
function waitingPageCheck(data){
 const check=button(t('Check folders now'),()=>{
    if(!available())return;
    sent=true;input.focus({preventScroll:true});check.sync();send({kind:'refresh'});
 });
 let sent=false;
 const available=()=>!sent&&list.data===data&&!list.dirty&&!list.asking&&!list.waiting&&
    status?.last?.completedLight===true&&status.work==='on'&&!status.busy&&!status.pending&&
    status.chosen&&status.index?.found==='ok'&&status.folders?.length>0&&status.files?.waiting?.recognition>0;
 check.classList.add('waitingPageCheck');
 check.sync=()=>{
    check.hidden=!available();
    if(check.hidden&&document.activeElement===check)input.focus({preventScroll:true});
 };
 explainOn(check,t('Also reads the scans that wait, if they can be read on this computer.'));
 check.sync();return check;
}
// What was saved a moment ago is not known yet: the window looks at the folders only now and then.
function newFilesCheck(){
 const check=button(t('Check for new files'),()=>{if(status?.busy)return;check.disabled=true;input.focus({preventScroll:true});send({kind:'refresh'})});
 return check;
}
hear('state:page',()=>results.querySelector('.waitingPageCheck')?.sync());
// What the index this answer comes from has not read yet, or could not.
function unreadOf(coverage,{files=true,lost=true}={}){
 if(coverage?.exact!==true)return [];
 const {waiting=0,recognition:{waiting:pages=0,failed=0}={}}=coverage,gaps=[];
 if(files&&waiting)gaps.push(many(waiting,'{n} file isn’t read yet','{n} files aren’t read yet'));
 if(pages)gaps.push(many(pages,'{n} page of scans and photos isn’t read yet','{n} pages of scans and photos aren’t read yet'));
 if(failed&&lost)gaps.push(many(failed,'{n} page couldn’t be read','{n} pages couldn’t be read'));
 return gaps;
}
function missing(){
 if(Guide.here()&&!list.error){const words=input.value;
  empty(t('Nothing found in “How it works”'),t('Only the example files are searched here.'),status?.folders.length?[button(t('Search your own files'),()=>Guide.leave(words),'primary')]:[]);return}
 const retry=button(t('Try again'),()=>ask(true),'primary');
 const folders=button(t('Settings'),showPanel);
 if(list.error){empty(t('Search couldn’t finish'),list.error,[retry,folders]);return}
 if(!list.data) {
    empty(status.busy?t('Your files are being read'):t('No files read yet'),
      status.busy?t('The first results appear here as soon as they’re ready.'):underWay(status)||t('Check your folders in Settings.'),
      [folders]);return;
 }
 const unsettled=status.busy||status.last?.reason==='died'||status.last?.reason==='failed'||status.notice||status.folders.some(f=>f.look!=='complete'&&f.look!=='left-out');
 const incomplete=status.pending||unsettled;
 const inside=list.data.withheld;
 // A filter that hides everything is the first thing to know, and to take off.
 const narrow=inside?null:deskClues.narrowed(list.route==='names');
 // Coverage comes from this search's pinned index, not from a newer status
 // poll. It describes the whole library, never the missing words or a filter.
 const coverage=list.data.content?.not_covered;
 // A changed settings revision is not evidence that a known folder was missed.
 const settingsOnly=status.pending&&!unsettled&&status.folders.some(f=>f.look==='complete')&&
   coverage?.exact===true&&!coverage.folders_incomplete&&!coverage.folders_not_seen;
 const scans=list.route!=='names'&&coverage?.exact===true?coverage.recognition:null;
 const waiting=scans?.waiting||0, failed=scans?.failed||0;
 // While a run goes on or is due, how much is left is said there.
 const unread=list.route!=='names'&&!inside&&!incomplete&&coverage?.exact===true?coverage.waiting||0:0;
 const partial=waiting>0||failed>0||unread>0;
 const rest=partlyRead(list.data);
 const title=inside?t('Nothing found in the folders still chosen'):partial?t('Nothing found in what was read so far'):incomplete?t('Nothing found yet'):list.route==='names'?t('No file or folder of that name'):t('Nothing found');
 const gaps=list.route==='names'?[]:unreadOf(coverage,{files:unread>0});
 // An unchanged question already found no names here. Sending the person
 // to Names would also stop their *next* clue from finding words inside a file.
 const editWords=list.route==='files'&&!inside&&!incomplete&&!partial&&!list.more&&
    list.data.names_searched===true&&list.data.name_matches===0;
 // No second search while typing. The saved answer supplies only the
 // unwrapped question, using the same phrase grammar as the matcher.
 const data=list.data;
 const unquote=list.route==='files'&&!inside&&!incomplete&&!partial&&!list.more&&!list.dirty&&!clueTrial&&
   coverage?.exact===true&&!coverage.folders_incomplete&&!coverage.folders_not_seen&&!data.content?.question_cut&&
   data.names_searched===false&&data.withoutQuotes;
 // Every name and every word read was looked through: that is the reason. Little words are held by many and say nothing.
 const asked=[...new Set(wordsIn(list.question).filter(w=>!list.little?.has(w.toLocaleLowerCase())))];
 const none=!asked.length?t('Try fewer or other words.'):asked.length===1&&asked[0].length<41?t('No file read here has “{word}”.',{word:asked[0]}):t('No file read here has any of these words.');
 const hint=inside?t('Your folder choices changed. Check your folders to search all of them.'):
   partial?[many(unread+waiting+failed,'{gaps}, so its words can’t be found yet.','{gaps}, so their words can’t be found yet.',{gaps:gaps.reduce((a,b)=>t('{a} and {b}',{a,b}))}),incomplete&&underWay(status)].filter(Boolean).join(' '):
   incomplete?(settingsOnly?t('Your settings changed since the last check.'):t('Some folders haven’t been checked yet.'))+' '+(underWay(status)||(status.work==='paused'?t('It goes on once you resume reading.'):status.pending?t('Choose Check now in Settings.'):'')):
   list.route!=='files'?t('The words inside files were not searched.'):unquote?t('Without the quotes, the words can stand apart.'):list.data.names_searched===false?t('Try part of a file or folder name.'):
   editWords?none:t('Try fewer or other words, a file name or a folder.');
 if(narrow){
   const out=button(narrow.out,()=>{if(list.data!==data||list.asking||list.waiting)return;input.focus({preventScroll:true});deskClues.widen()},'primary');
   const looks=list.route==='files'&&deskClues.applied().kind==='pictures'?picturesOnEmpty():null;
   empty(narrow.title,[narrow.why,partial||incomplete?hint:''].filter(Boolean).join(' '),[...(list.more?[button(t('Show more'),more)]:[]),out,...looks?[looks.get]:[]],looks?.text,rest);return;
 }
 let waits=null;const actions=list.route!=='files'?[button(t('Search inside files too'),()=>setRoute('files'),'primary')]:
   unquote?[button(t('Search without quotes'),()=>{
      if(list.data!==data||list.dirty||list.asking||list.waiting||clueTrial||input.value.trimStart()!==list.question)return;
      tryAlternateClue({text:unquote,from:input.selectionStart,to:input.selectionEnd});
   },'primary'),button(t('Search names only'),()=>setRoute('names'))]:
   editWords?[]:[button(t('Search names only'),()=>setRoute('names'),'primary')];
 if(waiting>0&&!inside&&list.route==='files')actions.push(waitingPageCheck(data));
 else if(!inside&&!incomplete&&!list.more&&status.work==='on')actions.push(newFilesCheck());
 // What isn't read yet may hold it: the search asks again by itself then.
 if(list.route==='files'&&!inside&&unreadOf(coverage,{lost:false}).length&&(coverage.waiting>0||!readerMissing(status))){for(const b of actions)b.classList.remove('primary');waits=Waiting.onPage({files:coverage.waiting>0,pages:waiting>0});actions.unshift(waits.act)}
 if(list.more)actions.unshift(button(t('Show more'),more,'primary'));
 // Only once reading has finished: until then the page says that reading goes on, and the line above how much is left.
 const meaning=list.route==='files'&&!inside&&!incomplete&&!list.more&&!unquote?meaningOnEmpty(data):null;
 if(meaning?.text)for(const b of actions)b.classList.remove('primary');
 if(meaning)actions.splice(meaning.text?0:actions.length,0,...meaning.actions);
 // Settings help only where a folder or the reading is the reason.
 // With nothing left to read or to take off, only the person knows what is missing. A page
 // that can’t be read may stay so for good, and is no reason to keep quiet.
 const known=inside||incomplete||waiting>0;
 empty(title,waits?.wished?'':hint,[...actions,...(known||partial?[folders]:[]),...(known?[]:[expectedButton()])],meaning?.text||waits?.line,waits?.wished?null:rest);
}
