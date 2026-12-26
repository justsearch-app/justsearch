'use strict';
// How what is drawn looks: strokes, shapes and typed words in a layer over a page or over the ground of the Space.
// On a page all is told in ten-thousandths of its width as it stands in the file, on the ground in tenths of a point
// (crates/settings/src/spaces/drawn.rs). What a page shows of itself is never touched. Owner: drawing.
window.Ink=(()=>{
 const PAGE=1e4,TENTH=.1,LINE=1.3,BASE=1.014,made=new WeakMap(),{bounds,trace,head,outline,path,away}=Shapes;
 const points=one=>Array.from({length:one.at.length/2},(_,i)=>[one.at[2*i],one.at[2*i+1],...(one.press?.length?[one.press[i]/100]:[])]);
 // What was worked out of one is kept as long as it is.
 const once=(one,what,work)=>{let all=made.get(one);if(!all)made.set(one,all={});return all[what]??=work()};

 // ---- typed words: broken into lines here, so that they stand the same on a card and on the page
 let ruler=null;
 function width(text){ruler??=document.createElement('canvas').getContext?.('2d')||{measureText:t=>({width:t.length*55})};ruler.font='500 100px Inter,system-ui,sans-serif';return ruler.measureText(text).width/100}
 function broken(text,most){
  const out=[];
  for(const part of text.split('\n')){
   let line='';
   for(let piece of part.match(/\s*\S+|\s+$/gu)||['']){
    if(!line||width(line+piece)<=most){if(line||width(piece)<=most){line+=piece;continue}}
    else{out.push(line);line='';piece=piece.trimStart()}
    // A word wider than the line goes on in the next one.
    for(const c of piece){if(line&&width(line+c)>most){out.push(line);line=''}line+=c}
   }
   out.push(line);
  }
  return out;
 }
 const lines=one=>once(one,'lines',()=>broken(one.text,one.most?one.most/one.wide+.01:1/0));
 const sizeOf=one=>once(one,'size',()=>({w:Math.max(.5,...lines(one).map(width))*one.wide,h:lines(one).length*LINE*one.wide}));
 // The four corners of a text on its page: it is read upright the way the page lay when it was typed.
 function corners(one){
  const [x,y]=one.at,{w,h}=sizeOf(one),a=-(one.turn||0)*Math.PI/2,c=Math.round(Math.cos(a)),s=Math.round(Math.sin(a));
  return [[0,0],[w,0],[w,h],[0,h]].map(([u,v])=>[x+u*c-v*s,y+u*s+v*c]);
 }

 // ---- where one is, to touch it
 const track=one=>once(one,'track',()=>one.kind==='text'?[...corners(one),one.at.slice(0,2)]:one.kind==='arrow'?(p=>{const [a,b]=head(p,one.wide);return [...p,a,p[1],b]})(points(one)):trace(one.kind,points(one)));
 const box=one=>once(one,'box',()=>{const b=bounds(track(one)),by=one.kind==='text'?0:one.wide/2;return {x:b.x-by,y:b.y-by,w:b.w+2*by,h:b.h+2*by}});
 function touches(one,q,by){
  const b=box(one);if(q[0]<b.x-by||q[1]<b.y-by||q[0]>b.x+b.w+by||q[1]>b.y+b.h+by)return false;
  return one.kind==='text'||away(q,track(one))<=by+one.wide/2;
 }

 // ---- drawn
 function shape(one){
  if(one.kind==='text'){
   const t=svg('text',{class:'ink'+one.ink,'font-size':one.wide,transform:'translate('+one.at+')'+(one.turn?' rotate('+-90*one.turn+')':'')});
   lines(one).forEach((line,i)=>{const s=svg('tspan',{x:0,y:Math.round((BASE+i*LINE)*one.wide)});s.textContent=line;t.append(s)});return t;
  }
  const full=one.kind==='free'&&!one.light;
  return svg('path',{class:'ink'+one.ink+(full?' full':''),d:once(one,'d',()=>full?outline(points(one),one.wide):path(one.kind,points(one),one.wide)),...(full?{}:{'stroke-width':one.wide})});
 }
 // The highlighter lies below the pen, each in a picture of its own: only that one colours what is under it.
 const sheets=(list,attrs,way)=>[true,false].flatMap(light=>{
  const some=list.filter(one=>!!one.light===light);if(!some.length)return [];
  const s=svg('svg',{class:light?'inkLight':'inkPen',...attrs}),g=svg('g',way?{transform:way}:{});if(light)s.setAttribute('aria-hidden','true');g.append(...some.map(shape));s.append(g);return [s];
 });
 // Over a page. turn: how often it is shown turned to the right; ratio: how high it is for its width, as it stands in the file.
 function page(list,{turn=0,ratio=1}){
  const h=PAGE*ratio,way=['','matrix(0 1 -1 0 '+h+' 0)','matrix(-1 0 0 -1 '+PAGE+' '+h+')','matrix(0 -1 1 0 0 '+PAGE+')'][turn];
  const layer=make('div','ink asLight');layer.append(...sheets(list,{viewBox:'0 0 '+(turn%2?h+' '+PAGE:PAGE+' '+h),preserveAspectRatio:'none'},way));return layer;
 }
 // Where each lies on a page as it is shown, in shares of it: [left,top,right,bottom]. ratio: of the page as it is shown.
 function lie(list,{turn=0,ratio=1}){
  const w=turn%2?PAGE*(1/ratio):PAGE,h=turn%2?PAGE:PAGE*ratio;
  return list.map(one=>{const b=box(one),[l,t,r,d]=[b.x,b.y,b.x+b.w,b.y+b.h],[a,c,e,g]=[[l,t,r,d],[w-d,l,w-t,r],[w-r,h-d,w-l,h-t],[t,h-r,d,h-l]][turn];return [a/w,c/h,e/w,g/h]});
 }
 // On the ground of a Space, in its measure.
 const ground=(layer,list)=>layer.replaceChildren(...sheets(list,{},'scale('+TENTH+')'));
 const same=(a,b)=>a.id===b.id&&['kind','page','ink','wide','word','most'].every(k=>(a[k]??null)===(b[k]??null))&&!!a.light===!!b.light&&(a.text||'')===(b.text||'')&&(a.turn||0)===(b.turn||0)
  &&['at','press'].every(k=>(a[k]?.length||0)===(b[k]?.length||0)&&(a[k]||[]).every((v,i)=>v===b[k][i]));
 // Told once more what is here already: the same ones stay, with all that was worked out of them.
 function taken(now,had){if(!had?.length)return now;const by=new Map(had.map(one=>[one.id,one]));return now.map(one=>{const old=by.get(one.id);return old&&same(old,one)?old:one})}
 return {PAGE,LINE,page,lie,ground,points,box,touches,broken,width,taken,same};
})();
