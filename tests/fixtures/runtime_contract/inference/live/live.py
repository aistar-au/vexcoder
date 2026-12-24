"""Record one read, edit, verify pulse through the local API, once per protocol.

VEX=<program> python3 live.py record <dir> chat|messages <provider base url>
VEX=<program> python3 live.py mock   <dir> chat|messages      the same with a scripted provider
python3 live.py check <dir>                                    reads only the saved records
"""
import http.server,json,os,re,shutil,socket,subprocess,sys,threading,time,urllib.error,urllib.request
HERE=os.path.dirname(os.path.abspath(__file__))
REPO=os.environ.get('REPO') or os.path.abspath(HERE+'/../../../../..')
BEFORE='''# Requests that are denied or cancelled count as an error.
retry_limit = 3
timeout_seconds = 45
region = "north"
'''
AFTER=BEFORE.replace('retry_limit = 3','retry_limit = 5')
TASK='In settings.toml, change retry_limit from 3 to 5. Read the file first, then edit it, then read the file again and tell me the new retry_limit and the timeout_seconds.'
open_=urllib.request.build_opener(urllib.request.ProxyHandler({})).open

def recorder(base,log,t0):
    class H(http.server.BaseHTTPRequestHandler):
        protocol_version='HTTP/1.0'
        def log_message(*a): pass
        def go(s,body=None):
            r=urllib.request.Request(base+s.path,body,{'Content-Type':'application/json'} if body else {},method=s.command)
            try: a=open_(r,timeout=1500)
            except urllib.error.HTTPError as e: a=e
            rec={'at':round(time.time()-t0,2),'method':s.command,'path':s.path,'header_names':sorted(k.lower() for k in s.headers),'status':a.status}
            if body: rec['request']=json.loads(body)
            if 'POST'==s.command and 'count_tokens' not in s.path: log.append(rec)
            s.send_response(a.status); s.send_header('Content-Type',a.headers.get('Content-Type','')); s.end_headers(); raw=b''
            while True:
                part=a.read1(65536)
                if not part: break
                raw+=part; s.wfile.write(part); s.wfile.flush()
            rec['response']=raw.decode(); rec['done']=round(time.time()-t0,2)
        def do_GET(s): s.go()
        def do_POST(s): s.go(s.rfile.read(int(s.headers['Content-Length'])))
    srv=http.server.ThreadingHTTPServer(('127.0.0.1',0),H); threading.Thread(target=srv.serve_forever,daemon=True).start(); return srv

