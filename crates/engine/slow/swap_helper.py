"""Hold the first opened file so the victim is swapped after listing and before opening."""
import struct,sys,time
from pathlib import Path
state=Path(sys.argv[1]);data=sys.stdin.buffer.read()
if data==b'decoy alpha':
 (state/'ready').touch()
 while not (state/'release').exists():time.sleep(.001)
for name,b in [('outcome',b'full'),('text',data)]:
 n=name.encode();sys.stdout.buffer.write(bytes([len(n)])+n+struct.pack('<Q',len(b))+b)
