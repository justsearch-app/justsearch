// The Space as a person uses it: files kept, taken out, several Spaces, passages in it.
// A small stand-in answers as shelf.rs does; the steps are the real ones.
// Owner: the Space. TZ=Europe/Berlin node --test crates/jsr/src/bin/letter/checks/space.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const shipped=require('./shipped.cjs'),{p}=shipped;
// Fault injection mutates the test copy in memory, never the shipped asset: before, after, and the file.
const plants={
 'space-gone-card-tells-its-place':["files.get(f.handle)?.space!=null)say({op:'view'","f.space!=null)say({op:'view'",'look/space.js'],
 'space-card-stops-when-opened':["FileView.hand?.(handle);","",'look/space.js'],
 'space-ground-closes-both':["if(S.shown.length===1)leave(true)","leave(true)",'look/files.js'],
 'space-new-one-stays-empty':["if(following&&along&&moved)brought=along;","",'look/space.js'],
 'space-new-one-offered-once':[",...(Guide.here()?[]:[[t('New Space'),()=>addSpace(list),true]])","",'look/space.js'],
 'space-moved-to-the-old-place':["f.spot=spots[i];","",'look/space.js'],
 'space-group-forgotten-on-the-way':["if(g.cards.every(h=>goes.has(h)))","if(false)",'look/space.js'],
 'space-long-names-alike':["S.host.keepEnd?.(name,nameOf(S.current));","",'look/space.js'],
 'space-long-name-untold':["shortened(name)?nameOf(S.current):t('Your Spaces')","t('Your Spaces')",'look/space.js'],
 'space-new-keeps-the-button':["if(id===made)S.host.field?.();else ","",'look/space.js'],
 'space-half-typed-untold':["typing:typing(rename),","",'look/space.js'],
 'space-search-for-it-stays':["S.host.field?.()}),","}),",'look/files.js'],
 'space-passages-without-headings':["list.length>1||!passages(list)","!passages(list)",'look/space.js'],
 'space-copied-as-chosen':["  list=Surface.reading(list);\n","",'look/space.js'],
 'space-too-much-on-pointing':["[t('Too much in your Spaces to save. Take some cards out.'),'']","['The Space couldn’t be saved','Take some cards out.']",'look/space.js'],
 'space-back-to-another-card':["all.find(o=>o.handle===S.came&&o.identity===f.identity)||","",'look/files.js'],
 'space-two-travel-at-once':["(card||!next.length))","true)",'look/files.js'],
 'space-name-built-anew':["bar.dataset.now!==now&&","",'look/space.js'],
 'space-looked-at-is-drawn':["if(sight()!==was)paintOften();","paintOften();",'look/space.js'],
 'space-looked-at-elsewhere-is-drawn':["(f.space===S.current||f.pane)&&JSON","JSON",'look/space.js'],
 'space-choosing-closes':["if(!large||large.handle!==S.passing)present([]);else{dressHead(large);paint()}","present([]);",'look/space.js'],
 'space-removed-unasked':["if(!held)return dropSpace(here);","return dropSpace(here);",'look/space.js'],
 'space-one-card-no-group':["group:()=>window.Ties.group([handle])","",'look/space.js'],
 'space-group-in-a-group':["window.Ties&&!window.Ties.of(handle)?","window.Ties?",'look/space.js'],
 'space-sorts-the-grouped':["files.get(h)?.space===S.current&&!window.Ties.of(h)","true",'look/space.js'],
 'space-suggested-for-ever':["function did(action){met();decided();","function did(action){met();",'look/space.js'],
 'space-suggestion-stays':["[t('Put everything back'),()=>{turnBack();back()}]","[t('Put everything back'),()=>back()]",'look/space.js'],
 'space-month-against-the-hand':["!spot&&!group&&!Guide.here()&&Made.month","!Guide.here()&&Made.month",'look/space.js'],
 'space-month-of-another-space':["groups.filter(g=>g.space===S.current)),at=","groups),at=",'look/space.js'],
 'space-month-over-what-lies-there':["...at.moves.map(([handle,spot])=>({op:'spot',handle,spot}))","",'look/space.js'],
 'space-day-lost-on-the-way':["apart:wish.apart,day:wish.day,","apart:wish.apart,",'look/space.js'],
 'space-card-without-its-day':["*2>=all.length?dayOfFile(f)","<0?dayOfFile(f)",'look/space.js'],
 'space-day-among-cards-without':["*2>=all.length?dayOfFile(f)",">0?dayOfFile(f)",'look/space.js'],
 'space-kept-beside-the-group':["...(group?[{op:'join',","...(group&&more.length?[{op:'join',",'look/space.js'],
 'space-passage-beside-the-group':["own&&window.Ties?.reach(own.handle,spot)||null","null",'look/files.js'],
 'space-keyboard-lost':["paint();changed();hold();\n  offer(","paint();changed();\n  offer(",'look/space.js'],
 'space-trouble-silent':["heard!==trouble?TROUBLE[trouble]:null","heard!==trouble&&trouble==='not-saved'?TROUBLE[trouble]:null",'look/space.js'],
 'space-trouble-again':["heard=trouble;paintTrouble()","paintTrouble()",'look/space.js'],
 'space-elsewhere-unnamed':["f.space!=null&&f.space!==S.current&&!f.excerpt","false&&!f.excerpt",'look/space.js'],
 'space-undo-stays-offered':["decided();\n  quiet();fresh=true;","decided();\n  fresh=true;",'look/space.js'],
 'space-undo-of-another-change':["function did(action){met();decided();quiet();","function did(action){met();decided();",'look/space.js'],
 'space-late-passage-offered':["if(S.shown.length&&wish.count===S.count)","if(S.shown.length)",'look/space.js'],
 'space-undo-key-typed':["document.addEventListener('input',()=>{fresh=false},true);","",'look/space.js'],
 'space-undo-place-unsaid':["if(moved&&returning>now)S.host.tell(","if(false)S.host.tell(",'look/space.js'],
 'space-undo-stays-elsewhere':["||returning>now||","||",'look/space.js'],
 'space-undo-moves-later':["S.current);returning=0;if(id!==S.current)","S.current);if(id!==S.current)",'look/space.js'],
 'space-removed-in-silence':["hold();offer(t('{space} removed',{space:name}),turnBack);","hold();",'look/space.js'],
 'space-removed-keyboard-lost':["hold();offer(t('{space} removed',{space:name}),turnBack);","offer(t('{space} removed',{space:name}),turnBack);",'look/space.js'],
 'space-added-outside-the-steps':["did({op:'add'","say({op:'add'",'look/space.js'],
 'space-turns-unsaid':["Surface.turns?.(turns.undo||turns.redo);","",'look/space.js'],
 'space-undo-here-only':["say({op:undo?'undo':'redo'})","say({op:'undo'})",'look/space.js'],
 'space-undo-key-always':["if(!turns[redo?'redo':'undo'])return;turnBack(","turnBack(",'look/space.js'],
 'space-many-steps':["together(all.map(f=>({op:'keep',handle:f.handle,space,spot:f.spot})));","if(space===S.current)together(all.map(f=>({op:'keep',handle:f.handle,space,spot:f.spot})));else for(const f of all)did({op:'keep',handle:f.handle,space,spot:f.spot});",'look/space.js'],
 'space-mail-asked-as-its-mailbox':["...(wish.mail?{mail:wish.mail}:{})","",'look/shelf.js'],
 'space-mail-opened-by-its-line':["mail:f.mail?.print,...placeOf(f),level:'live',strokes","...placeOf(f),level:'live',strokes",'look/files.js'],
 'space-leafed-mail-stays':["if(had.leaf)closeView(had);","",'look/files.js'],
 'space-mail-at-its-old-place':["f.at||f.mail?null:f.view||null","f.at?null:f.view||null",'look/files.js'],
 'space-pressed-card-waits':["if(!open(f))say({op:'check',handle:h});","if(!open(f)&&f.state!=='checking')say({op:'check',handle:h});",'look/files.js'],
 'space-leafed-mail-not-meant':["f.leaf?files.get(f.leaf.handle)||null:f","f",'look/shelf.js'],
 'space-mended-card-beside-the-file':["mine.delete(file.handle);file.space=null;","",'look/space.js'],
 'space-place-lost-while-it-opens':["else if(!f.v?.shot?.()&&f.at)","else if(!f.v&&f.at)",'look/space.js'],
 'space-place-of-what-is-not-seen':["f.v?.shot?.(true);","f.v?.shot?.();",'look/space.js'],
 'space-passage-twice':["if(same){Space.point(same);return}","",'look/files.js'],
 'space-found-in-pieces':["did({op:'follow',cards:list.map(f=>f.handle)});","for(const f of list)did({op:'follow',cards:[f.handle]});",'look/space.js'],
 'space-found-asked-for-ever':["for(const {key} of taking)answered.add(key);","",'look/space.js'],
 'space-found-place-untold':["tip=one?one.elsewhere.full:parents","tip=one?'':parents",'look/item.js'],
 'space-found-twice-counted':["n=new Set(list.map(f=>f.elsewhere.full+(f.mail?.print||''))).size","n=list.length",'look/item.js'],
 'space-found-comes-back':["[t('Not now'),()=>{for(const f of all)answered.add(foundKey(f));","[t('Not now'),()=>{",'look/space.js'],
 'space-found-not-on-the-card':["   found&&{name:","   found&&found.earlier&&{name:",'look/files.js'],
 'space-found-earlier-for-all':["f.elsewhere&&!f.elsewhere.earlier&&!answered","f.elsewhere&&!answered",'look/space.js'],
 'space-found-loss-unsaid':["if(lost)S.host.tell(lost);","",'look/space.js'],
 'space-added-said-again':["answered.add(id);","",'look/made.js'],
 'space-added-answer-lost':["done:id=>say({op:'heard',id})","done(){}",'look/space.js'],
 'space-added-undo-takes-all':[".filter(f=>f?.space===a.space)","",'look/space.js'],
 'space-added-shown-for-good':["()=>show(one.about),true]","()=>{over();show(one.about)}]",'look/made.js'],
 'space-added-by-the-first-count':["one.close?.();one.words=words","if(one.words)continue;one.words=words",'look/made.js'],
 'space-added-gone-behind-another':["{stays:true,field:S.host.field}","{ms:0,field:S.host.field}",'look/space.js'],
 'space-added-stays-asked':["{open.delete(key);one.close()}","open.delete(key)",'look/made.js'],
 'space-added-closes-another':["return ()=>drop(o)","return ()=>drop(shown)",'look/parts.js'],
 'made-laid-again-and-again':["  if(!wait){s.new=false;say(","  if(!wait){say(",'look/space.js'],
 'made-laid-for-good-too-soon':["wait=kept().some(f=>f.state==='checking')","wait=false",'look/space.js'],
 'made-change-before-the-layout':["function did(action){met();","function did(action){",'look/space.js'],
 'made-jumps-as-letters-come':["toggle('unlaid',!!early&&!laid)","toggle('unlaid',false)",'look/space.js'],
 'made-measured-before-it-is-drawn':["document.fonts.ready.then(paintOften)","document.fonts.ready.then(meet)",'look/space.js'],
 'made-sized-before-it-is-drawn':["?.new)paintOften()}","?.new)meet()}",'look/space.js'],
 'made-undated-for-a-moment':["if(!f.said&&f.space!=null","if(false",'look/space.js'],
 'made-group-unknown-to-its-cards':["f.group=f.said?heading.get(f.handle)||'':undefined","f.group=undefined",'look/space.js'],
 'made-opens-by-itself':["Made.heard(S.spaces,S.current,{choose,offer:(words,run)=>{if(words){","Made.heard(S.spaces,S.current,{choose,offer:(words,run)=>{if(words){run();",'look/space.js'],
 'space-drawings-gone-unsaid':["marked?many(list.length,'Taken out, with its drawings','{n} cards taken out, with their drawings'):","",'look/space.js'],
 'folder-of-the-guide':["inside.length&&!saving&&!Guide.stands()?[[t('Save","inside.length&&!saving?[[t('Save",'look/space.js'],
 'folder-twice-at-once':["inside.length&&!saving&&","inside.length&&",'look/space.js'],
 'folder-announced-at-once':["announce(t('Saving the folder.'));\n  })};","announce(t('Saving the folder.'));\n  },0)};",'look/space.js'],
 'folder-goes-on-unsaid':["saving.say?.(words());return","return",'look/space.js'],
 'folder-stop-stays':["if(refused||over){saving?.off();saving=null}","if(refused||over)saving=null",'look/space.js'],
 'folder-end-untold':["const words=[...all,...left(rest)].join('. ')","const words=all.join('. ')",'look/space.js'],
 'folder-stopped-as-saved':["const all=stopped?","const all=false?",'look/space.js'],
 'space-drawings-left-behind':["if(f.strokes?.length)f.strokes=[];","",'look/space.js'],
 'space-kept-and-drawn-in-two-steps':[",...more.map(one=>one.card?{...one,space}:one)]);",",...more.filter(one=>one.op!=='draw').map(one=>one.card?{...one,space}:one)]);if(more.some(one=>one.op==='draw'))together(more.filter(one=>one.op==='draw'));",'look/space.js'],
 'space-passage-in-the-names':["whole=(space=S.current)=>kept(space).filter(f=>!f.excerpt)","whole=(space=S.current)=>kept(space)",'look/shelf.js'],
};
const {desk,Node,tick,kept,words}=require('./desk.cjs')(plants);
test('saved Spaces that can’t be used are said until the person has read it',()=>{
 for(const [trouble,words] of [['damaged',/couldn’t be read/u],['newer',/not saved/u],['unreachable',/can’t be read now/u],
  ['too-much',/^Too much in your Spaces to save\. Take some cards out\./u]]){
  const d=desk({trouble,current:1,spaces:[{id:1,name:'Home'}],files:[]}),box=d.els.spaceTrouble;
  assert.equal(box.hidden,false,trouble);assert.match(box.textContent,words);
  d.press('OK');assert.equal(box.hidden,true);d.Space.paint();assert.equal(box.hidden,true,'read once is enough');
 }
});
test('a step back is asked of the native side, which knows the places, and what it answers stands',()=>{
 const spot={x:510,y:77,w:300,h:330},card=kept('s:1','one.pdf',{spot});
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[card]}),last=()=>d.actions().at(-1);
 d.Space.takeOut('i-one.pdf');assert.deepEqual(d.lies(),['Home']);assert.deepEqual([last().op,last().handle],['takeOut','s:1']);
 const key=(k,more={})=>{let kept=false;for(const f of d.document.on.keydown)f({key:k,ctrlKey:true,target:d.els.canvasGround,preventDefault(){kept=true},stopPropagation(){},...more});return kept};
 assert.ok(key('z'));assert.equal(last().op,'undo');assert.equal(d.els.spaceUndo.hidden,true,'and is offered no more');
 d.Space.listing({trouble:null,current:1,spaces:[{id:1,name:'Home'}],files:[card],undo:false,redo:true});assert.deepEqual(d.lies(),['Home','one.pdf']);
 const n=d.actions().length;
 assert.ok(!key('z'),'with nothing to take back the key stays free');assert.equal(d.actions().length,n);
 assert.ok(key('Z',{shiftKey:true}));assert.equal(last().op,'redo');
});
test('a card shows the found place of a file that is looked at there, or was kept before it stood; else its beginning',()=>{
 for(const [near,any,want] of [[{page:4},{page:4},[4,undefined]],[null,{page:1},[undefined,undefined]],[null,null,[undefined,3]]]){
  const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[]}),f=d.open('new.pdf',{at:{page:3,lines:[7]},words:['rent']});
  d.views.at(-1).shot=only=>only?near:any;d.press('Keep');const card=d.left.ground.files[0];
  assert.deepEqual([card.face?.page,card.found?.page],want);
 }
});
const typed=d=>{for(const f of d.document.on.input)f({})};
test('what plays on a card is handed to its file before that opens',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf')]}),order=[],view=d.run('FileView'),open=view.open;
 view.hand=h=>order.push(h);view.open=(...a)=>{order.push('open');return open(...a)};d.Space.openCard('s:1');assert.deepEqual(order,['s:1','open']);
});
test('a card that goes with drawings on it is said to, and only then',()=>{
 for(const [drawn,said] of [[1,/Taken out, with its drawings/u],[0,/^Taken out(?!,)/u]]){
  const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf')]});d.Space.file('s:1').strokes=drawn?[{id:1,page:1}]:[];
  d.Space.takeOut('i-one.pdf');assert.match(d.els.spaceUndo.textContent,said);
 }
});
test('an open file that is kept no longer shows no drawing of its card',()=>{
 const card=kept('s:1','one.pdf'),d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[card]});d.Space.openCard('s:1');const f=d.Space.file('s:1');f.strokes=[{id:1,page:1}];
 d.Space.listing({trouble:null,current:1,spaces:[{id:1,name:'Home'}],files:[],undo:false,redo:true});assert.equal(f.strokes.length,0);
});
test('a file and the first stroke on it are kept as one step',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[]}),f=d.Space.file(d.open('new.pdf')),n=d.actions().length;assert.ok(d.Space.keepFile(f,null,null,[{op:'draw'}]));
 assert.deepEqual(JSON.parse(JSON.stringify(d.actions().slice(n,n+1).map(a=>[a.op,...(a.actions||[]).map(b=>b.op)]))),[['many','keep','draw']]);
});
test('the keys for undo mean the Space until something is typed in the search field',()=>{
 const card=kept('s:1','one.pdf'),d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[card]}),turned=()=>d.actions().filter(a=>['undo','redo'].includes(a.op)).length;
 assert.equal(d.Space.turnKey(false),false,'nothing was done yet');
 d.Space.takeOut('i-one.pdf');assert.equal(d.left.turns,true,'the arrows stay with no card left');
 assert.equal(d.Space.turnKey(true),false);assert.equal(d.Space.turnKey(false),true);assert.equal(turned(),1);
 d.Space.listing({trouble:null,current:1,spaces:[{id:1,name:'Home'}],files:[card],undo:false,redo:true});
 assert.equal(d.Space.turnKey(true),true);assert.equal(turned(),2);
 d.Space.listing({trouble:null,current:1,spaces:[{id:1,name:'Home'}],files:[],undo:true,redo:false});
 typed(d);assert.equal(d.Space.turnKey(false),false,'now it is the typing');assert.equal(turned(),2);
});
test('an offer to undo ends with the next change, whatever that is',()=>{
 const make=()=>desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf')]}),bar=d=>!d.els.spaceUndo.hidden;
 let d=make();d.Space.takeOut('i-one.pdf');assert.ok(bar(d));d.Space.moved([['s:2',{x:9,y:9,w:300,h:236}]]);assert.equal(bar(d),false);
 d=make();d.Space.openFile('s:1');d.press('Kept');assert.ok(bar(d));d.press('Keep');assert.equal(bar(d),false,'kept again by hand');
 d=make();d.Space.takeOut('i-one.pdf');d.press('Home');d.press('New Space');assert.equal(bar(d),false);assert.equal(d.actions().at(-1).op,'add');
 d=make();d.open('new.pdf');d.Space.keepPassage({handle:'s:11',identity:'i-new.pdf',name:'new.pdf'},{words:'Rent',before:'',after:'',page:1});const said=d.actions().at(-1);
 d.Space.moved([['s:2',{x:9,y:9,w:300,h:236}]]);d.Space.received({id:said.id,file:d.file('s:30','new.pdf',{excerpt:true,space:1,spot:said.spot,passage:{words:'Rent'}})});
 assert.equal(bar(d),false,'the passage came after something else was done');
});
const two={current:1,spaces:[{id:1,name:"Class 7b"},{id:2,name:'Office'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf',{space:2})]};
test('choosing another Space leaves the file being read at hand, to keep it there',()=>{
 const d=desk(two);d.open('new.pdf');
 d.press('Class 7b');d.press('Office');
 assert.deepEqual(d.live(),['new.pdf']);assert.deepEqual(d.lies(),['Office','two.pdf']);
 d.press('Keep');assert.equal(d.actions().filter(a=>a.op==='keep').at(-1).space,2);
 d.press('Office');d.press('Class 7b');
 assert.deepEqual([d.lies(),d.live()],[['Class 7b','one.pdf'],[]]);
});
test('a file goes back to the card it was opened from, else to its own, else to where it was found',()=>{
 const words={words:'Rent',before:'',after:'',page:1},d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),kept('s:2','one.pdf',{excerpt:true,passage:words}),kept('s:3','two.pdf')]});
 const went=()=>JSON.stringify(d.left.went.splice(0));
 d.Space.openCard('s:2');d.press('Close');assert.equal(went(),'[["open","one.pdf","s:2"],["close","one.pdf","s:2"]]');
 d.Space.openCard('s:1');d.press('Close');assert.equal(went(),'[["open","one.pdf","s:1"],["close","one.pdf","s:1"]]');
 d.open('new.pdf');d.press('Close');assert.equal(went(),'[["open","new.pdf",null],["close","new.pdf",null]]');
 // One for another: the one with a card goes back to it, the other just makes room.
 d.Space.openCard('s:3');d.open('new.pdf');assert.equal(went(),'[["open","two.pdf","s:3"],["close","two.pdf","s:3"],["open","new.pdf",null]]');
 d.Space.openCard('s:3');assert.equal(went(),'[["open","two.pdf","s:3"]]');
 // As after a restart: it stands there and nothing travels.
 d.press('Close');went();d.Space.again({handle:'s:3',view:null});d.Space.listing({trouble:null,current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:3','two.pdf')]});assert.equal(went(),'[]');
});
test('a Space with files is removed only after a second answer',()=>{
 const d=desk(two);
 const card=d.Space.file('s:1'),stands=()=>{d.Space.stood(card,{v:1,form:'pages',page:1,top:.4,zoom:0});return d.actions().filter(a=>a.op==='view').length};assert.equal(stands(),1,'where a card played is kept');
 d.press('Class 7b');d.press('Remove Class 7b');
 assert.ok(!d.actions().some(a=>a.op==='remove'));
 d.press('Remove it with 1 file');assert.deepEqual({...d.actions().find(a=>a.op==='remove')},{op:'remove',space:1});
 assert.deepEqual(d.lies(),['Office','two.pdf']);
 // Its player closes with it: a change to a card that is gone would be refused, and take the offer to undo along.
 assert.equal(stands(),1);assert.equal(d.actions().at(-1).op,'remove');
});
test('a removed Space can be brought back and is in front again, unless another was chosen since',()=>{
 const bare={...two,files:two.files.slice(1)},back={trouble:null,...bare,undo:false,redo:true};
 const make=()=>{const d=desk(bare);d.press('Class 7b');d.els.spaceTabs.dataset.now='';d.Space.paint();d.left.field=0;d.press('Remove Class 7b');return d};
 let d=make();assert.match(d.els.spaceUndo.textContent,/^Class 7b removed/u);assert.ok(d.left.field,'the keyboard has a place');
 d.press('Undo');assert.equal(d.actions().at(-1).op,'undo');d.Space.listing(back);assert.deepEqual([d.lies(),d.told.at(-1)],[['Class 7b'],'Undone in Class 7b'],'it is said where');
 d=make();d.press('Undo');d.press('Office');d.press('Office');d.Space.listing(back);assert.deepEqual(d.lies(),['Office','two.pdf']);
});
test('when nothing can be saved the person is told, with the next step',()=>{
 const d=desk();d.Space.trouble({trouble:'not-saved'});
 assert.equal(d.els.spaceTrouble.hidden,false);assert.match(d.els.spaceTrouble.textContent,/couldn’t be saved/u);d.press('Try again');
});
test('taking out the last card by keyboard leaves the keyboard in the search field',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf')]});
 // Its card held the keyboard and is gone with it.
 Node.document.activeElement=Node.document.body;d.Space.out('s:1');assert.equal(d.left.field,1);
});
test('what is kept in another Space is known by that Space’s name, a passage of it is not the file',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'},{id:2,name:'Work'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf',{space:2}),kept('s:3','three.pdf',{space:2,excerpt:true,passage:{words:'Words.'}})]});
 const say=()=>[...d.Space.status().other].map(x=>[...x]);assert.deepEqual(say(),[['i-two.pdf','Work']]);
 d.press('Home');d.press('Work');assert.deepEqual(say(),[['i-one.pdf','Home']]);
});
test('what is done to several cards at once is one step',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'},{id:2,name:'Work'}],files:['one','two'].map((n,i)=>kept('s:'+(i+1),n+'.pdf'))});
 const last=()=>JSON.parse(JSON.stringify(d.actions().at(-1))),inside=a=>[a.op,a.actions.map(x=>[x.op,x.handle])];
 d.els.canvasArrange.onclick();assert.deepEqual(inside(last()),['many',[['spot','s:1'],['spot','s:2']]]);
 d.press('Undo');assert.equal(last().op,'undo');
 d.Space.cardMenu('s:1',['s:1','s:2'],5,5);d.press('Move to Work');
 assert.deepEqual(inside(last()),['many',[['keep','s:1'],['keep','s:2']]]);assert.ok(last().actions.every(a=>a.space===2));assert.deepEqual(d.lies(),['Home']);
});
test('cards moved to a new Space lie in it once it is there, and what comes later is moved by nobody',()=>{
 const files=(space=1)=>['one','two'].map((n,i)=>kept('s:'+(i+1),n+'.pdf',{space})),d=desk({current:1,spaces:[{id:1,name:'Home'}],files:files()}),last=()=>said(d.actions().at(-1));
 d.Space.cardMenu('s:1',['s:1','s:2'],5,5);d.press('Move to New Space');assert.equal(last().op,'add');
 const three=[{id:1,name:'Home'},{id:2,name:'Space 2'}];d.Space.listing({trouble:null,current:2,spaces:three,files:files()});
 assert.deepEqual([last().op,last().actions.map(a=>[a.op,a.handle,a.space])],['many',[['keep','s:1',2],['keep','s:2',2]]]);assert.deepEqual(d.lies().slice(1),['one.pdf','two.pdf'],'and its name is asked for');
 const n=d.actions().length;d.Space.listing({trouble:null,current:2,spaces:three,files:files(2)});assert.equal(d.actions().length,n);
 // With more than one Space it is still among the ways.
 d.Space.cardMenu('s:1',['s:1'],5,5);d.press('Move to New Space');assert.equal(last().op,'add');
});
test('a group can begin with one card, from its own menu',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:['one','two'].map((n,i)=>kept('s:'+(i+1),n+'.pdf'))}),made=[];
 d.window.Ties={of:h=>h==='s:2'?'g:5':null,group:list=>made.push(...list)};
 d.Space.cardMenu('s:1',['s:1'],5,5);d.press('Group');assert.deepEqual(made,['s:1']);
 d.Space.cardMenu('s:2',['s:2'],5,5);assert.throws(()=>d.press('Group'),undefined,'it is in one already');
});
test('cards sorted by topic are one step that looks suggested until the person decides',()=>{
 const make=()=>{
  const d=desk({current:1,spaces:[{id:1,name:'Home'},{id:2,name:'Work'}],files:['one','two','three'].map((n,i)=>kept('s:'+(i+1),n+'.pdf'))}),ideas=[];
  d.window.Ties={of:h=>h==='s:3'?'g:5':null,suggest:on=>ideas.push(on)};d.els.canvasSort.onclick();
  assert.deepEqual(JSON.parse(JSON.stringify(d.actions().at(-1))),{op:'topics',space:1});
  return {...d,ideas,come:(cards,space=1)=>d.Space.received({topics:{space,groups:[{name:'Bank',cards}]}}),bar:()=>!d.els.spaceUndo.hidden&&d.els.spaceUndo.children[0].textContent};
 };
 let d=make();const sent=d.actions().length;d.come(['s:1','s:2'],2);d.come(['s:1','s:3','s:9']);assert.equal(d.actions().length,sent,'for another Space, or no longer loose');assert.match(d.told.at(-1),/^No topics/);assert.deepEqual(d.ideas,[]);
 d.come(['s:1','s:2']);assert.equal(d.bar(),'Suggested groups');assert.deepEqual(d.ideas,[true]);
 const last=JSON.parse(JSON.stringify(d.actions().at(-1)));assert.equal(last.op,'many');assert.deepEqual(last.actions.at(-1),{op:'group',name:'Bank',cards:['s:1','s:2']});
 d.press('Put everything back');assert.equal(d.actions().at(-1).op,'undo');assert.equal(d.left.back,1);assert.deepEqual([d.bar(),d.ideas.at(-1)],[false,false]);
 d=make();d.come(['s:1','s:2']);const n=d.actions().length;d.press('Use these');assert.equal(d.actions().length,n);assert.deepEqual([d.bar(),d.ideas.at(-1)],[false,false]);
 d=make();d.come(['s:1','s:2']);d.Space.moved([['s:1',{x:9,y:9,w:300,h:236}]]);assert.deepEqual([d.bar(),d.ideas.at(-1)],[false,false],'the next change takes them as they are');
});
test('words taken from an open file become a card of this Space, and the same words are not kept twice',()=>{
 const d=desk();d.open('one.pdf');const f={handle:'s:11',identity:'i-one.pdf',name:'one.pdf'};
 d.Space.keepPassage(f,words);const said=d.actions().at(-1);
 assert.deepEqual([said.op,said.handle,said.space,said.passage.words,said.passage.page],['excerpt','s:11',1,words.words,3]);
 d.Space.received({id:said.id,file:d.file('s:30','one.pdf',{identity:'i-one.pdf',excerpt:true,space:1,spot:said.spot,passage:words})});
 assert.match(d.els.spaceUndo.textContent,/^Kept in Home/u);assert.deepEqual([...d.Space.status().kept],[],'its file is not kept with it');
 const n=d.actions().length;d.Space.keepPassage(f,{...words});assert.equal(d.actions().length,n);assert.match(d.told.at(-1),/Already kept/u);
 d.press('Show');assert.equal(d.left.pointed,'s:30');
});
test('a passage goes into the group of its file, a result let go in a frame into that group',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf')]});d.window.Ties={reach:(h,spot)=>h==='s:1'&&spot.w>0?'g:5':null};
 d.Space.keepPassage({handle:'s:1',identity:'i-one.pdf',name:'one.pdf'},words);assert.equal(d.actions().at(-1).group,'g:5');
 d.Space.keep({ticket:'t',identity:'i-new.pdf',spot:{x:5,y:6},group:'g:5'});d.answer('new.pdf');const last=JSON.parse(JSON.stringify(d.actions().at(-1)));
 assert.deepEqual([last.op,last.actions.map(a=>a.op),last.actions[1].group,last.actions[1].cards],['many',['keep','join'],'g:5',[last.actions[0].handle]]);
});
const home={id:1,name:'Home'},made=()=>({id:2,name:'Clinic',by:'Claude',new:true}),plain=v=>JSON.parse(JSON.stringify(v));
const papers=(more={})=>['a','b'].map((n,i)=>kept('s:'+i,n+'.pdf',{space:2,said:{day:'2024-03-0'+(i+1),note:null},...more}));
const metAt=d=>d.actions().filter(a=>a.op==='met');
test('what an assistant put together is laid out when the person first sees it, and once',()=>{
 const d=desk({current:1,spaces:[home,made()],files:papers()});assert.equal(d.left.laid,undefined,'not before');
 d.Space.choose(2);assert.equal(d.left.laid,1);assert.equal(metAt(d).length,1);assert.deepEqual(plain(metAt(d)[0].spots.map(([h,s])=>[h,s.x])),[['s:0',0],['s:1',10]]);
 d.Space.paint();d.Space.choose(1);d.Space.choose(2);assert.equal(d.left.laid,1);assert.equal(metAt(d).length,1);
 const own=desk({current:1,spaces:[home,{id:2,name:'Mine'}],files:papers({said:null})});own.Space.choose(2);assert.equal(own.left.laid,undefined,'one of the person never');
});
test('while its files are still looked at the layout is not for good',async()=>{
 const d=desk({current:2,spaces:[home,made()],files:papers({state:'checking'})});assert.equal(d.left.laid,1);assert.equal(metAt(d).length,0);
 d.Space.listing({trouble:null,current:2,spaces:[home,made()],files:papers()});assert.equal(d.left.laid,2);assert.equal(metAt(d).length,1);
});
test('a change of the person comes after the places it was made at',()=>{
 const d=desk({current:2,spaces:[home,made()],files:papers({state:'checking'})});d.Space.takeOut('i-a.pdf');
 assert.deepEqual(d.actions().map(a=>a.op).filter(op=>['met','takeOut'].includes(op)),['met','takeOut']);
});
test('until its letters are there the cards wait unseen, and other Spaces don’t',async()=>{
 const d=desk({current:1,spaces:[home,made()],files:papers()});let there=null;d.document.fonts={status:'loading',ready:new Promise(done=>{there=done})};
 const hidden=()=>d.els.canvasWorld.classList.contains('unlaid');
 d.Space.choose(2);assert.ok(hidden());assert.equal(d.left.laid,undefined);d.Space.choose(1);assert.ok(!hidden());d.Space.choose(2);
 d.document.fonts.status='loaded';there();await tick(5);assert.ok(!hidden());assert.ok(d.left.laid);
});
test('what came while its letters were awaited is drawn before its height counts',async()=>{
 const d=desk({current:1,spaces:[home,made()],files:papers()});let there=null;d.document.fonts={status:'loading',ready:new Promise(done=>{there=done})};
 d.Space.choose(2);d.left.frame=()=>{};for(const f of papers({state:'changed'}))d.Space.received({file:f});
 d.document.fonts.status='loaded';there();await tick(5);d.left.frame();assert.equal(metAt(d).length,1);assert.deepEqual(plain(d.left.of),['changed','changed']);
});
test('a window that gets its size draws what came before it lays out',()=>{
 const d=desk({current:1,spaces:[home,made()],files:papers()});d.left.unseen=true;d.Space.choose(2);assert.equal(metAt(d).length,0);
 d.left.frame=()=>{};for(const f of papers({state:'changed'}))d.Space.received({file:f});d.left.unseen=false;d.Space.sized();d.left.frame();
 assert.equal(metAt(d).length,1);assert.deepEqual(plain(d.left.of),['changed','changed']);
});
test('news of a file leaves its card one of an assistant, also without a day',()=>{
 const d=desk({current:2,spaces:[home,made()],files:papers({said:null})}),said=()=>plain(d.left.ground.files.map(f=>f.said));assert.deepEqual(said(),[{},{}]);
 d.left.frame=()=>{};for(const f of papers({said:null}))d.Space.received({file:f});assert.deepEqual(said(),[{},{}]);
 const own=desk({current:1,spaces:[home,{id:2,name:'Mine'}],files:papers({said:null,space:1})});own.Space.received({file:papers({said:null,space:1})[0]});assert.equal(own.left.ground.files[0].said,null);
});
test('its cards know the heading over them, those of the person’s own Spaces say nothing new',()=>{
 const d=desk({current:2,spaces:[home,made()],files:papers(),groups:[{id:5,space:2,name:'Jan–Mar 2024',cards:['s:0']}]});
 assert.deepEqual(plain(d.left.ground.files.map(f=>f.group)),['Jan–Mar 2024','']);
 const own=desk({current:1,spaces:[home],files:[kept('s:1','one.pdf')]});assert.equal(own.left.ground.files[0].group,undefined);
});
test('a new one is offered below, and opens only when the person says so',()=>{
 const d=desk({current:1,spaces:[home],files:[]}),bar=d.els.spaceUndo;d.Space.listing({trouble:null,current:1,spaces:[home,made()],files:papers()});
 assert.equal(bar.hidden,false);assert.match(bar.textContent,/^Claude put together “Clinic”/u);assert.equal(d.lies()[0],'Home');
 d.press('Show');assert.equal(d.lies()[0],'Clinic');assert.equal(bar.hidden,true);assert.equal(d.left.laid,1);
});
// What an assistant put into a Space of the person's.
const adds=(more={})=>({trouble:null,current:1,spaces:[home,{id:2,name:'Mine'}],files:[kept('s:9','own.pdf',{space:2}),...papers()],added:[{id:70,by:'Claude',space:2,cards:['s:0','s:1']}],...more});
const answered=d=>d.actions().filter(a=>a.op==='heard').map(a=>a.id),outs=d=>plain(d.actions().flatMap(a=>a.op==='many'?a.actions:[a]).filter(a=>a.op==='takeOut').map(a=>a.handle));
test('what an assistant added to one of theirs is told as the window opens, stays until it is answered, and goes again in one step',()=>{
 const d=desk(adds()),bar=d.els.spaceUndo;assert.match(bar.textContent,/^Claude added 2 files to “Mine”/u);assert.equal(d.lies()[0],'Home','nothing opens by itself');assert.deepEqual(answered(d),[]);
 d.Space.listing(adds());assert.equal(bar.hidden,false);const n=d.actions().length;d.press('Undo');assert.deepEqual(outs(d),['s:0','s:1']);assert.deepEqual(answered(d),[70]);
 assert.equal(d.actions().slice(n).filter(a=>a.op!=='heard').length,1,'one step');assert.match(bar.textContent,/^2 cards taken out/u);
 // Said once more by a list that was on its way it is not asked again.
 d.Space.listing(adds());assert.match(bar.textContent,/^2 cards taken out/u);d.press('Undo');assert.equal(bar.hidden,true);
 // Two of one assistant's are answered together.
 const both=desk(adds({added:[{id:70,by:'Claude',space:2,cards:['s:0']},{id:71,by:'Claude',space:2,cards:['s:1']}]}));both.press('Keep');assert.deepEqual(answered(both),[70,71]);
});
test('shown first, what was added can still go again, and what the person took elsewhere meanwhile stays',()=>{
 const d=desk(adds()),bar=d.els.spaceUndo;d.press('Show');assert.equal(d.lies()[0],'Mine');assert.equal(d.left.pointed,'s:0');assert.match(bar.textContent,/^Claude added 2 files to “Mine”UndoKeep$/u);
 d.Space.listing(adds({current:2,files:[kept('s:9','own.pdf',{space:2}),papers()[0],{...papers()[1],space:1}]}));assert.equal(bar.hidden,false);
 d.press('Undo');assert.deepEqual(outs(d),['s:0']);
});
test('more that comes before the person answered is the same question, and nothing else that is offered takes its place',()=>{
 const more={id:71,by:'Claude',space:2,cards:['s:2']},all=[...papers(),{...papers()[0],handle:'s:2',identity:'i-c.pdf',name:'c.pdf'}],files=[kept('s:9','own.pdf',{space:2}),...all];
 const first={id:70,by:'Claude',space:2,cards:['s:0','s:1']},both=adds({files,added:[first,more]});
 const d=desk(adds()),bar=d.els.spaceUndo;d.Space.listing(both);assert.match(bar.textContent,/^Claude added 3 files to “Mine”/u);
 d.Space.out('s:9');assert.match(bar.textContent,/^Taken out/u);d.press('Undo');assert.match(bar.textContent,/^Claude added 3 files/u);
 d.press('Undo');assert.deepEqual(outs(d),['s:9','s:0','s:1','s:2']);
 // Another one's, and another Space, are questions of their own.
 const e=desk(adds({files,added:[first,{...more,by:'Codex'}]}));e.press('Keep');assert.match(e.els.spaceUndo.textContent,/^Codex added a file/u);
 e.press('Keep');assert.equal(e.els.spaceUndo.hidden,true);
});
test('kept, or answered in another window, it is asked about no more',()=>{
 const d=desk(adds()),bar=d.els.spaceUndo;d.press('Keep');assert.equal(bar.hidden,true);assert.deepEqual(outs(d),[]);
 const other=desk(adds());other.Space.listing(adds({added:undefined}));assert.equal(other.els.spaceUndo.hidden,true);assert.deepEqual(answered(other),[]);
 const plainly=desk(adds({spaces:[home,{id:2,name:''}]}));assert.match(plainly.els.spaceUndo.textContent,/^Claude added 2 files to “Space”/u,'one without a name, as the window calls it');
 // An offer that came in its place is another one's.
 const own=desk(adds());own.Space.out('s:9');own.Space.listing(adds({added:undefined}));assert.equal(own.els.spaceUndo.hidden,false);assert.match(own.els.spaceUndo.textContent,/^Taken out/u);
});

