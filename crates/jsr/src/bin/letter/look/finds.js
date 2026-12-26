'use strict';
// What a search can find: the four ways, each said by an example, and beside them a small Space with four files. The way that
// is chosen shows what is typed and which file it finds; what can't be found now lies there pale and says why.
// The switches and downloads of each way are model-tools.js. Owner: settings, start page, notices, help.
const Finds=(()=>{
 const TYPED={scans:t('birth certificate'),meaning:t('heating costs'),pictures:t('snowy mountains'),recordings:t('see you Friday')},LETTER=16;
 let chosen='meaning',typing=0,now=null;
 // missing, off or on (paintKind); before the computer has answered nothing is said against it.
 const stands=kind=>kindViews[kind]?.stands||'',found=kind=>['','on'].includes(stands(kind));
 const why=kind=>({off:kind==='recordings'?t('New ones are not found'):t('Not found while this is off'),missing:t('Not found without its download')})[stands(kind)]||'';
 function choose(kind){if(kind===chosen)return;chosen=kind;paint(true)}
 // anew: another example, so it is typed and its line drawn. What is redrawn for another reason just stands there.
 function paint(anew=false){
  if(!now?.box.isConnected)return;
  const ok=found(chosen),how=stands(chosen),changed=now.how!==undefined&&ok!==now.ok;
  for(const [kind,thing] of Object.entries(now.things)){thing.classList.toggle('cannot',!found(kind));if(kind!==chosen||!ok||anew)thing.classList.remove('found')}
  for(const [kind,row] of Object.entries(now.rows)){row.classList.toggle('shown',kind===chosen);row.example.setAttribute('aria-pressed',String(kind===chosen))}
  Object.assign(now,{how,ok});stop();
  const land=()=>{now.things[chosen].classList.toggle('found',ok);now.why.textContent=why(chosen);tie(ok,anew||changed)},words=TYPED[chosen];
  if(!anew||Move.calm()){now.words.textContent=words;land();return}
  now.lines.replaceChildren();now.why.textContent='';now.words.textContent='';let n=0;
  typing=setInterval(()=>{now.words.textContent=words.slice(0,++n);if(n>=words.length){stop();land()}},LETTER);
 }
 function stop(){clearInterval(typing);typing=0}
 // From the search to what it finds, measured on the page: the drawings are as large as the room lets them.
 function tie(on,moves){
  now.lines.replaceChildren();if(!on)return;
  const o=now.box.getBoundingClientRect(),a=now.bar.getBoundingClientRect(),b=now.things[chosen].querySelector('.rim,.sheet,.hit')?.getBoundingClientRect();if(!b||!o.width)return;
  // One in the second row is reached between the two of the first.
  const low=b.top-o.top>o.height*.45,x1=a.left+a.width/2-o.left,y1=a.bottom-o.top,x2=(low&&chosen!=='recordings'?b.right-14:b.left+b.width/2)-o.left,y2=b.top-o.top+(chosen==='scans'?5:0),mid=low?y1+(y2-y1)*.62:y1+(y2-y1)*.7;
  now.lines.append(svg('path',{d:`M${x1} ${y1}C${x1} ${mid} ${x2} ${low?mid:y2-(y2-y1)*.7} ${x2} ${y2}`,pathLength:1,class:moves?'comes':''}));
 }
 function card(){
  const box=make('div','stage'),bar=make('div','stageBar'),all=make('div','things'),ways=make('div','ways'),both=make('div','findsBoth');box.setAttribute('aria-hidden','true');
  now={box,bar,words:make('span'),lines:svg('svg',{class:'stageLines'}),why:make('div','stageWhy'),things:{},rows:{}};
  for(const kind of Object.keys(TYPED)){
   const thing=now.things[kind]=make('div','thing t-'+kind);thing.append(Drawn.kind(kind));thing.addEventListener('click',()=>choose(kind));all.append(thing);
   const row=now.rows[kind]=kindRow(kind,()=>choose(kind));row.addEventListener('click',()=>choose(kind));ways.append(row);
  }
  bar.append(icon('search'),now.words);box.append(all,now.lines,bar,now.why);both.append(box,ways);
  new ResizeObserver(()=>paint()).observe(box);return [both];
 }
 return {card,choose,paint,stop};
})();