def record(out,pr,base):
    os.makedirs(out,exist_ok=True); w=os.path.abspath(f'{out}/ws-{pr}'); shutil.rmtree(w,ignore_errors=True); os.makedirs(w+'/.vex'); os.makedirs(w+'/home')
    open(w+'/settings.toml','w').write(BEFORE); open(w+'/.gitignore','w').write('home\n.vex\n')
    git=lambda *a: subprocess.run(['git','-C',w,'-c','user.name=t','-c','user.email=t@example.invalid','-c','commit.gpgsign=false',*a],capture_output=True,text=True,check=True).stdout
    git('init','-q'); git('add','-A'); git('commit','-qm','base')
    log=[]; t0=time.time(); srv=recorder(base,log,t0)
    route='/v1/chat/completions' if pr=='chat' else '/v1/messages'
    # A top-level key has to stand before every table.
    open(w+'/.vex/config.toml','w').write(f'model_url = "http://127.0.0.1:{srv.server_port}{route}"\nmodel_name = "local/default"\nmodel_profile = "models/local-balanced.toml"\n')
    shutil.copytree(REPO+'/models',w+'/models'); os.makedirs(w+'/src/prompts',exist_ok=True); shutil.copytree(REPO+'/src/prompts',w+'/src/prompts',dirs_exist_ok=True); open(w+'/.gitignore','a').write('models\nsrc\n'); git('add','-A'); git('commit','-qm','ignore')
    s=socket.socket(); s.bind(('127.0.0.1',0)); port=s.getsockname()[1]; s.close(); url=f'http://127.0.0.1:{port}/v1/'
    env={**{k:v for k,v in os.environ.items() if 'proxy' not in k.lower() and not k.startswith('VEX')},'HOME':w+'/home','VEX_API_HOST':'127.0.0.1','VEX_API_PORT':str(port),'VEX_API_KEY':'local-test'}
    p=subprocess.Popen([os.path.abspath(os.environ['VEX']),'-f','serve'],cwd=w,env=env,stdout=open(f'{out}/{pr}.vex.txt','w'),stderr=subprocess.STDOUT); events=[]; approvals=[]
    try:
        for _ in range(200):
            try: open_(url+'health',timeout=5).read(); break
            except urllib.error.HTTPError: break
            except OSError: time.sleep(.1)
        post=lambda path,body: open_(urllib.request.Request(url+path,json.dumps(body).encode(),{'Content-Type':'application/json','Authorization':'Bearer local-test'}),timeout=1500)
        for x in post('pulses',{"type":"submit_input","request_id":"r1","input":TASK}):
            if not x.startswith(b'data:'): continue
            e=json.loads(x[5:]); events.append({'at':round(time.time()-t0,2),'event':e}); g=e.get('signal',e)
            if g.get('type')=='approval_request':
                a={"type":"approve_capability","request_id":e['request_id'],"task_id":e['task_id'],"capability":g['capability'],"scope":"once"}; approvals.append({'sent':a,'status':post('approve',a).status})
    finally: p.kill(); p.wait(); srv.shutdown()
    json.dump({'protocol':pr,'task':TASK,'seconds':round(time.time()-t0,1),'before':BEFORE,'after':open(w+'/settings.toml').read(),'numstat':git('diff','--numstat'),'status':git('status','--porcelain'),
        'approvals':approvals,'requests':log,'events':events},open(f'{out}/{pr}.record.json','w'),indent=1)

def provider_calls(pr,raw):
    """The calls as the provider sent them. Only for comparison in this test, never used by the program."""
    calls={}
    for line in raw.splitlines():
        if not line.startswith('data:') or line.strip()=='data: [DONE]': continue
        d=json.loads(line[5:])
        if pr=='chat':
            for c in d.get('choices',[]):
                for t in c.get('delta',{}).get('tool_calls') or []:
                    k=calls.setdefault(t['index'],{'id':None,'name':'','arguments':'','pieces':0}); k['id']=t.get('id') or k['id']; f=t.get('function',{}); k['name']+=f.get('name') or ''; k['arguments']+=f.get('arguments') or ''; k['pieces']+=bool(f.get('arguments'))
        elif d.get('type')=='content_block_start' and d['content_block']['type']=='tool_use': calls[d['index']]={'id':d['content_block']['id'],'name':d['content_block']['name'],'arguments':'','pieces':0}
        elif d.get('type')=='content_block_delta' and d['delta']['type']=='input_json_delta': calls[d['index']]['arguments']+=d['delta']['partial_json']; calls[d['index']]['pieces']+=1
    return list(calls.values())

def history(pr,body):
    """Calls and results that one request carries: [(id, name, arguments)], [(id, text)]."""
    calls=[]; results=[]
    for m in body['messages']:
        if pr=='chat':
            for t in m.get('tool_calls') or []: calls.append((t['id'],t['function']['name'],json.loads(t['function']['arguments'])))
            if m['role']=='tool': results.append((m['tool_call_id'],m['content'] if isinstance(m['content'],str) else json.dumps(m['content'])))
        elif isinstance(m['content'],list):
            for b in m['content']:
                if b['type']=='tool_use': calls.append((b['id'],b['name'],b['input']))
                if b['type']=='tool_result': results.append((b['tool_use_id'],b['content'] if isinstance(b['content'],str) else json.dumps(b['content'])))
    return calls,results

