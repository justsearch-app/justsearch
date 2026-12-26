"""Build and run the scans part's slow check in an empty caller-owned temporary folder."""
import os,pathlib,re,subprocess,sys,time
start=time.monotonic();status=1
try:
 if len(sys.argv) not in (2,3) or (len(sys.argv)==3 and sys.argv[2]!='--full'):raise ValueError('usage: run.sh EMPTY-TEMP [--full]')
 tmp=pathlib.Path(sys.argv[1]).resolve()
 if not tmp.is_dir() or any(tmp.iterdir()):raise ValueError('temporary folder must exist and be empty')
 env=dict(os.environ,CARGO_TARGET_DIR=str(tmp/'build'),PYTHONDONTWRITEBYTECODE='1',TMPDIR=str(tmp))
 if sys.platform=='linux':
  test='runner_answer_waits_for_complete_page_write'
  args=['cargo','test','--offline','-p','jsr-scans','--test','blocked_write','--features','planted',test,'--','--exact','--color','never']
  for plant,expected in [('',0),('runner-answer-before-write',101)]:
   result=subprocess.run(args,env=dict(env,JSR_PLANT=plant),stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
   (tmp/('runner-blocked-write'+('-planted' if plant else '')+'.log')).write_text(result.stdout)
   outcome='FAILED' if plant else 'ok'
   if result.returncode!=expected or re.findall(r'^test .+ \.\.\. .+$',result.stdout,re.M)!=[f'test {test} ... {outcome}']:
    raise RuntimeError('blocked-write '+('plant' if plant else 'check')+' failed; see runner-blocked-write logs')
   print('PASS runner blocked-write '+('plant fails its assertion' if plant else 'deadline'),flush=True)
 else:print('SKIP runner blocked-write: Linux only',flush=True)
 status=0
except Exception as e:print('FAIL scans '+str(e),flush=True)
finally:print('total scans seconds=%.3f'%(time.monotonic()-start),flush=True)
sys.exit(status)
