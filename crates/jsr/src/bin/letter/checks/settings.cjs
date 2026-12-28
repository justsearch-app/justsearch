// The start screen, what is offered there, settings, downloads, assistants, the feedback note.
// Owner: settings, start page, notices, help. TZ=Europe/Berlin node --test crates/jsr/src/bin/letter/checks/settings.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const shipped=require('./shipped.cjs'),{p}=shipped;
// Fault injection mutates the test copy in memory, never the shipped asset: before, after, and the file.
const plants={
 'update-said-while-loading':["(!now.installs||ready(now.news)||ended)","true",'updates.js'],
 'update-reread-unasked':["act('restart',{again:!!news.again})","act('restart',{again:false})",'updates.js'],
 'update-cut-short-unsaid':["if(now.half&&!left&&!ended)ended='half-done'","",'updates.js'],
 'update-failure-hidden-by-a-space':["box.classList.toggle('must',!!ended)","box.classList.toggle('must',false)",'updates.js'],
 'update-failure-unsaid':["if(now.ended&&now.ended!==ended)","if(false)",'updates.js'],
 'update-install-unsaid':["now.installs?INSTALLS:t('Asks GitHub once a week.')),","t('Asks GitHub once a week.')),",'updates.js'],
 'examples-stopped-for-good':["hear('turn',data=>{if(data.folders.length)askExamples(data)});",'','look/start.js'],
 'assistants-unasked-after-settings':["hear('turn',data=>{if(data.folders.length&&!assistantOffer.id)paintAssistantOffer()});",'','assistants.js'],
 'program-files-searched-unsaid':["if(kept.length)intro.append(keptLine(kept));","",'look/start.js'],
 'program-files-switch-ignored':["map(f=>alsoKept?{op:'add',choice:f.choice}:adding(f))","map(adding)",'look/start.js'],
 'program-files-added-from-settings':["commitNow(fresh.map(adding))","commitNow(fresh.map(f=>({op:'add',choice:f.choice})))",'look/start.js'],
 'program-files-by-their-sign':["v===PROGRAM_FILES?t('What programs store'):v","v",'look/choices.js'],
 'program-mail-not-offered-later':["&&!f.omitted?.includes(PROGRAM_FILES)","",'look/start.js'],
 'mail-folder-by-its-path-only':["if(program&&mails.indexOf","if(false&&mails.indexOf",'look/settings.js'],
 'mail-folders-alike':["mails.indexOf(program)===mails.lastIndexOf(program)","true",'look/settings.js'],
 'program-files-count-made-up':["counts.every(c=>c.all)?many","true?many",'look/start.js'],
 'program-mail-removed-in-vain':["alsoKept=on;for(const row of $('intro').querySelectorAll('.ofKept'))row.classList.toggle('within',on)}","alsoKept=on}",'look/start.js'],
 'program-mail-by-its-path':["const mailOf=f=>f.of&&","const mailOf=f=>false&&",'look/start.js'],
 'program-mail-lost':["(f.mail||[]).map(","[].map(",'look/start.js'],
 'updates-question-stays-after-the-press':["&&!answered.has('updates')","",'updates.js'],
 'updates-hidden-comes-back':["&&!known.hidden&&","&&",'updates.js'],
 'updates-shown-after-a-no':["const known=now?.on&&now.news","const known=(found||now?.news)&&(now.news??=found)",'updates.js'],
 'updates-reread-unsaid':["[changed(news),again(news)].filter(Boolean).join(' '))]","changed(news))]",'updates.js'],
 'updates-failure-called-newest':["said=why||(found?'':NEWEST)","said=found?'':NEWEST",'updates.js'],
 'updates-silent-failure':["now.unanswered?t('The last look got no answer.'):''","''",'updates.js'],
 'updates-looked-for-twice':["if(waits)return;","",'updates.js'],
 'plays-on-under-the-settings':["window.FileView?.quiet?.();\n","\n",'look/settings.js'],
 'pen-over-the-player':["#drawBar{margin-bottom:56px}","#drawBar{margin-bottom:0}",'look/draw.css'],
 'settings-undo-a-leave-out':["was?redone(was.omitted,","was?!was.was.length?was.omitted:redone(was.omitted,",'look/settings.js'],
 'settings-undo-one-everywhere':["old?redone(old.global,","old?!old.base.global.length?old.global:redone(old.global,",'look/settings.js'],
 'settings-undo-languages':["old?redone(old.languages,old.base.languages||[],status.languages||[])","old?old.languages",'look/settings.js'],
 'settings-choice-lost-with-a-folder':["(named.length===1?named[0]:null)","null",'look/settings.js'],
 'settings-close-with-old-news':["const e=editing&&freshEditing(editing),","const e=editing,",'look/settings.js'],
 'settings-waiting-change-of-another-state':["apply(actions.map(([,a])=>a),seen,","apply(actions.map(([,a])=>a),status.revision,",'look/settings.js'],
 'folder-actions-appear':[".folder{flex-wrap:wrap}",".folder{flex-wrap:wrap}.folder:not(:hover) .sign{opacity:0}",'look/settings.css'],
 'switch-dead-without-a-word':["say(t('Only the installed JustSearch can do this.'));","",'background.js'],
 'copy-behind-the-settings':["front().append(field)","document.body.append(field)",'look/base.js'],
 'news-behind-the-settings':["if(line.parentNode!==front())front().append(line);","",'look/base.js'],
 'copy-claims-it':["tell(copied?done:failed)","tell(done)",'look/base.js'],
 'restart-accuses':["heavy.certain?t(","true?t(",'letter.js'],
 'menu-of-a-line-that-is-gone':["find(n=>n.folder===f.name)||line","find(n=>false)||line",'look/settings.js'],
 'folder-added-while-saving-lost':["const firstSave=()=>saving&&!editing&&!status?.folders.length","const firstSave=()=>saving",'look/start.js'],
 'pressed-line-moves':["&&e.target.matches?.(':focus-visible')",'','look/choices.js'],
 'refusal-gone-with-the-next-save':["if(message)reportEdits(message);","reportEdits(message);",'look/settings.js'],
 'look-forgotten-on-its-way':["({...look,...edits.sent,...edits.display})","({...look,...edits.display})",'look/settings.js'],
 'scans-say-null':["return out.filter(Boolean);\n}\nfunction languageRows","return out;\n}\nfunction languageRows",'model-tools.js'],
 'half-typed-rule-lost':["if(field)field.value=v","if(false)field.value=v",'look/settings.js'],
 'settings-left-by-themselves':["if(!refresh&&input.value.trim()&&!panel.open)open=true;","if(!refresh&&input.value.trim()){if(panel.open)closePanel();open=true}",'look/layout.js'],
 'undo-loses-the-keyboard':[".find(b=>!b.hidden)||$('addFolder')","[0]||$('addFolder')",'look/settings.js'],
 'settings-shut-while-saving':["&&!panel.open&&picking)return","&&!panel.open&&(saving||picking))return",'look/settings.js'],
 'lacking-program-called-ready':["main.lacks&&!off?[kindState(","false?[kindState(",'model-tools.js'],
 'lacking-program-after-download':["if(main?.lacks&&!off)below","if(main?.lacks&&!off&&main.state==='usable')below",'model-tools.js'],
 'refused-seal-blamed-on-the-decoder':["if(/\\bbwrap: /.test(why))return","if(false)return",'model-tools.js'],
 'picture-search-stays-on':["const off=status?.[v.kind]==='off'","const off=false",'model-tools.js'],
 'status-hides-unread':["return [w.reading>0&&","return [false&&",'look/progress.js'],
 'scan-offer-silent':['scanOffer.hint=data.languageHint;','','model-tools.js'],
 'scan-offer-forgets-not-now':['&&!refused(hint)','','model-tools.js'],
 'meaning-offer-forgets-not-now':["&&!meaningReviewed&&!refused('meaning')",'&&!meaningReviewed','model-tools.js'],
 'meaning-offer-ignores-matches':['return best*2<=words.length&&','return true&&','model-tools.js'],
 'meaning-offer-typed-unseen':['off: (no model|not asked)','off: (no model)','model-tools.js'],
 'meaning-offer-silent':["wanted&&size>0?'meaning':''","''",'model-tools.js'],
 'language-wait-unsaid':['||languageWaitWords(data,w.recognition)||','||','look/progress.js'],
 'reader-wait-unsaid':['(readerWaitWords(data,w.recognition)||languageWaitWords(','(languageWaitWords(','look/progress.js'],
 'reader-offer-silent':["show?'reader':''","''",'model-tools.js'],
 'reader-offer-forgets-not-now':["&&!refused('reader')",'','model-tools.js'],
 'reader-offer-names-tesseract-on-windows':["wait.windows?'':install",'install','model-tools.js'],
 'long-folder-name-cut':['if(own&&own.length','if(own&&own.length<41&&own.length','look/start.js'],
 'folder-end-cut-away':["make('span','nameTail',own)","make('span','nameHead',own)",'look/start.js'],
 'folder-gone-silent':["sayLine('folderGone',gone.map(f=>f.folder+':'+f.name).join('|')","sayLine('folderGone',''",'look/start.js'],
 'folder-gone-lands-elsewhere':["find(b=>b.id==='relocate-'+first.folder)","find(b=>b.id==='addFolder')",'look/start.js'],
 'scheduler-alarm-always':["if(v.state==='unavailable'&&status?.schedule==='no'){","if(false){",'background.js'],
 'download-codes-shown':["modelRole(m)+(onComputer(v,m)","modelRole(m)+' '+m.name+(onComputer(v,m)",'model-tools.js'],
 'background-offer-first-seconds':["&&(backgroundOffer.asked||!status.busy);",";",'background.js'],
 'background-offer-flickers':["(backgroundOffer.asked||!status.busy)","(!status.busy)",'background.js'],
 'summary-role-unknown':[" summary.setAttribute('role','button');\n"," ",'look/base.js'],
 'check-end-silent':["if(before?.busy&&!data.busy&&!list.question&&!panel.open)announce(","if(false)announce(",'look/start.js'],
 'switch-drops-focus':["view.pending=true;knob.setAttribute('aria-disabled','true');","view.pending=true;knob.disabled=true;",'background.js'],
 'switch-focus-not-handed':["if(held&&(v.knob.disabled||v.knob.hidden))","if(false)",'background.js'],
 'mail-offer-ignores-cover':["m.folders.some(x=>!folders.some(f=>read(f,x.name)))","true",'look/start.js'],
 'language-offer-silent':["status?.files?.waiting?.recognition>0?code:''","false?code:''",'model-tools.js'],
 'language-offer-forgets-not-now':['!refused(c)&&','','model-tools.js'],
 'background-offer-asks-again-after-failure':["if(failed)send({kind:'notNow',code:'background'});","",'background.js'],
 'background-offer-calls-refusal-on':["const refused=!data.error&&backgroundOffer.step==='turn'","const refused=false&&backgroundOffer.step==='turn'",'background.js'],
 'background-offer-raw-refusal':["backgroundOffer.note=data.error||refused?ends:","backgroundOffer.note=data.error||refused?data.error||data.note:",'background.js'],
 'closing-unsaid':["if(data.closing==='finishes')return","if(false)return",'look/start.js'],
 'chain-unsaid':["if(data.chain==='mains')return","if(false)return",'look/start.js'],
 'background-offer-forgets-not-now':["!refused('background')&&",'','background.js'],
 'background-offer-turns-on-by-itself':["function paintBackgroundOffer(){\n","function paintBackgroundOffer(){if(backgroundOfferWanted()&&!backgroundOffer.step){backgroundOffer.step='look';backgroundOffer.id=++request;send({kind:'schedule',id:backgroundOffer.id,change:null})}\n",'background.js'],
 'background-offer-beside-schedule':["status.schedule==='no'&&","",'background.js'],
 'meaning-empty-silent':["const meaning=list.route==='files'&&","const meaning=false&&",'look/empty.js'],
 'meaning-empty-while-reading':["const meaning=list.route==='files'&&!inside&&!incomplete&&","const meaning=list.route==='files'&&!inside&&",'look/empty.js'],
 'meaning-empty-forgets-not-now':["if(refused('meaning'))return {text:null",'if(false)return {text:null','model-tools.js'],
 'downloads-mixed':["kindOfModel(m)===v.kind)","kindOfModel(m)===v.kind||v.kind==='pictures')",'model-tools.js'],
 'no-connection-unsaid':["const away=/","const away=/never/&&/never",'model-tools.js'],
 'system-language-not-downloaded':["||isLanguage(m)&&v.systemLanguages.includes(m.name)","",'model-tools.js'],
 'ring-late-after-downloads':['if(status)paintRing(status);','','model-tools.js'],
 'reread-unsaid':["if(savingLanguages&&status?.busy){rereading=true;paintRing(status)}",'','look/start.js'],
 'offered-language-not-first':['if(name===offered)','if(false)','model-tools.js'],
 'scan-offer-before-any-scan':['data.readWithoutHint||0','1','model-tools.js'],
 'start-home-not-first':["if(home){\n    // What the home folder holds","if(false){\n    // What the home folder holds",'look/start.js'],
 'start-home-unexplained':["names.length?t('Holds your","false?t('Holds your",'look/start.js'],
 'examples-shown-for-other-folders':["if(data.scope!==examples.scope)return;\n // A search typed","// A search typed",'look/start.js'],
 'examples-asked-while-reading':["if(data.busy||list.question||","if(list.question||",'look/start.js'],
 'examples-stop-forgotten':["if(data.stopped===true){examples.commit=null;return}","if(data.stopped===true)return;",'look/start.js'],
 'example-press-does-nothing':["ask(false,0);\n}","}",'look/start.js'],
 'places-held-offered':["if(chosen.some(f=>holds(f,p.name)))continue;","",'look/start.js'],
 'ring-always':['ring.hidden=!show;','ring.hidden=false;','look/shell.js'],
 'progress-unsaid-in-settings':["if(count.textContent!==beside)count.textContent=beside;","if(status.clock?.said)count.textContent=beside;",'look/settings.js'],
 'progress-photos-unnamed':["photos:t('Reading photos more closely'),","",'look/progress.js'],
 'progress-photos-left-unsaid':["w.photos>0&&phase!=='photos'","false",'look/progress.js'],
 'progress-long-videos-unnamed':["scenes:t('Looking through long videos'),","",'look/progress.js'],
 'progress-long-videos-left-unsaid':["w.scenes>0&&phase!=='scenes'","false",'look/progress.js'],
 'progress-listening-unnamed':["listening:t('Listening to recordings'),","",'look/progress.js'],
 'progress-behind-what-is-read':["if(phase==='walking'&&w.reading>0&&!added)phase='reading';","",'look/progress.js'],
 'progress-of-the-index-before':["if(!data?.rebuilding){","if(!data?.rebuilding||phase==='reading'){",'look/progress.js'],
 'progress-old-count-of-pictures':["w.looks>0&&phase!=='looks'","w.looks>0",'look/progress.js'],
 'progress-lives-while-paused':["moving=running&&!!(","moving=!!(",'look/progress.js'],
 'progress-lives-at-each-short-check':["||phase==='walking'&&added);","||phase==='walking');",'look/progress.js'],
 'progress-ring-dead':["ring.classList.toggle('turns',show&&(p.alive||!!load||data.forgetting==='going')&&!need&&!Move.calm());","",'look/shell.js'],
 'progress-ring-never-calm':["&&!need&&!Move.calm());","&&!need);",'look/shell.js'],
 'progress-turns-smoothly':["60%,var(--rule));animation:goesRound calc(var(--pace-open)*15) steps(24) infinite","60%,var(--rule));animation:goesRound calc(var(--pace-open)*15) linear infinite",'look/shell.css'],
 'progress-old-total-in-settings':["if(count.textContent!==beside)","if(count.textContent.split(' of ')[0]!==beside.split(' of ')[0])",'look/settings.js'],
 'progress-jumps-back':["?Math.min(data.least.left,n):n","?n:n",'look/progress.js'],
 'progress-folder-of-the-next-check':["const added=!data?.pending&&","const added=",'look/progress.js'],
 'progress-share-of-scans':["if(phase==='reading'&&left!==null","if(phase!=='recognition'&&left!==null",'look/progress.js'],
 'progress-no-share':["ring.style.setProperty('--share',String(share??0))","0",'look/shell.js'],
 'progress-folder-silent':["const step=Progress.folder(f,status);if(step)return step;","",'look/settings.js'],
 'progress-empty-not-checked':[":t('Nothing found in it')",":t('Not checked yet')",'look/settings.js'],
 'progress-all-at-once':["&&next?.folder===f.folder","",'look/progress.js'],
 'progress-before-it-is-known':["return !data.pending&&","return ",'look/progress.js'],
 'progress-drawn-anew':["  if(had&&refresh.hidden","  box.replaceChildren(explainOn(make('strong','',words),lines.join()),...[...box.childNodes].slice(1));if(had&&refresh.hidden",'look/settings.js'],
 'question-while-folded':[',#line>:not(.must))',')','look/layout.css'],
 'needs-silent':['box.hidden=!key;',"box.hidden=!key||id==='needs';",'look/shell.js'],
 'paused-start-silent':["if(data.work==='paused')return {words:","if(false)return {words:",'look/shell.js'],
 'notice-only-once-connected':["if(shared)pieces.push(intro);","if(list.assistants.some(hasAccess))pieces.push(intro);",'assistants.js'],
 'notice-not-read-aloud':["action==='connect'?intro.id+' '+detail.id:detail.id","detail.id",'assistants.js'],
 'notice-gone-once-connected':["may(a)||hasAccess(a)),all","may(a)),all",'assistants.js'],
 'notice-for-nothing':["if(shared)pieces.push(intro);","pieces.push(intro);",'assistants.js'],
 'just-connected-unsaid':["words=done?justDone(a,done):standing(a)","words=standing(a)",'assistants.js'],
 'desktop-not-told-to-restart':["a.id==='claude-desktop'?t('Restart it to finish'):","",'assistants.js'],
 'tile-cuts-the-unusual':["[a.message]??told(a.message);","[a.message]??'';",'assistants.js'],
 'tile-pale-with-access':["a.program_found||hasAccess(a)?'':' off'","a.program_found?'':' off'",'assistants.js'],
 'last-use-by-the-hour':["(new Date(now).setHours(0,0,0,0)-new Date(day).setHours(0,0,0,0))","(now-day)",'assistants.js'],
 'assistant-offered-though-connected':["&&!all.some(hasAccess)?","?",'assistants.js'],
 'assistant-offer-comes-back':["if(done&&v.used.action==='connect')dropAssistantOffer();","",'assistants.js'],
 'assistant-offer-gone-though-failed':["v.ask({client:a.id,action});","v.ask({client:a.id,action});dropAssistantOffer();",'assistants.js'],
 'led-to-card-pushed-away':["new ResizeObserver(keepLed).observe(board);","",'look/settings.js'],
 'led-to-card-pulls-back':["{led=null},{passive:true}","{},{passive:true}",'look/choices.js'],
 'assistant-offer-connects':["button(t('Connect…'),()=>showPanel('assistants'))","button(t('Connect…'),()=>send({kind:'assistants',id:++request,choice:{client:'claude',action:'connect'}}))",'assistants.js'],
 'check-again-loses-the-keyboard':['v.ask();v.used={again:true}','v.ask()','assistants.js'],
 'feedback-beginning-sent':["go.disabled=d.sending||!written()","go.disabled=d.sending||!d.text.trim()",'feedback.js'],
 'feedback-beginnings-pile-up':["rest=d.text.slice(was.length)","rest=d.text",'feedback.js'],
 'feedback-lost-when-unsent':['if(!data.error&&text===d.text)','if(text===d.text)','feedback.js'],
 'feedback-lost-when-changed':['if(!data.error&&text===d.text)','if(!data.error)','feedback.js'],
 'feedback-stuck-sending':["hear('problem',data=>refused(told(data.message)));","",'feedback.js'],
 'feedback-search-unsaid':["own&&t('Your search is in the text.')","''",'feedback.js'],
 'feedback-seen-unasked':['if(!data)return;const before','if(!data)return;send({kind:\'feedbackSeen\',ids:data.done.map(([id])=>id)});const before','feedback.js'],
 'feedback-done-forever':["filter(([id])=>!seen.includes(id))","filter(()=>true)",'feedback.js'],
 'feedback-text-replaced':["written()?d.text.trimEnd()+'\\n\\n'+start:start","start",'feedback.js'],
 'feedback-search-denied':["d.asked.length?t('No files.'):","own?t('No files.'):",'feedback.js'],
 'feedback-more-unseen':["const shown=done.slice(0,3)","const shown=done",'feedback.js'],
 'feedback-keys-lost':["text.focus({preventScroll:true});paint();","paint();",'feedback.js'],
 'feedback-takes-keyboard':["if(had)n.focus({preventScroll:true});","n.focus({preventScroll:true});",'feedback.js'],
 'feedback-hidden-by-a-page':["const known=inside||incomplete||waiting>0;","const known=inside||incomplete||partial;",'look/empty.js'],
 'feedback-over-the-chosen':["[$('canvasDock'),$('canvasActs')]","[$('canvasDock')]",'feedback.js'],
 'feedback-steps-up':["Math.max(want,beside)","want",'feedback.js'],
 'feedback-bar-wanders':["(n===$('canvasDock')?grown:0)","0",'feedback.js'],
 'feedback-bar-behind-the-file':["Math.min(Math.max(want,beside),most)","Math.max(want,beside)",'feedback.js'],
 'feedback-note-moves-the-bar':["if(!view)stood=wide;","stood=wide;",'feedback.js'],
 'feedback-measured-before':["b.classList.toggle('small',small);","Promise.resolve().then(()=>b.classList.toggle('small',small));",'feedback.js'],
 'feedback-unsaved-on-close':["  keep();const had=box()","  const had=box()",'feedback.js'],
 'feedback-kept-after-send':["d.sending=false;keep();thank(text)","d.sending=false;thank(text)",'feedback.js'],
 'feedback-draft-denies-the-search':["d.asked.unshift(...data.asked);","",'feedback.js'],
 'rule-taken-out-by-a-slip':["if(!slipped(e))press(v,b)","press(v,b)",'look/choices.js'],
 'rule-taken-out-unseen':["[...new Set([...was,...entries])]","entries",'look/choices.js'],
 'own-rule-told-as-news':['&&!edits.rules.size','','look/refresh.js'],
 'rule-held-until-settings-close':["{if(!was.includes(v))was.push(v);sendRule(folder,name,v,typed)}","{}",'look/choices.js'],
 'rule-unfit-unsaid':["data.nothing?nothingCalled(entry):''","''",'look/settings.js'],
 'rule-unsaved-shown':["edits.rules.delete(id);","",'look/settings.js'],
 'feedback-sent-twice':['if(d.sending||!written())return;','if(!written())return;','feedback.js'],
 'delete-undone-unsaid':['It cannot be undone. ','','delete-data.js'],
 'download-loses-the-keyboard':["keepKeyboard(v.card,()=>{v.act.replaceChildren(...act);v.below.replaceChildren(...below)},v.card);","v.act.replaceChildren(...act);v.below.replaceChildren(...below);",'model-tools.js'],
 'download-goes-on-unsaid':[' It goes on if you close the window.','','model-tools.js'],
 'background-battery-unsaid':['data?.fullOnBattery?','false?','background.js'],
 'restart-hides-settings':["data.settings?","false?",'letter.js'],
 'settings-open-untold':["requestPlaces();tellSettings()}","requestPlaces()}",'look/settings.js'],
 'reassurance-struck-through':[".folder.removing .path{",".folder.removing .path,.folder.removing small{",'look/settings.css'],
 'ring-moves-the-buttons':["<button id=\"ring\" type=\"button\" class=\"ring\" hidden><span class=\"mark\" aria-hidden=\"true\"></span></button><span id=\"collect\" aria-live=\"polite\"></span><button id=\"clear\" data-do=\"clear\" aria-label=\"Clear search\" title=\"Clear search\" hidden></button><button type=\"button\" id=\"narrowSearch\" aria-controls=\"clueDrawer\" aria-expanded=\"false\" data-tip=\"Filter\"></button>","<span id=\"collect\" aria-live=\"polite\"></span><button id=\"clear\" data-do=\"clear\" aria-label=\"Clear search\" title=\"Clear search\" hidden></button><button type=\"button\" id=\"narrowSearch\" aria-controls=\"clueDrawer\" aria-expanded=\"false\" data-tip=\"Filter\"></button><button id=\"ring\" type=\"button\" class=\"ring\" hidden><span class=\"mark\" aria-hidden=\"true\"></span></button>",'index.html'],
 'removal-said-kept':["What was read from it is forgotten in one of the next checks.","What was read from it stays on this computer.",'look/settings.js'],
 'forget-asks-nothing':["editing.confirmForget=true;sync();ask.ask()","send({kind:'forget'})",'look/choices.js'],
 'forget-end-unsaid':["done:t('Forgotten.')","done:''",'look/choices.js'],
 'forget-old-end-beside-the-question':["!editing.confirmForget&&(going||editing.forgetSent)","(going||editing.forgetSent)",'look/choices.js'],
 'forget-offered-before-a-check':["gate.hidden=status.index?.found!=='ok'||!status.folders?.length;","",'look/choices.js'],
 'scans-read-in-what-is-missing':["lack=chosen.filter(c=>!here.includes(c))","lack=[]",'model-tools.js'],
 'removal-said-done':[" if(f.remove)return t('Removed when you close settings, your files stay');"," if(f.remove)return t('Removed');",'look/settings.js'],
 'folder-row-no-wrap':[".folder{flex-wrap:wrap}",".folder{flex-wrap:nowrap}",'look/settings.css'],
 'two-questions-at-once':['<p id="scanOffer" class="ask"','<p id="scanOffer" class="must"','index.html'],
 'look-waits':["String(x===b));commitDisplay()});","String(x===b))});",'look/settings.js'],
 'focus-lost-on-redraw':["if(was)keepKeyboard(card,draw,card);else draw();","draw();",'look/settings.js'],
 'larger-skips-the-field':['#find .search input{font-size:var(--text-name);','#find .search input{font-size:19px;','look/layout.css'],
 'larger-skips-settings':[".setCard h2{margin:0 0 6px;font:500 var(--text-name)",".setCard h2{margin:0 0 6px;font:500 19px",'look/settings.css'],
 'more-own-marker':["#panel summary::-webkit-details-marker{display:none}","",'look/settings.css'],
 'left-out-half-said':["told(n<all.length?'some '+name:name)","told(name)",'look/choices.js'],
 'left-out-said-late':["t('*.bak or Private/'),say)","t('*.bak or Private/'))",'look/settings.js'],
 'left-out-names-kept-back':["for(const [name,names] of leftOutByDefault())list(name","for(const [name,names] of leftOutByDefault().slice(1))list(name",'look/choices.js'],
 'unread-old-answer-taken':['if(data.id!==unread.id)return;','','help.js'],
 'unread-under-every-reason':['unread.groups?.[why]','Object.values(unread.groups||{}).at(-1)','help.js'],
 'unread-rest-unsaid':['else if(group.more)','else if(false)','help.js'],
 'unread-place-lost-unsaid':['unread.opening=0;tell(told(data.error))','unread.opening=0','help.js'],
 'unread-drawn-under-the-hand':["if(f.shown===now)return;","",'help.js'],
 'gone-folder-over-the-edge':['min-width:0;margin-right:6px;overflow-wrap:anywhere;','margin-right:6px;','look/shell.css'],
 'unread-names-alike':['keepNameEnd(name,f.name);','','help.js'],
 'unread-keyboard-lost':["keepKeyboard(f.list,()=>f.list.replaceChildren(...rows));","f.list.replaceChildren(...rows);",'help.js'],
 'unread-names-left-old':["if(unread.why&&unread.of!==JSON.stringify(of))askUnread();","",'help.js'],
 'command-without-copy':["?command(part):","?command(part).slice(0,1):",'assistants.js'],
 'command-beside-its-button':["return [[line,note],line.knob];","return [[line,make('p','',message),note],line.knob];",'assistants.js'],
 'part-shuts-by-itself':["if(v.more)lead.show(true);","",'model-tools.js'],
 'help-loses-the-keyboard':["from:from&&from!==document.body&&!$('findTop').contains(from)?from:null","from:null",'look/settings.js'],
 'settings-where-none-can-be':["c==='keys'||status&&(","c==='keys'||(",'look/settings.js'],
 'one-page-button-of-its-own':[".coverage{display:flex",".coverage .act{color:var(--sub)}.coverage{display:flex",'look/settings.css'],
 'offer-over-asked-photos':["list.pictures&&list.rows.some(isImage)||list.alike.length)return false;","list.alike.length)return false;",'model-tools.js'],
 'offer-over-alike-pictures':["list.pictures&&list.rows.some(isImage)||list.alike.length)return false;","list.pictures&&list.rows.some(isImage))return false;",'model-tools.js'],
 'offer-over-a-photo-of-that-day':["[r.file?.full,r.title,photoWords(r),","[r.file?.full,r.title,",'model-tools.js'],
 'offer-counts-little-words':["w.length>=4&&!list.little?.has(w)","w.length>=4",'model-tools.js'],
 'delete-among-the-daily':[".c-delete{padding:0;background:none;box-shadow:none}","",'look/settings.css'],
 'frame-before-the-keyboard':['#panel.fresh :focus-visible{outline:none}','','look/settings.css'],
 'frame-never':["if(e.key==='Tab')panel.classList.remove('fresh')",'','look/choices.js'],
 'part-left-standing':["if(on)box.replaceChildren(","if(on&&(name==='never'||!box.childElementCount))box.replaceChildren(",'look/rows.js'],
 'first-start-promise-hidden':["const promise=()=>make('p','promise',STAYS);","const promise=()=>'';",'look/start.js'],
 'cause-unsaid':["const hit=CAUSES[code];","const hit=null;",'look/shell.js'],
 'removal-sent-at-once':["const remove=()=>{f.remove=true;","const remove=()=>{f.remove=true;send({kind:'apply',changes:[{op:'remove',folder:f.folder}]});",'look/settings.js'],
 'held-lost-on-close':['if(held.length)commitNow(held);else ',"if(held.some(a=>a.op!=='remove'))commitNow(held);else ",'look/settings.js'],
 'queued-change-lost':[' flushEdits();speakAnew();\n});','});','look/start.js'],
 'first-start-sentence':["intro.replaceChildren();\n  explainOn($('launch-title')","intro.replaceChildren(make('p','','Choose where your files are.'));\n  explainOn($('launch-title')",'look/start.js'],
 'notice-toast-again':[" // A notice is said by the line under the search and the ring's mark, not a second time in a toast.\n"," if(data.notice!==before?.notice)tell(data.notice);\n",'look/start.js'],
 'background-cost-unsaid':["'Reading stops soon after you close it'","''",'background.js'],
 'news-under-the-settings':["inset:0 0 var(--foot,0);z-index:2;overflow","inset:0 0 var(--foot,0);z-index:9;overflow",'look/settings.css'],
 'pack-need-on-the-card':["if(main?.missing)below.push(make('p','warning',told(main.missing)));","for(const m of v.items)if(m.missing&&(m===main||editing.languages.includes(m.name)))below.push(make('p','warning',told(m.missing)));",'model-tools.js'],
 'meaning-offered-though-here':[":status?.meaningReady)",":false)",'model-tools.js'],
 'reader-need-unsaid':["if(main?.missing)below.push(","if(false)below.push(",'model-tools.js'],
 'pack-counts-as-reader':["ready=v.kind==='scans'&&v.system||main?.state==='usable'","ready=v.kind==='scans'?v.system||v.items.some(m=>m.state==='usable'):main?.state==='usable'",'model-tools.js'],
 'pack-offered-without-its-program':["!m.missing&&!onComputer(v,m)&&!arriving(v,m)?[getButton(v,m)]","!onComputer(v,m)&&!arriving(v,m)?[getButton(v,m)]",'model-tools.js'],
 'pack-need-unsaid':["...packs?[make('p','',told(packs.missing))]:[],","",'model-tools.js'],
 'picture-search-off-unsaid':["if(ready&&off)below.push(","if(false)below.push(",'model-tools.js'],
 'folder-word-undescribed':["said.id='choice-note-'+i;","",'look/settings.js'],
 'half-typed-lost':[",['never',$('opens-never')?.querySelector('input')]","",'look/settings.js'],
 'folders-drawn-anew-without-the-keyboard':["const drawFolders=()=>keepKeyboard(setCard('files'),()=>$('folderChoices')?.replaceWith(folderChoices()),setCard('files'));","const drawFolders=()=>$('folderChoices')?.replaceWith(folderChoices());",'look/settings.js'],
 'unread-list-empty-at-first':["failures.shown='';refreshFailures();return","failures.shown='';return",'help.js'],
 'shortcut-switch-where-none-works':["if(['registered','available'].includes(how)){","if(how!=='instructions'){",'assistants.js'],
 'keys-only-on-asking':["if(name==='help')setCard('help')?.keys?.(true);","",'look/settings.js'],
 'switch-named-twice':["own('previews',t('Pictures of pages in the results'))","own('previews',t('Larger text'))",'look/settings.js'],
 'space-keys-under-the-settings':["for(const id of ['canvasShell','launch'])$(id).inert=on;","",'look/settings.js'],
 'typing-leaves-the-settings-open':["function askAnew(){if(panel.open)closePanel();","function askAnew(){",'look/search.js'],
 'gear-only-opens':["$('options').onclick=()=>panel.open?closePanel():showPanel();","$('options').onclick=()=>showPanel();",'look/search.js'],
 'space-keys-behind-the-settings':["||el('panel')?.open||e.target","||e.target",'look/space.js'],
 'back-goes-behind-the-settings':["if(over)closePanel();return over","return false",'letter.js'],
 'bar-leads-nowhere':["if(panel.open&&!e.target.closest?.('#options,#ring,.stepSign'))closePanel()","0",'look/choices.js'],
 'result-keys-under-the-settings':["||panel.open&&!is('seek'))return;",")return;",'letter.js'],
 'squares-hide-what-failed':["for(const kind of ['read','named','wait','bad'])for(","for(const kind of ['read','named','wait'])for(",'look/settings.js'],
 'squares-the-few-unseen':["Math.max(1,Math.round(v/by.all*n))","Math.round(v/by.all*n)",'look/settings.js'],
 'squares-all-read-too-early':["over=used-n+(by.read>0?1:0)","over=used-n",'look/settings.js'],
 'squares-read-before-any-is':["||by.all&&!by.read)rest",")rest",'look/settings.js'],
 'folders-pull-the-ways-apart':["node.classList.toggle('long',","node.classList.toggle('none',",'look/settings.js'],
 'squares-names-as-read':["(f.unread_kind||0)","0",'look/settings.js'],
 'squares-for-good':["by.wait||by.scans?'{n} without words so far'","false?'{n} without words so far'",'look/settings.js'],
 'folders-hidden-in-need':["['away','removing'].some(c=>line.classList.contains(c))||","",'look/settings.js'],
 'folders-hidden-when-touched':["||folderList.held.has(f.name)","",'look/settings.js'],
 'folders-hidden-for-one-line':["lines.length<=FOLDERS_FIRST+1","lines.length<=FOLDERS_FIRST",'look/settings.js'],
 'example-found-though-off':["classList.toggle('found',ok)","classList.toggle('found',true)",'look/finds.js'],
 'example-stays-behind-the-offer':["Finds.choose(name)","0",'look/settings.js'],
 'example-types-on-behind':["Finds.stop()","0",'model-tools.js'],
 'recordings-said-lost':["kind==='recordings'?t('New ones are not found'):","",'look/finds.js'],
 'press-between-cards-leaves':["[panel,panel.firstChild].includes(e.target)&&","",'look/choices.js'],
 'press-pulled-leaves':["pressed=false;return beside(e)&&!Float.used(e)},press:()=>{pressed=true}});","pressed=false;return beside(e)&&!Float.used(e)&&(pressed=true)},press:()=>{}});",'look/choices.js'],
 'press-does-two-things':["return beside(e)&&!Float.used(e)","return beside(e)",'look/choices.js'],
 'press-loses-half-typed':["if(typed)typed.focus();else closePanel()","closePanel()",'look/choices.js'],
 'shortcut-help-left-open':[" Popup.close();\n","",'look/settings.js'],
 'examples-over-the-head':[".stage{isolation:isolate;",".stage{",'look/finds.css'],
 'feedback-over-the-cards':[".settingsOpen #feedback:not(.open)",".settingsOpen #feedback.none",'feedback.css'],
 'offered-download-unasked':["if(m){v.offered=pick;getKind(v,m)}else paintKind(v);","paintKind(v);",'model-tools.js'],
};
const {scene,Node,html,text,tipOf}=require('./scene.cjs')(plants);
const board=require('./board.cjs')(scene);
const TWO=[{folder:0,name:'/h/Docs',look:'complete',omitted:[]},{folder:1,name:'/h/Old',look:'complete',omitted:[]}];
test('the still ring stands beside settings only while something is waiting or running, and on pointing says what goes on and that one can search',()=>{
 const s=scene(),ring=s.els.ring;
 assert.equal(ring.hidden,true,'nothing waits: no ring');
 s.window.letter({...s.status,busy:true,run:{work:'recognition'},chain:'reading',closing:'stops',files:{listed:15217,waiting:{reading:0,recognition:4519}}});
 assert.equal(ring.hidden,false);
 assert.equal(tipOf(ring),'Reading scans and photos\nYou can search already');assert.equal(ring.textContent,'','the number stands in what it opens');
 assert.equal(ring.classList.contains('needs'),false,'no mark while all is well');
 s.window.letter({...s.status,files:{listed:9,waiting:{reading:3,recognition:0}}});
 s.ask('rechnung');assert.equal(ring.hidden,false,'files still to read, also during a search');
 s.window.letter(s.status);assert.equal(ring.hidden,true,'gone when nothing is left');
 for(const more of [{download:{name:'eng',bytes:5,size:10,left:null,stops:true}},{forgetting:'going'}]){s.window.letter({...s.status,...more});assert.equal(ring.hidden,false,JSON.stringify(more))}
});
test('the buttons of the search bar keep their place while the ring and its words come, change and go',()=>{
 // In the order of the page, which is the one of the keyboard; the arrows are put before the filter as the window starts.
 assert.match(text('letter.js'),/\$\('narrowSearch'\)\.before\(toBack,toForward\)/);
 const line=html.slice(html.indexOf('<div class="search">'));
 const order=[...line.slice(0,line.indexOf('</div>')).matchAll(/<(input|button)[^>]*?(?: id="(\w+)"|>)/g)].map(m=>m[2]||m[1]).flatMap(id=>id==='narrowSearch'?['back','forward',id]:[id]);
 // One line: the field takes what the others leave, so each stands as far from the end as those after it are wide.
 const css=text('look/layout.css')+text('look/search.css')+text('look/shell.css');assert.match(css,/#find \.search input\{[^}]*width:0;flex:1/);assert.doesNotMatch(css,/#(ring|clear|narrowSearch|options)[^{}]*\{[^}]*(?<!-)order:/);
 const places=ring=>{const out={};let end=0;for(const id of [...order].reverse()){end+=id==='ring'?ring:32;out[id]=end}return ['clear','back','forward','narrowSearch','options'].map(id=>[id,out[id]])};
 for(const ring of [32,90,210])assert.deepEqual(places(ring),places(0),'with a ring of '+ring);
 assert.equal(order[0],'input');assert.equal(order.at(-1),'options');
});
// The pop-up the ring opens: its title, its line and its buttons.
const popped=s=>s.run('document').body.all().find(n=>n.classList.contains('popup'));
const pressRing=s=>{s.run("$('ring').onclick()");return popped(s).querySelectorAll('button')};
test('what needs the person stands in one short line with its act; the ring marks only what no line says',()=>{
 const s=scene(),line=s.els.needs,words=()=>line.querySelector('span').textContent;
 s.window.letter({...s.status,pending:true});
 assert.equal(s.els.ring.hidden,false);assert.equal(s.els.ring.classList.contains('needs'),false,'the line says it already');assert.equal(line.hidden,false);
 assert.equal(words(),'Your folders need a check');
 line.querySelectorAll('button').find(b=>b.textContent==='Check now').click();assert.deepEqual(s.sent.at(-1),{kind:'refresh'});
 s.window.letter({...s.status,notice:'The drive could not be read.'});
 assert.equal(words(),'The last check had a problem');assert.equal(tipOf(line.querySelector('span')),'The drive could not be read.','the whole on pointing');
 assert.notEqual(s.els.message.textContent,'The drive could not be read.','not a second time in a toast');
 assert.equal(tipOf(s.els.ring).split('The last check had a problem').length,2,'the ring says it once');
 for(const more of [{index:{found:'damaged'}},{last:{reason:'died'}},{index:{found:'missing'}}]){
  s.window.letter({...s.status,...more});assert.equal(line.hidden,false,JSON.stringify(more));assert.ok(words().split(' ').length<=6,words());
 }
 s.window.letter({...s.status,busy:true,run:{work:'reading'},pending:true});assert.equal(line.hidden,true,'not while a check runs');
 const t=scene();t.window.letter({...t.status,readerWait:{pages:3,windows:false,install:null},files:{listed:9,waiting:{reading:0,recognition:3}}});
 assert.equal(t.els.ring.classList.contains('needs'),true,'a missing reader marks the ring');
 const set=pressRing(t).find(b=>b.textContent==='Set up');t.run('var went;toCard=name=>{went=name}');set.click();assert.equal(t.run('went'),'scans','and leads to where scans are read');
});
test('a folder says how it is under its name, and what can be done with it is described by that',()=>{
 const s=board(),line=s.all('.folder')[0],said=line.querySelector('small');
 assert.equal(said.textContent,'');s.tell({folders:[{...TWO[0],look:'not-seen',last:'2026-01-01T00:00:00Z'}]});
 assert.equal(s.all('.folder')[0],line,'the row stays');assert.equal(said.textContent,'Can’t be reached');assert.equal(said.hidden,false);assert.ok(line.classList.contains('away'));
 const step=s.named('Check again',line);assert.ok(step.attrs['aria-describedby'].split(' ').includes(said.id));assert.match(tipOf(said),/Connect its drive/);
 step.click();assert.deepEqual(s.sent.at(-1),{kind:'refresh'});
});
// What stands in the line under the search: the page's order and the rule of look/shell.css, for the start (home) or over results.
const lineShown=(s,home=true)=>{
 const order=[...html.slice(html.indexOf('<div id="line"')).matchAll(/<p id="(\w+)"(?: class="(\w+)")?/g)].slice(0,11).map(m=>({id:m[1],cls:m[2]||''}));
 assert.ok(text('look/shell.css').includes('#line>.must:not([hidden])~p,#line>.ask:not([hidden])~.ask,#work.home #meaningOffer,#work:not(.home) .ask,#work:not(.start) #examples{display:none}'),'the rule read here is the one of the page');
 const said=order.filter(o=>!s.els[o.id].hidden);
 return said.filter((o,i)=>!said.slice(0,i).some(b=>b.cls==='must'||b.cls==='ask'&&o.cls==='ask')&&(o.cls==='must'||(home?o.cls==='ask':o.id==='meaningOffer'))).map(o=>o.id);
};
test('one line at a time under the search, in the order of use: what must be acted on, then one question',()=>{
 const s=scene(),all=['needs','spaceTrouble','folderGone','readerOffer','languageOffer','scanOffer','updateLine','backgroundOffer','mailOffer','assistantOffer'];
 for(const id of [...all,'meaningOffer'])s.els[id].hidden=false;
 for(const [i,id] of all.entries()){
  assert.deepEqual(lineShown(s),[id],'on the start screen');assert.deepEqual(lineShown(s,false),[i<3?id:'meaningOffer'],'over results only what must be acted on, else the question about meaning');s.els[id].hidden=true;
 }
 assert.deepEqual(lineShown(s),[]);assert.match(text('look/layout.css'),/not\(\.start\) :is\(#findLines>:not\(#line\),#line>:not\(\.must\)\)\{display:none\}/,'folded, only what must be acted on');
});
test('settings take effect at once; a removed folder is held with Undo and sent only when the settings close',()=>{
 const s=board({folders:TWO}),{applies,panel}=s;
 assert.doesNotMatch(panel.textContent,/null|undefined/,'a part not shown leaves nothing behind');
 s.press('Dark');assert.deepEqual(applies().at(-1).display.look,{appearance:'dark',larger:false,previews:true,language:'system'},'the look at once');
 s.saved();assert.equal(panel.open,true,'the settings stay open');
 s.flip('Read faster');assert.deepEqual(applies().at(-1).changes,[{op:'pace',pace:'full'}]);
 const n=applies().length;s.flip('Read faster');assert.equal(applies().length,n,'one save at a time');
 s.saved();assert.deepEqual(applies().at(-1).changes,[{op:'pace',pace:'gentle'}],'the next goes after it');s.saved();
 const held=applies().length;s.menu(1,'Remove');s.run('refreshPanel()');
 const gone=()=>s.all('.removing');assert.equal(gone().length,1);assert.ok(s.named('Undo',gone()[0]),'struck through, with Undo');assert.equal(s.at().textContent,'Undo','which has the keyboard');
 s.press('Light');s.saved();assert.equal(gone().length,1,'still held after another change');
 assert.equal(applies().length,held+1,'nothing of it sent while the settings are open');
 s.run('closePanel()');assert.deepEqual(applies().at(-1).changes,[{op:'remove',folder:1}],'sent when they close');
 const t=board({folders:TWO});t.menu(1,'Remove');t.press('Undo');assert.equal(t.all('.removing').length,0);
 t.run('closePanel()');assert.equal(t.applies().length,0,'an undone removal sends nothing');
});
test('a change made with the keyboard in settings leaves the focus on the same control, and what is half typed stays',()=>{
 const s=board({folders:TWO}),dark=s.press('Dark');s.saved();
 s.tell({displayRevision:'2',look:{appearance:'dark',larger:false,previews:true}});
 assert.ok(s.at()!==dark&&s.panel.contains(s.at())&&s.at().textContent==='Dark','Dark keeps the focus after its card is drawn again');
 s.menu(1,'Leave something out here…');const field=s.at();assert.equal(field.name,'input');field.value='Priv';
 s.tell({displayRevision:'2',look:{appearance:'dark',larger:false,previews:true},revision:'2',folders:TWO.map(f=>f.folder?f:{...f,omitted:['x/']})});
 assert.ok(s.at()!==field&&s.at().name==='input'&&s.panel.contains(s.at()),'the field is still open and has the keyboard');assert.equal(s.at().value,'Priv');
 // And also once the keyboard has gone on to something else.
 s.flip('Read faster');s.knob('Read faster').focus();s.window.letter({...s.status,revision:'8',folders:TWO});s.window.letter({kind:'applied',id:s.run('saving'),saved:1});
 assert.deepEqual(s.all('.folder').map(n=>n.querySelector('.omissions').querySelector('input').value),['','Priv']);
 s.press('Change');const rule=s.panel.all().find(n=>n.id==='opens-never').querySelector('input');rule.focus();rule.value='*.ba';s.tell({revision:'9'});
 assert.equal(s.at().value,'*.ba','what is never read, too');
});
test('larger type reaches every part: its six text sizes grow, and a line of signs and names grows as a whole',()=>{
 const css=text('look/values.css').replace(/\/\*[\s\S]*?\*\//g,''),sizes=on=>Object.fromEntries([...css.matchAll(/([^{}]*)\{([^{}]*)\}/g)].filter(m=>m[1].trim()===on).flatMap(m=>[...m[2].matchAll(/(--text[\w-]*):([\d.]+)px/g)].map(x=>[x[1],+x[2]])));
 const plain=sizes(':root,.grows,.measured.plain'),larger=sizes(':root.larger');assert.equal(Object.keys(plain).length,6);
 for(const [k,v] of Object.entries(plain))assert.ok(larger[k]>=v*1.12,k+' grows with larger type');
 assert.match(css,/:root\.larger \.grows\{zoom:1\.15\}/);
 
 for(const f of ['look/settings.css','look/finds.css','look/rows.css'])for(const [,how] of text(f).matchAll(/font(?:-size)?:([^;}]*)/g))assert.ok(/var\(--text|inherit/.test(how),f+' '+how);
 for(const id of ['line','examples','spaceTabs','canvasDock'])assert.match(html,new RegExp('id="'+id+'"[^>]*class="grows"'),id);
 for(const [what,file,at] of [['the tooltip','look/base.css','#tip'],['the search field','look/layout.css','#find .search input'],['the name of a card','workspace.css','.spaceGrip'],['the name of a group','workspace.css','.groupName']])
  assert.match(text(file).split('\n').find(l=>l.startsWith(at+'{')),/font(-size)?:[^;}]*var\(--text/,what);
});
test('rows, the state of the reading and long names break instead of running into their buttons',()=>{
 const css=(text('look/settings.css')+text('look/finds.css')+text('look/rows.css')).replace(/\/\*[\s\S]*?\*\//g,'');
 const rule=sel=>Array.from(css.matchAll(/([^{}]*)\{([^{}]*)\}/g)).filter(m=>m[1].split(',').some(x=>x.trim()===sel)).map(m=>m[2]).join(';');
 for(const on of ['.folder','.coverage','.addRow','.never','.kindHead','.left .bar','.askFirst .bar'])assert.match(rule(on),/flex-wrap:wrap/,on);
 assert.match(rule('.rowName'),/overflow-wrap:anywhere/);
});
test('a removal held until Settings close says so in its word, and on pointing what happens to what was read',()=>{
 const s=board();s.menu(0,'Remove');const word=s.all('.folder')[0].querySelector('small');
 assert.equal(word.textContent,'Removed when you close settings, your files stay','not “Removed” before it is saved');
 assert.match(text('look/settings.css'),/\.folder\.removing \.path\{text-decoration:line-through/,'the line goes through the name');
 assert.doesNotMatch(text('look/settings.css'),/\.removing (small|\.rowName)[^{]*\{[^}]*line-through/,'not through that');
 const stays=/no longer searched.*What was read from it is forgotten in one of the next checks[.]/i;
 assert.match(tipOf(word),stays,'what becomes of it');assert.match(tipOf(word),/Your files stay/);
 const t=board({folders:[{...TWO[0],look:'leaving'}]});assert.match(tipOf(t.all('.folder')[0].querySelector('small')),stays,'nor once it was removed');
 assert.match(tipOf(word),/If you close the whole window first, the folder stays/);
});
test('forgetting deleted files says first what goes and what stays, then how it ended',()=>{
 const ok={index:{found:'ok'},folders:TWO,work:'paused'},s=board(ok),asked=()=>s.sent.filter(m=>m.kind==='forget').length;
 const lead=s.press('Forget deleted files…'),box=s.all('.forgetControl')[0],ask=box.querySelector('.askFirst');
 assert.equal(asked(),0,'nothing goes before the second press');
 for(const w of [/text of deleted files and earlier versions by itself after one to two weeks/,/a month when many files go at once/,/isn’t connected stay searchable/,/Backups/])assert.match(ask.textContent,w);
 assert.equal(s.at().textContent,'Cancel','the keyboard stands on the way back');s.press('Cancel');assert.equal(asked(),0);assert.equal(s.at(),lead);
 s.press('Forget deleted files…');s.press('Forget now');assert.equal(asked(),1,'also while reading is paused');
 const note=()=>box.querySelector('p[role=status]')?.textContent??box.kids.at(-1).textContent;
 assert.equal(note(),'Forgetting…');assert.equal(lead.disabled,true,'once');
 for(const [how,said] of [['done',/^Forgotten[.]$/],['later',/^Not everything could go yet[.]/],['room',/not enough free space/],['failed',/^That didn’t work[.]/]]){s.tell({forgetting:how});assert.match(note(),said)}
 assert.equal(lead.disabled,false);
 s.press('Forget deleted files…');assert.equal(note(),'','the last ending is no answer to the new question');
});
test('there is nothing to forget before a first check',()=>{
 for(const none of [{index:{found:'none'},folders:TWO},{index:{found:'ok'},folders:[]}]){const s=board(none);assert.equal(s.all('.forgetControl')[0].hidden,true)}
});
test('with reading paused one line says so with Resume, and the ring beside it carries no mark of its own',()=>{
 const s=scene();s.window.letter({...s.status,work:'paused'});
 const box=s.els.needs;assert.equal(s.run('needsOf(status)')?.words,'Reading is paused, new files can’t be found','not silent while paused'); // the line being shown is its own test
 assert.equal(box.kids[0].textContent,'Reading is paused, new files can’t be found');assert.match(tipOf(box.kids[0]),/New and changed files can’t be found meanwhile/);
 const resume=box.kids[1];assert.equal(resume.textContent,'Resume');resume.click();
 assert.deepEqual(s.sent.filter(m=>m.kind==='apply').at(-1).changes,[{op:'work',state:'on'}]);
 assert.equal(s.els.ring.hidden,false);assert.equal(s.els.ring.classList.contains('needs'),false,'said once');
 s.window.letter({...s.status,work:'on'});assert.equal(box.hidden,true,'gone once reading goes on');
});
test('what opens in the settings opens under its button: its state said, drawn afresh each time, and in a place that is there',()=>{
 const s=board({files:{listed:9,waiting:{reading:0,recognition:0},failed:{Damaged:2}}});s.models([{name:'eng',purpose:'Read English text with Tesseract.',size:1,licence:'x',source:['x'],state:'usable',digest:'a'}]);
 s.run('globalThis.did=[]');const lead=s.run("opens('More','more',()=>{did.push('open');return make('p','','.')},()=>did.push('shut'))"),box=lead.box;
 for(const [open,said] of [[true,'open'],[false,'open,shut'],[true,'open,shut,open']]){lead.click();assert.deepEqual([box.hidden,lead.attrs['aria-expanded'],s.run('did.join()')],[!open,String(open),said])}
 assert.match(text('look/settings.css'),/#panel summary\{list-style:none\}#panel summary::-webkit-details-marker\{display:none\}/,'no ▶ of its own');
 const leads=s.all('button').filter(b=>b.attrs['aria-controls']);assert.deepEqual(leads.map(b=>b.id),['open-failures','open-never','open-languages','open-delete']);
 for(const b of leads){const to=s.all('div').find(n=>n.id===b.attrs['aria-controls']);assert.ok(to,b.id);assert.equal(to.hidden,true);b.click();assert.equal(to.hidden,false);assert.ok(to.childElementCount>0,b.id+' is not empty')}
 s.press('Dark');s.saved();s.tell({revision:'2',languages:['eng'],folders:TWO,files:{listed:9,waiting:{reading:0,recognition:0},failed:{Damaged:2}}});
 for(const b of ['open-failures','open-never','open-languages','open-delete'])assert.equal(s.all('button').find(n=>n.id===b).attrs['aria-expanded'],'true',b+' stays open while things change');
});
test('each switch of the settings says by its name what it does, and no two can be mixed up',()=>{
 const s=board();s.tellShortcut({backend:'kde',status:'available',message:'x'});
 s.models([['embeddinggemma-2'],['granite-speech-5']].map(([name])=>({name,purpose:'x',size:1,licence:'x',source:['x'],state:'usable',digest:'a'})));
 const all=s.all('input').filter(n=>n.attrs.role==='switch'),names=all.map(n=>n.attrs['aria-label']);
 assert.deepEqual(names,['Read new files','Also when JustSearch is closed','Read faster','What pictures show','Speech in recordings','Larger text','Pictures of pages in the results','Open JustSearch from anywhere with Ctrl+Alt+J']);
 assert.deepEqual(s.card('reading').querySelectorAll('.formRow').map(n=>n.querySelector('span').textContent),['Read new files','Also when JustSearch is closed','Read faster']);
 for(const n of s.all('.whole'))assert.equal(n.name,'label','the whole row presses its switch');
});
test('what can be pressed in the settings has one look, said once',()=>{
 const rules=f=>Array.from(text(f).replace(/\/\*[\s\S]*?\*\//g,'').matchAll(/([^{}]*)\{([^{}]*)\}/g)).map(m=>[m[1].trim(),m[2]]),color=how=>/(^|;)color:([^;]*)/.exec(how)?.[2];
 assert.deepEqual(rules('look/rows.css').filter(([on,how])=>/^\.act|button/.test(on)&&color(how)).map(([on,how])=>[on,color(how)]),[['.act','var(--accent)'],['.act.quiet','var(--sub)'],['.askFirst .bar button:not(.primary)','var(--accent)']]);
 assert.deepEqual(rules('look/settings.css').filter(([on,how])=>/\.act|button/.test(on)&&!/^\.looks|\.places/.test(on)&&color(how)).map(([on])=>on),['#options[aria-pressed=true]:is(button,:hover)']);
 const s=board({files:{listed:9,waiting:{reading:0,recognition:0},failed:{Damaged:2}}});s.models([{name:'granite-speech-5',purpose:'x',size:1,licence:'x',source:['x'],state:'not asked',digest:'a'}]);s.tellShortcut({backend:'gnome',status:'instructions',message:'x'});
 for(const b of s.all('button'))assert.ok(['act','sign','chip','primary'].some(c=>b.classList.contains(c))||['.looks','.askFirst','.places','.kindHead'].some(q=>s.all(q).some(n=>n.contains(b))),'a button of its own look: '+(b.attrs['aria-label']||b.textContent));
});
test('the settings are a place in the window: the Space steps back with its keys, and they are left as one came, or by searching',()=>{
 const s=board(),{els,panel}=s,open=()=>[panel.open,panel.hidden,els.canvasShell.inert,els.launch.inert,els.app.classList.contains('settingsOpen'),els.options.attrs['aria-expanded']].join(),IN='true,false,true,true,true,true',OUT='false,true,false,false,false,false';
 els.findTop.contains=()=>false;assert.equal(open(),IN);assert.equal(s.at(),panel);
 const key=(k,more={})=>s.key(k,{target:panel,...more});
 key('Escape');assert.equal(open(),OUT);els.options.onclick();assert.equal(open(),IN);els.options.onclick();assert.equal(open(),OUT,'the gear leads out too');
 key(',',{ctrlKey:true});assert.equal(open(),IN);key(',',{ctrlKey:true});assert.equal(open(),OUT);
 // What is typed is searched for, and the results are seen.
 s.show();s.input.value='rent';for(const f of s.input.handlers.input)f({});assert.equal(open(),OUT);
 // Anything pressed in the bar leads out, but the gear and the ring, which do that themselves.
 s.show();const press=on=>{for(const f of els.findTop.handlers.click)f({target:{closest:q=>q.includes(on)||/button/.test(q)?{}:null}})};press('#ring');assert.equal(open(),IN);press('#spaces');assert.equal(open(),OUT);
 // The keys of the results stay with the results.
 s.input.value='rent';s.ask('rent');s.answer([s.row('/h/a.txt'),s.row('/h/b.txt')]);s.show();const n=s.sent.length;key('Enter',{ctrlKey:true});key('ArrowDown',{target:s.doc.body});assert.equal(s.sent.length,n);assert.equal(open(),IN);
 // Nor do those of the Space, which nobody sees: Ctrl+A there chooses every card.
 s.run('globalThis.went=0;Surface.all=()=>went++');const all=()=>{for(const f of s.doc.handlers.keydown)f({key:'a',ctrlKey:true,target:{closest:()=>null},preventDefault(){},stopPropagation(){}});return s.run('went')};assert.equal(all(),0);
 // Back leaves them, and nothing else.
 s.run('Steps.back()');assert.equal(open(),OUT);assert.equal(all(),1);s.show();
 key('k',{ctrlKey:true});assert.equal(open(),OUT,'the way to the search field leads out');
});
test('each square stands for the same share of the files in the colour of what became of them, and what the colours mean stands under them',()=>{
 const s=board(),box=s.panel.querySelector('.squares');Object.assign(box,{clientWidth:570,clientHeight:74});
 const look=files=>{s.tell({files:{waiting:{reading:0,recognition:0},failed:{},...files}});const all=box.kids[0].kids.map(n=>n.attrs.class),of=k=>all.filter(c=>c===k).length;return [all.length,of('read'),of('named'),of('wait'),of('bad')]};
 const key=()=>s.panel.querySelector('.key').kids.filter(n=>!n.hidden).map(n=>n.textContent);
 assert.deepEqual(look({listed:null}),[300,0,0,0,0]);assert.deepEqual(look({listed:1000}),[300,300,0,0,0]);assert.deepEqual(key(),[],'one colour says itself');
 assert.deepEqual(look({listed:1000,waiting:{reading:500}}),[300,150,0,150,0]);assert.deepEqual(key(),['Read','500 still to read']);
 // The few are seen too, whatever is left for the others.
 assert.deepEqual(look({listed:1e6,waiting:{reading:1},failed:{Damaged:1},without_text:1}),[300,297,1,1,1]);assert.deepEqual(look({listed:1e6,waiting:{reading:999999}}),[300,1,0,299,0]);
 assert.deepEqual(look({listed:1000,waiting:{reading:998},failed:{Damaged:2}}),[300,0,0,299,1]);assert.deepEqual(look({listed:3,waiting:{reading:1},failed:{Damaged:1},without_text:1}),[300,0,100,100,100]);
 // Without words are those that were read and have none, and those of a kind that isn't read. Scans that wait are among them so far.
 // What has a record counts as findable, also when it couldn’t be read or has no words: the numbers of a real check, 31 read, 20 of a kind that isn’t, 20 damaged.
 assert.deepEqual(look({listed:71,findable_by_words:51,unread_kind:20,failed:{Damaged:20}}),[300,130,85,0,85]);assert.deepEqual(key(),['Read','20 without words','20 couldn’t be read']);
 // None read yet, none looks read, whatever rounding leaves over.
 assert.equal(look({listed:9,unread_kind:1,waiting:{reading:4},failed:{Damaged:4}})[1],0);
 assert.deepEqual(look({listed:1000,findable_by_words:900,unread_kind:80,not_on_this_machine:20,without_text:200}),[300,210,90,0,0]);assert.deepEqual(key(),['Read','300 without words']);
 assert.deepEqual(look({listed:1000,findable_by_words:400,without_text:100,waiting:{reading:600,recognition:5000}}),[300,90,30,180,0]);assert.deepEqual(key(),['Read','600 still to read','100 without words so far']);
 const named=s.panel.querySelector('.key').querySelector('.named');assert.match(tipOf(named),/found by their name\.$/);
 s.models([{name:'embeddinggemma-2',purpose:'x',size:1,licence:'x',source:['x'],state:'usable',digest:'a'}]);s.tell({files:{listed:1000,waiting:{},without_text:100}});assert.match(tipOf(named),/photos and videos also by what they show\.$/);
 look({listed:1000,failed:{Damaged:3}});assert.deepEqual(key(),['Read','3 couldn’t be read']);
});
test('of many folders the first are seen; one that needs something, or that was touched here, always is',()=>{
 const many=n=>Array.from({length:n},(_,i)=>({folder:i,name:'/h/F'+i,look:'complete',omitted:[]})),seen=s=>s.all('.folder').filter(n=>!n.hidden).map(n=>n.folder.slice(4)).join(''),more=s=>s.named('Show '+s.all('.folder').filter(n=>n.hidden).length+' more');
 const six=board({folders:many(6)});assert.equal(seen(six),'012345','nothing is hidden for one line');
 const list=many(9);list[7]={...list[7],look:'not-seen',last:'2026-01-01T00:00:00Z'};const s=board({folders:list});assert.equal(seen(s),'012347');assert.ok(more(s));
 // What happens to one while the settings are open shows at once.
 list[8]={...list[8],noLongerHere:true};s.tell({folders:[...list]});assert.equal(seen(s),'0123478');list[8]={...list[8],noLongerHere:false};s.tell({folders:[...list]});assert.equal(seen(s),'012347');
 s.menu(7,'Remove');s.press('Undo');list[7]={...list[7],look:'complete'};s.tell({folders:[...list]});assert.equal(seen(s),'012347','it was just touched');
 const long=()=>s.panel.querySelector('.groups').classList.contains('long');assert.equal(long(),false);more(s).click();assert.equal(seen(s),'012345678');assert.equal(long(),true,'the card beside it keeps its own height then');assert.equal(more(s),undefined);assert.equal(s.at(),s.all('.folder')[5].more,'the keyboard goes on at the first that came');
 s.run('closePanel()');s.show();assert.equal(seen(s),'01234');
 // One that was added is seen, wherever its name puts it.
 s.tell({folders:many(10),revision:'2'});assert.equal(seen(s),'0123456789');
});
test('each way of searching shows its example: what is typed, and the file it finds, or why it can’t be found now',()=>{
 const item=(name,state)=>({name,purpose:'x',size:1e6,licence:'x',source:['x'],state,digest:name}),s=board();s.run('Move.calm=()=>true');
 const stage=()=>({typed:s.panel.querySelector('.stageBar').textContent,why:s.panel.querySelector('.stageWhy').textContent,found:s.all('.thing').filter(n=>n.classList.contains('found')).map(n=>/t-(\w+)/.exec(n.className)[1]),pale:s.all('.thing').filter(n=>n.classList.contains('cannot')).map(n=>/t-(\w+)/.exec(n.className)[1]),shown:s.all('.way').filter(n=>n.classList.contains('shown')).map(n=>n.example.textContent),pressed:s.all('.way').map(n=>n.example.attrs['aria-pressed']).join()});
 s.models([item('ppocr6-small','not asked'),item('bekko-a8m','usable'),item('embeddinggemma-2','usable'),item('granite-speech-5','usable')]);
 assert.deepEqual(stage(),{typed:'heating costs',why:'',found:['meaning'],pale:['scans'],shown:['Search by meaning'],pressed:'false,true,false,false'});
 s.press('Text in scans');assert.deepEqual(stage(),{typed:'birth certificate',why:'Not found without its download',found:[],pale:['scans'],shown:['Text in scans'],pressed:'true,false,false,false'});
 // A press on what switches it shows its example too, and what the switch does to it.
 s.card('pictures').click();assert.deepEqual(stage().found,['pictures']);const off=on=>s.run(`for(const k of ['pictures','recordings'])kindViews[k].stands='${on?'on':'off'}';Finds.paint()`);off();assert.deepEqual([stage().found,stage().why,stage().pale],[[],'Not found while this is off',['scans','pictures','recordings']]);
 // Recordings already heard are still found.
 s.press('Speech in recordings');assert.equal(stage().why,'New ones are not found');off(true);assert.deepEqual([stage().found,stage().typed],[['recordings'],'see you Friday']);
 // Each sentence says what is typed there, and an offer from elsewhere shows its own.
 for(const way of s.all('.way')){way.example.click();assert.ok(way.querySelector('small').textContent.toLowerCase().startsWith('“'+stage().typed.toLowerCase()+'”'),stage().typed)}
 s.run("showPanel('scans')");assert.equal(stage().typed,'birth certificate');assert.equal(s.at(),s.card('scans'));
 // Typed letter by letter when another one is chosen, and stopped by leaving.
 s.run('Move.calm=()=>false;globalThis.stopped=0;clearInterval=()=>stopped++');s.press('Search by meaning');const tick=s.window.every.at(-1)[0];assert.equal(stage().typed,'');tick();tick();assert.equal(stage().typed,'he');assert.deepEqual(stage().found,[]);for(let i=0;i<11;i++)tick();assert.deepEqual([stage().typed,stage().found],['heating costs',['meaning']]);
 const n=s.run('stopped');s.run('closePanel()');assert.ok(s.run('stopped')>n);
});
test('a press on the ground beside the cards leaves the settings as the × does; a near miss, a pull or a press that closes something else doesn’t',()=>{
 const s=board({folders:TWO}),{panel}=s;panel.clientWidth=1000;
 const press=(target,{from=[20,300],to=from,over=to,used=false,button=0}={})=>{const e=([x,y])=>({button,buttons:1,pointerId:1,target,clientX:x,clientY:y,preventDefault(){},stopPropagation(){}}),down=e(from),tell=(k,at)=>{for(const f of [...s.window.on[k]||[]])f(e(at))};if(used)s.run('globalThis.useIt=e=>Float.use(e)')(down);for(const f of panel.handlers.pointerdown)f(down);if(over!==from)tell('pointermove',over);tell('pointermove',to);tell('pointerup',to);for(const f of panel.handlers.click)f({target,clientX:to[0],clientY:to[1]});const open=panel.open;if(!open)s.show();return open?'open':'left'};
 const board_=panel.querySelector('.board'),head=panel.querySelector('.boardTop');
 for(const near of [board_,head,s.card('files'),s.card('finds')])assert.equal(press(near),'open');
 assert.equal(press(panel,{from:[1005,300]}),'open','the scroll bar');assert.equal(press(panel,{to:[90,300]}),'open','it pulled');assert.equal(press(panel,{over:[90,300],to:[20,300]}),'open','it pulled there and back');assert.equal(press(panel,{to:[22,301]}),'left','a hand that shakes');assert.equal(press(panel,{used:true}),'open','it closed a menu');assert.equal(press(panel,{button:2}),'open');
 assert.equal(press(panel),'left');assert.equal(press(panel.children[0]),'left');
 // It is the same leaving as the ×, once, so what is held goes the same way.
 s.run('globalThis.left=0;closePanel=(f=>(...a)=>{left++;return f(...a)})(closePanel)');assert.equal(press(panel),'left');assert.equal(s.run('left'),1);
 // Words half typed would be lost, also where the keyboard has gone on from them: they get it back.
 s.menu(0,'Leave something out here…');const field=s.at();field.value='Priv';for(let i=0;i<2;i++){panel.focus();assert.equal(press(panel),'open');assert.equal(s.at(),field)}
 field.value='';assert.equal(press(panel),'left');
});
test('a download offered elsewhere opens its card with the question what it costs, and fetches nothing by itself',()=>{
 const items=[{name:'bekko-a8m',purpose:'Find files.',size:5e6,licence:'MIT',source:['models.example'],state:'not asked',digest:'b'}],s=board();s.run('closePanel()');
 s.run("reviewDownload('bekko-a8m')");assert.equal(s.panel.open,true);assert.equal(s.at(),s.card('meaning'));s.models(items);
 assert.match(s.card('meaning').textContent,/Up to 5 MB/);assert.equal(s.at().textContent,'Cancel');assert.equal(s.sent.some(m=>m.kind==='fetchModel'),false);
 s.press('Cancel');s.models(items);assert.doesNotMatch(s.card('meaning').textContent,/Up to/,'asked once');
});
test('the help stands among the settings: F1 leads to it from anywhere with all keys shown, and the keyboard goes back',()=>{
 const s=board();s.run('closePanel()');const {panel}=s;
 const from=s.run("document.createElement('button')");Object.defineProperty(from,'isConnected',{value:true});from.focus();
 s.key('F1');assert.equal(panel.open,true);assert.equal(s.at(),s.card('help'),'so that it can be read on from there');assert.equal(s.card('keys').hidden,false);
 assert.equal(s.named('All keys').attrs['aria-expanded'],'true');s.run('closePanel()');assert.equal(panel.open,false);assert.equal(s.at(),from,'where it was');
 s.show();assert.equal(s.card('keys').hidden,true,'only when asked for');s.press('All keys');assert.equal(s.card('keys').hidden,false);s.press('All keys');assert.equal(s.card('keys').hidden,true);
 s.key('F1');assert.equal(s.card('keys').hidden,false,'out of the settings too');s.run('closePanel()');
 // Not installed there is nothing to say on assistants, the shortcut and deleting. Before a state is known, or where the search couldn't start, only the help is there.
 const cards=t=>Object.keys(t.run('panel.parts.cards')).sort();
 const t=scene();t.run('showPanel()');assert.deepEqual(cards(t),['files','finds','help','keys','look','meaning','pictures','reading','recordings','scans']);
 const u=scene();u.run('status=undefined;showPanel()');assert.deepEqual(cards(u),['help','keys']);assert.match(u.els.panel.textContent,/^Help/);assert.equal(u.run('setCard')('keys').hidden,false);assert.equal(u.run('settingsTold'),false,'reading the help changes no setting');
 u.window.letter(u.status);assert.ok(cards(u).includes('files'),'and the rest as soon as the search has started');
});
test('what is left out everywhere is said in a few words, passwords and keys among them; its names stand sorted when asked',()=>{
 const source=fs.readFileSync(p('../../../../settings/src/lib.rs'),'utf8'),keys=source.match(/const KEY_FILES: &str = ("[^"]+")/)[1];
 const rust=source.replaceAll('KEY_FILES)',keys+')'),list=rust.slice(rust.indexOf('const DEFAULT_LEFT_OUT'),rust.indexOf('];',rust.indexOf('const DEFAULT_LEFT_OUT')));
 const named=[...list.matchAll(/\((\w+), "([^"]+)"\)/g)],global=named.map(m=>m[2]);assert.ok(global.length>30);
 const leftOutByDefault=['PASSWORDS','KEYS','BROWSER_DATA'].map(g=>[rust.match(new RegExp('const '+g+': &str = "([^"]+)"'))[1],named.filter(m=>m[1]===g).map(m=>m[2])]);
 assert.equal(leftOutByDefault.flatMap(g=>g[1]).length,global.length);
 const s=board({leftOutByDefault,global:['*.bak',...global]}),words=entries=>[...s.run('leftOutParts('+JSON.stringify(entries)+')')].join(', ');
 assert.deepEqual([words(global),words([...global,'*.bak','Old/']),words(global.filter(v=>v!=='*.key')),words(['.mozilla/']),words(['*.bak']),words([])],
  ['Password files of programs, Keys, Browser data','Password files of programs, Keys, Browser data, *.bak, Old/','Password files of programs, Some keys, Browser data','Some browser data','*.bak','']);
 assert.equal(words([...global,'a','b','c','d']),'Password files of programs, Keys, Browser data, 4 more');assert.equal(words(['a','b','c','d']),'4 names');
 const line=s.all('.never')[0],open=s.named('Change what is never read'),body=open.box,said=()=>line.querySelector('.chips').kids.map(n=>n.textContent);
 assert.deepEqual(said(),['Password files of programs','Keys','Browser data','*.bak'],'not a person’s own notes');assert.equal(body.hidden,true);
 open.click();assert.deepEqual(body.querySelectorAll('.bar').slice(1).map(b=>b.attrs['aria-label']),['Your own','password files of programs','keys','browser data']);
 assert.equal(body.querySelectorAll('bdi').length,global.length+1,'none is kept back');
 s.press('Include *.key again');assert.deepEqual(said(),['Password files of programs','Some keys','Browser data','*.bak'],'said at once');
});
// One folder and everywhere: the field and the names under it, as they stand now.
const LEFT=[['none',[]],['keys',['*.key','.ssh/']]],rulesOf=(s,where)=>{
 const box=()=>where==null?s.named('Change what is never read').box:s.all('.folder')[where].querySelector('.omissions');
 return {box,add(v){const f=box().querySelector('input');f.focus();f.value=v;s.press('Leave out',box())},names:()=>box().querySelectorAll('.chip').map(n=>(n.classList.contains('out')?'-':'')+n.querySelector('bdi').textContent),
  chip:v=>box().querySelectorAll('.chip').find(n=>n.querySelector('bdi').textContent===v),said:()=>box().querySelector('p').hidden?'':box().querySelector('p').textContent};
};
test('a name taken out stays in its place, struck through, and is brought back there; a press meant for what opened the list takes out none',()=>{
 for(const where of [null,1]){
  const s=board({leftOutByDefault:LEFT,global:['*.bak','.ssh/'],folders:[TWO[0],{...TWO[1],omitted:['*.bak','.ssh/']}]}),r=rulesOf(s,where),all=where==null?['*.bak','-*.key','.ssh/']:['*.bak','.ssh/'];
  s.clock.now=5000;if(where==null)s.press('Change what is never read');else s.menu(1,'Leave something out here…');
  assert.deepEqual(r.names(),all,'what is left out until told otherwise can be brought back later too, in the list for all folders');
  const hit=(v,detail)=>r.chip(v).handlers.click.forEach(f=>f({detail}));
  // The second press of a double click, and one of a hand that goes on.
  s.clock.now=5150;hit('.ssh/',2);s.clock.now=5650;hit('.ssh/',1);s.clock.now=9000;hit('.ssh/',2);assert.deepEqual(r.names(),all);
  hit('.ssh/',1);assert.deepEqual(r.names(),all.map(v=>v==='.ssh/'?'-.ssh/':v));assert.equal(s.at(),r.chip('.ssh/'),'the keyboard stays on it');assert.equal(s.at().attrs['aria-label'],'Leave out .ssh/ again');
  assert.equal(s.applies().length,0,'held until the settings close');s.tell({revision:'2'});assert.deepEqual(r.names(),all.map(v=>v==='.ssh/'?'-.ssh/':v),'also when the state comes anew');
  r.chip('.ssh/').click();assert.deepEqual(r.names(),all);s.run('closePanel()');assert.equal(s.applies().length,0,'as if nothing had been');
 }
});
test('a name to leave out is saved at once, beside whatever else is being saved, and shows as what here has it',()=>{
 for(const where of [null,1]){
  const s=board({folders:TWO}),r=rulesOf(s,where),rule=(entry,typed=true)=>[{op:'exclude',folder:where,entry,omit:true,typed}];
  const state=(names,revision)=>({revision,scope:'of '+revision,global:where==null?names:[],folders:TWO.map(f=>f.folder===where?{...f,omitted:names}:f)});
  if(where==null)s.press('Change what is never read');else s.menu(1,'Leave something out here…');
  s.press('Dark');r.add('Rezepte');const sent=s.applies().at(-1);assert.deepEqual(sent.changes,rule('Rezepte'),'not only when the settings close, and not after the other save');assert.deepEqual(r.names(),['Rezepte']);
  s.saved();assert.deepEqual(r.names(),['Rezepte'],'still there while it is on its way');
  s.tell(state(['Rezepte/'],'2'));s.window.letter({kind:'applied',id:sent.id,saved:1});assert.deepEqual(r.names(),['Rezepte/'],'a folder of this name was found');assert.equal(r.said(),'');assert.equal(s.els.message.textContent,'','the own change is not told as news');
  r.add('Rezpte');s.tell(state(['Rezepte/','Rezpte'],'3'));s.window.letter({kind:'applied',id:s.applies().at(-1).id,saved:1,nothing:true});
  assert.deepEqual(r.names(),['Rezepte/','Rezpte']);assert.equal(r.said(),'Nothing here is called Rezpte so far. The name of a folder ends in /.');
  r.add('*.old');assert.equal(r.said(),'','said of the last one only');s.window.letter({kind:'applied',id:s.applies().at(-1).id,saved:0,error:'Not saved.'});
  assert.deepEqual(r.names(),['Rezepte/','Rezpte'],'what was not saved is not shown as left out');assert.equal(r.box().querySelector('input').value,'*.old','it can be tried again');assert.equal(s.panel.querySelector('.boardError').textContent,'Not saved.');
  const n=s.applies().length;s.run('closePanel()');assert.equal(s.applies().length,n,'nothing is left to send');
 }
 // Closed before the answer comes, it is still said.
 const s=board(),r=rulesOf(s,null);s.press('Change what is never read');r.add('Privat/');s.run('closePanel()');assert.equal(s.applies().length,1);
 s.window.letter({kind:'applied',id:s.applies()[0].id,saved:1,nothing:true});assert.equal(s.els.message.textContent,'Left out. Nothing here is called Privat/ so far.');
});
test('the number of files that couldn’t be read leads to them: under each reason their names, each to be shown in its folder',()=>{
 const files={listed:900,waiting:{reading:0,recognition:0,vectors:0},failed:{'Locked with a password':25,'Too large':1}},s=board({files}),LOCKED='Show files, Locked with a password';
 assert.equal(s.sent.some(m=>m.kind==='unread'),false,'asked for only when wanted');
 const lead=s.press('26 couldn’t be read'),list=lead.box,names=()=>s.all('.path',list).map(n=>n.textContent),last=()=>s.sent.filter(m=>m.kind==='unread').at(-1);
 assert.deepEqual(list.querySelectorAll('.formRow').map(n=>n.querySelector('span').textContent+' '+n.querySelector('b').textContent),['Locked with a password 25','Too large 1'],'at once, not at the next news');
 s.press(LOCKED);assert.equal(s.at().attrs['aria-label'],'Hide files, Locked with a password','the keyboard stays where it is');assert.match(list.textContent,/Checking…/);
 const file=n=>({ticket:'unread:'+n,name:'tax-'+n+'.pdf',parent:'/h/Docs/Tax',full:'/h/Docs/Tax/tax-'+n+'.pdf'}),groups={'Locked with a password':{files:Array.from({length:23},(_,n)=>file(n)),more:2},'Too large':{files:[{...file('big'),name:'Minutes of the yearly meeting of the garden club, autumn 2019.docx'}],more:0}};
 s.window.letter({kind:'unread',id:last().id-1,groups:{}});assert.match(list.textContent,/Checking…/,'an answer to an earlier question doesn’t count');
 s.window.letter({kind:'unread',id:last().id,groups});assert.deepEqual([names().length,names().slice(0,2)],[40,['tax-0.pdf','Tax']]);assert.ok(!names().some(n=>/^Minutes/.test(n)),'only what stands under this reason');
 s.press('Show files, Too large');s.window.letter({kind:'unread',id:last().id,groups});assert.equal(list.querySelector('.nameTail').textContent,' 2019.docx','a name that has to be cut keeps its end');
 s.press(LOCKED);s.window.letter({kind:'unread',id:last().id,groups});const asked=last();
 s.press('Show more');assert.equal(names().length,46);assert.match(list.textContent,/And 2 more files[.]/);
 const show=s.press('Show folder, tax-1.pdf'),job=s.sent.at(-1);assert.deepEqual([job.kind,job.job.ticket,job.job.show],['open','unread:1',true]);
 s.window.letter({kind:'handoff',id:job.job.id,ticket:'unread:1',error:'This file is no longer at this place.'});assert.equal(s.els.message.textContent,'This file is no longer at this place.');
 // News of the reading comes every second. Without a change nothing is drawn anew under the hand; with one the list is asked for again and stays.
 s.tell();assert.equal(s.at(),show);assert.ok(s.panel.contains(show));
 s.tell({files:{...files,failed:{'Locked with a password':24}}});assert.notEqual(last().id,asked.id);assert.equal(names().length,46);assert.equal(s.at().attrs['aria-label'],'Show folder, tax-1.pdf');
 s.window.letter({kind:'unread',id:last().id,error:'The index can’t be read.'});assert.match(list.textContent,/The index can’t be read[.]/);
 s.press('Hide files, Locked with a password');assert.deepEqual(names(),[]);
 s.tell({files:{...files,failed:{}}});assert.equal(lead.hidden,true,'nothing to say, nothing there');assert.equal(list.hidden,true);
});
test('setting the shortcut by hand opens beside its button with only what this desktop needs, each command with its copy button',()=>{
 const s=board(),rust=fs.readFileSync(p('../../shortcut.rs'),'utf8'),body=()=>s.run('inquiries.shortcut.body'),pop=()=>s.doc.body.all().filter(n=>n.classList.contains('popup')),plain='gtk-launch justsearch-desktop';s.run('globalThis.taken=[];copyText=text=>taken.push(text)');
 const say=(message,status='instructions',backend='gnome',receipt=null)=>s.tellShortcut({backend,status,message},{receipt}),NAME='Set up a shortcut that opens JustSearch from anywhere';
 // The words as shortcut.rs has them.
 const after=JSON.parse('"'+/"\{way\}((?:[^"\\]|\\.)*)"/.exec(rust)[1]+'"'),ways=[...rust.matchAll(/by_hand\(\s*"([^"]+)"/g)].map(m=>m[1]+after),lua=/r#"(hl\.bind.*)"#/.exec(rust)[1],conf=/"(bind = [^"]*)"/.exec(rust)[1];assert.equal(ways.length,3);
 const messages=[...ways.map(w=>[w,[plain]]),['Add this line to ~/.config/hypr/hyprland.conf:\n\n'+conf+'\n\nIf it is taken, change it.',[conf]],['This:\n\n'+lua+'\n\nOr this:\n\n'+conf+'\n\nIf it is taken, change it.',[lua,conf]]];
 for(const [message,commands] of messages){
  say(message);assert.doesNotMatch(body().textContent,/gtk-launch/,'no command in the card');s.press(NAME);assert.equal(pop().length,1);
  s.run('taken.length=0');for(const b of pop()[0].querySelectorAll('button').filter(b=>b.textContent==='Copy'))b.click();assert.deepEqual([...s.run('taken')],commands);
  assert.deepEqual(pop()[0].querySelectorAll('code').map(n=>n.textContent),commands);assert.equal(pop()[0].querySelectorAll('p').map(n=>n.textContent).join().includes('gtk-launch'),false);
  s.named(NAME).click();assert.equal(pop().length,0,'its button closes it too');
 }
 const names=()=>pop()[0].querySelectorAll('button').map(b=>b.textContent).filter(t=>t&&t!=='Close');
 say(ways[2],'instructions','other');s.press(NAME);assert.deepEqual(names(),['Copy']);s.named(NAME).click();
 say(ways[0]);s.press(NAME);assert.deepEqual(names(),['Copy','Open Keyboard Settings']);pop()[0].querySelectorAll('button').at(-1).click();assert.equal(s.sent.filter(m=>m.kind==='shortcut').at(-1).choice.action,'settings');
 say(ways[0],'instructions','gnome','Your keyboard settings are opening. No key was changed. '+ways[0]);assert.equal(body().textContent.includes('Your keyboard settings are opening. No key was changed.'),true);assert.doesNotMatch(body().textContent,/gtk-launch/);assert.equal(pop().length,1,'the command is still needed there');
 s.run('closePanel()');assert.equal(pop().length,0,'gone with the settings');s.show();
 say('Ctrl+Alt+J is not assigned to JustSearch. Use jsr shortcut enable to add it to KDE.','available','kde');assert.deepEqual([body().querySelectorAll('button').length,body().querySelectorAll('input').map(n=>[n.attrs.role,n.checked])],[0,[['switch',false]]]);assert.doesNotMatch(body().textContent,/jsr/);
});
test('deleting stands apart from what one uses every day: last, small, without a card, and asks before it does it',()=>{
 const s=board(),css=text('look/settings.css');assert.equal(Object.keys(s.run('panel.parts.cards')).at(-1),'delete');
 assert.match(css,/\.c-delete\{padding:0;background:none;box-shadow:none\}/);const lead=s.press('Delete all JustSearch data…');assert.ok(lead.classList.contains('quiet'));assert.equal(s.sent.some(m=>m.kind==='deleteData'),false);
});
test('a frame shows where the keyboard is only once it is used in the settings',()=>{
 const s=scene(),{panel}=s.els,press=key=>{for(const f of panel.handlers.keydown)f({key})};s.run('showPanel()');
 assert.match(text('look/settings.css'),/#panel\.fresh :focus-visible\{outline:none\}/);assert.ok(panel.classList.contains('fresh'));
 press('Control');assert.ok(panel.classList.contains('fresh'));press('Tab');assert.ok(!panel.classList.contains('fresh'));
});
test('what the keyboard reaches in the settings is brought out from under their head, what is pressed stays',()=>{
 const {els:{panel}}=scene(),moved=[],at=byKeys=>({matches:q=>q===':focus-visible'&&byKeys,scrollIntoView:o=>moved.push(o.block)});
 for(const f of panel.handlers.focusin){f({target:at(false)});assert.deepEqual(moved,[]);f({target:at(true)});assert.deepEqual(moved,['nearest'])}
 // The head is as high as the place above it and its own line, and what is scrolled to ends below both.
 const css=text('look/settings.css');assert.match(css,/#panel\{[^}]*inset:0 0 var\(--foot,0\)[^}]*scroll-padding:calc\(var\(--above,16px\) \+ 60px\) 0 24px/);
 assert.match(css,/\.boardTop\{position:sticky;top:0;[^}]*min-height:calc\(var\(--above,16px\) \+ 56px\)[^}]*background:var\(--desk\)/);
 // What lies in layers inside the small Space stays there, or it would show over the head.
 assert.match(text('look/finds.css'),/\.stage\{isolation:isolate/);
 // The button for feedback doesn't lie over the cards: it stands in one.
 const s=board();s.window.letter({...s.status,installed:true,feedback:{system:'Linux',done:[]}});s.run('closePanel()');s.show();assert.match(text('feedback.css'),/\.settingsOpen #feedback:not\(\.open\)[^{}]*\{visibility:hidden\}/);
 s.press('Send feedback');assert.equal(s.run('Feedback.isOpen()'),true);assert.equal(s.panel.open,true);
});
test('a failed check names its known cause in a few words with the step that helps; an unknown one keeps the general line',()=>{
 const s=scene(),causes=s.run('CAUSES'),native=['desk.rs','support.rs'].map(f=>fs.readFileSync(p(f),'utf8')).join('\n');
 const codes=new Set([...native.matchAll(/trouble\(\s*"([a-z-]+)",/g)].map(m=>m[1]));
 assert.deepEqual([...codes].sort(),Object.keys(causes).sort(),'each code of the native side has its words, and no other');
 const line=more=>{s.window.letter({...s.status,...more});return [s.els.needs.firstElementChild?.textContent,s.els.needs.lastElementChild?.textContent]};
 const full=s.run('1')&&fs.readFileSync(p('../../../../api/src/personal.rs'),'utf8').match(/FULL_DISK: &str = "([^"]+)"/)[1];
 assert.deepEqual(line({last:{reason:'failed',why:full,cause:'disk-full'}}),['The disk is full','Check now']);
 const ringTip=s.els.ring.dataset.tip||'';assert.equal(ringTip.split('The disk is full').length,2,'the ring says the cause once: '+ringTip);assert.doesNotMatch(ringTip,/had a problem/,'and not the general line beside it');
 assert.deepEqual(line({last:{reason:'failed',why:'File permissions blocked the last check. Make sure JustSearch can read your folders and write its index, then choose Check now.',cause:'denied'}}),['No permission to read folders','Check now']);
 assert.deepEqual(line({last:{reason:'done'},notice:'Reading everything again failed. What was read before still works. Check your folders and free some disk space.',noticeCause:'rebuild-failed'}),['Reading everything again failed','Open settings']);
 assert.deepEqual(line({last:{reason:'done'},notice:'Resume reading first.',noticeCause:'paused'}),['Reading is paused','Open settings']);
 assert.deepEqual(line({last:{reason:'failed',why:'The last check couldn\'t finish. Make sure your folders are available and the disk has free space, then choose Check now.',cause:'unfinished'},folders:[{folder:0,name:'/h/Docs',look:'not-seen',last:'2026-12-01T10:00:00Z',omitted:[]},{folder:1,name:'/h/Net',look:'not-seen',last:'2026-12-01T10:00:00Z',omitted:[]}]}),['2 folders can’t be reached','Open settings']);
 assert.deepEqual(line({last:{reason:'done'},notice:'Something nobody planned for.',noticeCause:''}),['The last check had a problem','Open settings'],'unknown: the general line');
 for(const [words] of Object.values(causes))assert.ok(words.split(' ').length<=6,words+': at most six words');
});
test('first unconfirmed folder distinguishes a new empty shelf from a disconnected drive',()=>{
 const s=scene(),note=f=>s.run('folderNote('+JSON.stringify(f)+')');
 const first=note({look:'not-seen',last:null});
 assert.match(first,/Nothing was found in it yet/);assert.match(first,/If it is on a drive, connect the drive/);assert.doesNotMatch(first,/be reached/);
 assert.match(note({look:'not-seen',last:'2026-03-05T13:00:00Z'}),/can’t be reached[.] Connect its drive/);
 assert.match(note({look:'complete',noLongerHere:true}),/no longer there/);
 assert.equal(note({look:'incomplete'}),'Not every file in it could be reached.');
});
// What the ring says on pointing, without its word that one can search meanwhile.
const ringSays=s=>tipOf(s.els.ring).split('\n').filter(l=>l!=='You can search already').join('\n');
test('what the ring opens says on its line what closing the window does',()=>{
 const says=(more,closing='')=>{const s=scene();s.window.letter({...s.status,files:{listed:15217,waiting:{reading:0,recognition:4519}},...more});pressRing(s);assert.equal(tipOf(popped(s).querySelector('.waitLine')),closing)};
 const busy={busy:true,run:{work:'recognition'},chain:'reading',schedule:'no'};
 says({...busy,closing:'stops'},'Reading stops when you close this window, and goes on when you open it again.');
 says({...busy,closing:'finishes'},'Closing this window stops the reading within 15 minutes. It goes on when you open it again.');
 says({chain:'reading',schedule:'no'},'Reading goes on in about a minute, while this window is open.');
 says({chain:'mains',schedule:'no'},'Reading waits until the computer is plugged in, and goes on while this window is open.');
 // A schedule reads on by its own rules, and without a chain there is nothing a run can do now.
 for(const more of [{chain:'reading',schedule:'yes'},{chain:'mains',schedule:'yes'},{chain:null,schedule:'no'}])says(more);
});
// What a line says, with what it says on pointing (its tooltip, also its accessible description).
const full=n=>[n,...n.all()].map(k=>k.name==='#text'?k.value:k.dataset?.tip?' '+k.dataset.tip+' ':'').join('');
test('with work left and no schedule, the start screen asks once whether to keep reading in the background; only a click turns it on',()=>{
 const s=scene(),box=s.els.backgroundOffer,left={...s.status,installed:true,schedule:'no',chain:'reading'};
 const schedules=()=>s.sent.filter(m=>m.kind==='schedule');
 s.window.letter(left);
 assert.equal(box.hidden,false);assert.equal(box.querySelector('span').textContent,'Keep reading when closed, also on battery?');assert.match(full(box),/also on battery[.] Scans and search by meaning wait until the computer is plugged in[.]/);
 assert.equal(schedules().length,0,'nothing is turned on by itself');
 box.querySelectorAll('button').find(b=>b.textContent==='Yes').click();
 assert.deepEqual(schedules().at(-1),{kind:'schedule',id:schedules().at(-1).id,change:null},'it looks first');
 s.window.letter({kind:'schedule',id:schedules().at(-1).id,state:'off'});
 assert.deepEqual(schedules().at(-1).change,{seen:'off',enabled:true},'then turns on the existing switch');
 s.window.letter({kind:'schedule',id:schedules().at(-1).id,state:'on',note:''});
 assert.match(full(box),/Reading goes on when closed/);
 s.window.letter({...left,schedule:'yes'});assert.match(full(box),/Reading goes on when closed/);
 const t=scene();t.window.letter({...t.status,installed:true,schedule:'no',chain:'mains'});assert.equal(t.els.backgroundOffer.hidden,false,'also when reading waits for mains power');
 t.els.backgroundOffer.querySelectorAll('button').find(b=>b.textContent==='No').click();
 assert.equal(t.els.backgroundOffer.hidden,true);assert.deepEqual(t.sent.filter(m=>m.kind==='notNow'),[{kind:'notNow',code:'background'}]);
 for(const more of [{notNow:['background']},{schedule:'yes'},{chain:null},{installed:false}]){
  const u=scene();u.window.letter({...left,...more});assert.equal(u.els.backgroundOffer.hidden,true,JSON.stringify(more));
 }
});
test('the background question waits until the first reading pauses, then stays while the next slices run',()=>{
 const s=scene(),box=s.els.backgroundOffer,left={...s.status,installed:true,schedule:'no',chain:'reading'};
 s.window.letter({...left,busy:true,run:{work:'reading'}});
 assert.equal(box.hidden,true,'not in the first seconds, while the first check reads');
 s.window.letter({...left,busy:false});
 assert.equal(box.hidden,false,'asked when the check pauses');
 s.window.letter({...left,busy:true,run:{work:'reading'}});
 assert.equal(box.hidden,false,'still there when the next slice starts');
});
test('when background checks cannot be turned on, the start screen says so in a few words, the rest and the system words on pointing, and does not ask again',()=>{
 const left=s=>({...s.status,installed:true,schedule:'no',chain:'reading'});
 const yes=s=>{s.window.letter(left(s));s.els.backgroundOffer.querySelectorAll('button').find(b=>b.textContent==='Yes')?.click();return s.sent.filter(m=>m.kind==='schedule').at(-1).id};
 const s=scene();let id=yes(s);s.window.letter({kind:'schedule',id,state:'off'});id=s.sent.filter(m=>m.kind==='schedule').at(-1).id;
 s.window.letter({kind:'schedule',id,error:'systemctl --user enable --now justsearch-desktop.timer: exit status: 1\nFailed to enable unit: Access denied'});
 const box=s.els.backgroundOffer;
 assert.equal(box.querySelector('span').textContent,'Couldn’t keep reading when closed');
 assert.match(tipOf(box.querySelector('span')),/^Reading stops within 15 minutes after this window closes[.]/);
 assert.match(tipOf(box.querySelector('span')),/Access denied/,'the system words are said on pointing');
 assert.deepEqual(s.sent.filter(m=>m.kind==='notNow'),[{kind:'notNow',code:'background'}],'not asked again at the next start');
 // A refusal of the system comes back as the state it left, with its words as the note.
 const r=scene();id=yes(r);r.window.letter({kind:'schedule',id,state:'off'});id=r.sent.filter(m=>m.kind==='schedule').at(-1).id;
 r.window.letter({kind:'schedule',id,state:'partial',note:'systemctl --user enable --now justsearch-desktop.timer: exit status: 1\nFailed to enable unit: Access denied'});
 assert.equal(r.els.backgroundOffer.querySelector('span').textContent,'Couldn’t keep reading when closed');
 assert.match(tipOf(r.els.backgroundOffer.querySelector('span')),/Access denied/);
 assert.equal(r.sent.filter(m=>m.kind==='notNow').length,1);
 const t=scene();id=yes(t);t.window.letter({kind:'schedule',id,state:'unavailable'});
 assert.equal(tipOf(t.els.backgroundOffer.querySelector('span')),'This computer did not answer. Reading stops within 15 minutes after this window closes.');
 assert.deepEqual(t.sent.filter(m=>m.kind==='notNow'),[{kind:'notNow',code:'background'}]);
 const u=scene();id=yes(u);u.window.letter({kind:'schedule',id,state:'off'});id=u.sent.filter(m=>m.kind==='schedule').at(-1).id;
 u.window.letter({kind:'schedule',id,state:'on',note:''});
 assert.equal(u.els.backgroundOffer.querySelector('span').textContent,'Reading goes on when closed');
 assert.equal(tipOf(u.els.backgroundOffer.querySelector('span')),'New and changed files are read every five minutes, also on battery. Scans and search by meaning wait until the computer is plugged in. You can turn this off in Settings.');
 assert.equal(u.sent.filter(m=>m.kind==='notNow').length,0);
});
// What a person is told before something leaves the computer, is deleted or goes on unseen: the shipped sentences.
// The sentences of the native side, as it writes them.
const native=fs.readFileSync(p('../../assistants.rs'),'utf8'),sentence=(name,at)=>{const m=at.exec(native);assert.ok(m,name+' is still said');return m[1]};
const notice=sentence('the notice',/NOTICE: &str = "([^"]+)"/);
const SAID={off:sentence('not connected',/"(Not connected\.)"/),missing:sentence('not found',/"(Not found on this computer\.)"/),on:sentence('connected',/"(Connected\. Disconnect[^"]+override this\.)"/),
 now:sentence('just connected',/"(Connected\. Open a new session[^"]+)"/),desk:sentence('Claude Desktop just connected',/"(Connected\. Quit Claude Desktop[^"]+)"/),out:sentence('disconnected',/"(Disconnected\.[^"]+)"/),
 byHand:sentence('an entry made by hand',/"(Connected by an entry you made yourself[^"]+)"/)};
const asked=(list,hasIndex=true,receipt)=>{
 const s=board();s.tellAssistants({notice,assistants:list.map((a,i)=>({id:'a'+i,name:'Assistant '+i,program_found:true,can_revoke:false,last_used:null,...a}))},{hasIndex,receipt});
 return s.card('assistants').all();
};
test('beside every Connect stands in sight what an assistant can read, when, where it goes, and that it can’t be undone',()=>{
 for(const [say,why] of [[/read the text, names and places/,'not only passages'],[/of all files searched here/,'everything'],[/at any time/,'also without the window'],[/pass them to its provider/,'where it goes'],[/can’t be taken back/,'not undone']])assert.match(notice,say,why);
 const all=asked([{status:'not-found',program_found:false,message:SAID.missing},{status:'available',message:SAID.off}]);
 const said=all.find(n=>n.id==='assistantSharingNotice'),connect=all.find(n=>n.attrs['aria-label']==='Connect Assistant 1');
 assert.equal(said.textContent,notice);assert.equal(said.hidden,false);assert.ok(connect);
 assert.ok(!all.some(n=>!n.kids.length&&/Disconnect|new session/.test(n.textContent)),'nothing about later');
});
test('where an assistant has access, what it can read stays in sight, and one press beside it ends the access',()=>{
 for(const line of [SAID.on,SAID.now,SAID.desk])assert.match(line,/Disconnect ends the access at once/);
 for(const [index,row] of [[true,{status:'connected',message:SAID.on}],[false,{status:'connected',message:SAID.on}],[false,{status:'conflict',can_revoke:true,message:'An earlier session still has access. Disconnect ends it.'}]]){
  const all=asked([row],index);assert.ok(all.some(n=>n.id==='assistantSharingNotice'&&n.textContent===notice));assert.ok(all.some(n=>/^(Disconnect|Withdraw earlier access for) Assistant 0$/.test(n.attrs['aria-label']||'')));
  assert.equal(all.some(n=>n.textContent==='Choose a folder and let it be read before connecting.'),!index);
 }
});
test('an assistant’s tile says in a word or two how it stands, all of it on pointing, and what is unusual in full',()=>{
 const said=(row,receipt)=>{const n=asked([row],true,receipt).find(n=>n.id==='assistantDetail-a0');return [n.textContent,n.hidden,tipOf(n)]};
 assert.deepEqual(said({status:'available',message:SAID.off}),['',true,'']);
 assert.deepEqual(said({status:'not-found',program_found:false,message:SAID.missing}),['Not found',false,SAID.missing]);
 assert.deepEqual(said({status:'connected',can_revoke:true,message:SAID.on}),['Connected',false,SAID.on]);
 for(const message of [SAID.byHand,'Something else in its settings is already called justsearch. It was left alone.','An earlier connection has ended. Connect again to renew it.'])assert.deepEqual(said({status:'connected',message,last_used:Date.now()/1000-1}),[message,false,''],'nothing of it is left to a tip');
 const tiles=asked([{id:'claude-desktop',status:'connected',can_revoke:true,message:SAID.on},{id:'claude',status:'available',message:SAID.off},{id:'codex',status:'not-found',program_found:false,message:SAID.missing},{id:'copilot',status:'conflict',can_revoke:true,program_found:false,message:'x'}]).filter(n=>n.classList.contains('tile'));
 assert.deepEqual(tiles.map(t=>['on','off'].filter(c=>t.classList.contains(c)).join()),['on','','off',''],'pale is only what isn’t here and has no access');
 for(const t of tiles){const logo=t.kids[0];assert.ok(logo.classList.contains('logo')&&logo.all().some(n=>n.name==='path'),'each by its own sign');assert.equal(logo.attrs['aria-hidden'],'true')}
});
test('an assistant’s tile says when it last asked, by the day, and nothing where that isn’t known',()=>{
 const s=board(),now=new Date(2026,11,25,14,0),at=(...d)=>s.run('lastUsed')(new Date(...d)/1000,now);
 assert.equal(at(2026,11,25,0,1),'Used today');assert.equal(at(2026,11,24,23,59),'Used yesterday');assert.equal(at(2026,11,12,9),'Last used 12 December 2026');
 for(const none of [null,undefined,0,'x',new Date(2027,0,1)/1000])assert.equal(s.run('lastUsed')(none,now),'');
 const row={status:'connected',can_revoke:true,message:SAID.on,last_used:Date.now()/1000-1};
 const n=asked([row]).find(n=>n.id==='assistantDetail-a0');assert.match(n.textContent,/^Used (today|yesterday)$/);assert.equal(tipOf(n),SAID.on);
});
test('after connecting, the tile itself says the one step that is left, and after disconnecting that the access has ended',()=>{
 const s=board(),tell=(row,receipt,id='claude')=>s.tellAssistants({notice,assistants:['codex',id].map(a=>({id:a,name:a,program_found:true,can_revoke:false,status:'available',message:SAID.off,...a===id?row:{}}))},{receipt}),
  line=n=>s.all('small').find(x=>x.id==='assistantDetail-'+n);
 tell({});assert.ok(!/new session/.test(s.card('assistants').textContent));
 s.press('Connect claude');assert.equal(line('claude').textContent,'Connecting…');
 tell({status:'connected',message:SAID.on},SAID.now);assert.equal(line('claude').textContent,'Open a new session in it');assert.equal(tipOf(line('claude')),SAID.now);assert.equal(line('claude').attrs.role,'status');
 assert.equal(line('codex').textContent,'');assert.equal(s.at().attrs['aria-label'],'Disconnect claude');
 s.press('Disconnect claude');tell({},SAID.out);assert.equal(line('claude').textContent,'Access has ended');assert.equal(tipOf(line('claude')),SAID.out);
 tell({},null,'claude-desktop');s.press('Connect claude-desktop');tell({status:'connected',message:SAID.on},SAID.desk,'claude-desktop');assert.equal(line('claude-desktop').textContent,'Restart it to finish');
 s.press('Disconnect claude-desktop');const more='Access has ended, also for the entry you made yourself. Close sessions of it that are still open.';tell({},more,'claude-desktop');assert.equal(line('claude-desktop').textContent,more);
});
test('the offer of an assistant that settings held back comes by itself once they are closed, though no other status comes',()=>{
 const s=scene(),looks=()=>s.sent.filter(m=>m.kind==='assistants').length;s.run('showPanel()');s.sent.length=0;s.window.letter({...s.status,installed:true});
 const offers=()=>s.run('assistantOffer.id');s.turn();assert.equal(offers(),0,'not under open settings');s.run('closePanel()');s.sent.length=0;s.turn();assert.equal(looks(),1,'they were closed');s.turn();assert.equal(looks(),1,'looked for once');
});
test('an assistant on this computer is offered once on the start page, after every other question, and only leads to its card',()=>{
 const ids=['needs','spaceTrouble','folderGone','meaningOffer','readerOffer','languageOffer','scanOffer','backgroundOffer','mailOffer','assistantOffer','updateLine'],row=(name,more={})=>({id:name,name,program_found:true,can_revoke:false,status:'available',message:SAID.off,...more});
 const start=(more={},rows=[row('A',{program_found:false,status:'not-found'}),row('B'),row('C')],hasIndex=true)=>{
  const s=scene();for(const id of ids)s.els[id].hidden=true;s.window.letter({...s.status,installed:true,...more});const ask=s.sent.filter(m=>m.kind==='assistants');
  if(ask.length)s.window.letter({kind:'assistants',id:ask[0].id,hasIndex,list:{notice,assistants:rows}});return {...s,ask,offer:s.els.assistantOffer,press:t=>s.els.assistantOffer.querySelectorAll('button').find(b=>b.textContent===t).click()};
 };
 const s=start();assert.equal(s.ask.length,1);assert.equal(s.ask[0].choice,null,'it only looks');assert.deepEqual(lineShown(s),['assistantOffer']);assert.equal(s.offer.querySelector('span').textContent,'Let B search your files?');
 s.window.letter({...s.status,installed:true,busy:true});s.window.letter({...s.status,installed:true});assert.equal(s.sent.filter(m=>m.kind==='assistants').length,1,'looked for once');assert.equal(s.offer.hidden,false);
 s.els.mailOffer.hidden=false;assert.deepEqual(lineShown(s),['mailOffer'],'the last of all questions');
 s.press('Connect…');assert.equal(s.els.panel.open,true);assert.ok(s.sent.filter(m=>m.kind==='assistants').every(m=>m.choice===null),'nothing is connected from here');assert.equal(s.sent.some(m=>m.kind==='notNow'),false);
 const t=start();t.press('No');assert.equal(t.offer.hidden,true);assert.deepEqual(t.sent.filter(m=>m.kind==='notNow'),[{kind:'notNow',code:'assistants'}]);
 for(const [why,...set] of [['said no',{notNow:['assistants']}],['not installed',{installed:false}],['nothing read yet',{index:{found:'missing'}}],['still reading',{busy:true}],['no file',{files:{listed:0,waiting:{reading:0,recognition:0}}}]]){const u=start(...set);assert.equal(u.ask.length,0,why);assert.equal(u.offer.hidden,true,why)}
 for(const [why,rows,index] of [['one has access',[row('A'),row('B',{status:'connected'})]],['an earlier one has access',[row('A'),row('B',{status:'conflict',can_revoke:true})]],['none is here',[row('A',{program_found:false,status:'not-found'})]],['nothing can be read',[row('A')],false]])assert.equal(start({},rows,index).offer.hidden,true,why);
 // Whoever connected one is not asked again, also once it is disconnected.
 const v=board();v.els.assistantOffer.hidden=true;const list=more=>({notice,assistants:[row('B',more)]});v.tellAssistants(list());assert.equal(v.els.assistantOffer.hidden,false);
 const kept=()=>v.sent.filter(m=>m.kind==='notNow'&&m.code==='assistants').length;
 v.press('Connect B');v.tellAssistants(undefined,{error:'No room.'});assert.equal(kept(),0,'connecting failed, so it is still a question');v.press('Check again');v.tellAssistants(list());assert.equal(v.els.assistantOffer.hidden,false);
 v.press('Connect B');v.tellAssistants(list({status:'connected',message:SAID.on}),{receipt:SAID.on});assert.equal(v.els.assistantOffer.hidden,true);assert.equal(kept(),1);v.press('Disconnect B');v.tellAssistants(list());assert.equal(v.els.assistantOffer.hidden,true);assert.equal(v.sent.filter(m=>m.kind==='notNow').length,1);
});
test('the card that was led to stays in sight while the cards grow, until the person does something there',()=>{
 for(const by of ['wheel','touchstart','pointerdown','keydown']){
  const s=board(),card=s.card('assistants'),panel=s.els.panel,seen=[],grow=()=>{for(const [n,f] of s.window.sized)if(n.className.split(' ')[0]==='board')f()};card.scrollIntoView=o=>seen.push(o.block);
  grow();assert.deepEqual(seen,[],'nobody was led anywhere');
  s.run("showPanel('assistants')");assert.deepEqual(seen,['nearest']);grow();grow();assert.equal(seen.length,3);
  for(const f of panel.handlers[by])f({key:'a',target:panel});grow();assert.equal(seen.length,3,by);
 }
});
test('“Check again” keeps the keyboard where it was pressed',()=>{
 const s=board(),tell=()=>s.tellAssistants({notice,assistants:[]}),again=()=>s.named('Check again',s.card('assistants')),before=s.at();
 tell();assert.equal(s.at(),before,'an answer nobody waits for takes nothing');
 const first=again();first.focus();first.click();tell();assert.notEqual(again(),first);assert.equal(s.at(),again());
});
test('where nothing can be connected and nothing has access, no notice about reading stands',()=>{
 for(const [index,row] of [[true,{status:'not-found',program_found:false}],[false,{status:'available'}]])assert.ok(!asked([{message:'x',...row}],index).some(n=>n.id==='assistantSharingNotice'));
});
test('before everything is deleted, the window says what goes, that it cannot be undone, and that the files stay',()=>{
 const s=board(),box=s.card('delete');s.press('Delete all JustSearch data…');s.window.letter({kind:'keptData',bytes:5e6});const said=box.textContent;
 for(const part of ['settings, folder choices and Spaces','everything read from your files','the downloads','Connections to assistants and the keyboard shortcut go too, except what you made or changed yourself','a message says when it is done and what is left','Your own files stay','It cannot be undone','5 MB'])assert.ok(said.includes(part),part);
 assert.ok(said.indexOf('undone')<said.indexOf('Delete now'));assert.equal(s.at().textContent,'Keep everything','the way out has the keyboard');
 s.press('Keep everything');assert.equal(s.named('Delete now'),undefined);assert.equal(s.sent.filter(m=>m.kind==='deleteData').length,0);
 s.press('Delete all JustSearch data…');s.window.letter({kind:'keptData',bytes:5e6});const go=s.press('Delete now');assert.equal(s.sent.filter(m=>m.kind==='deleteData').length,1);assert.equal(go.disabled,true,'once');
});
// The corner and its note, as the window shows them.
function writing(feedback={system:'Windows',done:[]}){
 const s=scene(),told=more=>s.window.letter({...s.status,feedback,...more}),box=s.els.feedback;told();
 const all=q=>box.querySelectorAll(q),named=t=>all('button').find(b=>b.textContent===t||b.attrs['aria-label']===t);
 return {...s,told,box,all,named,press:t=>named(t).click(),sentAll:k=>s.sent.filter(m=>m.kind===k),
  text:()=>all('textarea')[0],type(t){const f=all('textarea')[0];f.value=t;f.handlers.input[0]()}};
}
test('feedback goes only on Send, once, and the text stays until the inbox has it',()=>{
 const s=writing(),sent=()=>s.sentAll('feedback'),now=()=>s.text().value,said=()=>s.all('p').at(-1).textContent;
 s.press('Feedback');assert.match(s.box.textContent,/Also sent: the version of JustSearch and Windows[.] No files, no searches[.]/);
 const go=t=>s.press(t||'Send');
 go();s.type('  ');go();assert.equal(sent().length,0,'nothing to send');
 s.type('It froze');assert.equal(sent().length,0,'typing sends nothing');
 go();go('Sending…');assert.deepEqual(sent(),[{kind:'feedback',id:1,text:'It froze',email:''}]);
 s.window.letter({kind:'feedback',id:1,error:'Not sent.'});
 assert.match(s.box.textContent,/Not sent[.]/);assert.equal(now(),'It froze');assert.deepEqual(s.sentAll('feedbackDraft').map(m=>m.draft.text),['It froze'],'and stays saved');assert.equal(s.named('Try again').disabled,false);
 s.press('Close');assert.equal(s.box.textContent,'Unsent feedback');s.told({busy:true});s.press('Unsent feedback');assert.equal(now(),'It froze','also when the note was closed');
 go('Try again');s.window.letter({kind:'problem',message:'JustSearch is busy.'});assert.equal(s.named('Try again').disabled,false,'a refusal by the program itself frees the note too');
 assert.equal(now(),'It froze');
 go('Try again');s.window.letter({kind:'feedback',id:3,error:null});
 assert.match(s.box.textContent,/^Thank you[.]/);assert.equal(sent().length,3);s.press('Close');s.press('Feedback');assert.equal(now(),'');
 // Something else goes wrong while one is on its way, and the person writes on.
 const busy=()=>s.window.letter({kind:'problem',message:'Drop a folder.'});
 s.type('One');go();busy();s.type('One and two');s.window.letter({kind:'feedback',id:4,error:null});
 assert.equal(now(),'One and two');assert.match(said(),/still here/);
 go('Try again');busy();s.type('Three');go();s.window.letter({kind:'feedback',id:6,error:'Not sent. Before it.'});
 s.window.letter({kind:'feedback',id:5,error:null});assert.equal(now(),'Three');assert.match(said(),/^Not sent/,'the older answer does not speak for the newer text');
 // Closed while it is on its way, the answer is still heard.
 go('Try again');s.press('Close');assert.equal(s.box.textContent,'Sending feedback…');s.window.letter({kind:'feedback',id:7,error:'Not sent. Again.'});
 assert.equal(s.els.message.textContent,'Not sent. Again.');assert.equal(s.box.textContent,'Unsent feedback');
 s.press('Unsent feedback');go('Try again');s.press('Close');s.window.letter({kind:'feedback',id:8,error:null});
 assert.equal(s.els.message.textContent,'Your feedback was sent. Thank you.');assert.equal(s.box.textContent,'Feedback');
});
test('what was written and not sent is saved on this computer and is there again, until it was sent',()=>{
 const s=writing(),kept=()=>JSON.parse(JSON.stringify(s.sentAll('feedbackDraft'))).map(m=>m.draft),none={text:'',email:'',asked:[]};
 s.press('Feedback');s.press('A wish');s.press('Close');assert.deepEqual(kept(),[],'a beginning alone is nothing');
 s.press('Feedback');s.type('I wish for tabs');s.all('input')[0].value='a@b.example';s.all('input')[0].handlers.input[0]();s.press('Close');
 const first={text:'I wish for tabs',email:'a@b.example',asked:[]};assert.deepEqual(kept(),[first]);assert.equal(s.sentAll('feedback').length,0,'nothing goes before Send');
 for(const f of s.window.on.blur)f();assert.equal(kept().length,1,'the same is not saved again');
 s.press('Unsent feedback');s.type('I wish for tabs!');s.press('Send');assert.deepEqual(kept().at(-1),{...first,text:'I wish for tabs!'},'saved before it goes');
 assert.equal(kept().length,2);
 s.window.letter({kind:'feedback',id:1,error:null});assert.deepEqual(kept().at(-1),none,'gone once it was sent');
 // The next window: the words stand there.
 const t=writing(),before={text:'I wish for more',email:'a@b.example',asked:[]};t.window.letter({kind:'feedbackDraft',...before});
 assert.equal(t.box.textContent,'Unsent feedback');t.press('Unsent feedback');assert.equal(t.text().value,before.text);assert.equal(t.all('input')[0].value,'a@b.example');
 t.press('Close');assert.equal(t.sentAll('feedbackDraft').length,0,'unchanged it is not saved again');
 t.press('Unsent feedback');t.type('');t.press('Close');assert.deepEqual(JSON.parse(JSON.stringify(t.sentAll('feedbackDraft').at(-1).draft)),none,'taken away by hand it stays away');
 // A search to be told, with nothing of their own yet.
 const u=writing();u.ask('roof plan');u.answer([]);u.els.results.querySelectorAll('.expected').filter(b=>!b.hidden)[0].click();u.press('Close');assert.equal(u.sentAll('feedbackDraft').length,0);
});
test('a beginning stands in the text itself, changes and goes with a press, and alone it is nothing to send',()=>{
 const s=writing(),now=()=>s.text().value,on=()=>s.all('.fbStarts')[0].kids.filter(b=>b.attrs['aria-pressed']==='true').map(b=>b.textContent);
 s.press('Feedback');assert.deepEqual(on(),[]);
 s.press('A wish');assert.equal(now(),'I wish ');assert.deepEqual(on(),['A wish']);assert.equal(s.named('Send').disabled,true);s.press('Send');assert.equal(s.sentAll('feedback').length,0);
 s.type('I wish for dark cards');s.press('A problem');assert.equal(now(),'This went wrong: for dark cards');assert.deepEqual(on(),['A problem']);assert.equal(s.named('Send').disabled,false);
 s.press('A problem');assert.equal(now(),'for dark cards');s.press('Send');assert.equal(s.sentAll('feedback').at(-1).text,'for dark cards');
 s.press('A wish');assert.equal(now(),'for dark cards','what is on its way stays as it is');
 // Closed with a beginning only, nothing waits; and a search that is told later stands alone.
 const t=writing();t.press('Feedback');t.press('A wish');t.press('Close');assert.equal(t.box.textContent,'Feedback');
 t.ask('roof plan');t.answer([]);t.els.results.querySelectorAll('.expected').filter(b=>!b.hidden)[0].click();
 assert.equal(t.text().value,'I searched for “roof plan” and expected ');assert.equal(t.all('.fbStarts')[0].kids.length,0,'it has its beginning');
});
test('a search that did not find it can be told in the note, and the note says that the search goes along',()=>{
 const s=writing(),shown=()=>s.els.results.querySelectorAll('.expected').filter(b=>!b.hidden);
 s.ask('roof plan');assert.equal(shown().length,0,'not before there is an answer');s.answer([]);
 assert.equal(shown().length,1);shown()[0].click();
 assert.equal(s.text().value,'I searched for “roof plan” and expected ');assert.match(s.box.textContent,/Your search is in the text[.] Also sent: the version of JustSearch and Windows[.] No files[.]/);
 assert.equal(s.sentAll('feedback').length,0,'nothing goes before Send');
 s.type('Something else');assert.match(s.box.textContent,/No files[.]/);assert.doesNotMatch(s.box.textContent,/search is in the text/);
 s.ask('plan');s.answer([s.row('/h/Docs/plan.txt')]);assert.equal(shown().length,1);shown()[0].click();
 assert.equal(s.text().value,'Something else\n\nI searched for “plan” and expected ','what was written stays');
 // The first search left standing, or a piece of one: the note must not deny it.
 for(const t of ['I searched for “roof plan”','roof pl','plan'])
  {s.type(t);assert.doesNotMatch(s.box.textContent,/no searches/,t)}
 s.type('');s.type('Dark please');assert.match(s.box.textContent,/No files, no searches[.]/,'after starting afresh');
 // A space after the last word is ordinary typing.
 s.type('');s.ask('roof plan ');s.answer([]);shown()[0].click();assert.match(s.box.textContent,/Your search is in the text/);
 s.type('x'.repeat(9990));shown()[0].click();assert.equal(s.text().value,'x'.repeat(9990),'never longer than the inbox takes');
 // Written before the window was opened again, the note does not deny the search in it either.
 const t=writing();t.window.letter({kind:'feedbackDraft',text:'I searched for “roof” and expected a plan',email:'',asked:['roof']});t.press('Unsent feedback');assert.match(t.box.textContent,/Your search is in the text/);
});
test('a page that could never be read does not take away the way to say what was expected',()=>{
 const s=writing(),shown=()=>s.els.results.querySelectorAll('.expected').filter(b=>!b.hidden).length;
 const cover=(waiting,failed)=>{s.ask('roof plan '+waiting+failed);s.answer([],{content:{mode:'words',not_covered:{exact:true,recognition:{waiting,failed}}}})};
 cover(0,1);assert.equal(shown(),1);cover(3,0);assert.equal(shown(),0,'while reading goes on, that is the reason');
});
test('the note keeps the keyboard after Send, and thanks without taking it from the search',()=>{
 const s=writing(),doc=s.run('document'),on=()=>doc.activeElement,field=s.run('input'),was=Node.prototype.focus;
 s.box.contains=n=>s.box.all().includes(n);Node.prototype.focus=function(){doc.activeElement=this};try{
 s.press('Feedback');s.type('It froze');s.named('Send').focus();s.press('Send');assert.equal(on(),s.text());
 field.focus();s.window.letter({kind:'feedback',id:1,error:null});
 assert.match(s.box.textContent,/^Thank you[.]/);assert.equal(on(),field,'they have gone on to search');
 s.press('Close');s.press('Feedback');s.type('Dark');s.press('Send');s.window.letter({kind:'feedback',id:2,error:null});assert.equal(on(),s.all('.fbThanks')[0]);
 }finally{Node.prototype.focus=was}
});
test('the corner is measured as it stands, not as it stood in a narrow window',()=>{
 const s=writing(),b=s.box;let small=true;s.run('Places').small=()=>small;
 Object.defineProperty(b,'offsetWidth',{get:()=>b.classList.contains('small')?44:110});Object.defineProperty(b,'offsetHeight',{get:()=>40});
 const seen=(id,width,height)=>{s.els[id].getBoundingClientRect=()=>({width,height})};seen('canvasDock',300,40);seen('canvasActs',0,0);s.run('Places').rest=()=>({x:400,y:10,w:300,h:40});
 s.run('Layout').room=()=>({l:0,r:760,low:0,covered:false});b.style.setProperty=(k,v)=>{b.style[k]=v}; // The bar from 70 on.
 s.run('Feedback').place();assert.equal(b.style['--y'],'12px');
 small=false;s.run('Feedback').place();assert.equal(b.style['--y'],'60px');
 // The same for what stands there instead while cards are chosen, as large as it is seen.
 seen('canvasDock',0,0);s.run('Feedback').place();assert.equal(b.style['--y'],'12px');
 seen('canvasActs',300,46);s.run('Feedback').place();assert.equal(b.style['--y'],'66px');
});
test('Feedback stays where it is and the bar takes the room beside it, as long as there is some',()=>{
 const s=writing(),b=s.box,dock=s.els.canvasDock;let r=0,note=false;s.els.canvasSort.hidden=true;s.run('Places').small=()=>false;s.run('Places').rest=()=>({x:400,y:10,w:300,h:40});
 Object.defineProperty(b,'offsetWidth',{get:()=>note?400:110});Object.defineProperty(b,'offsetHeight',{get:()=>note?300:40});
 for(const n of [b,dock])n.style.setProperty=(k,v)=>{n.style[k]=v};
 dock.getBoundingClientRect=()=>({width:300,height:40});s.els.canvasActs.getBoundingClientRect=()=>({width:0,height:0});
 s.run('Layout').room=()=>({l:0,r,low:0,covered:false});
 const stands=cut=>{r=cut;s.run('Feedback').place();return [b.style['--y'],dock.style['--dockX']]};
 assert.deepEqual(stands(0),['12px','600px'],'in the middle, far from it');
 assert.deepEqual(stands(700),['12px','280px'],'a file is open: right beside it');
 note=true;s.press('Feedback');s.run('Feedback').place();assert.equal(dock.style['--dockX'],'280px','the note moves nothing');note=false;s.press('Close');
 assert.deepEqual(stands(760),['60px','220px'],'too narrow: above, and the bar in the middle');
 assert.deepEqual(stands(0),['12px','600px']);
});
test('sorting comes at the end of the bar: the other buttons stay where they are, and none stands behind an open file',()=>{
 const s=writing(),b=s.box,dock=s.els.canvasDock,sort=s.els.canvasSort;let r=0,wide=110;s.run('Places').small=()=>false;s.run('Places').rest=()=>({x:400,y:10,w:300,h:40});
 Object.defineProperty(b,'offsetWidth',{get:()=>wide});Object.defineProperty(b,'offsetHeight',{get:()=>40});dock.append(sort);dock.style.setProperty=(k,v)=>{dock.style[k]=v};
 dock.getBoundingClientRect=()=>({width:sort.hidden?300:390,height:40});sort.getBoundingClientRect=()=>({width:90,height:32});s.els.canvasActs.getBoundingClientRect=()=>({width:0,height:0});s.run('Layout').room=()=>({l:0,r,low:0,covered:false});
 const from=(hidden,cut)=>{sort.hidden=hidden;r=cut;s.run('Feedback').place();return parseFloat(dock.style['--dockX'])-(hidden?150:195)};
 assert.equal(from(true,0),450);assert.equal(from(false,0),450);
 // Narrower, where Feedback is only its sign.
 for(const [cut,button] of [[500,110],[650,110],[720,44]]){wide=button;const at=from(false,cut);assert.ok(at+390<=1200-cut-12,cut+': '+at)}
});
test('what somebody wrote about and this version finished is said until they have looked',()=>{
 const s=writing({system:'Linux',done:[['ab','Show how many files are left'],['cd','It froze']]});
 assert.equal(s.box.textContent,'What you wrote about is done');assert.equal(s.sentAll('feedbackSeen').length,0,'shown is not yet seen');
 s.press('What you wrote about is done');assert.match(s.box.textContent,/^“Show how many files are left”“It froze”Done in this version/);
 assert.deepEqual(s.sentAll('feedbackSeen'),[{kind:'feedbackSeen',ids:['ab','cd']}]);
 s.press('Close');s.told();assert.equal(s.box.textContent,'Feedback','an older status does not bring it back');
 // Of many, only those shown count as seen.
 const t=writing({system:'Linux',done:[1,2,3,4,5].map(i=>['n'+i,'Matter '+i])}),ids=()=>t.sentAll('feedbackSeen').flatMap(m=>m.ids);
 t.press('What you wrote about is done');assert.deepEqual(ids(),['n1','n2','n3']);assert.doesNotMatch(t.box.textContent,/Matter 4/);
 t.press('Close');t.press('What you wrote about is done');assert.match(t.box.textContent,/Matter 4.*Matter 5/);assert.equal(ids().length,5);
 t.press('Close');assert.equal(t.box.textContent,'Feedback');
});
test('before a download, the window says how much, from where, and that it goes on without the window',()=>{
 const s=board();s.models([{name:'bekko-a8m',purpose:'Find files.',size:5e6,licence:'MIT',source:['models.example'],state:'not asked',digest:'b'}]);
 s.press('Download, 5 MB');const said=s.card('meaning').textContent;assert.equal(s.sent.some(m=>m.kind==='fetchModel'),false);
 assert.match(said,/Up to 5 MB from models[.]example[.] It goes on if you close the window[.]/);assert.ok(said.indexOf('Up to')<said.indexOf('Download now'));
});
test('the question before a download has the keyboard on Cancel, and each answer leaves it at that download',()=>{
 const s=board();s.models([{name:'bekko-a8m',purpose:'Find files.',size:5e6,licence:'MIT',source:['models.example'],state:'not asked',digest:'b'}]);
 s.press('Download, 5 MB');assert.equal(s.at().textContent,'Cancel');s.press('Cancel');assert.equal(s.at().textContent,'Download, 5 MB');s.press('Download, 5 MB');
 
 s.models([{name:'bekko-a8m',purpose:'Find files.',size:5e6,licence:'MIT',source:['models.example'],state:'not asked',digest:'b'}],{languageHint:'deu'});assert.equal(s.at().textContent,'Cancel','also when news of the downloads comes');assert.ok(s.panel.contains(s.at()));
 s.press('Download now');assert.equal(s.at(),s.card('meaning'));assert.deepEqual(s.sent.at(-1),{kind:'fetchModel',name:'bekko-a8m',digest:'b'});
});
test('reading in the background is described as it runs: new files also on battery, scans and meaning on mains unless set otherwise',()=>{
 const said=data=>{const s=scene(),box=s.run('backgroundSection()');box.isConnected=true;s.window.letter({kind:'schedule',id:s.run('schedulePanel.id'),...data});return tipOf(s.run('schedulePanel').label)};
 const light='New and changed files are read every five minutes, also on battery. ';
 assert.equal(said({state:'on',fullOnBattery:false}),'On. '+light+'Scans and search by meaning wait until the computer is plugged in.');
 assert.equal(said({state:'on',fullOnBattery:true}),'On. '+light+'So are scans and what search by meaning needs.');
 assert.equal(said({state:'off',fullOnBattery:null}),'Off. When on: '+light+'Scans and search by meaning wait until the computer is plugged in.');
});
test('after a restart the file that was too heavy is named, and only surely where that is sure',()=>{
 const s=scene(),said=heavy=>{s.window.letter({kind:'session',after:0,resumed:true,view:null,heavy});return s.els.message.textContent};
 assert.equal(said({name:'a.pptx',certain:true}),'The window restarted: “a.pptx” was too heavy to show as it looks.');
 assert.equal(said({name:'a.pptx',certain:false}),'The window restarted. “a.pptx” may have been too heavy.');
 assert.equal(said(null),'The window restarted.');
 let again=null;s.window.Space.again=x=>{again=x};s.window.letter({kind:'session',after:0,resumed:true,view:{question:'x',open:{handle:'s:1',view:null}}});assert.equal(again.handle,'s:1');
});
test('after a restart the window promises nothing, and says so when Settings was open',()=>{
 const said=more=>{const s=scene();s.window.letter({kind:'session',after:0,resumed:true,view:null,...more});return s.els.message.textContent};
 assert.match(said({settings:false}),/^The window restarted[.](?! Look)/);
 assert.match(said({settings:true}),/^The window restarted[.] Look at Settings again: your last changes there may not be saved[.]/);
 const t=scene();let bare=0;t.window.FileView.bare=()=>bare++;t.window.letter({kind:'session',after:0,resumed:true,view:null,covers:true});assert.equal(bare,0);t.window.letter({kind:'session',after:0,resumed:true,view:null,covers:false});assert.equal(bare,1);
 const s=scene(),told=()=>s.sent.filter(m=>m.kind==='settings').map(m=>m.open);
 s.run('showPanel()');assert.deepEqual(told(),[true]);s.run('closePanel()');assert.deepEqual(told(),[true,false]);
});
test('the settings say how many files cannot be searched by their words yet',()=>{
 const r=reading(),line=(work,waiting)=>{r.to(work,waiting);return tipOf(r.line().children[0])};
 assert.match(line('reading',{reading:130}),/130 files still to read/);
 // A phone's photos wait for recognition too; they are not called scanned pages.
 assert.match(line('reading',{recognition:1}),/1 scan or photo still to read/);assert.match(line('recognition',{recognition:1285}),/1,285 scans and photos still to read/);
 assert.doesNotMatch(line('reading',{}),/still to read/);
});
test('scans read in another language than the files are offered once on the start screen, and nothing is enabled',()=>{
 const s=scene(),models=()=>s.sent.filter(m=>m.kind==='models').length,offer=s.els.scanOffer;
 const read={...s.status,languages:['eng'],found:{languages:['eng']}};
 s.window.letter({...read,busy:true});assert.equal(models(),0,'not while the check runs');
 s.window.letter(read);assert.equal(models(),1);s.window.letter(read);assert.equal(models(),1,'once per index');
 const items=[{name:'deu',purpose:'Read German text with Tesseract.'},{name:'eng',purpose:'Read English text with Tesseract.'},{name:'fra',purpose:'Read French text with Tesseract.'}];
 s.window.letter({kind:'models',items,languageHint:'deu',readWithoutHint:12});
 assert.equal(offer.hidden,false);
 assert.equal(offer.querySelector('span').textContent,'Read scans in German?');
 assert.match(tipOf(offer.querySelector('span')),/Many of your files are in German, but scans and photos were read as English/);
 assert.ok(offer.querySelectorAll('button').some(b=>b.textContent==='Yes'));
 assert.equal(s.sent.filter(m=>m.kind==='apply'||m.kind==='fetch').length,0,'nothing chosen or downloaded');
 offer.querySelectorAll('button').find(b=>b.textContent==='No').click();assert.equal(offer.hidden,true);
 assert.deepEqual(s.sent.filter(m=>m.kind==='notNow'),[{kind:'notNow',code:'deu'}],'the answer is kept with the window choices');
 const t=scene();t.window.letter(read);t.window.letter({kind:'models',items,languageHint:'deu',readWithoutHint:12});assert.equal(t.els.scanOffer.hidden,false);
 t.window.letter({...read,languages:['eng','deu'],index:{...read.index,commit:4}});assert.equal(t.els.scanOffer.hidden,true,'gone once German is chosen');
 const u=scene();u.window.letter(read);u.window.letter({kind:'models',items,languageHint:null});assert.equal(u.els.scanOffer.hidden,true);
 const v=scene();v.window.letter(read);v.window.letter({kind:'models',items,languageHint:'deu',readWithoutHint:0});assert.equal(v.els.scanOffer.hidden,true,'no scan or photo was read yet');
 // After a restart the answer is in the window choices; it is about German only.
 const w=scene();w.window.letter({...read,notNow:['deu']});w.window.letter({kind:'models',items,languageHint:'deu',readWithoutHint:12});assert.equal(w.els.scanOffer.hidden,true);
 const x=scene();x.window.letter({...read,notNow:['deu']});x.window.letter({kind:'models',items,languageHint:'fra',readWithoutHint:3});
 assert.equal(x.els.scanOffer.hidden,false);assert.match(full(x.els.scanOffer),/in French/);
});
test('pages waiting for a chosen language that is not here say so in the ring, and offer its download for review',()=>{
 const s=scene(),offer=s.els.languageOffer,models=()=>s.sent.filter(m=>m.kind==='models').length;
 const german={...s.status,languages:['eng','deu'],files:{listed:2825,waiting:{reading:0,recognition:2509}},languageWait:{pages:2509,missing:['deu']}};
 const items=[{name:'deu',purpose:'Read German text with Tesseract.',size:1500000,state:'missing'},{name:'eng',purpose:'Read English text with Tesseract.',state:'usable'}];
 s.window.letter(german);assert.equal(models(),1,'the names and sizes are asked for once');s.window.letter(german);assert.equal(models(),1);
 s.window.letter({kind:'models',items});
 assert.equal(ringSays(s),'2,509 scans and photos read as English until German is added');assert.equal(s.run('Progress.of(status).rest.join()'),'2,509 scans and photos read as English until German is added','the settings too');
 assert.equal(offer.hidden,false);
 assert.equal(offer.querySelector('span').textContent,'Read German scans? It needs a download of 1.5 MB.','what it costs stands in sight');
 assert.equal(s.sent.filter(m=>m.kind==='apply'||m.kind==='fetch').length,0,'nothing chosen or downloaded');
 offer.querySelectorAll('button').find(b=>b.textContent==='No').click();assert.equal(offer.hidden,true);
 assert.deepEqual(s.sent.filter(m=>m.kind==='notNow'),[{kind:'notNow',code:'deu'}],'the answer is kept with the window choices');
 assert.match(ringSays(s),/read as English until German is added/,'the ring keeps saying what it waits for');
 // After a restart the wait comes from the last full check, and the answer from the window choices.
 const t=scene();t.window.letter(german);t.window.letter({kind:'models',items});assert.equal(t.els.languageOffer.hidden,false);
 t.els.languageOffer.querySelectorAll('button').find(b=>b.textContent==='Yes').click();
 assert.equal(t.run('scanOffer.pick'),'deu','the review opens on German');
 const u=scene();u.window.letter({...german,notNow:['deu']});u.window.letter({kind:'models',items});
 assert.equal(u.els.languageOffer.hidden,true);assert.match(ringSays(u),/until German is added/);
 // Once German is here the wait is gone and so are the words.
 const v=scene();v.window.letter(german);v.window.letter({kind:'models',items});v.window.letter({...german,languageWait:null});
 assert.equal(v.els.languageOffer.hidden,true);assert.equal(ringSays(v),'Files waiting to be read');
});
test('scans that wait because no text reader is on this computer say what is missing and what to do, per system',()=>{
 const items=[{name:'ppocr6-small',purpose:'Read scanned pages and document pictures on the CPU, where the system has no Tesseract.',size:24000000,state:'not asked'}];
 const wait={...scene().status,files:{listed:250,waiting:{reading:0,recognition:77}}};
 const look=(readerWait,more={})=>{const s=scene();s.window.letter({...wait,readerWait,...more});s.window.letter({kind:'models',items});return s};
 // Linux with a known package manager: the package and the line that installs it.
 const s=look({pages:77,windows:false,install:{package:'tesseract-ocr',command:'sudo apt install tesseract-ocr'}}),offer=s.els.readerOffer;
 assert.equal(ringSays(s),'77 scans and photos can’t be read yet');assert.equal(s.run('Progress.of(status).rest.join()'),'77 scans and photos can’t be read yet','the settings too');
 assert.equal(offer.hidden,false);
 assert.equal(offer.querySelector('span').textContent,'Read scans and photos? It needs a download of 24 MB.');
 assert.equal(tipOf(offer.querySelector('span')),'Or install tesseract-ocr: the command is in Settings, under Text in scans.');
 assert.equal(s.sent.filter(m=>m.kind==='apply'||m.kind==='fetch').length,0,'nothing chosen or downloaded');
 offer.querySelectorAll('button').find(b=>b.textContent==='Yes').click();
 assert.equal(s.run('scanOffer.pick'),'ppocr6-small','the review opens on the offline reader');
 offer.querySelectorAll('button').find(b=>b.textContent==='No').click();assert.equal(offer.hidden,true);
 assert.deepEqual(s.sent.filter(m=>m.kind==='notNow'),[{kind:'notNow',code:'reader'}],'the answer is kept with the window choices');
 assert.match(ringSays(s),/77 scans and photos can’t be read yet/,'the ring keeps saying what it waits for');
 const t=look({pages:77,windows:false,install:{package:'tesseract-ocr',command:'sudo apt install tesseract-ocr'}},{notNow:['reader']});
 assert.equal(t.els.readerOffer.hidden,true,'not asked again after a restart');
 // Linux whose package manager is not known: no package name is guessed.
 const u=look({pages:77,windows:false,install:null});
 assert.equal(tipOf(u.els.readerOffer.querySelector('span')),'Or install Tesseract from your system’s software source.');
 // Windows: JustSearch does not use a Tesseract there; the offline reader is the way.
 const w=look({pages:77,windows:true,install:null});
 assert.equal(tipOf(w.els.readerOffer.querySelector('span')),'');
 assert.doesNotMatch(full(w.els.readerOffer),/Tesseract/);
 // Once a reader is here the wait is gone, and so are the words.
 const x=look({pages:77,windows:false,install:null});x.window.letter({...wait,readerWait:null});
 assert.equal(x.els.readerOffer.hidden,true);assert.equal(ringSays(x),'Files waiting to be read');
});
test('Copy beside the line that installs a reader copies it, and says so where it can’t',()=>{
 const command='sudo apt install tesseract-ocr',s=board({readerWait:{pages:3,windows:false,install:{package:'tesseract-ocr',command}}}),{doc}=s,body=doc.body,taken=[];
 s.models([{name:'ppocr6-small',purpose:'Read scans.',size:9,licence:'x',source:['x'],state:'not asked',digest:'a'}]);
 doc.execCommand=()=>{const field=body.all().find(n=>n.name==='textarea'&&n.className==='sr');if(!field)return false;taken.push(field.value);return true};
 body.kids=[];const copy=s.named('Copy',s.card('scans')),news=s.els.message;copy.focus();copy.click();assert.deepEqual(taken,[command]);assert.equal(news.textContent,'Command copied');assert.equal(s.at(),copy,'and the keyboard is where it was');
 const dialog=s.run("document.createElement('dialog')");doc.querySelectorAll=q=>q==='dialog[open]'?[dialog]:[];doc.execCommand=()=>{taken.push(dialog.kids.length);return true};copy.click();assert.equal(taken.at(-1),1,'in a dialog, where alone something can be selected then');
 doc.querySelectorAll=()=>[];doc.execCommand=()=>false;copy.click();assert.equal(news.textContent,'Could not copy. Select the line instead.');
});
test('news is said over the open settings, and in a dialog that hides everything else',()=>{
 const css=text('look/base.css'),values=text('look/values.css'),notice=+/--layer-notice:(\d+)/.exec(values)[1],panel=+/#panel\{[^}]*z-index:(\d+)/.exec(text('look/settings.css'))[1];
 assert.match(css,/#message\{[^}]*z-index:var\(--layer-notice\)/);assert.ok(panel<notice);
 const s=board(),dialog=s.run("document.createElement('dialog')");s.run("tell('Command copied')");assert.equal(s.els.message.hidden,false);
 s.doc.querySelectorAll=q=>q==='dialog[open]'?[dialog]:[];s.run("tell('Again')");assert.equal(s.els.message.up,dialog,'nothing outside an open dialog is seen');
});
test('after a change of scan languages the ring says scans and photos are read again, until that run ends',()=>{
 const s=scene(),line=()=>ringSays(s);
 s.run("apply([{op:'languages',languages:['deu','eng']}])");const id=s.sent.at(-1).id;
 s.window.letter({...s.status,busy:true,run:{work:'walking'}});
 s.window.letter({kind:'applied',id,saved:1});
 assert.equal(line(),'Reading scans and photos again');
 s.window.letter({...s.status,busy:true,run:{work:'walking'}});assert.match(line(),/^Reading scans and photos again/);
 s.window.letter({...s.status,busy:false});assert.equal(line(),'');
 s.window.letter({...s.status,busy:true,run:{work:'walking'}});assert.match(line(),/^Checking folders/,'a later check is not called a reread');
 const t=scene();t.run("apply([{op:'pace',pace:'full'}])");const other=t.sent.at(-1).id;
 t.window.letter({...t.status,busy:true,run:{work:'walking'}});t.window.letter({kind:'applied',id:other,saved:1});
 assert.match(ringSays(t),/^Checking folders/);
});
test('a described search that found little mentions searching by meaning once, with its size, until No',()=>{
 const off={mode:'words',lists:{words:'ran',meaning:'off: no model'}},items=[{name:'bekko-a8m',purpose:'Find passages by meaning.',size:164462521,state:'not asked'}];
 const s=scene(),box=s.els.meaningOffer;
 s.ask('brief vom vermieter wegen schimmel');s.answer([],{content:off});
 assert.equal(box.hidden,true,'not before its size is known');
 assert.equal(s.sent.filter(m=>m.kind==='models').length,1);
 s.window.letter({kind:'models',items,languageHint:null});
 assert.equal(box.hidden,false);assert.equal(box.querySelector('span').textContent,'Search by meaning? It needs a download of 164 MB.');
 assert.equal(s.sent.filter(m=>m.kind==='fetch'||m.kind==='fetchModel'||m.kind==='apply').length,0,'nothing fetched or chosen');
 s.ask('schimmel');s.answer([],{content:off});assert.equal(box.hidden,true,'one word is not a description');
 s.ask('brief vom vermieter wegen schimmel');s.answer([s.row('/h/a.txt',{lines:[{line:1,text:'Frau Vukelić hat vom 1. Juli'}]})],{content:off});assert.equal(box.hidden,false,'a loose match on a short word is little');
 s.ask('brief vom vermieter wegen schimmel');s.answer([s.row('/h/Brief.txt',{lines:[{line:1,text:'Ihr Vermieter, wegen Schimmel im Bad'}]})],{content:off});assert.equal(box.hidden,true,'it found the description');
 s.ask('brief vom vermieter wegen schimmel');s.answer([],{content:{...off,lists:{words:'ran',meaning:'ran'}}});assert.equal(box.hidden,true,'meaning already searched');
 s.ask('brief vom vermieter wegen schimmel');s.answer([],{content:off});assert.equal(box.hidden,false);
 box.querySelectorAll('button').find(b=>b.textContent==='No').click();
 assert.equal(box.hidden,true);assert.deepEqual(s.sent.filter(m=>m.kind==='notNow'),[{kind:'notNow',code:'meaning'}]);
 s.ask('rechnung fahrrad bremsen kette');s.answer([],{content:off});assert.equal(box.hidden,true,'never again in this window');
 const t=scene();t.window.letter({...t.status,notNow:['meaning']});t.ask('brief vom vermieter wegen schimmel');t.answer([],{content:off});
 t.window.letter({kind:'models',items,languageHint:null});assert.equal(t.els.meaningOffer.hidden,true,'nor after a restart');
 // Photos that were asked for, that look like it or were taken then and there are found.
 const p=scene(),said=(q,rows,more={})=>{p.ask(q);p.answer(rows,{content:off,...more});return !p.els.meaningOffer.hidden};
 p.ask('brief vom vermieter wegen schimmel');p.answer([],{content:off});p.window.letter({kind:'models',items,languageHint:null});
 const photo=(more={})=>p.row('/h/DCIM/IMG_1.jpg',{kind:'picture',taken:'2025-12-28',...more}),q='photos from december 2025';
 assert.equal(said(q,[]),true,'nothing found');assert.equal(said(q,[p.row('/h/Notes.txt')],{pictures:true}),true,'no photo among what was found');
 assert.equal(said(q,[photo()],{pictures:true}),false,'photos were asked for and found');
 assert.equal(said('children playing beside water',[],{alike:[photo()]}),false,'one that looks like it');
 assert.equal(said('december 2025 valletta harbour',[photo({near:'Valletta'})]),false,'taken then and there');assert.equal(said('christmas market lights evening',[photo()]),true,'any other photo is little');
 const bill=p.row('/h/Bill.txt',{lines:[{line:1,text:'Your energy bill'}]});assert.equal(said('energy bill about from december',[bill],{little:['about','from']}),false,'little words are not what a file has to hold');
});
test('what is typed is asked by words first: searching by meaning is offered where it is missing, not where its results follow or it is there already',()=>{
 const typed={mode:'words',lists:{words:'ran',meaning:'off: not asked'},not_covered:{exact:true,folders_incomplete:0,folders_not_seen:0,recognition:{waiting:0,failed:0}}},items=[{name:'bekko-a8m',purpose:'Find files.',size:5e6,state:'not asked'}];
 const said=(more={},known=null,meaningReady=false)=>{const s=scene();if(meaningReady)s.window.letter({...s.status,meaningReady});s.ask('brief vom vermieter');s.answer([],{content:typed,name_matches:0,...more});if(known)s.window.letter({kind:'models',items:known,languageHint:null});if(known)s.ask('noch ein brief vom vermieter');if(known)s.answer([],{content:typed,name_matches:0,...more});return s.run('!!meaningMissing(list.data)')};
 assert.deepEqual([said(),said({},items),said({meaningFollows:true}),said({},[{...items[0],state:'usable'}]),said({},null,true)],[true,true,false,false,false]);
});
test('a word search that found nothing offers searching by meaning on its page, after reading has finished, and a plain button after No',()=>{
 const off={mode:'words',lists:{words:'ran',meaning:'off: no model'},not_covered:{exact:true,folders_incomplete:0,folders_not_seen:0,recognition:{waiting:0,failed:0}}};
 const items=[{name:'bekko-a8m',purpose:'Find files from a description.',size:164462521,state:'not asked'}];
 const s=scene(),page=()=>s.els.results.textContent,buttons=()=>s.els.results.querySelectorAll('button');
 s.ask('dentist');s.answer([],{content:off,name_matches:0});
 assert.match(page(),/Nothing found/);
 assert.match(page(),/say it in other words[.] Search by meaning can find them, on this computer[.] It needs a download[.]/);
 assert.equal(s.sent.filter(m=>m.kind==='models').length,1,'its size is asked for');
 s.window.letter({kind:'models',items,languageHint:null});
 assert.match(page(),/It needs a download of 164 MB[.]/);
 assert.equal(buttons()[0].textContent,'Search by meaning…');assert.ok(buttons()[0].classList.contains('primary'));
 assert.equal(buttons().filter(b=>b.classList.contains('primary')).length,1);
 assert.equal(s.els.meaningOffer.hidden,true,'not also the line above results');
 assert.equal(s.sent.filter(m=>m.kind==='fetchModel'||m.kind==='apply').length,0,'nothing fetched or chosen');
 // While files are still being read the page says how much is left, not the offer.
 s.window.letter({...s.status,busy:true,run:{work:'reading'},files:{listed:900,waiting:{reading:300,recognition:0}}});
 s.ask('doctor');s.answer([],{content:off,name_matches:0});
 assert.match(page(),/Reading files is still under way/);assert.doesNotMatch(page(),/meaning/);
 s.window.letter({...s.status});
 s.ask('holiday');s.answer([],{content:{...off,lists:{words:'ran',meaning:'ran'}},name_matches:0});assert.doesNotMatch(page(),/meaning/,'meaning search already ran');
 s.ask('holiday');s.answer([],{content:off,name_matches:0});
 buttons().find(b=>b.textContent==='No').click();
 assert.deepEqual(s.sent.filter(m=>m.kind==='notNow'),[{kind:'notNow',code:'meaning'}],'kept with the window choices');
 assert.doesNotMatch(page(),/Search by meaning can find/,'the page quietens at once');
 assert.ok(buttons().some(b=>b.textContent==='Search by meaning…'));
 const t=scene();t.window.letter({...t.status,notNow:['meaning']});t.ask('dentist');t.answer([],{content:off,name_matches:0});
 assert.doesNotMatch(t.els.results.textContent,/Search by meaning can find/,'after No no description');
 const plain=t.els.results.querySelectorAll('button').find(b=>b.textContent==='Search by meaning…');
 assert.ok(plain,'one plain way out stays');assert.equal(plain.classList.contains('primary'),false);
});
test('each way of searching shows only its own downloads, and a language Tesseract has is already on this computer',()=>{
 const s=board({languages:['eng']}),items=[{name:'eng',purpose:'Read English text with Tesseract.',size:4113088,licence:'Apache-2.0',source:['raw.githubusercontent.com'],state:'not asked',digest:'d'},
  {name:'bekko-a8m',purpose:'Find files from a description.',size:164462521,licence:'MIT',source:['huggingface.co'],state:'not asked',digest:'e'},
  {name:'ppocr6-small',purpose:'Read scans.',size:68464424,licence:'Apache-2.0',source:['huggingface.co'],state:'not asked',digest:'f'}];
 const has=kind=>Array.from(s.run(`kindViews.${kind}.items.map(m=>m.name)`)),state=kind=>s.card(kind).querySelector('.kindState')?.textContent;
 s.models(items,{systemOcr:true,systemLanguages:['eng','osd']});
 assert.deepEqual([has('meaning'),has('scans'),has('pictures')],[['bekko-a8m'],['eng','ppocr6-small'],[]]);
 assert.ok(s.named('Download, 164 MB',s.card('meaning')));assert.equal(state('scans'),'On');s.press('Change the languages scans are read in');
 const row=()=>s.card('scans').querySelectorAll('.formRow')[0],fetch=()=>row().querySelectorAll('button').filter(b=>/Download/.test(b.textContent)).map(b=>b.textContent);
 assert.equal(row().querySelector('span').textContent,'English');assert.deepEqual(fetch(),[],'nothing to download');
 s.models(items,{systemOcr:true,systemLanguages:[]});if(!row())s.press('Change the languages scans are read in');assert.equal(row().querySelector('small').textContent,'Not downloaded');assert.deepEqual(fetch(),['Download, 4.1 MB']);
});
test('search in pictures and in recordings are turned off and on where their downloads stand, and each says what stays',()=>{
for(const [model,field,name,stays,off] of [['embeddinggemma-2','pictures','What pictures show',/none is found by what it shows/,/not looked at/],['granite-speech-5','recordings','Speech in recordings',/already heard are still found/,/Those already heard are still found/]]){
 const s=board(),items=[{name:model,purpose:'Find photos.',size:315807148,licence:'Apache-2.0',source:['huggingface.co'],state:'usable',digest:'d'}],card=s.card(field);s.models(items);
 assert.equal(s.knob(name).checked,true);assert.match(tipOf(s.knob(name)),stays);s.flip(name);
 assert.deepEqual(JSON.parse(JSON.stringify(s.applies().at(-1).changes)),[{op:field,[field]:'off'}]);
 s.saved();s.tell({[field]:'off'});assert.equal(s.knob(name).checked,false);assert.match(card.textContent,off,'in sight, not only on pointing');assert.ok(s.all('.t-'+field)[0].classList.contains('cannot'),'and lies pale among the examples');
 s.flip(name);assert.deepEqual(JSON.parse(JSON.stringify(s.applies().at(-1).changes)),[{op:field,[field]:'on'}]);
 s.models(items.map(m=>({...m,state:'not asked'})));assert.equal(s.knob(name),undefined);assert.ok(s.named('Download, 316 MB',card));
}
});
const settingsFor=(model,field,item)=>{
 const s=board();s.models([{name:model,purpose:'Find.',size:9,licence:'MIT',source:['huggingface.co'],digest:'d',...item}]);return s.card(field);
};
const LACKS=[['embeddinggemma-2','pictures','no /usr/bin/ffmpeg, /usr/bin/ffprobe, /usr/bin/bwrap','Only photos are looked at until ffmpeg and bubblewrap are installed.'],
 ['embeddinggemma-2','pictures','no /usr/bin/ffmpeg','Only photos are looked at until ffmpeg is installed.'],
 ['embeddinggemma-2','pictures','a system program cannot be sealed off on this platform','Only photos are looked at on this system.'],
 ['embeddinggemma-2','pictures','bwrap: setting up uid map: Permission denied','Only photos are looked at: this system doesn’t let videos be opened safely.'],
 ['embeddinggemma-2','pictures','/usr/bin/ffmpeg does not work','Videos are not looked at: ffmpeg doesn’t work on this computer.']];
test('a download whose programs are missing is not called ready',()=>{
 for(const [model,field,lacks] of LACKS)
  assert.equal(settingsFor(model,field,{state:'usable',lacks}).querySelector('.kindState').textContent,'Partly ready');
 assert.equal(settingsFor('granite-speech-5','recordings',{state:'usable',lacks:null}).querySelector('.kindState'),null);
});
test('the settings name the programs to install, before the download too',()=>{
 for(const [model,field,lacks,line] of LACKS)for(const state of ['usable','not asked']){
  const detail=settingsFor(model,field,{state,lacks}),said=detail.querySelectorAll('.warning').map(n=>n.textContent);
  assert.deepEqual([...said],[line]);
  assert.equal(detail.querySelectorAll('button').some(b=>/^Download/.test(b.textContent)),state!=='usable','photos need no other program');
 }
});
test('a download without a connection says so, not that the file was bad',()=>{
 const s=board(),said=why=>{s.models([{name:'bekko-a8m',purpose:'Find files.',size:9,licence:'MIT',source:['huggingface.co'],state:'failed',digest:'e',why}]);return s.card('meaning').querySelector('.warning').textContent};
 for(const why of ['curl failed (exit status: 6): curl: (6) Could not resolve host: huggingface.co','curl failed (exit code: 7): curl: (7) Failed to connect','curl failed (exit status: 28)'])
  assert.match(said(why),/^No connection to the download/);
 assert.match(said('curl failed (exit status: 22): 404'),/could not be checked and is not used/);
 assert.match(said('wrong sha256'),/arrived damaged and is not used/);assert.ok(s.named('Try again…'));
});
test('the language chosen from the start screen offer is read first; one ticked in the panel alone is added after',()=>{
 const s=scene(),use=(codes,name,on,offered)=>[...s.run('useLanguage')(codes,name,on,offered)];
 assert.deepEqual(use(['eng'],'deu',true,'deu'),['deu','eng']);
 assert.deepEqual(use(['eng'],'deu',true,''),['eng','deu']);
 assert.deepEqual(use(['deu','eng'],'deu',false,'deu'),['eng']);
 assert.deepEqual(use(['eng','deu'],'deu',true,'deu'),['deu','eng']);
});
test('a folder that is no longer at its saved location is said on the start screen, with a way straight to its row',()=>{
 const s=scene(),line=s.els.folderGone;
 const gone=more=>({...s.status,folders:[...s.status.folders,{folder:1,name:'/h/Archiv',look:'complete',omitted:[],noLongerHere:true},...(more||[])]});
 s.window.letter(gone());
 assert.equal(line.hidden,false);
 assert.equal(line.querySelector('span').textContent,'Archiv is no longer there, so its files can’t be found.','in sight, with the act');
 assert.match(text('look/shell.css'),/#line>p>span\{[^}]*overflow-wrap:anywhere/,'a long name without a space stays inside the window');
 assert.equal(tipOf(line.querySelector('span')),'/h/Archiv');
 assert.doesNotMatch(tipOf(s.els.ring),/no longer/,'said once, in the line with the action');
 const focused=[],focus=Node.prototype.focus;Node.prototype.focus=function(){focused.push(this.id)};
 try{line.querySelectorAll('button').find(b=>b.textContent==='Find it').click()}finally{Node.prototype.focus=focus}
 assert.equal(s.els.panel.open,true);
 assert.equal(focused.at(-1),'relocate-1','focus lands on that folder’s Choose new location');
 const t=scene();t.window.letter(gone([{folder:2,name:'/h/Alt',look:'complete',omitted:[],noLongerHere:true}]));
 assert.equal(t.els.folderGone.querySelector('span').textContent,'2 folders are no longer there, so their files can’t be found.');
 assert.equal(tipOf(t.els.folderGone.querySelector('span')),'/h/Archiv\n/h/Alt');
 const u=scene();u.window.letter(u.status);assert.equal(u.els.folderGone.hidden,true);
});
test('Thunderbird mail no chosen folder covers is offered in settings and once on the start screen; nothing is added without the press',()=>{
 // As in the page, every offer starts hidden until it paints itself.
 const scene0=scene,fresh=()=>{const x=scene0();for(const id of ['needs','spaceTrouble','folderGone','meaningOffer','readerOffer','languageOffer','scanOffer','backgroundOffer','mailOffer','assistantOffer','updateLine'])x.els[id].hidden=true;return x};
 const mail={name:'/h/.thunderbird',folders:[{choice:7,name:'/h/.thunderbird'}]},places=s=>s.window.letter({kind:'places',folders:[],mail:[mail]});
 const s=fresh(),offer=s.els.mailOffer;places(s);
 assert.equal(offer.hidden,false);assert.equal(offer.querySelector('span').textContent,'Add Thunderbird mail?');assert.equal(tipOf(offer.querySelector('span')),'Thunderbird mail found in /h/.thunderbird.');
 assert.equal(s.sent.filter(m=>m.kind==='apply').length,0,'nothing added by itself');
 offer.querySelectorAll('button').find(b=>b.textContent==='Yes').click();
 assert.deepEqual(s.sent.filter(m=>m.kind==='apply').at(-1).changes,[{op:'add',choice:7}]);
 const t=fresh();places(t);t.els.mailOffer.querySelectorAll('button').find(b=>b.textContent==='No').click();
 assert.equal(t.els.mailOffer.hidden,true);assert.deepEqual(t.sent.filter(m=>m.kind==='notNow'),[{kind:'notNow',code:'thunderbird'}]);
 for(const more of [{notNow:['thunderbird']},{folders:[{folder:0,name:'/h',look:'complete',omitted:[]}]},{folders:[{folder:0,name:'/h',look:'complete',omitted:['Old/']}]},{folders:[{folder:0,name:'/h',look:'complete',omitted:['/programs']},{folder:1,name:'/h/.thunderbird',look:'complete',omitted:[]}]}]){
  const u=fresh();u.window.letter({...u.status,...more});places(u);assert.equal(u.els.mailOffer.hidden,true,JSON.stringify(more));
 }
 // Only the assistants are asked about after it: any other, also one that comes later, stands instead of it.
 const w=fresh();places(w);assert.deepEqual(lineShown(w),['mailOffer']);
 w.window.letter({...w.status,installed:true,schedule:'no',chain:'reading'});assert.deepEqual(lineShown(w),['backgroundOffer']);
 const v=fresh();places(v);v.run('showPanel()');
 const line=()=>v.run('panel').all().find(n=>n.name==='button'&&n.textContent==='+ Thunderbird mail');
 assert.equal(tipOf(line()),'Found in /h/.thunderbird.');
 line().click();
 assert.deepEqual(v.run('editing.folders').map(f=>f.name).slice(-1),['/h/.thunderbird'],'chosen like any folder');
 assert.deepEqual(v.sent.filter(m=>m.kind==='apply').at(-1).changes,[{op:'add',choice:7}],'and added at once, as every addition in settings');
 assert.equal(v.run('offerPlaces()').all().some(n=>n.textContent==='+ Thunderbird mail'),false,'no longer offered once chosen');
});
test('the start screen offers a few searches this person\'s files answer, and a press types one',()=>{
 const t=scene();
 const asks=()=>t.sent.filter(m=>m.kind==='examples');
 assert.deepEqual(asks().map(m=>m.scope),['s'],'asked once for the ready index');
 assert.equal(t.els.examples.hidden,true,'nothing shown before the index answered');
 t.window.letter({kind:'examples',scope:'other',items:['rechnung']});
 assert.equal(t.els.examples.hidden,true,'an answer for other folders is not shown');
 t.window.letter({kind:'examples',scope:'s',items:['rechnung','bilder vom august 2025','insurance','one too many']});
 const shown=t.els.examples.querySelectorAll('button');
 assert.equal(t.els.examples.hidden,false);
 assert.deepEqual(shown.map(b=>b.textContent),['rechnung','bilder vom august 2025','insurance'],'at most three, as sent');
 assert.equal(shown[0].attrs['aria-label'],'Search for rechnung');
 t.window.letter({...t.status,files:{listed:10,waiting:{reading:0,recognition:0}}});
 assert.equal(asks().length,1,'the same index is not asked again');
 t.window.letter({...t.status,busy:true,index:{...t.status.index,commit:4}});
 assert.equal(asks().length,1,'never while a check is running');
 assert.equal(t.els.examples.hidden,false,'the examples shown stay');
 t.window.letter({...t.status,index:{...t.status.index,commit:4}});
 assert.equal(asks().length,2,'a new index is asked once the check is over');
 t.window.letter({kind:'examples',scope:'s',stopped:true});
 assert.equal(t.els.examples.hidden,false,'stopped by typing: the examples shown stay');
 t.window.letter({...t.status,index:{...t.status.index,commit:4}});
 assert.equal(asks().length,3,'and are asked again from the start screen');
 t.window.letter({kind:'examples',scope:'s',stopped:true});t.turn();assert.equal(asks().length,4,'also by itself, though no other status comes');
 t.turn();assert.equal(asks().length,4,'and once');
 shown[1].click();
 t.window.letter({...t.status,index:{...t.status.index,commit:7}});
 assert.equal(asks().length,4,'not while a search is shown');
 assert.equal(t.run('input.value'),'bilder vom august 2025','a press types the example');
 assert.equal(t.run('list.question'),'bilder vom august 2025','and searches it');
 t.window.letter({kind:'examples',scope:'s',items:[]});
 assert.equal(t.els.examples.hidden,true,'no example that no longer answers well');
});
test('the first window offers one press that suits most people, the home folder, says on pointing what it holds, and keeps the promise in one quiet line',()=>{
 // The places arrive before the folderless state here; the page also redraws when they come after.
 const start=folders=>{const s=scene();s.window.letter({kind:'places',folders,mail:[]});s.window.letter({...s.status,folders:[],chosen:false,revision:'2'});return s};
 const place=(label,choice)=>({label,choice,name:'/home/mara'+(label==='Home'?'':'/'+label)});
 const s=start([place('Documents',1),place('Desktop',2),place('Downloads',3),place('Home',4)]);
 const box=s.els.intro.querySelector('.startChoices'),buttons=box.querySelectorAll('button');
 assert.deepEqual(buttons.map(b=>b.textContent),['Your home folder','Choose another folder','Documents','Desktop','Downloads']);
 assert.ok(buttons[0].classList.contains('primary'),'the home folder is the main answer');
 assert.equal(tipOf(buttons[0]),'/home/mara\nHolds your Documents, Desktop and Downloads. Right for most people.\nNothing moves or changes in your folders.');
 assert.deepEqual(s.els.intro.querySelectorAll('p').map(n=>n.textContent),['Search stays on this computer.'],'one quiet line: the promise, nothing more');
 buttons[0].click();
 assert.equal(s.els['launch-title'].textContent,'Search here?');
 assert.match(s.els.intro.textContent,/\/home\/mara/);
 const stored=start([{...place('Home',4),kept:['.cache/']}]);stored.els.intro.querySelector('.startChoices').querySelector('button').click();
 assert.equal(stored.els.intro.querySelectorAll('.pick').length,1,'a home folder that stores something for programs is chosen by the one press too');
 assert.equal(s.els.intro.querySelector('.pick').querySelector('.nameTail')?.textContent,'/mara','the end of its place is never cut');
 const name='Einladungen und Protokolle der Mitgliederversammlungen seit 1998',long=start([place('Home',4)].map(p=>({...p,name:'/home/mara/'+name})));long.els.intro.querySelector('.startChoices').querySelectorAll('button')[0].click();
 assert.equal(long.els.intro.querySelector('.pick').querySelector('.nameTail')?.textContent,'/'+name,'however long it is');
 assert.deepEqual(s.els.intro.querySelectorAll('p').map(n=>n.textContent),['Search stays on this computer.'],'the promise stays under Start searching');
 assert.equal(s.els.intro.querySelector('.places').hidden,true,'the home folder holds Documents, Desktop and Downloads: none is offered again');
 const v=start([place('Documents',1),place('Desktop',2),place('Downloads',3),place('Home',4)]);
 v.els.intro.querySelector('.startChoices').querySelectorAll('button').find(b=>b.textContent==='Documents').click();
 assert.deepEqual(v.els.intro.querySelector('.places').querySelectorAll('button').map(b=>b.textContent),['+ Desktop','+ Downloads','+ Home'],'only places no chosen folder holds');
 // A home without Documents or Downloads entries: Home still says what it is.
 const t=start([place('Home',4)]);
 assert.match(tipOf(t.els.intro.querySelector('.startChoices').querySelector('button')),/Where your own files are kept. Right for most people./);
 assert.deepEqual(t.els.intro.querySelector('.startChoices').querySelectorAll('button').map(b=>b.textContent),['Your home folder','Choose another folder']);
 // No home known: choosing a folder stays the one answer.
 const u=start([]);
 assert.equal(u.els.intro.querySelector('.startChoices').querySelector('button').textContent,'Choose a folder');
});
const plain=v=>JSON.parse(JSON.stringify(v));
const applies=s=>s.sent.filter(m=>m.kind==='apply');
test('what programs store in a home folder stays out unless a switch says otherwise, and the mail in it stays in',()=>{
 const home={label:'Home',choice:4,name:'/home/mara',kept:['.cache/','.codex/','AppData/'],mail:[{choice:5,name:'/home/mara/AppData/Roaming/Thunderbird/Profiles',kept:[]}]};
 const start=(f=home)=>{const s=scene();s.window.letter({...s.status,folders:[],chosen:false,revision:'2'});s.run('pick()');
  s.window.letter({kind:'picked',id:s.sent.findLast(m=>m.kind==='pick').id,folders:[f]});return s};
 const s=start(),line=()=>s.els.intro.querySelector('.keptFiles'),knob=()=>line().querySelector('input'),said=()=>line().querySelector('small').textContent;
 const go=v=>v.els.intro.querySelectorAll('button').find(b=>b.textContent==='Start searching').click();
 assert.equal(knob().checked,false,'left out until told otherwise');
 assert.equal(said(),'In AppData, .cache and .codex','the names stand there before anything is counted');
 assert.deepEqual(plain(s.sent.filter(m=>m.kind==='kept')),[{kind:'kept',choice:4}],'asked once');
 s.window.letter({kind:'kept',choice:4,files:40379,all:true});
 assert.equal(said(),'40,379 files in AppData, .cache and .codex');
 s.window.letter({kind:'kept',choice:4,files:12000,all:false});
 assert.equal(said(),'More than 12,000 files in AppData, .cache and .codex','a count that was cut short says so');
 assert.deepEqual(s.els.intro.querySelectorAll('.path').map(n=>n.textContent),['/home/mara','Mail from Thunderbird'],'its mail is seen by its name and can be removed');
 go(s);
 assert.deepEqual(plain(applies(s).at(-1).changes),[{op:'add',choice:4,without:true},{op:'add',choice:5}]);
 // Told otherwise, everything is one folder.
 const u=start(),all=u.els.intro.querySelector('.keptFiles').querySelector('input'),rows=()=>u.els.intro.querySelectorAll('.pick').map(n=>n.classList.contains('within'));
 assert.deepEqual(rows(),[false,false]);all.checked=true;all.onchange();assert.deepEqual(rows(),[false,true]);go(u);
 assert.deepEqual(plain(applies(u).at(-1).changes),[{op:'add',choice:4}]);
 // Without the home folder there is nothing to say of it.
 const v=start();v.els.intro.querySelector('.pick').querySelector('button').click();
 assert.equal(v.els.intro.querySelector('.keptFiles'),null);assert.equal(v.els.intro.querySelectorAll('.pick').length,0);
 // Many names: three of them, all on pointing.
 const w=start({...home,kept:['.a/','.b/','.c/','.d/','AppData/'],mail:[]});
 assert.equal(w.els.intro.querySelector('.keptFiles').querySelector('small').textContent,'In AppData, .a, .b and 2 more');
 const x=start({...home,kept:[],mail:[]});
 assert.equal(x.els.intro.querySelector('.keptFiles'),null,'an ordinary folder says nothing');
});
test('a home folder added in the settings leaves out what programs store as well',()=>{
 const s=scene();s.run("showPanel('files')");s.run('pick()');
 const asked=s.sent.findLast(m=>m.kind==='pick');
 s.window.letter({kind:'picked',id:asked.id,folders:[{choice:7,name:'/home/mara',kept:['.cache/'],mail:[]}]});
 assert.deepEqual(plain(applies(s).at(-1).changes),[{op:'add',choice:7,without:true}]);
});
test('what programs store stands as one among the names left out in a home folder, and is taken in there; mail among it is still offered',()=>{
 const home={...TWO[1],name:'/h',omitted:['/programs','Old/']},s=board({folders:[TWO[0],home]}),r=rulesOf(s,1);
 s.clock.now=5000;s.menu(1,'Leave something out here…');s.clock.now=9000;
 assert.deepEqual(r.names(),['What programs store','Old/']);
 r.chip('What programs store').click();assert.ok(!r.names().join().includes('/programs'),'never by its sign');s.run('closePanel()');
 assert.deepEqual(plain(s.applies().at(-1).changes),[{op:'exclude',folder:1,entry:'/programs',omit:false}]);
 const mail=[{name:'/h/AppData/Mail',folders:[{choice:7,name:'/h/AppData/Mail'}]}],offered=folders=>{const u=scene();u.window.letter({kind:'places',folders:[],mail});return u.run('uncoveredMail')(folders).length};
 assert.equal(offered([home]),1);
});
test('a warning that opens and closes is a button that says whether it is open',()=>{
 const s=scene();
 const box=s.run("technical('exit status 1')"),summary=box.kids[0];
 assert.equal(summary.attrs.role,'button');assert.equal(summary.attrs['aria-expanded'],'false');
 box.open=true;for(const f of box.handlers.toggle||[])f({});
 assert.equal(summary.attrs['aria-expanded'],'true');
});
test('the folder of a mail program stands in the settings under the name it was chosen by, two of one program under their folders',()=>{
 const at=(...names)=>board({folders:names.map((name,i)=>({...TWO[0],folder:i,name}))}).all('.folder').map(l=>l.querySelector('.path').textContent);
 assert.deepEqual(at('C:\\Users\\mara\\AppData\\Roaming\\Thunderbird\\Profiles','/home/mara/.local/share/evolution/mail','/home/mara/Outlook','/home/mara/Letters'),
  ['Mail from Thunderbird','Mail from Evolution','Outlook','Letters']);
 assert.deepEqual(at('/home/mara/.thunderbird','/home/tom/.thunderbird'),['mara/.thunderbird','tom/.thunderbird']);
});
test('the end of a folder check is said once on the start screen, and not over a search',()=>{
 const s=scene(),speak=s.els.speak,busy={...s.status,busy:true,run:{work:'reading'}};
 s.window.letter(busy);assert.equal(speak.textContent,'');
 s.window.letter({...s.status,files:{listed:250,waiting:{reading:0,recognition:0}},folders:[...s.status.folders,{folder:1,name:'/h/Alt',look:'incomplete',omitted:[]}]});
 assert.equal(speak.textContent,'Folder check finished. 1 folder not fully checked.');
 speak.textContent='';s.window.letter({...s.status,files:{listed:250,waiting:{reading:0,recognition:0}},revision:'2'});
 assert.equal(speak.textContent,'','not again without a new check');
 const t=scene();t.ask('nebenkosten');t.answer([t.row('/h/A.pdf',{kind:'pdf'})]);t.window.letter(busy);t.window.letter(t.status);
 assert.doesNotMatch(t.els.speak.textContent,/Folder check finished/,'over a search the results speak for themselves');
});
test('the background switch keeps the keyboard focus while the system schedule changes, and hands it on when it cannot be used',()=>{
 const s=scene(),box=s.run('backgroundSection()');box.isConnected=true;
 const v=s.run('schedulePanel'),knob=v.knob,changes=()=>s.sent.filter(m=>m.kind==='schedule'&&m.change);
 s.window.letter({kind:'schedule',id:v.id,state:'off'});assert.equal(knob.disabled,false);
 knob.checked=true;knob.onchange();
 assert.equal(knob.disabled,false,'never disabled under the hands of the person turning it');
 assert.equal(knob.attrs['aria-disabled'],'true');assert.equal(changes().length,1);
 knob.checked=false;knob.onchange();assert.equal(changes().length,1,'a second press while the system answers changes nothing');
 s.window.letter({kind:'schedule',id:v.id,state:'on'});
 assert.equal(knob.attrs['aria-disabled'],undefined);assert.equal(knob.checked,true);
 knob.checked=false;knob.onchange();s.run('document').activeElement=knob;
 const focused=[],focus=Node.prototype.focus;Node.prototype.focus=function(){focused.push(this)};
 try{s.window.letter({kind:'schedule',id:v.id,error:'no answer'})}finally{Node.prototype.focus=focus}
 assert.equal(focused.at(-1)?.textContent,'Try again');
});
test('the card of the scans names the languages they are read in now, and those that are still missing',()=>{
 const s=board({languages:['eng','deu']}),item=(name,state)=>({name:{English:'eng',German:'deu',General:'ppocr6-small'}[name],purpose:name==='General'?'Read scans.':'Read '+name+' text with Tesseract.',size:1e6,licence:'x',source:['x'],state,digest:name});
 const says=(english,german,system=true,general='not asked')=>{s.models([item('English',english),item('German',german),item('General',general)],{systemOcr:system,systemLanguages:[]});return s.card('scans').querySelector('.kindBelow').querySelector('.bar').textContent};
 assert.equal(says('usable','usable'),'Read as English and GermanChange');
 assert.equal(says('usable','not asked'),'Read as English until German is downloadedChange');
 assert.equal(says('not asked','not asked'),'Read once English and German are downloadedChange');
 assert.equal(says('not asked','not asked',false,'usable'),'Languages…','the general reader asks for no language');
});
test('that language packs need Tesseract is said where packs are chosen, not as a warning beside a reader that works',()=>{
 const s=board({languages:['eng']}),need='These language packs require Tesseract on this computer.',here=()=>s.card('scans').textContent.split(need).length-1;
 const tell=(general,english='not asked',missing)=>s.models([{name:'eng',purpose:'Read English text with Tesseract.',size:1e6,licence:'x',source:['x'],state:english,digest:'e',missing:need},{name:'deu',purpose:'Read German text with Tesseract.',size:1e6,licence:'x',source:['x'],state:'not asked',digest:'d',missing:need},
   {name:'ppocr6-small',purpose:'Read scans.',size:2e6,licence:'x',source:['x'],state:general,digest:'c',missing}],{systemOcr:false,systemLanguages:[]});
 for(const general of ['not asked','usable']){tell(general);assert.equal(s.card('scans').querySelectorAll('.warning').length,0,general)}
 assert.equal(here(),0);s.press('Change the languages scans are read in');assert.equal(here(),1,'once, for all of them');
 // What can't be used is not offered: the button would do nothing.
 assert.equal(s.card('scans').querySelectorAll('.formRow')[0].querySelectorAll('button').some(b=>/Download/.test(b.textContent)),false);assert.equal(s.card('scans').querySelectorAll('select').length,0);
 // A pack whose Tesseract went reads nothing, and what the reader itself lacks stands on the card.
 tell('not asked','usable');assert.equal(s.card('scans').querySelector('.kindState'),null);
 tell('not asked','not asked','This copy needs jsr-ocr.');assert.equal(s.card('scans').querySelector('.warning').textContent,'This copy needs jsr-ocr.');
});
test('settings name downloads in plain words, and mention an unreachable scheduler only where a schedule was set',()=>{
 const s=board({languages:['eng']});
 const items=[{name:'deu',purpose:'Read German text with Tesseract.',size:1e6,licence:'Apache-2.0',source:['x'],state:'not asked',digest:'a'},
  {name:'eng',purpose:'Read English text with Tesseract.',size:1e6,licence:'Apache-2.0',source:['x'],state:'usable',digest:'b'},
  {name:'ppocr6-small',purpose:'Read scans.',size:2e6,licence:'Apache-2.0',source:['x'],state:'not asked',digest:'c'}];
 s.models(items);s.press('Languages…');
 assert.deepEqual(s.card('scans').querySelectorAll('option').map(o=>o.textContent),['Add a language','General reader, 2 MB','German, 1 MB']);assert.doesNotMatch(s.panel.textContent,/deu|eng\\b|ppocr|bekko/);
 const look=schedule=>{
  const t=scene();t.window.letter({...t.status,installed:true,schedule});
  const box=t.run('backgroundSection()');box.isConnected=true;
  t.window.letter({kind:'schedule',id:t.run('schedulePanel.id'),state:'unavailable'});
  return t.run('schedulePanel');
 };
 const never=look('no');
 assert.equal(never.description.textContent,'This computer does not allow it.');
 assert.equal(never.actions.querySelectorAll('button').length,0);
 const set=look('yes');
 assert.match(set.description.textContent,/^This can’t be read or changed now/);
 assert.equal(set.actions.querySelectorAll('button')[0].textContent,'Try again');
});
test('Reading is paused and goes on at once; while everything is read again, pausing asks first in a few words',()=>{
 const s=board(),NAME='Read new files';assert.equal(s.knob(NAME).checked,true);assert.match(tipOf(s.knob(NAME)),/You can still search/);
 s.flip(NAME);assert.deepEqual(s.applies().at(-1).changes,[{op:'work',state:'paused'}],'at once, no Apply');
 s.tell({work:'paused',revision:'2'});s.saved();assert.equal(s.knob(NAME).checked,false);s.flip(NAME);assert.deepEqual(s.applies().at(-1).changes,[{op:'work',state:'on'}]);
 const t=board({canContinueRebuild:true}),ask=()=>t.all('.askFirst').find(n=>/Pause\?/.test(n.textContent)),n=t.sent.length;
 assert.equal(ask().hidden,true);t.flip(NAME);assert.equal(t.sent.length,n,'nothing sent before the answer');
 assert.equal(ask().hidden,false);assert.equal(ask().querySelector('p').textContent,'Pause? Reading everything again then starts over.');assert.equal(t.at().textContent,'Keep reading','the way that loses nothing has the keyboard');
 assert.match(tipOf(t.knob(NAME)),/Reading everything again then starts over/);
 t.press('Keep reading');assert.equal(t.sent.length,n);assert.equal(ask().hidden,true);assert.equal(t.knob(NAME).checked,true);
 t.flip(NAME);t.press('Pause',ask());assert.deepEqual(t.applies().at(-1).changes,[{op:'work',state:'paused'}]);
});
// Settings open here while something is changed in another window or in a terminal, and closed.
const elsewhere=(before,after,here='')=>{
 const s=scene(),folders=all=>all.map(([name,...omitted],folder)=>({folder,name,look:'complete',omitted})),state=({folders:f=[['/h/Docs']],...more},revision)=>({...s.status,revision,...more,folders:folders(f)});
 s.window.letter(state(before,'1'));s.run('showPanel()');s.run(here);s.window.letter(state(after,'2'));s.run('closePanel()');
 if(s.run('saving'))s.window.letter({kind:'applied',id:s.run('saving'),saved:1});
 return JSON.parse(JSON.stringify(s.sent.filter(m=>m.kind==='apply').flatMap(m=>m.changes.map(c=>({...c,seen:m.seen})))));
};
test('what is left out of a folder elsewhere stays left out when Settings close, and only what was changed here is sent',()=>{
 const one=[['/h/Docs']],out=[['/h/Docs','Private/']];
 assert.deepEqual(elsewhere({folders:one},{folders:out}),[]);assert.deepEqual(elsewhere({folders:out},{folders:one}),[],'nor is it left out again');
 assert.deepEqual(elsewhere({folders:one},{folders:out},"editing.folders[0].omitted.push('*.bak')"),[{op:'exclude',folder:0,entry:'*.bak',omit:true,seen:'2'}]);
 assert.deepEqual(elsewhere({folders:[['/h/Docs','Old/']]},{folders:[['/h/Docs','Old/','Private/']]},"editing.folders[0].omitted.length=0"),[{op:'exclude',folder:0,entry:'Old/',omit:false,seen:'2'}]);
});
test('what is left out everywhere elsewhere stays so when Settings close',()=>{
 assert.deepEqual(elsewhere({global:[]},{global:['*.secret']}),[]);assert.deepEqual(elsewhere({global:['*.secret']},{global:[]}),[]);
 assert.deepEqual(elsewhere({global:['*.tmp']},{global:['*.tmp','*.secret']},"editing.global.push('*.bak')"),[{op:'exclude',folder:null,entry:'*.bak',omit:true,seen:'2'}]);
});
test('languages for scans chosen elsewhere stay when Settings close',()=>{
 assert.deepEqual(elsewhere({languages:['eng']},{languages:['deu','eng']}),[]);
 assert.deepEqual(elsewhere({languages:['eng']},{languages:['eng','deu']},"editing.languages=['fra','eng']"),[{op:'languages',languages:['fra','eng','deu'],seen:'2'}]);
});
test('a folder removed elsewhere leaves what was chosen here with its own folder',()=>{
 const two=[['/h/Docs'],['/h/Old']],last=[['/h/Old']];
 assert.deepEqual(elsewhere({folders:two},{folders:last}),[]);
 assert.deepEqual(elsewhere({folders:two},{folders:last},"editing.folders[1].omitted.push('Private/')"),[{op:'exclude',folder:0,entry:'Private/',omit:true,seen:'2'}]);
 assert.deepEqual(elsewhere({folders:two},{folders:last},'editing.folders[0].remove=true'),[]);
});
test('what is changed elsewhere while a save is under way counts when Settings close',()=>{
 // Else the folder that has its number now would be removed.
 assert.deepEqual(elsewhere({folders:[['/h/Docs'],['/h/Old']]},{folders:[['/h/Old']]},'editing.folders[0].remove=true;saving=9'),[]);
});
test('the settings open again while what was just changed in them is still being saved',()=>{
 const s=board({folders:TWO});s.flip('Read faster');s.run('closePanel()');assert.ok(s.run('saving'));
 s.run('showPanel()');assert.equal(s.run('panel.open'),true,'the press is not lost');
 s.window.letter({...s.status,revision:'2',folders:[TWO[0]]});s.window.letter({kind:'applied',id:s.run('saving'),saved:1});
 assert.equal(s.all('.folder').length,1);const n=s.applies().length;s.run('closePanel()');assert.equal(s.applies().length,n,'and nothing is sent twice');
});
test('what was refused stays said while other choices are still being saved, until the next press',()=>{
 const s=board(),said=()=>{const n=s.run('panel.parts.error');return n.hidden?'':n.textContent},answer=error=>s.window.letter({kind:'applied',id:s.run('saving'),saved:error?0:1,error});
 s.flip('Read faster');s.flip('Larger text');answer('Settings changed elsewhere.');assert.equal(said(),'Settings changed elsewhere.');
 s.run('refreshPanel()');assert.equal(said(),'Settings changed elsewhere.','the next save does not take it away');
 s.window.letter({...s.status,revision:'7'});assert.equal(said(),'Settings changed elsewhere.');s.flip('Read faster');assert.equal(said(),'');
});
test('a look chosen while the one before is still being saved keeps it, in the settings, after opening them again and by the keys',()=>{
 const DARK="commitNow([],{appearance:'dark',larger:false,previews:true})",waits=s=>JSON.parse(s.run('JSON.stringify(edits.display)')),both={appearance:'dark',larger:true,previews:true,language:'system'},answer=(s,error)=>s.window.letter({kind:'applied',id:s.run('saving'),saved:error?0:1,error});
 // It waits behind another save, whose answer still tells the look of before.
 const a=board();a.flip('Read faster');a.run(DARK);answer(a);assert.equal(a.run('editing.appearance'),'dark');
 const b=board();b.run(DARK);b.run('editing=freshEditing(null)');b.flip('Larger text');assert.deepEqual(waits(b),both);
 const c=board();c.run(DARK);c.key('+',{ctrlKey:true});assert.deepEqual(waits(c),both);assert.equal(c.run('editing.larger'),true,'shown as chosen');
 // Refused, it is as it was saved.
 const d=board();d.run(DARK);assert.equal(d.run('editing.appearance'),'dark');answer(d,'No.');assert.equal(d.run('editing.appearance'),d.run('look.appearance'));
});
test('a card of a way of searching says nothing where nothing is missing',()=>{
 const s=board();for(const wait of [null,{pages:0,windows:true,install:null},{pages:3,windows:false,install:null}]){s.tell({readerWait:wait});s.models([]);assert.doesNotMatch(s.card('scans').textContent,/null|undefined/)}
});
test('folders that change while a search stands leave the settings open, and what is held in them stays held',()=>{
 const s=board({folders:TWO}),sent=()=>s.applies().filter(m=>m.changes.some(c=>c.op==='remove')).length;s.run('closePanel()');s.input.value='statement';s.run('ask(false,0)');s.show();
 s.menu(1,'Remove');const n=sent();s.tell({revision:'5',scope:'another',folders:[...TWO,{folder:2,name:'/h/New',look:'never',omitted:[]}]});
 assert.equal(s.panel.open,true);assert.equal(sent(),n);assert.equal(s.all('.folder').length,3);assert.ok(s.all('.folder')[1].classList.contains('removing'));
 s.press('Undo');assert.equal(s.at(),s.all('.folder')[1].querySelectorAll('.sign').at(-1),'and the keyboard stands at its folder');
 s.run('closePanel()');assert.equal(sent(),n);
});
test('the menu of a folder still does what it says when the settings are drawn again while it is open',()=>{
 const kept=()=>{const s=board({folders:TWO});s.run('globalThis.seenMenu=null;globalThis.seenBack=null;Menu.open=(at,items,{back})=>{seenMenu=items;seenBack=back}');s.all('.folder')[1].querySelectorAll('.sign').at(-1).click();
  s.window.letter({...s.status,revision:'2',folders:TWO});return {s,pick:t=>s.run('seenMenu').filter(Boolean).find(([x])=>x===t)[1]()}};
 const a=kept();a.pick('Leave something out here…');const box=a.s.all('.folder')[1].querySelector('.omissions');
 assert.equal(box.hidden,false);assert.equal(a.s.at(),box.querySelector('input'),'the field that is there has the keyboard');
 a.s.at().value='Alt/';a.s.press('Leave out',box);assert.deepEqual([...a.s.run('editing.folders[1].omitted')],['Alt/']);
 const b=kept();b.pick('Remove');assert.ok(b.s.all('.folder')[1].classList.contains('removing'));assert.equal(b.s.run('editing.folders[1].remove'),true);
 const c=kept();c.s.run('seenBack.focus()');assert.equal(c.s.at(),c.s.all('.folder')[1].querySelectorAll('.sign').at(-1),'and the keyboard goes back to the sign that is there');
});
test('a folder added while something is being saved is added after it, and one found keeps its folder when the settings change meanwhile',()=>{
 const s=board({folders:TWO});s.run("commitNow([{op:'pace',pace:'full'}])");const first=s.applies().length;
 s.run('pick()');const asked=s.sent.findLast(m=>m.kind==='pick');assert.ok(asked,'the dialog comes');
 s.window.letter({kind:'picked',id:asked.id,folders:[{choice:7,name:'/h/New'}]});s.window.letter({kind:'dropped',skipped:0,folders:[{choice:8,name:'/h/Drop'}]});assert.equal(s.applies().length,first);
 assert.deepEqual(JSON.parse(s.run('JSON.stringify(edits.actions.map(([,a])=>a))')),[{op:'add',choice:7},{op:'add',choice:8}]);
 const lost=[TWO[0],{...TWO[1],look:'not-seen',noLongerHere:true}],t=board({folders:lost});t.press('Find it');
 t.window.letter({...t.status,revision:'2',folders:lost});t.window.letter({kind:'picked',id:t.sent.findLast(m=>m.kind==='pick').id,folders:[{choice:9,name:'/h/Found'}]});
 t.run('closePanel()');assert.deepEqual(JSON.parse(JSON.stringify(t.applies().at(-1).changes)),[{op:'add',choice:9,replace:1}]);
});
test('a change that waits for a save says which state it was chosen in, and one of a later state goes after it',()=>{
 const s=scene(),state=revision=>s.window.letter({...s.status,revision}),sent=()=>s.sent.filter(m=>m.kind==='apply').map(m=>[m.seen,m.changes.map(c=>c.op+(c.folder??''))].flat().join(' '));
 state('1');s.run("commitNow([{op:'pace',pace:'full'}])");s.run("commitNow([{op:'remove',folder:1},{op:'remove',folder:2}])");state('2');s.run("commitNow([{op:'remove',folder:0}])");
 for(let i=0;i<3;i++){s.window.letter({kind:'applied',id:s.run('saving'),saved:1});s.run('flushEdits()')}
 assert.deepEqual(sent(),['1 pace','1 remove1 remove2','2 remove0']);
});
test('what can be done with a folder stands in its menu, and nothing appears or moves under the pointer',()=>{
 const s=board({folders:[TWO[0],{...TWO[1],omitted:['Drafts/','*.bak']}]}),lines=s.all('.folder'),said=i=>s.all('.folder')[i].querySelector('small').textContent;
 assert.deepEqual([0,1].map(i=>[...s.menu(i)]),[['Leave something out here…','Remove'],['Leave something out here…','Remove']]);
 for(const n of lines)assert.equal(n.querySelectorAll('button').filter(b=>!b.hidden&&b.classList.contains('sign')).length,1,'one sign, always there');
 assert.deepEqual([said(0),said(1)],['','2 left out here']);
 assert.doesNotMatch((text('look/settings.css')+text('look/rows.css')).replace(/\/\*[\s\S]*?\*\//g,''),/(\.folder|\.formRow)[^{},]*:(hover|focus-within)\)? /);
 const box=lines[0].querySelector('.omissions');assert.equal(box.hidden,true);s.menu(0,'Leave something out here…');assert.equal(box.hidden,false);assert.equal(s.at(),box.querySelector('input'));
 s.at().value='Alt/';s.press('Leave out',box);assert.equal(said(0),'1 left out here');
});
test('reading while the window is closed says in sight what it costs or why it can’t be switched, and all of it on pointing',()=>{
 const s=board({schedule:'no'}),look=(state,more={})=>{s.window.letter({kind:'schedule',id:s.run('schedulePanel.id'),state,...more});const v=s.run('schedulePanel');return [v.description.textContent,tipOf(v.label),v.knob.disabled||v.knob.hidden]};
 for(const state of ['unavailable','portable']){const [said,tip,dead]=look(state);assert.match(said,state==='portable'?/^Only the installed/:/./,state);assert.equal(tip,'');assert.equal(dead,true)}
 assert.deepEqual(look('off').map((v,i)=>i===1?/^Off[.] When on: /.test(v):v),['Reading stops soon after you close it',true,false]);
 assert.deepEqual(look('on',{fullOnBattery:false}).map((v,i)=>i===1?/^On[.] /.test(v):v),['On battery, scans wait',true,false]);assert.equal(look('on',{fullOnBattery:true})[0],'','nothing waits');
});
test('assistant controls disclose first, change only the chosen client and preserve keyboard focus',()=>{
 const s=board(),id=kind=>s.run('inquiries.'+kind+'.id'),find=t=>s.named(t),last=()=>s.sent.filter(m=>m.kind==='assistants').at(-1),plain=v=>JSON.parse(JSON.stringify(v));
 assert.deepEqual(plain(last()),{kind:'assistants',id:id('assistants'),choice:null});
 const list={role:'read-only',window_required:false,notice:'Passages and paths can reach the assistant provider.',assistants:[
    {id:'codex',name:'Codex CLI',status:'available',can_revoke:false,program_found:true,message:'Ready'},
    {id:'copilot',name:'GitHub Copilot',status:'conflict',can_revoke:false,program_found:true,message:'Keeps your other server'},
    {id:'claude',name:'Claude Code',status:'not-found',can_revoke:false,program_found:false,message:'Not found'}]};
 const body=()=>s.card('assistants').all(),codex=change=>({...list,assistants:list.assistants.map(a=>a.id==='codex'?{...a,...change}:a)}),checkAgain=()=>s.press('Check again',s.card('assistants'));
 s.tellAssistants(list);const first=id('assistants');
 assert.equal(find('Connect Codex CLI').attrs['aria-describedby'],'assistantSharingNotice assistantDetail-codex');
  assert.equal(find('Connect GitHub Copilot'),undefined);assert.equal(find('Connect Claude Code'),undefined);
 const n=s.sent.length;s.press('Connect Codex CLI');if(!find('Connect Codex CLI').disabled)find('Connect Codex CLI').click();
 assert.deepEqual(plain(s.sent.slice(n).filter(m=>m.kind!=='notNow')),[{kind:'assistants',id:id('assistants'),choice:{client:'codex',action:'connect',seen:first}}]);assert.ok(id('assistants')>first);
 const on=codex({status:'connected',message:'Connected'});
 s.window.letter({kind:'assistants',id:first,list:on,hasIndex:true});assert.equal(find('Disconnect Codex CLI'),undefined,'an older answer doesn’t count');
 s.tellAssistants(on);assert.equal(s.at(),find('Disconnect Codex CLI'));const seen=id('assistants');
 s.press('Disconnect Codex CLI');assert.deepEqual(plain(last().choice),{client:'codex',action:'disconnect',seen});
 s.tellAssistants(list);assert.equal(s.at(),find('Connect Codex CLI'));
 // Looked for again only where that can help: each time the settings open, and by hand where nothing can be connected.
 const again=(what,hasIndex)=>{s.run('inquiries.assistants.ask()');s.tellAssistants(what,{hasIndex})};
 again(list,false);assert.equal(find('Connect Codex CLI'),undefined);checkAgain();s.tellAssistants(on,{hasIndex:false});assert.ok(find('Disconnect Codex CLI'));
 // A user can remove or replace a registration outside the app while a local session is open.
 // Its ordinary Connect cannot overwrite someone else's configuration. Withdrawal remains explicit.
 again(codex({status:'conflict',can_revoke:true,message:'Other settings were left alone.'}),false);assert.equal(find('Connect Codex CLI'),undefined);assert.ok(find('Withdraw earlier access for Codex CLI'));
 assert.equal(find('Withdraw earlier access for GitHub Copilot'),undefined);const at=id('assistants');
 s.press('Withdraw earlier access for Codex CLI');assert.deepEqual(plain(last().choice),{client:'codex',action:'disconnect',seen:at});
 s.tellAssistants(codex({status:'conflict',can_revoke:false}),{hasIndex:false});assert.equal(find('Withdraw earlier access for Codex CLI'),undefined);
 again(codex({can_revoke:true}),true);assert.equal(find('Connect Codex CLI'),undefined);assert.ok(find('Withdraw earlier access for Codex CLI'));
 again({...list,assistants:list.assistants.map(({can_revoke,...old})=>old)},true);assert.equal(find('Connect Codex CLI'),undefined);assert.ok(body().some(e=>/Earlier access can’t be confirmed/.test(e.textContent)));
});
test('the keyboard shortcut has a switch only where one press sets it, and an answer leaves the keyboard on it',()=>{
 const s=board(),box=()=>s.run('inquiries.shortcut.body'),KEY='Open JustSearch from anywhere with Ctrl+Alt+J',asked=()=>s.sent.filter(m=>m.kind==='shortcut').at(-1),state=(status,backend='other')=>s.tellShortcut({backend,status,message:'Desktop-specific explanation',resident_justsearch_process:false});
 assert.equal(asked().choice,null);state('occupied');assert.match(box().textContent,/Desktop-specific explanation/);assert.equal(s.knob(KEY),undefined);assert.equal(s.named('Set up a shortcut that opens JustSearch from anywhere'),undefined);s.press('Check again',box());
 state('instructions');assert.equal(s.knob(KEY),undefined);
 state('available');const seen=asked().id;s.flip(KEY);assert.deepEqual([asked().choice.action,asked().choice.seen],['enable',seen]);
 state('registered');assert.equal(s.knob(KEY).checked,true);assert.equal(s.at(),s.knob(KEY));s.flip(KEY);assert.equal(asked().choice.action,'disable');state('available');assert.equal(s.at(),s.knob(KEY));
});
test('changing the preferred selected scan language preserves the rest and never selects a pack',()=>{
 const s=fs.readFileSync(p('model-tools.js'),'utf8'),a=s.indexOf('const scanLanguage='),b=s.indexOf('// What each way of searching is called',a);
 const c=vm.createContext({hear(){}});vm.runInContext(shipped.words+s.slice(a,b),c);
 const items=[['eng','English'],['deu','German'],['hrv','Croatian']].map(([name,label])=>({name,purpose:'Read '+label+' text with Tesseract.'}));
 const old=['eng','deu','hrv'];assert.deepEqual([...c.makeFirst(old,'deu')],['deu','eng','hrv']);
 assert.deepEqual([...c.makeFirst(old,'fra')],old);assert.deepEqual(old,['eng','deu','hrv']);
 assert.equal(c.languageOrder(items,['deu','eng','hrv']),'German first, then English and Croatian.');
 assert.equal(c.languageOrder(items,['eng','new']),'English first, then new.');assert.equal(c.languageOrder(items,[]),'');
});
test('folder coverage distinguishes searchable filenames from text already read, without inventing a text count',()=>{
 const said=files=>{const line=board({files}).all('.coverage')[0].children[0];return line.textContent+'\n'+tipOf(line)};
 for(const words of [2,0,null]){
  const label=said({listed:3,findable_by_words:words,waiting:{recognition:1},without_text:1});
  assert.match(label,/^3 files\n/,'the files listed, in two words');
  assert.equal(label.split('1 scan or photo still to read').length,2,'what waits is said once');
  assert.doesNotMatch(label,/searchable by words/);
 }
 for(const listed of [0,null])assert.doesNotMatch(said({listed}),/searchable by words/);
});
// How far the reading is, seen without pointing: the ring's words, and the line above the folders in the settings.
const NEW={folder:1,name:'/h/New',look:'never',last:null,omitted:[]};
const reading=()=>{const s=scene(),d=s.run('document'),by=d.getElementById;d.getElementById=id=>by(id)||s.els.panel.all().find(n=>n.id===id);s.run('showPanel()');
 const line=()=>s.els.panel.querySelector('.coverage'),words=n=>n.children.filter(k=>!k.hidden&&k.textContent&&!k.classList.contains('soft')).map(k=>k.textContent).join(' | ');
 return {s,line,to(work,waiting,more={}){s.window.letter({...s.status,busy:true,run:{work},...more,files:{listed:2686,waiting:{reading:0,recognition:0,...waiting},...more.files}});return {left:s.run('Progress.of(status).left'),ring:s.els.ring.textContent,line:words(line()),share:s.els.ring.classList.contains('share')?Math.round(s.els.ring.style['--share']*100):null}},
  folders:()=>s.els.panel.querySelectorAll('.folder').map(n=>n.querySelector('small').textContent)}};
test('how far the reading is stands above the folders without pointing, through every kind of work, and beside the ring only what waits for the person',()=>{
 const r=reading(),told=()=>tipOf(r.line().children[0]),is=({left,...got},line,share=null,ring='')=>assert.deepEqual(got,{ring,line,share});
 const added=[...r.s.status.folders,NEW],model={meaningReady:true};
 is(r.to(null,{reading:null},{files:{listed:null},folders:added}),'Checking folders');
 is(r.to('walking',{},{files:{listed:726},folders:added}),'Checking folders | 726 files so far');
 // The check still calls it walking until it saves for the first time, and has long been reading.
 is(r.to('walking',{reading:2238}),'Reading files | 448 of 2,686',17);
 is(r.to('walking',{reading:2238},{folders:added,pending:true}),'Reading files | 448 of 2,686',17); // The new folder is for the next check.
 is(r.to('reading',{reading:1343,recognition:674}),'Reading files | 1,343 of 2,686',50);
 is(r.to('recognition',{recognition:2026}),'Reading scans and photos | 2,026 left');
 is(r.to('vectors',{vectors:2684},model),'Preparing search by meaning | 2,684 left');
 // Counted at the end of the check before: no number while they are worked on, also not on pointing.
 is(r.to('looks',{looks:812}),'Looking at pictures');assert.doesNotMatch(told(),/812/);
 is(r.to('listening',{sounds:3}),'Listening to recordings');
 is(r.to('photos',{photos:4}),'Reading photos more closely');assert.doesNotMatch(told(),/4 photos/);
 r.to('reading',{reading:5,photos:4});assert.match(told(),/4 photos still to read more closely/);
 is(r.to('scenes',{scenes:32}),'Looking through long videos');assert.doesNotMatch(told(),/32/);
 r.to('reading',{reading:5,scenes:32});assert.match(told(),/32 more places in long videos still to look at/);
 is(r.to('removing',{}),'Updating folders');
 is(r.to('reading',{reading:5},{rebuilding:true}),'Reading everything again');
 is(r.to('walking',{}),'Checking folders'); // The short check every few minutes: the ring alone, no words that come and go.
 const rest={busy:false,run:null};
 is(r.to(null,{reading:1343},{...rest,work:'paused'}),'Reading is paused | 1,343 of 2,686 files | Check now',50,'Paused');
 is(r.to(null,{recognition:9},{...rest,chain:'mains',schedule:'no'}),'Waits for power | 9 scans left | Check now',null,'Waits for power');
 is(r.to(null,{reading:43},{...rest,chain:'reading',schedule:'no'}),'Reading goes on soon | 2,643 of 2,686 files | Check now',98);
 is(r.to(null,{recognition:9},{...rest,readerWait:{pages:9,windows:false,install:null}}),'2,686 files | 9 scans can’t be read yet | Check now');
 is(r.to(null,{},rest),'2,686 files | Check now');
 const soft=()=>r.line().querySelector('.soft').textContent;assert.equal(soft(),'');r.to('reading',{reading:9});assert.equal(soft(),'You can search meanwhile');
 r.to(null,{},{...rest,work:'paused'});assert.equal(soft(),'New files are not found meanwhile');r.to(null,{},{...rest,index:{found:'damaged'}});assert.equal(soft(),'Your own files are not affected');r.to(null,{reading:9},{index:{found:'missing'},busy:true});assert.equal(soft(),'','nothing can be searched yet');
});
test('the ring shows life while something is read, claims nothing by it and stands still otherwise',()=>{
 const r=reading(),lives=(...a)=>{r.to(...a);return r.s.els.ring.classList.contains('turns')};
 const rest={busy:false,run:null},added={folders:[...r.s.status.folders,NEW]};
 for(const go of [['walking',{},added],['reading',{reading:9}],['recognition',{recognition:9}],['looks',{looks:9}],['reading',{},{rebuilding:true}]])assert.equal(lives(...go),true,go[0]);
 for(const [why,...still] of [['paused',null,{reading:9},{...rest,work:'paused'}],['paused while a check still ends','reading',{reading:9},{work:'paused'}],['waits for power',null,{reading:9},{...rest,chain:'mains',schedule:'no'}],
  ['done',null,{},rest],['a short piece of work','removing',{}],['the short check of known folders','walking',{}]])assert.equal(lives(...still),false,why);
 // Less movement asked for: the ring is as it was, without a light that stands somewhere.
 r.s.run('Move.calm=()=>true');assert.equal(lives('reading',{reading:8}),false,'less movement');
 // A turn only, a few steps a second. The bar stays in sight over open Settings, so nothing there shows it again.
 for(const [file,rule,frames] of ['.ring.turns::after{','.wheel.turns{'].map(rule=>['look/shell.css',rule,'goesRound{to{transform:rotate(1turn)}}'])){
  const css=text(file),how=css.slice(css.indexOf(rule)).split('}')[0],[,times,steps]=/var\(--pace-open\)\*(\d+)\) steps\((\d+)\)/.exec(how)||[];
  assert.ok(css.includes('@keyframes '+frames),file);assert.ok(steps/(times*.42)<=4,file+' draws the window more than four times a second');
 }
});
test('the number one watches never jumps back while the same is worked on, and says so again once something else is',()=>{
 const r=reading();
 const left=(work,waiting,more)=>r.to(work,waiting,more).left;
 assert.equal(left('reading',{reading:1000}),1000);
 assert.equal(left('reading',{reading:1003}),1000,'three files changed meanwhile');
 assert.equal(left('reading',{reading:900}),900);
 assert.equal(left('recognition',{recognition:50}),50);assert.equal(left('recognition',{recognition:52}),50);
 assert.equal(left('reading',{reading:905}),905,'the next work counts anew');
 assert.equal(left('reading',{reading:1900},{files:{listed:3686}}),1900,'other files, other numbers');
});
test('a folder just added says at its row that it waits its turn, is looked through and then read',()=>{
 const r=reading(),old=r.s.status.folders.map(f=>({...f,last:'2026-03-05T13:00:00Z'})),two=[...old,{...NEW,name:'/h/Z'},{...NEW,folder:2,name:'/h/B'}],at=(work,waiting,folders,more)=>{r.to(work,waiting,{revision:'2',folders,...more});return r.folders()};
 assert.deepEqual(at('walking',{},two,{pending:true}),['','Waits its turn','Waits its turn'],'the check that runs doesn’t know them yet');
 assert.deepEqual(at('walking',{},two),['','Waits its turn','Looking through it'],'one after the other, by name');
 assert.deepEqual(at('walking',{},[...old,{...two[1],look:'incomplete'},two[2]]),['','Looking through it','Waits its turn']);
 assert.deepEqual(at('walking',{reading:9},[...old,...two.slice(1).map(f=>({...f,look:'complete'}))]),['','Being read','Being read']);
 assert.deepEqual(at('recognition',{recognition:9},[...old,...two.slice(1).map(f=>({...f,look:'complete'}))]),['','','']);
 assert.deepEqual(at(null,{},[...old,{...two[1],look:'not-seen'}],{busy:false,revision:'3'}),['','Nothing found in it'],'an empty one was checked');
 assert.deepEqual(at(null,{},two,{busy:false,work:'paused'}),['','Not checked yet','Not checked yet']);
});
// As the engine told it in a hidden window on 24 December 2026: 726 files of one folder, then a second one of 1,960.
test('a second folder added while the first is read: the share falls only in the same moment as the words give the new total',()=>{
 const r=reading(),old=r.s.status.folders.map(f=>({...f,last:'2026-03-05T13:00:00Z'})),one={...NEW,look:'complete'},read={...one,last:'2026-12-24T11:00:00Z'},two={...NEW,folder:2,name:'/h/Two'};
 const steps=[['walking',726,722,[...old,one]],['reading',726,413,[...old,one]],['reading',726,413,[...old,one,two],{pending:true}],['reading',726,141,[...old,one,two],{pending:true}],['reading',726,129,[...old,read,two],{pending:true}],
  ['walking',2686,2089,[...old,read,{...two,look:'complete'}]],['reading',2686,2063,[...old,read,{...two,look:'complete'}]],['reading',2686,429,[...old,read,{...two,look:'complete'}]]];
 let share=0,fell=0;
 for(const [work,listed,left,folders,more] of steps){
  const now=r.to(work,{reading:left},{revision:String(folders.length),folders,...more,files:{listed}}),is=r.s.run('Progress.of(status).share')??share;
  // The total told above the folders is the one the share is of, and never the one of before.
  if(now.line.includes(' of '))assert.equal(/ of ([\d,]+)/.exec(now.line)[1],listed.toLocaleString('en'),now.line);
  if(is<share){fell++;assert.notEqual(r.folders().at(-1),'Waits its turn')}
  share=is;
 }
 assert.equal(fell,1);
});
test('the line above the folders stays while a check reports: its words on pointing and the keyboard hold',()=>{
 const r=reading(),more={files:{failed:{Damaged:2}}};r.to('reading',{reading:1000});const [line,said]=[r.line(),r.line().children[0]];
 const bad=()=>r.s.els.panel.querySelector('.key').querySelector('button'),was=bad();r.to('reading',{reading:900,recognition:4},more);assert.equal(r.line(),line);assert.equal(line.children[0],said);
 assert.match(tipOf(said),/4 scans and photos still to read/);assert.equal(bad(),was,'the way to the files stays the same button');assert.equal(was.textContent,'2 couldn’t be read');
});
test('what plays stops when the settings come over it',()=>{
 const s=scene();s.run('var stilled=0;FileView.quiet=()=>{stilled++}');s.run("showPanel('files')");assert.equal(s.run('stilled'),1);
 s.run("showPanel('look')");assert.equal(s.run('stilled'),1,'they are open already');
});
test('the bar with the pens stands above the line of what plays',()=>{
 const css=text('look/draw.css'),line=+/\.fvTimed\{--line:(\d+)px\}/.exec(text('view/play.css'))[1];
 assert.ok(+/:root\.fvPlays #drawBar\{margin-bottom:(\d+)px\}/.exec(css)[1]>line);
 assert.equal(css.match(/\.drawing \.fvTimed>\.fvBar\{bottom:calc\(var\(--drawn,\d+px\) \+ 26px \+ var\(--line\)\)\}/g).length,2,'also in a narrow window');
});

// ---- Newer versions.
const versions=(now={})=>{
 const s=scene(),told={own:'0.9.1',on:null,news:null,unanswered:false,...now},line=s.els.updateLine;
 for(const id of ['needs','spaceTrouble','folderGone','meaningOffer','readerOffer','languageOffer','scanOffer','backgroundOffer','mailOffer','assistantOffer','updateLine'])s.els[id].hidden=true;
 const hears=(now={},more={})=>s.window.letter({kind:'updates',id:0,now:Object.assign(told,now)&&{...told},error:null,...more});hears();
 const press=(words,box=line)=>{const b=box.querySelectorAll('button').find(b=>b.textContent===words&&!b.hidden);assert.ok(b,'button '+words);b.click()};
 const acts=()=>JSON.parse(JSON.stringify(s.sentAll?.('updates')??s.sent.filter(m=>m.kind==='updates'))).map(m=>m.act);
 // The part of the settings about versions.
 const row=()=>s.run('panel').querySelectorAll('.version')[0];
 return {...s,line,hears,press,acts,row,last:()=>s.sent.findLast(m=>m.kind==='updates')};
};
const NEWS={version:'0.9.2',changes:{en:'Finds Greek scans.',de:'Findet griechische Scans.'},again:false,hidden:false};
test('whether to be told of new versions is asked once, says that GitHub is asked, and both answers hold',()=>{
 for(const [words,what,on] of [['Yes','yes',true],['No','no',false]]){
  const s=versions();assert.deepEqual(lineShown(s),['updateLine']);assert.match(s.line.textContent,/^Tell me about new versions[?]Asks GitHub once a week[.]/);
  assert.match(tipOf(s.line.querySelector('span')),/GitHub sees your internet address/);assert.deepEqual(s.acts(),[],'nothing before an answer');
  s.press(words);assert.deepEqual(s.acts(),[{do:what}]);assert.equal(s.line.hidden,true);
  s.hears({on});assert.equal(s.line.hidden,true);assert.equal(versions({on}).line.hidden,true,'also after the next start');
 }
 assert.equal(scene().els.updateLine.children.length,0,'a build without a number is told nothing');
});
test('a newer version is one line that can be put away, and never comes after a No',()=>{
 const s=versions({on:true,news:NEWS});assert.deepEqual(lineShown(s),['updateLine']);
 assert.equal(s.line.querySelector('span').textContent,'JustSearch 0.9.2 is here.');assert.equal(s.line.querySelector('small').textContent,'Finds Greek scans.');
 s.press('Download page');assert.deepEqual(s.acts(),[{do:'page'}]);assert.equal(s.line.hidden,false);
 s.press('Hide');assert.deepEqual(s.acts().at(-1),{do:'hide',version:'0.9.2'});assert.equal(s.line.hidden,true);
 s.hears({news:{...NEWS,hidden:true}});assert.equal(s.line.hidden,true);s.hears({news:{...NEWS,version:'0.9.3'}});assert.equal(s.line.hidden,false,'the next one is news again');
 s.hears({on:false,news:null});assert.equal(s.line.hidden,true);
});
test('a newer version says that the files are read again',()=>{
 const s=versions({on:true,news:{...NEWS,again:true}});assert.equal(s.line.querySelector('small').textContent,'Finds Greek scans. It reads your files again.');
});
test('a newer version put away stays so after a restart and stands in the settings',()=>{
 const s=versions({on:true,news:{...NEWS,hidden:true}});assert.equal(s.line.hidden,true);
 s.run("showPanel('help')");assert.match(s.row().textContent,/JustSearch 0[.]9[.]2 is here[.] Finds Greek scans[.]/);s.press('Download page',s.row());assert.deepEqual(s.acts(),[{do:'page'}]);
});
test('after a No the button looks once, says what came of it, and changes nothing else',()=>{
 const s=versions({on:false});s.run("showPanel('help')");const said=()=>s.row().said.textContent,LOOK='Look for a new version';
 assert.equal(s.row().lead.textContent,'JustSearch 0.9.1');assert.equal(said(),'');
 s.press(LOOK,s.row());assert.equal(said(),'Looking…');s.hears({},{id:s.last().id,found:null});assert.equal(said(),'This is the newest version.');
 s.press(LOOK,s.row());s.hears({},{id:s.last().id,found:NEWS});assert.match(said(),/^JustSearch 0[.]9[.]2 is here[.]/);assert.equal(s.line.hidden,true,'the start page stays quiet');
 assert.deepEqual(s.acts(),[{do:'look'},{do:'look'}]);
});
test('a look that failed is never the newest version',()=>{
 const s=versions({on:false});s.run("showPanel('help')");s.press('Look for a new version',s.row());
 s.window.letter({kind:'updates',id:s.last().id,error:'Couldn’t look. JustSearch needs the program curl for this.'});
 assert.match(s.row().said.textContent,/^Couldn’t look/);assert.ok(s.row().said.classList.contains('alarm'));
});
test('one press looks once, however often it is pressed',()=>{
 const s=versions({on:false});s.run("showPanel('help')");for(let i=0;i<3;i++)s.press('Look for a new version',s.row());assert.equal(s.acts().length,1);
});
const MINE={installs:true,loading:false,ready:null,ended:null};
test('an installed JustSearch asks once whether to stay up to date and says when it installs',()=>{
 const s=versions(MINE);assert.match(s.line.textContent,/^Keep JustSearch up to date[?]Asks GitHub once a week and again before installing[.] A new version is installed when you close JustSearch[.]/);
 s.press('Yes');assert.deepEqual(s.acts(),[{do:'yes'}]);
 s.run("showPanel('help')");assert.match(s.run('panel').textContent,/Keep JustSearch up to date/);assert.doesNotMatch(s.run('panel').textContent,/Tell me about/);
});
test('a newer version is said when it is ready, not while it loads, and Restart is one press',()=>{
 const s=versions({...MINE,on:true,news:NEWS,loading:true});assert.equal(s.line.hidden,true,'still loading');
 s.run("showPanel('help')");assert.match(s.row().said.textContent,/Downloading…$/);assert.throws(()=>s.press('Restart to update',s.row()));assert.throws(()=>s.press('Download page',s.row()));
 s.hears({loading:false,ready:'0.9.2'});assert.equal(s.line.querySelector('span').textContent,'JustSearch 0.9.2 is ready.');
 s.press('Restart to update');assert.deepEqual(s.acts(),[{do:'restart',again:false}]);
 s.press('Restart to update',s.row());assert.equal(s.acts().length,2);
 // Without room for it the window stays open, says why, and the button is there for later.
 s.hears({},{id:s.last().id,error:'Not updated: there is not enough free space on the disk. Free some space, then try again.'});assert.match(s.run('document').body.textContent+Object.values(s.els).map(e=>e.textContent).join(),/not enough free space/);s.press('Restart to update');assert.equal(s.acts().length,3);
});
test('an update that reads all files again is asked for, and Later puts it away',()=>{
 const s=versions({...MINE,on:true,news:{...NEWS,again:true},ready:'0.9.2'});
 s.press('Update');assert.deepEqual(s.acts(),[{do:'restart',again:true}]);s.press('Later');assert.deepEqual(s.acts().at(-1),{do:'hide',version:'0.9.2'});assert.equal(s.line.hidden,true);
});
test('an update that did not work is said once, with the way on',()=>{
 for(const [ended,words,way] of [['no-password',/needs your password/,'Restart to update'],['in-use',/JustSearch is in use/,'Restart to update'],['failed',/installation didn’t work/,'Download page']]){
  const s=versions({...MINE,on:true,news:NEWS,ready:'0.9.2',ended});assert.match(s.line.textContent,words);assert.deepEqual(s.acts(),[{do:'told'}]);
  assert.ok(s.line.classList.contains('must'),'also over a Space');
  s.hears({ended:null});assert.match(s.line.textContent,words,'it stays until it is put away');s.press(way);s.press('Restart to update');s.press('Hide');assert.equal(s.line.hidden,true);assert.ok(!s.line.classList.contains('must'));
 }
 // The password for finishing one was refused: the reason, and the same way on.
 const again=versions({...MINE,on:false,half:true,ended:'no-password'});assert.match(again.line.textContent,/needs your password/);again.press('Finish');assert.deepEqual(again.acts().at(-1),{do:'finish'});
 const s=versions({...MINE,on:true,ended:'withdrawn'});assert.match(s.line.textContent,/that version is no longer offered/);
});
test('an update that was cut short is said until it is finished or put away',()=>{
 const s=versions({...MINE,on:true,half:true});assert.match(s.line.textContent,/The last update was cut short/);s.press('Finish');s.press('Download page');assert.deepEqual(s.acts(),[{do:'finish'},{do:'page'}]);
 s.press('Hide');s.hears();assert.equal(s.line.hidden,true,'it stays away while this window is open');
 // What was left behind is known a moment after how it ended.
 const late=versions({...MINE,on:true,news:NEWS,ready:'0.9.2',ended:'half-done'});late.hears({ended:null,half:true});late.press('Finish');assert.deepEqual(late.acts().at(-1),{do:'finish'});
});
test('a weekly look without an answer is told in the settings, not on the start page',()=>{
 const s=versions({on:true,unanswered:true});assert.equal(s.line.hidden,true);s.run("showPanel('help')");assert.equal(s.row().said.textContent,'The last look got no answer.');
});
