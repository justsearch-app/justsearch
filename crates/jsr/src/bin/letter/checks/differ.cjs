// Two files beside each other: what is different in them, and both sides going together. No browser or test dependency.
// node --test crates/jsr/src/bin/letter/checks/differ.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),vm=require('node:vm');
let js=require('./scripts.cjs')('differ','pair');
// Fault injection here mutates the test copy in memory, never the shipped asset.
const plants={
 'opens-at-no-difference':["if(begins&&v.lead<0&&","if(false&&"],
 'opens-over-the-hand':["if(begins&&v.lead<0&&","if(begins&&"],
 'found-words-loud-beside':["x.element?.classList.add('fvPaired')","0"],
 'numbers-of-no-weight':["return loose?k.toLowerCase():k}","return (loose?k.toLowerCase():k).replace(/^\\p{N}+$/u,'#')}"],
 'line-ends-count':["if(how.loose||how.exact||gap","if(how.lines&&gap==='\\n')row.after[i]=id('\\0n');if(how.loose||how.exact||gap"],
 'page-numbers-count':["own.up!==null&&/","false&&/"],
 'heads-count':["if(!page&&!l.own&&!(","if(!page&&(true||"],
 'list-numbers-count':["if(!numbered(B,j0,j1))[i0,i1]=bare(A,i0,i1);if(!numbered(A,i0,i1))[j0,j1]=bare(B,j0,j1);",""],
 'moved-told-twice':["taken=yield* moves(A,B,hunks);","taken=[];"],
 'sentence-from-its-middle':["yield;yield* slid(A,B,to);",""],
 'changes-in-shreds':["yield;yield* calmer(A,B,to);",""],
 'other-marks-unsaid':["if(!loose&&!exact)for(","if(false)for("],
 'case-counts-between-kinds':["loose=like(kinds[0])!==like(kinds[1])||!!(one.rough||two.rough)","loose=false"],
 'brackets-of-no-weight':["how.exact?SIGNS:WORD","WORD"],
 'strangers-compared':["<ALIKE&&Math.min(an,bn)>=3)return {state:'apart'","<0)return {state:'apart'"],
 'unread-as-difference':["if(unread[0]){j1=j0;","if(false){j1=j0;"],
 'place-on-the-next-line':["(row.edge[i]===0||row.edge[i]>starts)","row.edge[i]===0"],
 'whole-in-one-turn':["TURN=4000,EDGE","TURN=1e9,EDGE"],
 'without-end':["if(A.n>WORDS||B.n>WORDS)return {state:'long'};",""],
 'rows-by-their-number':["const to=yield* match(a,b,a.length,b.length)","const to=a.length===b.length?yield* match(a,b,a.length,b.length):Int32Array.from(a,(_,i)=>i<b.length?i:-1)"],
 'column-in-every-row':["const far=new Set(columns.values()),news=new Set(),gone=new Set();","const far=new Set(columns.values()),news=new Set(),gone=new Set();columns.clear();for(let c=1;c<=wide[0];c++)columns.set(c,c);"],
 'cells-one-by-one':["if(!last)out.push(last={at:i,own:[]});","out.push(last={at:i,own:[]});"],
 'sheets-by-their-number':["name(two.sheets[m])===name(s)&&","m===n&&"],
 'order-unsaid':["if(many)order=true;",""],
 'number-as-it-is-written':["const k=loose?amount(t):t;","const k=t;"],
 'place-by-the-share':["if(into<=long[a])return placeAt(far,y[a]+into);","return placeAt(far,w/own.n*far.n);"],
 'comparing-while-typing':["if(busy())return void(v.job=setTimeout(go,60));",""],
 'comparing-in-one-go':["if(clock()>=until)break","if(false)break"],
 'comparing-goes-on-closed':["if(v.closed)return;v.closed=true;clearTimeout(v.job);","v.job=0;"],
 'old-marks-stay':["v.result=null;v.at=0;v.late=0;for(const x of views)x.differ(null);","v.at=0;v.late=0;"],
 'steps-stop-at-the-end':["v.at=to||(v.at?(v.at-1+by+r.count)%r.count+1:","v.at=to||(v.at?Math.min(r.count,Math.max(1,v.at+by)):"],
 'steps-from-the-top':["by>0?first():r.count","by>0?1:r.count"],
 'steps-apart':["views[1-n].bring(v.at,at[n])}","}"],
 'both-lead':["moved(){if(v.lead===n)soon()}","moved(){v.lead=n;soon()}"],
 'ends-apart':["if(s.scrollTop<=0)t.scrollTop=0;else ",""],
 'opened-place-left-alone':["if(away[0]!==away[1])v.lead=away[0]?0:1}","}"],
 'photos-apart':["if(frame&&to.frame?.())return void to.frame(frame);",""],
 'photos-without-words-said':["return pictures()?'':SAID.none","return SAID.none"],
 'part-unsaid':["r.part?many(r.count,'{n} difference in this part','{n} differences in this part'):",""],
 'keys-taken-from-a-field':["if(ev.target.closest?.('select,textarea,dialog,#panel,[role=menu]'))return;",""],
 'drawn-in-another-order':['if(text===again)return list;','return list;'],
 'compared-again-for-nothing':['||again(s,said[n]))return;',')return;'],
 'cell-of-a-list-unmarked':["return c&&{sheet:c[0],r1:c[1],r2:c[1],c1:c[2],c2:c[2],n:d.n,kind:d.kind}","return null"],
};
if(process.env.JSR_DIFFER_PLANT){
 const [before,after]=plants[process.env.JSR_DIFFER_PLANT]||[];
 assert.ok(before&&js.split(before).length===2,'known, unique control mutation');js=js.replace(before,()=>after);
}
class Node{
 constructor(name){Object.assign(this,{name,kids:[],attrs:{},dataset:{},hidden:false,className:'',scrollTop:0,clientHeight:700,scrollHeight:5700});this.style={setProperty(){}};const all=this.classes=new Set();this.classList={toggle(){},add:c=>all.add(c),remove:c=>all.delete(c)}}
 get textContent(){return this.kids.map(k=>typeof k==='string'?k:k.textContent).join('')} set textContent(v){this.kids=[String(v)]}
 append(...v){this.kids.push(...v)} remove(){this.gone=true} setAttribute(k,v){this.attrs[k]=v} addEventListener(){} contains(n){return n===this||this.kids.some(k=>k instanceof Node&&k.contains(n))}
 querySelector(q){return q==='.fvScroll'?this.kids[0]:null}
}
function page(){
 const later=[],hands={},frames=[],clock={now:1e6,by:0};
 const c=vm.createContext({console:{error(e){throw e}},hear(){},navigator:{},document:{createElement:n=>new Node(n),createElementNS:(_,n)=>new Node(n),documentElement:new Node('html'),addEventListener:(k,f)=>(hands[k]??=[]).push(f),removeEventListener:(k,f)=>{hands[k]=hands[k].filter(g=>g!==f)}},
  performance:{now:()=>clock.now},Date:class extends Date{static now(){return clock.now+=clock.by}},requestAnimationFrame:f=>frames.push(f),cancelAnimationFrame:i=>{frames[i-1]=null},setTimeout:(f,ms)=>later.push({f,ms}),clearTimeout:i=>{if(i>0)later[i-1]=null},queueMicrotask:f=>f()});
 c.window=c;c.ipc={postMessage(){}};vm.runInContext(js,c);
 return {c,later,hands,frames,clock,F:c.FileView,
  // One waiting call; those that only wait for a person to be patient are left.
  turn(){const i=later.findIndex(l=>l&&l.ms<400);if(i<0)return false;const {f}=later[i];later[i]=null;f();return true},
  draw(){for(let i=0;i<frames.length;i++){const f=frames[i];frames[i]=null;f?.()}}};
}
const {F}=page(),D=F.differ;
const file=(parts,more={})=>({kind:'docx',...more,parts:parts.map(t=>typeof t==='string'?{text:t}:t)});
const run=work=>{let turns=0;for(;;){const {done,value}=work.next();if(done)return Object.assign(value,{turns});turns++}};
// What is marked in each file, as "number kind words".
const told=(a,b)=>{const r=run(D.compare(a,b));return {...r,said:[0,1].map(side=>Array.from(r.marks?.[side]||[],d=>d.n+' '+d.kind+' '+[a,b][side].parts[d.part].text.slice(d.from,d.to)))}};
const says=(a,b,left,right,note)=>{const r=told(a,b);assert.equal(r.state,left.length||right.length?'differ':'same',note);assert.deepEqual(r.said,[left,right],note);return r};

