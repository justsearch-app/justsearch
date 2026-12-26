'use strict';
// What a stroke of the hand is made of, and what it was meant to be: a line, an arrow, an oval, a box, a triangle, a curve,
// or just what it is. Points are [x,y], of a stroke with its thickness as a third, a share of how thick it is as a whole.
// Nothing here knows of a page or a Space. Owner: drawing.
const Shapes=(()=>{
 const dist=(a,b)=>Math.hypot(a[0]-b[0],a[1]-b[1]),mix=(a,b,t)=>a+(b-a)*t;
 const long=p=>{let s=0;for(let i=1;i<p.length;i++)s+=dist(p[i],p[i-1]);return s};
 function bounds(p){let a=1/0,b=1/0,c=-1/0,d=-1/0;for(const [x,y] of p){a=Math.min(a,x);b=Math.min(b,y);c=Math.max(c,x);d=Math.max(d,y)}return {x:a,y:b,w:c-a,h:d-b}}
 // As many points as asked, evenly along the way.
 function even(p,n){
  const step=long(p)/(n-1)||1,out=[p[0]];let gone=0,a=p[0];
  for(let i=1;i<p.length;){
   const s=dist(a,p[i]);
   if(gone+s>=step&&s>0){const t=(step-gone)/s;a=[mix(a[0],p[i][0],t),mix(a[1],p[i][1],t)];out.push(a);gone=0}else{gone+=s;a=p[i];i++}
  }
  while(out.length<n)out.push(p.at(-1));return out.slice(0,n);
 }
 function near(q,a,b){const x=b[0]-a[0],y=b[1]-a[1],t=clamp(((q[0]-a[0])*x+(q[1]-a[1])*y)/(x*x+y*y||1),0,1);return Math.hypot(q[0]-a[0]-t*x,q[1]-a[1]-t*y)}
 function away(q,line){if(line.length<2)return dist(q,line[0]);let least=1/0;for(let i=1;i<line.length;i++)least=Math.min(least,near(q,line[i-1],line[i]));return least}
 const off=(p,line)=>p.reduce((s,q)=>s+away(q,line),0)/p.length;

 // ---- the outline of a kind as points: to look at, to touch, and for a stroke to turn into
 const CLOSED=['rect','tri','oval'];
 function trace(kind,p){
  if(kind==='rect'||kind==='tri')return [...p,p[0]];
  if(kind==='oval'){const [c,a,b]=p;return Array.from({length:65},(_,i)=>{const t=i/32*Math.PI,u=Math.cos(t),v=Math.sin(t);return [0,1].map(k=>c[k]+(a[k]-c[k])*u+(b[k]-c[k])*v)})}
  if(kind==='curve')return Array.from({length:41},(_,i)=>{const t=i/40,s=1-t;return [0,1].map(k=>s*s*s*p[0][k]+3*s*s*t*p[1][k]+3*s*t*t*p[2][k]+t*t*t*p[3][k])});
  return p;
 }
 function head([a,b],wide){const to=Math.atan2(b[1]-a[1],b[0]-a[0]),l=Math.min(wide*6.5,dist(a,b)*.5);return [-1,1].map(s=>[b[0]-l*Math.cos(to+s*.5),b[1]-l*Math.sin(to+s*.5)])}

 // ---- what a stroke was meant to be
 function turned(p,by){const c=Math.cos(by),s=Math.sin(by),b=bounds(p.map(([x,y])=>[x*c+y*s,y*c-x*s]));return {...b,back:(x,y)=>[x*c-y*s,x*s+y*c]}}
 function box(p){
  let best=null;for(let d=-45;d<45;d+=3){const b=turned(p,d*Math.PI/180);if(!best||b.w*b.h<best.w*best.h)best=b}
  const {x,y,w,h,back}=best;return [back(x,y),back(x+w,y),back(x+w,y+h),back(x,y+h)];
 }
 // Only once it is known to be a box: nearly upright becomes upright, nearly as high as wide a square.
 function tidy(q){
  const c=[0,1].map(k=>(q[0][k]+q[2][k])/2);let w=dist(q[0],q[1]),h=dist(q[1],q[2]),a=Math.atan2(q[1][1]-q[0][1],q[1][0]-q[0][0]);
  if(Math.min(w,h)/Math.max(w,h)>.9)w=h=(w+h)/2;if(Math.abs(a)<=Math.PI/18)a=0;
  const u=Math.cos(a)/2,v=Math.sin(a)/2;return [[-w,-h],[w,-h],[w,h],[-w,h]].map(([x,y])=>[c[0]+x*u-y*v,c[1]+x*v+y*u]);
 }
 function oval(p){
  const at=a=>{const b=turned(p,a),x=b.x+b.w/2,y=b.y+b.h/2;let r=b.w/2,q=b.h/2;if(Math.min(r,q)/Math.max(r,q)>.86)r=q=(r+q)/2;return [b.back(x,y),b.back(x+r,y),b.back(x,y+q)]};
  const mid=[0,1].map(k=>p.reduce((s,q)=>s+q[k],0)/p.length);let xx=0,yy=0,xy=0;for(const [x,y] of p){xx+=(x-mid[0])**2;yy+=(y-mid[1])**2;xy+=(x-mid[0])*(y-mid[1])}
  const flat=at(0),lean=at(.5*Math.atan2(2*xy,xx-yy));return off(p,trace('oval',lean))<off(p,trace('oval',flat))*.6?lean:flat;
 }
 function triangle(p){
  let best=null,most=0;const q=p.filter((_,i)=>i%2===0);
  for(let i=0;i<q.length;i++)for(let j=i+1;j<q.length;j++)for(let k=j+1;k<q.length;k++){
   const size=Math.abs((q[j][0]-q[i][0])*(q[k][1]-q[i][1])-(q[k][0]-q[i][0])*(q[j][1]-q[i][1]));if(size>most){most=size;best=[q[i],q[j],q[k]]}
  }
  if(!best)return null;best=best.map(v=>[...v]);
  for(const [i,j] of [[0,1],[1,2],[2,0]])if(Math.abs(best[i][1]-best[j][1])<Math.abs(best[i][0]-best[j][0])*.14)best[i][1]=best[j][1]=(best[i][1]+best[j][1])/2;
  return best;
 }
 // Nearly level or upright becomes so.
 function level(a,b,by=5){const w=Math.atan2(b[1]-a[1],b[0]-a[0]),q=Math.round(w/(Math.PI/2))*Math.PI/2,l=dist(a,b);return Math.abs(w-q)<by*Math.PI/180?[a[0]+Math.cos(q)*l,a[1]+Math.sin(q)*l]:b}
 // The least squares, by how far along the stroke each point is.
 function curve(p){
  const all=long(p)||1,s=p[0],e=p.at(-1),X=[0,0],Y=[0,0];let d=0,A=0,B=0,C=0;
  p.forEach((q,i)=>{if(i)d+=dist(q,p[i-1]);const t=d/all,u=1-t,b=3*u*u*t,c=3*u*t*t;A+=b*b;B+=b*c;C+=c*c;for(const k of [0,1]){const r=q[k]-u*u*u*s[k]-t*t*t*e[k];X[k]+=b*r;Y[k]+=c*r}});
  const D=A*C-B*B;return Math.abs(D)<1e-9?null:[s,[0,1].map(k=>(X[k]*C-Y[k]*B)/D),[0,1].map(k=>(Y[k]*A-X[k]*B)/D),e];
 }
 // null: it stays as it was drawn.
 function meant(raw){
  if(raw.length<5||long(raw)<26)return null;
  let p=even(raw,64);for(let n=0;n<2;n++)p=p.map((q,i)=>i&&i<63?[0,1].map(k=>(p[i-1][k]+2*q[k]+p[i+1][k])/4):q);
  const all=long(p),b=bounds(p),D=Math.hypot(b.w,b.h),s=p[0],e=p[63],across=dist(s,e);
  if(across>all*.9&&off(p,[s,e])<D*.04)return {kind:'line',pts:[s,level(s,e)]};
  // An arrow in one stroke: a shaft, and a short way back at its tip.
  const far=p.map(q=>dist(s,q)),most=Math.max(...far),t=Math.max(0,far.findIndex((d,i)=>d>most*.86&&[1,2,3,4].every(k=>i+k>63||far[i+k]<=d)));
  const shaft=dist(s,p[t]),upto=long(p.slice(0,t+1));
  if(t>15&&t<61&&shaft>upto*.86&&all-upto>shaft*.07&&p.slice(t).every(q=>dist(q,p[t])<shaft*.48)&&across>shaft*.5)return {kind:'arrow',pts:[s,level(s,p[t])]};
  let gap=1/0;for(let i=0;i<12;i++)for(let j=52;j<64;j++)gap=Math.min(gap,dist(p[i],p[j]));
  if(gap<all*.12&&Math.min(b.w,b.h)>D*.1){
   const tri=triangle(p),fits=[['oval',oval(p)],['rect',box(p)],...(tri?[['tri',tri]]:[])].map(([kind,pts])=>({kind,pts,miss:(off(p,trace(kind,pts))+off(even(trace(kind,pts),40),p))/2/D})).sort((x,y)=>x.miss-y.miss)[0];
   // Close to it as a whole, and nowhere far from it: a star is no triangle.
   const far=Math.max(...p.map(q=>away(q,trace(fits.kind,fits.pts))));
   return fits.miss>=.045||far>=D*.14?null:{kind:fits.kind,pts:fits.kind==='rect'?tidy(fits.pts):fits.pts};
  }
  let bend=0;for(let i=4;i<60;i++){const a=Math.atan2(p[i][1]-p[i-4][1],p[i][0]-p[i-4][0]),c=Math.atan2(p[i+3][1]-p[i][1],p[i+3][0]-p[i][0]);bend=Math.max(bend,Math.abs(Math.atan2(Math.sin(c-a),Math.cos(c-a))))}
  const c=curve(p);return c&&bend<1.1&&off(p,trace('curve',c))<all*.017?{kind:'curve',pts:c}:null;
 }
 // Even in itself, as Shift makes it elsewhere: a circle, a square, a line in steps of 45 degrees.
 function regular({kind,pts}){
  if(kind==='line'||kind==='arrow'){const [a,b]=pts,l=dist(a,b),q=Math.round(Math.atan2(b[1]-a[1],b[0]-a[0])/(Math.PI/4))*Math.PI/4;return {kind,pts:[a,[a[0]+Math.cos(q)*l,a[1]+Math.sin(q)*l]]}}
  if(kind==='oval'){const [c,a,b]=pts,r=(dist(c,a)+dist(c,b))/2;return {kind,pts:[c,[c[0]+r,c[1]],[c[0],c[1]+r]]}}
  if(kind==='rect'){const b=bounds(pts),m=(b.w+b.h)/2,x=b.x+(b.w-m)/2,y=b.y+(b.h-m)/2;return {kind,pts:[[x,y],[x+m,y],[x+m,y+m],[x,y+m]]}}
  return {kind,pts};
 }

 // ---- how a stroke lies on the paper
 // Out of what the hand did: a little steadier, thinner where it was quick or hardly pressed (press 0 to 1, where a pen
 // says so), and pointed at both ends.
 function settle(raw,wide){
  if(raw.length<2)return [[raw[0][0],raw[0][1],1]];
  const q=[raw[0]];for(let i=1;i<raw.length;i++){const a=q.at(-1);q.push([mix(a[0],raw[i][0],.6),mix(a[1],raw[i][1],.6),raw[i][2]])}q.push(raw.at(-1));
  let was=.75;return q.map(([x,y,press],i)=>{
   const speed=dist(q[Math.max(0,i-1)],q[Math.min(q.length-1,i+1)]),end=Math.min(1,(i+1)/3,(q.length-i)/3),want=press!=null?.45+1.25*press:1.1-.4*Math.min(speed/(wide*9),1);
   was+=(want-was)*.35;return [x,y,was*(.45+.55*end)];
  });
 }
 // No more points than it takes: nothing of it moves, or gets thicker or thinner, by more than `by`.
 function thin(p,by,wide,most){
  for(;;by*=1.6){
   const keep=new Uint8Array(p.length),todo=[[0,p.length-1]];keep[0]=keep[p.length-1]=1;
   while(todo.length){
    const [a,b]=todo.pop();let far=by,at=-1;const A=p[a],B=p[b],l=dist(A,B);
    for(let i=a+1;i<b;i++){const t=l?clamp(dist(A,p[i])/l,0,1):0,d=Math.max(near(p[i],A,B),Math.abs((p[i][2]??1)-mix(A[2]??1,B[2]??1,t))*wide/2);if(d>far){far=d;at=i}}
    if(at>0){keep[at]=1;todo.push([a,at],[at,b])}
   }
   const out=p.filter((_,i)=>keep[i]);if(out.length<=most)return out;
  }
 }
 const num=v=>String(Math.round(v*10)/10),spot=q=>num(q[0])+' '+num(q[1]);
 const poly=(p,close)=>'M'+p.map(spot).join('L')+(close?'Z':'');
 // Its two edges, as one filled shape.
 function outline(p,wide){
  if(p.length<2){const r=num(wide*.62),[x,y]=p[0];return 'M'+num(x-wide*.62)+' '+num(y)+'a'+r+' '+r+' 0 1 0 '+num(wide*1.24)+' 0a'+r+' '+r+' 0 1 0 -'+num(wide*1.24)+' 0Z'}
  const left=[],right=[];
  for(let i=0;i<p.length;i++){
   const a=p[Math.max(0,i-1)],b=p[Math.min(p.length-1,i+1)],n=dist(a,b)||1,t=wide*(p[i][2]??1)/2,x=(a[1]-b[1])/n*t,y=(b[0]-a[0])/n*t;
   left.push([p[i][0]+x,p[i][1]+y]);right.push([p[i][0]-x,p[i][1]-y]);
  }
  const all=[...left,...right.reverse()];let d='M'+spot(all[0]);
  for(let i=1;i<all.length;i++){const m=all[(i+1)%all.length];d+='Q'+spot(all[i])+' '+num((all[i][0]+m[0])/2)+' '+num((all[i][1]+m[1])/2)}
  return d+'Z';
 }
 // The line of a shape, or of the highlighter, whose strokes are as thick everywhere.
 const path=(kind,pts,wide)=>kind==='arrow'?poly(pts)+(([a,b])=>poly([a,pts[1],b]))(head(pts,wide)):poly(trace(kind,pts),CLOSED.includes(kind));
 return {dist,long,bounds,even,away,trace,head,meant,regular,settle,thin,outline,path};
})();
