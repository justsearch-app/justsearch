// What holds for the window as a whole: its parts, its keys, Tab, tips, words.
// Owner: the lead. TZ=Europe/Berlin node --test crates/jsr/src/bin/letter/checks/window.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const shipped=require('./shipped.cjs'),{p}=shipped;
// Fault injection mutates the test copy in memory, never the shipped asset: before, after, and the file.
const plants={
 'words-joined-by-dots':["$('explain').textContent=act.join('. ');","$('explain').textContent=act.join(' · ');",'look/search.js'],
 'sign-without-name':['id="clear" data-do="clear" aria-label="Clear search"','id="clear" data-do="clear"','index.html'],
 'open-window-never-asks':['setInterval(stillOpen,60000);','','letter.js'],
 'hidden-window-asks':['if(!document.hidden&&status','if(status','letter.js'],
 'open-window-comes-back':["still:true","back:true",'letter.js'],
 'back-not-said':["send({kind:'status',back:true});","send({kind:'status'});",'letter.js'],
 'ring-turns-for-nobody':[".elsewhere .wheel.turns,.elsewhere .ring.turns::after{animation-play-state:paused}","",'look/shell.css'],
 'ring-stays-still':["window.addEventListener('focus',()=>elsewhere(false));","",'letter.js'],
 'tab-leaves-page':["$('tabEnd').addEventListener('focus',","$('tabEnd').addEventListener('blur',",'letter.js'],
 'first-start-tab-lost':["(all.includes(input)?input:all[0]||input)","input",'letter.js'],
 'dialog-tab-leaves':["if(go){e.preventDefault();go.focus()}","if(go&&!go){e.preventDefault();go.focus()}",'letter.js'],
 'space-undo-key-lost':["else if(!Space.turnKey(redo))turnField","else turnField",'letter.js'],
 'typing-not-taken-back':["if(e.target!==input)document.execCommand(","if(e.target!==input)void(",'letter.js'],
 'tip-unspoken':["const ids=describedIds(node);if(!ids.includes(w.id))node.setAttribute('aria-describedby',ids.concat(w.id).join(' '));",'','look/tips.js'],
 'tip-placed-from-dialog-corner':["tipBox.style.left=(x-o.left)/k+'px';tipBox.style.top=(y-o.top)/k+'px';","tipBox.style.left=x+'px';tipBox.style.top=y+'px';",'look/tips.js'],
 'panel-keeps-transform':[".propertyInspector{",".propertyInspector{animation:unfold var(--pace) both;",'look/files.css'],
 'summary-browser-frame':["input:focus-visible,summary:focus-visible,select:focus-visible,textarea:focus-visible{outline:2px","input:focus-visible{outline:2px",'look/base.css'],
 'tip-words-left-behind':["if(!node.isConnected){node.tipWordsSpan?.remove();tipWords.delete(id)}","if(false){}",'look/tips.js'],
 'tip-for-resting-pointer':["document.addEventListener('mouseover',e=>{if(pointerFresh)showTip(tipTarget(e))});","document.addEventListener('mouseover',e=>showTip(tipTarget(e)));",'look/tips.js'],
 'tip-on-given-focus':["document.addEventListener('focusin',e=>{if(moving)showTip(tipTarget(e))});","document.addEventListener('focusin',e=>showTip(tipTarget(e)));",'look/tips.js'],
 'help-names-dead-key':["if(is('help')&&","if(false&&",'letter.js'],
 'heard-under-no-known-name':["hear('settled',","hear('setled',",'look/search.js'],
 'state-step-nobody-comes-to':["hear('state:page',paintBackgroundOffer);","hear('state:pages',paintBackgroundOffer);",'background.js'],
 'page-painted-without-a-folder':["if(step!=='state:page'||data.folders.length)",'','letter.js'],
 'examples-over-what-is-kept':['#work:not(.start) #examples{display:none}','#work:not(.home) #examples{display:none}','look/shell.css'],
 'space-not-there-at-start':["{W,H}=Places.size(),first=start(),","{W,H}=Places.size(),first=home(),",'look/layout.js'],
 'shown-before-it-is-known':["c.toggle('early',early)","c.toggle('early',false)",'look/layout.js'],
 'escape-keeps-the-file':["if(Space.leave())return true","",'letter.js'],
 'escape-stuck-with-the-words':["if(Space.leave())return true","Space.leave();return true",'letter.js'],
 'tip-stays-when-pressed':["byKeys(false);clearTimeout(tipWait);tipBox.hidden=true}","byKeys(false)}",'look/tips.js'],
 'list-scrolls-sideways':["#results{position:relative;overflow:hidden auto;","#results{position:relative;overflow:auto;",'look/results.css'],
 'letters-lost-over-the-space':["if(e.target===document.body||e.target.closest?.('#canvasGround,","if(e.target.closest?.('#canvasGround,",'look/layout.js'],
 'file-under-the-bar':["return {t:meet&&b.top?b.y+b.h+EDGE:GAP,b:meet&&b.low?H-b.y+EDGE:GAP}","return {t:GAP,b:GAP}",'look/places.js'],
 'bar-over-the-text':["if(over&&x<over.x+over.w","if(false&&x<over.x+over.w",'look/places.js'],
 'back-forgets-the-fold':["seek(v.open);choose(v)","choose(v)",'look/layout.js'],
 'escape-only-from-the-field':["if(folded){","if(folded){if(ev.target!==input)return false;",'letter.js'],
 'all-of-settings-marked':[" if(is('all')&&"," if(!panel.open&&is('all')&&",'letter.js'],
 'whole-window-marked':["if(is('all')&&","if(false&&",'letter.js'],
 'window-keys-dead':["if(is('leave'))","if(is('leave')&&false)",'letter.js'],
 'step-per-letter':["settle=setTimeout(()=>Steps.note(),REST);","Steps.note();",'look/layout.js'],
 'canvas-said':['>Files you keep appear here</p>','>Canvas</p>','index.html'],
 'tip-after-a-key-that-moves-nothing':['moving=MOVING.includes(key)','moving=on','look/tips.js'],
 'tip-during-drag':['if(Drag.going())node=null;','','look/tips.js'],
 'tip-stays-at-drag':["showTip(null);off=","off=",'look/parts.js'],
 'file-not-in-the-page':['<script defer src="/look/files.js"></script>\n','','index.html'],
 'one-name-twice':["const compact = value","function dateLabel(){}const compact = value",'look/base.js'],
 'dark-by-choice-only':[':root{color-scheme:light dark}',':root{color-scheme:light}','look/values.css'],
 'larger-keeps-old-heights':['Surface.retype();','','look/choices.js'],
 'dark-against-the-choice':[':root:not(.light){--light:',':root{--light:','look/values.css'],
 'dark-needs-a-new-browser':['--desk:var(--light,#eceeec) var(--dark,#121516)','--desk:light-dark(#eceeec,#121516)','look/values.css'],
 'dark-decided-twice':['#canvasShell{overflow:hidden;','@media(prefers-color-scheme:dark){#canvasShell{--paper:#111}}#canvasShell{overflow:hidden;','workspace.css'],
 'file-not-served':['"look/files.js"\n','','view.rs'],
};
const {scene,Node,html,text,photo,paper,mixed,homeSpace,keptFile,paperRow,later,NONE,laid,inside,pressTile,openSpace}=require('./scene.cjs')(plants);
test('an explanation is the element’s accessible description too, by aria-describedby beside one already there, and goes with it',()=>{
 const s=scene(),box=s.els.tipWords;
 const said=n=>(n.attrs['aria-describedby']||'').split(' ').map(id=>box.kids.find(k=>k.id===id)?.textContent).filter(Boolean).join('|');
 const b=s.run("const b=make('button','','x');b.setAttribute('aria-describedby','other');explainOn(b,'Line one\\nLine two')");
 assert.equal(b.dataset.tip,'Line one\nLine two');
 assert.match(b.attrs['aria-describedby'],/^other tip-words-\d+$/,'kept together with the describedby already there');
 assert.equal(said(b),'Line one\nLine two','WebKitGTK reads describedby; it does not expose aria-description');
 assert.equal(b.attrs['aria-description'],undefined,'one way only, so Windows does not read it twice');
 assert.match(html,/<div id="tipWords" hidden><\/div>/,'the words are not read a second time as page text');
 const before=box.kids.length;s.run('explainOn')(b,'Changed');assert.equal(said(b),'Changed');assert.equal(box.kids.length,before,'one span per element');
 s.run('explainOn')(b,'');assert.equal(b.dataset.tip,undefined);assert.equal(b.attrs['aria-describedby'],'other');assert.equal(box.kids.length,before-1);
 // A redrawn row takes its words away with it.
 const gone=s.run("explainOn(make('span','','row'),'Whole path')");gone.isConnected=false;
 const kept=s.run("explainOn(make('span','','row'),'Other path')");kept.isConnected=true;
 s.run('sweepTipWords()');assert.equal(said(gone),'','no words left behind');assert.equal(said(kept),'Other path');
});
test('a disclosure, a list and a text field show the same green focus frame as the buttons',()=>{
 const css=text('look/base.css').replace(/\/\*[\s\S]*?\*\//g,'');
 const ring=Array.from(css.matchAll(/([^{}@]*)\{outline:2px solid var\(--accent\);outline-offset:1px\}/g)).flatMap(m=>m[1].split(',').map(x=>x.trim()));
 for(const sel of ['button:focus-visible','summary:focus-visible','select:focus-visible','textarea:focus-visible'])assert.ok(ring.includes(sel),sel);
});
test('a tooltip inside a dialog stands beside its item in window coordinates, and the open dialog keeps no transform that would clip it',()=>{
 const s=scene(),tip=s.els.tip;s.run('globalThis.setTimeout=f=>{f();return 0}');
 const dialog=s.run("document.createElement('dialog')");
 // The dialog places a fixed child from its own corner (100, 50) and draws it at 1.15 times.
 tip.offsetWidth=200;tip.offsetHeight=40;
 tip.getBoundingClientRect=()=>({left:100+1.15*parseFloat(tip.style.left||0),top:50+1.15*parseFloat(tip.style.top||0),width:230,height:46});
 const n=s.run("explainOn(make('button','','Check now'),'Look for changes in your saved folders.')");
 n.isConnected=true;n.closest=q=>q==='dialog[open]'?dialog:n;n.getBoundingClientRect=()=>({left:400,right:480,top:300,bottom:330,height:30});
 s.run('showTip')(n);
 const at=tip.getBoundingClientRect();
 assert.equal(tip.hidden,false);assert.ok(Math.abs(at.left-400)<0.5&&Math.abs(at.top-338)<0.5,'beside its item, below it: '+at.left+','+at.top);
 const css=text('look/files.css').replace(/\/\*[\s\S]*?\*\//g,'');
 const open=Array.from(css.matchAll(/\.propertyInspector\{([^}]*)\}/g)).map(m=>m[1]).join(';');assert.ok(open);
 assert.doesNotMatch(open,/animation:[^;]*\b(both|forwards)\b/,'an animation that keeps its transform makes the dialog clip the tooltip');
});
test('the tooltip shows only after the mouse itself moved, not for a row that slides under a resting pointer, and goes when a key is typed',()=>{
 const s=scene(),doc=s.run('document'),tip=s.els.tip;s.run('globalThis.setTimeout=f=>{f();return 0}');
 const fire=(type,e)=>{for(const f of doc.handlers[type]||[])f(e)};
 const tipped=words=>{const n=s.run("document.createElement('button')");s.run('explainOn')(n,words);n.isConnected=true;n.closest=()=>n;return n};
 const a=tipped('Opens the first file'),b=tipped('Opens the second file');tip.hidden=true;
 fire('mouseover',{target:a});assert.equal(tip.hidden,true,'a pointer that has not moved shows nothing');
 fire('mousemove',{target:a,clientX:40,clientY:300});assert.equal(tip.hidden,false,'moving the mouse shows it');assert.equal(tip.textContent,'Opens the first file');
 fire('keydown',{key:'p',target:a});assert.equal(tip.hidden,true,'typing hides it');
 fire('mouseover',{target:b});fire('mousemove',{target:b,clientX:40,clientY:300});assert.equal(tip.hidden,true,'a row sliding under the resting pointer shows nothing');
 fire('mousemove',{target:b,clientX:44,clientY:301});assert.equal(tip.textContent,'Opens the second file');assert.equal(tip.hidden,false,'the mouse moved again: shown');
});
test('a tooltip goes when its thing is pressed, and is back when it is pointed at anew',()=>{
 const s=scene(),doc=s.run('document'),tip=s.els.tip,later=[];
 s.run('globalThis').setTimeout=f=>later.push(f);s.run('globalThis').clearTimeout=n=>{if(n)later[n-1]=null};
 const fire=(type,e)=>{for(const f of doc.handlers[type]||[])f(e)},wait=()=>{for(const f of later.splice(0))f?.()};
 const n=s.run("document.createElement('button')");s.run('explainOn')(n,'/home/anna/Letters/Rent.pdf');n.isConnected=true;n.closest=()=>n;tip.hidden=true;
 const point=(target,x)=>{fire('mousemove',{target,clientX:x,clientY:300});fire('mouseover',{target})},away={closest:()=>null};
 point(n,40);wait();assert.equal(tip.hidden,false);
 fire('mousedown',{target:n});assert.equal(tip.hidden,true);point(n,44);wait();assert.equal(tip.hidden,true,'still on it');
 point(away,90);point(n,46);wait();assert.equal(tip.hidden,false,'pointed at anew');
 point(away,90);point(n,46);fire('mousedown',{target:n});wait();assert.equal(tip.hidden,true,'pressed before it came');
});
test('the list of results scrolls up and down only, also while a row unfolds',()=>{
 assert.match(text('look/results.css'),/#results\{[^}]*overflow:hidden auto/);
});
test('focus set by the window itself, as on the first start, shows no tooltip; focus moved with the keyboard does',()=>{
 const s=scene(),doc=s.run('document'),tip=s.els.tip;s.run('globalThis.setTimeout=f=>{f();return 0}');
 const fire=(type,e)=>{for(const f of doc.handlers[type]||[])f(e)};
 const n=s.run("document.createElement('button')");s.run('explainOn')(n,'Search stays on this computer.');n.isConnected=true;n.closest=()=>n;tip.hidden=true;
 fire('focusin',{target:n});assert.equal(tip.hidden,true,'focus given at start: nothing shown');
 fire('focusout',{target:n});fire('keydown',{key:'Tab'});fire('focusin',{target:n});assert.equal(tip.hidden,false,'focus moved by Tab: shown');
 fire('focusout',{target:n});fire('mousedown',{target:n});fire('focusin',{target:n});assert.equal(tip.hidden,true,'focus from a click: nothing more than pointing shows');
 // A name given, a file closed: the window gives the keyboard a place, nobody went there.
 for(const key of ['Enter','Escape','Delete']){fire('focusout',{target:n});fire('keydown',{key});fire('focusin',{target:n});assert.equal(tip.hidden,true,key)}
 fire('focusout',{target:n});fire('keydown',{key:'ArrowRight'});fire('focusin',{target:n});assert.equal(tip.hidden,false,'arrows bring it as Tab does');
});
const NO_LONGER=/Narrow search keeps|Try only selected words|Back to previous clue|status line|Canvas|Text shows the words/;
test('Help says only what one can type and the keys, and every key it names is one the window answers',()=>{
 const s=scene();s.run("showPanel('help')");const guide=s.run('setCard')('keys'),help=s.run('setCard')('help'),lists=guide.querySelectorAll('dl');
 assert.equal(guide.hidden,false);for(const n of [guide,help]){assert.equal(n.querySelectorAll('p').length,0,'no introduction');assert.doesNotMatch(n.textContent,NO_LONGER,'nothing the window no longer has')}
 assert.deepEqual(guide.querySelectorAll('h3').map(n=>n.textContent),['Keys','In the Space','Drawing']);
 const tries=help.querySelectorAll('button').filter(b=>b.classList.contains('chip'));assert.ok(tries.length>5);for(const b of tries)assert.ok(b.dataset.tip&&b.attrs['aria-label']==='Search for '+b.textContent,b.textContent);
 tries[0].click();assert.equal(s.els.panel.open,false);assert.equal(s.input.value,tries[0].textContent,'pressed, it is searched for');
 const window=['letter.js','look/search.js','look/results.js','look/files.js','look/space.js','look/draw.js','workspace.js','view/kit.js','view/play.js'].map(text).join('');
 const keys=lists.flatMap(l=>l.querySelectorAll('kbd')).map(n=>n.textContent).filter(k=>!['Ctrl','Shift','Alt'].includes(k));assert.ok(keys.length>20);
 const handled={G:/k==='g'/,Z:/k==='z'/,F:/==='f'/,Enter:/'Enter'/,Esc:/Escape\.last/,'↑':/ArrowUp/,'↓':/ArrowDown/,'←':/ArrowLeft/,'→':/ArrowRight/,'Page Up':/PageUp/,'Page Down':/PageDown/,Delete:/'Delete'/,...Object.fromEntries([...'PHTEV'].map(k=>[k,/Object\.keys\(TOOLS\)\.find\(id=>Commands\.is\(id,e\)\)/]))};
 // Asked for by its name (Commands.is), or by the key itself.
 const asked=new Set([...window.matchAll(/\bis\('([a-z]+)'/giu)].map(m=>s.run('Commands').name(m[1])));assert.ok(asked.size>9);
 const named=new Set(lists.flatMap(l=>l.querySelectorAll('dt').flatMap((dt,i)=>asked.has(dt.textContent)?l.querySelectorAll('dd')[i].querySelectorAll('kbd').map(n=>n.textContent):[])));
 for(const k of keys)assert.ok(named.has(k)||handled[k]?.test(window),'the window answers '+k);
});
test('Ctrl+Z takes back typing in a text field, and Ctrl+Shift+Z or Ctrl+Y brings it again',()=>{
 const s=scene(),done=[],doc=s.run('document');doc.execCommand=what=>{done.push(what);return true};
 s.input.closest=()=>s.input;const field=s.run("document.createElement('textarea')");field.closest=()=>field;
 const press=(target,more)=>{let kept=false;for(const f of doc.handlers.keydown)f({key:'z',ctrlKey:true,target,preventDefault(){kept=true},stopPropagation(){},...more});return kept};
 assert.equal(press(field,{}),true);assert.equal(press(field,{key:'Z',shiftKey:true}),true);assert.equal(press(field,{key:'y'}),true);
 assert.deepEqual(done,['undo','redo','redo']);
 for(const [target,more] of [[field,{ctrlKey:false}],[field,{altKey:true}],[field,{isComposing:true}],[s.els.results,{}]])assert.equal(press(target,more),false);
 assert.equal(done.length,3,'nothing is taken back from outside a field');
 const asked=[];s.window.Space.turnKey=redo=>{asked.push(!!redo);return true};assert.equal(press(s.input,{}),true);assert.equal(press(s.input,{key:'y'}),true);
 assert.deepEqual([asked,done.length],[[false,true],3],'a change in the Space made since then goes first');
});
test('coming back to the window asks the desk to look at the folders again, once per return',()=>{
 const s=scene(),backs=()=>s.sent.filter(m=>m.kind==='status'&&m.back===true).length;
 s.clock.now=10000;s.run('cameBack()');assert.equal(backs(),1);
 s.clock.now=10500;s.run('cameBack()');assert.equal(backs(),1,'not twice for one return');
 s.clock.now=20000;s.run("$('panel').open=true;cameBack()");assert.equal(backs(),1,'not while settings are open');
});
test('the ring stands still while another window is in front, and turns again on coming back',()=>{
 const s=scene(),still=()=>s.run("document.documentElement.classList.contains('elsewhere')"),tell=kind=>{for(const f of s.window.on?.[kind]||s.window.handlers?.[kind]||[])f({})};
 assert.equal(still(),false,'a window just opened is in front');
 tell('blur');assert.equal(still(),true);tell('focus');assert.equal(still(),false);
 const css=text('look/shell.css'),rule=css.match(/^\.elsewhere (.*)\{animation-play-state:paused\}$/mu);
 assert.ok(rule,'nothing stands still');
 for(const turns of css.match(/^[^@\n{]*(?=\{[^}]*animation:goesRound)/gmu))assert.ok(rule[0].includes('.elsewhere '+turns),turns);
});
test('a window left open in view asks the desk each minute to look again; a hidden one does not',()=>{
 const s=scene(),asked=()=>s.sent.filter(m=>m.kind==='status').length,first=asked(),backs=()=>asked()-first;
 assert.deepEqual(Array.from(s.window.every||[],([,ms])=>ms).filter(ms=>ms!==2000),[60000]);
 const minute=()=>{s.clock.now+=60000;for(const [f] of s.window.every)f()};
 minute();minute();assert.equal(backs(),2);assert.deepEqual(s.sent.filter(m=>m.back||m.still).map(m=>[!!m.back,m.still]),[[false,true],[false,true]],'nobody came back');
 s.run('document.hidden=true');minute();assert.equal(backs(),2,'nobody is looking');
 s.run("document.hidden=false;$('panel').open=true");minute();assert.equal(backs(),2,'not while settings are open');
});
test('Tab past the last control comes back to the search field, never to a stop with nothing to see',()=>{
 const s=scene(),focused=[],focus=Node.prototype.focus;
 Node.prototype.focus=function(){focused.push(this)};
 try{for(const f of s.els.tabEnd.handlers.focus||[])f({})}finally{Node.prototype.focus=focus}
 assert.equal(focused.at(-1),s.run("document.querySelector('.search input')"));
 assert.ok((s.els.tabStart.handlers.focus||[]).length,'Shift+Tab before the first control wraps too');
 {// On the first start, with no search field yet, back to the first control.
 const end=list=>{s.run('tabbable=()=>'+list);focused.length=0;Node.prototype.focus=function(){focused.push(this)};
  try{for(const f of s.els.tabEnd.handlers.focus||[])f({})}finally{Node.prototype.focus=focus}return focused.at(-1)};
 s.run("globalThis.chooseFolder=document.createElement('button')");
 assert.equal(end('[chooseFolder]'),s.run('chooseFolder'),'Choose a folder, not a hidden field');
 assert.equal(end('[chooseFolder,input]'),s.run('input'),'the search field when it is there');
 }
});
test('in an open dialog Tab past the last control comes back to its first, and Shift+Tab the other way',()=>{
 const s=scene(),focused=[],focus=Node.prototype.focus;
 s.run("globalThis.d=document.createElement('dialog');document.append(d);d.open=true;globalThis.a=document.createElement('button');globalThis.b=document.createElement('button');d.contains=n=>n===a||n===b||n===d;tabbable=()=>[input,a,b]");
 const press=(at,shiftKey)=>{s.run('document.activeElement='+at);focused.length=0;let stopped=false;
  Node.prototype.focus=function(){focused.push(this)};
  try{for(const f of s.run('document').handlers.keydown||[])f({key:'Tab',shiftKey,preventDefault(){stopped=true},stopPropagation(){}})}finally{Node.prototype.focus=focus}
  return stopped?focused.at(-1):null};
 assert.equal(press('b',false),s.run('a'),'from Apply to the first control, not out of the window');
 assert.equal(press('a',true),s.run('b'));
 assert.equal(press('a',false),null,'inside, Tab moves as usual');
});
test('with nothing typed and nothing kept the field stands alone in the middle; a kept file stands there from the start',()=>{
 const s=scene(),c=s.els.work.classList;s.els.findTop.offsetHeight=46;s.window.letter(homeSpace());s.ask('');
 assert.deepEqual([c.contains('start'),s.run('Layout.listVisible()')],[true,true]);
 const box=()=>['left','top','width'].map(k=>parseFloat(s.els.find.style[k]));assert.deepEqual(box(),[240,264,720]);
 s.window.letter(homeSpace([keptFile('x')]));assert.equal(c.contains('start'),false);assert.deepEqual(box(),[340,10,520],'out of the way of the cards');
 const early=scene();assert.ok(early.els.work.classList.contains('early'),'until it is known what is kept nothing shows');early.window.letter(homeSpace());assert.ok(!early.els.work.classList.contains('early'));
});
test('the parts of the page hear only what the native side says, and the state in its steps; without a folder there is no page to paint',()=>{
 const s=scene(),heard=s.run('Object.keys(ears)'),rust=fs.readdirSync(p('.'),{recursive:true}).filter(f=>f.endsWith('.rs')).map(shipped.read).join('');
 assert.ok(heard.length>25);for(const kind of heard)assert.ok(kind.startsWith('state')?s.run('STATE').includes(kind):rust.includes('"'+kind+'"'),'nobody says '+kind);
 for(const step of s.run('STATE'))assert.ok(heard.includes(step),step);
 const asks=()=>s.sent.filter(m=>m.kind==='examples').length,had=asks();
 s.window.letter({...s.status,scope:'none',folders:[]});assert.equal(asks(),had);assert.equal(s.els.launch.hidden,false);
 s.window.letter({...s.status,scope:'other'});assert.equal(asks(),had+1);assert.equal(s.els.launch.hidden,true);
});
test('the searches to try stand under the field of the start page only: opened over what is kept, the empty field shows none',()=>{
 const s=scene(),c=s.els.work.classList;s.els.findTop.offsetHeight=46;s.window.letter(homeSpace());s.ask('');
 // The one rule that hides them, read from the page's own styles.
 const [,unless]=text('look/shell.css').match(/#work:not\(\.(\w+)\) #examples\{display:none\}/),shown=()=>c.contains(unless);
 assert.equal(shown(),true,'nothing kept');
 s.window.letter(homeSpace([keptFile('x')]));s.run('Layout.seek(true)');
 assert.ok(c.contains('open')&&c.contains('home'),'the field is open and empty');assert.equal(shown(),false);
});
test('Escape goes one step out at a time: the words, then the open file',()=>{
 const s=laid();s.run("Space.openFile('s:1')");s.ask('hafen');s.answer([paperRow(s,'A.pdf')]);
 s.key('Escape');assert.deepEqual([s.input.value,s.c.contains('open'),s.els.spaceBody.children.length],['',false,1]);
 s.key('Escape');assert.equal(s.els.spaceBody.children.length,0);
 // Also from a button of the search bar, where the keyboard stands after a step back.
 s.run("Space.openFile('s:1')");s.key('Escape',{target:Object.assign(new Node('button'),{closest:()=>null})});assert.equal(s.els.spaceBody.children.length,0,'from a button of the bar');
});
test('a file opened from a search and closed again leaves the words, and Escape clears them',()=>{
 const s=laid();s.ask('hafen');s.answer([paperRow(s,'A.pdf')]);s.run("Space.openFile('s:1')");s.els.spaceBody.children[0].querySelectorAll('button').find(b=>b.textContent==='Close').click();
 assert.deepEqual([s.input.value,s.c.contains('open'),s.els.spaceBody.children.length],['hafen',false,0]);
 s.key('Escape');assert.deepEqual([s.input.value,s.c.contains('open')],['',false]);
});
test('letters typed over the Space go to the search field, keys with another meaning do not',()=>{
 const s=laid();let took=0;s.input.focus=()=>took++;const on=s.run('document').body,key=(key,more={})=>s.tell('keydown',{key,target:on,...more});
 for(const [k,more] of [['c',{ctrlKey:true}],['ArrowLeft',{}],[' ',{}],['a',{defaultPrevented:true}]])key(k,more);assert.equal(took,0);
 key('h');assert.equal(took,1);
});
const apart=(a,b)=>a.x+a.w<=b.x||b.x+b.w<=a.x||a.y+a.h<=b.y||b.y+b.h<=a.y;
test('wherever bar and file are put, in every size of the window both are whole and neither covers the other',()=>{
 const s=laid(),at=(W,H,place,n)=>{Object.assign(s.run('globalThis'),{innerWidth:W,innerHeight:H});s.run('Places').restore(place);s.run('Places').over(n>1?{x:0,w:W}:s.run('Places').sheet());return s.run('Places')};
 for(const [W,H] of [[640,480],[1000,700],[1366,768],[1900,1000],[2560,1400]])for(const bx of [0,500,1000])for(const by of [0,300,600,1000])for(const fx of [0,500,1000])for(const [wide,high] of [[null,null],[500,300],[3000,2000]])for(const n of W<1300?[1]:[1,2]){
  const p=at(W,H,{bar:[bx,by],file:[fx,by],wide,high},n),bar=p.rest(),files=[...Array(n)].map((_,i)=>p.sheet(i,n)),said=[W,H,bx,by,fx,wide,n].join();
  assert.ok(inside(bar,W,H),'bar '+said);
  for(const f of files){assert.ok(inside(f,W,H)&&f.w>=Math.min(420,W-24)&&f.h>=200,'file '+said);assert.ok(apart(bar,f),'both '+said)}
  if(n>1)assert.ok(apart(...files),said);
 }
});
test('a way back knows whether the results were open',async()=>{
 const s=laid();s.ask('hafen');s.answer([paperRow(s,'A.pdf')]);const v=s.run('Layout.view()');assert.equal(v.open,true);s.press();
 await s.run('Layout').restore(v);assert.ok(s.c.contains('open'));await s.run('Layout').restore({...v,open:false});assert.ok(!s.c.contains('open'));
});
test('Ctrl+A marks the words of a field or of the open file, never those of the whole window',()=>{
 const s=scene();s.ask('hafen');s.answer([s.row('/h/A.txt')]);
 const at=inside=>{let kept=true;const target=Object.assign(new Node('div'),{closest:q=>q.split(',').includes(inside)});for(const f of s.window.on.keydown)f({key:'a',ctrlKey:true,target,preventDefault(){kept=false},stopPropagation(){}});return kept};
 assert.deepEqual([at(''),at('.spaceFile'),at('input')],[false,true,true]);
 s.run("$('panel').open=true");assert.deepEqual([at(''),at('input')],[false,true],'nor those of Settings');
});
test('the keys of every window: close, whole screen, search field, larger type',()=>{
 const s=scene(),c={ctrlKey:true},kinds=()=>s.sent.splice(0).map(m=>m.kind);s.ask('hafen');s.answer([paperRow(s,'A.pdf')]);kinds();
 s.key('w',c);s.key('q',c);s.key('F11');assert.deepEqual(kinds(),['leave','leave','wholeScreen']);
 let focused=0;s.input.focus=()=>focused++;s.key('f',c);assert.equal(focused,1);
 s.key('+',c);assert.equal(s.sent.at(-1).display.look.larger,true);const n=s.sent.length;s.window.letter({kind:'applied',id:s.sent.at(-1).id,saved:1,error:null});
 s.window.letter({...s.status,look:{...s.status.look,larger:true}});s.key('+',c);assert.equal(s.sent.filter(m=>m.kind==='apply').length,1);
 s.key('0',c);assert.equal(s.sent.findLast(m=>m.kind==='apply').display.look.larger,false);
});
test('a search counts as one step only once it rested',()=>{
 const s=scene(),wait=later(s);s.window.letter(homeSpace());s.run('Steps.note()');
 for(const q of ['h','ha','hafen']){s.ask(q);s.answer([paperRow(s,'A.pdf')])}
 wait(400);s.ask('kran');s.answer([]);wait(400);
 s.run('Steps.back();Steps.back()');wait(8000);return Promise.resolve().then(()=>new Promise(r=>setImmediate(r))).then(()=>{wait(8000);return new Promise(r=>setImmediate(r))}).then(()=>assert.equal(s.input.value,''));
});
test('a person sees and hears Space, never Canvas: words, names, tips and messages',()=>{
 const said=[...html.replace(/<(script|style)[\s\S]*?<\/\1>/g,'').matchAll(/>([^<]+)</g)].map(m=>m[1]).concat(
   [...html.matchAll(/(?:aria-label|title|data-tip|placeholder|alt)="([^"]*)"/g)].map(m=>m[1]));
 assert.ok(said.some(t=>/\bSpace\b/.test(t)));
 for(const t of said)assert.doesNotMatch(t,/canvas/i,t);
 for(const f of shipped.scripts){
   for(const [,t] of text(f).matchAll(/'((?:[^'\\\n]|\\.)*)'/g))if(/\s/.test(t)&&!/#canvas/.test(t))assert.doesNotMatch(t,/canvas/i,f+': '+t);
 }
 const rust=fs.readFileSync(p('shelf.rs'),'utf8');
 for(const [,t] of rust.matchAll(/"((?:[^"\\]|\\.)*)"/g))if(/\s/.test(t))assert.doesNotMatch(t,/canvas/i,'shelf.rs: '+t);
});
test('no tip shows while a result is dragged to the Space',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'PPPTTT'));openSpace(s);
 const row=s.run('list').mounted.get(4),where=row.querySelector('.topic');
 s.run('showTip')(where);assert.equal(s.run('tipFor'),where);
 const drop=pressTile(s,4,7);
 assert.equal(s.run('tipFor'),null,'the path tip goes when the drag starts');
 s.run('showTip')(s.els.canvasFit);assert.equal(s.run('tipFor'),null,'and none comes during it');
 drop();s.run('showTip')(s.els.canvasFit);assert.equal(s.run('tipFor'),s.els.canvasFit,'after the drop tips work again');
});
test('no words in the window are joined by a middle dot',()=>{
 for(const f of ['index.html',...shipped.scripts]){
  // The saved text of a mail has one ("From: name · day"): only what takes it apart may name it.
  const said=text(f).split('\n').filter(l=>/ · /.test(l)&&!/^\s*\/\//.test(l)&&!/\/\^From: [^\n]* · /.test(l));
  assert.deepEqual(said,[],f);
 }
 const s=scene();s.ask('photos 2025');s.answer([s.row('/h/Mail/1.eml',{kind:'mail',title:'Photos',lines:[{line:2,text:'From: Ada <ada@x.example> · 2025-11-27',matchedByte:6}]})]);
 assert.doesNotMatch(s.els.results.textContent,/ · /);
});
test('every button without words has a name',()=>{
 const s=scene();s.window.letter(homeSpace());const body=s.run('document').body=new Node('div');s.run('document').removeEventListener=()=>{};s.window.removeEventListener=()=>{};
 s.ask('hamburg');s.answer(mixed(s,'PPPTTT'));s.key('ArrowDown');s.run('select(4)');s.key('h',{ctrlKey:true});s.window.letter({kind:'held',ticket:s.run('current().ticket')});s.key('F10',{shiftKey:true});
 s.window.letter({...s.status,installed:true});s.run('showPanel()');
 const all=[...Object.values(s.els),body].flatMap(n=>n.all()).concat(s.run('rowTools').all()).filter(n=>n.name==='button'&&!(n.hidden&&!n.kids.length)); // One that is still empty isn't shown.
 assert.ok(all.filter(b=>b.querySelector('svg')).length>4,'signs are among them');
 for(const b of all)assert.ok(b.textContent.trim()||b.attrs['aria-label']?.trim(),'a button without a name: '+(b.dataset.tip||b.className));
 for(const m of html.matchAll(/<button\b([^>]*)>([\s\S]*?)<\/button>/g)){const own=s.els[/\bid="([^"]+)"/.exec(m[1])?.[1]];assert.ok(m[2].replace(/<[^>]*>/g,'').trim()||/aria-label="[^"]+"/.test(m[1])||own?.attrs['aria-label']||own?.textContent.trim()||own?.hidden||/id="(filter|undoClue|tryClue)"/.test(m[1]),m[0])}
});
test('every script and style on the disk is in the page and served to it under its own name, and nothing else',()=>{
 const page=Array.from(html.matchAll(/(?:src|href)="\/([^"]+\.(?:js|css))"/g),m=>m[1]),rust=text('view.rs');
 const others=[],disk=['','language/','look/','view/'].flatMap(d=>fs.readdirSync(p(d)).filter(f=>/\.(js|css)$/.test(f)).map(f=>d+f)).filter(f=>!(/^language\/(?!en\.js)/.test(f)&&others.push(f)));
 // The words of another language come under the name of the English ones.
 for(const f of others)assert.ok(rust.includes('include_bytes!("'+f+'")'),f+' is served to nobody');
 assert.deepEqual([...page].sort(),disk.sort());assert.equal(new Set(page).size,page.length,'each once');
 const served=Array.from(/= under_their_names! \{([^}]*)\}/.exec(rust)[1].matchAll(/"([^"]+)"/g),m=>m[1]);
 assert.deepEqual(served.sort(),disk);
});
test('no two scripts of the window give one name to two functions: the later one would silently take the place of the other',()=>{
 // No page stands behind them, so most stop soon; what they declare is there before the first line runs.
 const all=vm.createContext({}),had=new Map();
 for(const f of shipped.scripts){
  try{new vm.Script(text(f),{filename:f}).runInContext(all)}catch(e){assert.doesNotMatch(String(e),/already been declared/,f)}
  for(const name of Object.getOwnPropertyNames(all)){
   const was=had.get(name);assert.ok(!was||was[1]===all[name],name+' stands in '+was?.[0]+' and in '+f);if(!was)had.set(name,[f,all[name]])}
 }
 assert.ok(had.size>250);assert.equal(had.get('copyText')[0],'look/base.js');
});
test('cards are measured anew when the type gets larger or smaller, and only then',()=>{
 const s=scene();s.run('globalThis.measured=0;Surface.retype=()=>measured++');
 s.run("styleLook({...look,appearance:'dark'})");assert.equal(s.run('measured'),0);
 s.run('styleLook({...look,larger:true})');s.run('styleLook({...look,larger:true})');assert.equal(s.run('measured'),1);
});
// What a value is for one state of the window: the rules that hold there, in their order, then var() put in.
function valuesFor({choice='',system='light'}){
 const css=text('look/values.css').replace(/\/\*[\s\S]*?\*\//g,''),dark=/@media\(prefers-color-scheme:dark\)\{([^{}]*\{[^{}]*\})\}/;
 const flat=css.replace(dark,(_,rule)=>system==='dark'?rule:'').replace(/@media[^{]*\{(?:[^{}]*\{[^{}]*\})*\s*\}/g,''),has={};
 const rules=[...flat.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([,where,what])=>[where.trim(),what]).filter(([where])=>where.split(',').some(w=>w===':root'||w===':root:not(.light)'&&choice!=='light'||choice&&w===':root.'+choice));
 for(const [where,what] of [...rules].sort((a,b)=>/[.]/.test(a[0])-/[.]/.test(b[0])))for(const [,k,v] of what.matchAll(/(--[\w-]+):([^;]*)/g))has[k]=v;
 const put=v=>{for(let n=0;/var\(/.test(v)&&n<20;n++)v=v.replace(/var\((--[\w-]+)(?:,([^()]*))?\)/g,(_,k,or)=>{const own=has[k];return own===undefined||own==='initial'?or??'NONE':own});return v.replace(/\s+/g,' ').trim()};
 return Object.fromEntries(Object.keys(has).map(k=>[k,put(has[k])]));
}
test('every colour of the window stands once, light and dark together, and the person’s choice goes before the system’s',()=>{
 for(const f of shipped.styles){
  const css=text(f).replace(/\/\*[\s\S]*?\*\//g,'');assert.doesNotMatch(css,/light-dark\(/,f+' needs a newer browser part');if(f==='look/values.css')continue;
  assert.doesNotMatch(css,/prefers-color-scheme/,f+' asks the system by itself');
  assert.doesNotMatch(css,/:root(:not\()?\.(dark|light)/,f+' has colours of its own for dark or light');
 }
 const css=text('look/values.css').replace(/\/\*[\s\S]*?\*\//g,''),scheme=[':root{color-scheme:light dark}',':root.light{color-scheme:light}',':root.dark{color-scheme:dark}'].map(r=>css.indexOf(r));
 assert.ok(scheme.every(i=>i>=0));assert.deepEqual([...scheme].sort((a,b)=>a-b),scheme);
 const names=[...css.matchAll(/(--[\w-]+):var\(--light,([^)]+)\) var\(--dark,([^)]+)\)/g)];assert.ok(names.length>=14);
 for(const [choice,system,which] of [['','light',2],['','dark',3],['light','light',2],['light','dark',2],['dark','light',3],['dark','dark',3]]){
  const now=valuesFor({choice,system});for(const all of names)assert.equal(now[all[1]],all[which],[choice,system,all[1]].join(' '));
  assert.equal(now['--edge'],'0 0 0 1px '+(which===2?'#0000':'#ffffff12'));assert.doesNotMatch(Object.values(now).join(),/NONE/);
 }
 for(const [,name,light,dark] of names){assert.notEqual(light,dark,name);assert.equal([...css.matchAll(new RegExp('[{; ]'+name+':(?!Canvas|LinkText|Mark)','g'))].length,1,name+' is decided once')}
});
