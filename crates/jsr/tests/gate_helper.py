"""A real helper process held after consuming its opened input, before its answer."""
import os,struct,sys
ready,release=sys.argv[1:3]
data=sys.stdin.buffer.read()
with open(ready,'wb',buffering=0) as f:f.write(b'R')
with open(release,'rb',buffering=0) as f:f.read(1)
def part(name,data):
 b=name.encode();return bytes([len(b)])+b+struct.pack('<Q',len(data))+data
sys.stdout.buffer.write(part('outcome',b'full')+part('text',data))
