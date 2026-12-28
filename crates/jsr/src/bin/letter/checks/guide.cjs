// The Space "How it works": when it opens, what is searched there, that it stays apart from the person's own files, and
// that its pages say what the window says. Owner: guide. TZ=Europe/Berlin node --test crates/jsr/src/bin/letter/checks/guide.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path');
const {createHash}=require('node:crypto'),shipped=require('./shipped.cjs');
// Fault injection mutates the test copy in memory, never the shipped asset: before, after, and the file.
const plants={
 'guide-start-page-flashes':["const waits=()=>told.making||","const waits=()=>",'look/guide.js'],
 'guide-back-to-nothing':["Steps.note(laid==='first')","Steps.note()",'look/space.js'],
 'guide-searches-everything':["const searched=()=>Guide.here()?","const searched=()=>Guide.here()&&Guide.ground().scope!=='guide-scope'?",'look/guide.js'],
 'guide-words-taken-along':["input.value=along;along='';","along='';",'look/guide.js'],
 'guide-takes-own-cards':["&&!Guide.apart(s.id,S.current)","",'look/space.js'],
 'guide-keeps-the-open-file':["if(apart&&S.passing){","if(false){",'look/space.js'],
 'guide-place-taken-twice':["at&&Surface.bare(at)?","at?",'look/guide.js'],
 'guide-started-over-too-soon':["const restart=()=>lay('again');","const restart=()=>{lay('again');Notice.offer('Started over',[['Undo',()=>{}]],{ms:0,field(){}})};",'look/guide.js'],
 'guide-stays-broken':["Space.choose(told.space);lay()}","Space.choose(told.space);else lay()}",'look/guide.js'],
 'guide-undo-out-of-sight':['</section>\n<p id="spaceUndo" hidden></p>','<p id="spaceUndo" hidden></p></section>','index.html'],
 'guide-dead-end':["status?.folders.length?[button(t('Search your own files')","false?[button(t('Search your own files')",'look/empty.js'],
 'guide-german-asks-the-english-one':["told.scopes[S.guide||'en']","told.scope",'look/guide.js'],
 'guide-goes-on-asking-the-other':["(!now||asked===scope())","true",'look/guide.js'],
 'guide-folders-button-stays':["||status.folders.length>0}","}",'look/guide.js'],
};
const {scene,text:shown}=require('./scene.cjs')(plants);
const G=2147483648,spots={'2 Keep a file.pdf':{x:325,y:0,w:300,h:216},'.jpg':{x:974,y:0,w:300,h:216},passage:{x:325,y:220,w:300,h:216}};
const guide=(more={})=>({kind:'guide',space:G,scope:'guide-scope',making:false,spots,...more}),making=guide({scope:null,making:true});
const card=(n,name,space,x=0,more={})=>({handle:'s:'+n,identity:'c'+n,name,parent:'/g',full:'/g/'+name,canOpen:true,type:'pdf',state:'same',space,spot:{x,y:0,w:300,h:196},view:null,...more});
const LESSONS=[card(1,'1 Find a file.pdf',G),card(3,'3 Find a photo.pdf',G,649)];
const spaces=(current,files=LESSONS,more={})=>({kind:'spaces',current,trouble:null,files,spaces:[{id:1,name:'Home'},{id:G,name:'How it works'},{id:7,name:'Taxes'}],...more});
const none={folders:[],index:{found:'none'}};
const actions=s=>s.sent.filter(m=>m.kind==='space').map(m=>m.action);
// A person's window that already has folders, in the Space named.
const at=(current,more)=>{const s=scene({before:[guide(),spaces(current,more)]});return s};
const press=(s,name)=>s.run('document').body.all().concat(Object.values(s.els).flatMap(n=>[n,...n.all()])).find(n=>n.name==='button'&&n.textContent===name).click();

