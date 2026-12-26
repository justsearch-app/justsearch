'use strict';
// A slide as it looks, built from numbers, colours and words the native side has checked. Its
// measure is points; the page around it says how large a point is.
(()=>{
 const {make,svg}=FileView.kit;let serial=0;
 const tone=([r,g,b,a],light=0)=>{const t=light>0?255:0,by=Math.abs(light),m=v=>Math.round(v+(t-v)*by);return 'rgba('+m(r)+','+m(g)+','+m(b)+','+a/1000+')'};
 const place=(n,[x,y,w,h])=>Object.assign(n.style,{left:x+'px',top:y+'px',width:w+'px',height:h+'px'});
 // Said on the element itself: a rule of the window makes every other drawing as small as an icon.
 const sized=(n,w,h)=>{n.style.width=Math.max(w,1)+'px';n.style.height=Math.max(h,1)+'px';return n};
 const count=[2,2,6,0],letter='MLCZ';
 function drawn(d){let out='';for(let i=0;i<d.length;){const op=d[i],n=count[op];out+=letter[op]+d.slice(i+1,i+1+n).join(' ');i+=1+n}return out}

 // ---- type
 // PowerPoint gives a line of every font the same height for each point of its size.
 const HIGH=1.2;
 const SERIF=/times|cambria|georgia|garamond|palatino|book|century|serif|roman|minion|caslon|bodoni|constantia/i,FIXED=/courier|consol|mono|lucida console|menlo/i;
 // What is about as wide as a font of Office where that is not on this computer.
 const LIKE=[[/^calibri/i,'"Carlito","like sans 90",'],[/^gill sans/i,'"like sans 90",'],[/^(candara|corbel|franklin gothic)/i,'"like sans 94",'],[/^(tahoma|trebuchet|segoe ui|aptos)/i,'"like sans 97",'],[/^(century gothic|comic sans)/i,'"like sans 107",'],
  [/^verdana/i,'"DejaVu Sans",'],[/^garamond/i,'"like serif 94",'],[/^cambria$/i,'"Caladea","like serif 107",'],[/^(constantia|palatino|book antiqua)/i,'"like serif 107",'],[/^(georgia|century|bookman)/i,'"Gelasio","like serif 111",']];
 // The signs of these fonts arrive as characters of every font: theirs would be drawn too small, or not at all.
 const SIGNS=/^(symbol|wingdings|webdings|monotype sorts|zapfdingbats)/i;
 const family=font=>{const name=SIGNS.test(font)?'Arial':font;return (name?'"'+name+'",'+(LIKE.find(l=>l[0].test(name))?.[1]||''):'')+(FIXED.test(name)?'monospace':SERIF.test(name)&&!/sans|gothic/i.test(name)?'serif':'sans-serif')};

 // The computer looks for every font in every size once, and the window waits. A page that asks for
 // more than MANY gets the nearest of those it has: the most that forty real decks asked for is 17.
 const MANY=60;
 function sizes(most=MANY){
  const all=new Map();let n=0;
  return (font,size,bold=false,italic=false)=>{
   const style=(bold?'b':'')+(italic?'i':''),key=font+'|'+style,own=all.get(key);if(own?.sizes.includes(size))return [font,size];
   if(n<most){n++;if(own)own.sizes.push(size);else all.set(key,{font,style,sizes:[size]});return [font,size]}
   const some=own||[...all.values()].find(o=>o.style===style)||all.values().next().value;
   return [some.font,some.sizes.reduce((a,b)=>Math.abs(b-size)<Math.abs(a-size)?b:a)];
  };
 }
 function paragraphs(all,{scale=1,tighter=0,fonts=sizes()}={}){
  const letters=(x,font,size,bold,italic)=>{const [f,z]=fonts(font,size,bold,italic);x.fontSize=z+'px';x.fontFamily=family(f)};
  return all.map((p,i)=>{
   const n=make('p'),size=p.size*scale,font=p.runs[0]?.font||'',s=n.style;
   const line=p.line===null?1:p.line,gap=v=>v<0?-v*scale:v*size*HIGH;
   s.lineHeight=line<0?-line+'px':String(Math.max(.1,line-tighter)*HIGH);letters(s,font,size);
   s.textAlign=p.align;if(p.back)n.dir='rtl';
   s.paddingInlineStart=Math.max(0,p.left)+'px';s.textIndent=p.first+'px';
   if(i)s.paddingTop=gap(p.before)+'px';if(i<all.length-1)s.paddingBottom=gap(p.after)+'px';
   if(p.bullet){
    const b=make('i','fvSign',p.bullet.t);b.style.fontSize=fonts(font,p.bullet.size*scale)[1]+'px';if(p.bullet.color)b.style.color=tone(p.bullet.color);
    // In the margin a line hangs beside; else in the line itself.
    if(p.align==='left'&&p.first<0){b.className='fvSign out';b.style.insetInlineStart=Math.max(0,p.left+p.first)+'px';s.textIndent=0}
    else b.style.minWidth=Math.max(0,-p.first)+'px';
    n.append(b);
   }
   for(const r of p.runs){
    const t=make('span','',r.t),x=t.style,by=r.raise?.66:1;
    letters(x,r.font,r.size*scale*by,r.bold,r.italic);if(r.color)x.color=tone(r.color);
    if(r.mark)x.background=tone(r.mark);if(r.edge)x.webkitTextStroke=Math.max(.25,r.edge.width*scale)+'px '+tone(r.edge.color);
    if(r.bold)x.fontWeight='bold';if(r.italic)x.fontStyle='italic';
    const lines=(r.under?'underline ':'')+(r.struck?'line-through':'');if(lines)x.textDecoration=lines;
    if(r.caps===2)x.textTransform='uppercase';else if(r.caps)x.fontVariantCaps='small-caps';
    if(r.raise)x.verticalAlign=r.raise*size+'px';if(r.apart)x.letterSpacing=r.apart*scale+'px';
    n.append(t);
   }
   if(!p.runs.length||p.runs.at(-1).t.endsWith('\n'))n.append(make('br'));
   return n;
  });
 }
 // Paragraphs without the empty lines at the end.
 function full(all){
  const n=all.findLastIndex(p=>p.runs.some(r=>/\S/.test(r.t)));if(n<0)return all;
  const last={...all[n],runs:[...all[n].runs]};while(!/\S/.test(last.runs.at(-1).t))last.runs.pop();
  last.runs.push({...last.runs.pop()});last.runs.at(-1).t=last.runs.at(-1).t.trimEnd();return [...all.slice(0,n),last];
 }
 const ends={top:'flex-start',middle:'center',bottom:'flex-end'};
 function text({frame:f,box:[l,t,r,b],paragraphs:all},item,fonts){
  const area=make('div','fvSays'),inner=make('div'),[il,it,ir,ib]=f.inset,w=r-l,h=b-t,lying=f.turn%180;
  const [bw,bh]=lying?[h,w]:[w,h],turn=f.turn+f.tilt+(item.flip[1]?180:0);
  place(area,[l+(w-bw)/2,t+(h-bh)/2,bw,bh]);
  Object.assign(area.style,{padding:it+'px '+ir+'px '+ib+'px '+il+'px',justifyContent:ends[f.anchor]});
  if(turn%360)area.style.transform='rotate('+turn+'deg)';
  const lay=(scale,shown=all)=>inner.replaceChildren(...paragraphs(shown,{scale,tighter:f.tighter,fonts}));lay(f.scale);
  if(!f.wrap){area.className+=' long';const a=all[0]?.align;area.style.alignItems=f.middle||a==='center'?'center':a==='right'?'flex-end':'flex-start'}
  else if(f.middle)area.style.alignItems='center';
  if(f.columns>1){inner.style.columnCount=f.columns;inner.style.columnGap=f.gap+'px';inner.style.width='100%';inner.style.height='100%';inner.style.columnFill='auto'}
  area.append(inner);
  // Where this computer's fonts are wider than those it was written with, it is made to fit again.
  // Empty lines at its end may stand out below.
  if(f.fits&&f.columns<2)area.fit=function*(){
   const room=bh-it-ib;let high=inner.offsetHeight;if(high<=room*1.04)return;yield;
   const said=full(all);let s=f.scale;lay(s,said);yield;
   for(let i=0;i<8&&s>.3&&(high=inner.offsetHeight)>room*1.04;i++){yield;s*=Math.max(.8,Math.min(.97,Math.sqrt(room/high)));lay(s,said);yield}
   if(said!==all){yield;lay(s);yield}
  };
  return area;
 }
 function table(t,fonts){
  const n=make('table','fvGrid'),group=make('colgroup');n.append(group);
  for(const w of t.wide){const c=make('col');c.style.width=w+'px';group.append(c)}
  n.style.width=t.wide.reduce((a,b)=>a+b,0)+'px';
  for(const row of t.rows){
   const tr=make('tr');tr.style.height=row.high+'px';
   for(const c of row.cells){
    const td=make('td'),[l,top,r,b]=c.inset;td.colSpan=c.span[0];td.rowSpan=c.span[1];
    Object.assign(td.style,{padding:top+'px '+r+'px '+b+'px '+l+'px',verticalAlign:c.anchor});
    if(c.fill)td.style.background=tone(c.fill);
    ['Left','Top','Right','Bottom'].forEach((side,i)=>{const line=c.lines[i];if(line)td.style['border'+side]=line[0]+'px solid '+tone(line[1])});
    if(c.turn)td.style.writingMode=c.turn===90?'vertical-rl':'sideways-lr';
    td.append(...paragraphs(c.paragraphs,{fonts}));tr.append(td);
   }
   n.append(tr);
  }
  return n;
 }

 // What is not drawn stands at its place: a quiet frame, what it is, and the words it has.
 const kinds={chart:t('Chart'),diagram:t('Diagram'),picture:t('Picture'),object:t('Object')};
 function missing({kind,words},w,h){
  const n=make('div','fvMissing');n.dataset.tip=kinds[kind];if(w<44||h<18)return n;
  n.append(make('i','fvSign',kinds[kind]),...words.map(t=>make('p','',t)));
  // As small as can still be read, and then only as many lines as there is room for.
  n.fit=function*(){
   for(let s=11;s>8&&n.scrollHeight>h;s--){yield;n.style.fontSize=s+'px';yield}
   if(n.scrollHeight<=h)return;
   const kids=[...n.children],out=kids.findIndex((k,i)=>i&&k.offsetTop+k.offsetHeight>h-5);yield;if(out>0)for(const k of kids.slice(out))k.remove();
  };
  return n;
 }

 const round=([x,y],deg,[cx,cy])=>{const a=(deg||0)*Math.PI/180,c=Math.cos(a),s=Math.sin(a);return [cx+(x-cx)*c-(y-cy)*s,cy+(x-cx)*s+(y-cy)*c]};
 const around=c=>[Math.min(...c.map(p=>p[0])),Math.min(...c.map(p=>p[1])),Math.max(...c.map(p=>p[0])),Math.max(...c.map(p=>p[1]))];
 // What is left of a cut inside other cuts: of all the straight ones one rectangle, and the last few
 // of any other form. One element in the other for each cut would be painted for ages.
 const DEEP=4;
 function straight(d){
  const n=d.length;if(n!==13&&n!==16||d[n-1]!==3||d[0]||d[3]!==1||d[6]!==1||d[9]!==1)return null;
  const c=points(d);if(c.length===5&&(c[4][0]!==c[0][0]||c[4][1]!==c[0][1]))return null;
  for(let i=0;i<4;i++){const p=c[i],q=c[(i+1)%4];if(p[0]!==q[0]&&p[1]!==q[1]||p[0]===c[(i+2)%4][0]||p[1]===c[(i+2)%4][1])return null}
  return around(c);
 }
 function cuts(clips){
  const all=[];
  clips.forEach((c,i)=>{
   const {box,forms}=c.within===null?{box:null,forms:[]}:all[c.within],own=straight(c.d);
   if(!own)return void all.push({box,forms:[...forms,i].slice(-DEEP)});
   all.push({box:box?[Math.max(box[0],own[0]),Math.max(box[1],own[1]),Math.min(box[2],own[2]),Math.min(box[3],own[3])]:own,forms});
  });
  return all;
 }
 // A drawing in a frame of its own: areas, lines, words and pictures, some seen through a cut.
 function drawing({view:[x,y,w,h],parts,clips},{at,turn},pictures,ease=ALL,fonts=sizes()){
  const [left,top,wide,high]=at,onto=(u,v)=>round([left+(u-x)/w*wide,top+(v-y)/h*high],turn,[left+wide/2,top+high/2]);
  const face=sized(svg('svg',{class:'fvShape fvDrawn',viewBox:[x,y,w,h].join(' '),preserveAspectRatio:'none'}),wide,high),defs=svg('defs',{}),id='fv'+(++serial)+'c',hair=w/Math.max(wide,1)*.6;
  if(clips.length)face.append(defs);const seen=cuts(clips),made=new Set();let own=0,last=null,held=face;
  const form=(name,d)=>{if(!made.has(name)){made.add(name);const n=svg('clipPath',{id:id+name});n.append(svg('path',{d}));defs.append(n)}return 'url(#'+id+name+')'};
  // The groups a part stands in: for each cut one, the same as before where nothing changed.
  const through=k=>{
   const {box,forms}=seen[k],all=forms.map(i=>form(i,drawn(clips[i].d)));if(box)all.unshift(form('b'+k,'M'+box[0]+' '+box[1]+'H'+box[2]+'V'+box[3]+'H'+box[0]+'Z'));
   const groups=all.map(u=>svg('g',{'clip-path':u}));groups.forEach((g,i)=>{if(i)groups[i-1].append(g)});return [groups[0],groups.at(-1)];
  };
  for(const p of parts){
   if(p.clip!==null){const {box}=seen[p.clip];if(box&&(box[2]<=box[0]||box[3]<=box[1]))continue}
   let n;
   if(p.d){
    n=svg('path',{d:drawn(p.d),fill:p.fill?tone(p.fill):'none','fill-rule':p.even?'evenodd':'nonzero'});
    if(p.line){const thick=Math.max(p.line.width,hair);n.setAttribute('stroke',tone(p.line.color));n.setAttribute('stroke-width',thick);n.setAttribute('stroke-linejoin','round');if(p.line.dash&&ease.dash)n.setAttribute('stroke-dasharray',dashes[p.line.dash].map(v=>v*thick).join(' '))}
   }else if('t' in p){
    const [font,size]=fonts(p.font,p.size,p.bold,p.italic);n=svg('text',{x:p.x,y:p.y,'font-size':size,fill:tone(p.color),'text-anchor':['start','middle','end'][p.anchor]||'start'});n.append(p.t);n.style.fontFamily=family(font);
    // As long as where it was written: other fonts would run into what stands beside it.
    const stretched=p.long>0&&p.t.length>1;if(stretched){n.setAttribute('textLength',p.long);n.setAttribute('lengthAdjust','spacingAndGlyphs')}
    if(p.turn)n.setAttribute('transform','rotate('+p.turn+' '+p.x+' '+p.y+')');
    if(p.bold)n.style.fontWeight='bold';if(p.italic)n.style.fontStyle='italic';
    // A part of such a text is not where a range says it is, so its letters are asked themselves.
    const said=n;n.stands=(i,j)=>{
     const a=said.getExtentOfChar(i),b=said.getExtentOfChar(j),l=said.getExtentOfChar(0),r=said.getExtentOfChar(p.t.length-1),long=stretched?p.long/Math.max(r.x+r.width-l.x,.01):1,wide=q=>l.x+(q-l.x)*long;
     return around([[wide(a.x),a.y],[wide(b.x+b.width),a.y],[wide(a.x),a.y+a.height],[wide(b.x+b.width),b.y+b.height]].map(c=>onto(...round(c,p.turn,[p.x,p.y]))));
    };
    const lines=(p.under?'underline ':'')+(p.struck?'line-through':'');if(lines)n.style.textDecoration=lines;
   }else{
    const [l,t,pw,ph]=p.at,shown=pictures[p.picture];if(!shown)continue;
    const [cl,ct,cw,ch]=p.cut;n=laid(shown,[l-cl/cw*pw,t-ct/ch*ph,pw/cw,ph/ch],p.at);
    if(cw<1||ch<1){const name=id+'p'+(++own),c=svg('clipPath',{id:name});c.append(svg('rect',{x:l,y:t,width:pw,height:ph}));face.append(c);n.setAttribute('clip-path','url(#'+name+')')}
    if(p.over[0]||p.over[1])n.setAttribute('transform','translate('+(p.over[0]?2*l+pw:0)+' '+(p.over[1]?2*t+ph:0)+') scale('+(p.over[0]?-1:1)+' '+(p.over[1]?-1:1)+')');
   }
   // One that is mixed with what lies under it stands alone: a group would keep it from that.
   if(p.mix){if(p.clip!==null){const [outer,inner]=through(p.clip);inner.append(n);n=outer}n.style.mixBlendMode=p.mix===1?'multiply':'screen';face.append(n);last=null;held=face;continue}
   if(p.clip!==last){last=p.clip;if(last===null)held=face;else{const [outer,inner]=through(last);face.append(outer);held=inner}}
   held.append(n);
  }
  return face;
 }
 // A picture of it that cannot be painted and takes a good part of it.
 const holed=(d,pictures)=>d.parts.some(p=>'picture' in p&&!pictures[p.picture]&&p.at[2]*p.at[3]>d.view[2]*d.view[3]/4);

 // ---- a picture that a page shows more than once
 // Every place that names a picture loads it anew: the window's own process then holds its whole
 // address for each, and the page stands still. So what a page repeats beyond AGAIN places or SPARE
 // letters of addresses it paints from one pattern, set in its corner; each place says only which
 // part it shows, and how large. That is a little less smooth: a logo here and there stays as it was.
 const AGAIN=30,SPARE=8e6;let lent=null;
 const lender=()=>({held:new Map(),defs:svg('defs',{}),again:0,spare:SPARE});
 // The patterns stand in `host`. With `own`, a lender that lives longer than one page, whoever
 // keeps it puts its `defs` where all its pages find them.
 function lending(host,work,own=null){
  const before=lent;lent=own||lender();
  try{const made=work();if(!own&&lent.defs.childNodes.length){const holder=sized(svg('svg',{class:'fvShape'}),0,0);holder.append(lent.defs);host.prepend(holder)}return made}finally{lent=before}
 }
 // The pattern of a picture that was here before; null while it may be loaded once more.
 function pattern(url){
  if(!lent)return null;if(!lent.held.has(url)){lent.held.set(url,'');return null}
  let id=lent.held.get(url);if(!id){
   if(++lent.again<=AGAIN&&(lent.spare-=url.length)>=0)return null;
   lent.held.set(url,id='fv'+(++serial));const p=svg('pattern',{id,patternUnits:'userSpaceOnUse',width:1,height:1});
   p.append(svg('image',{href:url,width:1,height:1,preserveAspectRatio:'none'}));lent.defs.append(p);
  }
  return id;
 }
 // Ground for what is filled with it: `part` of the picture, in shares, lies on `at`, again and again.
 // The part is said as a view: a place at which the pattern begins is not kept by the engine.
 function repeated(id,[x,y,w,h],part=[0,0,1,1]){
  const own='fv'+(++serial);return [svg('pattern',{id:own,href:'#'+id,width:1,height:1,viewBox:part.join(' '),preserveAspectRatio:'none',patternTransform:'matrix('+[w,0,0,h,x,y].join(' ')+')'}),'url(#'+own+')'];
 }
 // One picture lying on `at`, of which the box `seen` is looked at.
 function laid(p,[x,y,w,h],[sx,sy,sw,sh]){
  const id=pattern(p.url);if(!id||!(w>0&&h>0))return svg('image',{href:p.url,x,y,width:w,height:h,preserveAspectRatio:'none'});
  // Only what the picture covers: beyond it a pattern would begin again.
  const l=Math.max(sx,x),t=Math.max(sy,y),r=Math.min(sx+sw,x+w),b=Math.min(sy+sh,y+h),g=svg('g',{});if(r<=l||b<=t)return g;
  const [own,fill]=repeated(id,[l,t,r-l,b-t],[(l-x)/w,(t-y)/h,(r-l)/w,(b-t)/h]);g.append(own,svg('rect',{x:l,y:t,width:r-l,height:b-t,fill}));return g;
 }

 // ---- lines with something at their ends
 function tip([kind,wide,long],line,[x,y],[fx,fy]){
  const w=Math.max(line.width,2)*wide,l=Math.max(line.width,2)*long,a=Math.atan2(y-fy,x-fx),c=Math.cos(a),s=Math.sin(a);
  const at=(u,v)=>(x+u*c-v*s).toFixed(2)+' '+(y+u*s+v*c).toFixed(2),color=tone(line.color);
  if(kind===5)return svg('ellipse',{cx:x,cy:y,rx:l/2,ry:w/2,fill:color,transform:'rotate('+a*180/Math.PI+' '+x+' '+y+')'});
  if(kind===3)return svg('path',{d:'M'+at(-l,-w/2)+'L'+at(0,0)+'L'+at(-l,w/2),fill:'none',stroke:color,'stroke-width':line.width});
  return svg('path',{d:kind===4?'M'+at(-l/2,0)+'L'+at(0,-w/2)+'L'+at(l/2,0)+'L'+at(0,w/2)+'Z':'M'+at(0,0)+'L'+at(-l,-w/2)+(kind===2?'L'+at(-l*.6,0):'')+'L'+at(-l,w/2)+'Z',fill:color});
 }
 // The points of an outline one after the other, to know where it comes from and goes to.
 function points(d){const all=[];for(let i=0;i<d.length;){const n=count[d[i]];for(let k=1;k<=n;k+=2)all.push([d[i+k],d[i+k+1]]);i+=1+n}return all}
 const dashes=[null,[1,1],[3,1],[6,2],[4,1.5,1,1.5]];

 function outline(item,pictures,ease=ALL){
  const [,,w,h]=item.at,face=sized(svg('svg',{class:'fvShape'}),w,h),defs=svg('defs',{});let paint='none';
  const fill=item.fill,id='fv'+(++serial),flip=item.flip;
  const all=svg('g',flip[0]||flip[1]?{transform:'translate('+(flip[0]?w:0)+' '+(flip[1]?h:0)+') scale('+(flip[0]?-1:1)+' '+(flip[1]?-1:1)+')'}:{});
  if(fill?.color)paint=null;
  else if(fill?.blend){
   const a=fill.angle*Math.PI/180,x=Math.cos(a)/2,y=Math.sin(a)/2,far=fill.round;
   const blend=fill.round?svg('radialGradient',{id,gradientUnits:'userSpaceOnUse',cx:far[0]*w,cy:far[1]*h,r:Math.hypot(Math.max(Math.abs(far[0]),Math.abs(1-far[0]))*w,Math.max(Math.abs(far[1]),Math.abs(1-far[1]))*h)}):svg('linearGradient',{id,x1:.5-x,y1:.5-y,x2:.5+x,y2:.5+y});
   for(const [at,c] of fill.blend)blend.append(svg('stop',{offset:at+'%','stop-color':tone(c)}));
   defs.append(blend);paint='url(#'+id+')';
  }else if(fill&&'picture' in fill&&pictures[fill.picture]){
   const [l,t,r,b]=fill.cut,sw=1-l-r,sh=1-t-b,p=pictures[fill.picture];let image;
   if(fill.tile){
    const had=pattern(p.url);let tile=null,fill='url(#'+id+'t)';if(had)[tile,fill]=repeated(had,[0,0,p.wide*.75,p.high*.75]);
    else{tile=svg('pattern',{id:id+'t',patternUnits:'userSpaceOnUse',width:p.wide*.75,height:p.high*.75});tile.append(svg('image',{href:p.url,width:p.wide*.75,height:p.high*.75,preserveAspectRatio:'none'}))}
    defs.append(tile);image=svg('rect',{width:w,height:h,fill});
   }else image=laid(p,[-l/sw*w,-t/sh*h,w/sw,h/sh],[0,0,w,h]);
   // A pattern ends where the shape does: a plain box needs no other cut.
   const plain=fill.clear>=1000&&!item.under&&image.localName==='g'&&item.paths.length===1&&item.paths[0].fill&&item.paths[0].d.join()===[0,0,0,1,w,0,1,w,h,1,0,h,3].join();
   const cut=plain?null:svg('clipPath',{id});if(!cut)all.append(image);else{for(const x of item.paths)if(x.fill)cut.append(svg('path',{d:drawn(x.d)}));
   defs.append(cut);if(item.under?.color)for(const x of item.paths)if(x.fill)all.append(svg('path',{d:drawn(x.d),fill:tone(item.under.color)}));
   const held=svg('g',{'clip-path':'url(#'+id+')'});if(fill.clear<1000)held.setAttribute('opacity',fill.clear/1000);held.append(image);all.append(held)}
  }
  const line=item.line;
  for(const x of item.paths){
   const set={d:drawn(x.d),fill:!x.fill?'none':paint===null?tone(fill.color,x.light):paint,'fill-rule':'nonzero'};
   if(line&&x.line){
    Object.assign(set,{stroke:tone(line.color),'stroke-width':line.width||.5,'stroke-linejoin':'round'});
    if(line.dash&&ease.dash)set['stroke-dasharray']=dashes[line.dash].map(v=>v*Math.max(line.width,.75)).join(' ');
    if(line.round)set['stroke-linecap']='round';
   }
   all.append(svg('path',set));
   if(line&&x.line&&!x.fill){
    const at=points(x.d);if(at.length<2)continue;
    const away=(list,from)=>list.find(q=>Math.hypot(q[0]-from[0],q[1]-from[1])>.01)||[from[0]-1,from[1]];
    if(line.head[0])all.append(tip(line.head,line,at[0],away(at,at[0])));
    if(line.tail[0]){const last=at.at(-1);all.append(tip(line.tail,line,last,away([...at].reverse(),last)))}
   }
  }
  if(defs.childNodes.length)face.append(defs);face.append(all);return face;
 }
 const shade=s=>s.x+'px '+s.y+'px '+s.blur+'px '+tone(s.color);
 // The shadow a shape or a picture casts, and what was done to the colours of the picture.
 function cast(item,n,ease){
  const all=[],[bright,contrast,grey]=ease.tone&&item.tone||[0,0,false];
  if(grey)all.push('grayscale(1)');
  if(bright||contrast){
   const by=contrast>0?1/Math.max(.02,1-contrast):1+contrast,id='fv'+(++serial),level=bright+.5-.5*by,f=svg('filter',{id,'color-interpolation-filters':'sRGB'}),t=svg('feComponentTransfer',{});
   for(const c of ['R','G','B'])t.append(svg('feFunc'+c,{type:'linear',slope:by,intercept:level}));
   const holder=svg('svg',{class:'fvShape'});f.append(t);holder.append(f);all.push('url(#'+id+')');n.tone=holder;
  }
  if(item.shadow&&ease.shadow)all.push('drop-shadow('+shade(item.shadow)+')');
  // At its own size again: a shadow around something sixteen times as large is not painted at all.
  if(all.length&&n.children.length){const own=make('div','fvOwn');own.append(...n.children);own.style.filter=all.join(' ');n.append(own)}
  if(n.tone)n.append(n.tone);
 }
 function ground(el,g,pictures,[w,h]){
  if(!g)return;
  if(g.color)el.style.background=tone(g.color);
  else el.append(outline({at:[0,0,w,h],flip:[false,false],fill:g,line:null,paths:[{d:[0,0,0,1,w,0,1,w,h,1,0,h,3],fill:true,light:0,line:false}]},pictures));
 }

 // ---- the words where they stand, for the marks and the search in the file
 // Each is measured when it is asked for: most slides hold no match.
 // One for all of them: each that lives is looked at by the engine whenever anything in the window changes.
 let range=null;
 function words(root,scale,aside){
  const all=[],walk=document.createTreeWalker(root,NodeFilter.SHOW_TEXT|NodeFilter.SHOW_ELEMENT,{acceptNode:n=>n.classList?.contains('fvSign')||n.dataset?.mute||n.localName==='button'?NodeFilter.FILTER_REJECT:NodeFilter.FILTER_ACCEPT});
  const base=()=>root.closest('.fvBuilt').getBoundingClientRect();let before='',n;
  const box=(r,o)=>[(r.left-o.left)/scale(),(r.top-o.top)/scale(),(r.right-o.left)/scale(),(r.bottom-o.top)/scale()];
  while((n=walk.nextNode())){
   if(n.nodeType===1){if(['P','BR','TD','text'].includes(n.nodeName))before='\n';continue}
   const text=n.data,stands=n.parentElement.stands;let done=0;
   for(const m of text.matchAll(/\S+/gu)){
    const gap=text.slice(done,m.index);if(gap&&before!=='\n')before=gap.includes('\n')?'\n':' ';else if(gap.includes('\n'))before='\n';
    const node=n,at=m.index,part=(a,b)=>{range??=document.createRange();range.setStart(node,at+a);range.setEnd(node,at+b);return range.getBoundingClientRect()};
    all.push({text:m[0],before,seen:true,aside,
     get rect(){return stands?stands(at,at+m[0].length-1):box(part(0,m[0].length),base())},edges:[],
     // Where some of its letters stand: one place for each line they are on.
     places(i,j){
      const c=[...m[0]],a=c.slice(0,i).join('').length;if(stands)return [stands(at+a,at+a+c.slice(i,j+1).join('').length-1)];part(a,a+c.slice(i,j+1).join('').length);const o=base();
      return [...range.getClientRects()].filter(r=>r.width>.2).map(r=>box(r,o));
     },
     // The same letters for the page to colour; a drawing keeps its own.
     letters:stands?null:(i,j)=>{const c=[...m[0]],a=at+c.slice(0,i).join('').length,r=document.createRange();r.setStart(node,a);r.setEnd(node,a+c.slice(i,j+1).join('').length);return r}});
    before='';done=m.index+m[0].length;
   }
   if(done<text.length){const gap=text.slice(done);if(before!=='\n')before=gap.includes('\n')?'\n':' '}
  }
  return all;
 }

 // What was written about a slide and is not on it: behind a small button, or opened by a match.
 // What stands beside it, or is hidden on it, asks for no button: only a match opens it.
 function aside(notes,far,changed){
  const box=make('div','fvAside'),b=make('button','',t('Notes')),panel=make('div','fvNotes');b.type='button';b.setAttribute('aria-expanded','false');panel.setAttribute('aria-hidden','true');
  if(!notes.length)b.style.display='none';for(const line of [...notes,...far])panel.append(make('p','',line));
  const open=on=>{if(on)b.style.display='';box.classList.toggle('open',on);b.setAttribute('aria-expanded',on);panel.setAttribute('aria-hidden',!on);changed()};
  b.onclick=ev=>{ev.stopPropagation();open(!box.classList.contains('open'))};panel.onscroll=()=>changed();
  box.append(b,panel);return {box,panel,open,isOpen:()=>box.classList.contains('open')};
 }

 // Shapes, pictures and tables where they stand; what has to be measured to fit goes to `fits`.
 function items(all,pictures,fits,ease=ALL,fonts=sizes()){
  return all.map(item=>{
   const n=make('div','fvThing'),before=fits.length;place(n,item.at);if(item.turn)n.style.transform='rotate('+item.turn+'deg)';
   if(item.paths.length)n.append(outline(item,pictures,ease));
   if(item.drawing)n.append(drawing(item.drawing,item,pictures,ease,fonts));
   cast(item,n,ease);
   if(item.text){const t=text(item.text,item,fonts);if(t.fit)fits.push(t.fit);if(item.shadow&&ease.shadow&&!n.childNodes.length)t.style.textShadow=shade(item.shadow);n.append(t)}
   if(item.table)n.append(table(item.table,fonts));
   const gone=item.missing||(item.drawing&&holed(item.drawing,pictures)||item.fill&&'picture' in item.fill&&!pictures[item.fill.picture]?{kind:'picture',words:[]}:null);
   if(gone){const m=missing(gone,item.at[2],item.at[3]);if(m.fit)fits.push(m.fit);n.append(m)}
   n.fits=fits.slice(before);return n;
  });
 }

 // Text is made to fit in rounds: all of it is measured, then all of it changed, so that the page is
 // laid out once a round and not once for every frame. A small picture does some at a time, each round
 // a step of its own; where a page takes too long the rest stays as large as the file says.
 const FITS=250,SOME=24;
 const fitting=fits=>{
  const rounds=function*(most){while(fits.length){let some=fits.splice(0,most).map(f=>f());while((some=some.filter(g=>!g.next().done)).length)yield}};
  return {fitting:()=>rounds(SOME),fit(){const until=performance.now()+FITS;for(const _ of rounds(Infinity))if(performance.now()>until)break}};
 };

 // ---- what a page costs to paint
 // Once a page is being painted nothing can stop it, and the whole window waits. So it is weighed
 // before, in about thousandths of a second without a graphics card. Over their limit the soft
 // shadows are left out, or the changed colours, or the dashes; over COST the page is not drawn.
 // Counted here and not where the file is read: that side has taken a stranger's file apart.
 const COST=600,MOST={shadow:60,tone:60,dash:30},ALL={shadow:true,tone:true,dash:true},NONE={shadow:false,tone:false,dash:false};
 const PAINT=.08,CLEAR=.12,BLEND=1.5,PICTURE=2.2,MIXED=3.5,SOFT=10,TONED=6;
 // How far an outline reaches, how long it is, and what its edges cost: every line of the page it
 // crosses, and more where many steps lie on the same lines. Drawn with a pen each step is a shape
 // of its own, as high as the pen is wide, with round ends.
 function extent(d,[pw,ph],sx=1,sy=1,pen=0){
  let l=Infinity,t=Infinity,r=-Infinity,b=-Infinity,up=0,high=0,thick=0,long=0,x=0,y=0,n=0;
  for(let i=0;i<d.length;){
   const op=d[i],k=count[op];
   for(let j=1;j<=k;j+=2){const u=d[i+j]*sx,v=d[i+j+1]*sy;if(op){const dy=Math.abs(v-y),as=op===2?2.5:1;long+=Math.hypot(u-x,v-y);up+=dy;high+=Math.min(dy/ph,1)*as;thick+=Math.min((dy+pen)/ph,1)*as;n++}x=u;y=v;if(u<l)l=u;if(u>r)r=u;if(v<t)t=v;if(v>b)b=v}
   i+=1+k;
  }
  const over=pen=>n*Math.min(n,(up+n*pen)/Math.max(b-t+pen,.01)),base=.01+n*.002;
  return {box:n?[l,t,r,b]:[0,0,0,0],long,edges:n?base+high*.006+high*high*5e-6+over(0)*7e-7:.01,
   drawn:n?base+thick*.04+thick*thick*8.8e-6+over(pen)*2e-6*(1+.6*Math.sqrt(pen/ph*540)):.01};
 }
 const wider=([l,t,r,b],x,y=x)=>[l-x,t-y,r+x,b+y];
 // The share of the page that a part of a thing takes; with `soft` a blur as far around it.
 function share(box,{at:[x,y,w,h],turn},[pw,ph],soft=0){
  let [l,t,r,b]=box;if(turn%360)[l,t,r,b]=around([[l,t],[r,t],[r,b],[l,b]].map(p=>round(p,turn,[w/2,h/2])));
  const wide=Math.min(x+r,pw)-Math.max(x+l,0)+2*soft,high=Math.min(y+b,ph)-Math.max(y+t,0)+2*soft;return wide>0&&high>0?wide*high/(pw*ph):0;
 }
 const solid=c=>c[3]<1000?CLEAR:PAINT;
 const filled=f=>!f?0:f.color?solid(f.color):f.blend?BLEND:PICTURE;
 function written(all,area){
  let cost=0,runs=0;
  for(const p of all){cost+=.03;for(const r of p.runs){runs++;cost+=.02+r.t.length*(.0003+.1*Math.min(1,r.size*r.size/area))*(r.edge?2:1)}}
  return {cost,runs};
 }
 function weigh(item,page){
  const [,,w,h]=item.at,own=[0,0,w,h],area=page[0]*page[1],c={rest:.03,shadow:0,tone:0,dash:0},line=item.line;let reach=own;
  const stroke=(e,width,dash,color,box)=>{c.rest+=e.drawn+solid(color)*share(wider(box,width/2),item,page);if(dash)c.dash+=e.long/(dashes[dash].reduce((a,b)=>a+b)*width)*.0005};
  for(const x of item.paths){
   const e=extent(x.d,page,1,1,Math.max(line?.width||0,.75));reach=around([reach.slice(0,2),reach.slice(2),e.box.slice(0,2),e.box.slice(2)]);
   if(x.fill&&item.fill)c.rest+=e.edges+filled(item.fill)*share(e.box,item,page)+(item.under?.color?PAINT:0);
   if(x.line&&line){stroke(e,Math.max(line.width,.75),line.dash,line.color,e.box);if(!x.fill)for(const t of [line.head,line.tail])if(t[0])c.rest+=.05}
  }
  if(item.drawing){
   const {view:[vx,vy,vw,vh],parts,clips}=item.drawing,sx=w/vw,sy=h/vh,cut=cuts(clips);let last=null;
   const inside=([l,t,r,b])=>[Math.max(l-vx*sx,0),Math.max(t-vy*sy,0),Math.min(r-vx*sx,w),Math.min(b-vy*sy,h)],on=box=>{const b=inside(box);return b[0]<b[2]&&b[1]<b[3]?share(b,item,page):0};
   const price=clips.map(q=>null);
   for(const p of parts){
    if(p.clip!==null&&(p.clip!==last||p.mix)){const {box,forms}=cut[p.clip];c.rest+=(box?.02:0)+forms.reduce((a,i)=>a+(price[i]??=.02+extent(clips[i].d,page,sx,sy).edges),0)}
    last=p.mix?null:p.clip;
    if(p.d){
     const wide=p.line?Math.max(p.line.width*sx,.6):0,e=extent(p.d,page,sx,sy,wide);if(p.fill)c.rest+=e.edges+solid(p.fill)*on(e.box);
     if(p.line){stroke(e,wide,p.line.dash,p.line.color,[0,0,0,0]);c.rest+=solid(p.line.color)*on(wider(e.box,wide/2))}
    }else if('t' in p)c.rest+=.03+p.t.length*(.0005+.1*Math.min(1,p.size*sx*p.size*sy/area));
    else{const [l,t,pw,ph]=p.at;c.rest+=.05+(p.mix?MIXED:PICTURE)*on([l*sx,t*sy,(l+pw)*sx,(t+ph)*sy])}
   }
  }
  // A blur reaches three times as far as its number says, and costs as much beside the page.
  const s=item.shadow,by=(line?.width||0)/2,soft=s?share(wider(reach,by+Math.abs(s.x),by+Math.abs(s.y)),item,page,3*s.blur):0;
  if(item.text){const t=written(item.text.paragraphs,area);c.rest+=t.cost;if(s&&!item.paths.length&&!item.drawing)c.shadow+=t.runs*(.1+(s.blur/60)**2)+SOFT/2*soft}
  if(s&&(item.paths.length||item.drawing))c.shadow+=.5+SOFT*soft;
  if(item.tone)c.tone+=.5+TONED*share(own,item,page);
  if(item.table)for(const r of item.table.rows)for(const q of r.cells)c.rest+=.035+written(q.paragraphs,area).cost;
  if(item.missing)c.rest+=.1+item.missing.words.length*.02;
  return c;
 }
 // All things of a page together. `ease` says what of them is drawn, or null when it is too much,
 // and `less` that something of it is left out.
 function weighed(all,page,ground=null){
  const c={rest:ground?filled(ground):0,shadow:0,tone:0,dash:0};
  for(const i of all){const o=weigh(i,page);for(const k in c)c[k]+=o[k]}
  const ease={shadow:c.shadow<=MOST.shadow,tone:c.tone<=MOST.tone,dash:c.dash<=MOST.dash};
  c.all=c.rest+(ease.shadow?c.shadow:0)+(ease.tone?c.tone:0)+(ease.dash?c.dash:0);
  const own=c.all<=COST?ease:c.rest<=COST?NONE:null;return {...c,ease:own,less:!!own&&Object.keys(own).some(k=>c[k]>0&&!own[k])};
 }
 // For somebody who puts several on one page: as it would be drawn, and without its effects.
 const cost=slide=>{const c=weighed(slide.items,slide.size,slide.ground);return {all:c.ease===NONE?c.rest:c.all,bare:c.rest}};

 // Where a label covers no words: at the top, else on the other side, else at the foot.
 const corner=({items,size:[w,h]})=>{const free=(x,y)=>!items.some(i=>(i.text||i.table||i.drawing)&&i.at[0]<x+90&&i.at[0]+i.at[2]>x&&i.at[1]<y+26&&i.at[1]+i.at[3]>y);return free(0,0)?'':free(w-90,0)?' right':free(0,h-26)?' low':''};
 // The slide itself: `pictures` by number, each with its address and size.
 function slide(data,pictures,changed=()=>{},ease=ALL,own=null,less=false){
  const el=make('div','fvBuilt'),fits=[],scale=()=>el.getBoundingClientRect().width/data.size[0]||1;el.style.width=data.size[0]+'px';el.style.height=data.size[1]+'px';
  const face=make('div','fvFace');
  // What stands beside the slide, or in a shape that is switched off, is found and not seen: a match in it opens its words.
  const off=i=>!i.turn&&(i.at[0]>=data.size[0]||i.at[1]>=data.size[1]||i.at[0]+i.at[2]<=0||i.at[1]+i.at[3]<=0),far=[...said(data.items.filter(off)).map(words=>t('Beside the slide: {words}',{words})),...(data.unseen||[]).map(words=>t('Hidden on the slide: {words}',{words}))];
  const things=lending(el,()=>{ground(face,data.ground,pictures,data.size);const all=items(data.items.filter(i=>!off(i)),pictures,fits,ease);face.append(...all);return all},own);
  el.append(face);if(data.hidden)el.append(make('span','fvUnseen'+corner(data),t('Hidden slide')));if(data.cut||less||data.ground&&'picture' in data.ground&&!pictures[data.ground.picture])el.append(make('span','fvUnseen low',t('Not everything on this slide is shown')));
  const notes=data.notes.length||far.length?aside(data.notes,far,changed):null;if(notes)el.append(notes.box);
  const last=data.items.at(-1),photo=last?.fill&&'picture' in last.fill&&!last.turn?{at:last.at,image:pictures[last.fill.picture]?.image}:null;
  return {element:el,notes,things,photo,size:data.size,...fitting(fits),words:()=>[...words(face,scale,false),...notes?words(notes.panel,scale,true):[]]};
 }
 // From what the native side sent, once all its pictures can be painted; null when it is too much.
 function built(data,changed,run=f=>f(),bare=false,own=null){
  const {ease,less,all:price}=weighed(data.slide.items,data.slide.size,data.slide.ground);if(!ease)return Promise.resolve(null);
  const pictures={},all=[];
  for(const [n,p] of Object.entries(data.pictures||{})){
   // One that lies on many pages is loaded once for all that share a lender.
   if(own&&p.shown)pictures[n]=p.shown;
   else{const image=new Image();pictures[n]={url:'data:image/png;base64,'+p.png,wide:p.wide,high:p.high,image};image.src=pictures[n].url;if(own)p.shown=pictures[n]}
   const {image}=pictures[n];if(image.decode)all.push(image.decode().catch(()=>{}));
  }
  return Promise.all(all).then(()=>run(()=>Object.assign(slide(data.slide,pictures,changed,bare?NONE:ease,own,less),{price})));
 }
 // Its words alone, where it can't be drawn.
 const LETTERS=60000;
 function said(items,notes=[]){
  const out=[],say=all=>{for(const p of all)out.push(p.runs.map(r=>r.t).join(''))};
  for(const i of items){
   if(i.text)say(i.text.paragraphs);if(i.table)for(const r of i.table.rows)out.push(r.cells.map(c=>c.paragraphs.map(p=>p.runs.map(r=>r.t).join('')).join(' ')).join('\t'));
   if(i.missing)out.push(...i.missing.words);if(i.drawing)for(const p of i.drawing.parts)if('t' in p)out.push(p.t);
  }
  return [...out,...notes].filter(t=>/\S/.test(t));
 }
 const saidIn=root=>['p','text'].flatMap(q=>[...root.querySelectorAll(q)]).filter(n=>!n.closest('.fvAside')).map(n=>n.textContent).filter(t=>/\S/.test(t));
 function spoken(lines,[w,h],changed=()=>{},name='slide'){
  const el=make('div','fvBuilt'),panel=make('div','fvFace fvSpoken'),note=make('p','fvSign',(name==='page'?t('This page can’t be shown as it looks.'):t('This slide can’t be shown as it looks.'))+(lines.length?' '+t('These are its words.'):''));el.style.width=w+'px';el.style.height=h+'px';
  panel.append(note);let left=LETTERS;for(const t of lines){if((left-=t.length+20)<0)break;panel.append(make('p','',t))}
  panel.onscroll=()=>changed();el.append(panel);const scale=()=>el.getBoundingClientRect().width/w||1;
  return {element:el,notes:{panel,open(){},isOpen:()=>true},things:[],wants:new Map(),size:[w,h],spoken:true,...fitting([]),words:()=>words(panel,scale,true)};
 }
 Object.assign(FileView.kit,{fitting,lender,lending,sizes,slide,built,cost,COST,NONE,weighed,said,saidIn,spoken,items,words,tone,family});
})();
