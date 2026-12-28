// The shipped page with the native half answering only when asked.
'use strict';
const test=require('node:test'),assert=require('node:assert/strict');
const plants={
 'collect-name-stays':['names.splice(i,1);','', 'look/collect.js'],
 'collect-late-names':['next.revision!==revision||!pending','false', 'look/collect.js'],
 'collect-make-early':['pending=true;makeSpace.disabled=true','pending=true;makeSpace.disabled=false','look/collect.js'],
 'collect-typed-lost':['||typed())return','||false)return','look/collect.js'],
 'collect-chosen-lost':['if(keep.has(term))','if(false)','look/collect.js'],
 'collect-too-soon':['!searching()&&','', 'look/collect.js'],
 'collect-escape-lost':["off:Escape.add(()=>close())};\n  // A larger","off:Escape.add(()=>false)};\n  // A larger",'look/parts.js'],
 'collect-doubles':['holds.some(t=>selected.has(t))','holds.every(t=>selected.has(t))','look/collect.js'],
 'collect-whole-year':['start+=limit','start+=many','look/collect.js'],
 'collect-silent-double':["there?t('Make another Space')","there?'Make Space'",'look/collect.js'],
 'collect-stays-behind':['Layout.fold();overview();offer','overview();offer','look/space.js'],
};
const {laid,later,mixed,homeSpace,keptFile}=require('./scene.cjs')(plants);
function search(q='Harbour Clinic',follows=false,clues={}){
 const s=laid({},[]),wait=later(s),doc=s.run('document');
 for(const el of [s.els.clueKind,s.els.clueFolder])Object.defineProperty(el,'selectedOptions',{value:[{textContent:'Documents'}]});
 s.run('deskClues').restore(clues);
 s.ask(q);wait(0);s.answer(mixed(s,'TTT'),{follows});wait(400);
 const id=s.run('list.id'),offered=()=>s.els.collect.querySelector('button');
 const reply=(more={})=>s.window.letter({kind:'collection',id,count:3,name:q,first:'2024-01-02',last:'2025-02-13',years:{2024:2,2025:1},ties:[],extra:[],...more});
 const dialog=()=>doc.body.querySelector('dialog');
 const open=more=>{reply(more);offered().click();return dialog()};
 return Object.assign(s,{id,wait,reply,offered,dialog,open,doc});
}

test('collect waits for this whole answer and three files, not a letter or excluded words or days',()=>{
 const s=search('Harbour Clinic',true);
 const asks=s=>s.sent.filter(x=>x.kind==='gather');
 assert.equal(asks(s).length,0);
 s.window.letter({kind:'settled',id:s.id});s.wait(400);
 assert.deepEqual(asks(s),[{kind:'gather',id:s.id,at:'a'}]);assert.ok(!s.offered());
 s.reply({count:2});assert.ok(!s.offered());
 s.reply();assert.equal(s.offered().textContent,'Collect 3 files');
 s.ask('another');s.reply();assert.ok(!s.offered());
 for(const other of [search('É'),search('X!'),search('name',false,{without:'bill'}),search('name',false,{space:1}),search('name',false,{start:'2025-01-01',startSecond:1735686000})])assert.equal(asks(other).length,0);
 assert.equal(asks(search('München',false,{kind:'pdf',folder:0})).length,1);
});

test('the first choice has the keyboard and Escape or pressing elsewhere gives it back without changing a Space',()=>{
 const s=search(),a=s.offered,doc=s.doc;
 const focus=n=>{n.focus=()=>{doc.activeElement=n}};
 s.reply();focus(a());a().isConnected=true;
 const create=doc.createElement;doc.createElement=k=>{const n=create(k);focus(n);return n};
 a().click();const popup=s.dialog();
 assert.equal(popup.attrs['aria-describedby'],popup.querySelector('.collectSummary').id);
 assert.equal(popup.attrs.role,'dialog');assert.equal(popup.querySelector('h2').textContent,'Harbour Clinic');
 assert.equal(doc.activeElement.textContent,'Make Space');
 // The first listener to take Escape ends it.
 for(const f of s.window.on.keydown){
  const ev={key:'Escape',target:doc.activeElement,preventDefault(){},stopImmediatePropagation(){this.done=true}};
  f(ev);if(ev.done)break;
 }
 assert.equal(popup.open,false);assert.equal(doc.activeElement,a());
 a().click();const d=doc.body.querySelectorAll('dialog').at(-1);
 d.handlers.click[0]({target:d,clientX:-10,clientY:-10});
 assert.equal(d.open,false);assert.ok(!s.sent.some(x=>x.kind==='collect'));
});