test('the first start shows neither the start page nor an empty ground, but the guide as soon as it stands, and no step before it',()=>{
 const s=scene({before:[making,spaces(1,[],{spaces:[{id:1,name:''}]})],told:none});
 s.els.work.hidden=true;s.els.launch.hidden=false;assert.equal(s.els['launch-title'].textContent,'','nothing to choose meanwhile');
 s.window.letter(spaces(G));s.window.letter(guide());
 assert.equal(s.els.launch.hidden,true);assert.equal(s.els.work.hidden,false);
 assert.equal(s.run('Guide.here()'),true);assert.equal(s.run('Steps.can().back'),false);
});
test('without a guide the first start is as it was: the page to choose where to search',()=>{
 const s=scene({before:[making,spaces(1,[],{spaces:[{id:1,name:''}]})],told:none});s.window.letter(guide({scope:null}));
 assert.equal(s.els.launch.hidden,false);assert.match(s.els['launch-title'].textContent,/Choose where to search/);assert.equal(s.run('Guide.here()'),false);
});
test('in the guide only its files are searched, elsewhere only the person’s, and no words go along',()=>{
 const s=at(G);s.ask('umbrella');assert.equal(s.sent.findLast(m=>m.kind==='search').job.scope,'guide-scope');assert.equal(s.input.placeholder,'Search the examples');
 s.run('Space.choose(1)');assert.equal(s.input.value,'');assert.equal(s.input.placeholder,'Search your files');
 s.ask('umbrella');assert.equal(s.sent.findLast(m=>m.kind==='search').job.scope,'s');
});
test('no card can be moved into the guide or out of it',()=>{
 for(const [from,to] of [[1,['Taxes']],[G,[]]]){
  const s=at(from,[...LESSONS,card(9,'Own.pdf',1)]);s.run("globalThis.offered=null;Menu.open=(a,items)=>{offered=items.map(i=>i[0])}");
  s.run("Space.elsewhere(['s:"+(from===1?9:1)+"'],document.createElement('i'))");assert.deepEqual([...s.run('offered')||[]].filter(n=>['Home','How it works','Taxes'].includes(n)),to);
 }
});
test('a file that is open and not kept stays behind when the person goes into the guide or out of it',()=>{
 const s=at(1),wish={ticket:'t',identity:'i-x',at:null,words:[]};s.run('Space').show(wish);
 const id=actions(s).findLast(a=>a.op==='show').id;s.window.letter({kind:'space',id,file:{...card(20,'Own.pdf',null),spot:null}});
 assert.equal(s.run("Shelf.S.shown.length"),1);s.run('Space.choose(7)');assert.equal(s.run("Shelf.S.shown.length"),1,'between own Spaces it stays at hand');
 s.run('Space.choose('+G+')');assert.equal(s.run("Shelf.S.shown.length"),0);
});
test('what is found in an exercise gets the empty place beside it, and never one that is taken',()=>{
 const s=at(G),spot=f=>JSON.parse(s.run('JSON.stringify(Guide.spot('+JSON.stringify(f)+'))'));
 s.run('Surface.bare=b=>b.x!==974');
 assert.deepEqual(spot({name:'2 Keep a file.pdf'}),spots['2 Keep a file.pdf']);assert.deepEqual(spot({name:'4 Keep a passage.pdf',excerpt:true}),spots.passage);
 assert.equal(spot({name:'IMG_5201.jpg'}),null,'taken');assert.equal(spot({name:'Switch Spaces.pdf'}),null);
 s.run('Space.choose(1)');assert.equal(spot({name:'2 Keep a file.pdf'}),null,'outside of it nothing has a place of its own');
});
test('“Started over” is said once it is true, and what is brought back ends the word that it was removed',()=>{
 const s=at(G),said=()=>s.run("globalThis.offers??=[];offers.join('|')");s.run("globalThis.offers=[];const was=Notice.offer;Notice.offer=(t,...r)=>{offers.push(t)};globalThis.shut=0;Notice.close=()=>{shut++}");
 s.run('Guide.restart()');assert.equal(s.sent.filter(m=>m.kind==='guide').length,1);assert.equal(said(),'');
 s.window.letter(spaces(G,LESSONS,{undo:true}));assert.equal(said(),'Started over');
 s.window.letter(spaces(1,[],{spaces:[{id:1,name:'Home'}]}));s.run('Guide.open()');assert.equal(s.sent.filter(m=>m.kind==='guide').length,2);
 const shut=s.run('shut');s.window.letter(spaces(G));assert.equal(s.run('shut'),shut+1);assert.equal(s.run('Guide.here()'),true);
});
test('a guide whose files are missing is made when it is asked for, and only starting over lays its cards out anew',()=>{
 const s=scene({before:[guide({scope:null}),spaces(1)]}),asked=()=>s.sent.filter(m=>m.kind==='guide').map(m=>m.anew);
 s.run('Guide.open()');assert.equal(s.run('Shelf.S.current'),G);assert.deepEqual([...asked()],[false]);
 assert.equal(s.run('Guide.here()'),false);assert.equal(s.run('Guide.stands()'),true);
 s.window.letter(guide());assert.equal(s.run('Guide.here()'),true);s.run('Guide.restart()');assert.deepEqual([...asked()],[false,true]);
 s.run('Space.choose(1);Guide.open()');assert.deepEqual([...asked()],[false,true,false],'its files can be gone since: the native side looks');assert.equal(s.run('Shelf.S.current'),G);
});
test('who has folders and finds nothing in the guide goes on to their own files with the same words',()=>{
 const s=at(G);s.ask('tax return');
 s.run("list.error='';missing()");press(s,'Search your own files');
 assert.equal(s.run('Guide.here()'),false);assert.equal(s.input.value,'tax return');assert.equal(s.run('searched().scope'),'s');
});
test('removed before any folder is chosen, the guide can be brought back from the page that is there then',()=>{
 const s=scene({before:[guide(),spaces(G,LESSONS,{undo:true})],told:none});s.run("globalThis.pick=null;Menu.open=(a,items)=>{pick=n=>items.filter(Boolean).find(i=>i[0].startsWith(n))[1]()}");
 press(s,'How it works');s.run("pick('Remove How it works');pick('Remove it with')");
 assert.equal(s.els.work.hidden,true);assert.equal(s.els.spaceUndo.hidden,false);assert.match(s.els.spaceUndo.textContent,/How it works removed/);
 const page=shown('index.html'),work=page.indexOf('<section id="work"'),end=page.indexOf('<section id="panel"'),part=page.slice(work,end),at=part.indexOf('id="spaceUndo"');
 assert.ok(at>0&&part.slice(0,at).split('<section').length===part.slice(0,at).split('</section>').length,'it stands outside of what the start page hides');
 press(s,'Undo');assert.equal(actions(s).at(-1).op,'undo');
});
test('“Choose your folders” is there until there are some, and leads to the page to choose them and back',()=>{
 const s=scene({before:[guide(),spaces(G)],told:none});assert.equal(s.els.guideOn.hidden,false);
 s.els.guideOn.onclick();assert.equal(s.els.launch.hidden,false);assert.match(s.els['launch-title'].textContent,/Choose where to search/);assert.equal(s.els.guideOn.hidden,true);
 press(s,'How it works');assert.equal(s.run('Guide.here()'),true);assert.equal(s.els.launch.hidden,true);
 assert.equal(at(G).els.guideOn.hidden,true,'with folders it has nothing left to do');
});

