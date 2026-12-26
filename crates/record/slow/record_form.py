"""Independent form-1 reader/writer. Source: the lasting-form description (now record/README.md) only; stdlib only.
Bound is this reader's choice (16 MiB), not a proposed product format limit.
The outer reader deliberately accepts unknown kinds/forms, preserving raw bytes.
"""
import hashlib
import math


def _stated_length(row):
    """The README's length rule: binary64 squares added in stored order from zero, then sqrt."""
    total = 0.0
    for value in row:
        total += value * value
    return math.sqrt(total)
import re
import struct
from dataclasses import dataclass
from pathlib import Path

MAGIC = b'JSRECS01'
MARKER = b'justsearch index folder\n'
BOUND = 16 * 1024 * 1024
NAME = re.compile(rb'[a-z0-9-]{1,64}\Z')

class Damaged(ValueError):
    pass

class NotInForm(ValueError):
    pass

def sha(data):
    return hashlib.sha256(data).digest()

def name(data):
    if isinstance(data, str):
        data = data.encode('ascii')
    if not NAME.fullmatch(data):
        raise ValueError('invalid name')
    return bytes([len(data)]) + data

def blob(data):
    return struct.pack('<I', len(data)) + data

def make_record(fingerprint, kind=b'text', form=1, given=b'', maker=b'plain 1',
                bounds=b'chars=4096', parts=()):
    if len(fingerprint) != 32:
        raise ValueError('fingerprint length')
    key = fingerprint + name(kind) + struct.pack('<I', form) + blob(given) + blob(maker) + blob(bounds)
    # Deliberately permit unsorted parts to write fault fixtures with valid checksums.
    body = key + b''.join(name(n) + struct.pack('<Q', len(v)) + v for n, v in parts)
    prefix = struct.pack('<Q', len(body) + 32) + body
    return prefix + sha(prefix)

def text_record(label, outcome=b'full', text=b'Hello \xe2\x98\x83\n', extra=(), fingerprint=None, maker=b'plain 1'):
    parts = [(b'outcome', outcome)]
    if outcome == b'full' or outcome.startswith(b'cut '):
        parts.append((b'text', text))
    parts.extend(extra)
    return make_record(fingerprint or sha(label.encode()), maker=maker, parts=sorted(parts))

