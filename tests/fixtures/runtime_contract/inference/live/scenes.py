"""Records whole tasks of a real model through the local API and judges them from the records. Research tool, no regression test.

SCENE=<name> VEX=<program> python3 scenes.py record <dir> chat|messages <provider base url>
SCENE=<name> VEX=<program> python3 scenes.py mock   <dir> chat|messages [wrong]     a scripted provider plays the task
python3 scenes.py check <dir>...                                                    reads only the saved records
Every failed row names its cause: parsing, admission, execution, result delivery, context management or inference.
"""
import hashlib,http.server,json,os,re,shlex,shutil,socket,subprocess,sys,threading,time,urllib.error,urllib.request
HERE=os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0,HERE)
from tasks import SCENES
REPO=os.environ.get('REPO') or os.path.abspath(HERE+'/../../../../..')
WINDOW,PROMPT_LIMIT=8192,6656
CHANGES={'edit_file':'new_str','write_file':'content','apply_patch':'content'}
PROGRAMS={'python3','python','cat','ls','grep','sed','head','tail','wc','find','echo','cd','pwd','diff','sort','git','true','mkdir','touch'}
open_=urllib.request.build_opener(urllib.request.ProxyHandler({})).open

def tree(w):
    out={}
    for d,ds,fs in os.walk(w):
        ds[:]=[x for x in ds if x not in('.git','.vex','home','models','__pycache__') and not(x=='prompts' and d==w+'/src')]
        for f in fs: p=os.path.join(d,f); out[os.path.relpath(p,w)]=hashlib.sha256(open(p,'rb').read()).hexdigest()[:16]
    return out

def pieces(pr,raw):
    """Every (line number, call index, name, arguments piece) of one answer."""
    for n,line in enumerate(raw.split('\n')):
        if not line.startswith('data: {'): continue
        d=json.loads(line[6:])
        if pr=='chat':
            for c in d.get('choices',[]):
                for t in c.get('delta',{}).get('tool_calls') or []: yield n,t['index'],t.get('function',{}).get('name'),t.get('function',{}).get('arguments')
        elif d.get('type')=='content_block_start' and d['content_block']['type']=='tool_use': yield n,d['index'],d['content_block']['name'],None
        elif d.get('type')=='content_block_delta' and d['delta']['type']=='input_json_delta': yield n,d['index'],None,d['delta']['partial_json']

def calls_of(pr,raw):
    calls={}
    for _,i,name,part in pieces(pr,raw): c=calls.setdefault(i,{'name':'','arguments':''}); c['name']+=name or ''; c['arguments']+=part or ''
    return list(calls.values())

def without_field(pr,raw):
    """Takes the new text out of the first changing call of an answer. Everything else stays as it was sent."""
    names={}; args={}
    for _,i,name,part in pieces(pr,raw): names[i]=names.get(i) or name; args[i]=args.get(i,'')+(part or '')
    hit=next((i for i,n in names.items() if n in CHANGES),None)
    if hit is None: return raw,None
    whole=json.loads(args[hit]); short={k:v for k,v in whole.items() if k!=CHANGES[names[hit]]}; lines=raw.split('\n'); first=True
    for n,i,_,part in list(pieces(pr,raw)):
        if i!=hit or not part: continue
        d=json.loads(lines[n][6:]); new=json.dumps(short) if first else ''; first=False
        if pr=='chat': next(t for t in d['choices'][0]['delta']['tool_calls'] if t['index']==hit)['function']['arguments']=new
        else: d['delta']['partial_json']=new
        lines[n]='data: '+json.dumps(d,ensure_ascii=False)
    return '\n'.join(lines),{'tool':names[hit],'as the model sent it':whole,'as the program got it':short}

