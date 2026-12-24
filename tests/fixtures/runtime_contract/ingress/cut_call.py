"""A call that the output limit cuts: it never runs, and it is asked for once more with more room.

VEX=target/debug/vex python3 cut_call.py

Each case runs twice: the server reports no usage, and the server reports the length of the prompt.
Large arguments must be admitted or refused alike on both protocols. They also run with a report that
cannot be true, 1 token or ten times too many. The program then uses a half or three times its own count.
"""
import concurrent.futures as cf,http.server,json,os,re,shutil,socket,subprocess,sys,tempfile,threading,time,urllib.request
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import cases as c
TEXT='\n'.join(f'line {n}' for n in range(40)); FILE=json.dumps({"path":"out.txt","content":TEXT})
def tokens(b): return len(json.dumps([b['messages'],b.get('system',''),b.get('tools',[])]))//3
def call(pr,k,args,reason,name='write_file'):
    if pr=='chat': return c.tc(0,f'c{k}',args,name)+c.ch({},{'cut':'length','ok':'tool_calls'}[reason])+c.DONE
    return c.MS+c.mtool(0,f'c{k}',args,name)+c.mend({'cut':'max_tokens','ok':'tool_use'}[reason])
def large(kib): return '\n'.join(('line %d '%n*(kib*1024//400//9+1))[:kib*1024//400] for n in range(400))
def text(pr): return c.ch({"content":"Half an ans"})+c.ch({},'length')+c.DONE if pr=='chat' else c.MS+c.mtext(0,'Half an ans')+c.mend('max_tokens')
def api(w,env):
    """The same pulse through the local API. Returns its events."""
    s=socket.socket(); s.bind(('127.0.0.1',0)); port=s.getsockname()[1]; s.close(); url=f'http://127.0.0.1:{port}/v1/'
    p=subprocess.Popen([c.VEX,'-f','serve'],cwd=w,env={**env,'VEX_API_HOST':'127.0.0.1','VEX_API_PORT':str(port),'VEX_API_KEY':'test'},stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    open_=urllib.request.build_opener(urllib.request.ProxyHandler({})).open
    try:
        for _ in range(100):
            try: open_(url+'health',timeout=5).read(); break
            except urllib.error.HTTPError: break
            except OSError: time.sleep(.1)
        def post(path,body): return open_(urllib.request.Request(url+path,json.dumps(body).encode(),{'Content-Type':'application/json','Authorization':'Bearer test'}),timeout=20)
        events=[]
        for x in post('pulses',{"type":"submit_input","request_id":"r1","input":"Write out.txt"}):
            if not x.startswith(b'data:'): continue
            e=json.loads(x[5:]); events.append(e); s=e.get('signal',e)
            if s.get('type')=='approval_request': post('approve',{"type":"approve_capability","request_id":e['request_id'],"task_id":e['task_id'],"capability":s['capability'],"scope":"once"}).read()
        return events
    finally: p.kill(); p.wait()
def pulse(pr,window,plan,serve=False,report='missing',kib=0):
    log=[]
    class H(http.server.BaseHTTPRequestHandler):
        protocol_version='HTTP/1.1'
        def log_message(*a): pass
        def send(s,code,kind,b): s.send_response(code); s.send_header('Content-Type',kind); s.send_header('Content-Length',str(len(b))); s.end_headers(); s.wfile.write(b)
        def do_GET(s): s.send(200,'application/json',json.dumps({"default_generation_settings":{"n_ctx":window},"total_slots":1}).encode()) if s.path=='/props' else s.send(404,'text/plain',b'')
        def do_POST(s):
            b=json.loads(s.rfile.read(int(s.headers['Content-Length'])))
            if 'count_tokens' in s.path: return s.send(404,'text/plain',b'')
            k=len(log); n=tokens(b); log.append((b,n)); said={'missing':0,'true':n,'too low':1,'too high':10*n}[report]; step=plan[k] if k<len(plan) else 'end'
            show=json.dumps({"command":"sh","args":["-c",f"echo ran >> log.txt; i=0; while [ $i -lt 60 ]; do echo \"src/{k}.rs:$i: let value = {k};\"; i=$((i+1)); done"]})
            d={'show':lambda:call(pr,k,show,'ok','run_command'),'cut':lambda:call(pr,k,FILE,'cut'),'half':lambda:call(pr,k,FILE[:90],'cut'),
                'write':lambda:call(pr,k,FILE,'ok'),'extra':lambda:call(pr,k,json.dumps({"path":"out.txt","content":"no","zzz":1}),'ok'),'broken':lambda:call(pr,k,FILE[:90],'ok'),'text':lambda:text(pr),'lost':lambda:call(pr,k,FILE,'ok')[:-60 if pr=='messages' else -(len(c.DONE)+80)],
                'commit':lambda:call(pr,k,json.dumps({"message":"m"}),'cut','git_commit'),'end':lambda:c.OKC if pr=='chat' else c.OKM,'large':lambda:call(pr,k,json.dumps({"path":"out.txt","content":large(kib)}),'ok')}[step]()
            if pr=='messages': d=d.replace(b'"input_tokens": 0',b'"input_tokens": %d'%said)
            if said and pr=='chat' and (b.get("stream_options") or {}).get("include_usage"): d=d.replace(c.DONE,c.sse({"id":"m","object":"chat.completion.chunk","created":1,"model":"m","choices":[],"usage":{"prompt_tokens":said,"completion_tokens":9,"total_tokens":said+9}})+c.DONE)
            s.send(200,'text/event-stream',d)
    srv=http.server.ThreadingHTTPServer(('127.0.0.1',0),H); threading.Thread(target=srv.serve_forever,daemon=True).start()
    w=tempfile.mkdtemp(dir=c.ROOT); os.makedirs(w+'/.vex'); os.makedirs(w+'/home'); subprocess.run(['git','init','-q',w])
    path='/v1/chat/completions' if pr=='chat' else '/v1/messages'
    open(w+'/.vex/config.toml','w').write(f'model_url = "http://127.0.0.1:{srv.server_port}{path}"\nmodel_name = "local/default"\n')
    env={**{k:v for k,v in os.environ.items() if 'proxy' not in k.lower()},'HOME':w+'/home'}
    if serve: events=api(w,env); srv.shutdown(); return log,events
    p=subprocess.run([c.VEX,'-f','-p','Write out.txt','-m','jsonl','exec'],cwd=w,env=env,capture_output=True,text=True,timeout=90)
    srv.shutdown(); read=lambda f: open(f'{w}/{f}').read() if os.path.exists(f'{w}/{f}') else None
    lines=[json.loads(x) for x in p.stdout.splitlines() if x.startswith('{')]
    return log,read('out.txt'),len((read('log.txt') or '').split()),next((x['status'] for x in lines if x.get('summary')),None),p.returncode,lines
def check(name,pr,window,plan,want,report):
    log,text,ran,status,code,lines=pulse(pr,window,plan,report=report); bad=[]; limits=[b['max_tokens'] for b,_ in log]
    done=want=='Completed'; at=next((i for i,s in enumerate(plan) if s in('cut','half','commit')),len(log))
    if any(x.get('command_history') for x in lines): bad.append('a call that did not run is in the command history')
    if status!=want or (code==0)!=done: bad.append(f'{status}, exit {code}')
    if (text==TEXT)!=done: bad.append('the file is wrong')
    if ran!=plan.count('show'): bad.append(f'{ran} commands')
    if len(log)!=len(plan)+done: bad.append(f'{len(log)} requests')
    if len(log)>at+1:
        if limits[at+1]<=limits[at]: bad.append('no more room')
        after=json.dumps(log[at+1][0]['messages'])
        if 'did not run' not in after or f'You now have {limits[at+1]} tokens' not in after: bad.append('the model is not told')
        if 'Write out.txt' not in after: bad.append('the question is gone')
        old,new=(json.dumps(log[i][0]['messages'])[:-1] for i in(at,at+1))
        if not new.startswith(old) and log[at][1]+2*limits[at]+window//8<=window: bad.append('history removed without need')
    if any(n+b['max_tokens']>window for b,n in log[1:]): bad.append('prompt and answer do not fit')
    return bad,f"{'FAIL' if bad else 'ok  '} {pr:<8} {name:<34} usage {report:<8} requests {len(log):>2}, output limits {limits[at:at+2]}, {status} {'; '.join(bad)}"
def check_large(pr,kib,report,fits):
    """The write is done once in any case. Only the next request can be refused."""
    log,text,ran,status,code,lines=pulse(pr,131072,['large'],report=report,kib=kib); bad=[]; out=json.dumps(lines)
    if text!=large(kib): bad.append('the file is wrong')
    if fits and (status!='Completed' or code or len(log)!=2): bad.append(f'{status}, {len(log)} requests')
    if not fits and (status!='Failed' or not code or len(log)!=1 or 'context_too_small' not in out): bad.append(f'{status}, {len(log)} requests')
    # The program's estimate of the part of the prompt that never changes.
    fixed=re.search(r'the instructions and tools (\d+)',out); fixed=int(fixed[1]) if fixed else None
    return bad,f"{'FAIL' if bad else 'ok  '} {pr:<8} {f'arguments of {kib} KiB, window 131072':<34} usage {report:<8} requests {len(log):>2}, {status}, fixed part {fixed} {'; '.join(bad)}",fixed
def main():
    os.makedirs(c.ROOT,exist_ok=True); C=[]
    for pr in('chat','messages'):
        for window in(8192,16384,32768):
            for n in(0,4,8): C.append((f'{window}, {n} long results before',pr,window,['show']*n+['cut','write'],'Completed'))
        C+=[('half of the arguments',pr,16384,['half','write'],'Completed'),('cut twice',pr,16384,['cut','cut'],'Failed'),('half twice',pr,16384,['show','half','half'],'Failed'),
            ('then wrong arguments, then right',pr,16384,['cut','extra','write'],'Completed'),('broken arguments, then right',pr,16384,['broken','write'],'Completed'),
            ('broken arguments twice',pr,16384,['broken','broken'],'Failed'),('wrong arguments twice',pr,16384,['extra','extra'],'Failed'),
            ('broken, then cut, then right',pr,16384,['broken','cut','write'],'Completed'),('broken, good, wrong, good',pr,16384,['broken','show','extra','write'],'Completed'),('broken, cut, broken',pr,16384,['broken','cut','broken'],'Failed'),('cut, then broken twice',pr,16384,['cut','broken','broken'],'Failed'),
            ('a cut commit is no command',pr,16384,['commit','write'],'Completed'),
            ('text cut, no call',pr,16384,['text'],'Failed'),('connection lost, no limit',pr,16384,['lost'],'Failed')]
    with cf.ThreadPoolExecutor(3) as ex: R=list(ex.map(lambda a:check(*a),[(*case,report) for report in('missing','true') for case in C]))
    # The program counts 344 tokens for 1 KiB of this text and 2,206 for its instructions and tools. There is room for 121,856.
    # 100 KiB: 36,600, three times is 109,700. 150 KiB: 53,700 and 161,200. 400 KiB: 139,600, a half is 69,800. 900 KiB: a half is 155,300.
    # A true report is about 1.7 times: 150 KiB needs 93,000.
    LARGE=[(pr,kib,report,kib in fit) for report,fit in(('missing',(100,150)),('true',(100,150)),('too low',(100,150,400)),('too high',(100,))) for kib in(100,150,400,900) for pr in('chat','messages')]
    with cf.ThreadPoolExecutor(3) as ex: big=list(ex.map(lambda a:check_large(*a),LARGE))
    est={(a[0],a[2]):b[2] for a,b in zip(LARGE,big) if a[1]==900}; R+=[b[:2] for b in big]
    for pr in('chat','messages'):
        own=est[pr,'missing'] or 0; bad=[]
        if est[pr,'too low']!=(own+1)//2: bad.append('1 token is not taken as a half')
        if est[pr,'too high']!=3*own: bad.append('too many are not taken as three times')
        if est[pr,'true'] in(None,own) or not own/2<est[pr,'true']<3*own: bad.append('a true report does not change the estimate')
        R.append((bad,f"{'FAIL' if bad else 'ok  '} {pr:<8} {'estimate of the fixed part':<34} "+', '.join(f'usage {u} {est[pr,u]}' for u in('missing','true','too low','too high'))+' '+'; '.join(bad)))
    if any(est['chat',u]!=est['messages',u] for u in('missing','too low','too high')): R.append((['x'],'FAIL the protocols estimate differently'))
    for _,line in R: print(line)
    for pr in('chat','messages'):
        log,events=pulse(pr,16384,['cut','write'],True); sig=[e.get('signal',e) for e in events]; states=[(s['tool_call_id'],s['status']) for s in sig if s.get('type')=='tool_call_status_updated']
        bad=[]; cut=[i for i,s in states if s=='cancelled']; lines=[s['line'] for s in sig if s.get('type')=='transcript_line']; results=[s for s in sig if s.get('type') in('tool_call_completed','tool_call_failed')]
        if len(cut)!=1: bad.append(f'cancelled: {states}')
        if not any(l.startswith('[cut call] write_file was cut at') for l in lines): bad.append(f'no reason: {lines}')
        if len(results)!=1 or results[0]['type']!='tool_call_completed' or results[0]['tool_call_id'] in cut: bad.append(f'results: {results}')
        blocks={b['id'] if b['type']=='tool_call' else b['tool_call_id'] for s in sig if s.get('type')=='transcript_block_start' for b in [s['block']] if b['type'] in('tool_call','tool_result')}
        starts=[s['tool_call_id'] for s in sig if s.get('type')=='tool_call_started']; named={s['tool_call_id'] for s in sig if 'tool_call_id' in s}
        if len(starts)!=2 or not blocks==set(starts)==named: bad.append(f'one identity for each call: starts {starts}, blocks {blocks}, events {named}')
        end=[s for s in sig if s.get('type')=='pulse_end']
        if len(end)!=1 or end[0]['status']!='completed': bad.append(f'end: {end}')
        R.append((bad,f"{'FAIL' if bad else 'ok  '} {pr:<8} {'local API, cut, then complete':<34} requests {len(log):>2} {'; '.join(bad)}"[:900])); print(R[-1][1])
    failed=sum(bool(b) for b,_ in R); print(f'{len(R)-failed} of {len(R)} cases pass'); return failed
if __name__=='__main__':
    try: bad=main()
    finally: shutil.rmtree(c.ROOT,ignore_errors=True)
    sys.exit(bool(bad))
