'use strict';
// What has no end in a Word file. A paragraph, a table, a box or a head can hold more than may be set
// at once: it comes in pieces, and what nobody could see is left out.
{
const {make,family}=FileView.kit;
// Rows of a table, and letters of a paragraph: longer ones come as several.
const ROWS=120,LONG=12000;

// How high a line of a font is, for each point of its size: known of those this computer may not have.
const HIGH=[[/^(calibri|candara|corbel|constantia)/i,1.221],[/^cambria$/i,1.172],[/^verdana/i,1.215],[/^tahoma/i,1.207],[/^segoe ui/i,1.33],[/^trebuchet/i,1.161],[/^(georgia|gill sans)/i,1.14],[/^garamond/i,1.125],[/^(palatino|book antiqua)/i,1.3],[/^century gothic/i,1.2]],heights=new Map();
function tall(names){
 const known=HIGH.find(k=>k[0].test(names));if(known)return known[1];
 const key=family(names);let h=heights.get(key);if(h)return h;
 const n=make('div','','Xg');n.style.cssText='position:absolute;visibility:hidden;white-space:pre;line-height:normal;font-size:200px';n.style.fontFamily=key;
 document.body.append(n);h=n.getBoundingClientRect().height/200||1.2;n.remove();heights.set(key,h);return h;
}
const FAR=/[\u1100-\u11ff\u2e80-\u9fff\uac00-\ud7af\uf900-\ufaff\uff00-\uffef]/;

// A paragraph without end would be set anew for each of its pages: it goes on in further ones,
// from the end of a line where the file says one, or from a word. Letters count by the room they
// take, those of ten points once.
const other=r=>r.thing?LONG/30:LONG/600;
const letterOf=(b,head)=>{const {line}=head.paras[b.p];return r=>{const size=head.runs[r[0]].size;return Math.max(size*Math.max(size*1.2,line[0]?line[1]:0)/120,size<4?.5:.2)+(r[1].split('\t').length-1)/(r[1].length||1)*LONG/300}};
function weigh(b,head){
 if(b.t)return b.t.rows.reduce((a,row)=>row.cells.reduce((a,c)=>c.blocks.reduce((a,x)=>a+weigh(x,head),a+LONG/600),a),0);
 if(!b.r)return b.float?LONG/30:0;
 const each=letterOf(b,head);return b.r.reduce((a,r)=>a+(Array.isArray(r)?r[1].length*each(r)+LONG/600:other(r)),0);
}
function shorter(b,head){
 if(!b.r)return [b];
 const each=letterOf(b,head);
 if(weigh(b,head)<=LONG)return [b];
 const out=[];let now=[],weight=0;const close=()=>{if(now.length)out.push(now);now=[];weight=0};
 for(const r of b.r){
  if(!Array.isArray(r)){now.push(r);weight+=other(r);if(weight>=LONG)close();continue}
  let text=r[1];const one=each(r);
  while(weight+text.length*one>LONG){
   const most=Math.floor((LONG-weight)/one);if(most<text.length&&most<40&&now.length){close();continue}
   let end=Math.max(1,Math.min(most,text.length)),skip=0;
   const row=text.lastIndexOf('\n',end),gap=text.lastIndexOf(' ',end-1);
   if(row>end/2){end=row;skip=1}else if(gap>end/2)end=gap+1;else if(/[\ud800-\udbff]/.test(text[end-1]))end++;
   now.push([r[0],text.slice(0,end)]);text=text.slice(end+skip);close();
  }
  if(text){now.push([r[0],text]);weight+=text.length*one+LONG/600}
 }
 if(now.length||!out.length)out.push(now);if(out.length<2)return [b];
 const look=(first,last)=>{const known=head.further??=new Map(),key=b.p+' '+first+last;let n=known.get(key);
  if(n===undefined){const own=head.paras[b.p];n=head.paras.push({...own,...first?{}:{first:0,before:0,page:false},...last?{}:{after:0,next:false}})-1;known.set(key,n)}return n};
 return out.map((r,i)=>({...b,p:look(!i,i===out.length-1),label:i?null:b.label,r}));
}

// The fonts of some blocks (see `meet` in view.js); how high a line of each is, is asked for too.
function looksOf(from,head){
 const all=FileView.kit.looks(),high=new Map(),own=(f,size,bold,italic,text)=>{high.set(family(f),{key:'high '+family(f),ask:()=>tall(f)});all.add(family(f),size,bold,italic,text)},go=x=>{
  if(!x||typeof x!=='object')return;
  if(Array.isArray(x)&&x.length===2&&Number.isInteger(x[0])&&typeof x[1]==='string'){const r=head.runs[x[0]];if(r)own(r.far&&FAR.test(x[1])?r.far:r.font,r.size,r.bold,r.italic,x[1])}
  else if(x.r&&'mark' in x)for(const [n,text] of [[x.mark,'a'],...x.label?[[x.label.r,x.label.t]]:[]]){const r=head.runs[n];if(r)own(r.font,r.size,r.bold,r.italic,text)}
  else if(typeof x.t==='string'&&x.size)own(x.font,x.size,x.bold,x.italic,x.t);
  for(const k in x)go(x[k]);
 };
 go(from);return [{key:'own',text:'Aa'},...high.values(),...all.list()];
}
// As much of the beginning as the first sheet can hold, for a small picture of it. Nothing until
// enough of the file is here; `heavy` where even that would take long to set, `cut` where it stops
// before what it holds does: then it is a picture of the file only if it fills the sheet.
FileView.kit.paperStart=function(blocks,head,most,whole){
 const {mass}=FileView.kit,own=[],used=new Set(),at=head.sections[0];let section=0;
 // The head and the foot of the first sheet.
 const rims=at.heads.map(own=>own[at.first?1:head.sides&&at.start!=null&&at.start%2===0?2:0]).filter(n=>n!==null).map(n=>head.heads[n]);
 const taken=(cut=false)=>({blocks:own,cut,looks:looksOf([own,rims,[...used].map(n=>head.notes[n])],head)});
 // Letters are cheap; every paragraph, tab and thing beside the text is measured on its own.
 const slow=x=>{let all=60;for(const r of x.r||[])all+=Array.isArray(r)?60*(r[1].split('\t').length-1):r.thing?300:'to' in r?60:0;return all};
 const inside=list=>list.reduce((a,b)=>a>most?a:a+cost(b),0);
 // What it names stands on the sheet too: its notes. A table in a table is set several times.
 const cost=(x,deep=1)=>{
  if(x.t)return x.t.rows.reduce((a,r)=>a>most?a:r.cells.reduce((a,c)=>c.blocks.reduce((a,b)=>a+cost(b,b.t?deep*4:deep),a+30*deep),a),0);
  let all=(mass(x,most)+slow(x))*deep;for(const r of x.r||[])if(!Array.isArray(r)&&r.note!==undefined&&!used.has(r.note)){used.add(r.note);all+=inside(head.notes[r.note])}
  return all;
 };
 // Heads and feet stand on it twice: measured, and drawn.
 let left=most-rims.reduce((a,list)=>a+2*inside(list),0);if(left<most/2)return {heavy:true};
 for(const b of blocks){
  // What stands behind the end of the first sheet is not on it.
  if(b.end!==undefined){own.push(b);const next=head.sections[++section];if(next&&next.kind!==1&&next.kind!==4)return taken();continue}
  if(b.t){
   const rows=[];for(const r of b.t.rows){const c=cost({t:{rows:[r]}});if(c>left)break;left-=c;rows.push(r)}
   if(rows.length)own.push({t:{...b.t,rows}});
   if(rows.length<b.t.rows.length)return left>most/2?{heavy:true}:taken(true);
   continue;
  }
  const c=cost(b);if(c<=left){left-=c;own.push(b);if(b.r?.some(r=>r.break==='page'))return taken();continue}
  if(left<=most/2)return taken(true);
  if(!b.r?.every(r=>Array.isArray(r)))return {heavy:true};
  // One endless paragraph: its beginning.
  const r=[];for(const [look,text] of b.r){let n=0;left-=20;while(n<text.length&&left>0)left-=text[n++]==='\t'?60:1;if(n)r.push([look,text.slice(0,n)]);if(left<=0)break}
  own.push({...b,r});return taken(true);
 }
 return whole?taken():null;
};

// ---- what has no end
// A page is set in pieces, and none may be so large that the window waits for it. So a cell with
// very much in it goes on in further rows, a long table in further tables, and of a box, a head
// or a note only as much is set as could ever be seen; the rest goes to the end of the file.
// `load` counts paragraphs, and letters as if every ONE of them were a further paragraph.
// Tables in tables are set several times over: a table that holds more than NEST cells in further
// ones keeps only what they say.
// In a cell narrower than SLIM points the same letters make more lines.
const SLIM=100,tight=(t,c,slim=1)=>Math.max(slim,Math.min(SLIM/Math.max(t.wide.slice(c.at,c.at+c.span[0]).reduce((a,b)=>a+b,0),1),20));
const NEST=2000,CELL=400,TABLE=800,BOX=400,HEAD=150,ONE=300;
const load=(b,head,slim=1)=>b.t?b.t.rows.reduce((a,row)=>row.cells.reduce((a,c)=>a+.2+many(c.blocks,head,tight(b.t,c,slim)),a),0):1+weigh(b,head)*slim/ONE+(b.r||[]).reduce((a,r)=>a+(r.thing?boxed(r.thing,head):0),0)+(b.float?boxed(b.float,head):0);
const many=(list,head,slim)=>list.reduce((a,b)=>a+load(b,head,slim),0),boxed=(t,head)=>t.boxes.reduce((a,b)=>a+many(b.blocks,head),0);
const wordsIn=b=>b.t?b.t.rows.flatMap(r=>r.cells.flatMap(c=>c.blocks.flatMap(wordsIn))):[(b.r||[]).filter(Array.isArray).map(r=>r[1]).join(''),...(b.r||[]).flatMap(r=>r.thing?r.thing.boxes.flatMap(x=>x.blocks.flatMap(wordsIn)):[])].filter(t=>/\S/.test(t));
// As much of the list as `most` holds; what is left goes to `rest`.
function held(list,most,head,rest){
 let left=most;const n=list.findIndex((b,i)=>(left-=load(b,head))<0&&i>0);if(n<0)return list;
 for(const b of list.slice(n))for(const t of wordsIn(b))rest.push([t,false]);return list.slice(0,n);
}
FileView.kit.paperTame=function(list,head,rest=[]){
 const thing=t=>t.boxes.some(b=>b.blocks.length>1||b.blocks[0]?.t)?{...t,boxes:t.boxes.map(b=>({...b,blocks:held(tame(b.blocks),BOX,head,rest)}))}:t;
 const nested=(blocks,deep=0)=>blocks.reduce((a,b)=>b.t?b.t.rows.reduce((a,r)=>r.cells.reduce((a,c)=>a+(deep?1:0)+nested(c.blocks,1),a),a):a,0);
 const plain=list=>list.flatMap(b=>b.t?b.t.rows.flatMap(r=>r.cells.flatMap(c=>plain(c.blocks))):[b]);
 const tame=(list,deep=0)=>list.flatMap(b=>{
  if(b.float)return [{...b,float:thing(b.float)}];
  if(b.r)return b.r.some(r=>r.thing)?shorter({...b,r:b.r.map(r=>r.thing?{...r,thing:thing(r.thing)}:r)},head):shorter(b,head);
  if(!b.t)return [b];
  const flat=!deep&&nested([b])>NEST;
  return split({t:{...b.t,rows:lower(b.t.rows.map(r=>({...r,cells:r.cells.map(c=>({...c,blocks:tame(flat?plain(c.blocks):c.blocks,1)}))})),head,rest,b.t)}},head);
 });
 return tame(list);
};
// A row with more in it than a piece may hold, as several without a line between them.
function lower(rows,head,rest,t){
 const out=[],more=[];
 rows.forEach((row,i)=>{
  const slim=row.cells.map(c=>tight(t,c)),heavy=row.cells.map((c,k)=>many(c.blocks,head,slim[k])),parts=Math.ceil(Math.max(Math.max(0,...heavy)/CELL,heavy.reduce((a,b)=>a+b,0)/TABLE));
  if(parts<2){out.push(row);more.push(0);return}
  if(row.exact){out.push({...row,cells:row.cells.map(c=>({...c,blocks:held(c.blocks,CELL/row.cells.length,head,rest)}))});more.push(0);return}
  const cut=row.cells.map((c,k)=>{const all=[];let left=0;for(const b of c.blocks){if(left<=0){all.push([]);left=Math.max(heavy[k]/parts,1)}all.at(-1).push(b);left-=load(b,head,slim[k])}return all});
  const n=Math.max(...cut.map(c=>c.length));
  for(let k=0;k<n;k++)out.push({...row,head:false,whole:false,high:k?0:row.high,cells:row.cells.map((c,j)=>({...c,blocks:cut[j][k]||[],anchor:0,span:[c.span[0],k===n-1?c.span[1]:1],
   inset:c.inset.map((v,q)=>q===0&&k||q===2&&k<n-1?0:v),edges:c.edges.map((e,q)=>q===0&&k||q===2&&k<n-1?null:e)}))});
  more.push(n-1);
 });
 // A cell that began further up reaches over all the new rows.
 if(!more.some(n=>n))return rows.length===out.length?out:rows;
 let at=0;rows.forEach((row,i)=>{const own=out[at+more[i]];own.cells=own.cells.map(c=>{let by=0;for(let j=i+1;j<i+c.span[1]&&j<more.length;j++)by+=more[j];return by?{...c,span:[c.span[0],c.span[1]+by]}:c});at+=more[i]+1});
 return out;
}
// A very long table comes as several below each other.
function split(b,head){
 if(!b.t)return [b];const each=b.t.rows.map(r=>load({t:{...b.t,rows:[r]}},head));
 if(b.t.rows.length<=ROWS*1.5&&each.reduce((a,n)=>a+n,0)<=TABLE*1.5)return [b];
 const out=[],{rows}=b.t;let from=0,reach=0,now=0;
 rows.forEach((r,i)=>{if((i-from>=ROWS||now+each[i]>TABLE)&&i>from&&i>=reach){out.push({t:{...b.t,rows:rows.slice(from,i)}});from=i;now=0}now+=each[i];for(const c of r.cells)reach=Math.max(reach,i+c.span[1])});
 out.push({t:{...b.t,rows:rows.slice(from)}});return out;
}

FileView.kit.pieces={LONG,BOX,HEAD,TABLE,FAR,tall,weigh,load,held,shorter};
}
