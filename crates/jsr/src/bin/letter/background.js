'use strict';
let schedulePanel=null;
function backgroundSection(){
 const box=make('section','backgroundSettings'),line=switchRow(t('Also when JustSearch is closed')),{knob,lead:label,said:description}=line;
 knob.id='backgroundChecks';knob.disabled=true;line.say(t('Checking…'));
 description.id='backgroundDescription';description.setAttribute('role','status');knob.setAttribute('aria-describedby',description.id);
 const actions=make('div','bar'),note=make('p','');note.setAttribute('role','status');
 box.append(line,actions,note);
 const view={box,line,knob,label,description,actions,note,state:null,id:0};schedulePanel=view;
 function ask(change=null){
    if(schedulePanel!==view)return;
    // Busy, not disabled: a disabled switch would drop the keyboard focus of the person using it.
    view.id=++request;view.pending=true;knob.setAttribute('aria-disabled','true');actions.replaceChildren();
    note.textContent=change?t('Changing…'):'';
    send({kind:'schedule',id:view.id,change});
 }
 view.ask=ask;
 knob.onchange=()=>{const enabled=knob.checked;knob.checked=view.state==='on';if(!view.pending)ask({seen:view.state,enabled})};
 ask();return box;
}
hear('schedule',scheduleArrived);
function scheduleArrived(data){
 if(backgroundOfferArrived(data))return;
 const v=schedulePanel;
 if(!v||data.id!==v.id||!v.box.isConnected)return;
 const held=document.activeElement===v.knob;
 paintSchedule(v,data);
 // A switch that can no longer be used hands the focus to what can: Repair, Check again.
 if(held&&(v.knob.disabled||v.knob.hidden))v.actions.querySelector('button')?.focus({preventScroll:true});
}
// The light check reads names and words and runs on battery too; what takes long waits for mains
// unless the schedule was set otherwise (jsr README, "jsr schedule on").
const whenRead=data=>t(data?.fullOnBattery?'New and changed files are read every five minutes, also on battery. So are scans and what search by meaning needs.':'New and changed files are read every five minutes, also on battery. Scans and search by meaning wait until the computer is plugged in.');
// In few words what it costs either way, the whole of it on pointing at its name; what can be done stays as buttons.
function paintSchedule(v,data){
 const say=(words,tip='')=>{v.line.say(words);explainOn(v.label,tip);explainOn(v.knob,tip)};
 v.knob.hidden=false;v.pending=false;v.knob.removeAttribute('aria-disabled');v.actions.replaceChildren();
 if(data.error){
   v.knob.disabled=true;say(t('Unknown'));v.note.textContent=told(data.error);
   v.actions.append(button(t('Try again'),()=>v.ask(),'act'));return;
 }
 v.state=data.state;v.knob.checked=v.state==='on';v.note.textContent=told(data.note)||'';
 v.knob.disabled=!(v.state==='on'||v.state==='off'&&!data.blocked);
 if(v.state==='portable'){
   v.knob.hidden=true;say(t('Only the installed JustSearch can do this.'));return;
 }
 // Only where a schedule was set does an unreachable scheduler need words of alarm.
 if(v.state==='unavailable'&&status?.schedule==='no'){
   say(t('This computer does not allow it.'));return;
 }
 if(v.state==='unavailable'){
   say(t('This can’t be read or changed now. Nothing was changed.'));
   v.actions.append(button(t('Try again'),()=>v.ask(),'act'));return;
 }
 if(v.state==='partial'){
   v.knob.hidden=true;
   say(t('This is set up only in part.'));
   if(!data.blocked)v.actions.append(button(t('Repair'),()=>v.ask({seen:v.state,enabled:true}),'act'));
   v.actions.append(button(t('Turn off'),()=>v.ask({seen:v.state,enabled:false}),'act'));
 }else{
   const on=v.state==='on';say(on?data.fullOnBattery?'':t('On battery, scans wait'):t('Reading stops soon after you close it'),t(on?'On. {when}':'Off. When on: {when}',{when:whenRead(data)}));
 }
 if(data.blocked)v.note.textContent=told(data.blocked);
}
// Work is left and nothing reads it once this window closes: ask once, quietly, on the start
// screen. Only the person's click turns the existing schedule on; "No" is kept.
// Not in the first seconds: the question waits until a check pauses (the first reading's
// slice ended), and once asked it stays while the next slices run.
const backgroundOffer={id:0,step:'',note:'',short:'',why:'',asked:false};
function backgroundOfferWanted(){
 return !!status?.installed&&status.schedule==='no'&&(status.chain==='reading'||status.chain==='mains')&&
  !refused('background')&&(backgroundOffer.asked||!status.busy);
}
hear('state:page',paintBackgroundOffer);
function paintBackgroundOffer(){
 const {note,step,short,why}=backgroundOffer,key=note||(step?'asking':backgroundOfferWanted()?'offer':'');
 if(key==='offer')backgroundOffer.asked=true;
 sayLine('backgroundOffer',key,()=>note?[short,[note,why].filter(Boolean).join('\n')]:step?[t('Turning it on…')]:
  [t('Keep reading when closed, also on battery?'),whenRead(),button(t('Yes'),()=>{
   backgroundOffer.step='look';backgroundOffer.id=++request;send({kind:'schedule',id:backgroundOffer.id,change:null});paintBackgroundOffer();
  }),refuse('background',paintBackgroundOffer)]);
}
function backgroundOfferArrived(data){
 if(!backgroundOffer.step||data.id!==backgroundOffer.id)return false;
 if(backgroundOffer.step==='look'&&!data.error&&data.state==='off'){
   backgroundOffer.step='turn';backgroundOffer.id=++request;
   send({kind:'schedule',id:backgroundOffer.id,change:{seen:'off',enabled:true}});
   return true;
 }
 // Whatever happened is said in plain words; a refusal keeps the system's own words under
 // Details. When it could not be turned on, the question is not asked again at the next start.
 const on=t('{when} You can turn this off in Settings.',{when:whenRead(data)});
 // A part under way when the window closes is finished first (desk.rs, finish).
 const ends=t('Reading stops within 15 minutes after this window closes.');
 // A refusal arrives as the state seen afterwards with the system's words as its note.
 const refused=!data.error&&backgroundOffer.step==='turn'&&data.state!=='on'&&data.state!=='unavailable';
 const failed=!!data.error||refused||data.state==='unavailable';
 backgroundOffer.why=told(data.error)||(refused?told(data.note)||'':'');
 backgroundOffer.note=data.error||refused?ends:
  data.state==='unavailable'?t('This computer did not answer. {more}',{more:ends}):
  backgroundOffer.step==='look'&&data.state!=='on'?t('See “Also when JustSearch is closed” in Settings.'):on;
 backgroundOffer.short=failed?t('Couldn’t keep reading when closed'):backgroundOffer.step==='look'&&data.state!=='on'?t('Set it up in settings'):t('Reading goes on when closed');
 if(failed)send({kind:'notNow',code:'background'});
 backgroundOffer.step='';answered.add('background');paintBackgroundOffer();
 return true;
}
