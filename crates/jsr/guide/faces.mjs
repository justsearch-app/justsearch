// What the cards of "How it works" show of their pages, taken from a window that has drawn them, so that they
// stand at their height from the first moment. After make.mjs: open JustSearch once with a new profile, wait
// until the cards are drawn, close it, then: node faces.mjs <its data folder, with spaces.json and cards.json> [de]
import {readFileSync,writeFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {join} from 'node:path';
const at=process.argv[2],de=process.argv[3]==='de',here=new URL(de?'./files/de/':'./files/',import.meta.url).pathname,read=f=>JSON.parse(readFileSync(join(at,f),'utf8'));
const cards=read('cards.json').cards,faces={};
for(const space of read('spaces.json').spaces)for(const f of space.files){
 const face=cards[f.id]?.face;if(!(de?/so-funktioniert-es[\\/]files$/:/how-it-works[\\/]files$/).test(f.folder)||!/\.pdf$/.test(f.path)||f.passage||!face)continue;
 const print=createHash('sha256').update(readFileSync(here+f.path)).digest('hex');
 if(face.print!==print)throw Error(f.path+' is of other contents: open the window anew');
 const {page,ratio,cut}=face;faces[f.path]={page,ratio,cut,print};
}
if(Object.keys(faces).length!==8)throw Error('only '+Object.keys(faces).length+' of 8 cards were drawn');
writeFileSync(here+'faces.json',JSON.stringify(faces,null,1)+'\n');