const mail=(number,subject,line,more={})=>({identity:'box#p'+number,type:'mbox',name:subject,full:'/d/A/Inbox',mail:{print:'p'+number,subject,from:'Anna <a@example.org>',date:'2026-03-02',line},...more});
const said=m=>JSON.parse(JSON.stringify(m));
test('a mail is asked for as that mail, opens at it, and Keep means the mail that is shown',()=>{
 const d=desk(),wish={print:'p3'},last=()=>said(d.actions().at(-1));
 d.Space.show({ticket:'t',identity:'box#p3',at:{line:31},words:['may'],mail:wish});assert.deepEqual(last().mail,wish);
 const one=d.answer('Swifts',mail(3,'Swifts',30,{read:'r1'})),v=d.views.at(-1);assert.deepEqual([v.file.at.line,v.file.mail],[31,'p3']);
 v.on.mail('p3');assert.equal(last().op,'show','the same mail asks nothing');const n=d.actions().length;v.on.mail('p3');assert.equal(d.actions().length,n);
 // Leafed on: until it is known which mail that is, nothing is kept.
 v.on.mail(null);assert.equal(d.actions().length,n);d.press('Keep');assert.ok(!d.actions().some(a=>a.op==='keep'));
 v.on.mail('p4');assert.deepEqual(last(),{op:'show',id:last().id,ticket:one,mail:{print:'p4'}});
 d.press('Keep');assert.ok(!d.actions().some(a=>a.op==='keep'));
 const two=d.answer('Bees',mail(4,'Bees',60));assert.equal(d.live().length,1,'the view stays');
 assert.ok(d.els.spaceBody.textContent.includes('Bees'));
 d.press('Keep');assert.deepEqual([last().op,last().handle],['keep',two]);assert.deepEqual(d.lies(),['Home','Bees']);
 // Back at the first one it is not kept yet; both can be, and one taken out leaves the other.
 v.on.mail('p3');d.press('Keep');assert.equal(d.actions().filter(a=>a.op==='keep').at(-1).handle,one);assert.deepEqual(d.lies().sort(),['Bees','Home','Swifts']);
 d.press('Kept');assert.deepEqual(d.lies(),['Home','Bees']);
 // Opened again after another one was leafed to it is that mail again.
 {
 const d=desk(),wish={ticket:'t',identity:'box#p3',at:{line:90},words:[],mail:{print:'p3'}};d.Space.show(wish);d.answer('Swifts',mail(3,'Swifts',30));
 const v=d.views.at(-1);v.on.mail('p3');v.on.mail(null);v.on.mail('p4');d.answer('Bees',mail(4,'Bees',60));
 d.Space.show(wish);assert.notEqual(d.views.at(-1),v);assert.equal(d.views.at(-1).file.mail,'p3');assert.ok(!d.els.spaceBody.textContent.includes('Bees'));
 }
});
test('while kept files are looked at, the button with the name of the Space stays the one that is pressed',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','A.pdf'),kept('s:2','B.pdf')]}),button=()=>d.els.spaceTabs.children[0],was=button();
 for(const [h,n] of [['s:1','A.pdf'],['s:2','B.pdf']])d.Space.received({file:kept(h,n,{state:'gone'})});
 assert.equal(d.left.ground.files.map(f=>f.state).join(),'gone,gone');assert.equal(button(),was);
 d.Space.listing({current:1,spaces:[{id:1,name:'House'}],files:[]});assert.equal(d.els.spaceTabs.textContent,'House');
});
test('kept files that are looked at again are drawn only when something changed in sight',()=>{
 const elsewhere=more=>kept('s:2','B.pdf',{space:2,...more}),here=more=>kept('s:1','A.pdf',more),d=desk({current:1,spaces:[{id:1,name:'Home'},{id:2,name:'Two'}],files:[here(),elsewhere()]});
 const drawn=file=>{const was=d.left.ground;d.Space.received({file});return d.left.ground!==was};
 assert.equal(drawn(here()),false,'as it was');assert.equal(drawn(elsewhere({state:'gone'})),false,'in another Space');
 assert.equal(drawn(here({about:'What it says'})),true);assert.equal(drawn(here({state:'gone'})),true);
 d.press('Home');d.press('Two');assert.equal(d.left.ground.files.map(f=>f.handle+f.state).join(),'s:2gone','seen as it is once that Space is chosen');
});
test('a card opened while the kept files are still looked at is asked for at once',()=>{
 const card=kept('s:1','one.pdf',{state:'checking'}),d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[card]});
 d.Space.openFile('s:1');assert.deepEqual(said(d.actions().at(-1)),{op:'check',handle:'s:1'});
 d.Space.openFile('s:1');assert.equal(d.actions().filter(a=>a.op==='check').length,1,'once');
});
test('a kept mail opens at itself, not where its line was when it was read',()=>{
 const card=kept('s:1','Swifts',{...mail(3,'Swifts',44),view:{v:1,form:'text',line:30,top:0,zoom:0}}),d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[card]});
 d.Space.openFile('s:1');const v=d.views.at(-1);assert.deepEqual([v.file.at.line,v.file.state],[44,null]);
});
test('a file kept for a lost card becomes that card, and with other contents a card of its own',()=>{
 const card=kept('s:1','old.pdf',{state:'gone'}),start={current:1,spaces:[{id:1,name:'Home'}],files:[card]};
 let d=desk(start);d.open('new.pdf');const found=d.Space.file('s:11');d.press('Keep');assert.equal(found.space,1);
 d.Space.listing({trouble:null,...start,files:[kept('s:1','new.pdf')],mended:[{from:'s:11',to:'s:1'}]});
 assert.deepEqual(d.lies(),['Home','new.pdf']);assert.deepEqual(d.live(),['new.pdf']);assert.deepEqual([...d.Space.status().shown],['i-new.pdf']);assert.equal(d.Space.front().handle,'s:1');
 assert.ok(d.els.spaceUndo.textContent.includes('Found again'));
 d=desk(start);d.Space.openFile('s:1');d.press('Search for it');d.open('else.pdf');d.press('Keep');
 assert.deepEqual(d.lies().sort(),['Home','else.pdf','old.pdf'],'a card of its own');
 assert.throws(()=>d.press('Use it for “old.pdf”'),undefined,'it can not be given another file');
});
// Cards that lost their files, and where the index has those now.
const at=(folder,name,more={})=>({name,parent:'/d/'+folder,full:'/d/'+folder+'/'+name,earlier:false,...more});
const strays=(...all)=>({trouble:null,current:1,spaces:[{id:1,name:'Home'},{id:2,name:'Two'}],files:all.map(([name,found,more={}],i)=>kept('s:'+(i+1),name,{state:found===undefined?'same':'gone',elsewhere:found||null,...more}))});
const follows=d=>said(d.actions().filter(a=>a.op==='follow').map(a=>a.cards));
test('files of lost cards that lie elsewhere now are offered in one line, and one press is one step',()=>{
 const d=desk(strays(['a.pdf',at('2025','a.pdf')],['b.pdf',at('2025','b.pdf')],['c.pdf',null],['d.pdf'])),bar=d.els.spaceUndo;
 assert.equal(bar.textContent,'2 files were found again in “2025”Use them thereNot now');
 assert.deepEqual([...bar.children].slice(0,2).map(n=>n.dataset.tip),['/d/2025','/d/2025'],'the whole place, also for the keyboard');
 const n=d.actions().length;d.press('Use them there');assert.deepEqual(follows(d),[['s:1','s:2']]);assert.equal(d.actions().length,n+1);assert.equal(bar.hidden,true);
 for(const [h,name] of [['s:1','a.pdf'],['s:2','b.pdf']])d.Space.received({file:kept(h,name,{full:'/d/2025/'+name,elsewhere:null})});
 d.Space.received({followed:{cards:2,left:0}});assert.equal(bar.textContent,'Found again: 2 filesUndo');d.press('Undo');assert.equal(d.actions().at(-1).op,'undo');
 // Taken back they are lost once more. Who did that is not asked again.
 d.Space.listing(strays(['a.pdf',at('2025','a.pdf')],['b.pdf',at('2025','b.pdf')]));assert.equal(bar.hidden,true);
});
test('where they are now is said in few words, the rest on pointing',()=>{
 const line=(...all)=>{const bar=desk(strays(...all)).els.spaceUndo;return !bar.children.length?null:[bar.children[0].textContent,bar.children[0].dataset.tip,bar.children[1].textContent]};
 assert.deepEqual(line(['a.pdf',at('2025','a.pdf')]),['1 file was found again in “2025”','/d/2025/a.pdf','Use it there']);
 assert.deepEqual(line(['a.pdf',at('A','Letter.pdf')]),['1 file was found again as “Letter.pdf”','/d/A/Letter.pdf','Use it there']);
 assert.deepEqual(line(['a.pdf',at('2025','a.pdf')],['b.pdf',at('Old','b.pdf')]),['2 files were found again in 2 folders','/d/2025\n/d/Old','Use them there']);
 // A card and words out of the same file are one file.
 assert.equal(line(['a.pdf',at('2025','a.pdf')],['a.pdf',at('2025','a.pdf'),{excerpt:true,passage:words}])[0],'1 file was found again in “2025”');
 assert.equal(line(['Inbox',at('Old','Inbox'),{mail:{print:'p1',subject:'Swifts'}}],['Inbox',at('Old','Inbox'),{mail:{print:'p2',subject:'Terns'}}])[0],'2 mails were found again in “Old”');
 assert.equal(line(['a.pdf',null]),null,'nothing found, nothing said');
});
test('put away, the line comes back only with other files',()=>{
 const one=['a.pdf',at('2025','a.pdf')],d=desk(strays(one)),bar=d.els.spaceUndo;d.press('Not now');assert.equal(bar.hidden,true);assert.deepEqual(follows(d),[]);
 // The next check takes it off and finds it anew.
 d.Space.listing(strays(['a.pdf',null]));d.Space.listing(strays(one));assert.equal(bar.hidden,true);
 d.Space.listing(strays(one,['b.pdf',at('2025','b.pdf')]));assert.match(bar.textContent,/^1 file was found again in “2025”/u);d.press('Use it there');assert.deepEqual(follows(d),[['s:2']]);
 d.Space.listing(strays(['a.pdf',at('Archive','a.pdf')]));assert.match(bar.textContent,/in “Archive”/u,'and at another place it is another find');
 // It is about the Space in front.
 d.Space.choose(2);assert.equal(bar.hidden,true);d.Space.choose(1);assert.equal(bar.hidden,false);
});
test('a lost card offers the place its file has now, before the search',()=>{
 const d=desk(strays(['a.pdf',at('2025','a.pdf')]));d.press('Not now');
 const note=d.Space.lostNote('s:1');assert.equal(note.children[0].textContent.split('. It')[0],'Moved or deleted');
 const acts=note.children[1].children;assert.deepEqual(acts.map(b=>b.textContent),['Use it there','Search for it']);assert.equal(acts[0].dataset.tip,'/d/2025/a.pdf');
 acts[0].click();assert.deepEqual(follows(d),[['s:1']]);
 d.Space.cardMenu('s:1',['s:1'],5,5);const first=d.els.canvasShell.up.all().findLast(n=>n.classList.contains('spaceMenu')).children[0];
 assert.deepEqual([first.attrs['aria-label'],first.dataset.tip],['Use it there','/d/2025/a.pdf']);d.press('Use it there');assert.equal(follows(d).length,2);
 const other=desk(strays(['a.pdf',null]));assert.deepEqual(other.Space.lostNote('s:1').children[1].children.map(b=>b.textContent),['Search for it']);
 other.Space.cardMenu('s:1',['s:1'],5,5);assert.throws(()=>other.press('Use it there'));
});
test('an earlier version is offered on its card alone, and by that name',()=>{
 const d=desk(strays(['a.pdf',at('Backup','a.pdf',{earlier:true})]));assert.equal(d.els.spaceUndo.textContent,'');
 const note=d.Space.lostNote('s:1');assert.match(note.children[0].textContent,/^Moved or deleted\. An earlier version is in “Backup”/u);assert.equal(note.children[1].children[0].textContent,'Use the earlier version');
 d.Space.cardMenu('s:1',['s:1'],5,5);d.press('Use the earlier version');assert.deepEqual(follows(d),[['s:1']]);
});
test('what could not go on is said, and asked about once it is found anew',()=>{
 const both=[['a.pdf',at('2025','a.pdf')],['b.pdf',at('2025','b.pdf')]],d=desk(strays(...both)),bar=d.els.spaceUndo;d.press('Use them there');
 d.Space.received({file:kept('s:1','a.pdf',{full:'/d/2025/a.pdf',elsewhere:null})});d.Space.received({followed:{cards:1,left:1}});
 assert.equal(bar.textContent,'Found again: 1 file. 1 file has changed or moved sinceUndo');d.press('Undo');
 d.Space.listing(strays(['a.pdf'],['b.pdf',null]));d.Space.listing(strays(['a.pdf'],both[1]));assert.match(bar.textContent,/^1 file was found again in “2025”/u);
 d.press('Use it there');d.Space.received({followed:{cards:0,left:1}});assert.equal(d.told.at(-1),'1 file has changed or moved since');assert.equal(d.actions().at(-1).op,'list');
});
test('a new Space is named and then the search has the keyboard; renamed, the button that led there',()=>{
 const home1=()=>({id:1,name:'Home'}),start=()=>({current:1,spaces:[home1()],files:[]}),more=()=>({current:2,spaces:[home1(),{id:2,name:'Space 2'}],files:[]});
 const name=(d,v,key)=>{const n=d.els.spaceTabs.querySelector('.spaceName');n.value=v;n.fire('input');n.fire('keydown',{key})},home=d=>d.document.activeElement===d.els.spaceTabs.querySelector('.home');
 for(const key of ['Enter','Escape']){
  const d=desk(start());d.press('Home');d.press('New Space');d.Space.listing({trouble:null,...more()});name(d,'Taxes',key);
  assert.equal(d.left.field,1,key);assert.equal(d.els.spaceTabs.textContent,key==='Enter'?'Taxes':'Space 2');
  d.press(d.els.spaceTabs.textContent);d.press('Rename');name(d,'Bank',key);assert.equal(d.left.field,1);assert.ok(home(d),'where they came from');
 }
});
test('the half typed name of a Space is told as the change it would be, and is no change yet',()=>{
 const d=desk(two);d.press('Class 7b');d.press('Rename');const n=d.els.spaceTabs.querySelector('.spaceName'),last=()=>said(d.actions().at(-1));
 n.value='Class 8';n.fire('input');assert.deepEqual(last(),{op:'typing',action:{op:'rename',space:1,name:'Class 8'}});
 n.fire('keydown',{key:'Escape'});assert.deepEqual(last(),{op:'typing',action:null});assert.ok(!d.actions().some(a=>a.op==='rename'));
});
test('looking for a file that is gone puts the keyboard into the search',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','old.pdf',{state:'gone'})]});d.Space.openFile('s:1');const n=d.left.field||0;d.press('Search for it');assert.equal(d.left.field,n+1);
});
test('cards are copied in the order they are read, files and passages alike',()=>{
 const slip=(n,w)=>kept('s:'+n,'one.pdf',{excerpt:true,passage:{words:w}}),d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf'),slip(3,'First'),slip(4,'Second')]});
 d.left.reading=list=>[...list].sort();d.Space.copy(['s:2','s:1']);assert.deepEqual(said(d.actions().at(-1)),{op:'copy',cards:['s:1','s:2']});
 const copied=[];d.run('globalThis').copyText=t=>copied.push(t);d.run('copyText=globalThis.copyText');d.Space.copy(['s:4']);assert.deepEqual(copied,['“Second” (one.pdf)'],'one alone, as before');
 // Several of them come under the headings of their groups, which the native side knows.
 d.Space.copy(['s:4','s:3']);assert.deepEqual(said(d.actions().at(-1)),{op:'copy',cards:['s:3','s:4']});assert.equal(copied.length,1);
});
test('moved cards take the free place found for them, and the whole group goes as one',()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'},{id:2,name:'Work'}],files:[...['one','two','three'].map((n,i)=>kept('s:'+(i+1),n+'.pdf')),kept('s:4','four.pdf',{space:2})],
  groups:[{id:'g:1',space:1,name:'A',cards:['s:1','s:2']},{id:'g:2',space:2,name:'B',cards:['s:4']},{id:'g:3',space:1,name:'C',cards:['s:3']}],
  links:[{id:'l:1',space:1,from:'g:1',to:'s:2',word:''},{id:'l:2',space:1,from:'s:1',to:'s:3',word:''}]});
 d.Space.cardMenu('s:1',['s:1','s:2'],5,5);d.press('Move to Work');const [list,there,tied]=d.left.settled;
 assert.deepEqual(said([list.map(f=>f.handle),there.map(f=>f.handle),tied]),[['s:1','s:2'],['s:4'],[['s:1','s:2'],['s:4']]]);
 assert.deepEqual(said(d.actions()).flatMap(a=>a.actions||a).filter(a=>a.op==='keep').map(a=>[a.op,a.space,a.spot.x]),[['keep',2,7],['keep',2,7]]);
 d.press('Home');d.press('Work');assert.deepEqual([d.left.ground.groups.map(g=>g.id),d.left.ground.links.map(l=>l.id)].flat().sort(),['g:1','g:2','l:1'],'seen there at once');
 d.press('Work');d.press('Home');assert.deepEqual(d.left.ground.groups.map(g=>g.id),['g:3']);
});
test('a long name on the button of the Spaces keeps its end, and all of it is told where it is cut',()=>{
 const long='Harbour Clinic – offers, orders, invoices, reminders 2',d=desk({current:1,spaces:[{id:1,name:long}],files:[]}),home=d.els.spaceTabs.querySelector('.home'),name=home.children[0];
 assert.equal(name.dataset.whole,long);home.onpointerenter();assert.equal(home.dataset.tip,'Your Spaces');
 name.scrollWidth=900;name.clientWidth=200;home.onpointerenter();assert.equal(home.dataset.tip,long);
});
test('a press on the ground beside the one open file closes it, and Back brings it; of two files both stay',async()=>{
 const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf')]});const ground=()=>d.run('Files').leaveOne();
 ground();assert.deepEqual(d.live(),[]);d.Space.openFile('s:1');ground();assert.deepEqual(d.live(),[]);
 await d.Steps.back();assert.deepEqual(d.live(),['one.pdf']);
 d.beside();d.press('two.pdf');assert.equal(d.live().length,2);ground();assert.equal(d.live().length,2);
});
const saver=()=>{const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[kept('s:1','one.pdf')]});return Object.assign(d,{asked:()=>said(d.sent.filter(m=>m.kind==='folder').map(m=>m.ask)),
 come:folder=>d.Space.received({folder}),shows:()=>d.els.spaceUndo.hidden?null:d.els.spaceUndo.textContent||null,
 offers:()=>{d.press('Home');const menu=d.document.body.querySelectorAll('.spaceMenu').at(-1).textContent;d.run('Menu').close();return menu.includes('Save as folder…')}})};
