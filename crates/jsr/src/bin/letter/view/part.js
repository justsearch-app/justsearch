'use strict';
// The matching part of a page, still, as wide as its host: for the opened row of a result.
{
const kit=FileView.kit,{shown,next,make,clamp,send,dots,teller,asks,pattern,joined,found,picture,upright,inPicture,wordsOn,boxes,lights,lettersIn,notes,passageOn,shownIn,DEAR,slow,PRICE,heft,painted,WHOLE,PIECE,mass,LARGE,PAGED,BUILT,TEXTS,builds,leafOf}=kit;
const CLEAR=1.15;

// The column a box stands in, first: what the lines around it cover from side to side without a
// gap. After it the columns beside it.
function columns(words,[l,t,r,b]){
 const high=b-t,near=words.filter(w=>w.seen&&w.rect[3]>t-5*high&&w.rect[1]<b+5*high).map(w=>w.rect).sort((x,y)=>x[0]-y[0]);
 const runs=[];
 for(const w of near){const last=runs.at(-1);if(last&&w[0]<=last[1]+high*.7)last[1]=Math.max(last[1],w[2]);else runs.push([w[0],w[2]])}
 const own=runs.find(([a,c])=>a<=l+1&&c>=r-1)||[l,r];return [own,...runs.filter(([a,c])=>c<=own[0]||a>=own[1])];
}
// Longer lines above and below it, as far as they do not make the column much wider: no line
// that is shown ends in the middle, and another column stays out.
function whole(words,[a,c],from,to){
 const lines=[];
 for(const w of words)if(w.seen&&w.rect[3]>from&&w.rect[1]<to){
  const [l,t,r,b]=w.rect,last=lines.at(-1),high=b-t;
  if(last&&Math.abs((t+b)/2-last.mid)<high*.5&&l-last.r<=high*1.2&&l>=last.r-high)last.r=Math.max(last.r,r);else lines.push({l,r,mid:(t+b)/2});
 }
 const most=(c-a)*1.4;let left=a,right=c;
 for(const {l,r} of lines)if(l<c&&r>a){if(c-l<=most)left=Math.min(left,l);if(r-a<=most)right=Math.max(right,r)}
 return right-left<=most?[left,right]:[a,right];
}
// From where to where a page is shown in a row with `room` for it at its own size: the column of the match.
// One too narrow for the row brings the whole page, or as many whole columns beside it as can
// still be read there, the nearest first; and as much of the empty page around as fits.
function across([[a,c],...beside],lines,pad,end,room){
 const all=[Math.min(a,...lines.map(w=>w[0])),Math.max(c,...lines.map(w=>w[2]))],narrow=(c-a+2*pad)*LARGE<room;
 const clear=([l,r])=>(r-l+2*pad)*CLEAR<=room,near=([l,r])=>Math.max(l-c,a-r);
 if(narrow&&clear(all))[a,c]=all;
 else if(narrow)for(const [l,r] of beside.sort((x,y)=>near(x)-near(y))){const more=[Math.min(a,l),Math.max(c,r)];if(!clear(more))break;[a,c]=more}
 let left=Math.max(0,a-pad),right=Math.min(end,c+pad);const free=room/LARGE-(right-left);
 if(free>0){
  const before=Math.max(0,...lines.map(w=>w[2]).filter(r=>r<=a)),after=Math.min(end,...lines.map(w=>w[0]).filter(l=>l>=c));
  left=Math.max(Math.min(left,before),left-free/2);right=Math.min(Math.max(right,after),left+room/LARGE);left=Math.max(Math.min(left,before),right-room/LARGE);
 }
 return [left,right];
}
function part(host,file,on={}){
 if(kit.textPart&&TEXTS.includes(file.kind))return kit.textPart(host,builds(file.kind)||kit.sheets?.includes(file.kind)?{...file,built:true}:file,on);
 const id=next(),box=make('div','fvPart'),re=pattern(file.words);let same=null,closed=false,page=1,size=null,cut=null;
 let release=()=>{};const say=teller(on);
 const plain=()=>{release();box.remove();say('ready',{text:(file.lines||[]).join('\n')})};
 box.onclick=()=>say('open');
 host.replaceChildren(box);
 const instead=()=>{release();if(closed)return;box.remove();if(kit.textPart)inner=kit.textPart(host,{...file,built:true},on);else plain()};let inner=null;
 const wide=()=>host.clientWidth||600,fine=dots();
 function show(data,image){
  if(closed)return;
  if(data.slide){
   // It stands unseen for a moment, to measure its words.
   const slide=image,stage=make('div','fvPage');stage.style.cssText='visibility:hidden;width:'+slide.size[0]+'px;height:'+slide.size[1]+'px';stage.append(slide.element);box.append(stage);
   slide.fit();const words=slide.words().map(w=>({text:w.text,before:w.before,seen:!w.aside,rect:w.rect,edges:[],places:w.places,letters:w.letters})).concat(inPicture(data.read,slide.photo,slide.size));
   // What was found stands in its notes, or in nothing that is drawn.
   const all=joined(words),said=passageOn({...all,words},file.lines);
   if(!re||!said.length&&(notes(all,file.lines)||!found(all.text,re).some(m=>boxes(words,all.from,m).length)))return instead();
   data={words,read:[],width:slide.size[0],height:slide.size[1],slide:true};image=slide.element;
  }
  const up=data.slide?{data,image,k:0}:upright(data,image);data=up.data;image=up.image;if(up.k%2)size=[size[1],size[0]];
  const words=wordsOn(data),{text,from}=joined(words),p={words:words,text,from,w:data.width,h:data.height};
  const spans=found(text,re).map(m=>[boxes(p.words,from,m),m]).filter(([b])=>b.length),all=spans.map(([b])=>b),said=passageOn(p,file.lines);
  const at=shownIn(p,spans.map(([,m])=>m),all,file.lines,re),here=all[at]?.[0]||said[0];
  if(!here)return plain();
  const near=(file.height||340)/Math.min(wide()/p.w,1),own=columns(p.words,here).map(c=>whole(p.words,c,here[1]-near,here[3]+near)),pad=(here[3]-here[1])*.8;
  // Points of the page to pixels of the window: the column fills the host, but stays a page.
  const perPoint=p.w/size[0],most=file.height||340,seen=p.words.filter(w=>w.seen).map(w=>w.rect);
  const [left,right]=across(own,seen.filter(w=>w[3]>here[1]-near&&w[1]<here[3]+near),pad,p.w,wide()*perPoint),s=Math.min(wide()/(right-left),LARGE/perPoint);
  const low=Math.max(0,Math.min(...seen.map(w=>w[1]))-pad),end=Math.min(p.h,Math.max(...seen.map(w=>w[3]))+pad);
  const high=Math.min(most,(end-low)*s),top=clamp(here[1]*s-high*.35,low*s,Math.max(low*s,end*s-high));
  const sheet=make('div','fvPage');sheet.append(image);if(data.slide)sheet.style.setProperty('--scale',s);
  const marks=make('div','fvMarks');
  all.forEach((m,k)=>m.forEach(([l,t,r,b,dark])=>{const i=make('i',(k===at?'here':'')+(dark?' dark':''));Object.assign(i.style,{left:l/p.w*100+'%',top:t/p.h*100+'%',width:(r-l)/p.w*100+'%',height:(b-t)/p.h*100+'%'});marks.append(i)}));
  sheet.append(marks);
  Object.assign(sheet.style,{width:p.w*s+'px',height:p.h*s+'px',left:-Math.round(left*s)+'px',top:-Math.round(top)+'px'});
  box.style.width=Math.min(wide(),Math.round((right-left)*s))+'px';box.style.height=Math.round(high)+'px';box.replaceChildren(sheet);
  const lit=data.slide&&lights();if(lit){const own=spans.map(([,m])=>lettersIn(p.words,from,m));let i=0;own.forEach((rs,k)=>{for(const r of rs)lit.add(r);all[k].forEach(()=>marks.children[i++].classList.toggle('lit',rs.length>0))})}
  box.setAttribute('role','img');box.setAttribute('aria-label',leafOf(file.kind,page)+': '+text.slice(0,300));
  cut={scale:s*perPoint,left:Math.round(left*s),top:Math.round(top),width:p.w*s,height:p.h*s};
  release();say('ready',{page});if(data.slide)painted(most=>{if(most>DEAR)slow.set(slowly(),2)});
 }
 const slowly=()=>[same||file.handle,page-1].join();
 const receive=data=>{
  if(closed)return;
  if(data.op==='opened'){
   same=data.same;say('limits',data.limits);page=clamp(file.at?.page||1,1,data.sizes.length);size=data.sizes[page-1];
   // Drawn larger than the host, because its margins are cut and a column may fill it.
   send({op:'want',view:id,pages:[{page,width:clamp(Math.round(Math.min(wide()*1.9,size[0]*LARGE)*fine),40,3000)}]});
  }else if(data.op==='page'){if(data.error||data.slide&&(slow.has(slowly())||mass(data.slide,WHOLE)>WHOLE))instead();else if(data.slide)kit.built(data).then(slide=>slide&&heft(slide.element)<=PIECE&&slide.price<=2*PRICE?show(data,slide):instead());else picture(data,image=>show(data,image))}
  else if(data.op==='words')instead();
  else if(data.op==='trouble'){release();box.remove();say('trouble',{why:data.why})}
  else if(data.op==='failed')plain();
 };
 if(PAGED.includes(file.kind)||BUILT.includes(file.kind)&&shown.pages)release=asks(id,receive,{handle:file.handle,part:true});
 else queueMicrotask(()=>{if(!closed)plain()});
 // Where the whole page would stand of which the box shows a part.
 const place=()=>{if(inner)return inner.place?.()||null;if(!cut||closed)return null;const r=box.getBoundingClientRect();return {...cut,page,left:r.left-cut.left,top:r.top-cut.top}};
 return {place,close(){if(closed)return;closed=true;release();box.remove();inner?.close()}};
}

FileView.part=part;
}