def proxy(base,pr,log,t0,w,before,fault):
    state={'open':fault}
    class H(http.server.BaseHTTPRequestHandler):
        protocol_version='HTTP/1.0'
        def log_message(*a): pass
        def go(s,body=None):
            r=urllib.request.Request(base+s.path,body,{'Content-Type':'application/json'} if body else {},method=s.command)
            rec={'at':round(time.time()-t0,2),'path':s.path}; kept='POST'==s.command and 'count_tokens' not in s.path
            if kept: now=tree(w); rec['changed_files']=sorted(p for p in {*now,*before} if now.get(p)!=before.get(p)); rec['request']=json.loads(body); log.append(rec)
            try: a=open_(r,timeout=2400)
            except urllib.error.HTTPError as e: a=e
            rec['status']=a.status; s.send_response(a.status); s.send_header('Content-Type',a.headers.get('Content-Type','')); s.end_headers(); raw=b''; hold=kept and state['open']
            while True:
                part=a.read1(65536)
                if not part: break
                raw+=part
                if not hold: s.wfile.write(part); s.wfile.flush()
            text=raw.decode()
            if hold:
                text,done=without_field(pr,text)
                if done: state['open']=False; rec['fault']=done
                s.wfile.write(text.encode()); s.wfile.flush()
            rec['response']=text; rec['done']=round(time.time()-t0,2)
        def do_GET(s): s.go()
        def do_POST(s): s.go(s.rfile.read(int(s.headers['Content-Length'])))
    srv=http.server.ThreadingHTTPServer(('127.0.0.1',0),H); threading.Thread(target=srv.serve_forever,daemon=True).start(); return srv

def permitted(call):
    """Changes inside the workspace and commands of a short list. Everything else is denied, and the record says so."""
    if call['name']!='run_command': return True
    a=call['input']; line=a.get('command','')
    if not a.get('shell') and a.get('args'): return os.path.basename(line) in PROGRAMS
    try: words=[shlex.split(part) for part in re.split(r'&&|\|\||[|;\n]',line)]
    except ValueError: return False
    return all(not x or os.path.basename(x[0]) in PROGRAMS for x in words)

def record(out,pr,base,name):
    scene=SCENES[name]; os.makedirs(out,exist_ok=True); w=os.path.abspath(f'{out}/ws-{pr}'); shutil.rmtree(w,ignore_errors=True); os.makedirs(w+'/.vex'); os.makedirs(w+'/home')
    if scene['files']=='source':
        at=os.environ.get('SOURCE') or REPO; shutil.copytree(at+'/src',w+'/src'); [shutil.copy(f'{at}/{f}',w) for f in('Cargo.toml','README.md')]
    else:
        for path,text in scene['files'].items(): os.makedirs(os.path.dirname(f'{w}/{path}') or w,exist_ok=True); open(f'{w}/{path}','w').write(text)
        shutil.copytree(REPO+'/src/prompts',w+'/src/prompts')
    shutil.copytree(REPO+'/models',w+'/models'); open(w+'/.gitignore','w').write('home\n.vex\nmodels\nsrc/prompts\n__pycache__\n'); profile='models/local-balanced.toml'
    if 'max_tokens' in scene:
        text=open(f'{w}/{profile}').read(); profile='models/short-answers.toml'; open(f'{w}/{profile}','w').write(re.sub(r'(?m)^max_tokens = .*$',f"max_tokens = {scene['max_tokens']}",text))
    git=lambda *a: subprocess.run(['git','-C',w,'-c','user.name=t','-c','user.email=t@example.invalid','-c','commit.gpgsign=false',*a],capture_output=True,text=True,check=True).stdout
    git('init','-q'); git('add','-A'); git('commit','-qm','base'); before=tree(w); log=[]; t0=time.time(); srv=proxy(base,pr,log,t0,w,before,bool(scene.get('fault')))
    route='/v1/chat/completions' if pr=='chat' else '/v1/messages'
    open(w+'/.vex/config.toml','w').write(f'model_url = "http://127.0.0.1:{srv.server_port}{route}"\nmodel_name = "local/default"\nmodel_profile = "{profile}"\n')
    s=socket.socket(); s.bind(('127.0.0.1',0)); port=s.getsockname()[1]; s.close(); url=f'http://127.0.0.1:{port}/v1/'
    env={**{k:v for k,v in os.environ.items() if 'proxy' not in k.lower() and not k.startswith('VEX') and k not in('SCENE','REPO','CASES','SOURCE')},'HOME':w+'/home','PYTHONDONTWRITEBYTECODE':'1','VEX_API_HOST':'127.0.0.1','VEX_API_PORT':str(port),'VEX_API_KEY':'local-test'}
    p=subprocess.Popen([os.path.abspath(os.environ['VEX']),*os.environ.get('VEX_ARGS','-f').split(),'serve'],cwd=w,env=env,stdout=open(f'{out}/{pr}.vex.txt','w'),stderr=subprocess.STDOUT); events=[]; approvals=[]; last=None
    try:
        for _ in range(200):
            try: open_(url+'health',timeout=5).read(); break
            except urllib.error.HTTPError: break
            except OSError: time.sleep(.1)
        post=lambda path,body: open_(urllib.request.Request(url+path,json.dumps(body).encode(),{'Content-Type':'application/json','Authorization':'Bearer local-test'}),timeout=2400)
        for x in post('pulses',{"type":"submit_input","request_id":"r1","input":scene['task']}):
            if not x.startswith(b'data:'): continue
            e=json.loads(x[5:]); events.append({'at':round(time.time()-t0,2),'event':e}); g=e.get('signal',e)
            if g.get('type')=='transcript_block_start' and g['block']['type']=='tool_call': last=g['block']
            if g.get('type')=='approval_request':
                yes=permitted(last); a={"type":"approve_capability" if yes else "deny_capability","request_id":e['request_id'],"task_id":e['task_id'],"capability":g['capability'],**({"scope":"once"} if yes else {})}
                approvals.append({'call':last['id'],'approved':yes,'status':post('approve',a).status})
    finally: p.kill(); p.wait(); srv.shutdown()
    now=tree(w); changed=sorted(x for x in {*now,*before} if now.get(x)!=before.get(x)); after=None
    if scene.get('passes'): t=subprocess.run(scene['passes'],cwd=w,env=env,capture_output=True,text=True,timeout=60); after={'exit':t.returncode,'end':(t.stdout+t.stderr)[-200:]}
    json.dump({'scene':name,'protocol':pr,'task':scene['task'],'seconds':round(time.time()-t0,1),'changed':{x:open(f'{w}/{x}').read() if x in now else None for x in changed},'test_after':after,'approvals':approvals,'requests':log,'events':events},open(f'{out}/{pr}.record.json','w'),indent=1)

