'use strict';
// What a sheet says: where its columns and rows stand, how wide words are in its fonts, and an element
// that looks like their cell.
{
const {make,clamp,ruler,marked}=FileView.kit;
const MOST=4,ROWS=32,COLUMNS=16,PAD=3,SPARE=[40,6],CROWD=16000,FONT=40,READ=300000;
const colour=n=>'#'+n.toString(16).padStart(6,'0');
const lettersOf=c=>{let s='';while(c>0){s=String.fromCharCode(65+(c-1)%26)+s;c=Math.floor((c-1)/26)}return s};
const wordsOf=cell=>typeof cell[3]==='string'?cell[3]:cell[3].map(p=>p[0]).join('');
const says=cell=>typeof cell[2]==='string';
const worded=t=>t.replace(/\p{N}/gu,'');
// The first place in an ordered list whose value is at least `want`.
const least=(n,at,want)=>{let a=0,b=n;while(a<b){const m=(a+b)>>1;if(at(m)<want)a=m+1;else b=m}return a};
const alike={Calibri:'Carlito',Cambria:'Caladea',Arial:'"Liberation Sans"','Times New Roman':'"Liberation Serif"','Courier New':'"Liberation Mono"'};
// How wide a digit of a font is, for the size of its letters: columns were made as wide as these.
const DIGIT={Calibri:.507,'Calibri Light':.507,Cambria:.554,Arial:.556,Verdana:.636,Tahoma:.546,'Segoe UI':.539,'Times New Roman':.5,'Trebuchet MS':.524,Georgia:.613,'Courier New':.6,Consolas:.55,'Arial Narrow':.456,'Century Gothic':.554,Garamond:.469};

// ---- how much is built at once
// A stranger's file can hold more cells in one look than a page can. So a sheet has no more than
// CROWD of them in sight: its smallest rows and columns are drawn larger then. They are built in
// turns of about TURN words, those in sight first, and none while somebody types. A font that is
// new costs as much as FONT cells. A small picture is only laid out as far as it reaches and has
// no more than WORDS cells with words.
const LEASTS=[1,2,3,4,6,8,12,16,24,40];
// The most rows or columns that are in sight at once anywhere, by their edges.
const crowded=(at,room)=>{let a=1,n=0,most=0;for(let b=1;b<at.length-1;b++){if(at[b]<at[b+1])n++;while(at[b+1]-at[a]>room&&a<b){if(at[a]<at[a+1])n--;a++}if(n>most)most=n}return most};
const known=new Set();
const news=look=>{const key=look.family+(look.bold?'b':'')+(look.italic?'i':'');if(known.has(key))return 0;known.add(key);return FONT};

// ---- one sheet: where its columns and rows stand
class Sheet{
 constructor(about,book,n){
  // Remarks beside the cells and a chart that is a sheet of its own have no letters and numbers.
  this.plain=!!about.notes||!!about.bare;
  Object.assign(this,{about,book,n,rows:new Map(),numbers:[],last:[about.rows,about.columns],read:0,z:0});
  // Of a long list some rows are left out before later ones: one row says so in their place.
  if(about.gap){const [a,b]=about.gap;if(b>a)about.high.push([a+1,b,0,0]);this.gap=[[1,book.looks.push({...book.looks[0],italic:true,color:0x5f6368})-1,'t',a===b?t('Row {n} is not shown.',{n:a}):t('Rows {a} to {b} are not shown.',{a,b})]]}
  const {high}=about;
  // Excel saves the height of every row it changed. Where no row has one, another program wrote the
  // file and left it to the reader to make the rows as high as their words need.
  this.free=!high.some(h=>h[2]>0);this.tall=new Map();this.open=new Set();
  this.joins=null;
 }
 // Joined cells by the stretch of rows they lie in, then by the block of cells: none lies over
 // another, so a block never has more of them than cells.
 index(){
  this.joins=new Map();this.long=[];this.blocks=new Map();
  for(const j of this.about.joined){
   const a=Math.floor((j[0]-1)/ROWS),b=Math.floor((j[1]-1)/ROWS);
   if(b-a>40)this.long.push(j);else for(let k=a;k<=b;k++){const l=this.joins.get(k);if(l)l.push(j);else this.joins.set(k,[j])}
  }
 }
 block(a,b){
  if(!this.joins)this.index();
  const key=a+':'+b;let own=this.blocks.get(key);
  if(!own){const r=a*ROWS,c=b*COLUMNS,on=j=>j[0]<=r+ROWS&&j[1]>r&&j[2]<=c+COLUMNS&&j[3]>c;this.blocks.set(key,own=[...(this.joins.get(a)||[]).filter(on),...this.long.filter(on)])}
  return own;
 }
 add(row,cells){
  if(this.gap&&row>this.about.gap[0]){const own=this.gap;this.gap=null;this.add(this.about.gap[0],own)}
  this.rows.set(row,cells);this.numbers.push(row);
 }
 look(n){return lookOf(this.book,n)}
 // The stretch of sizes a row or column lies in.
 stretch(list,n){const i=least(list.length,k=>list[k][1],n),s=list[i];return s&&s[0]<=n?s:null}
 under(r,c){return this.stretch(this.about.high,r)?.[3]||this.stretch(this.about.wide,c)?.[3]||0}
 cell(r,c){const row=this.rows.get(r);if(!row)return null;const i=least(row.length,k=>says(row[k])?row[k][0]:row[k][2],c),x=row[i];return x&&x[0]<=c?x:null}
 lookAt(r,c){return this.cell(r,c)?.[1]??this.under(r,c)}
 join(r,c){
  return this.block(Math.floor((r-1)/ROWS),Math.floor((c-1)/COLUMNS)).find(j=>j[0]<=r&&r<=j[1]&&j[2]<=c&&c<=j[3])||null;
 }
 // As high as its words need, for a row the file gives no height.
 need(r,z){
  if(!this.free)return 0;let high=this.tall.get(r);
  if(high===undefined){
   high=0;for(const c of this.rows.get(r)||[])if(says(c)){
    const look=this.look(c[1]),line=lineOf(look);let n=1;
    if(look.wrap||this.about.notes){
     // Past so many letters the lines are guessed: measuring all would hold the window.
     const text=wordsOf(c),wide=this.width(c[0])-2*PAD;n=0;this.read+=text.length;
     for(const part of text.split('\n',60))n+=Math.max(1,Math.ceil((this.read<READ?measure(part,look):part.length*px(look)*.5)*1.04/Math.max(wide,8)));n=Math.min(n,60);
    }
    if(line*n+4>this.about.height&&!this.join(r,c[0]))high=Math.max(high,line*n+4);
   }
   // Of a row that is still to come nobody knows it yet.
   if(this.rows.has(r))this.tall.set(r,high);
  }
  return high*z;
 }
 width(c){const s=this.stretch(this.about.wide,c);return s?s[2]??this.about.width:this.about.width}
 // A chart that is a sheet of its own is as large as the window, as in Excel.
 fits(z,wide,high){
  const one=this.about.things[0];if(!one||one[5])return false;
  const w=one[4]+one[8],h=one[2]+one[6];if(!(w>0&&h>0))return false;
  z=this.z=z*Math.min(wide/w,high/h,MOST);this.xs=[0,0,Math.floor(w*z)];this.ys=[0,0,Math.floor(h*z)];return true;
 }
 // Left edges of all columns and upper edges of all rows, in pixels at this size. With `least` no
 // narrower than they stand: what is built stays where it is while more rows come.
 lay(z,[wide,high],least=0){
  const {about}=this,cols=Math.min(16384,this.last[1]+SPARE[1]),rows=Math.min(1048576,this.last[0]+SPARE[0]);
  // A small picture needs no edges below it and what begins in it.
  const down1=this.crowd?Math.max(0,...about.things.map(t=>Math.max(t[1],t[5])+1)):Infinity;
  const run=(count,own,list,usual,need,open,fill,small,far=Infinity)=>{
   const at=[0,0];let i=0,x=0;
   for(let n=1;x<fill?n<=count+400:n<=count&&n<=far;n++){
    while(i<list.length&&list[i][1]<n)i++;
    const s=list[i]&&list[i][0]<=n?list[i]:null;let size=s?s[2]??usual:usual;
    if(open.has(n)&&!size)size=usual;
    // Empty ones after the last are not the file's.
    x+=size?Math.max(n>own?8:small,Math.round(Math.max(size*z,need?need(n):0))):0;at.push(x);
   }
   return at;
  };
  this.z=z;
  if(this.about.bare&&this.fits(z,wide,high))return;
  const across=new Set([...this.open].filter(k=>k<0).map(k=>-k)),down=new Set([...this.open].filter(k=>k>0));
  for(const small of LEASTS){
   if(small<least)continue;this.small=small;
   this.xs=run(cols,this.last[1],about.wide,about.width,null,across,wide,small);
   this.ys=run(rows,this.last[0],about.high,about.height,this.free?r=>this.need(r,z):null,down,high,small,down1);
   if(crowded(this.xs,wide)*crowded(this.ys,high)<=(this.crowd||CROWD))break;
  }
 }
 // `xs[c]` is the left edge of column c, `xs[c+1]` its right one.
 get columns(){return this.xs.length-2}
 get count(){return this.ys.length-2}
 at(list,x){return clamp(least(list.length,k=>list[k],x+.5)-1,1,list.length-2)}
}

// ---- words: how wide they are, and an element that looks like their cell
const fonts=(look,book)=>{const own=book.fonts[look.font];return own?'"'+own+'",'+(alike[own]?alike[own]+',':'')+'sans-serif':'sans-serif'};
// A font this computer doesn't have is replaced by one that can be wider: then its letters are made
// smaller, so that the words fit where the author saw them fit.
function sized(look,book){
 const own=DIGIT[book.fonts[look.font]];if(!own||!ruler)return 1;
 ruler.font='100px '+look.family;const by=own/(ruler.measureText('0123456789').width/1000);return Math.abs(by-1)<.02||!Number.isFinite(by)?1:clamp(by,.8,1.15);
}
// The font of a look is only sought when a cell with it is drawn: a file can name hundreds.
function lookOf(book,n){
 const l=book.looks[n]||book.looks[0];
 if(!l.family){l.family=fonts(l,book);const all=book.scales??=new Map();if(!all.has(l.font))all.set(l.font,sized(l,book));l.scale=all.get(l.font)}
 return l;
}
const px=look=>(look.size||110)/10*96/72*(look.scale||1);
const lineOf=look=>px(look)*1.24;
const measured=new WeakMap(),LONG=2000;
function measure(text,look){
 let f=measured.get(look);if(!f)measured.set(look,f=(look.italic?'italic ':'')+(look.bold?'700 ':'400 ')+px(look)+'px '+(look.family||'sans-serif'));
 if(!ruler)return text.length*px(look)*.5;
 if(ruler.font!==f)ruler.font=f;
 // Of very long words the first ones tell how wide all are.
 return text.length>LONG?ruler.measureText(text.slice(0,LONG)).width*text.length/LONG:ruler.measureText(text).width;
}
function letter(node,look,z,plain){
 const s=node.style;
 if(!plain||look.font!==plain.font)s.fontFamily=look.family;
 if(!plain||look.size!==plain.size||look.raised)s.fontSize=px(look)*z*(look.raised?.68:1)+'px';
 if(look.bold||plain?.bold)s.fontWeight=look.bold?'700':'400';
 if(look.italic||plain?.italic)s.fontStyle=look.italic?'italic':'normal';
 if(look.under||look.struck){s.textDecorationLine=[look.under&&'underline',look.struck&&'line-through'].filter(Boolean).join(' ');if(look.under===2)s.textDecorationStyle='double'}
 if(look.raised)s.verticalAlign=look.raised===1?'super':'sub';
 if(look.color!=null)s.color=colour(look.color);else if(plain?.color!=null)s.color='#000';
}
// The words in their parts, with the matches among them; of `only` the letters from one place to
// another where the rest has no room.
function write(into,cell,look,book,z,hits,put,single,only){
 const parts=typeof cell[3]==='string'?[[cell[3],cell[1]]]:cell[3];
 // Its lines are one where the cell doesn't break them.
 marked(into,parts.map(([own,n])=>[single?own.replace(/\n/g,' '):own,n!==cell[1]&&(into=>{const to=make('span');letter(to,lookOf(book,n),z,look);into.append(to);return to})]),{hits,put,only});
}
// A number without a form of its own is shown with as many places as fit.
function fitted(text,look,wide){
 const n=Number(text);if(!Number.isFinite(n)||!/[.E]/.test(text))return null;
 for(let k=Math.min(10,text.length);k>0;k--){
  const s=String(+n.toPrecision(k));if(Math.abs(n)>=1&&k<String(Math.trunc(Math.abs(n))).length)break;
  if(measure(s,look)<=wide)return s;
 }
 return null;
}

FileView.kit.cells={MOST,ROWS,COLUMNS,PAD,SPARE,CROWD,Sheet,colour,lettersOf,wordsOf,says,worded,least,news,px,measure,letter,write,fitted};
}
