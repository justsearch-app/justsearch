// The parts every area uses (look/parts.js, look/commands.js), each alone with the little of a page it needs, and what
// the areas still bring of their own. JSR_PARTS_PLANT names a fault. Owner: shared.
const assert=require('node:assert/strict');
const test=require('node:test');
const vm=require('node:vm');
const {Node,page}=require('./dom.cjs');
const shipped=require('./shipped.cjs');
const plants={
 'sign-off-its-middle':["settings:'M10.39 5.29","settings:'M12 8.7a3.3 3.3 0 1 0 0 6.6 3.3 3.3 0 0 0 0-6.6ZM10.3 3h3.4l.5 2.4 1.7.9 2.3-.8 1.7 2.9-1.8 1.6v2l1.8 1.6-1.7 2.9-2.3-.8-1.7.9-.5 2.4h-3.4l-.5-2.4-1.7-.9-2.3.8-1.7-2.9 1.8-1.6v-2L4.1 8.4l1.7-2.9 2.3.8 1.7-.9Z',was:'M10.39 5.29",'look/base.js'],
 'sign-parts-run-together':["compare:'M4 5h6v14H4Zm10 0h6v14h-6Z'","compare:'M4 5h7v14H4Zm9 0h7v14h-7Z'",'look/base.js'],
 'escape-first-first':["[...open].reverse()","[...open]",'look/parts.js'],
 'escape-from-anywhere':["if(it.within&&!it.within.contains(e.target))continue;","",'look/parts.js'],
 'escape-held-closes-all':["if(!e.repeat&&it.run()===false)continue;","if(it.run()===false)continue;",'look/parts.js'],
 'drag-at-once':["Math.hypot(dx,dy)<first","Math.hypot(dx,dy)<0",'look/parts.js'],
 'drag-marks-text':["if(now)e.preventDefault()","0",'look/parts.js'],
 'drag-not-given-back':["if(away)back?.();else end?.(e);","end?.(e);",'look/parts.js'],
 'drag-ends-in-a-click':["c.preventDefault();c.stopPropagation()","0",'look/parts.js'],
 'escape-then-a-click':["if(e)free();else for(","free();for(",'look/parts.js'],
 'drag-hangs-on':["if(e.buttons===0){stop(true,e);return}","",'look/parts.js'],
 'menu-out-of-the-window':["Math.min(y,innerHeight-s.height-EDGE)","y",'look/parts.js'],
 'menu-behind-the-dialog':["front().append(box);for(","document.body.append(box);for(",'look/parts.js'],
 'menu-keyboard-lost':["(back.find(n=>n?.isConnected&&n!==document.body)||input)?.focus?.({preventScroll:true})","0",'look/parts.js'],
 'menu-names-alike':["if(words.length>24)keepNameEnd(said,words);","",'look/parts.js'],
 'menu-cut-name-untold':["b.dataset.tip=b.getAttribute('aria-label')","0",'look/parts.js'],
 'menu-two-at-once':["had=document.activeElement;close(false);","had=document.activeElement;",'look/parts.js'],
 'notice-on-the-offer':["b.hidden?'':innerHeight-b.getBoundingClientRect().top+8+'px'","''",'look/parts.js'],
 'notice-keyboard-lost':["if(on)last?.field?.()","0",'look/parts.js'],
 'notice-goes-on-over-another':["if(o===shown)box().children","box().children",'look/parts.js'],
 'notice-goes-on-painted-anew':["if(o===shown)box().children[0].textContent=words","if(o===shown){shown=null;paint()}",'look/parts.js'],
 'notice-goes-on-behind-the-news':["staying[next?'unshift':'push'](o)","staying.push(o)",'look/parts.js'],
 'notice-news-lost-behind-an-offer':["{clearTimeout(timer);passing=o;","{staying.length=0;clearTimeout(timer);passing=o;",'look/parts.js'],
 'notice-last-news-first':["!rested&&staying[0]","!rested&&staying.at(-1)",'look/parts.js'],
 'notice-looked-at-is-answered':["if(act[2]){","if(false){",'look/parts.js'],
 'notice-news-over-the-results':["{rested=on;paint()}","{}",'look/parts.js'],
 'notice-goes-unanswered':["if(ms)timer=","timer=",'look/parts.js'],
 'name-kept-on-escape':["end(e.key==='Enter',true)","end(true,true)",'look/parts.js'],
 'name-half-typed-untold':["field.addEventListener('input',()=>tell(now()));","",'look/parts.js'],
 'name-told-for-good':["done(keep?now():null,key);tell(null)","done(keep?now():null,key)",'look/parts.js'],
 'name-ends-while-composing':["if(e.isComposing)return;if(e.key==='Enter'||e.key==='Escape')","if(e.key==='Enter'||e.key==='Escape')",'look/parts.js'],
 'item-in-another-order':["['open',is=>is.passage?t('Open at this passage'):Commands.name('open')],['original',()=>Commands.name('original')]","['original',()=>Commands.name('original')],['open',is=>is.passage?t('Open at this passage'):Commands.name('open')]",'look/item.js'],
 'item-offers-the-missing':["if(!does||","if(",'look/item.js'],
 'item-line-first':["line=out.length>0;continue","line=true;continue",'look/item.js'],
 'own-corner-again':["border-radius:var(--corner-sheet)","border-radius:14px",'feedback.css'],
 'own-escape-again':["function open(i,x,y){","function open(i,x,y){'Escape';",'look/menu.js'],
 'command-of-another-key':["has('Shift')===!!e.shiftKey","true",'look/commands.js'],
 'command-kept-by-a-field':["settings:[t('Settings'),'[Ctrl ,]',{any:true}]","settings:[t('Settings'),'[Ctrl ,]']",'look/commands.js'],
 'popup-read-over-the-results':["up>=EDGE&&!(now.still&&fits)?","up>=EDGE?",'look/parts.js'],
 'popup-press-does-two-things':["Float.use(e);close(false)};\n // Above","close(false)};\n // Above",'look/parts.js'],
 'popup-gone-with-the-window':["for(const k of ['resize','scroll'])window.addEventListener(k,place,true);","for(const k of ['resize','scroll'])window.addEventListener(k,place,true);window.addEventListener('blur',()=>close(false));",'look/parts.js'],
 'words-lost-under-the-pointer':['.spaceKeep:not(.on):hover{color:var(--paper);','.spaceKeep:not(.on):hover{','look/files.css'],
 'words-too-pale':["--muted:var(--light,#57625f)","--muted:var(--light,#7d8886)",'look/values.css'],
 'pointing-hardly-shows':["var(--dark,#d9ecff1f)","var(--dark,#d9ecff0d)",'look/values.css'],
 'unshown-more-only-on-pointing':["said.append(make('span','sr','. '+more))","",'look/base.js'],
 'unshown-act-presses-what-is-below':["e?.stopPropagation?.();run(b)","run(b)",'look/base.js'],
 'tip-of-another-ground':["margin:0;background:var(--night);color:var(--on-night)","margin:0;background:var(--ink);color:var(--paper)",'look/base.css'],
 'ground-that-is-gone':["#feedback{position:absolute;left:var(--x,12px);bottom:var(--y,12px);z-index:var(--layer-low);background:var(--paper)","#feedback{position:absolute;left:var(--x,12px);bottom:var(--y,12px);z-index:var(--layer-low);background:var(--card)",'feedback.css'],
 'ground-that-is-gone-in-a-script':["'--slip':'--paper'","'--slip':'--card'",'workspace.js'],
 'hidden-asked-for-others':["#clearClues{margin-left:var(--clear,0)}","#deskClues:has(#clueDrawer:not([hidden])) #clearClues{margin-left:-8px}",'look/search.css'],
 'made-measured-from-afar':["#canvasWorld .measured .cardName{-webkit-line-clamp:4}","",'workspace.css'],
 'sample-page-behind':['return {STATES,','return {','look/item.js'],
 'sample-page-without-its-letters':['url(/title.ttf)','url(/head.ttf)','look/base.css'],
};
const planted=plants[process.env.JSR_PARTS_PLANT];
if(process.env.JSR_PARTS_PLANT)assert.ok(planted&&shipped.read(planted[2]).split(planted[0]).length===2,'known, unique mutation');
const text=f=>planted?.[2]===f?shipped.read(f).split(planted[0]).join(planted[1]):shipped.read(f);
function room(){
 const {els,document}=page(['message','spaceUndo','thing','other']),on={},waits=[],off=[];
 for(const k of ['message','spaceUndo'])els[k].hidden=true;
 document.querySelectorAll=q=>q==='dialog[open]'?document.body.all().filter(n=>n.name==='dialog'&&n.open):[];
 document.querySelector=q=>q==='.search input'?els.search:document.querySelectorAll(q)[0]||null;els.search=new Node('input');document.body.append(els.search);
 document.removeEventListener=(k,f)=>{document.on[k]=(document.on[k]||[]).filter(g=>g!==f)};
 const window={addEventListener(k,f){(on[k]??=[]).push(f)},removeEventListener(k,f){on[k]=(on[k]||[]).filter(g=>g!==f);off.push(k)}};
 const c=vm.createContext({window,document,console,innerWidth:1000,innerHeight:700,getSelection:()=>null,matchMedia:()=>({matches:false}),setTimeout:(f,ms)=>waits.push({f,ms}),clearTimeout:i=>{if(i)waits[i-1]=null}});
 for(const f of shipped.some(...shipped.speech,'look/base.js','look/tips.js','look/parts.js','look/commands.js','look/item.js'))vm.runInContext(text(f),c,{filename:f});
 // An event of the window; whether it was stopped is what the caller sees.
 const tell=(k,e={})=>{const it={key:'',target:document.activeElement,kept:false,stopped:false,preventDefault(){this.kept=true},stopPropagation(){this.stopped=true},stopImmediatePropagation(){this.stopped=true},...e};
  for(const f of [...on[k]||[]]){f(it);if(it.stopped)break}return it};
 const hand=(x,y,more={})=>({button:0,buttons:1,pointerId:1,clientX:x,clientY:y,...more});
 const pass=ms=>{for(const [i,w] of waits.entries())if(w&&w.ms<=ms){waits[i]=null;w.f()}};
 return {els,document,on,tell,hand,pass,run:e=>vm.runInContext(e,c),esc:more=>tell('keydown',{key:'Escape',...more}),menu:()=>document.body.all().filter(n=>n.classList.contains('spaceMenu'))};
}
const box=(n,x,y,w,h)=>{n.getBoundingClientRect=()=>({left:x,top:y,right:x+w,bottom:y+h,width:w,height:h});return n};