@dataclass(frozen=True)
class Record:
    offset: int
    raw: bytes
    key: bytes
    fingerprint: bytes
    kind: bytes
    form: int
    given: bytes
    maker: bytes
    bounds: bytes
    parts: tuple

    def known_parts(self):
        if self.form == 1 and self.kind == b'vectors':
            return self.vector_parts()
        if self.form == 1 and self.kind in (b'recognized', b'drawn'):
            return self.scan_parts()
        return self.text_parts()

    def vector_parts(self):
        p = dict(self.parts)
        required = {b'numbers', b'sources', b'tokens', b'vectors'}
        if not required <= p.keys():
            raise NotInForm('missing vector part')
        sources = p[b'sources']
        passages, remainder = divmod(len(sources), 32)
        if remainder or not 1 <= passages <= 64:
            raise NotInForm('vector sources width or count')
        if self.bounds or self.given != sha(sources):
            raise NotInForm('vector given or bounds')
        maker = re.fullmatch(
            rb'([a-z0-9-]{1,64});model=[0-9a-f]{64};tokenizer=[0-9a-f]{64};embed=[A-Za-z0-9._-]+'
            rb'((?:;setting-[a-z0-9-]{1,56}=(?:[0-9a-f]{2})*)*)', self.maker)
        if maker is None:
            raise NotInForm('vector maker serialization')
        settings = [field.split(b'=')[0] for field in maker[2].split(b';')[1:]]
        if settings != sorted(set(settings)):
            raise NotInForm('vector maker setting order')
        if len(p[b'numbers']) != 4:
            raise NotInForm('vector numbers width')
        numbers, = struct.unpack('<I', p[b'numbers'])
        if not 1 <= numbers <= 4096 or len(p[b'vectors']) != passages * numbers * 4:
            raise NotInForm('vector dimensions')
        if len(p[b'tokens']) != passages * 4 or any(
                count < 2 for (count,) in struct.iter_unpack('<I', p[b'tokens'])):
            raise NotInForm('vector token counts')
        for row in struct.iter_unpack(f'<{numbers}f', p[b'vectors']):
            if not all(map(math.isfinite, row)) or abs(_stated_length(row) - 1) > 1e-3:
                raise NotInForm('vector length or finite values')
        try:
            p.get(b'notes', b'').decode('utf-8')
        except UnicodeDecodeError as exc:
            raise NotInForm('vector notes UTF-8') from exc
        return tuple((k, v) for k, v in self.parts if k in required or k == b'notes')

    def scan_parts(self):
        p = dict(self.parts)
        positive = rb'[1-9][0-9]*'
        token = rb'[A-Za-z0-9._-]+'
        number = rb'(0|[1-9][0-9]*)'
        wanted = (rb'file-bytes=' + number + rb';memory-bytes=' + number + rb';pixels=' + number
                  if self.kind == b'drawn' else rb'')
        if not re.fullmatch(wanted, self.bounds):
            raise NotInForm('scan bounds')
        if self.kind == b'drawn':
            if not re.fullmatch(positive, self.given) or not re.fullmatch(rb'(render|pictures) '+token, self.maker):
                raise NotInForm('drawn key')
            outcome = p.get(b'outcome', b'')
            if outcome not in (b'full', b'over pixels', b'died') and not re.fullmatch(rb'failed [^\r\n]+', outcome):
                raise NotInForm('drawn outcome')
            try: outcome.decode('utf-8')
            except UnicodeDecodeError as exc: raise NotInForm('drawn outcome UTF-8') from exc
            if (outcome == b'full') != (b'pixels' in p) or (b'pixels' in p and not re.fullmatch(rb'[0-9a-f]{64}',p[b'pixels'])):
                raise NotInForm('drawn pixels')
            return tuple((k,v) for k,v in self.parts if k in (b'outcome', b'pixels'))
        fields = self.maker.split(b';')
        if len(self.given) != 32 or len(fields) < 6 or fields[0] != b'ppocr6-small':
            raise NotInForm('recognized key')
        for field, label in zip(fields[1:5], [b'line-finder',b'line-reader',b'text-line-orientation',b'dictionary']):
            if not re.fullmatch(label+rb'=[0-9a-f]{64}',field): raise NotInForm('model identity')
        if not re.fullmatch(rb'recognize='+token,fields[5]): raise NotInForm('recognize version')
        previous = b''
        for field in fields[6:]:
            pair = field.split(b'=')
            if len(pair)!=2: raise NotInForm('setting pair')
            key,value = pair
            if not NAME.fullmatch(key) or not key.startswith(b'setting-') or key<=previous or not re.fullmatch(rb'([0-9a-f]{2})*',value):
                raise NotInForm('setting encoding/order')
            previous = key
        if p.get(b'outcome') not in (b'full', b'no-text', b'died'): raise NotInForm('recognized outcome')
        full = p[b'outcome']==b'full'
        if full != (b'text' in p) or full != (b'lines' in p): raise NotInForm('recognized presence')
        for key in (b'text',b'notes'):
            try: p.get(key,b'').decode('utf-8')
            except UnicodeDecodeError as exc: raise NotInForm('recognized UTF-8') from exc
        if full:
            text,lines = p[b'text'],p[b'lines']
            if (text and not text.endswith(b'\n')) or b'\r' in text or len(lines)%36 or text.count(b'\n')!=len(lines)//36:
                raise NotInForm('recognized line framing')
            for offset in range(32,len(lines),36):
                confidence, = struct.unpack_from('<f',lines,offset)
                if not math.isfinite(confidence) or not 0<=confidence<=1: raise NotInForm('confidence')
        return tuple((k,v) for k,v in self.parts if k in (b'outcome',b'text',b'lines',b'notes'))

    def text_parts(self):
        if self.kind != b'text' or self.form != 1:
            return None
        if b' + ' in self.maker:
            raise NotInForm('a text maker holding " + " (a composition) is not in form')
        p = dict(self.parts)
        outcome = p.get(b'outcome')
        if outcome is None:
            raise NotInForm('missing outcome')
        has_text = outcome == b'full' or outcome.startswith(b'cut ')
        valid = outcome in (b'full', b'died', b'no-text')
        valid |= any(outcome.startswith(prefix) and len(outcome) > len(prefix)
                     for prefix in (b'cut ', b'failed ', b'over '))
        if not valid or ((b'text' in p) != has_text):
            raise NotInForm('outcome/text presence')
        known = []
        for k, v in self.parts:
            if k in (b'outcome', b'text', b'notes', b'marks', b'to-recognize') or k.startswith(b'field-'):
                try:
                    v.decode('utf-8')
                except UnicodeDecodeError as exc:
                    raise NotInForm('invalid UTF-8') from exc
                known.append((k, v))
        if b'marks' in p:
            if not has_text: raise NotInForm('marks without text')
            marks=p[b'marks'];text=p[b'text'];previous=0
            if marks and not marks.endswith(b'\n'): raise NotInForm('mark termination')
            for line in marks.splitlines():
                f=line.split(b' ')
                if len(f)<2 or not re.fullmatch(rb'0|[1-9][0-9]*',f[0]) or not NAME.fullmatch(f[1]):raise NotInForm('mark grammar')
                offset=int(f[0])
                if offset<previous or offset>len(text): raise NotInForm('mark offset')
                try:text[:offset].decode('utf-8')
                except UnicodeDecodeError as exc:raise NotInForm('mark character boundary') from exc
                previous=offset
                if f[1] in (b'page',b'heading'):
                    if len(f)!=3 or not re.fullmatch(rb'[1-9][0-9]*',f[2]):raise NotInForm('mark value')
                    if f[1]==b'heading' and int(f[2])>6:raise NotInForm('heading level')
                elif f[1]==b'after-pages' and len(f)!=2:raise NotInForm('after-pages')
        if b'to-recognize' in p:
            pages=p[b'to-recognize']
            if pages and not pages.endswith(b'\n'): raise NotInForm('page termination')
            previous=b''
            for page in pages.split(b'\n')[:-1]:
                if not re.fullmatch(rb'[1-9][0-9]*',page) or (len(page),page)<=(len(previous),previous):
                    raise NotInForm('page list')
                previous=page
        return tuple(known)

