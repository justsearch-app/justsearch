"""Build and run jsr's slow checks in an empty caller-owned temporary folder."""
import os,pathlib,subprocess,sys,time
start=time.monotonic();status=1
try:
 if len(sys.argv) not in (2,3) or (len(sys.argv)==3 and sys.argv[2]!='--full'):raise ValueError('usage: run.sh EMPTY-TEMP [--full]')
 tmp=pathlib.Path(sys.argv[1]).resolve()
 if not tmp.is_dir() or any(tmp.iterdir()):raise ValueError('temporary folder must exist and be empty')
 repo=pathlib.Path.cwd();env=dict(os.environ,CARGO_TARGET_DIR=str(tmp/'build'),PYTHONDONTWRITEBYTECODE='1',TMPDIR=str(tmp))
 cmd=['cargo','build','--offline','--release','-p','jsr','-p','jsr-engine','-p','jsr-store','--bins','--examples']
 if env.get('JSR_PLANT'):cmd+=['--features','jsr/planted']
 with (tmp/'build.log').open('w') as log:
  built=subprocess.run(cmd,env=env,stdout=log,stderr=subprocess.STDOUT)
 if built.returncode:raise RuntimeError('offline build failed; see '+str(tmp/'build.log'))
 status=subprocess.call([sys.executable,'-B',str(repo/'crates/jsr/slow/checks.py'),str(repo),str(tmp),*sys.argv[2:]],env=env)
 race=subprocess.call([sys.executable,'-B',str(repo/'crates/jsr/slow/races.py'),str(tmp/'build/release'),str(tmp/'races'),'300' if '--full' in sys.argv else '30'],env=env)
 status=max(status,race)
 questions=subprocess.call([sys.executable,'-B',str(repo/'crates/jsr/slow/long_questions.py'),str(tmp/'build/release/jsr'),str(tmp/'long-questions')],env=env)
 status=max(status,questions)
except Exception as e:print('FAIL jsr '+str(e),flush=True)
finally:print('total jsr seconds=%.3f'%(time.monotonic()-start),flush=True)
sys.exit(status)
