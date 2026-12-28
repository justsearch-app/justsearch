// What a person waits for (look/waiting.js): the four signs, what the pop-up says in each state, and what it can do.
// Owner: settings, start page, notices, help. TZ=Europe/Berlin node --test crates/jsr/src/bin/letter/checks/waiting.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict');
const W='look/waiting.js',P='look/progress.js';
const plants={
 'waiting-stands-until-a-status':["hear('turn',askAgain);",'',W],
 'waiting-failed-asks-at-once':["done&&!w.failed||",'done||',W],
 'waiting-short-run-hears':["(turn==='reading'||status.run?.kind!=='light')","true",W],
 'waiting-second-press-opens-again':["if(now?.at===at){close();return}","",'look/parts.js'],
 'waiting-redrawn-under-the-hand':["if(o.keys!==keys){","{",W],
 'waiting-stays-when-done':["if(said){fill(said);return}","if(said||now.at===$('ring')){if(said)fill(said);return}",W],
 'waiting-time-while-paused':["const still=paused||unplugged","const still=false",P],
 'waiting-pause-throws-away':["&&!data.rebuilding&&!data.canContinueRebuild?","?",W],
 'waiting-rebuild-tells-a-time':["const time=data.rebuilding?null:timeOf(","const time=timeOf(",P],
 'waiting-for-no-decoder':["&&k.left&&k.able","&&k.able",'look/item.js'],
 'waiting-for-no-model':["&&k.left&&k.able","&&k.left",'look/item.js'],
 'waiting-rebuild-lists-kinds':["const rows=data.rebuilding?[]:[","const rows=[",W],
 'waiting-rebuild-hides-what-waits':["if(!data)return [];\n  const p=of(data)","if(!data||data.rebuilding)return [];\n  const p=of(data)",P],
 'waiting-time-to-and-fro':["was.time*.15?was:","0?was:",P],
 'waiting-time-too-exact':["h<20?[t('several hours'),t('in several hours')]","h<20?[t('about {n} hours',{n}),t('in about {n} hours',{n})]",P],
 'waiting-language-unsaid':["if(lacks)return lacks+'.';","",W],
 'waiting-closing-unsaid':["line:forgets?t('What was read from files that are gone is being removed.'):whole(data,p),tip:goes","line:forgets?t('What was read from files that are gone is being removed.'):whole(data,p),tip:''",W],
 'waiting-battery-does-nothing':["()=>send({kind:'battery'})","()=>{}",W],
 'waiting-ready-too-early':["(w.reading||0)>(p.listed||0)/100","false",P],
 'waiting-kind-nobody-has':["if(!waits&&!own&&!now||","if(kind!=='recognition'&&!waits&&!own&&!now||",P],
 'waiting-download-not-in-the-ring':["const rows=data.rebuilding?[]:[...Progress.kinds(data)],d=data.download;if(!d)return rows;","const rows=data.rebuilding?[]:[...Progress.kinds(data)];return rows;",W],
 'waiting-kind-before-its-download':["if(at>=0&&rows[at].state!=='ready')","if(false)",W],
 'waiting-promise-unsaid':["empty(title,waits?.wished?'':hint,","empty(title,hint,",'look/empty.js'],
 'waiting-page-time-stands-still':["askAgain(data);tellPage();","askAgain(data);",W],
 'waiting-press-goes-through':["spent=Float.used(e);if(spent)return;","",'look/results.js'],
 'waiting-done-still-later':["p.state==='running'&&own&&LONG.includes(kind)?own.waits:","",P],
 'waiting-failed-kind-gets-a-time-soon':["open:!!own?.waits&&!lacks&&!failed","open:!!own?.waits&&!lacks",P],
 'waiting-everything-without-a-kind':["left.every(k=>k.time)?left","left.some(k=>k.time)&&left.every(k=>k.time||k.failed)?left.filter(k=>k.time)",P],
 'waiting-no-total-without-meaning':["||kind==='vectors'&&!data.meaningReady)return",")return",P],
 'waiting-page-cut-off':["if(page.n.hidden===!!line)Layout.later();","",W],
 'waiting-offers-what-is-read':["Opened.sayAgain();","{}",W],
 'waiting-recording-has-no-sign':["||unheard(row)||x.startsWith","||x.startsWith",'look/item.js'],
 'waiting-recording-waits-as-a-file':["unheard(row)?'listening':'reading'","'reading'",W],
 'waiting-asks-a-broken-reader':["acts:failed(turn)?[]:","acts:",W],
 'waiting-sign-out-of-reach':["s.tabIndex=on?0:-1","s.tabIndex=-1",'look/opened.js'],
 'waiting-choice-lost-by-reading':["||read&&row.file.identity===was.file.identity","",'look/search.js'],
 'waiting-read-while-recordings-wait':["k.kind==='listening'?k.open:","k.kind==='listening'?false:",W],
 'waiting-two-full-stops':["'Es braucht dann noch {time} zum Lesen.'","'Danach dauert es {time}.'",'language/de.js'],
 'waiting-uncounted-called-ready':["||!!own?.waits)","||!!own?.waits&&kind!=='looks')",P],
 'waiting-dropped-with-half-an-answer':["&&!list.data.nowhere?.length","",W],
 'waiting-half-an-answer-found':["||m.lost&&m.lost>=w.lost","",W],
 'waiting-asks-all-at-once':["if(out&&at-out.at<GAP)return;","",W],
 'waiting-same-search-each-minute':["w.stamp!==stampOf(data)?done&&!w.failed||at-w.at>=GAP:done&&w.answered","w.stamp!==stampOf(data)?done&&!w.failed||at-w.at>=GAP:done?w.answered:w.answered===undefined&&at-w.at>=GAP",W],
 'waiting-found-moves-the-search':["unwish(w);after();\n  Notice.offer(t('“{words}” was found","unwish(w);show(w);\n  Notice.offer(t('“{words}” was found",W],
 'waiting-found-twice':["m.lost>=w.lost)return;\n  unwish(w);","m.lost>=w.lost)return;\n  ",W],
 'waiting-nothing-found-silent':["unwish(w);after();Notice.offer(t('Everything is read.","unwish(w);after();if(false)Notice.offer(t('Everything is read.",W],
 'waiting-taken-back-asks-on':["()=>{unwish(w);after()})]","()=>{w.key='';after()})]",W],
 'waiting-failed-search-counts':["if(m.error){w.stamp=w.was;w.failed=true;return}","if(m.error){w.answered=true;return}",W],
 'waiting-again-though-found':["const w=wished(asked());if(w){unwish(w);after()}","",W],
 'waiting-again-without-the-filter':["clues:w.clues,scope","clues:null,scope",W],
 'waiting-gap-tells-one-of-two':["kinds.length<Number(!!files)+Number(!!pages)?null:Progress.all(kinds)","!kinds.length?null:Progress.all(kinds.filter(k=>k.time))",W],
 'waiting-next-asks-again':["if(isNext(id))return {title","if(false)return {title",W],
 'waiting-sign-forgets-its-turn':["const going=isNext(n.dataset.waits)","const going=false",W],
 'waiting-scan-as-a-file':["row.opening?.recognition?.waiting?'recognition':","",W],
 'waiting-list-stays-old':["&&input.value.trimStart()===list.question)ask(true)","&&false)ask(true)",W],
 'waiting-list-anew-while-typing':["&&input.value.trimStart()===list.question)ask(true)",")ask(true)",W],
 'waiting-lost-with-the-list':["const again=now.find();if(lives(again))","const again=null;if(lives(again))",W],
 'waiting-no-way-to-stop':["d.stops?[act('stop'","false?[act('stop'",W],
 'waiting-stop-when-it-cannot':["d.stops?[act('stop'","true?[act('stop'",W],
 'waiting-settings-say-otherwise':["Waiting.rows(status);Waiting","Progress.kinds(status);Waiting",'look/settings.js'],
 'waiting-settings-list-what-is-ready':["left.some(r=>r.state!=='ready')?left:[]","left",'look/settings.js'],
 'waiting-page-silent-while-paused':["const {line}=missed(page.gap);","const line=Progress.of(status).still?'':missed(page.gap).line;",W],
 'waiting-page-offers-what-cannot-come':["&&(coverage.waiting>0||!readerMissing(status))","",'look/empty.js'],
 'waiting-no-total-for-what-may-come':["kinds.filter(k=>k.left)","kinds.filter(k=>k.state!=='ready')",P],
 'waiting-soon-for-what-may-come':["open:!!own?.waits&&!lacks&&!failed","open:state!=='ready'&&!lacks&&!failed",P],
 'waiting-sign-opens-the-file':["b=button('',e=>{e.stopPropagation();open(","b=button('',e=>{open(",W],
};
const {scene,tipOf,unread,Node}=(()=>{const made=require('./scene.cjs')(plants);return {...made,Node:made.scene().els.ring.constructor}})();
// The small stand-in for the page learns what hangs in it and what has the keyboard.
let focused=null;
Object.defineProperty(Node.prototype,'isConnected',{get(){return !this.gone},configurable:true});
Node.prototype.contains=function(n){return n===this||this.all().includes(n)};
const query=Node.prototype.querySelectorAll;Node.prototype.querySelectorAll=function(q){return q==='.state[data-waits]'?this.all().filter(n=>n.classList.contains('state')&&n.dataset.waits):query.call(this,q)};
Node.prototype.focus=function(){focused=this};