class Cursor:
    def __init__(self, data):
        self.data, self.pos = data, 0
    def take(self, count):
        if count > len(self.data) - self.pos:
            raise Damaged('field runs past record')
        result = self.data[self.pos:self.pos + count]
        self.pos += count
        return result
    def number(self, size):
        return int.from_bytes(self.take(size), 'little')
    def name(self):
        n = self.number(1)
        if n < 1 or n > 64:
            raise Damaged('name length')
        v = self.take(n)
        if not NAME.fullmatch(v):
            raise Damaged('name bytes')
        return v
    def blob(self):
        return self.take(self.number(4))

def parse_record(raw, offset=0, requested_key=None, bound=BOUND):
    if len(raw) < 8:
        raise Damaged('cut length')
    length = int.from_bytes(raw[:8], 'little')
    if length > bound or length != len(raw) - 8 or length < 32:
        raise Damaged('record length')
    if sha(raw[:-32]) != raw[-32:]:
        raise Damaged('checksum')
    c = Cursor(raw[8:-32])
    fingerprint = c.take(32)
    kind, form = c.name(), c.number(4)
    given, maker, bounds = c.blob(), c.blob(), c.blob()
    key = raw[8:8 + c.pos]
    parts, previous = [], None
    while c.pos < len(c.data):
        n = c.name()
        if previous is not None and n <= previous:
            raise Damaged('parts order or duplicate')
        length = c.number(8)
        v = c.take(length)
        parts.append((n, v))
        previous = n
    if requested_key is not None and requested_key != key:
        raise Damaged('requested key mismatch')
    return Record(offset, raw, key, fingerprint, kind, form, given, maker, bounds, tuple(parts))

def read_file(path, bound=BOUND):
    # Length checked against remaining file BEFORE allocating the record body.
    with open(path, 'rb') as stream:
        size = stream.seek(0, 2)
        stream.seek(0)
        if stream.read(8) != MAGIC:
            raise Damaged('record file header')
        offset = 8
        while offset < size:
            prefix = stream.read(8)
            if len(prefix) != 8:
                raise Damaged(f'cut length at {offset}')
            length = int.from_bytes(prefix, 'little')
            if length < 32 or length > bound or length > size - offset - 8:
                raise Damaged(f'record length at {offset}')
            raw = prefix + stream.read(length)
            yield parse_record(raw, offset, bound=bound)
            offset += len(raw)

