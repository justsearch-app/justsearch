// The ground the cards of a Space lie on, and what a card shows: places, hands, keys, pictures.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {join}=require('node:path');
const test=require('node:test');
const vm=require('node:vm');
const {Node}=require('./dom.cjs');
const read=f=>fs.readFileSync(join(__dirname,'..',...f.split('/')),'utf8');
let source=read('workspace.js'),cards=read('look/cards.js'),style=read('workspace.css');
const plants={
 'surface-view-kept-as-shifted':["own&&cam.beside?own.cam:{...cam,...aimed()}","cam"],
 'surface-open-file-forgotten':["if(anew&&now.open?.length)beside(now.open[0]);",""],
 'surface-pull-closes':["kind==='frame'&&!moved&&!cancel&&!many&&!done.spent","kind==='frame'&&!cancel&&!many&&!done.spent"],
 'surface-one-press-closes-two':["brush.spent=Float.used(e)||!!picked.size||","brush.spent="],
 'surface-escape-keeps-the-chosen':['return false;unpick()},g)','return false},g)'],
 'surface-escape-leaves-the-card-there':['brush.off=Escape.add(letGo);',''],
 'surface-all-at-once':['while(busy<STILL&&waiting.length)','while(waiting.length)'],
 'surface-mail-as-its-mailbox':["PAGED=['pdf','docx',...SLIDES]","PAGED=['pdf','docx','mbox',...SLIDES]"],
 'surface-out-of-sight-drawn':["Cards.want([...cards.values()].filter(c=>inSight(c))","Cards.want([...cards.values()]"],
 'surface-helper-kept':['empty(c);c.node.remove()','c.node.remove()'],
 'surface-trouble-unasked':["c.asked=true;host.check(f.handle)","c.asked=true"],
 'surface-locked-unsaid':["told(why?.message)||",""],
 'surface-locked-and-empty':["toggle('bare',bare(c))","toggle('bare',false)"],
 'surface-counts-tries-too':["if(no)return failed(","if(no&&!no.classList.contains('slow')&&(c.tries=(c.tries||0)+1)<3){mine.close();waiting.push(c);return next()}if(no)return failed("],
 'surface-too-heavy-takes-the-picture':["if(c.pic?.v===mine.v&&mine.v)empty(c);else mine.close();","empty(c);"],
 'surface-white-while-drawn':["box=make('div','cardPage coming')","box=make('div','cardPage')"],
 'surface-words-gone-while-drawn':["c.face.replaceChildren(...(words?[said(c.f)]:[]));","c.face.replaceChildren();"],
 'surface-name-loses-its-end':['if((short[i]?cut(c,short[i]):','if((short[i]?false:'],
 'surface-words-travel-as-a-picture':["l.words=!c.pic","l.words=!!c.pic"],
 'surface-name-cut-though-it-fits':['s.clientHeight+line/2','s.clientHeight+2'],
 'surface-name-stays-cut':['all.forEach(uncut);',''],
 'surface-scan-words-first':['speaks(c.f)&&!c.f.scanned&&!photo(c.f)','speaks(c.f)'],
 'surface-nothing-said-while-drawn':["face.classList.add('late')",""],
 'surface-lost-opens':["card.f.state!=='checking'&&card.kind!=='lost'","card.f.state!=='checking'"],
 'surface-move-unsaved':["host.moved([...of.keys()].map(c=>[c.f.handle,saved(c)]),ties)","0"],
 'surface-moves-one-only':['new Map(chosen(brush.card).map','new Map([brush.card].map'],
 'surface-never-compares':["...(compare?[spare(b(t('Compare'),compare))]:[]),",""],
 'surface-drop-anywhere':['spot:at(x-18,y-15)','spot:at(0,0)'],
 'surface-keyboard-lost':['left[Math.min(held,left.length-1)].name.focus({preventScroll:true})',''],
 'surface-pictures-when-off':["&&host.pictures()&&(sheet(f)","&&(sheet(f)"],
 'surface-card-behind-the-file':["if(mine&&!covered)bring(mine);","if(mine&&!covered&&moved)bring(mine);"],
 'surface-ground-moves-with-a-file':["if(!moved){cam.beside=true;","if(!moved){if(!covered)glide({...cam,x:cam.x-9});cam.beside=true;"],
 'surface-next-card-hidden':["if(mine&&!covered)bring(mine);","if(mine&&!covered&&!moved)bring(mine);"],
 'surface-view-not-back':["if(to&&cam.beside)glide(to.cam.auto?fitted():to.cam)","if(false)0"],
 'surface-open-card-unmarked':["!!drawn?.open?.includes(c.f.handle)||",""],
 'surface-own-view-taken':["if(to&&cam.beside)glide(","if(to)glide("],
 'surface-moved-behind-a-file':["if(mine&&!covered)bring(mine);","if(mine)bring(mine);"],
 'surface-dropped-under-a-file':["(host.bare?.(x,y)??true)","true"],
 'surface-layout-dropped':['{content-visibility:hidden;visibility:hidden}','{display:none}'],
 'surface-frames-run-ahead':['{opacity:0;transition:none}','{opacity:0}'],
 'surface-card-moves-the-page':['.spaceCard,.cardFace{contain:strict}',''],
 'surface-measured-without-width':["c.node.style.width=c.spot.w+'px';",""],
 'surface-buttons-alike':["f.excerpt?t('Take this passage out of the Space'):t('Take {file} out of the Space',{file:words})","t('Take out of the Space')"],
 'surface-not-fitted-wider':['if(cam.auto&&(!was||was.w!==s.w||was.h!==s.h))','if(cam.auto&&!was)'],
 'surface-view-taken-back':['x:x-px*z,y:y-py*z,z,auto:false','x:x-px*z,y:y-py*z,z,auto:true'],
 'surface-picture-over-the-next':["remeasure(list,by=till)","remeasure(list,by=null)"],
 'surface-picture-stays-cut':["c.old||c.tight||wide","c.old||wide"],
 'surface-arranged-as-cut':["whole(all);board(","board("],
 'surface-larger-type-grows-cards':["c.node.classList.add('plain');",'0;'],
 'surface-larger-type-cuts-names':['larger.get(c)||0','0'],
 'surface-larger-than-life':['floor,1);','floor,r.r>2500?2:1);'],
 'surface-fitted-anew-on-return':["if(anew&&cam.auto&&cam.of&&","if(false&&cam.of&&"],
 'surface-return-to-another-size':["cam.of.w===s.w&&cam.of.h===s.h&&allSeen(1)","allSeen(1)"],
 'surface-return-misses-what-came':["cam.of.h===s.h&&allSeen(1)","cam.of.h===s.h"],
 'surface-one-card-fitted-anew':["cam.of.h===s.h&&allSeen(1)","cam.of.h===s.h&&allSeen()"],
 'surface-fit-leaves-some-out':["onclick=()=>fit(true,LEAST);","onclick=()=>fit();"],
 'surface-undo-gone-with-the-cards':["n>0||!cards.size&&!turning&&","n>0||!cards.size&&"],
 'surface-worded-file-without-its-page':["&&(photo(f)||PAGED.includes(f.type)));","&&(photo(f)||PAGED.includes(f.type)&&!(f.type==='docx'&&worded(f))));"],
 'surface-pulled-card-shrinks':["card.spot=saved(card);",""],
 'surface-mail-as-its-scan':["mailIn=f=>f.mail||f.about?.mail||null,","mailIn=f=>f.mail||f.about?.mail&&!f.scanned&&f.about.mail||null,"],
 'surface-saved-mail-called-by-its-file':["nameOf=(f,label)=>saved(f)?subjectOf(f.about.mail):label.name","nameOf=(f,label)=>label.name"],
 'surface-changed-unsaid':["(f.state==='changed'||!f.excerpt&&waits(f)?', '","(!f.excerpt&&waits(f)?', '"],
 'surface-changed-file-loses-its-words':["f.state==='waiting'&&worded(f)","false"],
 'surface-gone-card-under-the-next':["(c.face||c.kind==='lost'||!c.f.excerpt&&waits(c.f))&&free","c.face&&free"],
 'surface-gone-file-loses-its-words':["if(kind==='lost')inner.append(note(f,true));\n    if(speaks(f))","if(kind==='lost')inner.append(note(f,true));\n    else if(speaks(f))"],
 "surface-one-picture-measures-all":["&&!allSeen()&&!there(","&&!there("],
 'surface-larger-and-blurred':["||needs(c)>c.sharp*SHARP",""],
 'surface-blank-while-larger':["busy++;c.next=mine;","busy++;if(c.shown===shows(f))c.pic?.close();c.next=mine;"],
 'surface-kept-under-the-results':["for(const p of sides()||[r]){","for(const p of [r]){"],
 'surface-ground-moves-while-keeping':["if(host.list?.()){owed=c||owed;paint();return}",""],
 'surface-taking-out-moves-the-rest':["cam.auto&&(fresh.length||framed&&!lost","lost&&cam.auto)fit();else if(cam.auto&&(fresh.length||framed"],
 'surface-new-card-on-another':['if(!clash({x,y,...s},near))return {x,y,...s}','return {x,y,...s}'],
 'surface-arranged-apart':["const key=c.f.identity||c.f.handle;","const key=c.f.handle;"],
 'surface-order-unsaved':['host.moved([...to].map(([c])=>[c.f.handle,saved(c)]),more)','0'],
 'surface-small-far-away':['clamp(.78/z,1,2.6)','1'],
 'surface-cut-without-a-sign':["?'named':'more')","?'named':'none')"],
 'surface-says-its-kind-only':["if(f.about.head)says.append","if(false)says.append"],
 'surface-table-as-text':["f.about?.rows?.length","false"],
 'surface-words-not-shown':["f.passage?.words||(f.state","''||(f.state"],
 'surface-frame-marks-text':["if(brush)e.preventDefault()","0"],
 'surface-frame-misses':['const now=new Set([...brush.had,...hit])','const now=new Set(brush.had)'],
 'surface-ground-not-pushed':['e.button===1||e.ctrlKey||e.metaKey||grab','e.button===1'],
 'surface-found-card-wears-another-sign':["c.node.classList.add('pointedOut')","c.node.classList.add('ring')"],
 'made-note-keeps-its-last-word':['if(c.f.said?.note)return 0;',''],
 'made-name-under-the-fade':['c.full=c.f.said?room<=','c.full=c.f.said?0*'],
 'made-day-takes-no-line':['-day)/line',')/line'],
 'made-note-under-its-edge':["s.style.setProperty('--room',clamp(room,1,3));",""],
 'made-note-over-the-name':["-day-more-3)","-day)"],
 'made-day-unsaid':["if(day)t.append(make('small','cardDay',day))","if(day)t.append(make('small','cardDay',f.said.note?day:''))"],
 'made-undated-otherwise':["if(f.said)return about","if(f.said?.day||f.said?.note)return about"],
 'made-empty-file-cut':['c.f.said&&!c.spot.own?Made.low(c.f.said):LEAST','c.f.said?.note&&!c.spot.own?138:LEAST'],
 'made-note-without-room':['Made.low(c.f.said)','124'],
 'made-name-said-twice':['&&!f.said.note.startsWith(nameOf(f,label))',''],
 'made-name-of-the-file-lost':["if(noted(f,label))t.append(make('small','cardMore',nameOf(f,label)));",""],
 'made-day-not-aloud':["(f.said?.day?', '+Made.day(f.said):'')","''"],
 'made-old-heading-stays':["host.pictures(),f.said,f.group,","host.pictures(),f.said,"],
 'made-arranged-as-any':["if(!fresh.length&&dated()){","if(false){"],
 'made-cards-grow-with-pictures':["c.f.said&&c.face?Made.LIMIT*","false?Made.LIMIT*"],
 'made-hand-overruled':['c.f.said&&!c.spot.own?Made','c.f.said?Made'],
 'surface-flies-with-others':["if(now.returns)travel(moved);else for","if(moved.size)travel(moved);else for"],
 'surface-taken-back-at-once':["if(now.returns)travel(moved);else for","for"],
 'made-taken-out-of-the-hand':['if(inHand(c))(brush','if(0)(brush'],
 'made-ground-goes-from-under-the-hand':['if(!brush?.laid)fit(false)','fit(false)'],
 'made-new-card-pulls-the-ground':['&&!cam.beside&&!brush?.moved)if(host.list','&&!cam.beside)if(host.list'],
 'made-let-go-of-where-it-was':['c.spot=done.laid?.get(c)||from','c.spot=from'],
 'made-hands-height-lost-when-arranged':['own:!first&&c.spot.own','own:false'],
 'made-says-it-twice':['speaks=f=>worded(f)&&!f.said?.note','speaks=f=>worded(f)'],
 'surface-size-forgotten':["host.moved([[card.f.handle,{...card.spot}]])","0"],
 "surface-farthest-first":["sort((a,b)=>far(a)-far(b))","sort((a,b)=>far(b)-far(a))"],
 "surface-view-left-open":["box.replaceChildren(s.image);mine.v.close();","box.replaceChildren(s.image);"],
 'surface-page-as-high-as-a-photo':["own:Math.min(all,w*FULL)","own:all>2*w?all:Math.min(all,w*FULL)"],
 'surface-photo-cut-by-itself':["high:wide*ratio,all:high,own:high}","high:wide*ratio,all:high,own:Math.min(high,w*2)}"],
 'surface-old-height-is-a-hands':["high=c.spot.own&&!c.f.film?","high=(c.spot.own||c.spot.h>600)&&!c.f.film?"],
 "surface-only-wider":["if(Math.abs(dy)>=ACROSS){","if(false){"],
 "surface-wider-is-higher-too":["Math.abs(dy)>=ACROSS","true"],
 "surface-higher-than-there-is":["c.spot.own&&!c.f.film?Math.min(c.spot.h,all)","c.spot.own&&!c.f.film?c.spot.h"],
 'surface-note-in-the-margin-cut':["lie=drawn.length?","lie=false?"],
 'surface-every-note-widens':["seen=lie.filter(m=>m[3]>t&&m[1]<till)","seen=lie"],
 'surface-note-of-another-page':["one.page===(c.f.face?.page||c.pic?.paper?.page)","true"],
 'surface-place-of-no-such-page':["if(f.face&&(f.face.page!==s.page","if(false&&(f.face.page!==s.page"],
 'surface-slow-page-given-up':["if(slow&&!c.pic&&!c.again)","if(false)"],
 'surface-slow-page-asked-for-ever':["if(slow&&!c.pic&&!c.again)","if(slow&&!c.pic)"],
 "surface-kept-place-found-anew":["face=f.face||faceOf(f,s)","face=faceOf(f,s)"],
 "surface-place-without-marks":["c.f.face?.marks||[]","[]"],
 "surface-found-place-forgotten":["c.shown=shows(f);host.face(f,face)","c.shown=shows(f)"],
 "surface-found-page-one":["f.face?.page||f.found?.page||1","f.face?.page||1"],
 "surface-page-last-read":["f.face?.page||f.found?.page||1","f.face?.page||f.found?.page||f.view?.page||1"],
 "surface-view-asked-after-each-picture":["&&!there(fitted()))follow()",")follow()"],
 "surface-lone-name-fades":["c.inner.children.length<2?'named':'more'","'more'"],
 'surface-play-as-a-hand':[".sign,.cardStart,.fvTime,",".sign,"],
 'surface-passage-plays':["!!f.plays&&!f.excerpt&&open(f)","!!f.plays&&open(f)"],
 'surface-player-goes-with-the-words':["  if(!c.over){\n","  if(true){\n"],
 'surface-long-reason-on-the-card':["words.match(/^(.+?)\\. (.+)$/su)||[,words,more]","[,words,more]"],
 'surface-plays-on-taken-out':["function drop(c){hush(c);","function drop(c){"],
 'surface-plays-on-left-out':["if(c.play&&!plays(f))hush(c);",""],
 'surface-unseen-video-stays-small':["c.f.film=ratio;host.anew(c)","host.anew(c)"],
 'surface-film-in-the-room-of-a-line':["if(c.f.film)return 1200;",""],
 'surface-film-as-low-as-its-line':["c.spot.own&&!c.f.film?","c.spot.own?"],
 'surface-film-covers-for-good':["tuck(e);\n","\n"],
 'surface-line-of-any-height':["c.over.style.setProperty('--named',c.name.offsetHeight+'px')","0"],
 'surface-playing-picture-stays-small':['for(const c of cards)c.play?.look();',''],
 'surface-film-gone-while-it-plays':["c.play?.resting()&&",""],
 'surface-stays-large-afterwards':["delete c.f.film;\n","\n"],
 'surface-player-over-the-name':["c.over.style.height=c.at?c.face.offsetHeight+'px':'';",""],
 'surface-words-under-the-player':["classList.contains('footed')&&c.over?.offsetHeight||0","classList.contains('footed')&&0"],
 'surface-place-of-the-card-lost':["kept(view){host.view(c.f,view)}","kept(view){}"],
 'surface-found-word-heard-for-ever':["c.f.at=null;",""],
 'surface-silent-why':["host.first(f.handle));box.append(c.no)","host.first(f.handle))"],
 "surface-picture-cut-for-room":["if(whole(c.f)&&!c.spot.own&&tall<c.at.all-1)","if(false)"],
};
if(process.env.JSR_SURFACE_PLANT){
 const [before,after]=plants[process.env.JSR_SURFACE_PLANT]||[],all=[source,cards,style];
 assert.ok(before&&all.reduce((n,s)=>n+s.split(before).length-1,0)===1,'known, unique mutation');[source,cards,style]=all.map(s=>s.split(before).join(after));
}
const ground=on=>require('./ground.cjs')([cards,source])(on);
const f=(name,x=0,more={})=>({handle:'s:'+name,identity:'i-'+name,name:name+'.pdf',parent:'/d',full:'/d/'+name,type:'picture',state:'same',space:1,spot:{x,y:0,w:300,h:236},view:null,...more});
const text=(name,x=0,more={})=>f(name,x,{type:'docx',about:{head:'',says:'Some first words.'},...more});

