'use strict';
// Local UI text and fixed actions. Do not send search results or open a provider here.
// A card that asks the computer: "Checking…" while it waits, then the answer drawn by draw(v,data), which gives the
// pieces, the control just used, and whether looking again could help; or why there is no answer. A choice says what it answers to.
const inquiries={};
function inquiryBody(kind,draw){
 const body=make('div');
 const v=inquiries[kind]={body,draw,id:0,stamp:0,used:null,ask(choice=null){
  v.id=++request;v.used=choice;
  if(choice)for(const b of body.querySelectorAll('button,input'))b.disabled=true;else body.replaceChildren(make('p','',t('Checking…')));
  send({kind,id:v.id,choice:choice&&{...choice,seen:v.stamp}});
 }};
 return body;
}
// Asked once each time the settings open.
function askComputer(){for(const v of Object.values(inquiries))if(v.body.isConnected)v.ask();send({kind:'models'})}
for(const kind of ['assistants','shortcut'])hear(kind,inquiryArrived);
function inquiryArrived(data){
 const v=inquiries[data.kind];if(!v||data.id!==v.id||!v.body.isConnected)return;
 const retry=button(t('Check again'),()=>{v.ask();v.used={again:true}},'act'),why=make('p','warning');
 if(data.error){why.setAttribute('role','alert');why.append(...withCommands(told(data.error)));v.body.replaceChildren(why,retry);retry.focus({preventScroll:true});return}
 v.stamp=data.id;const [pieces,control,again]=v.draw(v,data);v.body.replaceChildren(...pieces,...again?[retry]:[]);
 if(v.used)(!v.used.again&&control||again&&retry||v.body.querySelector('button,input')||v.body.parentElement||v.body).focus({preventScroll:true});
}
// How one stands, in a word or two beside its button; pointing at them says the whole sentence of the native side.
// What isn't one of the usual sentences stands there whole.
const lastUsed=(at,now=new Date())=>{
 const day=at>0?new Date(at*1000):null;if(!day||day>now)return '';
 const days=Math.round((new Date(now).setHours(0,0,0,0)-new Date(day).setHours(0,0,0,0))/864e5);
 return days?days===1?t('Used yesterday'):t('Last used {day}',{day:dateLabel(day)}):t('Used today');
};
const standing=a=>a.status==='connected'&&/^Connected\. /.test(a.message)?lastUsed(a.last_used)||t('Connected'):({'Not connected.':'','Not found on this computer.':t('Not found')})[a.message]??told(a.message);
// What pressing did. Claude Desktop reads its settings only when it starts.
const justDone=(a,receipt)=>/^Connected\. /.test(receipt)?a.id==='claude-desktop'?t('Restart it to finish'):t('Open a new session in it'):/^Disconnected\. /.test(receipt)?t('Access has ended'):told(receipt);
const mayConnect=a=>a.status==='available'&&a.program_found&&a.can_revoke===false,hasAccess=a=>a.status==='connected'||a.can_revoke===true;
const assistantCard=()=>[inquiryBody('assistants',(v,data)=>{
 const list=data.list,intro=make('p','',told(list.notice));intro.id='assistantSharingNotice';
 // What an assistant may read is said beside every Connect, and where one has access already.
 const may=a=>data.hasIndex&&mayConnect(a),shared=list.assistants.some(a=>may(a)||hasAccess(a)),all=make('div','tiles'),pieces=[all];let next=null;
 if(!data.hasIndex)pieces.push(make('p','',t('Choose a folder and let it be read before connecting.')));
 if(list.assistants.some(a=>typeof a.can_revoke!=='boolean'))pieces.push(make('p','warning',t('Earlier access can’t be confirmed here, so nothing new can be connected. You can still disconnect.')));
 if(shared)pieces.push(intro);
 for(const a of list.assistants){
    // What has just been done here says so in its own tile.
    const done=v.used?.client===a.id&&data.receipt;if(done&&v.used.action==='connect')dropAssistantOffer();
    const words=done?justDone(a,done):standing(a),whole=told(done||a.message);
    const line=formRow(a.name,{say:words,cls:'tile'+(a.status==='connected'?' on':a.program_found||hasAccess(a)?'':' off')}),detail=line.said;detail.id='assistantDetail-'+a.id;
    if(words&&words!==whole)explainOn(detail,whole);
    line.prepend(Logos.of(a.id));if(done)detail.setAttribute('role','status');
    const previous=a.can_revoke===true&&a.status!=='connected';
    const action=hasAccess(a)?'disconnect':may(a)?'connect':'';
    if(action){
       const does=action==='connect'?t('Connect'):previous?t('Withdraw earlier access'):t('Disconnect');
       const change=button(does,()=>{
          v.ask({client:a.id,action});detail.setAttribute('role','status');line.say(action==='connect'?t('Connecting…'):t('Disconnecting…'));
       },action==='connect'?'act offered':'act quiet');
       change.setAttribute('aria-label',t(action==='connect'?'Connect {name}':previous?'Withdraw earlier access for {name}':'Disconnect {name}',{name:a.name}));
       change.setAttribute('aria-describedby',action==='connect'?intro.id+' '+detail.id:detail.id);
       if(v.used?.client===a.id)next=change;line.append(change);
    }
    all.append(line);
 }
 return [pieces,next,!shared];
})];
// An assistant is on this computer and none may search yet: asked once, after every other question of the start page. It
// only leads to the card, where it is said what an assistant can read; nothing is connected from here.
const assistantOffer={id:0,name:''};
function paintAssistantOffer(){
 const ready=!!status?.installed&&status.index?.found==='ok'&&status.files?.listed>0&&!refused('assistants');
 if(ready&&!status.busy&&!assistantOffer.id&&!panel.open){assistantOffer.id=++request;send({kind:'assistants',id:assistantOffer.id,choice:null})}
 const name=ready?assistantOffer.name:'';
 sayLine('assistantOffer',name,()=>[t('Let {name} search your files?',{name}),'',button(t('Connect…'),()=>showPanel('assistants')),refuse('assistants',paintAssistantOffer)]);
}
// Whoever has connected one knows of it, also after disconnecting.
function dropAssistantOffer(){if(refused('assistants'))return;answered.add('assistants');send({kind:'notNow',code:'assistants'});paintAssistantOffer()}
hear('assistants',data=>{
 const all=data.list?.assistants;if(!all)return;
 assistantOffer.name=data.hasIndex&&!all.some(hasAccess)?all.find(mayConnect)?.name||'':'';paintAssistantOffer();
});
hear('state:page',paintAssistantOffer);
// Settings were open when it could have been asked.
hear('turn',data=>{if(data.folders.length&&!assistantOffer.id)paintAssistantOffer()});
// The commands in what the native side says about the shortcut and the assistants (shortcut.rs).
const TO_COPY=/(hl\.bind\(.*\)|bind = .*|gtk-launch justsearch-desktop)/;
const withCommands=text=>text.split(TO_COPY).filter(words=>words!=='.').map((words,i)=>{const box=make('span',i%2?'toCopy':'',i%2?'':words);if(i%2)box.append(...command(words));return box});
// Where one press sets it there is a switch; else the way to set it by hand, with only what this desktop needs.
const shortcutRow=()=>inquiryBody('shortcut',(v,data)=>{
 const {status:how,backend,message}=data.status,name=t('Open from anywhere'),caps=make('span','caps'),note=make('p','',told((data.receipt||'').replace(message,'').trim()));note.setAttribute('role','status');
 for(const [i,k] of [Commands.cap('Ctrl'),Commands.cap('Alt'),'J'].entries())caps.append(...i?[' ']:[],make('kbd','',k));
 if(['registered','available'].includes(how)){
  const line=switchRow(name,{on:how==='registered',before:[caps],run:on=>v.ask({action:on?'enable':'disable'})});line.knob.setAttribute('aria-label',t('Open JustSearch from anywhere with Ctrl+Alt+J'));
  return [[line,note],line.knob];
 }
 // Another program has the keys, or the entry was changed by hand: said in sight, there is nothing to set up here.
 if(how!=='instructions')return [[formRow(name,{say:told(message)}),note],null,true];
 const by=button(t('Set up'),()=>Popup.open(by,name,setUp(v,backend,message)),'act offered');by.setAttribute('aria-haspopup','dialog');by.setAttribute('aria-label',t('Set up a shortcut that opens JustSearch from anywhere'));
 return [[formRow(name,{acts:[caps,by]}),note],by];
});
// Each paragraph of the message as it is; a command alone in one gets its button to copy.
const setUp=(v,backend,message)=>[...message.split('\n\n').map(part=>{const box=make('div','setUpStep');box.append(...part.split(TO_COPY)[1]===part?command(part):[make('p','',told(part))]);return box}),
 ...['gnome','xfce'].includes(backend)?[button(t('Open Keyboard Settings'),()=>v.ask({action:'settings'}),'act offered')]:[]];
