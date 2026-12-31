"""Use the original scripted check, Wattle set and capture with a native toolchain."""
import os,sys,hashlib,json,subprocess as sp,time,contextlib,platform,ctypes as ct,shutil,tempfile,re,traceback
from pathlib import Path
R=Path(__file__).resolve().parent
assert sys.platform=='win32' and Path.cwd()==R
sys.path[:0]=[str(R),str(R/'edit-file-arm'),str(R/'scripts/live-driver'),str(R/'tests/fixtures/read_acceptance')]
import wattle, harness as h,pilot as p,stage0,stage4,sample80 as cap,scripted
from scripted_arm import prove
from types import SimpleNamespace
kernel=ct.WinDLL('kernel32',use_last_error=True)
def mem():
 buf=(ct.c_ulonglong*8)()
 buf[0]=64
 if not kernel.GlobalMemoryStatusEx(ct.byref(buf)):raise ct.WinError(ct.get_last_error())
 return buf[1],buf[2],buf[3]-buf[4]
def rss(pid):
 if not pid:return None
 h=kernel.OpenProcess
 h.restype=ct.c_void_p
 hnd=h(0x1010,0,pid)
 if not hnd:return None
 try:
  b=(ct.c_ulonglong*10)()
  if ct.WinDLL('psapi').GetProcessMemoryInfo(ct.c_void_p(hnd),ct.byref(b),ct.sizeof(b)):return b[2]/1048576
 finally:kernel.CloseHandle(ct.c_void_p(hnd))
class HostMemory:
 def reset(self):self.peak=0
 def __call__(self):
  total,available,committed=mem()
  self.peak=max(self.peak,total-available)
  return total-available,self.peak,committed,available
class Windows:
 def __getattr__(self,key):return getattr(os,key)
 def uname(self):return SimpleNamespace(sysname=platform.system(),machine=platform.machine())
p.os=Windows()
p.Sampler.resident=staticmethod(rss)
p.Sampler.machine=staticmethod(lambda:dict(swap=None,available=mem()[1]/1048576))
def cargo(out):
 env={k:v for k,v in os.environ.items() if k in ('SYSTEMROOT','WINDIR','TEMP','TMP','COMSPEC','PATHEXT','PROGRAMFILES','PROGRAMFILES(X86)','PROGRAMW6432','PROGRAMDATA','PROCESSOR_ARCHITECTURE','NUMBER_OF_PROCESSORS','USERPROFILE','APPDATA','LOCALAPPDATA','RUSTUP_HOME','CARGO_HOME','CARGO_BUILD_JOBS','CARGO_PROFILE_TEST_DEBUG','CARGO_PROFILE_DEV_DEBUG','NO_PROXY') or k.startswith('GIT_CONFIG_KEY_') or k.startswith('GIT_CONFIG_VALUE_') or k=='GIT_CONFIG_COUNT'}
 return dict(env,CARGO_TARGET_DIR=str(R/'compiled'))
p.cargo=cargo
def sha(path):
 with path.open('rb') as s:return hashlib.file_digest(s,'sha256').hexdigest()
def read(path):return json.loads(path.read_bytes())
def put(path,data):path.write_bytes(json.dumps(data,sort_keys=True,indent=1).encode())
fx=R/'fixture'
assert sha(R/'wattle.py')=='7ebc0ad8d0385e3b8d7add9f990cd61a8c7df9f55faabe34185eab5bcde58916'
profile=R/'wattle-local-balanced.toml'
assert sha(profile)=='3ba95244fa54c57dd3503036a9bb88572e5c7896472e5c4294c737609e3759ca'
def exe(arm):
 if arm=='control':return R/'control/control.exe'
 assert arm=='both'
 pkg=R/'both-clean'
 binary=pkg/'package/vex-4ccc840-x86_64-pc-windows-msvc/vex.exe'
 data=read(pkg/'receipt.json')
 if arm=='both':assert data['source']==sha(R/('src-'+data['commit']+'.tgz'))
 assert data['sha256']==sha(binary) and data['commit']==read(R/'frozen.json')['candidate_commit'] and data['arm']==arm
 assert data['patch']==(None)
 return binary