const KIB=1024,MIN=60,HOUR=3600;
// A window with a state, and its pop-up as a person reads it.
const room=(given={})=>{
 const s=scene(),d=s.run('document');Object.defineProperty(d,'activeElement',{get:()=>focused,configurable:true});focused=null;
 s.run('getComputedStyle=()=>({transform:"none",getPropertyValue:()=>""})');
 const box=()=>d.body.all().find(n=>n.classList.contains('popup'))||null;
 const tell=more=>{Object.assign(s.status,more);s.window.letter({...s.status})};
 const says=()=>{const b=box();if(!b)return null;const line=b.querySelector('.waitLine');
  return {title:b.querySelector('h2').textContent,line:line.hidden?'':line.textContent,tip:tipOf(line),
   rows:b.querySelectorAll('li').map(li=>li.querySelector('span').textContent+': '+li.querySelector('em').textContent),acts:b.querySelector('.waitActs').querySelectorAll('button').map(b=>b.textContent)}};
 const press=words=>{const b=box().querySelectorAll('button').find(b=>b.textContent===words);assert.ok(b,'button '+words+' in '+JSON.stringify(says()));b.click();return b};
 tell(given);
 return {...s,box,tell,says,press,ring:()=>s.run("$('ring').onclick()"),news:()=>s.els.spaceUndo.hidden?'':s.els.spaceUndo.textContent,of:kind=>s.sent.filter(m=>m.kind===kind)};
};
const kind=(kind,ready=null,waits=ready!==0,able=true,stopped=false)=>({kind,waits,able,stopped,ready});
// Scans are read, 2,000 files are; meaning waits.
const READING={busy:true,run:{work:'recognition'},chain:'reading',schedule:'no',closing:'stops',meaningReady:true,
 files:{listed:2000,waiting:{reading:0,recognition:400,vectors:30}},ahead:{kinds:[kind('reading',0),kind('recognition',40*MIN),kind('vectors',50*MIN)]}};
