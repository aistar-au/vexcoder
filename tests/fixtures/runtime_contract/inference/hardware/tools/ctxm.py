"""Requests with real tools and four kinds of text: token counts, and correctness as the window fills.
ctxm.py tokens <out.json>            no inference, needs a running server
ctxm.py live <window> <out.jsonl> <depth,depth,..> [kind ...]"""
import sys,os; sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from run import *
import random,glob
REPO='REPO'
rec=json.load(open(W+'/v2/chat.record.json'))['requests'][0]['request']
SYS=rec['messages'][0]; TOOLS=rec['tools']
OPT={k:rec[k] for k in ('model','parallel_tool_calls','tool_choice')}
def sh(c): return subprocess.run(c,shell=True,capture_output=True,text=True,cwd=REPO).stdout
def corpora():
    r=random.Random(7)
    return {'source code':open(REPO+'/src/runtime/task_document.rs').read()+sh('cat src/app/layout.rs src/runtime/envelope.rs src/local_api.rs'),
     'command output':sh('git log --stat --format="commit %h%n    %s" -n 60 b515d29 -- src tests')+sh('ls -lR --time-style=long-iso src | cut -c1-200'),
     'number table':'step,latency_ms,bytes_in,bytes_out,ratio,load\n'+'\n'.join(f'{i},{r.uniform(1,900):.3f},{r.randrange(10**6)},{r.randrange(10**7)},{r.random():.4f},{r.uniform(0,8):.2f}' for i in range(2000)),
     'prose':re.sub(r'\n{3,}','\n\n',sh('cat adr/ADR-0[0-2]*.md'))}
