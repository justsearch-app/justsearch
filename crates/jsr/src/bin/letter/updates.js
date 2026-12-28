'use strict';
// Newer versions of JustSearch: the question whether to keep it up to date, the line when one is ready, and both in the settings.
// A copy that wasn't installed by our packages only tells of them (now.installs is false).
// updates.rs asks for them and says nothing at all in a build without a release number.
// now: what is saved. found, said: what a press on the button gave, until the settings open again.
const Updates=(()=>{
 let now=null,ended='',left=false,found=null,said='',waits=0,rows=null,taken='';
 const SENT=t('Nothing about you or your files is sent. GitHub sees your internet address, as with any download.');
 const INSTALLS=t('Asks GitHub once a week and again before installing. A new version is installed when you close JustSearch.');
 const act=(what,more)=>{const id=++request;send({kind:'updates',id,act:{do:what,...more}});return id};
 const changed=news=>news.changes[LANGUAGE.code]||news.changes.en||'';
 const again=news=>news.again?t('It reads your files again.'):'';
 const here=news=>t('JustSearch {version} is here.',{version:news.version});
 const ready=news=>!!news&&now.installs&&now.ready===news.version;
 const restart=news=>button(news.again?t('Update'):t('Restart to update'),()=>act('restart',{again:!!news.again}),'act');
 // How the last update ended, where it didn't work. The window that comes after it says so once.
 const ENDED={
  'window':t('Not updated: another JustSearch window is open, perhaps another person’s.'),
  'working':t('Not updated: JustSearch is still reading files or downloading.'),
  'in-use':t('Not updated: JustSearch is in use, perhaps by an assistant or a terminal. Close that first.'),
  'no-answer':t('Not updated: GitHub gave no answer.'),
  'withdrawn':t('Not updated: that version is no longer offered.'),
  'damaged':t('Not updated: the download was damaged. It is loaded again.'),
  'no-password':t('Not updated: this needs your password.'),
  'half-done':t('The last update was cut short.'),
  'failed':t('Not updated: the installation didn’t work.')};
 const page=()=>button(t('Download page'),()=>act('page'),'act');
 const ways=news=>now.half&&!left?[button(t('Finish'),()=>act('finish'),'act'),page()]:ready(news)?[restart(news),...(ended==='failed'?[page()]:[])]:[page()];
 // Said on the start page: a newer version, else the question until it was answered.
 function line(){
  // Where it installs by itself nothing is said before it can be done; a failure is said in any case.
  const known=now?.on&&now.news&&(!now.installs||ready(now.news)||ended)?now.news:null;
  const news=known&&!known.hidden&&taken!==known.version?known:null,asks=now&&now.on==null&&!answered.has('updates');
  const put=()=>button(news?.again&&now.installs?t('Later'):t('Hide'),()=>{left=!!now.half;ended='';if(news){taken=news.version;act('hide',{version:news.version})}line()});
  // Why an update didn't work is said in a Space too, where questions wait until the search is opened.
  const box=$('updateLine');box.classList.toggle('must',!!ended);box.classList.toggle('ask',!ended);
  sayLine('updateLine',ended||news?['news',news?.version,ended,ready(news),now.half&&!left].join(' '):asks?'asks':'',()=>ended||news?
   [ended?ENDED[ended]||ENDED.failed:ready(news)?t('JustSearch {version} is ready.',{version:news.version}):here(news),'',
    ...(news?[make('small','',[changed(news),again(news)].filter(Boolean).join(' '))]:[]),...ways(news),put()]:
   [now.installs?t('Keep JustSearch up to date?'):t('Tell me about new versions?'),SENT,make('small','',now.installs?INSTALLS:t('Asks GitHub once a week.')),...[[t('Yes'),'yes'],[t('No'),'no']].map(([words,what])=>button(words,()=>{answered.add('updates');act(what);line();input.focus()}))]);
 }
 // In the settings: the switch, and which version this is with the button to look.
 function settings(){
  if(!now)return [];if(!waits){found=null;said=''}
  const tells=switchRow(now.installs?t('Keep JustSearch up to date'):t('Tell me about new versions'),{say:now.installs?INSTALLS:t('Asks GitHub once a week.'),tip:SENT,run:on=>act(on?'yes':'no')}),is=formRow(t('JustSearch {version}',{version:now.own}),{cls:'version'});
  const look=button(t('Look for a new version'),()=>{if(waits)return;said='';found=null;waits=act('look');sync()},'act'),there=page(),go=button(t('Restart to update'),()=>act('restart',{again:!!now.news?.again}),'act');is.append(look,go,there);
  function sync(){
   tells.set(now.on===true);
   const news=found||now.news;
   is.say(waits?t('Looking…'):said||(news?[here(news),changed(news),again(news),now.loading?t('Downloading…'):''].filter(Boolean).join(' '):now.unanswered?t('The last look got no answer.'):''),!waits&&(!!said&&said!==NEWEST||!news&&now.unanswered));
   // Busy, not disabled, so that it keeps the keyboard.
   look.setAttribute('aria-disabled',String(!!waits));look.hidden=!!news;go.hidden=!ready(news);there.hidden=!news||ready(news)||!!now.loading;
  }
  is.said.setAttribute('role','status');rows={is,sync};sync();return [tells,is];
 }
 const NEWEST=t('This is the newest version.');
 hear('updates',data=>{
  const mine=waits&&data.id===waits,why=told(data.error)||'';if(mine)waits=0;
  if(data.now){now=data.now;if(now.ended&&now.ended!==ended){ended=now.ended;act('told')}if(now.half&&!left&&!ended)ended='half-done'}
  if(mine){found=data.found||null;said=why||(found?'':NEWEST)}
  else if(why)tell(why);
  line();if(panel.open)rows?.sync();
 });
 return {settings};
})();
