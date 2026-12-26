#!/usr/bin/env python3
"""Print one process's own peak RSS, load, and elapsed time; impose no quality threshold."""
import json, os, subprocess, sys, threading, time
start=time.monotonic()
try:p=subprocess.Popen(sys.argv[1:],stdout=subprocess.PIPE,stderr=subprocess.PIPE)
except OSError as e:
 print('measurement unavailable: '+str(e),file=sys.stderr);sys.exit(1)
buffers=[[],[]]
def drain(stream,out):
 for chunk in iter(lambda:stream.read(65536),b''):out.append(chunk)
 stream.close()
threads=[threading.Thread(target=drain,args=(p.stdout,buffers[0])),threading.Thread(target=drain,args=(p.stderr,buffers[1]))]
for t in threads:t.start()
_,status,usage=os.wait4(p.pid,0)
p.returncode=os.waitstatus_to_exitcode(status)
for t in threads:t.join()
sys.stdout.buffer.write(b''.join(buffers[0]));sys.stdout.buffer.flush()
sys.stderr.buffer.write(b''.join(buffers[1]));sys.stderr.buffer.flush()
print('measurement '+json.dumps({'command':sys.argv[1:],'load':os.getloadavg(),'peak_rss_kib':usage.ru_maxrss,'elapsed_s':time.monotonic()-start}),flush=True)
sys.exit(p.returncode if p.returncode>=0 else 128-p.returncode)
