// Groups and links between the cards of a Space, by hand and by key.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {join}=require('node:path');
const test=require('node:test');
const {Node}=require('./dom.cjs');
const read=f=>fs.readFileSync(join(__dirname,'..',...f.split('/')),'utf8');
let ties=read('look/ties.js'),ground=read('workspace.js');
const plants={
 'ties-new-card-under-a-loose-one':["?!clash(box,[spot],0):","?true:"],
 'ties-card-beside-sent-down':["near=(a,b)=>over(a,b)&&","near=(a,b)=>a.x<b.x+b.w+12&&a.x+a.w+12>b.x&&"],
 'ties-new-card-on-a-drawing':["if(clash(spot,marks))return null;",""],
 'ties-card-pulled-off-its-drawing':["if(clash(box,marks)||clash(to,marks))return null;",""],
 'ties-frame-too-small':["h:b-y+HEAD+SIDE","h:b-y+HEAD"],
 'ties-card-stays-out':["if(to)into.set(to,","if(false)into.set(to,"],
 'ties-card-never-leaves':["else out.push(h);","" ],
 'ties-leaves-at-once':["g=>[g.id,around(g.cards,at)]","g=>[g.id,around(g.cards.filter(h=>!list.includes(h)),at)]"],
 'ties-whole-group-swallowed':["if(own&&!held.frames.has(own))continue;",""],
 'ties-aim-stays':["for(const s of shownGroups.values())s.box.classList.remove('aim');",""],
 'ties-group-over-others':["const to=mixed?Surface.gather(","const to=false?Surface.gather("],
 'ties-group-without-asking':["if(g){wanted=null;rename(","if(g){wanted=null;(()=>{})("],
 'ties-name-on-escape':["done(said);if(key)","done(said??field.value);if(key)"],
 'ties-group-half-moved':["host.moved(cards.map(h=>[h,Surface.spotOf(h)]))","host.moved(cards.slice(0,1).map(h=>[h,Surface.spotOf(h)]))"],
 'ties-group-not-put-back':["back(){shift({x:0,y:0})}","back(){}"],
 'ties-ends-shrink-from-far':["window.Ties?.scale(clamp(1/z,.6,3).toFixed(2));",""],
 'ties-link-to-itself':["([id,b])=>id!==from&&inside(p,b)","([id,b])=>inside(p,b)"],
 'ties-dot-only-at-the-edge':["if(!card){port.hidden=true;return}","{port.hidden=true;return}"],
 'ties-linked-twice':["if(had){host.tell","if(false){host.tell"],
 'ties-word-lost':["l.word=said;host.did(change(said))","l.word=said"],
 'ties-half-typed-untold':["typing:host.typing(change),",""],
 'ties-dot-stays-behind':["drawGroups(at);drawLinks(at);seat();","drawGroups(at);drawLinks(at);"],
 'ties-arranged-as-made':["rows(grouped()).map(g=>g.of)","grouped().map(g=>g.of)"],
 'ties-moved-onto-others':["if(!there.length)return list.map","if(true)return list.map"],
 'ties-moved-by-stored-heights':["high.set(f,c.high);",""],
 'ties-moved-into-a-frame':["...frames(false)]","]"],
 'ties-frame-runs-over-others':["on(b,next)&&!on(b,old))?null:g.id","false)?null:g.id"],
 'ties-frame-never-grows':["on(b,next)&&!on(b,old)","on(b,next)"],
 'ties-read-as-chosen':["return rows([...all,...single(handles.filter(h=>!tied.has(h)))]).flatMap(g=>rows(single(g.of))).flatMap(one=>one.of);","return handles;"],
 'ties-read-past-the-groups':["const all=grouped(),tied","const all=[],tied"],
 'ties-arrow-always':["(l.word?' said':'')","' said'"],
 'ties-line-to-nothing':["const there=!!a&&!!b;","const there=true;if(!a||!b)return;"],
 'ties-through-the-cards':["hidden*5","hidden*0"],
 'ties-own-line-missing':["layer.own.append(p)","0"],
 'ties-new-card-on-those-below':["if(stay.includes(box)||","if(true||"],
 'ties-group-torn-as-it-goes-down':["there.push(to);","there.push(to);list.splice(1);"],
 'ties-dropped-beside-the-group':["group:window.Ties?.under(at(x,y))||null","group:null"],
 'ties-arranged-apart':["...rows(grouped()).map(g=>g.of),...fresh","...fresh"],
 'ties-sorted-over-each-other':["...fresh.map(g=>g.cards)]","]"],
 'ties-suggestion-looks-made':["!!idea&&!idea.has(g.id)","false"],
 'ties-frame-out-of-sight':["framed&&!lost||moved","moved"],
 'made-frame-under-a-card':[",...next.map(b=>b.y-(own?28:14))",""],
 'made-kept-higher-than-it-stood':["!c.f.said&&['text'","['text'"],
 'ties-sort-for-two':["length>=LOOSE","length>=2"],
};
if(process.env.JSR_TIES_PLANT){
 const [before,after]=plants[process.env.JSR_TIES_PLANT]||[],all=[ties,ground];
 assert.ok(before&&all.reduce((n,s)=>n+s.split(before).length-1,0)===1,'known, unique mutation');[ties,ground]=all.map(s=>s.split(before).join(after));
}
const plain=x=>JSON.parse(JSON.stringify(x));
const f=(name,x=0,y=0,more={})=>({handle:'s:'+name,identity:'i-'+name,name:name+'.pdf',parent:'/d',full:'/d/'+name,type:'text',state:'same',space:1,spot:{x,y,w:300,h:236},about:{head:'',says:'Some first words.'},view:null,...more});
// Three cards in a row, the first two in a group; one more far below.
function desk(groups=[{id:'g:1',name:'Bank',cards:['s:a','s:b']}],links=[]){
 const g=require('./ground.cjs')([read('look/cards.js'),ground,ties])(),told=[],made=[],typed=[];g.room(3000,2000);
 g.window.Ties.init({did:a=>made.push(a),typing:make=>said=>typed.push(said&&make(said)),moved:(list,more)=>g.did.push(['moved',list,more]),offer:(text,more)=>{g.offered=[text,more]},announce(){},tell:t=>told.push(t)});
 Object.assign(g.ties,{groups,links});const files=[f('a'),f('b',344),f('c',1200),f('d',1200,600)];g.draw(files);g.did.length=0;
 const at=p=>{const v=g.Surface.view();return [p[0]*v.z+v.x,p[1]*v.z+v.y]},T=g.window.Ties,world=g.els.canvasWorld;
 const frame=id=>world.children.find(n=>n.dataset.group===id),name=id=>frame(id).querySelector('.groupName');
 // A card carried so far, in the measure of the ground.
 const carry=(h,by)=>{const b=g.Surface.box('s:'+h),from=[b.x+20,b.y+20];g.push(g.card(h),at(from),at([from[0]+by[0],from[1]+by[1]]))};
 const change=()=>{const [,spots,more]=plain(g.did.at(-1));return [spots.map(s=>s[0]),more]};
 // The hand on something that is no card.
 const pull=(n,from,to,over=null)=>{const e=p=>({...g.hand,target:n,clientX:at(p)[0],clientY:at(p)[1]});n.fire('pointerdown',e(from));if(to)g.all('pointermove',e(to));if(over)over();g.all('pointerup',e(to||from));g.calm()};
 const dot=h=>{const b=g.Surface.box('s:'+h),n=g.card(h),[x,y]=at([b.x+b.w,b.y+40]),[l,t]=at([b.x,b.y]),z=g.Surface.view().z;n.getBoundingClientRect=()=>({left:l,top:t,right:x,bottom:t+b.h*z});
  g.els.canvasSurface.fire('pointermove',{...g.hand,buttons:0,target:n,clientX:x-4,clientY:y});return world.querySelector('.tiePort')};
 const key=(n,k)=>n.fire('keydown',{key:k});
 return Object.assign(g,{T,files,frame,name,carry,change,pull,dot,key,told,made,typed,lines:()=>world.querySelectorAll('.tie').filter(n=>n.style.display!=='none').length,words:()=>world.querySelectorAll('.tieWord').filter(n=>!n.hidden)});
}
const px=n=>['left','top','width','height'].map(k=>parseFloat(n.style[k]));