def write_file(path, records):
    with open(path, 'xb') as stream:
        stream.write(MAGIC)
        for record in records:
            stream.write(record)

def fixtures(folder):
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    valid = {}
    for label, outcome in [('full', b'full'), ('cut', b'cut chars'),
                           ('failed', b'failed unreadable'), ('over', b'over chars'),
                           ('died', b'died'), ('no-text', b'no-text')]:
        valid[label] = text_record(label, outcome)
    valid['unknown-kind'] = make_record(sha(b'unknown'), b'future-kind', 9,
                                        given=b'piece', maker=b'model 8', bounds=b'',
                                        parts=[(b'x', b'\xff\x00')])
    valid['unknown-part'] = text_record('unknown-part', extra=[(b'z-future', b'\xff\x00')])
    valid['unknown-form'] = make_record(sha(b'unknown-form'), form=99, parts=[(b'opaque', b'\xff')])
    valid['unicode'] = text_record('unicode', text='é 雪\n'.encode(), extra=[(b'field-title', b'Title'), (b'notes', b'one\ntwo')])
    valid['marks'] = text_record('marks',text='é 雪'.encode(),extra=[(b'marks',b'0 page 1\n3 heading 2\n6 after-pages\n')])
    bad = {}
    raw = valid['full']
    changed = bytearray(raw)
    changed[-34] ^= 1
    bad['changed-byte'] = bytes(changed)
    bad['cut-inside'] = raw[:-9]
    bad['length-too-large'] = (2**64 - 1).to_bytes(8, 'little') + raw[8:]
    bad['wrong-checksum'] = raw[:-1] + bytes([raw[-1] ^ 1])
    bad['parts-out-of-order'] = make_record(sha(b'order'), parts=[(b'text', b'x'), (b'outcome', b'full')])
    bad['duplicate-part'] = make_record(sha(b'dup'), parts=[(b'outcome', b'full'), (b'outcome', b'full')])
    bad['invalid-name'] = make_record(sha(b'name'), parts=[])
    invalid = bytearray(bad['invalid-name'])
    invalid[41] = ord('!')
    bad['invalid-name'] = bytes(invalid[:-32]) + sha(invalid[:-32])
    not_form = {
        'missing-outcome': make_record(sha(b'missing'), parts=[]),
        'no-text-with-text': make_record(sha(b'extra'), parts=[(b'outcome', b'no-text'), (b'text', b'x')]),
        'full-without-text': make_record(sha(b'absent'), parts=[(b'outcome', b'full')]),
        'invalid-utf8': text_record('utf8', text=b'\xff'),
        'invalid-outcome': text_record('outcome', outcome=b'banana'),
    }
    for label, marks in [('past',b'9 page 1\n'),('utf8',b'1 page 1\n'),('order',b'2 page 1\n0 page 2\n'),('malformed',b'junk\n')]:
        not_form['marks-'+label]=text_record('marks-'+label,text='éx'.encode(),extra=[(b'marks',marks)])
    for label, raw in {**valid, **bad, **not_form}.items():
        path = folder / (label + '.rec')
        path.unlink(missing_ok=True)
        write_file(path, [raw])
    write = folder / 'many.rec'
    write.unlink(missing_ok=True)
    write_file(write, valid.values())
    empty = folder / 'empty.rec'
    empty.write_bytes(MAGIC)
    (folder / 'bad-header.rec').write_bytes(b'NOHEADER')
    return valid, bad, not_form

if __name__ == '__main__':
    import argparse
    parser = argparse.ArgumentParser()
    parser.add_argument('file')
    args = parser.parse_args()
    try:
        for r in read_file(args.file):
            print(r.offset, r.key.hex(), r.kind.decode(), r.form, sha(r.raw).hex())
            try:
                print(r.text_parts())
            except NotInForm as exc:
                print('not-in-form', exc)
    except Damaged as exc:
        print('damaged', exc)
        raise SystemExit(2)
