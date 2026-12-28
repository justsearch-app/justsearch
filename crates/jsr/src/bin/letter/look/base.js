'use strict';
// What every part of the window uses: making an element, a button, an icon or a sign, talking to the
// native side, one line of news. Owner: shared. It knows no part of the window.
const $ = id => document.getElementById(id);
const input = document.querySelector('.search input');
const send = data => window.ipc.postMessage(JSON.stringify(data));
const make = (name,cls,value) => {
  const node=document.createElement(name);
  if(cls) node.className=cls;
  if(value!=null) node.textContent=value;
  return node;
};
const svg = (name,set) => {
  const node=document.createElementNS('http://www.w3.org/2000/svg',name);
  for(const k in set) node.setAttribute(k,set[k]);
  return node;
};
const clamp = (n,low,high) => Math.max(low,Math.min(high,n));
const button = (label,fn,cls) => {
  const b=make('button',cls,label);
  b.type='button';
  b.addEventListener('click',fn);
  return b;
};
// Why something can't be shown, in the box that stands in its place: the words, more to say of it on pointing (and read
// aloud), and the acts that help, each {name,run,tip}.
const unshown = (box,words,more,...acts) => {
  const said=make('p','',words);
  if(more){said.dataset.tip=more;said.append(make('span','sr','. '+more))}
  box.classList.add('unshown');
  box.replaceChildren(said);
  if(!(acts=acts.filter(Boolean)).length)return box;
  const help=make('div','unshownActs');box.append(help);
  for(const {name,run,tip} of acts){const b=button(name,e=>{e?.stopPropagation?.();run(b)});if(tip)explainOn(b,tip);help.append(b)}
  return box;
};
let status, request=0, picking=0, saving=0, draft=[], notice;
// A saved change of scan languages reads scans and photos again in the run it starts.
let savingLanguages=false, rereading=false;
// Where something must stand to be seen and used: the open dialog, which hides all that isn't in it, else the page.
const front=()=>[...document.querySelectorAll?.('dialog[open]')||[]].at(-1)||document.body;
function tell(message,scope=''){
  if(!message) return;
  clearTimeout(notice);
  const line=$('message');
  if(line.parentNode!==front())front().append(line);
  line.dataset.scope=scope;
  line.textContent=message;
  line.hidden=false;
  notice=setTimeout(()=>line.hidden=true,5700);
}
// WebKitGTK names a summary's role "unknown": say it is a button that opens and closes.
function disclosure(details,summary){
 summary.setAttribute('role','button');
 const sync=()=>summary.setAttribute('aria-expanded',String(!!details.open));
 sync();details.addEventListener('toggle',sync);
 return details;
}
// A plain sentence comes first; the exact reason stays one step behind it.
function technical(why){
 const details=make('details','failure'),summary=make('summary','',t('Details'));
 details.append(summary,make('p','aside',why));
 return disclosure(details,summary);
}
const compact = value => String(value??'').replace(/\s+/gu,' ').trim();
// Several, one after another: "a, b and c".
const inTurn = names=>names.length<2?names[0]||'':t('{a} and {b}',{a:names.slice(0,-1).join(', '),b:names.at(-1)});
const iconPath={
 search:'M16.5 16.5L21 21M18 10.5a7.5 7.5 0 1 1-15 0 7.5 7.5 0 0 1 15 0Z',
 settings:'M10.39 5.29L10.78 2.88A9.2 9.2 0 0 1 13.22 2.88L13.61 5.29A6.9 6.9 0 0 1 15.61 6.12L17.58 4.69A9.2 9.2 0 0 1 19.31 6.42L17.88 8.39A6.9 6.9 0 0 1 18.71 10.39L21.12 10.78A9.2 9.2 0 0 1 21.12 13.22L18.71 13.61A6.9 6.9 0 0 1 17.88 15.61L19.31 17.58A9.2 9.2 0 0 1 17.58 19.31L15.61 17.88A6.9 6.9 0 0 1 13.61 18.71L13.22 21.12A9.2 9.2 0 0 1 10.78 21.12L10.39 18.71A6.9 6.9 0 0 1 8.39 17.88L6.42 19.31A9.2 9.2 0 0 1 4.69 17.58L6.12 15.61A6.9 6.9 0 0 1 5.29 13.61L2.88 13.22A9.2 9.2 0 0 1 2.88 10.78L5.29 10.39A6.9 6.9 0 0 1 6.12 8.39L4.69 6.42A9.2 9.2 0 0 1 6.42 4.69L8.39 6.12A6.9 6.9 0 0 1 10.39 5.29ZM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6Z',
 more:'M5.5 11.4a.6.6 0 1 0 0 1.2.6.6 0 0 0 0-1.2ZM12 11.4a.6.6 0 1 0 0 1.2.6.6 0 0 0 0-1.2ZM18.5 11.4a.6.6 0 1 0 0 1.2.6.6 0 0 0 0-1.2Z',
 clear:'M6 6l12 12M18 6 6 18',tick:'m5 12.5 4.5 4.5L19 7.5',
 undo:'M8.5 5 4 9.5 8.5 14M4 9.5h10.5a5 5 0 0 1 0 10H11',redo:'M15.5 5 20 9.5 15.5 14M20 9.5H9.5a5 5 0 0 0 0 10H13',
 pin:'M7 3h10v2l-1 1v5l3 3v1H5v-1l3-3V6L7 5ZM12 15v6',
 back:'M20 12H4m7-7-7 7 7 7',
 forward:'M4 12h16m-7-7 7 7-7 7',
 down:'m6 9 6 6 6-6',
 up:'m6 15 6-6 6 6',
 plus:'M12 5v14M5 12h14',minus:'M5 12h14',fit:'M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5',turn:'M5 12h8.5v8.5H5ZM8 8.5A4 4 0 0 1 12 5.5h7m-3-3 3 3-3 3',
 play:'M6.3 4.8v14.4l11.4-7.2Z',pause:'M6 5h4v14H6ZM14 5h4v14h-4Z',
 open:'M14 4h6v6m0-6-10 10M10 5H5a1 1 0 0 0-1 1v13a1 1 0 0 0 1 1h13a1 1 0 0 0 1-1v-5',
 refresh:'M20 4.5v5h-5M20 9.5l-2.7-2.8a7.5 7.5 0 1 0 1.9 7.6',
 lock:'M6 11h12v9H6ZM8.5 11V8a3.5 3.5 0 0 1 7 0v3',
 clock:'M20.5 12a8.5 8.5 0 1 1-17 0 8.5 8.5 0 0 1 17 0ZM12 7v5l3 2',
 away:'M7 18a4 4 0 0 1-.6-7.95A6 6 0 0 1 18 11.5 3.3 3.3 0 0 1 17.5 18ZM4 4l16 16',
 alert:'M12 4 3 19.5h18ZM12 10v4.5m0 2.4v.1',
 mail:'M3.5 6h17v12h-17Zm0 .5L12 13l8.5-6.5',
 file:'M6 3.5h8l4 4v13H6Zm8 0v4h4',
 copy:'M9 9h11v11H9ZM15 9V4H4v11h5',
 compare:'M4 5h6v14H4Zm10 0h6v14h-6Z',
 narrow:'M4 5h16l-6.2 7.4V19l-3.6-2v-4.6Z',
 folder:'M3 5a1 1 0 0 1 1-1h5l2 3h9a1 1 0 0 1 1 1v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z',
 zoom:'M16.5 10.5a6 6 0 1 1-12 0 6 6 0 0 1 12 0ZM15 15l5 5M10.5 8v5M8 10.5h5',
 text:'M5 6h14M5 10h14M5 14h14M5 18h9',
 wide:'M14 4h6v6m0-6-7 7M10 20H4v-6m0 6 7-7',list:'M4 5h6v14H4ZM14 7h6M14 12h6M14 17h6',
 speech:'M20 11.5a7.5 7.5 0 0 1-7.5 7.5H5l1.6-2.9A7.5 7.5 0 1 1 20 11.5Z',
 pen:'M4 20l1-4.6L16 4.4l3.6 3.6L8.6 19ZM13.5 7l3.5 3.5',
 marker:'M9.5 11.7 16 3.2l4.5 3.5-6.5 8.5ZM9.5 11.7 6.5 15.7 8 18.2h3.5l2.5-3M3.5 20.7h17',
 letters:'M5 7.5V5h14v2.5M12 5v14M9 19h6',
 rubber:'M9 19.5 3.5 14 13 4.5l7.5 7.5L13 19.5M8.3 9.2l7.5 7.5M9 19.5h11.5',
 hand:'M5.5 4 19.5 11l-6.2 2-3 6Z',
 eye:'M2.5 12A11 11 0 0 1 21.5 12A11 11 0 0 1 2.5 12ZM12 9.2a2.8 2.8 0 1 0 0 5.6a2.8 2.8 0 0 0 0-5.6Z',
 unseen:'M2.5 12A11 11 0 0 1 21.5 12A11 11 0 0 1 2.5 12ZM4.5 19.5l15-15',
 bin:'M4.5 7h15M9 7V4.5h6V7M6.5 7l1 12.5h9L17.5 7',
 space:'M4 4h6v6H4ZM14 4h6v6h-6ZM4 14h6v6H4ZM17 14v6M14 17h6',
};
function icon(kind){
  const n=svg('svg',{viewBox:'0 0 24 24',fill:'none',stroke:'currentColor','stroke-width':'1.65','stroke-linecap':'round','stroke-linejoin':'round','aria-hidden':'true'});
  n.append(svg('path',{d:iconPath[kind]}));return n;
}
function announce(s,source=''){$('speak').dataset.source=source;$('speak').textContent=s}
// Copies and says so in a line of news. Nothing outside an open dialog can be selected.
function copyText(text,done,failed){
 const field=make('textarea'),had=document.activeElement;field.value=text;field.readOnly=true;field.className='sr';
 front().append(field);field.focus?.();field.select?.();
 let copied=false;try{copied=document.execCommand('copy')}catch{}
 field.remove();had?.focus?.({preventScroll:true});
 tell(copied?done:failed);
}
// What the native side says: each part names in its own file the kinds it hears. A kind that several hear goes to all of
// them, in the order the window loads them; an answer carries a number, and each part knows its own.
// The state comes in steps, whatever that order: how the window looks and what holds for all, the search and its results,
// what the page paints (only with a folder chosen), and at last what is said about it. A step also gets the state before.
const STATE=['state:first','state:search','state:page','state:last'],ears={};
const hear=(kind,f)=>{(ears[kind]??=[]).push(f)};
const heard=(kind,data,before)=>{for(const f of ears[kind]||[])f(data,before)};
const otherFolders=(data,before)=>!!before&&before.scope!==data.scope;
let look={appearance:'system',larger:false,previews:true,language:'system'};
// A small sign: an icon on screen, its name kept as text for a screen reader (and tests), and
// what it does on pointing.
function sign(kind,label,tip,fn,cls){
 const b=button('',fn,'sign'+(cls?' '+cls:''));
 b.append(icon(kind),make('span','sr',label));
 explainOn(b,tip||label);
 return b;
}
// A limit on trust in the text: at most about six words on screen; the whole sentence on
// pointing and, as text, for a screen reader.
function limit(words,sentence){
 const n=make('span','limit');
 const shown=make('span','',words);shown.setAttribute('aria-hidden','true');
 explainOn(shown,sentence);
 n.append(shown,make('span','sr',sentence));
 return n;
}