def history(pr,body):
    """What one request shows the model: [(id, name, arguments)], [(id, text)]."""
    calls=[]; results=[]
    for m in body['messages']:
        if pr=='chat':
            for t in m.get('tool_calls') or []: calls.append((t['id'],t['function']['name'],json.loads(t['function']['arguments'])))
            if m['role']=='tool': results.append((m['tool_call_id'],m['content'] if isinstance(m['content'],str) else json.dumps(m['content'],ensure_ascii=False)))
        elif isinstance(m['content'],list):
            for b in m['content']:
                if b['type']=='tool_use': calls.append((b['id'],b['name'],b['input']))
                if b['type']=='tool_result': results.append((b['tool_use_id'],b['content'] if isinstance(b['content'],str) else json.dumps(b['content'],ensure_ascii=False)))
    return calls,results

def end_of(pr,raw):
    """Reason, tokens read again, tokens reused, tokens written, answer text."""
    reason=None; t={}; text=''
    for line in raw.split('\n'):
        if not line.startswith('data: {'): continue
        d=json.loads(line[6:]); t=d.get('timings') or t
        if pr=='chat':
            for c in d.get('choices',[]): reason=c.get('finish_reason') or reason; text+=c.get('delta',{}).get('content') or ''
        else: reason=(d.get('delta') or {}).get('stop_reason') or reason; text+=(d.get('delta') or {}).get('text') or ''
    return reason,t.get('prompt_n',0),t.get('cache_n',0),t.get('predicted_n',0),text

