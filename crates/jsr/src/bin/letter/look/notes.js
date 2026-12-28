'use strict';
// What the person wrote and kept in their Spaces, found by the search as well: words typed on the ground or on a page,
// passages kept and what an assistant's card says. The index knows none of it, the page has it all. Owner: search bar and results.
window.Notes=(()=>{
 const MOST=3;let shown='',at=()=>null;
 const plain=text=>String(text||'').normalize('NFD').replace(/\p{M}/gu,'').toLocaleLowerCase();
 // Every word that says something has to stand in the note, at the beginning of a word; a long one also inside of one.
 function asked(question,little){
  const all=wordsIn(plain(question)),telling=all.filter(w=>!little?.has(w));
  return telling.some(w=>w.length>1)?telling:[];
 }
 function holds(text,words){
  const own=wordsIn(plain(text));
  return words.every(w=>own.some(o=>o.startsWith(w)||w.length>4&&o.includes(w)));
 }
 // All that is written in the person's Spaces, the present one first. Nothing of the guide among it.
 function* written(){
  const {S,files}=Shelf,spaces=S.spaces.filter(s=>!Guide.apart(s.id,S.current)).sort((a,b)=>(b.id===S.current)-(a.id===S.current));
  for(const s of spaces){
   for(const one of Strokes.whole({space:s.id}))if(one.kind==='text')yield {space:s.id,text:one.text,box:Ink.box(one)};
   for(const f of files.values()){
    if(f.space!==s.id||f.state==='left-out')continue;
    for(const one of f.strokes||[])if(one.kind==='text')yield {space:s.id,text:one.text,card:f.handle,of:f.name};
    for(const text of [f.passage?.words,f.said?.note])if(text)yield {space:s.id,text,card:f.handle,of:f.name};
   }
  }
 }
 // only: the notes of this Space alone.
 function find(question,little,only=0){
  const words=asked(question,little),found=[],had=new Set();if(!words.length)return found;
  for(const note of written()){
   if(only&&note.space!==only)continue;
   const key=note.space+' '+compact(note.text);
   if(!had.has(key)&&holds(note.text,words)){had.add(key);found.push(note)}
  }
  return found;
 }
 function go(note){
  const {S}=Shelf;if(!S.spaces.some(s=>s.id===note.space))return;
  if(note.space!==S.current)Space.choose(note.space);
  Space.overview();Layout.fold();
  if(note.card)Surface.reveal(note.card);
  else{const b=note.box;Surface.bringBox({x:b.x/10,y:b.y/10,w:b.w/10,h:b.h/10})}
 }
 function row(note){
  const b=make('button','ownNote'),text=make('span','cut'),where=make('span','soft cut');b.type='button';
  text.append(paint(compact(note.text)));where.textContent=note.of?t('{file} in {space}',{file:note.of,space:Shelf.nameOf(note.space)}):Shelf.nameOf(note.space);
  b.append(icon('letters'),text,where);b.dataset.tip=t('Show it in {space}',{space:Shelf.nameOf(note.space)});b.addEventListener('click',()=>go(note));return b;
 }
 function draw(){
  const box=$('ownNotes'),{question='',little=null,here=false,only=0}=at()||{};
  const found=here?find(question,little,only):[],key=JSON.stringify([question,found.map(n=>[n.space,Shelf.nameOf(n.space),n.card,n.of,n.text,n.box?.x,n.box?.y])]);
  if(key===shown)return;shown=key;
  const had=box.contains(document.activeElement);
  box.replaceChildren(...found.slice(0,MOST).map(row));box.hidden=!found.length;
  if(found.length>MOST)box.append(make('span','soft',many(found.length-MOST,'and {n} more of your notes','and {n} more of your notes')));
  if(had&&!box.contains(document.activeElement))input.focus({preventScroll:true});
 }
 return {init(gives){at=gives},draw,find};
})();