test('a changed number and an added word are marked, and nothing around them',()=>{
 says(file(['The rent is 850 euro a month.','Pets are allowed in the house.']),file(['The rent is 910 euro a month.','Pets are not allowed in the house.']),
  ['1 changed 850','2 absent '],['1 changed 910','2 only not']);
});
test('a line that ends elsewhere is no difference',()=>{
 says(file(['The landlord lets the flat\nto the tenant.\n\nIt has three rooms.'],{kind:'text'}),file(['The landlord lets\nthe flat to the tenant. It has\nthree rooms.'],{kind:'text'}),[],[]);
});
test('other pages, with their numbers, are no difference',()=>{
 const a=file(['one two three four\nfive six\nPage 1 of 2','seven eight nine ten\nPage 2 of 2'],{kind:'pdf',pages:true}),b=file(['one two three\n1','four five six seven\n2','eight nine ten\n3'],{kind:'pdf',pages:true});
 says(a,b,[],[]);
});
test('a line at the top of every page is told once',()=>{
 const pages=(name,...l)=>file(l.map((t,n)=>name+'\n'+t),{kind:'pdf',pages:true});
 const r=says(pages('Harbour Homes','one two three','four five six','seven eight nine'),pages('Harbour House','one two three','four five six','seven eight nine'),['1 changed Homes'],['1 changed House']);
 assert.equal(r.count,1);
});
test('the number before a line counts only where both files write it',()=>{
 const shown=file(['a. Rent is due monthly.','b. Pets need a yes.'],{kind:'pdf'});
 says(shown,file(['Rent is due monthly.','Pets need a yes.']),[],[]);
 says(shown,file(['a. Rent is due monthly.','c. Pets need a yes.'],{kind:'pdf'}),['1 changed b'],['1 changed c']);
});
test('a paragraph at another place is told as moved, once, in both files',()=>{
 const [x,y,z]=['The tenant pays a deposit of three monthly rents.','Small repairs are paid by the tenant up to a limit.','Both sides sign here.'];
 const r=told(file([x,y,z]),file([y,x,z]));assert.equal(r.count,1);assert.match(r.said[0].join('|'),/^1 moved [^|]+$/);assert.equal(r.said[0][0],r.said[1][0]);
});
test('a new sentence is marked from its own beginning',()=>{
 says(file(['The yard is free. The gate stays open. The end.']),file(['The yard is free. The gate is closed at ten. The gate stays open. The end.']),['1 absent '],['1 only The gate is closed at ten']);
});
test('words that are the same only by chance do not cut one change into pieces',()=>{
 const r=told(file(['We meet in the big old hall of the grand school on Monday.']),file(['We meet near a small and new house of the quiet harbour on Monday.']));
 assert.equal(r.count,1);assert.equal(r.said[0].length,1,r.said[0].join());
});
test('a comma can change what a line says and is marked with its word',()=>{
 says(file(['We eat, grandma.']),file(['We eat grandma.']),['1 changed eat,'],['1 changed eat']);
 says(file(['He said “yes” – twice.']),file(['He said "yes" - twice.']),[],[],'quotes and dashes of another shape');
});
test('between two kinds of file capitals and commas do not count',()=>{
 says(file(['RENTAL AGREEMENT','The rent, as said, is due.']),file(['Rental agreement The rent as said is due.'],{kind:'pdf'}),[],[]);
 assert.equal(told(file(['RENT is due today']),file(['Rent is due today'])).count,1,'in one kind they do');
});
test('in code every sign counts',()=>{
 says(file(['if(a[0])b()'],{kind:'code'}),file(['if(a(0))b()'],{kind:'code'}),['1 changed [','1 changed ]'],['1 changed (','1 changed )']);
});
test('what was not read of one file is no difference',()=>{
 const whole=Array.from({length:40},(_,i)=>'Paragraph '+i+' speaks of ship number '+i*7+'.'),cut=[...whole.slice(0,10),{text:'',gap:true},...whole.slice(30)];
 const r=told(file(cut,{cut:true}),file(whole));assert.equal(r.state,'same',r.said[1].join());assert.ok(r.part);
});
test('where only the other file says something, its place is behind the word it follows',()=>{
 const r=run(D.compare(file(['Delivery of the shelves','From: Nora']),file(['Delivery of the shelves, new day','From: Nora'])));
 assert.deepEqual({...r.marks[0].find(d=>d.kind==='absent')},{part:0,from:23,to:23,n:1,kind:'absent'});
});
test('a long file is compared in many short turns',()=>{
 const long=(n,by)=>file(Array.from({length:n},(_,i)=>'Line '+i+' of ship '+i*by+' lies in harbour '+(i%97)+'.'));
 const r=run(D.compare(long(12000,7),long(12000,7)));assert.equal(r.state,'same');assert.ok(r.turns>25,'turns: '+r.turns);
});
test('a file with more words than can be compared is told as too long',()=>{
 const words=file([Array(1600000).fill('a').join(' ')]);assert.equal(run(D.compare(words,file(['a b c']))).state,'long');
});
// ---- tables
const table=(sheets,more={})=>({kind:'xlsx',...more,value:c=>c[4],sheets:sheets.map(([name,rows])=>({name,last:[rows.length,Math.max(...rows.map(r=>r.length))],numbers:rows.map((_,i)=>i+1),rows:new Map(rows.map((r,i)=>[i+1,r.map((t,c)=>[c+1,0,0,0,String(t)])]))}))});
const goods=[['Item','Price','Stock'],['Oak board','18.4','120'],['Pine board','9.9','340'],['Wood glue','6.25','80'],['Brass screw','4.1','510'],['Sandpaper','0.6','2400']];
const cells=(a,b)=>{const r=run(D.compare(a,b));return {...r,said:[0,1].map(side=>Array.from(r.marks?.[side]||[],d=>`${d.n} ${d.kind} ${d.sheet}:${d.r1}-${d.r2}/${d.c1}-${d.c2}`))}};
test('a new row in a table is one difference and moves nothing below it',()=>{
 const more=goods.map(r=>[...r]);more.splice(3,0,['Copper nail','5.1','260']);const r=cells(table([['A',goods]]),table([['A',more]]));
 assert.deepEqual(r.said,[['1 absent 0:4-4/1-3'],['1 only 0:4-4/1-3']]);
});
test('a new column is one difference, not one in every row',()=>{
 const r=cells(table([['A',goods]]),table([['A',goods.map((g,i)=>[g[0],i?'unit '+i*31:'Unit',...g.slice(1)])]]));
 assert.equal(r.count,1);assert.deepEqual(r.said[1],['1 only 0:1-6/2-2']);
});
test('what was changed in one row is one difference, each cell marked',()=>{
 const wide=goods.map((g,i)=>[...g,'shelf '+i,'row '+i*3]),other=wide.map(r=>[...r]);other[3][1]='7.1';other[3][3]='shelf 9';
 const r=cells(table([['A',wide]]),table([['A',other]]));assert.equal(r.count,1);assert.deepEqual(r.said[0],['1 changed 0:4-4/2-2','1 changed 0:4-4/4-4']);
});
test('sheets belong together by their names, wherever they stand',()=>{
 const crew=[['Name','Role'],['Ada','cook'],['Ben','mate'],['Cem','master']],r=cells(table([['Goods',goods],['Crew',crew]]),table([['Crew',crew],['Goods',goods]]));assert.equal(r.state,'same');
});
test('the same rows in another order are told as that',()=>{
 const rows=Array.from({length:60},(_,i)=>['ship '+i,String(i*17%61)]),r=run(D.compare(table([['A',rows]]),table([['A',[...rows].sort((a,b)=>a[1]-b[1])]])));assert.equal(r.state,'same');assert.equal(r.order,true);
});
test('18.40 in one kind of table is 18.4 in another',()=>{
 const csv=goods.map((r,i)=>i?[r[0],(+r[1]).toFixed(2),r[2]]:r);assert.equal(cells(table([['',csv]],{kind:'csv'}),table([['A',goods]])).state,'same');
 assert.equal(cells(table([['',csv]],{kind:'csv'}),table([['',goods]],{kind:'csv'})).state,'differ');
});
test('a place in one file is found in the other behind what only one of them says',()=>{
 const lines=Array.from({length:50},(_,i)=>'Line '+i+' speaks of ship number '+i*7+'.'),more=[...lines.slice(0,10),...Array.from({length:40},(_,i)=>'New words '+i*31+' stand here alone.'),...lines.slice(10)];
 const r=run(D.compare(file(lines),file(more)));const at=D.other(r.map,0,{part:30,at:12});assert.equal(at.part,70);assert.ok(Math.abs(at.at-12)<1);
 assert.equal(D.other(r.map,1,{part:70,at:12}).part,30);
});