test('Escape closes what was opened last, one thing at a time, and leaves alone what is not in front',()=>{
 const s=room(),{add}=s.run('Escape'),done=[],inner=new Node('input');s.els.thing.append(inner);
 add(()=>done.push('first'));const off=add(()=>done.push('note'),s.els.thing);let has=true;const third=add(()=>has&&!!done.push('third'));
 inner.focus();assert.equal(s.esc().stopped,true);assert.deepEqual(done,['third']);
 s.esc({repeat:true});assert.deepEqual(done,['third'],'held down it closes no more');has=false;
 s.esc();assert.deepEqual(done,['third','note'],'what has nothing to close is passed over');
 s.els.other.focus();s.esc();assert.equal(done.at(-1),'first','the keyboard is not in the note');
 off();third();inner.focus();s.esc();assert.deepEqual(done.slice(2),['first','first']);
 assert.equal(s.tell('keydown',{key:'a'}).stopped,false);assert.equal(room().esc().stopped,false,'nothing open: the key goes on');
 assert.equal(s.esc({isComposing:true}).stopped,false,'it ends the composing of a word');
});
test('what can’t be shown says why, more on pointing and aloud, and an act that helps presses only itself',()=>{
 const s=room(),did=[];Object.assign(s.run('globalThis'),{did});
 const box=s.run("unshown($('thing'),'Moved or deleted','It is no longer there.',null,{name:'Search for it',run:b=>did.push(b.textContent)},false)");
 const [said,help]=box.kids,[act,...rest]=help.kids;assert.equal(rest.length,0,'an act that is not there leaves nothing');assert.equal(said.dataset.tip,'It is no longer there.');assert.equal(said.textContent,'Moved or deleted. It is no longer there.');
 let through=true;act.fire('click',{stopPropagation(){through=false}});assert.deepEqual([...did],['Search for it']);assert.equal(through,false);
 s.run("unshown($('thing'),'Too large to show here')");assert.deepEqual([box.kids.length,box.textContent,box.kids[0].dataset.tip],[1,'Too large to show here',undefined],'nothing of before is left');
});
test('pulling with the hand begins after a few pixels, ends where it is let go, and Escape gives it back',()=>{
 const s=room(),did=[],n=s.els.thing;
 s.run('Drag').on(n,{may:e=>e.button===0&&!e.no,start:()=>did.push('start'),go:(x,y)=>did.push([x,y]),end:()=>did.push('end'),back:()=>did.push('back'),press:()=>did.push('press')});
 const take=()=>{did.length=0;n.fire('pointerdown',s.hand(100,100))},far=()=>s.tell('pointermove',s.hand(130,90));
 take();s.tell('pointermove',s.hand(102,102));assert.deepEqual(did,[]);s.tell('pointerup',s.hand(102,102));assert.deepEqual(did,['press']);assert.equal(s.tell('click').kept,false);
 take();far();s.tell('pointermove',s.hand(1,1,{pointerId:2}));s.tell('pointerup',s.hand(130,90));assert.deepEqual(did,['start',[30,-10],'end']);assert.equal(s.tell('click').kept,true,'the press that ends it is no click');s.pass(50);assert.equal(s.tell('click').kept,false);
 take();far();assert.equal(s.esc().stopped,true);assert.deepEqual(did.slice(2),['back']);s.pass(400);s.tell('pointerup',s.hand(1,1));assert.equal(did.length,3,'over is over');assert.equal(s.tell('click').kept,true,'nor is the late release after Escape a click');s.pass(50);assert.equal(s.tell('click').kept,false);assert.equal(s.esc().stopped,false);
 take();far();s.tell('pointercancel',s.hand(1,1));assert.equal(did.at(-1),'back');
 take();far();s.tell('pointermove',s.hand(300,300,{buttons:0}));assert.equal(did.at(-1),'back','let go outside the window');
 did.length=0;n.fire('pointerdown',s.hand(1,1,{no:true}));far();assert.deepEqual(did,[]);assert.equal((s.on.pointermove||[]).length,0,'nothing goes on listening');
});
test('what the hand comes over on its way is not marked as text',()=>{
 const s=room(),n=s.els.thing,marked=()=>{let yes=true;for(const f of s.document.on.selectstart)f({preventDefault(){yes=false}});return yes};s.run('Drag').on(n,{});
 assert.ok(marked());n.fire('pointerdown',s.hand(100,100));assert.equal(marked(),false);s.tell('pointerup',s.hand(100,100));assert.ok(marked());
});
test('a menu stands at its button inside the window, takes the keyboard and gives it back',()=>{
 const s=room(),Menu=s.run('Menu'),did=[],b=box(s.els.thing,900,680,60,20);
 const was=Node.prototype.getBoundingClientRect;Node.prototype.getBoundingClientRect=function(){return this.classList.contains('spaceMenu')?{left:0,top:0,right:200,bottom:160,width:200,height:160}:was.call(this)};
 try{
  s.els.other.focus();Menu.open(b,[['Rename',()=>did.push('rename')],null,['Compare',()=>did.push('compare'),{key:'Ctrl + H'}],['Home',()=>{},{on:true}]],{note:'Which one'});
  const [m]=s.menu(),on=()=>s.document.activeElement;assert.deepEqual([m.style.left,m.style.top],['792px','532px']);assert.match(m.textContent,/^Which one/);
  const all=m.querySelectorAll('button');assert.equal(on(),all[2],'the chosen of several first');assert.equal(all[1].attrs['aria-keyshortcuts'],'Control+H');assert.deepEqual(all.map(x=>x.attrs.role),['menuitem','menuitem','menuitemradio']);
  m.fire('keydown',{key:'ArrowDown'});assert.equal(on(),all[0]);m.fire('keydown',{key:'ArrowUp'});assert.equal(on(),all[2]);m.fire('keydown',{key:'Home'});assert.equal(on(),all[0]);
  s.esc();assert.equal(s.menu().length,0);assert.equal(on(),b,'its button has the keyboard again');
  s.els.other.focus();Menu.open({x:10,y:20},[['One',()=>did.push(on()===s.els.other)]]);assert.equal(s.menu()[0].style.top,'20px');Menu.open({x:10,y:20},[['One',()=>did.push(on()===s.els.other)]]);assert.equal(s.menu().length,1);
  s.menu()[0].querySelectorAll('button')[0].click();assert.deepEqual(did,[false]);
  const d=new Node('dialog');d.open=true;s.document.body.append(d);Menu.open({x:1,y:1},[['One',()=>{}]]);assert.equal(s.menu()[0].up,d,'seen over an open dialog');
  for(const f of s.document.on.pointerdown)f({target:s.els.thing});assert.equal(Menu.isOpen(),false);
  // What it stood at is gone: the search field has the keyboard.
  s.document.body.focus();Menu.open({x:1,y:1},[['One',()=>{}]]);s.esc();assert.equal(on(),s.els.search);
 }finally{Node.prototype.getBoundingClientRect=was}
});
test('a few pieces stand beside their button until Escape, their × or a press elsewhere, which then does nothing else',()=>{
 const s=room(),{Popup,Float}=s.run('({Popup,Float})'),b=box(s.els.thing,900,600,60,30),on=()=>s.document.activeElement,pop=()=>s.document.body.all().filter(n=>n.classList.contains('popup')),down=target=>{const e={target};for(const f of [...s.document.on.pointerdown||[]])f(e);return e};
 const was=Node.prototype.getBoundingClientRect;Node.prototype.getBoundingClientRect=function(){return this.classList.contains('popup')?{left:0,top:0,right:400,bottom:200,width:400,height:200}:was.call(this)};
 try{
  const copy=()=>{const c=new Node('button');c.className='act';c.textContent='Copy';return c},open=(at=b)=>{const c=copy();Popup.open(at,'Set up',[new Node('p','Type this'),c]);return c};
  const c=open(),[p]=pop();assert.equal(on(),c,'its first act, not the ×');assert.deepEqual([p.style.left,p.style.top],['560px','392px'],'above its button, ending where it ends');
  assert.equal(p.attrs.role,'dialog');assert.equal(p.querySelectorAll('h2')[0].id,p.attrs['aria-labelledby']);
  // What stands in it can be pressed. A press elsewhere closes it, and is used up.
  assert.equal(Float.used(down(c)),false);assert.equal(Popup.isOpen(),true);const e=down(s.els.other);assert.equal(Popup.isOpen(),false);assert.equal(Float.used(e),true);assert.equal(Float.used({}),false);assert.equal(pop().length,0);
  // Its button closes it again; Escape and × give the keyboard back to it.
  open();assert.equal(Float.used(down(b)),false);open();assert.equal(Popup.isOpen(),false);
  open();s.els.other.focus();s.esc();assert.equal(Popup.isOpen(),false);assert.equal(on(),b);open();pop()[0].querySelectorAll('button').find(x=>x!==on()).click();assert.equal(Popup.isOpen(),false);assert.equal(on(),b);
  // One at a time, and inside the window where there is no room above.
  open();open(box(s.els.other,20,40,60,30));assert.equal(pop().length,1);assert.deepEqual([pop()[0].style.left,pop()[0].style.top],['12px','78px']);
  // One that is read stands below its sign where there is room, as every other above its button.
  Popup.close(false);box(b,900,300,60,30);const top=still=>{Popup.open(b,'Set up',[copy()],{still});const at=pop()[0].style.top;Popup.close(false);return at};
  assert.deepEqual([top(false),top(true)],['92px','338px']);box(b,900,600,60,30);assert.equal(top(true),'392px','no room below');open();
  // The window left and come back to: it is still there. A menu isn't, and what closes it is used up too.
  s.tell('blur');assert.equal(Popup.isOpen(),true);Popup.close(false);s.run('Menu').open({x:1,y:1},[['One',()=>{}]]);assert.equal(Float.used(down(s.els.other)),true);
  assert.deepEqual(['resize','scroll'].map(k=>(s.on[k]||[]).length),[0,0],'nothing listens on');
 }finally{Node.prototype.getBoundingClientRect=was}
});
test('an offer to take something back stands until it is answered or its time is over; news stands above it',()=>{
 const s=room(),Notice=s.run('Notice'),b=s.els.spaceUndo,did=[];box(b,300,600,300,40);
 const offer=more=>Notice.offer('Arranged',[['Undo',()=>did.push('undo')]],{end:()=>did.push('over'),field:()=>did.push('field'),...more});
 offer();assert.equal(b.hidden,false);assert.equal(s.els.message.style.bottom,'108px','700 high, 600 is its top');
 b.querySelectorAll('button')[0].click();assert.deepEqual(did,['undo']);assert.equal(b.hidden,true);assert.equal(s.els.message.style.bottom,'');s.pass(9000);assert.deepEqual(did,['undo'],'nothing is called over later');
 offer();b.querySelectorAll('button')[0].focus();s.pass(8000);assert.deepEqual(did.splice(1),['field','over'],'the keyboard has a place');
 offer({ms:0});s.pass(99999);assert.equal(b.hidden,false,'a question waits for its answer');
});
test('news stays until it is answered, one after the other, and an offer only passes in front of it',()=>{
 const s=room(),Notice=s.run('Notice'),b=s.els.spaceUndo,did=[],says=()=>b.hidden?null:b.textContent,press=w=>b.querySelectorAll('button').find(b=>b.textContent===w).click();
 const news=n=>Notice.offer(n+' ',[['Show',()=>did.push('show '+n),true],['Keep',()=>did.push('keep '+n)]],{stays:true}),first=news('one');news('two');news('three');
 assert.equal(says(),'one ShowKeep');s.pass(99999);assert.equal(says(),'one ShowKeep');
 Notice.offer('Taken out ',[['Undo',()=>{}]]);assert.equal(says(),'Taken out Undo');s.pass(8000);assert.equal(says(),'one ShowKeep');
 Notice.offer('Taken out ',[['Undo',()=>{}]]);Notice.close();assert.equal(says(),'one ShowKeep');Notice.close();assert.equal(says(),'one ShowKeep','what a next change ends is an offer');
 // Looked at, the question is still open.
 press('Show');assert.equal(says(),'one Keep');
 Notice.rest(true);assert.equal(says(),null,'the results are open');news('four');assert.equal(says(),null,'also for what comes meanwhile');Notice.rest(false);assert.equal(says(),'one Keep');
 press('Keep');assert.equal(says(),'two ShowKeep');first();assert.equal(says(),'two ShowKeep');for(let k=0;k<3;k++)press('Keep');assert.equal(says(),null);
 assert.deepEqual(did,['show one','keep one','keep two','keep three','keep four']);
 // What goes on is the first of them, also when its words change while the results are open.
 let say;Notice.offer('news ',[['Keep',()=>{}]],{stays:true});const off=Notice.offer('1 % ',[['Stop',()=>{}]],{stays:true,next:true,live:f=>{say=f}});
 assert.equal(says(),'1 % Stop');Notice.rest(true);say('2 % ');assert.equal(says(),null);Notice.rest(false);assert.equal(says(),'2 % Stop');off();say('3 % ');assert.equal(says(),'news Keep');
});
test('what goes on says how far it is in place, and its buttons stay the same',()=>{
 const s=room(),Notice=s.run('Notice'),b=s.els.spaceUndo,says=()=>b.hidden?null:b.textContent;let say;
 const off=Notice.offer('1 % ',[['Stop',()=>{}]],{stays:true,next:true,live:f=>{say=f}});
 assert.equal(says(),'1 % Stop');const stop=b.querySelectorAll('button')[0];stop.focus();
 say('2 % ');assert.equal(says(),'2 % Stop');assert.equal(b.querySelectorAll('button')[0],stop);assert.equal(s.run('document').activeElement,stop,'the keyboard stays on it');
 off();assert.equal(says(),null);
});
test('a name is kept on Enter and on leaving, not on Escape',()=>{
 const s=room(),make=()=>{const got=[],n=s.run('nameField')({value:'Bank',name:'Name of this group',done:(...a)=>got.push(a)});s.els.thing.append(n);return {n,got}};
 const type=(v,how)=>{const {n,got}=make();n.value=v;how(n);return got.map(a=>[...a])};
 assert.deepEqual(type(' Money ',n=>n.fire('keydown',{key:'Enter'})),[['Money',true]]);assert.deepEqual(type('Money',n=>n.fire('blur')),[['Money',false]]);
 assert.deepEqual(type('Money',n=>{n.fire('keydown',{key:'Escape'});n.fire('blur')}),[[null,true]]);
 for(const v of ['','  ','Bank'])assert.deepEqual(type(v,n=>n.fire('blur')),[[null,false]]);
 assert.deepEqual(type('Mo',n=>n.fire('keydown',{key:'Enter',isComposing:true})),[],'Enter ends the composing only');
});
test('what is typed into a name is told as it changes, so that it counts if the window closes; over is over',()=>{
 for(const how of [n=>n.fire('keydown',{key:'Enter'}),n=>n.fire('blur'),n=>{n.fire('keydown',{key:'Escape'});n.fire('blur')}]){
  const s=room(),told=[],n=s.run('nameField')({value:'Bank',name:'Name',typing:t=>told.push(t),done:()=>told.push('done')}),type=v=>{n.value=v;n.fire('input')};
  type('Bank');type('  ');assert.deepEqual(told,[],'as before, nothing to tell');
  type('M');type('Mon');type('Mon ');type('Bank');type('Mone');how(n);assert.deepEqual(told,['M','Mon',null,'Mone','done',null]);
 }
});
test('a long name in a menu keeps its end, and only one that is cut is told in full',()=>{
 const s=room(),b=new Node('button'),names=['Harbour Clinic – offers, orders, reminders','Harbour Clinic – offers, orders, reminders 2','Home'];s.document.body.append(b);
 Object.defineProperty(Node.prototype,'scrollWidth',{configurable:true,get(){return this.classList.contains('nameHead')&&this.closest('button').attrs['aria-label']===names[1]?901:0}});
 try{s.run('Menu').open(b,names.map(n=>[n,()=>{}]))}finally{delete Node.prototype.scrollWidth}
 const all=s.menu()[0].querySelectorAll('button');assert.deepEqual(all.map(b=>b.textContent),names);assert.deepEqual(all.map(b=>b.querySelector('.nameTail')?.textContent),[' reminders',' 2',undefined]);
 assert.deepEqual(all.map(b=>b.dataset.tip),[undefined,names[1],undefined]);
});
test('what can be done with an item has the same words in the same order everywhere, and only what can be done is there',()=>{
 const {actions}=room().run('Item'),f=()=>{},says=(can,is)=>[...actions(can,is)].map(it=>it&&it[0]);
 assert.deepEqual(says({compare:f,path:f,open:f,takeOut:f,original:f,folder:f}),['Open','Open original','Show folder',null,'Take out of the Space',null,'Copy path',null,'Compare with another file']);
 assert.deepEqual(says({path:f,quote:f,open:f,move:[['Home',f],['Taxes',f]]},{passage:true}),['Open at this passage',null,'Move to Home','Move to Taxes',null,'Copy with source','Copy path']);
 assert.deepEqual(says({path:f,move:[],original:null}),['Copy path'],'no line above the first, nothing empty');
 assert.deepEqual(says({against:f,stop:null},{other:'T.pdf'}),['Compare with T.pdf']);
 assert.deepEqual([...actions({stop:f,original:f},{keys:['stop']})].filter(Boolean).map(it=>it[2].key),[undefined,'Ctrl + H'],'a key only where it works');
});
test('a key has one name and one meaning, in Help, in menus and for a field that lets it pass',()=>{
 const s=room(),C=s.run('Commands'),key=(key,...held)=>({key,ctrlKey:held.includes('c'),shiftKey:held.includes('s'),altKey:held.includes('a')});
 assert.deepEqual([C.key('folder'),C.key('steps'),C.key('compare')],['Ctrl + Shift + O','Alt + ←','Ctrl + H']);
 assert.ok(C.is('original',key('Enter','c')));assert.ok(!C.is('original',key('Enter','c','s')));assert.ok(C.is('selected',key('Enter','c','s')));assert.ok(!C.is('part',key('Enter','c')));
 for(const e of [key('+','c'),key('=','c'),key('−'.replace('−','-'),'c'),key('0','c'),key('w','c'),key('q','c'),key(',','c'),key('K','c'),key('l','c'),key('F1'),key('F11')])assert.ok(C.any(e),e.key);
 for(const e of [key('a','c'),key('Enter'),key('z','c'),key('h','c'),key('x'),key('ArrowLeft','a'),key('k')])assert.ok(!C.any(e),e.key);
});

