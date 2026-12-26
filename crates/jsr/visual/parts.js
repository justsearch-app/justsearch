'use strict';
// The sample page itself (parts.cjs puts it together). First what has to be there before the window's own scripts.
const ask4=new URLSearchParams(location.search),SENT=[];
window.ipc={postMessage:text=>{const m=JSON.parse(text);SENT.push(m);window.answered?.(m)}};
if(ask4.has('calm')){
 const asked=window.matchMedia.bind(window);
 window.matchMedia=q=>/reduced-motion/u.test(q)?{matches:true,addEventListener(){},removeEventListener(){}}:asked(q);
 document.getElementById('calm').media='all';
}
for(const c of ['dark','light','larger'])document.documentElement.classList.toggle(c,ask4.has(c));
//---- after the window
{
const show=ask4.get('show'),looks={appearance:ask4.has('dark')?'dark':ask4.has('light')?'light':'system',larger:ask4.has('larger'),previews:true};
const PLACE='/home/you/Documents',file=(name,more={})=>({name,full:PLACE+'/'+(more.in||'Letters')+'/'+name,parent:PLACE+'/'+(more.in||'Letters'),identity:'i-'+name+(more.in||''),version:'v',opens:true});
const found=(name,kind,line,more={})=>({ticket:'t-'+name+(more.in||''),ranks:{},lines:line?[{line:3,text:line,matchedByte:0}]:[],sources:[],found_by:line?'words':'name',kind,changed:'2025-03-02T10:00:00Z',file:file(name,more),...more.row});
const lost=(outcome,recognition={waiting:0,failed:0})=>({opening:{outcome,recognition,text:null}});
// One result for each thing a row can say, and one card for each thing a card can be.
const RESULTS=[
 found('Rent 2025.docx','docx','The rent is due on the first of each month.'),found('Rent.eml','mail','Your rent for March',{row:{title:'Your rent for March'}}),
 found('Plan.pdf','pdf','Rent, water and heating',{in:'Letters/North'}),found('Plan.pdf','pdf','Rent, water and heating',{in:'Letters/South'}),
 found('Rent locked.pdf','pdf','',{row:lost(passwordOutcome)}),found('Rent waiting.pdf','pdf','',{row:lost('waiting')}),
 found('Rent harmed.pdf','pdf','',{row:lost('failed to open')}),found('Rent far away.pdf','pdf','',{row:lost('not on this machine')}),
 found('Rent a very long name that says at its very end what it is, signed copy.txt','text','Rent of the flat above'),found('rent-program.exe','unread-kind',''),
];
const HEAD={head:'To whom it may concern',says:'The rent is paid until the end of the year. Nothing is owed.'};
const card=(n,name,type,x,y,more={})=>({handle:'s:'+n,...file(name,more),canOpen:true,type,state:'same',space:1,spot:{x,y,w:300,h:236},view:null,about:HEAD,...more});
const CARDS=[
 card(1,'Rent 2025.docx','docx',0,0),card(2,'Accounts.xlsx','xlsx',340,0,{about:{rows:[['Month','Rent','Water'],['Jan','700','31'],['Feb','700','29']]}}),
 card(3,'Changed.txt','text',680,0,{state:'changed'}),card(4,'Rent.eml','mail',1020,0,{about:{head:'Your rent for March',says:'Dear all, the rent for March has arrived.'}}),
 card(5,'Plan.txt','text',0,300,{in:'Letters/North'}),card(6,'Plan.txt','text',340,300,{in:'Letters/South'}),
 card(7,'Waiting.txt','text',680,300,{state:'waiting'}),card(8,'Gone.txt','text',1020,300,{state:'gone'}),card(9,'Away.txt','text',0,600,{state:'away'}),
 card(10,'','text',340,600,{state:'left-out',name:null}),card(11,'rent-program.exe','unread-kind',680,600,{canOpen:false,about:null}),
 card(12,'Rent 2025.docx','docx',1020,600,{excerpt:true,identity:'i-Rent 2025.docxLetters',passage:{words:'Nothing is owed.',before:'',after:'',page:1},spot:{x:1020,y:600,w:300,h:120}}),
];
function wake(files=[]){
 window.letter({kind:'session',after:0,resumed:false});
 window.letter({kind:'state',scope:'s',revision:'1',folders:[{folder:0,name:PLACE,look:'complete',omitted:[]}],look:looks,index:{found:'ok',commit:3,number:1},files:{listed:9,waiting:{reading:0,recognition:0}},work:'on',last:{reason:'done'},busy:false,pending:false,global:[]});
 window.letter({kind:'spaces',current:1,trouble:null,files,spaces:[{id:1,name:'Home'},{id:2,name:'Taxes'}],undo:true,
  groups:files.length?[{id:'g:1',space:1,name:'North and South',cards:['s:5','s:6']}]:[],links:files.length?[{id:'l:1',space:1,from:'s:1',to:'s:2',word:'paid from'}]:[]});
}
if(show){
 let last=0;
 window.answered=m=>{
  if(m.kind==='search'&&m.job.question&&!m.job.from)setTimeout(()=>{if(m.job.id!==list.id||last===list.id)return;last=list.id;window.letter({kind:'answer',id:list.id,data:{hits:RESULTS,from:0,at:'a',next:RESULTS.length,more:false,total:RESULTS.length,locations:RESULTS.length,names_searched:true,content:{mode:'words'}}});showAll()},30);
 };
 wake(show==='results'?[]:CARDS);if(show==='settings')showPanel();if(show==='results'){input.value='rent';ask(false,0)}
}else{
 wake();
 const page=make('div','samples'),part=(name,...what)=>{const s=make('section');s.append(make('h2','',name),...what);page.append(s);return s};
 const row=(...what)=>{const r=make('div','sampleRow');for(const [said,...n] of what){const c=make('div','sampleOne');c.append(...n,make('small','',said));r.append(c)}return r};
 const as=(n,...cls)=>{n.classList.add(...cls);return n};
 const style=make('style','',`
  .samples{position:fixed;inset:0;z-index:1000;overflow:auto;background:var(--desk);padding:26px 30px 60px;font-size:var(--text)}
  .samples section{margin:34px 0 0}.samples h1{font:500 var(--text-head)/1.2 var(--serif);margin:0 0 12px}.samples h2{font-size:var(--text-read);margin:0 0 12px}
  .sampleRow{display:flex;flex-wrap:wrap;gap:18px 26px;align-items:flex-start;margin:0 0 14px}.sampleOne{display:flex;flex-direction:column;gap:8px;align-items:flex-start;max-width:100%}.samples small{color:var(--sub);font-size:var(--text-small)}
  .samples .stood{position:static!important;transform:none!important;margin:0}.swatch{width:92px;height:44px;border-radius:var(--corner);box-shadow:0 0 0 1px var(--rule)}.solid{width:120px;height:64px;background:var(--paper)}
  .samples iframe{width:100%;border:0;border-radius:var(--corner-float);box-shadow:var(--floating)}.samples table{border-collapse:collapse}.samples td,.samples th{text-align:start;padding:5px 22px 5px 0;border-top:1px solid var(--rule);font-size:var(--text-note);vertical-align:top}`);
 document.head.append(style);
 // ---- the switches: the address says them, so a picture can be taken of each
 const link=(words,change)=>{const q=new URLSearchParams(ask4);change(q);return button(words,()=>{location.search=q.toString().replace(/=(?=&|$)/gu,'')})};
 const flip=(words,key,not)=>{const b=link(words,q=>{if(q.has(key))q.delete(key);else{q.set(key,'');if(not)q.delete(not)}});b.setAttribute('aria-pressed',String(ask4.has(key)));if(ask4.has(key))b.classList.add('primary');return b};
 const top=make('div','bar');top.append(flip('Light','light','dark'),flip('Dark','dark','light'),flip('Larger text','larger'),flip('Less movement','calm'));page.append(make('h1','','The shared parts'),top);
 // ---- values: read from the file, so a new one is here at once
 const plain=VALUES.replace(/\/\*[\s\S]*?\*\//gu,''),names=[...new Set([...plain.matchAll(/(?<=[{;\s])--([a-z-]+)(?=:)/gu)].map(m=>m[1]))].filter(n=>!['light','dark'].includes(n));
 const kind=n=>/^text/u.test(n)?'text':/^corner/u.test(n)?'corner':['edge','at-rest','floating','over-all'].includes(n)?'shadow':/^layer/u.test(n)?'layer':/^(pace|curve)/u.test(n)?'pace':['serif','mono','gutter','sign'].includes(n)?'other':'colour';
 const of=k=>names.filter(n=>kind(n)===k),box=(cls,css)=>{const b=make('div',cls);b.style.cssText=css;return b},value=n=>getComputedStyle(document.documentElement).getPropertyValue('--'+n).trim();
 part('Colours',row(...of('colour').map(n=>[n,box('swatch','background:var(--'+n+')')])));
 part('Text',...of('text').map(n=>{const p=make('p','',n+' '+value(n)+'  The rent is paid until the end of the year');p.style.cssText='margin:0 0 8px;font-size:var(--'+n+')'+(/name|head|read/u.test(n)?';font-family:var(--serif)':'');return p}));
 part('Corners and shadows',row(...of('corner').map(n=>[n,box('solid','border-radius:var(--'+n+');box-shadow:0 0 0 1px var(--rule)')]),...of('shadow').map(n=>[n,box('solid','border-radius:var(--corner-float);box-shadow:var(--'+n+')')])));
 part('Layers and paces',make('p','',[...of('layer'),...of('pace')].map(n=>n+' '+value(n)).join('   ')));
 // ---- buttons and signs, in every state at once
 const stands=(f,off=true)=>[['at rest',f()],['pointed at',as(f(),'isPointed')],['keyboard',as(f(),'isFocused')],...(off?[['not now',Object.assign(f(),{disabled:true})]]:[])];
 part('Button',row(...stands(()=>button('Show folder',()=>{}))),row(...stands(()=>button('Save',()=>{},'primary'))));
 part('Sign',row(...stands(()=>sign('pin','Keep in the Space','',()=>{}))),row(...Object.keys(iconPath).map(k=>[k,sign(k,k,'',()=>{})])));
 // ---- what opens: a copy of the real one stands on the page
 const stood=q=>{const n=document.querySelector(q),c=n.cloneNode(true);c.removeAttribute('id');for(const i of c.querySelectorAll('[id]'))i.removeAttribute('id');c.classList.add('stood');c.hidden=false;
  // What the styles say to its id is said to the copy.
  const now=getComputedStyle(n);for(const k of ['background','color','padding','border-radius','box-shadow','font-size','max-width','width','display','gap','align-items'])c.style.setProperty(k,now.getPropertyValue(k));if(n.id)Object.assign(c.style,{width:'max-content',maxWidth:'none',whiteSpace:'nowrap'});return c};
 const nothing=()=>{},menu=(items,more)=>{Menu.open({x:10,y:10},items,more);const c=stood('.spaceMenu');Menu.close(false);c.querySelectorAll('button')[1]?.classList.add('isPointed');return c};
 // A few pieces beside their button.
 const aside=()=>{const at=button('Set up',nothing);document.body.append(at);Popup.open(at,'Open JustSearch from anywhere',[make('p','','In the keyboard settings, add a shortcut with this command:'),button('Copy',nothing,'act')]);const c=stood('.popup');Popup.close(false);at.remove();return c};
 part('What opens beside its button',aside());
 const all={open:nothing,original:nothing,folder:nothing,path:nothing},KEYS=['open','original','folder','compare','against','stop','takeOut'];
 part('Menu, and what can be done with an item; the second row is pointed at',row(
  ['a result',menu(Item.actions({...all,keep:nothing,properties:nothing,compare:nothing},{keys:KEYS}),{name:'Rent 2025.docx',place:PLACE+'/Letters'})],
  ['a mail of a mailbox',menu(Item.actions({open:nothing,keep:nothing,subject:nothing,path:nothing,compare:nothing},{keys:KEYS}))],
  ['while another is chosen',menu(Item.actions({...all,takeOut:nothing,against:nothing},{other:'Rent 2024.docx',keys:KEYS}))],
  ['a card',menu(Item.actions({...all,takeOut:nothing,move:[['Taxes',nothing]],properties:nothing,compare:nothing},{keys:['open','takeOut']}))],
  ['a passage',menu(Item.actions({...all,takeOut:nothing,quote:nothing},{passage:true}))],
  ['one of several',menu([['Home',nothing,{on:true}],['Taxes',nothing],null,['New Space',nothing]])]));
 tell('Path copied');const news=stood('#message');$('message').hidden=true;
 const offer=(...a)=>{Notice.offer(...a);const c=stood('#spaceUndo');Notice.close();return c};
 $('work').hidden=false;
 part('News, an offer, a question',row(['news',news],['an offer',offer('Taken out',[['Undo',nothing]])],['a question',offer('Suggested groups',[['Put everything back',nothing],['Use these',nothing]],{ms:0})]));
 $('tip').textContent='Take out of the Space';$('tip').hidden=false;const tip=stood('#tip');$('tip').hidden=true;
 part('Tip, a field for a name',row(['tip',tip],['a name',nameField({value:'Taxes',name:'Name of this Space',cls:'spaceName',done:nothing})]));
 // ---- rows of a form
 const width=(n,w=340)=>{const b=make('div');b.style.cssText='width:'+w+'px;max-width:100%;padding:10px 20px;border-radius:var(--corner-sheet);background:var(--paper)';b.append(...[n].flat());return b},some=band('Download');some.set(.4);
 const more=opens('Languages…','sample',()=>make('p','','What it holds.'));more.className='act quiet';more.show(true);
 part('Rows: a switch, what helps beside its words, a question, how far something is, what opens under its button',row(
  ['switches',width([switchRow('Read new files',{on:true}),switchRow('Read faster',{say:'Other programs get slower'}),Object.assign(switchRow('Not now'),{})])],
  ['rows',width([formRow('Uni',{say:'Can’t be reached',acts:[button('Check again',nothing,'act')]}),formRow('Codex',{say:'Not connected.',acts:[button('Connect',nothing,'act offered')]})])],
  ['a question, and one that is offered',width([askFirst('Every file is read again from the start.',['Cancel',nothing],['Read everything again',nothing]),make('p'),askFirst('Up to 5 MB.',['Cancel',nothing],['Download now',nothing],{primary:true})])],
  ['how far, and what opens',width([some,more,more.box])]));
 // ---- the item: its words, then itself in both places
 const table=make('table'),line=(...t)=>{const r=make('tr');r.append(...t.map(x=>make('td','',x)));table.append(r)};for(const [k,[few,more]] of Object.entries(Item.STATES))line(k,few,more);
 part('What became of an item',table);
 const live=(what,high)=>{const f=make('iframe'),q=new URLSearchParams(ask4);q.set('show',what);f.src=location.pathname+'?'+q;f.title=what;f.style.height=high+'px';return f};
 part('An item as a result',live('results',1800));part('An item as a card, a passage; a group and a link',live('space',980));part('The settings',live('settings',1500));
 // ---- movement: a thing travels, aims anew on the way
 const way=make('div','bar'),thing=box('solid','border-radius:var(--corner-sheet);box-shadow:var(--at-rest);width:120px'),body=new Move.Body({x:0},at=>{thing.style.transform='translateX('+at.x+'px)'});let far=false;
 way.append(button('Go, also on the way',()=>{far=!far;body.go({x:far?Math.min(700,innerWidth-260):0})}));part('Movement',way,thing);
 document.body.append(page);
}
}
