const assert=require('node:assert/strict');
const fs=require('node:fs');
const {join}=require('node:path');
const vm=require('node:vm');
const read=(a,b,f='search')=>{
  const source=fs.readFileSync(join(__dirname,'..','look',f+'.js'),'utf8');
  const start=source.indexOf(a),end=source.indexOf(b,start);
  assert(start>=0&&end>start,a);return source.slice(start,end);
};
// Exercise the actual Search command callers with ordinary response
// objects. No delayed process, native timing, index changes or original opens.
const pieces=[
  read('const current=', 'const routeName='),
  fs.readFileSync(join(__dirname,'..','clues.js'),'utf8').split('\n})();\n')[1],
  read('const attachQuestion=', 'const drawnRows='),
  read('function select(', 'function resizeDesk(')
].join('\n');
const elements=new Map(),adds=[],reads=[],notices=[];
const element=(label='')=>({
  label,children:[],dataset:{},append(...children){this.children.push(...children)},prepend(...children){this.children.unshift(...children)},
  replaceChildren(){this.children=[]},removeAttribute(){},setAttribute(){},addEventListener(){},remove(){},contains(){return false},querySelectorAll(){return []},
  getAttribute(){return null},querySelector(){return null},classList:{toggle(){},add(){},remove(){}},style:{setProperty(){}},
});
const $=id=>{
  if(!elements.has(id))elements.set(id,element(id));
  return elements.get(id);
};
const button=(label,click,kind="")=>Object.assign(element(label),{click,kind});
const list={mounted:new Map(),floor:element(),ranked:[],alike:[],looks:null,tiles:0,beyond:0,images:false,dry:0,cols:5,room:5,way:null,all:true,scope:'folders',stamp:'publication',id:1,index:0,stride:76};
const ctx=vm.createContext({Guide:{here:()=>false},searched:()=>ctx.status,searchable:()=>!!ctx.status?.folders.length,hear(){},
  assert,$,element,button,list,adds,reads,notices,window:{letterNativeBoot:false},recoverChoice:null,chooseAgain:false,clueTrial:null,opening:null,returningEmptyAction:null,
  focusedEmptyAction:()=>null,restoreEmptyAction(){},countAnnouncement:()=>'',
  input:{focus(){},setSelectionRange(a,z){this.range=[a,z]},removeAttribute(){},setAttribute(){}},
  results:Object.assign(element(),{scrollTop:0,clientHeight:512}),status:{scope:'folders'},innerWidth:1000,stage:element(),
  Layout:{open:()=>true,asked(){},settled(){},fit(){},rested(){},large:()=>false,wish:row=>({ticket:row.ticket,at:row.anchor?.sourceJump})},RowMenu:{wire(){},isOpen:()=>false},Space:{front:()=>null,mark(){},status:()=>({kept:[],shown:[]}),keep:wish=>adds.push([wish.ticket,wish.at])},
  evidence:row=>({best:row.anchor}),labelFor:row=>({topic:row.file.name}),
  document:{querySelector:()=>null,addEventListener(){}},look:{previews:true},folderTail:()=>'',namedResult:()=>'',keptMail:()=>null,Item:{first:()=>null,lost:()=>false},same:(a,b)=>a===b,openOriginal(){},
  glyph:(kind,label,click)=>Object.assign(element(label),{click}),sign:(kind,label,tip,click)=>Object.assign(element(label),{click}),Commands:{name:id=>id,tip:id=>id},make:()=>element(),icon:()=>element(),
  openButton:()=>({dataset:{},classList:{remove(){},add(){}}}),rect:()=>{},regexFor:()=>null,setRoute(){},
  cancelOpen(){},rememberView(){},resultSurface(){},updateResultsOpenIssue(){},explain(){},draw(){},
  visible:()=>true,rowTop:()=>0,more(){list.loads=(list.loads||0)+1},missing(){},
  announce(){},tell:s=>notices.push(s),deskClues:{matches(){}},
  mount:()=>element(),measure(){},inspect:row=>reads.push(row.ticket),
  askNow(){Object.assign(list,{waiting:true,index:0,rows:[],data:null});ctx.recoverChoice=null;ctx.chooseAgain=false},
});
vm.runInContext(require('./shipped.cjs').words+['move','results','rowtools','opened'].map(name=>fs.readFileSync(join(__dirname,'..','look',name+'.js'),'utf8').replace(/^'use strict';/u,'')).join('\n')+pieces+`
wireResults();
const file=(ticket,identity,version,sourceJump)=>({
  ticket,file:{identity,version,name:'Sketch.txt',full:'/'+identity+'/Sketch.txt'},
  anchor:{line:4,offset:15,sourceJump}
});
const wanted=file('active-a','upstairs','r2','evidence-a');
const other=file('active-b','downstairs','r2','evidence-b');
const held=file('held-h','kitchen','r7','evidence-h');
const choice={identity:wanted.file.identity,version:wanted.file.version,position:1,at:'page-view'};
const page=(rows,from=0,more=false,at='page-view')=>{
  accept({id:1,kind:'search',data:{from,next:from+rows.length,hits:rows,more,at}});
};
// Enter reads the chosen result; without a choice there is nothing to read and no button.
const offered=()=>rowTools.children.length>0,read=()=>{if(current())inspect(current())};
// Keep in the Space: the first action of the row.
const space=()=>rowTools.children.find(b=>b.dataset.resultAction==='keep');
function begin(prior=choice){
  recoverChoice=null;chooseAgain=false;commandState=[];list.loads=0;
  Object.assign(list,{held,rows:[],ranked:[],tiles:0,way:null,index:0,question:'lake gate marked',mounted:new Map(),floor:element(),paging:false});
  adds.length=reads.length=notices.length=0;
  clueTrial={before:'lake gate marked',from:10,to:16,choice:prior};
  undoClue();
  assert.equal(input.value,'lake gate marked');
}
begin();
page([other],0,true);
assert.equal(list.loads,1);
assert.equal(current(),null);
assert.equal(offered(),false);
assert.equal(space(),undefined);
assert.equal(reads.length,0);
assert.equal(adds.length,0);
page([wanted],1);
assert.equal(current(),wanted);
assert.equal(reads.length,0);
assert.equal(adds.length,0);
assert.ok(offered());read();
assert.equal(JSON.stringify(reads),JSON.stringify(['active-a']));
space().click();
assert.equal(JSON.stringify(adds),JSON.stringify([['active-a','evidence-a']]));

begin();
page([other],0,true);
assert.ok(returningToChoice());
select(0);
assert.ok(offered());read();space().click();
page([wanted],1);
assert.equal(current(),other);
assert.equal(JSON.stringify(reads),JSON.stringify(['active-b']));
assert.equal(JSON.stringify(adds),JSON.stringify([['active-b','evidence-b']]));
assert.equal(list.held,held);

begin();page([other],0,true);
$('location').children.find(b=>b.kind==='jump cut').click();
assert.equal(JSON.stringify(reads),JSON.stringify(['held-h']));
page([wanted],1);
assert.equal(current(),null);
assert.equal(offered(),false);
assert.equal(reads.length,1);

begin();
page([other],0,true);
accept({id:1,kind:'searchError',message:'Search interrupted'});
assert.equal(current(),null);
assert.match(notices[0],/finish restoring/);
assert.equal(offered(),false);
select(0);assert.equal(current(),other);assert(offered());

begin();
page([file('new-at-same-path',wanted.file.identity,'r3','new-evidence')]);
assert.equal(current(),null);
assert.match(notices[0],/has changed[.] Choose one again/);
assert.equal(offered(),false);

begin({...choice,version:null});
page([file('new-snapshot',wanted.file.identity,null,'unknown')],0,false,'fresh-view');
assert.equal(current(),null);
assert.equal(offered(),false);

begin(null);
page([other]);
assert.equal(current(),other);
assert.ok(offered());read();
assert.equal(JSON.stringify(reads),JSON.stringify(['active-b']));
`,ctx,{filename:'split-clue-caller'});
console.log('Split clue callers: 7 cases (pending, exact return, explicit first, held, interrupted, changed/versionless, ordinary) passed');
