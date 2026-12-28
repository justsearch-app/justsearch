'use strict';
// One item, wherever it stands: a file, a photo, a mail, a passage. What is said about it (its name, its kind, its day,
// the lines found), what can be done with it and in which order, and the words for what became of it. Owner: shared.
// It knows no list and no Space: a result list says what it asked (asking), and whoever offers actions brings them.
let theSearch=()=>({question:'',pattern:null,little:null,rows:[]});
// The results are being asked something: gives the question, its pattern for marks, its little words and the rows there.
const asking=tells=>{theSearch=tells};
// What several of the sentences below are made of: the words of a text, whether it holds what was searched,
// a name without its ending, and a line as its file shows it (a Word heading is saved with its hash).
// A locked file is told alike everywhere: what stands there (views/why.rs says the same) and the sentence for pointing.
const LOCKED=[t('Locked with a password'),t('JustSearch can’t open it, so its words can’t be found.')];
const toldOf=text=>text?.startsWith('Locked with a password')?LOCKED:[told(text),''];
const wordsIn=text=>text.match(/[\p{L}\p{N}]+/gu)||[];
const holdsFound=text=>{const re=theSearch().pattern;return !!re&&text.search(re)>=0};
const stemOf=name=>name.replace(/\.[^.]+$/u,'');
const plainLine=(row,text)=>row.kind==='docx'?compact(text).replace(/^#+ /u,''):compact(text);
// The place in its file a line was read at.
const sourceOf=(row,line)=>(row.sources||[]).find(s=>s.jump===line.sourceJump);
// Of a mail: who it is from, without the address, the day it was sent, and what it is about.
const senderName=from=>{const f=String(from||'');return f.replace(/\s*<[^>]*>\s*$/,'').trim()||f.replace(/^<|>$/g,'').trim()};
const mailDay=d=>/^\d{4}-\d{2}-\d{2}$/.test(d||'')?dateLabel(d+'T12:00:00'):'';
const subjectOf=m=>compact(m.subject)||t('(no subject)');
// A day as people write it: "22 December 2026".
const longDay=new Intl.DateTimeFormat(LANGUAGE.dates,{day:'numeric',month:'long',year:'numeric'});
function dateLabel(raw){
 const d=raw?new Date(raw):null;
 return d&&Number.isFinite(+d)?longDay.format(d):'';
}
// Whether the search names the year or the month of this day.
const monthNames=['en','de'].flatMap(l=>['long','short'].map(month=>Array.from({length:12},(_,i)=>
 new Intl.DateTimeFormat(l,{month}).format(new Date(2026,i,15)).replace('.','').toLocaleLowerCase())));
function askedDay(raw,words=theSearch().question){
 const d=raw?new Date(raw):null,clue=deskClues.applied();if(!d||!Number.isFinite(+d))return false;
 if(clue.start||clue.end||clue.newest)return true;
 const said=wordsIn(String(words||'').toLocaleLowerCase());
 const years=said.filter(w=>/^(19|20)\d\d$/.test(w)),months=said.map(w=>monthNames.find(m=>m.includes(w))?.indexOf(w)).filter(i=>i!==undefined);
 return years.length+months.length>0&&(!years.length||years.includes(String(d.getFullYear())))&&(!months.length||months.includes(d.getMonth()));
}
// The day a photo was taken, as its camera noted, comes before the day its file was changed.
const takenLabel=row=>row.taken?dateLabel(row.taken+'T12:00:00'):'';
const dayOf=row=>takenLabel(row)||dateLabel(row.changed);
// In a list by days: the day this row stands by. Its own, where it has one and that is in the days asked for;
// else the day it was changed, and that is said. A mailbox never stands by a change: only its mails have days.
function listedDay(row){
 const clue=deskClues.applied(),own=row.dated?.days[0];if(!clue.start&&!clue.end&&!clue.newest)return null;
 if(own&&(!clue.start||own>=clue.start)&&(!clue.end||own<=clue.end))return {own:true,said:dateLabel(own+'T12:00:00')};
 if(mailbox(row))return {own:false,said:mailSubject(row)===null?'':t('No date')};
 const day=dateLabel(row.changed);return {own:false,said:day&&t('Changed {day}',{day})};
}
// The day a file is of, where its name doesn't say it; both of them where it reads two ways: "9 June or 6 September
// 2014". That of a photo or of a mail its row shows is said in their own words.
function writtenDay(row,mail){
 const days=(row.taken||mail?.date||row.dated?.named?[]:row.dated?.days||[]).map(d=>dateLabel(d+'T12:00:00')).filter(Boolean),[a,b]=days;
 return b?t('{a} or {b}',{a:a.slice(-5)===b.slice(-5)?a.slice(0,-5):a,b}):a||'';
}
function photoWords(row){
 const day=takenLabel(row);
 return day&&row.near?t('Taken {day} near {place}',{day,place:row.near}):day?t('Taken {day}',{day}):row.near?t('Taken near {place}',{place:row.near}):'';
}
// One mail of a mailbox: subject, the sender's name (else address) and the day it was sent.
const mailCue=m=>t('Mail: {mail}',{mail:[subjectOf(m),senderName(m.from),mailDay(m.date)].filter(Boolean).join(', ')});
function localMoment(raw){
 const date=dateLabel(raw);if(!date)return '';
 const d=new Date(raw),two=n=>String(n).padStart(2,'0');
 return date+', '+two(d.getHours())+':'+two(d.getMinutes());
}
// A currency the question names is marked in each of its spellings, so the
// line "Total 47.00 EUR" shows at a glance why "47 euro" found it.
const currencies=[['€','eur','euro','euros','eura'],['$','usd','dollar','dollars'],['£','gbp','pound','pounds'],['chf','franken']];
// Quoted and partial clues are hints for emphasis only, never a second search engine.
// Little words ("the", "von") beside others say nothing about a file and stay unmarked; the
// search says which ones they are.
function regexFor(q,little=theSearch().little){
 const words=[...new Set((q.match(/[\p{Letter}\p{Number}]+/gu)||[]).filter(s=>s.length<90&&!little?.has(s.toLocaleLowerCase())))].slice(0,20);
 if(!words.length)return null;
 const lower=new Set(words.map(w=>w.toLocaleLowerCase()));
 const money=words.some(w=>/^\p{Number}+$/u.test(w))?currencies.filter(g=>g.some(w=>lower.has(w)||!/\p{Letter}/u.test(w)&&q.includes(w))).flat():[];
 const all=[...new Set([...words,...money])].sort((a,b)=>b.length-a.length);
 const re=new RegExp(all.map(w=>w.replace(/[$]/g,'\\$&')).join('|'),'giu');
 // Numbers and currencies count only whole: 47 is not marked inside 847.
 re.whole=new Set([...words.filter(w=>/^\p{Number}+$/u.test(w)),...money.filter(w=>!lower.has(w)&&/\p{Letter}/u.test(w))].map(w=>w.toLocaleLowerCase()));
 return re;
}
function partOfLonger(text,m,re){
 const w=m[0].toLocaleLowerCase(),before=text[m.index-1]||'';
 // The search finds words by their beginning, or by the end of a long one: "vertrag" is marked in
 // "Mietvertrag", but "rent" not in "current". A capital begins a word of its own ("getRent").
 if(w.length<5&&/^\p{Script=Latin}/u.test(w)&&/\p{Script=Latin}/u.test(before)&&!(/\p{Lu}/u.test(m[0][0])&&/\p{Ll}/u.test(before)))return true;
 if(!re.whole?.has(w))return false;
 const near=/^\p{Number}+$/u.test(w)?/\p{Number}/u:/[\p{Letter}\p{Number}]/u;
 return near.test(text[m.index-1]||'')||near.test(text[m.index+m[0].length]||'');
}
// Names often differ only at their end ("… 2023.pdf", "… 2024.pdf"). Where a name must be
// cut, cut it before its last part, so that part stays visible.
function nameEnd(name){
 const m=name.match(/[\s_\-][^\s_\-]+$/);
 if(m&&m[0].length<=16&&name.length-m[0].length>=4)return m[0];
 // A long name without a natural end keeps its last letters.
 return name.length>24?Array.from(name).slice(-10).join(''):'';
}
function keepNameEnd(topic,name){
 const end=nameEnd(name);if(!end)return;
 const head=make('span','nameHead'),tail=make('span','nameTail');
 let left=name.length-end.length;
 for(const n of [...topic.childNodes]){
  const text=n.textContent;
  if(left<=0){tail.append(n);continue}
  if(text.length<=left){head.append(n);left-=text.length;continue}
  const piece=t=>n.name==='#text'||n.nodeType===3?t:make('mark','',t);
  head.append(piece(text.slice(0,left)));tail.append(piece(text.slice(left)));left=0;
 }
 topic.replaceChildren(head,tail);topic.classList.add('keepEnd');
}
function paint(text,re=theSearch().pattern){
 const f=document.createDocumentFragment();
 if(!re){f.append(text);return f}
 let start=0,done=0;
 for(const m of text.matchAll(re)){
  if(partOfLonger(text,m,re))continue;
  f.append(text.slice(start,m.index),make('mark','',m[0]));
  start=m.index+m[0].length;
  if(++done===36)break;
 }
 f.append(text.slice(start));
 return f;
}
const wordsShown = row => row.evidenceQuery??row.query??theSearch().question;
// The number 47 is in "47.00" but not in "847".
function holdsTerm(text,t){
 if(!/^\p{Number}+$/u.test(t))return text.includes(t);
 for(let at=text.indexOf(t);at>=0;at=text.indexOf(t,at+1))
  if(!/\p{Number}/u.test(text[at-1]||'')&&!/\p{Number}/u.test(text[at+t.length]||''))return true;
 return false;
}
function evidence(row){
 const lines=(row.lines||[]).filter(l=>compact(l.text));
 const cited=new Set((row.sources||[]).map(s=>s.line));
 const terms=wordsIn(wordsShown(row)).slice(0,20).map(s=>s.toLocaleLowerCase());
 // A row already shows the name, its folder and the saved title. A searched word standing there
 // counts less in a line (a number least so), and a line that says little else (a heading above
 // "Total due 450.00", the customer's name) less still.
 const shown=(compact(row.file?.name)+' '+folderTail(row)+' '+compact(row.title)).toLocaleLowerCase();
 const worth=new Map(terms.map(t=>[t,holdsTerm(shown,t)?(/^\p{Letter}{1,3}$/u.test(t)?.05:/\p{Number}/u.test(t)?.5:.4):1]));
 const repeats=text=>{const w=wordsIn(text);return w.length>0&&w.filter(t=>holdsTerm(shown,t)).length*4>=w.length*3};
 let best,score=-1,hiddenCell=null;
 const cellAt=l=>(row.sources||[]).find(s=>s.jump===l.sourceJump&&s.sheet&&s.cell);
 // A searched word naming the sheet ("strom 2025" and a sheet "2025") tells equal rows of two sheets apart.
 const sheetOf=l=>compact(sourceOf(row,l)?.sheet).toLocaleLowerCase();
 // A line in a mail's attachment: the row names the mail, so between equal lines the attachment's
 // tells where the words stand. Its name heading says no more than the place does.
 const attachmentOf=l=>compact(sourceOf(row,l)?.attachment);
 for(const line of lines){
   const text=compact(line.text).toLocaleLowerCase(),sheet=sheetOf(line),inside=attachmentOf(line);
   const named=sheet&&sheet!==text?terms.reduce((s,t)=>s+(holdsTerm(sheet,t)&&!holdsTerm(text,t)?worth.get(t)*.5:0),0):0;
   const heading=inside&&inside.toLocaleLowerCase()===text;
   const n=(Number.isInteger(line.matchedByte)?100:0)+terms.reduce((s,t)=>s+(holdsTerm(text,t)?worth.get(t):0),0)*(repeats(text)||heading?.15:1)+named+(cited.has(line.line)?.05:0);
   // Compare two complete occurrences of the same searched cell value only.
   // Preserve the usual ordering for ties between visible cells.
   if(n>score||n===score&&inside&&!heading&&best&&!attachmentOf(best)){best=line;score=n;hiddenCell=null}
   else if(n===score&&best?.exactCell&&line.exactCell&&best.sourceVisibility==='hidden'&&!line.sourceVisibility&&cellAt(line)){
     const twin=cellAt(best);if(twin){hiddenCell=twin;best=line}
   }
 }
 const src=best?sourceOf(row,best):row.sources?.[0];
 const extra=src?.mail?mailCue(src.mail):src?.attachment?t('In attachment {name}',{name:compact(src.attachment)}):src?.scan_label?t('Scan {name}, page {page}',{name:src.scan_label,page:src.scan_page}):src?.page?t('Page {page}',{page:src.page}):src?.slide?t('Slide {slide}',{slide:src.slide}):src?.cell?(hiddenCell?t('Saved cell {cell}, {sheet}',{cell:src.cell,sheet:src.sheet}):[src.sheet,src.cell].join(', ')):
   src?.members?.length?src.members.map(e=>t('{name}, entry {entry}',{name:e.name,entry:e.entry})).join(' / '):'';
 return {best,src,extra,hiddenCell};
}
// Keep the original words, including punctuation inside a filename or quoted clue.
function spokenClues(fields){
 return fields.filter(Boolean).reduce((out,field)=>out+(out?(/[.!?…:;。！？]$/u.test(out)?' ':'. '):'')+field,'');
}
function labelFor(row){
 const file=row.file;
 const ev=evidence(row);
 const date=dayOf(row);
 // The identity is never guessed from a heading or the first line of text.
 // In particular a scanner's title is not the name someone will open.
 const topic=file.name,stem=stemOf(topic);
 const title=compact(row.title);
 const said=plainLine(row,ev.best?.text);
 const worded=!!said;
 // A saved title that is already the excerpt shown, or part of the name, is not said twice.
 const detail=title&&title!==topic&&title!==stem&&title!==said&&!stem.toLocaleLowerCase().includes(title.toLocaleLowerCase())&&title.length<=110?title:'';
 const kind=fileKind(row.kind);
 // Another row on the page quoting the very same line: the engine's line that tells this file
 // from its look-alikes goes first ("Hausratversicherung … Lindenversicherung AG"). Otherwise a
 // line holding only the asked words brings what follows it.
 const own=said&&row.own&&compact(row.own)!==said&&sameQuote(row,said)?compact(row.own):'';
 let lead=said&&!own?said+following(row,ev.best,said):said;
 if(row.alike)lead=[t('Looks like it'),photoWords(row)].filter(Boolean).join('. ');
 if(!lead)lead=row.found_by==='meaning'?t('Found by meaning'):row.opening?.text&&!row.near&&!row.taken?nameOnly(row):photoWords(row)||nameOnly(row);
 const wrapped=wrappedClue(row,ev.best);
 // Files named alike ("Bedienungsanleitung.pdf", "Bedienungsanleitung(1).pdf") are told apart by their first line
 // when it differs: the product, the sender or the title a person remembers.
 const first=twinsFirstLine(row,ev.best);
 if(first&&lead&&!wrapped)lead=first+' … '+lead;
 else if(own&&!wrapped)lead=own+' … '+lead;
 const bits=[];
 if(wrapped?.pages)bits.push(t('Pages {a} and {b}',{a:wrapped.pages[0],b:wrapped.pages[1]}));
 else if(ev.extra)bits.push(ev.extra);
 if(ev.best?.sourceVisibility==='mixed')bits.push(t('With hidden text'));
 else if(ev.best?.sourceVisibility==='hidden'){
  bits.push(slideExcerptPlace(row,ev.best)||t('From hidden text'));
 }
 if(row.copies?.length)bits.push(many(row.copies.length+1,'{n} copy','{n} copies'));
 if(row.seen===false||row.folder_seen===false||row.representative?.seen===false||row.representative?.folder_seen===false)bits.push(t('Not seen at the last check'));
 // The reader also looked at photos without words. Only words it gave are 'scanned'.
 if(row.recognized_by&&(worded||row.opening?.text))bits.push(t('Scanned'));
 const mail=mailRow(row,ev);
 if(mail)return {topic:mail.topic,detail:'',kind,lead:mail.lead,date:mail.date||date,when:mail.when||row.changed,phrase:[mail.phrase,...bits.filter(b=>b!==ev.extra)].filter(Boolean).join(', '),ev,worded,wrapped:null,mail};
 return {topic,detail,kind,lead,date,when:row.taken?row.taken+'T12:00:00':row.changed,phrase:bits.join(', '),ev,worded,wrapped};
}
// A file of many mails, each read as a message of its own: a mailbox, an Outlook data file.
function mailbox(row){return row?.kind==='mbox'||row?.kind==='pst'}
// A quoted line that holds nothing beyond the asked words ("Rechnung", "Lebenslauf") tells the
// person nothing she did not type: what follows it in the paper comes along, its next lines that
// hold something, about as long as a line. The place and the jump stay the quoted line's.
function following(row,best,said){
 if(!best||mailbox(row))return '';
 const terms=wordsIn(wordsShown(row)).map(t=>t.toLocaleLowerCase());
 const words=wordsIn(said.toLocaleLowerCase());
 if(!words.length||!terms.length||!words.every(w=>terms.some(t=>holdsTerm(w,t))))return '';
 let tail='';
 for(const l of (row.lines||[]).filter(l=>l.line>best.line&&l.line<=best.line+6).sort((a,b)=>a.line-b.line)){
   // A title saved twice ("Lebenslauf", then "Lebenslauf") says nothing the first time did not.
   const t=plainLine(row,l.text);if(!t||t===said||tail.split(' … ').includes(t))continue;
   if(tail&&said.length+tail.length+t.length>90)break;
   tail+=' … '+t;
   if(tail.split(' … ').length>2)break;
 }
 return tail;
}
function sameQuote(row,said){
 return theSearch().rows.some(r=>r!==row&&r.file?.full!==row.file.full&&r.found_by!=='name'&&plainLine(r,evidence(r).best?.text)===said);
}
const twinStem=name=>stemOf(String(name||'')).replace(/(\s*\(\d+\)|\s*[-_ ]\s*(kopie|copy|\d+))+$/iu,'').trim().toLocaleLowerCase();
function twinsFirstLine(row,best){
 const stem=twinStem(row.file.name);if(!stem)return '';
 const twins=theSearch().rows.filter(r=>r!==row&&r.file?.full!==row.file.full&&twinStem(r.file.name)===stem);
 if(!twins.length)return '';
 const firstOf=r=>compact((r.lines||[]).find(l=>l.line===1)?.text);
 const mine=firstOf(row);
 if(!mine||mine===compact(best?.text)||mine.length>90||twins.some(t=>firstOf(t)===mine))return '';
 return mine;
}
// A mail in a mailbox is known by its subject, its sender and the day it was sent; the mailbox's
// own name ("Inbox") and the day the mailbox file last changed say little about which mail it is.
// So is a mail saved as a file of its own: its file name is mostly a date and a number. Asked for
// by that name, it keeps it.
function savedMail(row){
 const subject=compact(row.title);
 if(row.kind!=='mail'&&row.kind!=='msg'||!subject||/^From: /u.test(subject)||row.found_by==='name')return null;
 const texts=(row.lines||[]).map(l=>compact(l.text));
 if(holdsFound(row.file.name)&&![subject,...texts].some(holdsFound))return null;
 const head=texts.map(t=>/^From: (.+?)(?: · (\d{4}-\d{2}-\d{2}))?$/u.exec(t)).find(Boolean);
 return {subject,from:head?.[1],date:head?.[2]};
}
// The name a mail's row goes by; of any other file nothing.
function mailSubject(row){
 const m=savedMail(row)||(mailbox(row)?evidence(row).src?.mail:null);
 return m?subjectOf(m):null;
}
// The word a line was found by, lower-cased.
function wordAt(l){
 const rest=new TextDecoder().decode(new TextEncoder().encode(l.text||'').slice(l.matchedByte));
 return /^[\p{L}\p{N}]+/u.exec(rest)?.[0].toLocaleLowerCase();
}
function mailRow(row,ev){
 const saved=savedMail(row),m=saved||(mailbox(row)?ev.src?.mail:null);
 if(!m)return null;
 const sender=senderName(m.from),day=mailDay(m.date);
 const own=(row.lines||[]).filter(l=>(saved||sourceOf(row,l)?.mail?.number===m.number)&&compact(l.text));
 const subject=compact(m.subject),said=t=>{const c=compact(t);return c===subject||/^From: /u.test(c)};
 // Other mails of this mailbox that hold the words too, in the order the search gave them.
 const others=[];
 for(const s of row.sources||[])if(s.mail&&s.mail.number!==m.number&&!others.some(o=>o.number===s.mail.number))others.push(s.mail);
 // A line of the mail itself only when it holds a searched word: "Hallo Mara," tells nothing.
 // Nor does one that holds only a little word of the question ("when is the …").
 const asked=l=>holdsFound(compact(l.text))||Number.isInteger(l.matchedByte)&&!row.little?.has(wordAt(l));
 const idle=ev.best&&Number.isInteger(ev.best.matchedByte)&&!asked(ev.best);
 const body=idle||said(ev.best?.text)?own.find(l=>!said(l.text)&&asked(l)):ev.best;
 let lead=body?compact(body.text):'';
 if(others.length){
   const other=subjectOf(others[0]),also=others.length>1?many(others.length-1,'Also here: {mail} and {n} more mail','Also here: {mail} and {n} more mails',{mail:other}):t('Also here: {mail}',{mail:other});
   // The line that holds her words is the evidence; the other mail is an extra, cut first.
   lead=lead?lead+' — '+also:also;
 }
 const attachment=body&&body===ev.best?compact(ev.src?.attachment):'';
 return {topic:subjectOf(m),sender,lead:lead||(sender&&t('From {person}',{person:sender})),date:day,when:day&&m.date+'T12:00:00',
   phrase:[sender&&t('From {person}',{person:sender}),attachment&&t('In attachment {name}',{name:attachment})].filter(Boolean).join(', '),number:m.number,others:others.length};
}
// A place belongs to this saved excerpt, not to the deck or every word on its slide.
function slideExcerptPlace(row,line){
 if(row.kind!=='pptx'||line?.sourceVisibility!=='hidden')return '';
 return line.slideExcerpt==='notes-or-comments'?t('From notes or comments'):
   line.slideExcerpt==='skipped-slide'?t('From a skipped slide'):'';
}
// The reading takes a broken PDF for one without words; that no picture of it can be drawn tells
// them apart. The large side says the same of it.
const HARMED=t('This file can’t be shown. It may be damaged.');
const harmed=new Set(),versionOf=row=>JSON.stringify([row.file.identity,row.file.version??row.ticket]);
// Whether what is said about it changed with this.
function drawnOrNot(row,data){
 if(row.kind!=='pdf'||(row.opening?.outcome||row.outcome)!=='no-text'||row.opening?.recognition?.waiting)return false;
 const key=versionOf(row),was=harmed.has(key);
 if(data.image)harmed.delete(key);
 else if(data.lost==='broken')harmed.add(key);
 while(harmed.size>200)harmed.delete(harmed.values().next().value);
 return harmed.has(key)!==was;
}
const noPhotoReader=t('JustSearch can’t show iPhone photos (HEIC) on this computer. Found by name and date only.');
// A recording waits to be heard only where the speech model is here; one that nothing decodes waits for nothing.
const unheard=row=>!!row.opening?.unheard&&Progress.kinds(status).some(k=>k.kind==='listening'&&k.left&&k.able);
function nameOnly(row){
 if(harmed.has(versionOf(row)))return HARMED;
 const o=row.opening,x=o?.outcome||row.outcome||'';
 if(unheard(row))return t('Not read yet. Found by name so far.');
 if(o?.text)return t('Begins “{words}”',{words:o.text});
 if(o?.recognition?.no_photo_reader)return noPhotoReader;
 if(o?.recognition?.waiting)return t('This scan is not read yet. Found by name so far.');
 if(o?.recognition?.failed)return t('This scan could not be read. Found by name only.');
 if(row.kind==='video')return t('Found by name');
 if(x)switch(x){
  case 'full':return t('Found by name or folder');
  case 'waiting':return t('Not read yet. Found by name so far.');
  case 'no-text':return t('No readable words. Found by name only.');
  case 'unread-kind':return row.file?.plays?t('Found by name'):t('This file type is found by name only.');
  case 'not on this machine':return t('Not stored on this computer. Found by name only.');
  case passwordOutcome:return LOCKED.join('. ');
 }
 if(x.startsWith('unopened reading'))return /document reader/u.test(x)?t('Not read yet: the reader couldn’t start. Found by name so far.'):t('Not read yet. Found by name so far.');
 if(/^failed (not a readable |the file is cut short)/u.test(x))return HARMED;
 if(x.startsWith('unopened '))return t('Could not be opened. Found by name only.');
 // Say plainly when a file is past a reading bound, so a large mailbox doesn't look damaged.
 if(/^over (file|memory)-bytes$/u.test(x))return t('Too large to read its words. Found by name only.');
 if(/^(failed |over |died$)/u.test(x))return t('Could not be read. Found by name only.');
 return row.has_record===false?t('Found by name or folder. Its words were not read.'):t('Found by name or folder');
}
// Describe a stored format, not a capability inferred from an arbitrary extension.
function fileKind(kind){
 switch(kind){
  case 'pdf':return 'PDF';
  case 'doc':case 'docx':case 'odt':case 'rtf':case 'pages':return t('Document');
  case 'xls':case 'xlsx':case 'ods':case 'csv':case 'tsv':case 'numbers':return t('Table');
  case 'ppt':case 'pptx':case 'odp':case 'keynote':return t('Slides');
  case 'mail':case 'mbox':case 'pst':case 'msg':return t('Mail');
  case 'picture':return t('Image');case 'video':return t('Video');case 'sound':return t('Recording');case 'epub':return t('Book');case 'zip':return t('Archive');
  case 'text':return t('Text');case 'html':return t('Web');case 'code':case 'json':return t('Code');
  case 'onenote':return t('Notes');
  default:return t('File');
 }
}
// As many parent folders as tell this file from others of the same name in the list.
const foldersOf=file=>(file.parent||'').split(/[\\/]/u).filter(Boolean);
const plainly=s=>s.normalize('NFC').replace(/\p{Cf}/gu,'').replace(/\s+/gu,' ').trim();
const endsLike=(folders,parts)=>parts.every((v,i)=>plainly(v)===plainly(folders[folders.length-parts.length+i]||''));
function foldersApart(file,others,whole=true){
 const parts=foldersOf(file),far=others.map(foldersOf);let n=1;
 // A folder named only by a number ("2026", "03") reads like a date beside one: name its parent too.
 if(whole)while(n<parts.length&&/^[\d\s._-]+$/u.test(parts.at(-n)))n++;
 while(n<parts.length&&far.some(o=>endsLike(o,parts.slice(-n))))n++;
 return parts.slice(-n);
}
const folderTail=row=>foldersApart(row.file,theSearch().rows.filter(r=>r!==row&&r.file.name===row.file.name).map(r=>r.file)).join(' / ')||row.file.parent||'';
function namedResult(row,f,folder){
 const w=f.wrapped;
 const cells=f.ev?.best?.cellRowClue;
 const excerpt=w?(w.pages?t('{first}; page {page}: {next}',{first:w.lines[0],page:w.pages[1],next:w.lines[1]}):t('{first}; next line: {next}',{first:w.lines[0],next:w.lines[1]})):cells?cells.map(([c,v])=>t('Cell {cell}: {value}',{cell:c,value:compact(v)})).join('; '):f.lead;
 // Its lead may say the day already.
 const date=f.date&&!(row.taken&&excerpt.includes(f.date))&&(f.mail?.date?t('Sent {day}',{day:f.date}):row.taken?t('Taken {day}',{day:f.date}):t('Changed {day}',{day:f.date}));
 const own=writtenDay(row,f.mail);
 return spokenClues([f.topic,f.kind,excerpt,f.detail,folder,f.phrase,own&&t('Dated {day}',{day:own}),date,row.file.full]);
}
// Narrower than the search grammar: the row can prove two whole, simple
// words on adjacent physical lines. Never turn partial or mixed quotes into a pair.
function quotedCluePair(query){
 const q=query.trim(),open=q[0],close={'"':'"','“':'”','„':'“','«':'»'}[open];
 if(!close||q.length<2||!q.endsWith(close))return null;
 let body=q.slice(1,-1);
 if(open!=='"')body=body.trim().replace(/[\u00a0\u202f]/gu,' ');
 return body.match(/^([\p{L}\p{N}][\p{L}\p{M}\p{N}]{0,39})[ \t]+([\p{L}\p{N}][\p{L}\p{M}\p{N}]{0,39})$/u);
}
// Keep a real line break visible when both halves of a short quoted clue were
// cited. A nearby sentence, page, hidden span, or clipped fragment is not proof.
function wrappedClue(row,best){
 const zip=row.kind==='zip',picture=row.kind==='picture'&&/\.tiff?$/i.test(row.file.name);
 if((row.kind!=='text'&&!zip&&!picture)||row.found_by!=='words'||!Number.isInteger(best?.matchedByte))return null;
 const pair=quotedCluePair(wordsShown(row));
 if(!pair)return null;
 // Compare canonically equivalent letters, but keep the author's bytes for the anchor and display.
 const canon=word=>word.toLocaleLowerCase().normalize('NFC');
 const firstWord=canon(pair[1]),secondWord=canon(pair[2]);
 const sameLine=(best.text.match(/[\p{L}\p{M}\p{N}]+/gu)||[]).map(canon);
 if(sameLine.some((word,i)=>word===firstWord&&sameLine[i+1]===secondWord))return null;
 const byteLength=text=>new TextEncoder().encode(text).length;
 const direct=l=>l&&!l.sourceVisibility&&l.offset==null&&(row.sources||[]).find(s=>
   s.jump===l.sourceJump&&s.line===l.line&&s.slide==null&&s.cell==null&&
   (picture?Number.isSafeInteger(s.page)&&s.page>0&&typeof s.jump==='string'&&s.jump.length>0&&
      s.scan_page==null&&s.scan_label==null&&s.member_line==null:s.page==null)&&
   (zip?typeof s.jump==='string'&&s.jump.length>0&&s.scan_page==null&&s.scan_label==null&&
      Number.isSafeInteger(s.member_line)&&s.member_line>0&&Array.isArray(s.members)&&s.members.length>0&&
      s.members.every(m=>typeof m.name==='string'&&m.name.length>0&&Number.isSafeInteger(m.entry)&&m.entry>0)&&
      /\.txt$/i.test(s.members.at(-1).name):!s.members?.length));
 const previous=row.lines.find(l=>l.line===best.line-1),next=row.lines.find(l=>l.line===best.line+1);
 for(const [left,right] of [[previous,best],[best,next]]){
   if(!left||!right)continue;
   const a=direct(left),b=direct(right);
   if(!a||!b||![1,2].includes(b.from_byte-a.to_byte)||(picture&&b.page<a.page))continue;
   // An archive-name heading is not a line of its member. Duplicate names can
   // belong to different entries, including at a higher level of a nested ZIP.
   if(zip&&(a.member_line+1!==b.member_line||a.members.length!==b.members.length||
      !a.members.every((m,i)=>m.entry===b.members[i].entry&&m.name===b.members[i].name)))continue;
   const x=left.text.trimEnd(),y=right.text.trimStart();
   const last=x.match(/[\p{L}\p{M}\p{N}]+$/u)?.[0],first=y.match(/^[\p{L}\p{M}\p{N}]+/u)?.[0];
   if(!last||!first||canon(last)!==firstWord||canon(first)!==secondWord)continue;
   if(a.to_byte-a.from_byte!==byteLength(left.text)||b.to_byte-b.from_byte!==byteLength(right.text))continue;
   const start=best===left?x.length-last.length:right.text.length-y.length;
   const begin=byteLength(best.text.slice(0,start)),end=begin+byteLength(best===left?last:first);
   if(best.matchedByte<begin||best.matchedByte>=end)continue;
   // Put the actual boundary in view, not a different occurrence earlier in the line.
   const before=Array.from(compact(x)),after=Array.from(compact(y));
   const parts=[(before.length>55?'… ':'')+before.slice(-55).join(''),after.slice(0,95).join('')+(after.length>95?' …':'')];
   // These are the two cited physical pages, not an inferred range. Another
   // unlettered sheet may lie between them, or the file may match elsewhere.
   return {lines:parts,pages:picture&&a.page!==b.page?[a.page,b.page]:null};
 }
 return null;
}
// Keep a saved file's last reading distinct from a missing original or a transient
// preview error. Unknown reader diagnostics must not be presented as a known cause.
const passwordOutcome='failed encrypted with a password';
// Some types are never opened from here, and a file not read yet has nothing to compare
// with. Their folder is the way to the original instead of a button that only refuses.
// A mail in a mailbox file without an extension (Thunderbird's Inbox, Sent) lives in a hidden
// profile folder, in a file of many mails: say how to find it in the mail program instead.
// So does a mail in an Outlook data file, which only Outlook opens.
function keptMail(row,src){
 const outlook=row?.kind==='pst';
 if(!outlook&&(row?.kind!=='mbox'||/\.[^.\\/]+$/.test(row.file?.name||'')))return null;
 const mail=(src?.mail?src:row.sources?.find(x=>x.mail))?.mail||null;
 const thunderbird=/[\\/]\.thunderbird[\\/]|[\\/]Thunderbird[\\/]Profiles[\\/]/i.test(row.file.full||'');
 const subject=String(mail?.subject||'').trim(),sender=senderName(mail?.from);
 const program=outlook?'Outlook':thunderbird?'Thunderbird':'',kept=program?t('This mail is kept by {program}.',{program}):t('This mail is kept by your mail program.');
 const words=kept+' '+(subject&&sender?t('To open it there, search it for “{subject}” from {person}.',{subject,person:sender}):subject?t('To open it there, search it for “{subject}”.',{subject}):
    sender?t('To open it there, search it for mails from {person}.',{person:sender}):t('Open it there.'));
 return {subject,words,mail:!!mail};
}
const copySubject=subject=>copyText(subject,t('Subject copied: {subject}',{subject}),t('Could not copy. The subject is: {subject}',{subject}));

const Item=(()=>{
 // What became of it: in a few words, and the whole sentence on pointing.
 const STATES={
  waiting:[t('Changed, not read yet'),t('JustSearch shows it here once it has read the new contents.')],
  gone:[t('Moved or deleted'),t('It is no longer where JustSearch last saw it.')],
  away:[t('Its folder can’t be reached'),t('It comes back by itself once the drive or folder is there again.')],
  'left-out':[t('Left out of Search'),t('Its folder is no longer in Search, so nothing of it is shown.')],
  // It is there, but no view of it.
  never:[t('Can’t be shown here'),t('JustSearch has no view for this kind of file.')],
  failed:[t('Can’t be shown now'),t('The file was checked again and still can’t be drawn.')],
 };
 // Not there now: nothing can be opened, kept or compared. `row.now` is what a result turned out to be.
 const lost=row=>['gone','away','left-out'].includes(row?.now);
 // Where files of lost cards are now, each {name,elsewhere:{name,parent,full}}: the folder, or the new name where one was only
 // called something else, and the whole places for pointing. earlier: it is an earlier version, said on its card.
 function foundSaid(list,earlier=false){
  const all=[...new Map(list.map(f=>[f.elsewhere.full,f])).values()],parents=[...new Set(all.map(f=>f.elsewhere.parent||''))],one=all.length===1&&all[0];
  const tip=one?one.elsewhere.full:parents.join('\n'),n=new Set(list.map(f=>f.elsewhere.full+(f.mail?.print||''))).size,mails=list.every(f=>f.mail);
  if(one&&!one.mail&&one.elsewhere.name!==one.name){const name=one.elsewhere.name;return {n,tip,words:earlier?t('An earlier version is called “{name}”',{name}):t('1 file was found again as “{name}”',{name})}}
  const folder=foldersOf(all[0].elsewhere).at(-1)||parents[0],folders=num(parents.length);
  return {n,tip,words:earlier?t('An earlier version is in “{folder}”',{folder})
   :parents.length>1?mails?t('{n} mails were found again in {folders} folders',{n:num(n),folders}):t('{n} files were found again in {folders} folders',{n:num(n),folders})
   :mails?many(n,'{n} mail was found again in “{folder}”','{n} mails were found again in “{folder}”',{folder}):many(n,'{n} file was found again in “{folder}”','{n} files were found again in “{folder}”',{folder})};
 }
 // Looking for one by its name: the search as Layout.restore takes it.
 const sought=f=>({question:f.mail?f.mail.subject||senderName(f.mail.from):stemOf(f.name),route:'files',clues:{},chosen:null,scroll:0,open:true});
 // Why a found file shows no words: a sign, and the sentence for pointing. What only the person can change is said in
 // two words beside the sign. Nothing where words are shown.
 function wordless(row,worded){
  const x=row.opening?.outcome||row.outcome||'',r=row.opening?.recognition;
  if(worded||row.opening?.text||row.found_by==='meaning'||r?.no_photo_reader)return null;
  const sign=x===passwordOutcome?'lock':x==='not on this machine'?'away':x==='waiting'||r?.waiting||unheard(row)||x.startsWith('unopened reading')?'clock':
    r?.failed||/^(failed |over |died$|unopened )/u.test(x)||x==='no-text'&&row.kind!=='picture'?'alert':'';
  return sign?{sign,words:{lock:t('Password needed'),away:t('Stored elsewhere')}[sign]||'',more:nameOnly(row)}:null;
 }
 // What several are called beside each other. Two of one name get as much of their folders as tells them apart.
 function names(list){
  const named=new Map(),out=new Map();
  for(const f of list){const key=plainly(f.name||'');if(!named.has(key))named.set(key,[]);named.get(key).push(f)}
  for(const group of named.values())for(const f of group){
   const name=f.name||(f.state==='left-out'?t('Left-out file'):t('File')),far=group.filter(x=>x!==f&&x.parent!==f.parent);
   const parts=foldersApart(f,far,false),told=parts.length&&!far.some(x=>endsLike(foldersOf(x),parts));
   out.set(f,{name,more:f.mail||group.length<2||!f.name?'':told?parts[0]+(parts.length>1?' / …':''):f.parent||''});
  }
  return out;
 }
 // Where it stands, for a list of evidence or a letter: the path from the chosen folder on, and the page. Only where the page is
 // the file's own: a Word file has other pages in every program. at: {page} or {slide}.
 function place(full,at){
  const root=(status?.folders||[]).map(f=>f.name).filter(n=>n&&full.startsWith(n)&&(/[\\/]$/u.test(n)||/[\\/]/u.test(full[n.length]||''))).sort((a,b)=>b.length-a.length)[0]||'';
  const short=String(full||'').slice(root.length).replace(/^[\\/]+/u,'');
  return !full||!at?.page&&!at?.slide?null:(at.slide?t('{file}, slide {slide}',{file:short,slide:at.slide}):t('{file}, page {page}',{file:short,page:at.page}));
 }
 // Into a new Space is a sentence of its own: with the name set in, another language would bend it wrongly.
 const movedTo=(space,fresh)=>fresh?t('Move to New Space'):t('Move to {space}',{space});
 // Everything that can be done with one, always with these words and in this order, whoever offers it.
 // null is a line between two groups. A name that depends on the item is a function of what it is.
 const ORDER=[
  ['there',is=>is.elsewhere?.earlier?t('Use the earlier version'):t('Use it there')],['words',t('Keep the selected words')],['open',is=>is.passage?t('Open at this passage'):Commands.name('open')],['original',()=>Commands.name('original')],['folder',()=>Commands.name('folder')],['find',t('Find in this file')],null,
  ['keep',t('Keep in the Space')],['takeOut',t('Take out of the Space')],['move',movedTo],['group',t('Group')],null,
  ['quote',t('Copy with source')],['subject',t('Copy subject')],['path',t('Copy path')],['place',t('Copy short path and page')],['properties',t('File properties')],null,
  ['compare',()=>Commands.name('compare')],['against',is=>t('Compare with {file}',{file:is.other})],['stop',t('Stop comparing')],
 ];
 const KEYS={stop:'compare'};
 // What anyone wants first of a file, on its row, its head, its card and where it can't be shown: its own program. Where none
 // opens it, its folder; of a mail that a mail program keeps, the subject to look for there, or nothing. opens: whether one does.
 const FIRST={original:'open',folder:'folder',subject:'copy'};
 function first(opens,kept,run){
  if(kept?.mail&&!kept.subject)return null;
  const id=kept?.subject?'subject':opens&&!kept?'original':'folder',name=ORDER.find(o=>o?.[0]===id)[1];
  return {id,icon:FIRST[id],name:typeof name==='function'?name():name,more:kept?.words||'',run:run[id]};
 }
 // can: what the place that asks can do now, {open(){…}, path(){…}}; move is a list of [name, what it does, whether the Space is a new one].
 // is: {passage, other: the name of the one to compare with, elsewhere: where its file is now, keys: those that work where the
 // menu is}. For Menu.open.
 function actions(can,is={}){
  const out=[];let line=false;
  for(const one of ORDER){
   if(!one){line=out.length>0;continue}
   const [id,name]=one,does=can[id];if(!does||!does.length&&Array.isArray(does))continue;
   if(line){out.push(null);line=false}
   if(id==='move'){for(const [to,run,fresh] of does)out.push([name(to,fresh),run]);continue}
   out.push([typeof name==='function'?name(is):name,does,is.keys?.includes(id)?{key:Commands.key(KEYS[id]||id)}:id==='there'?{tip:is.elsewhere?.full}:{}]);
  }
  return out;
 }
 return {STATES,lost,foundSaid,sought,wordless,names,first,place,movedTo,actions};
})();
