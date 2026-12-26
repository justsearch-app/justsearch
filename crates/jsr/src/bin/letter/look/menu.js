'use strict';
// What can be done with one result, at the pointer or on the menu key: its buttons and the rest.
const RowMenu=(()=>{
 function items(row,still){
  const way=firstAct(row),lost=Item.lost(row),held=list.held,own=isHeld(row);
  const src=row.found_by==='name'?null:evidence(row).src,place=Item.place(row.file.full,src);
  const can={open:()=>inspect(row),...(lost&&!isKept(row)?{}:{[isKept(row)?'takeOut':'keep']:()=>keepRow(row)}),path:()=>copyText(row.file.full,t('Path copied'),t('Could not copy the path')),...(place?{place:()=>copyText(place,t('Copied: {path}',{path:place}),t('Could not copy the path'))}:{}),
   ...(way?.id==='original'?{folder:()=>openOriginal(row,true)}:{}),...(way?{[way.id]:way.run}:{}),...(!lost&&Properties.has(row)?{properties:()=>Properties.open(row,()=>list.rows.includes(row))}:{}),
   ...(lost&&!own?{}:held&&!own?{against:()=>inspect(row,true)}:{[own?'stop':'compare']:()=>hold(row)})};
  for(const [id,run] of Object.entries(can))can[id]=()=>{if(still())run()};
  return Item.actions(can,{other:held&&calledOf(held),keys:['open','original','folder','compare','against','stop']});
 }
 function open(i,x,y){
  const row=list.rows[i];if(!row||list.asking||isPile(i)||list.previous)return false;
  Menu.close(false);if(i!==list.index||chooseAgain)select(i,true);
  // Where it lies, for the keyboard and a screen reader too: the row itself does not say it.
  return Menu.open({x,y},items(row,()=>list.rows[i]===row&&!list.asking),{name:row.file.name,place:row.file.parent||row.file.full});
 }
 function wire(){
  results.addEventListener('contextmenu',e=>{
   const node=e.target instanceof Element?e.target.closest('.row')||list.mounted.get(ofRow(e.target)):null;
   if(!node)return;
   for(const [i,n] of list.mounted)if(n===node&&e.button===2){e.preventDefault();open(i,e.clientX,e.clientY);return}
  });
 }
 // The menu key: at the chosen result, wherever it stands.
 function atChosen(){
  if(!current())return false;
  if(!visible())select(list.index);
  const node=list.mounted.get(list.index),r=node?.getBoundingClientRect();
  return !!r&&open(list.index,r.left+Math.min(180,r.width/2),r.top+Math.min(56,r.height/2));
 }
 return {open,close:Menu.close,wire,atChosen,isOpen:Menu.isOpen};
})();
