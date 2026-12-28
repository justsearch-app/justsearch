'use strict';
// The search when its folders or what was read from them change: asked again, left as it stands, or forgotten.
// Owner: search bar and results.
function forget(){
 cancelOpen();clearResultsOpenIssue();
 recoverChoice=null;chooseAgain=false;
 Opened.leave(false);
 clearTimeout(list.timer);Covers.forget();forgetPages();
 list.rows=[];list.ranked=[];list.alike=[];list.looks=null;list.tiles=0;list.held=list.holdNext=null;list.data=null;list.more=false;list.dirty=false;deskClues.matches(list.rows);
 list.id=++request;
 send({kind:'search',job:{id:list.id,scope:'',stamp:'',question:''}});
 list.index=0;list.anchor=null;list.waiting=false;detach();commands();
}
hear('state:search',(data,before)=>{
 if(Guide.here())return;
 const fresh=stage.hidden||otherFolders(data,before);
 if(otherFolders(data,before)){
  deskClues.close();deskClues.reset(false);forget();
  if(!saving&&!picking&&!edits.rules.size)tell(t('Your folders changed. This search now uses the current choices.'),'scope');
 }
 deskClues.folders(data.folders);
 if(!data.folders.length)return;
 $('launch').hidden=true;stage.hidden=false;
 const redrawn=fresh?begin(data):list.question&&follow(data,before);
 explain();
 if(redrawn&&!panel.open&&$('speak').dataset.source==='results'&&$('speak').textContent!==countAnnouncement())announce(countAnnouncement(),'results');
});
// New files came in while the search was still on its way: asked again once that is over and nothing was found.
hear('turn',data=>{
 if(Guide.here()||stage.hidden||!data.folders.length||!list.question||list.stamp===stampOf(data))return;
 const was=list.dirty;follow(data,data);if(list.dirty!==was)explain();
});
// The search field appears: empty, or with what was asked before the window restarted.
function begin(data){
 const recovered=incomingView;
 if(recovered){
  input.value=recovered.question;list.route=recovered.route;
  if(recovered.scope===searched().scope){deskClues.restore(recovered.clues);recoverChoice=recovered.choice;chooseAgain=!!recoverChoice}
 }
 ask();
 if(recovered){incomingView=null;if(!recoverChoice)rememberView()}
 if(!panel.open)input.focus({preventScroll:true});
}
// The search that stands, after a new state. True when only the words of an empty list were drawn anew.
function follow(data,before){
 const changed=list.stamp!==stampOf(data),ended=before?.busy&&!data.busy;
 if(list.previous&&data.index?.found!=='ok')detach();
 if((changed||ended&&!list.data)&&!list.waiting&&!current()&&!returningToChoice())ask(true);
 else if(changed)list.dirty=true;
 else if(ended&&list.data&&!list.rows.length&&!list.waiting&&!list.asking&&!list.dirty&&!list.error){
  // The same pinned answer may arrive during the last moments of a check.
  // Refresh its empty-state copy and actions, not the person's search.
  const keep=focusedEmptyAction();missing();restoreEmptyAction(keep);
  return true;
 }
}