def check(out):
    import jsonschema
    schema=json.load(open(REPO+'/schemas/runtime_envelope_v1.json')); valid=jsonschema.Draft202012Validator(schema); failed=0
    for pr in('chat','messages'):
        if not os.path.exists(f'{out}/{pr}.record.json'): continue
        r=json.load(open(f'{out}/{pr}.record.json')); q=r['requests']; sig=[e['event'].get('signal',e['event']) for e in r['events']]; rows=[]
        def row(name,bad,note=''):
            nonlocal failed
            failed+=bool(bad); rows.append((name,bad,note))
        sent=[provider_calls(pr,x['response']) for x in q]; flat=[c for a in sent for c in a]
        kind=lambda t:[s for s in sig if s.get('type')==t]
        starts=kind('tool_call_started'); ends=kind('tool_call_completed')+kind('tool_call_failed'); ids=[s['tool_call_id'] for s in starts]
        bad=[f'request {i+1}' for i,x in enumerate(q) if TASK not in json.dumps(x['request']['messages'],ensure_ascii=False)]
        # The budget may remove old results. The task and the results of the round just before must be there.
        gone=[]
        for i,x in enumerate(q[1:],1):
            have=dict(history(pr,x['request'])[1]); n=sum(len(a) for a in sent[:i]); new=n-len(sent[i-1])
            for k,name in enumerate(ids[:n]):
                if name not in have: (bad if k>=new else gone).append(f'request {i+1} has no result of call {k+1}')
        row('objective and the newest results in every request',bad,f'{len(q)} requests; older results removed by the budget: {gone or "none"}')
        # What the model was shown over all requests, in order. A removed call still counts.
        shown=[history(pr,x['request']) for x in q]
        last=(list({c[0]:c for h in shown for c in h[0]}.values()),list(dict(x for h in shown for x in h[1]).items())); bad=[]
        written=[re.findall(r'<function=[^>]*>|<tool_call>',x['response']) for x in q]
        if len(flat)!=len(ids): bad.append(f'provider sent {len(flat)}, runtime started {len(ids)}')
        for c,(i,n,a) in zip(flat,last[0]):
            if c['name']!=n or json.loads(c['arguments'] or '{}')!=a: bad.append(f'{c} became {n} {a}')
        row('raw calls and runtime calls agree (comparison only)',bad,f"{len(flat)} calls in {[c['pieces'] for c in flat]} pieces, {sum(map(len,written))} written as text")
        tools={}
        for t in q[0]['request'].get('tools',[]) if q else []: f=t.get('function',t); tools[f['name']]=f.get('parameters') or f.get('input_schema')
        bad=[]
        for i,n,a in last[0]:
            if n not in tools: bad.append(f'{n} is not in the tool list'); continue
            bad+=[f'{n}: {e.message}' for e in jsonschema.Draft202012Validator(tools[n]).iter_errors(a)]
        row('arguments fit the schema that was sent',bad,f"{[(n,a) for _,n,a in last[0]]}"[:420])
        blocks={b['id'] if b['type']=='tool_call' else b['tool_call_id'] for s in kind('transcript_block_start') for b in [s['block']] if b['type'] in('tool_call','tool_result')}
        named={s['tool_call_id'] for s in sig if 'tool_call_id' in s}; bad=[]
        if len(set(ids))!=len(ids) or not set(ids)==blocks==named=={e['tool_call_id'] for e in ends}: bad.append(f'starts {ids}, blocks {blocks}, events {named}')
        if len(ends)!=len(ids): bad.append(f'{len(ends)} ends for {len(ids)} calls')
        if [i for i,_,_ in last[0]]!=ids or [i for i,_ in last[1]]!=ids: bad.append(f'the model sees {[i for i,_,_ in last[0]]}, {[i for i,_ in last[1]]}')
        if any(not re.fullmatch('tx_[0-9a-f]{32}',i) for i in ids) or {c['id'] for c in flat}&set(ids): bad.append('not a name of the runtime')
        row('one runtime name from start to result, API and next request',bad,f"{len(ids)} calls. The provider's own ID is not kept: #453, not covered")
        seen=dict(last[1]); tricky=[e for e in ends if all(w in e['output'] for w in('denied','cancelled','error'))]
        bad=[f"{e['tool_call_id']}: {e['type']} {e['status']}" for e in tricky if (e['type'],e['status'])!=('tool_call_completed','complete')]
        if not tricky: bad.append('no output has the misleading words')
        bad+=[f"the model got another text for {e['tool_call_id']}" for e in ends if e['output'].strip() not in seen.get(e['tool_call_id'],'')]
        row('status is typed, the model gets the same result',bad,f"{[(e['status']) for e in ends]}, {len(tricky)} outputs contain denied, cancelled and error")
        names=[n for _,n,_ in last[0]]; edit=next((i for i,n in enumerate(names) if n in('edit_file','write_file','apply_patch')),None); bad=[]
        if edit is None or 'read_file' not in names[:edit] or not any(n in('read_file','git_diff','search_files','run_command') for n in names[edit+1:]): bad.append(f'order {names}')
        text=''.join(json.dumps(s.get('delta','')) for s in kind('transcript_block_delta')) ; tail=q[-1]['response'] if q else ''
        answer=''.join((d.get('choices') or [{}])[0].get('delta',{}).get('content') or '' if pr=='chat' else d.get('delta',{}).get('text') or '' for l in tail.splitlines() if l.startswith('data: {') for d in [json.loads(l[5:])])
        if not re.search(r'retry_limit\D{0,40}5',answer) or not re.search(r'timeout_seconds\D{0,40}45',answer): bad.append('the last answer lacks 5 or 45')
        row('read, edit, read again, then an answer from the file',bad,f'{names}; answer: {answer!r}'[:700])
        bad=[] if r['after']==AFTER and r['numstat'].split()==['1','1','settings.toml'] and r['status']==' M settings.toml\n' else [f"{r['after']!r} {r['numstat']!r} {r['status']!r}"]
        row('the file on disk has this one change',bad,r['numstat'].strip())
        bad=[f"event {i}: {e.message[:160]}" for i,x in enumerate(r['events']) for e in valid.iter_errors(x['event'])]
        end=kind('pulse_end')
        if len(end)!=1 or end[0]['status']!='completed': bad.append(f'end {end}')
        row('every event fits the envelope schema, one completed end',bad[:6],f'{len(sig)} events')
        row_n=f"approvals {[(a['sent']['capability'],a['status']) for a in r['approvals']]}. No approval names its call: #453, not covered"
        print(f"== {pr}, {r['seconds']} s"); [print(f"{'FAIL' if b else 'ok  '} {n}: {t}{' :: '+'; '.join(b) if b else ''}") for n,b,t in rows]; print('note',row_n)
    print('failed rows',failed); return failed

