'use strict';
// The first or the found page as it looks, small and still: for the row of a result in the list.
{
const kit=FileView.kit,{shown,next,last,make,clamp,send,dots,teller,asks,pattern,found,marked,busy,picture,draws,slow,fair,mass,brief,LOOKS,looksIn,meet,builds}=kit;
const ROUNDS=100;
let bare=false;const covers=kind=>!bare&&shown.pages&&(builds(kind)||!!kit.sheetCover&&!!kit.sheets?.includes(kind));
// It is built unseen in a host that stands in the document; `ready` says when it can be shown.
// `failed` says whether asking again may help. Its helper goes back as soon as the page is there.
function drawnSmall(host,file,on={}){
 if(kit.sheetCover&&kit.sheets?.includes(file.kind))return kit.sheetCover(host,file,on);
 const id=next(),wide=file.wide||160,say=teller(on),fine=dots(),LATE=2500;
 let closed=false,done=false,page=1,head=null,paper=null,first=null,blocks=[],left=new Set(),late=0,resting=0,shows=false,meeting=null;
 const release=()=>{clearTimeout(late);clearTimeout(resting);meeting?.();paper?.close();paper=null;gone()};
 const fail=later=>{if(closed||done)return;done=true;release();say('failed',{later})};
 // One step of the work, in a turn of its own and never while somebody types.
 const calm=work=>{clearTimeout(resting);resting=setTimeout(()=>{if(closed||done)return;if(busy())return calm(work);work()},busy()?60:0)};
 const stand=image=>calm(()=>{
  clearTimeout(late);
  const [w,h]=image.size,s=wide/w,sheet=make('div','fvPage');sheet.append(image.element);sheet.style.setProperty('--scale',s);
  Object.assign(sheet.style,{width:wide+'px',height:h*s+'px'});host.replaceChildren(sheet);
  // Not laid out before its fonts are there, nor all that has to be made to fit at once.
  const steps=image.fitting();let rounds=0;
  (function go(){
   if(++rounds>ROUNDS)return fail(false);
   sheet.style.display='none';ready(looksIn(image.element),()=>calm(()=>{
    sheet.style.display='';if(!brief(()=>{const {done}=steps.next();if(done)sheet.getBoundingClientRect();return done}))return go();
    done=true;release();say('ready',{page,high:h*s});
   }));
  })();
 });
 const again=()=>calm(()=>stand(brief(()=>paper.show(0))));
 // The first sheet of a Word file is laid out here; the rest of its text is not waited for.
 function sheets(ready){
  if(closed||done||shows||ready<1)return;shows=true;calm(drawn);
 }
 function drawn(){
  first=brief(()=>paper.show(0));if(first.less)return fail(false);
  const some=[...first.wants].slice(0,24);for(const [n] of some)left.add(n);
  if(!left.size)return stand(first);
  send({op:'want',view:id,pages:some.map(([page,own])=>({page,width:clamp(Math.ceil(own*wide/first.size[0]*fine),8,1024)}))});
  late=setTimeout(again,LATE);
 }
 function pictured({page:n,picture:p}){
  if(!first||done||!left.delete(n))return;
  const put=(_,url)=>{if(closed||done)return;paper.pictures[n]=p&&{url,wide:p.wide,high:p.high};if(!left.size)again()};
  if(p)picture(p,put);else put();
 }
 const ready=(some,go)=>{if(some.length>LOOKS)return fail(false);meeting=meet(some,()=>{if(!closed&&!done)go()})};
 const lay=whole=>{
  const some=kit.paperStart(blocks,head,fair(),whole);if(!some)return;head.taken=true;if(some.heavy)return fail(false);
  ready(some.looks,()=>{
   paper=kit.paper(document.body,head,{busy:()=>busy()||shows,more:sheets,done(){if(!paper)return;if(some.cut&&paper.pages.length<2)return fail(false);sheets(paper.pages.length)},brief});
   paper.add(some.blocks);paper.end();
  });
 };
 const gone=asks(id,data=>{
  if(closed||done)return;
  if(data.op==='opened'&&data.paper){head=data.paper;if(slow.has([data.same,0].join()))return fail(false)}
  else if(data.op==='opened'){page=clamp(file.at?.page||1,1,data.sizes.length);if(slow.has([data.same,page-1].join()))return fail(false);send({op:'want',view:id,pages:[{page,width:clamp(Math.round(wide*fine),40,1024)}]})}
  else if(data.op==='piece'){if(!head.taken){blocks.push(...kit.paperTame(data.blocks,head));lay(false)}}
  else if(data.op==='beside'){if(!head.taken)lay(true)}
  else if(data.op==='picture')pictured(data);
  else if(data.op==='page'&&data.slide){if(mass(data.slide,fair()/2)>fair()/2)return fail(false);calm(()=>kit.built(data,undefined,brief).then(slide=>slide?stand(slide):fail(false)))}
  else fail(data.op==='failed'||data.op==='trouble');
 },{handle:file.handle,part:true});
 return {close(){if(closed)return;closed=true;release();host.replaceChildren()}};
}
// A small picture is drawn from the first word of its file until it stands in its row, long after its
// helper went back. Whichever way it is built, it takes its number at once.
function cover(host,file,on={}){
 const from=last()+1,held=[],free=()=>{for(const f of held.splice(0))f()},then=name=>x=>{try{on[name]?.(x)}finally{over=true;free()}};let over=false;
 const view=drawnSmall(host,file,{...on,ready:then('ready'),failed:then('failed')});
 if(!over)for(let id=from;id<=last();id++)held.push(draws(id));
 return {...view,close(){view.close();over=true;free()}};
}

// ---- a small sheet with the file's own lines, where no picture of it can be drawn
function small(host,file){
 const look=['code','script'].includes(file.kind)?'code':['table','sheet','csv','xlsx','ods'].includes(file.kind)?'table':'';
 const box=make('div','fvSmall'+(look?' '+look:'')),re=pattern(file.words);box.setAttribute('aria-hidden','true');
 for(const line of (file.lines||[]).slice(0,14)){
  const text=String(line).slice(0,200),p=make('p');marked(p,[[text]],{hits:found(text,re)});box.append(p);
 }
 host.replaceChildren(box);return {close(){box.remove()}};
}

Object.assign(FileView,{cover,covers,small,bare(){bare=true}});
}
