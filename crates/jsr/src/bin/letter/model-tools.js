'use strict';
// Catalogue text is only displayed. A button sends an item name and the exact
// digest that was shown. No URL, path or free-form command crosses this surface.
// One view for each way of searching while the settings are open, one answer for all of them.
let kindViews={},kindsTimer=0;
function modelSize(n){
 if(n==null)return '';
 return new Intl.NumberFormat(NUMBERS,{maximumFractionDigits:n<1e8?1:0}).format(n/1000000)+' MB';
}
// The language a download reads scans in, '' for every other one.
const scanLanguage=m=>{const name=m?.purpose.match(/^Read (.+) text with Tesseract[.]$/)?.[1]||'';return name&&LANGUAGE.code!=='en'?namedHere(m.name,name):name};
// Its name in the language of the page, which the browser knows by Tesseract's code: a language, and a way of writing it.
const WRITTEN={cyrl:t('{name}, Cyrillic'),latn:t('{name}, Latin'),old:t('{name}, old'),vert:t('{name}, vertical')},CHINESE={chi_sim:'zh-Hans',chi_tra:'zh-Hant'};
function namedHere(code,english){
 const own=told(english);if(own!==english)return own;
 const [,base,,way]=/^(chi_(?:sim|tra)|[a-z]{3})(_(\w+))?$/u.exec(code)||[];if(!base||way&&!WRITTEN[way])return english;
 const name=new Intl.DisplayNames(LANGUAGE.code,{type:'language',fallback:'none'}).of(CHINESE[base]||base);
 return !name?english:way?fill(WRITTEN[way],{name}):name;
}
const modelRole=m=>MODEL_FOR[m.name]?KINDS[MODEL_FOR[m.name]][0]:m.name==='ppocr6-small'?t('General reader'):scanLanguage(m)||m.purpose;
// Each download by what it adds; every other one is a language for scans.
const MODEL_FOR={'bekko-a8m':'meaning','embeddinggemma-2':'pictures','granite-speech-5':'recordings'};
const kindOfModel=m=>MODEL_FOR[m.name]||'scans';
// The saved order is already the reader's preference. This only reorders an
// explicitly selected language; Apply remains the one persistence boundary.
function languageOrder(items,codes){
 const names=codes.map(c=>{const m=items.find(it=>it.name===c);return m?modelRole(m):c});
 return names.length?names.length>1?t('{first} first, then {rest}.',{first:names[0],rest:listed(names.slice(1))}):t('{first} first.',{first:names[0]}):'';
}
function makeFirst(codes,code){return codes.includes(code)?[code,...codes.filter(c=>c!==code)]:codes.slice()}
// A language ticked after the start screen's offer is the one expected most: it is read first.
function useLanguage(codes,name,on,offered){
 const rest=codes.filter(c=>c!==name);
 if(!on)return rest;
 if(name===offered)return [name,...rest];
 return codes.includes(name)?codes.slice():[...codes,name];
}
// What each way of searching is called, an example of what it finds, tried in the real search, and the whole of it on pointing.
const KINDS={scans:[t('Text in scans'),t('“Birth certificate” finds it on a scanned page, or in a photo of one.'),t('Reads the words in scans and photos. Nothing is sent from this computer.')],
 meaning:[t('Search by meaning'),t('“Heating costs” also finds an energy bill that never uses those words.'),t('Finds files that say it in other words. Nothing is sent from this computer.')],
 pictures:[t('What pictures show'),t('“Snowy mountains” finds the photo or video, whatever the file is called.'),t('Finds photos and videos by what they show, like “dog on a beach”. Nothing is sent from this computer.')],
 recordings:[t('Speech in recordings'),t('“See you Friday” finds the voice message in which somebody says it.'),t('Finds recordings by the words spoken in them. Nothing is sent from this computer.')]};
