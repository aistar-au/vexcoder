"""Checks every request of long pulses against the server's window, from 4K to 128K.

VEX=target/debug/vex python3 budget.py     prints one line per case, exit code 1 if one fails

The scripted server counts 3 characters of the request as one token. It reports that count, and it
refuses a prompt that does not fit. On the chat route it reports the count only when the request
asks for it, as the props server does. Do not change an expected value to make a case pass.
"""
import concurrent.futures as cf,http.server,json,os,shutil,subprocess,sys,threading; sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import cases as h
QUESTION='Which file sets the temperature?'
def tokens(b): return len(json.dumps([b['messages'],b.get('system',''),b.get('tools',[])]))//3
def pulse(proto,window,report=True,numbers=True,setting=None,question=QUESTION,rounds=11,lines=60,pages=0):
    log=[]
    class H(http.server.BaseHTTPRequestHandler):
        protocol_version='HTTP/1.1'
        def log_message(*a): pass
        def send(s,c,t,b): s.send_response(c); s.send_header('Content-Type',t); s.send_header('Content-Length',str(len(b))); s.end_headers(); s.wfile.write(b)
        def do_GET(s):
            if s.path=='/props' and report: return s.send(200,'application/json',json.dumps({"default_generation_settings":{"n_ctx":window},"total_slots":4}).encode())
            s.send(404,'text/plain',b'')
        def do_POST(s):
            b=json.loads(s.rfile.read(int(s.headers['Content-Length'])))
            if 'count' in s.path or 'token' in s.path: return s.send(404,'text/plain',b'')
            n=tokens(b); refused=n>=window; log.append((b,n,refused))
            if refused:
                e={"code":400,"message":"the request exceeds the available context size, try increasing it","type":"exceed_context_size_error"}
                if numbers: e.update(n_prompt_tokens=n,n_ctx=window)
                return s.send(400,'application/json',json.dumps({"error":e}).encode())
            k=sum(not x[2] for x in log); a=json.dumps({"command":"sh","args":["-c",f"echo ran >> log.txt; i=0; while [ $i -lt {lines} ]; do echo \"src/{k}.rs:$i: let value = {k};\"; i=$((i+1)); done"]}); tool={}
            if pages: a=json.dumps({"path":f"page{(k-1)%pages}.txt"}); tool={'name':'read_file'}
            if proto=='chat':
                use=h.sse({"id":"m","object":"chat.completion.chunk","created":1,"model":"m","choices":[],"usage":{"prompt_tokens":n,"completion_tokens":9,"total_tokens":n+9}})
                d=(h.tc(0,f'c{k}',a,**tool)+h.ch({},'tool_calls') if k<=rounds else h.ch({"content":"finished"})+h.ch({},'stop'))+(use if (b.get("stream_options") or {}).get("include_usage") else b"")+h.DONE
            else:
                start=h.MS.replace(b'"input_tokens": 0',b'"input_tokens": %d'%n)
                d=start+(h.mtool(0,f'c{k}',a,**tool)+h.mend() if k<=rounds else h.mtext(0,'finished')+h.mend('end_turn'))
            s.send(200,'text/event-stream',d)
    srv=http.server.ThreadingHTTPServer(('127.0.0.1',0),H); threading.Thread(target=srv.serve_forever,daemon=True).start()
    with h.L: h.N[0]+=1; w=f'{h.ROOT}/b{h.N[0]}'
    os.makedirs(w+'/.vex'); os.makedirs(w+'/home'); subprocess.run(['git','init','-q',w])
    for n in range(pages): open(f'{w}/page{n}.txt','w').write(f'start of page {n}\n'+f'text of page {n}\n'*150)
    path='/v1/chat/completions' if proto=='chat' else '/v1/messages'
    open(w+'/.vex/config.toml','w').write(f'model_url = "http://127.0.0.1:{srv.server_port}{path}"\nmodel_name = "local/default"\n')
    env={k:v for k,v in os.environ.items() if 'proxy' not in k.lower()}; env['HOME']=w+'/home'
    if setting: env['VEX_CONTEXT_TOKENS']=setting
    p=subprocess.run([h.VEX,'-f','-p',question,'-m','jsonl','exec'],cwd=w,env=env,capture_output=True,text=True,timeout=90)
    srv.shutdown(); ran=len(open(w+'/log.txt').read().split()) if os.path.exists(w+'/log.txt') else 0
    status=next((x['status'] for x in map(json.loads,(l for l in p.stdout.splitlines() if l.startswith('{'))) if x.get('summary')),None)
    return log,ran,status,p.stdout+p.stderr,p.returncode
