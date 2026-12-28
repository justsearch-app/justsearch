'use strict';
// Starts the window: the keys that hold everywhere, what comes from the native side, and every part once.
// It loads last. Owner: the lead.
wireSearch();wireSettings();Guide.wire();
// Somebody else has the keys: a menu, a dialog, the clues, a word that is being composed.
const keysTaken=ev=>ev.isComposing||ev.keyCode===229||ev.defaultPrevented||RowMenu.isOpen()||list.asking||ev.target instanceof Element&&!!ev.target.closest('#clueDrawer')&&!Commands.any(ev);
const inSpace=ev=>ev.target instanceof Element&&!!ev.target.closest('#canvasShell');
// Nothing lies open over the window any more: Escape goes one step back in the search, or closes the file.
Escape.last(ev=>{
 if(keysTaken(ev)||$('work').hidden)return false;
 if(ev.repeat)return true;
 if(inSpace(ev))return false;
 const folded=!classicUsable();
 if(folded){if(Space.leave())return true}
 else if(Opened.close())return true;
 else if(list.images){showImages(false);return true}
 if(input.value){input.value='';Layout.fold();ask();input.focus()}
 else if(folded);
 else if(list.route!=='files')setRoute('files');
 else if(list.held)hold(list.held);
 else Layout.fold();
 return true;
});
window.addEventListener('keydown',ev=>{
 const is=id=>Commands.is(id,ev),key=ev.key;
 if(is('help')&&!ev.isComposing&&!ev.defaultPrevented){ev.preventDefault();showPanel('help');return}
 // An open file and a field select their own words; anywhere else, also in Settings, it would mark all that is written there.
 if(is('all')&&!ev.target.closest?.('input,textarea,[contenteditable=true],.spaceFile')){ev.preventDefault();return}
 if(keysTaken(ev))return;
 if(key==='ContextMenu'||is('menu')){
  if([input,results,document.body].includes(ev.target)&&classicUsable()&&!$('work').hidden){ev.preventDefault();RowMenu.atChosen()}
  return;
 }
 if(ev.repeat&&key==='Enter'){ev.preventDefault();return}
 // The keys of every window. They hold from everywhere, also beside an open file.
 if(is('leave')){ev.preventDefault();if(!ev.repeat)send({kind:'leave'});return}
 if(is('screen')){ev.preventDefault();if(!ev.repeat)send({kind:'wholeScreen'});return}
 if(is('size')){ev.preventDefault();typeSize(key==='+'||key==='=');return}
 if(is('settings')){ev.preventDefault();if(panel.open)closePanel();else showPanel();return}
 // In the settings only the way to the search field is left: it leads out of them.
 if($('work').hidden||panel.open&&!is('seek'))return;
 if(is('seek')){
  ev.preventDefault();Layout.seek(true);input.focus();input.select();return;
 }
 const held=ev.ctrlKey||ev.metaKey||ev.altKey;
 // In the empty search field a blank is no search: it plays on or pauses, as in the file beside it.
 if(key===' '&&!held&&!ev.shiftKey&&(ev.target===input&&!input.value||ev.target===document.body)&&!window.Feedback?.isOpen()&&(ev.repeat||FileView.again?.())){ev.preventDefault();return}
 // Folded into the bar the search is still at hand: an arrow opens it again.
 if(!classicUsable()){
  if([input,document.body].includes(ev.target)&&['ArrowDown','Enter'].includes(key)&&!held){ev.preventDefault();Layout.seek(true);input.focus({preventScroll:true})}
  return;
 }
 if(inSpace(ev))return;
 // The last place of a full image line is no file: every act on it opens all images.
 if(!chooseAgain&&isPile(list.index)&&!ev.repeat&&(key==='Enter'&&(held||[input,results].includes(ev.target))||is('compare')||is('folder'))){
  ev.preventDefault();showImages();return;
 }
 if(is('compare')&&!ev.repeat){
  ev.preventDefault();hold(current());return;
 }
 if(is('selected')&&ev.target===input){
  ev.preventDefault();
  const action=$('undoClue').hidden?$('tryClue'):$('undoClue');
  if(!action.hidden)action.click();
  return;
 }
 if((is('folder')||is('original')||is('selected'))&&!ev.repeat){
  ev.preventDefault();
  if(current()&&!visible())select(list.index);
  else openOriginal(current(),is('folder'));
  return;
 }
 // An arrow leads on from the buttons of a row too, back to where Enter means the row.
 const onRow=ofRow(ev.target);if(ev.target!==input&&ev.target!==results&&onRow==null)return;
 const bare=!held&&!ev.shiftKey&&list.rows.length>0;
 if(bare&&onRow!=null&&onRow!==list.index&&stepTo(key)!=null)select(onRow);
 const to=!bare?null:key==='ArrowDown'&&returningToChoice()?0:stepTo(key);
 if(to!=null){
  ev.preventDefault();list.steered=true;stopPointing();if(onRow!=null)input.focus({preventScroll:true});
  select(Math.max(0,to));return;
 }
 if(key==='Enter'&&onRow==null){
  ev.preventDefault();
  if(!current())list.enter=list.waiting&&!held&&!ev.shiftKey;
  else if(!visible())select(list.index);
  else enter();
 }
});
// Anything the person does to the list keeps its rows where they are.
for(const type of ['pointerdown','pointermove','wheel','touchstart','keydown'])results.addEventListener(type,()=>{list.handled=true},{passive:true});
let lastActive=0;
// Coming back to the window: a fresh status, and the desk may look at the folders again
// (see desk.rs back_due). A focus is a return, never typing.
function cameBack(){
 if(status&&performance.now()-lastActive>1800&&!$('panel').open){
  lastActive=performance.now();
  send({kind:'status',back:true});
 }
}
window.addEventListener('focus',cameBack);
// The ring stands still while somebody works in another window (look/shell.css).
const elsewhere=on=>document.documentElement.classList.toggle('elsewhere',on);
window.addEventListener('blur',()=>elsewhere(true));window.addEventListener('focus',()=>elsewhere(false));
// A window left open in view looks by itself too. It asks each minute; the desk looks at
// most every five, as the background schedule does. A hidden window waits for the return.
// It says so in a word of its own: nobody was away, so the kept files are not looked at again.
function stillOpen(){if(!document.hidden&&status&&!$('panel').open)send({kind:'status',still:true})}
setInterval(stillOpen,60000);
// What is left to do until it may be done goes on by this clock. A status says how things stand and comes only when
// something is another: waiting for the next one could take for ever.
const TURN=2000;
setInterval(()=>{if(status)heard('turn',status)},TURN);
// Tab past the last control would leave the page for a stop with nothing to see; it comes
// back to the search field instead, and Shift+Tab before the first goes to the last.
function tabbable(){
 return Array.from(document.querySelectorAll('button,input,select,textarea,summary,a[href],[tabindex]')).filter(n=>
  n.tabIndex>=0&&!n.disabled&&!n.classList.contains('tabWrap')&&n.getClientRects().length&&!n.closest('[hidden],[inert]'));
}
// Past the last control: the search field, or on the first start (no field yet) the first control.
// In an open dialog Tab stays inside it: past the last control to the first, and back.
document.addEventListener('keydown',e=>{
 if(e.key!=='Tab'||e.altKey||e.ctrlKey||e.metaKey)return;
 const dialog=Array.from(document.querySelectorAll('dialog')).filter(d=>d.open).at(-1);if(!dialog)return;
 const inside=tabbable().filter(n=>dialog.contains(n));if(!inside.length)return;
 const at=document.activeElement,first=inside[0],last=inside.at(-1);
 const go=e.shiftKey?(at===first||!dialog.contains(at)||at===dialog)&&last:(at===last||!dialog.contains(at))&&first;
 if(go){e.preventDefault();go.focus()}
});
// The web view on Linux has no key for Undo; every text field gets it here, dialogs too.
document.addEventListener('keydown',e=>{
 const redo=e.shiftKey||e.key.toLowerCase()==='y';
 if(!Commands.is('undo',e)||e.isComposing)return;
 if(!(e.target instanceof Element&&e.target.closest('input,textarea')))return;
 e.preventDefault();if(e.target!==input)document.execCommand(redo?'redo':'undo');else if(!Space.turnKey(redo))turnField(redo);
},true);
$('tabEnd').addEventListener('focus',()=>{const all=tabbable();(all.includes(input)?input:all[0]||input).focus({preventScroll:true})});
$('tabStart').addEventListener('focus',()=>{const all=tabbable();(all.at(-1)||input).focus({preventScroll:true})});
document.addEventListener('dragover',e=>e.preventDefault());
document.addEventListener('drop',e=>e.preventDefault());
document.addEventListener('contextmenu',e=>e.preventDefault());

