import os
from pathlib import Path

STAMP=1_600_000_000_000_000_000
QUERIES=['alpha','alpha alpha','"alpha beta"','"beta alpha"','onlyfilename','report','annual report','document','', ' '.join('word'+str(i) for i in range(40)), '"word30 word31 word32 word33"', 'ＨＥＬＬＯ', 'alpha "unclosed']

def write(p,data,stamp=STAMP):
 p=Path(p); p.parent.mkdir(parents=True,exist_ok=True)
 p.write_bytes(data.encode() if isinstance(data,str) else data)
 os.utime(p,ns=(stamp,stamp)); return p


def small_folder(dest):
 dest=Path(dest); dest.mkdir(parents=True,exist_ok=True)
 for n,text in {'alpha.txt':'alpha beta alpha alpha gamma\n', 'tie-a.txt':'alpha beta', 'tie-b.txt':'alpha beta', 'onlyfilename.txt':'unrelated body', 'empty.txt':'', 'bad.pdf':'broken PDF', 'words.md':' '.join('word'+str(i) for i in range(40)), 'unicode.txt':'ＨＥＬＬＯ hello café'}.items(): write(dest/n,text)
