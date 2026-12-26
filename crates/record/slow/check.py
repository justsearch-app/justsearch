#!/usr/bin/env python3
"""A1: independent decoder vs the real recordtool interface."""
import os
from pathlib import Path
import subprocess
import sys
import time
import traceback
from record_form import MAGIC, Damaged, NotInForm, fixtures, read_file, sha

def need(ok, why):
    if not ok: raise AssertionError(why)
def hx(b): return b.hex() or '-'
def execute(args, **kw):
    return subprocess.run(list(map(str,args)), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120, **kw)
class Suite:
    def __init__(self, root, work, binary):
        self.root, self.work, self.record = root, work, binary
        self.env = os.environ.copy()
        self.serial = 0
        self.fixtures = work / 'fixtures'
        self.valid, self.bad, self.not_form = fixtures(self.fixtures)
    def require(self): pass
    def folder(self, label):
        self.serial += 1
        p = self.work / f'{self.serial}-{label}'
        p.mkdir()
        return p
    def product_records(self):
        root = self.root / 'crates/record/examples'
        need(root.is_dir(), 'stored examples absent')
        # Naming of fixture files is not prescribed; accept any non-source, non-description file.
        files = [p for p in root.rglob('*') if p.is_file() and
                 p.suffix.lower() not in ('.rs', '.md', '.txt', '.json', '.toml')]
        # Header makes text-suffixed valid files discoverable too.
        files += [p for p in root.rglob('*') if p.is_file() and p not in files and p.read_bytes()[:8] == MAGIC]
        need(files, 'no stored record examples discovered (see naming gap in COVERAGE.md)')
        return sorted(files)
    def recordtool(self, path):
        return execute([self.record, 'read', path], env=self.env)
    def compare_recordtool(self, path):
        expected, damage, offset = [], None, (8 if path.read_bytes()[:8] == MAGIC else 0)
        try:
            for r in read_file(path):
                expected.append(f'record {r.offset} {hx(r.key)} {r.kind.decode()} {r.form} {sha(r.raw).hex()}')
                offset += len(r.raw)
                try:
                    parts = r.known_parts()
                except NotInForm:
                    expected.append('NOT-IN-FORM')
                else:
                    if parts is None:
                        expected.append('unknown')
                    else:
                        known = dict(parts)
                        for n, v in r.parts:
                            expected.append('part ' + n.decode() + ' ' + hx(v) if n in known else 'skipped ' + n.decode())
        except Damaged as exc:
            damage = str(exc)
        p = self.recordtool(path)
        lines = p.stdout.decode().splitlines()
        if damage:
            need(p.returncode == 2, f'{path.name}: expected damage exit 2, got {p.returncode}')
            need(len(lines) == len(expected) + 1, f'{path.name}: damage handed out partial record or wrong prefix')
            final = lines.pop()
            need(final.startswith(f'damaged {offset} '), f'damage offset: {final}; expected {offset}')
        else:
            need(p.returncode == 0, f'{path.name}: read failed')
            need(lines and lines.pop() == 'end ' + str(sum(x.startswith('record ') for x in expected)), 'wrong end count')
        need(len(lines) == len(expected), f'{path.name}: lines differ: {lines!r} versus {expected!r}')
        for want, got in zip(expected, lines):
            need(got.startswith('not-in-form ') if want == 'NOT-IN-FORM' else got == want,
                 f'{path.name}: expected {want!r}, got {got!r}')
    def a1(self):
        self.require()
        for path in sorted((self.fixtures).glob('*.rec')):
            self.compare_recordtool(path)
        coverage, damage_count, unknown, unknown_part = set(), 0, False, False
        for path in self.product_records():
            self.compare_recordtool(path)
            try:
                for r in read_file(path):
                    try:
                        p = r.known_parts()
                    except NotInForm:
                        need(path.stem.startswith('not-in-form-'), 'unexpected form refusal: '+path.name)
                        continue
                    if p is None:
                        unknown |= r.kind != b'text'
                    else:
                        if r.kind != b'vectors':
                            outcome = dict(r.parts)[b'outcome'].split(b' ')[0]
                            coverage.add(outcome)
                        unknown_part |= any(n not in dict(p) for n, v in r.parts)
            except Damaged:
                damage_count += 1
        need(coverage >= {b'full', b'cut', b'failed', b'over', b'died', b'no-text'}, 'stored examples omit an outcome')
        need(unknown and unknown_part and damage_count >= 5, 'stored examples omit unknown/damaged coverage; descriptions require manual classification')
        for path in sorted((self.fixtures).glob('*.rec')):
            if path.stem not in self.valid and path.stem not in ('many', 'empty'):
                continue
            dest = self.folder('copy') / 'copied.rec'
            p = execute([self.record, 'copy', path, dest], env=self.env)
            need(p.returncode == 0 and dest.read_bytes() == path.read_bytes(), 'copy changed bytes: ' + path.name)

def main():
    start = time.monotonic()
    work = None
    try:
        need(len(sys.argv) in (2,3) and (len(sys.argv)==2 or sys.argv[2]=='--full'), 'usage: run.sh EMPTY-TEMP [--full]')
        root=Path(__file__).resolve().parents[3]
        work=Path(sys.argv[1]).resolve()
        need(work!=root and root not in work.parents,'temporary folder must be outside repository')
        work.mkdir(parents=True,exist_ok=True)
        need(not any(work.iterdir()),'temporary folder must be empty')
        env=os.environ.copy();env.pop('JSR_PLANT',None);env['CARGO_TARGET_DIR']=str(work/'build')
        with open(work/'build.log','w') as out:
            p=subprocess.run(['cargo','build','--offline','--release','-p','jsr-record','--example','recordtool'],cwd=root,env=env,stdout=out,stderr=subprocess.STDOUT,timeout=300)
        need(p.returncode==0,'offline build failed: '+str(work/'build.log'))
        binary=work/'build/release/examples/recordtool'
        s = Suite(root, work, binary)
        s.env.pop('JSR_PLANT',None)
        s.a1()
        print('PASS A1 stored-examples='+str(len(s.product_records()))+' independent-fixtures='+str(len(list(s.fixtures.glob('*.rec'))))+' runs=1', flush=True)
        return 0
    except Exception as e:
        print('FAIL A1 '+str(e).splitlines()[0], flush=True)
        if work and work.exists():
            with open(work/'A1.log','w') as out:traceback.print_exc(file=out)
        return 1
    finally:
        print(f'total seconds={time.monotonic()-start:.3f}', flush=True)
if __name__ == '__main__': sys.exit(main())
