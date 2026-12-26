"""One real helper per event; private state belongs only to this check."""
import os,struct,sys,time
from pathlib import Path
state=Path(sys.argv[1]);sequence=sys.stdin.buffer.read().decode();p=state/sequence
n=int(p.read_text()) if p.exists() else 0;p.write_text(str(n+1))
event=(sequence+'A')[min(n,4)]
if event=='D':os._exit(1)
if event=='T':
 while True:time.sleep(60)
def part(name,data):
 b=name.encode();return bytes([len(b)])+b+struct.pack('<Q',len(data))+data
sys.stdout.buffer.write(part('outcome',b'full')+part('text',b'alpha'))
