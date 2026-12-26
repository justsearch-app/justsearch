// Which part of a page a card shows (view/cutout.js): numbers in, numbers out.
const assert=require('node:assert/strict');
const test=require('node:test');
const vm=require('node:vm');
const {read}=require('./shipped.cjs');
let source=read('view/cutout.js');
const plants={
 'cutout-scan-with-a-rim-cut':["return l<w*RIM||r>w*(1-RIM)?","return false?"],
 'cutout-photo-cut':["if(own<PAPER*w*h)return null;",""],
 'cutout-speck-counts':["const l=from(cols,2)","const l=from(cols,1)"],
 'cutout-words-forgotten':["if(box)for(const x of words)","if(false)for(const x of words)"],
 'cutout-begins-in-a-line':["return clamp(Math.max(top-air,","return clamp(Math.max(goal*h,"],
 'cutout-end-of-the-page-half-empty':["Math.min(hit[1]/h-tall*AT,b-tall)","hit[1]/h-tall*AT"],
 'cutout-next-column-seen':["beside[1]-right]}","1]}"],
 'cutout-column-under-a-wide-line':["if(all[0]<own[0]||all[1]>own[1])","if(false)"],
 'cutout-narrow-column-half-beside':["const [left,right]=beside?[l,r]:edge(l,r);","const [left,right]=edge(l,r);"],
 'cutout-cell-alone':["if(c-a<NARROW&&left+right<lacks)","if(false)"],
 'cutout-empty-strip-beside-a-column':["(c-a<NARROW?LEAST:COLUMN)","LEAST"],
 'cutout-beyond-the-page':["words=words.map(on).filter(there);hit&&=on(hit);",""],
 'cutout-little-blown-up':["Math.max(r,l+LEAST)","r"],
 'cutout-far-marks-first':["near(x)-near(y)","near(y)-near(x)"],
};
if(process.env.JSR_CUTOUT_PLANT){
 const [before,after]=plants[process.env.JSR_CUTOUT_PLANT]||[];
 assert.ok(before&&source.split(before).length===2,'known, unique mutation');source=source.split(before).join(after);
}
const kit={make(){},clamp:(n,low,high)=>Math.max(low,Math.min(high,n))};
vm.runInNewContext(source,{FileView:{kit},Math,Uint8Array,Uint32Array});
const plain=x=>JSON.parse(JSON.stringify(x)),near=(a,b,by=.006)=>assert.ok(a.length===b.length&&a.every((n,i)=>Math.abs(n-b[i])<=by),JSON.stringify([a,b]));
// A drawn page, 200 x 280, of one colour, with boxes of ink on it.
const W=200,H=280,drawn=(paper,...inks)=>{const d=new Uint8Array(W*H*4).fill(paper);for(const [l,t,r,b,ink=20] of inks)for(let y=t;y<b;y++)for(let x=l;x<r;x++)d.fill(ink,(y*W+x)*4,(y*W+x)*4+3);return kit.inkedIn(d,W,H)};
// Words 9 wide and 6 high with one between them, on a page 600 x 800: columns of lines from [left, right, top, bottom].
const lines=(...cols)=>cols.flatMap(([l,r,t,b])=>{const out=[];for(let y=t;y+6<=b;y+=10)for(let x=l;x+9<=r;x+=10)out.push([x,y,x+9,y+6]);return out});
const of=(words,hit,box=[0,0,0,0])=>{const [l,t,r,b]=[0,1,2,3].map(k=>Math[k<2?'min':'max'](...words.map(x=>x[k]))/(k%2?800:600));return plain(kit.cutout({w:600,h:800,words,hit,box:box&&[l,t,r,b]}))};