def preflight(arm):
 folder=Path(tempfile.mkdtemp(prefix='check-'+arm+'-',dir=R))
 base=h.base_repository(folder,fx,p.PIN)
 clients={'control':exe('control'),'gated':exe(arm)}
 assert sha(clients['control'])!=sha(clients['gated'])
 rc=stage0.check(folder,{n:p.Fixture(base,n) for n in p.RENAMES},clients)
 if rc:raise RuntimeError('Stage 0 failed')
 put(R/arm/'stage0.json',dict(folder=folder.name,client=sha(clients['gated']),control=sha(clients['control'])))
def key(name):return name.split('.')[2]
names=wattle.runs(cpu=True)
jobs={}
for name in names:
 mark,test,arm,api,value=name.split('.')
 jobs[name]=dict(id=name,pair=test+'.'+api+'.'+value,position=0,arm='candidate',case=test,protocol=api,seed=int(value),context=4096,output_budget=512,heat='cold',repeat=0,warmups=0)
assert len(jobs)==16
stage4.workload=lambda case,pin:wattle.workload(fx,case)
cap.load=lambda case:read(case/'manifest.json')
settings0=cap.settings
def settings(*args):
 text,files,env=settings0(*args)
 env['VEX_FORCE_MUTATING_TURN']='1'
 env['VEX_MODEL_PROFILE']=str(profile)
 return text,files,env
cap.settings=settings
Q=R/'round3'
Q.mkdir(exist_ok=True)
out=Q/'records'
fixtures=Q/'inputs'
model=R/'model.gguf'
server=Path.home()/'vex503-b73db588e/cuda/llama-server.exe'
def prepare():
 fixtures.mkdir(exist_ok=True)
 out.mkdir(exist_ok=True)
 h.base_repository(out,fx,p.PIN)
 put(fixtures/'manifest.json',dict(rows=list(jobs.values()),cases={case:dict(tests=[wattle.failing(case)]) for case in wattle.TESTS}))
def config(arm):
 p0=read(R/'frozen.json')
 args=p0['server_args']
 args[0]=str(server)
 args[args.index('-m')+1]=str(model)
 assert 'b73db588' in sp.check_output([server,'--version'],text=True,stderr=sp.STDOUT)
 prof=dict(force_mutating_turn=True,host='Windows native',group='GPU supporting',scope='Wattle 1 native PowerShell',slot=1,server_args=args,server=p.SERVER,server_binary=sha(server),model=p.MODEL,template=p.TEMPLATE,client_profile=sha(profile),patch_sha256=None,arm_label='4ccc8401',candidate_commit=p0['candidate_commit'],candidate=sha(exe(arm)),control=None,manifest=sha(fixtures/'manifest.json'),test_set_sha256=sha(R/'wattle.py'),driver=p0['driver'],scorecard=p0['scorecard'],memory='Windows host physical usage, peak, commit charge and available memory. The swap column holds commit charge. Exclude this run from CPU and memory qualification.',launcher=sha(Path(__file__)),sample_driver=sha(R/'sample80.py'))
 (Q/arm).mkdir(exist_ok=True)
 dest=Q/arm/'native.json'
 if dest.exists():assert read(dest)==prof
 else:put(dest,prof)
 put(Q/arm/'round80.json',dict(rows=list(jobs.values())))
 return dest
def matches(folder):
 drift,first=wattle.drift(folder)
 assert not drift and first
 for f in ('request.json','forwarded.json'):
  body=read(folder/'round-00'/f)
  system=body.get('system')
  if system is None:system=[m['content'] for m in body['messages'] if m['role']=='system']
  if isinstance(system,list):system=''.join(x if isinstance(x,str) else x['text'] for x in system)
  assert hashlib.sha256(system.encode()).hexdigest()=='a493e60ba202818f5e98e342687faf14b4d5614d3deb4c05316290a1f48ac8a7'
 print(folder.name,first,'system matches',flush=True)
def proof(arm):
 prepare()
 name=next(n for n in names if key(n)==arm)
 dest=Path(tempfile.mkdtemp(prefix='proof-'+arm+'-',dir=R))
 receipt=prove(cap,cap,scripted,stage4,p,h,dest,out/'base',fixtures,config(arm),jobs[name],exe(arm))
 matches(dest/name)
 put(R/arm/'proof.json',dict(receipt,folder=dest.name))
 print(receipt)

if __name__=='__main__':
 {'preflight':preflight,'proof':proof,'prepare':lambda x:prepare()}[sys.argv[1]](sys.argv[2])
