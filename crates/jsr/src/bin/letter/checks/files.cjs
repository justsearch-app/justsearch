// Files that are open: in their frames, beside each other, passages of them, back and forward.
// Owner: open files and comparing. TZ=Europe/Berlin node --test crates/jsr/src/bin/letter/checks/files.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const shipped=require('./shipped.cjs'),{p}=shipped;
// Fault injection mutates the test copy in memory, never the shipped asset: before, after, and the file.
const plants={
 'close-forgets-the-results':["if(back)Layout.seek(true);","",'look/files.js'],
 'ground-opens-the-results':["const back=!ground&&S.found","const back=S.found",'look/files.js'],
 'unshown-without-a-word':["...Item.STATES.never,firstOf(f)","'','',firstOf(f)",'look/files.js'],
 'same-name-opened-without-its-folder':["...(!mail&&sameName(row)?{apart:folderTail(row)}:{}),","",'look/layout.js'],
 'file-under-the-results':["Steps.touch();S.turn++;Layout.fold();\n  const had","Steps.touch();S.turn++;\n  const had",'look/files.js'],
 'open-file-without-its-path':["if(f.full)n.dataset.tip=f.full;","",'look/files.js'],
 'unshown-kind-not-opened':["function large(row){\n","function large(row){\n  if(!FileView.shows(row.kind))return false;\n",'look/layout.js'],
 'file-size-forgotten':["wide:file.w","wide:null",'look/places.js'],
 'file-too-narrow':["w=Math.round(clamp(w,Math.min(LEAST,W-2*GAP),W-2*GAP));","w=Math.round(Math.min(w,W-2*GAP));",'look/places.js'],
 'whole-window-carried':["()=>S.shown.length<2&&!Layout.wide()","()=>true",'look/files.js'],
 'file-moves-when-kept':["if(!all.length)lone=!Surface.any()","lone=!Surface.any()",'look/layout.js'],
 'bar-words-over-each-other':["if(innerWidth-r.l-r.r>=520&&over())","if(false)",'look/layout.js'],
 'chosen-words-over-each-other':["if(acts.scrollWidth<=acts.clientWidth)break;n.hidden=true","break",'look/layout.js'],
 'chosen-bar-stays-short':["for(const n of spare)n.hidden=false;","",'look/layout.js'],
 'space-bar-unmeasured-after-choosing':["if(was!==stood())host.slim?.();return","return",'workspace.js'],
 'larger-type-not-measured':["Surface.retype();Layout.sheets()","Surface.retype()",'look/choices.js'],
 'covered-cards-play-on':["if(r.covered)FileView.hush?.();","",'look/layout.js'],
 'covered-cards-in-reach':["$('canvasGround').inert=r.covered","$('canvasGround').inert=false",'look/layout.js'],
 'properties-of-a-later-search':["Properties.open(row,()=>list.rows.includes(row))","Properties.open(row)",'look/menu.js'],
 'properties-offered-always':["['docx','mail'].includes(row.kind)","['docx','mail','xlsx'].includes(row.kind)",'look/properties.js'],
 'other-file-begins-at-itself':["if(list.holdNext.always)passOver();","",'look/files.js'],
 'other-file-left-unfolded':[" Opened.close(true);select(at);\n"," select(at);\n",'look/files.js'],
 'other-file-found-first':["ranked.find(r=>!isHeld(r))||","",'look/results.js'],
 'mail-held-as-its-mailbox':["identityOf(row)===identityOf(list.held)","same(row,list.held)",'look/results.js'],
 'mail-compared-as-its-mailbox':["words:[],mail,come:","words:[],come:",'look/files.js'],
 'mail-held-without-its-name':["foundMail(row)?mailSubject(row):row.file.name","row.file.name",'look/results.js'],
 'mail-card-held-as-its-mailbox':["it.mail?[{mail:it.mail}]:[]","[]",'look/files.js'],
 'flight-page-seen-twice':['own?Travel.boxOf(own):Move','false?0:Move','look/flight.js'],
 'flight-page-over-another':["real&&!own?'hidden':''","''",'look/flight.js'],
 'flight-page-not-as-a-page':["Move.mixBox(from,guess(),p)","from",'look/flight.js'],
 'flight-stops-for-pages':["heard(data.kind,data);return","if(!Travel.any())heard(data.kind,data);return",'letter.js'],
};
const {scene,Node,tipOf,homeSpace,keptFile,paperRow,NONE,laid}=require('./scene.cjs')(plants);
const spacePlants={
 'space-leaving-on-pointing':["words+(f.state==='left-out'&&f.space!=null?'. '+(f.marked?t('It leaves the Space when JustSearch closes, with its drawings.'):t('It leaves the Space when JustSearch closes.')):''),more,","words,more+' It leaves the Space when JustSearch closes.',",'look/files.js'],
 'copied-texts-as-files':["files=count-mails-passages","files=count",'look/space.js'],
 'copied-missing-unsaid':["capital(t('{what} copied',{what}))]:[]),...left(rest)]","capital(t('{what} copied',{what}))]:[])]",'look/space.js'],
 'copy-files-beside-a-passage-as-names':["passages=list=>list.every(","passages=list=>list.some(",'look/space.js'],
 'copy-loses-one-unsaid':["...Object.entries(lost).map(","...[].map(",'look/space.js'],
 'copy-by-the-cards-alone':["Surface.picked().length?Surface.picked():card?[card]:[]","card?[card]:[]",'look/space.js'],
 'file-keys-only-on-results':["else if(run){if(!e.repeat)run()}","",'look/space.js'],
 'find-from-the-head-means-the-search':["...(read?['find']:[])","",'look/space.js'],
 'copy-needs-a-choice':["Surface.picked().length?Surface.picked():card?[card]:[]","Surface.picked()",'look/space.js'],
 'mail-step-by-its-line':["mail=view&&x.v?.which?.()","mail=null",'look/files.js'],
 'mail-in-a-kept-place':["const {mail,...view}=state;x.view=view","x.view=state",'look/files.js'],
 'space-side-names-cut':["S.host.keepEnd?.(n,name);","",'look/files.js'],
 'space-passing-stays':["f.space!=null||S.shown.includes(handle)||Steps.holds(handle)","true",'look/files.js'],
 'space-keep-reopens':["  if(f.pane)dressHead(f);\n  paint();if(S.shown[0]===f.handle)Steps.note();","  if(f.pane){closeView(f);dress(f)}\n  paint();if(S.shown[0]===f.handle)Steps.note();",'look/space.js'],
 'space-page-forgotten':["f.view=view||data.view||null;","f.view=view||null;",'look/space.js'],
 'space-shows-closed':["if(open(f)&&(f.again||!f.triedAt||f.v))","if(!open(f))Flight.arrive(f);if((open(f)||f.state==='waiting')&&(f.again||!f.triedAt||f.v))",'look/files.js'],
 'space-old-contents-stay':["if(open(f)&&f.v&&before!==f.state&&f.state==='changed')closeView(f);","",'look/space.js'],
 'space-keeps-the-old-reading':["else if(f.read!==f.drawn){f.drawn=f.read;f.v.renew()}","",'look/files.js'],
 'space-renews-without-need':["f.drawn=f.read;f.v.renew()","f.v.renew()",'look/files.js'],
 'space-tries-for-ever':["f.again=again;if(again)f.triedAt=now;","f.again=true;",'look/files.js'],
 'space-open-file-forgotten':['if(back)again(back);','','look/space.js'],
 'space-again-takes-the-keyboard':["if(!again)files.get","files.get",'look/files.js'],
 'space-late-answer':["if(wish.turn!==S.turn){","if(false){",'look/space.js'],
 'space-same-names':["group.length<2||!f.name?'':","true?'':",'look/item.js'],
 'space-same-folder-names':["told?parts[0]","true?parts[0]",'look/item.js'],
 'card-without-its-path':["...(f.full?{path:","...(false?{path:",'look/files.js'],
 'card-without-its-properties':["there&&!f.excerpt&&Properties.has(info)","false",'look/files.js'],
 'card-compares-with-itself':["x!==f&&x.identity!==f.identity&&open(x)","x!==f&&open(x)",'look/files.js'],
 'space-back-at-start':["if(state){const {mail,...view}=state;x.view=view}","x.view={v:1,form:'pages',page:1,top:0,zoom:0}",'look/files.js'],
 'space-stands-early':["if(S.shown.length===1&&S.shown[0]===f.handle)Space.onstand","if(true)Space.onstand",'look/files.js'],
 'space-waits-for-a-lost-file':["lastRead(f,note);Flight.arrive(f);","lastRead(f,note);",'look/files.js'],
 'space-waits-for-a-kind-without-view':["f.body.replaceChildren(otherNote(f));Flight.arrive(f);return}","f.body.replaceChildren(otherNote(f));return}",'look/files.js'],
 'head-without-its-folder':["if(way){const said","if(way&&way.id!=='folder'){const said",'look/files.js'],
 'card-without-its-subject':["kept?.subject?'subject':","false?'subject':",'look/item.js'],
 'mail-without-subject-to-its-folder':["if(kept?.mail&&!kept.subject)return null;","",'look/item.js'],
 'space-viewer-not-told-which-file':["identity:f.identity,name:f.name,kind:f.type,plays","name:f.name,kind:f.type,plays",'look/files.js'],
 'space-saved-text-unsaid':["note.append(said);","",'look/files.js'],
 'space-lost-mail-is-another':["mail:f.mail?.print,...placeOf(f),level:'live',left:true","...placeOf(f),level:'live',left:true",'look/files.js'],
 'space-saved-text-asked-as-the-file':[",level:'live',left:true}",",level:'live'}",'look/files.js'],
 'space-lost-file-offers-keep':["is||!Item.lost({now:now.state})?[['keep',keep]]:[]","[['keep',keep]]",'look/files.js'],
 'space-saved-text-of-any-file':["['gone','away'].includes(f.state)","['gone','away','waiting'].includes(f.state)",'look/files.js'],
 'space-saved-text-left-behind':["f.saved?.close();f.saved=null","",'look/files.js'],
 'space-waits-for-a-refused-file':["f.body.addEventListener('refused',()=>Flight.arrive(f));","",'look/files.js'],
 'space-other-kind-opened':["if(!FileView.shows(f.type)&&!f.plays)","if(!FileView.shows(f.type)&&!f.plays)Flight.arrive(f);if(false)",'look/files.js'],
 'space-beside-no-step':["present([f.handle,other.handle]);settle();","present([f.handle,other.handle]);files.get(S.shown[side])?.v?.focus();",'look/files.js'],
 'marks-of-an-old-search':["toggle('fvUnasked',!f.words?.passage&&f.asked!==wish())","toggle('fvUnasked',false)",'look/files.js'],
 'passage-mark-goes':["!f.words?.passage&&f.asked","f.asked",'look/files.js'],
 'unlike-files-offered-first':[".sort((a,b)=>b[0]-a[0])","",'look/files.js'],
 'keyboard-in-the-other-of-two':["files.get(S.shown[side])?.v?.focus();changed()","files.get(S.shown[0])?.v?.focus();changed()",'look/files.js'],
 'escape-closes-the-other-of-two':["||S.shown[side]);","||S.shown[0]);",'look/files.js'],
 'folder-lost-when-opened':["more=told.more||f.apart;","more=told.more;",'look/files.js'],
 'no-find-in-the-menu':["['find',t('Find in this file')],","",'look/item.js'],
 'keyboard-lost-when-opened-anew':["if(f.keys&&document.activeElement===document.body)f.v?.focus();","",'look/files.js'],
 'keyboard-taken-when-opened-anew':["if(f.keys&&document.activeElement===document.body)","if(f.keys)",'look/files.js'],
 'compared-one-by-one':["f.handle!==S.passing)pass(f.handle)};","f.handle!==S.passing)present([f.handle])};",'look/files.js'],
 'compared-from-the-start':["Layout.fold();first=true;","Layout.fold();",'look/files.js'],
 'compared-anew-each-time':["{a,b});first=false;","{a,b});",'look/files.js'],
 'cards-never-compared':["two.length===2&&two.every(","false&&two.every(",'look/files.js'],
 'gone-card-compared':["f&&!f.excerpt&&open(f)&&","f&&!f.excerpt&&",'look/files.js'],
 'left-one-unseen':["else files.get(S.shown[0])?.pane.classList.remove('behind');","",'look/files.js'],
 'pair-outlives-its-file':["if(f.v&&(pair?.a===f.v||pair?.b===f.v))unpair();","",'look/files.js'],
 'left-one-is-nobodys':["if(left.space==null)pass(left.handle);else ","",'look/files.js'],
 'second-one-never-given-back':["shut(f);soon(()=>release(h));","shut(f);",'look/files.js'],
 'space-passage-is-a-second-file':["new Map([...Item.names(kept(space).filter(f=>f.excerpt)),...Item.names(whole(space))])","Item.names(kept(space))",'look/space.js'],
 'found-words-stay-unseen':["if(f.pane)dressHead(f)});FileView.relight?.();","if(f.pane)dressHead(f)});",'look/files.js'],
 'both-seen-without-room':["toggle('behind',lies&&i!==side)","toggle('behind',false)",'look/files.js'],
 'line-stays-behind':["...(lies&&own===side&&pair?[pair.element]:[]),","",'look/files.js'],
 'wider-window-unnoticed':["window.addEventListener('resize',()=>{if(","window.addEventListener('resize',()=>{if(false&&",'look/files.js'],
 'nothing-to-pick-from':["if(!all.length)return search();","if(!all.length)return;",'look/files.js'],
 'space-keeper-unsaid':["{note:S.host.keeper?.({...f,name:now.name,mail:now.mail})?.words}","{}",'look/files.js'],
 'space-pane-keeps-name':["f.pane.setAttribute('aria-label',called);","f.pane.attrs['aria-label']||f.pane.setAttribute('aria-label',called);",'look/files.js'],
 'space-menu-keeps-name':["if(f.state==='left-out'&&before!==f.state)Menu.close();","",'look/space.js'],
 'space-left-out-named':["if(data.state==='left-out')f.identity=f.name=f.parent=f.full=f.passage=null;","",'look/space.js'],
 'space-escape-dead':["e.stopPropagation();if(!leave())S.host.field?.()}","e.stopPropagation()}",'look/space.js'],
 'space-escape-in-the-page':["leave:()=>step(f),\n  });\n }\n function lostNote","leave(){closeFile(f);refocus()},\n  });\n }\n function lostNote",'look/files.js'],
 'space-escape-twice':["if(e.key!=='Escape'||e.defaultPrevented)return;","if(e.key!=='Escape')return;",'look/space.js'],
 'page-of-a-word-file':["f.type==='pdf'?{page}:","/pdf|docx/u.test(f.type)?{page}:",'look/files.js'],
 'space-card-not-found-again':["!Surface.focus(own.handle)","true",'look/files.js'],
 'space-list-stays-open':["Steps.touch();S.turn++;\n  Layout.fold();present([handle]);settle();","Steps.touch();S.turn++;\n  present([handle]);settle();",'look/files.js'],
 'space-view-not-beside':["Surface.beside(S.shown[0]??null);","",'look/files.js'],
 'space-passage-not-found-again':["all.find(o=>o.handle===S.came&&o.identity===f.identity)||","",'look/files.js'],
 'passage-cut-in-a-word':["p.words+=tail;","",'look/passages.js'],
 'passage-lines-of-the-page':[".replace(/([^\\n.!?:])\\n(?=[\\p{Ll}\\p{N}(])/gu,'$1 ')","",'look/passages.js'],
 'passage-tab-refused':["const clean=s=>String(s||'').replace(/[^\\P{Cc}\\n]/gu,' ')","const clean=s=>String(s||'')",'look/passages.js'],
 'passage-too-long-unsaid':["if(it.long){","if(false){",'look/passages.js'],
 'space-passage-unmarked':["words.passage=f.passage.words;","",'look/files.js'],
 'space-passage-from-the-start':["at:{page:page||null,","at:{page:null,",'look/files.js'],
 'space-quote-without-source':["t('“{words}” ({file}, page {page})',{words:f.passage.words,file:f.name,","t('“{words}” ({file}, page {page})',{words:f.passage.words,file:'',",'look/space.js'],
};
const {desk,tick,kept,words}=require('./desk.cjs')(spacePlants);
test('chosen mail shows bounded complete scan labels instead of guessing attachments',()=>{
 const s=scene(),parts=s.run(`(()=>{
   const yes=make('div'),no=make('div');
   appendScanLabels(yes,{total:5,first:[['Étage chart.pdf',2],['Notice shelf.pdf',1],[null,7]]});
   appendScanLabels(no,null);
   return [yes.textContent,no.textContent,yes.querySelectorAll('button').length];
 })()`);
 assert.match(parts[0],/Étage chart.pdf, 2 pages/);
 assert.match(parts[0],/Notice shelf.pdf, 1 page/);
 assert.match(parts[0],/Label too long to display, 7 pages/);
 assert.match(parts[0],/first 3 of 5[.]/);
 assert.match(parts[1],/No scans are listed in this mail.*can have other attachments/);
 assert.equal(parts[2],0);
});
test('what a Word file or a mail says about itself is asked for in its menu and shown over the window',()=>{
 const s=scene(),body=s.run('document').body=new Node('div'),doc=s.run('document'),plain=doc.createElement;
 doc.createElement=n=>Object.assign(plain(n),n==='dialog'?{showModal(){this.open=true},close(){this.open=false;for(const f of this.handlers.close||[])f()}}:{});
 doc.removeEventListener=()=>{};s.window.removeEventListener=()=>{};
 s.ask('hamburg');s.answer([s.row('/h/Plan.docx',{kind:'docx'}),s.row('/h/Rent.eml',{kind:'mail'}),s.row('/h/Costs.xlsx',{kind:'xlsx'})]);
 const menu=i=>{s.run('RowMenu.close(false);select('+i+')');s.key('F10',{shiftKey:true});return body.querySelector('.rowMenu').querySelectorAll('button')};
 const offered=i=>menu(i).find(b=>b.attrs['aria-label']==='File properties'),sheet=()=>body.querySelector('.propertyInspector');
 const come=(i,more)=>{offered(i).click();const {id,ticket}=s.sent.findLast(m=>m.kind==='read').job;return ()=>s.window.letter({kind:'reading',id,ticket,body:{text:'',from:1,to:1,total:1,byte:0,...more}})};
 assert.equal(offered(2),undefined,'nothing is known of a sheet');
 come(0,{creator_property:{value:'Ilse Brandt'}})();
 assert.match(sheet().textContent,/Author saved in the file/);assert.ok(sheet().querySelectorAll('textarea').some(t=>t.value==='Ilse Brandt'));
 assert.doesNotMatch(s.els.results.textContent,/Ilse Brandt/,'never on the row');
 sheet().querySelectorAll('button').find(b=>b.textContent==='Close').click();assert.equal(sheet(),null);
 come(1,{from_property:{value:'Jonas <j@example.invalid>'},subject_property:{value:'Rent'},scan_labels:{total:1,first:[['Lease.pdf',2]]}})();
 assert.deepEqual(sheet().querySelectorAll('textarea').map(t=>t.value),['Jonas <j@example.invalid>','Rent']);assert.match(sheet().textContent,/Lease.pdf, 2 pages/);
 sheet().querySelectorAll('button').find(b=>b.textContent==='Close').click();
 const late=come(0,{creator_property:{value:'Ilse Brandt'}});s.ask('bremen');s.answer([s.row('/h/Other.txt')]);late();
 assert.equal(sheet(),null,'another search came meanwhile');
});
test('a result opened in the Space takes its folder along where another has its name',()=>{
 const s=laid();s.ask('plan');s.answer([s.row('/h/North/Plan.pdf'),s.row('/h/South/Plan.pdf'),s.row('/h/South/Rent.pdf')]);
 assert.deepEqual(s.run('list.rows.map(r=>Layout.wish(r).apart||"").join()'),'North,South,');
});
test('a file nobody can show, a video among them, opens in the Space like any other and says so there',()=>{
 for(const [name,opens,offered,said] of [['boat.exe',false,'Show folder','Can’t be shown here'],['harbour.mp4',true,'Open original','Can’t be shown here']]){
  const s=laid();s.ask('hafen');s.answer([s.row('/h/'+name,{kind:'unread-kind',outcome:'unread-kind',found_by:'name'})]);
  const before=s.sent.length;s.run('inspect(current())');const asked=s.sent.slice(before);
  assert.equal(asked.some(m=>m.kind==='read'),false);
  const show=asked.find(m=>m.kind==='space'&&m.action.op==='show');assert.ok(show,name);
  s.window.letter({kind:'space',id:show.action.id,file:{...keptFile(s.run('current().file.identity')),name,full:'/h/'+name,handle:'s:9',type:'unread-kind',canOpen:opens,space:null,spot:null}});
  const pane=s.els.spaceBody.children[0],lost=pane.querySelector('.spaceOther');assert.ok(lost,name+' says it');
  assert.ok(lost.textContent.startsWith(said),lost.textContent);assert.ok(lost.querySelectorAll('button').some(b=>b.textContent===offered),offered);
 }
});
test('opening a file folds the results, and closing it leads back to them; a card goes back to its card',()=>{
 const s=laid();s.ask('hafen');s.answer([paperRow(s,'A.pdf')]);s.run('inspect(current())');assert.equal(s.c.contains('open'),false);
 s.window.letter({kind:'space',id:s.sent.findLast(m=>m.kind==='space'&&m.action.op==='show').action.id,file:{...keptFile(s.run('current().file.identity')),handle:'s:9',space:null,spot:null}});
 assert.equal(s.els.spaceBody.children.length,1);s.run('Space.closePassing()');assert.deepEqual([s.els.spaceBody.children.length,s.c.contains('open')],[0,true]);
 // The ground was pressed for what lies on it.
 const again=()=>{s.run('inspect(current())');const show=s.sent.findLast(m=>m.kind==='space'&&m.action.op==='show').action;s.window.letter({kind:'space',id:show.id,file:{...keptFile(s.run('current().file.identity')),handle:'s:'+(20+show.id),space:null,spot:null}})};
 again();assert.equal(s.els.spaceBody.children.length,1);s.run('Files.leaveOne()');assert.deepEqual([s.els.spaceBody.children.length,s.c.contains('open')],[0,false]);
 s.run("Space.openFile('s:1')");s.run('Files.leave()');assert.deepEqual([s.els.spaceBody.children.length,s.c.contains('open')],[0,false],'opened from its card');
});
test('an open file is carried by its head and pulled larger at its edges; its place is kept, a step to the whole window changes none of it',()=>{
 const s=laid({wide:1500});s.run("Space.openFile('s:1')");const pane=s.els.spaceBody.children[0],[head]=pane.children,edge=c=>pane.children.find(n=>n.classList.contains(c)),was=s.pane();
 assert.equal(was.x+was.w,1488,'beside the cards');
 s.pull(head,[900,40],[700,40]);assert.equal(s.pane().x,was.x-200);
 const now=s.pane();s.pull(edge('r'),[now.x+now.w,300],[now.x+now.w+90,300]);assert.equal(s.pane().w,now.w+90);
 s.pull(edge('l'),[now.x,300],[now.x+2000,300]);assert.equal(s.pane().w,420,'never too narrow to read');
 s.pull(edge('r'),[1000,300],[100,300]);assert.deepEqual([s.pane().w,s.places().at(-1).wide],[420,420]);
 s.pull(edge('b'),[now.x,788],[now.x,500]);assert.equal(Math.round(s.pane().h),Math.round(now.h-288));
 const own=s.pane();assert.deepEqual([s.places().length,s.places().at(-1).wide],[5,own.w]);
 s.run('Layout.wide(true)');assert.deepEqual([s.pane().x,s.pane().w],[8,1484]);
 s.pull(head,[900,40],[300,40]);assert.equal(s.places().length,5,'nothing to carry then');
 s.run('Layout.wide(false)');assert.deepEqual(s.pane(),own);
});
test('a file opened with nothing kept stands in the middle, and keeping it moves nothing',()=>{
 const s=laid({wide:1500},[]);s.run("Space.again({handle:'s:9',view:null})");s.ask('hafen');s.answer([paperRow(s,'A.pdf')]);s.run('inspect(current())');
 const f={...keptFile(s.run('current().file.identity')),handle:'s:9',space:null,spot:null};s.window.letter({kind:'space',id:s.sent.findLast(m=>m.kind==='space'&&m.action.op==='show').action.id,file:f});
 const was=s.pane();assert.equal(was.x+was.w/2,750);s.window.letter(homeSpace([{...f,space:1,spot:{x:0,y:0,w:300,h:330}}]));s.run('Layout.sheets()');assert.deepEqual(s.pane(),was);
});
test('in a small window an open file has all of it, and the cards behind it are out of reach',()=>{
 const s=laid({wide:640});s.run("Space.openFile('s:1')");assert.deepEqual([s.pane().x,s.pane().w,s.els.canvasGround.inert],[8,624,true]);
 s.press();s.run("Space.closePassing()");s.els.spaceBody.children[0]?.children[0].querySelectorAll('button').at(-1).click();assert.equal(s.els.canvasGround.inert,false);
});
test('what plays on a card that an open file covers stops, and beside the file it plays on',()=>{
 for(const [wide,stops] of [[640,true],[1500,false]]){let hushed=0;const s=laid({wide});s.run('FileView').hush=()=>hushed++;s.run("Space.openFile('s:1')");assert.equal(hushed>0,stops)}
});
test('where the words of the Space\'s bar do not fit beside an open file, it keeps those without another way',()=>{
 const s=laid(),bar=s.els.canvasDock,tight=()=>s.els.work.classList.contains('tight');s.run("Space.openFile('s:1')");assert.equal(tight(),false);
 const has=n=>s.els.work.classList.contains(n);let words=590;Object.defineProperty(bar,'clientWidth',{get:()=>bar.hidden?0:536});Object.defineProperty(bar,'scrollWidth',{get:()=>bar.hidden?0:words-(has('unsorted')?130:0)-(has('tight')?120:0)});
 s.run('Layout.sheets()');assert.deepEqual([has('unsorted'),tight()],[true,false],'sorting goes first');
 s.run("Surface.pick(['s:1'])");assert.equal(bar.hidden,true);s.run('Surface.unpick()');assert.equal(has('unsorted'),true,'also once no card is chosen any more');words=700;s.run('Layout.sheets()');assert.equal(tight(),true);words=536;s.run('Layout.sheets()');assert.deepEqual([has('unsorted'),tight()],[false,false]);
 const css=require('fs').readFileSync(__dirname+'/../workspace.css','utf8');assert.match(css,/#canvasDock>button\{flex:none;white-space:nowrap\}/,'else they are pressed together instead');
});
const chosenBar=()=>{const s=laid(),bar=s.els.canvasActs;s.run("Space.openFile('s:1')");Object.defineProperty(bar,'scrollWidth',{get:()=>[...bar.children].filter(n=>!n.hidden).length*80});
 return {s,said:room=>{bar.clientWidth=room;s.run("Surface.pick(['s:1'])");return [...bar.children].filter(n=>!n.hidden).map(n=>n.textContent||n.getAttribute('aria-label'))},there:room=>{bar.clientWidth=room;s.run('Layout.sheets()');return [...bar.children].filter(n=>!n.hidden).length}}};
test('where the words for a chosen card do not fit, those go that a key and its menu say too',()=>{
 const {said}=chosenBar();assert.deepEqual(said(480),['1 card','Group','Copy','Move to …','Take out','Choose nothing']);assert.deepEqual(said(360),['Copy','Move to …','Take out','Choose nothing']);
 assert.deepEqual(said(200),['Move to …','Take out','Choose nothing'],'what has no other way at hand stays');
 const large=chosenBar();large.said(480);large.s.els.canvasActs.clientWidth=240;large.s.run('styleLook({...look,larger:!look.larger})');assert.equal([...large.s.els.canvasActs.children].filter(n=>!n.hidden).length,3,'larger type is measured at once');
 assert.match(fs.readFileSync(__dirname+'/../workspace.css','utf8'),/#canvasActs>\*\{flex:none;white-space:nowrap\}/,'else they are pressed over each other instead');
});
test('the words for a chosen card come back with the room',()=>{const {said,there}=chosenBar();said(240);assert.equal(there(480),6)});
test('the whole path of an open file is there on pointing at its name',()=>{
 const s=laid();s.run("Space.openFile('s:1')");const name=s.els.spaceBody.children[0].querySelector('h2');
 assert.equal(name.textContent,'Kept.pdf');assert.equal(tipOf(name),'/h/Kept.pdf');
});
test('a page opened large travels to its place as a page, and nothing that is drawn waits for it',()=>{
 const s=scene();s.window.letter(homeSpace());s.run('document').body=new Node('div');
 s.ask('hafen');s.answer([paperRow(s,'A.pdf')]);
 s.run('globalThis.frames=[];requestAnimationFrame=f=>frames.push(f);globalThis.time=0;performance.now=()=>time');
 const step=(n=1)=>{for(let i=0;i<n;i++)s.run('time+=40;for(const f of frames.splice(0))f(time)')};
 const page=new Node('div');page.className='fvPage';page.getAttribute=()=>null;page.cloneNode=()=>{const n=new Node('div');n.className='fvPage';return n};
 const box=new Node('div');box.className='fvPart';box.append(page);box.getBoundingClientRect=()=>({left:10,top:60,width:520,height:300});const host=new Node('div');host.append(box);
 s.run('list').opened={row:s.run('list.rows[0]'),host,part:{place:()=>({page:3,scale:1,left:10,top:50,width:500,height:700})}};
 const got=[];s.run('hear')('view',d=>got.push(d.page));
 s.run('inspect(list.rows[0])');const fly=()=>s.run('document').body.querySelector('.travel'),sheet=()=>fly().querySelector('.fvPage'),size=()=>Number(sheet().style.transform.match(/scale\(([\d.]+)/)[1]);
 assert.ok(fly());assert.equal(page.up,box,'the part keeps its page');assert.equal(size(),1,'as large as it was');step(3);assert.ok(size()>1);
 for(const n of [2,3,4])s.window.letter({kind:'view',view:1,op:'page',page:n});assert.deepEqual(got,[2,3,4],'the pages are taken in as they come');
 step(30);assert.ok(fly(),'it stays until its file is drawn');const s0=s.run('Layout.sheet()');assert.ok(Math.abs(size()*500-Math.min(s0.w-32,980))<1,'as wide as the page there');
 // The file is drawn, and its page stands a little elsewhere than was thought: both are seen at one place, never twice.
 const pane=new Node('div'),there=new Node('div');there.className='fvPage';there.setAttribute('aria-label','Page 3');there.getBoundingClientRect=()=>({left:700,top:90,width:600,height:840});pane.append(there);s.run('document').body.append(pane);
 const T=s.run('Travel'),t=T.of('A.pdf')||T.of(s.run('list.rows[0].file.identity')),at=n=>n.style.transform.match(/-?[\d.]+(?=px)/g).map(Number);T.real(t,pane);T.stands(t);step();
 const [x,y]=at(fly()),[dx,dy]=at(sheet());assert.deepEqual([Math.round(x+dx),Math.round(y+dy),size()],[700,90,1.2]);assert.ok(fly().style.opacity>0&&fly().style.opacity<1);
 there.setAttribute('aria-label','Page 13');step();assert.equal(sheet().style.visibility,'hidden','never beside another page');
});
test('the next file takes the place of the one before, and a kept one stays without being opened anew',async()=>{
 const d=desk();
 d.open('one.pdf',{at:{page:4},words:['lamp']});
 assert.deepEqual([d.live(),d.views[0].file.at.page,[...d.views[0].file.words]],[['one.pdf'],4,['lamp']]);
 d.open('two.pdf');assert.deepEqual(d.live(),['two.pdf']);
 assert.deepEqual(d.lies(),['Home'],'not kept yet');
 d.press('Keep');
 assert.ok(d.views.length===2&&d.views[1].open,'the same view goes on');
 d.open('three.pdf');
 assert.deepEqual(d.lies(),['Home','two.pdf']);assert.deepEqual(d.live(),['three.pdf']);
 assert.equal(d.actions().filter(a=>a.op==='keep').length,1);
});
test('a kept file opens at the page it was left at',()=>{
 const view={v:1,form:'pages',page:7,top:.25,zoom:0};
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf',{view})]});
 assert.deepEqual(d.live(),[],'nothing is opened by itself');
 d.card('one.pdf');assert.equal(d.views[0].file.state.page,7);
 d.views[0].on.moved({...view,page:9});
 const said=d.actions().filter(a=>a.op==='view');assert.equal(said.at(-1).view.page,9);
});
test('a file that can’t be shown says why in a few words and shows nothing of itself',()=>{
 for(const [state,words] of [['gone','Moved or deleted'],['away','Its folder can’t be reached'],['waiting','Changed, not read yet'],['left-out','Left out of Search']]){
  const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf',{state})]});
  d.Space.openFile('s:1');assert.ok(d.says().includes(words),state);if(!['gone','away'].includes(state))assert.deepEqual(d.views,[],state);
  d.press('Take out');assert.equal(d.actions().at(-1).op,'takeOut');
 }
});
test('a left-out card says where it stands that it leaves the Space, and only a kept one does',()=>{
 const said=more=>{const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf',more)]}),p=d.Space.lostNote('s:1').children[0];return p.textContent.replace(p.children.find(n=>n.classList.contains('sr'))?.textContent||'','')};
 assert.equal(said({state:'left-out'}),'Left out of Search. It leaves the Space when JustSearch closes.');
 assert.equal(said({state:'gone'}),'Moved or deleted');
});
test('a file that is gone is not offered to be kept, and a kept one can still be taken out',()=>{
 for(const [state,there] of [['gone',false],['away',false],['left-out',false],['waiting',true],['same',true]]){
  const d=desk(),h=d.open('one.pdf'),names=()=>d.els.spaceBody.children[0].querySelectorAll('button').map(b=>b.textContent||b.getAttribute('aria-label'));
  assert.ok(names().includes('Keep'));d.els.spaceBody.children[0].querySelectorAll('button').find(b=>b.textContent==='Keep').focus();
  d.Space.received({file:{...d.file('one.pdf'),handle:h,state}});assert.equal(names().includes('Keep'),there,state+' '+names());
  if(!there)assert.equal(d.run('document').activeElement?.dataset.act,'close',state);
 }
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf',{state:'gone'})]});d.Space.openFile('s:1');d.press('Kept');
 assert.equal(d.actions().at(-1).op,'takeOut');
});
test('of a file that is gone its text from the last check is shown under these words, and called that',()=>{
 const desks=['gone','away'].map(state=>desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf',{state})]}));
 for(const d of desks){
  d.Space.openFile('s:1');const [v]=d.views;assert.deepEqual([v.file.name,v.file.left],['one.pdf',true]);assert.doesNotMatch(d.says(),/last check/,'not before there is one');
  v.on.ready();assert.match(d.says(),/Its text from the last check:/);
 }
 // Of a mail only that mail, and never the one that has its place by now.
 const lost=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','Rent',{state:'gone',type:'mbox',identity:'box#p3',mail:{print:'p3',subject:'Rent',from:'',date:null,line:null}})]});
 lost.Space.openFile('s:1');assert.deepEqual([lost.views[0].file.left,lost.views[0].file.mail],[true,'p3']);
 // Nothing is held of it any more: only the words stay.
 const [d]=desks;d.Space.openFile('s:1');const e=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf',{state:'gone'})]});
 e.Space.openFile('s:1');e.views[0].on.failed();assert.doesNotMatch(e.says(),/last check/);assert.match(e.says(),/Moved or deleted/);
});
test('the text from the last check goes when the file is there again, and when it is closed',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf',{state:'gone'})]});d.Space.openFile('s:1');
 d.Space.received({file:d.file('s:1','one.pdf',{space:1,state:'same'})});assert.deepEqual(d.views.filter(v=>v.open).map(v=>!!v.file.left),[false]);
});
// Everything a person can read, point at or hear: words, tips, names for a screen reader.
const traces=node=>[node,...node.all()].flatMap(n=>[n.own,n.value,n.className,...Object.values(n.attrs),...Object.values(n.dataset)]).filter(v=>/one\.pdf|\/d\/A/u.test(String(v)));
test('what travelled goes as soon as a file says why it can’t be shown',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','gone.pdf',{state:'gone'}),kept('s:2','letter.docx',{type:'docx'}),kept('s:3','locked.pdf')]});
 const come=name=>{d.left.came=[];d.card(name);return d.left.came.length>0};
 assert.equal(come('gone.pdf'),true);assert.equal(come('letter.docx'),true);assert.equal(come('locked.pdf'),false,'it may still be drawn');
 d.els.spaceBody.children[0].children[1].fire('refused');assert.deepEqual(d.left.came,['locked.pdf']);
});
test('nothing of a file left out of Search is named any more, in its open frame either',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf')]});
 d.Space.openFile('s:1');assert.ok(traces(d.els.spaceBody).length>1,'named while it may be shown');
 d.Space.received({file:{handle:'s:1',state:'left-out',space:1,spot:null,view:null}});
 assert.deepEqual(traces(d.els.canvasShell.up),[]);
 assert.ok(d.els.spaceBody.all().some(n=>n.attrs['aria-label']==='Left-out file'));
});
test('Escape in an open file closes it, and its card has the keyboard; with none open nothing is done',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf')]});assert.equal(d.Space.leave(),false);
 d.card('one.pdf');d.els.canvasShell.fire('keydown',{key:'Escape'});assert.deepEqual([d.live(),d.left.at,d.left.field],[[],'s:1',undefined]);
 d.open('new.pdf');d.Space.leave();assert.deepEqual([d.live(),d.left.field],[[],1],'one that was not kept has no card: the search field');
 d.card('one.pdf');d.els.canvasShell.fire('keydown',{key:'Escape',defaultPrevented:true});assert.deepEqual(d.live(),['one.pdf'],'taken by the page inside');
 const e=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),kept('s:3','one.pdf',{excerpt:true,passage:{words:'Rent',page:2}})]});
 e.Space.openCard('s:3');e.Space.leave();assert.equal(e.left.at,'s:3','the passage it was opened from');
 e.left.at=null;e.Space.openCard('s:1');e.views.at(-1).on.leave();assert.deepEqual([e.live(),e.left.at],[[],'s:1'],'Escape inside the page');
});
test('the results fold away when a file opens, and the view moves beside it and back',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf')]});assert.deepEqual(d.left.calls,['known']);
 d.card('one.pdf');assert.deepEqual([d.left.calls.at(-1),d.left.beside,[...d.left.ground.open]],['fold','s:1',['s:1']]);
 d.press('Close');assert.deepEqual([d.left.calls.length,d.left.beside,[...d.left.ground.open]],[2,null,[]]);
});
test('a menu that names a file left out meanwhile goes away',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf',{parent:'/d/B',full:'/d/B/two.pdf'})]});
 d.card('two.pdf');d.beside();
 const menus=()=>d.document.body.querySelectorAll('.spaceMenu');assert.equal(menus().length,1);
 d.Space.received({file:{handle:'s:1',state:'left-out',space:1,spot:null,view:null}});
 assert.equal(menus().length,0);
});
test('after a restart what stood large is opened again at its place, and takes the keyboard from nothing',()=>{
 const view={v:1,form:'pages',page:4,top:.5,zoom:0},saved={trouble:null,current:1,spaces:[{id:1,name:'Home'}]};
 const kept=desk(null);kept.Space.again({handle:'s:3',view});kept.Space.listing({...saved,files:[kept.file('s:3','kept.pdf',{space:1,spot:{x:0,y:0,w:300,h:330}})]});
 assert.deepEqual(kept.live(),['kept.pdf']);assert.equal(kept.views[0].file.state.page,4);assert.equal(kept.views[0].file.identity,'i-kept.pdf');assert.ok(!kept.views[0].focused);
 const d=desk(null);d.Space.again({handle:'s:9',view});d.Space.listing({...saved,files:[]});
 assert.equal(d.actions().find(a=>a.op==='show').ticket,'s:9');d.answer('passing.pdf');
 assert.deepEqual(d.live(),['passing.pdf']);assert.equal(d.views[0].file.state.page,4);assert.ok(!d.views[0].focused);
 d.Space.mark('i-other',['no']);d.Space.mark('i-passing.pdf',['fern']);assert.deepEqual(d.views[0].file.words,['fern']);
 assert.equal(d.Space.front().view.page,4);
 // Another listing opens nothing once more, and one that is gone meanwhile is not worth a word.
 d.Space.closePassing();d.Space.listing({...saved,files:[]});assert.deepEqual(d.live(),[]);assert.equal(d.Space.front(),null);
 const e=desk(null);e.Space.again({handle:'s:9',view});e.Space.listing({...saved,files:[]});e.Space.received({id:e.actions().find(a=>a.op==='show').id,error:'gone'});assert.deepEqual(e.told,[]);
});
test('new contents are opened anew at the place that was read',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf')]});
 d.Space.openFile('s:1');d.views[0].at={v:1,form:'pages',page:5,top:0,zoom:0};
 d.Space.received({file:kept('s:1','one.pdf',{state:'changed'})});
 assert.equal(d.views.length,2);assert.deepEqual([d.views[0].open,d.views[1].file.state.page],[false,5]);
 assert.ok(d.says().includes('Changed'));
 d.views[1].on.used();assert.equal(d.actions().at(-1).op,'seen');
 // One of two that are compared: they are compared anew, and what is on the screen stays there.
 const e=desk();both(e,'old.pdf','new.pdf');come(e,'old.pdf','s:21');come(e,'new.pdf','s:22');
 e.Space.received({file:e.file('s:22','new.pdf',{state:'changed'})});assert.deepEqual(e.left.pairs.slice(1).map(p=>[p.first,p.open]),[[false,true]]);
});
test('a file opened before it was read is brought up to its reading in place, once for each',()=>{
 for(const saved of [null,'one.pdf']){
  const d=saved?desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1',saved,{read:'waits'})]}):desk();
  const h=saved?'s:1':d.open('one.pdf',{read:'waits'});if(saved)d.Space.openFile(h);
  const says=read=>d.Space.received({file:saved?kept(h,'one.pdf',{read}):d.file(h,'one.pdf',{read})});
  says('waits');assert.equal(d.views[0].renewed,undefined,'looked at again, nothing new');
  says('read');says('read');assert.equal(d.views[0].renewed,1);
  says('scans read');assert.equal(d.views[0].renewed,2);
  assert.deepEqual([d.views.length,d.live().length],[1,1],'never closed');
 }
});
test('a file that fails while it is drawn is tried once more, then says so',()=>{
 const d=desk();const h=d.open('one.pdf');
 const again=()=>{d.clock.now+=50;d.views.at(-1).on.trouble({why:'changed'});d.Space.received({file:d.file(h,'one.pdf')})};
 again();assert.equal(d.views.length,2);again();again();
 assert.deepEqual([d.views.length,d.live().length],[2,0]);assert.ok(d.says().includes('Can’t be shown now'));
 d.press('Try again');d.Space.received({file:d.file(h,'one.pdf')});assert.equal(d.live().length,1);
});
test('a file that is opened anew has the keyboard again if it had it, and takes it from nobody',()=>{
 for(const elsewhere of [false,true]){
  const d=desk(),h=d.open('one.pdf');d.document.activeElement=d.els.spaceBody.children[0].children[1];
  d.clock.now+=50;d.views[0].on.trouble({why:'changed'});d.document.activeElement=elsewhere?d.field:d.document.body;
  d.Space.received({file:d.file(h,'one.pdf')});assert.deepEqual([d.views.length,!!d.views[1].focused],[2,!elsewhere]);
 }
});
test('an answer that comes after something else was opened changes nothing',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf')]});
 d.Space.show({ticket:'t',identity:'i-late.pdf'});d.card('one.pdf');
 d.answer('late.pdf');assert.deepEqual(d.live(),['one.pdf']);
 const e=desk(HOME);both(e,'one.pdf','new.pdf');e.card('two.pdf');come(e,'new.pdf','s:23');assert.deepEqual(e.live(),['two.pdf'],'nor one of two to compare');
});
test('side by side, each file keeps the end of its name in sight',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','Statement 2024.pdf'),kept('s:2','Statement 2025.pdf',{identity:'j'})]});
 d.card('Statement 2024.pdf');d.beside();d.press('Statement 2025.pdf');
 assert.deepEqual(d.els.canvasShell.up.all().filter(n=>n.name==='h2'&&n.dataset.whole).map(n=>n.dataset.whole).sort(),['Statement 2024.pdf','Statement 2025.pdf']);
});
test('the files most like it are offered first for comparing, and a dozen at most',()=>{
 const names=['Lease.docx','Rent 2024.pdf','Statement May.xlsx','Statement June.pdf',...[...Array(14)].map((_,i)=>'Photo '+i+'.jpg')];
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:0','Statement July.pdf'),...names.map((n,i)=>kept('s:'+(i+1),n,{type:n.split('.')[1]}))]});
 d.card('Statement July.pdf');d.beside();
 const offered=d.document.body.querySelectorAll('.spaceMenu').at(-1).querySelectorAll('button').map(b=>b.attrs['aria-label']);
 assert.deepEqual(offered.slice(0,5),['Search for another file','Statement June.pdf','Statement May.xlsx','Rent 2024.pdf','Lease.docx']);assert.equal(offered.length,13);
});
test('of two that are compared the one that came has the keyboard',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf')]});
 d.card('one.pdf');d.views[0].focused=false;d.beside();d.press('two.pdf');
 assert.deepEqual(d.views.filter(v=>v.open&&v.focused).map(v=>v.file.name),['two.pdf']);
});
test('of two that are compared Escape closes the one that came',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf')]});
 d.card('one.pdf');d.beside();d.press('two.pdf');d.document.activeElement=d.document.body;d.Space.leave();assert.deepEqual(d.live(),['one.pdf']);
});
test('a file opened from results of one name says its folder in its head',()=>{
 const d=desk(),head=()=>d.els.spaceBody.all().find(n=>n.name==='h2').textContent;
 d.Space.show({ticket:'t',identity:'i-Plan.pdf',apart:'North'});d.answer('Plan.pdf');assert.equal(head(),'Plan.pdf (North)');
 d.Space.show({ticket:'t',identity:'i-Other.pdf'});d.answer('Other.pdf');assert.equal(head(),'Other.pdf');
});
test('the menu of an open file finds in it',()=>{
 const d=desk();d.open('one.pdf');let found=0;d.views[0].find=()=>found++;
 d.press('More for this file');d.press('Find in this file');assert.equal(found,1);
});
test('two files of one name are told apart by their folders',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','Plan.pdf',{parent:'/d/7b'}),kept('s:2','Plan.pdf',{parent:'/d/9a',identity:'j'}),kept('s:3','Other.pdf')]});
 assert.deepEqual(d.lies(),['Home','Plan.pdf7b','Plan.pdf9a','Other.pdf']);
 const in2=(a,b)=>desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','Plan.pdf',{parent:a}),kept('s:2','Plan.pdf',{parent:b,identity:'j'})]}).lies().slice(1);
 assert.deepEqual(in2('/A/North/Final','/A/South/Final'),['Plan.pdfNorth / …','Plan.pdfSouth / …']);
 assert.deepEqual(in2('/Final','/Office/Final'),['Plan.pdf/Final','Plan.pdfOffice / …'],'nothing tells the first apart but its whole place');
 assert.deepEqual(in2('/A/North','/A/North'),['Plan.pdfNorth','Plan.pdfNorth'],'a file and a passage of it');
});
test('a passage beside its file gives neither a folder to be told apart by',()=>{
 const more={parent:'/A/North'},d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','Plan.pdf',more),kept('s:2','Plan.pdf',{...more,excerpt:true,passage:words})]});
 assert.deepEqual(d.lies(),['Home','Plan.pdf']);
});
test('back brings the file before at its page, and what nothing names is given back',async()=>{
 const d=desk();
 d.search('lamp');const one=d.open('one.pdf');d.views[0].at={v:1,form:'pages',page:12,top:0,zoom:0};
 d.open('two.pdf');
 d.Steps.back();await tick(60);
 assert.deepEqual([d.live(),d.views.at(-1).file.state.page],[['one.pdf'],12]);
 d.Steps.back();await tick(60);assert.deepEqual(d.live(),[]);assert.deepEqual(d.lies(),['Home']);
 assert.ok(!d.actions().some(a=>a.op==='drop'));
 d.search('other');await tick();
 assert.deepEqual(d.actions().filter(a=>a.op==='drop').map(a=>a.handle).sort(),[one,'s:12']);
 const e=desk();both(e,'old.pdf','new.pdf');come(e,'old.pdf','s:21');come(e,'new.pdf','s:22');
 e.Steps.init({list:()=>({}),passing:()=>null,space:()=>1,drop(){},changed(){}});e.Space.openFile('s:21');await tick();
 assert.deepEqual(e.actions().filter(a=>a.op==='drop').map(a=>a.handle),['s:22']);
});
test('back and forward inside a mailbox name the mail, and what is kept of its place does not',async()=>{
 const d=desk();d.search('lamp');d.open('Inbox');const v=d.views[0],at=line=>({v:1,form:'text',line,top:0,zoom:0}),went=[];
 v.go=to=>went.push([to.mail,to.line]);v.at=at(90);v.which=()=>'p9';
 v.on.jumped({...at(30),mail:'p3'},{...at(90),mail:'p9'});
 d.Steps.back();await tick(60);d.Steps.forward();await tick(60);
 assert.deepEqual(went,[['p3',30],['p9',90]]);
 v.state=()=>null;d.press('Keep');
 assert.deepEqual(d.actions().filter(a=>a.op==='view').map(a=>'mail' in a.view),[false]);
});
test('only what is on the screen is drawn: two files at most',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[1,2,3].map(n=>kept('s:'+n,n+'.pdf',{spot:{x:n*400,y:0,w:300,h:330}}))});
 d.card('1.pdf');d.beside();d.press('2.pdf');
 assert.deepEqual(d.live(),['1.pdf','2.pdf']);
 d.Space.openFile('s:3');assert.deepEqual(d.live(),['3.pdf']);
 d.press('Close');assert.deepEqual(d.live(),[]);assert.equal(d.left.ground.files.length,3);
});
test('the list hears once a page stands on the right, not for a file that was left meanwhile',()=>{
 const d=desk(),stood=[];d.Space.onstand=x=>stood.push([x.identity,x.frame===d.els.spaceBody.children[0]?.children[1]]);
 d.open('one.pdf');const late=d.views[0];assert.deepEqual(stood,[],'not before it is drawn');
 d.open('two.pdf');late.on.ready({});d.views[1].on.ready({});
 assert.deepEqual(stood,[['i-two.pdf',true]]);
 d.Space.show({ticket:'t',identity:'i-two.pdf'});assert.equal(stood.length,2,'and at once for one that stands already');
});
test('a kind that has no view yet can be kept, and leads to its own program',()=>{
 const d=desk();d.open('letter.docx',{type:'docx'});
 assert.deepEqual([d.live(),d.says().includes('Can’t be shown here')],[[],true]);
 d.press('Keep');assert.deepEqual(d.lies(),['Home','letter.docx']);
 d.press('Open original');assert.equal(d.sent.at(-1).kind,'open');
});
test('a card opened is a step, and a file put beside it is one more',async()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf',{spot:{x:330,y:0,w:300,h:330}})]});
 d.card('one.pdf');d.beside();d.press('two.pdf');
 assert.deepEqual(d.live(),['one.pdf','two.pdf']);
 await d.Steps.back();assert.deepEqual(d.live(),['one.pdf'],'first the one file alone');
 await d.Steps.back();assert.deepEqual(d.live(),[],'then the overview');
 await d.Steps.forward();await d.Steps.forward();
 assert.deepEqual(d.live().sort(),['one.pdf','two.pdf']);
});
test('a card offers what its result offers, with the same words in the same order',()=>{
 const slip=kept('s:3','Plan.docx',{type:'docx',excerpt:true,passage:words}),d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','Plan.docx',{type:'docx'}),kept('s:2','two.pdf'),slip,kept('s:4','old.pdf',{state:'gone'}),kept('s:5','mail.pst',{type:'pst'})]});
 const menu=h=>{d.Space.cardMenu(h,[h],10,10);return d.document.body.querySelectorAll('.spaceMenu').at(-1).querySelectorAll('button').map(b=>b.attrs['aria-label'])};
 // Its result has the same without 'Take out', which stands there as Keep, and picks the other file in the list.
 assert.deepEqual(menu('s:1'),['Open','Open original','Show folder','Take out of the Space','Move to New Space','Copy path','File properties','Compare with another file']);
 d.press('File properties');const {id,ticket}=d.sent.at(-1).job;assert.deepEqual([d.sent.at(-1).kind,ticket],['read','s:1']);assert.ok(id);
 menu('s:1');d.press('Compare with another file');d.press('two.pdf');assert.deepEqual([...d.Space.status().shown],['i-Plan.docx','i-two.pdf']);d.Space.closePassing();d.Space.openFile('s:2');d.press('Close');
 assert.deepEqual(menu('s:3'),['Open at this passage','Open original','Show folder','Take out of the Space','Move to New Space','Copy with source','Copy path'],'a Word file has other pages in every program');
 assert.deepEqual(menu('s:4'),['Take out of the Space','Move to New Space','Copy path'],'it is no longer there');
 assert.deepEqual(menu('s:5'),['Open','Show folder','Take out of the Space','Move to New Space','Copy path','Compare with another file'],'no program opens a mail inside a mailbox');
 const page=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','a.pdf',{excerpt:true,passage:words})]});page.Space.cardMenu('s:1',['s:1'],1,1);
 assert.ok(page.document.body.querySelectorAll('.spaceMenu').at(-1).querySelectorAll('button').some(b=>b.attrs['aria-label']==='Copy short path and page'),'a page of a PDF is the same everywhere');
 // The same file twice in the Space is nothing to compare: another one is looked for.
 const two=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','a.pdf'),kept('s:2','a.pdf')]});two.Space.cardMenu('s:1',['s:1'],1,1);
 two.press('Compare with another file');assert.equal(two.document.body.querySelectorAll('.spaceMenu').length,0);assert.deepEqual([two.sent.at(-1).kind,two.sent.at(-1).ticket,two.left.calls.at(-1)],['hold','s:1','seek']);
});
test('what anyone wants first of a file is the same on its head and its card: its program, its folder, or the subject to look for',()=>{
 const mail=subject=>({number:3,subject,from:'Anna <a@example.org>',date:'2026-03-02',line:30});
 for(const [more,offered,never] of [[{type:'pdf'},'Open original',[]],[{type:'code',canOpen:false},'Show folder',['Open original']],[{type:'pst',mail:mail('Rent')},'Copy subject',['Open original','Show folder']],[{type:'pst',mail:mail('')},null,['Open original','Show folder','Copy subject']]]){
  const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','it',more)]});
  d.Space.openFile('s:1');const said=d.els.spaceBody.querySelectorAll('button').filter(b=>b.dataset.act==='open').map(b=>b.dataset.tip||b.attrs['aria-label']);
  assert.deepEqual(said.map(t=>t.split('\n')[0]),offered?[offered+(offered==='Open original'?' (Ctrl + Enter)':'')]:[],JSON.stringify(more));
  d.Space.cardMenu('s:1',['s:1'],1,1);const menu=d.document.body.querySelectorAll('.spaceMenu').at(-1).querySelectorAll('button').map(b=>b.attrs['aria-label']);
  if(offered)assert.ok(menu.includes(offered),offered);for(const n of never)assert.ok(!menu.includes(n),n);
 }
});
test('a mail inside a mailbox says which program keeps it, and offers no other',()=>{
 const d=desk();d.open('mail.pst',{type:'pst'});const head=()=>d.els.spaceBody,menu=()=>d.document.body.querySelectorAll('.spaceMenu').at(-1);
 assert.ok(!head().all().some(b=>b.textContent==='Open original'));
 d.press('More for this file');assert.ok(menu().textContent.includes('Open it there.'));
 d.open('one.pdf');assert.ok(head().all().some(b=>b.textContent==='Open original'));
 d.press('More for this file');assert.ok(!menu().textContent.includes('Open it there.'));
});
test('a passage opens its file at the page, with exactly its words marked, and is copied with its source',()=>{
 const slip=kept('s:2','one.pdf',{excerpt:true,passage:words}),d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),slip]});
 d.Space.openCard('s:2');const v=d.views.at(-1);assert.deepEqual([v.file.handle,v.file.at.page,v.file.words.passage],['s:1',3,words.words]);
 d.field.value='y';d.run('Files').quieten();assert.equal(v.element.classList.contains('fvUnasked'),false,'opened for these words');
 const boxes=[];d.document.execCommand=()=>{boxes.push(d.els.canvasShell.up.querySelector('textarea').value);return true};
 d.Space.copy(['s:2']);assert.deepEqual(boxes,['“I reported my card lost.” (one.pdf, page 3)']);assert.deepEqual(d.told,['Copied, with its file']);
 d.document.execCommand=()=>{throw Error('refused')};d.Space.copy(['s:2']);assert.equal(d.told.at(-1),'Copying didn’t work');assert.equal(d.els.canvasShell.up.querySelector('textarea'),null);
});
test('cards with a file are copied as files by naming the cards, and what is not among them is said',()=>{
 const slip=kept('s:3','one.pdf',{excerpt:true,passage:words}),d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf'),slip]});
 let boxes=0;d.document.execCommand=()=>{boxes++;return true};
 const asks=()=>JSON.parse(JSON.stringify(d.actions().filter(a=>a.op==='copy')));
 d.Space.copy(['s:1','s:3']);assert.deepEqual(asks(),[{op:'copy',cards:['s:1','s:3']}]);assert.deepEqual([boxes,d.told],[0,[]],'said once it is done');
 const menu=list=>{d.Space.cardMenu(list[0],list,1,1);return d.document.body.querySelectorAll('.spaceMenu').at(-1).querySelectorAll('button').map(b=>b.attrs['aria-label']||b.textContent).filter(n=>/^Copy/u.test(n))};
 assert.deepEqual([menu(['s:1','s:2']),menu(['s:1','s:3']),menu(['s:3','s:3'])],[['Copy'],['Copy'],['Copy with sources']]);
 const come=copied=>{d.Space.received({copied:{ok:true,count:0,missing:[],leftOut:0,...copied}});return d.told.at(-1)};
 assert.equal(come({count:1}),'Copied');assert.equal(come({count:2}),'2 files copied');for(const [of,words] of [[[10,1,0],'9 files and the text of 1 mail copied'],[[2,1,0],'1 file and the text of 1 mail copied'],[[2,2,0],'The text of 2 mails copied'],
  [[4,1,1],'2 files, the text of 1 mail and the text of 1 passage copied'],[[5,0,3],'2 files and the text of 3 passages copied']])assert.equal(come({count:of[0],mails:of[1],passages:of[2]}),words);
 assert.equal(come({count:1,missing:[['gone','a.pdf'],['away','b.pdf'],['gone','c.pdf']],leftOut:2}),'Copied. Moved or deleted: a.pdf, c.pdf. Its folder can’t be reached: b.pdf. Left out of Search: 2 files');
 assert.equal(come({missing:['a','b','c','d','e'].map(n=>['gone',n])}),'Moved or deleted: a, b, c and 2 more');
 assert.equal(come({ok:false,count:1}),'Copying didn’t work');
});
test('Ctrl and C copies the chosen cards, or else the card that has the keyboard',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf')]});
 const copied=()=>d.actions().filter(a=>a.op==='copy').map(a=>[...a.cards]),press=target=>d.document.on.keydown.forEach(f=>f({key:'c',ctrlKey:true,target,preventDefault(){},stopPropagation(){}}));
 const on=handle=>({closest:q=>q==='.spaceCard'?{dataset:{handle}}:null});
 press({closest:()=>null});assert.deepEqual(copied(),[]);press(on('s:2'));assert.deepEqual(copied(),[['s:2']]);
 d.left.picked=['s:1','s:2'];press(on('s:2'));assert.deepEqual(copied().at(-1),['s:1','s:2']);
});
test('the keys for one file mean the open file that is read, else the chosen card: its program, its folder, comparing',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf')]}),jobs=()=>d.sent.filter(m=>m.kind==='open').map(m=>[m.job.ticket,m.job.show]);
 const press=(target,key,more={})=>{let taken=false;for(const f of d.document.on.keydown)f({key,ctrlKey:true,target,preventDefault(){taken=true},stopPropagation(){},...more});return taken};
 const card=new Node('button');d.els.canvasGround.append(card);card.closest=q=>q==='.spaceCard'?{dataset:{handle:'s:2'}}:null;
 d.left.picked=['s:2'];
 assert.ok(press(card,'Enter'));assert.ok(press(card,'O',{shiftKey:true}));assert.deepEqual(jobs(),[['s:2',false],['s:2',true]]);assert.equal(d.left.quiet,1,'what plays here falls silent for its program, not for its folder');
 assert.ok(press(card,'Enter',{repeat:true}));assert.equal(jobs().length,2,'a key held down starts it once');
 d.left.picked=['s:1','s:2'];assert.ok(!press(d.els.canvasGround,'Enter'),'two are not one');d.left.picked=[];
 d.Space.openFile('s:1');const inside=d.els.spaceBody.querySelector('.spaceFile');
 assert.ok(press(inside,'Enter'));assert.deepEqual(jobs().at(-1),['s:1',false]);
 let sought=0;d.views.at(-1).find=()=>sought++;assert.ok(press(d.els.spaceBody.querySelector('.spaceHead'),'f'));assert.equal(sought,1,'also from its head');assert.ok(!press(card,'f'),'elsewhere it means the search');
 assert.ok(press(inside,'h'));d.press('two.pdf');assert.deepEqual([...d.Space.status().shown],['i-one.pdf','i-two.pdf']);
});
test('a passage is kept in whole words and whole lines, whatever the page and the hand did to them',()=>{
 const d=desk(),{Passages}=d;d.open('one.pdf');const last=()=>d.actions().at(-1);
 d.left.marked={before:'Dear Sir,\nI re',words:'ported my\tdebit card lost in nat-\nural lan',after:'guage. Ruth',page:2};
 Passages.keep();assert.deepEqual({...last().passage},{words:'I reported my debit card lost in natural language'.slice(2),before:'Dear Sir,\nI',after:'. Ruth',page:2});
 d.left.marked={before:'',words:'First line\ngoes on here.\nSecond one\n\nThird',after:'',line:4};
 Passages.keep();assert.deepEqual([last().passage.words,last().passage.line],['First line goes on here.\nSecond one\n\nThird',4]);
 const n=d.actions().length;for(const words of [' \n … ','word '.repeat(900)]){d.left.marked={before:'',words,after:''};Passages.keep()}
 assert.equal(d.actions().length,n);assert.equal(d.told.length,1);assert.match(d.told[0],/too long/u);
});
// ---- two files compared
const HOME={current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf',{spot:{x:330,y:0,w:300,h:330}})]};
const both=(d,...names)=>{d.run('Files').compare(...names.map(n=>({ticket:'t-'+n,identity:'i-'+n})));};
const come=(d,name,handle)=>{const ask=d.actions().find(a=>a.op==='show'&&a.ticket==='t-'+name);d.Space.received({id:ask.id,file:d.file(handle,name)})};
test('two files named anywhere come beside each other at once, compared from their first difference',async()=>{
 const d=desk();both(d,'old.pdf','new.pdf');come(d,'new.pdf','s:22');await tick();assert.deepEqual(d.live(),[],'not one alone first');
 come(d,'old.pdf','s:21');assert.deepEqual(d.live(),['old.pdf','new.pdf']);assert.deepEqual(d.left.pairs.map(p=>[...p.of,p.first]),[['old.pdf','new.pdf',true]]);
 assert.equal(d.left.pairs[0].element.up,d.els.spacePair);
});
test('two chosen cards are compared from their menu, as long as both are files that can be read here',()=>{
 const d=desk({...HOME,files:[...HOME.files,kept('s:3','one.pdf',{excerpt:true,passage:words}),kept('s:4','gone.pdf',{state:'gone'})]});
 for(const other of ['s:3','s:4'])assert.equal(d.run('Files').both(['s:1',other]),null,other);assert.equal(d.run('Files').both(['s:1','s:2','s:3']),null);
 d.Space.cardMenu('s:1',['s:1','s:2'],5,5);d.press('Compare');assert.deepEqual([...d.live()],['one.pdf','two.pdf']);assert.equal(d.left.pairs.length,1);
});
test('closing one of two files keeps the other, whether it is kept or not',()=>{
 const d=desk();both(d,'old.pdf','new.pdf');come(d,'old.pdf','s:21');come(d,'new.pdf','s:22');
 d.press('Close');assert.deepEqual(d.live(),['new.pdf']);assert.ok(!d.left.torn,'the comparison ends before its file');assert.equal(d.Space.status().passing,'i-new.pdf');
 d.press('Keep');assert.deepEqual(d.lies(),['Home','new.pdf']);
});
test('where two have no room beside each other one is seen, and their names switch between them',()=>{
 const d=desk(HOME);d.wide(1100);d.run('Files').compare({identity:'i-one.pdf'},{identity:'i-two.pdf'});
 const panes=()=>d.els.spaceBody.children,behind=()=>panes().map(p=>p.classList.contains('behind')),line=()=>panes().map(p=>p.children[0].all().includes(d.left.pairs[0].element));
 assert.deepEqual([d.live(),behind()],[['one.pdf','two.pdf'],[false,true]]);assert.deepEqual(line(),[true,false]);
 const names=panes()[0].children[0].querySelectorAll('button').filter(b=>b.attrs['aria-pressed']&&!b.textContent.includes('Kept')&&b.dataset.act!=='keep');assert.deepEqual(names.map(b=>[b.textContent,b.attrs['aria-pressed']]),[['one.pdf','true'],['two.pdf','false']]);
 let lit=0;d.run('FileView').relight=()=>lit++;names[1].click();assert.deepEqual([behind(),line()],[[true,false],[false,true]]);assert.ok(lit,'its found words are laid anew');
 d.wide(1500);assert.deepEqual([behind(),line()],[[false,false],[false,false]]);assert.equal(d.left.pairs[0].element.up,d.els.spacePair);assert.equal(d.left.pairs.length,1,'the same comparison');
 d.wide(900);assert.deepEqual(behind(),[true,false],'the one that was seen last');
 panes()[1].querySelectorAll('button').find(b=>b.dataset.act==='close').click();assert.deepEqual([d.live(),behind()],[['one.pdf'],[false]],'the other one is seen');
});
test('a file that waits for another one is compared with the next result chosen for it, once',()=>{
 const s=laid();s.ask('hafen');s.answer([paperRow(s,'A.pdf'),paperRow(s,'B.pdf')]);s.run('hold(list.rows[0])');const {ticket}=s.sent.at(-1);s.window.letter({kind:'held',ticket});
 const n=s.sent.length;s.run('inspect(list.rows[1],true)');
 assert.deepEqual(s.sent.slice(n).map(m=>m.kind==='space'?m.action.op+' '+m.action.ticket:m.kind+' '+m.ticket).filter(x=>!x.startsWith('view')),['show '+ticket,'show '+s.run('list.rows[1].ticket'),'hold null']);
});
test('another file is looked for: the one it is for keeps its row, but another one is chosen, now and in the next search',()=>{
 const s=laid({},[]),chosen=()=>s.run('current().file.name'),names=()=>s.run('list.rows.map(r=>r.file.name).join()'),search=name=>{
  s.window.letter(homeSpace([keptFile(s.run("list.rows.find(r=>r.file.name==='"+name+"').file.identity"),{name})]));s.window.Space.cardMenu('s:1',['s:1'],1,1);
  s.run('document').body.querySelectorAll('button').find(b=>b.textContent.startsWith('Compare with another file')).click();s.window.letter({kind:'held',ticket:'s:1'})};
 s.run('document').removeEventListener=()=>{};
 s.ask('hafen');s.answer([paperRow(s,'A.pdf'),paperRow(s,'B.pdf'),paperRow(s,'C.pdf')]);s.run('Opened.open(0)');
 s.run('list.rows[0].file.version=undefined');search('A.pdf');assert.deepEqual([chosen(),names(),s.run('!!Opened.holds(list.rows[0])')],['B.pdf','A.pdf,B.pdf,C.pdf',false],'the row stays, folded, and the next one is chosen');
 const own=s.run('list.held.file.identity'),same=()=>{const row=paperRow(s,'A.pdf');Object.assign(row.file,{identity:own,version:undefined});return row};s.ask('hafen plan');s.answer([same(),paperRow(s,'D.pdf')]);assert.equal(chosen(),'D.pdf','a new search too');
 s.ask('hafen nur');s.answer([same()]);assert.equal(chosen(),'A.pdf','where there is no other one it stays');
 s.window.letter({kind:'held',ticket:null});
 const t=laid({},[]);t.ask('hafen');t.answer([paperRow(t,'A.pdf'),paperRow(t,'B.pdf')]);t.run('hold(list.rows[0])');t.window.letter({kind:'held',ticket:t.sent.at(-1).ticket});assert.equal(t.run('list.index'),0,'chosen in the list itself, nothing goes on by itself');
});
test('two mails of one mailbox are two that can be compared, from the results and from a card',()=>{
 const s=laid({},[]),box='/h/Mail/Inbox',mail=n=>({number:n,print:'p'+n,subject:'Rent '+n,from:'Anna <a@example.org>',date:'2024-02-0'+n});
 const row=n=>s.row(box,{kind:'mbox',lines:[{line:n*10,text:'Hafen',sourceJump:'j',matchedByte:0}],sources:[{jump:'j',line:n*10,mail:mail(n)}]});
 const shows=n=>JSON.parse(JSON.stringify(s.sent.slice(n).filter(m=>m.kind==='space'&&m.action.op==='show').map(m=>[m.action.ticket,m.action.mail])));
 s.ask('hafen');s.answer([row(3)]);s.run('hold(list.rows[0])');const first=s.sent.at(-1).ticket;s.window.letter({kind:'held',ticket:first});
 assert.match(s.els.location.textContent,/Rent 3/u);s.ask('hafen anna');s.answer([row(4)]);let n=s.sent.length;
 s.run('list').mounted.get(0).click();assert.deepEqual(shows(n),[[first,{print:'p3'}],[s.run('list.rows[0].ticket'),{print:'p4'}]]);
 s.run('document').removeEventListener=()=>{};
 // A card says which mail it is, wherever it stood when it was kept, and is the same as its row.
 const id=s.run('list.rows[0].file.identity');s.window.letter({kind:'held',ticket:null});s.window.letter(homeSpace([keptFile(id+'#p4',{name:'Rent 4',full:box,type:'mbox',mail:{...mail(4),line:40}})]));
 s.window.Space.cardMenu('s:1',['s:1'],1,1);const it=s.run('document').body.querySelectorAll('button').find(b=>b.textContent.startsWith('Compare with another file'));it.click();s.window.letter({kind:'held',ticket:'s:1'});
 assert.equal(s.run('isHeld(list.rows[0])'),true);assert.deepEqual(JSON.parse(JSON.stringify(s.run('Layout.wish(list.held).mail'))),{print:'p4'});
});
test('found words are marked while they are what is searched for, and again once they are',()=>{
 const d=desk(),{field}=d;field.value='lamp';const h=d.open('one.pdf',{words:['lamp']}),silent=()=>d.views.at(-1).element.classList.contains('fvUnasked');assert.equal(silent(),false);
 field.value='harbour';d.run('Files').quieten();assert.equal(silent(),true);field.value='lamp ';d.run('Files').quieten();assert.equal(silent(),false);
 field.value='';d.press('Keep');d.press('Close');d.Space.openFile(h);assert.equal(silent(),true,'opened from its card');
 d.Space.show({ticket:'t',identity:'i-one.pdf',words:['oil']});assert.equal(silent(),false);
});