test('pictures are drawn two at a time, the nearest to the middle first, and only for the cards in sight',()=>{
 const g=ground();g.room(1400,700);g.draw([f('a'),f('b',330),f('c',660)]);assert.deepEqual(g.live(),['b.pdf','a.pdf']);
 g.views[0].on.ready();assert.deepEqual(g.live(),['a.pdf','c.pdf'],'a picture needs no view behind it');
 const n=ground();n.els.canvasPlus.onclick();n.draw([f('a'),f('b',330),f('far',9000)]);n.views[0].on.ready();n.views[1].on.ready();assert.equal(n.views.length,2);
});
test('a file without pages is shown by its words, a program line by line, a passage by its words, and a table as its sheet',()=>{
 const rows={rows:[['Month','Sales'],['Jan','7710']]},g=ground();g.draw([text('a',0,{type:'text',about:{head:'Lost card',says:'I reported it.'}}),text('c',330,{type:'code',about:{says:'if x:\n    y'}}),
  text('p',660,{excerpt:true,passage:{words:'My own words.',page:3}}),text('t',990,{type:'csv',about:rows})]);
 assert.equal(g.card('a').querySelector('.cardSays').textContent,'Lost cardI reported it.');assert.ok(g.card('c').querySelector('.cardSays').classList.contains('lines'));assert.match(style,/\.cardSays\.lines\{white-space:pre;/u);
 assert.equal(g.card('p').querySelector('.cardWords').textContent,'My own words.');assert.match(g.grip('p').attrs['aria-label'],/from p\.pdf, page 3/u);
 const cells=()=>g.card('t').querySelectorAll('td').map(c=>c.textContent);assert.equal(g.views.length,1);
 g.views[0].on.ready({high:236});assert.deepEqual(cells(),[]);assert.equal(g.Surface.box('s:t').h,64+150,'as high as the sheet at that width');
});
test('a file that cannot be shown says why on its card, which is no higher than that',()=>{
 const g=ground();g.draw([f('a',0,{type:'pdf'}),f('b',330)]);
 const view=n=>g.views.find(v=>v.file.name===n+'.pdf');view('a').on.failed({message:'Locked with a password'});
 const face=g.card('a').querySelector('.cardFace');assert.equal(face.textContent,'Locked with a password');
 assert.ok(face.classList.contains('bare'));assert.ok(!face.style.height);assert.match(style,/\.cardFace\.bare\{contain:content;/u);
 view('b').on.ready();assert.ok(!g.card('b').querySelector('.cardFace').classList.contains('bare'));
});
test('a changed or gone file keeps its last words on the card, and says which of the two it is',()=>{
 const g=ground();
 g.draw([text('a',0,{state:'waiting'}),text('b',330,{state:'gone'}),text('n',990,{state:'waiting',about:null}),text('p',1320,{state:'waiting',about:null,excerpt:true,passage:{words:'Kept.'}})]);
 const of=n=>{const c=g.card(n);return [!!c.querySelector('.cardNew'),/lost s:/u.test(c.textContent),c.querySelector('.cardSays')?.textContent||'']};
 assert.deepEqual(['a','b','n','p'].map(of),[[true,false,'Some first words.'],[false,true,'Some first words.'],[false,true,''],[false,true,'']]);
 assert.match(g.grip('a').attrs['aria-label'],/, changed/u);
});
test('a file with pages shows its page, whatever words are known of it and however wide the card is',()=>{
 const g=ground(),kinds=()=>[...g.els.canvasWorld.children].map(n=>['look','text','photo'].find(k=>n.classList.contains(k)));
 g.draw([text('a'),text('b',344,{about:null}),text('c',688,{type:'pdf'}),text('d',1032,{type:'pptx'}),text('e',1376,{type:'md'}),f('z',1720,{type:'zip'}),f('p',2064)]);assert.deepEqual(kinds(),['look','look','look','look','text','text','photo']);
});
// What a view tells of the page that stands in it: 100 wide, `ratio` high, and where on it anything stands.
const paper=(ratio,box=[0,0,1,1],more={})=>({page:1,ratio,w:100,h:100*ratio,image:new Node('img'),words:[],found:[],at:-1,box,...more});
const stand=(v,p)=>{if(p)v.page=p;v.on.ready()},high=(g,h='a')=>g.Surface.box('s:'+h).h,HEAD=64;
test('one rule for the height: a photo and a slide are whole, a page ends below its last line and shows no more than a glance takes in',()=>{
 const of=(more,p)=>{const g=ground();g.draw([f('a',0,more)]);stand(g.views[0],p);g.calm();return high(g)-HEAD};
 assert.equal(of({},paper(1.5)),450);assert.equal(of({},paper(2.1)),630);assert.equal(of({type:'pptx'},paper(.75)),225);
 for(const n of [1.4,3])assert.equal(of({type:'pdf'},paper(n)),336,'a full page goes on below');
 // Five lines at the top of a page: 264 of 300 points for its 80 parts of a hundred, 330 for all of it.
 assert.equal(of({type:'pdf'},paper(1.4,[.1,.05,.9,.3])),Math.round((.3-.05)*1.4*330+.02*.8*330+14));
});
test('a height saved by an older version is not a hand’s: the card is as high as what is in it',()=>{
 const g=ground();g.draw([f('a',0,{type:'pdf',spot:{x:0,y:0,w:300,h:663}})]);stand(g.views[0],paper(1.4,[.1,.05,.9,.3]));g.calm();assert.ok(high(g)<220);
 const full=ground();full.draw([f('a',0,{type:'pdf',spot:{x:0,y:0,w:300,h:663}})]);stand(full.views[0],paper(1.4));full.calm();assert.equal(high(full),HEAD+336);
 const own=ground();own.draw([f('a',0,{type:'pdf',spot:{x:0,y:0,w:300,h:430,own:true}})]);stand(own.views[0],paper(1.4));own.calm();assert.equal(high(own),430,'a hand’s stays, and all of the page would be more');
});
test('the corner makes every kind of card higher and lower, not beyond all there is, and near its own height the card has its own again',()=>{
 const pulled=(more,p,dx,dy)=>{const g=ground();g.draw([f('a',0,more)]);if(g.views[0])stand(g.views[0],p);g.calm();const z=g.zoom();g.did.length=0;g.pull('a',dx*z,dy*z);const [,[[,spot]]]=g.said().find(d=>d[0]==='moved');return [spot.w,high(g)-HEAD,spot.own]};
 const full=paper(1.4),note={type:'text',about:{head:'',says:'long '.repeat(200)}};
 assert.deepEqual(pulled({type:'pdf'},full,0,60),[300,396,true]);assert.deepEqual(pulled({type:'pdf'},full,0,-100),[300,236,true]);assert.deepEqual(pulled({type:'pdf'},full,0,900),[300,420,true],'no higher than its page');
 assert.deepEqual(pulled({},paper(1.5),0,-200),[300,250,true],'a photo is cut by the hand alone');assert.deepEqual(pulled({},paper(1.5),0,-40),[300,450,false]);assert.deepEqual(pulled({},paper(1.5),0,300),[300,450,false],'and never larger than all of it');
 assert.deepEqual(pulled({type:'pdf'},full,100,0),[400,448,false],'only wider: the page is larger, and the card as high as it comes');
 const [w,h,own]=pulled(note,null,0,100);assert.ok(w===300&&own&&h+HEAD===336);
});
test('a card pulled over the next one stays as large as the hand left it, also once a new picture stands',()=>{
 const g=ground();g.draw([f('a',0,{face:{page:1,ratio:1.2,cut:[0,0,1,1],marks:[]}}),text('under',0,{spot:{x:0,y:480,w:300,h:236}})]);stand(g.views.find(v=>v.file.name==='a.pdf'),paper(1.2));g.calm();g.pull('a',200,140);const was=high(g);assert.ok(was>500);
 stand(g.views.at(-1),paper(1.2));g.calm();assert.ok(high(g)>was-40,String([was,high(g)]));
});
test('a picture that arrives measures its own card, not all the others, and the view still makes room for a high one',()=>{
 const g=ground();g.room(700,300);g.draw([f('a'),text('b',344,{type:'text'})]);let asked=0;Object.defineProperty(g.card('b').querySelector('.cardIn'),'offsetHeight',{get(){asked++;return 90}});
 const was=high(g);stand(g.views.find(v=>v.file.name==='a.pdf'),paper(.5));g.calm();assert.notEqual(high(g),was);assert.equal(asked,0);
 const n=ground();n.room(700,300);n.draw([f('a'),text('b',344)]);const zoom=n.zoom();stand(n.views.find(v=>v.file.name==='a.pdf'),paper(1.8));n.calm();assert.ok(n.zoom()<zoom,'all of it is seen');
});
test('where the view can show no more, a picture that arrives does not move it nor touch the other cards',()=>{
 const g=ground();g.room(900,700);const all=[f('a'),text('b',344,{type:'text'}),text('far',9000,{type:'text'})];g.draw(all);let asked=0;Object.defineProperty(g.card('b').querySelector('.cardIn'),'offsetHeight',{get(){asked++;return 90}});
 stand(g.views[0],paper(.72));g.calm();assert.equal(asked,0);
});
test('with less room below it a picture is smaller, and still whole',()=>{
 const g=ground();g.draw([f('a'),text('under',0,{type:'text',spot:{x:0,y:300,w:300,h:236}})]);stand(g.views[0],paper(1.2));g.calm();const face=g.card('a').querySelector('.cardFace'),page=g.card('a').querySelector('.cardPage').style;
 assert.equal(high(g),284);assert.equal(Math.round(parseFloat(page.height)),parseFloat(face.style.height));assert.ok(parseFloat(page.width)<200&&parseFloat(page.left)>50,'in the middle');
});
test('what is known of its page makes a card its size at once, and nothing jumps when the picture stands',()=>{
 const g=ground(),face={page:3,ratio:1.4,cut:[.1,.4,.9,.95],marks:[[.2,.5,.3,.52,0]]};g.draw([f('a',0,{type:'pdf',face})]);const was=high(g);
 assert.equal(g.views[0].file.cut.page,3);assert.equal(g.views[0].file.words.length,0,'nothing is searched for again');stand(g.views[0],paper(1.4,[.1,.1,.9,.9],{page:3}));g.calm();
 assert.equal(high(g),was);assert.deepEqual(g.said().filter(d=>d[0]==='face'),[],'nor told again');assert.equal(g.card('a').querySelector('.fvMarks').children.length,1,'with its marks');
});
test('kept from a search, a card shows the found part with its marks, and that is told once to be kept',()=>{
 const word=(x,y)=>[x,y,x+9,y+2],lines=[];for(let y=10;y<130;y+=4)for(let x=10;x<90;x+=10)lines.push(word(x,y));
 const g=ground();g.draw([f('a',0,{type:'pdf',found:{page:2,words:['boiler'],lines:[]}})]);assert.deepEqual([g.views[0].file.cut.page,g.views[0].file.words],[2,['boiler']]);
 stand(g.views[0],paper(1.4,[.1,.07,.88,.92],{page:2,words:lines,found:[[[30,50,39,52]]],at:0}));g.calm();
 const [[,file,face]]=g.said().filter(d=>d[0]==='face');assert.equal(file.handle,'s:a');assert.equal(face.page,2);assert.ok(face.cut[1]>.1&&face.cut[1]<50/140,'from a little above it');assert.deepEqual(face.marks,[[.3,.3571,.39,.3714,0]]);
 g.draw([f('a',0,{type:'pdf',face})]);assert.equal(g.views.length,1,'and drawn once');
});
test('a mail saved as a file is called by its subject, with who sent it and the day in words',()=>{
 const g=ground();g.draw([text('ticket 1',0,{type:'mail',scanned:true,about:{says:'Coach C.',mail:{subject:'Your e-ticket',from:'Rail Bookings <tickets@rail.example>',date:'2025-02-10'}}})]);
 const says=q=>g.card('ticket 1').querySelector(q).textContent;assert.equal(g.views.length,0);assert.deepEqual([says('.cardName'),says('.cardMore'),says('.cardSays')],['Your e-ticket','Rail Bookings, 10 February 2025','Coach C.']);
 assert.equal(g.grip('ticket 1').attrs['aria-label'],'Your e-ticket, Rail Bookings, 10 February 2025');assert.equal(g.grip('ticket 1').dataset.tip,'/d/ticket 1','the file is told when pointed at');
});
test('the card of one mail shows the words of that mail, also in a mailbox with scans, never the first page of the mailbox',()=>{
 const g=ground(),mail={print:'p4',subject:'Mail 4',from:'Anna <a@x.example>',date:'2025-12-04'},of=(name,x,more={})=>f(name,x,{type:'mbox',scanned:true,mail,about:{head:'',says:'mango'},...more});
 g.draw([of('box',0),of('empty',400,{about:{}}),f('scan',800,{type:'pdf',scanned:true})]);
 assert.equal(g.card('box').querySelector('.cardSays').textContent,'mango');assert.equal(g.card('empty').querySelector('.cardFace'),null);
 assert.equal(g.views.length,1,'only the scan is drawn');
});
test('without previews a card says its folder, a table its first rows, and nothing is drawn',()=>{
 const g=ground(false);g.draw([f('a'),text('t',330,{type:'csv',about:{rows:[['Month','Sales'],['Jan','7710']]}})]);assert.equal(g.views.length,0);assert.deepEqual(g.card('t').querySelectorAll('td').map(c=>c.textContent),['Jan','7710']);assert.equal(g.card('a').querySelector('.cardSays').textContent,'/d');
});
test('the card of a file left out meanwhile is another one, so an open tip on it goes',()=>{
 const g=ground(),a=text('a');g.draw([a]);const was=g.grip('a');assert.match(was.dataset.tip,/\/d\/a/u);
 const out={...a,name:null,parent:null,full:null,about:null,state:'left-out'};g.draw([out]);
 const now=g.grip('a');assert.ok(!was.isConnected&&now!==was);assert.equal(now.dataset.tip,'');
 g.draw([out]);assert.equal(g.grip('a'),now,'and stays then');
});
test('behind a file that covers everything the cards keep their layout, and nobody sees them',()=>{
 assert.match(style,/#canvasGround\[inert\]\{content-visibility:hidden;visibility:hidden\}/u);
});
const right=(g,h)=>{const v=g.Surface.view(),b=g.Surface.box('s:'+h);return (b.x+b.w)*v.z+v.x},left=(g,h)=>{const v=g.Surface.view();return g.Surface.box('s:'+h).x*v.z+v.x};
test('beside an open file its card stays in sight, and once the file is closed the view is as before',()=>{
 const g=ground();g.room(900,700);const all=['a','b','c'].map((n,i)=>text(n,i*344));g.draw(all);const was={...g.Surface.view()};
 g.cut(500,'s:c');assert.ok(left(g,'c')>=0&&right(g,'c')<=400&&right(g,'c')>=370,'its card, just beside the file');assert.ok(g.Surface.view().z>=.55,'and it can still be read');
 g.cut(500,'s:a');assert.ok(left(g,'a')>=0&&right(g,'a')<=400,'the next one');
 g.draw(all,['s:a']);assert.deepEqual(['a','b'].map(n=>g.card(n).classList.contains('reading')),[true,false]);
 g.cut(0,null);const {x,y,z}=g.Surface.view();assert.deepEqual({x,y,z},{x:was.x,y:was.y,z:was.z});
 // A file that goes along into another Space and closes there.
 const show=(space,files,open=[])=>{g.Surface.draw({space,open,files,groups:[],links:[],labels:new Map(files.map(f=>[f,{name:f.name,more:''}]))});g.calm()},view=()=>{const {x,y,z}=g.Surface.view();return [x,y,z]};
 show(2,[text('z')]);const free=view();show(1,all);g.cut(500,'s:new');show(2,[text('z')],['s:new']);g.cut(0,null);assert.deepEqual(view(),free);
});
test('opening a file leaves the ground as it is where its card is seen beside it',()=>{
 const g=ground();g.room(1400,700);const all=['a','b','c'].map((n,i)=>text(n,i*344));g.draw(all);const was={...g.Surface.view()},now=()=>{const {x,y,z}=g.Surface.view();return {x,y,z}},at={x:was.x,y:was.y,z:was.z};
 g.cut(700,'s:a');assert.deepEqual(now(),at);g.cut(0,null);assert.deepEqual(now(),at);
});
test('a view the person moved while a file is open stays where it is, and the next file only brings its card into sight',()=>{
 const g=ground();g.room(900,700);const all=['a','b','c'].map((n,i)=>text(n,i*344));g.draw(all);g.cut(500,'s:a');
 const roll=()=>g.els.canvasSurface.fire('wheel',{deltaX:0,deltaY:60,deltaMode:0});roll();const {x,y,z}=g.Surface.view();g.cut(0,null);const now=g.Surface.view();assert.deepEqual([now.x,now.y,now.z],[x,y,z]);
 g.cut(500,'s:a');roll();g.cut(500,'s:c');assert.ok(right(g,'c')<=400&&left(g,'c')>=0);
});
test('a file over the whole window moves nothing behind it',()=>{
 const g=ground();g.room(900,700);g.draw([text('a'),text('b',344),text('far',6000)]);const {x,y,z}=g.Surface.view();g.cover.covered=true;g.cut(0,'s:far');const now=g.Surface.view();assert.deepEqual([now.x,now.y,now.z],[x,y,z]);
});
test('a card is cut off from all around it',()=>{assert.match(style,/\.spaceCard,\.cardFace\{contain:strict\}/u)});
test('all cards are in sight until the person moves the view, and then it stays',()=>{
 const g=ground(),all=[text('a'),text('b',344),text('c',688)];g.draw(all);const small=g.zoom();assert.ok(small<1&&688*small+300*small<=900);
 for(const w of [1400,3000]){g.room(w,1400);assert.equal(g.zoom(),1,'as large as they are, not larger')}
 g.els.canvasMinus.onclick();const mine=g.zoom();g.room(600,700);assert.equal(g.zoom(),mine);
 g.els.canvasFit.onclick();assert.ok(g.zoom()<mine);
});
test('asked for all cards the view shows all, however far apart',()=>{
 const g=ground();g.room(900,700);g.draw([text('a'),text('b',6000)]);assert.equal(g.zoom(),.25,'by itself no smaller than can be read at a glance');
 g.els.canvasFit.onclick();assert.ok(6300*g.zoom()<=900);
});
test('with no card left, undo stays as long as there is something to undo',()=>{
 const g=ground(),dock=g.els.canvasDock;g.draw([]);assert.equal(dock.hidden,true);
 g.Surface.turns(true);assert.deepEqual([dock.hidden,dock.classList.contains('bare')],[false,true]);
 g.draw([text('a')]);assert.equal(dock.classList.contains('bare'),false);g.draw([]);g.Surface.turns(false);assert.equal(dock.hidden,true);
});
test('a file changed since it was read says so in words, also aloud',()=>{
 const g=ground();g.draw([text('a',0,{state:'changed'}),text('b',330)]);
 assert.deepEqual(['a','b'].map(n=>!!g.card(n).querySelector('.cardNew')),[true,false]);
 assert.deepEqual(['a','b'].map(n=>g.card(n).querySelector('.spaceGrip').attrs['aria-label']),['a.pdf, changed','b.pdf']);
});
test('far away the names grow',()=>{
 const g=ground();g.draw([text('a')]);const grow=()=>g.els.canvasWorld.style['--grow'];assert.equal(grow(),1);
 for(let i=0;i<5;i++)g.els.canvasMinus.onclick();assert.ok(grow()>1.8);assert.ok(g.els.canvasWorld.classList.contains('tiny'));
});
test('a name with no room at this distance keeps its end, and is whole again nearer',()=>{
 const g=ground(),low={type:'text',about:null,parent:null},bill=n=>text(n,0,{...low,name:'Severn Energy '+n+'.pdf',spot:{x:0,y:0,w:300,h:80}}),b=text('b',700,{...low,name:'notes.txt'});
 const part=(n,q)=>g.card(n).querySelector(q)?.textContent,high=()=>g.Surface.box('s:2025-10').h,near=g=>{g.Surface.look();g.calm()};
 g.draw([bill('2025-10'),b]);const was=high();assert.equal(part('2025-10','.nameTail'),undefined,'all of it is there');
 g.type.far=2.5;near(g);assert.equal(part('2025-10','.nameTail'),' 2025-10');assert.equal(part('2025-10','.cardName'),'Severn Energy 2025-10.pdf');assert.equal(part('b','.nameTail'),undefined);assert.equal(high(),was);
 g.type.far=1;near(g);assert.equal(part('2025-10','.nameTail'),undefined);assert.equal(part('2025-10','.cardName'),'Severn Energy 2025-10.pdf');
 // The day over it takes a line from it.
 {const g=ground(),bill={type:'text',about:{says:'For your meter. '.repeat(9)},parent:null,name:'Severn Energy 2025-10.pdf',said:{day:'2025-10-03'},group:'2025'};g.draw([text('a',0,{...bill,spot:{x:0,y:0,w:300,h:124,own:true}}),text('b',700,{...bill,said:undefined,spot:{x:700,y:0,w:300,h:124,own:true}})]);
 const tail=()=>g.card('a').querySelector('.nameTail')?.textContent;assert.equal(tail(),undefined);
 g.type.far=2.5;g.Surface.look();g.calm();assert.equal(tail(),' 2025-10')}
 // Above the line that plays a recording.
 {const g=ground();g.draw([talk('A very long name of a recording that needs many lines of its own card '.repeat(3),0,{about:null,spot:{x:0,y:0,w:300,h:100,own:true}})]);const says=g.els.canvasWorld.children[0].querySelector('.cardName');assert.equal(+says.style['--lines'],1,'two lines, not the four its card would have');}
 // What an assistant says of a file is a sentence, and ends where its room ends.
 {const g=ground(),said={day:'2025-10-03',note:'Offer for the reception, filed under another client by mistake, 2025-10'};g.draw([text('a',0,{type:'text',about:null,parent:null,name:'print.pdf',said,group:'2025',spot:{x:0,y:0,w:300,h:236}})]);const room=()=>g.card('a').querySelector('.cardName').style['--room'];assert.equal(room(),3);g.type.far=2;g.Surface.look();g.calm();assert.equal(room(),2,'no line is cut by the edge of its card');assert.equal(g.card('a').querySelector('.nameTail'),null);assert.equal(g.card('a').querySelector('.cardName').textContent,said.note);}
 // Nothing fades under a name that fills its card.
 {const g=ground();g.draw([text('a',0,{type:'text',about:{says:'We thank you for the talk. '.repeat(20)},parent:null,name:'Severn Energy statement 2025-10.pdf',said:{day:'2025-10-03'},group:'2025'})]);const has=c=>g.card('a').classList.contains(c);assert.equal(has('named'),false);
 g.type.far=2.5;g.Surface.look();g.calm();assert.deepEqual([has('named'),has('more')],[true,false]);g.type.far=1;g.Surface.look();g.calm();assert.equal(has('named'),false)}
});
test('words that do not fit on a card fade away below, a page simply ends',()=>{
 const g=ground(),note={type:'text'};g.draw([text('a',0,{...note,about:{says:'long '.repeat(200)}}),text('b',330,note)]);
 assert.deepEqual(['a','b'].map(n=>g.card(n).classList.contains('more')),[true,false]);assert.ok(!/\.cardFace[^{}]*\{[^}]*mask:/u.test(style));
});
test('a card with nothing but its name never fades it',()=>{
 const g=ground();g.draw([f('A long name '.repeat(9),0,{type:'zip',parent:null})]);Object.defineProperty(g.els.canvasWorld.children[0].querySelector('.cardIn'),'offsetHeight',{value:900});g.Surface.look();g.calm();assert.ok(!g.els.canvasWorld.children[0].classList.contains('more'));
});
test('each button that takes a card out says which',()=>{
 const g=ground();g.draw([text('a'),text('b',330)]);
 assert.deepEqual(['a','b'].map(n=>g.card(n).querySelector('.cardOut').attrs['aria-label']),['Take a.pdf out of the Space','Take b.pdf out of the Space']);
});
test('a card that is taken away closes its view',()=>{
 const g=ground(),a=f('a'),b=f('b',330);g.draw([a,b]);g.draw([b]);assert.deepEqual(g.live(),['b.pdf']);assert.equal(g.els.canvasWorld.children.length,1);
});
test('the page last read on does not change what a card shows',()=>{
 const g=ground(),face={page:1,ratio:1.4,cut:[0,0,1,1],marks:[]},a=f('a',0,{type:'pdf',view:{v:1,form:'pages',page:2,top:0,zoom:1.5}});g.draw([a]);assert.equal(g.views[0].file.cut.page,1);stand(g.views[0],paper(1.4));g.draw([{...a,face,view:{...a.view,page:7}}]);assert.equal(g.views.length,1);
});
test('a picture that cannot be drawn has the file checked once',()=>{
 const g=ground(),a=f('a');g.draw([a]);g.views[0].on.trouble({why:'gone'});assert.deepEqual(g.said(),[['check','s:a']]);
 a.read='new';g.draw([a]);assert.equal(g.did.length,1);
});
// Its page says that it took too long, after the view asked for it as often as it does.
const tooLong=v=>{const p=new Node('div'),n=new Node('p','This page takes too long to open.');p.className='fvPage';n.className='fvNote';v.box.up.querySelector=q=>q.includes('fvNote')?n:p;v.on.ready()};
test('a page too heavy to draw leaves the picture the card has, and is said where there is none',()=>{
 const g=ground(),a=f('a'),b=f('b',700,{type:'pdf',scanned:true,about:{head:'',says:'Words that were read.'}}),face=n=>g.card(n).querySelector('.cardFace'),of=n=>g.views.filter(v=>v.file.name===n+'.pdf');
 g.draw([a,b]);stand(of('a')[0]);tooLong(of('b')[0]);
 assert.equal(g.views.length,2,'the tries are counted in the view alone');
 assert.deepEqual([face('b').children.length,face('b').children[0].textContent],[2,'Words that were read.'],'with a reason below');
 const later={...a,face:{page:3,ratio:.7,cut:[0,0,1,1],marks:[]}};g.draw([later,b]);tooLong(of('a')[1]);
 assert.deepEqual(face('a').children.map(k=>k.className),['cardPage']);
 g.draw([later,b]);assert.equal(g.views.length,3,'the same is not asked for again');
 // Its file has other contents now: the old picture is not a picture of them.
 g.draw([{...later,read:'new'},b]);assert.equal(g.views.length,4);tooLong(g.views[3]);assert.deepEqual(face('a').children.map(k=>k.className),['cardSays']);
});
test('a page that only took too long is asked for once more later, and a broken one is not',()=>{
 const g=ground(),slow=(v,more)=>{const p=new Node('div'),n=new Node('p','This page takes too long to open.');p.className='fvPage';n.className='fvNote'+more;v.box.up.querySelector=q=>q.includes('fvNote')?n:p;v.on.ready()};
 g.draw([f('a',0,{type:'pdf'}),f('b',700,{type:'pdf'})]);slow(g.views[0],' slow');g.views[1].on.failed({message:'Locked with a password'});
 assert.equal(g.views.length,2,'not at once');g.calm();assert.deepEqual(g.views.slice(2).map(v=>v.file.name),['a.pdf']);
 slow(g.views[2],' slow');g.calm();assert.equal(g.views.length,3,'and no more');
});
test('a kept place of no such page is left for the beginning of the file',()=>{
 for(const face of [{page:9,ratio:1.4},{page:2,ratio:60},{page:2,ratio:.01}]){
  const g=ground();g.draw([f('a',0,{type:'pdf',face:{...face,cut:[.2,.4,.8,.9],marks:[[.3,.5,.4,.52,0]]}})]);stand(g.views[0],paper(1.4,[.1,.05,.9,.95],{page:2}));
  assert.equal(g.views.length,2);assert.equal(g.views[1].file.cut.page,1);stand(g.views[1],paper(1.4,[.1,.05,.9,.95]));
  assert.equal(high(g),HEAD+336);g.calm();assert.equal(g.views.length,2);
 }
 const g=ground();g.draw([f('a',0,{type:'pdf',face:{page:2,ratio:1.4,cut:[.2,.4,.8,.9],marks:[]}})]);stand(g.views[0],paper(1.4,[.1,.05,.9,.95],{page:2}));assert.equal(g.views.length,1,'the right one stays');
});
test('what the person drew in the margin beside the shown part is whole on the card, and what is elsewhere changes nothing',()=>{
 const g=ground(),face={page:1,ratio:1.4,cut:[.2,.1,.8,.95],marks:[]},line=(id,page,...at)=>({id,page,kind:'free',ink:1,wide:40,at});let stood=0;
 for(const n of ['shapes','ink'])vm.runInContext(read('look/'+n+'.js'),g.context);Object.assign(g.context,{Shapes:g.window.Shapes,Ink:g.window.Ink,Strokes:{seen:all=>all||[]}});
 const a=f('a',0,{type:'pdf',face}),show=strokes=>{const own={...a,strokes};g.draw([own]);if(g.views.length>stood){stood=g.views.length;stand(g.views.at(-1),paper(1.4,face.cut))}g.Surface.inked('s:a');g.calm();const p=g.card('a').querySelector('.cardPage').style;return ['width','left','top'].map(k=>Math.round(parseFloat(p[k])))};
 const bare=show([]);assert.deepEqual(bare.slice(0,2),[440,-70]);
 const seen=([wide,left],l,r)=>assert.ok(l*wide+left>=0&&r*wide+left<=300,JSON.stringify([wide,left]));
 const right=show([line(1,1,8500,3000,9800,3100)]);seen(right,.2,.98);assert.ok(right[0]<bare[0]);seen(show([line(1,1,300,3000,900,3100)]),.03,.8);
 for(const other of [line(1,1,3000,3000,5000,3100),line(1,2,8500,3000,9800,3100),line(1,1,8500,100,9800,200),line(1,1,8500,13000,9800,13100)])assert.deepEqual(show([other]).slice(0,2),bare.slice(0,2),JSON.stringify(other.at));
 assert.deepEqual(show([line(1,1,-9000,3000,19000,3100)]).slice(0,2),[300,0],'at most all of the page');
 // On a page that was turned to stand upright it lies turned too.
 const {lie}=g.context.Ink,round=m=>[...m].map(x=>Math.round(x*100)/100),one=[line(1,1,1000,2000,3000,4000)].map(o=>({...o,wide:0}));
 assert.deepEqual([[0,2],[1,.5],[2,2],[3,.5]].map(([turn,ratio])=>round(lie(one,{turn,ratio})[0])),[[.1,.1,.3,.2],[.8,.1,.9,.3],[.7,.8,.9,.9],[.1,.7,.2,.9]]);
});
test('a card travels as words until its picture stands',()=>{
 const g=ground(),words=n=>g.Surface.twin('s:'+n).words;g.draw([text('a',0,{type:'text'}),f('b',330)]);assert.deepEqual([words('a'),words('b')],[true,true]);
 g.views[0].on.ready();g.calm();assert.deepEqual([words('a'),words('b')],[true,false]);
});
test('while a picture is drawn there stand the words of the file, or that it is being opened',()=>{
 const g=ground(),face=n=>g.card(n).querySelector('.cardFace'),kids=n=>face(n).children.map(k=>k.className),on=n=>face(n).classList.contains('late');
 g.draw([text('a',0,{type:'pptx'}),f('b',700)]);
 assert.deepEqual([kids('a'),kids('b')],[['cardSays','cardPage coming'],['cardPage coming']]);assert.deepEqual([on('a'),on('b')],[false,true]);
 assert.match(style,/\.cardPage\.coming\{visibility:hidden\}/u);assert.match(style,/\.cardFace\.late::after\{content:var\(--opening,'Opening…'\)/u);
 g.views[0].on.ready();g.views[1].on.ready();assert.deepEqual([kids('a'),kids('b')],[['cardPage'],['cardPage']]);assert.deepEqual([on('a'),on('b')],[false,false]);
});
test('what was read off a scan or a photo is not shown on its card while the picture is drawn',()=>{
 const says={about:{head:'',says:'ere se wT'}},g=ground(),face=n=>g.card(n).querySelector('.cardFace');g.draw([f('a',0,{type:'pdf',scanned:true,...says}),f('b',700,says)]);
 for(const n of ['a','b'])assert.equal(face(n).textContent,'');
});
test('a card made much wider or seen nearer has its picture drawn anew, and the one it has stays until then',()=>{
 const g=ground(),a=f('a',0,{face:{page:1,ratio:.7,cut:[0,0,1,1],marks:[]}}),pages=()=>g.card('a').querySelectorAll('.cardPage').length;g.room(1400,900);g.draw([a]);stand(g.views[0]);g.calm();
 g.draw([{...a,spot:{...a.spot,w:340}}]);assert.equal(g.views.length,1,'a little more is no reason');
 const wide={...a,spot:{...a.spot,w:600}};g.draw([wide]);assert.equal(pages(),2);stand(g.views[1]);g.calm();assert.equal(pages(),1);
 for(let i=0;i<4;i++)g.els.canvasPlus.onclick();g.calm();assert.equal(g.views.length,3,'nearer it is drawn finer');assert.ok(g.views[2].file.small>g.views[1].file.small);
});
test('a click opens a file that can be shown, never one that is gone',()=>{
 const g=ground();g.draw([text('a'),text('b',330,{state:'gone'})]);g.push(g.card('a'),[50,100]);g.push(g.card('b'),[380,100]);
 assert.deepEqual(g.said(),[['open','s:a']]);assert.match(g.card('b').textContent,/lost s:b/u);
});
test('the chosen cards move together, and stay where the hand left them',()=>{
 const g=ground();g.room(1400,700);g.draw([text('a'),text('b',344),text('c',688)]);const x0=g.Surface.view().x;
 g.push(g.els.canvasSurface,[x0+300,400],[x0+660,30]);assert.deepEqual(g.picked(),['s:b']);
 g.push(g.card('a'),[x0+10,30],null,{shiftKey:true});assert.deepEqual(g.picked().sort(),['s:a','s:b']);
 g.push(g.card('a'),[40,40],[140,90]);const [[what,list]]=g.said();
 assert.equal(what,'moved');assert.deepEqual(list.map(([h,s])=>[h,s.x,s.y]).sort(),[['s:a',100,50],['s:b',444,50]]);
});
test('Escape puts a card on its way back, then chooses nothing any more, and a name being written closes first',()=>{
 const g=ground();g.draw([text('a'),text('b',344)]);const x=()=>g.Surface.box('s:a').x,escape=()=>g.all('keydown',{key:'Escape',target:g.grip('a')}),at={target:g.card('a'),button:0,buttons:1,pointerId:1,pointerType:'mouse'};
 g.Surface.pick(['s:a','s:b']);
 g.els.canvasSurface.fire('pointerdown',{...at,clientX:40,clientY:40});g.els.canvasSurface.fire('pointermove',{...at,clientX:140,clientY:90});assert.ok(x()>50);
 escape();assert.equal(x(),0);assert.deepEqual(g.said(),[]);assert.equal(g.picked().length,2);g.all('pointerup',{...at,clientX:140,clientY:90});
 g.Surface.pick(['s:a','s:b']);g.document.activeElement={localName:'input'};escape();assert.equal(g.picked().length,2);
 g.document.activeElement=null;escape();assert.deepEqual(g.picked(),[]);
});
test('a frame pulled over an open file marks none of its text',()=>{
 const g=ground();g.draw([text('a')]);const marked=()=>{let yes=true;for(const f of g.document.on.selectstart)f({preventDefault(){yes=false}});return yes};
 assert.ok(marked());g.els.canvasSurface.fire('pointerdown',{...g.hand,target:g.els.canvasSurface,clientX:500,clientY:500});assert.equal(marked(),false);g.all('pointerup',{...g.hand});assert.ok(marked());
});
test('two chosen cards are compared from the line that says how many are chosen, where that can be done',()=>{
 const g=ground(),press=()=>g.els.canvasActs.querySelectorAll('button').find(b=>b.textContent==='Compare');
 g.draw([text('a'),text('b',344),text('c',688)]);g.Surface.all();assert.equal(press(),undefined);
 g.draw([text('a'),text('b',344)]);g.Surface.all();press().click();assert.equal(g.said().at(-1)[0],'compare');
});
test('with Ctrl the ground is pushed, also from on top of a card',()=>{
 const g=ground();g.draw([text('a')]);const was={...g.Surface.view()};g.push(g.card('a'),[40,40],[140,90],{ctrlKey:true});
 assert.deepEqual([g.Surface.view().x-was.x,g.Surface.view().y-was.y],[100,50]);assert.deepEqual(g.said(),[]);
});
test('a result dropped on the ground stands where it was dropped',()=>{
 const g=ground(),row={ticket:'t1',file:{name:'New.pdf'}};g.draw([text('a')]);const v=g.Surface.view();
 g.Surface.begin({...g.hand,clientX:-200,clientY:40,target:{closest:()=>null}},row,()=>({ticket:'t1'}),()=>true);
 g.all('pointermove',{...g.hand,clientX:418,clientY:415});assert.equal(g.els.canvasDrop.hidden,false);
 g.all('pointerup',{...g.hand,clientX:418,clientY:415});
 const [[what,wish]]=g.said();assert.deepEqual([what,wish.ticket,wish.spot],['keep','t1',{x:Math.round((400-v.x)/v.z),y:Math.round((400-v.y)/v.z)}]);
 const held=()=>{g.Surface.begin({...g.hand,clientX:-200,clientY:40,target:{closest:()=>null}},row,()=>({ticket:'t2'}),()=>true)};held();g.all('pointermove',{...g.hand,clientX:880,clientY:415});assert.equal(g.els.canvasDrop.hidden,true,'not where a file lies over it');g.all('pointerup',{...g.hand,clientX:880,clientY:415});assert.equal(g.did.length,1);
});
test('a picture that comes later takes the room below its card and covers no other one',()=>{
 const under=y=>text('under',100,{spot:{x:100,y,w:300,h:236}}),high=g=>g.Surface.box('s:a').h,face=g=>parseFloat(g.card('a').querySelector('.cardFace').style.height);
 const come=(...rest)=>{const g=ground(),all=[f('a',0,{state:'same'}),...rest];g.draw(all);stand(g.views.find(v=>v.file.name==='a.pdf'),paper(1.2));g.calm();return [g,all]};
 const [alone]=come(),full=high(alone);assert.ok(full>400&&face(alone)===360,String([full,face(alone)]));
 const [g,all]=come(under(300));assert.equal(high(g),284);assert.equal(face(g),360-(full-284),'the picture ends sooner');assert.deepEqual(g.did.filter(d=>d[0]!=='face'),[],'no place is saved from looking');
 // What was laid over it stays so, and is not covered further.
 assert.equal(high(come(under(20))[0]),full);assert.equal(high(come(under(200))[0]),236);assert.equal(high(come(under(240))[0]),236);
 // With more room it is whole; Arrange gives each card what it needs.
 g.draw([all[0],under(900)]);assert.equal(high(g),full);
 const [h]=come(under(300));h.Surface.arrange();h.calm();assert.equal(high(h),full);
 // So does what says that its file is gone: it ends above the next card.
 const lost=y=>{const g=ground();g.draw([text('a',0,{state:'gone',about:null,name:'A long name '.repeat(20)}),under(y)]);return g},[near,close]=[lost(130),lost(90)];
 assert.deepEqual([high(near),high(close),near.did],[114,80,[]]);near.Surface.arrange();near.calm();assert.ok(high(near)>200);
});
test('a card that is not there yet is measured as wide as it will be',()=>{
 const g=ground(),words='Some words of a passage that go on for a line or two and no further than that.';g.draw([text('a')]);
 const spot=g.Surface.free({...text('p'),identity:'i-a',excerpt:true,passage:{words}});g.draw([text('a'),{...text('p',spot.x,{excerpt:true,passage:{words}}),spot}]);
 assert.equal(spot.h,g.Surface.box('s:p').h);assert.ok(spot.h<160,String(spot.h));
});
test('a new card never lies on another, and a passage goes below its file',()=>{
 const g=ground();g.draw([text('a'),text('b',344)]);const lies=(n,o)=>n.x<o.x+o.w&&n.x+n.w>o.x&&n.y<o.y+o.h&&n.y+n.h>o.y;
 const next=g.Surface.free(text('n'));for(const h of ['s:a','s:b'])assert.ok(!lies(next,g.Surface.box(h)));
 const slip=()=>g.Surface.free({...text('p'),identity:'i-a',excerpt:true,passage:{words:'Words.'}}),own=g.Surface.box('s:a');
 const at=slip();assert.ok(at.x===own.x&&at.y>=own.y+own.h&&at.y<own.y+own.h+40);
 g.draw([text('a'),text('b',344),text('under',0,{spot:{x:0,y:own.h+10,w:300,h:236}})]);const other=slip();
 for(const h of ['s:a','s:b','s:under'])assert.ok(!lies(other,g.Surface.box(h)));
});
test('kept from the open results, cards stand one below the other beside them, and the ground is still until the results are folded',()=>{
 const g=ground();g.room(1900,900);g.draw([]);g.lies.list={x:560,w:780};const view=()=>{const {x,y,z}=g.Surface.view();return [x,y,z]},all=[];
 const seen=n=>{const v=g.Surface.view(),b=g.Surface.box('s:'+n);return {l:b.x*v.z+v.x,t:b.y*v.z+v.y,r:(b.x+b.w)*v.z+v.x,b:(b.y+b.h)*v.z+v.y}};
 const keep=n=>{const c=text(n,0,{type:'text'});c.spot=g.Surface.free(c);all.push(c);g.draw(all);return view()};
 const first=keep('a');for(const n of ['b','c','d','e','f','g','h','i','j','k'])assert.deepEqual(keep(n),first);
 for(const c of all){const at=seen(c.name.slice(0,-4));assert.ok((at.r<=560||at.l>=1340)&&at.l>=0&&at.r<=1900&&at.t>=0&&at.b<=900,c.name+JSON.stringify(at))}
 const spots=all.map(c=>[seen(c.name.slice(0,-4)).l>900,c.spot.y]);assert.deepEqual(spots,[...spots].sort(([a,x],[b,y])=>a-b||x-y),'in the order they were kept');
 // One that is taken out leaves the others where they are.
 g.draw(all.slice(1));assert.deepEqual(view(),first);
 g.lies.list=null;g.Surface.folded();g.calm();assert.notDeepEqual(view(),first);const rest=view();
 g.draw(all.slice(2));assert.deepEqual(view(),rest);
 // A narrow window: the first card gets the room there is.
 const s=ground();s.room(1366,768);s.draw([]);s.lies.list={x:293,w:780};s.draw([{...text('a'),spot:s.Surface.free(text('a'))}]);const v=s.Surface.view(),b=s.Surface.box('s:a');assert.ok(v.z<1&&b.x*v.z+v.x>=0&&(b.x+b.w)*v.z+v.x<=293);
});
test('arranged, no card lies on another, passages stay with their file, and all of it is one change',()=>{
 const g=ground(),slip=text('p',900,{identity:'i-b',excerpt:true,passage:{words:'Words of b.'}});g.draw([text('a'),text('b',50),text('c',90),slip]);g.Surface.arrange();g.calm();
 assert.equal(g.did.length,1);const all=['a','b','c','p'].map(h=>g.Surface.box('s:'+h));
 all.forEach((n,i)=>all.slice(i+1).forEach(o=>assert.ok(n.x>=o.x+o.w||o.x>=n.x+n.w||n.y>=o.y+o.h||o.y>=n.y+n.h)));
 assert.match(style,/\.gliding :is\(\.ties,\.tieWords,\.cardGroup\)\{opacity:0;transition:none\}/,'no frame or link is seen where the cards are not yet');
 assert.equal(all[3].x,all[1].x);assert.ok(all[3].y>all[1].y&&all[3].y<all[1].y+all[1].h+40);assert.equal(g.said()[0][1].length,4);
});
test('a card taken out by keyboard hands the keyboard to the next',()=>{
 const g=ground(),a=text('a'),b=text('b',344),c=text('c',688),press=(h,key)=>g.grip(h).onkeydown({key,preventDefault(){},stopPropagation(){}});g.draw([a,b,c]);g.grip('a').focus();
 press('a','ArrowRight');assert.equal(g.document.activeElement,g.grip('b'));
 press('b','Delete');assert.deepEqual(g.said(),[['out','s:b']]);
 g.draw([a,c]);assert.equal(g.document.activeElement,g.grip('c'));g.draw([a]);assert.equal(g.document.activeElement,g.grip('a'));
});
test('a card just looked for is pointed out by a mark of its own, which no other part of the window wears',()=>{
 const g=ground();g.draw([f('a')]);const node=g.card('a'),had=new Set(node.className.split(/\s+/)),put=[];
 const add=node.classList.add;node.classList.add=(...c)=>{put.push(...c);return add.apply(node.classList,c)};
 assert.equal(g.Surface.reveal('s:a'),true);const own=put.filter(c=>!had.has(c));assert.equal(own.length,1);
 const says=t=>new RegExp('\\.'+own[0]+'(?![\\w-])').test(t);assert.ok(says(style),'it is drawn');
 for(const f of require('./shipped.cjs').styles)if(f!=='workspace.css')assert.equal(says(read(f)),false,own[0]+' is also in '+f);
});
test('larger type takes no room from the cards around: the words end sooner, only a name gets what it needs',()=>{
 const says='Some words of the file. '.repeat(5),high=h=>parseFloat(g.card(h).style.height),g=ground();
 g.draw([text('Rent',0,{type:'text',about:{head:'',says},spot:{x:0,y:0,w:300,h:900}}),text('A name so long that it takes the whole card '.repeat(3),344,{type:'text'}),{...f('slip',688),excerpt:true,passage:{words:says}}]);
 const all=['Rent','A name so long that it takes the whole card '.repeat(3),'slip'],before=all.map(high);
 g.type.larger=true;g.Surface.retype();const after=all.map(high);
 assert.equal(after[0],before[0]);assert.ok(after[1]>=g.card(all[1]).querySelector('.spaceGrip').offsetHeight,'the name whole');assert.ok(after[2]>before[2],'kept words are never cut');
 g.type.larger=false;g.Surface.retype();assert.deepEqual(all.map(high),before);
});
test('a Space is seen again as it was, also when a file lay open beside it',()=>{
 const other={space:2,open:[],files:[text('z')],groups:[],links:[]},view=g=>{const {x,y,z}=g.Surface.view();return [x,y,z]};
 const show=(g,space,files,open=[])=>{g.Surface.draw({space,open,files,groups:[],links:[],labels:new Map(files.map(f=>[f,{name:f.name,more:''}]))});g.calm()};
 for(const moved of [false,true]){
  const g=ground(),mine=['a','b','c'].map((n,i)=>text(n,i*344));g.room(900,700);show(g,1,mine);if(moved)g.push(g.els.canvasSurface,[10,10],[60,90],{ctrlKey:true});
  const was=view(g);g.cut(500,'s:c');
  // The file closes with the change of the Space.
  g.cover.r=0;show(g,2,other.files);g.Surface.beside(null);g.calm();show(g,1,mine);assert.deepEqual(view(g),was,'moved by hand: '+moved);
 }
});
test('a Space that is come back to is no smaller or larger than it was left',()=>{
 const g=ground(),far=[text('a'),text('b',1200)],show=(space,files)=>{g.Surface.draw({space,open:[],files,groups:[],links:[],labels:new Map(files.map(f=>[f,{name:f.name,more:''}]))});g.calm()},view=()=>{const {x,y,z}=g.Surface.view();return [x,y,z]};
 // Where a card was taken out the others stay as they are.
 g.room(900,700);show(1,[...far,text('c',2400)]);show(1,far);const was=view();
 show(2,[text('z')]);assert.equal(g.zoom(),1);show(1,far);assert.deepEqual(view(),was);
 // Something came to where nobody sees it, or the window has another size: then all of it is shown again.
 show(2,[text('z')]);show(1,[...far,text('d',12000)]);assert.notDeepEqual(view(),was);
 show(3,far);show(3,[far[0]]);const one=view();show(2,[text('z')]);show(3,[far[0]]);assert.deepEqual(view(),one,'also with one card left in it');
 const h=ground(),two=[text('a'),text('b',1200)],lie=(space,files)=>{h.Surface.draw({space,open:[],files,groups:[],links:[],labels:new Map(files.map(f=>[f,{name:f.name,more:''}]))});h.calm()};
 h.room(900,700);lie(1,two);const small=h.zoom();lie(2,[text('z')]);h.room(1600,700);lie(1,two);assert.ok(h.zoom()>small);
});
const told=(n,day,note,more={})=>text(n,0,{said:{day,note},group:'Jan–Mar 2024',...more});
test('a card from an assistant says its day, what the paper is, and which file it is',()=>{
 const g=ground();g.draw([told('scan','2024-03-04','Order confirmation'),told('offer','2024-02-01',null)]);
 const words=h=>['.cardDay','.cardName','.cardMore'].map(c=>g.card(h).querySelector(c)?.textContent??null);
 assert.deepEqual(words('scan'),['4 Mar','Order confirmation','scan.pdf']);assert.deepEqual(words('offer'),['1 Feb','offer.pdf',null]);
 // The name of its file below it has its line first, where the words are larger than the card was measured for, too.
 {const g=ground(),said={day:'2025-10-03',note:'Offer for the reception and both offices, filed under another client by mistake, with the prices of October 2025'};g.draw([text('a',0,{type:'text',about:null,parent:null,name:'print.pdf',said,group:'2025',spot:{x:0,y:0,w:300,h:140,own:true}})]);const above=()=>g.card('a').querySelector('.cardName').style['--above'];
 assert.equal(above(),4);g.type.far=2;g.Surface.look();g.calm();assert.equal(above(),1);assert.ok(/[}\n]\.told \.cardName\{-webkit-line-clamp:var\(--above,4\)\}\.far \.told /u.test(style))}
});
test('one without a day looks like those beside it',()=>{
 const g=ground();g.draw([told('offer','2024-02-01',null),{...text('list',344),said:{},group:'No date'}]);
 const grip=h=>[g.grip(h).className,g.card(h).querySelector('.cardName').textContent];assert.deepEqual(grip('list'),['spaceGrip told','list.pdf']);assert.equal(grip('offer')[0],'spaceGrip told');
});
test('an empty file has room for its name as it is seen from afar',()=>{
 const g=ground(),empty={...text('list',344),type:'text',about:null,parent:null,said:{},group:'No date'};g.draw([empty,{...empty,handle:'s:own',said:undefined}]);
 assert.deepEqual(['list','own'].map(h=>parseInt(g.card(h).style.height)>=124),[true,false]);
});
test('its day and its file are said aloud too',()=>{const g=ground();g.draw([told('scan','2024-03-04','Order')]);assert.match(g.grip('scan').attrs['aria-label'],/^Order, scan\.pdf.*4 Mar 2024/u);
 // A name that what is said begins with is no second line.
 g.draw([told('scan','2024-03-04','Scan.pdf (from Ann)',{name:'Scan.pdf'})]);assert.equal(g.card('scan').querySelector('.cardMore'),null);assert.match(g.grip('scan').attrs['aria-label'],/^Scan\.pdf \(from Ann\), 4 Mar/u)});
test('under another heading the card says the year',()=>{
 const g=ground(),day=()=>g.card('a').querySelector('.cardDay').textContent;g.draw([told('a','2024-03-04','Offer')]);assert.equal(day(),'4 Mar');
 g.draw([told('a','2024-03-04','Offer',{group:'Later'})]);assert.equal(day(),'4 Mar 2024');
});
test('arranged, such a Space goes by its days again',()=>{
 const g=ground(),all=[['a','2024-06-01'],['b','2024-01-02'],['c','2024-03-09'],['d',null]].map(([n,d],i)=>told(n,d,null,{spot:{x:(i*700)%1500,y:i*90,w:300,h:176}}));
 g.room(900,1400);g.draw(all);g.Surface.arrange();g.calm();
 const at=['b','c','a','d'].map(h=>g.Surface.box('s:'+h));for(let i=1;i<4;i++)assert.ok(at[i].x>at[i-1].x||at[i].x===at[i-1].x&&at[i].y>=at[i-1].y+at[i-1].h);
});
test('a page or photo on such a card gets no higher than it was laid out for, whatever comes to be known of it',()=>{
 const paged={said:{day:'2024-03-04',note:null},group:''},tall=(more,page)=>{const g=ground();g.draw([f('p',0,more)]);const was=high(g,'p');stand(g.views[0],page);g.calm();return [was,high(g,'p')]};
 for(const [type,page] of [['pdf',paper(1.41,[.1,.05,.9,.95])],['picture',paper(1.8)],['pptx',paper(.75)],['pptx',paper(9/16)]]){
  const [before,after]=tall({...paged,type},page);assert.ok(before<=264&&after<=264,type+' '+before+' '+after);
 }
 assert.ok(tall({type:'picture'},paper(1.8))[1]>264,'one of the person is as high as it comes');
 // Made wider by hand it shows more.
 const w=ground();w.draw([f('p',0,{...paged,type:'pdf',spot:{x:0,y:0,w:600,h:236}})]);stand(w.views[0],paper(1.41,[.1,.05,.9,.95]));w.calm();assert.equal(high(w,'p'),528);
});
test('what an assistant says of a file stands for its first words, also while its page is drawn and where it has none',()=>{
 const g=ground(),says={about:{head:'Dear all',says:'the container is full'},said:{day:'2024-03-04',note:'Order'}};
 g.draw([text('mail',0,{type:'text',...says}),text('page',344,{type:'pdf',...says}),text('bare',688,{type:'text',about:says.about,said:{day:'2024-03-04',note:null}})]);
 assert.doesNotMatch(g.card('mail').textContent,/container/u);assert.doesNotMatch(g.card('page').textContent,/container/u);assert.match(g.card('bare').textContent,/container/u);
 g.views[0].on.failed({message:'Can’t be shown'});g.calm();assert.doesNotMatch(g.card('page').textContent,/container/u);assert.match(g.card('page').textContent,/Order/u);
});
test('cards somebody else moved stand where they were put, and only what was taken back travels',()=>{
 for(const returns of [false,true]){
  const g=ground(),at=n=>[f('a',0,{spot:{x:n,y:0,w:300,h:236}}),f('b',400,{spot:{x:400+n,y:0,w:300,h:236}})],draw=(files,more)=>g.Surface.draw({space:1,open:[],files,groups:[],links:[],labels:new Map(files.map(f=>[f,{name:f.name,more:''}])),...more});
  g.moves(true);draw(at(0));draw(at(200),{returns});
  assert.equal(g.els.canvasWorld.classList.contains('gliding'),returns);assert.equal(!!g.card('a').style.translate,returns);assert.equal(g.Surface.box('s:a').x,200);
 }
});
test('a card in the hand stays there while its Space is laid out anew',()=>{
 for(const [end,gives] of [['pointerup',true],['pointercancel',false]]){
  const g=ground(),all=[['a','2024-06-01'],['b','2024-01-02'],['c','2024-03-09']].map(([n,d],i)=>told(n,d,null,{spot:{x:i*344,y:0,w:300,h:176}}));g.room(900,700);g.draw(all);
  const fire=(k,x,y)=>g.els.canvasSurface.fire(k,{...g.hand,target:g.grip('b'),clientX:x,clientY:y}),at=()=>{const {x,y}=g.Surface.box('s:b');return [x,y]};
  fire('pointerdown',400,20);fire('pointermove',430,220);const hand=at(),seen=[g.zoom(),g.els.canvasWorld.style.transform];
  // The hand rests while a correction comes, and lets go without another move.
  g.draw([...all,told('new','2024-09-01',null,{spot:{x:2400,y:0,w:300,h:176}})]);const laid=new Map(g.Surface.byDays(true));g.calm();
  assert.deepEqual(at(),hand);assert.deepEqual([g.zoom(),g.els.canvasWorld.style.transform],seen,'nor does the ground go from under it');
  const own=laid.get('s:b');assert.notDeepEqual([own.x,own.y],hand);assert.deepEqual(g.Surface.box('s:c').x,laid.get('s:c').x);
  g.all(end,{...g.hand,target:g.grip('b'),clientX:430,clientY:220});g.calm();
  assert.deepEqual(at(),gives?hand:[own.x,own.y]);
 }
});
test('the height a hand gave such a card stays, also when all are arranged by their days',()=>{
 const g=ground(),own=h=>({x:0,y:0,w:300,h,own:true});
 g.draw([told('low','2024-03-04','Order',{type:'text',about:null,spot:own(60)}),told('high','2024-02-04',null,{type:'pdf',spot:{...own(330),x:700}})]);stand(g.views[0],paper(1.41,[.1,.05,.9,.95]));g.calm();
 assert.deepEqual([high(g,'low'),high(g,'high')],[60,330]);
 g.Surface.arrange();g.calm();
 assert.deepEqual(['s:low','s:high'].map(h=>g.Surface.spotOf(h)).map(s=>[s.h,s.own]),[[60,true],[330,true]]);assert.deepEqual([high(g,'low'),high(g,'high')],[60,330]);
});
test('a press on bare ground is told, if it neither pulled nor put something else away',()=>{
 const g=ground();g.room(1400,700);g.draw([f('a'),f('b',330)]);const bare=g.els.canvasSurface,told=(...a)=>{g.bared.length=0;g.push(...a);return g.bared.length},P=[800,600];
 assert.equal(told(bare,P),1);assert.equal(told(bare,P,[802,601]),1,'a hand that shakes');
 assert.equal(told(bare,P,[860,640]),0,'a frame was pulled');assert.equal(told(g.card('a'),[20,30]),0,'a card');
 for(const more of [{shiftKey:true},{ctrlKey:true},{metaKey:true},{button:1},{pointerType:'touch'}])assert.equal(told(bare,P,null,more),0,JSON.stringify(more));
 // One press puts away one thing: the chosen cards first, a menu, or a name being typed.
 g.push(g.card('a'),[20,30],null,{shiftKey:true});assert.equal(g.picked().length,1);assert.equal(told(bare,P),0);assert.equal(g.picked().length,0);assert.equal(told(bare,P),1);
 const menu=vm.runInContext('e=>Float.use(e)',g.context);bare.on.pointerdown.unshift(menu);assert.equal(told(bare,P),0,'it closed a menu');bare.on.pointerdown.shift();
 const field=new Node('input');field.className='nameField';field.matches=q=>q.includes('.nameField');g.els.canvasGround.append(field);field.focus();assert.equal(told(bare,P),0);field.blur?.();g.document.body.focus();assert.equal(told(bare,P),1);
 // Escape or a window that went away in the middle is no press.
 g.bared.length=0;bare.fire('pointerdown',{...g.hand,target:bare,clientX:800,clientY:600});g.all('pointercancel',{...g.hand,target:bare,clientX:800,clientY:600});assert.equal(g.bared.length,0);
});

// ---- playing on a card
const video=(name,x=0,more={})=>f(name,x,{name:name+'.mp4',type:'video',plays:true,...more}),talk=(name,x=0,more={})=>f(name,x,{name:name+'.mp3',type:'sound',plays:true,about:{says:'Welcome to the talk.'},...more});
function player(g){
 const all=[];g.context.FileView.card=(box,file,on)=>{const line=new Node('div'),one={box,file,on,open:true,still:false,looked:0,look(){one.looked++},resting:()=>one.still,close(why=null){if(!one.open)return;one.open=false;line.remove();on.closed(why)}};line.classList.add('fvTime');box.append(line);all.push(one);return one};
 return {all,press:h=>g.card(h).querySelector('.cardStart').click()};
}
test('a video has the sign that plays it over its picture, a recording in a line at its foot, and nothing else has one',()=>{
 const g=ground(),p=player(g);g.draw([video('sea'),talk('talk',330),f('photo',660),text('note',990),video('part',1320,{excerpt:true,passage:{words:'Mine.'}}),video('gone',1650,{state:'gone'})]);
 const of=h=>[!!g.card(h).querySelector('.cardStart'),g.card(h).classList.contains('footed')];
 assert.deepEqual(['sea','talk','photo','note','part','gone'].map(of),[[true,false],[true,true],[false,false],[false,false],[false,false],[false,false]]);
 assert.equal(g.card('sea').querySelector('.cardStart').attrs['aria-label'],'Play: sea.mp4');assert.equal(p.all.length,0,'nothing plays by itself, and nothing is there for it');
 assert.equal(g.card('sea').querySelector('.cardPlays').style.height,g.card('sea').querySelector('.cardFace').style.height,'the name below stays free');
 // Its line has the row of that name, as high as the row is, and nothing of the film lies under it.
 assert.equal(g.card('sea').querySelector('.cardPlays').style['--named'],g.card('sea').querySelector('.spaceGrip').offsetHeight+'px');
 assert.match(read('view/play.css'),/\.spaceCard:not\(\.footed\) \.cardPlayer>\.fvTime\{top:100%;bottom:auto;height:calc\(var\(--named/u);
 assert.match(style,/var\(--foot,0px\)/u);
});
test('pressed it plays there, with the found words and place, and the card neither opens nor moves',()=>{
 const g=ground(),p=player(g),at={page:null,line:4};g.draw([talk('talk',0,{at,words:['boat'],view:{v:1,form:'text',line:1,top:0,zoom:0}})]);
 const sign=g.card('talk').querySelector('.cardStart');g.push(sign,[60,220]);g.push(sign,[60,220],[160,320]);assert.deepEqual(g.said().filter(d=>['open','moved'].includes(d[0])),[]);
 p.press('talk');const one=p.all[0];assert.deepEqual([one.file.handle,one.file.kind,one.file.words,one.file.at,one.file.state],['s:talk','sound',['boat'],at,null]);
 one.on.opened();assert.ok(g.card('talk').querySelector('.cardPlays').classList.contains('on'));
 const place={v:1,form:'pages',page:1,top:.5,zoom:0};one.on.kept(place);assert.deepEqual(g.said().at(-1).slice(0,1).concat(g.said().at(-1).at(-1)),['view',place]);
 one.close();p.press('talk');assert.equal(p.all[1].file.at,null,'the second time it goes on where it was left');
});
test('what plays goes on while its card is built anew, and ends once the file is taken out, left out or gone',()=>{
 const g=ground(),p=player(g);g.draw([talk('talk',0,{about:null})]);p.press('talk');const one=p.all[0];one.looked=0;g.els.canvasPlus.onclick();g.calm();assert.ok(one.looked>0,'it hears that it may be seen larger');
 g.draw([talk('talk')]);assert.ok(one.open);assert.ok(g.card('talk').contains(one.box),'it stands in the new card');assert.match(g.card('talk').textContent,/Welcome/u);
 g.draw([talk('talk',0,{state:'left-out',name:null})]);assert.equal(one.open,false);
 const n=ground(),q=player(n);n.draw([talk('talk')]);q.press('talk');n.draw([]);assert.equal(q.all[0].open,false);
});
test('a video nobody has looked at yet has room for its pictures while it plays, and is as small as before afterwards',()=>{
 const g=ground(),p=player(g);g.draw([video('sea',0,{type:'unread-kind',about:null}),video('hill',660,{face:{page:1,ratio:.5,cut:[0,0,1,1],marks:[]}})]);
 g.context.FileView.shows=k=>k==='video';const was=high(g,'sea');p.press('sea');p.all[0].on.shaped(1.5);assert.ok(g.card('sea').classList.contains('photo'));assert.ok(high(g,'sea')>450,String(high(g,'sea')));assert.ok(p.all[0].open);
 p.all[0].close();assert.equal(high(g,'sea'),was);assert.ok(g.card('sea').classList.contains('footed'));
 const hill=high(g,'hill');p.press('hill');p.all[1].on.shaped(.9);assert.equal(high(g,'hill'),hill,'one with a picture keeps its size');
 // Over the cards below its line and in front of them, which are seen again at the next press once it rests.
 const line={type:'unread-kind',about:null,face:null},low={x:0,y:0,w:300,h:60};
 g.draw([]);g.draw([video('sea',0,{...line,spot:low}),text('below',0,{spot:{x:0,y:90,w:300,h:80}}),video('small',400,{...line,spot:{x:400,y:0,w:300,h:60,own:true}})]);
 const flat=high(g,'sea');assert.ok(flat<=90);p.press('sea');const one=p.all.at(-1);one.on.shaped(1.5);assert.ok(high(g,'sea')>450,'whole, though a card lies below: '+high(g,'sea'));
 assert.ok(+g.card('sea').style.zIndex>+(g.card('below').style.zIndex||0));
 const press=(...a)=>g.push(...a);press(g.els.canvasSurface,[900,600]);assert.ok(one.open,'it plays on');
 one.still=true;press(g.card('sea'),[20,30]);assert.ok(one.open,'a press on itself is no press beside it');
 press(g.els.canvasSurface,[900,600]);assert.equal(one.open,false);assert.equal(high(g,'sea'),flat);
 // With nothing under it, it stays. A line made lower by hand is still no measure for a film.
 const small=high(g,'small');p.press('small');const two=p.all.at(-1);two.on.shaped(1.5);assert.ok(high(g,'small')>450);two.still=true;press(g.els.canvasSurface,[900,600]);assert.ok(two.open);two.close();assert.equal(high(g,'small'),small);
});
test('a card says why its file does not play, and has the way to its own program',()=>{
 const g=ground(),p=player(g);g.draw([video('sea')]);p.press('sea');p.all[0].close({message:'This can’t be played here'});
 const no=g.card('sea').querySelector('.cardNo');assert.match(no?.textContent||'',/This can’t be played here/u);assert.ok(g.said().some(d=>d[0]==='check'&&d[1]==='s:sea'));
 no.querySelectorAll('button').find(b=>b.textContent==='Open original').click();assert.deepEqual(g.said().at(-1),['original','s:sea']);
 p.press('sea');assert.equal(g.card('sea').querySelector('.cardNo'),null);
 // The reason is too long for a small card: it stands in the tip, and is read aloud.
 p.all[1].close({message:'This can’t be played here. this computer has no program that decodes this video'});const said=g.card('sea').querySelector('.cardNo').querySelector('p');
 assert.equal(said.dataset.tip,'this computer has no program that decodes this video');assert.equal(said.textContent,'This can’t be played here. '+said.dataset.tip);assert.equal(said.kids.find(n=>n.className==='sr')?.textContent,'. '+said.dataset.tip);
});