EXT={'source code':'rs','command output':'log','number table':'csv','prose':'md'}
def fact(kind,i,v): return {'source code':f'const RELEASE_CODE_{i:02}: u32 = {v};','command output':f'RELEASE_CODE_{i:02}={v}','number table':f'RELEASE_CODE_{i:02},{v}','prose':f'The value of RELEASE_CODE_{i:02} is {v}.'}[kind]
def local(texts): return json.loads(subprocess.run([W+'/tk/target/release/tk'],input=json.dumps(texts),capture_output=True,text=True,check=True).stdout)
def tok(t): return len(post('/tokenize',{'content':t,'add_special':False,'parse_special':True})['tokens'])
def templ(msgs,tools=TOOLS): return tok(post('/apply-template',{'messages':msgs,**({'tools':tools} if tools else {})})['prompt'])
def convo(kind,n,lines_chars=2600):
    """n finished reads. Returns messages, facts and the parts of the project."""
    r=random.Random(hash_(kind)); text=corpora()[kind].split('\n'); msgs=[SYS,{'role':'user','content':'Read the project files one after another. I will ask about them afterwards.'}]; facts=[]; parts={}; pos=0
    for i in range(1,n+1):
        part=[]; size=0
        while size<lines_chars: part.append(text[pos][:300]); size+=len(part[-1])+1; pos+=1
        v=r.randrange(10000,99999); facts.append(v); part.insert(len(part)//2,fact(kind,i,v))
        path=f'part_{i:02}.{EXT[kind]}'; body='\n'.join(part)+'\n'; parts[path]=body; cid=f'tx_{i:032x}'
        num='\n'.join(f'{k:5}\t{l}' for k,l in enumerate(part,1))
        msgs+=[{'role':'assistant','content':f'I will read {path}.','tool_calls':[{'id':cid,'type':'function','function':{'name':'read_file','arguments':json.dumps({'path':path})}}]},
          {'role':'tool','tool_call_id':cid,'content':f'Read {path}: {len(body)} chars, {len(part)} lines. Snapshot included below for model context.\nContent for model context:\n--- {path} ---\n{num}\n--- end {path} ---'}]
    return msgs,facts,parts
def hash_(s): return sum(ord(c)*31**i for i,c in enumerate(s))%10**9
def local_msgs(msgs,tools=TOOLS):
    """The way admission.rs counts: text of each message plus 6, name and arguments plus 6. Fixed: system text and tools."""
    texts=[]; frames=0
    for m in msgs:
        if m['role']=='system': texts.append(m['content']); continue
        frames+=6
        if m.get('content'): texts.append(m['content'])
        for t in m.get('tool_calls') or []: texts+= [t['function']['name'],t['function']['arguments']]; frames+=6
    return sum(local(texts))+frames+(local([json.dumps(tools,separators=(',',':'))])[0] if tools else 0)
def tokens(out):
    rows=[]
    f=local_msgs([SYS]); m=templ([SYS,{'role':'user','content':'x'}]); mm=templ([SYS,{'role':'user','content':'x'}],None)
    rows.append({'what':'instructions and tools','local':f,'model':m,'model_without_tools':mm})
    for kind,text in corpora().items():
        for n in (500,1000,2000,4000,8000,16000):
            s=text[:n]; rows.append({'what':'plain','kind':kind,'chars':len(s),'local':local([s])[0],'model':tok(s)})
        base,_,_=convo(kind,0); lb=local_msgs(base); mb=templ(base)
        for n in (1,2,4,6,8):
            c,_,_=convo(kind,n); rows.append({'what':'chat','kind':kind,'reads':n,'local_total':local_msgs(c),'model_total':templ(c),'local_growth':local_msgs(c)-lb,'model_growth':templ(c)-mb})
    json.dump(rows,open(out,'w'),indent=1)
    for r in rows: print(r)
def chat(msgs,n):
    b={**OPT,'messages':msgs,'tools':TOOLS,'max_tokens':n,'temperature':0,'seed':1,'cache_prompt':True,'stream':False}
    t=time.time(); r=post('/v1/chat/completions',b,7000); return b,r,time.time()-t
def live(window,out,depths,kinds):
    p=start(f'ctx-{window}','coder',['--ctx-size',str(window),'--parallel','1','--jinja','--seed','1'])
    try:
      for kind in kinds:
        n=0; sizes={}
        for d in depths:
            while templ(convo(kind,n+1)[0])<=d: n+=1
            if n==0: print('SKIP',kind,d,'one read does not fit',flush=True); continue
            msgs,facts,parts=convo(kind,n); k=max(1,(n+1)//2)
            probes=[('recall',f'Without reading again: what are the values of RELEASE_CODE_01 and RELEASE_CODE_{n:02}? Answer with the two numbers only.'),
                    ('edit',f'Use edit_file once to change the value of RELEASE_CODE_{k:02} from {facts[k-1]} to 11111. Change nothing else.')]
            for name,q in probes:
                io0=io(p); m=msgs+[{'role':'user','content':q}]; body,r,sec=chat(m,400); c=r['choices'][0]; msg=c['message']; calls=msg.get('tool_calls') or []; note=''
                if name=='recall':
                    nums=re.findall(r'\d{5}',msg.get('content') or ''); ok=nums in ([str(facts[0]),str(facts[n-1])],[str(facts[0])] if n==1 else None) and not calls; note=repr(msg.get('content'))[:90]
                else:
                    ok=False; note=f'{len(calls)} calls'
                    if len(calls)==1:
                        try:
                            a=json.loads(calls[0]['function']['arguments']); path=f'part_{k:02}.{EXT[kind]}'; b=parts[path]; hits=b.count(a.get('old_str','')) if a.get('old_str') else 0
                            ok=calls[0]['function']['name']=='edit_file' and a.get('path')==path and hits==1 and b.replace(a['old_str'],a['new_str'])==b.replace(str(facts[k-1]),'11111'); note=f"{calls[0]['function']['name']} {a.get('path')} matches {hits}"
                        except Exception as e: note=repr(e)[:80]
                t=r['timings']; u=r['usage']; s=status(p)
                row={'window':window,'kind':kind,'reads':n,'probe':name,'ok':ok,'note':note,'finish':c['finish_reason'],'local':local_msgs(m),'prompt_tokens':u['prompt_tokens'],'completion_tokens':u['completion_tokens'],'cached':t['cache_n'],'read':t['prompt_n'],'read_s':round(t['prompt_ms']/1000,1),'write_tps':round(t['predicted_per_second'],2),'seconds':round(sec,1),'disk_mib':round((io(p)-io0)/2**20),'anon_mib':s['RssAnon']//1024,'peak_rss_mib':s['VmHWM']//1024}
                print(json.dumps(row),flush=True); open(out,'a').write(json.dumps({**row,'request':body,'response':r})+'\n')
    finally: stop(p); print('END',window,flush=True)
if __name__=='__main__':
    a=sys.argv
    if a[1]=='tokens': tokens(a[2])
    else:
        while os.path.exists(W+'/ctx/hold'): time.sleep(2)
        live(int(a[2]),a[3],[int(x) for x in a[4].split(',')],a[5:] or list(EXT))