// Which file it was is said for certain only where no other can have been the reason.
const restarted=heavy=>!heavy?t('The window restarted.'):heavy.certain?t('The window restarted: “{file}” was too heavy to show as it looks.',{file:heavy.name}):t('The window restarted. “{file}” may have been too heavy.',{file:heavy.name});
// The page came again in another language: settings that were open stand open where it was chosen.
let cameAnew=false;
window.letter=data=>{
 if(data.kind==='session'){
    request=Math.max(request,data.after||0);
    joined=true;
    // Something stopped the window, and nobody knows what: nothing is drawn without being asked for.
    if(data.covers===false)FileView.bare();
    incomingView=data.resumed?data.view:null;
    settingsTold=false;
    // Changes that Settings sends only when it closes are gone with it.
    if(data.view?.open)Space.again(data.view.open);
    if(data.anew)cameAnew=!!data.settings;
    else if(data.resumed)tell(restarted(data.heavy)+(data.settings?' '+t('Look at Settings again: your last changes there may not be saved.'):''));
    Space.list();
    return;
 }
 if(!joined)return;
 if(data.kind!=='state'){heard(data.kind,data);return}
 const before=status;status=data;
 for(const step of STATE)if(step!=='state:page'||data.folders.length)heard(step,data,before);
 if(cameAnew){cameAnew=false;showPanel('look')}
};
hear('problem',data=>tell(told(data.message)));
const [toBack,toForward]=[['back',t('Back'),0],['forward',t('Forward'),1]].map(([kind,name,n])=>sign(kind,name,Commands.tip('steps',name,n),()=>Steps[kind](),'stepSign'));
$('narrowSearch').before(toBack,toForward);
Surface.init({icon,face:(f,face)=>Space.face(f,face),view:(f,view)=>Space.stood(f,view),first:h=>Files.firstOf(Space.file(h)),sized:()=>Space.sized(),room:Layout.room,slim:Layout.slim,list:Layout.list,bare:Layout.bare,file:h=>Space.file(h),pictures:()=>look.previews,
 open:h=>Space.openCard(h),out:(...list)=>Space.out(...list),moved:(list,more)=>Space.moved(list,more),menu:(...a)=>Space.cardMenu(...a),elsewhere:(...a)=>Space.elsewhere(...a),both:list=>Files.both(list),copy:list=>Space.copy(list),bareGround:()=>Files.leaveOne()});
