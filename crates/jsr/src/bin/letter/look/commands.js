'use strict';
// What a person can do: its name and its keys, each written once. Help, menus and tips read them from here, and so
// does whoever asks whether a key belongs to the whole window. Owner: shared.
// Keys stand in [ ]: [Ctrl Shift O]; [Alt ←|→] is two of them. any: it holds wherever the keyboard is.
// also: more keys for the same, which Help doesn't list.
// quiet: Help leaves it out, because a menu, a button or every other program says it already.
const Commands=(()=>{
 const all={
  keys:{
   seek:[t('Search field'),'[Ctrl K]',{any:true,also:'[Ctrl F|L]'}],
   rows:[t('Move through results'),'[↑|↓]',{also:'[Page Up|Page Down]'}],images:[t('Move through images'),'[←|→]',{quiet:true}],
   part:[t('Show the part found'),'[Enter]'],open:[t('Open'),t('[Enter] again')],
   original:[t('Open original'),'[Ctrl Enter]'],folder:[t('Show folder'),'[Ctrl Shift O]'],
   menu:[t('Menu of a result'),t('right click or [Shift F10]')],
   compare:[t('Compare with another file'),'[Ctrl H]'],against:[t('Compare with the chosen file'),'[Shift Enter]',{quiet:true}],
   differ:[t('Next or previous difference'),'[Alt ↓|↑]'],
   start:[t('Play or pause'),'[Space]'],ahead:[t('Five seconds back or on'),'[←|→]',{quiet:true}],
   find:[t('Find in the file being read'),'[Ctrl F]'],
   larger:[t('Larger'),'[Ctrl +]',{quiet:true,also:'[Ctrl =]'}],smaller:[t('Smaller'),'[Ctrl −]',{quiet:true}],fit:[t('Fit to width, then the whole page'),'[Ctrl 0]',{quiet:true}],
  all:[t('Select the text being read'),'[Ctrl A]',{quiet:true}],
   selected:[t('Search only the selected words'),'[Ctrl Shift Enter]',{quiet:true}],
   steps:[t('Back and forward'),'[Alt ←|→]'],
   size:[t('Larger or normal text'),'[Ctrl +|−]',{any:true,also:'[Ctrl =|0]'}],
   screen:[t('Whole screen'),'[F11]',{any:true}],leave:[t('Close the window'),'[Ctrl W]',{any:true,also:'[Ctrl Q]'}],
   back:[t('Back, or clear the search'),'[Esc]'],settings:[t('Settings'),'[Ctrl ,]',{any:true}],help:[t('Help'),'[F1]',{any:true}],
  },
  space:{
   takeOut:[t('Take out the chosen cards'),'[Delete]'],
   keep:[t('Keep a file'),t('drag it from the results, or its pin')],passage:[t('Keep a passage'),t('select words in an open file')],
   view:[t('Move the view'),t('scroll, or drag with [Ctrl] held')],zoom:[t('Nearer or farther'),t('[Ctrl] and scroll')],
   several:[t('Choose several cards'),t('drag around them, or [Shift] and click')],every:[t('Choose all'),'[Ctrl A]',{quiet:true}],
   copy:[t('Copy the chosen cards'),'[Ctrl C]',{quiet:true}],group:[t('Group the chosen cards'),'[Ctrl G]'],link:[t('Link two cards'),t('pull the dot of one to the other')],
   undo:[t('Undo, do it again'),'[Ctrl Z], [Ctrl Shift Z]',{also:'[Ctrl Y]'}],bar:[t('Move the search bar'),t('drag it')],
  },
  draw:{
   draw:[t('Draw'),'[Ctrl D]'],
   pen:[t('Pen'),'[P]'],marker:[t('Highlighter'),'[H]'],text:[t('Text'),'[T]'],rubber:[t('Eraser'),'[E]'],move:[t('Move'),'[V]'],
   shape:[t('Make it a clean shape'),t('hold still at the end, or [Shift]')],width:[t('Thicker or thinner line'),t('scroll while you draw it')],
  },
 };
 const flat=Object.assign({},...Object.values(all)),HELD=['Ctrl','Shift','Alt'];
 // '[Alt ←|→]' as [['Alt','←'],['Alt','→']]. A key's own name can have a space.
 const read=text=>[...text.matchAll(/\[([^\]]+)\]/gu)].flatMap(([,one])=>{
  const held=[];let rest=one;for(let k;(k=HELD.find(h=>rest.startsWith(h+' ')));rest=rest.slice(k.length+1))held.push(k);
  return rest.split('|').map(k=>[...held,k]);
 });
 const name=id=>flat[id][0],keysOf=id=>read(flat[id][1]);
 // What stands on the key, on a keyboard in the language of the page.
 const CAPS={Ctrl:t('Ctrl',null,'key'),Shift:t('Shift',null,'key'),Alt:t('Alt',null,'key'),Enter:t('Enter',null,'key'),Delete:t('Delete',null,'key'),Space:t('Space',null,'key'),
  'Page Up':t('Page Up',null,'key'),'Page Down':t('Page Down',null,'key')},cap=k=>CAPS[k]||k;
 // One of its keys as it is written: 'Ctrl + Enter'. And what a sign says on pointing: its name, or said, with that key.
 const key=(id,n=0)=>keysOf(id)[n]?.map(cap).join(' + ')||'',tip=(id,said=name(id),n=0)=>said+' ('+key(id,n)+')';
 const NAMED={'↑':'arrowup','↓':'arrowdown','←':'arrowleft','→':'arrowright','Page Up':'pageup','Page Down':'pagedown',Esc:'escape',Space:' ','−':'-'};
 const hit=(e,keys)=>keys.some(k=>{
  const last=k.at(-1),has=h=>k.includes(h),sign=/^[^\p{L}\p{N}]$/u.test(last);
  return !HELD.includes(last)&&e.key?.toLowerCase()===(NAMED[last]||last.toLowerCase())&&has('Ctrl')===!!(e.ctrlKey||e.metaKey)&&has('Alt')===!!e.altKey&&(sign||has('Shift')===!!e.shiftKey);
 });
 const is=(id,e)=>hit(e,[...keysOf(id),...read(flat[id][2]?.also||'')]);
 // Whether this key belongs to the whole window, whatever has the keyboard: a field that keeps its keys lets it pass.
 const any=e=>Object.keys(flat).some(id=>flat[id][2]?.any&&is(id,e));
 // The same key for a program that reads the page aloud, which knows only the English names.
 const aloud=words=>words.split(' + ').map(k=>{const own=Object.keys(CAPS).find(c=>CAPS[c]===k)||k;return own==='Ctrl'?'Control':own}).join('+');
 // For Help: names and keys, as pairs of a list.
 function rows(part){
  return Object.values(all[part]).filter(([,,is])=>!is?.quiet).flatMap(([name,how])=>{
   const dd=make('dd');
   for(const piece of how.split(/(\[[^\]]+\])/u).filter(Boolean)){
    if(piece[0]!=='['){dd.append(piece);continue}
    const keys=read(piece),held=keys[0].slice(0,-1),box=make('span','keys');dd.append(box);
    for(const h of held)box.append(make('kbd','',cap(h)),' + ');
    keys.forEach((k,i)=>box.append(...(i?[' ']:[]),make('kbd','',cap(k.at(-1)))));
   }
   return [make('dt','',name),dd];
  });
 }
 return {name,key,tip,cap,aloud,is,any,rows};
})();
