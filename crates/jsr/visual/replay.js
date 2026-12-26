/* Development-only engine fixture; the application scripts and assets are real.
   This file is never embedded in or reachable from production Letter. */
(async () => {
 'use strict';
 const send=message=>window.webkit.messageHandlers.audit.postMessage(JSON.stringify(message));
 const el=s=>document.querySelector(s), all=s=>[...document.querySelectorAll(s)];
 const frame=()=>new Promise(r=>requestAnimationFrame(r));
 const frames=async()=>{await frame();await frame()};
 const wait=async(f,name)=>{
   for(let i=0;i<180;i++){const value=f();if(value)return value;await frame()}
   throw new Error('Did not see '+name);
 };
 const askHost=(kind,data)=>new Promise(resolve=>{window.auditResume=resolve;send({kind,...data})});
 const shot=async(name)=>{await frames();await askHost('shot',{name})};
 const type=v=>{
   const field=el('.search input');field.focus();field.value=v;
   field.dispatchEvent(new Event('input',{bubbles:true}));
 };
 const key=(value,mods={})=>document.activeElement.dispatchEvent(new KeyboardEvent('keydown',{
   key:value,bubbles:true,cancelable:true,...mods
 }));
 const record=(name,pass,detail)=>send({kind:'case',name,pass:!!pass,detail});
 const bounds=x=>{const r=x.getBoundingClientRect();return [r.x,r.y,r.width,r.height].map(n=>Math.round(n*10)/10)};
 const visual=x=>!!x&&x.getBoundingClientRect().width>0&&getComputedStyle(x).visibility!=='hidden'&&getComputedStyle(x).display!=='none';
 const rgba='iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFgAI/ScLttAAAAABJRU5ErkJggg==';
 const state=(overrides={})=>({kind:'state',scope:'A',chosen:true,work:'on',pace:'gentle',
  busy:false,pending:false,global:[],folders:[{name:'/documents',path:'/documents',look:'complete',omitted:[]}],
  revision:'settings-1',displayRevision:'display-1',index:{found:'ok',commit:71,last_commit:'fixture'},
  files:{listed:8,findable_by_words:8},look:{appearance:'light',larger:false,previews:true},...overrides});
 const pdf=(ticket,where,value)=>{
   const name='North gate.pdf',title=name,kind='pdf',clue='latch assembly renewed at the north entrance';
   const file={name,parent:'/documents/Office/'+where,full:'/documents/Office/'+where+'/'+name,identity:ticket,version:'1'};
   return {file,ticket,title,kind,found_by:'words',lines:[{line:2,sourceJump:'row',matchedByte:0,text:clue+' '+value}],
    sources:[{line:2,page:2,jump:'row'}]};
 };
 const text={file:{name:'Signed revision.txt',parent:'/documents/Events',full:'/documents/Events/Signed revision.txt',
  identity:'Willow',version:'1'},ticket:'willow',title:'Signed revision.txt',kind:'text',found_by:'words',
  lines:[{line:1,matchedByte:0,text:'Willow festival signed revision. Gates open at seven.'}]};
 const a=pdf('signed','Accounts','47.00'),b=pdf('estimate','Estimates','74.00');
 const transmit=(job,hits)=>window.letter({kind:'answer',id:job.id,data:{hits,total:hits.length,from:0,next:0,
  more:false,withheld:false,names_searched:true,limited:false,locations:hits.length,content:{mode:'words'}}});
 const messages=window.auditRequests;
 const request=q=>wait(()=>messages.findLast(x=>x.kind==='search'&&x.job.question===q)?.job,'search '+q);
 const readJob=ticket=>wait(()=>messages.findLast(x=>x.kind==='read'&&x.job.ticket===ticket)?.job,'read '+ticket);
 const receive=(job,v)=>window.letter({kind:'reading',id:job.id,ticket:job.ticket,body:{
   from:1,to:4,total:4,seen:true,text:'North gate\n'+v+'\nChecked against the source\nEnd\n'
 }});
 const opts=()=>all('#commands button').map(n=>n.textContent);
 const titleMotion=n=>getComputedStyle(n).animationName!=='none'&&getComputedStyle(n).animationDuration!=='0s';
 try {
   await frames();
   const reduced=matchMedia('(prefers-reduced-motion: reduce)').matches;
   record('Private WebKit motion preference matches the requested mode',reduced===window.expectReduced,{reduced});
   window.letter(state());
   await document.fonts.ready;
   type('latch assembly');
   const old=await request('latch assembly');
   transmit(old,[a,b]);
   await frames();
   const side=el('#results .row .middle');
   const [searchEdge,,,searchHeight]=bounds(el('.search'));
   const before=bounds(side);
   await shot('01-text-led');
   // A stale small response must neither request nor paint document thumbnails.
   const oldPreview=messages.findLast(x=>x.kind==='preview');
   if(oldPreview)window.letter({kind:'preview',id:oldPreview.id,ticket:'signed',page:2,large:false,image:{png:rgba}});
   await frames();
   const after=bounds(side), marks=all('#results .row .lead mark');
   record('Rows keep their text geometry, highlight both hits, and never request page thumbnails',
     JSON.stringify(before)===JSON.stringify(after)&&!el('.paper img')&&marks.length>=2&&
     marks.every(n=>getComputedStyle(n).backgroundColor!=='rgba(0, 0, 0, 0)')&&
     !messages.some(m=>m.kind==='preview'&&m.jobs.some(j=>!j.large)),{before,after,marks:marks.length});
   el('#results .row').click();
   const preview=await wait(()=>messages.findLast(x=>x.kind==='preview'&&x.jobs?.some(j=>j.ticket==='signed'&&j.large)),'rendered cited page');
   const currentPage=preview.jobs[0];
   window.letter({kind:'preview',id:preview.id,...currentPage,image:{png:rgba}});
   await frames();
   record('Wide PDF result keeps the list on the left, defaults to its cited page, and has an explicit text view',
     currentPage.page===2&&visual(el('.paperFrame img'))&&visual(el('#results .row'))&&
     bounds(el('#viewer'))[0]>=bounds(el('#results'))[0]+bounds(el('#results'))[2]-2&&
     el('.pageQuote').textContent.includes('exact position not recorded')&&!!el('.artMode button[aria-pressed="false"]'),
     {page:currentPage.page,left:bounds(el('#results')),right:bounds(el('#viewer'))});
   await shot('02-split-page');
   const originalSize=[innerWidth,innerHeight],focusBefore=document.activeElement;
   await askHost('resize',{size:[420,360]});await wait(()=>innerWidth===420&&el('#viewer').parentElement===el('#results'),'narrow reader reflow');await frames();
   const detail={before:focusBefore.tagName+'.'+focusBefore.className,narrow:document.activeElement.tagName+'.'+document.activeElement.className,narrowParent:el('#viewer').parentElement.id};
   const sameReader=el('#viewer').parentElement===el('#results')&&document.activeElement===focusBefore;
   await askHost('resize',{size:originalSize});await wait(()=>innerWidth===originalSize[0]&&el('#viewer').parentElement===el('#work'),'wide reader reflow');await frames();
   record('Resizing an open reading preserves its source, PDF and keyboard focus in both directions',
     sameReader&&document.activeElement===focusBefore&&visual(el('.paperFrame img'))&&el('#viewer .path').textContent===a.file.full,{sameReader,...detail,wide:document.activeElement.tagName+'.'+document.activeElement.className,source:el('#viewer .path').textContent});
   key('Escape');await frames();
   type('willow');
   const newer=await request('willow');
   const pending=el('#results'),shown=pending.textContent.includes('latch');
   const existing=el('#results .row');
   const hit=existing?.getBoundingClientRect();
   const pointsAtOld=hit?!!document.elementFromPoint(hit.x+80,hit.y+22)?.closest('.row'):false;
   record('Previous results stay visible and plainly labelled but are not interactive',
     shown&&pending.inert&&pending.getAttribute('aria-busy')==='true'&&!pointsAtOld&&el('#explain').textContent.includes('Previous results')&&
     !el('.search input').hasAttribute('aria-activedescendant')&&opts().length===0,
     {shown,locked:pending.inert,pointsAtOld,meta:el('#count').textContent+' '+el('#explain').textContent,actions:opts()});
   await shot('03-edited-wait');
   const start=messages.length;
   key('Enter',{ctrlKey:true});key('Enter');key('h',{ctrlKey:true});
   const staleControl=existing?.querySelector('button.flag');
   staleControl?.click();
   transmit(old,[b]);await frames();
   const unexpected=messages.slice(start).filter(x=>['read','hold','open'].includes(x.kind));
   record('Keys, a stale row control, and an out-of-order answer cannot activate the old file',
     !unexpected.length&&!pending.textContent.includes('Willow')&&!el('.search input').hasAttribute('aria-activedescendant'),
     {requests:unexpected.map(x=>x.kind),active:el('.search input').getAttribute('aria-activedescendant')});
   transmit(newer,[text]);await frames();
   record('New results replace the previous surface and restore only the new active choice',
     !pending.inert&&pending.textContent.includes('Willow festival')&&!pending.textContent.includes('latch')&&
     el('.search input').getAttribute('aria-activedescendant')===el('#results .row').id,
     {count:el('#count').textContent,selected:el('#results .row').getAttribute('aria-selected')});
   await shot('04-latest-result');
   const stable=all('#commands button').at(-1);
   stable.focus();pending.dispatchEvent(new Event('scroll'));await frames();
   record('A list repaint does not lose keyboard focus from the same action',
     stable.isConnected&&document.activeElement===stable,{active:document.activeElement.textContent?.slice(0,40)});
   const field=el('.search input');field.focus();
   const composeStart=messages.length;
   field.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));
   field.value='榑';
   field.dispatchEvent(new InputEvent('input',{bubbles:true,isComposing:true,data:'榑'}));
   key('Enter',{ctrlKey:true});
   const composeRequests=messages.slice(composeStart).filter(x=>['read','hold','open','search'].includes(x.kind));
   record('Uncommitted composition cannot open or search an old or partial clue',
     pending.inert&&!composeRequests.length,{locked:pending.inert,requests:composeRequests.map(x=>x.kind)});
   field.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}));
   await request('榑');
   type('not yet');await request('not yet');
   window.letter(state({scope:'B',revision:'settings-2'}));await frames();
   record('A scope change immediately removes all previously painted content',
     !pending.textContent.includes('Willow')&&!el('#location').title.includes('Signed revision'),{text:pending.textContent.slice(0,100),footer:el('#location').title});

   type('latch');const pair=await request('latch');transmit(pair,[a,b]);await frames();
   key('h',{ctrlKey:true});const pin=messages.findLast(m=>m.kind==='hold');window.letter({kind:'held',ticket:pin.ticket});key('ArrowDown');key('Enter',{shiftKey:true});
   receive(await readJob('signed'),'Latch assembly signed 47.00');
   receive(await readJob('estimate'),'Latch assembly estimate 74.00');
   await frames();
   const next=el('#viewer button[title="Next difference"]');
   next?.click();await frames();
   const cued=all('#viewer .atDifference');
   record('The active difference points to the exact two corresponding lines',
     cued.length===2&&cued.some(n=>n.textContent.includes('47.00'))&&cued.some(n=>n.textContent.includes('74.00')),
     {indicated:cued.map(n=>n.textContent),reason:el('.moves').textContent});
   const outlined=cued.every(n=>(getComputedStyle(n,'::after').animationName!=='none')!==reduced);
   record('The animated cue is decoration only, with no animation in reduced-motion mode',
     cued.length===2&&outlined,{reduced,animated:cued.map(n=>getComputedStyle(n,'::after').animationName)});
   const heights=all('#viewer .focusLine').map(n=>bounds(n)[1]);
   record('Wide comparison lands the two citations on the same row',heights.length===2&&Math.abs(heights[0]-heights[1])<=2,{heights});
   const sources=all('.partTitle .sourceLabel');
   const paths=all('.partTitle .path').map(n=>n.textContent);
   record('Two same-name documents lead with distinct sources and retain each full path',
     sources.length===2&&sources.every(visual)&&sources.map(n=>n.textContent).join('|')==='Accounts|Estimates'&&
     paths[0]===a.file.full&&paths[1]===b.file.full,{sources:sources.map(n=>n.textContent),paths});
   const [readerEdge,,,readerHeight]=bounds(el('.search'));
   const sheetHeight=bounds(el('#viewer .sheet'))[3];
   const sheetStart=bounds(el('#viewer .sheet'))[1];
   record('The reader keeps the clue in place horizontally and gives the page room to lead',
    Math.abs(readerEdge-searchEdge)<=.5&&readerHeight<searchHeight-8&&sheetHeight>466&&sheetStart<245,
    {searchEdge,readerEdge,searchHeight,readerHeight,sheetHeight,sheetStart});
   await shot('05-compare');
   key('Escape');await frames();
   record('Return keeps the query, focus and selected alternate',el('.search input').value==='latch'&&
     document.activeElement===el('.search input')&&el('#results .row[aria-selected="true"]').textContent.includes('74.00'),
     {active:el('.search input').getAttribute('aria-activedescendant')});

   // An insertion is not a two-sided change. Mark the matching position
   // without giving its unchanged text the same indication as the addition.
   key('Enter',{shiftKey:true});
   const original=await readJob('signed'),changed=await readJob('estimate');
   const body=text=>({from:1,to:text.split('\n').length-1,total:text.split('\n').length-1,seen:true,text});
   window.letter({kind:'reading',id:original.id,ticket:original.ticket,body:body('Title\nSame signed line\nEnd\n')});
   window.letter({kind:'reading',id:changed.id,ticket:changed.ticket,body:body('Title\nAn added note\nSame signed line\nEnd\n')});
   await frames();
   el('#viewer button[title="Next difference"]')?.click();await frames();
   const paired=all('#viewer .atDifference');
   const neutral=paired.find(n=>!n.classList.contains('changed'));
   const added=paired.find(n=>n.classList.contains('changed'));
   const css=n=>!!n&&getComputedStyle(n).backgroundColor;
   record('An insertion never paints the unchanged other line as changed',
     neutral?.textContent==='Same signed line'&&added?.textContent==='An added note'&&css(neutral)!==css(added)&&
     getComputedStyle(neutral,'::after').borderTopStyle==='dashed',
     {same:neutral?.textContent,addition:added?.textContent,colors:paired.map(css)});
   await shot('08-single-side');
   key('Escape');await frames();
   await askHost('resize',{size:[420,360]});
   await wait(()=>innerWidth===420,'compact viewport');
   window.letter(state({scope:'B',revision:'settings-2',look:{appearance:'dark',previews:true,larger:true}}));
   await frames();
   const snippets=all('#results .lead').filter(visual),content=el('#results').getBoundingClientRect();
   const fitted=snippets.every(n=>n.getBoundingClientRect().right<=content.right+1);
   record('At compact width both amounts remain in their matching sentences, on a separate line from page metadata',
     snippets.length===2&&fitted&&snippets[0].textContent.endsWith('47.00')&&snippets[1].textContent.endsWith('74.00')&&
     all('#results .rowMeta').every(n=>visual(n)&&n.textContent.includes('Page 2')),
     {visible:snippets.map(n=>n.textContent),width:innerWidth,fitted});
   const chosen=el('#results .row[aria-selected=true]');chosen.click();await frames();
   const folded=el('#viewer'), cb=chosen.getBoundingClientRect(),fb=folded.getBoundingClientRect();
   record('A narrow reading is immediately below the chosen row and outside the listbox',
     Math.abs(cb.bottom-fb.top)<3&&!folded.closest('[role=listbox]')&&visual(el('#results .row')),
     {selected:bounds(chosen),reader:bounds(folded)});
   key('Escape');await frames();
   await shot('06-compact-dark');
   key('Enter',{shiftKey:true});
   const left=await readJob('signed'),right=await readJob('estimate');
   receive(left,'Latch assembly signed 47.00');receive(right,'Latch assembly estimate 74.00');
   await frames();
   const switches=all('.sideSwitch button');
   const compactSources=all('#viewer .sourceLabel');
   switches[0]?.click();await frames();
   const view=el('#viewer .part.active');
   record('Compact compare uses the two named switches, not a second row of repeated labels',
     switches.length===2&&switches.every(visual)&&switches[0].textContent.includes('Accounts')&&
     switches[1].textContent.includes('Estimates')&&compactSources.every(n=>!visual(n))&&
     view?.textContent.includes('47.00')&&view?.querySelector('.path').textContent===a.file.full,
     {switches:switches.map(n=>n.textContent),active:view?.querySelector('.path').textContent});
   record('A scope notice does not cover the current compact reading',
     el('#message').hidden,{notice:el('#message').textContent,hidden:el('#message').hidden});
   await shot('09-compact-reader');
   key('Escape');await frames();
   type('new question');const fresh=await request('new question');transmit(fresh,[text]);await frames();
   key('Enter',{shiftKey:true});await frames();
   el('.sideSwitch button').click();all('.moves button').find(n=>n.textContent==='Read one').click();await frames();
   record('A held file from an earlier search is labelled separately, never folded under another result',
     el('#results').hidden&&!el('#viewer').closest('#results')&&el('.moves').textContent.includes('earlier search')&&el('#viewer .path').textContent===a.file.full,
     {reader:el('#viewer .path').textContent,context:el('.moves').textContent});
   key('Escape');await frames();
   record('Back from an earlier held file restores the current result',el('#results .row[aria-selected=true]')?.textContent.includes('Signed revision'),{row:el('#results').textContent});
   key(',',{ctrlKey:true});await frames();
   const dialog=el('#panel');
   record('The settings entrance is bounded and respects reduced motion',
    dialog.open&&titleMotion(dialog)!==reduced&&(!titleMotion(dialog)||parseFloat(getComputedStyle(dialog).animationDuration)<=.18),
    {reduced,animation:getComputedStyle(dialog).animationName,duration:getComputedStyle(dialog).animationDuration});
   await shot('07-settings');
   // The native dialog owns Escape. A programmatic cancel is not a real-keyboard check;
   // these replay controls only inspect the open state and media preference above.
   send({kind:'done'});
 }catch(e){send({kind:'error',detail:e.stack||String(e)})}
})();
