// The actual shipped clue controller and its markup. No browser package or test dependency.
// TZ=Europe/Berlin node --test crates/jsr/src/bin/letter/checks/clues.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const p=n=>path.join(__dirname,'..',n),html=fs.readFileSync(p('index.html'),'utf8');
let js=fs.readFileSync(p('clues.js'),'utf8');
const {words:SAID}=require('./shipped.cjs');
// Fault injection here mutates the test copy in memory, never the shipped asset.
const plants={
 'clue-yesterday-is-today':['d.setDate(d.getDate()-1)','d.setDate(d.getDate())'],
 'filter-stays-on':['const kept=order.value;reset(false,kept);onChange()','onChange()'],
 'clue-tags-hidden':['summary.replaceChildren(...tags.map','summary.replaceChildren(...[].map'],
 'empty-dates-blamed':['day=c.start||c.end','day=c.when'],
 'filter-day-unexplained':["day?t('The filter goes","false?t('The filter goes"],
 'clue-clear-ignored':['()=>{reset();close(true)}','()=>{close(true)}'],
};
if(process.env.JSR_CLUE_PLANT){
 const [before,after]=plants[process.env.JSR_CLUE_PLANT]||[];
 assert.ok(before&&js.split(before).length===2,'known, unique control mutation');
 js=js.replace(before,after);
}
class Element {
 constructor(){this.value='';this.textContent='';this.hidden=false;this.attrs={};this.dataset={};this.handlers={};this.options=[];this.children=[];const on=new Set();this.classList={toggle(c,v=!on.has(c)){v?on.add(c):on.delete(c);return v},contains:c=>on.has(c)}}
 get selectedIndex(){return this.options.findIndex(o=>o.value===this.value)}
 get selectedOptions(){return this.options.filter(o=>o.value===this.value)}
 addEventListener(k,f){(this.handlers[k]??=[]).push(f)}
 emit(k,target=this){for(const f of this.handlers[k]||[])f({target,preventDefault(){},stopImmediatePropagation(){}})}
 setAttribute(k,v){this.attrs[k]=v}
 replaceChildren(...v){this.children=v;this.options=v}
 focus(){} contains(){return false}
}
function scene(){
 const els=Object.fromEntries(Array.from(html.matchAll(/\bid="([^"]+)"/g),m=>[m[1],new Element()]));
 for(const [,id,options] of html.matchAll(/<select id="([^"]+)">([\s\S]*?)<\/select>/g)){
  els[id].options=Array.from(options.matchAll(/<option value="([^"]*)">([^<]+)<\/option>/g),m=>({value:m[1],textContent:m[2]}));
 }
 const doc=new Element();doc.getElementById=id=>els[id];doc.createElement=()=>new Element();
 const c=vm.createContext({document:doc,$:id=>els[id],console,Date});
 vm.runInContext(SAID+js.replace("'use strict';",''),c);
 const applied=()=>JSON.parse(JSON.stringify(vm.runInContext('deskClues.applied()',c)));
 const change=(id,value)=>{els[id].value=value;els.clueDrawer.emit('change',els[id])};
 const matches=rows=>vm.runInContext('deskClues',c).matches(rows);
 return {els,applied,change,matches,run:t=>vm.runInContext(t,c)};
}
test('visible active chips reflect real independent choices and Clear all clears them',()=>{
 const {els,applied,change}=scene();
 change('clueKind','slides');change('clueWithout','draft');
 assert.deepEqual(els.clueTags.children.map(e=>e.textContent),['Presentations','Without “draft”']);
 assert.equal(applied().kind,'slides');assert.equal(applied().without,'draft');
 assert.ok(els.narrowSearch.classList.contains('on'),'the button in the field shows that something is set');
 els.clearClues.emit('click');assert.deepEqual(els.clueTags.children,[]);assert.ok(!els.narrowSearch.classList.contains('on'));assert.equal(applied().kind,null);assert.equal(applied().without,null);
});
test('what hides files is named with its way out, which keeps the order and searches again',()=>{
 const {els,applied,change,run}=scene(),named=()=>JSON.parse(run('JSON.stringify(deskClues.narrowed())'));let asked=0;run('deskClues').bind(()=>asked++);
 assert.equal(named(),null);change('clueOrder','newest');assert.equal(named(),null,'an order hides nothing');
 change('clueKind','slides');assert.deepEqual(named(),{title:'Nothing found in Presentations',out:'Search all types'});
 change('clueWithout','draft');assert.equal(named().out,'Search without the filters');change('clueKind','');assert.deepEqual(named(),{title:'Nothing found with this filter',out:'Search without the filter',why:''});
 change('clueWithout','');change('clueWhen','custom');assert.equal(named(),null,'dates not chosen yet leave nothing out');change('clueWithout','draft');change('clueFrom','2021-01-01');assert.match(named().why,/last changed, not by a date in it/);change('clueWithout','');assert.match(named().why,/last changed/);change('clueWhen','');change('clueWithout','draft');
 const before=asked;run('deskClues').widen();assert.deepEqual([asked-before,named(),applied().without,applied().newest],[1,null,null,true]);
 els.clueFolder.options=[{value:'',textContent:'All folders'},{value:'0',textContent:'/East/Books'}];change('clueFolder','0');assert.deepEqual(named(),{title:'Nothing found in Books',out:'Search all folders'});
});
test('a refused exclusion never swallows a valid kind or hides the reason on close',()=>{
 const {els,applied,change}=scene();
 change('clueWithout','draft-version');change('clueKind','slides');els.narrowSearch.emit('click');assert.equal(els.clueDrawer.hidden,true);
 assert.equal(applied().kind,'slides');assert.equal(applied().without,null);
 assert.deepEqual(els.clueTags.children.map(e=>e.textContent),['Presentations']);
 assert.equal(els.clueInvalid.hidden,false);assert.match(els.clueInvalid.textContent,/not applied/i);
 const before=html.slice(0,html.indexOf('id="clueInvalid"'));
 assert.ok(before.lastIndexOf('id="clueDrawer"')<before.lastIndexOf('</section>')||before.indexOf('id="clueDrawer"')<0,'closed drawer must not hide refusal');
});
test('range carries actual local midnights including the spring and autumn clock changes',()=>{
 assert.equal(Intl.DateTimeFormat().resolvedOptions().timeZone,'Europe/Berlin','run this check with TZ=Europe/Berlin');
 const {els,applied,change}=scene();
 for (const [a,b,start,before] of [
  ['2026-03-01','2026-05-31','2026-02-28T23:00:00Z','2026-05-31T22:00:00Z'],
  ['2026-03-29','2026-03-29','2026-03-28T23:00:00Z','2026-03-29T22:00:00Z'],
  ['2026-10-25','2026-10-25','2026-10-24T22:00:00Z','2026-10-25T23:00:00Z']]){
  change('clueWhen','custom');change('clueFrom',a);change('clueTo',b);
  assert.equal(applied().startSecond,Date.parse(start)/1000);
  assert.equal(applied().afterSecond,Date.parse(before)/1000);
  assert.ok(els.clueTags.children.some(e=>e.textContent.includes(a)));
 }
 assert.ok(!html.includes('From (UTC)')&&!html.includes('Through (UTC)'));
});
test('since yesterday begins at the midnight before the last one',()=>{
 const {els,applied,change}=scene();change('clueWhen','yesterday');const d=new Date();d.setHours(0,0,0,0);d.setDate(d.getDate()-1);
 assert.equal(applied().startSecond,d.getTime()/1000);assert.ok(applied().afterSecond>Date.now()/1000);assert.deepEqual(els.clueTags.children.map(e=>e.textContent),['Since yesterday']);
});
// Both label tests exercise the shipped wrapper as well as the actual label.
function loadResultLabels(source,c){
 c.TextEncoder=TextEncoder;c.theSearch=()=>({question:'',rows:[]});
 const words=source.match(/^const wordsShown = [^\n]+;$/m);
 assert.ok(words,'the actual effective question selector exists');
 const slice=(begin,end)=>{const a=source.indexOf(begin),b=source.indexOf(end,a+begin.length);assert.ok(a>=0&&b>a);return source.slice(a,b)};
 vm.runInContext([SAID,words[0],slice('const wordsIn=','// A day as people write it'),slice('function quotedCluePair(query)',"// Keep a saved file's last reading"),
  slice('function labelFor(row)','function quotedCluePair(query)')].join('\n'),c);
}
test('the first clue is the actual filename even when title or first line is different',()=>{
 const source=fs.readFileSync(p('look/item.js'),'utf8');
 // Exercise the data used by real options, the reader and held comparisons.
 const c=vm.createContext({compact:s=>String(s||'').trim(),evidence:r=>({best:r.lines?.at(-1)}),
  dayOf:()=>'',photoWords:()=>''});
 loadResultLabels(source,c);
 const row={file:{name:'003.pdf',parent:'/work/Lectures'},kind:'pdf',title:'Printed by the copier',
  lines:[{line:1,text:'A different first line'},{line:8,text:'One remembered fact'}],found_by:'text'};
 for(const title of ['Printed by the copier','', '003.pdf']){
  const label=c.labelFor({...row,title});
  assert.equal(label.topic,'003.pdf');assert.equal(label.lead,'One remembered fact');assert.equal(label.kind,'PDF');
  if(title==='Printed by the copier')assert.equal(label.detail,title);
 }
 const unread=c.labelFor({...row,file:{name:'missing.unknown',parent:'Archive'},title:'',kind:'unrecognized',lines:[],found_by:'name',has_record:false});
 assert.equal(unread.topic,'missing.unknown');assert.equal(unread.kind,'File');
 assert.match(unread.lead,/Its words were not read/);
});
test('a presentation excerpt names only a recorded whole-slide reason',()=>{
 const source=fs.readFileSync(p('look/item.js'),'utf8');
 const c=vm.createContext({compact:s=>String(s||'').trim(),evidence:r=>({best:r.lines[0],extra:'Slide 2'}),dayOf:()=>'',photoWords:()=>''});
 loadResultLabels(source,c);
 const hint=(kind,visibility,reason)=>c.labelFor({file:{name:'Return.pptx'},kind,found_by:'text',lines:[{line:3,text:'One line',sourceVisibility:visibility,slideExcerpt:reason}]}).phrase;
 assert.equal(hint('pptx','hidden','notes-or-comments'),'Slide 2, From notes or comments');
 assert.equal(hint('pptx','hidden','skipped-slide'),'Slide 2, From a skipped slide');
 assert.equal(hint('pptx','hidden',null),'Slide 2, From hidden text');
 assert.equal(hint('pptx','mixed','notes-or-comments'),'Slide 2, With hidden text');
 assert.equal(hint('odp','hidden','skipped-slide'),'Slide 2, From hidden text');
 assert.equal(hint('pptx',null,'notes-or-comments'),'Slide 2');
});
test('spoken filenames and excerpts preserve their punctuation without a second full stop',()=>{
 const source=fs.readFileSync(p('look/item.js'),'utf8'),start=source.indexOf('function spokenClues(');
 assert.ok(start>=0,'screen-reader label does not yet distinguish existing punctuation');
 const c=vm.createContext({});vm.runInContext(source.slice(start,source.indexOf('function labelFor(',start)),c);
 assert.equal(c.spokenClues(['worksheet.v1.pdf','PDF','A copper barometer hangs in the shed.','Weather library','/work/worksheet.v1.pdf']),
  'worksheet.v1.pdf. PDF. A copper barometer hangs in the shed. Weather library. /work/worksheet.v1.pdf');
 assert.equal(c.spokenClues(['notes..v2','Where next?','','Chapter 4']), 'notes..v2. Where next? Chapter 4');
});
test('Return gives the native subfolder choice a chance to replace the typed fragment',()=>{
 const {els,applied,change}=scene();
 els.clueFolder.options.push({value:'0',textContent:'/chosen'});
 change('clueFolder','0');
 els.clueSub.value='Blue';
 let blocked=false;
 const event={target:els.clueSub,key:'Enter',isComposing:false,preventDefault(){blocked=true}};
 for(const handle of els.clueDrawer.handlers.keydown||[])handle(event);
 assert.equal(blocked,false,'native completion must be able to accept its chosen option');
 // The browser commits the selected path, not a guess made by the application.
 els.clueSub.value='Projects/Blue';
 for(const handle of els.clueDrawer.handlers.keyup||[])handle(event);
 assert.equal(applied().folder,0);
 assert.equal(applied().subfolder,'Projects/Blue');
});
test('a completed literal stays exact, composition stays in place, and the separate word control still applies',()=>{
 const {els,applied,change}=scene();
 els.clueFolder.options.push({value:'0',textContent:'/chosen'});
 change('clueFolder','0');
 let blocked=0,done=0;els.narrowSearch.focus=()=>done++;
 const event=(el,composing=false)=>({target:el,key:'Enter',isComposing:composing,preventDefault(){blocked++}});
 els.clueSub.value='Blue';
 for(const handle of els.clueDrawer.handlers.keyup||[])handle(event(els.clueSub,true));
 assert.equal(done,0);assert.equal(applied().subfolder,null);
 for(const handle of els.clueDrawer.handlers.keydown||[])handle(event(els.clueSub));
 for(const handle of els.clueDrawer.handlers.keyup||[])handle(event(els.clueSub));
 assert.equal(applied().subfolder,'Blue');assert.equal(done,1);assert.equal(blocked,0);
 els.clueWithout.value='obsolete';
 for(const handle of els.clueDrawer.handlers.keydown||[])handle(event(els.clueWithout));
 assert.equal(applied().without,'obsolete');assert.equal(applied().subfolder,'Blue');assert.equal(done,2);assert.equal(blocked,1);
});
test('a composing Return is not a folder submission when composition finishes before keyup',()=>{
 const {els,applied,change}=scene();
 els.clueFolder.options.push({value:'0',textContent:'/chosen'});change('clueFolder','0');
 els.clueSub.value='Blue';let done=0;els.narrowSearch.focus=()=>done++;
 const event={target:els.clueSub,key:'Enter',preventDefault(){assert.fail('native composition must stay in control')}};
 for(const start of [{isComposing:true,keyCode:13},{isComposing:false,keyCode:229}]){
  for(const handle of els.clueDrawer.handlers.keydown||[])handle({...event,...start});
  for(const handle of els.clueDrawer.handlers.keyup||[])handle({...event,isComposing:false,keyCode:13});
  assert.equal(applied().subfolder,null,'finishing the typed composition is not choosing a folder');
  assert.equal(done,0);
 }
});
test('a late exact folder leaf can be suggested without replacing the typed scope or loading another root',()=>{
 const {els,applied,change,matches}=scene(),root='/chosen';
 els.clueFolder.options.push({value:'0',textContent:root});change('clueFolder','0');
 const first=Array.from({length:16},(_,i)=>'Area-'+i+'/Bluewater');
 const visible=[...first,'North/Blue','North/Blue','South/Blue','Blue'];
 const rows=visible.map(rel=>({file:{parent:root+'/'+rel}}));
 rows.unshift({file:{parent:'/chosen-elsewhere/Outer/Blue'}});
 matches(rows);
 const opts=()=>els.subSuggestions.children.map(o=>o.value);
 assert.deepEqual(opts(),first);
 els.clueSub.value='Blue';els.clueSub.emit('input');
 assert.deepEqual(opts().slice(0,3),['Blue','North/Blue','South/Blue']);
 assert.equal(opts().length,16);assert.equal(new Set(opts()).size,16);
 assert.equal(applied().subfolder,null,'suggesting must not apply a filter');
 els.clueSub.value='Blu';els.clueSub.emit('input');assert.deepEqual(opts(),first);
 matches([]);assert.deepEqual(opts(),[]);
});
test('omitting a folder is explicit, qualified, and removable without clearing another clue',()=>{
 const {els,applied,change}=scene();
 assert.ok(els.clueOmit,'an explicit one-search folder choice is available');
 els.clueFolder.options=[{value:'',textContent:'All folders'},{value:'0',textContent:'/East/Books'},{value:'1',textContent:'/West/Books'}];
 change('clueKind','pdf');change('clueFolder','0');change('clueSub','Practice');
 assert.ok(!applied().omitFolder);
 els.clueOmit.checked=true;els.clueDrawer.emit('change',els.clueOmit);
 assert.equal(applied().folder,0);assert.equal(applied().omitFolder,true);
 assert.match(els.narrowSearch.attrs['aria-label'],/Leave out: \/East\/Books.*Practice/);
 const chip=els.clueTags.children.find(e=>e.attrs['aria-label']?.startsWith('Remove folder omission:'));
 assert.ok(chip);assert.match(chip.textContent,/East.*Books.*Practice/);chip.emit('click');
 assert.equal(applied().kind,'pdf');assert.equal(applied().folder,null);assert.ok(!applied().omitFolder);
 change('clueFolder','1');assert.ok(!applied().omitFolder);assert.equal(applied().subfolder,null);
 els.clueOmit.checked=true;els.clueDrawer.emit('change',els.clueOmit);
 change('clueFolder','0');assert.ok(!applied().omitFolder);assert.equal(applied().kind,'pdf');
 assert.equal(applied().folder,0);assert.equal(applied().subfolder,null);
});
