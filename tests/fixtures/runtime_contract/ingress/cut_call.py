"""A call that the output limit cuts: it never runs, and it is asked for once more with more room.

VEX=target/debug/vex python3 cut_call.py
"""
import concurrent.futures as cf,http.server,json,os,shutil,socket,subprocess,sys,tempfile,threading,time,urllib.request
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import cases as c
TEXT='\n'.join(f'line {n}' for n in range(40)); FILE=json.dumps({"path":"out.txt","content":TEXT})
def tokens(b): return len(json.dumps([b['messages'],b.get('system',''),b.get('tools',[])]))//3
def call(pr,k,args,reason,name='write_file'):
    if pr=='chat': return c.tc(0,f'c{k}',args,name)+c.ch({},{'cut':'length','ok':'tool_calls'}[reason])+c.DONE
    return c.MS+c.mtool(0,f'c{k}',args,name)+c.mend({'cut':'max_tokens','ok':'tool_use'}[reason])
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
def pulse(pr,window,plan,serve=False):
    log=[]
    class H(http.server.BaseHTTPRequestHandler):
        protocol_version='HTTP/1.1'
        def log_message(*a): pass
        def send(s,code,kind,b): s.send_response(code); s.send_header('Content-Type',kind); s.send_header('Content-Length',str(len(b))); s.end_headers(); s.wfile.write(b)
        def do_GET(s): s.send(200,'application/json',json.dumps({"default_generation_settings":{"n_ctx":window},"total_slots":1}).encode()) if s.path=='/props' else s.send(404,'text/plain',b'')
        def do_POST(s):
            b=json.loads(s.rfile.read(int(s.headers['Content-Length'])))
            if 'count_tokens' in s.path: return s.send(404,'text/plain',b'')
            k=len(log); log.append((b,tokens(b))); step=plan[k] if k<len(plan) else 'end'
            show=json.dumps({"command":"sh","args":["-c",f"echo ran >> log.txt; i=0; while [ $i -lt 60 ]; do echo \"src/{k}.rs:$i: let value = {k};\"; i=$((i+1)); done"]})
            s.send(200,'text/event-stream',{'show':lambda:call(pr,k,show,'ok','run_command'),'cut':lambda:call(pr,k,FILE,'cut'),'half':lambda:call(pr,k,FILE[:90],'cut'),
                'write':lambda:call(pr,k,FILE,'ok'),'extra':lambda:call(pr,k,json.dumps({"path":"out.txt","content":"no","zzz":1}),'ok'),'broken':lambda:call(pr,k,FILE[:90],'ok'),'text':lambda:text(pr),'lost':lambda:call(pr,k,FILE,'ok')[:-60 if pr=='messages' else -(len(c.DONE)+80)],
                'commit':lambda:call(pr,k,json.dumps({"message":"m"}),'cut','git_commit'),'end':lambda:c.OKC if pr=='chat' else c.OKM}[step]())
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
def check(name,pr,window,plan,want):
    log,text,ran,status,code,lines=pulse(pr,window,plan); bad=[]; limits=[b['max_tokens'] for b,_ in log]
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
    return bad,f"{'FAIL' if bad else 'ok  '} {pr:<8} {name:<34} requests {len(log):>2}, output limits {limits[at:at+2]}, {status} {'; '.join(bad)}"
def main():
    os.makedirs(c.ROOT,exist_ok=True); C=[]
    for pr in('chat','messages'):
        for window in(8192,16384,32768):
            for n in(0,4,8): C.append((f'{window}, {n} long results before',pr,window,['show']*n+['cut','write'],'Completed'))
        C+=[('half of the arguments',pr,16384,['half','write'],'Completed'),('cut twice',pr,16384,['cut','cut'],'Failed'),('half twice',pr,16384,['show','half','half'],'Failed'),
            ('then wrong arguments, then right',pr,16384,['cut','extra','write'],'Completed'),('broken arguments, then right',pr,16384,['broken','write'],'Completed'),
            ('broken arguments twice',pr,16384,['broken','broken'],'Failed'),('wrong arguments twice',pr,16384,['extra','extra'],'Failed'),
            ('broken, then cut, then right',pr,16384,['broken','cut','write'],'Completed'),('broken, good, wrong, good',pr,16384,['broken','show','extra','write'],'Completed'),('broken, cut, broken',pr,16384,['broken','cut','broken'],'Failed'),('cut, then broken twice',pr,16384,['cut','broken','broken'],'Failed'),('a cut commit is no command',pr,16384,['commit','write'],'Completed'),
            ('text cut, no call',pr,16384,['text'],'Failed'),('connection lost, no limit',pr,16384,['lost'],'Failed')]
    with cf.ThreadPoolExecutor(3) as ex: R=list(ex.map(lambda a:check(*a),C))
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
