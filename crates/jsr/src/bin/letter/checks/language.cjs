// The window in other languages: every sentence has its words in each of them, nothing of the window is left in English,
// and the page comes again in the language that was chosen.
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm'),{execFileSync}=require('node:child_process');
const shipped=require('./shipped.cjs'),{p,read}=shipped;
const plants={
 'language-sentence-unwrapped':["t('Never read')","(t('Never read'),'Never_read'.replaceAll('_',' '))",'look/settings.js'],
 'language-tip-unwrapped':["t('Or drop a folder into this window.')","(t('Or drop a folder into this window.'),'Or_drop_a_folder_into_this_window.'.replaceAll('_',' '))",'look/settings.js'],
 'language-told-raw':["told((data.receipt||'').replace(message,'').trim())","(data.receipt||'').replace(message,'').trim()",'assistants.js'],
 'language-reason-raw':["[formRow(told(why)","[formRow(why",'help.js'],
 // The words are put together, so that only what is shown gives it away, not the reading of the script.
 // One text of the search, a file, the Space, a menu, the drawing and the feedback each, and one the native side says.
 'language-search-unwrapped':["t('Nothing found yet')","(t('Nothing found yet'),'Nothing_found_yet'.replaceAll('_',' '))",'look/empty.js'],
 'language-file-unwrapped':["t('More for this file')","(t('More for this file'),'More_for_this_file'.replaceAll('_',' '))",'look/files.js'],
 'language-space-unwrapped':["t('Your Spaces');home.onpointerenter","(t('Your Spaces'),'Your_Spaces'.replaceAll('_',' '));home.onpointerenter",'look/space.js'],
 'language-menu-unwrapped':["[t('Choose all'),()=>Surface.all()]","[(t('Choose all'),'Choose_all'.replaceAll('_',' ')),()=>Surface.all()]",'look/space.js'],
 'language-trouble-raw':["list.error=told(response.message);","list.error=response.message;",'look/search.js'],
 'language-other-function':["const WIDE=300,GAP=18","const t=x=>x,WIDE=300,GAP=18",'look/made.js'],
 'language-german-missing':[" 'Undo':'Rückgängig',\n","",'language/de.js'],
 'language-german-unused':[" 'Undo':'Rückgängig',"," 'Undo':'Rückgängig','Undo it':'Rückgängig machen',",'language/de.js'],
 'language-german-says-du':["'Wählen Sie zuerst einen Ordner.'","'Wähle zuerst deinen Ordner.'",'language/de.js'],
 'language-value-lost':["'Show {n} more':'{n} weitere zeigen'","'Show {n} more':'Weitere zeigen'",'language/de.js'],
 'language-form-missing':["{one:'Und {n} weitere Datei.',","{",'language/de.js'],
 'language-native-changed':["'Took too long':","'Took far too long':",'language/de.js'],
 'language-number-as-before':["own[forms.select(n)]??own.other","own.other",'look/language.js'],
 'language-short-sentence-first':["b.length-a.length","a.length-b.length",'look/language.js'],
 'language-name-inside-raw':["told(hit[i+1])","hit[i+1]",'look/language.js'],
 'language-key-in-english':["?.map(cap).join","?.map(k=>cap(k)==='Strg'?'Ctrl':cap(k)).join",'look/commands.js'],
 'language-key-aloud-in-german':["return own==='Ctrl'?'Control':own","return k",'look/commands.js'],
 'language-held-lost':["||holdsBack())return","||!!halfTyped())return",'look/choices.js'],
 'language-typed-lost':["holdsBack=()=>!!halfTyped()||","holdsBack=()=>",'look/choices.js'],
 'language-typed-redrawn':[",['never',$('opens-never')?.querySelector('input')]",'','look/settings.js'],
 'language-rule-saved-unheard':['ruleSaved(data.id,data);speakAnew();','ruleSaved(data.id,data);','look/start.js'],
 'language-comes-by-itself':["if(!speaksAnew||","if(",'look/choices.js'],
 'language-for-nothing':["if(status.speaks!==LANGUAGE.code)send","send",'look/choices.js'],
 'language-settings-opened':["cameAnew=!!data.settings","cameAnew=true",'letter.js'],
 'language-called-a-restart':["if(data.anew)cameAnew=!!data.settings;\n    else if","if(data.anew)cameAnew=!!data.settings;\n    if",'letter.js'],
};
const OTHERS=fs.readdirSync(p('language')).filter(f=>f!=='en.js').map(f=>f.replace('.js','')).sort();
const {text}=require('./scene.cjs')(plants);
const wordsOf=(code,js=text('language/'+code+'.js'))=>{const c=vm.createContext({});vm.runInContext(js+';globalThis.it=LANGUAGE',c);return c.it};

