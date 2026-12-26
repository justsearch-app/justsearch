// The scripts of the file view in the order in which the window loads them; `more` are those of single kinds. Before
// them what they take from the look: how an element, a sign and the name of a key are made, and the words of an item.
const shipped=require('./shipped.cjs');
const cut=(f,from,to)=>{const s=shipped.read(f),a=s.indexOf(from),b=s.indexOf(to,a);if(a<0||b<0)throw Error(from+' is not in '+f);return s.slice(a,b)},base='look/base.js';
const look=shipped.words+cut(base,'const make =','let status')+cut(base,'const compact','// Several, one after another')+cut(base,'const iconPath','function announce')+cut(base,'function sign(','// A limit on trust')
 +'function explainOn(n,t){n.dataset.tip=t}\n'+shipped.read('look/commands.js')+cut('look/item.js','const LOCKED=','// Names often differ only at their end');
module.exports=(...more)=>look+shipped.some(...['kit','life','words','effort','view','part','cover','aside','attached',...more].map(n=>'view/'+n+'.js')).map(shipped.read).join('\n');