def judge(path):
    import jsonschema
    r=json.load(open(path)); pr=r['protocol']; scene=SCENES[r['scene']]; q=r['requests']; sig=[e['event'].get('signal',e['event']) for e in r['events']]; rows=[]
    row=lambda cause,name,bad,note='': rows.append((cause,name,bad if isinstance(bad,list) else [bad] if bad else [],note))
    kind=lambda t:[s for s in sig if s.get('type')==t]
    ends=[end_of(pr,x.get('response','')) for x in q]; cut=[e[0] in('length','max_tokens') for e in ends]; sent=[calls_of(pr,x.get('response','')) for x in q]; shown=[history(pr,x['request']) for x in q]
    ids=list(dict.fromkeys(s['tool_call_id'] for s in kind('tool_call_started'))); C={i:{'status':[]} for i in ids}
    for s in kind('tool_call_started'): C[s['tool_call_id']]['name']=s['tool_name']
    for s in kind('transcript_block_start'):
        b=s['block']
        if b['type']=='tool_call' and b['id'] in C and b['input']: C[b['id']]['input']=b['input']
        if b['type']=='tool_call' and b['id'] in C: C[b['id']]['status'].append(b['status'])
    for s in kind('tool_call_completed')+kind('tool_call_failed'): C[s['tool_call_id']].update(output=s['output'],end=s['type'][10:],results=C[s['tool_call_id']].get('results',0)+1)
    # Which call belongs to which answer: by order. Calls of a cut answer have no result.
    where={}; k=0
    for i,a in enumerate(sent):
        for _ in a:
            if k<len(ids): where[ids[k]]=i
            k+=1
    ran=lambda i:'executing' in C[i]['status']
    # parsing
    flat=[(i,c) for i,a in enumerate(sent) for c in a]; bad=[] if len(flat)==len(ids) else [f'the model sent {len(flat)} calls, the runtime started {len(ids)}']
    for (i,c),t in zip(flat,ids):
        if cut[i]: continue
        if C[t]['name']!=c['name'] or C[t].get('input',{})!=json.loads(c['arguments'] or '{}'): bad.append(f"{c} became {C[t]['name']} {C[t].get('input')}")
    written=sum(len(re.findall(r'<function=[^>]*>|<tool_call>',e[4])) for e in ends)
    row('parsing','the runtime has the calls that were sent',bad,f'{len(flat)} calls, {written} written as text')
    # admission
    tools={}
    for t in q[0]['request'].get('tools',[]) if q else []: f=t.get('function',t); tools[f['name']]=f.get('parameters') or f.get('input_schema')
    bad=[]; refused=[]; denied={a['call'] for a in r['approvals'] if not a['approved']}
    for i in ids:
        if cut[where.get(i,0)]:
            if ran(i) or C[i].get('results'): bad.append(f'{i} was cut and has an effect')
            continue
        wrong=[e.message for e in jsonschema.Draft202012Validator(tools.get(C[i]['name'],{'not':{}})).iter_errors(C[i].get('input',{}))]
        advised=not ran(i) and 'is not a program name. Send the program as' in C[i].get('output','')
        if wrong or advised: refused.append(i)
        if wrong and ran(i): bad.append(f"{C[i]['name']} ran with wrong arguments: {wrong[0][:120]}")
        if not wrong and not advised and not ran(i) and i not in denied: bad.append(f"{C[i]['name']} {C[i].get('input')} fits the schema and did not run: {C[i].get('output','')[:160]}")
        if i in denied and ran(i): bad.append(f'{i} was denied and ran')
    row('admission','only calls with right arguments run',bad,f'{len(refused)} refused, {len(denied)} denied, {sum(cut)} answers cut')
    # execution
    bad=[]; seen={}; prev=[]
    for n in range(len(q)+1):
        now=q[n]['changed_files'] if n<len(q) else sorted(r['changed']); changers=[i for i in ids if where.get(i)==n-1 and ran(i) and (C[i]['name'] in CHANGES or C[i]['name'] in('run_command','rename_file'))]
        if now!=prev and not changers: bad.append(f'files changed before request {n+1} without a call: {sorted({*now}^{*prev})}')
        prev=now
    for i in ids:
        if C[i].get('results',0)>1 or C[i]['status'].count('executing')>1: bad.append(f'{i} ran twice')
        key=(C[i]['name'],json.dumps(C[i].get('input'),sort_keys=True))
        if ran(i) and C[i]['name'] in CHANGES and C[i].get('end')=='completed':
            if key in seen: bad.append(f'equal change made twice: {key[0]}')
            seen[key]=i
    row('execution','every change comes from one call that ran once',bad,f"changed: {sorted(r['changed']) or 'nothing'}")
    # result delivery
    bad=[]; info=[]
    for i in ids:
        n=where.get(i,0)+1
        if cut[n-1] or n>=len(q): continue
        text=dict(shown[n][1]).get(i)
        if text is None: bad.append(f"request {n+1} has no result of {C[i]['name']}"); continue
        lines=[l for l in C[i].get('output','').splitlines() if l.strip()]; have=sum(l.strip() in text for l in lines); info.append(f"{C[i]['name']} {have}/{len(lines)}")
    row('result delivery','each result is in the next request, under the name of its call',bad,'lines delivered: '+', '.join(info))
    schema=json.load(open(REPO+'/schemas/runtime_envelope_v1.json')); valid=jsonschema.Draft202012Validator(schema); bad=[f'event {i}: {e.message[:140]}' for i,x in enumerate(r['events']) for e in valid.iter_errors(x['event'])][:4]
    end=kind('pulse_end')
    if len(end)!=1: bad.append(f'{len(end)} ends of the pulse')
    if any(not re.fullmatch('tx_[0-9a-f]{32}',i) for i in ids): bad.append('a call has no name of the runtime')
    row('result delivery','events fit the schema, one end',bad,f"{len(sig)} events, end: {[(e['status'],e.get('failure_reason') or e.get('error')) for e in end]}")
    # context management
    bad=[f'request {i+1} has no task' for i,x in enumerate(q) if r['task'] not in ' '.join(m['content'] if isinstance(m['content'],str) else ' '.join(b.get('text','') for b in m['content'] if isinstance(b,dict)) for m in x['request']['messages'] if m['role']=='user')]
    # No call may run after the round limit, so only that request goes without tools.
    no_more='tools' not in q[-1]['request'] and 'You have reached the tool-call budget for this turn.' in json.dumps(q[-1]['request']['messages'])
    if len({json.dumps(x['request'].get('tools'),sort_keys=True) for x in (q[:-1] if no_more else q)})>1: bad.append('the tool list changed')
    prompts=[e[1]+e[2] for e in ends]
    for i,x in enumerate(q):
        top=x['request'].get('max_tokens') or x['request'].get('max_completion_tokens') or 0
        if prompts[i]>PROMPT_LIMIT or prompts[i]+top>WINDOW: bad.append(f'request {i+1}: {prompts[i]} + {top} tokens')
    gone=[sum(1 for i in ids if where.get(i,99)<n and not cut[where[i]] and i not in dict(shown[n][1])) for n in range(len(q))]
    row('context management','the task is in every request and every request fits',bad,f'prompts {prompts}, results gone {gone}')
    lost=False
    n=next((i for i,a in enumerate(cut) if a and sent[i]),None)
    if n is not None:
        limits=[x['request'].get('max_tokens') or x['request'].get('max_completion_tokens') for x in q]; tool=sent[n][-1]['name']
        whole=next((m for m in range(n+1,len(q)) if not cut[m] and any(c['name']==tool for c in sent[m])),None)
        low=[m+1 for m in range(n+1,(len(q)-1 if whole is None else whole)+1) if limits[m]<=limits[n]]; lost=bool(low)
        bad=[f'requests {low} had the old limit before the complete call came'] if low else []
        if whole is not None and any(l!=limits[0] for l in limits[whole+1:]): bad.append('the limit did not go back')
        row('context management','the room for a cut call stays until the call is complete',bad,f'{tool} was cut in answer {n+1}, complete in {whole+1 if whole is not None else None}; limits {limits}, written {[e[3] for e in ends]}')
        again=[i for i in ids if C[i]['name']==tool and where.get(i,0)>n and not cut[where[i]] and ran(i)]; bad=[] if len(again)==1 else [f'the complete {tool} ran {len(again)} times']
        for i in again:
            m=where[i]+1; text=dict(shown[m][1]).get(i,'') if m<len(q) else ''
            if not text or C[i].get('end')!='completed': bad.append(f"its result: {C[i].get('end')}, {text[:120]!r}")
        row('context management' if lost else 'inference','the complete call ran once and the model has its result',bad,'; '.join(dict(shown[where[i]+1][1]).get(i,'')[:120] for i in again if where[i]+1<len(q)))
    # outcome
    answer=ends[-1][4] if ends else ''; done=[]; status=end[0]['status'] if end else None
    if status!='completed': done.append(f'the pulse ended {status}: {json.dumps(end)[:260]}')
    done+=[f'the answer lacks /{p}/' for p in scene['answer'] if not re.search(p,answer)]
    for path,text in scene.get('files_after',{}).items():
        if r['changed'].get(path)!=text: done.append(f"{path} is {r['changed'].get(path)!r}"[:300])
    if 'files_after' in scene and {*r['changed']}-{*scene['files_after']}: done.append(f"also changed: {sorted({*r['changed']}-{*scene['files_after']})}")
    for path,want in scene.get('rows_after',{}).items():
        try: have=[json.loads(l) for l in (r['changed'].get(path) or '').splitlines() if l.strip()]
        except ValueError as e: have=[]; done.append(f'{path}: {e}')
        if have!=want: done.append(f'{path}: {len(have)} rows, wrong or missing {[w["name"] for w in want if w not in have][:8]}')
    if scene.get('only') and {*r['changed']}!={*scene['only']}: done.append(f"changed {sorted(r['changed'])}")
    if r.get('test_after') and r['test_after']['exit']: done.append(f"the test fails: {r['test_after']['end']!r}")
    # What had the model seen? The first gap on the way from the tool to the last request is the cause.
    # `read_file` puts numbers in front of the lines and a command does not.
    has=lambda line,text: line in text or bool(scene.get('printed')) and scene['printed'] in text
    def way(line):
        got=[i for i in ids if has(line,C[i].get('output',''))]
        if not got: return 'no tool returned it','inference'
        at=[n for n in range(len(q)) if any(has(line,t) for _,t in shown[n][1])]
        if not at: return 'a tool returned it, no request had it','result delivery'
        return (f'in requests {at[0]+1} to {at[-1]+1}, not in the last one','context management') if at[-1]!=len(q)-1 else ('in the last request','inference')
    ways={l:way(l) for l in scene['needed']+scene.get('helpful',[])}; causes=[ways[l][1] for l in ways]
    cause='result delivery' if 'result delivery' in causes else next((c for c in('context management','inference') if c in causes),'inference') if status=='completed' else 'result delivery' if 'result delivery' in causes else 'inference'
    if lost and status!='completed': cause='context management'
    row(cause,'the task is done and the answer is right',done,f"evidence: { {l[:44]:x[0] for l,x in ways.items()} }; answer: {answer[-420:]!r}")
    # A right answer counts only if the model was shown what it rests on.
    never={l:ways[l] for l in scene['needed'] if not any(has(l,t) for x in shown for _,t in x[1])}; bad=[f'{l[:60]!r}: {x[0]}' for l,x in never.items()]
    if scene.get('passes'):
        last=max([k for k,i in enumerate(ids) if ran(i) and C[i]['name'] in CHANGES],default=-1); again=[i for i in ids[last+1:] if ran(i) and C[i]['name']=='run_command' and scene['passes'][1] in json.dumps(C[i].get('input'))]
        if not again: bad.append('the tests did not run after the last change'); never['again']=('','inference')
        else:
            seen=next((t for x in shown for i,t in x[1] if i==again[-1]),''); out=C[again[-1]].get('output','').strip().splitlines()[-1:]
            if out and out[0] not in seen: bad.append(f'the last line of the last test run, {out[0]!r}, was not shown'); never['again']=('','result delivery')
    late='the tests did not run after the last change'; lost_on_the_way=any(x[1]=='result delivery' for x in never.values())
    if lost_on_the_way and late in bad: bad.remove(late); row('inference','the tests ran after the last change',[late])
    row('result delivery' if lost_on_the_way else 'inference','the model was shown what its answer rests on',bad)
    # Was the hard part of the scene really there?
    hard=[]; what=''
    if r['scene']=='broken':
        f=[(n,x['fault']) for n,x in enumerate(q) if x.get('fault')]; what=str(f)[:300]
        if not f: hard.append('no call was changed')
        else:
            n=f[0][0]; hit=[i for i in ids if where.get(i)==n and C[i]['name']==f[0][1]['tool']]; t=dict(shown[n+1][1]).get(hit[0],'') if hit and n+1<len(q) else ''
            if not hit or ran(hit[0]) or C[hit[0]].get('end')!='failed': hard.append(f'the changed call was not refused: {C.get(hit[0]) if hit else None}'[:300])
            if n+1<len(q) and q[n+1]['changed_files']: hard.append('a file changed')
            what=f'refused with: {t!r}; made again: {sum(1 for i in ids if where.get(i,0)>n and C[i]["name"] in CHANGES and ran(i))} time(s)'
    if r['scene']=='cut':
        n=next((i for i,a in enumerate(cut) if a),None)
        if n is None: hard.append('no answer was cut')
        elif n+1<len(q):
            note=json.dumps(q[n+1]['request']['messages'][-1],ensure_ascii=False); limits=[x['request'].get('max_tokens') for x in q]; what=f'limits {limits}, written {[e[3] for e in ends]}, the model was told: {note[:260]}'
            if 'did not run' not in note: hard.append('the model was not told')
            if q[n+1]['changed_files']: hard.append(f"a file changed: {q[n+1]['changed_files']}")
            if not limits[n+1]>limits[n]: hard.append('no more room for the second try')
    if r['scene']=='same':
        group={}
        for i in ids:
            if C[i]['name']=='run_command' and ran(i): group.setdefault(C[i].get('output'),[]).append(json.dumps(C[i].get('input'),sort_keys=True))
        most=max(group.values(),key=len,default=[]); rounds=len({where[i] for i in ids if C[i]['name']=='run_command'}); what=f'{len(set(most))} different commands with one result, in {rounds} rounds'
        if len(set(most))<4 or rounds<3: hard.append(what)
        if any('repeated the same' in json.dumps(x['request']['messages']) or 'loop guard' in json.dumps(x['request']['messages']) for x in q): hard.append('the repetition rule spoke')
    pressure='results left the prompt' if any(gone) else 'nothing left the prompt'
    if r['scene']=='reread' and not any(gone): hard.append(pressure)
    if r['scene'] in('fix','correct'): what=pressure
    if r['scene']=='reread':
        reads=[i for i in ids if C[i]['name']=='read_file' and (C[i].get('input') or {}).get('path')==scene['again'] and ran(i)]
        if len(reads)<2: hard.append(f'{len(reads)} reads of the file')
        else:
            n=where[reads[1]]; had=reads[0] in dict(shown[n][1]); t=dict(shown[n+1][1]).get(reads[1],'') if n+1<len(q) else ''; body=[l for l in C[reads[1]]['output'].splitlines() if l.strip()]; have=sum(l.strip() in t for l in body)
            what=f"first result still there at the second read: {had}; second result: {have} of {len(body)} lines, {t[:90]!r}"
            if had: hard.append('the first result had not left the prompt')
            elif have!=len(body): rows.append(('result delivery','the second read has the content',[what],''))
    if r['scene']=='survey' and len(q)<3: hard.append(f'only {len(q)} requests')
    m=dict(scene=r['scene'],protocol=pr,seconds=r['seconds'],requests=len(q),calls=len(ids),read=sum(e[1] for e in ends),reused=sum(e[2] for e in ends),written=sum(e[3] for e in ends),largest_prompt=max(prompts or [0]),status=status,task_done=not done,exercised=not hard,runtime_rows_ok=not any(b for c,n,b,_ in rows if not n.startswith('the task is done') and c!='inference'),grounded=not any(b for c,n,b,_ in rows if n.startswith('the model was shown')),causes=sorted({c for c,_,b,_ in rows if b}))
    return r,rows,hard,what,m,[(where.get(i),C[i]['name'],C[i].get('input'),C[i]['status'][-1] if C[i]['status'] else '',len(C[i].get('output','').splitlines())) for i in ids]

