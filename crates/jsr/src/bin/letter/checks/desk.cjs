// The files that stay and the files that are open, alone: the Space without the rest of the window.
// A small stand-in answers as shelf.rs does; the steps are the real ones. JSR_SPACE_PLANT names a fault. Owner: shared.
const assert=require('node:assert/strict');
const vm=require('node:vm');
const {Node,page}=require('./dom.cjs');
const shipped=require('./shipped.cjs');
module.exports=plants=>{
const loaded=shipped.some(...shipped.speech,'look/base.js','look/tips.js','look/parts.js','look/commands.js','look/item.js','look/properties.js','look/steps.js','look/shelf.js','look/guide.js','look/files.js','look/made.js','look/space.js','look/passages.js').map(f=>[f,shipped.read(f)]);
if(process.env.JSR_SPACE_PLANT){
 const [before,after,file]=plants[process.env.JSR_SPACE_PLANT]||[],one=loaded.find(([f])=>f===file);
 assert.ok(before&&one[1].split(before).length===2,'known, unique mutation');one[1]=one[1].split(before).join(after);
}
const tick=(ms=0)=>new Promise(done=>setTimeout(done,ms));
function desk(saved={current:1,spaces:[{id:1,name:'Home'}],files:[]}){
 const {els,document}=page(['work','canvasShell','spaceTabs','spaceTrouble','spaceStage','spaceBody','spacePair','spaceUndo','canvasUndo','canvasRedo','canvasArrange','canvasSort','canvasGround','canvasWorld','spaceTake']);
 els.spaceTrouble.hidden=true;const field=new Node('input'),ask=document.querySelector?.bind(document);field.value='';document.querySelector=q=>q==='.search input'?field:ask?.(q)||null;
 const sent=[],views=[],told=[],heard={},window={ipc:{postMessage:m=>sent.push(JSON.parse(m))},addEventListener:(k,f)=>(heard[k]??=[]).push(f),removeEventListener(){}},left={question:'',calls:[],wide:false,went:[]};
 const FileView={quiet(){left.quiet=(left.quiet||0)+1},shows:kind=>kind!=='docx',open(host,file,on){
  const v={file,on,open:true,element:new Node('div'),at:file.state,words:w=>{file.words=w},go(a){v.at=a},chosen:()=>left.marked||null,state:()=>v.at||{v:1,form:'pages',page:file.at?.page||1,top:0,zoom:0},focus(){v.focused=true},renew(){v.renewed=(v.renewed||0)+1},close(){v.open=false;left.torn||=!!left.pairs?.some(p=>p.open&&p.of.includes(file.name))}};
  views.push(v);return v},
  pair(a,b,{first=false}={}){const p={of:[a.file.name,b.file.name],first,open:true,element:new Node('div'),close(){p.open=false;p.element.remove()}};left.pairs=[...left.pairs||[],p];return p}};
 const Layout={wide(on){if(on!==undefined)left.wide=on;return left.wide},fold:()=>left.calls.push('fold'),seek:()=>left.calls.push('seek'),known:()=>left.calls.push('known'),sheets(){},sheet:()=>({}),room:()=>({}),
  view:()=>({question:left.question,route:'files',clues:{},chosen:null,scroll:0}),async restore(v){left.question=v.question}};
 const Surface={turns(any){left.turns=any},stands:()=>left.unseen!==true,byDays(){left.laid=(left.laid||0)+1;left.of=left.drawn;return left.ground.files.map((f,i)=>[f.handle,{x:i*10,y:0,w:300,h:176}])},draw(now){left.ground=now;left.drawn=now.files.map(f=>f.state)},stale(){},beside:h=>{left.beside=h},refit(){},look(){},focus:h=>{left.at=h;return left.ground.files.some(f=>f.handle===h)},reveal:h=>{left.pointed=h;return true},free:f=>({x:0,y:0,w:300,h:f.excerpt?120:236}),picked:()=>left.picked||[],unpick(){left.picked=[]},pick(){},all(){},among:(list,...more)=>{left.settled=[list,...more];return list.map(f=>({...f.spot,x:f.spot.x+7}))},reading:list=>left.reading?.(list)||list,arrange(fresh=[]){window.Space.moved(left.ground.files.map((f,i)=>[f.handle,{x:i*344,y:0,w:300,h:236}]),fresh.map(g=>({op:'group',...g})));return ()=>{left.back=(left.back||0)+1}}};
 const Flight={enter:(f,pane,card)=>left.went.push(['open',f.name,card||null]),leave:(f,pane,card)=>left.went.push(['close',f.name,card||null]),arrive:f=>{(left.came??=[]).push(f.name||f.handle);return false},off(){}};
 const clock={now:1000};
 const c=vm.createContext({window,document,status:null,console,Cards:{faceOf:(f,s)=>({page:s.page})},$:id=>els[id]||null,tell:m=>told.push(m),getSelection:()=>null,FileView,Layout,Surface,Flight,Places:{wireSheet(){},pair:()=>c.innerWidth>=1300},Move:{often:f=>()=>{if(left.frame)left.frame=f;else f()},fade(n){left.faded=[...left.faded||[],n]}},list:{held:null,holdNext:null},isHeld:r=>!!c.list.held&&r.file.identity===c.list.held.file.identity,calledOf:r=>r.file.name,announce(){},toolsForReader(){},commands(){},setTimeout:(f,ms)=>{const t=setTimeout(f,ms);if(ms>1000)t.unref();return t},clearTimeout,queueMicrotask,Promise,performance:{now:()=>clock.now},innerWidth:1600,innerHeight:950});
 for(const [,text] of loaded){vm.runInContext(text,c);Object.assign(c,{Steps:window.Steps,Guide:window.Guide,Space:window.Space,Passages:window.Passages,Made:window.Made,tell:m=>{if(m)told.push(m)}})}
 const Space=window.Space,said=vm.runInContext('heard',c);
 // What shelf.rs says, as the tests call it.
 Object.assign(Space,{received:d=>said('space',d),listing:d=>said('spaces',d),trouble:d=>said('spaceTrouble',d)});
 Space.init({icon:()=>new Node('svg'),next:()=>900,keeper:f=>f.type==='pst'?{words:'Open it there.',subject:f.mail?.subject,mail:!!f.mail}:null,send:m=>sent.push(m),tell:m=>told.push(m),field(){left.field=(left.field||0)+1},announce(){},keepEnd:(n,name)=>{n.dataset.whole=name}});
 if(saved)Space.listing({trouble:null,...saved});
 let n=10;
 const actions=()=>sent.filter(m=>m.kind==='space').map(m=>m.action);
 const file=(handle,name,more={})=>({handle,identity:'i-'+name,name,parent:'/d/'+(more.in||'A'),full:'/d/'+(more.in||'A')+'/'+name,canOpen:true,type:'pdf',state:'same',space:null,spot:null,view:null,...more});
 const answer=(name,more={})=>{const id=actions().findLast(a=>a.op==='show').id;const got=file('s:'+(++n),name,more);Space.received({id,file:got});return got.handle};
 const open=(name,more={})=>{Space.show({ticket:'t',identity:'i-'+name,at:more.at||null,words:more.words||[]});return answer(name,more)};
 const live=()=>views.filter(v=>v.open).map(v=>v.file.name);
 // The Space chosen, and the files that lie in it.
 const lies=()=>[els.spaceTabs.textContent,...(left.ground?.files||[]).filter(f=>!f.excerpt).map(f=>{const l=left.ground.labels.get(f);return l.name+l.more})];
 const card=name=>Space.openCard(left.ground.files.find(f=>f.name===name&&!f.excerpt).handle);
 const press=name=>{const all=els.canvasShell.up.all(),over=all.findLast(n=>n.classList.contains('spaceMenu'));
  // An open menu lies over the rest.
  const b=[...(over?.all()||[]),...all].find(b=>b.name==='button'&&!hidden(b)&&(b.textContent===name||b.attrs['aria-label']===name));assert.ok(b,'a button '+name);b.click()};
 const hidden=b=>{for(;b;b=b.up)if(b.hidden)return true;return false};
 const beside=()=>{press('More for this file');press('Compare with another file')};
 const says=()=>els.spaceTrouble.textContent+' '+els.spaceBody.textContent;
 return {Space,window,Passages:window.Passages,Steps:window.Steps,els,document,sent,actions,views,left,field,wide(w){c.innerWidth=w;for(const f of heard.resize||[])f()},run:t=>vm.runInContext(t,c),told,clock,file,answer,open,live,lies,card,press,beside,says,search(q){left.question=q;window.Steps.note()}};
}
const kept=(handle,name,more={})=>({handle,identity:'i-'+name,name,parent:'/d/A',full:'/d/A/'+name,canOpen:true,type:'pdf',state:'same',space:1,spot:{x:0,y:0,w:300,h:330},view:null,...more});
const words={words:'I reported my card lost.',before:'Dear all, ',after:' Ruth',page:3};
return {desk,tick,Node,kept,words};
};
