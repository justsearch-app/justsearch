'use strict';
// Writing to the person who makes JustSearch. A button in the corner of the Space grows into a
// note, as the bar grows into the results. Nothing goes before Send. The text stays until the
// inbox has it, also with the note or the window closed: until then it is saved on this computer and
// nowhere else. A later version says when the matter is done.
window.Feedback=(()=>{
 const EDGE=12,GAP=8,LONGEST=10000,MAKER='Elias';
 const draft={text:'',email:'',asked:[],sending:false,said:'',press:0,sent:new Map()};
 // Three ways to begin. They stand in the text itself: nothing but the text goes to the maker.
 const STARTS=[[t('A wish'),t('I wish')+' '],[t('A problem'),t('This went wrong:')+' '],[t('Something good'),t('I like')+' ']];
 const began=text=>STARTS.find(([,words])=>text.startsWith(words))?.[1]||'';
 // What was written beyond such a beginning.
 const written=(text=draft.text)=>text.slice(began(text).length).trim();
 const box=()=>$('feedback');
 // Saved while it is written, not at every letter: the window may close unasked. A search alone that is to be told,
 // with not a word of theirs yet, is not worth keeping.
 let kept='',keeping=0;
 const plain=v=>v.toWellFormed?.()??v,told1=words=>t('I searched for “{words}” and expected',{words})+' ';
 const untouched=()=>{const [before,after]=told1('\n').split('\n'),said=draft.text;return said.startsWith(before)&&said.endsWith(after)&&!said.slice(before.length,-after.length).includes(after[0])};
 function keep(){
  clearTimeout(keeping);keeping=0;
  const text=written()&&!untouched()?plain(draft.text):'',now={text,email:text?plain(draft.email):'',asked:text?draft.asked.filter(q=>q&&text.includes(q)).slice(-20).map(q=>plain(q.slice(0,300))):[]},as=JSON.stringify(now);
  if(as===kept||!text&&!kept)return;
  kept=text?as:'';send({kind:'feedbackDraft',draft:now});
 }
 const keepSoon=()=>{keeping||=setTimeout(keep,500)};
 // What was written before the window opened, here or in another one.
 function back(data){
  const d=draft;d.asked.unshift(...data.asked);d.text=written()?data.text+'\n\n'+d.text:data.text;d.email||=data.email;
  kept=JSON.stringify({text:data.text,email:data.email,asked:data.asked});
  if(view?.paint)view.paint();else if(known)corner(false);
 }
 let known=null,seen=[],view=null,off={x:0,y:0},turn=0,leaving=0,closes=null,stood=0;
 const news=()=>known?.done.filter(([id])=>!seen.includes(id))||[];

 // ---- where it stands: at the left of the free ground. What lies below in the middle makes room beside
 // it; only where that is too narrow it stands above.
 const below=()=>[$('canvasDock'),$('canvasActs')];
 function place(){
  const b=box();if(!b||!known)return;
  const r=Layout.room(),small=Places.small(),W=innerWidth,H=innerHeight,bar=Places.rest();
  b.classList.toggle('away',!view&&r.covered);b.classList.toggle('small',small);
  // Measured only now: a small button is narrower.
  const x=r.covered?EDGE:r.l+EDGE,blocks=[],wide=b.offsetWidth,high=b.offsetHeight;let low=EDGE;
  // The note stands over them: they stay where the button left them.
  if(!view)stood=wide;
  // Sort by topic comes and goes at the right end of the bar, and the rest of it stays where it is.
  const sort=$('canvasSort'),grown=sort.hidden?0:sort.getBoundingClientRect().width/2;
  const mid=(r.l+W-r.r)/2,foot=r.low+EDGE,beside=x+stood+GAP;
  // As they are seen: with larger type they grow as a whole, which offsetWidth doesn't tell.
  for(const n of below()){
   const {width:w,height:h}=n.getBoundingClientRect();if(!w)continue;
   const want=mid-w/2+(n===$('canvasDock')?grown:0),most=W-r.r-EDGE-w;
   const at=!r.low&&!r.covered&&beside<=most?Math.min(Math.max(want,beside),most):mid-w/2;
   n.style.setProperty('--dockX',at+w/2+'px');blocks.push({x:at,w,low:foot,high:foot+h});
  }
  if(view)blocks.length=0;
  else{
   if(!$('work').classList.contains('start'))blocks.push({x:bar.x,w:bar.w,low:H-bar.y-bar.h,high:H-bar.y});
   // Twice: stepping over the one may lead into the other.
   for(let i=0;i<2;i++)for(const k of blocks)if(x<k.x+k.w+GAP&&x+wide+GAP>k.x&&low<k.high+GAP&&low+high+GAP>k.low)low=k.high+GAP;
  }
  off={x:Math.max(EDGE-x,Math.min(W-EDGE-wide-x,off.x)),y:Math.max(high+low+EDGE-H,Math.min(low-EDGE,off.y))};
  b.style.setProperty('--x',x+(view?off.x:0)+'px');b.style.setProperty('--y',low-(view?off.y:0)+'px');
 }
 // The note is carried by whatever of it isn't written in or pressed.
 const carried=node=>{let from;Drag.on(node,{may:d=>!d.target.closest('button,input,.fbSheet,.fbYours'),
  start(){from={...off}},go(dx,dy){off={x:from.x+dx,y:from.y+dy};place()},back(){off=from;place()}})};

 // ---- the button becomes the note, and the note the button
 function become(node,moving=true){
  const b=box(),was=b.getBoundingClientRect(),shown=b.firstChild&&!b.classList.contains('away');clearTimeout(leaving);const mine=++turn;
  closes?.();closes=view?Escape.add(close,b):null;
  b.classList.remove('moves');b.classList.toggle('open',!!view);b.style.width=b.style.height='';b.replaceChildren(node);node.fit?.();
  if(moving&&shown&&!Move.calm()){
   const w=b.offsetWidth,h=b.offsetHeight;
   b.style.width=was.width+'px';b.style.height=was.height+'px';void b.offsetWidth;b.classList.add('moves');b.style.width=w+'px';b.style.height=h+'px';
   Promise.allSettled((b.getAnimations?.()||[]).map(a=>a.finished)).then(()=>{if(turn!==mine)return;b.classList.remove('moves');b.style.width=b.style.height='';place()});
  }
  place();
 }
 function corner(moving=true){
  keep();const had=box().contains(document.activeElement);view=null;off={x:0,y:0};
  const done=news(),waits=written(),b=button('',()=>open());b.id='feedbackOpen';
  const words=done.length?t('What you wrote about is done'):draft.sending?t('Sending feedback…'):waits?t('Unsent feedback'):t('Feedback');
  b.append(icon('speech'),make('span','',words));b.setAttribute('aria-label',words);b.classList.toggle('told',!!done.length||!!waits);b.classList.toggle('news',!!done.length);
  become(b,moving);if(had)b.focus({preventScroll:true});
 }
 function open(start=''){
  const d=draft;if(!known)return;
  if(start&&!d.sending){
   const whole=written()?d.text.trimEnd()+'\n\n'+start:start;
   if(whole.length<=LONGEST){d.asked.push((list.question||'').trim());d.text=whole;d.said=''}
  }
  const done=news(),n=make('div','fbNote'),text=make('textarea'),sheet=make('label','fbSheet'),email=make('input','field'),maker=make('p','fbMaker'),foot=make('div','fbFoot'),said=make('p');
  n.setAttribute('role','dialog');n.setAttribute('aria-label',t('Feedback'));said.setAttribute('role','status');
  text.id='feedbackText';text.maxLength=LONGEST;text.placeholder=t('What would you change?');text.setAttribute('aria-label',text.placeholder);
  email.id='feedbackEmail';email.type='email';email.maxLength=254;email.placeholder=t('Your email, if you want an answer');email.setAttribute('aria-label',email.placeholder);email.autocomplete='off';
  maker.append(...t('{maker} makes JustSearch and reads every message').split(/(\{maker\})/).map(part=>part==='{maker}'?make('i','',MAKER):part).filter(Boolean));sheet.append(text);
  // Pressed again, a beginning goes. A search that was told is a beginning of its own.
  const starts=make('div','fbStarts');
  if(!d.asked.length)for(const [name,words] of STARTS)starts.append(button(name,()=>{
   if(d.sending)return;const was=began(d.text),rest=d.text.slice(was.length),whole=(was===words?'':words)+rest;
   if(whole.length<=LONGEST){d.text=whole;d.said='';keepSoon();paint();place()}
   text.focus({preventScroll:true});text.setSelectionRange(d.text.length,d.text.length);
  }));
  const go=button(t('Send'),()=>{
   if(d.sending||!written())return;keep();
   d.sending=true;d.said='';d.sent.set(++d.press,d.text);send({kind:'feedback',id:d.press,text:d.text.toWellFormed?.()??d.text,email:d.email});
   // The button rests now. Without a place for the keyboard, typing would go to the search.
   text.focus({preventScroll:true});paint();
  },'primary');
  const fit=()=>{text.style.height='0';text.style.height=text.scrollHeight+'px'};
  const paint=()=>{
   go.disabled=d.sending||!written();text.readOnly=email.readOnly=d.sending;
   go.textContent=d.sending?t('Sending…'):d.said?t('Try again'):t('Send');
   [...starts.children].forEach((b,i)=>b.setAttribute('aria-pressed',STARTS[i][1]===began(d.text)));
   if(text.value!==d.text){text.value=d.text;fit()}if(email.value!==d.email)email.value=d.email;
   const own=d.asked.some(q=>d.text.includes(q)),system=known.system==='Other'?t('your system'):known.system;
   said.className=d.said?'fbSaid':'';
   said.textContent=d.said||[own&&t('Your search is in the text.'),t('Also sent: the version of JustSearch and {system}.',{system}),d.asked.length?t('No files.'):t('No files, no searches.')].filter(Boolean).join(' ');
  };
  text.addEventListener('input',()=>{d.text=text.value;d.said='';if(!d.text.trim())d.asked=[];keepSoon();fit();paint();place()});
  email.addEventListener('input',()=>{d.email=email.value;keepSoon()});
  n.addEventListener('keydown',e=>{
   const mod=e.ctrlKey||e.metaKey;if(e.isComposing)return;
   if(e.key==='Enter'&&mod){e.preventDefault();e.stopPropagation();if(!e.repeat)go.click()}
   // Keys of the whole window go on; those of the list and the cards end here.
   else if(!Commands.any(e))e.stopPropagation();
  });
  if(done.length){
   n.classList.add('told');const old=make('div','fbYours');
   // Three at a time, and only those count as seen. The button tells of the rest.
   const shown=done.slice(0,3);
   for(const [,words] of shown)old.append(make('p','',t('“{words}”',{words})));
   old.append(make('b','',t('Done in this version')));n.append(old);
   const ids=shown.map(([id])=>id);seen.push(...ids);send({kind:'feedbackSeen',ids});
  }
  foot.append(said,go);n.append(maker,starts,sheet,email,foot,sign('clear',t('Close'),'',close,'fbClose'));n.fit=fit;
  view={node:n,paint,text,sheet};carried(n);paint();become(n);
  text.focus({preventScroll:true});text.setSelectionRange(text.value.length,text.value.length);
 }
 function close(){corner()}
 const expected=()=>open(told1((list.question||'').trim()));

 // ---- the inbox has answered
 // A general problem may mean that the message never got as far as being sent. Trying again is
 // safe: the same text keeps its id, so the inbox keeps it once.
 function refused(message){if(draft.sending){draft.sending=false;tellHere(message)}}
 function arrived(data){
  // Each answer counts for the text of its own press: what was written since stays.
  const d=draft,text=d.sent.get(data.id),last=data.id===d.press;d.sent.delete(data.id);
  if(!data.error&&text===d.text){d.text='';d.asked=[];d.said='';d.sending=false;keep();thank(text);return}
  if(!last)return;
  d.sending=false;tellHere(told(data.error)||t('Sent. What you wrote since then is still here.'));
 }
 function tellHere(words){
  draft.said=words;if(view?.paint){view.paint();place()}else{tell(words);corner(false)}
 }
 function thank(text){
  if(!view?.paint){tell(t('Your feedback was sent. Thank you.'));corner(false);return}
  const had=box().contains(document.activeElement),from=view.sheet.getBoundingClientRect(),n=make('div','fbThanks');
  n.tabIndex=-1;n.setAttribute('role','status');n.append(make('b','',t('Thank you.')),make('p','',t('If something comes of it, you’ll see it here after an update.')),sign('clear',t('Close'),'',close,'fbClose'));
  view={node:n};off={x:0,y:0};become(n);if(had)n.focus({preventScroll:true});fold(text,from);
  const end=()=>{if(view?.node!==n)return;if(n.matches(':hover'))leaving=setTimeout(end,900);else corner()};leaving=setTimeout(end,6500);
 }
 // What was written on folds in three, as a letter does, and leaves through the top of the window.
 function fold(text,r){
  if(Move.calm()||!r.height||!document.body.animate)return;
  const letter=make('div','fbLetter'),sheet=make('div'),third=r.height/3;letter.setAttribute('aria-hidden','true');
  Object.assign(letter.style,{left:r.left+'px',top:r.top+'px',width:r.width+'px',height:r.height+'px'});
  const strip=(at,from,node)=>{node.style.top=at*third+'px';node.style.height=third+.5+'px';node.style.transformOrigin='50% '+from;sheet.append(node);return node};
  const fronts=[0,1,2].map(i=>{const p=make('div','fbFold'),words=make('p','',text);words.style.top=-i*third+'px';words.style.height=r.height+'px';p.append(words);return strip(i,i?'0':'100%',p)});
  letter.append(sheet);
  // A flap closes to its edge and opens again on the middle. Flat, so that it looks the same
  // where nothing can be turned in space.
  const flap=(front,words,from,delay)=>{
   const back=strip(1,from,make('div','fbFold back',words)),shut={transform:'scaleY(0)'},whole={transform:'scaleY(1)'};
   front.animate([whole,shut],{duration:190,delay,easing:'cubic-bezier(.5,0,.9,.6)',fill:'both'});
   back.animate([shut,whole],{duration:210,delay:delay+190,easing:'cubic-bezier(.1,.4,.3,1)',fill:'both'});
  };
  document.body.append(letter);flap(fronts[2],'','100%',0);flap(fronts[0],MAKER,'0',260);
  const up=-(r.top+r.height/2+120),aside=Math.min(260,innerWidth*.16);
  sheet.animate([{transform:'none',offset:0},{transform:'translate(0,-14px) scale(.8)',offset:.34,easing:'cubic-bezier(.5,0,.75,.4)'},{transform:`translate(${aside}px,${up}px) scale(.42) rotate(5deg)`,offset:1}],{duration:1150,delay:640,fill:'forwards'})
   .onfinish=()=>letter.remove();
 }
 function state(data){
  if(!data)return;const before=known?JSON.stringify(news()):null;known=data;
  if(!view&&(before===null||before!==JSON.stringify(news())))corner(false);
 }
 // What lies below comes, goes and grows with the cards that are chosen and with the size of the type.
 const init=()=>{Float.add(()=>view?[box()]:[],{search:true});const seen=new ResizeObserver(()=>place());for(const n of below())seen.observe(n);window.addEventListener('blur',keep)};
 hear('state:last',data=>state(data.feedback));hear('feedbackDraft',back);hear('feedback',arrived);hear('problem',data=>refused(told(data.message)));
 return {init,place,open,close,expected,isOpen:()=>!!view,ready:()=>!!known};
})();