const isLanguage=m=>kindOfModel(m)==='scans'&&m.name!=='ppocr6-small';
// A line of the four: its name, which shows its example, what switches it, and below what is to be said now.
function kindRow(kind,choose){
 const [name,finds,more]=KINDS[kind],card=make('section','way'),head=make('div','kindHead'),title=make('h3');
 const v=kindViews[kind]={kind,card,act:make('div','kindAct'),below:make('div','kindBelow'),items:null,asking:'',pending:'',info:'',signature:'',more:null};
 card.example=button(name,choose);title.append(card.example);title.id='card-'+kind;card.setAttribute('aria-labelledby',title.id);card.tabIndex=-1;panel.parts.cards[kind]=card;
 head.append(title,v.act,explainOn(make('small','',finds),more));card.append(head,v.below);keepUp(()=>paintKind(v));return card;
}
// After a finished check whose scans were read, ask once per index whether the
// sampled text suggests another scan language, and say so on the start screen.
// The offer only opens the card of the scans; nothing is downloaded here.
const scanOffer={key:'',hint:'',without:0,pick:''};
// Opens the card of one download in Settings, with the question what it costs.
function reviewDownload(name){
 scanOffer.pick=name;showPanel(kindOfModel({name}));if(panel.open)send({kind:'models'});
}
hear('state:page',data=>{scanOfferState(data);paintLanguageOffer();paintReaderOffer()});
function scanOfferState(data){
 const key=[data.scope,data.index?.commit,(data.languages||[]).join('+')].join(':');
 const read=!data.busy&&data.index?.found==='ok'&&(data.found?.languages||[]).length>0;
 if(read&&scanOffer.key!==key){scanOffer.key=key;scanOffer.hint='';send({kind:'models'})}
 paintScanOffer();
}
// What the last answer about the downloads said, for all that is offered outside the settings. Asked for when one of them first needs it.
const downloads={items:null,asked:false},download=name=>downloads.items?.find(m=>m.name===name),languageName=code=>scanLanguage(download(code));
function askDownloads(){if(!downloads.items&&!downloads.asked){downloads.asked=true;send({kind:'models'})}}
hear('models',downloadsArrived);
function downloadsArrived(data){
 downloads.items=data.items||[];scanOffer.hint=data.languageHint;scanOffer.without=data.readWithoutHint||0;
 paintScanOffer();paintLanguageOffer();paintReaderOffer();if(status)paintRing(status);
 for(const s of $('results').querySelectorAll('.meaningSize'))s.textContent=downloadCost(download(MEANING)?.size);
 $('results').querySelector('.picturesEmpty')?.sync();paintMeaningOffer();
}
function paintScanOffer(){
 // Only when some scans or photos really were read without that language, and never again after "No".
 const {hint,without}=scanOffer,name=languageName(hint),had=status?.languages||[],show=name&&without>0&&!refused(hint)&&!had.includes(hint);
 sayLine('scanOffer',show?hint:'',()=>[t('Read scans in {name}?',{name}),had.length?t('Many of your files are in {name}, but scans and photos were read as {others}.',{name,others:listed(had.map(c=>languageName(c)||c))}):t('Many of your files are in {name}, but scans and photos were read in another language.',{name}),
  button(t('Yes'),()=>reviewDownload(hint)),refuse(hint,paintScanOffer)]);
}
// Pages that wait for a chosen scan language that is not on this computer: the count says
// what they wait for, and the start screen offers the review of that download, the
// person's click. "No" is kept with the window choices, per language.
// The words for the waiting count, once the names are known: "read as English until German is added".
function languageWaitWords(data,n){
 const missing=data.languageWait?.missing||[];
 if(!missing.length)return '';
 askDownloads();
 const names=missing.map(languageName);
 if(names.some(n=>!n))return '';
 const readAs=(data.languages||[]).filter(c=>!missing.includes(c)).map(c=>languageName(c)||c);
 const values={names:listed(names),others:listed(readAs)};
 if(!readAs.length)return many(n,'{n} scan or photo waits for {names} to be added','{n} scans and photos wait for {names} to be added',values);
 return names.length===1?many(n,'{n} scan or photo read as {others} until {names} is added','{n} scans and photos read as {others} until {names} is added',values):
  many(n,'{n} scan or photo read as {others} until {names} are added','{n} scans and photos read as {others} until {names} are added',values);
}
function paintLanguageOffer(){
 const code=(status?.languageWait?.missing||[]).find(c=>!refused(c)&&languageName(c));
 sayLine('languageOffer',code&&status?.files?.waiting?.recognition>0?code:'',()=>[t('Read {name} scans? {cost}',{name:languageName(code),cost:downloadCost(download(code).size)}),'',
  button(t('Yes'),()=>reviewDownload(code)),refuse(code,paintLanguageOffer)]);
}
// Scans that wait because no text reader is on this computer: the count says so, and the
// start screen says in one sentence what is missing and what can be done on this system.
// Windows is never pointed to a Tesseract: JustSearch does not look for one there.
function readerWaitWords(data,n){return data.readerWait?many(n,'{n} scan or photo can’t be read yet','{n} scans and photos can’t be read yet'):''}
const downloadCost=size=>size?t('It needs a download of {size}.',{size:modelSize(size)}):t('It needs a download.');
function paintReaderOffer(){
 const wait=status?.readerWait,pack=download('ppocr6-small');
 if(wait)askDownloads();
 const show=wait&&pack&&status?.files?.waiting?.recognition>0&&!refused('reader'),install=wait?.install;
 // The way without this download, where the system has one. Its command stands in the settings, to be copied.
 sayLine('readerOffer',show?'reader':'',()=>[t('Read scans and photos? {cost}',{cost:downloadCost(pack.size)}),
  wait.windows?'':install?t('Or install {name}: the command is in Settings, under Text in scans.',{name:install.package}):t('Or install Tesseract from your system’s software source.'),
  button(t('Yes'),()=>reviewDownload('ppocr6-small')),refuse('reader',paintReaderOffer)]);
}
// A search described in several words that found little, while searching by meaning is
// not installed: say once, quietly, what it could add and how large it is. "No" is
// kept with the window choices. The button only opens the review; nothing is fetched here.
const MEANING='bekko-a8m';
let meaningReviewed=false;
// What is typed is asked by words first ("not asked"); that meaning follows is said where it can.
const meaningMissing=data=>/^off: (no model|not asked)/.test(data.content?.lists?.meaning||'')&&!data.meaningFollows&&!(downloads.items?download(MEANING)?.state==='usable':status?.meaningReady);
function meaningOfferWanted(){
 const data=list.data;
 if(!data||list.waiting||list.error||list.route!=='files'||!list.question)return false;
 // A description: three or more longer words. Found little: no result holds more than
 // half of them in its name, title, shown lines or a photo's day and place; loose matches on "vom" do not count.
 const words=[...new Set((list.question.toLowerCase().match(/[\p{L}\p{N}]+/gu)||[]).filter(w=>w.length>=4&&!list.little?.has(w)))];
 // Photos that were asked for, and pictures that look like the question, are found: they hold no words.
 if(words.length<3||list.pictures&&list.rows.some(isImage)||list.alike.length)return false;
 const best=Math.max(0,...list.rows.map(r=>{
  const text=[r.file?.full,r.title,photoWords(r),...(r.lines||[]).map(l=>l.text)].join(' ').toLowerCase();
  return words.filter(w=>text.includes(w)).length;
 }));
 return best*2<=words.length&&meaningMissing(data)&&!meaningReviewed&&!refused('meaning');
}
function paintMeaningOffer(){
 const wanted=meaningOfferWanted();if(wanted)askDownloads();
 const size=download(MEANING)?.size;
 sayLine('meaningOffer',wanted&&size>0?'meaning':'',()=>[t('Search by meaning? {cost}',{cost:downloadCost(size)}),t('Finds files that say it in other words, also in another language.'),
  button(t('Yes'),reviewMeaning),refuse('meaning',paintMeaningOffer)]);
}
function reviewMeaning(){
 meaningReviewed=true;paintMeaningOffer();reviewDownload(MEANING);
}
// A word search that found nothing at all, while searching by meaning is not installed:
// the empty page says what it could add, also for a single word. After "No" only
// a plain button stays, since it is the only way from this page to meaning search.
function meaningOnEmpty(data){
 if(!meaningMissing(data))return null;
 askDownloads();
 if(refused('meaning'))return {text:null,actions:[button(t('Search by meaning…'),reviewMeaning)]};
 const text=make('p','meaningEmpty');
 text.append(MEANING_EMPTY,make('span','meaningSize',downloadCost(download(MEANING)?.size)));
 return {text,actions:[button(t('Search by meaning…'),reviewMeaning,'primary'),
  refuse('meaning',()=>{paintMeaningOffer();missing()})]};
}
const MEANING_EMPTY=t('Your files may say it in other words. Search by meaning can find them, on this computer.')+' ';
// Pictures alone are searched and none is found: by what they show they are only found with a download of its own.
const PICTURES='embeddinggemma-2';
function picturesOnEmpty(){
 const text=make('p','picturesEmpty'),get=button(t('Find what photos show…'),()=>reviewDownload(PICTURES));
 // Whether it is here is known only once the downloads were asked about.
 text.sync=()=>{const m=download(PICTURES);text.hidden=get.hidden=!m||m.state==='usable'||!!m.missing;if(!text.hidden)text.textContent=t('Photos can also be found by what they show. {cost}',{cost:downloadCost(m.size)})};
 askDownloads();text.sync();return {text,get};
}
function stopModels(){clearTimeout(kindsTimer);Finds.stop();kindViews={}}
hear('modelError',data=>modelError(data.message));
function modelError(english){
 const text=told(english);
 const all=Object.values(kindViews),waits=all.filter(v=>v.pending),those=waits.length?waits:all.filter(v=>!v.items);
 if(!those.length){tell(text);return}
 for(const v of those){
  v.info=text;v.pending='';v.asking='';
  if(v.items)paintKind(v);else v.below.replaceChildren(make('p','warning',text),button(t('Try again'),()=>send({kind:'models'}),'act'));
 }
}
hear('models',modelsArrived);
function modelsArrived(data){
 const all=Object.values(kindViews);if(!all.length)return;
 clearTimeout(kindsTimer);const pick=scanOffer.pick;scanOffer.pick='';
 for(const v of all){
  Object.assign(v,{active:data.active,last:data.last,system:data.systemOcr,systemLanguages:data.systemLanguages||[],hint:data.languageHint,items:(data.items||[]).filter(m=>kindOfModel(m)===v.kind)});
  if(v.pending&&(!data.active||data.active===v.pending))v.pending='';
  const m=v.items.find(m=>m.name===pick);
  if(m){v.offered=pick;getKind(v,m)}else paintKind(v);
 }
 if(data.active||(data.items||[]).some(m=>m.state==='fetching'||m.state==='checking'))kindsTimer=setTimeout(()=>send({kind:'models'}),1000);
}
// Somebody wants this one: a language that is here is used from now on, everything else is asked about first.
const onComputer=(v,m)=>m.state==='usable'||isLanguage(m)&&v.systemLanguages.includes(m.name),arriving=(v,m)=>m.state==='fetching'||m.state==='checking'||v.active===m.name||v.pending===m.name;
function getKind(v,m){
 v.info='';
 if(onComputer(v,m)){if(isLanguage(m))editing.languages=useLanguage(editing.languages,m.name,true,v.offered);paintKind(v)}
 else if(arriving(v,m)||m.missing)paintKind(v);
 else{v.asking=m.name;paintKind(v);v.below.querySelector('.askFirst')?.stay.focus({preventScroll:true})}
 v.card.scrollIntoView?.({block:'nearest'});
}
// Videos and most recordings are opened by programs of the system. In one line what goes without
// them, for the settings and the reading progress; '' where the reason is another one.
function programLack(kind,why){
 const names=[[/\/ff(mpeg|probe)/,'ffmpeg'],[/bwrap/,'bubblewrap']].filter(([part])=>/\bno \//.test(why)&&part.test(why)).map(([,name])=>name);
 // The program that seals the others off is there, and the system does not let it work.
 if(/\bbwrap: /.test(why))return {pictures:t('Only photos are looked at: this system doesn’t let videos be opened safely.'),recordings:t('Only WAV files are heard: this system doesn’t let other recordings be opened safely.')}[kind];
 const values={names:listed(names)};
 if(names.length)return names.length===1?{pictures:t('Only photos are looked at until {names} is installed.',values),recordings:t('Only WAV files are heard until {names} is installed.',values)}[kind]:
  {pictures:t('Only photos are looked at until {names} are installed.',values),recordings:t('Only WAV files are heard until {names} are installed.',values)}[kind];
 return /on this platform/.test(why)?{pictures:t('Only photos are looked at on this system.'),recordings:t('Only WAV files are heard on this system.')}[kind]:'';
}
// Why a download isn't here although it was asked for.
function downloadTrouble(why){
 const wrong=/wrong (sha|size)|checksum/i.test(why);
 // curl's own numbers: no address found, no connection, no answer in time.
 const away=/^curl failed \(exit (?:status|code): (?:5|6|7|28)\)/.test(why);
 const warning=make('p','warning',away?t('No connection to the download. Check your internet connection, then try again. Searching works without it.'):wrong?t('The download arrived damaged and is not used. Try again.'):t('The download could not be checked and is not used. Try again.'));
 warning.setAttribute('role','alert');return [warning,technical(why)];
}
// Before a download: how much, from where, and that it goes on. A language is read from then on.
function consent(v,m){
 return askFirst(t('Up to {size} from {source}. It goes on if you close the window.',{size:modelSize(m.size),source:m.source.join(', ')}),
  [t('Cancel'),()=>{v.asking='';paintKind(v);(v.act.querySelector('button')||v.below.querySelector('button')||v.card).focus({preventScroll:true})}],
  [t('Download now'),()=>{
   v.pending=m.name;v.asking='';v.info='';if(isLanguage(m))editing.languages=useLanguage(editing.languages,m.name,true,v.offered);
   paintKind(v);v.card.focus({preventScroll:true});send({kind:'fetchModel',name:m.name,digest:m.digest});
  }],{primary:true,more:[technical(t('{name}, licence {licence}, SHA-256 {digest}',m))]});
}
const getButton=(v,m)=>{const b=button(m.state==='failed'?t('Try again…'):m.size?t('Download, {size}',{size:modelSize(m.size)}):t('Download'),()=>getKind(v,m),'act offered');b.disabled=!!v.active||!!v.pending;return b};
const kindState=words=>{const n=make('span','kindState',words);n.setAttribute('role','status');return n};
// Everything a way of searching says beside its name, drawn anew only when something of it changed.
function paintKind(v){
 if(!v.items||!editing)return;
 const off=status?.[v.kind]==='off',signature=JSON.stringify([v.items.map(m=>[m.name,m.digest,m.state,m.why,m.missing,m.lacks]),v.asking,v.info,v.active,v.pending,v.last,v.hint,v.system,v.systemLanguages,off,v.kind==='scans'&&[editing.languages,editing.base.languages,status?.readerWait]]);
 if(signature!==v.signature){
  v.signature=signature;v.band=null;
  const act=[],below=[],main=v.items.find(m=>m.name===(v.kind==='scans'?'ppocr6-small':Object.keys(MODEL_FOR).find(n=>MODEL_FOR[n]===v.kind)));
  const running=v.items.find(m=>arriving(v,m)),asked=v.items.find(m=>m.name===v.asking);
  const failed=v.items.filter(m=>m.why&&m!==running&&(m===main||editing.languages.includes(m.name)));
  const ready=v.kind==='scans'&&v.system||main?.state==='usable';
  v.stands=!ready?'missing':off?'off':'on';
  if(ready)act.push(...kindOn(v,main,off));
  else if(!v.items.length)below.push(make('p','',t('There is no download for this computer.')));
  else if(main&&running!==main&&asked!==main&&!main.missing){
   if(['agreed','not checked'].includes(main.state))below.push(kindState(main.state==='agreed'?t('Waiting to download'):t('Not checked yet')));
   act.push(getButton(v,main));
  }
  if(ready&&off)below.push(make('p','',{pictures:t('New ones are not looked at.'),recordings:t('New ones are not heard. Those already heard are still found.')}[v.kind]));
  if(running){v.band=band(t('Download progress'));v.how=kindState('');below.push(v.band,v.how)}
  if(asked)below.push(consent(v,asked));
  for(const m of failed)below.push(...downloadTrouble(m.why));
  if(main?.lacks&&!off)below.push(make('p','warning',programLack(v.kind,main.lacks)||(v.kind==='pictures'?t('Videos are not looked at: ffmpeg doesn’t work on this computer.'):t('Only WAV files are heard: ffmpeg doesn’t work on this computer.'))));
  if(main?.missing)below.push(make('p','warning',told(main.missing)));
  if(v.last&&v.items.some(m=>m.name===v.last[0]&&m.state!=='usable'&&!m.why))below.push(make('p','',told(v.last[1])));
  if(v.info)below.push(make('p','warning',v.info));
  if(v.kind==='scans')below.push(...scanPieces(v,ready,!!asked||!!running));
  keepKeyboard(v.card,()=>{v.act.replaceChildren(...act);v.below.replaceChildren(...below)},v.card);Finds.paint();
 }
 const m=v.band&&v.items.find(m=>arriving(v,m));
 if(m){
  v.band.set(m.bytes==null||m.state==='checking'?null:m.bytes/(m.size||1));
  const words=m.state==='checking'?t('Checking the download…'):m.bytes==null?t('Starting…'):t('Downloading {done} of {all}',{done:modelSize(m.bytes),all:modelSize(m.size)});if(v.how.textContent!==words)v.how.textContent=words;
 }
}
// Ready: what can be turned off has its switch, the others say that they are on.
function kindOn(v,main,off){
 const without={pictures:t('Turned off: new pictures are not looked at then, and none is found by what it shows.'),recordings:t('Turned off: new recordings are not heard then. Those already heard are still found.')}[v.kind];
 if(!without)return [kindState(t('On'))];
 const knob=switchRow(KINDS[v.kind][0],{on:!off,run:on=>commitNow([{op:v.kind,[v.kind]:on?'on':'off'}])}).knob;
 knob.removeAttribute('aria-describedby');explainOn(knob,off?'':without);
 return [...main.lacks&&!off?[kindState(t('Partly ready'))]:[],knob];
}
// The languages scans are read in. What is changed here is sent when the settings close: then they are read again.
function scanPieces(v,ready,busy){
 const out=[],chosen=editing.languages,name=c=>{const m=v.items.find(m=>m.name===c);return m?modelRole(m):c};
 // Tesseract reads with the languages that are here; the general reader has no use for them.
 const all=l=>listed(l.map(name)),here=chosen.filter(c=>{const m=v.items.find(m=>m.name===c);return m?onComputer(v,m):v.systemLanguages.includes(c)}),lack=chosen.filter(c=>!here.includes(c));
 const values={here:all(here),lack:all(lack)},one=lack.length===1;
 const readAs=!v.system||!chosen.length?'':!lack.length?t('Read as {here}',values):!here.length?t(one?'Read once {lack} is downloaded':'Read once {lack} are downloaded',values):
  t(one?'Read as {here} until {lack} is downloaded':'Read as {here} until {lack} are downloaded',values);
 const hint=!busy&&v.items.find(m=>m.name===v.hint&&!chosen.includes(m.name)&&isLanguage(m));
 if(hint){
  const lang=modelRole(hint);
  const line=make('div','bar');line.append(make('p','',t('Many of your files are in {name}.',{name:lang})),button(t(onComputer(v,hint)?'Read {name} too':'Read {name} too, {size}',{name:lang,size:modelSize(hint.size)}),()=>{v.offered=hint.name;getKind(v,hint)},'act'));out.push(line);
 }
 if(!ready)out.push(readerLine());
 if(JSON.stringify(chosen)!==JSON.stringify(editing.base.languages||[]))out.push(make('p','',t('When you close settings, scans and photos are read again.')));
 if(v.items.some(isLanguage)){
  const lead=opens(readAs?t('Change'):t('Languages…'),'languages',()=>languageRows(v,name),()=>{v.more=false}),line=make('div','bar');lead.className='act quiet';lead.setAttribute('aria-label',t('Change the languages scans are read in'));
  const show=lead.show;lead.show=on=>{v.more=on;show(on)};if(readAs)line.append(make('p','',readAs));line.append(lead);out.unshift(line,lead.box);if(v.more)lead.show(true);
 }
 return out.filter(Boolean);
}
function languageRows(v,name){
 const chosen=editing.languages,again=change=>{editing.languages=change;paintKind(v)};
 const rows=chosen.map((c,i)=>{
  const m=v.items.find(m=>m.name===c),drop=sign('clear',t('Don’t read {name}',{name:name(c)}),'',()=>again(chosen.filter(x=>x!==c)));
  return formRow(name(c),{say:m&&!onComputer(v,m)&&!arriving(v,m)?t('Not downloaded'):'',acts:[...i?[button(t('Read first'),()=>again(makeFirst(chosen,c)),'act quiet')]:[],...m&&!m.missing&&!onComputer(v,m)&&!arriving(v,m)?[getButton(v,m)]:[],drop]});
 });
 if(chosen.length>1){const order=make('p','languageOrder',languageOrder(v.items,chosen));order.setAttribute('role','status');rows.push(order)}
 // Every other one, by its name, with what it costs. The general reader is for a computer without Tesseract, or beside it.
 const rest=v.items.filter(m=>!m.missing&&!chosen.includes(m.name)&&(isLanguage(m)||m.state!=='usable')).sort((a,b)=>modelRole(a).localeCompare(modelRole(b))),select=make('select');
 select.setAttribute('aria-label',t('Add a language'));const none=make('option','',t('Add a language'));none.value='';select.append(none);
 for(const m of rest){const o=make('option','',modelRole(m)+(onComputer(v,m)?'':', '+modelSize(m.size)));o.value=m.name;select.append(o)}
 select.disabled=!!v.active||!!v.pending;select.onchange=()=>{const m=v.items.find(m=>m.name===select.value);v.offered='';if(m)getKind(v,m)};
 // Only the packs need Tesseract. Beside the reader itself it would say that scans can't be read.
 const packs=v.items.find(m=>m.missing&&isLanguage(m));
 return [...rows,...rest.length?[select]:[],...packs?[make('p','',told(packs.missing))]:[],...v.system?[make('p','',t('This computer has Tesseract, which is used first.'))]:[]];
}