test('a guide in German is searched in its own files, also when a step back brings the other one, and its places are its own',()=>{
 const both={scopes:{en:'english-scope',de:'german-scope'},spots:{...spots,'2 Datei behalten.pdf':spots['2 Keep a file.pdf']}},s=scene({before:[guide(both),spaces(G,LESSONS,{guide:'de'})]});
 const last=()=>s.sent.findLast(m=>m.kind==='search').job.scope;s.ask('regenschirm');assert.equal(last(),'german-scope');
 s.run('Surface.bare=()=>true');assert.equal(s.run("Guide.spot({name:'2 Datei behalten.pdf'}).x"),325);
 s.run("input.value=''");s.window.letter(spaces(G));s.ask('umbrella');assert.equal(last(),'english-scope');
 // One of which only the German is there: it is no reason to show the start page.
 const only=scene({before:[guide({scope:'german-scope',scopes:{en:null,de:'german-scope'}}),spaces(G,LESSONS,{guide:'de'})],told:none});assert.equal(only.run('Guide.here()'),true);assert.equal(only.els.launch.hidden,true);
});

// ---- what the pages say, in each language there is a guide in
const home=path.join(__dirname,'../../../../guide'),PHOTOS=require(path.join(home,'pages.js')).PHOTOS;
const words=html=>html.replace(/<svg[\s\S]*?<\/svg>/g,'').replace(/<[^>]+>/g,' ').replace(/\s+/g,' ');
const source=shipped.scripts.map(shipped.read).join('\n')+shipped.read('index.html');
const german=require('node:vm').runInNewContext(shipped.read('language/de.js')+';LANGUAGE').words;
const GUIDES=[
 {made:['pages.js'],files:'files',in:w=>w,word:/umbrella/i,day:/14|march/i,found:'2 Keep a file.pdf',switches:'What the switches do.pdf',adds:'What Settings can add.pdf'},
 {made:['pages.js','pages.de.js'],files:'files/de',in:w=>german[w],word:/regenschirm/i,day:/14|märz/i,found:'2 Datei behalten.pdf',switches:'Was die Schalter bewirken.pdf',adds:'Was Downloads bringen.pdf'},
].map(g=>({...g,at:path.join(home,g.files),PAGES:require(path.join(home,g.made.at(-1))).PAGES}));
for(const g of GUIDES)g.said=g.PAGES.map(f=>words(f.html)).join(' ');
test('every button and switch the pages name is one of the window, and each download has the size it has there',()=>{
 // Each stands in the window, and there it is called as here.
 const own=(en,at)=>{assert.ok(source.includes(at||"t('"+en+"')")||source.includes('>'+en+'<'),en)};
 for(const {PAGES,said,switches,adds,in:to} of GUIDES){
 const buttons=PAGES.flatMap(f=>Array.from(f.html.matchAll(/class="btn">(?:<svg[\s\S]*?<\/svg>)?([^<]+)</g),m=>m[1].trim()));
 assert.deepEqual([...new Set(buttons)].sort(),['Copy','How it works','Keep','Keep passage','New Space','Remove'].map(b=>{own(b);return to(b)+(b==='How it works'?' ⌄':'')}).sort());
 const rows=Array.from(PAGES.find(f=>f.name===switches).html.matchAll(/<tr><td>([^<]+)</g),m=>m[1]);
 const ROWS=['Read new files','Also when JustSearch is closed','Read faster','Pictures of pages in the results','Open from anywhere'];assert.deepEqual(rows,ROWS.map(to));
 for(const r of ROWS)assert.ok(new RegExp("(?:(?:switchRow|own)\\([^)]*|name=)t\\('"+r+"'").test(source),r);
 const sizes=new Set(JSON.parse(fs.readFileSync(path.join(__dirname,'../../../../../api/src/personal/models/model-entries.json'),'utf8')).map(m=>Math.round(m.total_size/1e6)));
 for(const m of PAGES.find(f=>f.name===adds).html.matchAll(/<small>(\d+) MB</g))assert.ok(sizes.has(+m[1]),m[1]+' MB is no download: '+[...sizes]);
 for(const n of ['Text in scans','Search by meaning','What pictures show','Speech in recordings','AI assistants','Keys and help'])assert.ok(source.includes("'"+n+"'")&&said.includes(to(n)),n);
 }
});
test('a word that is to be searched for stands in no page but the one it finds',()=>{
 for(const {PAGES,said,word,day,found} of GUIDES){
  assert.deepEqual(PAGES.filter(f=>word.test(words(f.html))).map(f=>f.name),[found]);assert.ok(!day.test(said),'the day is drawn');
 }
 assert.equal(PHOTOS.filter(f=>f.day.startsWith('2026:03:14')).length,4);
});
test('the printed files are those of the pages, all of them go into the program, and the cards know what they show',()=>{
 const sha=(...f)=>{const h=createHash('sha256');for(const x of f)h.update(fs.readFileSync(x));return h.digest('hex')};
 const native=shipped.read('guide.rs'),api=fs.readFileSync(path.join(__dirname,'../../../../../api/src/personal/guide.rs'),'utf8'),listed=text=>Array.from(text.matchAll(/"([^"]+\.(?:pdf|jpg))"/g),m=>m[1]).sort();
 for(const {PAGES,made,at,files} of GUIDES){
  const own=files==='files',name=own?'ENGLISH':'GERMAN',pages=PAGES.map(f=>f.name),photos=PHOTOS.map(f=>f.name);
  assert.equal(fs.readFileSync(path.join(at,'made-of'),'utf8').trim(),sha(...[...made,'pages.css'].map(f=>path.join(home,f))),'print them anew: make.mjs');
  assert.deepEqual(fs.readdirSync(at).filter(f=>!['made-of','faces.json','de'].includes(f)).sort(),[...pages,...own?photos:[]].sort());
  const edition=native.match(new RegExp('const '+name+': Edition = [\\s\\S]*?\\n\\};'))[0],[whole,laying]=edition.split('groups:');assert.deepEqual(listed(whole),[...pages,...photos].sort());
  assert.deepEqual(listed(api.match(new RegExp('const '+(own?'FILES':'GERMAN')+'[^=]*=[\\s\\S]*?\\];'))[0]),[...pages,...own?photos:[]].sort());
  const faces=JSON.parse(fs.readFileSync(path.join(at,'faces.json'),'utf8')),laid=Array.from(laying.matchAll(/\("([^"]+\.pdf)", \d+,/g),m=>m[1]).sort();
  assert.deepEqual(Object.keys(faces).sort(),laid);assert.equal(laid.length,8);for(const n of laid)assert.equal(faces[n].print,sha(path.join(at,n)),n+': take the faces anew: faces.mjs');
 }
});
