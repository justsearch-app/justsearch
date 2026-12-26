'use strict';
// Handing a result to its own program or its folder, and what is said when that fails.
// What a result turned out to be, as the native side names it: nothing is offered then that can't work.
function became(row,why){
 const now=why==='changed'?'waiting':Item.STATES[why]?why:null;if((row.now||null)===now)return;
 row.now=now;commands();
}
let opening=null;
// The second half of a double click arrives after the first was handed over and the
// button is ready again. It is the same wish, not a second window of the same file.
let handed=null;
const DOUBLE=800;
function repeated(row){
 const now=performance.now(),key=row.file.identity,again=handed?.key===key&&now-handed.at<DOUBLE;
 handed={key,at:now};return again;
}
function cancelOpen(){
 if(!opening)return;
 opening=null;
 send({kind:'cancelOpen'});
}
// The results are usable while they are open.
function classicUsable(){return Layout.listVisible()}
function openOriginal(row,show=false){
 if(opening||!row||panel.open||picking||saving||!classicUsable())return;
 {const k=keptMail(row);if(k){tell(k.words);return}}
 if(current()!==row||!visible())return;
 if(repeated(row))return;
 opening={id:++request,ticket:row.ticket,show:show||row.file.opens===false};
 // Its own program may play it as well.
 if(!opening.show)window.FileView?.quiet?.();
 send({kind:'open',job:opening});
 commands();
}
let resultsOpenIssue=null;
function matchesResultsOpen(row){
 const issue=resultsOpenIssue;
 return !!(issue&&row&&issue.scope===status?.scope&&row.file.identity===issue.identity&&
    (issue.version?row.file.version===issue.version:row.ticket===issue.ticket));
}
function showResultsOpenIssue(show,fresh=false){
 const issue=$('resultsOpenIssue');
 if(issue.hidden===!show)return;
 if(!fresh)issue.setAttribute('aria-live','off');
 const lost=!show&&issue.contains(document.activeElement);
 issue.hidden=!show;stage.classList.toggle('hasResultsOpenIssue',show);
 if(lost&&status?.folders.length&&!stage.hidden&&!panel.open&&classicUsable())input.focus({preventScroll:true});
}
function clearResultsOpenIssue(){
 if(!resultsOpenIssue)return;
 resultsOpenIssue=null;showResultsOpenIssue(false);
 $('resultsOpenReason').textContent='';$('resultsOpenPlace').textContent='';
}
function updateResultsOpenIssue(fresh=false){
 if(!resultsOpenIssue)return;
 const row=current(),matching=matchesResultsOpen(row);
 if(!list.waiting&&!matching){clearResultsOpenIssue();return;}
 const show=classicUsable()&&(matching||list.waiting);
 showResultsOpenIssue(show,fresh);
 $('resultsOpenCheck').setAttribute('aria-disabled',String(!matching||status.busy||
   status.work==='paused'||!status.chosen||!!resultsOpenIssue.checkRequested));
}
function rememberResultsOpenIssue(row,message){
 resultsOpenIssue={scope:status.scope,identity:row.file.identity,version:row.file.version,ticket:row.ticket};
 // Give this explicit refusal one polite cue; later passive redisplay is silent.
 $('resultsOpenIssue').setAttribute('aria-live','polite');
 $('resultsOpenReason').textContent=told(message);
 const place=$('resultsOpenPlace');
 if(place.textContent!==row.file.full)place.textContent=row.file.full;
 updateResultsOpenIssue(true);
 // The extra row can shorten the list; keep the same selected row in view.
 const chosen=list.mounted.get(list.index);
 if(chosen&&!visible())results.scrollTop=Math.max(0,FLOOR_TOP+rowTop(list.index)+heightOf(list.index)-results.clientHeight);
}
hear('state:first',()=>{if(resultsOpenIssue)resultsOpenIssue.checkRequested=false});hear('handoff',handoff);
function handoff(data){
 if(!opening||data.id!==opening.id||opening.ticket!==data.ticket)return;
 const shown=opening.show;opening=null;if(data.error)handed=null;
 commands();
 if(!classicUsable()){if(data.error)tell(told(data.error));return}
 if(data.error){
    const row=current();if(row?.ticket===data.ticket&&data.state)became(row,data.state);
    if(data.differentBytes===true&&row?.ticket===data.ticket)rememberResultsOpenIssue(row,data.error);
    else{
       if(row?.ticket===data.ticket&&matchesResultsOpen(row))clearResultsOpenIssue();
       tell(Item.STATES[data.state]?.join('. ')||told(data.error));
    }
    send({kind:'status'});
 }else{
    if(!shown&&matchesResultsOpen(current()))clearResultsOpenIssue();
    announce(shown?t('Showing the folder.'):t('Opening the original.'));
 }
}