test('where anything stands on a drawn page: a speck is nothing, a photo and a scan with a dark rim have no edge to cut',()=>{
 near(plain(drawn(255,[30,40,160,60],[30,200,90,210],[10,100,11,101])),[.15,40/H,.8,210/H]);
 near(plain(drawn(200,[30,40,160,60])),[.15,40/H,.8,60/H],undefined);
 near(plain(drawn(30,[30,40,160,60,240])),[.15,40/H,.8,60/H]);
});
test('a scan with a dark rim is shown over its whole width',()=>assert.deepEqual(plain(drawn(250,[0,0,2,H],[30,40,160,60])).filter((_,i)=>i%2===0),[0,1]));
test('of a photo nobody can say what is edge',()=>assert.equal(drawn(255,[0,0,200,150],[0,150,120,280,120]),null));
test('without anything found the part begins above the first line, and is as wide as what stands on the page',()=>{
 const {cut,beside}=of(lines([60,540,100,700]),null);near(cut,[.1,.112,.898,.87],.01);assert.ok(!beside);assert.ok(cut[1]<100/800);
 // What a drawing shows too faintly its words know: never half a word.
 const wide=plain(kit.cutout({w:600,h:800,words:[[30,90,300,100]],box:[.2,.2,.8,.8]}));near(wide.cut,[.05,.1,.8,.8],.02);
 assert.deepEqual(plain(kit.cutout({w:600,h:800,words:lines([60,540,100,700]),box:null})).cut.filter((_,i)=>i%2===0),[0,1],'where nobody knows, the whole width');
});
test('a word that hangs over the edge of its page takes the part no further than the page',()=>{
 const words=lines([-9,270,100,700],[331,610,100,700]);
 for(const hit of [null,[1,400,10,406],[591,400,600,406],[640,400,700,406]]){const {cut}=plain(kit.cutout({w:600,h:800,words,hit,box:[.1,.1,.9,.9]}));assert.ok(cut.every(x=>x>=0&&x<=1)&&cut[2]-cut[0]>.4,String(cut))}
});
test('little on a page is not blown up',()=>{const [l,,r]=of(lines([60,140,100,130]),null).cut;assert.ok(r-l>.41&&l<=.1)});
test('a found part begins between two lines, a little above what was found',()=>{
 for(let wide=400;wide<=540;wide+=20){
  const words=lines([60,wide,100,700]),{cut}=of(words,[200,400,240,406]),top=cut[1]*800;assert.ok(top>150&&top<400);
  assert.ok(!words.some(x=>x[1]<top-.5&&x[3]>top+.5),'no line is cut: '+top);
 }
});
test('near the end of the page the part begins so far up that the card is full',()=>{const {cut}=of(lines([60,540,100,700]),[200,680,240,686]);assert.ok((.87-cut[1])*800>=.79*600*1.1,String(cut))});
test('of two columns the one with the place is shown, with no more room than is empty beside it',()=>{
 const {cut,beside}=of(lines([30,290,100,700],[310,570,100,700]),[400,400,440,406]);near([cut[0],cut[2]],[310/600,570/600],.03);
 assert.ok(cut[0]*600-beside[0]*600>=290&&beside[0]>.02,'nothing of the other one: '+beside);
 const left=of(lines([30,290,100,700],[310,570,100,700]),[100,400,140,406]);assert.ok(left.cut[2]*600+left.beside[1]*600<=310.1);
});
test('a line over both columns is not cut in half',()=>{const {cut}=of([...lines([50,290,100,380],[310,550,100,380],[50,290,460,700],[310,550,460,700],[50,550,400,440])],[100,470,140,476]);near([cut[0],cut[2]],[50/600,549/600],.02)});
test('of three columns one stands alone, with nothing of the next',()=>{
 const {cut,beside}=of(lines([30,200,100,700],[215,385,100,700],[400,570,100,700]),[250,400,290,406]);assert.ok(cut[0]*600-beside[0]*600>=199&&cut[2]*600<=401,JSON.stringify([cut,beside]));
 near([cut[0],cut[2]],[215/600,384/600],.02);
 const first=of(lines([60,235,100,700],[250,425,100,700],[440,550,100,700]),[100,400,140,406]).cut;near([first[0],first[2]],[.1,234/600],.02);
});
test('a cell of a table is shown with its row',()=>{const cols=[30,130,230,330,430,530].map(l=>[l,l+40,100,700]),{cut,beside}=of(lines(...cols),[230,400,239,406]);near([cut[0],cut[2]],[30/600,569/600],.02);assert.ok(!beside)});
test('the marks nearest to the found one are kept, that one first',()=>{
 const at=y=>[[100,y,140,y+6,0]],all=[at(700),at(110),...Array.from({length:40},(_,i)=>at(300+i*2)),at(200)],marks=plain(kit.marksOf(all,1,600,800));
 assert.equal(marks.length,24);near(marks[0],[100/600,110/800,140/600,116/800,0]);near(marks[1],[100/600,.25,140/600,206/800,0]);assert.ok(!marks.some(m=>m[1]>.8));
});
