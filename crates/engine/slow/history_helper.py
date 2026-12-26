"""Private process fixtures for the independent D1 history and disk-operation sweep."""
import errno,fcntl,hashlib,os,struct,sys,time,traceback
from pathlib import Path
state=Path(sys.argv[1]);data=sys.stdin.buffer.read();header=data.split(b'\n',1)[0].decode();args=header.split()[1:] if header.startswith('#!h ') else []
def fixture_error(kind,value,tb):
 if kind is not BrokenPipeError:
  try:(state/f'fixture-error.{os.getpid()}').write_text(''.join(traceback.format_exception(kind,value,tb)))
  except OSError:pass
 sys.__excepthook__(kind,value,tb)
sys.excepthook=fixture_error
def live(pid,stamp):
 try:
  fields=Path(f'/proc/{pid}/stat').read_text().rsplit(')',1)[1].split()
  return fields[0]!='Z' and fields[19]==stamp
 except OSError as e:
  if e.errno in (errno.ENOENT,errno.ESRCH):return False
  raise
with (state/'lock').open('a') as lock:
 fcntl.flock(lock,fcntl.LOCK_EX)
 active=sum(live(int(p.name[4:]),p.read_text()) for p in state.glob('pid.*'))
 stamp=Path('/proc/self/stat').read_text().rsplit(')',1)[1].split()[19]
 (state/f'pid.{os.getpid()}').write_text(stamp)
 peak=int((state/'max').read_text()) if (state/'max').exists() else 0
 peak_tmp=state/f'max-{os.getpid()}.tmp'
 peak_tmp.write_text(str(max(peak,active+1)))
 os.replace(peak_tmp,state/'max')
 fcntl.flock(lock,fcntl.LOCK_UN)
def once(key):
 p=state/('once-'+hashlib.sha256(key.encode()).hexdigest())
 try:
  with p.open('x'):pass
  return True
 except FileExistsError:return False
if args:
 mode=args[0]
 if mode=='sleep':time.sleep(int(args[1])/1000)
 elif mode=='die':os._exit(17)
 elif mode=='dieonce':
  if once(args[1]):os._exit(17)
 elif mode=='toomuch':
  while True:sys.stdout.buffer.write(b'x'*8192);sys.stdout.buffer.flush()
 elif mode=='unread':print('cannot read fixture input',flush=True);os._exit(74)
 elif mode=='hangonce':
  if once(args[1]):
   while True:time.sleep(60)
 elif mode=='seq':
  p=state/('sequence-'+args[1]);n=int(p.read_text()) if p.exists() else 0;p.write_text(str(n+1));event=(args[2]+'A')[min(n,len(args[2]))]
  if event=='D':os._exit(17)
  if event=='T':
   while True:time.sleep(60)
 elif mode=='touchonce':
  if once(header):
   p=Path(args[1]);p.write_bytes(p.read_bytes()+b'\nchanged once\n');os.utime(p,ns=(1600000000000000001,1600000000000000001))
 else:raise ValueError('unknown history fixture mode '+mode)
for name,body in [('outcome',b'full'),('text',data)]:
 b=name.encode();sys.stdout.buffer.write(bytes([len(b)])+b+struct.pack('<Q',len(body))+body)
