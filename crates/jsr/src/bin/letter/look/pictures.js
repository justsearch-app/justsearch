'use strict';
// Asking for the small pictures of the results: which are lacking, in sight and in what size, when they
// are asked for, again after a failure, and where one goes that came. Those kept are in look/covers.js.
// The small pictures of the results in sight, each of a ticket and an exact page.
const pages={asked:new Set(),id:0,timer:null,rest:0,signature:''};
// None is asked for so soon after a letter typed or a movement of the list: what stands there may be
// gone with the next. Results that stand still, and answers that add to them, wait for nothing else.
const TYPING=200,PASSING=105;
const restPages=ms=>{pages.rest=Math.max(pages.rest,performance.now()+ms)};
const drawable=row=>['pdf','picture','video'].includes(row?.kind);
const viewKey=q=>JSON.stringify([q.ticket,q.page,q.small]);
function forgetPages(){
 clearTimeout(pages.timer);
 pages.id=++request;pages.signature='';pages.asked.clear();
 send({kind:'preview',id:pages.id,jobs:[]});
}
function previewJobs(){
 const jobs=[];
 if(!look.previews)return jobs;
 const part=Opened.job();if(part)jobs.push(part);
 jobs.push(...smallJobs());
 return jobs;
}
function schedulePictures(now=false){
 clearTimeout(pages.timer);
 pages.timer=setTimeout(()=>{
   const jobs=previewJobs();
   const signature=jobs.map(viewKey).join('|');
   if(signature===pages.signature)return;
   const renew=!pages.signature;pages.signature=signature;
   // Asking anew drops what is being drawn. While all that is missing is already on its way, the
   // page being read would only begin again.
   if(!renew&&jobs.length&&jobs.every(job=>pages.asked.has(viewKey(job))))return;
   pages.asked=new Set(jobs.map(viewKey));restPages(PASSING);
   send({kind:'preview',id:pages.id=++request,jobs});
 },now?0:Math.max(0,pages.rest-performance.now()));
}
hear('preview',getPicture);
function getPicture(data){
 if(data.id!==pages.id)return;
 pages.asked.delete(viewKey(data));
 if(look.previews)showSmall(data);
}
function imageOf(data){
 const image=make('img');
 // Drawn with the list it stands in, not a moment later.
 image.alt='';image.draggable=false;image.decoding='sync';
 image.src='data:image/png;base64,'+data.image.png;
 return image;
}
const sizeOf=i=>i<list.tiles?'tile':'thumb';
function smallJob(row,size){
 const page=size!=='tile'&&row.kind==='pdf'&&row.found_by!=='name'?evidence(row).src?.page:1;
 return {ticket:row.ticket,page:Number.isSafeInteger(page)&&page>0?page:1,small:size};
}
// A photo or video found by its name has no version: the day it changed tells its states apart.
const stateOf=row=>row.file.version??row.changed??row.ticket;
function smallKey(row,size){
 return JSON.stringify([row.file.identity,stateOf(row),row.frame||smallJob(row,size).page,size]);
}
// The places in sight, from the top; none while no picture belongs there.
function inSight(){
 if(!look.previews||!list.floor||list.previous)return [];
 const top=withoutGap(results.scrollTop),bottom=top+(results.clientHeight||0);
 return [...list.mounted.keys()].sort((a,b)=>a-b).filter(i=>plainTop(i)<bottom&&underRow(i)>top);
}
function smallJobs(){
 const lacks=i=>{const it=Covers.get(smallKey(list.rows[i],sizeOf(i)));return !it||it.at<=performance.now()};
 return inSight().filter(i=>drawable(list.rows[i])&&lacks(i)).slice(0,48).map(i=>smallJob(list.rows[i],sizeOf(i)));
}
// Asked for again after a while, each time later. Asking anew drops what is being drawn, so the others
// come first. One that failed each time so far waits for the list to be drawn again: a page that always
// takes too long would keep the computer busy each minute, for as long as the window stands open.
const AGAIN=[1500,4000,10000,30000,60000];
function tryAgain(key){
 const n=Covers.get(key)?.n??0,wait=AGAIN[Math.min(n,AGAIN.length-1)];
 Covers.keep(key,{n:n+1,at:performance.now()+wait});
 if(n>=AGAIN.length){if(!pages.asked.size)pages.signature='';return}
 const ask=()=>{if(pages.asked.size)setTimeout(ask,AGAIN[0]);else{pages.signature='';schedulePictures()}};
 setTimeout(ask,wait+5);
}
function showSmall(data){
 if(data.small==='part'){Opened.picture(data);return}
 const i=list.rows.findIndex(r=>r.ticket===data.ticket),row=list.rows[i];
 if(!row||sizeOf(i)!==data.small)return;
 resaid(row,data);if(data.state)became(row,data.state);
 // What the file is not the reason of may be over in a moment.
 const key=smallKey(row,data.small);
 if(data.error&&!data.lost)tryAgain(key);else Covers.keep(key,data);
 const face=list.mounted.get(i)?.querySelector('.face');
 if(face&&data.image)face.replaceWith(pictureFace(data,row.kind==='video'));
 else if(face&&data.small==='tile'&&data.lost)face.replaceWith(lostFace(row,data));
}
