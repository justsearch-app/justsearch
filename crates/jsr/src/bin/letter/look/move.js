'use strict';
// All movement of the window. What travels is a Body: it follows its aim like something carried, sets out gently and
// comes to rest without swinging. A new aim may come at any moment; it goes on from where it is, as fast as it is just
// then, and what the hand takes stands still at once. Surfaces that open where they stand are styles (--pace-open).
// Owner: shared.
const Move=(()=>{
 // Something that hardly changes its place, something that crosses the window (so many pixels), several one after
 // another from the first to the last. A movement goes by the clock: on a slow computer it has fewer pictures and ends
 // no later. Only one short hold-up is waited for, HOLD in all: what a picture takes beyond STEP.
 const NEAR=380,FAR=680,LONG=1000,WAVE=120,STEP=50,HOLD=120,FADE=130;
 const clock=()=>({last:performance.now(),spare:HOLD});
 const passed=(c,now)=>{const ms=Math.max(0,now-c.last),held=Math.min(c.spare,Math.max(0,ms-STEP));c.last=Math.max(c.last,now);c.spare-=held;return ms-held};
 // The one question about less movement. In a window nobody sees nothing travels either.
 const calm=()=>matchMedia('(prefers-reduced-motion:reduce)').matches||document.hidden===true;
 const time=d=>NEAR+(FAR-NEAR)*Math.min(1,Math.abs(d)/LONG);
 // What two boxes {x,y,w,h} are apart: the edge with the longest way.
 const apart=(a,b)=>Math.max(Math.abs(a.x-b.x),Math.abs(a.y-b.y),Math.abs(a.x+a.w-b.x-b.w),Math.abs(a.y+a.h-b.y-b.h));
 const wave=(i,n)=>n>1?WAVE*i/(n-1):0;

 // One step of a spring that does not swing, exact for any length of the step.
 const pull=(s,to,w,dt)=>{const d=s.x-to,j=s.v+w*d,e=Math.exp(-w*dt);s.x=to+(d+j*dt)*e;s.v=(s.v-w*j*dt)*e};
 // So fast it has arrived (99 of 100) after one second: the aim itself is drawn, and the thing follows it.
 const FULL=10.05;
 // How near is there: a share, an opacity and a scale are small numbers, a place is counted in pixels.
 const fine=k=>k==='z'?.0015:k==='p'||k==='o'?.01:.6;
 const live=new Set();let raf=0;
 class Body{
  constructor(at,draw){this.c={};for(const k in at)this.c[k]={x:at[k],v:0,to:at[k],m:{x:at[k],v:0},ms:NEAR};this.draw=draw;this.wait=0;this.aim=this.done=null}
  get at(){const o={};for(const k in this.c)o[k]=this.c[k].x;return o}
  get goal(){const o={};for(const k in this.c)o[k]=this.c[k].to;return o}
  get moving(){return live.has(this)}
  // It stands there at once: what the hand drags, or what never travelled.
  set(at){this.stop();for(const k in this.c)if(k in at){const c=this.c[k];c.x=c.to=c.m.x=at[k];c.v=c.m.v=0}this.draw(this.at)}
  // Its place was changed by something else while it lay still: it sets out from there next time.
  from(at){if(!this.moving)for(const k in at){const c=this.c[k];c.x=c.to=c.m.x=at[k];c.v=c.m.v=0}return this}
  // It stays where it is just now.
  stop(){live.delete(this);this.aim=this.done=null;this.wait=0;for(const k in this.c){const c=this.c[k];c.to=c.m.x=c.x;c.v=c.m.v=0}}
  // aim: values, or a function that says them anew for each picture. ms: how long, else by the longest way.
  // fail: what clears up after an error on the way, else `done`.
  go(aim,{ms,wait=0,done=null,fail=null}={}){
   // An aim may say more than it has, such as the place of the bar: only its own values count.
   const own=o=>Object.fromEntries(Object.entries(o).filter(([k])=>k in this.c)),now=()=>own(typeof aim==='function'?aim():aim),to=now(),fresh=!live.has(this);
   if(calm()){this.set(to);done?.();return this}
   const T=this.T=ms??time(Math.max(0,...Object.keys(to).filter(k=>fine(k)>.5).map(k=>to[k]-this.c[k].x).map(Math.abs)));
   for(const k in to){const c=this.c[k];c.to=to[k];c.ms=T;if(fresh)c.m={x:c.x,v:c.v}}
   this.aim=typeof aim==='function'?now:null;this.done=done;this.fail=fail;this.wait=wait;this.spent=0;if(fresh)this.clock=clock();live.add(this);
   raf||=requestAnimationFrame(frame);return this;
  }
  // The ground under it was moved: it goes along and keeps its own way.
  shift(by){for(const k in by){const c=this.c[k];c.x+=by[k];c.to+=by[k];c.m.x+=by[k]}}
  // It stands where it was going, and what follows its arrival happens.
  finish(){if(!live.has(this))return;const to=this.aim?this.aim():this.goal,done=this.done;this.set(to);done?.()}
  tick(ms){
   if(this.wait>0){this.wait-=ms;if(this.wait>0)return false;ms=-this.wait}
   if(this.aim){const to=this.aim();for(const k in to)this.c[k].to=to[k]}
   // An aim that never rests is not followed for ever.
   this.spent+=ms;if(this.spent>this.T*1.6)return true;
   let rest=true;
   for(const k in this.c){const c=this.c[k],w=FULL*1000/c.ms;pull(c.m,c.to,w,ms/1000);pull(c,c.m.x,w,ms/1000);if(Math.abs(c.x-c.to)>fine(k)||Math.abs(c.v)>fine(k)*30)rest=false}
   return rest;
  }
 }
 function frame(now){
  const there=[];
  // One that fails ends alone and says so once in the console; the others go on.
  const each=(all,f)=>{for(const b of all)try{f(b)}catch(e){const over=b.fail||b.done;b.stop();setTimeout(()=>{throw e},0);try{over?.()}catch{}}};
  each([...live],b=>{if(live.has(b))if(b.tick(passed(b.clock,now)))there.push(b);else b.draw(b.at)});
  each(there,b=>b.finish());
  raf=live.size?requestAnimationFrame(frame):0;
 }

 // What comes or goes without travelling. It also fades for who asked for less movement, only that.
 const fade=(node,on=true,ms=FADE)=>{const f=node?.animate?.([{opacity:on?0:1},{opacity:on?1:0}],{duration:ms,easing:'ease-out'});return f||null};

 // One share from 0 to 1 that all of a surface hangs on (the part under a row). A new one finishes the one before.
 const OPEN=620,SHORT=300;let running=null;
 function spring(t){
  if(t<=0)return 0;if(t>=1)return 1;
  const z=.88,w=7.2,d=w*Math.sqrt(1-z*z);
  return 1-Math.exp(-z*w*t)*(Math.cos(d*t)+z*w/d*Math.sin(d*t));
 }
 // What starts only because this one ended is over at once too.
 const finish=()=>{while(running)running()};
 function run(draw,done,ms=OPEN){
  finish();
  if(calm()||!ms){draw(1);done();return}
  let on=true,gone=0;const own=clock();
  const end=()=>{if(!on)return;on=false;running=null;draw(1);done()};
  const tick=now=>{if(!on)return;gone+=passed(own,now);if(gone>=ms){end();return}draw(spring(gone/ms));requestAnimationFrame(tick)};
  running=end;draw(0);requestAnimationFrame(tick);
 }
 const mix=(a,b,p)=>a+(b-a)*p;
 // Something that is drawn anew for many reasons: at once, and after that no more than once for each picture.
 const often=draw=>{let due=0,more=false;const now=()=>{if(due){more=true;return}due=requestAnimationFrame(()=>{due=0;if(more){more=false;now()}});draw()};return now};
 const mixBox=(a,b,p)=>({x:mix(a.x,b.x,p),y:mix(a.y,b.y,p),w:mix(a.w,b.w,p),h:mix(a.h,b.h,p)});
 return {Body,calm,time,apart,wave,often,fade,run,finish,running:()=>!!running,mix,mixBox,LONG:OPEN,SHORT};
})();