test('a page that is drawn in another order than it is read keeps its marks on the same words',()=>{
 const text='Rent low Euro\nDeposit high Euro',drawn='Deposit high Euro Rent low Euro',list=D.reread(text,drawn,[{part:0,from:5,to:8,n:1,kind:'changed'}]);
 assert.ok(Array.from(list).every(d=>drawn.slice(d.from,d.to)==='low'));assert.deepEqual(Array.from(D.reread(text,'Rent, low Euro, Deposit high Euro',[{part:0,from:5,to:8,n:1,kind:'changed'}]),d=>[d.from,d.to,d.n]),[[6,9,1]]);
});

// ---- both sides together
// A stand-in for a shown file: it notes what it is told, and each part of it is 100 high.
function view(s,said,more={}){
 const scroll=new Node('div'),element=new Node('div');element.append(scroll);scroll.scrollHeight=said.parts?Math.max(700,said.parts.length*100):700;
 const v={element,scroll,heard:[],stood:[],on:null,pair(on){v.on=on;if(on&&!more.late)on.said(said)},differ(l){v.list=l;v.heard.push(l?l.length:null)},
  bring(n,down){const d=v.list?.find(d=>d.n===n);v.brought=[n,down];if(!d)return null;const y=(d.part??0)*100;scroll.scrollTop=Math.max(0,Math.min(scroll.scrollHeight-700,y-down));return y-scroll.scrollTop},
  spot:down=>({part:Math.floor((scroll.scrollTop+down)/100),at:0}),stand(p,down){v.stood.push(p);scroll.scrollTop=Math.max(0,Math.min(scroll.scrollHeight-700,p.part*100-down))},frame:()=>null,...more};
 return v;
}
const beside=(a,b,x={},y={},how)=>{const s=page(),one=view(s,a,x),two=view(s,b,y),p=s.c.FileView.pair(one,two,how);return Object.assign(s,{one,two,p,end(){while(s.turn());s.draw()},say:()=>p.element.hidden?'':p.element.kids[1].textContent,
 hand:(k,on,more={})=>{let taken=false;for(const f of [...s.hands[k]||[]])f({target:on,preventDefault(){taken=true},stopPropagation(){},...more});return taken}})};
