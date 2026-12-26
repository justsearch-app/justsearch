'use strict';
// Two separate choices: ask what is kept, then delete it. The page sends no path and no size.
let deleteView=null;
function deleteCard(){
 const lead=opens(t('Delete all JustSearch data…'),'delete',()=>{
    deleteView={lead,body:lead.box};send({kind:'keptData'});return make('p','',t('Checking…'));
 },()=>{deleteView=null});
 lead.className='act quiet';return [lead,lead.box];
}
hear('keptData',keptDataArrived);
function keptDataArrived(data){
 const v=deleteView;if(!v||!v.body.isConnected)return;
 if(data.error){v.body.replaceChildren(make('p','warning',told(data.error)));return}
 const ask=askFirst([t('This deletes your settings, folder choices and Spaces, everything read from your files, the downloads, the history of background reading and the feedback you wrote, as far as it is on this computer: {size} in all. Connections to assistants and the keyboard shortcut go too, except what you made or changed yourself. Your own files stay.',{size:modelSize(data.bytes)}),
   t('It cannot be undone. The window closes, and a message says when it is done and what is left. That can take two minutes.')],
  [t('Keep everything'),()=>{v.lead.show(false);v.lead.focus({preventScroll:true})}],
  [t('Delete now'),()=>{ask.go.disabled=ask.stay.disabled=true;send({kind:'deleteData'})}]);
 v.body.replaceChildren(ask);ask.ask();ask.scrollIntoView?.({block:'nearest'});
}
