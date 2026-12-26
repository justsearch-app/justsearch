// Prints pages.js into files/: node make.mjs [folder that holds playwright], and with `de` behind it pages.de.js
// into files/de/. Needs a Chromium, so it is run by hand after a change of the texts; the built files are part
// of the source.
import {createRequire} from 'module';
import {mkdirSync,writeFileSync,readFileSync} from 'fs';
import {createHash} from 'crypto';
import {fileURLToPath,pathToFileURL} from 'url';
import {dirname,join} from 'path';
const here=dirname(fileURLToPath(import.meta.url)),require=createRequire(import.meta.url);
const lang=process.argv[3]||'en',texts=lang==='en'?['pages.js']:['pages.js',`pages.${lang}.js`],into=lang==='en'?join(here,'files'):join(here,'files',lang);
const {PAGES,PHOTOS}=require('./'+texts.at(-1));mkdirSync(into,{recursive:true});
const {chromium}=createRequire(process.argv[2]?pathToFileURL(join(process.argv[2],'/')):import.meta.url)('playwright');
const font=(name,file,weight)=>`@font-face{font-family:${name};font-weight:${weight};src:url(data:font/${file.endsWith('otf')?'otf':'ttf'};base64,${readFileSync(join(here,'../src/bin/letter/fonts',file)).toString('base64')})}`;
const STYLE=font('Inter','Inter-Regular.otf',400)+font('Inter','Inter-Medium.otf',500)+font('Inter','Inter-SemiBold.otf',600)+font('Book','IBMPlexSerif-Medium.ttf',500)+readFileSync(join(here,'pages.css'),'utf8');
// The day a camera notes: a little-endian TIFF with DateTimeOriginal alone.
function dated(jpeg,day){
 const text=Buffer.from(day+'\0','ascii'),t=Buffer.alloc(44+text.length);
 t.write('II*\0',0,'latin1');t.writeUInt32LE(8,4);
 t.writeUInt16LE(1,8);t.writeUInt16LE(0x8769,10);t.writeUInt16LE(4,12);t.writeUInt32LE(1,14);t.writeUInt32LE(26,18);
 t.writeUInt16LE(1,26);t.writeUInt16LE(0x9003,28);t.writeUInt16LE(2,30);t.writeUInt32LE(text.length,32);t.writeUInt32LE(44,36);
 text.copy(t,44);
 const body=Buffer.concat([Buffer.from('Exif\0\0','latin1'),t]),head=Buffer.from([0xff,0xe1,0,0]);head.writeUInt16BE(body.length+2,2);
 return Buffer.concat([jpeg.subarray(0,2),head,body,jpeg.subarray(2)]);
}
const browser=await chromium.launch(process.env.CHROMIUM?{executablePath:process.env.CHROMIUM}:{});
const tab=await browser.newPage();
const show=(body,title)=>tab.setContent(`<!doctype html><html lang="${lang}"><meta charset="utf-8"><title>${title}</title><style>${STYLE}</style>${body}`);
for(const {name,size:[w,h],cls='',html} of PAGES){
 await show(`<main class="${cls}" style="width:${w}px;height:${h}px">${html}</main>`,name.replace('.pdf',''));
 await tab.evaluate(()=>document.fonts.ready);
 const over=await tab.evaluate(()=>{const m=document.querySelector('main');return m.scrollHeight-m.clientHeight});
 if(over>0)throw Error(name+' is '+over+' px too high');
 // Drawn words are pictures, not text.
 for(const g of await tab.$$('[data-drawn]')){
  const box=await g.evaluate(n=>{const b=n.ownerSVGElement.getBoundingClientRect();return {x:b.x,y:b.y,width:b.width,height:b.height}});
  await tab.setViewportSize({width:w,height:h});
  const big=await browser.newPage({deviceScaleFactor:4,viewport:{width:w,height:h}});await big.setContent(await tab.content());await big.evaluate(()=>document.fonts.ready);
  const shot=(await big.screenshot({clip:box,omitBackground:true})).toString('base64');await big.close();
  await g.evaluate((n,shot)=>{const s=n.ownerSVGElement,i=new Image;i.src='data:image/png;base64,'+shot;i.className=s.getAttribute('class');s.replaceWith(i);return i.decode()},shot);
 }
 const pdf=await tab.pdf({width:w+'px',height:h+'px',printBackground:true,pageRanges:'1'});
 // The same bytes from the same text, whenever it is printed.
 writeFileSync(join(into,name),Buffer.from(pdf.toString('latin1').replace(/\/(CreationDate|ModDate) \(D:[^)]*\)/g,m=>m.replace(/\d/g,(d,i)=>'0')),'latin1'));
}
for(const {name,day,size:[w,h],svg} of PHOTOS){
 await tab.setViewportSize({width:w,height:h});await show(`<svg style="position:fixed;inset:0" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${svg}</svg>`,name);
 writeFileSync(join(into,name),dated(await tab.screenshot({type:'jpeg',quality:82}),day));
}
await browser.close();
// What they were made of: checks/guide.cjs compares it with the texts as they are now.
const of=createHash('sha256');for(const f of [...texts,'pages.css'])of.update(readFileSync(join(here,f)));
writeFileSync(join(into,'made-of'),of.digest('hex')+'\n');
