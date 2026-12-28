// The search field and its results: asking, rows, pictures, the part under a row, filters that hide.
// Owner: search bar and results. TZ=Europe/Berlin node --test crates/jsr/src/bin/letter/checks/search.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const shipped=require('./shipped.cjs'),{p}=shipped;
// Fault injection mutates the test copy in memory, never the shipped asset: before, after, and the file.
const plants={
 'search-old-until-a-status':["follow(data,data);if(list.dirty",'if(list.dirty','look/refresh.js'],
 'locked-on-pointing-only':["sign.append(icon(why.sign),why.words);","sign.append(icon(why.sign));",'look/results.js'],
 'part-opens-from-the-top':['part||={x:0,y:0,w:1,h:1}','part={x:0,y:0,w:1,h:1}','look/opened.js'],
 'empty-page-stays-empty':["if(row.kind==='docx')aim(face);",'','look/covers.js'],
 'page-begins-at-its-number':['much(t)*3>=most','true','look/covers.js'],
 'full-page-cut':['if(r0-l0>=w/2&&Math.min(b0,w*SEEN)-t0>=w*SEEN*.4)return null;','','look/covers.js'],
 'pictures-between-two-letters':['if(delay)restPages(TYPING);','','look/search.js'],
 'pictures-of-what-goes-by':["('scroll',()=>{\n  restPages(PASSING);","('scroll',()=>{",'look/search.js'],
 'pictures-begin-to-wait-again':['Math.max(0,pages.rest-performance.now())','105','look/pictures.js'],
 'nothing-though-files-wait':["coverage.waiting||0:0","0:0",'look/empty.js'],
 'playable-said-unreadable':["row.file?.plays?t('Found by name'):","",'look/item.js'],
 'playable-only-opened-elsewhere':["o.row.file.plays?{name:t('Play'),run:()=>Layout.large(o.row)}:","",'look/opened.js'],
 'new-files-not-looked-for':["actions.push(newFilesCheck());","",'look/empty.js'],
 'blank-plays-under-the-feedback':["&&!window.Feedback?.isOpen()",'','letter.js'],
 'blank-in-the-field-is-typed':["&&!window.Feedback?.isOpen()&&(ev.repeat||FileView.again?.())","&&false",'letter.js'],
 'nothing-without-a-reason':["editWords?none:","editWords?'Try fewer or other words.':",'look/empty.js'],
 'short-path-of-another-folder':["&&(/[\\\\/]$/u.test(n)||/[\\\\/]/u.test(full[n.length]||''))","",'look/item.js'],
 'filter-day-unsaid':["[narrow.why,partial","[partial",'look/empty.js'],
 'filter-unnamed':[" if(narrow){"," if(false){",'look/empty.js'],
 'passing-failure-kept':['if(data.error&&!data.lost)tryAgain(key);else ','','look/pictures.js'],
 'lost-image-unnamed':["else if(face&&data.small==='tile'&&data.lost)face.replaceWith(lostFace(row,data));","",'look/pictures.js'],
 'long-name-loses-its-end':[".filter(t=>t.whole))",".filter(t=>false))",'look/results.js'],
 'row-leaves-the-keyboard':["if(!touched&&![input,results].includes(document.activeElement))input.focus({preventScroll:true});",'','look/results.js'],
 'row-hides-opening':["if(o?.text)return t('Begins","if(false)return t('Begins",'look/item.js'],
 'images-line-from-two':['.length>=LINE_LEAST','.length>=2','look/results.js'],
 'images-beyond-lost':['list.beyond=Math.max(0,images.length-list.room);','list.beyond=Math.min(1,Math.max(0,images.length-list.room));','look/results.js'],
 'pile-reads-its-image':['if(isPile(i)){showImages();return}','','look/results.js'],
 'play-sign-on-the-number':['.pile>.face.film::before{display:none}','','look/results.css'],
 'copied-day-as-sent':["!f.mail&&row.kind!=='mail'&&row.kind!=='msg'||f.mail?.date?f.date:''","!f.mail||f.mail.date||!listedDay(row)?f.date:''",'look/results.js'],
 'mailbox-named-twice':['phrase:[sender','phrase:[!saved&&row.file.name,sender','look/item.js'],
 'pile-opens-by-keys':['if(!chooseAgain&&isPile(list.index)&&','if(false&&','letter.js'],
 'images-left-with-question':['\n else if(list.images){showImages(false);return true}','','letter.js'],
 'little-words-marked':['.filter(s=>s.length<90&&!little?.has(s.toLocaleLowerCase()))','.filter(s=>s.length<90)','look/item.js'],
 'images-line-without-previews':[" if(!look.previews)return 'rows';\n",'','look/results.js'],
 'looks-behind-a-used-list':['&&look.previews)list.way=','&&look.previews&&!list.opened)list.way=','look/results.js'],
 'line-moves-rows-in-sight':['if(y>0&&at>=list.tiles)results.scrollTop=','if(false)results.scrollTop=','look/results.js'],
 'line-takes-a-row-in-sight':['(y>0&&i>=from&&i<=to||Opened.holds(row)','(Opened.holds(row)','look/results.js'],
 'line-keeps-rows-out-of-sight':['y>0&&i>=from&&i<=to','y>0','look/results.js'],
 'line-misses-a-meant-one-in-a-used-list':['if(row.meant&&same.some','if(row.meant&&!list.steady&&same.some','look/results.js'],
 'line-takes-the-open-row':['||Opened.holds(row))',')','look/results.js'],
 'line-loses-the-row-being-opened':["if(i<list.tiles){discard(waiting);waiting=null}else waiting.index=i","discard(waiting);waiting=null",'look/opened.js'],
 'press-opens-what-slid-there':["for(const type of ['pointerdown','click','contextmenu'])results.addEventListener(type,pressedBefore,true);",'','look/results.js'],
 'press-long-after-still-counts-back':['was.pressed=now<=was.until||','was.pressed=true||','look/results.js'],
 'slow-press-forgets-its-start':["if(!was.pressed){if(now>was.until)slid=null;return}","if(now>was.until)return;",'look/results.js'],
 'press-on-nothing-opens':["list.rows.indexOf(row):-1,epoch=list.id;if(i<0)return;","list.rows.indexOf(row):list.index,epoch=list.id;",'look/results.js'],
 'chosen-row-pushed-out':['if(was.inSight&&list.index>list.tiles)','if(false)','look/results.js'],
 'double-press-opens-what-slid-there':['||!!was.last&&now<=was.last.until&&Math.hypot(x-was.last.x,y-was.last.y)<8;',';','look/results.js'],
 'menu-of-what-slid-there':["['pointerdown','click','contextmenu'])results","['pointerdown','click'])results",'look/results.js'],
 'button-of-what-slid-there':['hit&&hit.node===list.opened?.panel&&hit.node.contains(ev.target)','hit&&hit.node.contains(ev.target)','look/results.js'],
 'drag-lost-as-rows-slide':["if(type==='pointerdown')Surface.begin(","if(type==='pointerdown');else if(false)Surface.begin(",'look/results.js'],
 'press-between-rows-opens':['row&&row===was.from?','row?','look/results.js'],
 'press-lost-though-nothing-slid':['was.tiles!==list.tiles?was:null','was.tiles!==list.tiles?was:was','look/results.js'],
 'pictures-scrolled-away-by-the-choice':['if(was.inSight&&list.index>list.tiles)bringIn(list.index)','if(was.inSight&&list.index>list.tiles)results.scrollTop=rowTop(list.index)','look/results.js'],
 'line-comes-under-a-held-button':['holdsStill=()=>pressed||','holdsStill=()=>','look/results.js'],
 'line-comes-under-an-open-menu':["||Float.waits();",';','look/results.js'],
 'new-line-hidden-above-the-top':['list.anchor.top&&list.tiles&&','false&&','look/search.js'],
 'looks-of-an-older-index':['if(m.at!==list.data.at||','if(','look/results.js'],
 'looks-told-as-found':["if(row.alike)lead=[t('Looks like it'),","if(row.alike)lead=['Found by name',",'look/item.js'],
 'looks-shown-twice':['same.forEach(i=>certain.add(i));','if(row.meant)same.forEach(i=>certain.add(i));','look/results.js'],
 'looks-behind-mere-meaning':['isImage(row)&&!row.meant','isImage(row)','look/results.js'],
 'looks-leave-the-meant-behind':['if(row.meant&&','if(false&&','look/results.js'],
 'looks-page-behind-mere-meaning':['all.findIndex(r=>r.meant)','-1','look/results.js'],
 'looks-lost-before-the-answer':['looks?.at===data.at)','false)','look/search.js'],
 'refresh-stays-at-no-choice':["list.anchor=keep&&list.chosen?","list.anchor=keep?",'look/search.js'],
 'refresh-forgets-an-earlier-choice':["(list.handled||list.chosen||","(list.handled||",'look/search.js'],
 'refresh-jumps-back-to-the-top':["||results.scrollTop>0);",");",'look/search.js'],
 'looks-alone-unexplained':["if(list.alike.length&&!list.ranked.length)act.push(","if(false)act.push(",'look/search.js'],
 'looks-push-certain-images':['return list.more?[all,[]]:','return list.more?[[...all,...list.alike],[]]:','look/results.js'],
 'images-jobs-without-previews':["if(!look.previews||!list.floor||","if(!list.floor||",'look/pictures.js'],
 'best-not-chosen':['chosen||ranked.find(r=>!isHeld(r))||ranked[0]','chosen||list.rows[0]','look/results.js'],
 'eight-rows-forgotten':['Math.min(near,list.tiles+ROWS)','list.tiles?near:Math.min(near,list.tiles+ROWS)','look/results.js'],
 'picture-question-ignored':['list.pictures||=!!data.pictures;','','look/search.js'],
 'left-taken-from-typing':['&&list.steered&&i>0','&&i>0','look/results.js'],
 'up-forgets-the-image':["Math.min(list.lastTile||0,tiles-1)","0",'look/results.js'],
 'resting-pointer-points':['if(!moved||','if(','look/results.js'],
 'row-button-leaves-choice':['if(list.index!==at||chooseAgain)select(at);fn()','fn()','look/rowtools.js'],
 'every-copy-for-ever':["if(list.route==='locations')list.route='files';",'','look/search.js'],
 'photo-of-one-search':["row.file.version??row.changed??row.ticket","row.file.version??row.ticket",'look/pictures.js'],
 'pile-named-like-its-image':["if(isPile(i))continue;",'','look/search.js'],
 'held-file-forgotten-by-a-press':["if(list.held&&!isHeld(row)){","if(false){",'look/results.js'],
 'arrows-lost-on-a-button':['ev.target!==results&&onRow==null)return;','ev.target!==results)return;','letter.js'],
 'held-file-forgotten-by-enter':["if(list.held&&!isHeld(row))inspect(row,true);","if(false);",'look/search.js'],
 'early-enter-lost':['if(!current())list.enter=list.waiting&&!held&&!ev.shiftKey;','if(!current());','letter.js'],
 'early-enter-outlives-a-click':["for(const event of ['keydown','pointerdown'])window","for(const event of ['keydown'])window",'look/search.js'],
 'kept-without-a-way':["if(here&&outgoing?.id===id)carryOut();",'','look/results.js'],
 'image-unnamed':["}else if(tile)cell.append(captionOf(row,f,folder));","}",'look/results.js'],
 'foot-for-every-image':["toggle('hasFoot',!!list.held)","toggle('hasFoot',!!list.held||list.tiles>0)",'look/rowtools.js'],
 'copies-unsaid':["if(!tile&&row.copies?.length)","if(false)",'look/results.js'],
 'file-in-archive-unsaid':["return [insideOf(f),sameName","return [sameName",'look/results.js'],
 'packed-code-shown':["if(inside&&packed(text))text='';","",'look/results.js'],
 'marks-only-in-some-names':["write=text=>{const n=make('span');n.append(paint(text));","write=text=>{const n=make('span');n.append(row.lines?.length?text:paint(text));",'look/results.js'],
 'pictures-shrink-beside-a-file':["#results.tight .row>.face{width:92px}",".tight .row>.face{width:92px}",'look/results.css'],
 'tap-reads-at-once':['else if(!first)inspect(row);','else inspect(row);','look/results.js'],
 'small-picture-asked-again':['return !it||it.at<=performance.now()','return !(it?.at>performance.now())','look/pictures.js'],
 'failing-picture-never-rests':["if(n>=AGAIN.length){","if(false){",'look/pictures.js'],
 'failing-picture-given-up':["if(!pages.asked.size)pages.signature='';return","return",'look/pictures.js'],
 'small-picture-stops-the-others':['if(pages.asked.size)setTimeout(ask,AGAIN[0]);else{','{','look/pictures.js'],
 'name-gives-way-first':['flex:0 99999 auto;min-width:5em','flex:0 1 auto;min-width:0','look/results.css'],
 'field-undo-letter-by-letter':['const on=was&&now&&','const on=false&&','look/search.js'],
 'field-undo-forgets-the-program':["Infinity,now);if(w.all","Infinity,now);w.at=w.all.length-1;if(!now)w.all.pop();if(w.all",'look/search.js'],
 'locked-told-all-at-once':["[...toldOf(text),Item.","[text,'',Item.",'look/opened.js'],
 'gone-in-words-of-its-own':["now==='gone'?{","false?{",'look/opened.js'],
 'gone-still-opens':['way=firstAct(row)','now=row.now,_=row.now=null,way=firstAct(row),__=row.now=now','look/rowtools.js'],
 'gone-still-in-the-menu':['way=firstAct(row)','way=firstAct({...row,now:null})','look/menu.js'],
 'gone-unnoticed-by-its-picture':['if(data.state)became(row,data.state);\n // What','\n // What','look/pictures.js'],
 'gone-told-in-other-words':["Item.STATES[data.state]?.join('. ')||told(data.error)","data.error",'look/original.js'],
 'left-out-still-read':["['gone','away','waiting'].includes(row.now)&&","",'look/opened.js'],
 'small-memory-without-end':['if(all.size<=MOST)break;','break;','look/covers.js'],
 'small-memory-by-age':['if(it){all.delete(key);all.set(key,it)}return it','return it','look/covers.js'],
 'small-memory-empties-a-row':['if(old.face?.isConnected)continue;','','look/covers.js'],
 'small-picture-first-page':["const page=size!=='tile'&&","const page=false&&",'look/pictures.js'],
 'small-picture-by-ticket':["[row.file.identity,stateOf(row),row.frame","[row.file.version?row.ticket:row.file.identity,stateOf(row),row.frame",'look/pictures.js'],
 'first-few-shown-alone':['&&data.hits.length<12','&&data.hits.length<0','look/search.js'],
 'first-few-in-the-next-question':['list.looks=list.early=null','list.looks=null','look/search.js'],
 'first-few-lost-on-error':["}else if(early){accept(","}else if(false){accept(",'look/search.js'],
 'folder-key-opens':["current(),is('folder'))",'current())','letter.js'],
 'state-sign-missing':['if(!why)return null;','return null;','look/results.js'],
 'photo-reader-as-empty-tile':["row?.kind==='picture'&&!row.opening?.recognition?.no_photo_reader","row?.kind==='picture'",'look/results.js'],
 'photo-reader-as-fault':["||r?.no_photo_reader)return null;",")return null;",'look/item.js'],
 'lead-repeats-the-name':[".filter(tells).join(' … ');\n // The heading",".filter(tells).join(' … ')||text;\n // The heading",'look/results.js'],
 'lead-part-repeats-the-name':[".split(' … ').filter(tells).join(' … ')",".split(' … ').filter((t,i,a)=>a.length>1||tells(t)).join(' … ')",'look/results.js'],
 'row-moves-when-chosen':['.row[aria-selected=true]{background:var(--active)}','.row[aria-selected=true]{background:var(--active);padding-left:9px}','look/results.css'],
 'row-bold-when-chosen':['.row[aria-selected=true]{background:var(--active)}','.row[aria-selected=true]{background:var(--active);font-weight:600}','look/results.css'],
 'menu-without-folder':["box.setAttribute('aria-describedby',p.id);box.append(p)","0",'look/parts.js'],
 'dotted-lines-shown':["text.replace(/(?:\\s*[.…_]){4,}\\s*/gu,' … ')","text",'look/results.js'],
 'own-day-unsaid':["listed.said:'':writtenDay(row,f.mail);","listed.said:'':f.mail?writtenDay(row,f.mail):'';",'look/results.js'],
 'own-day-said-twice':["return own&&![own,!listed&&compact(row.dated.line||'')].some(said=>said&&below.includes(said))?own:''","return own",'look/results.js'],
 'one-of-two-days':["return b?t('{a} or {b}',{a:a.slice(-5)===b.slice(-5)?a.slice(0,-5):a,b}):a||''","return a||''",'look/item.js'],
 'own-day-despite-the-filter':["own=listed?listed.own&&!f.mail?.date?listed.said:'':writtenDay(row,f.mail)","own=writtenDay(row,f.mail)",'look/results.js'],
 'own-day-as-its-name':["row.dated?.named?","0?",'look/item.js'],
 'own-day-beside-the-photos':["(row.taken||mail","(mail",'look/item.js'],
 'own-day-beside-the-mails':["row.taken||mail?.date||","row.taken||",'look/item.js'],
 'unfolds-a-mail-of-any-day':["daysOf(o.row):null,line","null:null,line",'look/opened.js'],
 'opens-at-a-mail-of-any-day':["const at=row.within?","const at=0?",'look/layout.js'],
 'mailbox-by-its-change':["if(mailbox(row))return {own:false,","if(0)return {own:false,",'look/item.js'],
 'changed-day-as-its-own':["date&&!f.mail&&!row.taken?t('Changed {day}',{day:date}):date","date",'look/results.js'],
 'day-of-another-month':['months.includes(d.getMonth())','months.includes(d.getMonth()||months[0])','look/item.js'],
 'mail-subject-behind-pointing':['if(f.detail&&!text.includes(f.detail)&&','if(false&&','look/results.js'],
 'buttons-left-behind':["list.mounted.clear();commandState=[]}","list.mounted.clear()}",'look/results.js'],
 'saved-mail-by-file-name':["if(row.kind!=='mail'&&row.kind!=='msg'||!subject","if(row.kind!=='msg'||!subject",'look/item.js'],
 'saved-mail-hides-asked-name':['if(holdsFound(row.file.name)&&![subject,...texts].some(holdsFound))return null;','','look/item.js'],
 'like-mails-without-day':["alike=list.rows.some(r=>r!==row&&mailSubject(r)===f.topic)","alike=false",'look/results.js'],
 'arrows-stop-short':['if(!placed)bringIn(i);','if(!placed)bringIn(i-1);','look/search.js'],
 'tall-row-never-opens':['middle>=box.top&&middle<=box.bottom','r.top>=box.top-2&&r.bottom<=box.bottom+2','look/search.js'],
 'unreadable-without-sign':["||x==='no-text'&&row.kind!=='picture'?",'?','look/item.js'],
 'day-behind-little-word':['&&!row.little?.has(wordAt(l))','','look/item.js'],
 'places-out-of-reach':["morePlaces.hidden=!list.floor||",'morePlaces.hidden=true||','look/results.js'],
 'name-loses-its-room':['here<TIGHT','false','look/results.js'],
 'folder-found-unsaid':["const by=f.mail||meant?'':folderFound(row,text);","const by='';",'look/results.js'],
 'found-word-cut-off':['if(matched&&!wrapped)text=fromMatch(text,room);','','look/results.js'],
 'lead-heading-hash':['.map(l=>plainLine(row,l.text)).find(tells)','.map(l=>compact(l.text)).find(tells)','look/results.js'],
 'twin-folder-behind-pointing':["sameName(row)&&folder,day]","day]",'look/results.js'],
 'how-it-searched-in-sight':["told.push(t('Longer words","act.push(t('Longer words",'look/search.js'],
 'crowded-by-meaning':["const crowded=limited&&!(","const crowded=limited&&!(false&&",'look/search.js'],
 'crowd-unsaid-beside-meaning':["data.meaning_eligible>0&&Math.max(data.word_matches,data.name_matches)<=data.locations","data.meaning_eligible>0",'look/search.js'],
 'sentence-after-a-dot':["/* The count is for a screen reader. */","#explain:not(:empty):before{content:'·'}",'look/search.css'],
 'narrow-hint-silent':["if(refine)act.push(t('Too many results. Add a word.'));","",'look/search.js'],
 'empty-title-unsaid':["!list.rows.length&&results.querySelector('h1')?.textContent",'','look/search.js'],
 'row-forgets-parents':['while(n<parts.length&&far','while(false&&far','look/item.js'],
 'open-twice':['if(repeated(row))return;','repeated(row);','look/original.js'],
 'search-line-tells-library':[" // Typing is answered by words; with the meaning model","if(status.folders.some(f=>f.noLongerHere))told.push(readyLine(status));\n // Typing is answered by words; with the meaning model",'look/search.js'],
 'excerpt-heading-hash-shown':['const said=plainLine(row,ev.best?.text);','const said=compact(ev.best?.text);','look/item.js'],
 'name-end-cut':["trimEnd()+' … '+end.replace(","trimEnd()+' … '+''.replace(",'look/results.js'],
 'part-gap-unread':['  y=Math.max(end,y-g.gap);\n','','look/results.js'],
 'part-jumps-from-the-hand':["results.scrollTop=rowTop(lead.index)-Move.mix(y0,y1,p);","",'look/opened.js'],
 'part-below-the-window':["if(over>0)y1=Math.max(2,y0-over)","",'look/opened.js'],
 'part-shows-other-mails':["line:mail==null?Math.max(1,line-BEFORE):line","line:Math.max(1,line-BEFORE)",'look/opened.js'],
 'partly-read-unsaid':["k.startsWith('cut ')?n+v:n","k==='cut chars'?n+v:n",'look/search.js'],
 'pictures-download-unsaid':["$('results').querySelector('.picturesEmpty')?.sync();","",'model-tools.js'],
 'large-button-beside-the-page':["!n.classList.contains('fvLimits')","true",'look/opened.js'],
 'part-hides-what-is-unread':['o.limits=data.image.limits;','','look/opened.js'],
 'part-empty-without-words':["else if(!words(host,o,data.body))said(host,o,nameOnly(o.row));","else words(host,o,data.body);",'look/opened.js'],
 'part-kept-for-new-question':[" Opened.leave(!!keep);"," Opened.leave(true);",'look/search.js'],
 'part-comes-into-no-list':["else if(list.opened===o&&!Move.running())change(o);","else if(!Move.running())change(o);",'look/opened.js'],
 'part-left-behind':["for(const n of [o.next,o.due])n?.remove();","",'look/opened.js'],
 'part-that-came-while-moving-waits':["if(o.next&&list.opened===o)change(o)","",'look/opened.js'],
 'part-that-came-is-lost':["if(o.next){give(o,o.next).remove();aim(o)}","o.next=null;",'look/opened.js'],
 'part-drawn-again':["||host.querySelector('.fvDoc')?.firstChild","",'look/opened.js'],
 'part-lost-on-refresh':[" Opened.leave(!!keep);"," Opened.leave(false);",'look/search.js'],
 'part-two-open':['shift(o,list.opened,o.still','shift(o,null,o.still','look/opened.js'],
 'escape-clears-first':["\n else if(Opened.close())return true;","",'letter.js'],
 'move-with-reduced-motion':["if(calm()||!ms)","if(!ms)",'look/move.js'],
 'move-swallows-a-busy-moment':["gone+=passed(own,now);","gone+=now-own.last;own.last=now;",'look/move.js'],
 'move-waits-for-the-last':["  finish();\n  if(calm()","  if(calm()",'look/move.js'],
 'pictures-then-every-row':["return list.all?near","return list.all||list.way==='page'?near",'look/results.js'],
 'more-forgotten-on-refresh':["const all=refresh&&question===list.question&&list.all;","const all=false;",'look/search.js'],
 'lines-face-lost':["Covers.faceOf(row)||linesFace(row)","Covers.faceOf(row)",'look/results.js'],
 'cover-all-at-once':["timer=0;if(running)return;","timer=0;",'look/covers.js'],
 'cover-out-of-sight':['inSight().filter(i=>i>=list.tiles)','[...list.mounted.keys()].filter(i=>i>=list.tiles)','look/covers.js'],
 'cover-built-again':["get(keyOf(row))?.face||null","null",'look/covers.js'],
 'cover-asked-for-ever':["it.ticket===row.ticket)?it:null","it.ticket===row.ticket)&&it.face?it:null",'look/covers.js'],
 'cover-given-up-for-good':["{ticket:later?row.ticket:null}","{ticket:null}",'look/covers.js'],
 'cover-begun-while-typing':['if(FileView.busy())return rest();','','look/covers.js'],
 'cover-before-the-opened-row':["function yields(){stop();","function yields(){",'look/covers.js'],
 'cover-of-the-first-slide':["return src?.slide||src?.sheet||0","return src?.sheet||0",'look/covers.js'],
 'part-named-file-by-words':["drawable(row)&&(row.found_by==='name'||","drawable(row)&&(",'look/opened.js'],
 'excerpt-repeats-name':['holdsTerm(shown,t)?(/^\\p{Letter}{1,3}$/u.test(t)?.05:/\\p{Number}/u.test(t)?.5:.4):1]','1]','look/item.js'],
 'excerpt-forgets-folder':["+folderTail(row)+' '",'','look/item.js'],
 'excerpt-number-like-word':['/\\p{Number}/u.test(t)?.5:.4','.4','look/item.js'],
 'excerpt-keeps-heading':['(repeats(text)||heading?.15:1)','(heading?.15:1)','look/item.js'],
 'title-said-twice':['&&title!==said&&','&&','look/item.js'],
 'year-folder-alone':['while(n<parts.length&&/^[\\d','while(false&&/^[\\d','look/item.js'],
 'number-inside-number':['if(!re.whole?.has(w))return false;','return false;','look/item.js'],
 'short-word-inside-word':['if(w.length<5&&','if(false&&','look/item.js'],
 'spelling-unmarked':['...(data.wordSpellings||[])','','look/search.js'],
 'mail-cue-dropped':['return {topic:subjectOf(m),','return {topic:compact(m.subject)||row.file.name,','look/item.js'],
 'twins-first-line-hidden':["if(first&&lead&&!wrapped)lead=","if(false&&first&&lead&&!wrapped)lead=",'look/item.js'],
 'attachment-line-loses':["||n===score&&inside&&!heading&&best&&!attachmentOf(best)","",'look/item.js'],
 'attachment-place-unsaid':["src?.attachment?t('In attachment {name}',{name:compact(src.attachment)}):","false?'':",'look/item.js'],
 'bare-line-alone':["let lead=said&&!own?said+following(row,ev.best,said):said;","let lead=said;",'look/item.js'],
 'bare-line-twice':["if(!t||t===said||tail.split(' … ').includes(t))continue;","if(!t)continue;",'look/item.js'],
 'meaning-replaces-touched-list':["if(!list.handled&&!panel.open","if(!panel.open",'look/search.js'],
 'meaning-follows-forever':["if(!m.ready){list.meaning='late';explain();return}","if(!m.ready)return;",'look/search.js'],
 'empty-page-pastes-status':["incomplete&&underWay(status)].filter(Boolean)","incomplete&&readyLine(status)].filter(Boolean)",'look/empty.js'],
 'meaning-counted-without-its-model':["['vectors',data.meaningReady?w.vectors:0]","['vectors',w.vectors]",'look/progress.js'],
 'details-count-meaning-without-model':["data.meaningReady&&w.vectors>0&&many","w.vectors>0&&many",'look/progress.js'],
 'own-line-hidden':["else if(own&&!wrapped)lead=own+' … '+lead;","",'look/item.js'],
 'onenote-called-file':["case 'onenote':return t('Notes');","",'look/item.js'],
 'mail-pinned-as-its-mailbox':["row.file.identity+(m?'#'+m.print:'')","row.file.identity",'look/results.js'],
 'mail-card-without-sender':["if(mail)t.append(make('small','cardMore',mailOf(f)));","",'look/cards.js'],
 'pst-mail-as-file':["case 'mail':case 'mbox':case 'pst':case 'msg':return t('Mail');","case 'mail':case 'mbox':case 'msg':return t('Mail');",'look/item.js'],
 'pst-not-a-mailbox':["function mailbox(row){return row?.kind==='mbox'||row?.kind==='pst'}","function mailbox(row){return row?.kind==='mbox'}",'look/item.js'],
 'pst-kept-unsaid':[" const outlook=row?.kind==='pst';"," const outlook=false;",'look/item.js'],
 'pages-called-file':["case 'rtf':case 'pages':return","case 'rtf':return",'look/item.js'],
 'sheet-name-ignored':["const named=sheet&&sheet!==text?","const named=false?",'look/item.js'],
 'mail-row-file-date':["date:mail.date||date,","date:mail.others?date:mail.date||date,",'look/item.js'],
 'mail-row-says-greeting':["own.find(l=>!said(l.text)&&asked(l))","own.find(l=>!said(l.text)&&(asked(l)||!Number.isInteger(l.matchedByte)))",'look/item.js'],
 'mail-row-hides-others':["if(others.length){\n   const other=","if(false){\n   const other=",'look/item.js'],
 'photo-day-of-its-file':["const dayOf=row=>takenLabel(row)||dateLabel(row.changed);","const dayOf=row=>dateLabel(row.changed);",'look/item.js'],
 'photo-place-unsaid':["text=row.near?t('Near {place}',{place:row.near}):'';","text='';",'look/results.js'],
 'photo-stray-letters':["else if((row.near||row.taken)&&!f.worded)","else if((row.near||row.taken)&&!text)",'look/results.js'],
 'photo-day-shown-always':["when:row.taken?row.taken+'T12:00:00':row.changed,phrase:bits","when:row.changed,phrase:bits",'look/item.js'],
 'video-of-another-moment':["row.frame||smallJob(row,size).page","smallJob(row,size).page",'look/pictures.js'],
 'video-without-picture':["['pdf','picture','video'].includes(row?.kind)","['pdf','picture'].includes(row?.kind)",'look/pictures.js'],
 'video-as-unread':["if(row.kind==='video')return t('Found by name');","",'look/item.js'],
 'video-like-a-photo':["(film?' film':'')","''",'look/results.js'],
 'meter-for-background':["$('meter').hidden=!(list.slow&&searching());","$('meter').hidden=!status.busy&&!(list.slow&&searching());",'look/search.js'],
 'meter-ends-with-the-words':["||!!list.data?.follows&&list.settled!==list.id&&!list.error;","||!list.slow&&!!list.data?.follows&&list.settled!==list.id&&!list.error;",'look/search.js'],
 'meter-never-ends':["if(data.id===list.id){list.settled=data.id;explain()}","if(false){}",'look/search.js'],
 'meter-ends-for-an-older-search':["if(data.id===list.id){list.settled=data.id;explain()}","{list.settled=list.id;explain()}",'look/search.js'],
 'meter-blinks-at-meaning':["list.slow=slow&&list.waiting;","list.slow=false;",'look/search.js'],
 'meter-left-from-the-last-search':["const slow=refresh&&question===list.question&&list.slow&&searching();","const slow=refresh&&question===list.question&&list.slow;",'look/search.js'],
 'empty-names-a-dead-button':["status.work==='paused'?t('It goes on once you resume reading.'):","",'look/empty.js'],
 'mail-says-its-folder':["&&f.parent&&!mailIn(f)&&","&&f.parent&&",'look/cards.js'],
 'mail-known-by-its-number':["(m?'#'+m.print:'')","(m?'#p'+m.number:'')",'look/results.js'],
 'mail-sender-twice':["!below.includes(f.mail.sender||'-')&&",'','look/results.js'],
 'found-word-out-of-sight':['lead.replaceChildren(\'… \'+','if(false)lead.replaceChildren(\'… \'+','look/results.js'],
 'buttons-beside-the-words':['padding-bottom:14px;display:flex','padding-bottom:14px;margin-right:78px;display:flex','look/results.css'],
 'same-names-whole-path':["const shortNames=distinctNames(folders.map(f=>f.name));","const shortNames=folders.map(f=>folders.filter(o=>lastPart(o.name)===lastPart(f.name)).length>1?f.name:lastPart(f.name));",'look/settings.js'],
 'too-large-unsaid':['if(/^over (file|memory)-bytes$/u.test(x))return','if(false)return','look/item.js'],
 'kept-elsewhere-unsaid':["now.other?.get(id)||''","''",'look/results.js'],
 'copying-folds-the-results':[",#tip,textarea.sr')",",#tip')",'look/parts.js'],
 'results-never-fold':["Float.use(e);fold();\n }\n function wire","Float.use(e);\n }\n function wire",'look/layout.js'],
 'folded-list-in-reach':["$(id).inert=!usable","$(id).inert=false",'look/layout.js'],
 'folded-list-gone-for-good':["{ev.preventDefault();Layout.seek(true);input.focus({preventScroll:true})}\n  return;","{}\n  return;",'letter.js'],
 'bar-not-given-back':["[bar,file]=was;","",'look/places.js'],
 'bar-place-forgotten':["bar:[part(bar.x),part(bar.y)]","bar:[500,0]",'look/places.js'],
 'bar-place-not-taken-up':["if(early){Places.restore(place);fit()}","if(early)fit()",'look/layout.js'],
 'results-out-of-the-window':["now.up?Math.max(Places.TOP,now.y+now.h-h):","",'look/layout.js'],
 'open-error-unsaid-when-folded':["if(!classicUsable()){if(data.error)tell(told(data.error));return}","if(!classicUsable())return;",'look/original.js'],
 'dropped-behind-the-bar':["(host.bare?.(x,y)??true)","true",'workspace.js'],
 'kept-by-a-twitch':["Math.hypot(dx,dy)<60)return;","Math.hypot(dx,dy)<20)return;",'workspace.js'],
 'search-opens-by-itself':["settle=setTimeout(()=>Steps.note(),REST);","settle=setTimeout(()=>{Steps.note();if(list.ranked.length===3&&!Space.status().shown.length)large(list.ranked[0])},REST);",'look/layout.js'],
 'search-closes-the-file':["  clearTimeout(settle);clearTimeout(rest);Files.quieten();\n","  clearTimeout(settle);clearTimeout(rest);if(!Space.status().kept.length)Space.closePassing();\n",'look/layout.js'],
 'row-pin-stale':['list.previous,!!row&&isKept(row)];','list.previous];','look/rowtools.js'],
 'compare-offers-both':["{against:()=>inspect(row,true)}:{[own","{against:()=>inspect(row,true),compare:()=>hold(row)}:{[own",'look/menu.js'],
 'row-menu-of-another':["if(i!==list.index||chooseAgain)select(i,true);","",'look/menu.js'],
 'damaged-unsaid':["data.lost==='broken')harmed.add(key)","false)harmed.add(key)",'look/item.js'],
 'pin-without-the-file':["kept?t('Take {file} out of the Space',{file:called}):","kept?t('Take out of the Space'):",'look/rowtools.js'],
 'newer-covers-the-list':["+under('incoming')",'','look/layout.js'],
 'filter-goes-with-any-press':[" toggle.addEventListener('click'"," document.addEventListener('pointerdown',()=>close());\n toggle.addEventListener('click'",'clues.js'],
 'filter-keeps-the-window-keys':["&&!Commands.any(ev);",";",'letter.js'],
 'filter-open-out-of-sight':["deskClues.close();seek(false)","seek(false)",'look/layout.js'],
 'newer-keeps-the-keyboard':["if(meaning)list.meaningAsk=true;input.focus({preventScroll:true})","if(meaning)list.meaningAsk=true",'look/search.js'],
 'newer-moves-the-list':["['allResults','filter','callout']","['allResults','incoming','filter','callout']",'look/search.js'],
 'image-not-dragged':['if(!isPile(i))Surface.begin(','if(!tile&&!isPile(i))Surface.begin(','look/results.js'],
 'drop-also-clicks':["   window.addEventListener('click',no,true);\n",'','look/parts.js'],
 'refresh-under-drag':[" if(refresh&&Surface.holding()){Surface.afterDrag(()=>ask(refresh,delay));return}\n",'','look/search.js'],
 'refresh-lost-after-drop':['at(x,y))||null})}release();','at(x,y))||null})}','workspace.js'],
 'typed-search-keeps-drag':['queryChanged(){after=null;cancelDrag()}','queryChanged(){after=null}','workspace.js'],
 'page-begins-again':["if(!renew&&jobs.length&&jobs.every(job=>pages.asked.has(viewKey(job))))return;",'','look/pictures.js'],
 'since-text-promised':["become(o,!!body.text)","become(o,true)",'look/opened.js'],
 'since-unsaid':["if(data.body?.since)became(","if(false)became(",'look/opened.js'],
 'since-no-check-now':["now==='waiting'&&checks&&","false&&",'look/opened.js'],
 'cells-caption-whole-sentence':["grid.whole===true?t('All cells, without formulas'):t('Some rows and columns, without formulas'));","description);",'look/opened.js'],
 'kept-mail-shows-folder':["if(!outlook&&(row?.kind!=='mbox'||","if(!outlook&&(true||",'look/item.js'],
 'kept-mail-opens-by-keys':["if(k){tell(k.words);return}","if(k&&!k){tell(k.words);return}",'look/original.js'],
 'days-listed-unsaid':["if(!clue.start&&!clue.end&&!clue.newest)return null;","if(!mailbox(row)||!clue.newest)return null;",'look/item.js'],
 'days-listed-by-none':["if(!clue.start&&!clue.end&&!clue.newest)","if(!clue.when&&!clue.newest)",'look/item.js'],
 'days-changed-as-own':["{own:false,said:day&&t('Changed {day}',{day})}","{own:true,said:day}",'look/item.js'],
 'missing-word-unsaid':["if(words.length&&words.length<4)","if(words.length&&words.length<4&&data.content?.mode!=='both')",'look/search.js'],
 'poor-fit-unsaid':["if(far)out","if(false)out",'look/search.js'],
 'unread-unsaid-over-poor-results':["unread=gaps.length?gaps","unread=false?gaps",'look/search.js'],
 'less-related-like-the-rest':["near=less>0?less:n;","near=less>0&&list.tiles?less:n;",'look/results.js'],
 'partly-asked-with-every-search':["if(partly.key!==key){","{",'look/search.js'],
 'partly-of-another-filter':["if(data.id!==partly.id)return;","",'look/search.js'],
 'partly-said-before-the-end':["!unmet.hidden&&moreRows.hidden&&","!unmet.hidden&&",'look/results.js'],
 'partly-below-the-panel':["partlyEnd.textContent=end;Layout.later()","partlyEnd.textContent=end",'look/results.js'],
 'partly-said-twice':["&&!missed(list.data).length&&","&&",'look/results.js'],
 'partly-not-named-without-results':["if(line){line.querySelector('.partlyRead').textContent=partlyRead(list.data);line.hidden=!line.textContent.trim();Layout.later()}","",'look/search.js'],
 'partly-counted-beyond-the-filter':["partly.none||!(clues.kind","true||!(clues.kind",'look/search.js'],
 'partly-over-the-button':["line.hidden=!line.textContent.trim();Layout.later()","line.hidden=!line.textContent.trim()",'look/search.js'],
 'less-related-folded-but-chosen':["if(shown&&list.index>=shown){","if(false){",'look/results.js'],
 'less-related-folds-under-a-hand':["if(list.handled||first<0","if(first<0",'look/results.js'],
 'less-related-chosen-first':["list.ranked.filter(r=>r.less)];","list.ranked.filter(r=>r.less)].sort((a,b)=>list.ranked.indexOf(a)-list.ranked.indexOf(b));",'look/results.js'],
 'notes-by-any-word':["return words.every(","return words.some(",'look/notes.js'],
 'notes-of-the-guide':["S.spaces.filter(s=>!Guide.apart(s.id,S.current))","[...S.spaces]",'look/notes.js'],
 'notes-behind-the-results':["Space.overview();Layout.fold();","Space.overview();",'look/notes.js'],
 'notes-lead-nowhere':["Space.choose(note.space);\n","{}\n",'look/notes.js'],
};
const {scene,Node,html,text,tipOf,unread,photo,paper,mixed,homeSpace,keptFile,paperRow,later,NONE,laid,inside,pressTile,openSpace}=require('./scene.cjs')(plants);
test('a photo says when and near which town it was taken',()=>{
 const s=scene(),taken={kind:'picture',found_by:'name',outcome:'no-text',taken:'2023-10-14',near:'Lisbon, Portugal'};
 const only=(q,more)=>{s.ask(q);const row=s.row('/h/DCIM/IMG_'+q.length+'.jpg',{...taken,...more});s.answer([row]);return [row,s.rows()[0]]};
 const [,near]=only('lissabon');
 assert.equal(near.lead,'Near Lisbon, Portugal');assert.equal(near.aside,null,'the day only when it is asked for');
 assert.match(near.said,/Taken 14 October 2023 near Lisbon, Portugal/);assert.doesNotMatch(near.said,/Found by name|Changed/);
 assert.equal(near.said.split('14 October 2023').length,2,'the day once');
 assert.equal(only('lissabon 2023')[1].aside,'14 October 2023','the day it was taken, not the day of its file');
 assert.equal(only('lissabon 2025')[1].aside,null);
 assert.equal(only('strand x',unread('full',{waiting:0,failed:0},'jS 1l'))[1].lead,'Near Lisbon, Portugal','not the stray letters read in it');
 const away=only('strand xy',{...unread('full',{waiting:0,failed:0},'jS 1l'),near:null})[1];assert.equal(away.lead,'');assert.match(away.said,/Taken 14 October 2023/);assert.doesNotMatch(away.said,/jS 1l/);
 const plain=only('img',{taken:null,near:null})[1];assert.equal(plain.lead,'');assert.match(plain.said,/Changed 2 March 2025/);
});
test('a video stands among the images as the moment that was found, and is called a video',()=>{
 const s=scene();s.ask('boot am see');
 const film=more=>s.row('/h/Filme/Urlaub.mp4',{kind:'video',found_by:'name',outcome:'no-text',alike:true,frame:3,second:42.5,...more});
 const row=film();s.answer([],{alike:[row]});
 assert.equal(s.run('list.tiles'),1);
 const [job]=s.run('smallJobs()');assert.equal(job.ticket,row.ticket);assert.equal(job.small,'tile');
 const key=r=>s.run(`smallKey(${JSON.stringify(r)},'tile')`);
 assert.notEqual(key(row),key({...row,frame:1}),'another moment is another picture');
 s.window.letter({kind:'preview',id:1,ticket:row.ticket,page:1,small:'tile',image:{png:'AA==',width:420,height:300}});
 const face=s.run('list').mounted.get(0).querySelector('.face');assert.ok(face.classList.contains('film'));
 s.ask('urlaub');s.answer([film({alike:undefined,frame:undefined}),...'abc'.split('').map(n=>s.row('/h/'+n+'.txt'))]);
 const said=s.rows()[0].said;assert.match(said,/Urlaub[.]mp4[.] Video[.] Found by name/);assert.doesNotMatch(said,/only|readable/);
});
test('nothing moves for reading in the background; only a search slower than half a second',()=>{
 const s=scene();
 s.window.letter({...s.status,busy:true,run:{work:'reading'}});
 assert.equal(s.els.meter.hidden,true,'reading in the background does not move');
 s.ask('rechnung');assert.equal(s.els.meter.hidden,true,'a quick search does not move either');
 s.run('list.slow=true;explain()');assert.equal(s.els.meter.hidden,false,'a slow one does');
 s.answer([s.row('/h/a.txt')]);assert.equal(s.els.meter.hidden,true);
});
test('the moving line stays until the last results are here, by meaning and by look too',()=>{
 const s=scene(),moves=()=>!s.els.meter.hidden,slow=()=>s.run('list.slow=true;explain()'),id=()=>s.run('list.id');
 const says=(kind,of=id(),more={})=>s.window.letter({kind,id:of,...more});
 s.ask('rechnung');slow();
 s.answer([s.row('/h/a.txt')],{follows:true});assert.equal(moves(),true,'the words are here, more follows');
 says('settled',id()-1);assert.equal(moves(),true,'an earlier search that is over does not end it');
 says('settled');assert.equal(moves(),false);
 s.run('ask(true)');assert.equal(moves(),false,'a quick look again starts still');
 s.answer([s.row('/h/a.txt')]);assert.equal(moves(),false,'nothing follows');
 // Meaning came: the list is asked again, and the line goes on without a gap.
 s.ask('vertrag');slow();s.answer([s.row('/h/a.txt')],{follows:true,meaningFollows:true});
 const first=id();says('meaning',first,{ready:true});assert.notEqual(id(),first);assert.equal(moves(),true,'no blink between the two');
 says('settled',first);assert.equal(moves(),true);
 s.run('fetchPage(0)');s.answer([s.row('/h/a.txt')],{follows:true});assert.equal(moves(),true,'the pictures are still out');
 says('settled');assert.equal(moves(),false);
 // Nor is a word called missing before the last ones are here.
 s.ask('miete');s.answer([s.row('/h/a.txt')],{nowhere:['miete'],follows:true});assert.equal(s.els.searchedInstead.hidden,true);
});
test('folders of the same name are told apart by their nearest differing parents, the whole path on pointing',()=>{
 const s=scene(),panel=s.els.panel;
 s.window.letter({...s.status,folders:[{folder:0,name:'/home/mara/Documents/Uni/Notes',look:'complete',omitted:[]},{folder:1,name:'/home/mara/Documents/Work/Notes',look:'complete',omitted:[]},{folder:2,name:'/home/mara',look:'complete',omitted:[]}]});
 s.run('showPanel()');
 const paths=panel.all().filter(n=>n.classList?.contains('path'));
 assert.deepEqual(paths.map(n=>n.textContent),['Uni/Notes','Work/Notes','mara'],'short, and still different');
 assert.deepEqual(paths.map(n=>n.dataset.tip.split('\n')[0]),['/home/mara/Documents/Uni/Notes','/home/mara/Documents/Work/Notes','/home/mara'],'the whole path on pointing');
});
test('a name too long for its two lines keeps its last part, the part that often tells near-identical files apart',()=>{
 const s=scene(),long='Betriebs- und Nebenkostenabrechnung der Wohnungsgenossenschaft Lindenhof fuer das gesamte Wirtschaftsjahr mit allen Anlagen und Belegen Fassung ';s.els.results.clientWidth=600;s.ask('nebenkosten');
 s.answer([s.row('/h/'+long+'2023.pdf',{found_by:'name'}),s.row('/h/'+long+'2024.pdf',{found_by:'name'}),s.row('/h/scan0007.pdf',{found_by:'name'})]);
 const [a,b,c]=s.rows().map(r=>r.name);
 assert.match(a.textContent,/^Betriebs- und Neb.* … 2023[.]pdf$/);assert.match(b.textContent,/ … 2024[.]pdf$/);assert.ok(a.textContent.length<90);
 assert.equal(a.querySelector('mark').textContent,'Nebenkosten','the match stays marked');
 assert.equal(c.textContent,'scan0007.pdf','a name that fits is whole');
});
test('files matched by name show their first words, or why there are none',()=>{
 const s=scene();s.ask('protokoll');
 s.answer([s.row('/h/a/Protokoll.txt',unread('full',undefined,'Titration von Essig')),s.row('/h/b/Protokoll.pdf',unread('no-text',{waiting:2,failed:0})),
  s.row('/h/c/Protokoll 2.pdf',unread('failed encrypted with a password')),s.row('/h/d/Protokoll.jpg',{...unread('no-text'),kind:'picture',recognized_by:'t'}),
  s.row('/h/e/Protokoll.mp4',{found_by:'name',has_record:false,outcome:'unread-kind'}),s.row('/h/f/Protokoll.odt',{found_by:'name',has_record:false,outcome:'waiting'}),
  s.row('/h/g/Protokoll.docx',unread('failed not a readable docx')),s.row('/h/h/Protokoll.mbox',unread('over file-bytes'))]);
 const shown=s.rows();
 assert.deepEqual(shown.map(r=>r.lead),['Titration von Essig','','','','','','',''],'only words of the file stand in its row');
 // What holds a file back is a small sign whose sentence shows on pointing. A picture without
 // words and a kind that is never read are no state to wait for or to mend.
 const why=['This scan is not read yet. Found by name so far.','Locked with a password. JustSearch can’t open it, so its words can’t be found.','No readable words. Found by name only.','This file type is found by name only.',
  'Not read yet. Found by name so far.','This file can’t be shown. It may be damaged.','Too large to read its words. Found by name only.'];
 assert.deepEqual(shown.map(r=>r.sign),[null,why[0],why[1],null,null,why[4],why[5],why[6]]);
 assert.match(shown[0].said,/Begins “Titration von Essig”/);
 shown.slice(1).forEach((r,i)=>assert.ok(r.said.includes(why[i]),'a screen reader hears it: '+why[i]));
 assert.equal(shown[0].name.querySelector('mark').textContent,'Protokoll','the name that matched is marked');
 assert.doesNotMatch(shown[3].tip,/Scanned/,'a photo without words is no scan');
 s.ask('quokka');s.answer([s.row('/h/quokkabroken.pdf',{...unread('no-text',{waiting:0,failed:0}),kind:'pdf'}),s.row('/h/quokkalocked.txt',{found_by:'name',has_record:false,outcome:'unopened Permission denied (os error 13)'})]);
 assert.deepEqual(s.rows().map(r=>r.sign),['No readable words. Found by name only.','Could not be opened. Found by name only.']);
});
test('a file with a password and one that is not on this computer say so in two words beside the name',()=>{
 const s=scene();s.ask('protokoll');
 s.answer([s.row('/h/a/Protokoll 1.pdf',unread('failed encrypted with a password')),s.row('/h/b/Protokoll 2.pdf',{found_by:'name',has_record:false,outcome:'not on this machine'}),
  s.row('/h/c/Protokoll 3.odt',{found_by:'name',has_record:false,outcome:'waiting'}),s.row('/h/d/Protokoll 4.docx',unread('failed not a readable docx'))]);
 // That each has its sign is asked above.
 ['Password needed','Stored elsewhere','Not read yet',''].forEach((words,i)=>{const sign=s.run('list').mounted.get(i).querySelector('.state');if(sign)assert.equal(sign.textContent,words)});
});
// The part of a file under its row (look/opened.js). `stand` lets the movement come to rest.
const stand=s=>s.run('Move.finish()'),opened=s=>s.run('list.opened&&list.opened.row.file.name.split(".")[0]');
test('a PDF without words that cannot be drawn either is called damaged, in its row and under it',()=>{
 const s=scene();s.els.results.clientWidth=600;const said='This file can’t be shown. It may be damaged.',none='No readable words. Found by name only.';
 const ask=q=>{s.ask(q);s.answer([s.row('/h/quokkabroken.pdf',{...unread('no-text',{waiting:0,failed:0}),kind:'pdf',found_by:'name',file:{name:'quokkabroken.pdf',full:'/h/quokkabroken.pdf',parent:'/h',identity:'one',version:'v',opens:true}})])};
 const small=more=>s.window.letter({kind:'preview',id:1,ticket:s.run('current().ticket'),page:1,large:false,jump:null,small:'thumb',...more});
 // The sign, where there is one, and the spoken row say the same.
 const row=(words,why)=>{const r=s.rows()[0];assert.ok(r.said.includes(words),why);assert.ok([null,words].includes(r.sign),why)};
 ask('quokka');small({error:'The file changed. Its preview is no longer available.',why:null});row(none);
 small({error:'No preview is available for this page.',why:'The reader stopped before it was ready.'});row(none);
 small({error:'The preview couldn’t be made just now.',lost:null,why:null});row(none);
 small({error:'No preview is available for this page.',lost:'broken',why:null});row(said);
 ask('quokkab');row(said,'also after the next letter');
 s.key('Enter');s.window.letter({kind:'preview',id:s.run('pages.id'),ticket:s.run('current().ticket'),page:1,small:'part',error:'No preview is available for this page.',lost:'broken',why:null});stand(s);
 assert.ok(s.els.results.querySelector('.openedSaid').textContent.includes(said));
});
test('equal names in folders of equal names show the parents that differ, also after a later page',()=>{
 const s=scene(),others=n=>Array.from({length:n},(_,i)=>s.row('/h/Andere/Blatt '+i+'.pdf'));s.ask('scan');
 s.answer([s.row('/h/Steuer/2024/Belege/Scan_1.pdf'),s.row('/h/Steuer/2025/Belege/Scan_1.pdf'),s.row('/h/Steuer/2025/Belege/Scan_2.pdf'),s.row('/h/x/Haus/Scan_3.pdf'),...others(8)],{more:true,next:12,total:13});
 const aside=()=>s.rows().map(r=>r.aside).slice(0,4);
 assert.deepEqual(aside(),['2024 / Belege','2025 / Belege',null,null],'beside the name, without pointing, and only where names are the same');
 s.answer([s.row('/h/y/Haus/Scan_3.pdf')],{from:12,next:13,total:13});
 assert.deepEqual(aside(),['2024 / Belege','2025 / Belege',null,'x / Haus']);
 // The later page also relabels a row that carries its day.
 {
  const s=scene();s.ask('proof 2022');
  const dated=(path,more={})=>s.row(path,{copies:[{}],changed:'2022-01-05T12:00:00Z',...more});
  s.answer([dated('/h/Copper/Filed/Proof.jpg'),...Array.from({length:11},(_,i)=>dated('/h/Blatt '+i+'.txt'))],{more:true,next:12,total:13});
  s.answer([dated('/h/Willow/Filed/Proof.jpg',{copies:[]})],{from:12,next:13,total:13});
  const [typed]=s.rows();
  assert.match(typed.aside,/^Copper \/ Filed, .*5 January 2022$/);assert.equal(typed.tip,'/h/Copper/Filed/Proof.jpg\n2 copies');
  assert.match(typed.said,/Copper \/ Filed.*2 copies.*Changed 5 January 2022/);
 }
});
test('a folder named only by a number also names its parent, so it is not read as a year',()=>{
 const s=scene();s.ask('protokoll');
 s.answer(['/h/Household/2026','/h/Steuer/2024/03','/h/2025-08 Cres','/2019'].map((f,i)=>s.row(f+'/Protokoll '+i+'.txt')));
 for(const [i,f] of ['Household / 2026','Steuer / 2024 / 03','2025-08 Cres','2019'].entries())assert.ok(s.rows()[i].said.includes('. '+f+'. '),s.rows()[i].said);
});
test('the excerpt shows the line that adds something to the name, not a heading that repeats it',()=>{
 const s=scene(),lead=()=>s.els.results.querySelector('.lead').textContent;
 const show=(q,path,texts,more={})=>{s.ask(q);s.answer([s.row(path,{lines:texts.map((text,i)=>({line:i+1,text})),...more})]);return lead()};
 assert.match(show('invoice 450','/h/Invoice 2025-252.pdf',['Invoice 2025-252','Total due £450.00']),/£450/);
 assert.match(show('council tax 2023','/h/Council Tax 2023-24.pdf',['Council Tax bill 2023/24','Annual charge for 1 April 2023 £2,299.16']),/Annual charge/);
 assert.match(show('bakery invoice 450','/h/Hollow Oak Bakery/Invoice 2025-252.pdf',['To: Hollow Oak Bakery','Total due £450.00']),/£450/,'the folder beside the name already says who');
 assert.match(show('council tax 2023','/h/Council Tax 2023-24.pdf',['Bristol City Council, Revenues and Benefits','Annual charge for 1 April 2023 £2,299.16']),/Annual charge/,'a number says more than a letterhead');
 assert.equal(show('invoice','/h/Invoice 2025-252.pdf',['Invoice 2025-252','Bread and rolls']),'Bread and rolls','a line that is only the name again gives way to the next');
 assert.equal(show('invoice','/h/Invoice 2025-252.pdf',['Invoice 2025-252']),'','nothing is said twice');
 assert.equal(show('heizung','/h/Neue Heizung.docx',['# Neue Heizung','# Kosten'],{kind:'docx'}),'Kosten','a Word heading without its saved hash');
 assert.match(show('letter of intent','/h/Letter of intent.pdf',['Letter of Intent, second draft','out of stock']),/Letter of Intent/,'a little word is no reason to leave the heading');
 assert.match(show('boiler valve','/h/scan_0044.pdf',['Gas boiler valve record','valve weeping']),/Gas boiler valve record/,'a heading the name does not repeat still wins');
});
test('a Word heading in a result excerpt shows without its saved hash',()=>{
 const s=scene();s.ask('mängelanzeige');
 s.answer([s.row('/h/Wohnung/Heizung.docx',{kind:'docx',title:'Mängelanzeige',lines:[{line:3,text:'# Mängelanzeige',matchedByte:2}]}),
  s.row('/h/Notizen/plan.md',{lines:[{line:1,text:'# Mängelanzeige',matchedByte:2}]})]);
 const rows=s.rows();
 assert.deepEqual(rows.map(r=>r.lead),['Mängelanzeige','# Mängelanzeige'],'a hash typed in a text file stays');
 s.ask('heizung');s.answer([s.row('/h/Wohnung/Brief.docx',{kind:'docx',lines:[{line:3,text:'# Heizung defekt',matchedByte:2}]})]);
 assert.equal(s.rows()[0].lead,'Heizung defekt');
});
test('a saved title is shown once: not again when it is the excerpt itself or part of the name',()=>{
 const s=scene();s.ask('kontoauszug');
 const said=(title,text)=>s.row('/h/Bank/Kontoauszug_01.pdf',{title,lines:[{line:1,text,matchedByte:0}]});
 s.answer([said('Kontoauszug Nr. 1/2025','Kontoauszug Nr. 1/2025'),said('Kontoauszug Nr. 2/2025','Kontoauszug Miete 742,00'),said('kontoauszug','Miete 742,00')]);
 assert.deepEqual(s.rows().map(r=>r.tip.split('\n')[1]??null),[null,'Kontoauszug Nr. 2/2025',null],'under the path, on pointing at the name');
});
test('a row holds no folder and no day of its own accord; the whole path and the copies are there on pointing, the day when it was asked for',()=>{
 const s=scene();s.ask('proof');
 const dated=(path,more={})=>s.row(path,{copies:[{}],changed:'2022-01-05T12:00:00Z',...more});
 s.answer([dated('/h/Copper/Filed/Proof.jpg'),dated('/h/Mail.eml',{title:'Original subject'}),dated('/h/Untimed.jpg',{changed:null})],{more:true,next:3,total:14});
 s.answer([s.row('/h/Copper/Last.txt')],{from:3,next:4,total:4});
 assert.deepEqual(s.rows().map(r=>r.aside),[null,null,null,null]);
 assert.deepEqual(s.rows().map(r=>r.tip),['/h/Copper/Filed/Proof.jpg\n2 copies','/h/Mail.eml\nOriginal subject\n2 copies','/h/Untimed.jpg\n2 copies','/h/Copper/Last.txt']);
 for(const [q,day] of [['proof 2022','Changed 5 January 2022'],['proof january','Changed 5 January 2022'],['proof januar 2022','Changed 5 January 2022'],['proof 2023',null],['proof march',null],['proof 5',null]]){
  s.ask(q);s.answer([dated('/h/Copper/Filed/Proof.jpg')]);assert.equal(s.rows()[0].aside,day,q);
 }
});
test('a document says its own day beside its name, both days where it reads two ways, and never one its words say already',()=>{
 const s=scene(),of=(days,line,more={})=>s.row('/h/Case/Letter.pdf',{changed:'2022-01-05T12:00:00Z',dated:{days,line},...more});
 const own=()=>{const n=s.els.results.querySelector('.own');return n&&[n.textContent,n.dataset.tip]};
 const show=(q,row)=>{s.ask(q);s.answer([row]);return own()};
 assert.deepEqual(show('retainer',of(['2024-04-24'],'Marienhafen, 24 April 2024')),['24 April 2024','In the file: “Marienhafen, 24 April 2024”']);
 assert.match(s.rows()[0].said,/Dated 24 April 2024.*Changed 5 January 2022/);
 assert.equal(show('retainer',of(['2014-06-09','2014-09-06'],'Sent: 6/9/2014'))[0],'9 June or 6 September 2014');
 assert.equal(show('retainer',of(['2014-01-12','2013-12-13'],'Sent: x'))[0],'12 January 2014 or 13 December 2013');
 assert.equal(show('retainer',of(['2014-04-24'],'Bonn, 24.4.2014',{lines:[{line:2,text:'Bonn,  24.4.2014 retainer',matchedByte:17}]})),null,'the line below says it');
 assert.equal(show('retainer 2022',of(['2014-04-24'],'Bonn, 24.4.2014'))[0],'24 April 2014');
 assert.equal(s.rows()[0].aside,'24 April 2014','not the day its file was changed beside it');
 // "Choose dates" with none chosen yet is no list by days.
 s.run("deskClues.applied=()=>({when:'custom',start:null,end:null})");assert.equal(show('retainer',of(['2014-04-24'],'Bonn, 24.4.2014'))[0],'24 April 2014');
 show('retainer',s.row('/h/Case/Other.pdf',{changed:'2022-01-05T12:00:00Z'}));assert.equal(s.els.results.querySelector('.apart'),null);
});
test('in a list by days every row says the day it stands by: its own, else that it is the day of the change',()=>{
 const s=scene(),by=clue=>s.run('deskClues.applied=()=>('+JSON.stringify(clue)+')'),apart=()=>s.els.results.querySelectorAll('.apart').map(n=>[n.textContent,n.dataset.tip??null]);
 const day=(d,line)=>({dated:{days:[d],line}}),letter=(name,more)=>s.row('/h/Case/'+name,{changed:'2026-12-26T12:00:00Z',...more}),june=day('2024-06-06','Bonn, 6 June 2024');
 by({newest:true});s.ask('letter');
 s.answer([letter('Letter.pdf',june),letter('Reply.pdf'),s.row('/h/Case/Scan.pdf',{changed:'2026-12-25T12:00:00Z',...day('2023-02-01')}),s.row('/h/a.txt',{changed:null})]);
 assert.deepEqual(apart(),[['6 June 2024','In the file: “Bonn, 6 June 2024”'],['Changed 26 December 2026',null],['1 February 2023','From 1 February 2023']]);
 // Taken in by the day it was changed: that one stands there, not a day outside of those asked for.
 by({when:'month',start:'2026-11-27',end:'2026-12-26'});s.ask('letter 2');s.answer([letter('Letter.pdf',june),letter('Reply.pdf',day('2026-12-01'))]);
 assert.deepEqual(apart().map(a=>a[0]),['Changed 26 December 2026','1 December 2026']);
 by({when:'custom',start:'2024-06-06',end:null});s.ask('letter 3');s.answer([letter('Letter.pdf',june)]);
 assert.deepEqual(apart().map(a=>a[0]),['6 June 2024'],'the first day asked for is among them');
 // Here a day is said though its name says it, too: the days stand under one another.
 s.ask('letter 4');s.answer([letter('2024-06-06.pdf',{dated:{days:['2024-06-06'],named:true}})]);assert.deepEqual(apart().map(a=>a[0]),['6 June 2024']);
 // A mail says its day once, and one without any the day its file was changed.
 by({newest:true});s.ask('photos');
 s.answer([s.row('/h/Mail/1.msg',{kind:'msg',title:'Photos',changed:'2026-01-05T10:00:00Z',...day('2025-11-27'),lines:[{line:2,text:'From: Ada <ada@x.example> · 2025-11-27'}]}),
  s.row('/h/Mail/2.msg',{kind:'msg',title:'Pictures',changed:'2026-01-05T10:00:00Z',lines:[{line:2,text:'From: Ada <ada@x.example>'}]})]);
 assert.deepEqual(apart().map(a=>a[0]),['27 November 2025','Changed 5 January 2026']);
 s.answer([letter('Letter.pdf',june)],{daysFollow:true});assert.match(s.els.count.textContent,/Some files still stand by the day they were changed/);
});
test('a mailbox in a list by days stands by a mail and never by its own change',()=>{
 const s=scene(),apart=()=>s.els.results.querySelectorAll('.apart').map(n=>n.textContent);
 const box=(name,date,more)=>s.row('/h/Mail/'+name,{kind:'mbox',changed:'2026-12-26T12:00:00Z',lines:[{line:4,text:'the photos',matchedByte:4}],sources:[{first:4,last:5,mail:{number:1,subject:name,from:'Ada <ada@x.example>',date}}],...more});
 s.run('deskClues.applied=()=>({newest:true})');s.ask('photos');
 s.answer([box('a.mbox','2025-11-27'),box('b.mbox',null),box('c.mbox',null,{lines:[],sources:[],dated:{days:['2026-10-01']}})]);
 assert.deepEqual(apart(),['27 November 2025','No date','1 October 2026']);
});
test('a mailbox found by its name unfolds and opens at a mail of the days asked for',()=>{
 const s=scene(),job=()=>s.sent.filter(m=>m.kind==='read').at(-1).job;
 const box=()=>s.row('/h/Mail/Archive.mbox',{kind:'mbox',found_by:'name',has_record:true,opening:{outcome:'full'}});
 s.run("deskClues.applied=()=>({when:'custom',start:'2024-06-01',end:null})");s.ask('archive');s.answer([box()]);
 s.key('Enter');assert.deepEqual([...job().days],['2024-06-01',null]);
 readBack(s,'Delivery on Friday',{from:9,mail:{line:9}});stand(s);assert.match(s.els.results.querySelector('.openedWords').textContent,/Delivery on Friday/);
 assert.equal(s.run('Layout.wish(theSearch().rows[0]).at.line'),9);
 // None of those days in it: that is said.
 s.ask('archive 2');s.answer([box()]);s.key('Enter');s.window.letter({kind:'reading',id:job().id,ticket:job().ticket,error:'No mail in this mailbox is from these days.'});stand(s);
 assert.match(s.els.results.querySelector('.openedSaid').textContent,/No mail in this mailbox is from these days/);
});
test('a day its name says is not said again beside it, and photos and mails say theirs in their own words',()=>{
 const s=scene(),apart=row=>{s.ask('photos');s.answer([row]);return [s.els.results.querySelectorAll('.apart').map(n=>n.textContent).join(' | '),/Dated/.test(s.rows()[0].said)]};
 const dated={days:['2024-06-06']},of=(name,more)=>s.row('/h/Case/'+name,{changed:'2026-12-26T12:00:00Z',dated,...more});
 assert.deepEqual(apart(of('2024-06-06 Letter.pdf',{dated:{...dated,named:true}})),['',false]);
 assert.deepEqual(apart(of('a.jpg',{kind:'picture',taken:'2024-06-06'})),['',false]);
 assert.deepEqual(apart(of('1.msg',{kind:'msg',title:'Photos',lines:[{line:2,text:'From: Ada <ada@x.example> · 2024-06-06'}]})),['6 June 2024',false]);
});
test('a saved mail is known by its subject, sender and day, not by the number in its file name',()=>{
 const s=scene();s.ask('photos');
 s.answer([s.row('/h/Mail/2025-11-27 msg0341.eml',{kind:'mail',title:'Photos from the weekend',changed:'2025-11-27T10:00:00Z',lines:[{line:2,text:'From: Gareth Price <gareth@price.example> · 2025-11-27',matchedByte:6}]}),
  s.row('/h/Mail/A1.msg',{kind:'msg',title:'Photos from the weekend',lines:[{line:5,text:'the photos are attached',matchedByte:4}]}),
  s.row('/h/Mail/A2.eml',{kind:'mail',title:'From: Ada <ada@x.example>',lines:[{line:5,text:'more photos',matchedByte:5}]})]);
 assert.deepEqual(s.rows().map(r=>[r.name.textContent,r.lead]),[['Photos from the weekend','From Gareth Price'],['Photos from the weekend','the photos are attached'],['A2.eml','From: Ada <ada@x.example> … more photos']]);
 assert.equal(s.rows()[0].aside,'27 November 2025','two mails of one subject: when, and below it from whom, once');assert.equal(s.rows()[2].aside,null);
 assert.match(s.rows()[0].tip,/msg0341\.eml/);
 // Found by words that don't say whose they are, two of one subject name their senders.
 s.ask('attached');s.answer(['Gareth Price','Ada Lind'].map((who,i)=>s.row('/h/Mail/B'+i+'.eml',{kind:'mail',title:'Photos from the weekend',lines:[{line:5,text:'attached at last',matchedByte:0},{line:2,text:'From: '+who+' <a@x.example> · 2025-11-27'}]})));
 assert.deepEqual(s.rows().map(r=>r.aside),['Gareth Price, 27 November 2025','Ada Lind, 27 November 2025']);
 s.ask('msg0341');const kept={kind:'mail',title:'Photos from the weekend'};
 s.answer([s.row('/h/Mail/2025-11-27 msg0341.eml',{...kept,lines:[]}),s.row('/h/Mail/2025-12-01 msg0341.eml',{...kept,found_by:'name',lines:[]})]);
 assert.deepEqual(s.rows().map(r=>r.name.textContent),['2025-11-27 msg0341.eml','2025-12-01 msg0341.eml'],'asked for by its file name, it keeps it');
});
test('a file found by the name of a folder shows that folder',()=>{
 const s=scene();s.ask('bristol');const by={found_by:'name'};
 s.answer([s.row('/h/Fotos/Bristol trip/Tag 2/IMG_1.jpg',by),s.row('/h/Bristol/Bristol map.txt',{...by,...unread('full',undefined,'Clifton')}),s.row('/h/Bristol/Liste.txt',{...by,...unread('full',undefined,'Brot')})]);
 assert.deepEqual(s.rows().map(r=>r.lead),['Bristol trip / Tag 2','Clifton','Bristol']);
 assert.equal(s.els.results.querySelector('.lead').querySelector('mark').textContent,'Bristol');
 // Also when the search quotes a line that holds none of the words, plain or from a table.
 s.ask('hollow oak');s.answer([s.row('/h/Hollow Oak Bakery/Accounts 2022.xlsx',{lines:[{line:1,text:'0077 · Month Sales Costs VAT'}]}),
  s.row('/h/Hollow Oak Bakery/Orders.xlsx',{lines:[{line:1,text:'Month Sales',cellRowClue:[['A1','Month'],['B1','Sales']]}]}),s.row('/h/Hollow Oak Bakery/Brief.txt',{lines:[{line:1,text:'An Hollow Oak',matchedByte:3}]})]);
 assert.deepEqual(s.rows().map(r=>r.lead),['Hollow Oak Bakery','Hollow Oak Bakery','An Hollow Oak'],'a line that holds the words stays');
});
test('an iPhone photo that no program here reads says so once and shows no fault',()=>{
 const s=scene();s.ask('strand');
 const reason='drawing failed this computer has no program that can read HEIC photos';
 assert.ok(fs.readFileSync(path.join(__dirname,'../../../../../scans/src/photo.rs'),'utf8').includes('"'+reason.slice(15)+'"'),'the reason the reader stores');
 s.answer([s.row('/h/Strand.heic',{...unread('no-text',{waiting:0,failed:1,no_photo_reader:true}),kind:'picture'}),
  s.row('/h/Strand 2.heic',{...unread('no-text',{waiting:0,failed:1,no_photo_reader:false}),kind:'picture'})]);
 const [none,broken]=s.rows(),why='JustSearch can’t show iPhone photos (HEIC) on this computer. Found by name and date only.';
 assert.equal(none.sign,null);assert.ok(none.said.includes(why),none.said);
 assert.ok(broken.said.includes('This scan could not be read. Found by name only.'),'a photo that cannot be read is still told');
});
const standing=s=>s.run("list.rows.map(r=>r.file.name.split('.')[0]).join(' ')"),chosen=s=>s.run('current()?.file.name.split(".")[0]');
test('photos that no program here can show stay rows with their names',()=>{
 const s=scene(),heic=n=>s.row('/h/H'+n+'.heic',{...unread('no-text',{waiting:0,failed:1,no_photo_reader:true}),kind:'picture'});
 s.ask('hamburg');s.answer([heic(0),heic(1),heic(2),heic(3),...mixed(s,'PTT')]);
 assert.equal(s.run('list.tiles'),0,'one image to show is no line');assert.equal(s.rows()[0].name.textContent,'H0.heic');
 s.ask('hamburg 1');s.answer([heic(0),heic(1),...mixed(s,'PTPTP')]);
 assert.equal(standing(s),'P0 P2 P4 H0 H1 T1 T3');assert.equal(s.run('list.tiles'),3);
});
test('a mail found by its day says who sent it and that day, not a line with only a little word of the question',()=>{
 const s=scene();s.ask('boiler service 2024');
 const mail=(n,day,by)=>s.row('/h/Mail/'+n+'.msg',{kind:'msg',title:'Photos '+n,changed:day+'T10:00:00Z',lines:[{line:1,text:'Photos '+n},{line:2,text:'From: '+by+' <x@y.example> · '+day},{line:4,text:'thé figures for last month',matchedByte:0},{line:5,text:'öh the figures',matchedByte:4}]});
 const best=m=>({...m,lines:[m.lines[3],m.lines[0],m.lines[1]]});
 s.answer([best(mail(1,'2024-03-02','Ada')),best(mail(2,'2024-06-07','Ben'))],{little:['when','is','the']});
 assert.deepEqual(s.rows().map(r=>r.lead),['From Ada','From Ben']);
 assert.deepEqual(s.rows().map(r=>r.aside),['2 March 2024','7 June 2024']);
 assert.deepEqual(s.els.results.querySelectorAll('.apart').flatMap(n=>n.querySelectorAll('mark')).map(n=>n.textContent),['2024','2024']);
});
test('every place of copied files is one press away from a fresh list',()=>{
 const s=scene();s.ask('vertrag');const more=()=>s.run('morePlaces');
 s.answer(mixed(s,'TTTTTTTTTTTT'),{more:true,next:12,total:40});assert.equal(more().hidden,true,'no copies: nothing to show');
 s.ask('miete');s.answer(mixed(s,'TTTTTTTTTTTT'),{more:true,next:12,total:40,locations:55});
 assert.equal(more().hidden,false);assert.equal(more().textContent,'Show copies 15');assert.equal(more().attrs['aria-label'],'Show copies, all 55 locations');
 s.run('showAll()');assert.notEqual(more().hidden,s.els.callout.hidden,'said once, below or above');
 more().click();assert.equal(s.run('list.route'),'locations');
});
test('a narrow list keeps names and lines and gives the picture less',()=>{
 const s=scene();s.els.results.clientWidth=310;s.ask('boiler');s.answer([s.row('/h/Boiler service 2024.docx')]);
 assert.ok(s.els.results.classList.contains('tight'));
 s.els.results.clientWidth=600;s.run('measure()');assert.ok(!s.els.results.classList.contains('tight'));
 const css=text('look/results.css');
 assert.match(css,/\.tight \.row>\.face\{width:92px\}/);assert.doesNotMatch(css,/\.tight \.row \.lead\{display:none\}/);
});
test('the buttons of a row take nothing from its words',()=>{
 const s=scene();s.els.results.clientWidth=620;s.ask('hollow oak');
 const long=n=>s.row('/h/Engagement letter with the Hollow Oak Bakery '+n+'.pdf',{lines:[{line:1,text:'Between the bookkeeper and Hollow Oak Bakery Ltd',matchedByte:27}]});
 s.answer([long(1),long(2)]);const all=['Between the bookkeeper and Hollow Oak Bakery Ltd','Between the bookkeeper and Hollow Oak Bakery Ltd'];
 assert.deepEqual(s.rows().map(r=>r.lead),all);s.key('ArrowDown');assert.deepEqual(s.rows().map(r=>r.lead),all);
 assert.match(fs.readFileSync(p('look/results.css'),'utf8'),/\.words\{[^}]*padding-bottom:14px/,'their room lies below the words of every row, so nothing makes way');
 const css=text('look/results.css');
 assert.doesNotMatch(css.match(/\n\.words\{([^}]*)\}/)[1],/margin-right|padding-right/,'and none at their side');
});
// A layout as large as needed here: letters of one width, thirty to a line, two lines in sight.
test('the found word stays in sight, however wide its letters are',()=>{
 const s=scene();s.run('globalThis.getComputedStyle=()=>({lineHeight:"24px"})');s.els.results.clientWidth=620;s.ask('mortgage');
 const line='The optional method allows you to deduct the interest you paid on the mortgage of the house';
 s.answer([s.row('/h/a.pdf',{kind:'pdf',lines:[{line:1,text:line,matchedByte:70}]})]);
 const node=s.els.results.querySelectorAll('.row')[0],lead=node.querySelector('.lead');node.isConnected=true;
 const rect=Node.prototype.getBoundingClientRect;
 Node.prototype.getBoundingClientRect=function(){
  if(this===lead)return {top:0,bottom:40,left:0,right:300,height:40};
  const at=lead.kids.slice(0,lead.kids.indexOf(this)).map(n=>n.textContent).join('').length,row=Math.floor(at/30);
  return {top:row*20,bottom:row*20+20,left:at%30*10,right:(at%30+this.textContent.length)*10,height:20};
 };
 try{
  lead.replaceChildren(line.slice(0,70),Object.assign(new Node('mark'),{kids:[new Node('#text','mortgage')]}),line.slice(78));
  const settle=()=>s.run('n=>settleRows([n])')(node);settle();
  const m=lead.querySelector('mark').getBoundingClientRect();assert.ok(m.bottom<=40,'on one of the lines in sight');
  assert.match(lead.textContent,/^… .*mortgage of the house$/);
  const was=lead.textContent;settle();assert.equal(lead.textContent,was,'and is left alone once it is');
  // 35 letters kept of 70 begin just before a sign for left-out words.
  lead.replaceChildren('The optional method allows you to dedu … … Cabot Building Society, you ',Object.assign(new Node('mark'),{kids:[new Node('#text','mortgage')]}),' of the house');
  settle();assert.match(lead.textContent,/^… (?!…)/,'one sign for all that was left out');
 }finally{Node.prototype.getBoundingClientRect=rect}
});
test('the offer of newer results stands under the list and the filter above it: neither lies over a result',()=>{
 const s=laid(),area=id=>new RegExp('#find>#'+id+'\\{(?:[^}]*;)?grid-area:([^;}]+)').exec(text('look/layout.css'))[1];
 assert.notEqual(area('incoming'),area('results'));assert.doesNotMatch(/#incoming\{([^}]*)\}/.exec(text('look/results.css'))[1],/position|z-index/);
 s.ask('hafen');s.answer(Array.from({length:12},(_,i)=>s.row('/h/A'+i+'.txt')));const more=(id,h)=>{s.els[id].offsetHeight=h;s.run('Layout.fit()');return [parseFloat(s.els.find.style['--tall']),s.bar().h]};
 s.els.results.kids[0].offsetHeight=300;const [list,bar]=more('incoming',0);
 assert.deepEqual(more('incoming',34),[list,bar+48],'with room below, the bar grows and the list stays as it is');
 s.els.results.kids[0].offsetHeight=5000;const full=more('incoming',0);
 assert.deepEqual(more('incoming',34),[full[0]-48,full[1]],'without room the list ends above it');
 more('incoming',0);assert.deepEqual(more('findLines',90),[full[0]-90,full[1]],'the lines above, the filter among them');
 assert.doesNotMatch(/#clueDrawer[^{]*\{([^}]*)\}/.exec(text('look/search.css'))[1],/position|inset/);
});
test('the filter stays while its results are used and goes with the button, Escape or the list',()=>{
 const s=laid(),d=s.els.clueDrawer,press=()=>{for(const f of s.els.narrowSearch.handlers.click)f({})},esc=()=>{let over=false;for(const f of s.window.on.keydown)if(!over)f({key:'Escape',target:s.input,preventDefault(){},stopPropagation(){},stopImmediatePropagation(){over=true}})};s.els.clueDrawer.contains=()=>false;
 s.ask('hafen');s.answer([s.row('/h/A.txt')]);press();assert.equal(d.hidden,false);
 s.tell('pointerdown',{target:Object.assign(new Node('i'),{closest:()=>({})})});s.tell('focusin',{target:Object.assign(new Node('i'),{closest:()=>({})})});assert.equal(d.hidden,false,'a press on a result leaves it open');
 press();assert.equal(d.hidden,true);press();esc();assert.equal(d.hidden,true);assert.equal(s.input.value,'hafen','Escape closed the filter and nothing else');
 press();const kind=Object.assign(new Node('select'),{closest:q=>q==='#clueDrawer'?d:null});let took=0;s.input.focus=()=>took++;s.key('k',{ctrlKey:true,target:kind});assert.equal(took,1,'the keys of the whole window hold in it too');
 s.run('Layout.fold()');assert.equal(d.hidden,true,'folded away it is closed, so that the next Escape does something');
});
test('the found word stays in view when a row is narrow',()=>{
 const text='Ruth Hale Bookkeeping, 27 Cotham Vale, on the corner of the old market square, near the station, Bristol BS6 6EF';
 const lead=(wide,line=text)=>{const s=scene();s.els.results.clientWidth=wide;if(wide<600)s.run('innerWidth=660');s.ask('bristol');s.answer([s.row('/h/Invoice 2025-273.pdf',{lines:[{line:2,text:line,matchedByte:39}]})]);return [s.rows()[0].lead,s.run('leadRoom(labelFor(list.rows[0]))')]};
 assert.equal(lead(1200)[0],text,'from its beginning where there is room');
 for(const wide of [620,480,360]){const [l,room]=lead(wide);assert.match(l,/^… .*Bristol BS6 6EF$/);assert.ok(l.indexOf('Bristol')+7<=room+2,wide+' '+l)}
 assert.equal(lead(210,'Monthly payroll … Bristol BS6')[0],'… Bristol BS6','one sign for what was left out');
});
test('images stand in one line on top when at least three are among the first answers, the others below in their order',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'TPTTPTPTTTTT'));
 assert.equal(standing(s),'P1 P4 P6 T0 T2 T3 T5 T7 T8 T9 T10 T11');assert.equal(s.run('list.tiles'),3);
 assert.equal(s.els.results.querySelectorAll('.tile').length,3);
 s.ask('hamburg 1');s.answer(mixed(s,'TPTTPTTTTTTT'));
 assert.equal(s.run('list.tiles'),0,'two images are no line');assert.equal(standing(s),'T0 P1 T2 T3 P4 T5 T6 T7 T8 T9 T10 T11');
 s.ask('hamburg 2');s.answer(mixed(s,'TPPPPPPPPTTT'));
 assert.equal(s.run('list.tiles'),6,'one line, whatever the number');
 assert.equal(standing(s),'P1 P2 P3 P4 P5 P6 T0 T9 T10 T11','no image stands among the rows');
 // Three of them keep a good size.
 s.els.results.clientWidth=600;s.run('measure()');
 s.ask('hamburg 3');s.answer(mixed(s,'TPTTPTPTTTTT'));assert.deepEqual([s.run('list.tiles'),s.run('list.cols')],[3,3]);
});
test('the last place of a full line says how many images there are beyond it and opens them all; Back returns',()=>{
 const s=scene(),tile=i=>s.run('list').mounted.get(i),beyond=()=>s.els.results.querySelectorAll('.beyond').map(n=>n.textContent);
 s.ask('hamburg');s.answer(mixed(s,'TPPPPPPPTTTT'),{more:true,next:12,total:14});
 assert.deepEqual(beyond(),['+2']);assert.equal(tile(5).attrs['aria-label'],'Show all 7 images');assert.ok(!tile(4).classList.contains('pile'));
 assert.match(text('look/results.css'),/\.pile>\.face\.film::before\{display:none\}/,'no play sign on the number');
 s.answer([photo(s,'P12'),paper(s,'T13')],{from:12,next:14,total:14});
 assert.deepEqual(beyond(),['+3'],'counted on as more arrive');assert.equal(standing(s),'P1 P2 P3 P4 P5 P6 T0 T8 T9 T10 T11 T13');
 assert.equal(s.run('moreRows.hidden'),true,'nothing counted twice');
 s.run('select(5)');assert.equal(tile(5).querySelector('.caption').textContent,'Show all 8 images');assert.ok(tile(5).classList.contains('tooled'));assert.equal(tile(5).attrs['aria-label'],'Show all 8 images');assert.equal(s.run('rowTools').isConnected||false,false,'no file, no buttons for one');
 const opened=s.sent.length;s.key('Enter',{ctrlKey:true});
 assert.equal(s.sent.slice(opened).some(m=>m.kind==='open'),false);
 assert.equal(standing(s),'P1 P2 P3 P4 P5 P6 P7 P12');assert.equal(s.run('list.tiles'),8);assert.deepEqual(beyond(),[]);assert.equal(s.els.allResults.hidden,false);
 s.key('ArrowRight');assert.equal(chosen(s),'P7');
 s.key('Escape');assert.equal(s.input.value,'hamburg','Back first, the question stays');assert.equal(s.els.allResults.hidden,true);
 assert.deepEqual(beyond(),['+3']);assert.equal(s.run('list.index'),5,'back at the place that opened them');
 s.key('Enter');assert.equal(s.run('list.images'),true);assert.equal(s.large(),null);s.els.allResults.onclick();
 tile(5).click();assert.equal(s.run('list.images'),true);
 s.ask('hamburg 1');s.answer(mixed(s,'PPPPPPTTTTTT'));assert.deepEqual(beyond(),[],'a line that is just full hides nothing');assert.equal(s.run('list.tiles'),6);assert.equal(s.els.allResults.hidden,true);
});
const readBack=(s,text,more={})=>{const job=s.sent.filter(m=>m.kind==='read').at(-1).job;s.window.letter({kind:'reading',id:job.id,ticket:job.ticket,body:{text,from:job.line,outcome:'full',...more}});return job};
test('a press on a row opens the part under it, the rows below make room, and one more press closes it',()=>{
 const s=scene();s.ask('hafen');s.els.results.clientHeight=900;s.answer(mixed(s,'TTTT'));
 const row=i=>s.run('list').mounted.get(i),top=i=>s.run('rowTop('+i+')'),was=[0,1,2,3].map(top);
 row(1).click();assert.equal(chosen(s),'T1');assert.equal(opened(s),null,'its words are on their way');
 readBack(s,'Fahrplan\nAb Hafen 9:12');stand(s);
 const gap=s.run('list.opened.gap');assert.ok(gap>0);assert.deepEqual([0,1,2,3].map(top),[was[0],was[1],was[2]+gap,was[3]+gap]);
 assert.equal(parseFloat(row(2).style.top),was[2]+gap);assert.equal(parseFloat(row(1).style.height),136+gap);
 assert.equal(s.run('indexAt(withoutGap(rowTop(2)+5))'),2);assert.equal(s.large(),null,'nothing changes on the right');
 row(2).click();readBack(s,'Hafenmeister');stand(s);assert.equal(opened(s),'T2');assert.equal(row(1).classList.contains('open'),false,'one at a time');assert.equal(parseFloat(row(1).style.height),136);
 assert.equal(s.els.results.querySelectorAll('.opened').length,1);
 row(2).click();stand(s);assert.equal(opened(s),null);assert.deepEqual([0,1,2,3].map(top),was);assert.equal(s.els.results.querySelectorAll('.opened').length,0);
});
test('the part of a file changed or gone since the last check says so above the saved words in the words of every place, the whole sentence on pointing, with the act that helps',()=>{
 const look=(since,more={},body={})=>{
  const s=scene();s.window.letter({...s.status,...more});s.ask('thesis');s.answer([s.row('/h/Uni/thesis_v7.docx',{kind:'docx'})]);
  s.key('Enter');readBack(s,'Final version submitted',{...(since?{since}:{}),...body});stand(s);
  return {s,note:s.els.results.querySelector('.openedNow')};
 };
 const said=n=>{const [p]=n.kids,more=p.querySelector('.sr').textContent;return [p.textContent.replace(more,''),more.slice(2),p.dataset.tip]};
 const changed=look('changed'),whole='JustSearch shows it here once it has read the new contents. Below is its text from the last check.';
 assert.deepEqual(said(changed.note),['Changed, not read yet',whole,whole]);
 changed.note.querySelectorAll('button').find(b=>b.textContent==='Check now').click();
 assert.equal(changed.s.sent.filter(m=>m.kind==='refresh').length,1);
 assert.deepEqual(said(look('gone').note).slice(0,2),['Moved or deleted','It is no longer where JustSearch last saw it. Below is its text from the last check.']);
 assert.doesNotMatch(said(look('changed',{},{text:'',sheet:{name:'Kasse',cells:[{r:1,c:1,v:'742'}]}}).note)[1],/Below/,'no text, no promise of it');
 assert.equal(look(null).note,null,'a file as the last check saw it has no note');
 assert.equal(look('changed',{busy:true,run:{work:'walking'}}).note.querySelectorAll('button').length,0,'no Check now while a check runs');
});
test('the cells in a part say in a few words which they are, the whole sentence on pointing',()=>{
 const look=whole=>{
  const s=scene();s.ask('haushaltsbuch');s.answer([s.row('/h/Bank/Haushaltsbuch 2025.xlsx',{kind:'xlsx'})]);
  s.key('Enter');readBack(s,'0049\nMonat\tMiete',{sheet:{name:'0049',whole,cells:[{r:1,c:1,v:'Monat'},{r:1,c:2,v:'Miete',cited:!whole}]}});stand(s);
  const caption=s.els.results.querySelector('figcaption');return [caption.children[0].textContent,tipOf(caption.children[0]),caption.querySelector('.sr').textContent];
 };
 const all='All cells. Original formatting and formulas are not shown.',some='Cited cell B1. Selected rows and columns. Original formatting and formulas are not shown.';
 assert.deepEqual(look(true),['All cells, without formulas',all,all]);assert.deepEqual(look(false),['Some rows and columns, without formulas',some,some]);
});
test('the pressed row stays under the hand, and goes up only as far as its part needs',()=>{
 const open=(tall,index,scroll)=>{const s=scene();s.els.results.clientHeight=tall;s.ask('hafen');s.answer(mixed(s,'TTTTTTTT'));s.els.results.scrollTop=scroll;
  const y=()=>s.run('rowTop('+index+')')-s.els.results.scrollTop,before=y();s.run('list').mounted.get(index).click();readBack(s,'Ab Hafen');stand(s);return [before,y(),s.run('list.opened.gap')]};
 const [a,b]=open(900,3,136);assert.equal(a,b);
 const [c,d,gap]=open(700,3,0);assert.ok(d<c);assert.ok(d+4+136+gap<=700,'the part ends in the window');
 assert.equal(open(300,2,0)[1],2,'never above the edge');
});
test('the part holds the found line with what stands around it; a mail never shows its neighbours',()=>{
 const s=scene();s.ask('hafen');const r=s.row('/h/Plan.txt',{lines:[{line:40,text:'Ab Hafen 9:12',sourceJump:'j',matchedByte:3}],sources:[{jump:'j',line:40}]});s.answer([r]);
 s.key('Enter');const job=readBack(s,'vier davor\n\n\n\nAb Hafen 9:12\nAn Markt 9:40');stand(s);
 assert.deepEqual([job.line,job.jump],[36,'j']);const box=s.els.results.querySelector('.openedWords');
 assert.deepEqual(box.querySelectorAll('p').map(n=>n.textContent),['vier davor','Ab Hafen 9:12','An Markt 9:40']);
 assert.equal(box.querySelector('.here').querySelector('mark').textContent,'Hafen');
 const mail={number:7,subject:'Fahrplan',from:'a@b.example',date:'2025-01-02'};
 s.ask('hafen mail');s.answer([s.row('/h/In.mbox',{kind:'mbox',lines:[{line:90,text:'Hafen',sourceJump:'m',matchedByte:0}],sources:[{jump:'m',line:90,mail}]})]);
 s.key('Enter');const asked=s.sent.filter(m=>m.kind==='read').at(-1).job;assert.deepEqual([asked.mail,asked.line,asked.jump],[7,90,null]);
});
test('a file without words says why under its row and offers the original',()=>{
 const s=scene();s.ask('tresor');s.answer([s.row('/h/Tresor.docx',{kind:'docx',found_by:'name',has_record:false,outcome:'failed encrypted with a password'}),s.row('/h/Tresor leer.txt',{found_by:'name',...unread('full')})]);
 s.key('Enter');stand(s);const box=s.els.results.querySelector('.openedSaid');assert.equal(box.kids[0].textContent,'Locked with a password. JustSearch can’t open it, so its words can’t be found.');assert.equal(box.kids[0].dataset.tip,'JustSearch can’t open it, so its words can’t be found.','only the first words are seen');
 box.querySelector('button').click();assert.equal(s.sent.filter(m=>m.kind==='open').length,1);
 s.run('list').mounted.get(1).click();readBack(s,'');stand(s);
 assert.match(s.els.results.querySelectorAll('.openedSaid').at(-1).textContent,/Found by name or folder/);
});
// What became of a file since the search saw it (Item.STATES). `part` is the last part asked for.
function lost(why,more={}){
 const s=scene();let part;s.window.FileView.shows=k=>k==='docx';s.window.FileView.part=(host,file,on)=>{part=on;return {place:()=>null,close(){}}};
 s.ask('brief');s.answer([s.row('/h/Brief.docx',{kind:'docx',lines:[{line:2,text:'Brief',sourceJump:'j',matchedByte:0}],...more}),s.row('/h/Anderer Brief.txt')]);
 s.key('Enter');part.trouble({why});
 const read=()=>s.sent.filter(m=>m.kind==='read').length,box=q=>s.els.results.querySelector(q);
 return {s,read,box,tools:()=>s.tools().querySelectorAll('button').map(b=>b.dataset.resultAction)};
}
test('a file that was moved or can’t be reached is told in the words of every place, with the act that helps',()=>{
 for(const [why,words,act] of [['gone','Moved or deleted','Search for it'],['away','Its folder can’t be reached','Try again']]){
  const {s,read,box}=lost(why);assert.equal(read(),1,why);readBack(s,'Sehr geehrte');stand(s);
  const note=box('.openedNow');assert.ok(note.kids[0].textContent.startsWith(words+'.'));assert.equal(note.kids[1].textContent,act);assert.match(box('.openedWords').textContent,/Sehr geehrte/,'what the search read stays readable');
  const sent=s.sent.length;note.querySelector('button').click();
  if(why==='gone'){assert.equal(s.run('input').value,'Brief');assert.equal(s.sent.filter(m=>m.kind==='refresh').length,1)}
  if(why==='away')assert.equal(s.sent.length,sent,'the part itself is tried again');
 }
});
test('of a file whose folder was left out nothing is shown, and no act is offered',()=>{
 const {read,box,s}=lost('left-out');stand(s);assert.equal(read(),0);assert.match(box('.openedSaid').textContent,/^Left out of Search\./);assert.equal(box('.openedSaid').kids.length,1);
});
test('once a file is known to be moved or deleted, its row offers nothing that can’t work',()=>{
 const {s,tools}=lost('gone');assert.deepEqual(tools(),[]);s.key('ArrowDown');assert.deepEqual(tools(),['open','keep'],'the others do');
 s.key('ArrowUp');s.window.letter(homeSpace([keptFile(s.run('current().file.identity'))]));s.key('ArrowDown');s.key('ArrowUp');assert.deepEqual(tools(),['keep'],'a kept one can be taken out');
});
test('the menu of a file that is gone holds what still works',()=>{
 const {s}=lost('gone');s.window.letter(homeSpace());const body=s.run('document').body=new Node('div');s.run('document').removeEventListener=()=>{};s.window.removeEventListener=()=>{};
 s.key('F10',{shiftKey:true});assert.deepEqual(body.querySelector('.rowMenu').querySelectorAll('button').map(b=>b.attrs['aria-label']),['Open','Copy path']);
});
test('the small picture already tells that a file is gone',()=>{
 const s=scene();s.els.results.clientWidth=600;s.ask('brief');s.answer([s.row('/h/Brief.pdf',{kind:'pdf'})]);
 s.window.letter({kind:'preview',id:s.run('pages.id'),ticket:s.run('current().ticket'),page:1,small:'thumb',error:'x',state:'gone',why:null});
 assert.ok(!s.tools().querySelectorAll('button').some(b=>b.dataset.resultAction==='keep'));
});
test('Open original on a file that is gone says so in the same words',()=>{
 const s=scene();s.ask('brief');s.answer([s.row('/h/Brief.txt')]);s.tools().querySelectorAll('button')[0].click();const {job}=s.sent.findLast(m=>m.kind==='open');
 s.window.letter({kind:'handoff',id:job.id,ticket:job.ticket,error:'x',state:'gone'});assert.match(s.els.message.textContent,/^Moved or deleted\. It is no longer where/);assert.ok(!s.tools().querySelectorAll('button').some(b=>b.dataset.resultAction==='keep'));
});
test('a page found by its words shows that page, a file found by its name its first page',()=>{
 const s=scene();s.ask('hafen');s.answer([s.row('/h/A.pdf',{kind:'pdf',lines:[{line:9,text:'Hafen',sourceJump:'j',matchedByte:0}],sources:[{jump:'j',line:9,page:3}]}),s.row('/h/Hafen.pdf',{kind:'pdf',found_by:'name',lines:[{line:30,text:'Inhalt',sourceJump:'k'}],sources:[{jump:'k',line:30,page:4}]})]);
 s.key('Enter');const view=s.sent.filter(m=>m.kind==='view').at(-1).ask;assert.deepEqual([view.op,view.handle,view.part],['open',s.run('list.rows[0].ticket'),true]);
 s.key('ArrowDown');const before=s.sent.length;s.key('Enter');
 assert.ok(!s.sent.slice(before).some(m=>m.kind==='view'&&m.ask.op==='open'));
 const job=s.run('Opened.job()');assert.deepEqual([job.small,job.page,job.ticket],['part',1,s.run('list.rows[1].ticket')]);
 s.window.letter({kind:'preview',id:s.run('pages.id'),ticket:job.ticket,page:1,small:'part',image:{png:'AA==',width:1000,height:1400}});stand(s);
 assert.equal(opened(s),'Hafen');assert.ok(s.els.results.querySelector('.fvPart').querySelector('img'));
});
test('an unread scan shows its page with what is not read yet over it, and only words where no page can be drawn',()=>{
 const s=scene(),open=name=>{s.ask(name);s.answer([s.row('/h/'+name+'.pdf',{...unread('no-text',{waiting:2,failed:0}),kind:'pdf',found_by:'name'})]);s.key('Enter')};open('scan0007');
 const came=more=>{const job=s.run('Opened.job()');s.window.letter({kind:'preview',id:s.run('pages.id'),ticket:job.ticket,page:1,small:'part',...more});stand(s)};
 came({image:{png:'AA==',width:1000,height:1400,limits:{waiting:2}}});const part=s.els.results.querySelector('.opened');
 assert.ok(part.querySelector('.fvPart').querySelector('img'));assert.equal(part.querySelector('.fvLimits')?.textContent,'2 scanned pages not read yet');assert.equal(part.querySelector('.openedSaid'),null);
 const [line,page]=part.querySelector('.openedRoom').children;Object.assign(line,{offsetWidth:700,offsetHeight:28});Object.assign(page,{offsetWidth:500,offsetHeight:340,offsetTop:28});s.run('Opened.refit()');
 const b=part.querySelector('.openLarge').style;assert.deepEqual([b.left,b.top],['470px','326px'],'the button stands in the lower right corner of the page');
 open('scan0008');came({error:'No preview is available for this page.',lost:'broken'});
 assert.match(s.els.results.querySelector('.openedSaid').textContent,/^This scan is not read yet/);assert.equal(s.els.results.querySelector('.fvLimits'),null);
});
test('Escape closes the part before it clears the question; a late answer opens nothing',()=>{
 const s=scene();s.ask('hafen');s.answer(mixed(s,'TT'));s.key('Enter');readBack(s,'Hafen');stand(s);
 s.key('Escape');stand(s);assert.equal(opened(s),null);assert.equal(s.input.value,'hafen');
 s.run('Opened.open(1)');const o=s.run('Opened.waiting()');s.run('Opened.close()');s.run('globalThis.late=null');assert.ok(o.gone);readBack(s,'Hafen');stand(s);assert.equal(opened(s),null);
 s.key('Escape');assert.equal(s.input.value,'');
});
test('a new question closes the part; the same question asked again keeps it, and all rows once they are shown',()=>{
 const s=scene();s.ask('hafen');const hits=mixed(s,'T'.repeat(14));s.answer(hits);s.run('showAll()');s.key('ArrowDown');s.key('Enter');readBack(s,'Hafen');stand(s);
 const panel=s.els.results.querySelector('.opened');s.run('ask(true)');assert.equal(opened(s),null);s.answer(hits.map(h=>({...h,ticket:'n'+h.ticket})));
 assert.equal(opened(s),'T1');assert.equal(s.els.results.querySelector('.opened'),panel);assert.equal(s.run('shownRows()'),14,'what was shown stays shown');
 s.ask('hafen 2');s.answer(hits.map(h=>({...h,ticket:'m'+h.ticket})));assert.equal(opened(s),null);assert.equal(s.els.results.querySelectorAll('.opened').length,0);assert.equal(s.run('list.all'),false);
 // A text that stands is not asked for again, one still waiting is.
 for(const [text,asked] of [['Ab Hafen 9:12',1],['',2]]){
  const s=scene();let comes;s.run('globalThis.asked=0');s.window.FileView.part=(host,file,on)=>{s.run('asked++');
   const box=new Node('div'),doc=new Node('div');box.className='fvPart fvText';doc.className='fvDoc';if(text)doc.append(Object.assign(new Node('p'),{textContent:text}));box.append(doc);host.append(box);comes=()=>on.ready({page:null});return {place:()=>null,close(){}}};
  s.ask('hafen');const hits=[paperRow(s,'A.pdf'),paperRow(s,'B.pdf')];s.answer(hits);s.key('ArrowDown');s.key('Enter');comes();stand(s);assert.equal(s.run('asked'),1);
  s.run('ask(true)');s.answer(hits.map(h=>({...h,ticket:'n'+h.ticket})));assert.equal(s.run('asked'),asked,text||'nothing drawn yet');
 }
 // What it waited for may come while the list is asked again: it stands there with the list.
 for(const empty of [false,true]){
  const s=scene();let comes;s.run('globalThis.asked=0');
  s.window.FileView.part=(host,file,on)=>{s.run('asked++');comes=()=>{const box=new Node('div'),page=new Node('div');box.className='fvPart';page.className='fvPage';box.append(page);host.append(box);on.ready({page:1})};return {place:()=>null,close(){}}};
  s.ask('hafen');const hits=[paperRow(s,'A.pdf'),paperRow(s,'B.pdf')],anew=n=>hits.map(h=>({...h,ticket:n+h.ticket}));s.answer(hits);s.key('ArrowDown');
  s.run('globalThis.slow=null;setTimeout=(f,ms)=>{if(ms===160)slow=f;return 1}');s.key('Enter');s.run('slow()');stand(s);
  assert.ok(opened(s),'it stands open before its page is here');
  s.run('ask(true)');if(empty)s.run('detach()');comes();stand(s);assert.equal(opened(s),null);
  s.answer(anew('n'));stand(s);assert.equal(s.run('asked'),1,'not asked for again');
  assert.equal(s.run('list.opened.index'),1);assert.ok(s.run('list.opened.host').querySelector('.fvPage'));assert.equal(s.run('list.opened.next'),null);
 }
});
test('a part asked for again before it came leaves nothing behind, and the last one is what stands there',()=>{
 const s=scene(),comes=[],wait=later(s);s.window.FileView.part=(host,file,on)=>{comes.push(()=>{const box=new Node('div'),page=new Node('div');box.className='fvPart';page.className='fvPage';box.append(page);host.append(box);on.ready({page:1})});return {place:()=>null,close(){}}};
 s.ask('hafen');s.answer([paperRow(s,'A.pdf'),paperRow(s,'B.pdf')]);s.key('ArrowDown');s.key('Enter');comes[0]();stand(s);
 const panel=s.run('list.opened').panel,rooms=()=>panel.querySelectorAll('.openedRoom'),wide=w=>{panel.clientWidth=w;s.run('Opened.refit()')};
 const settled=n=>{stand(s);assert.equal(comes.length,n,'asked for');assert.deepEqual([rooms().length,!!rooms()[0].querySelector('.fvPage'),s.run('list.opened').host===rooms()[0],s.run('list.opened.next')],[1,true,true,null])};
 settled(1);wide(400);wait(180);wide(800);wait(180);comes[2]();settled(3);
 // Both came, the second one while the first still took its place.
 wide(400);wait(180);wide(800);comes[3]();assert.ok(s.run('Move.running()'));wait(180);comes[4]();const last=rooms().at(-1);settled(5);assert.equal(rooms()[0],last);
});
test('movement: something new finishes it at once, and reduced motion shows only the end',()=>{
 const s=scene();s.run('globalThis.seen=[];globalThis.left=null;requestAnimationFrame=f=>{left=f;return 1}');
 s.run("Move.run(p=>seen.push('a'+p),()=>seen.push('a done'));left(1000);left(1150)");
 assert.ok(Number(s.run('seen.at(-1)').slice(1))<.2,'one short hold-up is waited for');s.run('for(const t of [1190,1230,1270])left(t)');
 assert.equal(s.run('seen[0]'),'a0');const mid=Number(s.run('seen.at(-1)').slice(1));assert.ok(mid>.2&&mid<.9,'under way: '+mid);
 s.run("Move.run(p=>seen.push('b'+p),()=>seen.push('b done'))");assert.deepEqual(Array.from(s.run('seen.slice(-3)')),['a1','a done','b0']);
 s.run('for(let t=1000;t<1800;t+=40)left(t)');assert.equal(s.run('seen.at(-1)'),'b done');assert.equal(s.run('Move.running()'),false);
 s.run("seen=[];matchMedia=()=>({matches:true});Move.run(p=>seen.push('c'+p),()=>seen.push('c done'))");assert.deepEqual(Array.from(s.run('seen')),['c1','c done']);
});
test('a file without a page picture shows its own lines as a small sheet, with its kind only where the name does not say it',()=>{
 const s=scene();s.ask('hafen');s.answer([s.row('/h/Plan.txt',{lines:[{line:1,text:'Fahrplan'},{line:4,text:'Ab Hafen 9:12',matchedByte:3}]})]);
 const face=s.run('list').mounted.get(0).querySelector('.face');assert.deepEqual(face.querySelectorAll('p').map(n=>n.textContent),['Ab Hafen 9:12','Fahrplan']);
 assert.equal(face.querySelector('mark').textContent,'Hafen');assert.equal(face.querySelector('.sign'),null);assert.equal(face.attrs['aria-hidden'],'true');
 s.ask('hafen 9');s.answer([s.row('/h/README',{lines:[{line:1,text:'Ab Hafen 9:12',matchedByte:3}]})]);
 assert.ok(s.run('list').mounted.get(0).querySelector('.sign'),'a name without an ending');
});
test('little words beside others stay unmarked, in the row and in the reader',()=>{
 const s=scene(),marked=()=>s.els.results.querySelectorAll('.lead').flatMap(n=>n.querySelectorAll('mark')).map(n=>n.textContent);
 s.ask('letter from the landlord');s.answer([s.row('/h/Lease.txt',{lines:[{line:1,text:'A letter from the landlord about the roof',matchedByte:2}]})],{little:['from','the']});
 assert.deepEqual(marked(),['letter','landlord']);
 assert.equal('from the landlord'.match(s.run('regexFor(wordsShown(list.rows[0]),list.rows[0].little)'))?.join(),'landlord');
 s.ask('the who');s.answer([s.row('/h/Band.txt',{lines:[{line:1,text:'The Who live',matchedByte:0}]})],{little:[]});
 assert.deepEqual(marked(),['The','Who']);
});
const alike=(s,n,more={})=>s.row('/h/Fotos/'+n+'.jpg',{kind:'picture',found_by:'name',alike:true,outcome:'no-text',...more});
const looks=(s,rows,more={})=>s.window.letter({kind:'looks',id:s.run('list.id'),at:'a',rows,...more});
test('pictures that look like the question stand after every certain image, also over a list in use',()=>{
 const s=scene(),fresh=(q,order,more)=>{s.ask(q);s.answer(mixed(s,order),more)};
 fresh('boot am see','TPTT');looks(s,[alike(s,'A0'),alike(s,'A1')]);
 assert.equal(standing(s),'P1 A0 A1 T0 T2 T3','a line from the first such picture on');assert.equal(s.run('list.tiles'),3);
 assert.equal(chosen(s),'T0','the best answer stays chosen');
 const tile=s.run('list').mounted.get(1);assert.match(tile.attrs['aria-label'],/Looks like it/);assert.equal(tile.attrs['aria-setsize'],'6');
 assert.match(s.els.count.textContent,/Includes 2 pictures by how they look/);
 fresh('boot 1','TT');s.run('select(1)');looks(s,[alike(s,'A0')]);
 assert.equal(standing(s),'A0 T0 T1');assert.equal(s.run('list.tiles'),1);assert.equal(chosen(s),'T1','the choice stays');
 s.window.letter(s.status);s.run('look.previews=false');fresh('boot 1b','TT');looks(s,[alike(s,'A0')]);
 assert.equal(standing(s),'T0 T1 A0','no line without previews');assert.equal(s.rows()[2].lead,'Looks like it');s.run('look.previews=true');
 fresh('boot 2','TT');looks(s,[alike(s,'A0')],{at:'b'});looks(s,[alike(s,'A0')],{id:s.run('list.id')-1});
 assert.equal(standing(s),'T0 T1','not of another search or an older index');
 // One that its words found too stands once, as certain.
 s.ask('boot 3');const same=photo(s,'P0');s.answer([same,...mixed(s,'TT')]);looks(s,[alike(s,'P0',{file:{...same.file}}),alike(s,'A1')]);
 assert.equal(standing(s),'P0 A1 T0 T1');
 // Known from an earlier search they come with the answer; before it, they wait for it.
 fresh('boot 4','TT',{alike:[alike(s,'A0')]});assert.equal(standing(s),'A0 T0 T1');
 s.ask('boot 5');looks(s,[alike(s,'A0')]);assert.equal(s.run('list.rows.length'),0);s.answer(mixed(s,'TT'));assert.equal(standing(s),'A0 T0 T1');
 s.ask('boot 6');s.answer(mixed(s,'PPPP'),{pictures:true,more:true,next:12,total:40});looks(s,[alike(s,'A0')]);
});
test('the line of pictures comes on top whenever it comes: seen at the top, above a list scrolled down, under nobody’s hand',()=>{
 const s=scene(),after=later(s),box=s.els.results,top=n=>s.run("rowTop(list.rows.findIndex(r=>r.file.name.startsWith('"+n+"')))")-box.scrollTop;
 const press=type=>{for(const f of s.run('document').handlers[type])f({type,buttons:type==='pointerdown'?1:0})};
 const fresh=(q,order='TTTTTT')=>{s.ask(q);after(0);s.answer(mixed(s,order));box.clientHeight=900;box.scrollTop=0};
 // At the top: the first result opened by a key, before the pictures are there.
 fresh('toy tram');s.key('Enter');readBack(s,'Hafen');stand(s);looks(s,[alike(s,'A0')]);
 assert.equal(standing(s),'A0 T0 T1 T2 T3 T4 T5');assert.equal(s.run('list.tiles'),1);assert.equal(box.scrollTop,0,'the line is in sight');
 assert.equal(opened(s),'T0','what is open stays open');assert.equal(chosen(s),'T0');assert.equal(s.run('list.opened.index'),1);
 // Still being opened, and a picture's own row while it is open.
 fresh('toy tram 1');s.key('ArrowDown');s.key('Enter');looks(s,[alike(s,'A0')]);readBack(s,'Hafen');stand(s);assert.equal(opened(s),'T1');assert.equal(s.run('list.opened.index'),2);
 fresh('toy tram 2','TPT');s.run('Opened.open(1)');stand(s);looks(s,[alike(s,'A0')]);assert.equal(standing(s),'A0 T0 P1 T2');
 // Scrolled down: above, and nothing in sight moves.
 fresh('toy tram 3','TPTTTT');box.scrollTop=150;const were=['T0','P1','T2','T3'].map(top);looks(s,[alike(s,'A0')]);
 assert.equal(standing(s),'A0 T0 P1 T2 T3 T4 T5');assert.deepEqual(['T0','P1','T2','T3'].map(top),were);assert.ok(box.scrollTop>150);
 // While a button is down or a menu open nothing moves; right after it does.
 fresh('toy tram 5');press('pointerdown');looks(s,[alike(s,'A0')]);after(100);assert.equal(s.run('list.tiles'),0,'not under a held button');
 press('pointerup');after(100);assert.equal(s.run('list.tiles'),1);
 fresh('toy tram 6');s.run("document.querySelector=q=>q.includes('.spaceMenu')?{}:null");looks(s,[alike(s,'A0')]);after(100);assert.equal(s.run('list.tiles'),0,'not under an open menu');
 s.run('document.querySelector=()=>null');after(100);assert.equal(s.run('list.tiles'),1);
 fresh('toy tram 7');press('pointerdown');looks(s,[alike(s,'A0')]);fresh('toy tram 8');press('pointerup');after(100);assert.equal(s.run('list.tiles'),0,'not those of an earlier search');
});
test('a press just as the pictures come opens the row it was aimed at, and a row chosen in sight stays in sight',()=>{
 const s=scene(),box=s.els.results,rows=()=>[...s.run('list').mounted];
 const rect=Node.prototype.getBoundingClientRect,contains=Node.prototype.contains;
 Node.prototype.contains=function(n){return n===this||this.kids.some(k=>k.contains(n))};
 Node.prototype.getBoundingClientRect=function(){
  const t=s.run('list.toolsAt');if(this===s.tools())return t==null||t<0?{top:0,bottom:0,left:0,right:0}:{top:4+s.run('rowTop(list.toolsAt)')-box.scrollTop+90,bottom:4+s.run('rowTop(list.toolsAt)')-box.scrollTop+130,left:500,right:590};
  const i=rows().find(([,n])=>n===this)?.[0];if(this===box)return {top:0,bottom:box.clientHeight,left:0,right:600};
  if(i==null)return {top:0,bottom:0,left:0,right:0};
  const top=4+s.run('rowTop('+i+')')-box.scrollTop;return {top,bottom:top+s.run('heightOf('+i+')'),left:0,right:600};
 };
 try{
  const fresh=q=>{s.ask(q);s.answer(mixed(s,'TTTTTT'));box.clientHeight=700;box.scrollTop=0};
  const at=y=>rows().map(([,n])=>n).find(n=>{const r=n.getBoundingClientRect();return y>=r.top&&y<r.bottom});
  // As a browser does it: first those that catch it on the way down, then the row itself.
  const fire=(type,y,target,detail=1,x=50)=>{
   let on=true;const e={type,target,detail,clientX:x,clientY:y,button:type==='contextmenu'?2:0,pointerType:'mouse',pointerId:1,preventDefault(){},stopPropagation(){on=false}};
   for(const f of box.handlers[type]||[])if(on&&f.name==='pressedBefore')f(e);
   if(on)for(const f of target.handlers[type]||[])f(e);
  };
  const press=(y,target=at(y))=>{fire('pointerdown',y,target);fire('click',y,target);stand(s)};
  const third=2*s.run('list.rowHeight')+40,open=()=>{readBack(s,'Hafen');stand(s);return opened(s)};
  fresh('wald');press(third);assert.equal(open(),'T2');
  fresh('wald 1');looks(s,[alike(s,'A0')]);press(third);assert.equal(chosen(s),'T2','not the one that slid there');assert.equal(open(),'T2');
  fresh('wald 2');looks(s,[alike(s,'A0')]);fire('pointerdown',third,at(third));s.clock.now+=600;fire('click',third,at(third));stand(s);assert.equal(open(),'T2','a slow press counts from its start');
  fresh('wald 3');looks(s,[alike(s,'A0')]);s.clock.now+=600;press(third);assert.equal(open(),'T1','later it counts for what stands there');
  fresh('wald 4');looks(s,[alike(s,'A0')]);press(third);s.clock.now+=600;const near=at(40);press(40,near);assert.equal(s.large(),'A0.jpg','the next press is an ordinary one');
  // Every other press too: twice, for the menu, on its buttons, to drag it, and between two rows.
  fresh('wald a');looks(s,[alike(s,'A0')]);s.clock.now+=400;press(third);s.clock.now+=300;fire('pointerdown',third,at(third),2);fire('click',third,at(third),2);assert.equal(s.large(),'T2.txt','a double-click opens the same one large');
  s.run('globalThis.menued=[];RowMenu.open=i=>menued.push(list.rows[i].file.name);globalThis.begun=[];Surface.begin=(e,row)=>begun.push(row.file.name)');
  fresh('wald b');looks(s,[alike(s,'A0')]);fire('pointerdown',third,at(third));fire('contextmenu',third,at(third));assert.equal(s.run('menued.join()'),'T2.txt');assert.equal(s.run('begun.at(-1)'),'T2.txt','dragged is what was held');
  fresh('wald c');s.run('peekAt(1);placeTools(1)');looks(s,[alike(s,'A0')]);const pin=s.tools().querySelectorAll('button')[0];
  fire('pointerdown',third-60,pin,1,520);let went=0;(pin.handlers.click??=[]).push(()=>went++);fire('click',third-60,pin,1,520);pin.handlers.click.pop();assert.equal(went,0,'a button that moved to another row does nothing');
  fresh('wald d');looks(s,[alike(s,'A0')]);fire('pointerdown',third,at(third));fire('click',40,at(40));stand(s);assert.equal(s.run('!!(list.opened||Opened.waiting())'),false,'let go elsewhere');
  // In a list scrolled down nothing slides, so nothing is caught there.
  fresh('wald e');box.scrollTop=150;const high=()=>s.run("rowTop(list.rows.findIndex(r=>r.file.name==='T3.txt'))")-box.scrollTop,was=high();looks(s,[alike(s,'A0')]);assert.equal(s.run('slid')===null,high()===was);
  // Below the last row there was nothing to press.
  s.ask('wald 5');s.answer(mixed(s,'TT'));box.clientHeight=700;box.scrollTop=0;looks(s,[alike(s,'A0')]);press(third-20);assert.equal(s.run('!!(list.opened||Opened.waiting())'),false);
  // Chosen with the keys, the fifth row was just in sight.
  const inSight=()=>{const y=s.run('rowTop(list.index)+FLOOR_TOP')-box.scrollTop;return y>=0&&y+s.run('heightOf(list.index)')<=box.clientHeight};
  fresh('wald 6');for(let i=0;i<4;i++)s.key('ArrowDown');assert.equal(chosen(s),'T4');assert.ok(inSight());
  looks(s,[alike(s,'A0')]);assert.equal(chosen(s),'T4');assert.ok(inSight(),'still in sight');
  fresh('wald 7');s.key('ArrowDown');looks(s,[alike(s,'A0')]);assert.equal(box.scrollTop,0,'with room for both the pictures are seen');
 }finally{Object.assign(Node.prototype,{getBoundingClientRect:rect,contains})}
});
test('results by meaning start at their first one with its pictures on top, unless someone chose a row',()=>{
 const s=scene(),follows={content:{mode:'words'},meaningFollows:true},both={content:{mode:'both'}};
 const kept={},rows=order=>order.split(' ').map(n=>{const row=paper(s,n);row.file=kept[n]??={...row.file};return row});
 const first=(q,more)=>{s.ask(q);s.answer(rows('T0 T1 T2'),more)};
 const again=order=>{s.run('fetchPage(0)');s.answer(rows(order),both)};
 first('toy tram',follows);s.window.letter({kind:'meaning',id:s.run('list.id'),ready:true});again('T9 T0 T1 T2');
 assert.equal(chosen(s),'T9');assert.equal(s.els.results.scrollTop,0,'the new first result is in sight');
 looks(s,[alike(s,'A0')]);assert.equal(standing(s),'A0 T9 T0 T1 T2');assert.equal(s.run('list.tiles'),1);
 // A chosen row stays where it is, also through a second refresh.
 first('toy tram 2');s.run('select(1)');
 for(const order of ['T9 T0 T1 T2','T8 T9 T0 T1 T2']){
  s.els.results.scrollTop=0;const at=s.run('list.index');s.els.incoming.onclick();again(order);
  assert.equal(chosen(s),'T1');assert.equal(s.els.results.scrollTop,s.run('rowTop(list.index)-rowTop('+at+')'));
 }
 first('toy tram 3');s.els.results.scrollTop=50;s.els.incoming.onclick();again('T9 T0 T1 T2');
 assert.equal(s.els.results.scrollTop,s.run('rowTop(1)')+50,'nor does a list someone scrolled jump');
 // Pictures already known come with the new list: seen, where the list stood at its top.
 first('toy tram 4');s.els.results.clientHeight=900;s.els.results.scrollTop=0;s.run('select(1)');s.els.incoming.onclick();
 s.run('fetchPage(0)');s.answer(rows('T0 T1 T2'),{...both,alike:[alike(s,'A0')]});
 assert.equal(standing(s),'A0 T0 T1 T2');assert.equal(chosen(s),'T1');assert.equal(s.els.results.scrollTop,0,'the line is not hidden above');
});
test('without a word found the pictures that look like the question stand alone and say what they are',()=>{
 const s=scene();s.ask('boot am see');s.answer([]);assert.equal(s.run('list.floor'),null);
 looks(s,[alike(s,'A0'),alike(s,'A1')]);
 assert.equal(standing(s),'A0 A1');assert.equal(s.els.explain.textContent,'No file holds these words. These pictures look like it.');
 s.ask('boot 1');s.answer([]);s.els.results.contains=()=>true;looks(s,[alike(s,'A0')]);
 assert.equal(s.run('list.rows.length'),0,'a button there keeps the focus');
});
// Found only by what the few words on them mean, beside look-alikes.
const meant=(s,n)=>s.row('/h/Fotos/'+n+'.jpg',{kind:'picture',found_by:'meaning',meant:true});
test('a picture that only the meaning of its words brings is a row, and none before one that looks like the question',()=>{
 const s=scene(),again=i=>alike(s,'M',{file:{...s.run('list.ranked['+i+'].file')}});s.ask('wasserfall');s.answer([paper(s,'T0'),...'123'.split('').map(n=>meant(s,'M'+n)),paper(s,'T4')]);
 assert.equal(standing(s),'T0 M1 M2 M3 T4','no line of them, each at its place');assert.equal(s.run('list.tiles'),0);
 looks(s,[alike(s,'A0')]);
 assert.equal(standing(s),'A0 T0 M1 M2 M3 T4');assert.equal(s.run('list.tiles'),1);
 // One that looks like it too goes into the line, once.
 s.ask('wasserfall 1');s.answer([paper(s,'T0'),meant(s,'M1'),meant(s,'M2'),paper(s,'T3')]);
 looks(s,[alike(s,'A0'),again(2)]);assert.match(standing(s),/^M2 A0 .*\bT0 M1 T3$/);
 s.ask('wasserfall 2');s.answer([paper(s,'T0'),meant(s,'M1')]);looks(s,[again(1)]);
 assert.match(standing(s),/^M1 .*\bT0$/,'also where it is the only one');assert.ok(s.els.results.querySelector('.tile'));
 s.ask('wasserfall 3');s.answer([paper(s,'T0'),meant(s,'M1'),paper(s,'T2')]);s.run('select(1)');looks(s,[again(1)]);
 assert.match(standing(s),/^M1 .*\bT0 T2$/);assert.equal(chosen(s),'M1','a chosen one goes along');
 // Below what is in sight of a list scrolled down it goes up into the line too.
 s.ask('wasserfall 4');s.answer([...mixed(s,'TTTTTT'),meant(s,'M6')]);s.els.results.clientHeight=300;s.els.results.scrollTop=150;looks(s,[again(6)]);
 assert.match(standing(s),/^M6 .*\bT0 T1 T2 T3 T4 T5$/);
});
test('a page of pictures shows those that look like the question before those only the meaning of their words brings',()=>{
 const s=scene();s.ask('wasserfall');s.run('list.pictures=true');s.answer([photo(s,'P0'),...Array.from({length:11},(_,i)=>meant(s,'M'+(i+1)))],{more:true,next:12,total:13});
 assert.equal(s.run('list.way'),'page');looks(s,[alike(s,'A0')]);assert.match(standing(s),/^P0 A0 M1 M2 /);
 s.answer([meant(s,'M12')],{from:12,next:13,total:13});assert.match(standing(s),/^P0 A0 M1 .* M11 M12$/);
});
test('while more certain images are to come, the others wait behind them',()=>{
 const s=scene();s.ask('fotos vom see');s.answer(mixed(s,'PPPPPPPPPPPP'),{pictures:true,more:true,next:12,total:13});looks(s,[alike(s,'A0')]);
 assert.equal(standing(s).includes('A0'),false);
 s.answer([photo(s,'P12')],{from:12,next:13,total:13});
 assert.match(standing(s),/P11 P12 A0$/);
});
// Slides and Word files in their rows (look/covers.js): each build is told apart by the file's name.
function covered(kinds,high=460){
 const s=scene(),built=[];s.window.FileView.covers=s.window.FileView.shows=k=>['pptx','docx'].includes(k);
 s.window.FileView.cover=(host,file,on)=>{const b={file,host,on,closed:false};built.push(b);return {close(){b.closed=true}}};
 s.els.results.clientHeight=high;s.run('globalThis.later=[];globalThis.setTimeout=f=>later.push(f);globalThis.clearTimeout=i=>{if(i)later[i-1]=null}');
 const rows=[...kinds].map((k,i)=>s.row('/h/'+k+i+({P:'.pptx',W:'.docx'}[k]||'.txt'),{kind:{P:'pptx',W:'docx'}[k]||'text',lines:[{line:9,text:'Hafen '+i,sourceJump:'j',matchedByte:0}],sources:[{jump:'j',line:9,...(k==='P'?{slide:3}:{})}]}));
 return {s,built,rows,time:()=>s.run('for(const f of later.splice(0))f?.()'),face:i=>s.run('list').mounted.get(i).querySelector('.face'),
  again:(q,all=rows)=>{s.ask(q);s.answer(all.map(r=>({...r,ticket:q+r.ticket})))}};
}
test('the page as it looks takes the place of the lines in its row, one after the other and only in sight',()=>{
 const {s,built,rows,time,face}=covered('PWTWWW');s.ask('hafen');s.answer(rows);
 assert.ok(!face(0).classList.contains('cover'),'its lines stand there first');assert.equal(built.length,0,'the list comes first');
 time();assert.equal(built.length,1);assert.deepEqual([built[0].file.handle,built[0].file.at.page,built[0].file.wide],[rows[0].ticket,3,158],'the slide that says it');
 s.run('draw()');time();assert.equal(built.length,1,'one at a time');
 built[0].on.ready({high:89});assert.equal(face(0),built[0].host);assert.ok(face(0).classList.contains('low'));
 for(let i=1;i<6;i++){time();built[i]?.on.ready({high:223})}
 assert.deepEqual(built.map(b=>b.file.name),['P0.pptx','W1.docx','W3.docx'],'none for a text, none out of sight');
 assert.ok(face(1).classList.contains('cover')&&!face(1).classList.contains('low'));assert.ok(!face(2).classList.contains('cover'));
});
test('a page once built stands in its row at once with the next question; one that cannot be built is not tried again',()=>{
 const {s,built,rows,time,face,again}=covered('PWW');s.ask('hafen');s.answer(rows);
 time();built[0].on.ready({high:89});time();built[1].on.failed({later:false});time();built[2].on.failed({later:true});time();
 assert.equal(built.length,3);assert.ok(!face(1).classList.contains('cover'),'its lines stay');
 again('hafen 1');assert.equal(face(0),built[0].host,'there at once');
 time();assert.deepEqual(built.slice(3).map(b=>b.file.name),['W2.docx'],'only the one that may do better now');
});
test('an opened row has the reader first; the pages of the others go on after it',()=>{
 const {s,built,rows,time}=covered('WWW');s.window.FileView.part=(host,file,on)=>{s.run('globalThis.partOn=null');globalThis.partOn=on;return {place:()=>null,close(){}}};
 s.ask('hafen');s.answer(rows);time();assert.equal(built.length,1);
 s.run('Opened.open(1)');assert.ok(built[0].closed,'given back');built[0].on.ready({high:223});
 assert.ok(!s.run('list').mounted.get(0).querySelector('.face').classList.contains('cover'),'what comes too late is left');
 globalThis.partOn.ready({page:1});stand(s);time();assert.equal(built.length,2);assert.equal(built[1].file.name,'W0.docx');
});
test('the small picture of an almost empty page shows what is written on it, a full one its top',()=>{
 const {s}=covered(''),lines=(from,to)=>{const all=[];for(let y=from;y<to;y+=14)all.push([70,y,530,y+8]);return all};
 const cut=some=>{const c=s.run('Covers').written(some,600,800);return c&&{x:c.x*600,y:c.y*800,w:c.w*600}};
 // The same pages as in preview/small.rs.
 let c=cut([[200,500,380,508]]);assert.ok(c.w>=240&&c.w<=270&&c.x<=200&&c.x+c.w>=380&&c.y<=500&&c.y>=460);
 c=cut(lines(450,760));assert.ok(c.x<=70&&c.x+c.w>=530&&c.w<540&&c.y>=400&&c.y<=450);
 c=cut([[290,30,310,38],...lines(480,760)]);assert.ok(c.y>=430&&c.y<=480,'not at the page number');
 assert.equal(cut(lines(70,740)),null);assert.equal(cut([]),null);
});
test('a Word file with little on its first page is seen enlarged where it is written, slides whole',()=>{
 const {s,built,rows,time}=covered('WP');s.ask('hafen');s.answer(rows);
 s.run('globalThis.NodeFilter={SHOW_TEXT:4,SHOW_ELEMENT:1}');
 for(const b of [0,1]){
  time();const sheet=s.run('make("div","fvPage")');built[b].host.append(sheet);sheet.getBoundingClientRect=()=>({left:0,top:0,width:158,height:223});
  s.run('document').createTreeWalker=()=>{const all=[{nodeType:3,data:'  '},{nodeType:3,data:'Danke'}];return {nextNode:()=>all.shift()}};
  s.run('document').createRange=()=>({selectNodeContents(){},getClientRects:()=>[{left:40,top:120,right:80,bottom:124,width:40,height:4}]});
  built[b].on.ready({high:223});
  if(b){assert.ok(!sheet.style.transform);assert.ok(!built[b].host.cut)}
  else{assert.match(sheet.style.transform,/^scale\(2\.5\)/);assert.ok(built[b].host.cut.y>.4)}
 }
});
test('a page opens from the part of it that stood in its row',()=>{
 const {s}=covered(''),fit=s.run('Opened').fit,box={w:158,h:112},page={w:600,h:800};
 let p=fit(box,page);assert.equal(p.s,158/600);assert.deepEqual([p.x,p.y].map(Math.round).map(Math.abs),[0,0],'from its top');
 p=fit(box,page,{x:.25,y:.6,w:.5,h:.4});assert.equal(p.s,158/300);assert.deepEqual([p.x+150*p.s,p.y+480*p.s].map(Math.round).map(Math.abs),[0,0]);
});
test('the small pictures share one memory: what was not looked at for longest goes first, never one that stands in its row',()=>{
 const {s}=covered(''),{get,keep}=s.run('Covers');let closed=0;const view={close(){closed++}};
 keep('stands',{face:{isConnected:true},view});keep('gone',{face:{isConnected:false},view});keep('seen',{image:{}});
 for(let i=0;i<98;i++)keep('a'+i,{image:{}});
 assert.deepEqual([!!get('stands'),!!get('gone'),!!get('seen'),closed],[true,false,true,1]);
 for(let i=0;i<60;i++)keep('b'+i,{image:{}});assert.ok(get('seen')&&get('stands'));assert.ok(!get('a5'));assert.ok(get('b59'));
});
test('no small picture is begun while somebody types',()=>{
 const {s,built,rows,time}=covered('WW');s.ask('hafen');s.answer(rows);
 let typing=true;s.window.FileView.busy=()=>typing;s.run('Covers.settle()');for(let i=0;i<5;i++)time();assert.equal(built.length,0);
 typing=false;time();assert.equal(built.length,1);
});
test('without previews images stand in the list like every other file',()=>{
 const s=scene();s.window.letter({...s.status,look:{...s.status.look,previews:false}});
 s.ask('hamburg');s.answer(mixed(s,'TPTTPTPTTTTT'));
 assert.equal(s.run('list.tiles'),0);assert.equal(standing(s),'T0 P1 T2 T3 P4 T5 P6 T7 T8 T9 T10 T11');
 assert.equal(s.run('smallJobs().length'),0,'no picture is asked for');
});
test('the best answer is chosen first, wherever it stands; Enter opens it, an image large, a file under its row',()=>{
 for(const [order,best] of [['TPTTPTPTTTTT','T0'],['PPTPTTTTTTTT','P0'],['TTTTTTTTTTTT','T0']]){
  const s=scene();s.ask('hamburg');s.answer(mixed(s,order));
  assert.equal(chosen(s),best);s.key('Enter');
  if(best[0]==='T'){assert.equal(s.large(),null);assert.ok(s.run('Opened.holds(current())'));s.key('Enter')}
  assert.equal(s.large().split('.')[0],best);
 }
});
test('eight rows stand below, the rest opens with one press or by going on',()=>{
 const s=scene(),many=()=>s.answer(mixed(s,'TPTTPTPT'+'T'.repeat(24)),{more:true,next:32,total:340}),more=()=>s.run('moreRows'),drawn=()=>Math.max(...s.run('[...list.mounted.keys()]'));
 s.ask('hamburg');many();
 assert.equal(s.run('shownRows()'),11);assert.equal(s.run("[list.way,list.way='page',shownRows(),list.way='line'][2]"),11,'below a page of images too');assert.equal(more().hidden,false);assert.equal(more().textContent,'Show more 329');assert.equal(more().attrs['aria-label'],'Show more, 329 results');assert.ok(drawn()<=10,'no row beyond the eighth');
 more().click();assert.equal(s.run('shownRows()'),32);assert.equal(more().hidden,true);assert.ok(drawn()>10);
 s.ask('hamburg 1');many();
 assert.equal(s.run('shownRows()'),11,'the next question starts short again');
 s.run('select(10)');assert.equal(more().hidden,false);
 s.key('ArrowDown');assert.equal(more().hidden,true,'an arrow past the eighth opens the list');assert.equal(s.run('list.index'),11);
 s.ask('hamburg 2');s.answer(mixed(s,'TTTTTTTT'));assert.equal(more().hidden,true,'nothing more, no button');
});
test('a question for pictures gives them the whole page',()=>{
 const s=scene();s.ask('fotos von august');s.answer(mixed(s,'PPPPPPPPPTPP'),{pictures:true,total:12});
 assert.equal(s.run('list.way'),'page');assert.equal(s.run('list.tiles'),11);assert.equal(standing(s).split(' ').at(-1),'T9');assert.equal(s.run('moreRows.hidden'),true);
 s.ask('fotos von mai');s.answer(mixed(s,'TTTTTTTTTPPP'),{pictures:true,total:12});
 assert.equal(s.run('list.way'),'line','a question that names pictures but is answered by papers keeps the rows');
});
test('Left and Right move in the line, Down leads into the rows and Up back to the image left',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'PPTPTTTTTTTT'));
 s.key('ArrowRight',{caret:3});assert.equal(chosen(s),'P0','inside the typed words Right moves the caret');
 s.key('ArrowLeft');assert.equal(chosen(s),'P0');
 s.key('ArrowRight');assert.equal(chosen(s),'P1');s.key('ArrowRight');s.key('ArrowRight');assert.equal(chosen(s),'P3','the last image is the end');
 s.key('ArrowLeft');assert.equal(chosen(s),'P1');
 s.key('ArrowDown');assert.equal(chosen(s),'T2');s.key('ArrowDown');assert.equal(chosen(s),'T4');
 s.key('ArrowUp');s.key('ArrowUp');assert.equal(chosen(s),'P1','back to where the line was left');
 // Until the choice was moved, Left belongs to the typed words, also when the best image stands further right.
 s.ask('hamburg 1');s.answer(mixed(s,'PPTPTTTTTTTT'));s.run('select(1)');s.key('ArrowLeft');assert.equal(chosen(s),'P1');
});
test('only a moving hand points; its buttons act on the row pointed at',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'TTTT'));
 const at=i=>{const n=s.run('list').mounted.get(i);n.closest=q=>q==='.row'?n:null;return n};
 const move=(i,x,y)=>{for(const f of s.els.results.handlers.pointermove)f({target:at(i),screenX:x,screenY:y,clientX:x,clientY:y,pointerType:'mouse'})};
 const peek=()=>s.run('list.peek');
 move(2,10,10);assert.equal(peek(),null,'a list that appears under a resting pointer');move(2,10,10);assert.equal(peek(),null);
 move(2,10,12);assert.equal(peek(),2);assert.equal(chosen(s),'T0','pointing chooses nothing');
 assert.ok(at(2).classList.contains('tooled'));assert.ok(!at(0).classList.contains('tooled'));
 s.tools().querySelectorAll('button').find(b=>b.dataset.resultAction==='open').click();
 assert.equal(chosen(s),'T2');assert.equal(s.sent.at(-1).job.ticket,s.run('list.rows[2].ticket'));
 for(const f of s.els.results.handlers.pointerleave)f({relatedTarget:null});
 assert.equal(peek(),null);
});
test('an image is named at the image while it is chosen, and no empty line stands at the foot',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'PPTPTTTTTTTT'));
 const named=()=>s.els.results.querySelectorAll('.tooled').map(n=>n.querySelector('.caption')?.querySelector('.topic').textContent??null),foot=()=>s.els.work.classList.contains('hasFoot');
 assert.deepEqual([named(),foot()],[['P0.jpg'],false]);assert.ok(s.run('rowTools').classList.contains('onTile'));
 assert.deepEqual(s.tools().querySelectorAll('button').map(b=>b.dataset.resultAction),['open','keep']);
 s.key('ArrowDown');assert.deepEqual([named(),foot()],[[null],false]);assert.ok(!s.run('rowTools').classList.contains('onTile'));
 s.run('hold(list.rows[0])');s.window.letter({kind:'held',ticket:s.run('list.rows[0].ticket')});assert.equal(foot(),true,'the line at the foot is for the file held to compare');
 // It too is cut before the last part.
 s.ask('hafen');s.answer([0,1,2].map(i=>s.row('/h/Fotos/Hafen am Abend '+i+'.jpg',{kind:'picture'})));
 const tail=s.run('list').mounted.get(0).querySelector('.nameTail');assert.equal(tail.textContent,' 0.jpg');
});
test('the buttons stay on their row when the window changes its width',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'PPTPTTTTTTTT'));s.key('ArrowDown');
 const tools=s.tools();tools.parentNode=s.els.results;const top=()=>parseInt(tools.style.top),row=()=>s.run('list').mounted.get(3);
 assert.equal(top(),s.run('rowTop(3)+FLOOR_TOP'));assert.ok(row().classList.contains('tooled'));const was=top();
 s.run('innerWidth=640');s.els.work.clientWidth=s.els.results.clientWidth=600;s.run('resizeDesk()');
 assert.notEqual(top(),was);assert.equal(top(),s.run('rowTop(3)+FLOOR_TOP'));assert.ok(row().classList.contains('tooled'),'also on the row drawn anew');
});
test('a first tap on an image shows its words, the second reads it',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'PPTPTTTTTTTT'));
 const tap=(i,pointerType='touch')=>{const n=s.run('list').mounted.get(i);for(const f of n.handlers.pointerdown)f({pointerType,button:0,target:n,preventDefault(){}});n.click()};
 tap(1);assert.equal(chosen(s),'P1');assert.equal(s.large(),null);tap(1);assert.equal(s.large(),'P1.jpg');
 tap(0,'mouse');assert.equal(s.large(),'P0.jpg','a mouse has pointed before');
});
test('small pictures are asked for once, only for files that can be drawn',()=>{
 const s=scene();s.ask('hamburg');s.answer([photo(s,'P0'),photo(s,'P1'),photo(s,'P2'),paper(s,'T3'),s.row('/h/A.pdf',{kind:'pdf',lines:[{line:9,text:'Hafen',sourceJump:'j',matchedByte:0}],sources:[{jump:'j',line:9,page:3}]})]);
 const face=i=>s.run('list').mounted.get(i).querySelector('.face');
 const jobs=()=>Array.from(s.run('smallJobs()'),j=>j.ticket+' '+j.small+' '+j.page),t=i=>s.run('list.rows['+i+'].ticket');
 assert.ok(face(0).classList.contains('sign')&&!face(0).classList.contains('pending'),'the type stands there until the picture comes');
 assert.deepEqual(jobs(),[t(0)+' tile 1',t(1)+' tile 1',t(2)+' tile 1',t(4)+' thumb 3'],'a page with the words found, not the first');
 const came=(i,size,more)=>s.window.letter({kind:'preview',id:s.run('pages.id'),ticket:t(i),page:1,small:size,...more});
 came(0,'tile',{image:{png:'AA==',width:9,height:9}});assert.ok(face(0).querySelector('img'));
 came(1,'tile',{error:'x',lost:'broken'});assert.equal(face(1).querySelector('img'),null,'a broken one is not asked for again');
 assert.deepEqual(jobs(),[t(2)+' tile 1',t(4)+' thumb 3']);
 // The same file in the next answer: its picture is there at once.
 const again=s.run('list.rows.slice()').map(r=>({...r,ticket:'n'+r.ticket}));
 s.ask('hamburg h');s.answer(again);assert.ok(face(0).querySelector('img'));assert.equal(jobs().length,2);
});
test('while small pictures are on their way they are not asked for again; new ones are',()=>{
 const s=scene();s.run("wayFor=()=>'rows'");s.ask('hamburg');s.run('globalThis.later=[];globalThis.setTimeout=f=>later.push(f);globalThis.clearTimeout=i=>{if(i)later[i-1]=null}');
 const time=()=>s.run('for(const f of later.splice(0))f?.()'),asked=()=>s.sent.splice(0).filter(m=>m.kind==='preview'&&m.jobs.length).map(m=>m.jobs.length);
 s.answer([0,1,2,3].map(i=>paperRow(s,'A'+i+'.pdf')));time();assert.deepEqual(asked(),[4]);
 s.window.letter({kind:'preview',id:s.run('pages.id'),ticket:s.run('list.rows[1].ticket'),page:3,image:{png:'AA==',width:9,height:9},small:'thumb'});
 s.run('draw()');time();assert.deepEqual(asked(),[],'the rest is on its way already');
 s.answer([4].map(i=>paperRow(s,'A'+i+'.pdf')),{from:4,next:5,total:5});time();assert.equal(asked().length,1);
});
test('the first few answers wait for the first dozen, so that nothing jumps',()=>{
 const s=scene();s.ask('elbe');s.answer(mixed(s,'TTT'));
 s.ask('hamburg');const asked=s.sent.length;s.answer(mixed(s,'TPTT'),{more:true,next:4,total:20});
 assert.equal(s.els.results.querySelectorAll('.tile').length,0);assert.equal(s.run('list.rows.length'),0,'not drawn yet');
 const next=s.sent.slice(asked).filter(m=>m.kind==='search');assert.deepEqual(next.map(m=>m.job.from),[4],'the rest is asked for at once');
 s.window.letter({kind:'answer',id:s.run('list.id'),data:{hits:mixed(s,'PTPTTTTT'),from:4,at:'a',next:12,more:false,total:12,locations:12,content:{mode:'words'}}});
 assert.equal(s.run('list.rows.length'),12);assert.equal(s.run('list.tiles'),3);assert.equal(s.run('list.data.names_searched'),true,'what the first part said is kept');
 // Never wait for a rest that fails: the first few stand there, and the reason is said.
 s.ask('altona');s.answer(mixed(s,'TTTT'),{more:true,next:4,total:20});
 s.window.letter({kind:'searchError',id:s.run('list.id'),message:'Search interrupted'});
 assert.equal(s.run('list.rows.length'),4);assert.match(s.els.message.textContent,/Search interrupted/);
});
test('the first few answers to words that were typed on are not in the next list',()=>{
 const s=scene();s.ask('qu');s.answer(mixed(s,'TTTT'),{more:true,next:4,total:20});
 s.ask('quaylight');s.answer(mixed(s,'TT'));assert.equal(s.run('list.rows.length'),2);
});
test('Ctrl+Shift+O shows the chosen file in its folder, Ctrl+Enter opens it',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'TT'));
 const last=()=>s.sent.filter(m=>m.kind==='open').at(-1)?.job;
 s.key('O',{ctrlKey:true,shiftKey:true});assert.equal(last().show,true);
 s.window.letter({kind:'handoff',id:last().id,ticket:last().ticket});s.clock.now+=5000;
 s.key('Enter',{ctrlKey:true});assert.equal(last().show,false);
});
test('the chosen file opens wherever the arrow keys have brought it: Enter, Ctrl+Enter, Ctrl+Shift+O',()=>{
 for(const [tall,steps] of [[400,20],[400,34],[400,100],[90,3]]){
   const s=scene(),r=s.els.results;r.clientHeight=tall;
   s.ask('rechnung');s.answer(Array.from({length:120},(_,i)=>paper(s,'R'+i)));
   // As the window lays it out: the first row 4 px under the edge, the rest scrolled.
   r.getBoundingClientRect=()=>({top:100,bottom:100+tall});
   const place=()=>{const n=s.run('list.mounted.get(list.index)'),top=104+parseFloat(n.style.top)-r.scrollTop,high=s.run('heightOf(list.index)');n.getBoundingClientRect=()=>({top,bottom:top+high});return [top,top+high]};
   for(let i=0;i<steps;i++)s.key('ArrowDown');
   assert.equal(chosen(s),'R'+steps);const [top,end]=place();
   if(tall>100)assert.ok(top>=100&&end<=100+tall,steps+': the row stands whole in the list, not '+[top,end]);
   const last=()=>s.sent.filter(m=>m.kind==='open').at(-1)?.job,done=()=>{s.window.letter({kind:'handoff',id:last().id,ticket:last().ticket});s.clock.now+=5000};
   s.key('Enter',{ctrlKey:true});assert.equal(last()?.show,false,steps+' Ctrl+Enter');done();
   const before=last().id;s.key('O',{ctrlKey:true,shiftKey:true});assert.notEqual(last().id,before,steps+' Ctrl+Shift+O');done();
   s.key('Enter');assert.equal(s.run('Opened.waiting()?.row.file.name'),'R'+steps+'.txt');
 }
});
test('Enter pressed before the rows stand counts once for the first answer to these words',()=>{
 const s=scene(),part=()=>s.run('Opened.waiting()?.row.file.name'),rows=(...names)=>names.map(n=>s.row('/h/'+n+'.txt'));
 s.ask('hafen');s.key('Enter');s.key('Enter',{repeat:true});assert.equal(part(),undefined);
 // The first few may come alone; it is still the first row once the rest is here.
 s.answer(rows('A'),{more:true});s.answer(rows('B'),{from:1});assert.equal(part(),'A.txt');assert.equal(s.large(),null);
 s.ask('hafen b');s.key('Enter');s.key('Enter');s.answer(rows('C','D'));assert.equal(part(),'C.txt','a second one opens no more');assert.equal(s.large(),null);
 s.ask('hafen c');s.answer(rows('E'));assert.equal(part(),undefined,'it is used up');
 const t=scene();t.ask('hafen');t.key('Enter');t.answer(mixed(t,'PPPT'));assert.equal(t.large(),'P0.jpg','as Enter on an image');
});
test('an early Enter is forgotten with whatever comes next, and when nothing is found',()=>{
 const after=(next,answer=s=>s.answer([s.row('/h/A.txt')]),how={})=>{const s=scene();s.ask('hafen');s.key('Enter',how);next(s);answer(s);return s.run('Opened.waiting()?.row.file.name')};
 assert.equal(after(s=>s.key('Shift')),undefined,'a key');
 assert.equal(after(s=>s.window.on.pointerdown.forEach(f=>f({target:s.els.work,button:0}))),undefined,'a click');
 assert.equal(after(s=>s.window.on.blur.forEach(f=>f({}))),undefined,'another window');
 assert.equal(after(s=>s.ask('hafen a')),undefined,'other words');
 assert.equal(after(()=>{},undefined,{ctrlKey:true}),undefined,'its own program is never started late');
 for(const none of [s=>s.answer([]),s=>s.window.letter({kind:'searchError',id:s.run('list.id'),message:'Stopped'})])
  assert.equal(after(()=>{},s=>{none(s);s.run('ask(true,0)');s.answer([s.row('/h/A.txt')])}),undefined,'nothing found');
});
test('a saved scan place is told on pointing and to a screen reader, beside the title and the original location',()=>{
 const s=scene(),label='Desk copies/Workshop receiving sheets.pdf',scan={scan_label:label,scan_page:3};
 s.ask('linen');const result=(path,src,props={})=>s.row(path,{lines:[{line:7,text:'Linen order',sourceJump:'j',matchedByte:0}],sources:[{jump:'j',line:7,...src}],...props});
 s.answer([result('/h/A/Received/Dispatch.zip',scan),result('/h/B/Report.pdf',{page:3}),result('/h/C/Named.zip',scan,{title:'Winter order'})]);
 const rows=s.rows();
 assert.equal(rows[0].tip,'/h/A/Received/Dispatch.zip\nScan '+label+', page 3');assert.equal(rows[1].tip,'/h/B/Report.pdf\nPage 3');
 assert.equal(rows[2].tip,'/h/C/Named.zip\nWinter order\nScan '+label+', page 3');
 for(const r of rows)assert.ok(r.said.includes(r.tip.split('\n').at(-1)),'a screen reader hears the place');
});
test('a line of a mailbox names its mail: subject, sender and day',()=>{
 // The mail's subject is the row's name; who sent it and from which mailbox shows on pointing.
 const s=scene();s.ask('nachzahlung');
 const mail={number:3,subject:'Nebenkosten 2018',from:'Hausverwaltung Seeblick <verwaltung@example.de>',date:'2019-05-03'};
 s.answer([s.row('/h/Mail/Archive.mbox',{kind:'mbox',lines:[{line:17,text:'Nachzahlung 141,75 EUR',sourceJump:'j',matchedByte:0}],sources:[{jump:'j',line:17,mail}]}),
  s.row('/h/Mail/Old.mbox',{kind:'mbox',lines:[{line:2,text:'Nachzahlung',sourceJump:'k',matchedByte:0}],sources:[{jump:'k',line:2,mail:{number:1,subject:'',from:'<a@example.de>'}}]})]);
 const rows=s.rows();
 assert.equal(rows[0].name.textContent,'Nebenkosten 2018');
 assert.match(rows[0].tip,/^\/h\/Mail\/Archive\.mbox\nFrom Hausverwaltung Seeblick$/);assert.equal(rows[0].aside,'3 May 2019','a mail always says its day');
 assert.doesNotMatch(rows[0].tip,/verwaltung@/);
 assert.equal(rows[1].name.textContent,'(no subject)');
 assert.match(rows[1].tip,/From a@example\.de$/);
});
test('a mail in a big Inbox shows its subject and the day it was sent, never the mailbox file\'s day, and names the other mails that match',()=>{
 const s=scene();s.els.results.clientWidth=1600;s.ask('wasserschaden');
 const brandt='Hausverwaltung Brandt <verwaltung@brandt.example>';
 const reply={number:402,subject:'AW: Wasserschaden Küche – Termin Gutachter',from:brandt,date:'2025-11-12'},first={number:396,subject:'Wasserschaden Küche',from:brandt,date:'2025-11-04'};
 s.answer([s.row('/h/.thunderbird/p.default/Mail/Local Folders/Inbox',{kind:'mbox',changed:'2025-12-20T10:00:00Z',
  lines:[{line:2655,text:'AW: Wasserschaden Küche – Termin Gutachter',sourceJump:'a',matchedByte:4},{line:2656,text:'From: '+brandt+' · 2025-11-12',sourceJump:'a'},{line:2659,text:'der Gutachter kommt am 19.11. wegen des Wasserschadens.',sourceJump:'a'},
   {line:2584,text:'Wasserschaden Küche',sourceJump:'b',matchedByte:0},{line:2588,text:'wir haben Ihre Meldung zum Wasserschaden in der Küche erhalten.',sourceJump:'b',matchedByte:30}],
  sources:[{jump:'a',line:2655,mail:reply},{jump:'b',line:2584,mail:first}]})]);
 const row=s.els.results.querySelector('.row');
 assert.equal(row.querySelector('.topic').textContent,'AW: Wasserschaden Küche – Termin Gutachter','the subject is the name she recognises');
 assert.equal(row.querySelector('.apart').textContent,'12 November 2025');
 const day=d=>s.run(`dateLabel('${d}T12:00:00')`);
 assert.ok(row.attrs['aria-label'].includes(day('2025-11-12')));assert.ok(!row.attrs['aria-label'].includes(day('2025-12-20')),'the day the mailbox file changed says nothing about the mail');
 assert.match(row.querySelector('.lead').textContent,/^der Gutachter kommt .* — Also here: Wasserschaden Küche$/,'the line holding her words comes first; the other mail that matches is the extra a narrow row cuts first');
 assert.match(row.attrs['aria-label'],/Sent 12 November 2025/);
 // A greeting holds no searched word and is left out; the sender stands instead.
 const t=scene();t.ask('rechnung');
 t.answer([t.row('/h/.thunderbird/p.default/Mail/Local Folders/Inbox',{kind:'mbox',lines:[{line:5,text:'Ihre Rechnung ist da',sourceJump:'r',matchedByte:5},{line:6,text:'From: Netzwerk Nord <s@example.org> · 2025-11-21',sourceJump:'r'},{line:7,text:'Hallo Mara,',sourceJump:'r'}],
  sources:[{jump:'r',line:5,mail:{number:9,subject:'Ihre Rechnung ist da',from:'Netzwerk Nord <s@example.org>',date:'2025-11-21'}}]})]);
 assert.equal(t.els.results.querySelector('.lead').textContent,'From Netzwerk Nord');
 // A mail saved as a file of its own was copied here later than it was sent.
 const f=scene();f.ask('photos 2025');f.answer([f.row('/h/Mail/1.msg',{kind:'msg',title:'Photos',changed:'2026-01-05T10:00:00Z',lines:[{line:2,text:'From: Ada <ada@x.example> · 2025-11-27'}]})]);
 assert.equal(f.rows()[0].aside,'27 November 2025');
 // No line of the answer holds the day it was sent, and it is known all the same.
 f.ask('photos');f.answer([f.row('/h/Mail/1.msg',{kind:'msg',title:'Photos',changed:'2026-01-05T10:00:00Z',dated:{days:['2025-11-27']},lines:[{line:9,text:'the photos',matchedByte:4}]})]);
 assert.deepEqual(f.els.results.querySelectorAll('.apart').map(n=>n.textContent),['27 November 2025']);
 // Found by words far below its first lines, it doesn't say when it was sent; the day it was copied here is not told instead.
 const g=scene(),body=(n,kind='mail')=>g.row('/h/Mail/'+n+'.'+kind,{kind,title:'Photos',changed:'2026-01-05T10:00:00Z',lines:[{line:9,text:'the photos '+n,matchedByte:4}]});
 for(const words of ['photos','photos 2026']){g.ask(words);g.answer([body('a'),body('b','msg')]);assert.deepEqual(g.rows().map(r=>r.aside||''),['',''],words)}
 // Nor of one without a subject, or found by its file name.
 g.ask('photos 2026');g.answer([{...body('c'),title:null},{...body('photos'),found_by:'name'}]);assert.deepEqual(g.rows().map(r=>r.aside||''),['','']);
});
test('a mail found by its attachment quotes the attachment and names it',()=>{
 const s=scene();s.ask('angebot dachdecker');
 // The mail's sender line and the attachment's letterhead hold the same asked word: the attachment tells more.
 s.answer([s.row('/h/Mails/2025-09 Angebot Dach.eml',{kind:'mail',title:'Ihr Angebot Garagendach',lines:[
   {line:1,text:'Ihr Angebot Garagendach',sourceJump:'a'},{line:2,text:'From: Dachdeckerei Schulte <info@schulte.example> · 2025-09-16',sourceJump:'b',matchedByte:6},
   {line:6,text:'Angebot_Dach_Schulte.pdf',sourceJump:'c',matchedByte:0},{line:7,text:'Dachdeckerei Schulte',sourceJump:'d',matchedByte:0}],
  sources:[{jump:'a',line:1},{jump:'b',line:2},{jump:'c',line:6,attachment:'Angebot_Dach_Schulte.pdf'},{jump:'d',line:7,attachment:'Angebot_Dach_Schulte.pdf'}]})]);
 const row=s.els.results.querySelector('.row');
 assert.match(row.querySelector('.lead').textContent,/Dachdeckerei Schulte$/);
 assert.match(s.rows()[0].tip,/In attachment Angebot_Dach_Schulte\.pdf/);
 const u=scene();u.ask('dachdecker');u.answer([u.row('/h/Mails/Ohne Betreff.eml',{kind:'mail',lines:[{line:7,text:'Dachdecker Schulte',sourceJump:'d',matchedByte:0}],sources:[{jump:'d',line:7,attachment:'Angebot.pdf'}]})]);
 assert.match(u.rows()[0].tip,/In attachment Angebot\.pdf/,'also without a subject');
 // In a mailbox the mail's cue stays, and the attachment is named beside it.
 const t=scene();t.ask('reparaturauftrag');
 const mail={number:31,subject:'Ihr Rad ist fertig',from:'Speiche <laden@speiche.example>',date:'2025-10-14'};
 t.answer([t.row('/h/.thunderbird/p/Mail/Local Folders/Inbox',{kind:'mbox',lines:[{line:158,text:'Reparaturauftrag Nr. 2291',sourceJump:'r',matchedByte:0}],
  sources:[{jump:'r',line:158,mail,attachment:'Auftrag_2291.pdf'}]})]);
 assert.match(t.rows()[0].tip,/In attachment Auftrag_2291\.pdf/);assert.match(t.rows()[0].said,/In attachment Auftrag_2291\.pdf/);
});
test('Pages and Numbers rows say what they hold',()=>{
 const s=scene();s.ask('wandertag');
 s.answer([s.row('/h/Apple/Elternbrief.pages',{kind:'pages',lines:[{line:2,text:'der Wandertag findet am Freitag statt.',sourceJump:'p',matchedByte:4}],sources:[{jump:'p',line:2}]}),
  s.row('/h/Apple/Haushaltsbuch.numbers',{kind:'numbers',lines:[{line:1,text:'Wandertag Busgeld',sourceJump:'n',matchedByte:0}],sources:[{jump:'n',line:1}]})]);
 assert.deepEqual(s.rows().map(r=>r.said.split('. ')[1]),['Document','Table'],'heard after the name; the eye sees the ending in the name');
});
test('a OneNote section says it holds notes',()=>{
 const s=scene();s.ask('heizung');
 s.answer([s.row('/h/Notizen/Haus.one',{kind:'onenote',lines:[{line:2,text:'Wartung der Heizung im Oktober bestellen',sourceJump:'h',matchedByte:12}],sources:[{jump:'h',line:2}]})]);
 assert.equal(s.rows()[0].said.split('. ')[1],'Notes');
});
test('a mail in an Outlook data file is called a mail, named by its own subject and sender, and kept by Outlook',()=>{
 const mail={number:2,subject:'Re: Heizungswartung',from:'Jonas Weber <jonas.weber@example.org>',date:'2023-03-15'};
 const s=scene();s.ask('fußmatte');
 s.answer([s.row('/h/Dokumente/Outlook-Dateien/Outlook.pst',{kind:'pst',lines:[{line:6,text:'Schlüssel liegt unter der Fußmatte.',sourceJump:'m',matchedByte:20}],sources:[{jump:'m',line:6,mail}]})]);
 const row=s.els.results.querySelector('.row');
 assert.match(s.rows()[0].said,/^Re: Heizungswartung\. Mail\. /);assert.equal(row.querySelector('.sign').textContent,'','a letter, not the ending of the data file');
 assert.equal(row.querySelector('.topic').textContent,'Re: Heizungswartung','the row is known by the mail, not the data file');
 assert.match(s.rows()[0].tip,/From Jonas Weber/);assert.doesNotMatch(s.rows()[0].tip,/weber@/);
 const bar=s.tools();
 assert.ok(!bar.all().some(n=>/^(Show folder|Open original)/.test(n.dataset.tip)));
 assert.match(bar.all().find(n=>n.name==='button'&&/^Copy subject/.test(n.dataset.tip)).textContent,/This mail is kept by Outlook\. To open it there, search it for “Re: Heizungswartung” from Jonas Weber\./);
});
test('a mail kept in a mailbox without an extension says how to find it in the mail program, never Show folder',()=>{
 const mail={subject:'Nebenkosten 2024',from:'Hausverwaltung Seeblick <hv@example.org>',date:'2025-03-03'};
 const look=full=>{const s=scene();s.ask('zelt');s.answer([s.row(full,{kind:'mbox',sources:[{jump:'j1',mail}]})]);return {s,all:()=>s.tools().all()}},bare=all=>!all.some(n=>/^(Show folder|Open original)/.test(n.dataset.tip));
 const {s,all}=look('/h/.thunderbird/a.default/Mail/Local Folders/Inbox'),copy=all().find(n=>n.dataset.resultAction==='open');
 assert.match(copy.dataset.tip,/^Copy subject\nThis mail is kept by Thunderbird\. To open it there, search it/,'said on pointing at what the row offers instead');
 assert.match(copy.textContent,/To open it there, search it for “Nebenkosten 2024” from Hausverwaltung Seeblick\./);assert.ok(bare(all()));
 s.run("document.body=document.createElement('body');document.execCommand=c=>{globalThis.copied=document.body.kids.at(-1)?.value;return true}");
 copy.click();assert.equal(s.run('copied'),'Nebenkosten 2024','only the subject of the mail found');
 assert.equal(s.els.message.textContent,'Subject copied: Nebenkosten 2024');
 s.key('Enter',{ctrlKey:true});assert.equal(s.sent.filter(m=>m.kind==='open').length,0,'Ctrl+Enter does not lead into the profile');
 assert.match(s.els.message.textContent,/^This mail is kept by Thunderbird/);
 assert.match(look('/h/Mail/Inbox').all().find(n=>n.dataset.resultAction==='open').dataset.tip,/kept by your mail program/);
 assert.ok(!bare(look('/h/Mail/alt.mbox').all()),'a mailbox file with a name of its own keeps its button');
});
test('a quoted line of only the asked words brings what follows it, and look-alikes their own line',()=>{
 const s=scene();s.ask('lebenslauf');
 const cv=(folder,job,own)=>s.row('/h/'+folder+'/Lebenslauf.docx',{kind:'docx',own,lines:[{line:1,text:'Lebenslauf',sourceJump:'l',matchedByte:0},{line:3,text:'Mara Vukelić'},{line:5,text:job}],sources:[{jump:'l',line:1}]});
 s.answer([cv('Bewerbung 2025','Projektingenieurin Hafenbau AG')]);
 assert.equal(s.els.results.querySelector('.lead').textContent,'Mara Vukelić … Projektingenieurin Hafenbau AG');
 s.ask('lebenslauf');
 s.answer([s.row('/h/Heizung.docx',{kind:'docx',lines:[{line:1,text:'Lebenslauf',sourceJump:'l',matchedByte:0},{line:2,text:'## Berufserfahrung'}],sources:[{jump:'l',line:1}]})]);
 assert.equal(s.els.results.querySelector('.lead').textContent,'Lebenslauf … Berufserfahrung');
 const twice=scene();twice.ask('lebenslauf');
 twice.answer([twice.row('/h/Bewerbungen/Unterlagen.pdf',{kind:'pdf',lines:[{line:1,text:'Lebenslauf',sourceJump:'l',matchedByte:0},{line:2,text:'Lebenslauf'},{line:3,text:'Mara Vukelić, Gartenstraße 12'}],sources:[{jump:'l',line:1}]})]);
 assert.equal(twice.els.results.querySelector('.lead').textContent,'Lebenslauf … Mara Vukelić, Gartenstraße 12','a title saved twice is said once');
 // Two rows quoting the very same line: each one's own line first, without the tail.
 const t=scene();t.ask('lebenslauf');
 const cv2=(folder,job)=>t.row('/h/'+folder+'/Lebenslauf.docx',{kind:'docx',own:job,lines:[{line:1,text:'Lebenslauf',sourceJump:'l',matchedByte:0},{line:3,text:'Mara Vukelić'}],sources:[{jump:'l',line:1}]});
 t.answer([cv2('Bewerbung 2025','Projektingenieurin Hafenbau AG'),cv2('Bewerbung 2021','Werkstudentin Lindwerk GmbH')]);
 const leads=Array.from(t.els.results.querySelectorAll('.lead')).map(n=>n.textContent);
 assert.deepEqual(leads,['Projektingenieurin Hafenbau AG','Werkstudentin Lindwerk GmbH']);
 // A line that says more than the asked words stays as it is.
 const u=scene();u.ask('rechnung');
 u.answer([u.row('/h/Auto/Werkstatt.pdf',{kind:'pdf',lines:[{line:2,text:'Rechnung 2025-1012',sourceJump:'w',matchedByte:0},{line:3,text:'Reifenwechsel'}],sources:[{jump:'w',line:2,page:1}]})]);
 assert.equal(u.els.results.querySelector('.lead').textContent,'Rechnung 2025-1012');
});
test('files named alike show their first line when it differs, so the right one is chosen without opening',()=>{
 const s=scene();s.ask('bedienungsanleitung entkalken');
 const manual=(name,first,line)=>s.row('/h/Downloads/'+name,{kind:'pdf',lines:[{line:1,text:first},{line:2,text:line,sourceJump:'p',matchedByte:0}],sources:[{jump:'p',line:2,page:1}]});
 s.answer([manual('Bedienungsanleitung.pdf','Waschmaschine WM 7 – Bedienungsanleitung','Pflege: Entkalken Sie das Gerät alle drei Monate.'),
  manual('Bedienungsanleitung(1).pdf','Geschirrspüler GS 45 – Bedienungsanleitung','Entkalken: Füllen Sie Regeneriersalz nach.')]);
 const leads=Array.from(s.els.results.querySelectorAll('.lead')).map(n=>n.textContent);
 assert.match(leads[0],/^Waschmaschine WM 7 – Bedienungsanleitung … Pflege: Entkalken/);
 assert.match(leads[1],/^Geschirrspüler GS 45 – Bedienungsanleitung … Entkalken: Füllen/);
 // The same letterhead on every draft tells nothing apart: it is left out.
 const t=scene();t.ask('kündigung');
 const draft=name=>t.row('/h/Verträge/'+name,{kind:'docx',lines:[{line:1,text:'Mara Vukelić · Lindenallee 14'},{line:3,text:'Kündigung meiner Mitgliedschaft',sourceJump:'d',matchedByte:0}],sources:[{jump:'d',line:3}]});
 t.answer([draft('Kündigung.docx'),draft('Kündigung v2.docx')]);
 for(const n of t.els.results.querySelectorAll('.lead'))assert.equal(n.textContent,'Kündigung meiner Mitgliedschaft');
});
test('a searched word that names a sheet picks the line from that sheet',()=>{
 const s=scene();s.ask('strom 2025');
 s.answer([s.row('/h/Finanzen/Haushaltskosten.xlsx',{kind:'xlsx',lines:[{line:2,text:'Monat\tStrom\tGas',sourceJump:'a',matchedByte:6},{line:15,text:'2025',sourceJump:'h'},{line:16,text:'Monat\tStrom\tGas',sourceJump:'b',matchedByte:6}],
  sources:[{jump:'a',line:2,sheet:'2024',cell:'B1'},{jump:'h',line:15,sheet:'2025'},{jump:'b',line:16,sheet:'2025',cell:'B1'}]})]);
 assert.match(s.rows()[0].tip,/2025.*B1/);
});
test('the whole path of a file is there on pointing at its row',()=>{
 const s=scene(),full='/h/Uni/Archiv (nicht löschen)/Neuer Ordner (2)/Korrekturen/Protokoll.txt';s.ask('protokoll');s.answer([s.row(full)]);
 assert.equal(s.rows()[0].tip,full);assert.ok(s.rows()[0].said.includes(full));
 assert.equal(s.els.location.textContent,'','no line at the bottom for a row');
});
test('a double click opens one original once; another file and a later wish still open',()=>{
 const s=scene();s.ask('brief');s.answer([s.row('/h/Brief 1.txt'),s.row('/h/Brief 2.txt')]);
 const opened=()=>s.sent.filter(m=>m.kind==='open').map(m=>m.job.ticket);
 const open=(i,wait)=>{s.clock.now+=wait;s.run(`select(${i});openOriginal(current())`);const job=s.sent.filter(m=>m.kind==='open').at(-1).job;s.window.letter({kind:'handoff',id:job.id,ticket:job.ticket})};
 const [a,b]=s.run('list.rows').map(r=>r.ticket);
 open(0,0);open(0,90);assert.deepEqual(opened(),[a]);
 open(1,90);assert.deepEqual(opened(),[a,b]);
 open(1,2000);assert.deepEqual(opened(),[a,b,b]);
});
test('what plays here falls silent when a file opens in its own program, not for its folder',()=>{
 const s=scene();let quiet=0;s.window.FileView.quiet=()=>quiet++;s.ask('brief');s.answer([s.row('/h/Brief 1.txt')]);
 s.run('openOriginal(current(),true)');assert.equal(quiet,0);const job=s.sent.filter(m=>m.kind==='open').at(-1).job;s.window.letter({kind:'handoff',id:job.id,ticket:job.ticket});s.clock.now+=5000;
 s.run('openOriginal(current())');assert.equal(quiet,1);
});
test('a file that is never opened here is shown in its folder',()=>{
 const s=scene();s.ask('urlaub');const r=s.row('/h/Urlaub.mp4');r.file.opens=false;s.answer([r]);
 const at=s.tools().querySelectorAll('button').filter(n=>/^(Show folder|Open)/.test(n.dataset.tip));
 assert.deepEqual(at.map(n=>n.dataset.resultAction),['folder']);at[0].click();
 assert.equal(s.sent.filter(m=>m.kind==='open').at(-1).job.show,true);
});
test('over results the line above them is silent about how the search was made and about the library',()=>{
 const s=scene(),line=()=>s.els.explain.textContent;
 const library=(reading,more={})=>s.window.letter({...s.status,busy:true,run:{work:'reading'},files:{listed:249,waiting:{reading,recognition:77}},
  folders:[...s.status.folders,{folder:1,name:'/h/Archiv',look:'complete',omitted:[],noLongerHere:true}],...more});
 const one=(more={})=>s.answer([s.row('/h/Docs/Nebenkosten 2024.pdf',{kind:'pdf'})],{content:{mode:'words'},...more});
 library(230);s.ask('nebenkostenabrechnung 2024');one();
 assert.equal(line(),'');
 assert.equal(s.els.count.textContent,'1 result','for a screen reader');assert.equal(s.els.speak.textContent,'1 result');
 // How the answer was found stands where the list goes on, and is heard with the count.
 s.ask('nebenkosten');one({wordStarts:'used',wordForms:true});
 assert.equal(line(),'');assert.equal(s.run('list.told'),'Similar words were searched too\nLonger words that begin the same were searched too');
 assert.equal(s.els.speak.textContent,'1 result. Similar words were searched too. Longer words that begin the same were searched too');
 // What the person can act on stays in words.
 s.ask('nebenkosten 2');one({content:{mode:'words',question_cut:true}});assert.equal(line(),'Only part of the question was searched');
});
test('an empty answer says in a few words that files are not read yet',()=>{
 const s=scene();s.window.letter({...s.status,busy:true,run:{work:'reading'},files:{listed:249,waiting:{reading:230,recognition:0}}});
 s.ask('zelt');s.answer([]);
 assert.match(s.els.results.textContent,/Nothing found yet/);assert.match(s.els.results.textContent,/Reading files is still under way/);
});
test('a typed search gets its meaning results when typing pauses, in place, or offered once the list was touched',()=>{
 const s=scene(),starting={content:{mode:'words'},meaningFollows:true};
 const id=()=>s.run('list.id');
 s.ask('versicherung auto');s.answer([s.row('/h/Docs/a.pdf'),s.row('/h/Docs/b.pdf')],starting);
 assert.equal(s.els.explain.textContent,'');assert.equal(s.run('list.told'),'');
 const first=id();
 s.window.letter({kind:'meaning',id:first,ready:true});
 assert.ok(id()>first,'an untouched list is asked again in place');
 s.run('fetchPage(0)');assert.equal(s.sent.at(-1).job.mode,'both','this time with meaning');
 assert.equal(s.run('list.question'),'versicherung auto');
 // The person moved to another row before the model answered: nothing moves.
 s.ask('versicherung haus');s.answer([s.row('/h/Docs/a.pdf'),s.row('/h/Docs/b.pdf')],starting);
 s.run('select(1)');const touched=id();
 s.window.letter({kind:'meaning',id:touched,ready:true});
 assert.equal(id(),touched,'a touched list is not asked again');
 assert.equal(s.run('list.index'),1,'the chosen row stays');
 assert.equal(s.els.incoming.hidden,false);assert.equal(s.els.incoming.textContent,'Show results by meaning');
 // It stands under the list: no line opens above it that would push the rows away.
 const line=new Node('div');s.els.explain.parentNode=line;s.run('explain()');assert.equal(line.classList.contains('said'),false);
 assert.ok(html.indexOf('id="incoming"')>html.indexOf('</header>'),'it is no part of the lines above');delete s.els.explain.parentNode;
 assert.match(s.els.speak.textContent,/^Results by meaning are ready/,'said once');
 // A model that fails or takes too long: said beside the count and where the list goes on.
 s.ask('versicherung boot');s.answer([s.row('/h/Docs/a.pdf')],starting);
 s.window.letter({kind:'meaning',id:id(),ready:false});
 assert.equal(s.run('list.told'),'Search by meaning did not answer');assert.match(s.els.count.textContent,/Search by meaning did not answer/);assert.equal(s.els.explain.textContent,'');
 // Without the download nothing changes.
 s.ask('versicherung');s.answer([s.row('/h/Docs/a.pdf')],{content:{mode:'words'}});
 assert.doesNotMatch(s.els.explain.textContent+s.els.count.textContent,/Meaning/);
 s.window.letter({kind:'meaning',id:id(),ready:true});
 assert.equal(s.els.incoming.hidden,true,'nothing is offered');
});
test('a two-word quote shows adjacent complete plain-text lines but never manufactures a shared clue',()=>{
 const draw=(change=()=>{})=>{
   const s=scene();s.ask('"amber valve"');
   const row=s.row('/h/Receipt.txt'),a='Übernahme: Amber',b='valve, wet bench.';
   Object.assign(row,{found_by:'words',kind:'text',lines:[
     {line:4,text:a,sourceJump:'a',matchedByte:Buffer.byteLength('Übernahme: ')},
     {line:5,text:b,sourceJump:'b'}],sources:[
     {line:4,jump:'a',from_byte:12,to_byte:12+Buffer.byteLength(a)},
     {line:5,jump:'b',from_byte:13+Buffer.byteLength(a),to_byte:13+Buffer.byteLength(a+b)}]});
   change(row);s.answer([row]);assert.equal(s.run('current().lines[0].matchedByte'),row.lines[0].matchedByte);const n=s.run('rowNode(current(),0)');
   return [n.querySelector('.lead').textContent,n.attrs['aria-label']];
 };
 const [shown,spoken]=draw();assert.match(shown,/Amber ↵ valve, wet bench/);
 assert.match(spoken,/Amber; next line: valve, wet bench/);
 for(const mutate of [
  r=>{r.lines[0].matchedByte=0},
  r=>{r.lines[1].line++},
  r=>{r.lines[1].offset=0},
  r=>{r.lines[1].sourceVisibility='mixed'},
  r=>{r.sources[1].jump='different'},
  r=>{r.sources[1].from_byte+=5},
  r=>{r.sources[1].to_byte--},
  r=>{r.sources[1].members=[{name:'another',entry:4}]},
  r=>{r.kind='mbox'},
  r=>{r.found_by='meaning'},
  r=>{r.lines[0].text+='.'},
  r=>{r.lines[1].text='valves, not the queried word'}
 ]){const [display,label]=draw(mutate);assert.ok(!display.includes('↵'),String(mutate));assert.ok(!label.includes('next line:'),String(mutate))}
});
test('a short quoted TIFF excerpt distinguishes its actual physical sheets without inferring the intervening pages',()=>{
 const draw=(change=()=>{})=>{
    const s=scene();s.ask('"payment approved"');const row=s.row('/r/Book.TIF',{kind:'picture'});
    row.lines=[{line:2,text:'kiln payment',matchedByte:5,sourceJump:'a'},{line:3,text:'approved tomorrow',sourceJump:'b'}];
    row.sources=[{line:2,jump:'a',from_byte:21,to_byte:33,page:1},{line:3,jump:'b',from_byte:34,to_byte:51,page:3}];
    change(row);s.answer([row]);const n=s.run('rowNode(current(),0)');
    return [n.querySelector('.lead').textContent,n.attrs['aria-label']];
 };
 const [shown,spoken]=draw();assert.equal(shown,'kiln payment → approved tomorrow');assert.match(spoken,/payment; page 3: approved tomorrow/);assert.match(spoken,/Pages 1 and 3/);
 const [one,within]=draw(r=>{r.sources[1].page=1});assert.equal(one,'kiln payment ↵ approved tomorrow');assert.match(within,/Page 1/);assert.doesNotMatch(within,/Pages/);
 const [,reverse]=draw(r=>{delete r.lines[0].matchedByte;r.lines[1].matchedByte=0});assert.match(reverse,/Pages 1 and 3/);
 for(const change of [r=>{delete r.sources[1].page},r=>{r.sources[1].page=0},r=>{r.sources[1].scan_page=3},
    r=>{r.sources[0].members=[{entry:1,name:'Nested.tif'}]},r=>{r.lines[0].offset=0},r=>{r.file.name='Book.png'},
    r=>{r.sources[0].page=4},r=>{r.lines[0].matchedByte=0},r=>{r.lines[1].sourceJump='another'}]){
    const [lead,name]=draw(change);assert.ok(!lead.includes('→')&&!name.includes('Pages 1 and 3'));
 }
 const [exact,own]=draw(r=>{r.lines[0].text='kiln payment approved';r.sources[0].to_byte+=9});
 assert.equal(exact,'kiln payment approved');assert.doesNotMatch(own,/Pages 1 and 3/);
});
test('the two-line excerpt recognizes exactly a supported whole copy of two simple words',()=>{
 const s=scene(),pair=q=>s.run('quotedCluePair('+JSON.stringify(q)+')?.slice(1).join("|")??null');
 for(const q of ['"marble crane"','“marble crane”','„marble crane“','«marble crane»','«\u202fmarble\u00a0crane\u202f»'])
    assert.equal(pair(q),'marble|crane',q);
 assert.equal(pair('“roter Bär”'),'roter|Bär');
 for(const q of ['marble crane','“marble crane','marble crane”','„marble crane”','look “marble crane”',
    '«marble» «crane»','“one”','“two or three”','“river-bed crane”','„marble\ncrane“','" marble crane "'])
    assert.equal(pair(q),null,q);
});
test('wrapped clues compare canonical accents without changing the displayed source or folding missing marks',()=>{
 for(const [asked,printed,yes] of [['Café','Cafe\u0301',true],['Cafe\u0301','Café',true],['Cafe','Café',false]]){
   const s=scene();s.ask('"'+asked+' bleu"');
   const a='Relevé : '+printed,b='bleu pour Marseille.',an=Buffer.byteLength(a);
   const r=s.row('/h/Bon.txt',{lines:[{line:1,text:a,sourceJump:'p',matchedByte:Buffer.byteLength('Relevé : ')},{line:2,text:b,sourceJump:'q'}],
     sources:[{line:1,jump:'p',from_byte:0,to_byte:an},{line:2,jump:'q',from_byte:an+1,to_byte:an+1+Buffer.byteLength(b)}]});
   s.answer([r]);const label=s.run('rowNode(current(),0)').attrs['aria-label'];
   assert.equal(label.includes('next line:'),yes);assert.ok(label.includes(printed),label);
 }
});
test('a full content pool does not redirect an unchanged question into a known-empty name search',()=>{
 const s=scene();s.ask('cobalt conduit');
 const row=s.row('/cabinet/Old exercises/Card.txt'), opts={limited:true,names_searched:true,name_matches:0};
 s.answer([row],opts);
 const action=s.els.callout, note='Too many results. Add a word.';
 assert.equal(action.hidden,true);
 assert.ok(s.els.explain.textContent.includes(note));
 assert.equal(s.run('input.value'),'cobalt conduit');assert.equal(s.run('list.route'),'files');
 for(const values of [{names_searched:false},{name_matches:undefined},{name_matches:1},{withheld:true}]){
  s.answer([row],{...opts,...values});assert.equal(action.hidden,false);assert.equal(action.textContent,'Search names only');assert.ok(!s.els.explain.textContent.includes(note));
 }
 s.answer([row],{...opts,locations:2});assert.equal(action.hidden,true,'not over the first few rows');s.run('showAll()');assert.equal(action.hidden,false);assert.equal(action.textContent,'Show all copies');assert.ok(!s.els.explain.textContent.includes(note));action.onclick();assert.equal(s.run('list.route'),'locations');
});
test('a list filled up by meaning is not too many results; only what the words or names bring is',()=>{
 const s=scene();s.ask('vorlesung konvergenz');const row=s.row('/h/Skript.txt');
 const seen=more=>{s.answer([row],{limited:true,names_searched:true,name_matches:0,word_matches:25,meaning_eligible:900,total:100,locations:100,...more});return [s.els.explain.textContent,s.els.callout.hidden]};
 assert.deepEqual(seen({}),['',true]);assert.deepEqual(seen({name_matches:3}),['',true]);
 assert.deepEqual(seen({word_matches:140,name_matches:3}),['',false]);assert.deepEqual(seen({name_matches:140}),['',false]);
 assert.deepEqual(seen({meaning_eligible:0,name_matches:3}),['',false],'as before without search by meaning');
 assert.doesNotMatch(text('look/search.css'),/#explain[^{]*:before\{content/,'the sentence stands alone, without a dot before it');
});
test('an ordinary no-match recovery keeps the question and offers no names-only search that is known to be empty',()=>{
 const s=scene();s.ask('chiselvase');
 const completion={names_searched:true,name_matches:0,withheld:false,content:{mode:'words',not_covered:{exact:true,recognition:{waiting:0,failed:0}}}};
 s.answer([],completion);
 const names=()=>s.els.results.querySelectorAll('button').some(b=>b.textContent==='Search names only');
 assert.match(s.els.results.textContent,/No file read here has “chiselvase”[.]/);assert.equal(names(),false);assert.equal(s.run('input').value,'chiselvase');
 // It may have been saved a moment ago: one press looks, and it is not offered while that goes on.
 const fresh=()=>s.els.results.querySelectorAll('button').find(b=>b.textContent==='Check for new files');
 fresh().click();assert.equal(s.sent.at(-1).kind,'refresh');s.window.letter({...s.status,busy:true});s.answer([],completion);assert.equal(fresh(),undefined);s.window.letter({...s.status,busy:false});s.answer([],completion);assert.ok(fresh());
 for(const item of [{names_searched:false},{name_matches:undefined},{withheld:true},{content:{mode:'words',not_covered:{exact:true,recognition:{waiting:1,failed:0}}}}]){
  s.answer([],{...completion,...item});assert.equal(names(),true);
 }
 // What no reading has come to yet can hold the word.
 for(const [waiting,words] of [[1,/^Nothing found in what was read so far1 file isn’t read yet, so its words can’t be found yet[.]/u],[5421,/5,421 files aren’t read yet, so their words/u]]){
  s.answer([],{...completion,content:{mode:'words',not_covered:{exact:true,waiting,recognition:{waiting:0,failed:0}}}});assert.match(s.els.results.textContent,words);assert.doesNotMatch(s.els.results.textContent,/No file read here/u);
 }
 s.run("setRoute('names')");s.answer([],completion);assert.ok(s.els.results.querySelectorAll('button').some(b=>b.textContent==='Search inside files too'));
});
test('a wrapped clue in a saved ZIP text entry needs the same addressed member and its next line',()=>{
 const draw=(change=()=>{})=>{
    const s=scene();s.ask('"larch ribbon"');
    const left='Box checked: larch',right='ribbon for the wet courtyard.';
    const chain=()=>[{name:'Kits.zip',entry:2},{name:'Dispatch.TXT',entry:1}];
    const row=s.row('/h/Parcel.zip',{kind:'zip',found_by:'words',lines:[
       {line:4,text:left,sourceJump:'a',matchedByte:Buffer.byteLength('Box checked: ')},
       {line:5,text:right,sourceJump:'b'}],sources:[
       {line:4,jump:'a',from_byte:12,to_byte:12+Buffer.byteLength(left),members:chain(),member_line:8},
       {line:5,jump:'b',from_byte:13+Buffer.byteLength(left),to_byte:13+Buffer.byteLength(left+right),members:chain(),member_line:9}]});
    change(row);s.answer([row]);const n=s.run('rowNode(current(),0)');
    return [n.querySelector('.lead').textContent,n.attrs['aria-label']];
 };
 const [shown,spoken]=draw();assert.match(shown,/larch ↵ ribbon for the wet courtyard/);
 assert.match(spoken,/larch; next line: ribbon for the wet courtyard/);
 for(const change of [
   r=>{delete r.sources[1].members},r=>{delete r.sources[1].member_line},
   r=>{r.sources[1].member_line=12},r=>{r.sources[1].members[0].entry=3},
   r=>{r.sources[1].members[1].entry=2},r=>{r.sources[1].members[0].name='Other.zip'},
   r=>{r.sources[1].members=r.sources[1].members.slice(1)},r=>{r.sources[0].jump='wrong'},
   r=>{r.sources[1].scan_page=2},r=>{r.sources[1].page=1},r=>{r.lines[0].offset=0},
   r=>{r.lines[0].sourceVisibility='mixed'},r=>{r.sources[1].from_byte+=2},
   r=>{r.sources.forEach(x=>{x.members[1].name='Dispatch.eml'})},r=>{r.kind='mbox'}
 ]){
    const [visual,a11y]=draw(change);assert.ok(!visual.includes('↵')&&!a11y.includes('next line:'),String(change));
 }
});
test('the first spreadsheet excerpt prefers an equal complete visible cell, not a weaker or mixed one',()=>{
 const s=scene();s.ask('"Marten Pier"');
 const hidden={line:3,text:'Marten Pier',matchedByte:0,sourceJump:'V:30:41',sourceVisibility:'hidden',exactCell:true};
 const visible={line:8,text:'Chosen depot\tMarten Pier',matchedByte:13,sourceJump:'V:90:101',exactCell:true};
 const other={line:9,text:'Cancelled depot\tMarten Pier',matchedByte:16,sourceJump:'V:110:121',exactCell:true};
 const cite=(best,later)=>{
   const lines=[best,...later],sources=lines.map((l,i)=>({line:l.line,sheet:i?'Return slip':'Menu',cell:i?'B4':'A3',jump:l.sourceJump}));
   return s.run('evidence('+JSON.stringify(s.row('/tmp/Filed.xlsx',{kind:'xlsx',lines,sources}))+').best.sourceJump');
 };
 assert.equal(cite(hidden,[visible,other]),visible.sourceJump);
 assert.equal(cite(visible,[other]),visible.sourceJump);
 for(const replacement of [{exactCell:false},{sourceVisibility:'mixed'},{matchedByte:null},{sourceVisibility:'hidden'}])
   assert.equal(cite(hidden,[{...visible,...replacement}]),hidden.sourceJump);
 assert.equal(cite({...hidden,exactCell:false},[visible]),hidden.sourceJump);
});
test('a short quoted workbook row names recorded cells without changing the saved reading',()=>{
 const s=scene();s.ask('"amber porcelain"');
 const spoken=fields=>{
   const line={line:2,text:'Amber\tporcelain',matchedByte:0,sourceJump:'V:20:25',cellRowClue:fields};
   const row=s.row('/tmp/Ticket.xlsx',{kind:'xlsx',lines:[line],sources:[{line:2,sheet:'Order',cell:'A2',jump:'V:20:25'}]});
   return s.run('(()=>{const row='+JSON.stringify(row)+';return namedResult(row,labelFor(row),"Catalogue")})()');
 };
 assert.match(spoken([['A2','Amber'],['B2','porcelain']]),/Cell A2: Amber; Cell B2: porcelain/);
 assert.doesNotMatch(spoken(undefined),/Cell A2:/);
});
test('removing complete phrase quotes is an explicit reversible trial, never a silent fallback',()=>{
 const s=scene(),q='  „olive bowl“ „dye chart“',next='olive bowl dye chart';
 const input=s.run('input');input.focus=()=>{};input.setSelectionRange=(a,b)=>{input.selectionStart=a;input.selectionEnd=b};
 const complete={names_searched:false,withoutQuotes:next,content:{mode:'words',not_covered:{exact:true}}};
 const buttons=()=>s.els.results.querySelectorAll('button'),trial=()=>buttons().find(b=>b.textContent==='Search without quotes');
 s.ask(q);input.setSelectionRange(3,8);const id=s.run('list.id');s.answer([],complete);
 assert.ok(trial());assert.equal(input.value,q);assert.equal(s.run('list.id'),id);
 assert.ok(buttons().some(b=>b.textContent==='Search names only'));trial().click();
 assert.equal(input.value,next);assert.ok(s.run('list.id')>id);assert.equal(s.run('list.route'),'files');
 s.answer([s.row('/shelf/Real note.txt')]);s.run('undoClue()');assert.equal(input.value,q);
 assert.equal(input.selectionStart,3);assert.equal(input.selectionEnd,8);
 s.answer([],complete);const old=trial();s.ask('new question');old.click();assert.equal(input.value,'new question');
 for(const change of [{withoutQuotes:undefined},{names_searched:true},{more:true},{withheld:true},
  {content:{question_cut:true,not_covered:{exact:true}}},{content:{not_covered:{exact:false}}},
  {content:{not_covered:{exact:true,recognition:{waiting:1}}}},{content:{not_covered:{exact:true,recognition:{failed:1}}}}]){
    s.ask(q);s.answer([],{...complete,...change});assert.ok(!trial());
 }
 s.run("setRoute('names')");s.answer([],complete);assert.ok(!trial());
});
test('an unfinished quote that finds nothing leads to a part of a name',()=>{
 const s=scene(),mode=(names,kind)=>({names_searched:names,content:{mode:kind,not_covered:{exact:true}}});
 s.ask('"unfinished');s.answer([],mode(false,'words'));
 assert.match(s.els.results.textContent,/Try part of a file or folder name/);
 assert.doesNotMatch(s.els.results.textContent,/try names as well as file contents/);
});
test('a later settings change does not invent an unchecked folder or relax an empty quote',()=>{
 const s=scene(),q='“ink kiln”',coverage={exact:true,folders_incomplete:0,folders_not_seen:0};
 const show=(look,pending,cov=coverage)=>{
  s.status.pending=pending;s.status.folders[0].look=look;s.window.letter(s.status);s.ask(q);
  s.answer([],{names_searched:false,withoutQuotes:'ink kiln',content:{mode:'words',not_covered:cov}});
  return s.els.results.textContent;
 };
 const staged=show('complete',true);
 assert.match(staged,/Your settings changed since the last check/);assert.doesNotMatch(staged,/folders haven’t been checked|Search without quotes/);
 assert.match(staged,/Choose Check now in Settings/);
 s.status.work='paused';const paused=show('complete',true);s.status.work='on';
 assert.match(paused,/It goes on once you resume reading/);assert.doesNotMatch(paused,/Check now/,'that button is off while reading is paused');
 assert.match(show('not-seen',true),/folders haven’t been checked/);
 assert.match(show('complete',true,{...coverage,folders_incomplete:1}),/folders haven’t been checked/);
 assert.match(show('complete',true,{exact:false}),/folders haven’t been checked/);
 assert.match(show('complete',false),/Search without quotes/);
});
test('an exact empty waiting-scan search can request one normal full check after a completed light pass',()=>{
 const s=scene(),state={...s.status,chosen:true,last:{reason:'done',completedLight:true},files:{listed:4,waiting:{reading:0,recognition:2}}};
 const answer={content:{mode:'words',not_covered:{exact:true,recognition:{waiting:2,failed:0}}}};
 s.window.letter(state);s.ask('8317');s.answer([],answer);
 const which=()=>s.els.results.querySelector('.waitingPageCheck'),visible=()=>{const n=which();return !!n&&!n.hidden};
 assert.equal(visible(),true);assert.equal(which().textContent,'Check folders now');
 const count=()=>s.sent.filter(x=>x.kind==='refresh').length;assert.equal(count(),0);const check=which();check.click();check.click();
 assert.equal(count(),1);assert.equal(check.hidden,true);assert.equal(s.run('input.value'),'8317');
 for(const change of [{work:'paused'},{busy:true},{pending:true},{chosen:false},{last:{reason:'done'}},{index:{found:'none'}},{files:{listed:4,waiting:{recognition:0}}}]){
  s.window.letter({...state,...change});s.ask('8317');s.answer([],answer);assert.equal(visible(),false);
 }
 s.window.letter(state);s.ask('8317');s.answer([],{content:{mode:'words',not_covered:{exact:false,recognition:{waiting:2}}}});assert.equal(visible(),false);
 s.ask('8317');s.answer([],{withheld:true,...answer});assert.equal(visible(),false);
 s.ask('8317');s.answer([],{content:{mode:'words',not_covered:{exact:true,recognition:{waiting:0,failed:2}}}});assert.equal(visible(),false);
 assert.equal(count(),1);
});
test('an empty page while scans wait says it once, in a sentence, and the settings count no meaning work without its download',()=>{
 const s=scene(),files={listed:9,waiting:{reading:0,recognition:5,vectors:9}};
 s.window.letter({...s.status,busy:true,run:{work:'recognition'},files});
 s.ask('unlisted red counter');
 s.answer([],{content:{mode:'words',not_covered:{exact:true,folders_incomplete:0,folders_not_seen:0,recognition:{waiting:5,failed:0}}},names_searched:true,name_matches:0});
 const page=s.els.results.textContent;
 assert.match(page,/5 pages of scans and photos aren’t read yet, so their words can’t be found yet\. Reading scans and photos is still under way\./);
 assert.doesNotMatch(page,/·|…|scans and photos waiting/,'not the line under the search pasted into the page');
 const one=recognition=>{s.ask('another red counter');s.answer([],{content:{mode:'words',not_covered:{exact:true,folders_incomplete:0,folders_not_seen:0,recognition}},names_searched:true,name_matches:0});return s.els.results.textContent};
 assert.match(one({waiting:1,failed:0}),/1 page of scans and photos isn’t read yet, so its words/);
 assert.match(one({waiting:0,failed:1}),/1 page couldn’t be read, so its words/);
 assert.match(one({waiting:1,failed:1}),/, so their words/);
 // The settings say the same on pointing at how far the reading is.
 s.run('showPanel()');const line=()=>s.els.panel.querySelector('.coverage'),rest=()=>tipOf(line().children[0]),tell=more=>s.window.letter({...s.status,...more});
 tell({busy:true,run:{work:'recognition'},files});assert.match(rest(),/5 scans and photos still to read/);assert.doesNotMatch(rest(),/meaning/,'nothing waits for a download that is not here');
 tell({busy:true,run:{work:'recognition'},files,found:{models:['/m/ppocr6-small']}});assert.doesNotMatch(rest(),/meaning/,'the reader of scans is another download');
 tell({files:{listed:9,waiting:{reading:0,recognition:0,vectors:9}},found:{models:['/m/ppocr6-small']}});assert.doesNotMatch(line().textContent,/Meaning/);
 tell({busy:true,run:{work:'recognition'},files,meaningReady:true});assert.match(rest(),/9 files still to prepare for search by meaning/);
 assert.doesNotMatch(rest(),/\b0 |not on this computer|couldn’t be read/,'nothing is said of what there is none of');
 tell({files:{listed:9,waiting:{reading:0,recognition:0,vectors:0},failed:{'Locked with a password':2,'Too large':1}}});assert.match(s.els.panel.querySelector('.key').textContent,/3 couldn’t be read/);
 tell({files:{listed:9,waiting:{reading:0,recognition:0,vectors:0},failed:{}}});assert.equal(s.els.panel.all().find(n=>n.id==='open-failures').hidden,true);
});
test('a settled empty answer stops saying a finished folder check is reading scans',()=>{
 const s=scene(),busy={...s.status,busy:true,run:{work:'recognition'}},zero={content:{mode:'words',not_covered:{exact:true,folders_incomplete:0,folders_not_seen:0,recognition:{waiting:0,failed:0}}},names_searched:true,name_matches:0};
 s.window.letter(busy);s.ask('unlisted red counter');s.answer([],zero);
 assert.match(s.els.results.textContent,/Reading scans/);
 const sent=s.sent.length,id=s.run('list.id');s.window.letter({...s.status});
 assert.match(s.els.results.textContent,/Nothing found/);assert.doesNotMatch(s.els.results.textContent,/Nothing found yet/);
 assert.doesNotMatch(s.els.results.textContent,/Reading scans|Some folders haven’t been checked/);
 assert.equal(s.sent.length,sent);assert.equal(s.run('list.id'),id);
 s.window.letter(busy);s.ask('different empty question');s.answer([],{...zero,withheld:true});
 s.window.letter({...s.status});assert.match(s.els.results.textContent,/folders still chosen/);
});
test('settling a retained empty result updates its own live count but never other speech',()=>{
 const s=scene(),busy={...s.status,busy:true,run:{work:'recognition'}},zero={content:{mode:'words',not_covered:{exact:true,folders_incomplete:0,folders_not_seen:0,recognition:{waiting:0,failed:0}}},names_searched:true,name_matches:0};
 for(const interrupt of [false,true]){
   s.window.letter(busy);s.ask('two unlisted words');s.answer([],zero);
   assert.equal(s.els.speak.textContent,'0 results. Nothing found yet');
   if(interrupt)s.run("announce('Another control has the floor.')");
   const id=s.run('list.id'),sent=s.sent.length;s.window.letter({...s.status});
   assert.equal(s.els.speak.textContent,interrupt?'Another control has the floor.':'0 results. Nothing found');
   assert.equal(s.run('list.id'),id);assert.equal(s.sent.length,sent);
 }
});
test('another spelling searched for a typed word is marked as the file writes it',()=>{
 const s=scene();s.ask('malaga');
 s.answer([s.row('/h/Boarding pass.txt',{lines:[{line:1,text:'Flight to Malaga'}]}),s.row('/h/Contrato.txt',{lines:[{line:1,text:'Contrato en Málaga'}]})],{wordSpellings:['málaga']});
 const marks=text=>JSON.parse(s.run('JSON.stringify(paint('+JSON.stringify(text)+',list.pattern).kids.filter(k=>k.name==="mark").map(k=>k.textContent))'));
 assert.deepEqual(marks('Contrato en Málaga, Malaga'),['Málaga','Malaga']);
});
test('a short word is marked where a word begins, a longer one also within a long word',()=>{
 const s=scene(),marks=(q,text)=>JSON.parse(s.run('JSON.stringify(paint('+JSON.stringify(text)+',regexFor('+JSON.stringify(q)+')).kids.filter(k=>k.name==="mark").map(k=>k.textContent))'));
 assert.deepEqual(marks('rent','The current rent, rentals, a parent'),['rent','rent']);
 assert.deepEqual(marks('über','Darüber und über'),['über']);
 assert.deepEqual(marks('vertrag','Mietvertrag und Vertrag'),['vertrag','Vertrag']);
 assert.deepEqual(marks('rent','getRent(), net_rent, 2024rent'),['Rent','rent','rent']);
 assert.deepEqual(marks('契約','賃貸契約書'),['契約']);
});
test('a number is marked only whole, and an asked currency in each of its spellings',()=>{
 const s=scene(),marks=(q,text)=>JSON.parse(s.run('JSON.stringify(paint('+JSON.stringify(text)+',regexFor('+JSON.stringify(q)+')).kids.filter(k=>k.name==="mark").map(k=>k.textContent))'));
 assert.deepEqual(marks('47 euro','Total 47.00 EUR paid by card'),['47','EUR']);
 assert.deepEqual(marks('47 euro','the rent rises to 847 euros from April'),['euros']);
 assert.deepEqual(marks('€47','Shelf 47, Europe 2047, € 47'),['47','€','47']);
 assert.deepEqual(marks('47','ID 20047 and 47-B12'),['47']);
 assert.deepEqual(marks('orchard','Orchards and the orchard'),['Orchard','orchard'],'words still mark where they begin a longer word');
 assert.equal(s.run('evidence('+JSON.stringify(s.row('/h/Rent.txt',{query:'47',lines:[{line:1,text:'rent 847 euros'},{line:2,text:'Total 47.00 EUR'}]}))+').best.line'),2);
});
// The Space on the right side: its entry, its row action, dragging an image, and its name.
const keeps=s=>s.sent.filter(m=>m.kind==='space'&&m.action.op==='show').map(m=>m.action.ticket);
test('Keep and Open original stand on the row; the pin says what is kept and takes it out again',()=>{
 const s=scene();s.window.letter(homeSpace());s.ask('hamburg');s.answer(mixed(s,'TTTT'));
 const buttons=()=>s.tools().querySelectorAll('button'),pin=()=>buttons().at(-1);
 assert.deepEqual(buttons().map(b=>b.dataset.resultAction),['open','keep'],'the pin is the last: its place depends on no other button');
 assert.equal(tipOf(pin()),'Keep in the Space');assert.equal(pin().attrs['aria-pressed'],'false');
 pin().click();assert.deepEqual(keeps(s),[s.run('current().ticket')]);
 const row=s.run('list').mounted.get(0);assert.equal(row.classList.contains('kept'),false);
 s.window.letter(homeSpace([keptFile(s.run('current().file.identity'))]));
 assert.equal(tipOf(pin()),'Take out of the Space');assert.equal(pin().attrs['aria-label'],'Take '+s.run('current().file.name')+' out of the Space');assert.equal(pin().attrs['aria-pressed'],'true');assert.ok(row.classList.contains('kept'));assert.equal(row.attrs['aria-description'],'Kept');
 pin().click();assert.equal(s.sent.filter(m=>m.kind==='space').at(-1).action.op,'takeOut');assert.equal(row.classList.contains('kept'),false);
});
test('a result kept in another Space says in which, and can be kept here too',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'TTT'));const id=s.run('list.rows[1].file.identity');
 s.window.letter({...homeSpace([keptFile(id,{space:2})]),spaces:[{id:1,name:'Home'},{id:2,name:'Taxes'}]});
 const says=i=>{const n=s.run('list').mounted.get(i);return [n.classList.contains('kept'),n.classList.contains('elsewhere'),n.querySelector('.heldIn').textContent,n.attrs['aria-description']]};
 assert.deepEqual([says(0),says(1)],[[false,false,'',undefined],[false,true,'In Taxes','Kept in Taxes']]);
 s.run('select(1)');assert.equal(tipOf(s.tools().querySelectorAll('button').at(-1)),'Keep in the Space');
});
test('the short path and the page are copied in one go, from the chosen folder on and only where the page is the file’s own',()=>{
 const s=scene(),place=(full,at,folders=['/home/anna'])=>{s.run('status').folders=folders.map(name=>({name}));return s.run('Item.place')(full,at)};
 assert.equal(place('/home/anna/Case/Lease.pdf',{page:3}),'Case/Lease.pdf, page 3');assert.equal(place('/home/anna/Case/Talk.pptx',{slide:2,page:2}),'Case/Talk.pptx, slide 2');
 assert.equal(place('/home/annabel/Lease.pdf',{page:3}),'home/annabel/Lease.pdf, page 3');assert.equal(place('/home/anna/Case/Lease.pdf',{page:1},['/home/anna','/home/anna/Case']),'Lease.pdf, page 1');
 assert.equal(place('C:\\Files\\Case\\Lease.pdf',{page:3},['C:\\Files']),'Case\\Lease.pdf, page 3');for(const none of [null,{},{page:null}])assert.equal(place('/home/anna/a.txt',none),null);
 s.ask('rent');const row=paperRow(s,'Lease.pdf');row.sources=[{line:1,jump:1,page:4}];row.lines=[{line:1,text:'The rent is due',sourceJump:1}];s.answer([row]);
 const body=s.run('document').body=new Node('div');s.run('document').removeEventListener=()=>{};s.window.removeEventListener=()=>{};s.key('F10',{shiftKey:true});
 assert.ok(body.querySelector('.rowMenu').querySelectorAll('button').some(b=>b.attrs['aria-label']==='Copy short path and page'));
});
test('the menu of a result holds everything that can be done with it, by the right button and by a key',()=>{
 const s=scene();s.window.letter(homeSpace());const body=s.run('document').body=new Node('div');
 s.ask('hamburg');s.answer(mixed(s,'TTTT'));
 s.run('document').removeEventListener=()=>{};s.window.removeEventListener=()=>{};
 const menu=()=>body.querySelector('.rowMenu'),says=()=>menu().querySelectorAll('button').map(b=>b.attrs['aria-label']);
 const press=t=>menu().querySelectorAll('button').find(b=>b.attrs['aria-label']===t).click();
 const node=s.run('list').mounted.get(2);node.closest=q=>q==='.row'?node:null;
 for(const f of s.els.results.handlers.contextmenu)f({target:node,button:2,clientX:40,clientY:60,preventDefault(){}});
 assert.equal(s.run('list.index'),2,'it is about the row under the pointer');
 assert.deepEqual(says(),['Open','Open original','Show folder','Keep in the Space','Copy path','Compare with another file']);
 press('Keep in the Space');assert.deepEqual(keeps(s),[s.run('list.rows[2].ticket')]);assert.equal(menu(),null,'and it is gone');
 s.key('F10',{shiftKey:true});assert.ok(menu(),'by the keyboard too');
 press('Show folder');assert.equal(s.sent.findLast(m=>m.kind==='open').job.show,true);
 // The first of two files is chosen: the line below says what comes next, and every other row offers just that.
 s.key('h',{ctrlKey:true});s.window.letter({kind:'held',ticket:s.run('list.rows[2].ticket')});
 assert.match(s.els.location.textContent,/^Pick the file to compare withT2/);s.key('F10',{shiftKey:true});assert.equal(says().at(-1),'Stop comparing');press('Copy path');
 s.run('select(3)');s.key('F10',{shiftKey:true});assert.deepEqual(says().slice(5),['Compare with T2.txt']);
});
test('typing opens the results out of the bar, a press beside them folds them away, an arrow brings the same ones back',()=>{
 const s=laid();s.ask('hamburg');s.answer(mixed(s,'TTTT'));assert.deepEqual([s.c.contains('open'),s.els.results.inert],[true,false]);
 s.run('select(2)');const asked=s.sent.length;
 s.tell('pointerdown',{target:Object.assign(s.run("document.createElement('i')"),{closest:()=>({})})});assert.ok(s.c.contains('open'),'a press in the results, a menu or a dialog does not');
 s.tell('focusin',{target:Object.assign(s.run("document.createElement('textarea')"),{closest:q=>q.split(',').includes('textarea.sr')?{}:null})});assert.ok(s.c.contains('open'),'nor does copying a path');
 s.press();assert.deepEqual([s.c.contains('open'),s.els.results.inert,s.input.value],[false,true,'hamburg'],'nobody can reach a list that is not seen');
 s.key('ArrowDown');assert.deepEqual([s.c.contains('open'),s.run('list.index'),s.sent.length],[true,2,asked],'nothing is searched again');
});
test('the bar is carried by its frame and stays where it was put, after a restart too; a press on it only opens',()=>{
 const s=laid();s.pull(s.els.findTop,[600,30],null);assert.deepEqual([s.places(),s.bar().x],[[],340]);
 s.pull(s.els.findTop,[600,30],[1100,790]);assert.deepEqual(s.bar(),{x:672,y:744,w:520,h:46});
 assert.deepEqual(s.places(),[{bar:[1000,1000],file:[1000,0],wide:null,high:null}]);
 const t=laid({},null);t.window.letter({...t.status,place:s.places()[0]});t.window.letter(homeSpace([keptFile('x')]));assert.deepEqual(t.bar(),s.bar());
 // Escape on the way gives it back, and nothing is written down.
 const at=s.bar(),i=Object.assign(s.run("document.createElement('i')"),{closest:()=>null}),e=(x,y)=>({button:0,buttons:1,pointerId:1,clientX:x,clientY:y,target:i});
 for(const f of s.els.findTop.handlers.pointerdown)f(e(900,760));for(const f of [...s.window.on.pointermove])f(e(600,300));assert.notDeepEqual(s.bar(),at);assert.ok(s.c.contains('placing'));
 let gone=false;for(const f of [...s.window.on.keydown]){f({key:'Escape',target:i,preventDefault(){},stopImmediatePropagation(){gone=true}});if(gone)break}
 assert.deepEqual([s.bar(),s.places().length,s.c.contains('placing')],[at,1,false]);
});
test('from a bar below, the results open upwards and stay in the window',()=>{
 const s=laid();s.pull(s.els.findTop,[600,30],[600,540]);const foot=s.bar().y+46;s.els.results.append(Object.assign(s.run("document.createElement('div')"),{offsetHeight:300}));
 s.ask('hafen');s.answer([paperRow(s,'A.pdf')]);const b=s.bar();
 assert.ok(s.c.contains('upward')&&inside(b,1200,800)&&b.h>200,JSON.stringify(b));assert.equal(b.y+b.h,foot,'the field stays where it is');
});
test('that a file could not be opened is said also while the results are folded',()=>{
 const s=laid();s.ask('hafen');s.answer([paperRow(s,'A.pdf')]);s.run('openOriginal(current())');const {id,ticket}=s.sent.findLast(m=>m.kind==='open').job;s.press();
 s.window.letter({kind:'handoff',id,ticket,error:'Its folder can’t be reached.'});assert.match(s.els.message.textContent,/can’t be reached/u);
});
const shows=s=>s.sent.filter(m=>m.kind==='space'&&m.action.op==='show').map(m=>m.action.ticket);
test('a search opens nothing by itself; a click does, and the next search leaves that file where it is',()=>{
 const s=scene(),wait=later(s);s.window.letter(homeSpace());
 const search=(q,rows)=>{s.ask(q);s.answer(rows);wait(400)};
 search('hafen',[paperRow(s,'B.pdf'),paperRow(s,'C.pdf'),paperRow(s,'E.pdf')]);
 assert.deepEqual([shows(s),s.run('Space.status().passing')],[[],null]);
 assert.equal(s.run('list').mounted.get(0).attrs['aria-selected'],'true','the first is chosen for the keyboard');
 const row=s.run('list.rows[1]');s.run('inspect(list.rows[1])');assert.deepEqual(shows(s),[row.ticket]);
 s.window.letter({kind:'space',id:s.sent.findLast(m=>m.kind==='space'&&m.action.op==='show').action.id,file:{...keptFile(row.file.identity),handle:'s:C',name:'C.pdf',space:null,spot:null}});
 assert.equal(s.run('list').mounted.get(1).attrs['aria-description'],'Open now','a screen reader hears it on its row');
 search('kran',[paperRow(s,'D.pdf')]);search('nichts',[]);
 assert.deepEqual([shows(s).length,s.run('Space.status().passing')],[1,row.file.identity]);
});
test('a filter that hides everything is named, with one button that takes it off and searches again',()=>{
 const s=scene();let now={title:'Nothing found in Presentations',out:'Search all types'},off=0;const d=s.run('deskClues');d.narrowed=()=>now;d.widen=()=>{off++;now=null;s.run('ask(false,0)')};
 const page=()=>s.els.results.querySelector('.none'),said=()=>page().all().filter(n=>['h1','p','button'].includes(n.name)).map(n=>n.textContent);
 s.ask('miete');s.answer([],{name_matches:0});assert.deepEqual(said(),['Nothing found in Presentations','Search all types']);
 const before=s.sent.filter(m=>m.kind==='search').length;page().querySelector('button').click();assert.equal(off,1);
 s.answer([],{name_matches:0});assert.match(said()[0],/^Nothing found$/);assert.ok(!said().includes('Settings'),'no way to somewhere that doesn’t help');
 now={title:'Nothing found with this filter',out:'Search without the filter'};s.window.letter({...s.status,pending:true});s.ask('miete 2');s.answer([]);
 assert.equal(said()[0],'Nothing found with this filter');assert.match(said()[1],/^Some folders haven’t been checked yet/,'what was not read yet is still said');
 now={title:'Nothing found with this filter',out:'Search without the filter',why:'It goes by the day.'};s.ask('miete 3');s.answer([]);assert.match(said()[1],/^It goes by the day\. Some folders/,'why this filter can hide a file comes first');
 // Where only pictures are searched and none is found, the page names the download that finds them by what they show.
 {
  const s=scene(),kind=s.run('deskClues');let c={kind:'pictures'};kind.narrowed=()=>({title:'Nothing found in Pictures',out:'Search all types'});kind.applied=()=>c;
  const ask=()=>{s.ask('dog on a beach '+s.sent.length);s.answer([],{content:{mode:'words',not_covered:{exact:true,'cut chars':2,recognition:{waiting:0,failed:4}}},names_searched:true,name_matches:0})};
  const box=()=>s.els.results.querySelector('.none'),text=()=>box().querySelector('.picturesEmpty'),get=()=>box().querySelectorAll('button').find(b=>b.textContent==='Find what photos show…'),models=state=>s.window.letter({kind:'models',items:[{name:'embeddinggemma-2',purpose:'x',size:316e6,state}]});
  ask();assert.equal(text().hidden,true,'not before it is known');assert.equal(get().hidden,true);assert.equal(s.sent.filter(m=>m.kind==='models').length,1);
  models('not asked');assert.equal(text().hidden,false);assert.equal(text().textContent,'Photos can also be found by what they show. It needs a download of 316 MB.');assert.equal(get().hidden,false);
  assert.match(box().textContent,/4 pages couldn’t be read/);assert.doesNotMatch(box().textContent,/Only part of/,'which no picture is');
  get().click();assert.equal(s.run('scanOffer.pick'),'embeddinggemma-2');assert.equal(s.sent.some(m=>m.kind==='fetchModel'),false,'asked first');s.run('closePanel()');
  models('usable');ask();assert.equal(text().hidden,true,'nothing is said once it is here');
  models('not asked');c={kind:'pdf'};ask();assert.equal(text(),null);
 }
});
test('a search without a result says that some files were read only in part',()=>{
 const s=scene(),said=(more,ask={})=>{s.ask('aquobex '+s.sent.length);s.answer([],{content:{mode:'words',not_covered:{exact:true,folders_incomplete:0,folders_not_seen:0,...more}},names_searched:true,name_matches:0,...ask});return s.els.results.querySelector('.none').querySelector('p').textContent};
 assert.match(said({'cut chars':1}),/[.] Only part of 1 file was read, the rest is not found[.]$/);
 assert.match(said({'cut chars':2,'cut file-bytes':1,waiting:4,'no-text':7}),/Only part of 3 files was read/,'whatever the limit was, and nothing else is one');
 assert.match(said({'cut chars':1,recognition:{waiting:0,failed:4}}),/^4 pages couldn’t be read.* Only part of 1 file was read/);
 assert.doesNotMatch(said({}),/part of/);assert.doesNotMatch(said({'cut chars':1,exact:false}),/part of/,'not of an index that can’t say');
 s.run("setRoute('names')");assert.doesNotMatch(said({'cut chars':1}),/part of/,'names were searched whole');
});
test('which files were read only in part is said where a search ends without what was looked for, and asked for only then',()=>{
 const s=scene(),kind=s.run('deskClues');let clues={};kind.applied=()=>clues;
 const covers={exact:true,folders_incomplete:0,folders_not_seen:0,'cut chars':3},content={mode:'words',not_covered:covers};
 const asked=()=>s.sent.filter(m=>m.kind==='partly').map(m=>m.ask),end=()=>{const p=s.run('partlyEnd');return p.hidden?'':p.textContent};
 const above=()=>s.els.searchedInstead.hidden?'':s.els.searchedInstead.textContent,none=()=>s.els.results.querySelector('.none').querySelector('p').textContent;
 const tell=(told,id=asked().at(-1).id)=>s.window.letter({kind:'partly',id,...told}),mail=(name,since)=>({name,since});
 const rows=(n,more={})=>Array.from({length:n},(_,i)=>({...paper(s,'N'+i),...more}));
 // More rows wait: not the end, and nothing is asked. All of them stand there: said, first how many, then which.
 s.ask('miete');s.answer(rows(12),{content});assert.deepEqual([end(),asked().length],['',0]);
 s.run('moreRows').click();assert.equal(end(),'Only part of 3 files was read, the rest is not found.');assert.equal(asked().length,1);
 s.run('globalThis.grown=0;{const l=Layout.later;Layout.later=()=>{grown++;l()}}');
 tell({mails:[mail('Archive.mbox','2023-10-01')],others:2,alone:null});
 assert.equal(end(),'Only mails from 1 October 2023 on were read in “Archive.mbox”. Only part of 2 other files was read.');
 assert.equal(s.run('grown'),1,'and the panel makes room for a second line');
 // Known by now for every search of this index, and said once: above, where a word is in no file.
 s.ask('miete zebra');s.answer(rows(2),{content,nowhere:['zebra']});
 assert.equal(above(),'No file read here has “zebra”. Only mails from 1 October 2023 on were read in “Archive.mbox”. Only part of 2 other files was read.');
 assert.equal(end(),'');assert.equal(asked().length,1);
 // Not while meaning is still to come.
 s.ask('miete 2');s.answer(rows(2),{content,follows:true});assert.equal(end(),'');s.run('list.settled=list.id;explain()');assert.match(end(),/^Only mails from/);
 // Another filter asks again; an answer to the one before is not taken, and a refused one leaves the number.
 clues={kind:'documents'};s.ask('miete 3');s.answer(rows(2),{content});assert.equal(asked().length,2);assert.equal(JSON.stringify(asked()[1].clues),'{"kind":"documents"}');
 assert.equal(end(),'','the number is of all folders, not of this filter');
 tell({mails:[mail('Old.mbox','2020-01-01')],others:0,alone:null},asked()[0].id);tell({error:'x'});assert.match(end(),/^Only part of 3 files/);
 tell({mails:[],others:1,alone:'server.log'});assert.equal(end(),'Only part of “server.log” was read.');
 tell({mails:[mail('Office.pst',null)],others:0,alone:null});assert.equal(end(),'Only the newest mails were read in “Office.pst”.','Outlook’s own file, whose days can’t be told');
 clues={kind:'pdf'};s.ask('miete 4');s.answer(rows(2),{content});tell({mails:[],others:0,alone:null});assert.equal(end(),'','what the filter leaves aside is not missed');
 clues={space:1};s.ask('miete 5');s.answer(rows(1),{content});s.ask('miete 6');s.answer(rows(1),{content});assert.equal(asked().length,5,'a Space can hold others by now');
 // The page without results learns it in place.
 clues={};s.ask('aquobex');s.answer([],{content,names_searched:true,name_matches:0});assert.match(none(),/[.] Only part of 3 files was read, the rest is not found[.]$/);
 const button=s.els.results.querySelector('.none').querySelector('button');s.run('grown=0');tell({mails:[mail('Archive.mbox','2023-10-01')],others:0,alone:null});assert.equal(s.run('grown'),1,'and the button stays in sight');
 assert.match(none(),/[.] Only mails from 1 October 2023 on were read in “Archive[.]mbox”[.]$/);assert.equal(s.els.results.querySelector('.none').querySelector('button'),button,'nothing else is drawn anew');
 clues={start:'2020-01-01',end:'2020-12-31'};s.ask('aquobex 2');s.answer([],{content,names_searched:true,name_matches:0});assert.doesNotMatch(none(),/Only/,'not known yet');
 tell({mails:[mail('Archive.mbox','2023-10-01')],others:0,alone:null});assert.match(none(),/Only mails from 1 October 2023 on/);
 // A place kept free for the sentence takes the button no air.
 assert.match(fs.readFileSync(path.join(__dirname,'../look/results.css'),'utf8'),/[.]none h1[+][.]bar,[.]none h1[+]p\[hidden\][+][.]bar[{]margin-top/);
 // Nothing was cut: nothing is said or asked.
 const before=asked().length;s.ask('miete 7');s.answer(rows(2),{content:{mode:'words',not_covered:{...covers,'cut chars':0}}});assert.deepEqual([end(),asked().length],['',before]);
});
test('an image that can’t be shown stands in the line with its name and why',()=>{
 const s=scene();s.ask('hafen');s.answer([...Array.from('PPP',(c,i)=>photo(s,'Hafen'+i)),paper(s,'T')]);
 const tell=(i,error,lost=null)=>s.window.letter({kind:'preview',id:s.run('pages.id'),ticket:s.run('list.rows['+i+'].ticket'),page:1,small:'tile',error,lost,why:null}),face=i=>s.run('list').mounted.get(i).querySelector('.face');
 tell(0,'No preview is available for this page.','broken');tell(1,'This document is too large to preview here.','large');tell(2,'This file was not read yet. Check your folders first.');
 assert.deepEqual([0,1,2].map(i=>face(i).kids.map(n=>n.textContent)),[['Hafen0.jpg','Could not be read'],['Hafen1.jpg','Too large to show here'],['JPG']],'only of the file itself is anything said');
 s.run('redrawRows();draw()');assert.equal(face(0).kids.at(-1).textContent,'Could not be read','also when its place is drawn again');
 // Known for good: none of these is asked for again.
 s.ask('hafen 1');s.answer(Array.from('PPPP',(c,i)=>photo(s,'Hafen'+i)));tell(0,'This video has only sound, no picture.','sound');tell(1,'JustSearch can’t show this video on this computer.','program');
 assert.deepEqual([0,1].map(i=>face(i).kids.at(-1).textContent),['Only sound, no picture','Can’t be shown here']);
});
test('pictures are asked for as soon as the results stand, but not between two letters or while the list moves',()=>{
 const s=scene();s.run('globalThis.waits=[];globalThis.setTimeout=(f,ms)=>waits.push([f,ms]);globalThis.clearTimeout=i=>{if(i)waits[i-1]=null}');
 const go=ms=>{for(let t=0;t<ms;t+=10){s.clock.now+=10;s.run('waits').forEach((w,i)=>{if(w&&(w[1]-=10)<=0){s.run('waits')[i]=null;w[0]()}})}};
 const asked=()=>s.sent.filter(m=>m.kind==='preview'&&m.jobs.length).map(m=>m.jobs.length),hits=n=>s.answer(Array.from('P'.repeat(n),(c,i)=>photo(s,'Hafen'+i)));
 const type=q=>{s.run('input').value=q;s.run('ask()')};
 type('ha');go(120);hits(4);go(70);type('hafen');go(120);hits(4);assert.deepEqual(asked(),[],'nothing for a word that is gone');
 go(70);assert.deepEqual(asked(),[]);go(20);assert.deepEqual(asked(),[4]);
 // An answer long after the last letter; one that adds to it soon after does not begin the wait again.
 type('elbe');go(400);hits(4);go(10);assert.deepEqual(asked(),[4,4],'at once');
 go(40);s.run('list.rows.push({...list.rows[0],ticket:"n",file:{...list.rows[0].file,identity:"n",version:"n"}});list.tiles=5');for(let i=0;i<7;i++){s.run('draw()');go(10)}
 assert.deepEqual(asked(),[4,4,5]);
 go(300);s.run('pages.signature=""');for(let i=0;i<30;i++){for(const f of s.els.results.handlers.scroll)f({});s.run('draw()');go(10)}
 assert.deepEqual(asked(),[4,4,5],'not for what only goes by');go(110);assert.deepEqual(asked(),[4,4,5,5]);
});
test('a small picture that failed for a passing reason is asked for again once the others have come, each time later',()=>{
 const s=scene();s.run('globalThis.waits=[];globalThis.setTimeout=(f,ms)=>waits.push([f,ms]);globalThis.clearTimeout=i=>{if(i)waits[i-1]=null}');
 const passes=s=>ms=>{for(let t=0;t<ms;t+=50){s.clock.now+=50;s.run('waits').forEach((w,i)=>{if(w&&(w[1]-=50)<=0){s.run('waits')[i]=null;w[0]()}})}},go=passes(s);
 s.ask('hafen');s.answer(Array.from('PPPP',(c,i)=>photo(s,'Hafen'+i)));go(200);
 const asked=()=>s.sent.filter(m=>m.kind==='preview').at(-1),all=asked().jobs.map(j=>j.ticket);assert.equal(all.length,4);
 const tell=(i,more)=>s.window.letter({kind:'preview',id:s.run('pages.id'),ticket:all[i],page:1,small:'tile',why:null,...more});
 const others=()=>{tell(0,{error:'x',lost:'broken'});for(const i of [2,3])tell(i,{image:{png:'AA==',width:3,height:2}})};
 tell(1,{error:'x',lost:null,why:'the reader did not start'});const before=s.sent.length;
 go(2000);assert.equal(s.sent.length,before,'asking would begin the others anew');others();
 go(700);assert.equal(s.sent.length,before);go(500);assert.equal(s.sent.length,before+1);assert.ok(asked().jobs.some(j=>j.ticket===all[1]));
 tell(1,{error:'x',lost:null});others();const n=s.sent.length;go(1700);assert.equal(s.sent.length,n,'later than before');go(2500);assert.equal(s.sent.length,n+1);
 tell(1,{image:{png:'AA==',width:3,height:2}});const done=s.sent.length;go(60000);go(200);assert.equal(s.sent.length,done);assert.ok(s.run('list').mounted.get(1).querySelector('img'));
 // One that fails each time is left alone in a list at rest, and asked for again once the list is drawn later on.
 {
  const s=scene();s.run('globalThis.waits=[];globalThis.setTimeout=(f,ms)=>waits.push([f,ms]);globalThis.clearTimeout=i=>{if(i)waits[i-1]=null}');
  const go=passes(s);s.ask('hafen');s.answer([photo(s,'Hafen')]);go(200);
  const times=()=>s.sent.filter(m=>m.kind==='preview'&&m.jobs.length).length,rest=minutes=>{for(let i=0;i<minutes*12;i++){go(5000);if(times()>told){told=times();fail()}}};
  const job=s.sent.findLast(m=>m.kind==='preview').jobs[0],fail=()=>s.window.letter({kind:'preview',id:s.run('pages.id'),...job,error:'x',lost:null});
  let told=times();fail();rest(10);const most=times();assert.ok(most>=5&&most<=7,'tried a few times: '+most);
  rest(10);assert.equal(times(),most,'nothing happens');s.run('draw()');go(200);assert.equal(times(),most+1);
 }
});
test('undo in the search field goes back through what stood there, also what the program wrote, and forward again',()=>{
 const s=scene(),input=s.run('input'),write=(...all)=>{for(const v of all){input.value=v;s.run('ask()');s.clock.now+=100}},turn=redo=>{s.run('turnField')(redo);return input.value};
 write('h','ha','hafen');s.clock.now+=2000;write('hafen r','hafen rechnung','hafen');s.key('Escape');assert.equal(input.value,'');write('elbe');
 assert.deepEqual([1,2,3,4,5,6].map(()=>turn(false)),['','hafen','hafen rechnung','hafen','','']);assert.equal(s.run('list.question'),'');
 assert.deepEqual([turn(true),turn(true)],['hafen','hafen rechnung']);assert.equal(s.run('list.question'),'hafen rechnung');
 write('mole');assert.equal(turn(true),'mole','what came after is gone once something new is written');assert.equal(turn(false),'hafen rechnung');
});
test('a name wider than was counted gives up more of its middle, never its end',()=>{
 const s=scene(),name='WWWWMMMM'.repeat(12)+'-Januar.txt';s.ask('hafen');s.answer([s.row('/h/'+name)]);
 const t=s.run('list').mounted.get(0).querySelector('.topic');Object.defineProperties(t,{isConnected:{value:true},clientHeight:{get:()=>48},scrollHeight:{get:()=>t.textContent.length>40?72:48}});
 const node=s.run('list').mounted.get(0),end=s.run('shortName')(name,40).split(' … ')[1];node.isConnected=true;s.run('globalThis.getComputedStyle=()=>({lineHeight:"23px"});settleRows([list.mounted.get(0)])');
 assert.ok(t.textContent.length<=40);assert.match(t.textContent,/^WWWW/);assert.equal(t.textContent.split(' … ')[1],end);
 assert.match(text('look/results.css'),/\.apart\{[^}]*flex:0 99999 auto;min-width:5em/,'what stands beside the name is cut before the name is');
});
test('an image in the line is dragged onto the Space like a row, and a drag is not also a click',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'PPPTTT'));openSpace(s);
 const drag=(i,id)=>{
   const n=s.run('list').mounted.get(i);assert.ok(n.classList.contains(i<3?'tile':'row'));
   for(const f of n.handlers.pointerdown)f({button:0,pointerType:'mouse',pointerId:id,clientX:5,clientY:5,target:n,preventDefault(){}});
   for(const f of s.window.on.pointermove)f({pointerId:id,buttons:1,clientX:900,clientY:300});
   for(const f of s.window.on.pointerup)f({pointerId:id,button:0,clientX:900,clientY:300});
   const was=s.run('list.index');let over=false;for(const f of [...s.window.on.click||[],...n.handlers.click])if(!over)f({target:n,preventDefault(){},stopPropagation(){over=true}});s.window.on.click=[];return was===s.run('list.index');
 };
 assert.ok(drag(1,7),'the image dropped is not also chosen');
 assert.deepEqual(keeps(s),[s.run('list.rows[1].ticket')]);
 drag(4,8);assert.deepEqual(keeps(s),[s.run('list.rows[1].ticket'),s.run('list.rows[4].ticket')]);
});
test('a refresh nobody typed waits while a result is dragged to the Space, the drop holds, then the refresh runs; a typed search still ends the drag',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'PPPTTT'));openSpace(s);
 const ticket=s.run('list.rows[4].ticket'),id=()=>s.run('list.id');
 const drop=pressTile(s,4,7);const before=id();
 s.run('ask(true)');
 assert.equal(id(),before,'no refresh under the hand');assert.ok(s.run('Surface.holding()'));
 drop();
 assert.deepEqual(keeps(s),[ticket],'the drop holds');
 assert.notEqual(id(),before,'the refresh ran after the drop');
 s.answer(mixed(s,'PPPTTT'));
 const drop2=pressTile(s,5,8);s.ask('hamburg harbour');
 assert.equal(s.run('Surface.holding()'),false,'a typed search ends the drag');
 const was=keeps(s).length;drop2();assert.equal(keeps(s).length,was,'and nothing is dropped');
 s.answer(mixed(s,'PPPTTT'));const after=id();
 for(const f of s.window.on.pointerup)f({pointerId:9,button:0,clientX:1,clientY:1});
 assert.equal(id(),after,'the refresh that waited was dropped with the drag');
});
test('a result let go over the bar or an open file is not kept, nor one the hand hardly moved',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'PPPTTT'));openSpace(s);
 const let_go=(x,y)=>{const n=s.run('list').mounted.get(4),e={button:0,buttons:1,pointerType:'mouse',pointerId:3,target:n,preventDefault(){}};
  for(const f of n.handlers.pointerdown)f({...e,clientX:5,clientY:300});for(const f of s.window.on.pointermove)f({...e,clientX:x,clientY:y});for(const f of s.window.on.pointerup)f({...e,clientX:x,clientY:y});return keeps(s).length};
 assert.equal(let_go(300,30),0,'over the bar');assert.equal(let_go(45,310),0,'40 pixels on');assert.equal(let_go(300,300),1);
});
test('who asks for the newer results types on in the search',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'TTTT'));
 s.run("globalThis.took=0;input.focus=()=>{took++}");s.els.incoming.onclick();assert.equal(s.run('took'),1);
});
test('a click on a row takes the keyboard from a button on the right',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'TTTT'));
 s.run("globalThis.took=0;document.activeElement=null;input.focus=()=>{took++}");
 const row=s.run('list').mounted.get(1);
 for(const f of row.handlers.pointerdown)f({button:0,pointerType:'mouse',pointerId:3,clientX:5,clientY:5,target:row,preventDefault(){}});
 assert.equal(s.run('took'),1);
});
test('a row says that there are copies, which file in an archive was found, and marks the found words in every name',()=>{
 const s=scene(),marks=n=>n.all().filter(k=>k.name==='mark').map(k=>k.textContent),note=i=>s.run('list').mounted.get(i).querySelector('.note').textContent;
 let n=0;const zip=(text,name)=>s.row('/h/Backup '+(++n)+'.zip',{kind:'zip',lines:[{line:4,text,sourceJump:'j',matchedByte:0}],sources:[{jump:'j',line:4,members:[{name,entry:3}]}]});
 s.ask('hafen');s.answer([s.row('/h/Hafen.pdf',{found_by:'words',lines:[{line:1,text:'Am Hafen ist es laut',matchedByte:3}],copies:[{file:{identity:'c'}},{file:{identity:'d'}}]}),s.row('/h/Hafen 2.pdf',{found_by:'meaning'}),
  zip('Hafen um neun Uhr','logs/run.log'),zip('hafen(x){return x*2};f=(a)=>{b(a)}','web/app.js'),zip('Nichts sonst','hafen/plan.txt')]);
 const rows=s.rows();
 assert.deepEqual([note(0),note(1)],['3 copies','']);assert.deepEqual([marks(rows[0].name),marks(rows[1].name)],[['Hafen'],['Hafen']]);
 assert.deepEqual(rows.slice(2).map(r=>r.aside),['run.log','app.js','hafen/plan.txt']);assert.deepEqual(rows.slice(2,4).map(r=>r.lead),['Hafen um neun Uhr','']);
 // The list alone decides how large its pictures are, not the room an open file leaves.
 const css=text('look/results.css').replace(/\/\*[\s\S]*?\*\//g,'');for(const [,sel] of css.matchAll(/([^{}]*\.tight[^{}]*)\{/g))for(const one of sel.split(','))assert.match(one.trim(),/^#results\.tight /);
});
test('every copy is shown for one question: new words end it, the same question asked again does not',()=>{
 const s=scene(),type=q=>{s.input.value=q;for(const f of s.input.handlers.input)f({isComposing:false})},route=()=>s.run('list.route');
 s.ask('miete');s.answer(mixed(s,'TTT'),{locations:9});s.run("setRoute('locations')");s.answer(mixed(s,'TTTT'));assert.equal(route(),'locations');
 s.run('ask(true)');assert.equal(route(),'locations','newer files are the same question');
 type('miete 2025');assert.equal(route(),'files');assert.equal(s.els.filter.hidden,true);
 s.run("setRoute('locations')");s.els.clear.onclick();assert.equal(route(),'files');
 s.run("setRoute('names')");type('miete');assert.equal(route(),'names','a way of searching stays');
 // A step back brings the list back as it was.
 s.run("setRoute('files')");s.answer(mixed(s,'TT'));s.run("Layout.restore({question:'miete 24',route:'locations',clues:deskClues.applied(),open:true})");assert.equal(route(),'locations');
});
test('a picture found by its name stands there at once when newer results come, until its file has changed',()=>{
 const s=scene(),photoOf=(ticket,changed='2025-01-01T00:00:00Z')=>{const r=photo(s,'P');r.file.identity='same';r.file.version=null;return Object.assign(r,{ticket,changed})};
 s.ask('hafen');s.answer(['a','b','c'].map((t,i)=>{const r=photoOf(t);r.file.identity+=i;return r}));
 s.run("showSmall({ticket:'a',small:'tile',image:{png:'',width:4,height:3}})");
 const face=()=>s.run('list').mounted.get(0).querySelector('.face').classList;assert.ok(face().contains('shot'));
 const again=(ticket,day)=>{s.run('ask(true)');s.answer([ticket,'x','y'].map((t,i)=>{const r=photoOf(t,day);r.file.identity+=i;return r}));return face().contains('shot')};
 assert.equal(again('d'),true);assert.equal(again('e','2025-02-02T00:00:00Z'),false);
});
test('the image that stands for all beyond keeps its name when more results arrive',()=>{
 const s=scene();s.ask('hamburg');s.answer(mixed(s,'TPPPPPPPTTTT'),{more:true,next:12,total:14});
 const said=()=>s.run('list').mounted.get(5).attrs['aria-label'];assert.match(said(),/^Show all \d images$/);
 s.answer([paper(s,'T12'),paper(s,'T13')],{from:12,next:14,total:14});assert.match(said(),/^Show all \d images$/);
});
test('from the buttons of a row an arrow goes on to the next one, and back to where Enter means the row',()=>{
 const s=scene();s.window.letter(homeSpace());s.ask('hamburg');s.answer(mixed(s,'TTTTT'));
 const tools=s.run('rowTools');tools.contains=n=>tools.children.includes(n);let back=0;s.input.focus=()=>{back++};
 const at=()=>s.run('list.index'),pin=()=>tools.children.at(-1);
 for(const on of [pin,()=>tools.children[0]]){const i=at();back=0;s.key('ArrowDown',{target:on()});assert.equal(at(),i+1);assert.equal(back,1)}
 // The buttons may stand on a row that is only pointed at.
 s.run('peekAt(3)');s.key('ArrowDown',{target:pin()});assert.equal(at(),4);
 s.run('Opened.open(2)');s.key('Enter',{target:pin()});assert.equal(at(),4,'Enter is the button’s own');
 s.key('ArrowUp',{target:pin()});assert.equal(at(),3);s.key('ArrowDown',{target:s.run('document').body});assert.equal(at(),3,'nowhere else');
});
test('while a file is held, a press on a row or Enter compares with it; the held one itself opens as ever',()=>{
 const s=scene();s.window.letter(homeSpace());s.ask('hamburg');s.answer(mixed(s,'TTTT'));s.run("globalThis.got=[];inspect=(row,compare=false)=>got.push([row.file.name,compare])");
 const press=i=>s.run('list').mounted.get(i).click(),got=()=>JSON.parse(s.run('JSON.stringify(got.splice(0))'));
 press(1);assert.deepEqual(got(),[]);s.run('Opened.close()');s.run('hold(list.rows[0])');s.window.letter({kind:'held',ticket:s.run('list.rows[0].ticket')});
 press(2);assert.deepEqual(got(),[['T2.txt',true]]);s.run('select(3)');s.key('Enter');assert.deepEqual(got(),[['T3.txt',true]]);
 press(0);assert.deepEqual(got(),[]);
});
test('a file kept by its pin is seen going to its card, once the Space has it',()=>{
 const s=scene();s.window.letter(homeSpace());s.ask('hamburg');s.answer(mixed(s,'TTT'));
 s.run("globalThis.went=[];Travel.look=()=>({});Travel.go=(id,way)=>{went.push([id,way.from.h,way.to().x,way.into]);way.done({})};Travel.end=()=>{};Surface.seen=h=>h&&{x:40,y:50,w:90,h:60};Surface.twin=()=>null");
 const row=s.run('current()'),went=()=>JSON.parse(s.run('JSON.stringify(went.splice(0))')),kept=homeSpace([keptFile(row.file.identity)]);
 s.tools().querySelectorAll('button').at(-1).click();assert.deepEqual(went(),[],'nothing goes before it is kept');
 s.window.letter(kept);assert.deepEqual(went(),[[row.file.identity,60,40,false]]);
 s.window.letter(kept);assert.deepEqual(went(),[],'once');
});
test('choosing a row or pointing at one moves no text',()=>{
 const css=text('look/results.css').replace(/\/\*[\s\S]*?\*\//g,'');
 // What a rule for the chosen or pointed row may change: colours and what lies over the row, nothing that has a size.
 const still=/^(background(-color|-image)?|color|opacity|outline(-offset|-color)?|box-shadow|display:flex|--[a-z]+)$/;
 let seen=0;
 for(const [,sel,body] of css.matchAll(/([^{}]*)\{([^{}]*)\}/g)){
  if(!sel.split(',').some(x=>/\.(row|tile)\b[^,]*(\[aria-selected|:hover|\.tooled|:focus)/.test(x)&&!/\.pinned|\.beyond/.test(x)))continue;
  seen++;for(const d of body.split(';').filter(x=>x.trim()))assert.match(d.split(':')[0].trim(),still,sel.trim()+' changes '+d);
 }
 assert.ok(seen>1);
 const s=scene();s.els.results.clientWidth=620;s.ask('hafen');s.answer(mixed(s,'TTT'));
 const says=()=>s.els.results.querySelectorAll('.words').map(n=>n.textContent+n.className),was=says();
 s.key('ArrowDown');s.key('ArrowDown');assert.deepEqual(says(),was);
});
test('the folder of a result can be reached without its row saying it',()=>{
 const s=scene();s.window.letter(homeSpace());const body=s.run('document').body=new Node('div');s.run('document').removeEventListener=()=>{};s.window.removeEventListener=()=>{};
 s.ask('lease');s.answer([s.row('/h/Flat/Contracts/Lease.pdf',{kind:'pdf'})]);const [r]=s.rows();
 assert.equal(r.aside,null);assert.equal(r.tip,'/h/Flat/Contracts/Lease.pdf','on pointing at the name');assert.ok(r.said.includes('/h/Flat/Contracts/Lease.pdf'),'heard with the row');
 s.key('F10',{shiftKey:true});const menu=body.querySelector('.rowMenu'),place=menu.querySelector('.menuPlace');
 assert.equal(place?.textContent,'/h/Flat/Contracts','in its menu');assert.equal(menu.attrs['aria-describedby'],place.id,'and heard there');
 assert.ok(menu.querySelectorAll('button').some(b=>b.attrs['aria-label']==='Show folder'));
});
test('the dotted lines of a table of contents are left out of a row, and the found words stay marked',()=>{
 const s=scene();s.ask('security deposits');
 s.answer([s.row('/h/p527.pdf',{kind:'pdf',lines:[{line:9,text:'Chapter 2 . . . . . . . . . . . 7 Security deposits ........................ 4',matchedByte:36}]}),
  s.row('/h/Notes.txt',{lines:[{line:1,text:'Security deposits... see below',matchedByte:0}]})]);
 assert.deepEqual(s.rows().map(r=>r.lead),['Chapter 2 … 7 Security deposits … 4','Security deposits... see below']);
 assert.deepEqual(s.els.results.querySelectorAll('.lead').map(n=>n.querySelectorAll('mark').map(m=>m.textContent)),[['Security','deposits'],['Security','deposits']]);
});

test('the pin of a mailbox’s row means the mail it was found by, whose card says who wrote it and when',()=>{
 const s=scene(),mail={number:3,print:'p3',subject:'Rent 2.2024',from:'Anna Beispiel <a@example.org>',date:'2024-02-01'};
 const row=(n,print='p'+n)=>{const one=s.row(`/h/Mail/Inbox`,{kind:'mbox',lines:[{line:n*10,text:'Hafen',sourceJump:'j',matchedByte:0}],sources:[{jump:'j',line:n*10,mail:{...mail,number:n,print}}]});one.file.identity='box';return one};
 const kept=box=>keptFile(box+'#p3',{name:mail.subject,type:'mbox',mail:{...mail,line:30}});
 s.window.letter(homeSpace());s.ask('hafen');s.answer([row(3)]);assert.equal(s.run('isKept(current())'),false);
 s.window.letter(homeSpace([kept(s.run('current().file.identity'))]));
 assert.equal(s.run('isKept(current())'),true);assert.deepEqual(JSON.parse(JSON.stringify(s.run('Layout.wish(current()).mail'))),{print:'p3'});
 // A mail before it went out: an older list still gives its number to the next one.
 s.ask('hafen a');s.answer([row(3,'p4')]);assert.equal(s.run('isKept(current())'),false,'another mail of the same mailbox, at its old place, is another one');s.run('keepRow(current())');
 const asked=s.sent.filter(m=>m.kind==='space').at(-1).action;assert.deepEqual([asked.op,asked.mail.print],['show','p4'],'kept, and nothing taken out');
 s.ask('hafen b');s.answer([row(2,'p3')]);assert.equal(s.run('isKept(current())'),true,'and it is itself wherever it stands');
 const said=s.run('Cards.make')(s.window.Space.file('s:1'));s.run('Cards').fill(said,{name:mail.subject,more:''});
 assert.match(said.name.textContent,/^Rent 2\.2024Anna Beispiel, .*2024$/u);assert.match(said.name.attrs['aria-label'],/Anna Beispiel/u);
 assert.equal(said.node.querySelector('.cardSays'),null,'a mail without words says no folder instead');
});
test('a word no file has is named, what has little to do with the question waits behind its own button, and what is not read is said',()=>{
 const s=scene(),line=()=>s.els.searchedInstead.hidden?'':s.els.searchedInstead.textContent,more=()=>s.run('moreRows'),shown=()=>s.run('shownRows()');
 const rows=(near,less)=>[...Array.from({length:near},(_,i)=>paper(s,'N'+i)),...Array.from({length:less},(_,i)=>({...paper(s,'L'+i),less:true}))];
 const none={mode:'both',not_covered:{exact:true,waiting:160,recognition:{waiting:0,failed:0}}};
 s.ask('miete zebrafinch');s.answer(rows(3,20),{nowhere:['zebrafinch'],less:20,content:none});
 assert.equal(line(),'No file read here has “zebrafinch”. 160 files aren’t read yet');assert.deepEqual(s.els.searchedInstead.querySelectorAll('button').map(b=>b.textContent),['160 files aren’t read yet'],'what is not read opens what can be done about it');
 assert.equal(shown(),3);assert.equal(more().textContent,'Show 20 less related');assert.equal(more().attrs['aria-label'],'Show 20 less related results');
 more().click();assert.equal(shown(),23);assert.equal(more().hidden,true);
 // First all that have to do with it, then the rest.
 s.ask('miete');s.answer(rows(12,9),{less:9,content:none});
 assert.equal(line(),'','every word is there, and the first ones fit');assert.equal(shown(),8);assert.equal(more().textContent,'Show more 4');
 more().click();assert.equal(shown(),12);assert.equal(more().textContent,'Show 9 less related');more().click();assert.equal(shown(),21);
 // The arrow goes on the same way.
 s.ask('miete 2');s.answer(rows(2,3),{less:3});for(let i=0;i<2;i++)s.key('ArrowDown');assert.equal(s.run('list.index'),2);assert.equal(shown(),5);
 // Nothing fits: the closest stand there at once, and that they are no more.
 s.ask('qqzzxy');s.answer(rows(0,20),{nowhere:['qqzzxy'],less:20});
 assert.equal(line(),'No file read here has “qqzzxy”. These are the closest.');assert.equal(shown(),8);assert.equal(more().textContent,'Show 12 less related');
 s.ask('so annoyed');s.answer(rows(0,2),{less:2});assert.equal(line(),'Nothing really fits. These are the closest.');
 s.ask('a b c');s.answer(rows(1,0),{nowhere:['aa','bb','cc']});assert.equal(line(),'No file read here has “aa”, “bb” or “cc”.');
 // Said once the search by meaning has answered too, and the page without results says it itself.
 s.ask('later');s.answer(rows(1,0),{nowhere:['later'],follows:true});s.run('list.settled=list.id;explain()');assert.match(line(),/“later”/);
 s.ask('gone');s.answer([],{nowhere:['gone']});assert.equal(line(),'');
});
test('in a list by days too the first result that fits is chosen, and the newest that hardly fits comes last',()=>{
 for(const images of [0,3]){
  const s=scene();s.ask('miete');
  s.answer([{...paper(s,'L1'),less:true},paper(s,'N1'),{...paper(s,'L2'),less:true},...Array.from({length:images},(_,i)=>photo(s,'P'+i)),paper(s,'N2')],{less:2});
  assert.equal(s.run('list.tiles'),images);
  if(!images)assert.equal(s.run('list.rows[list.index].file.name.split(".")[0]'),'N1');
  assert.equal(s.run('list.rows.slice(list.tiles).map(r=>r.file.name.split(".")[0]).join()'),'N1,N2,L1,L2');
 }
});
test('images with little to do with the question are no part of the line on top',()=>{
 const s=scene();s.ask('miete');s.answer([paper(s,'T'),...['A','B','C'].map(n=>photo(s,n)),{...photo(s,'D'),less:true}],{less:1});
 assert.equal(s.run('list.tiles'),3);
});
test('where an image folds away what hardly fits, no folded row stays chosen, and none folds under a hand',()=>{
 const poor=s=>['L1','L2','L3'].map(n=>({...paper(s,n),less:true})),at=s=>s.run('[list.index,shownRows(),list.tiles,[...list.mounted.keys()].join()]');
 const said=v=>JSON.parse(JSON.stringify(v));
 // The image comes a moment later, or with the answer.
 let s=scene();s.ask('temple');s.answer(poor(s),{less:3});assert.deepEqual(said(at(s)),[0,3,0,'0,1,2']);
 looks(s,[alike(s,'P')]);assert.deepEqual(said(at(s)),[0,1,1,'0']);assert.equal(s.run('moreRows').textContent,'Show 3 less related');
 s=scene();s.ask('temple');s.answer(poor(s),{less:3,alike:[alike(s,'P')]});assert.deepEqual(said(at(s)),[0,1,1,'0']);
 // Nothing by words at first, then all that is known by meaning, asked again in place.
 s=scene();s.ask('temple');s.answer([]);assert.equal(s.run('list.all'),false);
 // Somebody went down to the second one: it stays, and so does what stood there.
 s=scene();s.ask('temple');s.answer(poor(s),{less:3});s.key('ArrowDown');looks(s,[alike(s,'P')]);
 assert.equal(s.run('list.rows[list.index].file.name.split(".")[0]'),'L2');assert.equal(s.run('shownRows()'),4);
});
test('what the person wrote in their Spaces is found above the files and leads to its place',()=>{
 const s=scene(),text=(id,words,more={})=>({id,kind:'text',page:0,at:[100,200],ink:0,wide:200,text:words,...more});
 const tell=(more={})=>s.window.letter({...homeSpace([keptFile('x',{strokes:[text(3,'Ask Renner about the zebrafinch',{page:1})]}),
   keptFile('q',{handle:'s:2',name:'Lease.pdf',excerpt:true,passage:{words:'the zebrafinch may stay',page:2},space:2}),keptFile('z',{handle:'s:3',state:'left-out',said:{note:'zebrafinch secret'}})]),
  spaces:[{id:1,name:'Home'},{id:2,name:'Renner'}],grounds:[{space:2,strokes:[text(1,'Zebrafinch reminder:\nask Renner'),text(2,'milk')]}],drew:0,...more});
 const notes=()=>s.els.ownNotes.hidden?[]:s.els.ownNotes.querySelectorAll('.ownNote').map(n=>n.textContent);
 tell();s.ask('zebrafinch renner');s.answer([]);
 assert.deepEqual(notes(),['Ask Renner about the zebrafinchKept.pdf in Home','Zebrafinch reminder: ask RennerRenner'],'every word, the present Space first');
 s.ask('zebrafinch');s.answer([]);assert.equal(notes().length,3);assert.ok(!notes().join().includes('secret'));
 s.ask('milk zebrafinch');s.answer([]);assert.deepEqual(notes(),[]);
 s.ask('');assert.deepEqual(notes(),[]);
 s.ask('reminder');s.answer([]);const went=[];s.window.went=went;s.run('Surface.bringBox=b=>window.went.push(b)');
 assert.equal(s.run('Layout.isOpen()'),true);s.els.ownNotes.querySelectorAll('.ownNote')[0].click();
 assert.equal(s.run('Layout.isOpen()'),false,'the results step aside, or the note stays behind them');
 assert.equal(s.run('Shelf.S.current'),2);assert.equal(went.length,1);assert.equal(went[0].x,10);
 // Only the Space in front is asked for, and so are the notes; with another one in front the same words are asked anew.
 s.run("$('clueFolder').value='space';Space.choose(1);deskClues.restore({space:1})");s.ask('zebrafinch');s.answer([]);assert.deepEqual(notes(),['Ask Renner about the zebrafinchKept.pdf in Home']);
 s.run('Layout.fold();Space.choose(2)');assert.equal(s.run('deskClues.applied().space'),2);assert.equal(s.run('Layout.isOpen()'),false,'nobody opened them');s.answer([]);assert.equal(notes().length,2);
 s.run('deskClues.reset(false)');s.ask('reminder');s.answer([]);
 // Taken away meanwhile.
 tell({grounds:[],current:2});assert.deepEqual(notes(),[]);
 // The guide's lesson is none of the person's own.
 s.run('Guide.apart=(a,b)=>a===2');tell({current:1});s.ask('stay zebrafinch');s.answer([]);assert.deepEqual(notes(),[]);
});
test('in the empty search field a blank plays on or pauses what is open; beside words, or with nothing to play, it is a blank',()=>{
 const s=scene();let n=0,there=true;s.window.FileView.again=()=>there&&!!++n;const blank=more=>{const e={prevented:false};s.key(' ',{preventDefault(){e.prevented=true},...more});return e};
 assert.ok(blank().prevented);assert.equal(n,1);assert.ok(blank({repeat:true}).prevented);assert.equal(n,1,'held down it is one press');
 const was=s.window.Feedback;s.window.Feedback={isOpen:()=>true};assert.ok(!blank().prevented);assert.equal(n,1,'not while somebody writes');s.window.Feedback=was;
 there=false;assert.ok(!blank().prevented);there=true;s.run('input').value='tide';assert.ok(!blank().prevented);assert.equal(n,1);
});
test('a video found by its name is not said to be out of reach, and Play opens it here',()=>{
 for(const plays of [true,false]){
  const s=scene();s.ask('harbour');const row=s.row('/h/harbour.webm',{kind:'unread-kind',outcome:'unread-kind',found_by:'name'});row.file.plays=plays;s.answer([row]);s.key('Enter');stand(s);
  const box=s.els.results.querySelector('.openedSaid'),b=box.querySelector('button');assert.equal(/found by name only/.test(box.textContent),!plays);assert.equal(b.textContent,plays?'Play':'Open original');
  if(plays){b.click();assert.equal(s.large(),'harbour.webm')}
 }
});
test('files that came in while a search was on its way are searched too once it is over, though no other status comes',()=>{
 const s=scene(),which=()=>s.run('list.id');s.ask('rent');const first=which();
 s.window.letter({...s.status,index:{...s.status.index,commit:4}});assert.equal(which(),first,'one at a time');s.turn();assert.equal(which(),first,'still on its way');
 s.answer([]);s.turn();const then=which();assert.notEqual(then,first,'nothing was found: asked again');assert.equal(s.run('list.question'),'rent');
 s.answer([]);s.turn();s.turn();assert.equal(which(),then,'and once');
});
