'use strict';
const assert=require('node:assert/strict');
// The settings as they stand open, with a page that knows where the keyboard is and what stands in it.
module.exports=scene=>function board(more={},card='',set={}){
 const s=scene(set),doc=s.run('document'),panel=s.els.panel,make=doc.createElement,by=doc.getElementById,inside=n=>panel.all().includes(n);
 doc.createElement=name=>{const n=make(name);n.focus=()=>{if(!n.hidden)doc.activeElement=n};n.contains=x=>n===x||n.all().includes(x);Object.defineProperty(n,'isConnected',{configurable:true,get:()=>inside(n)});return n};
 doc.getElementById=id=>by(id)||panel.all().find(n=>n.id===id);panel.contains=x=>x===panel||inside(x);panel.focus=()=>{doc.activeElement=panel};
 const tell=(change={})=>s.window.letter({...s.status,installed:true,...more,...change}),show=(name='')=>s.run(`showPanel('${name}')`);tell();show(card);
 const card_=name=>s.run('setCard')(name),all=(q,at=panel)=>(at.name?at:card_(at)).querySelectorAll(q);
 const words=b=>b.attrs['aria-label']||b.textContent,seen=(at,out=[])=>{for(const n of at.kids)if(!n.hidden){if(n.name==='button')out.push(n);seen(n,out)}return out},named=(t,at=panel)=>seen(at).find(b=>(b.textContent===t||words(b)===t));
 const knob=name=>all('input').find(n=>n.attrs.role==='switch'&&n.attrs['aria-label']===name);
 return {...s,doc,panel,tell,show,all,named,knob,card:card_,at:()=>doc.activeElement,press(t,at){const b=named(t,at);assert.ok(b,'there is “'+t+'”');b.focus();b.click();return b},
  flip(name){const k=knob(name);k.focus();k.checked=!k.checked;k.onchange();return k},
  applies:()=>s.sent.filter(m=>m.kind==='apply'),saved(){s.window.letter({kind:'applied',id:s.run('saving'),saved:1})},
  // What is offered in the menu of a folder; `pick` presses one of it.
  menu(i,pick){let seen=null;s.run('globalThis.keepMenu=Menu.open;globalThis.seenMenu=null;Menu.open=(at,items)=>{seenMenu=items}');const more=all('.folder')[i].querySelectorAll('.sign').at(-1);more.focus();more.click();seen=s.run('seenMenu').filter(Boolean);s.run('Menu.open=keepMenu');if(pick)seen.find(([t])=>t===pick)[1]();return seen.map(([t])=>t)},
  models(items,data={}){s.window.letter({kind:'models',items,systemLanguages:[],languageHint:null,...data})},
  tellAssistants(list,data={}){s.window.letter({kind:'assistants',id:s.run('inquiries.assistants.id'),hasIndex:true,list,...data})},
  tellShortcut(status,data={}){s.window.letter({kind:'shortcut',id:s.run('inquiries.shortcut.id'),status,...data})}};
};
