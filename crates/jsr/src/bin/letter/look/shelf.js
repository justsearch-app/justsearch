'use strict';
// What the Space and the files that are open share: what is there and what is open.
// Nothing here runs while it loads.
const Shelf=(()=>{
 const MOST=200;
 const OPEN=['same','changed'];
 const files=new Map(),asked=new Map(),mine=new Map();
 // What both write. `shown` stands large, `passing` is open without being kept.
 const S={spaces:[],current:0,shown:[],passing:null,serial:0,turn:0,host:null,count:0,came:0,found:null};
 const el=$,node=make,act=button; // look/base.js
 const say=action=>S.host.send({kind:'space',action});
 // For a name field: what is typed so far is kept if the window closes now. The native side holds it, no step comes of it.
 const typing=make=>said=>say({op:'typing',action:said&&make(said)});
 const ask=wish=>{const id=++S.serial;asked.set(id,{asked:input?.value?.trim()||'',...wish,turn:S.turn});say({op:'show',id,ticket:wish.ticket,...(wish.mail?{mail:wish.mail}:{})});return id};
 const open=f=>OPEN.includes(f.state);
 const kept=(space=S.current)=>[...files.values()].filter(f=>f.space===space),whole=(space=S.current)=>kept(space).filter(f=>!f.excerpt);
 const known=identity=>identity?[...files.values()].find(f=>!f.excerpt&&f.identity===identity&&(f.space===S.current||f.handle===S.passing)):undefined;
 const changed=()=>{try{Space.onchange?.();S.host?.front?.()}catch(e){console.error(e)}};

 // What had the keyboard is gone: the search field has it, so the next key does something.
 function hold(){
  const on=document.activeElement;
  if(!on||on===document.body||on.hidden||!on.isConnected)S.host.field?.();
 }

 // Of a mailbox the mail that is shown now: the one that was opened, or one leafed to since.
 const live=f=>f.leaf?files.get(f.leaf.handle)||null:f;
 // ---- several Spaces
 const nameOf=id=>S.spaces.find(s=>s.id===id)?.name||t('Space');

 return {S,MOST,OPEN,files,asked,mine,el,node,act,say,typing,ask,open,kept,whole,known,live,changed,hold,nameOf};
})();
