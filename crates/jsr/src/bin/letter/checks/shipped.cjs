// What the window loads, read from its page and in its order: the one list for all tests. A file that is not in the page
// is in no test either, and a test says so (window.cjs).
const fs=require('node:fs'),path=require('node:path');
const p=n=>path.join(__dirname,'..',n),read=f=>fs.readFileSync(p(f),'utf8');
const named=at=>Array.from(read('index.html').matchAll(at),m=>m[1]);
const styles=named(/<link rel="stylesheet" href="\/([^"]+)">/g),scripts=named(/<script defer src="\/([^"]+)"><\/script>/g);
// Some of the scripts, in the order of the window whatever the order asked.
const some=(...want)=>{for(const f of want)if(!scripts.includes(f))throw Error(f+' is not in the window');return scripts.filter(f=>want.includes(f))};
// What the window says, in English, for whoever runs only some of its scripts: it goes before them.
const speech=['language/en.js','look/language.js'],words=speech.map(read).join('\n')+'\n';
module.exports={words,speech,p,read,styles,scripts,some};