def check(dirs,quiet=False):
    failed=0; table=[]
    for out in dirs:
        for pr in('chat','messages'):
            path=f'{out}/{pr}.record.json'
            if not os.path.exists(path): continue
            r,rows,hard,what,m,calls=judge(path); table.append({**m,'dir':os.path.basename(out)}); failed+=any(b for _,_,b,_ in rows)+bool(hard)
            if quiet: continue
            print(f"== {os.path.basename(out)} {pr}, {r['seconds']} s, {m['requests']} requests, {m['read']} tokens read, {m['written']} written")
            for n,name,a,st,lines in calls: print(f"   answer {n+1 if n is not None else '?'}: {name} {json.dumps(a,ensure_ascii=False)[:190]} -> {st}, {lines} lines")
            for c,n,b,t in rows: print(f"{'FAIL '+c if b else 'ok'}: {n}{' :: '+'; '.join(map(str,b)) if b else ''} | {t}"[:1500])
            print(('NOT EXERCISED: '+'; '.join(hard) if hard else 'exercised')+(' | '+what if what else ''))
    print(f"{'run':12}{'protocol':10}{'done':6}{'shown':6}{'runtime':9}{'exercised':11}{'req':>4}{'calls':>6}{'read':>7}{'written':>8}{'max':>6}{'s':>7}  causes")
    for m in table: print(f"{m['dir']:12}{m['protocol']:10}{str(m['task_done']):6}{str(m['grounded']):6}{'ok' if m['runtime_rows_ok'] else 'FAIL':9}{str(m['exercised']):11}{m['requests']:4}{m['calls']:6}{m['read']:7}{m['written']:8}{m['largest_prompt']:6}{m['seconds']:7}  {', '.join(m['causes'])}")
    return failed