// ---- The sentences in the scripts: what is given to t( and many( as text, all sides of a choice.
const plain=s=>s.replace(/\\(.)/gu,(all,c)=>c==='n'?'\n':c);
function literals(code,i){
 const found=[];let deep=0;
 for(;i<code.length;i++){
  const c=code[i];
  if(c==="'"){let e=i+1;while(code[e]!=="'")e+=code[e]==='\\'?2:1;
   // What is compared with, or stands in brackets of its own, is no sentence.
   if(!deep&&!/[=!]==?$/u.test(code.slice(0,i)))found.push(plain(code.slice(i+1,e)));i=e;continue}
  if('([{'.includes(c))deep++;else if(')]}'.includes(c)){if(!deep)break;deep--}else if(c===','&&!deep)break;
 }
 return [found,i,code[i]===','];
}
const ones=new Map();
function said(){
 const keys=new Map(),put=(key,f)=>keys.set(key,(keys.get(key)||new Set()).add(f));
 for(const f of shipped.scripts){
  if(shipped.speech.includes(f))continue;
  const code=text(f);
  // Also after three dots: ...t('…').split(…).
  for(const m of code.matchAll(/(?<![\w$]|(?<!\.\.)\.)(t|many)\(/gu)){
   let [first,at,more]=literals(code,m.index+m[0].length);
   if(m[1]==='many'){
    if(!more||/^function /u.test(code.slice(Math.max(0,m.index-9),m.index)))continue;
    const [one,b]=literals(code,at+1),[other]=literals(code,b+1);if(!one.length)continue;
    assert.equal(one.length+other.length,2,f+': one sentence for one, one for several: '+one);put(other[0],f);ones.set(other[0],one[0]);continue;
   }
   if(!first.length)continue;
   let note='';if(more){const [,b,third]=literals(code,at+1);if(third)note=literals(code,b+1)[0][0]||''}
   for(const words of first)put(note?words+'#'+note:words,f);
  }
 }
 // What stands in the page itself is translated where it stands (translatePage).
 const page=text('index.html').replace(/^[^]*<body>|<svg[^]*?<\/svg>/gu,'');
 for(const [,words] of page.matchAll(/>([^<>]+)</gu))if(/[a-z]{2}/iu.test(words))put(words.trim(),'index.html');
 for(const [,words] of page.matchAll(/ (?:aria-label|title|placeholder|data-tip)="([^"]+)"/gu))put(words,'index.html');
 keys.delete('JustSearch');return keys;
}
const holes=words=>[...words.matchAll(/\{(\w+)\}/gu)].map(m=>m[1]).sort();
test('every sentence of the window stands in every language, with the same values in it, and none that nobody says',()=>{
 const keys=said();assert.ok(keys.size>300);
 for(const code of OTHERS){
  const {words,...own}=wordsOf(code),forms=new Intl.PluralRules(code).resolvedOptions().pluralCategories;
  assert.equal(own.code,code);assert.deepEqual([...keys.keys()].filter(k=>!(k in words)).map(k=>[...keys.get(k)][0]+': '+k),[],'missing in '+code);
  assert.deepEqual(Object.keys(words).filter(k=>!keys.has(k)),[],'said by nobody, in '+code);
  for(const [key,to] of Object.entries(words)){
   // Every form must be there. The one for a single thing can hold what the English one holds, and leave out what it does.
   const single=ones.has(key)?JSON.stringify(holes(ones.get(key))):'';
   if(typeof to==='string')assert.deepEqual(holes(to),holes(key.replace(/#.*/u,'')),key);
   else{for(const f of forms)assert.ok(to[f],key+': the form '+f);for(const f in to){assert.ok(forms.includes(f),key+': no such form, '+f);if(f!=='one'||JSON.stringify(holes(to[f]))!==single)assert.deepEqual(holes(to[f]),holes(key),key)}}
   for(const s of typeof to==='string'?[to]:Object.values(to))assert.ok(s.trim()===s&&s,key);
  }
 }
});
test('no text of the scripts is said without asking for its words, and what is asked is this function',()=>{
 const scripts=Object.fromEntries(shipped.scripts.filter(f=>!f.startsWith('language/')).map(f=>[f,text(f)]));
 const found=JSON.parse(execFileSync(process.execPath,['--expose-internals','--no-warnings',p('checks/texts.cjs')],{input:JSON.stringify(scripts)}));
 // Names, keys, fonts, sides of a border, an outcome and classes.
 const none=/^(English|Deutsch|Elias|Outlook|Thunderbird|Ctrl|Alt|Shift|Control|Enter|Tab|Home|End|Enter Arrow.*|\[[^ ]+[ |].*\]|Arial|Carlito|Caladea|"Liberation \w+"|(500 100px )?Inter,.*|Aa|Xg|Top|Right|Bottom|Left|Sept?|failed encrypted with a password|fvTime grows fvMute)$/u;
 assert.deepEqual(found.filter(s=>!none.test(s.replace(/^[^:]+:\d+: /u,''))),[]);
});
// Chosen by the owner: the people who use this are mostly at work.
test('German says Sie to the person, never du',()=>{
 const all=Object.values(wordsOf('de').words).flatMap(to=>typeof to==='string'?[to]:Object.values(to));
 assert.ok(all.some(s=>/\bSie\b/u.test(s)));
 assert.deepEqual(all.filter(s=>/(?<!\p{L})(du|dich|dir|dein\p{L}*|euch|euer|eure\p{L}*)(?!\p{L})/iu.test(s)),[]);
});
// A sentence can be put together from others that have a name: {NOT_HERE}. {why}
const named=code=>{const all=Object.fromEntries(Array.from(code.matchAll(/const ([A-Z_]+): &(?:'static )?str =\s*"([^"]*)"/gu),m=>[m[1],m[2]]));return code.replace(/\{([A-Z_]+)\}/gu,(whole,k)=>all[k]??whole)};
test('a sentence of the native side is translated as it is written there',()=>{
 const files=dir=>fs.readdirSync(dir,{recursive:true}).filter(f=>/\.(rs|ps1)$|entries\.json$/u.test(f)).map(f=>named(fs.readFileSync(dir+'/'+f,'utf8')));
 const rust=[['..','..'],['..','..','..','..','engine','src'],['..','..','..','..','api','src'],['..','..','..','..','settings','src'],['..','..','..','..','sys','src'],['..','..','..','..','scans','src']].flatMap(at=>files(p(at.join('/')))).join('\n').replace(/\\\n\s*/gu,'').replace(/\\"/gu,'"').replace(/\\u\{2019\}/gu,'’').replace(/\\n/gu,'\n');
 for(const code of OTHERS){
  const {told}=wordsOf(code);
  for(const [key,to] of Object.entries(told)){
   for(const part of key.replace(/^some /u,'').split(/\{\w+\}/u)){
    // Some get their full stop, or a second sentence after a colon, only where they are said.
    const said=part.trim().replace(/\.$/u,''),halves=rust.includes(said)?[said]:said.split(/(?<=stays: |played here\. )/u);
    if(/\w/u.test(said))for(const half of halves)assert.ok(rust.includes(half),code+': nobody says “'+half+'”');
   }
   assert.deepEqual(holes(to),holes(key),key);
  }
  const has=s=>assert.ok(told[s],code+' lacks “'+s+'”');
  const support=read('support.rs'),reasons=support.slice(support.indexOf('fn reading_reason'),support.indexOf('/// Only the grouped'));
  for(const [,s] of reasons.matchAll(/^\s+"([A-Z][^"]+)"$/gmu))has(s);
  const settings=fs.readFileSync(p('../../../../settings/src/lib.rs'),'utf8');for(const [,s] of settings.matchAll(/^const (?:PASSWORDS|KEYS|BROWSER_DATA): &str = "([^"]+)"/gmu)){has(s);has('some '+s)}
  const places=fs.readFileSync(p('../../../../sys/src/window.rs'),'utf8');for(const [,s] of places.matchAll(/\("(\w+)", dirs::/gu))has(s);
  const assistants=fs.readFileSync(p('../../assistants.rs'),'utf8');has(assistants.match(/NOTICE: &str = "([^"]+)"/u)[1]);
 }
});

test('every sentence the native side says about a search, a file, the Space or feedback has its words',()=>{
 // Said to a developer, or to nobody: the page never asks for such a thing.
 const none=['Replaced request.','Missing file name.','The recorded folder is not an absolute path.','The saved name is not a single path component.','Invalid document request.','Unknown file type.'];
 const files=['clues','desk','feedback','guide','identity','original','play','preview','reading','search','collect','shelf','shelf/collect','shelf/drawn','shelf/folder','shelf/lay','shelf/past','shelf/ties','views/found','views/why','preview/paper'];
 const said=files.flatMap(f=>Array.from(named(read(f+'.rs').split('#[cfg(test)]\nmod ')[0]).replace(/\\\n\s*/gu,'').replace(/\\u\{2019\}/gu,'’').matchAll(/"((?:“|[A-Z])[^"\\]* [^"\\]*[.?!](?: \{(?:e|why)\})?)"/gu),m=>m[1]));
 assert.ok(said.length>90,String(said.length));
 for(const code of OTHERS){const {told}=wordsOf(code),ends=Object.keys(told).filter(k=>k.endsWith(' {why}')).map(k=>k.slice(0,-5)),has=s=>s in told||ends.some(k=>s.startsWith(k)&&s.slice(k.length) in told);assert.deepEqual([...new Set(said)].filter(s=>!has(s)&&!none.includes(s)),[],code)}
});

// ---- The window in a language of signs: each German sentence is there, but shown as ⟦its English⟧, so that any letters
// outside of those, and not from the person's files, are a text nobody translated. Its days and numbers have no letters.
// A value and a key, {n} and [Shift], stand outside.
const sign=words=>words.split(/(\{\w+\}|\[[^\]]+\])/u).map((s,i)=>i%2||!s?s:'⟦'+s+'⟧').join('');
const signs=()=>{
 const {words,told}=wordsOf('de',read('language/de.js')),every=all=>Object.fromEntries(Object.entries(all).map(([k,v])=>[k,typeof v==='string'?sign(k.replace(/#.*/u,'')):{other:sign(k)}]));
 return "const LANGUAGE="+JSON.stringify({code:'ja',dates:'ja-JP',words:every(words),told:every(told)})+';';
};
const german=require('./scene.cjs')(plants,{'language/en.js':read('language/de.js')}),pretend=require('./scene.cjs')(plants,{'language/en.js':signs()}),english=require('./scene.cjs')(plants);
const board=require('./board.cjs')(pretend.scene),deutsch=require('./board.cjs')(german.scene),window_=require('./board.cjs')(english.scene);
// Names of programs, files and people, and what a key or a unit is called everywhere.
const NAMES=/\b(JustSearch|Tesseract|tesseract-ocr|Claude Desktop|Claude Code|Codex CLI|ffmpeg|English|Deutsch|MB|Docs|Old|Drafts|bak|id_rsa|pem|Cookies|Tax|tax-\d|pdf|Esc|SHA-256|MIT|models\.example|bekko-a8m|ppocr6-small|embeddinggemma-2|granite-speech-5|abc|sudo apt install|gtk-launch justsearch-desktop|libonnxruntime|Thunderbird|Outlook|iPhone|HEIC|h)\b|\b(?:PDF|(?:docx?|odt|xlsx|pptx|heic|jpg|eml|mbox)|DOCX?|ODT|XLSX|PPTX|JPG|EML|MBOX)\b/gu;
// A sentence can go over two pieces of text, for a line that breaks between them.
const left=at=>{
 const out=[];
 for(const n of [at,...at.all()]){
  const own=n.name==='#text'?[n.value]:[n.dataset?.tip,n.attrs['aria-label'],n.attrs.title,n.placeholder,n.attrs.placeholder];
  for(const s of own)if(s&&/[a-z]{2}/iu.test(String(s).replace(/⟦[^⟦⟧]*(?:⟧|$)|^[^⟦⟧]*⟧/gu,' ').replace(NAMES,'')))out.push(s);
 }
 return [...new Set(out)];
};
const item=(name,state,more={})=>({name,purpose:'Read English text with Tesseract.',size:5e6,licence:'MIT',source:['models.example'],state,digest:'abc',...more});
const KINDS=['ppocr6-small','bekko-a8m','embeddinggemma-2','granite-speech-5'];
const TWO=[{folder:0,name:'/h/Docs',look:'complete',last:'2026-01-01T00:00:00Z',omitted:['Drafts/']},{folder:1,name:'/h/Old',look:'complete',omitted:[]}];
const GROUPS=[['keys',['id_rsa','*.pem']],['browser data',['Cookies']]];
test('in another language nothing of the settings is left in English, however they stand',()=>{
 const seen=new Set(),clean=(s,what)=>{assert.deepEqual(left(s.panel),[],what);seen.add(s.panel.textContent)};
 const states=[{},{busy:true,run:{work:'reading'},chain:'reading',closing:'stops',files:{listed:900,waiting:{reading:30,recognition:4}}},{busy:true,run:{work:'recognition'},closing:'finishes',files:{listed:900,waiting:{reading:0,recognition:4}}},
  {busy:true,run:{work:'vectors'},closing:'goes on',meaningReady:true,files:{listed:900,waiting:{reading:0,recognition:0,vectors:7}}},{busy:true,run:{work:'looks'}},{busy:true,run:{work:'listening'}},{busy:true,run:{work:'photos'}},{chain:'soon',files:{listed:9,waiting:{reading:0,recognition:0,photos:3}}},{busy:true,run:{work:'walking'}},{busy:true,run:{work:'removing'}},
  {busy:true,rebuilding:true,run:{work:'reading'}},{chain:'mains',files:{listed:9,waiting:{reading:3,recognition:0}}},{chain:'soon',files:{listed:9,waiting:{reading:3,recognition:0}}},{work:'paused',files:{listed:9,waiting:{reading:3,recognition:0}}},
  {last:{reason:'failed'}},{last:{reason:'failed',why:'The folder check stopped early. Check your folders and try again.'}},{last:{reason:'died'}},{notice:'Another folder check is running. You can keep searching.'},{index:{found:'damaged'}},{index:{found:'missing'}},
  {canContinueRebuild:true},{last:{reason:'done',rebuild:'published'}},{pending:true},{files:{listed:900,waiting:{reading:0,recognition:0},without_text:90,failed:{'Too large':2,'Took too long':1}}},{displayError:'Settings changed elsewhere. Check the saved choices and try again.'},
  {readerWait:{pages:3,windows:false,install:{package:'tesseract-ocr',command:'sudo apt install tesseract-ocr'}},files:{listed:9,waiting:{reading:0,recognition:3}}},{global:['*.bak','id_rsa','Cookies']},{global:['*.bak','a.bak','b.bak','c.bak']},{speaks:'de',look:{appearance:'dark',larger:true,previews:false,language:'de'}}];
 for(const more of states)clean(board({folders:TWO,leftOutByDefault:GROUPS,...more}),JSON.stringify(more));
 for(const look of ['incomplete','leaving','not-seen','never','left-out'])for(const more of [{},{last:'2026-01-01T00:00:00Z'},{noLongerHere:true},{inside:true},{excluded:'Old'}])clean(board({folders:[{...TWO[0],last:null,look,...more},TWO[1]]}),look+JSON.stringify(more));
 // The four ways of searching, wherever their downloads stand.
 for(const state of ['not asked','usable','checking','damaged','missing','unusable'])for(const more of [{},{lacks:'ffmpeg'},{missing:'These language packs require Tesseract on this computer.'}]){
  const s=board({folders:TWO});s.models(KINDS.map(k=>item(k,state,more)));clean(s,state+JSON.stringify(more));
  for(const b of s.all('button').filter(b=>/Download|Languages/u.test(b.textContent))){b.click();clean(s,state+': '+b.textContent)}
 }
 for(const off of KINDS.keys()){const s=board({folders:TWO,scans:'off',meaning:'off',pictures:'off',recordings:'off'});s.models(KINDS.map((k,i)=>item(k,i===off?'usable':'not asked')));clean(s,'off')}
 {const s=board({folders:TWO,languages:['eng','deu'],languageWait:{pages:3,missing:['deu']},files:{listed:9,waiting:{reading:0,recognition:3}}});s.models([item('eng','usable'),item('deu','not asked',{purpose:'Read German text with Tesseract.'}),item('ppocr6-small','not asked')],{languageHint:'deu',systemLanguages:['eng']});clean(s,'languages');
  for(const b of s.all('button').filter(b=>/^⟦(Languages|Download)/u.test(b.textContent))){b.click();clean(s,b.textContent)}}
 // Assistants, the shortcut, the timer, and what is asked before all data is deleted.
 const assistants=fs.readFileSync(p('../../assistants.rs'),'utf8'),notice=assistants.match(/NOTICE: &str = "([^"]+)"/u)[1];
 for(const [status,message,more={}] of [['available','Not connected.'],['connected','Connected. Disconnect ends the access at once.',{can_revoke:true}],['connected','Connected. Disconnect ends the access at once.',{can_revoke:true,last_used:1.7e9}],['not-found','Not found on this computer.',{program_found:false}],['conflict','Something else in its settings is already called justsearch. It was left alone.',{can_revoke:true}],['conflict','Not connected. An earlier session still has access. Disconnect ends it.',{can_revoke:true}]])for(const receipt of [undefined,'Connected. Quit Claude Desktop and open it again. Disconnect ends the access at once.','Disconnected. Access has ended; what was already shared cannot be taken back.']){
  const s=board();s.tellAssistants({notice,assistants:[{id:'claude-desktop',name:'Claude Desktop',program_found:true,can_revoke:false,last_used:null,status,message,...more}]},{receipt});clean(s,status+message);
 }
 const HAND='In Keyboard Settings, open “Application Shortcuts”. Add this command:\n\ngtk-launch justsearch-desktop\n\nChoose keys that are free, for example Ctrl+Alt+J.';
 for(const [backend,status,message,receipt] of [['xfce','instructions',HAND],['xfce','instructions',HAND,'Your keyboard settings are opening. No key was changed. '+HAND],['kde','available','x'],['kde','registered','Ctrl+Alt+J opens JustSearch already.'],['kde','conflict','Ctrl+Alt+J is taken by another shortcut. In KDE System Settings → Keyboard → Shortcuts, add the JustSearch Desktop application and choose a free shortcut instead.']]){
  const s=board();s.tellShortcut({backend,status,message},{receipt});clean(s,backend+status);
  if(status==='instructions'){s.all('button').find(b=>b.textContent==='⟦Set up⟧').click();for(const n of s.doc.body.all().filter(n=>n.classList.contains('popup')))assert.deepEqual(left(n),[],'the way to set it up')}
 }
 for(const [state,more] of [['on',{}],['off',{}],['partial',{note:'It can’t be confirmed that this is on. Try again.'}],['unavailable',{}],['portable',{}],['off',{error:'This was changed elsewhere. Try again.'}]]){const s=board({schedule:null});for(const m of s.sent.filter(m=>m.kind==='schedule'))s.window.letter({kind:'schedule',id:m.id,state,...more});clean(s,'timer '+state)}
 {const s=board({files:{listed:9,waiting:{reading:0,recognition:0},failed:{'Too large':3}}});s.panel.querySelectorAll('button').find(b=>b.id==='open-failures').click();clean(s,'unread');s.all('button').find(b=>b.id==='unread-Too large').click();clean(s,'asked');
  s.window.letter({kind:'unread',id:s.sent.filter(m=>m.kind==='unread').at(-1).id,groups:{'Too large':{files:[{name:'tax-1.pdf',parent:'/h/Tax',full:'/h/Tax/tax-1.pdf',ticket:'q'}],more:2}}});clean(s,'its files')}
 for(const id of ['open-never','open-delete']){const s=board({folders:TWO,leftOutByDefault:GROUPS,global:['id_rsa','*.bak']});s.panel.querySelectorAll('button').find(b=>b.id===id)?.click();clean(s,id)}
 {const s=board({folders:TWO});assert.ok(s.menu(0).every(w=>/^⟦/u.test(w)),'the menu of a folder');s.run('card=setCard("help")');s.panel.querySelectorAll('button').find(b=>b.textContent==='⟦All keys⟧').click();clean(s,'the keys')}
 // Newer versions of JustSearch, known before the settings open.
 {
  const s=pretend.laid({},null);s.panel=s.els.panel;const hears=(now,more={})=>s.window.letter({kind:'updates',id:0,now:{own:'0.9.1',on:true,news:null,unanswered:false,...now},error:null,...more});
  hears({news:{version:'0.9.2',changes:{en:'x',ja:'ω'},again:true,hidden:false}});s.run("showPanel('help')");clean(s,'a newer version');assert.match(s.panel.textContent,/ω/u,'what changed, in this language');
  hears({unanswered:true});clean(s,'no answer');s.run("panel.querySelectorAll('button').find(b=>b.textContent===t('Look for a new version')).click()");clean(s,'looking');
  const said=s.panel.textContent;hears({},{id:s.sent.findLast(m=>m.kind==='updates').id,found:null});clean(s,'the newest');assert.notEqual(s.panel.textContent,said);
 }
 assert.ok(seen.size>60,'that many looks were seen: '+seen.size);
});

// The rest of the window, with files, words and people that have no letter of English: what is left is ours.
test('in another language nothing of the search, the files, the Space, the drawing and the feedback is left in English',()=>{
 const {unread,keptFile,laid}=pretend,seen=new Set();
 const clean=(s,what,raw)=>{const all=[s.run('document').body,...Object.values(s.els)];assert.deepEqual([...new Set(all.flatMap(left))].filter(w=>w!==raw),[],what);seen.add(all.map(n=>n.textContent).join())};
 const file=(s,name,more={})=>s.row('/ω/Αρχεία/'+name,{kind:'pdf',lines:[{line:9,text:'λιμάνι και θάλασσα',sourceJump:'j',matchedByte:0}],sources:[{jump:'j',line:9,page:3}],...more}),named={found_by:'name',has_record:false};
 // Results, each kind of them, and one of them chosen, opened, kept and its menu.
 const s=laid({},null);s.run('document').removeEventListener=()=>{};
 s.window.letter({kind:'spaces',current:1,trouble:null,files:[keptFile('x',{name:'Ω.pdf',parent:'/ω',full:'/ω/Ω.pdf'})],spaces:[{id:1,name:'Σπίτι'}]});
 const outcomes=['full','no-text','failed encrypted with a password','failed not a readable docx','over file-bytes','failed time bound'].flatMap(o=>[{waiting:0,failed:0},{waiting:2,failed:0},{waiting:0,failed:1},{waiting:0,failed:1,no_photo_reader:true}].map(r=>unread(o,r)));
 const rows=()=>[file(s,'Α.pdf'),file(s,'Β.pdf',{own_day:'2024-03-04',copies:['/ω/Β.pdf']}),file(s,'Γ.jpg',{kind:'picture',taken:'2025-03-02T10:00:00',near:'Αθήνα'}),file(s,'Δ.docx',{kind:'docx',found_by:'meaning'}),
  ...['waiting','not on this machine','unopened Permission denied (os error 13)','failed encrypted with a password'].map((outcome,i)=>file(s,'Ε'+i+'.odt',{...named,lines:[],outcome})),
  ...outcomes.map((o,i)=>file(s,'Ζ'+i+'.'+['pdf','jpg','heic'][i%3],{...named,lines:[],kind:i%3?'picture':'pdf',...o})),
  file(s,'Η.eml',{kind:'eml',sources:[{jump:'j',line:9,mail:{subject:'Ψωμί',from:'Άννα <α@ω>',date:'2025-03-02',number:3}}]}),file(s,'Η',{kind:'mbox',sources:[{jump:'j',line:9,mail:{subject:'Ψωμί',from:'Άννα <α@ω>',date:'2025-03-02',number:3}}]}),
  file(s,'Θ.xlsx',{kind:'xlsx',sources:[{jump:'j',line:9,cell:'7',sheet:'Φ'}]}),file(s,'Θ.pptx',{kind:'pptx',sources:[{jump:'j',line:9,slide:4,hidden:true}]})];
 for(const more of [{},{total:900,more:true},{names_searched:false},{content:{mode:'words',similar:true,corrected:[{from:'λιμανι',to:'λιμάνι'}]}}]){
  s.ask('λιμάνι '+seen.size);s.answer(rows(),more);clean(s,'results '+JSON.stringify(more));
 }
 for(let i=0;i<s.run('list.rows.length');i++){
  s.run('select('+i+')');clean(s,'chosen '+i);s.key('F10',{shiftKey:true});clean(s,'its menu '+i);s.run('Menu.close?.()');
  s.key('Enter');clean(s,'opened '+i);
  const read=s.sent.findLast(m=>m.kind==='read')?.job;
  if(read)for(const data of [{error:'This mail is no longer in the saved reading. Search again.'},{body:{lines:[{line:9,text:'λιμάνι'}],more:true,limits:{}}}]){s.window.letter({kind:'reading',id:read.id,ticket:read.ticket,...data});clean(s,'read '+i)}
 }
 for(const state of s.run('Object.keys(Item.STATES)')){s.run('became(list.rows[0],'+JSON.stringify(state)+')');clean(s,'became '+state)}
 // Nothing found, for every reason.
 for(const [told,more] of [[{}],[{busy:true}],[{pending:true}],[{index:{found:'none'}}],[{work:'paused',files:{listed:9,waiting:{reading:4,recognition:2}}}],[{},{'cut chars':1}],[{},{waiting:4,recognition:{waiting:3,failed:4}}],[{notice:'JustSearch can\'t use the saved reading of your files. Your folder choices are kept.'}]])for(const asked of ['λιμάνι','“λιμάνι θάλασσα”','λ','λιμάνι θάλασσα ψωμί']){
  s.window.letter({...s.status,...told});s.ask(asked);s.answer([],{names_searched:true,name_matches:0,content:{mode:'words',not_covered:{exact:true,folders_incomplete:0,folders_not_seen:0,...more}}});clean(s,'none '+JSON.stringify([told,more,asked]));
 }
 for(const [state,message] of [['searchError','Your files were read again. Search again for the latest results.'],['searchError','JustSearch can’t read what it saved about your files. Check that its folder can be read, then try again. Nothing was changed.']]){s.ask('λ'+message);s.window.letter({kind:state,id:s.run('list.id'),message});clean(s,message)}
 // The start page, with and without folders to suggest, and why it can't begin.
 const none={folders:[],index:{found:'none'}},suggestions={kind:'suggestions',places:[{name:'/ω/Αρχεία',label:'Documents'},{name:'/ω',label:'Home'}]};
 {const s=pretend.scene({told:none});clean(s,'start');s.window.letter(suggestions);clean(s,'suggested');s.run("stageFolders([{name:'/ω/Αρχεία',label:'Documents'}])");clean(s,'chosen');}
 // Its own words of two of them stay below, for whoever is asked for help.
 for(const problem of ['A newer version\'s data is here. This program is older.','could not read settings','What JustSearch read before can’t be found. Connect its drive, then try again.']){const s=pretend.scene({told:none});s.window.letter({kind:'blocked',message:problem});clean(s,problem,problem)}
 // The Space: cards of each state, news of an assistant, its menus, what is offered afterwards, and why it isn't saved.
 const G=2147483648,cards=['same','changed','gone','away','left-out','locked','failed'].map((state,i)=>keptFile('c'+i,{handle:'s:'+i,name:'Κ'+i+'.pdf',parent:'/ω',full:'/ω/Κ'+i+'.pdf',space:7,state,spot:{x:i*320,y:0,w:300,h:236},...i===1?{passage:{text:'λιμάνι',page:3}}:{}}));
 const space=(more={},spaces=[{id:1,name:'Σπίτι'},{id:7,name:'',by:'Claude Code',new:true},{id:G,name:'Οδηγός'}])=>({kind:'spaces',current:7,trouble:null,files:cards,spaces,undo:true,redo:true,groups:[{id:'g:1',name:'Mar 2024',space:7,cards:['s:0','s:1']},{id:'g:2',name:'',space:7,cards:['s:2']}],links:[{id:'l:1',a:'s:0',b:'s:2',space:7,word:''}],...more});
 {
  const s=laid({},null);s.window.letter({kind:'guide',space:G,scope:'γ',making:false,spots:{}});s.window.letter(space());clean(s,'the Space');
  for(const trouble of ['damaged','set-aside','newer','not-saved','too-much','unreachable']){s.window.letter({kind:'spaceTrouble',trouble});clean(s,'trouble '+trouble);assert.ok(s.els.spaceTrouble.textContent.length>20,trouble)}
  s.run("globalThis.lists=[];Menu.open=(at,items)=>{lists.push(...items.filter(Boolean).map(i=>i[0]))}");
  s.run("Space.elsewhere(['s:0'],document.createElement('i'))");
  const menu=h=>{for(const f of s.els.canvasSurface.handlers.contextmenu)f({target:{closest:()=>h?{dataset:{handle:h}}:null},clientX:1,clientY:1,preventDefault(){}})};menu(null);for(const i of cards.keys())menu('s:'+i);s.run('Surface.all()');menu('s:0');
  assert.ok(s.run('lists.length')>30,String(s.run('lists.length')));
  s.els.spaceTabs.all().filter(n=>n.name==='button').forEach(b=>b.click());clean(s,'its list');
  assert.deepEqual([...s.run('lists')].filter(w=>w&&/[a-z]{2}/iu.test(String(w).replace(/⟦[^⟦⟧]*⟧/gu,'').replace(NAMES,''))),[],'the menus');
  for(const i of [0,1]){s.run("Space.openCard('s:"+i+"')");clean(s,'open card '+i)}
  for(const error of ['This file is no longer in the Space.','There are 32 Spaces already. Remove one first.']){s.window.letter({kind:'spaceTrouble',trouble:null});s.run('Shelf.S.host.tell(told('+JSON.stringify(error)+'))');clean(s,error)}
  s.run('Draw.turn(true)');clean(s,'drawing');
  s.window.letter(space({current:G}));clean(s,'the guide');
 }
 // Feedback, from the open box to what comes of it.
 {
  const s=laid({},null);s.run('Feedback.open()');clean(s,'feedback');
  for(const error of ['Not sent. Check your internet connection and try again.','Not sent. The inbox takes no more messages today. Try again tomorrow.'])for(const kind of ['feedback','problem']){s.window.letter({kind,error,message:error,text:'α'});clean(s,error)}
 }
 // Newer versions: the question and the line. The settings have them in the test before this one.
 {
  const told={own:'0.9.1',on:null,news:null,unanswered:false},news={version:'0.9.2',changes:{en:'x',ja:'ω'},again:true,hidden:false},s=laid({},null),hears=(now,more={})=>s.window.letter({kind:'updates',id:0,now:{...told,...now},error:null,...more});
  hears();clean(s,'asked about versions');hears({on:true,news});clean(s,'a newer version');assert.match(s.els.updateLine.textContent,/ω/u,'what changed, in this language');
  for(const error of ['Couldn’t look. Check your internet connection and try again.','Couldn’t look. JustSearch needs the program curl for this.','JustSearch is already looking. Try again shortly.','Not updated: there is not enough free space on the disk. Free some space, then try again.','Couldn’t open your browser. The page is github.com/justsearch-app/justsearch/releases']){hears({},{error});clean(s,error)}
 }
 assert.ok(seen.size>120,'that many looks were seen: '+seen.size);
});

// ---- The German itself, and the function.
test('German puts numbers, names and what the native side says where they belong',()=>{
 const s=deutsch(),run=code=>s.run(code);
 assert.equal(run("many(1,'{n} file','{n} files')"),'1 Datei');assert.equal(run("many(1204,'{n} file','{n} files')"),'1.204 Dateien');assert.equal(run("many(0,'{n} file','{n} files')"),'0 Dateien');
 assert.equal(run("t('Show {n} more',{n:3})"),'3 weitere zeigen');assert.equal(run("t('Nobody wrote {x} yet',{x:1})"),'Nobody wrote 1 yet','what is missing shows in English');
 assert.equal(run("t('Read',null,'done')"),'Gelesen');assert.equal(run("listed(['a','b','c'])"),'a, b und c');
 assert.equal(run("told('Ctrl+Alt+J is taken by another shortcut. Nothing was changed. No key was changed.')").includes('Es wurde nichts geändert.'),true,'the longer sentence before the shorter');
 assert.equal(run("told('exit status: 1 (Permission denied)')"),'exit status: 1 (Permission denied)','an unknown one stays');assert.equal(run("told('')"),'');
 assert.equal(run("Commands.key('original')"),'Strg + Eingabe');assert.equal(run("Commands.tip('settings')"),'Einstellungen (Strg + ,)');assert.equal(run("Commands.aloud(Commands.key('folder'))"),'Control+Shift+O');
 assert.equal(run("Commands.is('original',{key:'Enter',ctrlKey:true})"),true,'the key itself is the same');assert.equal(run('longDay.format(new Date(2025,2,14))'),'14. März 2025');
});
test('the examples of the help and the drawings speak of the same things in German',()=>{
 const {words}=wordsOf('de');
 for(const [small,large,claim] of [['birth certificate','Birth certificate','“Birth certificate” finds it on a scanned page, or in a photo of one.'],['heating costs','','“Heating costs” also finds an energy bill that never uses those words.'],['snowy mountains','','“Snowy mountains” finds the photo or video, whatever the file is called.'],['see you Friday','','“See you Friday” finds the voice message in which somebody says it.']]){
  if(large)assert.equal(words[large].toLowerCase(),words[small]);assert.equal(words[claim].match(/„([^“]+)“/u)[1].toLowerCase(),words[small].toLowerCase());
 }
 assert.ok(!words['“Heating costs” also finds an energy bill that never uses those words.'].slice(14).includes('Heizkosten'));assert.ok(words['Energy bill 2025'].startsWith('Gasrechnung')&&words['“Heating costs” also finds an energy bill that never uses those words.'].includes('Gasrechnung'));
 assert.match(words['“car insurance”'],/^„\S+ \S+“$/u,'words that stand together are two');
});

// ---- Choosing one.
const choose=(s,to)=>{const n=s.panel.all().find(n=>n.id==='language');n.value=to;n.onchange();return n},anew=s=>s.sent.filter(m=>m.kind==='anew').length;
const LOOK={appearance:'system',larger:false,previews:true};
test('another language is saved, and the page then asks once to come again',()=>{
 const s=window_({speaks:'en'}),row=choose(s,'de');assert.deepEqual(row.all().filter(n=>n.name==='option').map(n=>n.textContent),['Automatic','English','Deutsch']);
 assert.equal(s.applies().at(-1).display.look.language,'de');assert.equal(anew(s),0,'not before it is saved');
 s.tell({speaks:'de',look:{...LOOK,language:'de'}});s.saved();assert.equal(anew(s),1);s.tell({speaks:'de',look:{...LOOK,language:'de'}});assert.equal(anew(s),1);
 // The language it has already: nothing comes again.
 const same=window_({speaks:'en'});choose(same,'en');same.tell({speaks:'en',look:{...LOOK,language:'en'}});same.saved();assert.equal(anew(same),0);
 // Refused: it stays.
 const no=window_({speaks:'en'});choose(no,'de');no.window.letter({kind:'applied',id:no.run('saving'),saved:0,error:'x'});assert.equal(anew(no),0);
 // Chosen in another window: this one goes on as it is.
 const other=window_({speaks:'en'});other.tell({speaks:'de',look:{...LOOK,language:'de'}});other.run('closePanel()');assert.equal(anew(other),0);
});
test('what is held until the settings close is saved before the page comes again',()=>{
 const s=window_({speaks:'en',folders:TWO});s.menu(1,'Remove');const row=choose(s,'de');assert.match(s.card('look').textContent,/Changes when you close settings/);
 s.tell({speaks:'de',folders:TWO,look:{...LOOK,language:'de'}});s.saved();assert.equal(anew(s),0,'the removal is still held');assert.ok(row);
 s.run('closePanel()');assert.deepEqual(s.applies().at(-1).changes.map(c=>c.op),['remove']);assert.equal(anew(s),0,'and now on its way');
 s.saved();assert.equal(anew(s),1);
});
test('words typed for a rule and not entered yet wait with the language until the settings close, or are entered first',()=>{
 for(const entered of [true,false]){
  const s=window_({speaks:'en',folders:TWO}),box=()=>s.named('Change what is never read').box,field=()=>box().querySelector('input');
  s.press('Change what is never read');field().value='half.tmp';choose(s,'de');assert.match(s.card('look').textContent,/Changes when you close settings/);
  s.tell({speaks:'de',folders:TWO,look:{...LOOK,language:'de'}});s.saved();assert.equal(anew(s),0,'the words would be lost');assert.equal(field().value,'half.tmp');
  if(entered){s.press('Leave out',box());assert.equal(anew(s),0,'on its way');s.window.letter({kind:'applied',id:s.applies().at(-1).id,saved:1})}else s.run('closePanel()');
  assert.equal(anew(s),1);
 }
});
test('come again in another language, the settings stand open where they were, closed ones stay closed, and nobody speaks of a restart',()=>{
 const come=session=>{const s=english.scene();s.run("globalThis.opened=[];const was=showPanel;showPanel=c=>opened.push(c)");s.window.letter({kind:'session',after:9,resumed:true,view:null,covers:true,heavy:null,...session});s.window.letter({...s.status,speaks:'en'});s.window.letter({...s.status,speaks:'en'});return [s.run('opened.join()'),s.els.message.textContent]};
 assert.deepEqual(come({anew:true,settings:true}),['look','']);assert.deepEqual(come({anew:true,settings:false}),['','']);
 const [open,words]=come({anew:false,settings:true});assert.equal(open,'');assert.match(words,/^The window restarted/);
});
