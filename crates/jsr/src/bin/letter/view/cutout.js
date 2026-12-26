'use strict';
// Which part of a page a card shows: without its empty edges, from its first line or from a little above what was found.
// Told in shares of the page, [left,top,right,bottom]: `left` and `right` are where its content begins and ends, `top` is
// where the card begins and `bottom` where the last thing on the page ends. Whenever it is not plain what is edge and what
// is content, the whole width is shown: rather an empty edge than half a word.
{
const {make,clamp}=FileView.kit;
// Of what is as wide as high at most this much is seen at once, and no part narrower than LEAST is blown up. A column may
// be, down to COLUMN: nothing else is seen beside it then. One below NARROW is not shown alone without room beside it. The
// found line stands about AT down from the beginning.
const FULL=1.12,LEAST=.42,NARROW=.2,COLUMN=.28,AT=.35,MARKS=24,AIR=.02,LETTER=.003;
const share=(r,w,h)=>[r[0]/w,r[1]/h,r[2]/w,r[3]/h];

// Where anything stands on a drawn page. The paper is what most of it is; anything else counts, but no single speck of a
// scan. A photo, and a scan with a dark rim, have no edge that could go: null.
const WIDE=360,OFF=24,PAPER=.55,RIM=.012;
function inked(image){
 const across=image.naturalWidth||image.width,down=image.naturalHeight||image.height,w=Math.min(WIDE,across||0),h=Math.round(w*down/across);if(!w||!h||h>2000)return null;
 const c=make('canvas');c.width=w;c.height=h;const pen=c.getContext?.('2d',{willReadFrequently:true});if(!pen)return null;pen.drawImage(image,0,0,w,h);
 return inkedIn(pen.getImageData(0,0,w,h).data,w,h);
}
function inkedIn(d,w,h){
 const light=new Uint8Array(w*h),many=new Uint32Array(32);
 for(let i=0;i<light.length;i++){light[i]=(d[i*4]*2+d[i*4+1]*5+d[i*4+2])>>3;many[light[i]>>3]++}
 const paper=many.indexOf(Math.max(...many))*8+4,cols=new Uint32Array(w),rows=new Uint32Array(h);let own=0;
 for(let y=0,i=0;y<h;y++)for(let x=0;x<w;x++,i++)if(Math.abs(light[i]-paper)>OFF){cols[x]++;rows[y]++}else own++;
 if(own<PAPER*w*h)return null;
 const from=(a,least)=>{let i=0;while(i<a.length&&a[i]<least)i++;return i},to=(a,least)=>{let i=a.length-1;while(i>=0&&a[i]<least)i--;return i+1};
 const l=from(cols,2),r=to(cols,2),t=from(rows,2),b=to(rows,2);if(r<=l||b<=t)return [0,0,1,1];
 return l<w*RIM||r>w*(1-RIM)?[0,t/h,1,b/h]:[l/w,t/h,r/w,b/h];
}
// The same of a page that is built of letters and pictures.
function standing(page){
 let l=1,t=1,r=0,b=0;const o=page.getBoundingClientRect(),add=x=>{if(x.width<1||x.height<1)return;l=Math.min(l,(x.left-o.left)/o.width);t=Math.min(t,(x.top-o.top)/o.height);r=Math.max(r,(x.right-o.left)/o.width);b=Math.max(b,(x.bottom-o.top)/o.height)};
 const walk=document.createTreeWalker(page,NodeFilter.SHOW_TEXT),range=document.createRange();
 while(walk.nextNode())if(walk.currentNode.data.trim()){range.selectNodeContents(walk.currentNode);for(const x of range.getClientRects())add(x)}
 for(const x of page.querySelectorAll('img,svg'))add(x.getBoundingClientRect());
 return r>l&&b>t?[l,t,r,b].map(x=>clamp(x,0,1)):[0,0,1,1];
}

// What the words from one height to another cover from side to side without a gap, where the place is: its column.
function columnOf(words,[l,t,r,b],from,till){
 const gap=(b-t)*.7,runs=[];
 for(const w of words.filter(w=>w[3]>from&&w[1]<till).sort((x,y)=>x[0]-y[0])){const last=runs.at(-1);if(last&&w[0]<=last[1]+gap)last[1]=Math.max(last[1],w[2]);else runs.push([w[0],w[2]])}
 return runs.find(([a,c])=>a<=l+1&&c>=r-1)||null;
}
// `words`: the boxes of its words, `hit`: the box of what was found, all in the measure of the page, w x h. `box`: where
// anything stands, in shares, or null where nobody knows.
function cutout({w,h,words=[],hit=null,box=null}){
 // A word can hang over the edge of its page, or stand beside it.
 const on=x=>[clamp(x[0],0,w),clamp(x[1],0,h),clamp(x[2],0,w),clamp(x[3],0,h)],there=x=>x[2]>x[0]&&x[3]>x[1];
 words=words.map(on).filter(there);hit&&=on(hit);if(hit&&!there(hit))hit=null;
 let [l,t,r,b]=box||[0,0,1,1];
 // What the drawing shows too faintly, its words know.
 if(box)for(const x of words){const s=share(x,w,h);l=Math.max(0,Math.min(l,s[0]));t=Math.max(0,Math.min(t,s[1]));r=Math.min(1,Math.max(r,s[2]));b=Math.min(1,Math.max(b,s[3]))}
 if(!hit){const [left,right]=edge(l,r);return {cut:[left,Math.max(0,t-AIR*(right-left)*w/h),right,b]}}
 // A column alone, unless something that is seen with it goes on beside it: then as wide as that.
 const high=hit[3]-hit[1];let from=t,beside=null,own=box&&columnOf(words,hit,hit[1]-5*high,hit[3]+5*high);
 for(let i=0;own&&i<8;i++){
  const [a,c]=own.map(x=>x/w);from=begin(a,c);
  const till=(from+(c-a)*FULL*w/h)*h,all=columnOf(words,hit,Math.min(from*h,hit[1]),Math.max(till,hit[3]))||own;
  if(all[0]<own[0]||all[1]>own[1]){own=[Math.min(own[0],all[0]),Math.max(own[1],all[1])];continue}
  // How far it is to what stands left and right of it, or to the edge of the page.
  const seen=words.filter(x=>x[3]>from*h&&x[1]<till),free=(from,to)=>Math.max(0,(to-from)/w-LETTER);
  beside=[free(Math.max(0,...seen.filter(x=>x[2]<=own[0]+1).map(x=>x[2])),own[0]),free(own[1],Math.min(w,...seen.filter(x=>x[0]>=own[1]-1).map(x=>x[0])))];
  // A narrow one takes the empty room beside it. The cell of a table has none: it is shown with its row.
  const lacks=Math.max(0,(c-a<NARROW?LEAST:COLUMN)-(c-a)),right=Math.min(lacks,beside[1]),left=Math.min(lacks-right,beside[0]);
  if(c-a<NARROW&&left+right<lacks)beside=null;
  else{l=a-left;r=c+right;beside=[beside[0]-left,beside[1]-right]}
  break;
 }
 if(!beside)from=begin(l,r);
 const [left,right]=beside?[l,r]:edge(l,r);return {cut:[left,from,right,b],beside};
 // Where a line begins, never in the middle of one; near the end of the page so far up that the card is full.
 function begin(a,c){
  const tall=Math.max(c-a,NARROW)*FULL*w/h,air=AIR*(c-a)*w,goal=Math.min(hit[1]/h-tall*AT,b-tall);if(goal<=t)return Math.max(0,t-air/h);
  const own=words.filter(x=>x[2]>a*w&&x[0]<c*w),clean=y=>!own.some(x=>x[1]<y-1&&x[3]>y+1);
  const tops=own.map(x=>x[1]).filter(y=>y<=goal*h+1&&y>=t*h-1).sort((x,y)=>y-x);
  // Between two lines, and nothing of the one before.
  const top=tops.find(clean);if(top==null)return clamp(Math.min(goal*h,hit[1])/h,t,b);
  const last=Math.max(0,...own.filter(x=>x[3]<=top+1).map(x=>x[3]));return clamp(Math.max(top-air,Math.min((top+last)/2,top))/h,0,b);
 }
}
// Little on a page is not blown up.
const edge=(l,r)=>{const right=Math.min(1,Math.max(r,l+LEAST));return [Math.max(0,Math.min(l,right-LEAST)),right]};
// The found places nearest to the one that is meant, that one first: [left,top,right,bottom,1 on a dark ground].
function marksOf(found,at,w,h){
 const own=found[at]||[],near=(m)=>Math.abs(m[1]-own[0][1]);
 const rest=own.length?found.filter((_,k)=>k!==at).flat().filter(m=>!m[5]).sort((x,y)=>near(x)-near(y)):[];
 return [...own,...rest].slice(0,MARKS).map(m=>[...share(m,w,h).map(x=>clamp(x,0,1)),m[4]?1:0]);
}

Object.assign(FileView.kit,{inked,inkedIn,standing,cutout,marksOf,FULL});
}
