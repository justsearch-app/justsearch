'use strict';
// Rows of the settings, and what else a form needs: a switch, a question before something is done, how far something
// is, what opens under its button. How they look is in rows.css. Owner: shared.

// A line: what it is and, under it, in few words how it stands; at the right what changes it.
// say(words) writes the words under the name, nothing where there are none.
function formRow(name,{say='',tip='',acts=[],tag='div',cls=''}={}){
 const line=make(tag,'formRow'+(cls?' '+cls:'')),words=make('div','rowName'),said=make('small');
 line.lead=explainOn(make('span','',name),tip);words.append(line.lead,said);line.said=said;
 line.say=(text,alarm=false)=>{if(said.textContent!==text)said.textContent=text;said.hidden=!text;said.classList.toggle('alarm',alarm)};
 line.say(say);line.append(words,...acts);return line;
}
// On or off. The whole line presses it, as a label does. run(on) is told of a change by the person, set(on) shows one made elsewhere.
let switches=0;
function switchRow(name,{on=false,say='',tip='',run,before=[]}={}){
 const knob=make('input'),line=formRow(name,{say,tip,acts:[...before,knob],tag:'label',cls:'whole'});
 knob.type='checkbox';knob.checked=on;knob.setAttribute('role','switch');knob.setAttribute('aria-label',name);
 line.said.id='switch-said-'+(++switches);knob.setAttribute('aria-describedby',line.said.id);explainOn(knob,tip);
 knob.onchange=()=>run?.(knob.checked);
 line.knob=knob;line.set=v=>{if(knob.checked!==!!v)knob.checked=!!v};return line;
}
// A question that stands where it was asked. The way out comes first and has the keyboard; `more` stands under the words.
// ask() shows it, and it goes with either answer.
function askFirst(words,[stay,back],[does,run],{more=[],cls='',primary=false}={}){
 const box=make('div','askFirst'+(cls?' '+cls:'')),acts=make('div','bar');box.setAttribute('role','group');box.setAttribute('aria-label',does+'?');
 box.stay=button(stay,()=>back?.());box.go=button(does,()=>run(box),primary?'primary':'');
 acts.append(box.stay,box.go);box.append(...[words].flat().map(t=>make('p','',t)),...more,acts);
 box.ask=()=>{box.hidden=false;box.stay.focus({preventScroll:true})};return box;
}
// How far something is. set(share), or set(null) while that isn't known.
function band(name){
 const box=make('div','band'),fill=make('i');box.append(fill);box.setAttribute('role','progressbar');box.setAttribute('aria-label',name);box.setAttribute('aria-valuemin','0');box.setAttribute('aria-valuemax','100');
 box.set=share=>{fill.style.width=(share??0)*100+'%';if(share==null)box.removeAttribute('aria-valuenow');else box.setAttribute('aria-valuenow',String(Math.round(share*100)))};
 return box;
}
// What opens under its button. draw() is asked each time, so that nothing old stands there; shut() hears that it closed.
function opens(words,name,draw,shut){
 const box=make('div','under '+name),lead=button(words,()=>lead.show(box.hidden));
 box.id='opens-'+name;box.hidden=true;lead.id='open-'+name;lead.setAttribute('aria-controls',box.id);lead.setAttribute('aria-expanded','false');
 lead.show=on=>{box.hidden=!on;if(on)box.replaceChildren(...[draw()].flat().filter(Boolean));else shut?.();lead.setAttribute('aria-expanded',String(on))};
 lead.box=box;return lead;
}