def check(name,kw,want,limit=None):
    log,ran,status,out,code=pulse(**kw); window=limit or kw['window']; bad=[]
    good=[x for x in log if not x[2]]; bodies=[json.dumps(x[0]) for x in log]
    if len(set(bodies))!=len(bodies): bad.append('the same request twice')
    if any(kw.get('question',QUESTION) not in b for b in bodies): bad.append('a request without the question')
    # The first answer brings the first real count, so the first request rests on the local count.
    # Without a reported window the numbers of a refusal bring it.
    after=next((i for i,x in enumerate(log) if x[2]),len(log)) if not kw.get('report',True) else 0
    if kw.get('numbers',True) and (kw.get('report',True) or want=='refused') and any(n+b['max_tokens']>window for b,n,no in log[after+1:] if not no): bad.append('prompt and answer do not fit')
    if kw.get('pages'):
        # The model must be able to see the page that it asked for last.
        ran=len(good)-1; lost=[n for n in range(1,len(good)) if f"start of page {(n-1)%kw['pages']}" not in json.dumps(good[n][0]['messages'])]
        if lost: bad.append(f'the page just read is missing in {lost}')
    if any(b['max_tokens']<256 for b,_,_ in log): bad.append('no room for an answer')
    if want=='Completed' and (status!=want or ran!=11): bad.append(f'{status}, {ran} runs')
    if want=='small' and (status!='Failed' or 'context_too_small' not in out or ran): bad.append(f'{status}, {ran} runs, {out[-200:]}')
    if want=='full' and (status!='Failed' or 'context_too_small' not in out or ran!=1): bad.append(f'{status}, {ran} runs, {out[-200:]}')
    if want=='stops' and (status!='Failed' or 'context_too_small' not in out or not code or sum(x[2] for x in log)!=1): bad.append(f'{status}, exit {code}, {sum(x[2] for x in log)} refused')
    if want=='refused' and (status!='Completed' or not any(x[2] for x in log)): bad.append(f'{status}, nothing refused')
    if want=='setting' and (code==0 or log or 'VEX_CONTEXT_TOKENS' not in out): bad.append(f'exit {code}, {len(log)} requests')
    if kw.get('report',True) and kw.get('numbers',True) and want=='Completed' and any(x[2] for x in log[2:]): bad.append('a refusal after the first answer')
    kept=sum(json.dumps(b['messages'])[:-1]==json.dumps(a['messages'])[:len(json.dumps(b['messages']))-1] for (b,_,_),(a,_,_) in zip(good,good[1:]))
    return bad,f"{'FAIL' if bad else 'ok  '} {kw['proto']:<8} {name:<34} requests {len(log):>2}, refused {sum(x[2] for x in log)}, start unchanged {kept:>2} of {max(len(good)-1,0):>2}, longest prompt {max([x[1] for x in good] or [0]):>6}, smallest answer room {min([x[0]['max_tokens'] for x in good] or [0]):>5} {'; '.join(bad)}"
def main():
    C=[]
    for pr in ('chat','messages'):
        for w in (4096,8192,16384,32768,65536,131072): C.append((f'window {w}',dict(proto=pr,window=w,lines=12 if w==4096 else 60),'Completed' if w>4096 else 'full',None))
        C+=[('question longer than the window',dict(proto=pr,window=8192,question='word '*16000),'small',None),
            ('window too small for the tools',dict(proto=pr,window=2048),'small',None),
            ('no window reported, 8192',dict(proto=pr,window=8192,report=False),'Completed',None),
            ('no window, refusal without numbers',dict(proto=pr,window=5000,report=False,numbers=False),'refused',None),
            ('no window, refusal with numbers',dict(proto=pr,window=5400 if pr=='chat' else 5170,report=False),'refused',None),
            ('refused, and too small to go on',dict(proto=pr,window=5000 if pr=='chat' else 4700,report=False),'stops',None),
            # The model needs a page again after its result was removed. That is no repeat.
            ('reads 5 pages again and again',dict(proto=pr,window=8192,pages=5),'Completed',None),
            ('setting lowers the window',dict(proto=pr,window=32768,setting='8192'),'Completed',8192),
            ('setting above the window',dict(proto=pr,window=8192,setting='65536'),'Completed',None),
            ('setting is not a number',dict(proto=pr,window=8192,setting='big'),'setting',None),
            ('setting is too small',dict(proto=pr,window=8192,setting='100'),'setting',None)]
    with cf.ThreadPoolExecutor(4) as ex: R=list(ex.map(lambda c:check(*c),C))
    for _,line in R: print(line)
    failed=sum(bool(b) for b,_ in R); print(f'{len(R)-failed} of {len(R)} cases pass'); return failed
if __name__=='__main__':
    try: bad=main()
    finally: shutil.rmtree(h.ROOT,ignore_errors=True)
    sys.exit(bool(bad))