// The points along each line of a sign, close together, as a browser draws it.
const strokes=d=>{
 const t=d.match(/[a-zA-Z]|-?(?:\d+\.?\d*|\.\d+)/gu),out=[];let i=0,c='',x=0,y=0,sx=0,sy=0,run;
 const n=()=>+t[i++],line=(X,Y)=>{const x0=x,y0=y,k=Math.max(1,Math.ceil(Math.hypot(X-x,Y-y)/.25));for(let j=1;j<=k;j++)run.push([x0+(X-x0)*j/k,y0+(Y-y0)*j/k]);x=X;y=Y};
 // The two flags of an arc may stand without a space.
 const flag=()=>{const s=t[i];if(s.length>1){t[i]=s.slice(1);return +s[0]}i++;return +s};
 while(i<t.length){
  if(/[a-z]/iu.test(t[i]))c=t[i++];
  const C=c.toUpperCase(),ox=c===C?0:x,oy=c===C?0:y;
  if(C==='M'){x=sx=ox+n();y=sy=oy+n();out.push(run=[[x,y]]);c=c===C?'L':'l'}
  else if(C==='L')line(ox+n(),oy+n());else if(C==='H')line(ox+n(),y);else if(C==='V')line(x,oy+n());else if(C==='Z')line(sx,sy);
  else if(C==='A'){
   let r=n();assert.equal(n(),r,'round');n();const big=flag(),sweep=flag(),X=ox+n(),Y=oy+n(),half=Math.hypot(X-x,Y-y)/2;r=Math.max(r,half);
   const off=(big===sweep?-1:1)*Math.sqrt(r*r-half*half)/(half||1),cx=(x+X)/2+off*(y-Y)/2,cy=(y+Y)/2-off*(x-X)/2,from=Math.atan2(y-cy,x-cx);let by=Math.atan2(Y-cy,X-cx)-from;
   if(sweep&&by<0)by+=2*Math.PI;if(!sweep&&by>0)by-=2*Math.PI;
   for(let k=1;k<=40;k++)run.push([cx+r*Math.cos(from+by*k/40),cy+r*Math.sin(from+by*k/40)]);x=X;y=Y;
  }else assert.fail('a step this doesn’t know: '+c);
 }
 return out;
};
test('every sign stands in the middle of its field, keeps inside it, and its parts don’t run together',()=>{
 const signs=room().run('iconPath'),said=[];
 for(const [name,d] of Object.entries(signs)){
  const parts=strokes(d),all=parts.flat(),of=i=>{const v=all.map(p=>p[i]);return [Math.min(...v),Math.max(...v)]};
  for(const [i,axis] of ['across','down'].entries()){
   const [low,high]=of(i);
   if(Math.abs((low+high)/2-12)>.6)said.push(name+' stands off its middle '+axis+': '+((low+high)/2).toFixed(2));
   if(low<2||high>22)said.push(name+' reaches the edge '+axis);
  }
  if(!all.some(p=>p[0]>17)||!all.some(p=>p[0]<7))said.push(name+' is smaller than the rest');
  // A line is 1.65 thick: two that don’t meet need more between their middles, else they look like one at 18 pixels.
  for(const [i,a] of parts.entries())for(const b of parts.slice(i+1)){
   const near=Math.min(...a.map(p=>Math.min(...b.map(q=>Math.hypot(p[0]-q[0],p[1]-q[1])))));
   if(near>1.2&&near<2.3)said.push(name+' has two parts that run together: '+near.toFixed(2));
  }
 }
 assert.deepEqual(said,[]);
});
test('words can be read on every ground, light and dark, pointed at or not, and pointing shows',()=>{
 const css=text('look/values.css'),sheets=shipped.styles.map(f=>[f,text(f)]);
 for(const i of [0,1]){
  const mode=['light','dark'][i],value=n=>{const m=css.match(new RegExp('--'+n+':(?:var\\(--light,(#[\\da-f]+)\\) var\\(--dark,(#[\\da-f]+)\\)|(#[\\da-f]+))[;}]'));assert.ok(m,n);return m[3]||m[1+i]};
  const split=v=>{let h=v.slice(1);if(h.length<5)h=[...h].map(x=>x+x).join('');return [0,2,4,6].map(k=>k<h.length?parseInt(h.slice(k,k+2),16):255)};
  const on=(v,ground)=>{const [r,g,b,a]=split(v);return [r,g,b].map((x,k)=>ground[k]+(x-ground[k])*a/255)};
  const light=c=>c.map(v=>v/255).map(v=>v<=.03928?v/12.92:((v+.055)/1.055)**2.4).reduce((s,v,k)=>s+v*[.2126,.7152,.0722][k],0);
  const ratio=(a,b)=>{const [x,y]=[light(a),light(b)].sort((p,q)=>q-p);return (x+.05)/(y+.05)},grey=c=>{const y=light(c);return y>.008856?116*Math.cbrt(y)-16:903.3*y};
  for(const g of ['desk','paper','mat','slip','active']){
   const at=on(value(g),[0,0,0]),under=on(value('hover'),at);
   for(const w of ['ink','sub','muted','accent','alert'])for(const [how,c] of [['',at],...(g==='active'||g==='slip'?[]:[[', pointed at',under]])])assert.ok(ratio(on(value(w),c),c)>=4.5,mode+': '+w+' on '+g+how+' '+ratio(on(value(w),c),c).toFixed(2));
   assert.ok(Math.abs(grey(under)-grey(at))>=5,mode+': pointing hardly shows on '+g);
  }
  const night=on(value('night'),[0,0,0]);const lit=on(value('night-hover'),night);for(const w of ['on-night','night-accent'])for(const c of [night,lit])assert.ok(ratio(on(value(w),c),c)>=4.5,mode+': '+w);
  const pressed=on(value('accent'),[0,0,0]).map((x,k)=>x*.88+on(value('ink'),[0,0,0])[k]*.12);assert.ok(ratio(on(value('paper'),pressed),pressed)>=4.5,mode+': paper on accent pointed at');
  assert.ok(grey(lit)-grey(night)>=5&&/#spaceUndo button:hover\{background:var\(--night-hover\)/.test(text('workspace.css')),mode+': pointing hardly shows on news');
 }
 // What is said in passing has one ground, and no style asks for a value that is not there.
 for(const id of ['message','tip','spaceUndo'])assert.ok(sheets.some(([,t])=>new RegExp('#'+id+'\\{[^}]*background:var\\(--night\\)').test(t)),id);
 const code=shipped.scripts.map(f=>[f,text(f)]),there=new Set();
 for(const [,t] of sheets)for(const [,n] of t.matchAll(/--([\w-]+):/gu))there.add(n);
 for(const [,t] of code)for(const [,n] of t.matchAll(/(?:setProperty\(|vars:\{[^}]*?|[{,[(])['"]--([\w-]+)['"]/gu))there.add(n);
 for(const [f,t] of [...sheets,...code])for(const [,a,b] of t.matchAll(/var\(--([\w-]+)\)|['"]--([\w-]+)['"]/gu))assert.ok(there.has(a||b),f+' asks for --'+(a||b));
});
test('a button on a ground of its own keeps the colour of its words when it is pointed at',()=>{
 // Any button gets the words' colour under the pointer (look/base.css). One that has them light on a dark ground needs a rule that outweighs that.
 const parts=s=>{const out=[''];let deep=0;for(const c of s){if(c==='('||c==='[')deep++;if(c===')'||c===']')deep--;if(c===','&&!deep)out.push('');else out[out.length-1]+=c}return out.map(x=>x.trim())};
 const weight=s=>{let w=0;const rest=s.replace(/:(?:is|not|has)\(((?:[^()]|\([^()]*\))*)\)/g,(_,inner)=>{w+=Math.max(...parts(inner).map(weight));return ''}).replace(/::[\w-]+/g,()=>{w++;return ''});
  return w+1e4*(rest.match(/#[\w-]+/g)||[]).length+100*(rest.match(/\.[\w-]+|\[[^\]]*\]|:[\w-]+/g)||[]).length+(rest.replace(/[#.:][\w-]+|\[[^\]]*\]/g,' ').match(/[a-z][\w-]*/gi)||[]).length};
 assert.deepEqual(['button:hover:not(:disabled)','.a:not(.on):hover','#a .b','.a:is(button):is(:hover,:focus-visible)'].map(weight),[201,300,10100,201]);
 const rules=shipped.styles.flatMap(f=>[...text(f).replace(/\/\*[^]*?\*\//g,'').matchAll(/([^{}]+)\{([^{}]*)\}/g)].flatMap(([,who,what])=>parts(who).map(s=>({f,s,what,colour:/(?:^|;)color:/.test(what),alone:s.replace(/:(?:not|is)\([^)]*\)|:hover|:focus-visible/g,'')}))));
 const any=rules.find(r=>r.s==='button:hover:not(:disabled)');assert.ok(any.colour);
 // Never pressed: signs and words that lie on something. A bar that says its own --ink gives it to its buttons too.
 const still=['.kindSign','.beyond','.boardError'],own=rules.filter(r=>r.colour&&!/--ink:/.test(r.what)&&!/:hover/.test(r.s)&&/background:[^;]*var\(--(accent|night)\)/.test(r.what));
 assert.ok(own.length>=8&&still.every(s=>own.some(r=>r.s===s)));
 for(const r of own.filter(r=>!still.includes(r.s)))assert.ok(rules.some(o=>o.alone===r.alone&&o.colour&&weight(o.s)>weight(any.s)),r.f+': '+r.s+' loses the colour of its words under the pointer');
});
test('the page that shows every shared part can be made from the files as they are, and is not in the program',()=>{
 const sample=require('../../../../visual/parts.cjs'),html=sample.page(text),s=room();
 const all=[...html.matchAll(/<script>([\s\S]*?)<\/script>/gu)].map(m=>m[1]);assert.ok(all.length>shipped.scripts.length);for(const t of all)new vm.Script(t);
 assert.doesNotMatch(html,/<link rel="stylesheet"|<script [^>]*src=|url\(\//u,'it needs nothing beside it');
 // What it shows is still called so.
 const used=[...new Set(sample.mine.match(/\b(?:Item|Menu|Popup|Notice|Commands)\.\w+/gu))];assert.ok(used.length>4);for(const n of [...used,'button','sign','make','tell','nameField','iconPath'])assert.notEqual(s.run('typeof '+n),'undefined',n);
 for(const f of ['index.html','view.rs'])assert.doesNotMatch(shipped.read(f),/visual\/|samples/u);
});

// ---- What the areas still have of their own. The shared parts may (SHARED), and view/ draws the paper of a file.
const SHARED=['look/values.css','look/parts.css','look/parts.js','look/move.js','look/travel.js'];
// A shadow without blur is a line, and 1 and 2 are layers inside something's own box. 760 and 560 are the window's steps.
const soft=s=>s.replace(/\([^()]*\)/gu,'').split(',').some(one=>(one.match(/(?<![\w.#-])-?\d*\.?\d+(?:px)?(?![\w.])/gu)||[]).length>2&&parseFloat(one.match(/(?<![\w.#-])-?\d*\.?\d+(?:px)?(?![\w.])/gu)[2])>0);
const STYLE={
 colours:/(?<=:[^{};]*)#[\da-f]{3,8}\b(?=[^{}]*\})|\b(?:rgb|hsl|oklch)a?\(/giu,corners:/border(?:-[a-z]+)*-radius:[^;}]*?\b[1-9]\d*(?:\.\d+)?px/gu,
 shadows:t=>(t.match(/(?:(?<=(?:box|text)-shadow:)|(?<=drop-shadow\())[^;}]*/gu)||[]).filter(soft),curves:/cubic-bezier\(|\bease(?:-in|-out)*\b|\blinear\b(?!-)/gu,
 times:/(?<![\w.#-])\d*\.?\d+m?s\b/gu,layers:/z-index:\s*(?:[3-9]|\d{2,})/gu,widths:/@media[^{]*?width:\s*(?!(?:560|760)px)\d+px/gu,sizes:/font(?:-size)?:[^;}]*?\b\d+(?:\.\d+)?px/gu,
};
const SCRIPT={
 colours:/['"`:]#[\da-f]{3,8}\b['"`; ]|\b(?:rgb|hsl|oklch)a?\(/giu,curves:/cubic-bezier\(|easing:/gu,moves:/\.animate(?:\?\.)?\(|prefers-reduced-motion/gu,layers:/zIndex/gu,
 widths:/innerWidth\s*[<>]=?\s*\d|(?:min|max)-width/gu,sizes:/fontSize/gu,escapes:/['"]Escape['"]/gu,drags:/['"]pointermove['"]/gu,
};
function own(file,text){
 const plain=text.replace(/\/\*[\s\S]*?\*\//gu,'').replace(/^\s*\/\/.*$/gmu,''),out={};
 for(const [what,at] of Object.entries(file.endsWith('.css')?STYLE:SCRIPT)){const n=(typeof at==='function'?at(plain):plain.match(at)||[]).length;if(n)out[what]=n}
 return out;
}
// What is not moved yet, by who moves it. A number may only get smaller; a file without a line has nothing of its own.
const OWN={
 // the signs of the assistants belong to their makers and keep their own colours
 'look/logos.js':{colours:10},
 // a, search and results: pointing at a row listens to the pointer without pulling anything
 'look/results.js':{drags:1},
 // b, the Space
 // the hand on the ground pushes and pinches with two fingers too; the card taken last lies on top
 'workspace.js':{layers:2,drags:1},
 // in an open file its own fields and lists close first
 'look/space.js':{escapes:1},
 // where a link can begin: it follows the pointer without pulling anything
 'look/ties.js':{drags:1},
 // the hand that draws: every point between two of its steps, two fingers, a pen beside a hand, holding still
 'look/draw.js':{drags:1},
 // c, open files
 // d, settings, start, help, feedback
 'feedback.js':{curves:6,moves:3},
 // shared
 'look/base.css':{sizes:1},
 // the frame of the window: a hand over the list is no pull
 'letter.js':{drags:1},
};
test('what the window looks like is decided in the shared files; what others still have of their own only gets less',()=>{
 const now={};for(const f of [...shipped.styles,...shipped.scripts])if(!f.startsWith('view/')&&!SHARED.includes(f)){const has=own(f,text(f));if(Object.keys(has).length)now[f]=has}
 const more=[],less=[];
 for(const f of new Set([...Object.keys(now),...Object.keys(OWN)]))for(const what of new Set([...Object.keys(now[f]||{}),...Object.keys(OWN[f]||{})])){
  const n=now[f]?.[what]||0,was=OWN[f]?.[what]||0;if(n>was)more.push(f+' '+what+' '+n+', not '+was);if(n<was)less.push(f+' '+what+' '+n+', not '+was);
 }
 assert.deepEqual(more,[],'use look/values.css and the shared parts instead');
 assert.deepEqual(less,[],'well done: write the smaller number into OWN, so that it stays');
});
// `#a:has([hidden]) #b`: at each change of `hidden`, wherever it is, WebKit looks through the page for such rules (half a
// millisecond and more with fifty cards). `#a:has([hidden]){--x:1}` costs nothing, and #b takes --x.
const reaches=css=>{
 const out=[];
 for(const [,rule] of css.replace(/\/\*[\s\S]*?\*\//gu,'').matchAll(/([^{};]+)\{/gu)){
  let s=rule.trim();if(s[0]==='@'||!/:has\([^{]*\[hidden/u.test(s))continue;
  let depth=0,one='';const all=[];for(const c of s){if('(['.includes(c))depth++;if(')]'.includes(c))depth--;if(c===','&&!depth){all.push(one);one=''}else one+=c}all.push(one);
  for(const sel of all){let last=-1;depth=0;const t=sel.trim();for(let i=0;i<t.length;i++){if('(['.includes(t[i]))depth++;if(')]'.includes(t[i]))depth--;if(!depth&&/[\s>+~]/u.test(t[i]))last=i}if(/:has\(.*\[hidden/u.test(t.slice(0,Math.max(0,last))))out.push(t)}
 }
 return out;
};
test('to show or hide something costs nothing elsewhere: no style reaches from what is hidden to others',()=>{
 for(const f of shipped.styles)assert.deepEqual(reaches(text(f)),[],f);
 assert.equal(reaches('#a:has(#b:not([hidden])) #c{color:red}').length,1);assert.equal(reaches('.x,#a:has(+#b>i:not([hidden]))>.c:first-child{color:red}').length,1);
 assert.deepEqual(reaches('#a:has(#b:not([hidden]),.c>i:not([hidden])){--x:1}#b:not([hidden])+p{color:red}.p #a:has([hidden]){--x:1}'),[]);
});
// How far away one stands takes lines from a card. What it needs is measured with all of them: a card measured from afar
// would be too low, and the next one would stand on it once one comes closer.
test('a card is measured at full size, whatever the distance hides or shortens',()=>{
 const rules=[...text('workspace.css').replace(/\/\*[\s\S]*?\*\//gu,'').matchAll(/([^{}]+)\{([^{}]*)\}/gu)].flatMap(([,at,says])=>{
  const one=[];let depth=0,s='';for(const c of at){depth+=c==='('?1:c===')'?-1:0;if(c===','&&!depth){one.push(s);s=''}else s+=c}one.push(s);
  return one.map(sel=>({sel:sel.trim(),ends:sel.trim().match(/(?::is\([^()]*\)|[^\s()]*(?:\([^()]*\))?[^\s()]*)$/u)[0].replace(/:not\([^()]*\)/gu,'').match(/\.?[\w]+/gu)?.filter(n=>n!=='is')||[],sets:says.split(';').map(x=>x.split(':')[0].trim())}));
 });
 const lines=/^(?:display|-webkit-line-clamp|line-height|padding)/u,far=rules.filter(r=>/^\.(?:far|tiny|least) /u.test(r.sel)&&!r.sel.includes('::')),whole=rules.filter(r=>r.sel.includes('#canvasWorld .measured'));
 let seen=0;for(const r of far)for(const k of r.sets.filter(k=>lines.test(k)))for(const n of r.ends){seen++;assert.ok(whole.some(w=>w.ends.includes(n)&&w.sets.some(s=>k.startsWith(s))),r.sel+' keeps its '+k+' while it is measured')}
 assert.ok(seen>9,'found '+seen);
 const clamp=sel=>rules.find(r=>r.sel===sel&&r.sets.includes('-webkit-line-clamp')),of=sel=>text('workspace.css').split(sel+'{')[1].match(/-webkit-line-clamp:(\d)/u)[1];
 assert.ok(clamp('.cardName')&&clamp('#canvasWorld .measured .cardName'));assert.equal(of('\n.cardName'),of('.measured .cardName'));
});
test('the count sees each kind of thing a file can have of its own, and nothing that is shared',()=>{
 const css=(t,...what)=>assert.deepEqual(Object.keys(own('a.css',t)),what,t),js=(t,...what)=>assert.deepEqual(Object.keys(own('a.js',t)),what,t);
 css('.a{color:#fff}','colours');css('.a{background:rgb(0 0 0)}','colours');css('#fade .b{color:var(--ink)}');css('.a:is(#add){color:var(--ink)}');
 css('.a{border-radius:7px}','corners');css('.a{border-top-left-radius:0 7px}','corners');css('.a{border-radius:50%}');css('.a{border-radius:var(--corner)}');css('.a{border-radius:0}');
 css('.a{box-shadow:0 1px 3px var(--ink)}','shadows');css('.a{box-shadow:0 0 0 1px var(--rule),0 2px 9px var(--ink)}','shadows');css('.a{box-shadow:0 0 0 2px var(--accent)}');css('.a{box-shadow:inset 0 2px var(--accent),var(--at-rest)}');css('.a{box-shadow:none}');
 css('.a{transition:opacity var(--pace) ease-out}','curves');css('.a{transition:opacity 120ms var(--curve)}','times');css('.a{animation:in .3s var(--curve)}','times');css('.a{transition:opacity var(--pace-open)}');
 css('.a{z-index:12}','layers');css('.a{z-index:2}');css('.a{z-index:var(--layer-bar)}');css('@media(max-width:700px){}','widths');css('@media(max-width:760px){}');
 css('.a{font-size:13px}','sizes');css('.a{font:600 13px/1.4 var(--serif)}','sizes');css('.a{font:600 var(--text)/1.4 var(--serif)}');css('/* .a{color:#fff} */');
 js("n.style.color='#fff'",'colours');js("n.animate(a,b)",'moves');js("n.animate?.(a,b)",'moves');js("matchMedia('(prefers-reduced-motion:reduce)')",'moves');js("n.style.zIndex=4",'layers');js("if(innerWidth<700)go()",'widths');js("n.style.fontSize=a",'sizes');
 js("if(e.key==='Escape')go()",'escapes');js("addEventListener('pointermove',f)",'drags');js("// 'Escape'\n");
});
