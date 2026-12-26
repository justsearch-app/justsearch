#!/usr/bin/env python3
"""Generate RTF single-byte tables from CPython's standard-library codec mappings.

Run from the repository root, then cargo fmt --all. Undefined positions use U+FFFD.
No downloaded data or platform locale participates in generation.
"""
from pathlib import Path

codecs = {874: 'cp874', **{n: 'cp'+str(n) for n in range(1250, 1259)},
          10000: 'mac_roman', 437: 'cp437', 850: 'cp850'}
s = ('//! Generated from CPython standard library codecs, Python 3; undefined bytes become U+FFFD.\n'
     '//! Regenerate with tools/rtf_codepages.py. ASCII is identical in every supported table.\n'
     'pub fn decode(page: i64, byte: u8) -> Option<char> {\n'
     '    if byte < 128 { return Some(byte as char); }\n'
     '    let table: &[u32; 128] = match page {\n')
for number, codec in codecs.items():
    values = [ord(bytes([b]).decode(codec, errors='replace')) for b in range(128, 256)]
    s += f'        {number} => &[\n'
    s += ''.join('            '+', '.join(f'0x{v:04x}' for v in values[i:i+8])+',\n'
                 for i in range(0, 128, 8))
    s += '        ],\n'
s += ('        _ => return None,\n    };\n'
      '    char::from_u32(table[(byte - 128) as usize])\n}\n')
Path('crates/office/src/rtf_encoding.rs').write_text(s)
