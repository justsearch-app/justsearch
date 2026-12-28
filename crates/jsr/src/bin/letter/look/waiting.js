'use strict';
// What a person waits for, in one small pop-up. Four signs open it: the ring, what isn't read yet above the results, a file
// that isn't read yet, and a download. Each says when it is ready, and what can be done about it. How long things take comes
// from look/progress.js. Nothing here runs at load time but the listening. Owner: settings, start page, notices, help.
const Waiting=(()=>{
 // The open one: its sign, how to find that again when the list is drawn anew, and what it says now.
 let now=null;
 const wheel=(share,turns)=>{const n=make('i','wheel'+(turns&&share==null&&!Move.calm()?' turns':''));n.setAttribute('aria-hidden','true');n.style.setProperty('--share',String(share??0));return n};
 // Kind by kind, for the pop-up and the settings. Nothing is drawn anew that says the same.
 function drawRows(ul,rows){
  const said=JSON.stringify(rows);if(ul.said===said)return;ul.said=said;ul.hidden=!rows.length;
  ul.replaceChildren(...rows.map(r=>{const li=make('li',r.state==='later'||r.state==='lacks'?'later':'');li.append(r.state==='ready'?icon('tick'):wheel(r.share,r.now),make('span','',r.name),make('em','',r.words));return li}));
 }
 // says() gives {title, line, tip, rows, acts} or null once there is nothing left to say. acts: [key, words, what it does, how it looks].
 function open(at,says,find=()=>null){
  const said=says();if(!said)return;
  showTip(null);
  const line=make('p','waitLine'),rows=make('ul','waitRows'),acts=make('div','waitActs'),body=make('div','waits');line.id='waitLine';body.append(line,rows,acts);
  const pop=Popup.open(at,said.title,[body],{still:true,description:line.id,closed:at=>{at.setAttribute('aria-expanded','false');now=null}});
  // Pressed once more, its sign closed it.
  if(!pop)return;
  now={at,says,find,pop,line,rows,acts,drawn:'',keys:''};at.setAttribute('aria-expanded','true');fill(said);
 }
 // Only what is another is written: a press or the keyboard never loses its place while numbers run.
 function fill(said){
  const o=now,{title,line='',tip='',rows=[],acts=[]}=said,drawn=line+'\n'+tip,keys=JSON.stringify(acts.map(([key,words])=>[key,words]));
  o.pop.say(title);drawRows(o.rows,rows);
  if(o.drawn!==drawn){
   o.drawn=drawn;o.line.textContent=line;o.line.hidden=!line;explainOn(o.line,tip);if(tip)o.line.tabIndex=0;else o.line.removeAttribute('tabindex');
  }
  o.does=Object.fromEntries(acts.map(([key,,run])=>[key,run]));
  if(o.keys!==keys){
   const had=o.acts.contains(document.activeElement);o.keys=keys;
   o.acts.replaceChildren(...acts.map(([key,words,,cls='act'])=>button(words,()=>now?.does[key]?.(),cls)));
   if(had)o.pop.box.focus({preventScroll:true});
  }
  o.pop.place();
 }
 // After every state and every new list.
 function sync(){
  for(const n of results.querySelectorAll('.state[data-waits]'))dress(n);
  if(!now)return;
  const lives=n=>n?.isConnected&&!n.hidden;
  if(!lives(now.at)){const again=now.find();if(lives(again)){now.at=again;again.setAttribute('aria-expanded','true');now.pop.hang(again)}}
  const said=lives(now.at)&&now.says();
  if(said){fill(said);return}
  // Finished, read or stopped: its sign is gone, and what had the keyboard here gives it to the search.
  const {at,pop}=now,had=pop.box.contains(document.activeElement);Popup.close(false);if(had)(at!==$('ring')&&lives(at)?at:input).focus({preventScroll:true});
 }
 const act=(key,words,run,cls)=>[key,words,run,cls],offered='act offered',end='quiet end';
 const away=run=>()=>{Popup.close(false);run()};
 // Scans that nothing here can read: why, and the way there.
 const NO_READER={line:t('They need a download, or a text reader from your system.'),acts:[act('reader',t('Set up'),away(()=>showPanel('scans')),offered)]};
 const pause=on=>commitNow([{op:'work',state:on?'on':'paused'}]);
 const settings=(at='files')=>panel.open?[]:[act('settings',t('Settings'),away(()=>showPanel(at)),'act '+end)];
 // ---- The ring: everything that goes on or waits.
 const LOADS={scans:t('Download for scans'),meaning:t('Download for search by meaning'),pictures:t('Download for pictures'),recordings:t('Speech download')};
 const AFTER={scans:'recognition',meaning:'vectors',pictures:'looks',recordings:'listening'};
 const loading=d=>d.bytes==null?t('is being checked'):d.left!=null?Progress.words(d.left,true).within:modelShare(d.bytes,d.size);
 function rowsOf(data){
  const rows=data.rebuilding?[]:[...Progress.kinds(data)],d=data.download;if(!d)return rows;
  const kind=kindOfModel(d),at=rows.findIndex(r=>r.kind===AFTER[kind]);
  if(at>=0&&rows[at].state!=='ready')rows[at]={...rows[at],state:'later',words:t('after its download')};
  rows.splice(at<0?rows.length:at,0,{name:LOADS[kind],state:'timed',now:d.bytes==null,share:d.bytes==null?null:d.bytes/(d.size||1),words:loading(d)});
  return rows;
 }
 // Why there is no time yet, only where one is sure to come.
 const soon=(data,p)=>p.state==='running'&&!data.rebuilding&&data.ahead&&Progress.kinds(data).some(k=>k.open&&!k.time)?t('How long the rest takes shows in a few minutes.'):'';
 function whole(data,p){
  // Scans in a language that isn't here wait for its download, whatever the time says.
  const lacks=languageWaitWords(data,p.waiting.recognition||0);if(lacks)return lacks+'.';
  if(data.rebuilding)return t('Everything is read again. Until then the search finds what was read before.');
  const all=Progress.all(Progress.kinds(data));if(all&&!p.still)return t('Everything is read {within}.',{within:all.within});
  return soon(data,p)||(p.state==='waiting'&&data.chain==='reading'?t('Reading goes on in about a minute.'):'');
 }
 function circle(){
  const data=status;if(!ringShown(data))return null;
  const p=Progress.of(data),rows=rowsOf(data),need=needsOf(data),goes=closingDetail(data);
  if(p.state==='paused')return {title:t('Reading is paused'),line:t('New files can’t be found until it goes on.'),rows,acts:[act('on',t('Resume'),()=>pause(true),offered),...settings()]};
  if(need)return {title:need.words,line:need.tip,rows,acts:[act('need',need.act,away(()=>need.run()),offered),...need.act===t('Open settings')?[]:settings()]};
  if(p.unplugged){
   const all=Progress.all(Progress.kinds(data));
   return {title:t('Plug in to go on reading'),line:(all?t('After that it takes {time}.',{time:all.words})+' ':'')+t('You can search meanwhile.'),tip:goes,rows,acts:[act('battery',t('Go on with the battery'),()=>send({kind:'battery'}),offered),...settings()]};
  }
  if(readerMissing(data)&&!data.busy)return {title:readerWaitWords(data,p.waiting.recognition),...NO_READER,rows};
  const usable=data.index?.found==='ok'&&p.read>0,forgets=data.forgetting==='going'&&!data.busy;
  return {title:forgets?t('Forgetting what was read'):usable?t('You can search already'):t('Your files are being read'),line:forgets?t('What was read from files that are gone is being removed.'):whole(data,p),tip:goes,rows,
   // Pausing throws an unfinished reading of everything away: the settings ask first.
   acts:[...(data.busy||data.chain==='reading')&&!data.rebuilding&&!data.canContinueRebuild?[act('off',t('Pause'),()=>pause(false))]:[],...settings()]};
 }
 // Pointing at the ring: two lines at most.
 function tip(data){
  const p=Progress.of(data),need=needsOf(data);
  if(need)return need.tip&&need.tip.toLowerCase().startsWith(need.words.toLowerCase())?need.tip:need.words+(need.tip?'. '+need.tip:'');
  if(readerMissing(data)&&!data.busy)return readerWaitWords(data,p.waiting.recognition)+'\n'+t('You can search already');
  const load=data.download&&p.state==='finished'?LOADS[kindOfModel(data.download)]+', '+loading(data.download):'';
  const first=load||p.unplugged&&t('Plug in to go on reading')||whole(data,p).replace(/\.$/u,'')||ringName(data,p);
  return [first,p.read>0&&!data.rebuilding&&t('You can search already')].filter(Boolean).join('\n');
 }
 // ---- A search that nothing fits while something isn't read. It can ask again by itself, as long as the window is open.
 const wishes=[],GAP=60e3;
 const keyOf=q=>JSON.stringify([q.question,q.route,q.clues]);
 const asked=()=>({question:list.question.trim(),route:list.route,clues:deskClues.applied()});
 const wished=q=>wishes.find(w=>w.key===keyOf(q));
 function wish(q){if(!wished(q))wishes.push({...q,key:keyOf(q),stamp:list.stamp,lost:(list.data?.nowhere||[]).length,at:0,id:0})}
 const unwish=w=>{const i=wishes.indexOf(w);if(i>=0)wishes.splice(i,1)};
 // What a search misses by its kinds: the scans, or the files whose own turn it is; and when all of that is ready.
 const PROMISE=t('Once they are read, JustSearch tells you what it found, if this window stays open.');
 const whenRead=({files,pages})=>{
  const kinds=Progress.kinds(status).filter(k=>k.left&&(k.kind==='reading'&&files||k.kind==='recognition'&&pages));
  return Progress.of(status).still||kinds.length<Number(!!files)+Number(!!pages)?null:Progress.all(kinds);
 };
 // Said of it in the pop-up and on the page without results alike.
 function missed(gap){
  const q=asked(),w=wished(q),p=Progress.of(status),when=whenRead(gap);
  if(w)return {title:t('It will search again'),line:when?t('Once they are read, {within}, JustSearch tells you what it found, if this window stays open.',{within:when.within}):PROMISE,acts:[act('not',t('Don’t search again'),()=>{unwish(w);after()})]};
  const title=gap.files?t('It may be in a file not read yet'):t('It may be in a scan');
  if(gap.pages&&!gap.files&&readerMissing(status))return {title,...NO_READER};
  return {title,line:p.state==='paused'?t('They wait while reading is paused.'):p.unplugged?t('They wait until the computer is plugged in.'):when?t('They are ready {within}.',{within:when.within}):gap.page?'':soon(status,p),
   acts:[act('again',t('Search again when they are read'),()=>{wish(q);after()},offered)]};
 }
 // The pop-up is of the search it was opened for.
 function search(gap){const key=keyOf(asked());return ()=>keyOf(asked())===key?missed(gap):null}
 const after=()=>{explain();if(!list.rows.length&&list.data&&!list.waiting){missing();Layout.later()}};
 // Asked when something new was read, at most once a minute, one after the other, and beside the search in use.
 let out=null;
 function askAgain(data){
  const at=performance.now(),done=!data.busy&&!data.rebuilding&&!Progress.kinds(data).some(k=>k.kind==='listening'?k.open:['reading','recognition'].includes(k.kind)&&k.state!=='ready');
  // Found by the person meanwhile.
  if(list.data&&!list.waiting&&list.rows.length&&!list.rows[0].less&&!list.data.nowhere?.length){const w=wished(asked());if(w){unwish(w);after()}}
  if(out&&at-out.at<GAP)return;
  const w=wishes.find(w=>w.stamp!==stampOf(data)?done&&!w.failed||at-w.at>=GAP:done&&w.answered);if(!w)return;
  if(w.stamp===stampOf(data)){tellNone(w);return}
  out=w;Object.assign(w,{id:++request,at,was:w.stamp,stamp:stampOf(data),answered:false,failed:false});
  send({kind:'again',id:w.id,job:{id:w.id,question:w.question,route:w.route,clues:w.clues,scope:data.scope,stamp:w.stamp}});
 }
 function tellNone(w){unwish(w);after();Notice.offer(t('Everything is read. Nothing new fits “{words}”.',{words:w.question}),[[t('Close'),()=>{}]],{ms:0})}
 function answer(m){
  const w=out;if(!w||w.id!==m.id)return;out=null;if(!wishes.includes(w))return;
  // Not now: asked once more in a minute.
  if(m.error){w.stamp=w.was;w.failed=true;return}
  w.answered=true;
  // More of its words are held now than when it was asked, or all of them.
  if(!m.found||m.lost&&m.lost>=w.lost)return;
  unwish(w);after();
  Notice.offer(t('“{words}” was found in {name}',{words:w.question,name:m.name}),[[t('Show'),()=>show(w)],[t('Close'),()=>{}]],{ms:0});
  announce(t('“{words}” was found in {name}',{words:w.question,name:m.name}),'again');
 }
 function show(w){
  if(panel.open)closePanel();if(Guide.here())return Guide.leave(w.question);
  input.value=w.question;list.route=w.route;deskClues.restore(w.clues);input.focus({preventScroll:true});askNow();
 }
 // The sign for it, with the words of what isn't read.
 function gap(words,what){
  const b=button(words,()=>open(b,search(what)),'waitSign');b.setAttribute('aria-haspopup','dialog');b.setAttribute('aria-expanded','false');return b;
 }
 // The page without results: its line, kept true for as long as it stands there, and its button.
 let page=null;
 function onPage(gap){
  const n=make('p',''),[key,words,run]=missed(gap).acts[0];page={n,gap:{...gap,page:true}};tellPage();
  return {line:n,wished:key==='not',act:button(words,()=>{run();input.focus({preventScroll:true});if(key==='again')announce(t('It will search again'),'again')},key==='not'?'':'primary')};
 }
 function tellPage(){
  if(!page)return;
  const {line}=missed(page.gap);
  // The page has the height of what stands on it.
  if(page.n.hidden===!!line)Layout.later();
  page.n.textContent=line;page.n.hidden=!line;
 }
 // ---- A file that isn't read yet.
 const isNext=id=>(status?.next||[]).includes(id);
 // Pages to recognise and recordings wait for another turn than a file that was not opened yet.
 const turnOf=row=>row.opening?.recognition?.waiting?'recognition':unheard(row)?'listening':'reading';
 // Its program failed: a later run tries that first, and asking helps nobody.
 const kindOf=turn=>Progress.kinds(status).find(k=>k.kind===turn),failed=turn=>!!kindOf(turn)?.failed;
 // A light run reads new texts and nothing else.
 const reads=turn=>status.busy&&(turn==='reading'||status.run?.kind!=='light');
 const next=row=>send({kind:'readNext',ticket:row.ticket});
 function file(row){
  const id=row.file.identity;
  return ()=>{
   const p=Progress.of(status),turn=turnOf(row),when=!p.still&&kindOf(turn)?.time,yet=t('You can open it already, only its words can’t be found yet.');
   if(turn==='recognition'&&readerMissing(status))return {title:t('Scans can’t be read yet'),...NO_READER};
   if(isNext(id))return {title:p.state==='paused'?t('It is the first once reading goes on'):reads(turn)?t('Being read'):t('It is read next'),line:yet};
   return {title:p.state==='paused'?t('It waits while reading is paused'):when?t('Ready {within}',{within:when.within}):t('Not read yet'),line:yet,acts:failed(turn)?[]:[act('next',t('Read it next'),()=>next(row),offered)]};
  };
 }
 function dress(n){
  const going=isNext(n.dataset.waits),now=going&&reads(n.dataset.turn),words=going?now?t('Being read'):t('Read next'):t('Not read yet');
  if(n.said===words)return;n.said=words;n.replaceChildren(wheel(null,now),make('span','',words));
 }
 function sign(row){
  const id=row.file.identity,find=()=>[...results.querySelectorAll('.state[data-waits]')].find(n=>n.dataset.waits===id);
  const b=button('',e=>{e.stopPropagation();open(b,file(row),find)},'state waitSign');
  // The list has the keyboard. From an open row it leads on to its sign.
  b.tabIndex=list.opened?.row===row?0:-1;b.dataset.waits=id;b.dataset.turn=turnOf(row);b.dataset.tip=nameOnly(row);b.setAttribute('aria-haspopup','dialog');b.setAttribute('aria-expanded','false');
  for(const kind of ['pointerdown','dblclick'])b.addEventListener(kind,e=>e.stopPropagation());
  dress(b);return b;
 }
 const readNext=row=>!isNext(row.file.identity)&&status.work!=='paused'&&!failed(turnOf(row))&&!(turnOf(row)==='recognition'&&readerMissing(status))&&{name:t('Read it next'),run:b=>{b.remove();next(row)}};
 // What was asked for has been read: the list that shows it is asked anew, and the chosen row stays.
 function cameIn(data,before){
  // Asked for by its sign: the part under the row offers it no longer.
  const o=list.opened;if(o&&isNext(o.row.file.identity)&&!(before?.next||[]).includes(o.row.file.identity))Opened.sayAgain();
  const gone=(before?.next||[]).filter(id=>!(data.next||[]).includes(id));
  if(gone.length&&list.rows.some(r=>gone.includes(r.file.identity))&&!panel.open&&!list.paging&&!list.waiting&&!list.asking&&input.value.trimStart()===list.question)ask(true);
 }
 // ---- A download, at the button that began it.
 const THEN={scans:t('Then your scans are read with it.'),meaning:t('Then your files are prepared for search by meaning.'),pictures:t('Then your pictures are looked at.'),recordings:t('Then your recordings are listened to.')};
 function download(name){
  return ()=>{
   const d=status.download;if(d?.name!==name)return null;
   return {title:d.bytes==null?t('The download is being checked'):d.left!=null?t('Downloaded {within}',{within:Progress.words(d.left,true).within}):t('Downloading'),line:THEN[kindOfModel(d)],
    acts:d.stops?[act('stop',t('Stop the download'),()=>send({kind:'stopModel'}))]:[]};
  };
 }
 function load(name){
  const b=button('',()=>open(b,download(name)),'waitSign');b.setAttribute('aria-haspopup','dialog');b.setAttribute('aria-expanded','false');
  b.set=(share,words)=>{if(b.said===words)return;b.said=words;b.replaceChildren(wheel(share,true),make('span','',words))};return b;
 }
 hear('again',answer);
 hear('state:last',(data,before)=>{cameIn(data,before);askAgain(data);tellPage();sync()});hear('turn',askAgain);
 return {circle:()=>open($('ring'),circle),tip,rows:rowsOf,draw:drawRows,gap,onPage,sign,readNext,load,sync,wheel};
})();
