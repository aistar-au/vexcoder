"""Start only after both scripted proofs pass, with native client packages."""
import sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
from windows_force import *
import csv
assert all(read(R/arm/'stage0.json')['client']==sha(exe(arm)) and read(R/arm/'proof.json')['client']==sha(exe(arm)) for arm in ('both',))
assert sha(model)==p.MODEL and model.stat().st_size==p.MODEL_BYTES
def gpu():
 return sp.check_output(['nvidia-smi','--query-gpu=name,memory.free','--format=csv,noheader,nounits'],text=True).strip()
@contextlib.contextmanager
def fresh(name,params):
 log=Q/(name+'.server.log')
 with (Q/(name+'.gpu.csv')).open('xb') as stats:
  mon=sp.Popen(['nvidia-smi','--query-gpu=timestamp,name,memory.used,utilization.gpu','--format=csv,noheader','-l','2'],stdout=stats)
  try:
   with cap.fresh_server(params,4096,log) as url:
    s=log.read_text(errors='replace')
    assert 'offloaded 16/49 layers to GPU' in s and 'CUDA0' in s
    print(name,'native CUDA0 16/49',gpu(),flush=True)
    yield url
  finally:
   mon.terminate()
   mon.wait(timeout=10)
def verified(folder):
 a=read(folder/'attempt.json')
 log=folder/'recording.json'
 assert a['manifest_sha256']==sha(log)
 record=read(log)
 assert record['assignment']==folder.name and record['slot']==1 and record['build']==sha(exe(key(folder.name)))
 for rel,d in record['files'].items():
  assert (folder/rel).resolve().is_relative_to(folder) and sha(folder/rel)==d
 return a['manifest_sha256']
def run():
 passed=set()
 stopped=set()
 prepare()
 for name in sorted((n for n in names if key(n)=='both'),key=lambda n:('last_line-given' not in n and '-find.' not in n, names.index(n))):
  try:
   sp.run([sys.executable,'-IB','-u','priority.py'])
   arm=key(name)
   if (Q/'STOP').exists():return

   folder=out/name
   marker=Q/(name+'.began')
   end=Q/(name+'.end')
   conf=config(arm)
   if not end.exists():
    if marker.exists() or folder.exists():
     print(name,'interrupted, preserved')

     continue
    if any(x in sp.check_output(['tasklist.exe','/fo','csv','/nh'],text=True,errors='replace') for x in ['"llama-server.exe"']):raise RuntimeError('Another Windows server is active')
    info=gpu()
    if '3050 Ti' not in info or int(info.rsplit(',',1)[1])<3450:raise RuntimeError('Wait for GPU to be free: '+info)
    with marker.open('x') as f:f.write(str(time.time()))
    for start in range(2):
     try:
      cap.run(out,fixtures,out/'base',conf,name,exe(arm),lambda:fresh(name,read(conf)['server_args']),HostMemory())
      break
     except Exception:
      traceback.print_exc()
      if start or any(folder.glob('round-*/request.json')) or any(folder.glob('round-*/forwarded.json')):break
      old=Q/('setup-'+name)
      old.mkdir()
      for path in [folder,Q/(name+'.gpu.csv'),Q/(name+'.server.log')]:
       if path.exists():path.rename(old/path.name)
    receipt=verified(folder) if (folder/'attempt.json').exists() else None
    put(end,dict(ended=time.time(),manifest=receipt))
   rows,_=wattle.check(out,cpu=True)
   row,=[x for x in rows if x['id']==name]
   if row.get('false'):(Q/'ALERT').write_text('Wrong completion '+name)
   check=sp.run([sys.executable,'-IB','-X','utf8','wattle.py','check',str(out),'--cpu'],capture_output=True)
   assert check.stdout.startswith(b'# WATTLE')
   (Q/'wattle.md').write_bytes(check.stdout)
   print(name,row.get('grade'),row.get('faults'),row.get('first'),flush=True)
   if arm not in passed:
    if not row.get('first') or row['faults']:
     stopped.add(arm)
     print(arm,'Sent as written no',flush=True)
     continue
    matches(folder)
    print(arm,'Sent as written yes',flush=True)
    passed.add(arm)
  except Exception as exc:
   traceback.print_exc()
   put(Q/(name+'.error.json'),dict(error=type(exc).__name__,at=time.time()))
 print('queue ended',sorted(stopped),flush=True)
run()
