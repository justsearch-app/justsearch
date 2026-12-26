'use strict';
// A Word file as it looks on paper. The native side says what every paragraph, table and picture
// looks like and how large a sheet is; where lines and pages end is found here, with the fonts of
// this computer. The text is set once, out of sight, piece by piece; a page shows a part of it.
{
const {make,clamp,tone}=FileView.kit,{LONG,BOX,HEAD,TABLE,weigh,load,held}=FileView.kit.pieces,{NARROW,px,lineOf,numbered,mute,setter,tabs,linesOf}=FileView.kit.type;
// Blocks set at once, and fewer for a picture nobody asked for.
const PIECE=120,FEW=4,SLICE=12,SPILL=24,
 // Sheets of one file; the rest of an endless one is left out.
 SHEETS=6000,
 // How much is said in the boxes of a sheet, against what it costs to paint them.
 MASS=400000,SAID=500,
 // Heads, feet and notes that are kept as they were set.
 RIMS=200,
 // What a piece may take to be set, and what the next one should where it took longer: thousandths
 // of a second. In smaller pieces a page can end elsewhere: those of 46 real files take 195 at most
 // on a busy computer.
 HELD=600,AIM=100,
 // Letters most fonts lack, each looked for once in every font and size: so many new ones in a piece at most.
 ODD=/[^\x00-\u052f\u2000-\u22ff]/gu,NEW=5000,
 // Stands in the place of a picture until it is here.
 BLANK={url:'data:image/gif;base64,R0lGODlhAQABAAAAACwAAAAAAQABAAA=',wide:1,high:1};
const clock=()=>performance.now();

// ---- the file as sheets
// `on.more()` tells that there are more sheets, `on.done()` that these are all.
FileView.kit.paper=function(root,head,on){
 const stage=make('div','fvwStage'),bench=make('div','fvwBench');stage.setAttribute('aria-hidden','true');stage.append(bench);root.append(stage);
 const shared={things:[]},{flow}=setter(head,shared),blocks=[],pages=[],pictures={};
 const v={section:0,at:0,ended:false,closed:false,page:null,y:0,column:0,all:false,last:null,trust:[0,0],before:0};
 const heads=new Map(),rest=[],known=new Set();let timer=0,pace=1;
 const least=(list,most)=>list.map(own=>held(FileView.kit.paperTame(own,head,rest),most,head,rest)),rims=least(head.heads,HEAD),foots=least(head.notes,BOX);

 // A head, a foot or a note: set once for each width it stands in.
 // Those not asked for lately are let go: a file may have one for each of its sheets.
 function small(kind,list,number,wide){
  const key=kind+number+' '+wide,known=heads.get(key);if(known){heads.delete(key);heads.set(key,known);return known}
  if(heads.size>=RIMS)heads.delete(heads.keys().next().value);
  const el=flow(list[number]||[],wide,null,true);bench.append(el);tabs(el,head);floats({el,wide,top:kind==='h'?sectionOf().head:null});
  const box=el.getBoundingClientRect(),low=[...el.children].filter(k=>k.dataset.b!==undefined).at(-1);
  // What stands in a head beside its words makes it no higher: the text of the page goes around it.
  const aside=kind==='h'?(el.zones||[]).flatMap(own=>{const y=own.p.getBoundingClientRect().top-box.top;return own.zones.map(z=>({y:y+z.y,end:y+z.end,w:z.w,side:z.side}))}):[];
  const made={el,high:low&&aside.length?low.getBoundingClientRect().bottom-box.top:box.height,tall:box.height,aside,anchors:anchors(el,box)};el.remove();heads.set(key,made);return made;
 }
 const headOf=(n,w)=>small('h',rims,n,w),noteOf=(n,w)=>small('n',foots,n,w);

 const later=()=>{const s=head.sections[v.section+1];return s?.beside?undefined:s};
 const sectionOf=()=>head.sections[Math.min(v.section,head.sections.length-1)];
 function begin(s,number){
  const first=!s.used;s.used=true;
  const n=number??(first&&s.start!=null?s.start:v.before+1);v.before=n;
  const even=head.sides&&n%2===0,which=f=>{const own=s.heads[f];return s.first&&first?own[1]:even?own[2]:own[0]};
  const [w,h]=s.size,mirror=head.mirrored&&n%2===0,left=mirror?s.margin[1]:s.margin[3],right=mirror?s.margin[3]:s.margin[1],room=w-left-right;
  const up=which(0),down=which(1),page={size:s.size,section:s,label:numbered(n,s.count),parts:[],notes:[],head:up,foot:down,left,room};
  const over=up===null?0:s.head+headOf(up,room).high,under=down===null?0:s.foot+headOf(down,room).tall;
  page.top=s.margin[0]<0?-s.margin[0]:Math.max(s.margin[0],over);page.low=h-(s.margin[2]<0?-s.margin[2]:Math.max(s.margin[2],under));
  if(page.low-page.top<40){page.top=Math.min(page.top,h*.4);page.low=Math.max(page.low,h*.6)}
  page.aside=up===null?[]:headOf(up,room).aside.map(z=>({...z,y:s.head+z.y-page.top,end:s.head+z.end-page.top})).filter(z=>z.end>.5);
  // Very many count as one on each side: every page asks for them anew.
  if(page.aside.length>6)page.aside=[0,1,2].map(side=>page.aside.filter(z=>z.side===side)).filter(all=>all.length).map(all=>({side:all[0].side,y:Math.min(...all.map(z=>z.y)),end:Math.max(...all.map(z=>z.end)),w:Math.max(...all.map(z=>z.w))}));
  pages.push(page);v.page=page;v.y=page.top;v.start=page.top;v.column=0;v.deepest=page.top;return page;
 }
 const columnsOf=s=>s.columns;
 const left=(s,k)=>v.page.left+s.columns.slice(0,k).reduce((a,c)=>a+c[0]+c[1],0);
 function next(s){
  v.deepest=Math.max(v.deepest,v.y);
  if(v.column+1<s.columns.length){v.column++;v.y=v.start}
  else{begin(s)}
 }

 // ---- one piece of the text: set out of sight, then taken apart
 function set(list,wide){
  const el=flow(list,wide,v.last);bench.append(el);tabs(el,head);
  const piece={el,wide,kids:[...el.children].filter(k=>k.dataset.b!==undefined),list};
  floats(piece);measure(piece);v.last=[...list].reverse().find(b=>!b.float)||v.last;return piece;
 }
 function linesIn(piece,el){let all=piece.known.get(el);if(!all)piece.known.set(el,all=linesOf(el,piece.base));return all}
 function measure(piece){
  const base=piece.el.getBoundingClientRect().top;piece.base=base;piece.known=new Map();for(const k of piece.kids)k.tops=null;
  piece.anchors=anchors(piece.el,piece.el.getBoundingClientRect());
  piece.rects=piece.kids.map(k=>{const r=k.getBoundingClientRect();return [r.top-base,r.bottom-base]});
  piece.high=Math.max(piece.el.getBoundingClientRect().height,piece.rects.at(-1)?.[1]||0);
  piece.marks=[...piece.el.querySelectorAll('.fvwMark')].map(m=>{
   const p=m.closest('p'),y=m.getBoundingClientRect().bottom-base;
   const own=piece.rects[piece.kids.indexOf(m.closest('[data-b]'))];
   if(m.dataset.note!==undefined)return {note:+m.dataset.note,y};
   // A break stands at the end of its line: the next page begins with the line after it.
   const cell=!!m.closest('td');
   if(m.dataset.break==='was'){
    let at=(linesIn(piece,p).find(l=>l[1]>y-1)||[y])[0];
    // With the first line of a row the whole row begins there.
    for(let r=m.closest('tr');r;r=r.parentElement.closest('tr')){const top=r.getBoundingClientRect().top-base;if(!linesIn(piece,r).some(l=>l[1]<=at+.5))at=top}
    return {was:true,y:at,cell};
   }
   return {break:m.dataset.break,y:m.dataset.on?(linesIn(piece,p).find(l=>l[0]>=y-1)||[own?.[1]??y])[0]:own?.[1]??y,cell};
  });
 }
 // Beside a thing with a place of its own the lines are shorter: the thing itself is drawn where
 // it stands on its sheet, and what keeps the words away is a thing without a look.
 function floats(piece){
  for(const f of piece.el.querySelectorAll('.fvwFloat')){
   const t=shared.things[f.dataset.thing],{x,y,wrap,away}=t.place,s=sectionOf(),cell=f.closest('td'),p=f.closest('p')||f.parentElement;
   if(wrap===3){f.style.cssText+=';float:left;margin-right:'+Math.max(2,away[1])+'px';continue}
   const box=f.getBoundingClientRect(),w=t.size[0]||box.width,high=t.size[1]||box.height;f.classList.replace('fvwFloat','fvwAt');
   const wide=cell?f.closest('.fvwFlow').getBoundingClientRect().width:piece.wide,off=v.page&&!cell?left(s,v.column)-v.page.left:0;
   const [o,room]=!cell&&{page:[-(s.margin[3]+off),s.size[0]],before:[-(s.margin[3]+off),s.margin[3]],margin:[-off,s.size[0]-s.margin[1]-s.margin[3]],behind:[s.size[0]-s.margin[3]-s.margin[1]-off,s.margin[1]]}[x.from]||[0,wide];
   const at=x.to?o+(x.to===1?0:x.to===2?(room-w)/2:room-w):o+x.by,zone={at,w,high,away,whole:wrap===2,wide};
   if(at>=wide||at+w<=0)continue;
   if(!piece.kids&&!cell&&y.from!=='text'){
    // In a head its place is known; a foot is as high as its words, so there it takes no room from them.
    if(piece.top===null||y.from==='behind')continue;
    const h=s.size[1],up=Math.abs(s.margin[0]),[o,r]={page:[0,h],margin:[up,h-up-Math.abs(s.margin[2])],before:[0,up]}[y.from];
    keep(piece.el.querySelector('p'),(y.to?o+(y.to===1?0:y.to===2?(r-high)/2:r-high):o+y.by)-piece.top,zone);continue;
   }
   // Where it stands from the edge of the sheet, or above its own paragraph, is known with its page.
   if(!cell&&piece.kids&&(y.from!=='text'||y.by<0)){f.zone=zone;f.dataset.late='1'}else keep(p,y.from==='text'?y.by:0,zone);
  }
 }
 // Keeps the words of a paragraph, and of those after it, away from a zone `down` below its top.
 function keep(p,down,{at,w,high,away:[up,right,low,left],whole,wide}){
  const flow=p.parentElement,known=flow.zones??=[],top=q=>q.getBoundingClientRect().top;let y=down-up;const end=down+high+low;
  if(end<=0)return;
  // Two that stand at the same height are kept by the same paragraph.
  let own=known.find(k=>k.p===p);
  for(const k of known){const d=top(p)-top(k.p);if(d>=0&&k.zones.some(z=>z.end>d+y&&z.y<d+end)){own=k;break}}
  if(!own)known.push(own={p,zones:[]});
  const d=own.p===p?0:top(p)-top(own.p);y=Math.max(0,y+d);
  const side=whole||wide-w-left-right<36?0:at+w/2<=wide/2?1:2;
  own.zones=own.zones.filter(z=>!z.hung);own.zones.push({y,end:end+d,side,w:side===1?at+w+right:side===2?wide-at+left:wide,wide});
  room(own);hang(own);
 }
 // A first line or a number that hangs out to the left would hang into what stands there: beside it the
 // whole paragraph moves over by as much.
 function hang(own){
  const all=own.zones.filter(z=>z.side===1),until=Math.max(...all.map(z=>z.end)),top=own.p.getBoundingClientRect().top;
  for(let p=own.p;p&&all.length;p=p.nextElementSibling){
   const look=p.localName==='p'&&head.paras[p.dataset.p],up=p.getBoundingClientRect().top-top;if(up>=until)break;
   if(!look||look.first>=0)continue;
   const near=all.filter(z=>z.y<up+p.getBoundingClientRect().height&&z.end>up&&z.w>look.left+look.first&&z.w-look.first<z.wide-36).map(z=>({...z,y:Math.max(z.y,up),w:z.w-look.first,hung:true}));
   if(!near.length)continue;
   own.zones.push(...near);room(own);const low=up+p.getBoundingClientRect().height;for(const z of near)z.end=Math.max(z.y,Math.min(z.end,low));room(own);
  }
 }
 function room(own){
  for(const n of [...own.p.children])if(n.classList.contains('fvwAway'))n.remove();
  for(const s of [2,1]){
   const zones=own.zones.filter(z=>z.side===s||s===1&&!z.side);if(!zones.length)continue;
   const n=make('i','fvwAway'),W=Math.max(...zones.map(z=>z.w)),H=Math.max(...zones.map(z=>z.end)),cuts=[...new Set(zones.flatMap(z=>[z.y,z.end]))].sort((a,b)=>a-b),edge=[];
   for(let i=0;i+1<cuts.length;i++){const w=Math.max(0,...zones.filter(z=>z.y<=cuts[i]&&z.end>=cuts[i+1]).map(z=>z.w));for(const y of [cuts[i],cuts[i+1]])edge.push((s===1?w:W-w)+'px '+y+'px')}
   const x=s===1?'0px ':W+'px ';
   n.style.cssText='width:'+Math.min(W,zones[0].wide)+'px;height:'+H+'px;float:'+(s===1?'left':'right')+';shape-outside:polygon('+[x+cuts[0]+'px',...edge,x+H+'px'].join(',')+')';own.p.prepend(n);
  }
 }
 // Measured once more, with the rows of its tables: once it is set aside nothing can be measured.
 function anew(piece){measure(piece);for(const k of piece.kids)if(k.localName==='table')topsOf(piece,k)}
 // Where a page ends, what stands beside its text ends too: the lines after it are whole again.
 function trim(piece,to){
  let cut=false;
  for(const own of piece.el.zones||[]){
   const most=to-(own.p.getBoundingClientRect().top-piece.base);
   for(const z of own.zones)if(z.y<most-.5&&z.end>most+.5){z.end=most;cut=own.cut=true}
   if(own.cut){own.cut=false;room(own)}
  }
  if(!cut)return;
  piece.kids.forEach((k,i)=>{if(piece.rects[i][1]>to)piece.lines?.delete(k)});anew(piece);
 }
 // Now that the page is known: a thing goes to the paragraph beside which it stands.
 function late(piece,from,room){
  const page=v.page,h=page.size[1];let moved=false;
  for(const f of piece.el.querySelectorAll('[data-late]')){
   const k=piece.kids.findIndex(n=>n.contains(f)),top=piece.rects[k]?.[0];if(top===undefined||top<from-.5||top>from+room)continue;
   const {y}=shared.things[f.dataset.thing].place,{high}=f.zone;
   const [o,r]={page:[0,h],margin:[page.top,page.low-page.top],before:[0,page.top],behind:[page.low,h-page.low]}[y.from]||[v.y+top-from,0];
   const want=from+(y.to?o+(y.to===1?0:y.to===2?(r-high)/2:r-high):o+y.by)-v.y;
   const near=piece.kids.map((n,i)=>[n,piece.rects[i][0]]).filter(([n,t])=>n.localName==='p'&&t>=from-.5);
   const [host,y0]=near.findLast(([,t])=>t<=want+.5)||near[0]||[f.closest('p'),top];
   delete f.dataset.late;keep(host,want-y0,f.zone);moved=true;
  }
  if(moved)measure(piece);
 }
 // Where things without room of their own hang: the paragraph they are named in.
 function anchors(el,box){
  const all=new Map();
  for(const n of el.querySelectorAll('.fvwAt')){
   const p=(n.closest('p')||n.parentElement).getBoundingClientRect(),f=n.closest('.fvwFlow').getBoundingClientRect(),own=n.getBoundingClientRect(),c=n.closest('td')?.getBoundingClientRect();
   all.set(n.dataset.thing,{y:p.top-box.top,x:f.left-box.left,wide:f.width,sign:own.left-box.left,size:[own.width,own.height],cell:c&&[c.left-box.left,c.top-box.top,c.width,c.height]});
  }
  return all;
 }

 // The last place at or above `limit` where nothing is cut through, but below `from`.
 function cut(piece,from,limit){
  const {rects,kids}=piece;let i=rects.findIndex(r=>r[1]>limit+.5);
  if(i<0)return piece.high;
  const [top]=rects[i],k=kids[i],look=k.localName==='p'?head.paras[k.dataset.p]:null;let y=top;
  if(look){
   const lines=linesIn(piece,k),fits=lines.filter(l=>l[1]<=limit+.5&&l[0]>=from-.5).length,off=lines.filter(l=>l[0]<from-.5).length;
   if(top>=from-.5||off){
    let n=off+fits;
    // Neither a first nor a last line stands alone.
    if(!look.lone){if(lines.length-n===1&&n-off>1)n--;if(!off&&n===1&&lines.length>1)n=0}
    if(look.whole&&!off&&rects[i][1]-top<limit-from)n=0;
    if(n>off&&n<lines.length)return lines[n][0];
    if(off&&n<=off)return Math.max(limit,lines[off]?.[1]||limit);
   }
  }else if(k.localName==='table'){
   y=within(piece,k,from,limit);if(y>Math.max(top,from)+.5)return y;y=top;
  }
  // A heading goes with what follows it.
  let j=i;while(j>0&&rects[j-1][0]>=from-.5&&kids[j-1].localName==='p'&&head.paras[kids[j-1].dataset.p]?.next)j--;
  if(j&&rects[j][0]>from+.5)y=rects[j][0];else y=top;
  if(y>from+.5)return y;
  // Something higher than a page is cut where the page ends; below other text it waits for the next.
  return v.y>v.start+.5?from:Math.max(limit,from+20);
 }
 const rowsOf=t=>[...t.children].filter(r=>r.localName==='tr');
 const topsOf=(piece,t)=>t.tops??=rowsOf(t).map(r=>{const b=r.getBoundingClientRect();return [b.top-piece.base,b.bottom-piece.base]});
 function within(piece,t,from,limit){
  const rows=rowsOf(t),tops=topsOf(piece,t);
  const i=tops.findIndex(r=>r[1]>limit+.5);if(i<0)return tops.at(-1)?.[1]??from;
  const row=rows[i];let y=tops[i][0];
  if(row.dataset.whole&&tops[i][1]-tops[i][0]<limit-from)return y;
  if(row.dataset.head)return y;
  // Inside a row the page ends between the lines of all its cells.
  const lines=[];for(const c of row.children)for(const l of linesIn(piece,c))lines.push(l);
  // The last few points of a row without words in them do not begin a page.
  if(tops[i][1]-limit<SPILL&&!lines.some(l=>l[1]>limit+.5))return tops[i][1];
  let q=limit;for(let again=true;again;){again=false;for(const l of lines)if(l[0]<q-.3&&l[1]>q+.3){q=l[0]-.2;again=true}}
  const first=Math.min(...lines.map(l=>l[1]));
  return q>Math.max(y,from)+3&&q>=first&&lines.some(l=>l[0]>=q-.5)?q:y>from+.5?y:Math.max(q,from);
 }

 // Each cell of a row ends its page for itself: a line that would be cut through goes on to the next
 // page, and those beside it stay. Only where the row would else end LOST points too early.
 const LOST=18;
 function divide(piece,from,limit){
  const i=piece.rects.findIndex(r=>r[1]>limit+.5),t=piece.kids[i];if(t?.localName!=='table')return false;
  const rows=rowsOf(t),tops=topsOf(piece,t),n=tops.findIndex(r=>r[1]>limit+.5),row=rows[n],top=tops[n]?.[0];
  if(!row||row.dataset.head||row.dataset.whole&&tops[n][1]-top<limit-from||limit-within(piece,t,from,limit)<LOST)return false;
  const over=l=>l[0]<limit-.3&&l[1]>limit+.3,held=[];
  for(const c of row.children){
   const all=linesIn(piece,c),k=all.findIndex(over);if(k<0)continue;
   if(all[k][0]<=Math.max(top,from)+.5||!k&&top>=from-.5||c.style.verticalAlign&&c.style.verticalAlign!=='top')return false;
   for(const p of c.querySelectorAll('p'))if(!p.closest('.fvwAt')){const own=linesIn(piece,p),l=own.find(over);if(l)held.push([p,l[0],l===own[0],p.getBoundingClientRect().top-piece.base])}
  }
  for(const [p,y,first,up] of held){
   // Without words in it a line does not make room.
   if(first)p.style.paddingTop=px((parseFloat(p.style.paddingTop)||0)+limit-y);
   else keep(p,(y+limit)/2-up,{at:0,w:0,high:(limit-y)/2,away:[0,0,0,0],whole:true,wide:p.parentElement.getBoundingClientRect().width});
  }
  // All below stands lower now.
  for(const r of rows.slice(n)){piece.lines?.delete(r);piece.deep?.delete(r)}for(const k of piece.kids.slice(i+1))piece.lines?.delete(k);
  anew(piece);return held.length>0;
 }

 // The rows a table shows again on every page it goes on to.
 function again(piece,from){
  const i=piece.rects.findIndex(r=>r[0]<from-.5&&r[1]>from+.5);if(i<0||piece.kids[i].localName!=='table')return null;
  const t=piece.kids[i],rows=rowsOf(t);let n=0;while(n<rows.length&&rows[n].dataset.head)n++;
  if(!n||n===rows.length)return null;
  within(piece,t,from,Infinity);const [a,b]=[t.tops[0][0],t.tops[n-1][1]];
  return b<=from+.5&&b-a<(v.page.low-v.page.top)/2?{table:t,rows:n,high:b-a}:null;
 }
 const notesIn=(piece,a,b)=>piece.marks.filter(m=>m.note!==undefined&&m.y>a+.5&&m.y<=b+.5).map(m=>m.note);
 const NOTES=8;
 const heavy=(page,list)=>list.length?list.reduce((a,n)=>a+noteOf(n,page.room).high,0)+(page.notes.length?0:NOTES):0;

 // The first words of a page go around what its head has beside its own. What cannot, a table or the
 // rest of a paragraph, begins below it.
 function around(piece,from){
  const page=v.page,all=page.aside;if(!all.length||page.parts.length||v.y>page.top+.5)return;
  const p=piece.kids.find((k,i)=>piece.rects[i][1]>from+.5),i=piece.kids.indexOf(p);page.aside=[];
  if(p?.localName!=='p'||piece.rects[i][0]<from-.5||page.section.columns.length>1){v.y+=Math.max(...all.map(z=>z.end));v.start=v.y;return}
  for(const z of all)keep(p,z.y+from-piece.rects[i][0],{at:z.side===2?piece.wide-z.w:0,w:z.w,high:z.end-z.y,away:[0,0,0,0],whole:!z.side,wide:piece.wide});
  piece.kids.slice(i).forEach(k=>piece.lines?.delete(k));anew(piece);
 }
 // Puts as much of the piece on the open page as there is room for; says where it ended.
 function fill(piece,from,low){
  around(piece,from);
  const s=sectionOf(),page=v.page,fresh=v.y<=v.start+.5;
  const lead=again(piece,from),over=lead?lead.high:0;
  // It began a page when it was last printed.
  if(!from&&!fresh&&s.columns.length===1&&v.trust[1]<=v.trust[0]/3+1&&(v.y-v.start)/(low-v.start)>.55&&piece.marks.some(m=>m.was&&m.y<=3)){v.trust[0]++;return [from,'page']}
  // Room above a paragraph is not kept at the head of a page.
  let begun=from;if(fresh&&page.parts.length+(pages.length>1||v.column?1:0)>0){const i=piece.rects.findIndex(r=>r[0]>=from-.5);if(i>=0&&(!i||piece.rects[i-1][1]<=from+.5))begun=Math.max(from,Math.min(piece.rects[i][0],from+60))}
  const room=low-v.y-over,used=page.notes.reduce((a,n)=>a+noteOf(n,page.room).high,0)+(page.notes.length?NOTES:0);
  late(piece,begun,room);
  let most=room-used;if(most<6&&!fresh)return from;
  let to=cut(piece,begun,begun+most);
  if(!notesIn(piece,begun,begun+most).length&&!piece.marks.some(m=>(m.break||m.was)&&!m.cell&&m.y>begun+.5&&m.y<=begun+most+.5))for(let k=0;k<3&&divide(piece,begun,begun+most);k++)to=cut(piece,begun,begun+most);
  for(let k=0;k<6;k++){const need=heavy(page,notesIn(piece,begun,to));if(!need||to-begun+need<=most+.5)break;const less=cut(piece,begun,begun+most-need);if(less>=to-.5||less<=begun+.5)break;to=less}
  if(!fresh&&to>begun+most+SPILL)return from;
  const forced=piece.marks.find(m=>m.break&&!m.cell&&m.y>begun+.5&&m.y<=to+.5);
  let pause=null,squeeze=1;
  if(forced){to=forced.y;pause=forced.break}
  const was=v.trust[1]<=v.trust[0]/3+1&&piece.marks.find(m=>m.was&&m.y>begun+3&&(!forced||m.y<to-1));
  if(was){
   const full=low-v.start-used,share=(v.y-v.start+was.y-begun)/Math.max(full,1);
   if(was.y<=to+.5&&share>.55){if(was.y<to-.5){to=was.y;pause=columnsOf(s).length>1?'column':'page'}v.trust[0]++}
   else if(was.y<=to+.5)v.trust[1]++;
   // Other fonts are a little higher: the page still ends where it ended.
   else if(share<1.07&&!forced&&columnsOf(s).length===1){squeeze=(room-used-heavy(page,notesIn(piece,begun,was.y)))/(was.y-begun);if(squeeze>.9){to=was.y;pause='page';squeeze=Math.min(1,squeeze);v.trust[0]++}else squeeze=1}
   else if(to<piece.high-.5)v.trust[1]++;
  }
  if(to<=begun+.01&&!pause)return from;
  const part={section:s,column:v.column,piece,since:from,from:begun,to,x:left(s,v.column),y:v.y+over,lead,squeeze,wide:piece.wide};
  page.parts.push(part);page.notes.push(...notesIn(piece,begun,to));
  v.y+=over+(to-begun)*squeeze;v.deepest=Math.max(v.deepest,v.y);
  return pause?[to,pause]:to;
 }

 // Everything between two ends of a section, one step at a time.
 function step(){
  const s=sectionOf();
  if(!v.open){
   // The next piece: as many blocks as belong together.
   if(v.at>=blocks.length)return v.all?finish():false;
   if(!v.page||!s.used&&s.kind!==1&&!(s.kind===4)){begin(s,v.page&&(s.kind===2||s.kind===3)?odd(s):undefined);if(on.brief)return true}
   else if(!s.used){
    s.used=true;if(v.page.section.size.join()!==s.size.join())begin(s);
    v.start=v.y=Math.max(v.y,v.deepest);v.column=0;
   }
   const firm=i=>{while(blocks[i]?.float)i++;return blocks[i]||{}},text=()=>list.some(b=>!b.float);
   const list=[];let end=false,several=s.columns.length>1,heavy=0,much=0;const fresh=new Set();
   // Text of fonts that have to be looked for, or of tiny letters, takes many times as long: the
   // next piece is as much smaller as the last one was slow.
   // A paragraph that begins a page of its own.
   const leads=b=>b.p!==undefined&&head.paras[b.p].page;
   // One that begins with the end of a page or a column has nothing to do with what stands above it.
   const breaks=b=>{const r=b.r?.find(r=>r.break!=='was');return r&&!Array.isArray(r)&&!!r.break};
   if(leads(firm(v.at))&&v.page.parts.length)begin(s);
   const full=()=>several?heavy>20*LONG*pace:list.length>=(on.brief?FEW:PIECE*pace)||heavy>(on.brief?LONG/2:4*LONG*pace)||much>=TABLE*pace||fresh.size>=NEW;
   while(v.at<blocks.length&&!full()){
    const b=blocks[v.at];if(b.end!==undefined){v.at++;end=true;break}
    if(text()&&(leads(firm(v.at))||breaks(b)))break;
    list.push(b);v.at++;heavy+=weigh(b,head);much+=load(b,head);
    for(const r of b.r||[])if(typeof r[1]==='string')for(const c of r[1].match(ODD)||[])if(!known.has(r[0]+c))fresh.add(r[0]+c);
   }
   if(!end&&!v.all&&!full()&&v.at>=blocks.length){v.at-=list.length;return false}
   for(const c of fresh)known.add(c);
   v.end=end;
   // A page break right before the end of a section says the same thing twice.
   const after=later();
   if(end&&after&&after.kind!==1&&after.kind!==4){
    const bare=b=>b&&b.p!==undefined&&!b.r.length,k=bare(list.at(-1))?list.length-2:list.length-1,at=list[k];
    if(at?.r?.at(-1)?.break==='page')list[k]={...at,r:at.r.slice(0,-1)};
   }
   if(!list.length){if(end)close();return true}
   // A table beside the text that is too long for one page goes on over several.
   list.forEach((b,i)=>{
    const t=b.float?.boxes[0]?.blocks[0]?.t;if(!t||t.rows.length<8)return;
    const el=flow([{t}],s.columns[v.column][0]);bench.append(el);const high=el.getBoundingClientRect().height;el.remove();
    if(high>(v.page.low-v.page.top)*.7){const {x}=b.float.place;list[i]={t:{...t,left:x.to||x.from==='page'?t.left:x.by,align:x.to===2?1:x.to===3?2:0}}}
   });
   const began=clock();v.open=set(list,s.columns[v.column][0]);const took=clock()-began;pace=clamp(took>HELD?pace*AIM/took:took<AIM?pace*2:pace,.01,1);v.from=0;v.low=v.page.low;
   if(several&&!full())balance(s);
   return true;
  }
  const piece=v.open,got=fill(piece,v.from,v.low),[to,pause]=Array.isArray(got)?got:[got,null];
  const whole=to>=piece.high-.5;
  if(pause==='column'&&!whole){next(s);v.low=Math.min(v.low,v.page.low)}
  else if(!whole||pause){
   if(to<=v.from+.01&&v.y<=v.start+.5&&!pause){v.from=v.from+Math.max(20,v.low-v.y);if(v.from>=piece.high)shut();else remember(piece,v.from);return true}
   v.moved=true;
   if(pause==='page'){begin(s);v.low=v.page.low}else{next(s);v.low=v.page.low}
  }
  v.from=to;if(whole)shut();
  return true;
 }
 // The columns of a section that ends in the middle of a page are about equally long.
 function balance(s){
  const after=later(),room=v.page.low-v.y,n=s.columns.length;
  if(!v.end||after&&after.kind!==1||v.open.marks.some(m=>m.break)||v.open.high>room*n)return;
  let low=v.y+v.open.high/n;
  for(let k=0;k<30;k++,low+=8){
   let from=0,c=0;for(;c<n&&from<v.open.high-.5;c++)from=cut(v.open,from,from+low-v.y);
   if(from>=v.open.high-.5)break;
  }
  v.low=Math.min(low,v.page.low);
 }
 const odd=s=>{const n=(s.start??v.before+1),want=s.kind===3?1:0;return n%2===want?n:n+1};
 function shut(){v.open.el.remove();v.open=null;if(v.end)close()}
 function close(){v.y=Math.max(v.y,v.deepest);v.section++;v.end=false}
 function finish(){if(!v.page)begin(sectionOf());v.ended=true;const own=pages.filter(p=>!p.section.beside).length;for(const p of pages)p.total=own;bench.replaceChildren();return false}

 function work(){
  timer=0;if(v.closed||v.ended)return;if(on.busy?.()){timer=setTimeout(work,60);return}
  const until=clock()+SLICE,had=pages.length;let more=true;
  const one=on.brief||(f=>f());while(more&&clock()<until&&!(on.brief&&had<2&&pages.length>1))more=pages.length>SHEETS?(v.over=true,finish()):one(step);
  if(v.ended){on.more(pages.length);on.done()}
  else{if(pages.length>had+1||had<2&&pages.length>1)on.more(pages.length-1);if(more)timer=setTimeout(work,0)}
 }
 const go=()=>{if(!timer&&!v.closed&&!v.ended)timer=setTimeout(work,0)};

 // ---- a sheet to look at
 // What stands in a thing with a place of its own is no part of the lines around it.
 const texts=el=>{const w=document.createTreeWalker(el,NodeFilter.SHOW_TEXT|NodeFilter.SHOW_ELEMENT,{acceptNode:n=>n.nodeType===1&&n.classList.contains('fvwAt')?NodeFilter.FILTER_REJECT:NodeFilter.FILTER_ACCEPT}),all=[];let n;while((n=w.nextNode()))if(n.nodeType===3)all.push(n);return all};
 function show(n,bare=false){
  const page=pages[n],s=page.section,[w,h]=page.size,el=make('div','fvBuilt'),face=make('div','fvFace fvwSheet'),fits=[],wants=new Map();
  el.style.width=px(w);el.style.height=px(h);if(head.ground)face.style.background=tone(head.ground);
  const under=make('div'),over=make('div');face.append(under);
  if(s.edges.some(e=>e)){
   const f=make('div','fvwEdge'),out=i=>s.edges[i]?s.edges[i][3]:0;
   const box=s.from_page?[out(0),out(1),out(2),out(3)]:[page.top-out(0),w-page.left-page.room-out(1),h-page.low-out(2),page.left-out(3)];
   f.style.inset=box.map(px).join(' ');['Top','Right','Bottom','Left'].forEach((side,i)=>{if(s.edges[i])f.style['border'+side]=lineOf(s.edges[i])});face.append(f);
  }
  const put=(kind,number,y)=>{const known=headOf(number,page.room),own=known.el.cloneNode(true);own.style.left=px(page.left);own.style.top=px(y);own.dataset.rim='1';face.append(own);loose(own,page,under,over,[page.left,page.room],null,known.anchors,y)};
  if(page.head!==null)put('h',page.head,s.head);
  if(page.foot!==null)put('f',page.foot,h-s.foot-headOf(page.foot,page.room).tall);
  for(const p of stood(page))face.append(shown(p,page,under,over));
  for(const n of between(page))face.append(n);
  if(page.notes.length){
   const all=page.notes.map(k=>noteOf(k,page.room)),high=all.reduce((a,x)=>a+x.high,0);let y=page.low-high;
   const rule=make('div','fvwRule');const back=all[0].el.querySelector('p')?.dir==='rtl';rule.style.cssText='position:absolute;width:144px;left:'+(page.left+(back?page.room-144:0))+'px;top:'+(y-NOTES/2)+'px';face.append(rule);
   for(const x of all){const own=x.el.cloneNode(true);own.style.left=px(page.left);own.style.top=px(y);y+=x.high;face.append(own)}
  }
  face.append(over);el.append(face);if((head.cut||v.over)&&v.ended&&n===pages.length-1)el.append(make('span','fvUnseen low',t('Not everything in this file is shown')));
  for(const f of face.querySelectorAll('[data-field]'))f.textContent=f.dataset.field==='page'?page.label:String(page.total||pages.length);
  const scale=()=>el.getBoundingClientRect().width/w||1;
  // The text of the page first: what was looked for in it counts before a head or a foot.
  const said=()=>{const parts=[...face.children],rims=parts.filter(n=>n.dataset.rim),on=n=>FileView.kit.words(n,scale,false);return [...parts.filter(n=>!n.dataset.rim),].flatMap(on).concat(rims.flatMap(on).map(w=>{w.rim=true;return w}))};
  const built={element:el,size:page.size,notes:null,wants,counts:!!face.querySelector('[data-field=pages]'),...FileView.kit.fitting(fits),words:said};
  // What is drawn is drawn anew for every page; words in shapes have to be measured where they stand.
  stage.append(el);if(built.less=paint(face,fits,wants,page.size,bare))el.append(make('span','fvUnseen low',t('Not everything on this page is shown')));tabs(face,head);el.remove();
  return built;
 }
 // Text that stands in the middle or at the end of its page, as on a title page.
 function stood(page){
  const {parts,section:{stands}}=page;if(!stands||!parts.length||parts.some(p=>p.section!==page.section))return parts;
  const free=page.low-page.notes.reduce((a,n)=>a+noteOf(n,page.room).high,0)-Math.max(...parts.map(p=>p.y+(p.to-p.from)*p.squeeze)),by=Math.max(0,stands===1?free/2:free);
  return parts.map(p=>({...p,y:p.y+by}));
 }
 // The lines between columns, as far down as the words go.
 function between(page){
  const out=[];
  for(const s of new Set(page.parts.map(p=>p.section))){
   if(!s.rule||s.columns.length<2)continue;const parts=page.parts.filter(p=>p.section===s),most=Math.max(...parts.map(p=>p.column));
   const top=Math.min(...parts.map(p=>p.y)),low=Math.max(...parts.map(p=>p.y+(p.to-p.from)*p.squeeze));let x=page.left;
   s.columns.slice(0,Math.max(most,1)).forEach(([w,gap])=>{x+=w+gap;const n=make('div','fvwEdge');n.style.cssText='left:'+(x-gap/2)+'px;top:'+top+'px;height:'+(low-top)+'px;border-left:.5px solid #000';out.push(n)});
  }
  return out;
 }
 function shown(p,page,under,over){
  const {piece,from,to}=p,box=make('div','fvwCut'),own=piece.el.cloneNode(false);
  box.style.left=px(p.x-200);box.style.width=px(p.wide+400);box.style.top=px(p.y);box.style.height=px(to-from);
  if(p.squeeze<1){box.style.transformOrigin='0 0';box.style.transform='scaleY('+p.squeeze+')'}
  own.style.left='200px';
  const kids=piece.kids,rects=piece.rects;let i=rects.findIndex(r=>r[1]>from+.3);if(i<0)i=0;
  let first=true;
  for(;i<kids.length&&rects[i][0]<to-.3;i++){
   const k=kids[i],[top,low]=rects[i];let c;
   if(k.localName==='table'&&(top<from-.3||low>to+.3)){c=rows(piece,k,from,to);if(first)own.style.top=px(c.top-from)}
   else{c={el:k.cloneNode(true)};if(first)own.style.top=px(top-from)}
   if(first)c.el.style.marginTop=0;
   if(top<from-.3||low>to+.3)hide(piece,k,c,from,to);
   own.append(c.el);first=false;
  }
  if(p.lead){
   // The head of the table once more.
   const t=p.lead.table.cloneNode(false),above=make('div','fvwFlow');t.append(p.lead.table.firstChild.cloneNode(true),...rowsOf(p.lead.table).slice(0,p.lead.rows).map(r=>r.cloneNode(true)));t.style.marginTop=0;
   above.style.width=px(p.wide);above.style.left=px(p.x);above.style.top=px(p.y-p.lead.high);above.append(t);over.append(mute(above));
  }
  box.append(own);
  for(const [y,side] of [[from,0],[to,1]])for(const [x,w,line] of piece.rims?.get(y)||[]){
   if(side===0&&p.lead)continue;
   const n=make('div','fvwEdge');n.style.left=px(200+x);n.style.width=px(w);n.style.borderTop=line;if(side)n.style.bottom=0;else n.style.top=0;box.append(n);
  }
  loose(own,page,under,over,[p.x,p.wide],p);return box;
 }
 // A row over several pages, with only the room of what stands on others in it.
 const AWAY=40;
 function near(piece,row,from,to){
  if(!piece.deep?.has(row))return row.cloneNode(true);
  const c=row.cloneNode(false);
  for(const cell of row.children){
   const own=cell.cloneNode(false);
   for(const flow of cell.children){
    const inner=flow.cloneNode(false);
    for(const k of flow.children){
     const at=piece.deep.get(k);if(!far(at,from,to)){inner.append(k.cloneNode(true));continue}
     const n=make('div');n.style.height=px(at[1]-at[0]);n.style.marginTop=k.style.marginTop;inner.append(n);
    }
    own.append(inner);
   }
   c.append(own);
  }
  return c;
 }
 const far=(at,from,to)=>!!at&&(at[1]<from-AWAY||at[0]>to+AWAY);
 // Of a table only the rows that are on this page.
 function rows(piece,t,from,to){
  within(piece,t,from,Infinity);const all=rowsOf(t),tops=t.tops;let a=tops.findIndex(r=>r[1]>from+.3),b=a;if(a<0)a=b=0;
  while(b<all.length&&tops[b][0]<to-.3)b++;
  // A cell that began further up keeps its row.
  let start=a;for(let i=Math.max(0,a-200);i<a;i++)if([...all[i].children].some(c=>c.rowSpan>a-i)){start=i;break}
  const c=t.cloneNode(false);c.append(t.firstChild.cloneNode(true));for(let i=start;i<b;i++)c.append(near(piece,all[i],from,to));
  return {el:c,top:tops[start][0],start};
 }
 // Words that belong to the page before or after are not on this one.
 function hide(piece,k,c,from,to){
  const real=k.localName==='table'?rowsOf(k).slice(c.start).slice(0,rowsOf(c.el).length):[k],seen=k.localName==='table'?rowsOf(c.el):[c.el];
  for(const n of c.el.querySelectorAll('.fvwThing')){const at=piece.spots?.get(n.dataset.thing);if(at&&(at[1]<from+.6||at[0]>to-.6)){mute(n);n.style.visibility='hidden'}}
  real.forEach((r,i)=>{
   const left=k.localName==='table'&&piece.deep?.has(r)?new Set([...r.children].flatMap(c=>[...c.children]).flatMap(f=>[...f.children]).filter(q=>far(piece.deep.get(q),from,to))):null;
   const on=n=>{for(let q=n.parentElement;q&&q!==r;q=q.parentElement)if(left.has(q))return false;return true};
   const a=texts(r),b=texts(seen[i]),all=cuts(piece,r,a),outs=left?all.filter((_,j)=>on(a[j])):all;
   b.forEach((n,j)=>{
    const marks=outs[j];if(!marks)return;
    const text=n.data,within=q=>q>=from-.6&&q<to-.6;
    const parts=[];let at=0;
    marks.forEach(([begin,mid],m)=>{const end=marks[m+1]?.[0]??text.length;const last=parts.at(-1),is=mid>from&&mid<to;if(last&&last[0]===is)last[1]+=text.slice(begin,end);else parts.push([is,text.slice(begin,end)]);at=end});
    if(parts.every(q=>q[0]))return;
    n.replaceWith(...parts.map(([is,q])=>is?document.createTextNode(q):mute(make('span','fvwGone',q))));
   });
  });
 }
 // For each text the letters it goes on with after the end of a page, and the middle of the line
 // there. Known from when it was set.
 function cuts(piece,r,all){return piece.lines.get(r)||all.map(()=>null)}
 function remember(piece,from){
  piece.lines??=new Map();piece.rims??=new Map();(piece.ends??=[]).push(from);
  const i=piece.rects.findIndex(r=>r[0]<from-.3&&r[1]>from+.3);if(i<0)return;
  const k=piece.kids[i],base=piece.base,list=k.localName==='table'?rowsOf(k):[k];
  for(const n of k.querySelectorAll('.fvwThing')){const b=n.getBoundingClientRect();(piece.spots??=new Map()).set(n.dataset.thing,[b.top-base,b.bottom-base])}
  // A table is closed where a page ends, and begins anew on the next.
  if(k.localName==='table'){
   topsOf(piece,k);
   const row=list.find(r=>{const b=r.getBoundingClientRect();return b.top-base<from-.3&&b.bottom-base>=from-.3})||list[0],x0=piece.el.getBoundingClientRect().left;
   const line=c=>c.style.borderBottom||c.style.borderTop||c.style.borderLeft;
   piece.rims.set(from,[...list].flatMap(r=>{const b=r.getBoundingClientRect();return b.top-base<from-.3?[...r.children].filter(c=>c.getBoundingClientRect().bottom-base>=from-.3||r===row):[]}).filter(line).map(c=>{const b=c.getBoundingClientRect();return [b.left-x0,b.width,line(c)]}));
  }
  for(const r of list){
   const b=r.getBoundingClientRect();
   if(k!==r&&b.top-base<from&&b.bottom-base>from&&!piece.deep?.has(r)){
    piece.deep??=new Map();piece.deep.set(r,null);
    for(const c of r.children)for(const f of c.children)for(const q of f.children){const o=q.getBoundingClientRect();piece.deep.set(q,[o.top-base,o.bottom-base])}
   }
   const over=b.top-base<from+1&&b.bottom-base>from-1;
   if(!over&&(piece.lines.has(r)||b.bottom-base<from-2000||b.top-base>from+2000))continue;
   const known=piece.lines.get(r);
   piece.lines.set(r,texts(r).map((n,j)=>{
    const range=document.createRange();range.selectNodeContents(n);const rects=[...range.getClientRects()].filter(q=>q.height>0);if(!rects.length)return null;
    const tops=[];for(const q of rects)if(!tops.length||q.top>tops.at(-1).top+1)tops.push(q);
    const mids=tops.map(q=>(q.top+q.bottom)/2-base),out=known?.[j]||[[0,mids[0]]];let a=out.at(-1)[0],m=Math.max(0,mids.findIndex(y=>y>=out.at(-1)[1]-.1));
    // The first letter after each end of a page, by halves.
    for(const end of known?.[j]?[from]:piece.ends){
     const next=mids.findIndex((y,i)=>i>m&&y>end&&mids[i-1]<=end);if(next<0)continue;m=next;
     let lo=a,hi=n.length-1;const edge=tops[m].top-1;
     while(lo<hi){const mid=(lo+hi)>>1;range.setStart(n,mid);range.setEnd(n,mid+1);const q=[...range.getClientRects()].at(-1);if(q&&q.top>=edge)hi=mid;else lo=mid+1}
     a=lo;out.push([lo,mids[m]]);
    }
    return out;
   }));
  }
 }
 // Things that stand where the sheet says, not in the lines.
 function loose(own,page,under,over,[x0,wide],part,known,y0){
  for(const n of own.querySelectorAll('.fvwAt')){
   const t=shared.things[n.dataset.thing],a=(part?part.piece.anchors:known).get(n.dataset.thing);n.remove();
   if(!a||part&&(a.y<part.since-.3||a.y>=part.to-.3&&part.to<part.piece.high-.5))continue;
   const {x,y}=t.place,[w,h]=page.size,tw=t.size[0]||a.size[0]||wide,th=t.size[1]||a.size[1],top=part?part.y+(a.y-part.from)*part.squeeze:y0+a.y;
   const at=(q,origin,room,own)=>q.to?origin+(q.to===1?0:q.to===2?(room-own)/2:room-own):origin+q.by;
   // In a table the cell stands for the sheet.
   const fx=a.cell&&x.from!=='column'&&x.from!=='sign'?[x0+a.cell[0],a.cell[2]]:{page:[0,w],margin:[page.left,page.room],before:[0,page.left],behind:[page.left+page.room,w-page.left-page.room],sign:[x0+a.sign,0]}[x.from]||[x0+a.x,a.wide];
   const fy=a.cell&&y.from!=='text'?[top+a.cell[1]-a.y,a.cell[3]]:{page:[0,h],margin:[page.top,page.low-page.top],before:[0,page.top],behind:[page.low,h-page.low]}[y.from]||[top,0];
   n.style.left=px(at(x,fx[0],fx[1],tw));const y1=at(y,fy[0],fy[1],th),floor=part&&!a.cell&&!t.place.under&&t.place.wrap&&th<page.low-page.top?page.low:h;n.style.top=px(y.from==='text'&&th<floor?Math.min(y1,floor-th):y1);n.deep=t.place.z;const all=t.place.under?under:over;all.insertBefore(n,[...all.children].find(k=>(k.deep??-1)>n.deep)||null);
  }
 }
 // What a sheet costs to paint is weighed for all its things together, as for a slide; those over it
 // leave a frame. True when some do.
 function paint(face,...more){return FileView.kit.lending(face,()=>painting(face,...more))}
 function painting(face,fits,wants,size,bare){
  let left=false,said=0;const all=[],kit=FileView.kit;
  for(let deep=0;deep<8;deep++){
   const open=[...face.querySelectorAll('[data-thing]')].filter(n=>!n.painted);if(!open.length)return left;
   for(const n of open){const t=shared.things[n.dataset.thing];all.push(...t.items);for(const b of t.boxes)if(b.frame)said+=.1+kit.mass(b.blocks,MASS)/SAID}
   const c=kit.weighed(all,size),ease=!bare&&c.all+said<=kit.COST&&c.ease;if(ease&&c.less)left=true;
   for(const n of open){
    n.painted=true;const t=shared.things[n.dataset.thing];
    for(const [i,wide] of widths(t.items)){wants.set(i,Math.max(wide,wants.get(i)||0));if(!(i in pictures))pictures[i]=BLANK}
    if(!ease){if(t.items.length||t.boxes.some(b=>b.frame)){left=true;n.append(make('div','fvMissing'))}continue}
    const all=kit.items(t.items,pictures,fits,ease);
    for(const b of t.boxes)if(b.frame){
     const f=b.frame,box=make('div','fvwBox'),[bx,by,bw,bh]=b.at,[l,top,r,low]=f.inset,lying=f.turn%180,[w,h]=lying?[bh,bw]:[bw,bh];
     Object.assign(box.style,{left:px(bx+(bw-w)/2),top:px(by+(bh-h)/2),width:px(w),height:px(h),padding:[top,r,low,l].map(px).join(' '),justifyContent:{top:'flex-start',middle:'center',bottom:'flex-end'}[f.anchor]});
     const turn=b.turn+f.turn+f.tilt;if(turn%360)box.style.transform='rotate('+turn+'deg)';
     const inner=flow(b.blocks,Math.max(NARROW,w-l-r),null,true);if(!f.wrap)inner.style.whiteSpace='pre';box.append(inner);all.push(box);
    }
    n.append(...all);
   }
  }
  return left;
 }
 // The pictures in some things, and how wide the whole of each would stand: more of it is not asked for.
 const widths=items=>items.flatMap(({at,fill,under,drawing})=>[
  ...[fill,under].filter(f=>f&&'picture' in f).map(f=>[f.picture,at[2]/clamp(1-f.cut[0]-f.cut[2],.05,20)]),
  ...(drawing?.parts||[]).filter(p=>'picture' in p).map(p=>[p.picture,at[2]*p.at[2]/drawing.view[2]/Math.max(p.cut[2],.05)])]);
 // What the search knows of the file and no sheet shows: on sheets of its own at the end.
 function beside(lines){
  const last=head.sections.at(-1),[w]=last.size,size=w<400||w>900?[595,842]:last.size,room=size[0]-144;
  const look=(size,bold,color)=>head.runs.push({font:'Arial',far:'',size,color,bold,italic:false,under:0,struck:false,caps:0,raise:0,apart:0,mark:null,back:false})-1;
  const para=(before,after,next)=>head.paras.push({align:0,left:0,right:0,first:0,before,after,line:[0,1.2],close:false,next,whole:false,page:false,lone:false,fill:null,edges:[null,null,null,null,null],back:false,tabs:[],style:-1})-1;
  head.sections.push({size,margin:[72,72,72,72],head:36,foot:36,kind:0,columns:[[room,0]],rule:false,heads:[[null,null,null],[null,null,null]],first:false,start:null,count:0,edges:[null,null,null,null],from_page:false,stands:0,beside:true});
  const title=look(13,true,null),plain=look(10,false,null),up=para(18,6,true),text=para(0,5,false),say=(p,r,t)=>blocks.push({p,mark:r,label:null,r:[[r,t]]});
  for(const [name,hidden] of [[t('Also in this file'),false],[t('Hidden text'),true]]){
   const own=lines.filter(l=>l[1]===hidden);if(!own.length)continue;say(up,title,name);for(const [t] of own)say(text,plain,t);
  }
  blocks.push({end:head.sections.length-1});
 }

 const fillWas=fill;
 fill=function(piece,from,low){const got=fillWas(piece,from,low),to=Array.isArray(got)?got[0]:got;if(to<piece.high-.3){trim(piece,to);remember(piece,to)}return got};

 return {
  add(list){blocks.push(...FileView.kit.paperTame(list,head,rest));go()},
  end(lines=[]){lines=[...lines,...rest];if(lines.length)beside(lines);v.all=true;go()},
  pages,show,pictures,ended:()=>v.ended,kept:()=>heads.size,
  close(){v.closed=true;clearTimeout(timer);stage.remove()},
 };
};
}
