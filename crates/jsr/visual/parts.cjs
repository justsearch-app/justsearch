// The sample page of the shared parts, made from the files of the window as they are now:
//   node crates/jsr/visual/parts.cjs <out.html>
// The page opens in any browser. Its switches are also ?dark &light &larger &calm in the address, and ?show=results or
// ?show=space or ?show=settings is the whole window with invented files. Nothing of it is in the application.
'use strict';
const fs=require('node:fs'),path=require('node:path');
const shipped=require('../src/bin/letter/checks/shipped.cjs');
const FONTS={'/text.otf':'Inter-Regular.otf','/medium.otf':'Inter-Medium.otf','/strong.otf':'Inter-SemiBold.otf','/book.ttf':'IBMPlexSerif-Regular.ttf','/title.ttf':'IBMPlexSerif-Medium.ttf'};
const font=name=>'data:font/'+path.extname(name).slice(1)+';base64,'+fs.readFileSync(shipped.p('fonts/'+name)).toString('base64');
const mine=fs.readFileSync(path.join(__dirname,'parts.js'),'utf8');
const script=text=>'<script>'+text.replace(/<\/(script)/giu,'<\\/$1')+'</script>';
// read: how a file of the window is read; its check reads one with a planted fault.
function page(read=shipped.read){
 let css=shipped.styles.map(read).join('\n');
 // Pointing and the keyboard's frame as classes too, so that every state can stand on the page at once.
 const states=css.replace(/@font-face\{[^}]*\}/gu,'').replace(/:hover/gu,'.isPointed').replace(/:focus-visible/gu,'.isFocused');
 for(const [at,name] of Object.entries(FONTS)){if(!css.includes('url('+at+')'))throw Error(at+' is not in the styles');css=css.replaceAll('url('+at+')','url('+font(name)+')')}
 const calm=read('look/values.css').match(/@media\(prefers-reduced-motion:reduce\)\{([\s\S]*?\})\}/u);if(!calm)throw Error('no rule for less movement');
 const [before,after]=mine.split('//---- after the window\n');
 return read('index.html').replace(/<link rel="stylesheet"[^>]*>\n?/gu,'').replace(/<script defer[^>]*><\/script>\n?/gu,'')
  .replace('</head>',()=>'<style>'+css+'</style><style id="states">'+states+'</style><style id="calm" media="not all">'+calm[1]+'</style></head>')
  .replace('</body>',()=>script('window.VALUES='+JSON.stringify(read('look/values.css')))+script(before)+shipped.scripts.map(f=>script(read(f))).join('\n')+script(after)+'</body>');
}
module.exports={page,mine};
if(require.main===module){
 const out=process.argv[2];if(!out){console.error('usage: node parts.cjs <out.html>');process.exit(2)}
 const html=page();fs.writeFileSync(out,html);console.log(out,Math.round(html.length/1024)+' KB');
}