const lines=Array.from({length:60},(_,i)=>'Line '+i+' speaks of ship number '+i*7+'.'),changed=(...at)=>lines.map((l,i)=>at.includes(i)?l.replace('ship','boat'):l);
test('next and previous go through the differences in both files and round, and say where they are',()=>{
 const s=beside(file(lines),file(changed(20,40)));s.end();assert.equal(s.say(),'2 differences');
 s.p.next();assert.equal(s.say(),'1 of 2');assert.deepEqual([s.one.brought[0],s.two.brought[0]],[1,1]);s.p.next();s.p.next();assert.equal(s.say(),'1 of 2');s.p.previous();assert.equal(s.say(),'2 of 2');
});
test('the first step goes to what stands in sight or further on',()=>{
 const s=beside(file(lines),file(changed(5,40)));s.end();s.one.scroll.scrollTop=2000;s.p.next();assert.equal(s.say(),'2 of 2');
});
test('two files put beside each other to be compared open at their first difference, unless somebody has gone elsewhere meanwhile',()=>{
 const s=beside(file(lines),file(changed(20,40)),{},{},{first:true});s.end();assert.deepEqual([s.say(),s.one.brought[0],s.two.brought[0]],['1 of 2',1,1]);
 s.two.on.said(null);s.two.on.said(file(changed(20,40,50)));s.end();assert.equal(s.say(),'3 differences','read again it stays where it is');
 const t=beside(file(lines),file(changed(20,40)),{},{},{first:true});t.hand('wheel',t.one.element);t.end();assert.equal(t.say(),'2 differences');
 const u=beside(file(lines),file(lines),{},{},{first:true});u.end();assert.equal(u.say(),'Same words');
});
test('found words are silent in both files as long as they are compared',()=>{
 const s=beside(file(lines),file(changed(5))),silent=()=>[s.one,s.two].map(v=>v.element.classes.has('fvPaired'));assert.deepEqual(silent(),[true,true]);s.p.close();assert.deepEqual(silent(),[false,false]);
});
test('at a step the same place stands at the same height in both, also near the end of one',()=>{
 const s=beside(file(lines.slice(0,42)),file(changed(40)));s.end();s.p.next();const at=[s.one,s.two].map(v=>4000-v.scroll.scrollTop);assert.equal(at[0],at[1]);
});
test('the file that somebody moves leads, and the other one never answers back',()=>{
 const s=beside(file(lines),file(lines));s.end();s.hand('wheel',s.one.scroll);s.one.scroll.scrollTop=2000;s.one.on.moved();s.two.on.moved();s.draw();
 assert.equal(s.two.stood.at(-1).part,s.one.spot(245).part);s.two.on.moved();s.draw();assert.equal(s.one.stood.length,0);
});
test('at the beginning of one the other stands at its beginning too',()=>{
 const s=beside(file(lines),file(['Something new at the top.',...lines]));s.end();s.two.scroll.scrollTop=900;s.hand('wheel',s.one.scroll);s.one.scroll.scrollTop=0;s.one.on.moved();s.draw();assert.equal(s.two.scroll.scrollTop,0);
});
test('one that was opened at a place takes the other there',()=>{
 const s=beside(file(lines),file(changed(5)));s.two.scroll.scrollTop=3000;s.end();assert.ok(Math.abs(s.one.scroll.scrollTop-3000)<100,'at '+s.one.scroll.scrollTop);
});
test('comparing rests while somebody types',()=>{
 const s=beside(file(lines),file(changed(5)));for(const f of s.hands.input)f({});
 for(let i=0;i<20;i++)s.turn();assert.equal(s.p.result(),null);s.clock.now+=1000;s.end();assert.equal(s.p.result().count,1);
});
test('comparing gives the window back after a moment',()=>{
 const s=beside(file(Array.from({length:4000},(_,i)=>lines[i%60]+i)),file(Array.from({length:4000},(_,i)=>lines[i%60]+i)));s.clock.by=3;
 let turns=0;while(!s.p.result()&&turns<500&&s.turn())turns++;assert.ok(turns>1,'turns: '+turns);
});
test('closed, nothing goes on: no turn, no key, no mark',()=>{
 const s=beside(file(lines),file(changed(5)));s.p.close();assert.equal(s.turn(),false);assert.equal(s.p.element.gone,true);assert.equal(s.one.on,null);assert.deepEqual(Object.values(s.hands).map(l=>l.length).filter(n=>n>1),[]);
});
test('a file that is read again loses its marks at once and is compared anew',()=>{
 const s=beside(file(lines),file(changed(5,20)));s.end();s.p.next();s.two.on.said(null);assert.equal(s.say(),'');assert.equal(s.one.list,null);assert.equal(s.two.list,null);assert.equal(s.p.result(),null);
 s.two.on.said(file(changed(5)));s.end();assert.equal(s.say(),'1 difference');
});
test('a file that says the same once more, as after a search in it, keeps the place somebody has come to',()=>{
 const s=beside(file(lines),file(changed(5,20)));s.end();s.p.next();s.two.on.said(file(changed(5,20)));assert.equal(s.say(),'1 of 2');
});
test('two pictures keep the same size and place, whoever moves one',()=>{
 const photo=(from={page:0,zoom:1,x:.5,y:.5})=>({frame(to){if(to)from=to;return from}}),none={kind:'picture',pages:true,parts:['']},s=beside(file([''],none),file([''],none),photo(),photo({page:0,zoom:3,x:.1,y:.1}));s.end();
 assert.deepEqual(s.two.frame(),s.one.frame(),'from the beginning');s.hand('wheel',s.two.scroll);s.two.frame({page:0,zoom:2,x:.3,y:.4});s.two.on.moved();s.draw();assert.deepEqual(s.one.frame(),{page:0,zoom:2,x:.3,y:.4});
});
test('two pictures without words are only looked at, any other file without words says so',()=>{
 const frame=to=>to||{page:0,zoom:1,x:.5,y:.5},s=beside(file(['']),file(['']),{frame},{frame});s.end();assert.equal(s.say(),'');
 const t=beside(file(['']),file(lines));t.end();assert.equal(t.say(),'No words to compare');
});
test('the words above two files tell each outcome',()=>{
 const say=(a,b)=>{const s=beside(a,b);s.end();return s.say()};
 assert.equal(say(file(lines),file(lines)),'Same words');assert.equal(say(file(lines),file(['Beat butter with sugar until pale and stir in eggs'])),'Hardly anything in common');
 assert.equal(say(file(lines,{cut:true}),file(changed(5))),'1 difference in this part');
});
test('Alt with an arrow goes to a difference, but not from where the key has its own meaning',()=>{
 const s=beside(file(lines),file(changed(5))),on=(q='')=>({closest:l=>l.split(',').includes(q)?{}:null});s.end();
 assert.equal(s.hand('keydown',on('select'),{key:'ArrowDown',altKey:true}),false);assert.equal(s.say(),'1 difference');
 assert.equal(s.hand('keydown',on(),{key:'ArrowDown'}),false);assert.equal(s.hand('keydown',on(),{key:'ArrowDown',altKey:true}),true);assert.equal(s.say(),'1 of 1');
});
test('beside a text the cells of a table are marked where they differ',()=>{
 const t=table([['A',goods]]),s=beside(t,file(goods.map((r,i)=>r.join(' ').replace('6.25','6.75'))));s.end();
 assert.deepEqual(Array.from(s.one.list,d=>[d.r1,d.c1]),[[4,2]]);assert.equal(s.two.list.length,1);
});
