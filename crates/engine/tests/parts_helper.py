"""Test-only reader process: bounded generated wire records, or a genuine death."""
import os,struct,sys
mode,value=sys.argv[1:3]
sys.stdin.buffer.read()
if mode=='death':os._exit(17)
parts={'outcome':value.encode()} if mode=='outcome' else {'field-subject':b'subject value','notes':value.encode(),'outcome':b'full','text':b'alpha body'}
if mode=='outcome' and value.startswith('cut'):parts['text']=b'alpha'
for name,data in sorted(parts.items()):
 b=name.encode();sys.stdout.buffer.write(bytes([len(b)])+b+struct.pack('<Q',len(data))+data)
