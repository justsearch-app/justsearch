// What a script says without asking for its language: each text a person could read that is not given to t(, many( or
// told(, and each call of these that reaches a value of the same name instead. Reads the scripts as Node's own parser
// does, so it runs by itself: node --expose-internals texts.cjs, with {file: code} on its input. Owner: shared.
'use strict';
// Taken along with the tests of this folder it has nothing to say.
if(!process.execArgv.includes('--expose-internals'))return;
const {parse}=require('internal/deps/acorn/acorn/dist/acorn'),{fullAncestor}=require('internal/deps/acorn/acorn-walk/dist/walk');
const SPEAKS=new Set(['t','many','told','num','listed']);
// Several words, or one that begins as a sentence or a name does. A class, a style, a key or a path is none.
const words=s=>/(?:^|[^\w.#:-])[A-Z][a-z]+(?:[ ,.…!?:’]|$)/u.test(s)||/[a-z]{2,} [a-z]{2,} [a-z]{2,}/u.test(s)||/[’…]/u.test(s)&&/[a-z]{2}/iu.test(s);
const names=p=>!p?[]:p.type==='Identifier'?[p.name]:p.type==='ObjectPattern'?p.properties.flatMap(x=>names(x.value||x.argument)):p.type==='ArrayPattern'?p.elements.flatMap(names):p.type==='AssignmentPattern'?names(p.left):p.type==='RestElement'?names(p.argument):[];
const declared=d=>d?.type==='VariableDeclaration'?d.declarations.flatMap(x=>names(x.id)):d?.type==='FunctionDeclaration'?[d.id.name]:[];
const here=a=>/Function/u.test(a.type)?a.params.flatMap(names):a.type==='BlockStatement'?a.body.flatMap(declared):/^For/u.test(a.type)?declared(a.init||a.left):[];
const out=[];
for(const [file,code] of Object.entries(JSON.parse(require('fs').readFileSync(0,'utf8'))))fullAncestor(parse(code,{ecmaVersion:'latest',locations:true}),(n,_,all)=>{
 const up=all.slice(0,-1).reverse(),by=up[0],at=file+':'+n.loc.start.line;
 if(n.type==='CallExpression'&&['t','many'].includes(n.callee.name)&&typeof n.arguments[0]?.value==='string'&&up.some(a=>here(a).includes(n.callee.name)))out.push(at+': '+n.callee.name+'( is another one here');
 const s=n.type==='Literal'&&typeof n.value==='string'?n.value:n.type==='TemplateLiteral'?n.quasis.map(q=>q.value.cooked).join('{}'):null;
 if(s===null||!words(s))return;
 if(up.some(a=>a.type==='CallExpression'&&SPEAKS.has(a.callee.name)))return;
 // Compared with, or the name of a place in a table: nobody sees it.
 if(by.type==='BinaryExpression'&&/[=!]=/u.test(by.operator)||by.type==='SwitchCase'||by.type==='Property'&&by.key===n||by.type==='ExpressionStatement')return;
 if(by.type==='CallExpression'&&by.callee.type==='MemberExpression'&&/^(includes|startsWith|endsWith|has|get)$/u.test(by.callee.property.name))return;
 out.push(at+': '+s);
});
process.stdout.write(JSON.stringify(out));
