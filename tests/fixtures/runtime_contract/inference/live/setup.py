"""setup.py write|check FILE: program, model, server and machine of recorded runs, with their SHA-256. VEX, MODEL, SERVER, REPO and OPTIONS name them."""
import glob,hashlib,json,os,platform,subprocess,sys
def sha(p):
    h=hashlib.sha256()
    with open(p,'rb') as f:
        while part:=f.read(1<<24): h.update(part)
    return h.hexdigest()
def first(c): return (subprocess.run(c,shell=True,capture_output=True,text=True).stdout.strip().splitlines() or ['unknown'])[0]
E=os.environ; B=os.path.dirname(E['SERVER']); HERE=os.path.dirname(os.path.abspath(__file__))
def parts(): return {'program':sha(E['VEX']),'server':{os.path.basename(p):sha(p) for p in sorted({E['SERVER'],*glob.glob(B+'/*.so')})},'profile':sha(E['REPO']+'/models/local-balanced.toml'),'system_text':sha(E['REPO']+'/src/prompts/coder_system.txt'),'recorder':{n:sha(f'{HERE}/{n}') for n in('scenes.py','tasks.py')}}
def size(): return {'file':os.path.basename(E['MODEL']),'bytes':os.path.getsize(E['MODEL'])}
if sys.argv[1]=='write':
    number=lambda key,file: int(first(f"awk '/{key}/{{print int($2/1024)}}' {file}"))
    json.dump({'program_commit':E.get('COMMIT') or first(f"git -C '{E['REPO']}' rev-parse HEAD"),'model':{**size(),'sha256':sha(E['MODEL'])},'server_options':E['OPTIONS'],'request':{'temperature':0.25,'top_p':0.9,'max_tokens':4096},
     'host':{'system':platform.platform(),'cpu':first("grep -m1 'model name' /proc/cpuinfo | cut -d: -f2").strip(),'cores':os.cpu_count(),'memory_mib':number('MemTotal','/proc/meminfo'),'swap_mib':number('SwapTotal','/proc/meminfo')},'sha256':parts()},open(sys.argv[2],'w'),indent=1)
else:
    d=json.load(open(sys.argv[2])); now=parts(); wrong=[k for k in now if d['sha256'][k]!=now[k]]+([] if {k:d['model'][k] for k in('file','bytes')}==size() else ['model']); sys.exit(f'changed since the first run: {wrong}' if wrong else 0)