Layout.init({send,marked(){for(const [i,n] of list.mounted)markRow(n,list.rows[i]);commands()},
 waiting:()=>list.waiting,unfolding:()=>(list.opened?.full||0)-gaps().reduce((sum,g)=>sum+(g.gap||0),0),wide:()=>requestAnimationFrame(resizeDesk),changed:()=>{commands();Surface.folded();requestAnimationFrame(resizeDesk)}});
let paintSteps=()=>{};
Ties.init({did:Space.did,typing:Shelf.typing,moved:Space.moved,offer:(text,more)=>Space.offer(text,Space.turnBack,undefined,more),announce,tell:m=>tell(m,'space')});Passages.init();Draw.init();for(const [id,kind] of [['canvasUndo','undo'],['canvasRedo','redo']])$(id).append(icon(kind));
Space.init({icon,send,keepEnd:keepNameEnd,keeper:f=>keptMail({kind:f.type,file:f.mail?{...f,name:(f.full||'').split(/[\\/]/u).at(-1)}:f},f.mail?{mail:f.mail}:null),next:()=>++request,tell:m=>tell(m,'space'),field:()=>input.focus({preventScroll:true}),front:()=>{deskClues.follow();rememberView()},announce,steps:()=>paintSteps(),leave:()=>{const over=panel.open;if(over)closePanel();return over}});
Notes.init(()=>({question:list.question,little:list.little,here:!!list.question&&!Guide.here(),only:deskClues.applied().space}));hear('spaces',()=>{deskClues.follow();Notes.draw()});
paintSteps=Steps.signs(toBack,toForward);paintSteps();
send({kind:'start'});
