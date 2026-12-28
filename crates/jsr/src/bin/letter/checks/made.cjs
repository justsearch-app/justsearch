// A Space an assistant put together: the days on its cards, where the cards stand, and the news of it.
// Owner: the Space. TZ=Europe/Berlin node --test crates/jsr/src/bin/letter/checks/made.cjs
'use strict';
const test=require('node:test'),assert=require('node:assert/strict'),vm=require('node:vm');
const {read,words}=require('./shipped.cjs');let source=read('look/made.js');
const plants={
 'made-month-by-the-year-alone':["&&m-1>=s.first&&m-1<=s.last",""],
 'made-month-of-one-heading':["all.length>1&&",""],
 'made-month-in-english-only':["['en','de'].map(l=>[","['en'].map(l=>["],
 'made-year-twice':["d&&heading.includes(y)?","false?"],
 'made-month-without-year':["d&&heading.includes(y)?","!d||heading.includes(y)?"],
 'made-days-mixed':["(a.day||'9').localeCompare(b.day||'9')||i-j","i-j"],
 'made-groups-mixed':["const all=groups.map(g=>({head","const all=[...groups].reverse().map(g=>({head"],
 'made-cards-on-another':["at+=c.high+GAP","at+=60"],
 'made-one-shape-for-all':["Math.min(shape*1000/r.w,1000/r.h)","Math.min(1000/r.w,1000/r.h)"],
 'made-loose-first':["all.push({head:false","all.unshift({head:false"],
 'made-old-is-news':["const s=before&&made.find(s=>!before.has(s.id)&&s.id!==current)","const s=made.find(s=>!before?.has(s.id)&&s.id!==current)"],
 'made-news-stays':["if(news&&!known.has(news)){news=0;offer(null)}",""],
};
if(process.env.JSR_MADE_PLANT){const [a,b]=plants[process.env.JSR_MADE_PLANT]||[];assert.ok(a&&source.split(a).length===2,'known, unique mutation');source=source.split(a).join(b)}
const made=()=>{const window={};vm.runInNewContext(words+source.replace("'use strict';",''),{window,Map,Set,Math});return window.Made};
test('a card says its day, and the year only where the heading over it doesn’t',()=>{
 const {day}=made();
 assert.equal(day({day:'2024-03-04'},'Jan–Mar 2024'),'4 Mar');assert.equal(day({day:'2024-03-04'},'The first offer'),'4 Mar 2024');assert.equal(day({day:'2024-03-04'}),'4 Mar 2024');
 for(const none of [null,{},{note:'Offer'},{day:''}])assert.equal(day(none,'2024'),'');
});
test('a day known only by its month always says the year',()=>{const {day}=made();for(const over of ['2024','Later',''])assert.equal(day({day:'2024-03'},over),'Mar 2024')});
// Cards of uneven height, their days handed over in disorder.
const some=(n,by=40)=>Array.from({length:n},(_,i)=>({handle:'s:'+i,high:90+(i*37)%by*4,day:i%11===10?undefined:'2024-'+String(1+(i*7)%12).padStart(2,'0')+'-'+String(1+(i*5)%28).padStart(2,'0')}));
const quarters=cards=>[0,1,2,3].map(q=>({cards:cards.filter(c=>c.day&&Math.floor((c.day.slice(5,7)-1)/3)===q).map(c=>c.handle)}));
const laid=(cards,groups,shape)=>{const {plan,WIDE}=made(),to=plan(cards,groups,shape);return cards.map(c=>({...c,...to.get(c.handle),w:WIDE,h:c.high}))};
const wide=all=>[Math.max(...all.map(c=>c.x+c.w))-Math.min(...all.map(c=>c.x)),Math.max(...all.map(c=>c.y+c.h))-Math.min(...all.map(c=>c.y))];
test('no card lies on another, however many there are',()=>{
 for(const n of [1,2,9,40,300]){const cards=some(n),all=laid(cards,quarters(cards),1.8);
  all.forEach((a,i)=>all.slice(i+1).forEach(b=>assert.ok(a.x>=b.x+b.w||b.x>=a.x+a.w||a.y>=b.y+b.h||b.y>=a.y+a.h,n+' cards')))}
});
// The frame of a group is a little wider than its cards.
const reading=(a,b)=>Math.abs(a.x-b.x)<20?a.y-b.y:a.x-b.x;
test('in a group the days go down the first column, then down the next',()=>{
 const cards=some(60),groups=quarters(cards),all=laid(cards,groups,1.8);
 for(const g of groups){const days=all.filter(c=>g.cards.includes(c.handle)).sort(reading).map(c=>c.day);assert.deepEqual(days,[...days].sort())}
});
test('the groups follow each other, the next one to the right or right below',()=>{
 const cards=some(60),groups=quarters(cards),all=laid(cards,groups,1.8),at=groups.map(g=>{const own=all.filter(c=>g.cards.includes(c.handle));return {x:Math.min(...own.map(c=>c.x)),y:Math.min(...own.map(c=>c.y))}});
 for(let i=1;i<at.length;i++)assert.ok(reading(at[i],at[i-1])>0);
});
test('what is in no group stands after all of them',()=>{
 const cards=some(60),groups=quarters(cards),all=laid(cards,groups,1.8),first=list=>{const own=all.filter(c=>list.includes(c.handle));return {x:Math.min(...own.map(c=>c.x)),y:Math.min(...own.map(c=>c.y))}};
 const loose=first(cards.filter(c=>!c.day).map(c=>c.handle));for(const g of groups)assert.ok(reading(loose,first(g.cards))>0);
});
test('a wide window gets a wide Space, a high one a high Space',()=>{
 const cards=some(80),[a,b]=[2.4,.6].map(s=>{const [w,h]=wide(laid(cards,quarters(cards),s));return w/h});assert.ok(a>1.5&&b<1&&a>2*b,a+' '+b);
});
const news=()=>{const m=made(),said=[];let act=null,gone=null;return {said,go:()=>act(),heard:(spaces,current)=>m.heard(spaces,current,{choose:id=>{gone=id},offer:(words,run)=>{said.push(words);act=run}}),gone:()=>gone}};
const home={id:1,name:'Home'},clinic={id:2,name:'Clinic',by:'Claude',new:true};
test('a new one is said once, with who made it, and opens only when asked',()=>{
 const n=news();n.heard([home],1);n.heard([home,clinic],1);assert.deepEqual(n.said,['Claude put together “Clinic”']);
 n.heard([home,clinic],1);assert.equal(n.said.length,1);assert.equal(n.gone(),null);n.go();assert.equal(n.gone(),2);
});
test('those that were there when the window opened, and one the person is in, are no news',()=>{
 let n=news();n.heard([home,clinic],1);assert.deepEqual(n.said,[]);n=news();n.heard([home],2);n.heard([home,clinic],2);assert.deepEqual(n.said,[]);
});
test('news of one that is gone or was looked at goes away',()=>{
 for(const later of [[home],[home,{...clinic,new:false}]]){const n=news();n.heard([home],1);n.heard([home,clinic],1);n.heard(later,1);assert.equal(n.said.length,2);assert.equal(n.said[1],null)}
});
test('a day finds its month among headings that are months, in either language, and never by a guess',()=>{
 const {month}=made(),of=(day,...names)=>month(day,names.map(name=>({name})))?.name??null;
 assert.equal(of('2024-03-04','Feb 2024','Mar 2024'),'Mar 2024');assert.equal(of('2024-03','Feb 2024','March 2024'),'March 2024');
 assert.equal(of('2024-03-04','Feb 2024','März 2024'),'März 2024');assert.equal(of('2024-09-04','Sept 2024','Okt 2024'),'Sept 2024');assert.equal(of('2024-12-31','Dez 2024','Mai 2024'),'Dez 2024');
 assert.equal(of('2024-03-31','Jan–Mar 2024','Apr–Jun 2024'),'Jan–Mar 2024');assert.equal(of('2023-07-01','2023','2024'),'2023');
 assert.equal(of('2024-04-30','Mar-May 2024','Jun 2024'),'Mar-May 2024');assert.equal(of('2024-03-04','Mrz 2024','Apr 2024'),'Mrz 2024');
 // No such month, of another year, two that fit, one heading alone, no day.
 assert.equal(of('2024-05-04','Feb 2024','Mar 2024'),null);assert.equal(of('2023-03-04','Feb 2024','Mar 2024'),null);assert.equal(of('2024-03-04','Mar 2024','2024'),null);
 assert.equal(of('2024-03-04','Mar 2024','Invoices'),null);for(const none of [null,'','2024'])assert.equal(of(none,'Feb 2024','Mar 2024'),null);
 for(const other of ['Room 2024','Ma 2024','Mar 24','Marble 2024','Offers'])assert.equal(of('2024-03-04','Feb 2024',other),null,other);
});
