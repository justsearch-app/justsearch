'use strict';
// The help: what can be typed, and the keys of look/commands.js. And the files that couldn't be read.
const TO_TYPE=[[t('invoice plumber'),t('Words from inside a file, its name or its folder.')],[t('14 March 2025'),t('Also finds 14.03.2025.')],[t('pictures from August 2025'),t('Pictures of that month.')],
 [t('when is the parents’ evening'),t('A whole question.')],[t('312 euro'),t('Also finds 312.00.')],[t('insurance'),t('Also finds files in German.')],[t('“car insurance”'),t('Words that stand together.')]];
// Pressed, an example is searched for. The keys open under all cards. The button for feedback stands here meanwhile: in its
// corner it would lie over the cards.
function helpCard(card){
 const line=make('div','chips tryOut'),how=button(t('How it works'),()=>{closePanel();Guide.open()},'act'),all=button(t('All keys'),()=>card.keys(setCard('keys').hidden),'act'),talk=button('',()=>Feedback.open(),'act'),last=make('div','bar foot');
 talk.append(icon('speech'),t('Send feedback'));talk.hidden=!Feedback.ready();last.append(how,all,talk);
 for(const [words,finds] of TO_TYPE){const b=explainOn(button(words,()=>{closePanel();tryExample(words)},'chip'),finds);b.setAttribute('aria-label',t('Search for {words}',{words}));b.disabled=!status?.folders?.length;line.append(b)}
 card.keys=on=>{const keys=setCard('keys');if(!keys)return;keys.hidden=!on;all.setAttribute('aria-expanded',String(on));if(on)keys.scrollIntoView?.({block:'nearest'})};
 all.setAttribute('aria-expanded',String(!status));how.hidden=all.hidden=!status;
 return [status?.installed&&shortcutRow(),...Updates.settings(),make('h3','',t('You can type')),line,last];
}
function keysCard(card){
 const help=make('div','help'),list=(name,rows)=>{const box=make('section'),dl=make('dl');dl.append(...rows);box.append(make('h3','',name),dl);return box};
 card.hidden=!!status;card.setAttribute('aria-label',t('Keys'));help.append(list(t('Keys'),Commands.rows('keys')),list(t('In the Space'),Commands.rows('space')),list(t('Drawing'),Commands.rows('draw')));return [help];
}
// The files behind a number of those that couldn't be read: asked for at its reason, shown under it.
const unread={why:'',id:0,of:'',groups:null,got:0,error:'',all:false,opening:0};
const UNREAD_FIRST=20;
function askUnread(){
 unread.of=JSON.stringify(status.files.failed);unread.id=++request;send({kind:'unread',id:unread.id});
}
hear('unread',unreadArrived);
function unreadArrived(data){
 if(data.id!==unread.id)return;
 unread.groups=data.groups||null;unread.error=data.error||'';unread.got=data.id;refreshFailures();
}
// Their folder is shown like any other, so also the reason why it can't be comes as for any other.
hear('handoff',data=>{if(data.id===unread.opening){unread.opening=0;tell(told(data.error))}});
function unreadFiles(why){
 const box=make('div','unreadFiles'),group=unread.groups?.[why];
 if(unread.error)box.append(make('p','warning',told(unread.error)));
 else if(!unread.groups)box.append(make('p','',t('Checking…')));
 else if(!group)box.append(make('p','',t('No longer in your folders.')));
 else{
  for(const f of group.files.slice(0,unread.all?undefined:UNREAD_FIRST)){
   const row=make('div','bar'),name=make('bdi','path',f.name),folder=make('bdi','path',lastPart(f.parent));
   keepNameEnd(name,f.name);for(const n of [name,folder]){explainOn(n,f.full);n.tabIndex=-1}
   const show=button(Commands.name('folder'),()=>{unread.opening=++request;send({kind:'open',job:{id:unread.opening,ticket:f.ticket,show:true}})},'act');
   show.id='unread-'+f.ticket;show.setAttribute('aria-label',show.textContent+', '+f.name);row.append(name,folder,show);box.append(row);
  }
  if(group.files.length>UNREAD_FIRST&&!unread.all){const all=button(t('Show more'),()=>{unread.all=true;refreshFailures()},'act');box.append(all)}
  else if(group.more)box.append(make('p','',many(group.more,'And {n} more file.','And {n} more files.')));
 }
 return box;
}
// "17 couldn't be read" beside the state of the reading; under it the reasons, and under a reason its files.
let failures=null;
function failuresLead(){
 const lead=opens('','failures',()=>{unread.why='';failures.shown='';refreshFailures();return failures.list},()=>{unread.why=''});failures={lead,list:make('div'),shown:''};
 lead.className='act quiet';lead.box.classList.add('failures');
 lead.sync=n=>{const words=n?many(n,'{n} couldn’t be read','{n} couldn’t be read'):'';if(lead.textContent!==words)lead.textContent=words;lead.hidden=!n;if(!n&&!lead.box.hidden)lead.show(false);refreshFailures()};
 return lead;
}
function refreshFailures(){
 const f=failures;if(!f||!status||f.lead.box.hidden)return;
 // Drawn again only when something changed: a list may stand open in it, with the keyboard.
 const of=status.files?.failed||{},all=Object.entries(of).filter(([,n])=>Number.isFinite(n)&&n>0);
 if(unread.why&&!all.some(([why])=>why===unread.why))unread.why='';
 if(unread.why&&unread.of!==JSON.stringify(of))askUnread();
 const now=JSON.stringify([of,unread.why,unread.all,unread.got]);if(f.shown===now)return;f.shown=now;
 const rows=all.flatMap(([why,n])=>{
  const open=unread.why===why,lead=button(open?t('Hide files'):t('Show files'),()=>{unread.why=open?'':why;unread.all=false;unread.groups=null;if(!open)askUnread();refreshFailures()},'act');
  lead.id='unread-'+why;lead.setAttribute('aria-expanded',String(open));lead.setAttribute('aria-label',lead.textContent+', '+told(why));
  return [formRow(told(why),{acts:[make('b','',num(n)),lead]}),...open?[unreadFiles(why)]:[]];
 });
 keepKeyboard(f.list,()=>f.list.replaceChildren(...rows));
}