test('the ring opens one pop-up: what can be found, when the rest is ready, and what can be done',()=>{
 const r=room(READING);assert.equal(r.box(),null,'nothing opens by itself');
 assert.equal(tipOf(r.els.ring),'Everything is read in about 50 min\nYou can search already');
 r.ring();assert.deepEqual(r.says(),{title:'You can search already',line:'Everything is read in about 50 min.',tip:'Reading stops when you close this window, and goes on when you open it again.',
  rows:['Documents: ready','Scans: in about 40 min','Search by meaning: in about 50 min'],acts:['Pause','Settings']});
 assert.equal(r.els.ring.attrs['aria-expanded'],'true');assert.ok(focused===r.box(),'read first: no button has the keyboard');
 r.ring();assert.equal(r.box(),null,'pressed once more it closes');assert.equal(r.els.ring.attrs['aria-expanded'],'false');assert.ok(focused===r.els.ring,'and the keyboard is back at the ring');
 r.ring();r.press('Settings');assert.equal(r.box(),null);assert.equal(r.run('panel.open'),true);
 // Without the download for it, search by meaning is not a part of everything.
 const plain=room({...READING,meaningReady:false,ahead:{kinds:[kind('reading',0),kind('recognition',40*MIN),kind('vectors',null,true,false)]}});plain.ring();
 assert.deepEqual([plain.says().line,plain.says().rows],['Everything is read in about 40 min.',['Documents: ready','Scans: in about 40 min']]);
});
test('while it stands open its numbers change, its buttons stay the same ones, and it goes when nothing waits any more',()=>{
 const r=room(READING);r.ring();const pause=r.box().querySelector('.waitActs').querySelectorAll('button')[0];focused=pause;
 r.tell({ahead:{kinds:[kind('reading',0),kind('recognition',10*MIN),kind('vectors',20*MIN)]}});
 assert.equal(r.says().rows[1],'Scans: in about 10 min');assert.equal(r.box().querySelector('.waitActs').querySelectorAll('button')[0]===pause,true);assert.ok(focused===pause);
 r.tell({busy:false,run:null,chain:null,files:{listed:2000,waiting:{reading:0,recognition:0,vectors:0}},ahead:{kinds:[]}});
 assert.equal(r.box(),null);assert.equal(r.els.ring.hidden,true);assert.ok(focused===r.input,'the keyboard goes to the search');
});
test('paused and on the battery it says why nothing goes on, gives no time to the kinds, and lets reading go on',()=>{
 const p=room({...READING,busy:false,run:null,chain:null,work:'paused'});p.ring();
 assert.deepEqual(p.says(),{title:'Reading is paused',line:'New files can’t be found until it goes on.',tip:'',rows:['Documents: ready','Scans: later','Search by meaning: later'],acts:['Resume','Settings']});
 p.press('Resume');assert.deepEqual(p.of('apply').at(-1).changes,[{op:'work',state:'on'}]);
 const b=room({...READING,busy:false,run:null,chain:'mains'});assert.equal(b.els.ring.textContent,'Waits for power');assert.equal(tipOf(b.els.ring),'Plug in to go on reading\nYou can search already');b.ring();
 assert.deepEqual([b.says().title,b.says().line,b.says().rows[1],b.says().acts],['Plug in to go on reading','After that it takes about 50 min. You can search meanwhile.','Scans: later',['Go on with the battery','Settings']]);
 b.press('Go on with the battery');assert.deepEqual(b.sent.at(-1),{kind:'battery'});
});
test('no time is told before it is known, nor while everything is read again, and then nothing here throws that away',()=>{
 const r=room({...READING,ahead:{kinds:[kind('reading',0),kind('recognition'),kind('vectors')]}});r.ring();
 assert.equal(r.says().line,'How long the rest takes shows in a few minutes.');assert.deepEqual(r.says().rows.slice(1),['Scans: now','Search by meaning: later']);
 for(const more of [{rebuilding:true},{canContinueRebuild:true}]){const a=room({...READING,...more});a.ring();assert.deepEqual(a.says().acts,['Settings'],JSON.stringify(more))}
 const a=room({...READING,rebuilding:true});a.ring();assert.equal(a.says().line,'Everything is read again. Until then the search finds what was read before.');assert.deepEqual(a.says().rows,[]);
 assert.equal(a.run('Progress.all(Progress.kinds(status))'),null);assert.equal(tipOf(a.els.ring).split('\n')[0],'Everything is read again. Until then the search finds what was read before');
});
test('only the kinds a person has are named, and none is called ready while many files are still to be read',()=>{
 const with_=(reading,work)=>({busy:true,run:{work},files:{listed:2000,waiting:{reading,recognition:0}},ahead:{kinds:[kind('reading',5*MIN),kind('recognition',null,false)]}});
 const r=room(with_(900,'reading'));r.ring();assert.deepEqual(r.says().rows,['Documents: in about 5 min','Scans: later'],'there may be scans among them');
 r.tell(with_(3,'reading'));assert.equal(r.says().rows[1],'Scans: ready');
 r.tell({ahead:{kinds:[]}});assert.equal(r.says().rows.length,1,'no scans: no word of them');
});
test('a folder of texts after everything was read: the time told is of what is known to be left, not of what may still come',()=>{
 const r=room({busy:true,run:{work:'reading'},files:{listed:9000,waiting:{reading:3364,recognition:0}},ahead:{kinds:[kind('reading',4*MIN),kind('recognition',null,false)]}});r.ring();
 assert.deepEqual([r.says().line,r.says().rows[0]],['Everything is read in a few minutes.','Documents: in a few minutes']);
});
test('a check that has nothing left to read promises no time',()=>{
 const r=room({busy:true,run:{work:'reading'},files:{listed:9000,waiting:{reading:0,recognition:0}},ahead:{kinds:[kind('reading',null,false)]}});r.ring();
 assert.ok(!/few minutes/.test(r.says()?.line||'')&&!/few minutes/.test(tipOf(r.els.ring)),tipOf(r.els.ring));
});
test('recordings and pictures wait until the run has done them, though they are only counted at its end',()=>{
 const r=room({...READING,ahead:{kinds:[kind('reading',0),kind('recognition',40*MIN),kind('looks',45*MIN),kind('listening')]}});r.ring();
 assert.deepEqual(r.says().rows.slice(-2),['Pictures: in about 50 min','Recordings: later']);
 // Done just now, though the count of the last check says that 25 wait.
 r.tell({files:{listed:2000,waiting:{reading:0,recognition:400,vectors:30,looks:25,sounds:5}},ahead:{kinds:[kind('reading',0),kind('recognition',40*MIN),kind('looks',null,false),kind('listening',5*MIN)]}});
 assert.deepEqual(r.says().rows.slice(-2),['Pictures: ready','Recordings: in about 5 min']);
 r.tell({busy:false,run:null,ahead:{kinds:[kind('reading',0),kind('looks',null,false)]}});assert.equal(r.says().rows.at(-2),'Pictures: later','a new one was counted since');
 r.tell({busy:false,run:null,files:{listed:2000,waiting:{reading:0,recognition:0}},ahead:{kinds:[kind('reading',0),kind('looks')]}});assert.equal(r.says().rows.at(-1),'Pictures: later','the run was ended before it counted them');
});
test('a kind whose program failed is read later: it asks for no download and is promised no time',()=>{
 const state=(able,stopped)=>({busy:true,run:{work:'walking'},files:{listed:2000,waiting:{reading:0,recognition:0,sounds:5}},ahead:{kinds:[kind('reading',0),kind('listening',null,true,able,stopped)]}});
 const r=room(state(true,true));r.ring();
 assert.equal(r.says().rows.at(-1),'Recordings: later');assert.ok(!/few minutes/.test(r.says().line),r.says().line);
 r.tell(state(true,false));assert.match(r.says().line,/shows in a few minutes/);
 r.tell(state(false,false));assert.equal(r.says().rows.at(-1),'Recordings: needs a download');
 for(const [able,stopped,line] of [[true,true,''],[false,false,''],[true,false,'Everything is read in about 30 min.']]){
  r.tell({meaningReady:true,ahead:{kinds:[kind('reading',0),kind('vectors',30*MIN),kind('listening',able&&!stopped?20*MIN:null,true,able,stopped)]}});assert.equal(r.says().line,line);
 }
});
test('scans that need a download or a reader say so in it, with the way there',()=>{
 const g=room({...READING,languages:['eng','deu'],languageWait:{pages:400,missing:['deu']}});
 g.window.letter({kind:'models',items:[{name:'deu',purpose:'Read German text with Tesseract.',size:1500000,state:'missing'},{name:'eng',purpose:'Read English text with Tesseract.',state:'usable'}]});g.tell({});g.ring();
 assert.equal(g.says().line,'400 scans and photos read as English until German is added.');assert.equal(g.says().rows[1],'Scans: needs a download');
 const r=room({...READING,busy:false,run:null,chain:null,readerWait:{pages:400,windows:false,install:null}});r.ring();
 assert.deepEqual([r.says().title,r.says().acts],['400 scans and photos can’t be read yet',['Set up']]);
});
test('the times are as rough as they are known, and change only when they are clearly others',()=>{
 const r=room(),within=time=>r.run(`Progress.words(${time}).words`);
 assert.deepEqual([120,8*MIN,22*MIN,44*MIN,62*MIN,1.5*HOUR,2.2*HOUR,8*HOUR,30*HOUR].map(within),['a few minutes','about 10 min','about 20 min','about 40 min','about an hour','about 1½ hours','about 2 hours','several hours','more than a day']);
 const told=time=>{r.tell({...READING,run:{work:'vectors'},ahead:{kinds:[kind('reading',0),kind('vectors',time)]},files:{listed:2000,waiting:{reading:0,recognition:0,vectors:30}}});return r.run('Progress.all(Progress.kinds(status)).words')};
 assert.deepEqual([26*MIN,28*MIN,26*MIN,28*MIN,20*MIN].map(told),['about 25 min','about 25 min','about 25 min','about 25 min','about 20 min']);
});
const LOAD={name:'eng',bytes:30*KIB*KIB,size:120*KIB*KIB,left:8*MIN,stops:true};
test('a download stands in the ring’s pop-up before what it is for, and can be stopped where it began',()=>{
 const r=room({...READING,download:LOAD});r.ring();
 const rows=r.says().rows;assert.deepEqual(rows,['Documents: ready','Download for scans: in about 10 min','Scans: after its download','Search by meaning: in about 50 min']);
 r.tell({download:{...LOAD,left:null}});assert.match(r.says().rows[1],/: 3[12] of 126 MB$/);r.ring();
 const s=room({download:LOAD}),b=s.run("window.loads=Waiting.load('eng');window.loads.set(.25,'30 of 120 MB');window.loads");s.els.panel.append(b);assert.equal(b.textContent,'30 of 120 MB');
 b.click();assert.deepEqual(s.says(),{title:'Downloaded in about 10 min',line:'Then your scans are read with it.',tip:'',rows:[],acts:['Stop the download']});
 s.tell({download:{...LOAD,left:20}});assert.equal(s.says().title,'Downloaded in less than a minute');assert.equal(s.run('Progress.words(20).words'),'a few minutes','a reading is never known that well');
 s.press('Stop the download');assert.deepEqual(s.sent.at(-1),{kind:'stopModel'});
 s.tell({download:{...LOAD,bytes:null,left:null,stops:false}});assert.deepEqual([s.says().title,s.says().acts],['The download is being checked',[]],'nothing left to stop');
 s.tell({download:null});assert.equal(s.box(),null);
});
// A search that nothing fits.
const NONE={mode:'both',not_covered:{exact:true,waiting:0,recognition:{waiting:98,failed:0}}};
const lost=(more={})=>{const r=room({...READING,...more});r.ask('rent');r.answer([{...r.row('/h/a.pdf'),less:true}],{nowhere:['rent'],less:1,content:NONE});return r};
const gap=r=>r.els.searchedInstead.querySelector('button');
const over={busy:false,run:null,chain:null,files:{listed:2000,waiting:{reading:0,recognition:0}},ahead:{kinds:[]}};
const commit=n=>({index:{found:'ok',commit:n,number:1}});
test('a search that nothing fits can ask again by itself: what is not read opens it, it says when, and it can be taken back',()=>{
 const r=lost();assert.equal(gap(r).textContent,'98 pages of scans and photos aren’t read yet');gap(r).click();
 assert.deepEqual([r.says().title,r.says().line,r.says().acts],['It may be in a scan','They are ready in about 40 min.',['Search again when they are read']]);
 r.press('Search again when they are read');assert.equal(r.of('again').length,0,'nothing new is read yet');
 gap(r).click();if(!r.box())gap(r).click();assert.deepEqual([r.says().title,r.says().acts],['It will search again',['Don’t search again']]);
 r.press('Don’t search again');r.clock.now+=120e3;r.tell({...over,...commit(9)});assert.equal(r.of('again').length,0,'taken back');
 // Files and scans: no time while one of the two isn't known.
 const b=room({...READING,ahead:{kinds:[kind('reading'),kind('recognition',40*MIN)]}});b.ask('rent');b.answer([{...b.row('/h/a.pdf'),less:true}],{nowhere:['rent'],less:1,content:{mode:'both',not_covered:{exact:true,waiting:5,recognition:{waiting:98,failed:0}}}});
 gap(b).click();assert.equal(b.says().title,'It may be in a file not read yet');assert.doesNotMatch(b.says().line,/40 min/);
});
test('the page without results offers it too, and then says what will happen instead of what is missing',()=>{
 const r=room(READING);r.ask('rent');r.answer([],{nowhere:['rent'],content:NONE,names_searched:true,name_matches:0});
 const page=()=>r.els.results.textContent,act=words=>r.els.results.querySelectorAll('button').find(b=>b.textContent===words);
 assert.match(page(),/98 pages of scans and photos aren’t read yet/);act('Search again when they are read').click();
 assert.match(page(),/JustSearch tells you what it found, if this window stays open\./);assert.doesNotMatch(page(),/98 pages/);
 act('Don’t search again').click();assert.match(page(),/98 pages/);assert.ok(act('Search again when they are read'));
});
test('the page without results says when that is ready, as long as it stands there, and nothing where it isn’t known',()=>{
 const r=room(READING);r.ask('rent');r.answer([],{nowhere:['rent'],content:NONE,names_searched:true,name_matches:0});
 const page=()=>r.els.results.textContent;assert.match(page(),/They are ready in about 40 min\./);
 r.tell({ahead:{kinds:[kind('reading',0),kind('recognition',10*MIN),kind('vectors',20*MIN)]}});assert.match(page(),/They are ready in about 10 min\./);
 r.run('var laid=0;const later=Layout.later;Layout.later=()=>{laid++;later()}');
 r.tell({ahead:{kinds:[kind('reading',0),kind('recognition')]}});assert.doesNotMatch(page(),/They are ready/);assert.equal(r.run('laid'),1,'the page is as high as what stands on it');
 r.tell({});assert.equal(r.run('laid'),1);
});
test('the page without results and the pop-up above a list say the same, whatever keeps it from being read',()=>{
 const still={busy:false,run:null,chain:null};
 for(const [more,line] of [[{},'They are ready in about 40 min.'],[{...still,work:'paused'},'They wait while reading is paused.'],[{...still,chain:'mains'},'They wait until the computer is plugged in.']]){
  const r=room({...READING,...more});r.ask('rent');r.answer([],{nowhere:['rent'],content:NONE,names_searched:true,name_matches:0});
  assert.ok(r.els.results.textContent.includes(line),line);
  const up=lost(more);gap(up).click();assert.equal(up.says().line,line);
 }
 // Nothing here can read them: asking again would never find more.
 const r=room({...READING,...still,readerWait:{pages:400,windows:false,install:null}});r.ask('rent');r.answer([],{nowhere:['rent'],content:NONE,names_searched:true,name_matches:0});
 const acts=r.els.results.querySelectorAll('button').map(b=>b.textContent);assert.ok(!acts.includes('Search again when they are read')&&acts.filter(a=>a==='Set up').length<2&&!(acts[0]==='Set up'),acts.join());
});
test('the settings say the same rows as the pop-up, for as long as something waits',()=>{
 const r=room({...READING,download:LOAD}),read=ul=>ul.querySelectorAll('li').map(li=>li.querySelector('span').textContent+': '+li.querySelector('em').textContent);
 r.ring();const {rows}=r.says();r.press('Settings');const ul=r.els.panel.querySelector('.waitRows');
 assert.deepEqual(read(ul),rows);assert.ok(rows.length>2);assert.equal(ul.hidden,false);
 r.tell({...over,download:null,files:{listed:2000,waiting:{reading:0,recognition:0}},ahead:{kinds:[kind('reading',0),kind('recognition',0)]}});assert.equal(ul.hidden,true);assert.deepEqual(read(ul),[]);
});
test('a press that closes a pop-up over the results opens no result',()=>{
 const r=lost(),cell=r.run('list').mounted.get(0),press=used=>{const e={target:cell,button:0,pointerType:'mouse',clientX:1,clientY:1,preventDefault(){},stopPropagation(){}};if(used)r.run('Float').use(e);for(const f of cell.handlers.pointerdown)f(e);for(const f of cell.handlers.click)f({target:cell,detail:1})};
 r.run('var opened=0;Opened.toggle=()=>{opened++}');press(true);assert.equal(r.run('opened'),0);press(false);assert.equal(r.run('opened'),1);
});
const wishing=more=>{const r=lost(more);gap(r).click();r.press('Search again when they are read');return r};
test('it asks quietly once something new was read, at most once a minute, and says what it found without touching the search in use',()=>{
 const r=wishing(),asks=()=>r.of('again');r.clock.now+=70e3;r.tell({});assert.equal(asks().length,0,'nothing new');
 r.tell(commit(4));assert.equal(asks().length,1);const m=asks()[0];assert.equal(m.job.question,'rent');assert.ok('clues' in m.job&&m.job.clues!==null);
 r.window.letter({kind:'again',id:m.id,found:false,lost:1,name:null,at:'b'});r.clock.now+=20e3;r.tell(commit(5));assert.equal(asks().length,1,'not again within the minute');
 r.clock.now+=60e3;r.tell({});assert.equal(asks().length,2);
 // Meanwhile another search is in use.
 r.ask('other');r.answer([r.row('/h/Other.pdf')]);const before=r.sent.length;
 r.window.letter({kind:'again',id:asks()[1].id,found:true,lost:0,name:'Lease 2019.pdf',at:'c'});
 assert.match(r.news(),/^“rent” was found in Lease 2019\.pdf/);assert.equal(r.input.value,'other');assert.equal(r.sent.length,before);
 r.clock.now+=70e3;r.tell({...over,...commit(8)});assert.equal(asks().length,2,'found: said once');
 r.els.spaceUndo.querySelectorAll('button').find(b=>b.textContent==='Show').click();assert.equal(r.input.value,'rent');
});
test('a search of which one word was in no file goes on asking until that word is read, though other files fit it',()=>{
 const r=room(READING);r.ask('rent finch');r.answer([r.row('/h/Rent.pdf')],{nowhere:['finch'],content:NONE});gap(r).click();r.press('Search again when they are read');
 r.tell({});assert.deepEqual(r.says().acts,['Don’t search again'],'still wished for');r.clock.now+=70e3;r.tell(commit(4));
 r.window.letter({kind:'again',id:r.of('again')[0].id,found:true,lost:1,name:'Rent.pdf',at:'b'});assert.equal(r.news(),'','no more than before');
 r.clock.now+=70e3;r.tell(commit(5));r.window.letter({kind:'again',id:r.of('again')[1].id,found:true,lost:0,name:'Finch.pdf',at:'c'});assert.match(r.news(),/was found in Finch\.pdf/);
});
test('when everything is read and still nothing fits it says that once; a search that failed is asked once more',()=>{
 const r=wishing(),asks=()=>r.of('again');r.clock.now+=70e3;r.tell({...over,...commit(4)});assert.equal(asks().length,1);
 r.window.letter({kind:'again',id:asks()[0].id,error:'no'});for(let n=0;n<5;n++)r.turn();assert.equal(asks().length,1,'not at once');r.tell({});assert.equal(r.news(),'');
 r.clock.now+=61e3;r.tell({});assert.equal(asks().length,2,'asked once more');r.window.letter({kind:'again',id:asks()[1].id,found:false,lost:1,name:null,at:'b'});
 const hears=waits=>({ahead:{kinds:[kind('listening',null,waits)]}});r.clock.now+=61e3;r.tell(hears(true));assert.equal(r.news(),'','recordings can still hold it');
 r.tell(hears(false));assert.match(r.news(),/^Everything is read\. Nothing new fits “rent”\./);assert.equal(asks().length,2);
 // Two of them: one after the other.
 const t=wishing();t.ask('lease');t.answer([{...t.row('/h/a.pdf'),less:true}],{nowhere:['lease'],less:1,content:NONE});gap(t).click();t.press('Search again when they are read');t.clock.now+=70e3;
 t.tell(commit(4));t.tell({});assert.equal(t.of('again').length,1);t.window.letter({kind:'again',id:t.of('again')[0].id,found:false,lost:1,name:null,at:'b'});t.tell({});assert.deepEqual(t.of('again').map(m=>m.job.question),['rent','lease']);
 // Found by the person first: nothing is asked any more.
 const f=wishing();f.ask('rent');f.answer([f.row('/h/Rent.pdf')]);f.tell({});f.clock.now+=70e3;f.tell({...over,...commit(4)});assert.equal(f.of('again').length,0);
});
test('it goes on by itself while everything stands still: no other status comes then',()=>{
 const asks=r=>r.of('again');
 // Read within the minute, and nothing moves after it.
 const r=wishing();r.clock.now+=70e3;r.tell(commit(4));r.window.letter({kind:'again',id:asks(r)[0].id,found:false,lost:1,name:null,at:'b'});
 r.clock.now+=20e3;r.tell(commit(5));r.turn();assert.equal(asks(r).length,1,'not again within the minute');r.clock.now+=41e3;r.turn();assert.equal(asks(r).length,2,'then by itself');
});
// A file that isn't read yet, among the results.
const listed=(more={},outcome=['waiting'])=>{const r=room({...READING,...more});r.ask('lease');r.answer([r.row('/h/Lease.pdf',{...unread(...outcome),found_by:'name',has_record:false}),r.row('/h/b.pdf')]);
 const sign=()=>r.run('list').mounted.get(0).querySelectorAll('.state').find(n=>n.dataset.waits);return {...r,sign,id:r.run('list.rows[0].file.identity')}};
