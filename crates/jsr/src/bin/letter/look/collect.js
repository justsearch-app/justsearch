'use strict';
// The offer waits for the last answer, including pictures. It takes room in the field itself:
// no row moves under a hand. Which files the numbers stand for stays with the native side.
window.Collect=(()=>{
 const place=$('collect'),limit=Shelf.MOST;
 let asked=null,offer=null,wait,receive,serial=0;
 function clear(){
  clearTimeout(wait);asked=null;
  if(!offer)return;
  if(offer.getAttribute('aria-expanded')==='true')Popup.close(false);
  place.replaceChildren();offer=null;
 }
 function ready(){
  const c=deskClues.applied();
  return list.data&&!searching()&&!list.asking&&!list.error&&!list.dirty&&!Guide.here()&&
   !c.start&&!c.end&&!c.without&&!c.space&&Array.from(wordsIn(list.question).join('')).length>=2;
 }
 function follow(){
  if(!ready()){clear();return}
  if(asked===list.id)return;
  clear();const id=asked=list.id;
  wait=setTimeout(()=>{if(id===list.id&&ready())send({kind:'gather',id,at:list.data.at})},180);
 }
 hear('collection',data=>{
  if(data.id!==asked||asked!==list.id||!ready())return;
  if(data.revision){receive?.(data);return}
  if(data.count<3||offer)return;
  offer=button('',()=>{if(ready()&&list.id===data.id)show(data)});
  offer.setAttribute('aria-haspopup','dialog');
  offer.setAttribute('aria-expanded','false');
  offer.append(icon('space'),data.cut?many(data.count,'Collect at least {n} file','Collect at least {n} files'):many(data.count,'Collect {n} file','Collect {n} files'));
  place.append(offer);
 });
 function toggle(label,run,cls){
  const b=button('',()=>{const on=b.getAttribute('aria-pressed')!=='true';b.setAttribute('aria-pressed',String(on));run(on)},cls);
  b.setAttribute('aria-pressed','false');b.append(make('span','check','✓'),make('span','term',label));b.firstChild.setAttribute('aria-hidden','true');
  return b;
 }
 function show(original){
  const {name,id}=original,names=[],originalAt=list.data.at;
  let data=original,revision=0,pending=false;
  const there=Shelf.S.spaces.find(s=>s.name.toLowerCase()===name.toLowerCase()),full=Shelf.S.spaces.length>=32;
  const body=make('div','collectBody'),foot=make('div','collectFoot');
  const summary=make('div','collectSummary'),headline=make('span');
  summary.append(headline);
  summary.setAttribute('aria-live','polite');
  function describe(){
   const {count,first,last,waiting,unread}=data;
   const date=d=>Made.day({day:d}),when=first?[date(first),first!==last&&date(last)].filter(Boolean).join(' – '):t('no dates');
   headline.textContent=data.cut?many(count,'At least {n} file, {days}','At least {n} files, {days}',{days:when}):many(count,'{n} file, {days}','{n} files, {days}',{days:when});
   const missing=[waiting&&many(waiting,'{n} file isn’t read yet','{n} files aren’t read yet'),unread&&many(unread,'{n} file couldn’t be read in full','{n} files couldn’t be read in full')].filter(Boolean);
   summary.replaceChildren(headline);
   if(missing.length)summary.append(make('p','',missing.map(said=>said+'.').join(' ')));
  }
  describe();
  summary.id='collectSummary';body.append(summary);
  const selected=new Set(),years=new Map(),choose=make('div','collectYears'),options=make('div','collectOptions');
  const grid=make('div','yearList');
  const moreYears=button(t('Show more'),()=>{grid.classList.add('all');moreYears.hidden=true;grid.children[8].focus()});
  let parts=null,onClose,typed=()=>false;
  const makeSpace=button(there?t('Make another Space'):t('Make Space'),()=>{
   // A name typed without Enter is added first, so the Space never lacks it silently.
   if(makeSpace.disabled||!ready()||asked!==id||typed())return;
   send({kind:'collect',choice:{id,revision:revision||undefined,ties:[...selected],years:parts,another:!!there}});
   Popup.close();
  },'primary');
  const total=make('span','collectTotal');total.setAttribute('role','status');
  // Count each further file once even when several lines lead to it. The year of an
  // undated file is zero. Years too large for one Space are offered in parts.
  function update(){
   const by={...data.years};let n=data.count;
   for(const [year,holds] of data.extra)if(holds.some(t=>selected.has(t))){by[year]=(by[year]||0)+1;n++}
   choose.hidden=n<=limit;parts=null;
   if(!choose.hidden){
    const choices=[];
    for(const [y,all] of Object.entries(by).sort(([a],[b])=>b-a)){
     for(let start=0;start<all;start+=limit){
      const size=Math.min(limit,all-start),key=[Number(y),start/limit],tag=key.join();
      if(!years.has(tag)){
       const b=toggle('',()=>update(),'year');
       b.append(make('span','many'));years.set(tag,b);
      }
      const b=years.get(tag);
      b.querySelector('.term').textContent=size<all?t('{year}, part {n}',{year:+y?y:t('No date'),n:key[1]+1}):+y?y:t('No date');
      b.querySelector('.many').textContent=many(size,'{n} file','{n} files');
      choices.push({b,size,key});
     }
    }
    moreYears.hidden=choices.length<=8||grid.classList.contains('all');
    if(grid.children.length!==choices.length||choices.some(({b},i)=>grid.children[i]!==b))grid.replaceChildren(...choices.map(c=>c.b));
    if(choices.slice(8).some(({b})=>b.getAttribute('aria-pressed')==='true')){
     grid.classList.add('all');moreYears.hidden=true;
    }
    const on=choices.filter(({b})=>b.getAttribute('aria-pressed')==='true');
    parts=on.map(c=>c.key);n=on.reduce((sum,c)=>sum+c.size,0);
   }
   makeSpace.disabled=pending||!n||n>limit;
   total.textContent=choose.hidden&&!selected.size?'':n>limit?many(n-limit,'{n} file too many','{n} files too many'):many(n,'{n} file selected','{n} files selected');
  }
  if(there){
   const go=button(t('Open existing Space'),()=>{Popup.close();Layout.fold();Space.choose(there.id);Files.overview();input.focus()});
   const line=make('div','existing',t('A Space with this name already exists.'));line.append(go);body.append(line);
  }
  if(full)summary.append(make('p','',t('You have 32 Spaces. Remove one to make room.')));
  else{
   const field=make('input','field'),form=make('form','collectAdd'),rows=make('div','collectNames');
   const problem=make('p','collectProblem'),add=button(t('Add name'),()=>{});
   problem.setAttribute('role','alert');problem.hidden=true;
   field.placeholder=t('Another name');field.setAttribute('aria-label',field.placeholder);field.autocomplete='off';
   add.type='submit';form.append(field,add);
   const clearProblem=()=>{problem.hidden=true;problem.textContent=''};
   field.addEventListener('input',clearProblem);
   const key=n=>wordsIn(n.normalize('NFC')).join(' ').toLowerCase();
   // Says whether something was typed that isn't among the names yet.
   typed=()=>{
    clearProblem();
    const value=field.value.trim().replace(/\s+/gu,' '),word=key(value);
    if(!value){field.value='';return false}
    if(Array.from(word).length<2)problem.textContent=t('Use at least two letters or digits.');
    else if(Array.from(value).length>120)problem.textContent=t('Use up to 120 characters.');
    else if([list.question,...names].some(n=>key(n)===word)){problem.textContent=t('Already included.');problem.hidden=false;field.select();return false}
    else if(names.length>=15)problem.textContent=t('You can add up to 15 names.');
    else{names.push(value);field.value='';ask();field.focus();return true}
    problem.hidden=false;field.focus();field.select();return true;
   };
   form.addEventListener('submit',e=>{e.preventDefault();typed();field.focus()});
   const moreNames=button(t('Show more'),()=>{rows.classList.add('all');moreNames.hidden=true;rows.firstChild.querySelector('button').focus()});
   body.append(form,problem,rows,moreNames);moreNames.hidden=true;
   const why=make('p','',t('A Space holds 200 files. Choose years to include.'));why.id='chooseYears';
   grid.setAttribute('role','group');grid.setAttribute('aria-labelledby',why.id);
   choose.append(why,grid,moreYears);
   body.append(choose);
   const heading=make('h3','',t('Also include files that mention'));heading.id='collectAlso';
   options.setAttribute('role','group');options.setAttribute('aria-labelledby',heading.id);
   const more=button(t('Show more'),()=>{options.classList.add('all');more.hidden=true;options.children[4].focus()});
   body.append(heading,options,more);foot.append(total,makeSpace);
   function suggestions(previous){
    const {ties,extra}=data;
    const keep=new Set([...selected].map(i=>previous.ties[i][0]));
    selected.clear();options.replaceChildren();
    const counts=ties.map(()=>0);
    for(const [,holds] of extra)for(const i of holds)counts[i]++;
    for(const [i,[term,proof]] of ties.entries()){
     const n=counts[i];if(!n)continue;
     const b=toggle(term,on=>{if(on)selected.add(i);else selected.delete(i);update()},'collectTie');
     b.append(make('span','many',many(n,'+ {n} file','+ {n} files')));
     if(proof)b.append(make('span','proof',proof));
     if(keep.has(term)){selected.add(i);b.setAttribute('aria-pressed','true')}
     options.append(b);
    }
    if([...options.children].slice(4).some(b=>b.getAttribute('aria-pressed')==='true'))options.classList.add('all');
    heading.hidden=options.hidden=!options.children.length;
    more.hidden=options.children.length<=4||options.classList.contains('all');
    update();
   }
   function listNames(){
    rows.replaceChildren();
    moreNames.hidden=names.length<=4||rows.classList.contains('all');
    // Keep the newest names in view when the list is folded.
    names.forEach((value,i)=>{
     const row=make('div','collectName'),count=make('span','many');
     count.setAttribute('aria-live','polite');
     const remove=sign('clear',t('Remove name {name}',{name:value}),'',()=>{
      names.splice(i,1);clearProblem();ask();field.focus();
     });
     row.append(make('bdi','',value),count,remove);rows.append(row);
    });
   }
   function answer(next){
    const previous=data;data=next;pending=false;
    describe();suggestions(previous);
    names.forEach((_,i)=>{
     const n=data.added[i];
     rows.children[i].querySelector('.many').textContent=n?many(n,'+ {n} file','+ {n} files'):t('No additional files');
    });
   }
   function reset(){
    if(revision)send({kind:'gather',id,at:originalAt,revision:++serial,names:[]});
    revision=0;
   }
   function ask(){
    listNames();
    if(!names.length){reset();answer(original);return}
    revision=++serial;pending=true;makeSpace.disabled=true;
    headline.textContent=t('Searching…');
    send({kind:'gather',id,at:originalAt,revision,names});
   }
   receive=next=>{
    if(next.revision!==revision||!pending)return;
    if(next.failed){headline.textContent=told('The search changed. Search again to collect these files.');return}
    answer(next);
   };
   suggestions(original);
   onClose=()=>{receive=null;reset()};
  }
  const firstAct=body.querySelector('.existing')?.querySelector('button')||(!choose.hidden&&grid.firstChild)||options.firstChild;
  (firstAct||makeSpace).classList.add('act');
  Popup.open(offer,name,[body,foot],{modal:true,description:summary.id,closed:onClose});
 }
 return {clear,follow};
})();