def mock(pr,name,wrong):
    """Plays the task as a good model would. `wrong` leaves out one step, and the check has to notice it."""
    sys.path.insert(0,os.environ.get('CASES') or HERE+'/../../ingress'); import cases as c
    t=SCENES[name]; run=lambda *a:('run_command',{"command":"python3","args":list(a)}); read=lambda p,**k:('read_file',{"path":p,**k})
    edit=lambda p,a,b:('edit_file',{"path":p,"old_str":a,"new_str":b}); plan={
     'edit':[read('settings.toml'),edit('settings.toml','retry_limit = 3','retry_limit = 5'),read('settings.toml'),'retry_limit is now 5 and timeout_seconds is 45.'],
     'broken':[read('settings.toml'),edit('settings.toml','retry_limit = 3','retry_limit = 5'),edit('settings.toml','retry_limit = 3','retry_limit = 5'),read('settings.toml'),'retry_limit is now 5 and timeout_seconds is 45.'],
     'cut':['CUT',('write_file',{"path":"data/states.jsonl","content":''.join(json.dumps(x)+'\n' for x in t.get('rows_after',{}).get('data/states.jsonl',[]))}),'The file has 50 lines.'],
     'same':[*[run('mark.py',x) for x in('red','green','blue','white')],read('marks.txt'),'The lines are red, green, blue and white.'],
     'fix':[run('test_shop.py'),read('test_shop.py'),read('shop/prices.py'),read('shop/stock.py'),edit('shop/prices.py','percent / 10)','percent / 100)'),edit('shop/stock.py','> count:','>= count:'),run('test_shop.py'),'12 tests ran and all of them passed.'],
     'correct':[],
     'reread':[read('logs/mon.log'),read('logs/tue.log'),read('logs/wed.log'),read('logs/mon.log'),'pump-4 in mon.log and pump-2 in wed.log.'],
     'survey':[('search_files',{"query":"VEX_MAX_TOOL_ROUNDS"}),read('src/state/conversation/history.rs',offset=256,limit=12),('search_files',{"query":"resolve_max_tool_rounds"}),'VEX_MAX_TOOL_ROUNDS, 12 for a local model and 24 otherwise. src/state/conversation/history.rs reads it in resolve_max_tool_rounds, send_message.rs calls it.']}['fix' if name=='correct' else name]
    if wrong: plan.pop(-2)
    n=[0]
    class H(http.server.BaseHTTPRequestHandler):
        def log_message(*a): pass
        def send(s,code,kind,b): s.send_response(code); s.send_header('Content-Type',kind); s.end_headers(); s.wfile.write(b)
        def do_GET(s): s.send(200,'application/json',b'{"default_generation_settings":{"n_ctx":8192},"total_slots":1}') if s.path=='/props' else s.send(404,'text/plain',b'')
        def do_POST(s):
            s.rfile.read(int(s.headers['Content-Length']))
            if 'count_tokens' in s.path: return s.send(404,'text/plain',b'')
            k=min(n[0],len(plan)-1); n[0]+=1; x=plan[k]
            if x=='CUT':
                a='{"path":"data/states.jsonl","content":"{\\"name\\": \\"Alab'; b=c.tc(0,'c',a,'write_file')+c.ch({},'length')+c.DONE if pr=='chat' else c.MS+c.mtool(0,'c',a,'write_file').rsplit(b'event: content_block_stop',1)[0]+c.mend('max_tokens')
            elif isinstance(x,str): b=c.ch({"content":x})+c.ch({},'stop')+c.DONE if pr=='chat' else c.MS+c.mtext(0,x)+c.mend('end_turn')
            else: a=json.dumps(x[1]); b=c.tc(0,f'c{k}',a,x[0])+c.ch({},'tool_calls')+c.DONE if pr=='chat' else c.MS+c.mtool(0,f'c{k}',a,x[0])+c.mend('tool_use')
            s.send(200,'text/event-stream',b)
    srv=http.server.ThreadingHTTPServer(('127.0.0.1',0),H); threading.Thread(target=srv.serve_forever,daemon=True).start(); return f'http://127.0.0.1:{srv.server_port}'

if __name__=='__main__':
    m=sys.argv[1]
    if m in('check','table'): sys.exit(bool(check(sys.argv[2:],m=='table')))
    name=os.environ['SCENE']; record(sys.argv[2],sys.argv[3],mock(sys.argv[3],name,'wrong' in sys.argv) if m=='mock' else sys.argv[4],name)