test('a file not read yet says so in its row, when it is its turn, and can be read next',()=>{
 const r=listed({files:{listed:2000,waiting:{reading:60,recognition:400}},ahead:{kinds:[kind('reading',12*MIN),kind('recognition',40*MIN)]}});
 assert.equal(r.sign().textContent,'Not read yet');let through=0;
 for(const f of r.sign().handlers.click)f({target:r.sign(),stopPropagation(){through++},preventDefault(){}});assert.equal(through,1,'the row under it isn’t pressed');
 assert.deepEqual([r.says().title,r.says().line,r.says().acts],['Ready in about 10 min','You can open it already, only its words can’t be found yet.',['Read it next']]);
 r.press('Read it next');assert.deepEqual(r.sent.at(-1),{kind:'readNext',ticket:r.run('list.rows[0].ticket')});
 r.tell({next:[r.id]});assert.deepEqual([r.says().title,r.says().acts],['Being read',[]]);assert.equal(r.sign().textContent,'Being read');
 r.tell({run:{work:'walking',kind:'light'}});assert.equal(r.sign().textContent,'Being read','a text, also by a short run');
 r.tell({busy:false,run:null});assert.equal(r.sign().textContent,'Read next');assert.equal(r.says().title,'It is read next');
 const pages=listed({ahead:{kinds:[kind('reading',12*MIN),kind('recognition',40*MIN)]}},['no-text',{waiting:3,failed:0}]);
 if(pages.sign()){pages.sign().click();assert.equal(pages.says().title,'Ready in about 40 min','a scan waits for the turn of the scans')}else assert.fail('a scan with waiting pages has its sign');
 // A light run reads new texts. It looks at no page and hears nothing.
 const says=()=>[pages.sign().textContent,pages.says().title];pages.tell({next:[pages.id],run:{work:'walking',kind:'light'}});assert.deepEqual(says(),['Read next','It is read next']);
 pages.tell({run:{work:'recognition',kind:'full'}});assert.deepEqual(says(),['Being read','Being read']);
});
test('a recording nobody heard yet has the sign too, waits for the turn of the recordings, and a broken program is not asked',()=>{
 const shown=(...own)=>{const r=room({...READING,ahead:{kinds:[kind('reading',0),kind('listening',...own)]}});r.ask('talk');
  r.answer([r.row('/h/talk.m4a',{kind:'unread-kind',opening:{outcome:'unread-kind',unheard:true},found_by:'name',has_record:false})]);
  const sign=()=>r.run('list').mounted.get(0).querySelectorAll('.state').find(n=>n.dataset.waits);return {...r,sign};};
 const r=shown(25*MIN);assert.equal(r.sign().textContent,'Not read yet');r.sign().click();
 assert.deepEqual([r.says().title,r.says().acts],['Ready in about 25 min',['Read it next']]);r.press('Read it next');assert.equal(r.sent.at(-1).kind,'readNext');
 const under=shown(25*MIN);under.run('Opened').open(0);const acts=()=>under.run('list.opened').panel.querySelectorAll('button').map(b=>b.textContent);
 assert.ok(acts().includes('Read it next'));under.tell({next:[under.run('list.rows[0].file.identity')]});under.run('Move').finish();assert.ok(!acts().includes('Read it next'),String(acts()));
 const failed=shown(null,true,true,true);failed.sign().click();assert.deepEqual([failed.says().title,failed.says().acts],['Not read yet',[]]);
 assert.equal(shown(null,true,false).sign(),undefined,'without the speech model it is found by name only, and nothing waits');
 assert.equal(shown(null,false,true,true).sign(),undefined,'one that nothing here decodes waits for nothing');
 assert.equal(shown(null,true,false,true).sign(),undefined,'nor once the model was taken away after a failure');
 // While everything is read again both stay as they are.
 const again=shown(25*MIN);again.tell({rebuilding:true});assert.equal(again.sign()?.textContent,'Not read yet');again.sign().click();assert.deepEqual(again.says().acts,['Read it next']);
 const lost=shown(null,true,true,true);lost.tell({rebuilding:true});lost.sign().click();assert.deepEqual(lost.says().acts,[]);
});
test('the sign of the open row is reached with the keyboard, and no other one',()=>{
 const r=listed();assert.equal(r.sign().tabIndex,-1);
 r.run('Opened').open(0);r.clock.now+=1e3;r.run('Opened').waiting()&&r.run('clearTimeout')(0);
 assert.equal(r.run('list').opened?.index,0,'open');assert.equal(r.sign().tabIndex,0);
 r.run('Opened').close(true);assert.equal(r.sign().tabIndex,-1);
});
test('a row that was read meanwhile stays the chosen one, though its version is another now',()=>{
 const r=listed();r.run('list').handled=true;r.run('list').index=0;r.run('ask(true)');
 const row=r.row('/h/Lease.pdf',{found_by:'words'});row.file={...row.file,identity:r.id,version:'read'};
 r.answer([r.row('/h/b.pdf'),row]);
 assert.equal(r.run('list.index'),1);assert.ok(!/previous selection/.test(r.els.message.textContent||''),r.els.message.textContent);
});
test('no German sentence ends with a time: its short word has a full stop of its own',()=>{
 let de=require('node:fs').readFileSync(require('node:path').join(__dirname,'../language/de.js'),'utf8');const p=plants[process.env.JSR_LETTER_PLANT];if(p?.[2]==='language/de.js')de=de.replace(p[0],p[1]);
 assert.deepEqual(de.match(/^.*\{(?:time|within)\}\.',?$/gmu),null);
});
test('once it was read the list with it is asked anew, but never under a search being typed, and its pop-up follows the row',()=>{
 const r=listed();r.sign().click();r.tell({next:[r.id]});
 // The list is drawn anew: another sign for the same file.
 const old=r.sign();r.run('list').mounted.get(0).replaceChildren(r.run('Waiting').sign(r.run('list.rows[0]')));old.gone=true;r.tell({});
 assert.ok(r.box(),'it still stands');assert.equal(r.sign().attrs['aria-expanded'],'true');
 const was=r.run('list.id');r.tell({next:[]});assert.ok(r.run('list.id')>was,'asked anew');
 const t=listed();t.tell({next:[t.id]});t.input.value='lease of';const typed=t.run('list.id');t.tell({next:[]});assert.equal(t.run('list.id'),typed);
});