test('a Space is saved as a folder from its menu, and the page names only the Space',()=>{
 const d=saver();assert.ok(d.offers());d.press('Home');d.press('Save as folder…');assert.deepEqual(d.asked(),[{op:'save',space:1}]);assert.equal(d.shows(),null,'where it goes is asked first');
 d.Space.listing({current:1,spaces:[{id:1,name:'Home'}],files:[]});assert.ok(!d.offers(),'nothing to save');
});
test('the Space “How it works” is not offered as a folder',()=>{const d=saver();d.run('Guide.stands=()=>true');assert.ok(!d.offers())});
test('a folder that is being saved says how far it is and can be stopped, only once it takes a moment',async()=>{
 const d=saver();d.come({on:0});assert.equal(d.shows(),null);await tick(30);assert.equal(d.shows(),null);d.come({over:true,kept:true,as:null,count:1,of:1,stopped:false,missing:[],leftOut:0});assert.equal(d.shows(),'Saved 1 fileShow folderClose');d.press('Close');
 await tick(520);assert.equal(d.shows(),null,'and nothing later');
 d.come({on:0});await tick(520);assert.equal(d.shows(),'Saving the folder, 0 %Stop');d.come({on:41});assert.equal(d.shows(),'Saving the folder, 41 %Stop');
 d.come({over:true,kept:true,as:null,count:3,of:3,stopped:false,missing:[],leftOut:0});assert.equal(d.shows(),'Saved 3 filesShow folderClose');d.press('Show folder');assert.equal(d.shows(),null);assert.deepEqual(d.asked(),[{op:'show'}]);
});
test('no second folder is offered while one is saved',()=>{const d=saver();d.come({on:3});assert.ok(!d.offers());d.come({refused:'Nothing can be saved there. Choose another place.'});assert.equal(d.told.at(-1),'Nothing can be saved there. Choose another place.');assert.ok(d.offers())});
test('the end of saving a folder says what is not in it, by why, and counts what is left out',()=>{
 const d=saver(),end=more=>{d.come({over:true,kept:true,as:null,count:28,of:30,stopped:false,missing:[],leftOut:0,...more});const says=d.shows();if(says)d.press('Close');return says};
 assert.equal(end({as:'Home (2)'}),'Saved 28 files in “Home (2)”Show folderClose');assert.equal(end({count:0}),'Saved the overviewShow folderClose');
 assert.equal(end({missing:[['gone','a.pdf'],['full','b.pdf'],['changing','c.log'],['full','d.pdf']],leftOut:1}),'Saved 28 files. Moved or deleted: a.pdf. No room left there: b.pdf, d.pdf. Changed while it was copied: c.log. Left out of Search: 1 fileShow folderClose');
 assert.equal(end({count:0,kept:false,missing:[['away','a.pdf']]}),'Nothing was saved. Its folder can’t be reached: a.pdfClose');
});
test('a folder that was stopped is never called saved',()=>{
 const d=saver();d.come({over:true,kept:true,as:null,count:3,of:28,stopped:true,missing:[],leftOut:0});assert.equal(d.shows(),'Stopped. Only 3 of 28 files are in the folderShow folderClose');d.press('Close');
 d.come({over:true,kept:false,as:null,count:0,of:28,stopped:true,missing:[['gone','a.pdf']],leftOut:0});assert.equal(d.shows(),null);assert.equal(d.told.at(-1),'Stopped. Nothing was saved');
});
test('in a Space that goes by its months a kept file goes under its own, as one step, unless the hand says where',()=>{
 const months=space=>[{id:'g:1',space,name:'Feb 2024',cards:['s:1']},{id:'g:2',space,name:'Mar 2024',cards:['s:2']}];
 const start=(space=1)=>{const d=desk({current:1,spaces:[{id:1,name:'Home'},{id:2,name:'Other'}],files:[kept('s:1','one.pdf'),kept('s:2','two.pdf'),kept('s:3','low.pdf')],groups:months(space)});
  d.run("Surface.below=(f,cards)=>({spot:{x:7,y:cards.length,w:300,h:200},moves:[['s:3',{x:0,y:900,w:300,h:330}]]})");return d};
 const last=d=>JSON.parse(JSON.stringify(d.actions().findLast(a=>a.op==='many'||a.op==='keep')));
 const d=start();d.Space.keep({ticket:'t',identity:'i-new.pdf',day:'2024-03-09'});const h=d.answer('new.pdf');
 assert.deepEqual(last(d),{op:'many',actions:[{op:'keep',handle:h,space:1,spot:{x:7,y:1,w:300,h:200}},{op:'fit',actions:[{op:'join',group:'g:2',cards:[h]},{op:'spot',handle:'s:3',spot:{x:0,y:900,w:300,h:330}}]}]},'a card found again needs none of the last');
 assert.equal(d.Space.file('s:3').spot.y,900,'it makes room at once');
 // A mail says its day itself; a file without one, or of no month there, lies where there is room.
 const m=start();m.Space.keep({ticket:'t',identity:'i-m',mail:{print:'p'}});m.answer('m',{mail:{print:'p',subject:'Hi',from:'',date:'2024-02-03'}});assert.equal(last(m).actions[1].actions[0].group,'g:1');
 for(const day of [null,'2024-06-01']){const n=start();n.Space.keep({ticket:'t',identity:'i-new.pdf',day});n.answer('new.pdf');assert.equal(last(n).op,'keep',String(day))}
 const by=start();by.Space.keep({ticket:'t',identity:'i-new.pdf',day:'2024-03-09',spot:{x:50,y:60}});by.answer('new.pdf');assert.equal(last(by).op,'keep');assert.equal(last(by).spot.x,50);
 // Where the cards show their days it shows its own; where they don't, or it has said one, nothing is added.
 const dated=(n,more={})=>{const d=desk({current:1,spaces:[{id:1,name:'Home'}],files:[1,2,3,4].map(i=>kept('s:'+i,i+'.pdf',i<=n?{said:{day:'2024-01-0'+i}}:{}))});d.Space.keep({ticket:'t',identity:'i-new.pdf',day:'2024-03-09',...more});const h=d.answer('new.pdf');return {d,h}};
 const two=dated(2);assert.deepEqual(last(two.d).actions?.[0],{op:'day',handle:two.h,day:'2024-03-09'});assert.equal(last(two.d).actions[1].op,'keep');assert.equal(two.d.Space.file(two.h).said.day,'2024-03-09');
 assert.equal(last(dated(1).d).op,'keep','most cards show none');assert.equal(last(dated(4,{day:null}).d).op,'keep','no day of its own');
 const far=start(2);far.Space.keep({ticket:'t',identity:'i-new.pdf',day:'2024-03-09'});far.answer('new.pdf');assert.equal(last(far).op,'keep','the months of another Space');
});