def mock(pr):
    sys.path.insert(0,os.environ.get('CASES') or HERE+'/../../ingress'); import cases as c
    plan=[('read_file',{"path":"settings.toml"}),('edit_file',{"path":"settings.toml","old_str":"retry_limit = 3","new_str":"retry_limit = 5"}),('read_file',{"path":"settings.toml"})]; n=[0]
    class H(http.server.BaseHTTPRequestHandler):
        def log_message(*a): pass
        def send(s,code,kind,b): s.send_response(code); s.send_header('Content-Type',kind); s.end_headers(); s.wfile.write(b)
        def do_GET(s): s.send(200,'application/json',b'{"default_generation_settings":{"n_ctx":8192},"total_slots":1}') if s.path=='/props' else s.send(404,'text/plain',b'')
        def do_POST(s):
            s.rfile.read(int(s.headers['Content-Length']))
            if 'count_tokens' in s.path: return s.send(404,'text/plain',b'')
            k=n[0]; n[0]+=1; t='retry_limit is now 5 and timeout_seconds is 45.'
            if k<3: name,a=plan[k]; a=json.dumps(a); b=c.tc(0,f'c{k}',a,name)+c.ch({},'tool_calls')+c.DONE if pr=='chat' else c.MS+c.mtool(0,f'c{k}',a,name)+c.mend('tool_use')
            else: b=c.ch({"content":t})+c.ch({},'stop')+c.DONE if pr=='chat' else c.MS+c.mtext(0,t)+c.mend('end_turn')
            s.send(200,'text/event-stream',b)
    srv=http.server.ThreadingHTTPServer(('127.0.0.1',0),H); threading.Thread(target=srv.serve_forever,daemon=True).start(); return f'http://127.0.0.1:{srv.server_port}'
if __name__=='__main__':
    m,out=sys.argv[1:3]
    if m=='check': sys.exit(bool(check(out)))
    record(out,sys.argv[3],mock(sys.argv[3]) if m=='mock' else sys.argv[4])