test('a group is a frame around its cards with its name, and goes with them',()=>{
 const g=desk(),b=g.Surface.box('s:b'),[x,y,w,h]=px(g.frame('g:1'));
 assert.deepEqual([x,y,x+w],[-14,-44,344+300+14]);assert.equal(y+h,b.y+b.h+14);assert.equal(g.name('g:1').textContent,'Bank');
 g.ties.groups=[];g.draw(g.files);assert.equal(g.frame('g:1'),undefined);
});
test('a card let go in a frame belongs to the group, one carried out of it does not any more; both are one step with the new place',()=>{
 const g=desk();g.carry('c',[-900,40]);assert.deepEqual(g.change(),[['s:c'],[{op:'join',group:'g:1',cards:['s:c']}]]);
 g.draw(g.files);g.carry('b',[0,900]);assert.deepEqual(g.change(),[['s:b'],[{op:'leave',cards:['s:b']}]]);
});
test('a card moved a little stays in its group',()=>{
 const g=desk();g.carry('b',[30,20]);assert.deepEqual(g.change(),[['s:b'],[]]);
});
test('a group carried whole over another one stays what it is',()=>{
 const g=desk([{id:'g:1',name:'Bank',cards:['s:a','s:b']},{id:'g:2',name:'One',cards:['s:c']}]);g.carry('c',[-900,40]);assert.deepEqual(g.change(),[['s:c'],[]]);
});
test('a move that is broken off changes no group',()=>{
 const g=desk();const v=g.Surface.view(),p=(x,y)=>({...g.hand,target:g.card('c'),clientX:x*v.z+v.x,clientY:y*v.z+v.y});
 g.els.canvasSurface.fire('pointerdown',p(1220,20));g.els.canvasSurface.fire('pointermove',p(300,60));g.all('keydown',{key:'Escape'});g.all('pointerup',p(300,60));
 assert.deepEqual(plain(g.did),[]);assert.equal(g.Surface.box('s:c').x,1200);assert.equal(g.frame('g:1').classList.contains('aim'),false);
 g.carry('d',[0,40]);assert.deepEqual(g.change(),[['s:d'],[]],'and leaves nothing behind');
});
test('cards that lie among others are laid together as a group, and none of the others is under the frame',()=>{
 const g=desk([]);g.T.group(['s:a','s:c']);const [what,spots,more]=plain(g.did.at(-1));assert.deepEqual([what,spots.length,more],['moved',2,[{op:'group',cards:['s:a','s:c'],name:'Group'}]]);
 g.ties.groups=[{id:'g:7',name:'Group',cards:['s:a','s:c']}];g.draw(g.files.map(o=>({...o,spot:{...g.Surface.box(o.handle)}})));
 const [x,y,w,h]=px(g.frame('g:7'));for(const o of ['b','d']){const b=g.Surface.box('s:'+o);assert.ok(b.x>=x+w||b.x+b.w<=x||b.y>=y+h||b.y+b.h<=y,o)}
 const e=desk([]);e.T.group(['s:a','s:b']);assert.deepEqual(plain(e.did.at(-1))[1],[],'side by side already, nothing moves');
});
test('a new group asks for its name; Enter keeps it, Escape leaves the old one',()=>{
 const g=desk([]);g.T.group(['s:a','s:b']);g.ties.groups=[{id:'g:7',name:'Group',cards:['s:a','s:b']}];g.draw(g.files);
 const field=()=>g.els.canvasWorld.querySelector('.tieField');assert.equal(g.document.activeElement,field());
 field().value='Letters';g.key(field(),'Enter');assert.deepEqual(plain(g.made),[{op:'nameGroup',group:'g:7',name:'Letters'}]);assert.equal(field(),null);
 g.name('g:7').onclick({});field().value='Other';g.key(field(),'Escape');assert.equal(g.made.length,1);assert.equal(g.name('g:7').textContent,'Letters');
});
test('a group is moved by its head, all cards in one step; a press alone changes its name; Escape puts it back',()=>{
 const g=desk(),head=g.frame('g:1').children[0];g.pull(head,[10,-30],[110,170]);
 assert.deepEqual(plain(g.did.at(-1)).slice(0,2),['moved',[['s:a',{x:100,y:200,w:300,h:236,own:false}],['s:b',{x:444,y:200,w:300,h:236,own:false}]]]);
 g.pull(head,[110,170],[500,900],()=>g.all('keydown',{key:'Escape'}));assert.equal(g.did.length,1);assert.equal(g.Surface.box('s:a').x,100);
 g.pull(head,[110,170],null);assert.ok(g.els.canvasWorld.querySelector('.tieField'));
});
test('a link is pulled out of the dot at a card’s edge onto another card, also one that lies in a group',()=>{
 const g=desk(),dot=h=>g.dot(h);g.pull(dot('c'),[1500,40],[400,60]);
 assert.deepEqual(plain(g.made),[{op:'link',from:'s:c',to:'s:b',word:''}]);
 g.pull(dot('c'),[1500,40],[330,-30]);assert.equal(g.made.at(-1).to,'g:1','its frame stands for the group');
 g.pull(dot('c'),[1500,40],[1300,60]);g.pull(dot('c'),[1500,40],[2500,900]);assert.equal(g.made.length,2,'not to itself, nor to the ground');
});
test('pointing at a card shows where a link is pulled from; a group shows it only at its edge',()=>{
 const g=desk(),port=g.dot('c'),b=g.Surface.box('s:c'),point=(n,x,y)=>{const v=g.Surface.view();g.els.canvasSurface.fire('pointermove',{...g.hand,buttons:0,target:n,clientX:x*v.z+v.x,clientY:y*v.z+v.y});return port.hidden?null:[port.owner,parseFloat(port.style.left)]};
 // In the narrow window of the test the right edge is out of sight.
 const middle=b.y+b.h/2;assert.ok(b.h>62);assert.deepEqual(point(g.card('c'),b.x+150,middle),['s:c',b.x]);assert.deepEqual(point(g.card('c'),b.x+295,middle),['s:c',b.x+300]);
 const box=g.frame('g:1'),v=g.Surface.view();box.getBoundingClientRect=()=>({left:v.x,top:v.y,right:v.x+600,bottom:v.y+400});assert.equal(point(box,200,200),null);
});
const tied=(word='')=>[{id:'l:1',from:'s:a',to:'s:d',word}];
test('two cards are linked once',()=>{
 const g=desk([],tied());g.T.link('s:d','s:a');assert.deepEqual([g.made.length,g.told.length],[0,1]);g.T.link('s:b','s:a');assert.equal(g.made.length,1);
});
test('a link takes a word, and only then has a direction to see',()=>{
 const g=desk([],tied()),line=()=>g.els.canvasWorld.querySelector('.tie');assert.equal(line().classList.contains('said'),false);
 g.words()[0].querySelector('.tieName').onclick();const field=g.els.canvasWorld.querySelector('.tieField');assert.equal(field.value,'');field.value='paid with';g.key(field,'Enter');
 assert.deepEqual(plain(g.made),[{op:'wordLink',link:'l:1',word:'paid with'}]);assert.ok(line().classList.contains('said'));
 assert.equal(g.words()[0].querySelector('.tieName').attrs['aria-label'],'Link from a.pdf to d.pdf: paid with');
});
test('a line to a card that is not there is not drawn, the others are',()=>{
 const g=desk([],[{id:'l:0',from:'s:a',to:'s:gone',word:''},...tied()]);assert.equal(g.lines(),1);assert.equal(g.words().length,1);
 const s=desk([],[...tied(),{id:'l:2',from:'s:b',to:'s:c',word:''}]);s.draw(s.files.slice(1));assert.equal(s.lines(),1,'nor one whose card is taken out');
});
test('a link goes around the card between',()=>{
 const g=desk(),a={x:0,y:0,w:300,h:200},b={x:1000,y:0,w:300,h:200},mid={x:500,y:-20,w:300,h:240},way=g.T.bend(a,b,[mid]);
 const under=[...Array(99)].map((_,i)=>way.at((i+1)/100)).filter(([x,y])=>x>mid.x&&x<mid.x+mid.w&&y>mid.y&&y<mid.y+mid.h);assert.equal(under.length,0);
});
test('looked at, a passage shows the line to its file; it is worked out, not saved',()=>{
 const g=desk([]),slip=f('p',344,600,{identity:'i-a',excerpt:true,passage:{words:'Words.'}});g.draw([...g.files,slip]);const own=()=>g.els.canvasWorld.querySelectorAll('.tieOwn').length;
 assert.equal(own(),0);g.Surface.pick(['s:p']);assert.equal(own(),1);assert.ok(g.card('a').classList.contains('kin'));assert.equal(g.made.length,0);
});
test('a result let go in a group’s frame is kept in the group',()=>{
 const g=desk();g.room(900,700);const v=g.Surface.view(),row={ticket:'t1',file:{name:'New.pdf'}},to=(x,y)=>({...g.hand,clientX:x*v.z+v.x,clientY:y*v.z+v.y});
 for(const [p,want] of [[[320,60],'g:1'],[[1000,500],null]]){g.Surface.begin({...g.hand,clientX:-900,clientY:40,target:{closest:()=>null}},row,()=>({ticket:'t1'}),()=>true);g.all('pointermove',to(...p));g.all('pointerup',to(...p));assert.equal(g.did.at(-1)[1].group,want)}
});
test('the ends of the lines are as large from far as from near, and no card has to know of it',()=>{
 const g=desk(),inv=()=>g.els.canvasWorld.children.map(n=>n.style['--inv']).filter(Boolean),as=()=>(1/g.Surface.view().z).toFixed(2);
 for(const [by,most] of [['canvasMinus',.5],['canvasPlus',.8]]){
  for(let i=0;i<20&&(by==='canvasMinus'?g.zoom()>most:g.zoom()<most);i++)g.els[by].click();
  assert.deepEqual(inv(),[as(),as(),as()],'the lines, those over the cards, the dot');
 }
 assert.equal(g.els.canvasWorld.style['--inv'],undefined);
});
test('new groups are laid out with the old ones as one change, and look suggested until decided',()=>{
 const g=desk(),sort=g.els.canvasSort;assert.equal(sort.hidden,true,'two loose cards');
 g.T.suggest(true);const back=g.Surface.arrange([{name:'Far',cards:['s:c','s:d']}]),[spots,more]=g.change();
 assert.deepEqual([spots.sort(),more],[['s:a','s:b','s:c','s:d'],[{op:'group',name:'Far',cards:['s:c','s:d']}]]);
 g.ties.groups=[...g.ties.groups,{id:'g:2',name:'Far',cards:['s:c','s:d']}];g.draw(g.files.map(f=>({...f,spot:g.Surface.spotOf(f.handle)})));g.calm();
 const [x,y,w,h]=px(g.frame('g:2'));for(const c of ['s:a','s:b']){const b=g.Surface.box(c);assert.ok(b.x>=x+w||b.x+b.w<=x||b.y>=y+h||b.y+b.h<=y,'no other card in the new frame')}
 const idea=()=>['g:1','g:2'].map(id=>g.frame(id).classList.contains('idea'));assert.deepEqual(idea(),[false,true]);g.T.suggest(false);assert.deepEqual(idea(),[false,false]);
 const was=g.zoom();back();g.calm();assert.ok(Number.isFinite(was));
 g.ties.groups=[];g.draw([...g.files,f('e',2000)]);assert.equal(sort.hidden,false,'five loose ones');
});
test('a view of everything makes room for the frame of a new group',()=>{
 const g=desk([]);g.Surface.fit(false);const top=()=>{const v=g.Surface.view();return -44*v.z+v.y};assert.ok(top()<0);
 g.ties.groups=[{id:'g:1',name:'Bank',cards:['s:a','s:b']}];g.draw(g.files);g.calm();assert.ok(top()>0,'its name is seen');
});
test('arranged, the cards of a group stay together and no other lies in its frame',()=>{
 const g=desk([{id:'g:1',name:'Bank',cards:['s:a','s:d']}]);g.Surface.arrange();g.calm();const [x,y,w,h]=px(g.frame('g:1'));
 for(const o of ['b','c']){const b=g.Surface.box('s:'+o);assert.ok(b.x>=x+w||b.x+b.w<=x||b.y>=y+h||b.y+b.h<=y,o)}
});
test('a heading and a link’s word are told while they are written, as the change they would be; Enter is one change',()=>{
 const g=desk(undefined,tied()),write=(...all)=>{const n=g.els.canvasWorld.querySelector('.tieField');for(const v of all){n.value=v;n.fire('input')}return n};
 g.name('g:1').onclick({});const n=write('Fl','Floods');assert.deepEqual(plain(g.typed),[{op:'nameGroup',group:'g:1',name:'Fl'},{op:'nameGroup',group:'g:1',name:'Floods'}]);
 assert.equal(g.made.length,0);g.key(n,'Enter');assert.deepEqual(plain(g.made),[{op:'nameGroup',group:'g:1',name:'Floods'}]);assert.equal(g.typed.at(-1),null);
 g.words()[0].querySelector('.tieName').onclick();write('paid');assert.deepEqual(plain(g.typed.at(-1)),{op:'wordLink',link:'l:1',word:'paid'});
});
test('the dot to link with goes with its card, and is gone with it',()=>{
 const g=desk(),port=g.dot('c'),at=()=>port.hidden?null:[parseFloat(port.style.left),parseFloat(port.style.top)];assert.ok(at());
 const by=(x,y)=>g.files.map(o=>o.handle==='s:c'?{...o,spot:{...o.spot,x:o.spot.x+x,y:o.spot.y+y}}:o),was=at();
 g.draw(by(50,70));assert.deepEqual(at(),[was[0]+50,was[1]+70]);
 g.draw(g.files.filter(o=>o.handle!=='s:c'));assert.equal(at(),null,'taken out');
 g.dot('a');assert.ok(at());g.Surface.draw({space:2,open:[],files:[],groups:[],links:[],labels:new Map()});assert.equal(at(),null,'another Space');
});
const three=(order,at)=>desk(order.map(n=>({id:'g:'+n,name:'G'+n,cards:at[n].map(h=>'s:'+h)})));
test('arranged, groups keep the order they lie in, whichever was made first',()=>{
 const lie=[f('a'),f('b',500,30),f('c',1000,-20),f('d',1000,300)],after=order=>{
  const g=three(order,{1:['a'],2:['b'],3:['c','d']});g.draw(lie);g.room(3000,900);g.Surface.arrange();g.calm();return [1,2,3].map(n=>px(g.frame('g:'+n)))};
 const as=after([1,2,3]);assert.deepEqual(as[0].slice(0,2),[Math.min(...as.map(b=>b[0])),Math.min(...as.map(b=>b[1]))],'the first one first');
 for(const order of [[1,3,2],[2,1,3],[3,2,1]])assert.deepEqual(after(order),as,order.join());
});
test('cards are read group by group as they lie, in rows from the left, whichever was chosen first',()=>{
 // Two groups beside each other, the first with two columns; a loose card between their heights, two below.
 const lie=[f('a',0,10),f('b',344,0),f('c',0,300),f('d',1000,40),f('e',1000,330),f('p',0,900),f('q',500,880),f('r',1600,350)];
 const g=desk([{id:'g:2',name:'Two',cards:['s:e','s:d']},{id:'g:1',name:'One',cards:['s:c','s:b','s:a']}]);g.draw(lie);
 const read=(...names)=>plain(g.Surface.reading(names.map(n=>'s:'+n))).map(h=>h.slice(2)).join('');
 assert.equal(read('q','r','e','p','c','d','b','a'),'abcderpq');assert.equal(read('e','b','c'),'bce');assert.equal(read('gone','a'),'a');
});
test('cards that go to another Space lie there as they lay, on no other card and in no group',()=>{
 const g=desk([{id:'g:1',name:'Bank',cards:['s:a','s:b']}]),own=[f('a',500,10),f('b',900,60),f('c',500,400)],none=new Map();g.draw(own);
 const at=(list,there,tied=[])=>plain(g.Surface.among(list,there,tied,none)),clear=(p,q,by=0)=>p.x>=q.x+q.w+by||p.x+p.w+by<=q.x||p.y>=q.y+q.h+by||p.y+p.h+by<=q.y;
 assert.deepEqual(at(own,[]),plain(own.map(o=>o.spot)),'an empty one takes them as they are');
 // The one stored low is high once its words stand there.
 const long={...f('y',620,0),about:{head:'',says:'Words and words. '.repeat(40)}};long.spot={...long.spot,h:60};const there=[f('x',480,0),long,f('z',400,700)];
 const got=at(own,there);assert.deepEqual([got[1].x-got[0].x,got[1].y-got[0].y,got[2].x-got[0].x,got[2].y-got[0].y],[400,50,0,390]);
 for(const p of got)for(const q of there)assert.ok(clear(p,{...q.spot,h:236},12),JSON.stringify([p,q.spot]));
 // The frame of a group there is no free place, and one that comes along has its own.
 const wide=[f('x',0,0),f('z',900,700)],[one]=at([own[2]],wide,[['s:x','s:z']]);assert.ok(clear(one,{x:-14,y:-44,w:1228,h:804}),JSON.stringify(one));
 const pair=at(own.slice(0,2),[f('x',0,0)],[['s:a','s:b']]);assert.ok(clear({x:pair[0].x-14,y:pair[0].y-44,w:728,h:344},{x:0,y:0,w:300,h:236}),JSON.stringify(pair));
});
test('a card beside one of a group joins it, but no frame runs over the cards of others for that',()=>{
 const g=desk([{id:'g:1',name:'Jan',cards:['s:a','s:b']},{id:'g:2',name:'Feb',cards:['s:c']}]);g.draw([f('a',0,0),f('b',0,300),f('c',400,0),f('d',400,900)]);
 const reach=(h,x,y)=>g.T.reach(h,{x,y,w:300,h:236});
 assert.equal(reach('s:a',0,600),'g:1','right below');assert.equal(reach('s:a',900,0),null,'behind another group');
 assert.equal(reach('s:a',0,1300),'g:1','far, with nothing between');assert.equal(reach('s:a',400,1300),null,'over a card in no group');assert.equal(reach('s:d',400,1200),null,'in no group itself');
 // Where a card lies in the frame already, one more beside its own changes nothing about that.
 const o=desk([{id:'g:1',name:'Jan',cards:['s:a','s:b']}]);o.draw([f('a',0,0),f('b',800,0),f('c',400,0)]);assert.equal(o.T.reach('s:a',{x:0,y:260,w:300,h:236}),'g:1');
});
test('laid out while some files are away, no card and no frame of an assistant’s Space lies on another once they are back',()=>{
 const g=desk([{id:'g:1',name:'Jan',cards:['s:a','s:b']},{id:'g:2',name:'Feb',cards:['s:c','s:d']}]),said=n=>({day:'2024-0'+n+'-0'+n,note:null});g.room(500,2400);
 const files=more=>['a','b','c','d'].map((n,i)=>f(n,0,i*300,{type:'pdf',said:said(i<2?1:2),group:i<2?'Jan':'Feb',...more(n)}));
 // In each group the first is a page; the other is not there yet.
 g.draw(files(n=>n==='a'||n==='c'?{state:'away',about:null}:{state:'waiting'}));const spots=new Map(g.Surface.byDays(true)),back=files(()=>({}));for(const c of back)c.spot=spots.get(c.handle);
 const apart=()=>{const all=['a','b','c','d'].map(h=>g.Surface.box('s:'+h)),over=(p,q)=>p.x<q.x+q.w&&q.x<p.x+p.w&&p.y<q.y+q.h&&q.y<p.y+p.h;
  all.forEach((p,i)=>all.slice(i+1).forEach((q,k)=>assert.ok(!over(p,q),'cards '+i+' '+(i+1+k))));const [one,two]=['g:1','g:2'].map(id=>{const [x,y,w,h]=px(g.frame(id));return {x,y,w,h}});assert.ok(!over(one,two),'frames');return two.y>one.y};
 assert.ok(apart(),'one stands below the other');g.draw(back);assert.ok(apart());for(const v of g.views)v.on.ready();g.calm();assert.ok(apart());
 // The same in a window opened later.
 const later=desk([]);later.room(500,2400);Object.assign(later.ties,g.ties);later.Surface.draw({space:2,open:[],files:back,groups:g.ties.groups,links:[],labels:new Map(back.map(c=>[c,{name:c.name,more:''}]))});
 const boxes=back.map(c=>later.Surface.box(c.handle));for(let i=1;i<4;i++)assert.ok(boxes[i].y>=boxes[i-1].y+boxes[i-1].h+(i===2?44:0),'opened later '+i);
});
test('a new card goes below those of its group, and what lies in the way goes down, a group as a whole',()=>{
 const d=desk([{id:'g:1',name:'Mar 2024',cards:['s:a','s:b']},{id:'g:2',name:'Apr 2024',cards:['s:e','s:g']}]),foot=d.Surface.box('s:a').h,next=foot+14+28+44,files=[f('a'),f('b',344),f('c',1200),f('e',0,next),f('g',344,next),f('h',0,next+foot+40)];d.draw(files);
 const box=h=>d.Surface.box('s:'+h),{spot,moves}=plain(d.Surface.below(f('n'),['s:a','s:b'])),to=new Map(moves);
 assert.ok(spot.x===0&&spot.y>=box('a').y+box('a').h,'at the foot of a column');assert.deepEqual([...to.keys()].sort(),['s:e','s:g','s:h'],'what is beside it stays');
 const by=to.get('s:e').y-box('e').y;assert.ok(by>0&&to.get('s:g').y-box('g').y===by&&to.get('s:e').x===0);
 // Laid down like this no frame and no card lies on another.
 d.ties.groups=[{id:'g:1',name:'Mar 2024',cards:['s:a','s:b','s:n']},{id:'g:2',name:'Apr 2024',cards:['s:e','s:g']}];d.draw([...files.map(c=>({...c,spot:{...c.spot,...(to.get(c.handle)||{})}})),{...f('n'),spot}]);
 const [p,q]=[d.T.frames('g:2')[0],d.T.frames('g:1')[0]],on=(a,b)=>a.x<b.x+b.w&&a.x+a.w>b.x&&a.y<b.y+b.h&&a.y+a.h>b.y;assert.ok(!on(p,q));for(const h of ['c','h'])assert.ok(!on(box(h),p)&&!on(box(h),q));
 // With room below nothing moves.
 const free=desk();free.draw([f('a'),f('b',344),f('c',1200)]);assert.deepEqual(plain(free.Surface.below(f('n'),['s:a','s:b']).moves),[]);
 assert.equal(free.Surface.below(f('n'),['s:zz']),null);
 // A loose card that only touches the frame goes down too where the new one would come to lie on it, and nothing else it meets is covered.
 const low=desk([{id:'g:1',name:'Mar 2024',cards:['s:a','s:b']}]);low.draw([f('a'),f('b',344),f('c',20,foot+10),f('h',0,foot*2+60)]);const got=plain(low.Surface.below(f('n'),['s:a','s:b'])),went=new Map(got.moves),lies=h=>({...low.Surface.box('s:'+h),...(went.has('s:'+h)?{y:went.get('s:'+h).y}:{})});
 const fresh={...got.spot,h:foot};assert.ok(went.has('s:c')&&!on(lies('c'),fresh)&&!on(lies('h'),fresh)&&!on(lies('c'),lies('h')));
 // What stands close beside the frame, or close above it, is not in the way.
 const beside=desk([{id:'g:1',name:'Mar 2024',cards:['s:a','s:b']}]);beside.draw([f('a'),f('b',344)]);const frame=plain(beside.T.frames()[0]);beside.draw([f('a'),f('b',344),f('c',frame.x+frame.w+6,60),f('g',frame.x+frame.w+6,foot+30),f('h',0,frame.y-foot-6)]);assert.deepEqual(plain(beside.Surface.below(f('n'),['s:a','s:b']).moves),[]);
 // A drawing keeps its place, and what lies on it: then the card goes where there is room.
 for(const [mark,there] of [[{x:40,y:foot+40,w:10,h:10},false],[{x:40,y:next+20,w:10,h:10},false],[{x:1300,y:20,w:10,h:10},true]]){const m=desk([{id:'g:1',name:'Mar 2024',cards:['s:a','s:b']}]);m.draw([f('a'),f('b',344),f('e',0,next)]);m.window.Strokes={places:()=>[mark]};assert.equal(!!m.Surface.below(f('n'),['s:a','s:b']),there,JSON.stringify(mark))}
});
