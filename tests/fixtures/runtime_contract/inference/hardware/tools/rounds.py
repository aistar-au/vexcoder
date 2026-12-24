from run import *
import threading
out=open(f'{W}/logs/rounds.txt','a')
def say(*a):
    s=' '.join(map(str,a)); print(s,flush=True); out.write(s+'\n'); out.flush()
p=start('rounds','coder',['--ctx-size','8192','--parallel','1','--jinja'])
say('##',time.strftime('%T',time.gmtime()),open(f'{W}/logs/rounds.log').readline().strip())
io0=io(p); peak=[0]
def watch():
    while True:
        try: peak[0]=max(peak[0],status(p)['RssAnon'])
        except Exception: return
        time.sleep(1)
threading.Thread(target=watch,daemon=True).start()
T=post('/tokenize',{'content':open(f'{W}/v2/code.txt').read()})['tokens']
def ask(label,pr,n,cache):
    i=io(p); r=post('/completion',{'prompt':pr,'n_predict':n,'temperature':0,'ignore_eos':True,'cache_prompt':cache},7000); x=r['timings']
    say(f"{label}: prompt {len(pr)} | cached {x.get('cache_n')} read {x['prompt_n']} in {x['prompt_ms']/1000:.1f} s ({x['prompt_per_second']:.1f} t/s) | write {x['predicted_n']} in {x['predicted_ms']/1000:.1f} s ({x['predicted_per_second']:.2f} t/s) | disk {(io(p)-i)/1048576:.0f} MiB")
def mem(l): s=status(p); say(l,'anon %.0f file %.0f peak anon %.0f HWM %.0f disk since start %.0f MiB'%(s['RssAnon']/1024,s['RssFile']/1024,peak[0]/1024,s['VmHWM']/1024,(io(p)-io0)/1048576),'oom',open('/proc/vmstat').read().split('oom_kill ')[1].split()[0])
ask('warm',T[:50],8,False)
for d in (1000,2000,4000,6000):
    for r in (1,2):
        o=20000*r; ask(f'depth {d} run {r}',T[o:o+d],60,False)
mem('after part 1:')
for r in (1,2):
    B=T[60000*r:60000*r+6400]; O=T[60000*r+10000:60000*r+10300]
    ask(f'round {r} a first',B[:6000],1,True)
    ask(f'round {r} b +300 at the end',B[:6000]+O,60,True)
    ask(f'round {r} c 1000 tokens removed after 1700',B[:1700]+B[2700:6000]+O,60,True)
mem('after part 2:'); stop(p); say('END')
