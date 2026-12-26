'use strict';
// The list beside a text: the mails of a mailbox that hold the words, or the files in an archive.
// Where the frame has no room for both, it lies over the text until something is chosen.
FileView.kit.aside=function(root,scroll,choose){
 const {make}=FileView.kit,nav=make('nav','fvSide grows'),head=make('h2'),list=make('ol');
 let items=[],now=-1,late=0,said='';nav.append(head,list);
 // Beside the text it goes along with the arrow keys; over it, only with a press.
 const over=()=>getComputedStyle(nav).position==='absolute'&&nav.offsetWidth>=root.offsetWidth-1;
 const shut=()=>root.classList.remove('fvSideOver'),buttons=()=>[...list.querySelectorAll('button')];
 function take(n){clearTimeout(late);late=0;shut();scroll.focus({preventScroll:true});if(n!==now)choose(n)}
 nav.addEventListener('keydown',ev=>{
  const all=buttons(),i=all.indexOf(ev.target),to={ArrowDown:i+1,ArrowUp:i-1,Home:0,End:all.length-1}[ev.key];
  if(ev.altKey||ev.ctrlKey||ev.metaKey)return;
  if(ev.key==='Escape'&&root.classList.contains('fvSideOver')){shut();scroll.focus({preventScroll:true})}
  else if(i>=0&&to!==undefined){
   const n=Math.max(0,Math.min(all.length-1,to));all[n].focus();clearTimeout(late);
   if(!over())late=setTimeout(()=>{late=0;if(n!==now)choose(n)},120);
  }else return;
  ev.preventDefault();ev.stopPropagation();
 });
 const api={
  // name: what they are; items: what each is called, and what else is said of it.
  fill(name,more,next){
   const key=JSON.stringify([name,next]);if(key===said)return;said=key;items=next;now=-1;
   const held=buttons().indexOf(document.activeElement);head.textContent=name;if(more)head.dataset.tip=more;nav.setAttribute('aria-label',name);
   list.replaceChildren(...items.map((item,n)=>{
    const li=make('li'),b=make('button');b.type='button';b.append(make('bdi','',item.name));
    if(item.more)b.append(make('span','fvSideMore',item.more));if(item.tip)b.dataset.tip=item.tip;b.onclick=()=>take(n);li.append(b);return li;
   }));
   const on=items.length>1;root.classList.toggle('fvSided',on);if(on)root.append(nav);else{nav.remove();shut()}
   if(held>=0)buttons()[held]?.focus({preventScroll:true});
  },
  now(n){
   if(n===now)return;const all=buttons();all[now]?.removeAttribute('aria-current');now=n;const b=all[n];if(!b)return;
   b.setAttribute('aria-current','true');const top=b.offsetTop,high=nav.clientHeight;if(high&&(top<nav.scrollTop||top+b.offsetHeight>nav.scrollTop+high))nav.scrollTop=top-(high-b.offsetHeight)/2;
  },
  open(){root.classList.add('fvSideOver');(buttons()[now]||buttons()[0])?.focus()},
  close(){clearTimeout(late)},
 };
 return api;
};
