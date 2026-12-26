import json,pathlib
p=pathlib.Path('crates/office/data/entities.json')
d=json.loads(p.read_text())
def rust(s):return '"'+''.join('\\u{%x}'%ord(c) for c in s)+'"'
out=['// Generated from https://html.spec.whatwg.org/entities.json (2026-11-17).', '// See data/README.md; sorted names include the standard legacy spellings.', 'pub(super) static NAMED: &[(&str, &str)] = &[']
out += ['    ("%s", %s),'%(k[1:],rust(v['characters'])) for k,v in sorted(d.items())]
out+= ['];']
pathlib.Path('crates/office/src/web_named.rs').write_text('\n'.join(out)+'\n')
