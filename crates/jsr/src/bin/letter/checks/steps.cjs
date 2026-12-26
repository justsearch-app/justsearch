// Back and forward as a person uses them, without a window.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {join}=require('node:path');
const test=require('node:test');
const vm=require('node:vm');
let source=fs.readFileSync(join(__dirname,'..','look','steps.js'),'utf8');
const plants={
 'steps-forget-where':["if(place(seen)===place(steps[at]))steps[at]={...seen,jump:steps[at].jump};",""],
 'steps-keep-forward':["[...steps.slice(0,at+1),step]","[...steps,step]"],
 'steps-note-on-return':["function note(instead){\n  if(!host||going)return;","function note(instead){\n  if(!host)return;"],
 'steps-hold-files':["if(!left.has(handle))host.drop(handle);",";"],
 'steps-the-same-again':["{touch();return;}","{}"],
 'steps-jump-from-nowhere':["steps[at]={...steps[at],passing:put(seen.passing,before)}","steps[at]={...steps[at],passing:seen.passing}"],
 'steps-each-match-a-step':["steps[at].jump===there","false"],
 'steps-jump-in-the-wrong-file':["handle&&p.beside?.handle===handle","false"],
 'steps-skip-what-lies-over':["if(by<0&&host.uncover?.())return true;",""],
 'steps-show-the-first-press':["()=>mine===turn),enough","()=>true),enough"],
};
if(process.env.JSR_STEPS_PLANT){
 const [before,after]=plants[process.env.JSR_STEPS_PLANT]||[];
 assert.ok(before&&source.split(before).length===2,'known, unique mutation');source=source.replace(before,after);
}
function desk(early=false){
 const window={},here={question:'',scroll:0,passing:null,space:1},dropped=[],shown=[];
 vm.runInNewContext(source,{window,setTimeout,clearTimeout,Promise});
 const host={list:()=>({question:here.question,route:'files',clues:{},chosen:null,scroll:here.scroll}),
  passing:()=>here.passing&&{...here.passing},space:()=>here.space,drop:handle=>dropped.push(handle),changed(){},
  async restore(step,wanted){
   await new Promise(done=>setTimeout(done,1));if(!wanted())return;
   // The list stands before the file does, and says so.
   Object.assign(here,{question:step.list.question,scroll:step.list.scroll});if(early)window.Steps.note();
   Object.assign(here,{passing:step.passing,space:step.space});
   shown.push(step.list.question);window.Steps.note();
  }};
 window.Steps.init(host);
 const search=question=>{Object.assign(here,{question,scroll:0});window.Steps.note();};
 const open=(handle,page=1)=>{window.Steps.touch();here.passing={handle,identity:handle,state:{page}};window.Steps.note();};
 return {host,steps:window.Steps,here,dropped,shown,search,open};
}
test('back returns to the search and the file that stood there, at its place',async()=>{
 const d=desk();
 d.search('hamburg');d.here.scroll=340;d.open('s:1');
 d.here.passing.state={page:9};d.steps.touch();
 d.search('boiler');d.open('s:2');
 assert.equal(await d.steps.back(),true);
 assert.deepEqual([d.here.question,d.here.passing.handle],['boiler','s:1']);
 await d.steps.back();
 assert.deepEqual([d.here.question,d.here.passing.state.page],['hamburg',9]);
 await d.steps.back();
 assert.deepEqual([d.here.question,d.here.scroll,d.here.passing],['hamburg',340,null]);
 await d.steps.back();assert.equal(d.here.question,'');
 assert.equal(d.steps.can().back,false);assert.equal(await d.steps.back(),false);
 for(let i=0;i<4;i++)await d.steps.forward();
 assert.deepEqual([d.here.question,d.here.passing.handle,d.steps.can().forward],['boiler','s:2',false]);
});
test('something new after going back ends the way forward and gives its files back',async()=>{
 const d=desk();
 d.search('one');d.open('s:1');d.open('s:2');
 await d.steps.back();await d.steps.back();
 assert.deepEqual(d.dropped,[]);
 d.search('two');
 assert.equal(d.steps.can().forward,false);
 assert.deepEqual(d.dropped,['s:1','s:2']);
});
test('scrolling and reading on is no step, a jump inside the file is one',async()=>{
 const d=desk();
 d.search('one');d.open('s:1',1);
 for(const page of [2,3,4]){d.here.passing.state={page};d.steps.touch();d.steps.note();}
 const before={page:4},after={page:30};
 d.here.passing.state=after;d.steps.jumped(before,after);
 await d.steps.back();assert.equal(d.here.passing.state.page,4);
 await d.steps.back();assert.equal(d.here.passing,null,'pages read on are not steps');
 const e=desk();e.search('one');e.open('s:1',4);let at=4;for(const to of [30,41,55]){e.here.passing.state={page:to};e.steps.jumped({page:at},{page:to});at=to;e.steps.touch()}
 await e.steps.back();assert.equal(e.here.passing.state.page,4,'one press leads out of a row of matches');
 await e.steps.forward();assert.equal(e.here.passing.state.page,55);
});
test('a list that stands before its file does is no step of its own',async()=>{
 const d=desk(true);
 d.search('one');d.open('s:1');d.here.passing=null;d.search('two');
 await d.steps.back();
 assert.deepEqual([d.here.question,d.here.passing?.handle],['one','s:1']);
 assert.equal(d.steps.can().forward,true,'the way forward stays');
});
test('back first leaves what lies over an open file',async()=>{
 const d=desk();d.search('one');d.open('s:1');let over=true;d.host.uncover=()=>{const was=over;over=false;return was};
 await d.steps.back();assert.deepEqual([d.here.passing?.handle,d.steps.can().forward],['s:1',false]);
 await d.steps.back();assert.equal(d.here.passing,null);
 over=true;await d.steps.forward();assert.deepEqual([d.here.passing.handle,over],['s:1',true]);
});
test('several quick presses bring back only the last one',async()=>{
 const d=desk();
 for(const question of ['one','two','three'])d.search(question);
 await Promise.all([d.steps.back(),d.steps.back()]);
 assert.deepEqual(d.shown,['one']);
 assert.equal(d.steps.can().forward,true);
});
test('at most a hundred steps are held',async()=>{
 const d=desk();
 for(let i=1;i<=130;i++)d.open('s:'+i);
 let back=0;while(await d.steps.back())back++;
 assert.equal(back,99);assert.equal(d.here.passing.handle,'s:31');
});

test('a jump in the file beside goes back in that file, not in the first',async()=>{
 const d=desk();d.open('s:1',3);
 d.here.passing={...d.here.passing,beside:{handle:'s:2',state:{page:5}}};d.steps.note();
 d.steps.jumped({page:5},{page:8},'s:2');d.here.passing.beside={handle:'s:2',state:{page:8}};
 await d.steps.back();
 assert.deepEqual([d.here.passing.state.page,d.here.passing.beside.state.page],[3,5]);
 await d.steps.back();assert.equal(d.here.passing.beside,undefined);
});
