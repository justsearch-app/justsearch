'use strict';
// What the window says, in the language of the page. The English sentence stands in the scripts and is the key to the
// others: language/de.js holds the German for each. One that is missing there shows in English. Owner: shared.
//
// A sentence is written whole, with {name} where a value goes: other languages put it elsewhere. Never glue one out of
// pieces. What comes from a person's files or was typed is a value, never a key, so it always stays as it is.
// The page is loaded again for another language, so whatever is made once at the start may hold words too.
const LANGUAGES={en:'English',de:'Deutsch'};
const fill=(words,values)=>values?words.replace(/\{(\w+)\}/gu,(all,k)=>values[k]??all):words;
// note tells two meanings of one English word apart: t('Open',null,'not closed') is 'Open#not closed' in language/de.js.
const t=(words,values,note)=>fill(LANGUAGE.words[note?words+'#'+note:words]??words,values);
// The same with a number, {n}: many(3,'{n} file','{n} files'). The key is the second; its other forms stand under the
// names of Intl.PluralRules.
const forms=new Intl.PluralRules(LANGUAGE.code);
function many(n,one,other,values){
 const own=LANGUAGE.words[other],words=own?own[forms.select(n)]??own.other:n===1?one:other;
 return fill(words,{n:num(n),...values});
}
// A sentence of the native side, which speaks English. The whole sentence is looked up, else one with values in it. A
// value that says why is a sentence again; every other one may be the name of a file and stays.
const REASONS=['e','why','detail'];
let toldForms=null;
function told(text){
 if(!text||LANGUAGE.told[text])return LANGUAGE.told[text]||text;
 // The longest first: a short one could take a long sentence for its value.
 toldForms??=Object.entries(LANGUAGE.told).filter(([k])=>k.includes('{')).sort(([a],[b])=>b.length-a.length).map(([words,own])=>{
  const names=[],at=words.split(/\{(\w+)\}/u).map((part,i)=>i%2?(names.push(part),'(.+?)'):part.replace(/[\\^$.*+?()[\]{}|]/gu,'\\$&')).join('');
  return {at:new RegExp('^'+at+'$','su'),names,own};
 });
 for(const {at,names,own} of toldForms){
  const hit=at.exec(text);if(hit)return fill(own,Object.fromEntries(names.map((k,i)=>[k,REASONS.includes(k)?told(hit[i+1]):hit[i+1]])));
 }
 return text;
}
// Numbers as the system writes them, unless the page speaks a language the system isn't set to.
const NUMBERS=LANGUAGE.code==='en'||globalThis.navigator?.language?.split('-')[0]===LANGUAGE.code?undefined:LANGUAGE.dates;
const num=n=>new Intl.NumberFormat(NUMBERS).format(n);
// Names one after another: "a, b, and c".
const listed=names=>new Intl.ListFormat(LANGUAGE.code).format(names);
const oneOf=names=>new Intl.ListFormat(LANGUAGE.dates,{type:'disjunction'}).format(names);
// The words that stand in index.html itself. Runs before anything else is put into the page.
function translatePage(){
 if(LANGUAGE.code==='en')return;
 document.documentElement.lang=LANGUAGE.code;
 // Shown by the look alone while a file is slow to come.
 document.documentElement.style.setProperty('--opening',JSON.stringify(t('Opening…')));
 for(const n of document.querySelectorAll('body *')){
  for(const k of ['aria-label','title','placeholder','data-tip'])if(n.hasAttribute(k))n.setAttribute(k,t(n.getAttribute(k)));
  for(const part of n.childNodes)if(part.nodeType===3&&part.data.trim())part.data=part.data.replace(/\S[^]*\S|\S/u,words=>t(words));
 }
}
translatePage();
