'use strict';
// The Space "How it works" on the page: which one it is, what a search asks while the person is
// there, and the way on to their own folders. Its files, their index and its cards come from the
// native side (guide.rs). Nothing here runs while it loads.
window.Guide=(()=>{
 const {S}=Shelf;
 let told={space:0,scope:null,making:false,spots:{}},was,asked,wanted='',along='';
 // Its own few files are read once and for all.
 const ground=()=>({scope:scope(),folders:[],index:{found:'ok',number:0,commit:1,last_commit:1}});
 // Of the language its cards are in: a step back can bring those of the other one.
 const scope=()=>told.scopes?told.scopes[S.guide||'en']:told.scope;
 const here=()=>!!scope()&&S.current===told.space;
 const there=()=>S.spaces.some(s=>s.id===told.space);
 // Whether the window begins there is not known yet: nothing else is shown meanwhile.
 const waits=()=>told.making||!!told.scope&&!S.spaces.length;
 const covers=()=>here()||waits();
 // Its cards stay there and others stay out: starting over lays it out anew.
 const apart=(a,b)=>told.space>0&&(a===told.space)!==(b===told.space);
 const own=()=>S.spaces.find(s=>s.id!==told.space);
 // One whose files are missing is made now, and its cards stay as they are.
 function open(){if(there())Space.choose(told.space);lay()}
 function lay(how='asked'){wanted=how;send({kind:'guide',anew:how==='again'})}
 const stands=()=>told.space>0&&S.current===told.space;
 const restart=()=>lay('again');
 // On to the person's own files.
 function leave(words=''){
  if(!here())return;
  along=words;
  if(own())Space.choose(own().id);else Space.together([{op:'add',name:t('Space {n}',{n:1})}]);
 }
 // The native side has laid it out: the person goes there with the next list of Spaces.
 function arrives(current){if(!wanted||current!==told.space)return '';const how=wanted;wanted='';return how}
 function look(){
  if(!status||waits())return;
  const now=here(),begins=was===undefined;paint();named(now?t('Search the examples'):t('Search your files'));if(now===was&&(!now||asked===scope()))return;was=now;asked=scope();
  // The search of the person's own files stands already.
  if(begins&&!now&&status.folders.length)return;
  if(!begins){deskClues.close();deskClues.reset(false);input.value=along;along='';list.route='files';Layout.fold()}
  forget();
  if(!now&&!status.folders.length){first();return}
  $('launch').hidden=true;stage.hidden=false;deskClues.folders(now?[]:status.folders);ask();
  if(!panel.open)input.focus({preventScroll:true});
 }
 function named(words){input.placeholder=words;input.setAttribute('aria-label',words)}
 function paint(){$('guideOn').hidden=!here()||!status||status.folders.length>0}
 // Where a found file and a passage have their place among the exercises, while it is free.
 function spot(f){
  if(!here())return null;
  const at=f.excerpt?told.spots.passage:told.spots[f.name]||(/\.jpg$/i.test(f.name||'')?told.spots['.jpg']:null);
  return at&&Surface.bare(at)?{...at}:null;
 }
 hear('guide',data=>{
  if(data.making)wanted='first';else if(!data.scope)wanted='';
  told=data;look();
 });
 hear('state:last',look);
 return {ground,here,there,stands,covers,apart,open,restart,leave,arrives,look,spot,wire(){$('guideOn').onclick=()=>leave()}};
})();
// What a search asks: the person's own folders, or the guide's files.
const searched=()=>Guide.here()?Guide.ground():status;
const searchable=()=>Guide.here()||!!status?.folders.length;