test('a line proves each tie and choosing two counts the file in both once',()=>{
 const s=search(),d=s.open({ties:[['HC-4','Invoice for HC-4'],['Rosa','Rosa at the clinic']],extra:[[2024,[0,1]],[2025,[0]],[2025,[1]]],waiting:5,unread:2});
 assert.match(d.textContent,/2 Jan 2024 – 13 Feb 2025/);
 assert.match(d.textContent,/5 files aren’t read yet. 2 files couldn’t be read in full\./);
 const [one,two]=d.querySelectorAll('.collectTie'),total=()=>d.querySelector('.collectTotal').textContent;
 assert.match(one.textContent,/HC-4.*2 files.*Invoice for HC-4/);assert.equal(one.attrs['aria-pressed'],'false');
 one.click();assert.equal(total(),'5 files selected');two.click();assert.equal(total(),'6 files selected');
 one.click();assert.equal(total(),'5 files selected');d.querySelector('.primary').click();
 assert.deepEqual(s.sent.at(-1),{kind:'collect',choice:{id:s.id,ties:[1],years:null,another:false}});
});

test('over two hundred the years include undated files and parts of a large year',()=>{
 const s=search(),d=s.open({count:900,years:{0:149,2024:550,2025:201}});
 const years=d.querySelectorAll('.year'),go=d.querySelector('.primary');
 assert.equal(years.length,6);assert.ok(go.disabled);
 years[0].click();assert.equal(go.disabled,false);years[1].click();assert.ok(go.disabled);
 years[0].click();years.at(-1).click();assert.equal(go.disabled,false);
 assert.equal(d.querySelector('.collectTotal').textContent,'150 files selected');
 go.click();assert.deepEqual(s.sent.at(-1).choice.years,[[2025,1],[0,0]]);
 const crossing=search().open({count:200,years:{2024:200},ties:[['Rosa','Rosa at the clinic']],extra:[[2024,[0]]]});
 const tie=crossing.querySelector('.collectTie'),choose=crossing.querySelector('.collectYears');
 assert.ok(choose.hidden);tie.click();assert.equal(choose.hidden,false);
 assert.equal(choose.querySelectorAll('.year').length,2);assert.ok(crossing.querySelector('.primary').disabled);
 tie.click();assert.ok(choose.hidden);assert.equal(crossing.querySelector('.primary').disabled,false);
});

test('an existing Space is offered and at thirty two it is the only way on',()=>{
 for(const n of [2,32]){
  const s=search();s.window.letter({...homeSpace(),spaces:Array.from({length:n},(_,i)=>({id:i+1,name:i===1?'Harbour Clinic':'Other '+i}))});
  const d=s.open(),go=d.querySelector('.primary');
  if(n===32){assert.ok(!go);assert.match(d.textContent,/32 Spaces/)}else assert.equal(go.textContent,'Make another Space');
  d.querySelector('.existing').querySelector('button').click();assert.equal(s.run('Shelf.S.current'),2);
 }
});

test('making a Space folds the results and measures the cards without opening a file',()=>{
 const s=search();s.run('globalThis.getComputedStyle=()=>({lineHeight:"24px",paddingTop:"8px"})');s.els.canvasSurface.clientWidth=1200;s.open().querySelector('.primary').click();
 s.window.letter({...homeSpace([keptFile('a',{space:2,said:{day:'2024-03-01'}})]),current:2,spaces:[{id:1,name:'Home'},{id:2,name:'Harbour Clinic',new:true}],collected:true,undo:true});
 assert.equal(s.run('Shelf.S.current'),2);assert.equal(s.run('Layout.isOpen()'),false);
 assert.ok(s.sent.some(x=>x.action?.op==='met'));assert.equal(s.large(),null);
 s.offered().click();const again=s.doc.body.querySelectorAll('dialog').at(-1);
 assert.ok(again.open);assert.ok(again.querySelector('.existing'));
 again.querySelector('.sign').click();
 s.els.spaceUndo.querySelector('button').click();assert.equal(s.sent.at(-1).action.op,'undo');
});

function enter(d,name){
 const field=d.querySelector('.field');
 assert.ok(field,'another name can be entered');
 field.value=name;d.querySelector('form').handlers.submit[0]({preventDefault(){}});
 return field;
}

