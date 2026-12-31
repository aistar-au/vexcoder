"""Run approved full-profile checks on a separate build between assignments."""
from pathlib import Path
import os,sys,subprocess as sp,json,hashlib,time,traceback,contextlib
win=os.name=='nt'
R=Path.cwd()
sys.path.insert(0,str(R))
if win:
 import windows_force as host
 p,cap,h,stage4,w=host.p,host.cap,host.h,host.stage4,host.wattle
 fixture,profile=host.fx,host.profile
 frozen=host.read(R/'both/native.json')
 binroot=R
 layers=16
else:
 S=R.parent/('after500' if (R/'ASROCK').exists() else 'sample-f7a950b5')
 sys.path[:0]=[str(S),str(S/'repo/scripts/live-driver'),str(S/'repo/tests/fixtures/read_acceptance')]
 import pilot as p,sample80 as cap,harness as h,stage4,wattle as w
 fixture,profile=S/'repo',R/'wattle-local-balanced.toml'
 frozen=json.loads((R/'both/profile.json').read_bytes())
 binroot=R.parent
 layers=0 if (R/'ASROCK').exists() else 14
 os.environ['LD_LIBRARY_PATH']=str(Path(frozen['server_args'][0]).parent)+':/usr/local/cuda-12.9/lib64'
def sha(path):
 with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def save(path,info):
 path.write_text(json.dumps(info,indent=1))
assert sha(R/'wattle.py')=='7ebc0ad8d0385e3b8d7add9f990cd61a8c7df9f55faabe34185eab5bcde58916'
assert sha(profile)=='3ba95244fa54c57dd3503036a9bb88572e5c7896472e5c4294c737609e3759ca'
os.environ.pop('VEX_FORCE_MUTATING_TURN',None)
def settings(e,words,tests):
 text,files,env=old(e,words,tests)
 env.pop('VEX_FORCE_MUTATING_TURN',None)
 env['VEX_MODEL_PROFILE']=str(profile)
 return text,files,env
old=host.settings0 if win else cap.settings
cap.settings=settings
cap.load=lambda path:json.loads((path/'manifest.json').read_bytes())
stage4.workload=lambda name,pin:w.workload(fixture,name)
def one(commit,tasks):
 short=commit[:8]
 binary=binroot/('vex-'+short+('.exe' if win else ''))
 stamp=binroot/(short+'.sha')
 if not stamp.exists():return
 assert sha(binary)==stamp.read_text().strip().split()[0].lower()
 scope=R/('unfenced-'+short)
 scope.mkdir(exist_ok=True)
 out=scope/'records'
 out.mkdir(exist_ok=True)
 if not win and not (out/'target').exists():(out/'target').symlink_to((R/'wattle-records/target').resolve())
 base=h.base_repository(out,fixture,p.PIN)
 entries=[]
 for task in tasks:
  name,=[n for n in w.runs(cpu=True) if n.split('.')[1:3]==[task,'both']]
  entries.append(dict(id=name,pair=task+'.messages.901',position=0,arm='candidate',case=task,protocol='messages',seed=901,context=4096,output_budget=512,heat='cold',repeat=0,warmups=0))
 save(scope/'manifest.json',dict(rows=entries,cases={t:dict(tests=[w.failing(t)]) for t in tasks}))
 save(scope/'round80.json',dict(rows=entries))
 prof=scope/'profile.json'
 save(prof,dict(frozen,client_profile=sha(profile),manifest=sha(scope/'manifest.json'),launcher=sha(Path(__file__)),candidate_commit=commit,candidate=sha(binary),control=None,arm_label=short,patch_sha256=None,force_mutating_turn=False))
 for e in entries:
  name=e['id']
  folder=out/name
  if folder.exists() or (scope/(name+'.started')).exists():continue
  log=scope/(name+'.server.log')
  @contextlib.contextmanager
  def endpoint():
   with cap.fresh_server(frozen['server_args'],4096,log) as url:
    if layers:assert f'offloaded {layers}/49 layers to GPU' in log.read_text(errors='replace')
    yield url
  with (scope/(name+'.started')).open('x') as f:f.write(str(time.time()))
  try:
   if win: meter=contextlib.nullcontext(host.HostMemory())
   else:meter=cap.GroupSample(Path('/sys/fs/cgroup'+Path('/proc/self/cgroup').read_text().strip().split('::')[-1]))
   with meter as m:cap.run(out,scope,base,prof,name,binary,endpoint,m)
   a=json.loads((folder/'attempt.json').read_bytes())
   assert sha(folder/'recording.json')==a['manifest_sha256']
   for k,v in json.loads((folder/'recording.json').read_bytes())['files'].items():assert sha(folder/k)==v
   row,=[r for r in w.check(out,cpu=True)[0] if r['id']==name]
   pulse=(folder/'pulse.jsonl').read_text()
   edits=[e['signal']['tool_call_id'] for e in map(json.loads,pulse.splitlines()) if e['signal']['type']=='tool_call_started' and e['signal']['tool_name'] in w.WRITES]
   result=dict(row=row,sha=a['manifest_sha256'],writes=edits,refused_as_read_only='request appears read-only' in pulse)
   save(scope/(name+'.end'),result)
   print(short,name,result,flush=True)
  except Exception:
   (scope/(name+'.exception')).write_text(traceback.format_exc())
   traceback.print_exc()
if __name__=='__main__':
 for path in sorted(R.glob('priority-*.json')):
  item=json.loads(path.read_text())
  one(item['commit'],item['tasks'])
