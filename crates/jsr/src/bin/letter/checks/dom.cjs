// The little of a page the right side needs, so its behaviour can be checked without a window.
class Node {
 constructor(name,text){Object.assign(this,{name,kids:[],up:null,attrs:{},on:{},dataset:{},style:{setProperty(k,v){this[k]=v},removeProperty(k){delete this[k]}},hidden:false,className:'',value:'',scrollLeft:0,clientWidth:900,clientHeight:700,own:text??''});
  const words=()=>this.className.split(/\s+/u).filter(Boolean),put=v=>{this.className=[...new Set(v)].join(' ')};
  this.classList={contains:c=>words().includes(c),add:(...c)=>put([...words(),...c]),remove:(...c)=>put(words().filter(w=>!c.includes(w))),
   toggle:(c,on=!words().includes(c))=>{put(on?[...words(),c]:words().filter(w=>w!==c));return on}}}
 get children(){return this.kids}
 get childNodes(){return this.kids.length||!this.own?this.kids:[new Node('#text',this.own)]}
 get isConnected(){let n=this;while(n.up)n=n.up;return n.root===true}
 get textContent(){return this.own+this.kids.map(k=>k.textContent).join('')}
 set textContent(v){for(const k of [...this.kids])k.remove();this.kids=[];this.own=String(v)}
 append(...v){for(let k of v){if(!(k instanceof Node))k=new Node('#text',String(k));k.remove();k.up=this;this.kids.push(k)}}
 remove(){const d=Node.document;if(d&&d.activeElement!==d.body&&this.contains(d.activeElement))d.activeElement=d.body;if(this.up){this.up.kids=this.up.kids.filter(k=>k!==this);this.up=null}}
 prepend(...v){for(const k of v.reverse()){k.remove();k.up=this;this.kids.unshift(k)}}
 replaceWith(n){const up=this.up,i=up.kids.indexOf(this);this.remove();n.remove();n.up=up;up.kids.splice(i,0,n)}
 replaceChildren(...v){this.textContent='';this.append(...v)}
 contains(n){for(;n;n=n.up)if(n===this)return true;return false}
 setAttribute(k,v){this.attrs[k]=String(v);if(k==='class')this.className=String(v)} getAttribute(k){return this.attrs[k]??null} removeAttribute(k){delete this.attrs[k]}
 addEventListener(k,f){(this.on[k]??=[]).push(f)}
 fire(k,e={}){const it={target:this,preventDefault(){this.defaultPrevented=true},stopPropagation(){},stopImmediatePropagation(){},...e};for(const f of this.on[k]||[])f(it)}
 click(){const e={currentTarget:this,target:this,preventDefault(){},stopPropagation(){}};this.onclick?.(e);this.fire('click',e)}
 all(){return this.kids.flatMap(k=>[k,...k.all()])}
 cloneNode(){const n=new Node(this.name,this.own);n.className=this.className;Object.assign(n.attrs,this.attrs);Object.assign(n.dataset,this.dataset);n.append(...this.kids.map(k=>k.cloneNode()));return n}
 matches(q){if(q==='*')return true;if(q==='[inert]')return this.inert===true;const act=q.match(/^\[data-act="(.*)"\]$/u);return act?this.dataset.act===act[1]:q[0]==='.'?this.classList.contains(q.slice(1)):this.name===q}
 querySelectorAll(q){return this.all().filter(n=>n.matches(q))} querySelector(q){return this.querySelectorAll(q)[0]||null}
 closest(q){for(let n=this;n;n=n.up)if(q.split(',').some(s=>n.matches(s)))return n;return null}
 focus(){Node.document.activeElement=this} select(){} setPointerCapture(){} scrollIntoView(){}
 getBoundingClientRect(){return {left:0,top:0,right:900,bottom:700,width:900,height:700}}
}
function page(ids){
 const root=new Node('body');root.root=true;
 const els=Object.fromEntries(ids.map(id=>[id,new Node('div')]));root.append(...Object.values(els));
 const document={activeElement:root,body:root,documentElement:new Node('html'),on:{},getElementById:id=>els[id]||null,createElement:name=>new Node(name),createElementNS:(_,name)=>new Node(name),querySelector:()=>null,querySelectorAll:()=>[],
  addEventListener(k,f){(this.on[k]??=[]).push(f)},removeEventListener(){}};
 Node.document=document;return {root,els,document};
}
module.exports={Node,page};