test('adding and removing names counts only new files and keeps the remaining names',()=>{
 const s=search(),d=s.open(),summary=()=>d.querySelector('.collectSummary').textContent;
 const start=s.sent.length;
 for(const name of ['  ','X',' harbour   CLINIC '])enter(d,name);
 assert.equal(s.sent.length,start);
 enter(d,'  HC  Centre ');const first=s.sent.at(-1);
 assert.deepEqual(first.names,['HC Centre']);
 enter(d,'hc centre');assert.equal(s.sent.at(-1),first);
 s.reply({revision:first.revision,count:4,added:[1],years:{2025:4},first:'2025-01-03',waiting:6});
 assert.match(summary(),/4 files, 3 Jan 2025.*6 files aren’t read yet/);
 assert.match(d.querySelector('.collectName').textContent,/HC Centre.*\+ 1 file/);
 enter(d,'Centre');s.reply({revision:s.sent.at(-1).revision,count:4,added:[1,0]});
 assert.match(d.textContent,/No additional files/);
 d.querySelector('.collectName').querySelector('button').click();
 assert.deepEqual(s.sent.at(-1).names,['Centre']);
 s.reply({revision:s.sent.at(-1).revision,count:4,added:[1]});
 assert.match(d.querySelector('.collectName').textContent,/Centre.*\+ 1 file/);
 d.querySelector('.collectName').querySelector('button').click();
 assert.match(summary(),/^3 files/);assert.equal(d.querySelector('.collectName'),null);
});

test('a late answer for fewer names cannot replace the newest answer or reopen a dialog',()=>{
 const s=search(),d=s.open();
 enter(d,'Hope');const old=s.sent.at(-1);
 const field=enter(d,'Unity'),now=s.sent.at(-1);
 field.value='writing';
 s.reply({revision:now.revision,count:9,added:[2,4]});
 s.reply({revision:old.revision,count:5,added:[2]});
 assert.match(d.querySelector('.collectSummary').textContent,/^9 files/);assert.equal(field.value,'writing');
 enter(d,'Other');const pending=s.sent.at(-1);d.querySelector('.sign').click();
 s.reply({revision:pending.revision,count:10,added:[2,4,1]});assert.ok(!d.open);
 s.offered().click();const again=s.doc.body.querySelectorAll('dialog').at(-1);
 assert.match(again.querySelector('.collectSummary').textContent,/^3 files/);
 enter(again,'One more');const last=s.sent.at(-1);
 s.ask('unrelated');s.reply({revision:last.revision,count:8,added:[5]});assert.ok(!again.open);
});

test('make Space waits for the names and keeps the chosen year and renumbered extra',()=>{
 const s=search(),base={count:250,years:{2024:50,2025:200},ties:[['C-730','proof']],extra:[[2024,[0]]]};
 const d=s.open(base),go=d.querySelector('.primary');
 d.querySelectorAll('.year')[1].click();d.querySelector('.collectTie').click();
 enter(d,'Other');const ask=s.sent.at(-1);
 assert.ok(go.disabled);go.click();assert.equal(s.sent.at(-1),ask);
 s.reply({...base,revision:ask.revision,count:260,added:[10],years:{2024:60,2025:200},ties:[['A-456','proof'],...base.ties],extra:[[2024,[1]],[2025,[0]]]});
 assert.equal(d.querySelector('.collectTotal').textContent,'61 files selected');
 assert.equal(go.disabled,false);go.click();
 const made=s.sent.find(x=>x.kind==='collect');
 assert.deepEqual(made.choice,{id:s.id,revision:ask.revision,years:[[2024,0]],ties:[1],another:false});
});

test('a name typed without Enter is added before a Space is made, a known one holds nothing up',()=>{
 const s=search(),d=s.open(),field=d.querySelector('.field'),go=d.querySelector('.primary');
 field.value='Hope';go.click();
 const ask=s.sent.at(-1);assert.equal(ask.kind,'gather');assert.deepEqual(ask.names,['Hope']);assert.ok(d.open);
 s.reply({revision:ask.revision,count:5,added:[2]});
 field.value='x';go.click();assert.equal(s.sent.at(-1),ask);assert.ok(d.open);
 field.value='hope';go.click();
 assert.equal(s.sent.find(x=>x.kind==='collect').choice.revision,ask.revision);
});
