'use strict';
// What the files of the Space "How it works" say. make.mjs prints them; checks/guide.cjs holds
// the names of buttons and the sizes of downloads against those of the window.
// A word that is to be searched for is drawn: written, it would find the instruction itself.
const PIN='<svg viewBox="0 0 24 24"><path d="M7 3h10v2l-1 1v5l3 3v1H5v-1l3-3V6L7 5ZM12 15v6"/></svg>'; // As in look/base.js.
const btn=(t,sign='')=>`<span class="btn">${sign}${t}</span>`;
const UMBRELLA='<svg class="draw" viewBox="0 0 120 120"><path d="M60 14v6M12 66C12 38 34 20 60 20s48 18 48 46c-6-8-18-8-24 0-6-8-18-8-24 0-6-8-18-8-24 0-6-8-18-8-24 0Z" fill="#20534f"/><path d="M60 62v34c0 14-20 14-20 1" fill="none" stroke="#20534f" stroke-width="6" stroke-linecap="round"/></svg>';
const LEAF='<svg class="draw" viewBox="0 0 120 120"><rect x="10" y="14" width="100" height="98" rx="10" fill="#fff" stroke="#c9d2ce" stroke-width="2"/><path d="M10 40V24a10 10 0 0 1 10-10h80a10 10 0 0 1 10 10v16Z" fill="#20534f"/><g data-drawn text-anchor="middle"><text x="60" y="33" font-size="16" font-weight="600" fill="#fff">March</text><text x="60" y="77" font-size="38" font-weight="600" fill="#1c2526">14</text><text x="60" y="103" font-size="22" font-weight="600" fill="#1c2526">2026</text></g></svg>';
const FRAME='<svg class="draw" viewBox="0 0 120 120"><g fill="#fff" stroke="#c9d2ce" stroke-width="2"><rect x="22" y="30" width="32" height="42" rx="4"/><rect x="64" y="30" width="32" height="42" rx="4"/></g><path d="M29 40h18M29 48h13M29 56h16M71 40h18M71 48h13M71 56h16" stroke="#c9d2ce" stroke-width="3"/><rect x="10" y="18" width="98" height="68" rx="3" fill="#20534f18" stroke="#20534f" stroke-width="2.5"/><path d="M103 80v24l6-5 4 9 5-2-4-9h8z" fill="#111" stroke="#fff" stroke-width="2"/></svg>';
const page=(name,html,h=330)=>({name:name+'.pdf',size:[560,h],html});
const table=(name,html,h=700)=>({name:name+'.pdf',size:[800,h],cls:'table',html});
const PAGES=[
 page('1 Find a file',`${UMBRELLA}<p>Number 2 is missing here. All I know is what it is about.</p><p>Type that word in the search field above and open what you find.</p>`),
 page('2 Keep a file',`<p>Found! The word umbrella isn’t in my name, only in my text.</p><p>Now press ${btn('Keep',PIN)} above, and I take my place next to the others.</p>`),
 page('3 Find a photo',`${LEAF}<p>Most photos know the day they were taken.</p><p>Search for this date, with its year, and keep the picture you like best.</p>`),
 page('4 Keep a passage',`<p>Click me to open me. Select the words between the arrows and press ${btn('Keep passage')}.</p><p class="mark"><i>→</i> One sentence is often enough. <i>←</i></p><p>They become a card linked to me.</p>`),
 page('5 Copy several',`${FRAME}<p>Start on empty ground and draw a frame around a few cards.</p><p>Press ${btn('Copy')} below, then paste the files into a mail or a folder.</p>`),
 table('What Settings can add',`<p>The same search, without and with each download.</p>
  <table><tr><th>You search for<th>Without<th>With
  <tr><td>birth certificate<td>Files that contain these words<td><b>Text in scans</b>: also the scanned one<small>a few MB for each language</small>
  <tr><td>heating costs<td>Files that contain these words<td><b>Search by meaning</b>: also your energy bill<small>164 MB</small>
  <tr><td>snowy mountains<td>Photos with these words in them or in their name<td><b>What pictures show</b>: the photos that show them<small>316 MB</small>
  <tr><td>see you Friday<td>Recordings with that name<td><b>Speech in recordings</b>: the one where it is said<small>554 MB</small></table>
  <p>All four work on this computer. Your files are not sent anywhere.</p>`),
 table('What the switches do',`<table><tr><th>In Settings<th>On<th>Off
  <tr><td>Read new files<td>New and changed files can be found<td>You search what was read so far
  <tr><td>Also when JustSearch is closed<td>New files are read in the background. On battery, scans wait<td>Reading stops with the window
  <tr><td>Read faster<td>Done sooner, other programs get slower<td>Takes longer, other programs stay quick
  <tr><td>Pictures of pages in the results<td>You see the page<td>You see only the kind of file, such as PDF
  <tr><td>Open from anywhere<td>Ctrl Alt J opens JustSearch<td>You open it like any other program</table>
  <p><b>AI assistants:</b> one you connect can read the words of every file JustSearch has read. What it reads can reach its provider.</p>`),
 page('Switch Spaces',`<p>Click ${btn('How it works ⌄')} at the top. All your Spaces are listed there.</p><p>${btn('New Space')} adds an empty one, for example for a trip or your taxes.</p>`,300),
 page('Remove a Space',`<p>Click its name at the top, then ${btn('Remove')}. Your files stay where they are.</p><p>This Space can go too. To get it back, look under Keys and help in Settings.</p>`,300),
];
// Drawn, so that nobody's photos are given away with the program. Each says when it was taken.
const hill=(d,fill)=>`<path d="${d}" fill="${fill}"/>`;
const sky=(a,b)=>`<defs><linearGradient id="s" x2="0" y2="1"><stop stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs><rect width="1200" height="1200" fill="url(#s)"/>`;
const many=(n,draw)=>Array.from({length:n},(_,i)=>draw(i,(i*0.6180339)%1,(i*0.7548777+.31)%1)).join('');
const PHOTOS=[
 {name:'IMG_5201.jpg',day:'2026:03:14 09:12:40',size:[1200,900],svg:sky('#8fc3dd','#f6e7c8')+'<circle cx="930" cy="210" r="62" fill="#fff6da"/>'+hill('M0 480Q260 330 560 450T1200 390V900H0Z','#9dbb8a')+hill('M0 600Q380 470 760 590T1200 540V900H0Z','#6f9c63')+hill('M0 720Q420 610 1200 700V900H0Z','#4f7f4b')
  +'<path d="M520 900Q600 760 680 700T760 596" fill="none" stroke="#e9d9ae" stroke-width="46" stroke-linecap="round"/><path d="M738 640Q770 612 762 592" fill="none" stroke="#e9d9ae" stroke-width="18" stroke-linecap="round"/>'+many(70,(i,a,b)=>`<circle cx="${a*1200}" cy="${735+b*160}" r="${4+b*6}" fill="${i%3?'#f4d35e':'#fff'}"/>`)},
 {name:'IMG_5204.jpg',day:'2026:03:14 10:05:02',size:[1200,800],svg:sky('#bfe0ea','#fdf3ee')+hill('M0 610Q500 540 1200 620V900H0Z','#86ad74')+'<path d="M572 700Q590 540 560 400L600 420 640 380Q622 560 650 700Z" fill="#6b4a3a"/><path d="M590 470L470 330M618 450L760 310" stroke="#6b4a3a" stroke-width="22" stroke-linecap="round"/>'
  +many(150,(i,a,b)=>{const t=a*6.283,r=Math.sqrt(b);return `<circle cx="${610+Math.cos(t)*330*r}" cy="${285+Math.sin(t)*205*r}" r="${26+(i%5)*7}" fill="${['#f7c1d0','#f3a9bf','#fbdbe4','#ee96b1'][i%4]}"/>`})+many(26,(i,a,b)=>`<ellipse cx="${330+a*580}" cy="${650+b*110}" rx="9" ry="5" fill="#f7c1d0"/>`)},
 {name:'IMG_5209.jpg',day:'2026:03:14 11:31:17',size:[900,1200],svg:sky('#7fb2cf','#e8eee4')+hill('M0 470L210 250 370 420 560 190 900 480V700H0Z','#7c93a6')+hill('M560 190L492 272 540 262 570 300 606 262 660 278ZM210 250L160 302 200 296 226 320 262 304Z','#fff')+hill('M0 540Q300 450 900 550V1200H0Z','#5d8a68')
  +'<path d="M430 545Q560 640 420 760T520 1200H60Q250 900 300 760T380 545Z" fill="#5fa3bf"/><path d="M400 640q40 10 60 0M330 800q50 14 90 0M250 980q80 20 150 0" fill="none" stroke="#d8edf3" stroke-width="7" stroke-linecap="round"/>'+many(16,(i,a,b)=>{const x=600+a*280,y=640+b*440,k=.7+b*.8;return `<path d="M${x} ${y-120*k}L${x-42*k} ${y}H${x+42*k}Z" fill="${i%2?'#2f5d49':'#3b6d55'}"/>`})},
 {name:'IMG_5213.jpg',day:'2026:03:14 12:48:55',size:[1200,900],svg:sky('#a9d3e6','#fbeedd')+[['#e8b27a',40,330],['#d98873',270,270],['#f0d9a4',480,350],['#8fb0a6',690,290],['#e9c3a5',910,340]].map(([c,x,y],n)=>`<rect x="${x}" y="${y}" width="215" height="${700-y}" fill="${c}"/><path d="M${x-12} ${y}L${x+107} ${y-95} ${x+227} ${y}Z" fill="#9c4f3f"/>`+[0,1].map(r=>[0,1,2].map(k=>`<rect x="${x+26+k*62}" y="${y+48+r*108}" width="38" height="58" rx="3" fill="#fdf8ec"/><path d="M${x+45+k*62} ${y+48+r*108}v58" stroke="#b9a88a" stroke-width="4"/>`).join('')).join('')+`<rect x="${x+82}" y="610" width="52" height="90" rx="${n%2*26}" fill="#5a4334"/>`).join('')
  +'<rect y="700" width="1200" height="200" fill="#c9bfae"/>'+many(60,(i,a,b)=>`<rect x="${a*1200}" y="${712+b*175}" width="${34+b*30}" height="9" rx="4" fill="#b4a995"/>`)},
 {name:'IMG_4870.jpg',day:'2025:08:09 16:20:11',size:[900,1200],svg:sky('#5aa9d6','#d9eef6')+'<circle cx="700" cy="190" r="70" fill="#fff3c4"/><rect y="560" width="900" height="250" fill="#3f8fae"/>'+many(22,(i,a,b)=>`<path d="M${a*860} ${580+b*210}q20 9 44 0" fill="none" stroke="#cfe8f0" stroke-width="6" stroke-linecap="round"/>`)+hill('M0 790Q400 740 900 800V1200H0Z','#ecd6a2')
  +'<path d="M470 300V690" stroke="#7a5a3c" stroke-width="12"/><path d="M456 320L250 660H456Z" fill="#fff"/><path d="M486 370L650 660H486Z" fill="#e2574c"/><path d="M230 684H690Q640 772 560 772H350Q270 772 230 684Z" fill="#7a4a34"/>'},
];
if(typeof module!=='undefined')module.exports={PAGES,PHOTOS};
