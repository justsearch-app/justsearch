'use strict';
// The words of a page and where they stand: as the file has them, as text recognition read them,
// and which of them the search found.
{
const {make,found,differs}=FileView.kit;
const ruler=document.createElement('canvas').getContext?.('2d')||null;

// What text recognition read on a page: whole lines with their places. A word stands about where
// its letters come in a line set in an ordinary type; a line that runs upwards is one piece.
function readWords(lines){
 const all=[];
 for(const [text,[l,t,r,b],goesOn] of lines||[]){
  const wide=s=>ruler?ruler.measureText(s).width:s.length;if(ruler)ruler.font='100px sans-serif';
  const flat=r-l>(b-t)*.8||text.length<3,full=wide(text)||1,x=i=>l+(r-l)*wide(text.slice(0,i))/full;let before='\n';
  for(const m of text.matchAll(/\S+/gu)){
   const ends=[0];for(const c of m[0])ends.push(ends.at(-1)+c.length);
   const edges=flat?ends.map(i=>x(m.index+i)):[];
   all.push({text:m[0],before,rect:flat?[edges[0],t,edges.at(-1),b]:[l,t,r,b],edges,seen:true,apart:!goesOn});before=' ';
  }
 }
 return all;
}
// Text recognition reads a page that lies on its side upright, and tells its places there. Which
// way it turned the page is found from the drawing: read rightly, the lines lie on the ink.
// Quarters to the right; 0 also where that is not plain.
function quarter(ink,w,h,size,lines){
 let all=0;for(let i=0;i<ink.length;i++)all+=ink[i];if(!all||!lines.length)return 0;
 const share=k=>{
  // The page as it was read, in the measure the lines have, and back onto the drawing.
  const [W,H]=k%2?[size[1],size[0]]:size;let hit=0;
  for(const [,[l,t,r,b]] of lines){
   if(r>W+2||b>H+2)return 0;
   const [x0,y0,x1,y1]=k===1?[t/H,1-r/W,b/H,1-l/W]:k===2?[1-r/W,1-b/H,1-l/W,1-t/H]:k===3?[1-b/H,l/W,1-t/H,r/W]:[l/W,t/H,r/W,b/H];
   for(let y=Math.max(0,Math.floor(y0*h));y<Math.min(h,y1*h);y++)for(let x=Math.max(0,Math.floor(x0*w));x<Math.min(w,x1*w);x++)hit+=ink[y*w+x];
  }
  return hit/all;
 };
 const [as,...turned]=[0,1,2,3].map(share),best=Math.max(...turned);
 return best>=.6&&best>=1.5*as?turned.indexOf(best)+1:0;
}
// The dark parts of a page, small: enough to tell lines from the space between them.
function inkOf(image,size,at=null){
 const s=Math.min(1,700/Math.max(...size)),w=Math.max(1,Math.round(size[0]*s)),h=Math.max(1,Math.round(size[1]*s));
 const canvas=document.createElement('canvas'),c=canvas.getContext?.('2d',{willReadFrequently:true});if(!c)return null;
 Object.assign(canvas,{width:w,height:h});if(at){c.fillStyle='#fff';c.fillRect(0,0,w,h);c.drawImage(image,...at.map(x=>x*s))}else c.drawImage(image,0,0,w,h);
 const px=c.getImageData(0,0,w,h).data,ink=new Uint8Array(w*h),tones=new Uint32Array(256);
 for(let i=0;i<ink.length;i++){ink[i]=(px[4*i]*77+px[4*i+1]*150+px[4*i+2]*29)>>8;tones[ink[i]]++}
 let ground=0,sum=0;while(sum+tones[ground]<ink.length/2)sum+=tones[ground++];
 for(let i=0;i<ink.length;i++)ink[i]=Math.abs(ink[i]-ground)>60?1:0;
 return [ink,w,h];
}
// A page as it was read: turned upright with its size. Its lines are known only that way.
const lying={of(data,image){const seen=inkOf(image,[data.width,data.height]);return seen?quarter(...seen,[data.width,data.height],data.read):0},
 on(photo,size,read){const seen=photo.image&&inkOf(photo.image,size,photo.at);return seen?quarter(...seen,size,read):0}};
function upright(data,image,known){
 const lines=data.read||[],size=[data.width,data.height];
 const k=known??(lines.length&&!data.words.some(w=>w.seen)?lying.of(data,image):0);
 if(!k)return {k,image,data:{...data,read:lines.some(([,[,,r,b]])=>r>size[0]+2||b>size[1]+2)?[]:lines}};
 const [w,h]=k%2?[size[1],size[0]]:size,el=make('div','fvTurned');el.append(image);
 Object.assign(el.style,{width:size[0]/w*100+'%',height:size[1]/h*100+'%',transform:'translate(-50%,-50%) rotate('+90*k+'deg)'});
 // What the page itself says out of sight stands as it was drawn: only what was read is kept.
 return {k,image:el,data:{...data,width:w,height:h,words:[]}};
}

// What was read in the picture that lies on top of a slide. Where a line does not stand in it, or the
// picture lies on its side, nobody knows the place of a word: then the whole picture stands for it.
function inPicture(read,photo,size){
 if(!read?.length||!photo)return [];
 const [l,t,w,h]=photo.at,whole=[l,t,l+w,t+h],inside=([a,b,c,d])=>a>=l-2&&b>=t-2&&c<=whole[2]+2&&d<=whole[3]+2;
 const sure=read.every(([,at])=>inside(at))&&!lying.on(photo,size,read);
 return readWords(read).map(word=>sure?word:{...word,rect:whole,edges:[]});
}

// Where the page has a word of its own that can be seen, it says there itself what it says.
function wordsOn(data){
 const own=data.words.filter(w=>w.seen).map(w=>w.rect),half=(a,b,c,d)=>Math.min(b,d)-Math.max(a,c)>.5*Math.min(b-a,d-c);
 const said=([l,t,r,b])=>own.some(o=>half(l,r,o[0],o[2])&&half(t,b,o[1],o[3]));
 return [...data.words,...readWords(data.read).filter(w=>!said(w.rect))];
}
// The words one match reaches over, each with the first and the last letter it has of them.
const reached=(from,[a,b])=>{const all=new Map();for(let i=a;i<b;i++){const at=from[i];if(!at)continue;const p=all.get(at[0]);if(p)p[1]=at[1];else all.set(at[0],[at[1],at[1]])}return [...all]};
// The boxes of one match; none when the page shows nothing there.
function boxes(words,from,match){
 const out=[];
 for(const [n,[i,j]] of reached(from,match)){
  const w=words[n];if(!w.seen)continue;
  if(w.places){for(const p of w.places(i,j))out.push([...p,false,!!w.aside]);continue}
  const [l,t,r,bottom]=w.rect,edges=w.edges,exact=edges.length===Array.from(w.text).length+1;
  out.push([...(exact?[edges[i],t,edges[j+1],bottom]:[l,t,r,bottom]),!!w.dark,!!w.aside]);
 }
 return out;
}

// Words into `parent`, with the found ones marked and the differences to another file among them; both may reach over
// several parts. parts: [words, a function that makes what they stand in]. put(hit,mark) is told each mark.
// only: the letters from one place to another, where the rest has no room.
function marked(parent,parts,{hits=[],put,others=[],here=0,only=[0,Infinity]}){
 let at=0,h=0,o=0;
 for(const [text,inside] of parts){
  let i=Math.max(0,only[0]-at);const last=Math.min(text.length,only[1]-at),into=i<last&&inside?inside(parent):parent;
  while(i<last){
   while(h<hits.length&&hits[h][1]<=at+i)h++;
   while(o<others.length&&others[o].to<=at+i&&others[o].from<at+i)o++;
   const other=others[o],on=other&&other.from<=at+i;if(on&&other.from===other.to){into.append(differs(other,here));o++;continue}
   const hit=hits[h],lit=hit&&hit[0]<=at+i,end=Math.min(last,(lit?hit[1]:hit?hit[0]:Infinity)-at,(on?other.to:other?other.from:Infinity)-at);
   const piece=text.slice(i,end);let to=into;if(on){to=differs(other,here);into.append(to)}
   if(lit){const m=make('mark','',piece);to.append(m);put?.(hit,m)}else to.append(piece);
   i=end;
  }
  at+=text.length;
 }
 for(;o<others.length;o++)if(others[o].from===others[o].to&&others[o].from>=at)parent.append(differs(others[o],here));
}

// Found words that were set here are coloured themselves, dark letters on yellow: a mark laid over
// them hides them on a dark ground.
// What has left the page is forgotten.
function lights(){
 if(!globalThis.Highlight||!globalThis.CSS?.highlights)return null;const all=CSS.highlights;let h=all.get('fvFound');if(!h)all.set('fvFound',h=new Highlight());
 for(const r of [...h])if(!r.startContainer.isConnected)h.delete(r);return h;
}
// What was laid while its file was hidden is not drawn when it comes to sight: laid anew, it is. Not before it stands there:
// the ground needs --pace to come back.
FileView.relight=()=>setTimeout(()=>{const h=globalThis.CSS?.highlights?.get('fvFound');if(h?.size){const all=[...h];h.clear();for(const r of all)h.add(r)}},200);
function lettersIn(all,from,match){
 const parts=reached(from,match);return parts.some(([n])=>!all[n].letters)?[]:parts.map(([n,[i,j]])=>held(all[n].letters(i,j)));
}
// A live range lets go of its letters when the sheet around them is moved, as an opening row does.
const held=r=>globalThis.StaticRange?new StaticRange(r):r;

// ---- which match the list shows
const squeezed=t=>{let out='';const at=[];for(let i=0;i<t.length;i++)if(/[\p{L}\p{N}]/u.test(t[i])){out+=t[i].toLocaleLowerCase();at.push(i)}return [out,at]};
// One of the lines is said there, seen or not.
const notes=(p,lines)=>{const [text]=squeezed(p.text);return (lines||[]).some(line=>{const want=squeezed(String(line||''))[0].slice(0,60);return want.length>=8&&text.includes(want)})};
// Where a passage stands on a page although no word of it is marked, as for a match by meaning.
function passageOn(p,lines){
 const [text,at]=squeezed(p.text);
 for(const line of lines||[]){
  const want=squeezed(String(line||''))[0].slice(0,60);if(want.length<8)continue;
  const i=text.indexOf(want);if(i>=0)return boxes(p.words,p.from,[at[i],at[i+want.length-1]+1]);
 }
 return [];
}
// The match that the list shows, by the letters around it. Its passage can begin on the page before,
// and its first words can stand in the file twice.
const AROUND=40,SURE=48;
const beside=(text,[a,b])=>[[...squeezed(text.slice(Math.max(0,a-4*AROUND),a))[0]].slice(-AROUND).reverse(),[...squeezed(text.slice(b,b+4*AROUND))[0]].slice(0,AROUND)];
const alike=(x,y)=>{let i=0;while(i<x.length&&x[i]===y[i])i++;return i};
function sides(lines,re){
 for(const line of lines||[]){const text=String(line||''),all=found(text,re).map(m=>beside(text,m));if(all.length)return all}
 return null;
}
function saying(text,spans,wants){
 let best=null;
 spans.forEach((m,k)=>{
  const [before,after]=beside(text,m);
  for(const [b,a] of wants){const most=b.length+a.length,score=alike(b,before)+alike(a,after);if(score>=Math.min(8,most)&&score&&(!best||score>best.score))best={k,score,sure:score>=Math.min(SURE,most)&&most>=8}}
 });
 return best;
}
function shownIn(p,spans,all,lines,re){const wants=sides(lines,re);return (wants&&saying(p.text,spans,wants)?.k)??inside(all,passageOn(p,lines))}
// Of several matches the one inside the quoted passage.
const inside=(all,said)=>Math.max(0,all.findIndex(m=>said.some(([l,t,r,b])=>m[0][0]>=l-1&&m[0][2]<=r+1&&m[0][1]>=t-1&&m[0][3]<=b+1)));

Object.assign(FileView.kit,{ruler,quarter,lying,upright,inPicture,wordsOn,boxes,marked,lights,lettersIn,notes,passageOn,sides,saying,shownIn});
}
