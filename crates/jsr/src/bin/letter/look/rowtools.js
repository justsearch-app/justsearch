'use strict';
// The buttons of a result, and the result pointed at.
// What can be done with the result pointed at, or else with the chosen one: small buttons on
// its row or image.
let rowTools;
function pointed(){return list.peek!=null&&list.rows[list.peek]?list.peek:chooseAgain?-1:list.index}
const inRowTools=()=>rowTools.contains(document.activeElement);
// The row whose button this is.
const ofRow=n=>rowTools.contains(n)?list.toolsAt:list.opened?.panel.contains(n)?list.opened.index:null;
function peekAt(i){
 if(list.peek===i||!list.floor||list.waiting||i!=null&&inRowTools())return;
 list.mounted.get(list.peek)?.classList.remove('peeked');
 list.peek=i;list.mounted.get(i)?.classList.add('peeked');
 commands();
}
let hand='';
function pointAt(node){
 if(node)for(const [i,n] of list.mounted)if(n===node){peekAt(i);return}
 if(!node)peekAt(null);
}
const underHand=at=>at instanceof Element?rowTools.contains(at)?list.mounted.get(list.peek):at.closest('.row'):null;
// The hand on the mouse still points after the wheel moved the list under it.
function pointAgain(){if(list.hand)pointAt(underHand(document.elementFromPoint(list.hand.x,list.hand.y)))}
function stopPointing(){list.hand=null;peekAt(null)}
let commandState=[];
// What a button does, with its keys.
function commands(){
 updateResultsOpenIssue();
 rememberView();
 const at=pointed(),row=list.rows[at],bar=rowTools,loc=$('location');
 const lost=!!row?.now&&Item.lost(row);
 // No asynchronous repaint should remove focus from an unchanged action.
 // Use the owning row object, not rank or display name, to keep a command.
 const view=[row,list.held,at,!!opening,row?.now,list.floor,list.tiles,list.beyond,list.previous,!!row&&isKept(row)];
 if(commandState.length&&view.every((part,i)=>part===commandState[i]))return;
 // Holding a file updates the toolbar asynchronously. Carry focus only if its
 // owner is still this result, and only to the same action if it still exists.
 const holdChanged=commandState.length&&view.every((part,i)=>i===1||i===view.length-1||part===commandState[i]);
 const keep=holdChanged&&bar.contains(document.activeElement)?document.activeElement?.dataset.resultAction:null;
 const onlyOpening=commandState.length&&view.every((part,i)=>i===3||part===commandState[i]);
 commandState=view;
 if(onlyOpening){
    for(const b of bar.querySelectorAll('[data-results-open]'))b.setAttribute('aria-disabled',String(!!opening));
    return;
 }
 loc.replaceChildren();loc.removeAttribute('title');rowTools.replaceChildren();
 for(const n of list.mounted.values())n.classList.remove('tooled');
 stage.classList.toggle('hasPin',!!list.held);
 stage.classList.toggle('hasFoot',!!list.held);
 if(list.held){
   const b=button('',()=>{abandonClueChoice();inspect(list.held)},'jump cut');b.dataset.tip=t('Read it')+'\n'+list.held.file.full;
   b.append(icon('compare'),make('span','',t('Pick the file to compare with')),make('bdi','cut',calledOf(list.held)));
   loc.append(b,sign('clear',t('Stop comparing'),'',()=>hold(list.held)));
 }
 if(!row||!list.floor||list.previous){rowTools.remove();return}
 list.mounted.get(at)?.classList.add('tooled');
 if(isPile(at)){rowTools.remove();return}
 // A button acts on the result it stands on, which becomes the chosen one.
 const add=(action,kind,label,fn)=>{
   const b=sign(kind,label,'',()=>{if(list.rows[at]!==row||list.asking)return;if(list.index!==at||chooseAgain)select(at);fn()});
   // A click leaves the typed words where the next key goes.
   b.addEventListener('pointerdown',e=>e.preventDefault());
   b.dataset.resultAction=action;bar.append(b);
   if(action===keep)b.focus({preventScroll:true});
   return b;
 };
 const pinned=isHeld(row);
 if(list.held&&!pinned&&!lost)add('compare','compare',Commands.tip('against'),()=>inspect(row,true));
 const way=firstAct(row);
 if(way?.id==='subject')add('open',way.icon,way.name+'\n'+way.more,way.run);
 else if(way){const b=add(way.icon,way.icon,Commands.tip(way.id),way.run);b.setAttribute('data-results-open','');b.setAttribute('aria-disabled',String(!!opening))}
 // The pin is the last, where the sign of a kept one stands: no other button moves it. The rest is in the menu.
 const kept=isKept(row),called=calledOf(row);
 if(!lost||kept){
  const pin=add('keep','pin',kept?t('Take out of the Space'):t('Keep in the Space'),()=>keepRow(row));
  pin.setAttribute('aria-pressed',String(kept));pin.setAttribute('aria-label',kept?t('Take {file} out of the Space',{file:called}):t('Keep {file} in the Space',{file:called}));
 }
 if(rowTools.parentNode!==results)results.append(rowTools);
 placeTools(at);
}
function placeTools(i){
 const tile=i<list.tiles?list.mounted.get(i):null;rowTools.classList.toggle('onTile',!!tile);list.toolsAt=i;
 // The images' floor lies 4px inside the list.
 rowTools.style.right=tile?results.clientWidth-FLOOR_TOP-tile.offsetLeft-tile.offsetWidth+6+'px':'';
 if(tile){rowTools.style.top=rowTop(i)+FLOOR_TOP+6+'px';rowTools.style.height='';return}
 rowTools.style.top=rowTop(i)+FLOOR_TOP+'px';rowTools.style.height=(list.opened?.index===i?list.opened.head:list.rowHeight)+'px';
 rowTools.classList.toggle('beside',list.opened?.index===i);
}
