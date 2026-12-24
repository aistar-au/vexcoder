# usage: row.py model ctx longprompt_tokens(0=skip) [extra server args]
from run import *
import threading
sys.argv=sys.argv
m,ctx,long=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]); extra=sys.argv[4:]
tag=f'row-{m}-{ctx}'+('-'+'_'.join(extra).replace('/','') if extra else '')+('-code' if os.environ.get('CODE') else '')+('-rp' if os.environ.get('REPACK') else '')
CG='/sys/fs/cgroup/memory'+[l.split(':')[2].strip() for l in open('/proc/self/cgroup') if ':memory:' in l][0]
def cg(k): return int(open(f'{CG}/{k}').read())
def stat(k): return int(re.search(rf'^{k} (\d+)',open(f'{CG}/memory.stat').read(),re.M)[1])
out=open(f'{W}/logs/rows30.txt','a')
def say(*a):
    s=' '.join(map(str,a)); print(s,flush=True); out.write(s+'\n'); out.flush()
words='river stone market window garden letter engine candle bridge winter paper silver'.split()
def text(n,s): return ' '.join(words[(i*7+i*i*s)%len(words)] for i in range(n))
say('##',time.strftime('%T',time.gmtime()),tag)
t=time.time(); p=start(tag,m,(['--ctx-size',str(ctx)] if ctx else [])+['--parallel','1','--jinja']+extra)
if not p: say('server did not start'); sys.exit(1)
say(open(f'{W}/logs/{tag}.log').readline().strip().replace(W+'/',''))
peak=dict(anon=0,rss=0,cganon=0); run=True
def watch():
    while run:
        try: s=status(p); peak['anon']=max(peak['anon'],s['RssAnon']); peak['rss']=max(peak['rss'],s['VmRSS']); peak['cganon']=max(peak['cganon'],stat('rss')//1024)
        except Exception: pass
        time.sleep(1)
threading.Thread(target=watch,daemon=True).start()
def ask(label,pr,n,cache=False):
    i=io(p); x=post('/completion',{'prompt':pr,'n_predict':n,'temperature':0,'ignore_eos':True,'cache_prompt':cache},7000)['timings']; d=io(p)-i; s=status(p)
    say(f"{label}: read {x['prompt_n']} tok {x['prompt_ms']/1000:.1f} s {x['prompt_per_second']:.2f} t/s | write {x['predicted_n']} tok {x['predicted_per_second']:.2f} t/s | disk {d/1048576:.0f} MiB | anon {s['RssAnon']/1024:.0f} file {s['RssFile']/1024:.0f} MiB")
say('start s %.1f'%(time.time()-t),'rest anon %.1f file %.1f MiB'%(status(p)['RssAnon']/1024,status(p)['RssFile']/1024))
ask('warm','Write a story about a lighthouse.',8)
ask('short1','Write a story about a lighthouse.',40); ask('short2','Write a story about a lighthouse.',40)
ask('read500',text(500,1),1)
if long and os.environ.get('CODE'):
    toks=post('/tokenize',{'content':open(f'{W}/v2/code.txt').read()})['tokens'][:long]
    ask('code',toks,int(os.environ['CODE'])); ask('after code, new chat','Write a story about a lighthouse.',40)
elif long: ask('long',text(long,2),20)
run=False
say('peak anon %.0f rss %.0f HWM %.0f cgroup-anon %.0f MiB'%(peak['anon']/1024,peak['rss']/1024,status(p)['VmHWM']/1024,peak['cganon']/1024),'oom',open('/proc/vmstat').read().split('oom_kill ')[1].split()[0])
stop(p)
for l in open(f'{W}/logs/{tag}.log'):
    if re.search(r'projected to|will leave|cannot meet|reduced from|set by user|unable|KV buffer|compute buffer size|output buffer|n_ctx_seq  |Mapped model|capping',l) : say('   '+l.strip()[14:150])
