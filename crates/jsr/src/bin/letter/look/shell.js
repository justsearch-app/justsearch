'use strict';
// The few words above the search and on the start page that ask the person to act.
// Nothing here runs at load time.
// Who has something to say in the line under the search says it here: the words, what explains them, the buttons.
// `key` tells one thing said from the next, so nothing is drawn anew without need; '' takes it away. Which of them
// stands there is decided by their order in index.html alone.
function sayLine(id,key,draw){
 const box=$(id);if(!box||box.dataset.key===key)return;
 const had=box.contains(document.activeElement);
 box.dataset.key=key;box.hidden=!key;
 const [words,tip,...acts]=key?draw():[];
 box.replaceChildren(...(key?[explainOn(make('span','',words),tip),...acts]:[]));
 // Used, a button goes; what had the keyboard there gives it to the search field.
 if(had)(box.querySelector('button')||input).focus({preventScroll:true});
}
// A question answered here doesn't come again. "No" is also kept with the window's choices.
const answered=new Set(),refused=code=>answered.has(code)||(status?.notNow||[]).includes(code);
const refuse=(code,then)=>button(t('No'),()=>{answered.add(code);send({kind:'notNow',code});then();input.focus()});
// What asks the person to act, in at most about six words, and the one act that answers it.
// Folders that are gone have their own line (paintFolderGone).
// What went wrong with a check, by the code desk.rs and support.rs give it: a few words and the step that helps.
// Without a code the general line stands there.
const CAUSES={
 'disk-full':[t('The disk is full'),'check'],
 denied:[t('No permission to read folders'),'check'],
 'other-check':[t('Another check is running'),'check'],
 'folders-changed':[t('Folder choices just changed'),'check'],
 'rebuild-failed':[t('Reading everything again failed'),'reading'],
 'rebuild-unfinished':[t('Reading everything again isn’t finished'),'reading'],
 unusable:[t('What was read can’t be used'),'files'],
 stopped:[t('Last check stopped early'),'check'],
 unfinished:[t('Last check couldn’t finish'),'check'],
 'result-unknown':[t('Check result unknown'),'check'],
 'no-start':[t('Check couldn’t start'),'check'],
 'choices-changed':[t('Saved choices changed'),'files'],
 'check-first':[t('Check your folders first'),'check'],
 paused:[t('Reading is paused'),'reading'],
 'no-folder':[t('Choose a folder first'),'files'],
 'no-program':[t('A program file is missing'),'files'],
};
function causeOf(code,data,check){
 const gone=(data.folders||[]).filter(f=>f.look==='not-seen'&&f.last&&!f.noLongerHere).length;
 const hit=CAUSES[code];
 // Folders that couldn't be reached explain a failed check better than the general hint.
 if(gone&&(!hit||code==='unfinished'||code==='stopped'))return {words:many(gone,'A folder can’t be reached','{n} folders can’t be reached'),act:t('Open settings'),run:()=>showPanel('files')};
 if(!hit)return {words:t('The last check had a problem'),act:t('Open settings'),run:()=>showPanel()};
 const [words,step]=hit;
 return step==='check'?{words,act:t('Check now'),run:check}:{words,act:t('Open settings'),run:()=>showPanel(step)};
}
function needsOf(data){
 if(!data?.folders?.length)return null;
 const open=()=>showPanel(),check=()=>{send({kind:'refresh'})};
 if(data.index?.found==='damaged')return {words:t('What was read can’t be used'),act:t('Open settings'),run:open,
   tip:t('JustSearch’s saved reading of your files is damaged. Your own files are not affected.')};
 if(data.notice||data.last?.reason==='failed'&&!data.busy){
   const tip=told(data.notice||data.last?.why)||t('The last check failed. Connect the folders’ drives and try again.');
   return {...causeOf(data.notice?data.noticeCause:data.last?.cause,data,check),tip};
 }
 // Paused on purpose or by a slip: new files never appear meanwhile, so the start says so.
 if(data.work==='paused')return {words:t('Reading is paused, new files can’t be found'),act:t('Resume'),run:()=>commitNow([{op:'work',state:'on'}]),
   tip:t('New and changed files can’t be found meanwhile. Searching still works.')};
 if(data.busy||data.rebuilding)return null;
 if(data.last?.reason==='died'&&data.last?.rebuild!=='published')return {words:t('Last check stopped early'),act:t('Check now'),run:check,
   tip:t('Check now continues it.')};
 if(data.pending)return {words:t('Your folders need a check'),act:t('Check now'),run:check,
   tip:t('Your folder choices changed after the last check.')};
 if(data.index?.found!=='ok')return {words:t('Check your folders to begin'),act:t('Check now'),run:check,tip:''};
 return null;
}
function paintNeeds(data){
 const n=needsOf(data);sayLine('needs',n?n.words+'\n'+n.tip:'',()=>[n.words,n.tip,button(n.act,n.run)]);
}
// The ring beside the settings button: only while something is waiting or running. It fills as far as the reading is,
// where the whole is known, and the number stands beside it. Pointing says all that is left and that searching works meanwhile.
// Scans wait and no reader is on this computer: the ring's mark leads to the Reading page.
const readerMissing=data=>!!data?.readerWait&&(data.files?.waiting?.recognition||0)>0;
function ringShown(data){
 const w=Progress.of(data).waiting;
 return !!data?.folders?.length&&(!!data.busy||!!data.rebuilding||(w.reading||0)>0||(w.recognition||0)>0||!!needsOf(data)||data.folders.some(f=>f.noLongerHere));
}
function ringWords(data){
 const n=needsOf(data);
 // The cause once: its words, then the whole sentence unless that sentence already starts with them.
 const lines=n?[n.tip&&n.tip.toLowerCase().startsWith(n.words.toLowerCase())?n.tip:n.words+(n.tip?'. '+n.tip:'')]:[];
 for(const part of n?[]:readyParts(data))lines.push(part);
 if(!n&&data.work!=='paused')lines.push(t('You can search meanwhile.'));
 const closing=closingDetail(data);if(closing)lines.push(closing);
 return lines.join('\n');
}
hear('state:page',data=>{paintNeeds(data);paintRing(data)});
function paintRing(data){
 const ring=$('ring');if(!ring)return;
 const show=ringShown(data),p=Progress.of(data),need=needsOf(data);
 ring.hidden=!show;
 // What the line under the search says already gets no mark here.
 ring.classList.toggle('needs',show&&readerMissing(data)&&!need&&$('readerOffer').hidden);
 ring.classList.toggle('paused',show&&p.state==='paused');
 const said=show&&(!need||p.state==='paused')?p.said:'',share=said&&p.share!==null;
 ring.classList.toggle('share',!!share);ring.style.setProperty('--share',String(share?p.share:0));
 ring.classList.toggle('turns',!!said&&p.alive&&!Move.calm());
 if(!ring.said){ring.said=make('span','ringSaid');ring.append(ring.said)}
 if(ring.said.textContent!==said)ring.said.textContent=said;
 if(!show){explainOn(ring,'');ring.setAttribute('aria-label',t('Reading'));return}
 const name=need?need.words:readerMissing(data)&&!data.busy?t('Scans wait for a reader'):p.state==='waiting'&&p.name!==said?t('Files waiting to be read'):p.name;
 ring.setAttribute('aria-label',said&&said!==name?name+', '+said:name);
 const tip=ringWords(data);if(ring.dataset.tip!==tip){explainOn(ring,tip);refreshTip(ring)}
}
