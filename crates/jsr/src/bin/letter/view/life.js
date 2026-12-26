'use strict';
// The life of an open file, the same in whatever form it is shown: its frame and its bar, asking for it and letting its
// helper go, refused with a way to try again, live or still or put away, asked for anew once it was read again, and the
// way from match to match. A form hands in what is its own:
//  start()     asks for the file, by `link`; again each time it has to come once more
//  receive(d)  takes what comes of it; false for anything it does not know
//  waits()     nothing of it can be seen yet
//  empty()     nothing of it stands here any more
//  stands()    whether it stands at a place; place() says which, put(at) goes there
//  marks()     other words are looked for now
//  counter()   what the bar says has changed
//  tells(), differ(list)   beside another file (view/pair.js)
//  zoom(how,x,y), acts     what else the bar and the keys do (`controls` in kit.js)
// Whatever leads elsewhere in it does so by `jump`.
// One that knows its matches in their order, `v.hits` with `v.at` the chosen one, also has choose(k), and after(hit,k,at):
// whether a match comes at or after a place. Any other brings its own step(by) and counted().
// Only where a form needs it: told(at) for whoever keeps its place, keys(ev) before those of every file, dress() and
// levelled(name) for another level, off() and ends() when it is put away and closed, used() and unlinked(), fails(),
// and gone:false where closing it says nothing of what stood there (a table drawn small).
{
const {MATCHES,views,next,send,teller,framed,follows,pattern,written,controls,refused}=FileView.kit;
FileView.kit.life=function(host,file,on,kind,inner,own,more){
 let id=next();
 const say=teller(on),{root,scroll,bar,note,level,dress}=framed(host,file,kind,inner,()=>!v.closed&&!v.failed&&own.waits());
 const v={level,linked:false,ready:false,closed:false,failed:false,used:false,re:pattern(file.words),hits:[],at:-1,pair:null,others:null,last:null,here:null,...more};

 // ---- its helper. `anew`: what still comes of the last asking is no answer to this one.
 function link(ask,anew){if(anew)id=next();v.linked=true;views.set(id,{receive});send({op:'open',view:id,handle:file.handle,...ask})}
 // `gone`: nothing of it is on the page any more, its helper may have gone long before.
 function unlink(gone){const had=v.linked;v.linked=false;views.delete(id);own.unlinked?.();if(had||gone)send({op:'close',view:id,...(gone?{gone}:{})})}
 function receive(data){
  if(v.closed||v.level==='off'||own.receive(data)!==false||!['trouble','failed'].includes(data.op))return;
  v.failed=true;if(own.fails)own.fails();else{own.empty();unlink()}
  const failed=data.op==='failed';if(failed)refused(note,data,on.first,()=>{if(v.closed)return;unlink();own.start();scroll.focus({preventScroll:true})});
  own.tells();if(failed)say('failed',{message:data.message});else say('trouble',{why:data.why});
 }

 // ---- where it stands. `told`: the same for whoever keeps it, where that is something else.
 const told=()=>{const at=own.place();return own.told?own.told(at):at};
 const {use:once,moved}=follows(v,say,()=>{if(!own.stands())return null;v.here=own.place();return told()}),use=()=>{own.used?.();once()};

 // Somewhere else in it at one go, for a way back. Where nothing moved there is nothing to go back to.
 const jump=go=>{
  const from=told(),y=scroll.scrollTop;go();
  const to=told();if(Math.abs(scroll.scrollTop-y)>1||to.page!==from.page||to.column!==from.column)say('jumped',from,to);
 };

 // ---- its matches
 const counted=own.counted||(()=>({at:v.at+1,count:v.hits.length,more:!v.done||!!v.cut||v.hits.length>=MATCHES}));
 const step=own.step||(by=>{
  if(!v.hits.length)return;const at=own.place();let k=v.at+by;
  if(v.at<0){k=v.hits.findIndex((hit,k)=>own.after(hit,k,at));if(k<0)k=0;if(by<0)k--}
  jump(()=>own.choose((k+v.hits.length)%v.hits.length));
 });
 // The keys of the form come before those that every file has.
 if(own.keys)root.addEventListener('keydown',own.keys);
 const {find,field,show}=controls(root,scroll,bar,{live:()=>v.level==='live',use,step,zoom:own.zoom,leave:()=>say('leave'),...own.acts,
  search:text=>{v.re=text?written(text):pattern(file.words);own.marks();if(text&&v.re)step(1)}});

 const api={
  element:root,is:()=>v.level,
  level(name){
   if(name===v.level||v.closed)return;const old=v.level;
   if(name==='off'){v.last=api.state();unlink();own.empty();own.off?.()}
   v.level=name;dress(name);own.dress?.();if(old==='off')own.start();else if(name!=='off')own.levelled?own.levelled(name):own.counter();
  },
  words(list){file.words=list;v.re=pattern(list);own.marks()},
  // The index holds another reading of the file: it is asked for again, at the place that is read.
  renew(){if(v.closed||v.level==='off')return;const level=v.level;api.level('off');v.failed=false;api.level(level)},
  next:()=>step(1),previous:()=>step(-1),
  matches(){const {at,count,more}=counted();return {at,count,all:!more}},
  zoom:how=>own.zoom(how),find,
  state:()=>own.stands()?told():v.last,
  place:()=>null,frame:()=>null,
  move(to){const at=own.stands()?own.place():null;to.replaceChildren(root);if(at)own.put(at)},
  focus:()=>scroll.focus({preventScroll:true}),
  pair(on){v.pair=on;if(on)own.tells();else own.differ(null)},differ:own.differ,
  close(){if(v.closed)return;v.closed=true;own.ends?.();unlink(own.gone!==false);own.empty();root.remove()},
 };
 // With what else the form can do for whoever shows it.
 const begin=more=>{Object.assign(api,more);dress(level);own.dress?.();if(level!=='off')own.start();return api};
 return {v,say,root,scroll,bar,note,id:()=>id,link,unlink,told,use,moved,jump,counted,step,find,field,show,api,begin};
};
}
