from run import *
B=['--jinja','--ctx-size']
for name,args in [('slots-1',B+['8192','--parallel','1']),('slots-2',B+['8192','--parallel','2']),('slots-2-split',B+['8192','--parallel','2','--no-kv-unified']),('slots-4-split',B+['8192','--parallel','4','--no-kv-unified']),('slots-auto',B+['8192']),('slots-2-of-8192',B+['16384','--parallel','2','--no-kv-unified']),('cpu-moe',B+['8192','--parallel','1','--cpu-moe']),('n-cpu-moe-24',B+['8192','--parallel','1','--n-cpu-moe','24'])]:
    p=start(name,'coder',args)
    if not p: continue
    r=post('/completion',{'prompt':'The capital of France is','n_predict':4,'temperature':0}); b=status(p); stop(p)
    log=open(f'{W}/logs/{name}.log').read()
    g=lambda x:(re.findall(x,log) or ['?'])[-1]
    print(f"{name:16} anon {b['RssAnon']//1024:5} MiB  peak {b['VmHWM']//1024:6} MiB  slots {g(r'n_slots = (\d+)')}  window of a slot {g(r'n_ctx_slot = (\d+)')}  answer {r['content']!r}",flush=True)
