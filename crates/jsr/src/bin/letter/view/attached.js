'use strict';
// A PDF in a mail or an archive: a button beside its name opens it over the words around it, which
// stay where they are. The contained helper takes it out of the file; nothing is written for it.
FileView.kit.attached=function(root,file,on){
 const {make,teller}=FileView.kit,say=teller(on),back1=file.kind==='zip'?t('‹ Back to the archive'):t('‹ Back to the mail');let open=null;
 function shut(back=true){
  if(!open)return false;const {view,box,from}=open;open=null;view.close();box.remove();root.classList.remove('fvCovered');
  // The button may stand anew by now.
  if(back)(from.isConnected?from:root.querySelector('.fvScroll')).focus({preventScroll:true});return true;
 }
 function show({name,n},from,within){
  shut(false);const box=make('section','fvAttached'),head=make('div','fvAttachedHead'),room=make('div','fvAttachedRoom'),title=make('h3','cut',name),back=make('button','',back1);
  back.type='button';back.onclick=()=>shut();box.setAttribute('aria-label',name);head.append(back,title);if(typeof keepNameEnd==='function')keepNameEnd(title,name);box.append(head,room);root.append(box);root.classList.add('fvCovered');
  open={box,from,view:FileView.open(room,{handle:file.handle,name,kind:'pdf',words:file.words||[],level:'live',pdf:n,within},
   {leave:()=>shut(),used:()=>say('used'),trouble:data=>say('trouble',data),first:on.first})};
  // The keys of a file work wherever the keyboard is in it.
  box.addEventListener('keydown',ev=>{
   if(ev.isComposing||!head.contains(ev.target))return;
   if(ev.key==='Escape')shut();else if(Commands.is('find',ev))open?.view.find();else return;
   ev.preventDefault();ev.stopPropagation();
  });
  open.view.focus();
 }
 return {
  shut,view:()=>open?.view||null,
  button(p,within){const b=make('button','fvOpens',t('Open'));b.type='button';b.setAttribute('aria-label',t('Open {file}',{file:p.name}));b.onclick=()=>show(p,b,within());return b},
 };
};
