from pathlib import Path
import subprocess as sp,os,sys,hashlib
r=Path.cwd()
pin="55eb721bcdafcf7c0797a36830c1a36a9833ffcf"
for f,d in [('wattle.py','7ebc0ad8d0385e3b8d7add9f990cd61a8c7df9f55faabe34185eab5bcde58916'),('baseline.pack','f3d0331303d6fc3935e9d1099e98eeeacea4664828700fa811d55c8677e03883'),('wattle-local-balanced.toml','3ba95244fa54c57dd3503036a9bb88572e5c7896472e5c4294c737609e3759ca')]:
 assert hashlib.sha256((r/f).read_bytes()).hexdigest()==d
fx=r/'fixture'
if not fx.exists():
 fx.mkdir()
 sp.run(['git','init','-q'],cwd=fx,check=True)
 (fx/'.git/shallow').write_bytes((pin+'\n').encode())
 with open('baseline.pack','rb') as src:sp.run(['git','index-pack','--stdin'],cwd=fx,stdin=src,check=True)
 sp.run(['git','checkout','--detach',pin],cwd=fx,check=True)
assert sp.check_output(['git','rev-parse','HEAD^{tree}'],cwd=fx).decode().strip()=='b9e7f096bb255c43e8f02bfe472bf05555107678'
sp.run([sys.executable,'-I','wattle.py','selftest',str(fx)],check=True)
sp.run(['cargo','fetch','--locked','--target','x86_64-pc-windows-msvc'],cwd=fx,check=True)
os.environ['CARGO_TARGET_DIR']=str(r/'compiled')
sp.run(['cargo','test','--locked','--offline','--lib','--no-run'],cwd=fx,check=True)
print('Ready')
