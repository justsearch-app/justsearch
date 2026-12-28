'use strict';
// A Space an assistant put together: laid out once by the days its files are about, the first time the
// person looks at it, and what a card says of its file. From then on it is a Space like any other.
// Which files, days and words these are comes with the Space (shelf.rs).
window.Made=(()=>{
 const WIDE=300,GAP=18,SIDE=14,HEAD=44,APART=28;
 // How high such a card gets with a page or a photo on it.
 const LIMIT=264;
 // And how low it gets: the name of an empty file grows over two lines, seen from afar. What an assistant says stands
 // there alone, without the first words of its file, and has room below it, too.
 const low=said=>said.note?138:124;
 // "14 Mar 2024"; the year only where the heading over the card doesn't say it.
 function day(said,heading=''){
  const [y,m,d]=(said?.day||'').split('-');if(!y||!m)return '';
  const form={month:'short',...(d?{day:'numeric'}:{}),...(d&&heading.includes(y)?{}:{year:'numeric'})};
  const words=new Intl.DateTimeFormat(LANGUAGE.dates,form).format(new Date(+y,m-1,d||15));
  // Some systems write "Sept", the only month of four letters.
  return LANGUAGE.code==='en'?words.replace('Sept','Sep'):words;
 }
 // Headings that only say the time are written by the program, in English, and are known again by that: they are
 // shown in the language of the window and stay as they are written.
 const months=()=>Object.fromEntries([...Array(12).keys()].map(m=>[new Intl.DateTimeFormat('en-US',{month:'short'}).format(new Date(2001,m,15)),new Intl.DateTimeFormat(LANGUAGE.dates,{month:'short'}).format(new Date(2001,m,15))]));
 function heading(name){
  if(LANGUAGE.code==='en')return name;if(name==='No date')return t('No date');
  const all=months(),said=/^([A-Z][a-z]{2})(?:–([A-Z][a-z]{2}))?( \d{4})$/u.exec(name);
  return said&&all[said[1]]&&(!said[2]||all[said[2]])?all[said[1]]+(said[2]?'–'+all[said[2]]:'')+said[3]:name;
 }
 // The months a heading names, as numbers of a year: "Mar 2024", "Jan–Mar 2024", "2024", in English or German, in short or
 // in full, so that one the person wrote counts too. Null for any other heading.
 let named=null;
 function stretch(name){
  named||=['en','de'].map(l=>[...Array(12).keys()].map(m=>new Intl.DateTimeFormat(l,{month:'long'}).format(new Date(2001,m,15)).toLowerCase()));
  const said=/^(?:(\p{L}{3,})\.?(?:\s?[–-]\s?(\p{L}{3,})\.?)? )?(\d{4})$/u.exec(name.trim());if(!said)return null;
  const at=word=>{if(/^mrz$/iu.test(word))return 2;for(const all of named){const m=all.findIndex(full=>full.startsWith(word.toLowerCase()));if(m>=0)return m}return -1};
  const first=said[1]?at(said[1]):0,last=said[2]?at(said[2]):said[1]?first:11;
  return first<0||last<first?null:{year:+said[3],first,last};
 }
 // The group such a day belongs to, where the headings of a Space are months: one alone can mean anything.
 function month(day,groups){
  const [y,m]=(day||'').split('-').map(Number);if(!y||!m)return null;
  const all=groups.map(g=>[g,stretch(g.name)]).filter(([,s])=>s),of=all.filter(([,s])=>s.year===y&&m-1>=s.first&&m-1<=s.last);
  return all.length>1&&of.length===1?of[0][0]:null;
 }
 const height=(list,head)=>list.reduce((h,c)=>h+c.high+GAP,-GAP)+(head?HEAD+SIDE:0);
 // The cards of a group in this many columns, filled one after the other, none higher than `most`.
 function columns(list,most){
  const out=[[]];let high=0;
  for(const c of list){if(high&&high+GAP+c.high>most){out.push([]);high=0}out.at(-1).push(c);high+=(high?GAP:0)+c.high}
  return out;
 }
 // As even as they get without one more column.
 function even(list,most){
  const n=columns(list,most).length;let low=Math.max(...list.map(c=>c.high)),high=Math.max(most,low);
  while(high-low>8){const mid=(low+high)/2;if(columns(list,mid).length<=n)high=mid;else low=mid}
  return columns(list,high);
 }
 // Groups follow each other from left to right, short ones below each other, as columns in a newspaper.
 function flow(groups,most,put){
  let x=0,y=0,wide=0,right=0,low=0;
  for(const g of groups){
   const pad=g.head?SIDE:0,top=g.head?HEAD:0,room=most-top-pad,all=even(g.cards,room),w=all.length*(WIDE+GAP)-GAP+2*pad;
   const h=Math.max(...all.map(c=>height(c,false)))+top+pad;
   if(y&&(y+h>most||w>wide)){x+=wide+APART;y=0;wide=0}
   if(put)all.forEach((column,i)=>{let at=y+top;for(const c of column){put(c,x+pad+i*(WIDE+GAP),at);at+=c.high+GAP}});
   wide=Math.max(wide,w);right=Math.max(right,x+w);low=Math.max(low,y+h);y+=h+APART;
  }
  return {w:right,h:low};
 }
 const byDay=list=>list.map((c,i)=>[c,i]).sort(([a,i],[b,j])=>(a.day||'9').localeCompare(b.day||'9')||i-j).map(([c])=>c);
 // cards: {handle,high,day}. groups: {cards:[handles]}. shape: how much wider than high the room is.
 // Of all heights for the columns the one is taken that shows everything largest.
 function plan(cards,groups,shape){
  const by=new Map(cards.map(c=>[c.handle,c])),tied=new Set(groups.flatMap(g=>g.cards)),to=new Map();
  const all=groups.map(g=>({head:true,cards:byDay(g.cards.map(h=>by.get(h)).filter(Boolean))})),loose=byDay(cards.filter(c=>!tied.has(c.handle)));
  if(loose.length)all.push({head:false,cards:loose});
  const some=all.filter(g=>g.cards.length);if(!some.length)return to;
  const least=Math.max(...cards.map(c=>c.high))+HEAD+SIDE,most=some.reduce((h,g)=>h+height(g.cards,g.head)+APART,0);
  let best=least,far=-1;
  for(let h=least;h<Math.max(most,least)*1.1;h*=1.05){const r=flow(some,h),z=Math.min(shape*1000/r.w,1000/r.h);if(z>far*1.01){far=z;best=h}}
  flow(some,best,(c,x,y)=>to.set(c.handle,{x:Math.round(x),y:Math.round(y)}));
  return to;
 }

 // ---- news of one while the window is open: nothing opens by itself
 let known=null,news=0;
 function heard(spaces,current,{offer,choose}){
  const made=spaces.filter(s=>s.by&&s.new),before=known;known=new Set(made.map(s=>s.id));
  if(news&&!known.has(news)){news=0;offer(null)}
  const s=before&&made.find(s=>!before.has(s.id)&&s.id!==current);if(!s)return;
  news=s.id;offer(t('{who} put together “{space}”',{who:s.by,space:s.name}),()=>{news=0;choose(s.id)});
 }
 // What one added to a Space of the person's is asked about until it was answered, also by the next window: it can
 // go again in one step. all: {id,by,space,cards}. offer(words,acts) gives back what takes the offer back.
 const answered=new Set(),open=new Map();
 function added(all,spaces,{offer,show,undo,done,name}){
  const now=new Map();
  for(const a of all)if(!answered.has(a.id)&&spaces.some(s=>s.id===a.space)){const key=a.space+' '+a.by;now.set(key,[...(now.get(key)||[]),a])}
  for(const [key,one] of open)if(!now.has(key)){open.delete(key);one.close()}
  for(const [key,news] of now){
   const one=open.get(key)||{},{space,by}=news[0],cards=news.flatMap(a=>a.cards),n=cards.length;one.about={space,cards};one.ids=news.map(a=>a.id);
   const words=many(n,'{who} added a file to “{space}”','{who} added {n} files to “{space}”',{who:by||t('An assistant'),space:name(space)});if(one.words===words)continue;
   one.close?.();one.words=words;open.set(key,one);
   const over=()=>{open.delete(key);for(const id of one.ids){answered.add(id);done(id)}};
   one.close=offer(words,[[t('Show'),()=>show(one.about),true],[t('Undo'),()=>{over();undo(one.about)}],[t('Keep'),over]]);
  }
 }
 return {day,heading,month,plan,heard,added,WIDE,low,LIMIT};
})();
