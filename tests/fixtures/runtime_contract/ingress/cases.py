"""Scripted model server and the real program. Every execution of the command adds a line to log.txt.

VEX=target/debug/vex python3 cases.py        prints one line per case, exit code 1 if one fails
VEX=target/debug/vex python3 cases.py cuts   ends one stream per protocol at every byte
VEX=target/debug/vex python3 cases.py long   checks that long pulses keep the question

Do not change an expected value to make a case pass.
"""
import collections,concurrent.futures as cf,http.server,json,os,shutil,subprocess,sys,tempfile,threading
VEX=os.path.abspath(os.environ.get('VEX','target/debug/vex')); ROOT=tempfile.mkdtemp()
def sse(o): return b'data: '+(o if isinstance(o,str) else json.dumps(o,ensure_ascii=False)).encode()+b'\n\n'
def ch(delta,fin=None): return sse({"id":"m","object":"chat.completion.chunk","created":1,"model":"m","choices":[{"index":0,"delta":delta,"finish_reason":fin}]})
def tc(i,id,args,name='run_command'): return ch({"tool_calls":[{"index":i,"id":id,"type":"function","function":{"name":name,"arguments":args}}]})
A=json.dumps({"command":"sh","args":["mark.sh"]})
def tag(c="sh"): return f"<tool_call>\n<function=run_command>\n<parameter=command>\n{c}\n</parameter>\n<parameter=args>\n[\"mark.sh\"]\n</parameter>\n</function>\n</tool_call>"
DONE=sse('[DONE]')
def ev(o): return b'event: '+o['type'].encode()+b'\n'+sse(o)
MS=ev({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","content":[],"model":"m","stop_reason":None,"stop_sequence":None,"usage":{"input_tokens":0,"output_tokens":0}}})
def mtool(i,id,args=A,name='run_command'): return ev({"type":"content_block_start","index":i,"content_block":{"type":"tool_use","id":id,"name":name,"input":{}}})+ev({"type":"content_block_delta","index":i,"delta":{"type":"input_json_delta","partial_json":args}})+ev({"type":"content_block_stop","index":i})
def mtext(i,t,think=False):
    b={"type":"thinking","thinking":"","signature":""} if think else {"type":"text","text":""}
    d={"type":"thinking_delta","thinking":t} if think else {"type":"text_delta","text":t}
    return ev({"type":"content_block_start","index":i,"content_block":b})+ev({"type":"content_block_delta","index":i,"delta":d})+ev({"type":"content_block_stop","index":i})
def mend(r='tool_use'): return ev({"type":"message_delta","delta":{"stop_reason":r,"stop_sequence":None},"usage":{"output_tokens":9}})+ev({"type":"message_stop"})
OKC=ch({"role":"assistant","content":"finished"})+ch({},"stop")+DONE
OKM=MS+mtext(0,"finished")+mend('end_turn')
def server(first,proto,second=None,always=None):
    st={'n':0,'bodies':[]}
    class H(http.server.BaseHTTPRequestHandler):
        protocol_version='HTTP/1.1'
        def log_message(*a): pass
        def do_GET(s): s.send_response(404); s.send_header('Content-Length','0'); s.end_headers()
        def do_POST(s):
            b=s.rfile.read(int(s.headers.get('Content-Length',0))); 
            if 'count_tokens' in s.path: s.send_response(404); s.send_header('Content-Length','0'); s.end_headers(); return
            st['n']+=1; st['bodies'].append(b)
            d=always(st['n']) if always else first if st['n']==1 else second if second and st['n']==2 else (OKC if proto=='chat' else OKM)
            s.send_response(200); s.send_header('Content-Type','text/event-stream'); s.send_header('Transfer-Encoding','chunked'); s.end_headers()
            s.wfile.write(b'%x\r\n'%len(d)+d+b'\r\n0\r\n\r\n'); s.wfile.flush()
    h=http.server.ThreadingHTTPServer(('127.0.0.1',0),H); threading.Thread(target=h.serve_forever,daemon=True).start(); return h,st
N=[0]; L=threading.Lock()
def run(first,proto,second=None,always=None):
    with L: N[0]+=1; k=N[0]
    w=f'{ROOT}/{k}'; os.makedirs(w+'/.vex'); os.makedirs(w+'/home'); h,st=server(first,proto,second,always)
    path='/v1/chat/completions' if proto=='chat' else '/v1/messages'
    open(w+'/.vex/config.toml','w').write(f'model_url = "http://127.0.0.1:{h.server_port}{path}"\nmodel_name = "local/default"\n')
    open(w+'/mark.sh','w').write('echo ran >> log.txt\n'); open(w+'/other.sh','w').write('echo other >> log.txt\n')
    subprocess.run(['git','init','-q',w])
    env={k:v for k,v in os.environ.items() if 'proxy' not in k.lower()}; env['HOME']=w+'/home'
    try: p=subprocess.run([VEX,'-f','-p','go','-m','jsonl','exec'],cwd=w,env=env,capture_output=True,text=True,timeout=60); rc=p.returncode; out=p.stdout+p.stderr
    except subprocess.TimeoutExpired as e: rc='timeout'; out=str(e.stdout)
    h.shutdown(); f=w+'/log.txt'; runs=len(open(f).read().split()) if os.path.exists(f) else 0
    shutil.rmtree(w); return runs,rc,st['n'],out,[[m for m in json.loads(b)['messages'] if m['role']!='system'] for b in st['bodies'][1:]]
FAILS=('connection ends','reason length','half a frame','ends','other arguments','final answer cut','for ever')
def corpus():
    bad=0
    C={('chat','one native call'):(1,tc(0,'a',A)+ch({},'tool_calls')+DONE),('chat','two calls, equal arguments'):(2,tc(0,'a',A)+tc(1,'b',A)+ch({},'tool_calls')+DONE),
     ('chat','native then same as text'):(1,tc(0,'a',A)+ch({"content":tag()})+ch({},'tool_calls')+DONE),('chat','text then same as native'):(1,ch({"content":tag()})+tc(0,'a',A)+ch({},'tool_calls')+DONE),
     ('chat','tagged text only'):(1,ch({"content":tag()})+ch({},'stop')+DONE),('chat','reasoning only'):(0,ch({"reasoning_content":"Maybe "+tag()})+ch({"content":"No."})+ch({},'stop')+DONE),
     ('chat','code block'):(0,ch({"content":"Example:\n```\n"+tag()+"\n```\n"})+ch({},'stop')+DONE),('chat','inline code'):(0,ch({"content":"Use `<function=run_command><parameter=command>sh</parameter><parameter=args>[\"mark.sh\"]</parameter></function>` here."})+ch({},'stop')+DONE),
     ('chat','bare JSON'):(0,ch({"content":json.dumps({"name":"run_command","arguments":json.loads(A)})})+ch({},'stop')+DONE),
     ('chat','full call, reason length'):(0,tc(0,'a',A)+ch({},'length')+DONE),('chat','full call, connection ends'):(0,tc(0,'a',A)),
     ('messages','one native call'):(1,MS+mtool(0,'a')+mend()),('messages','two calls, equal arguments'):(2,MS+mtool(0,'a')+mtool(1,'b')+mend()),
     ('messages','native then same as text'):(1,MS+mtool(0,'a')+mtext(1,tag())+mend()),('messages','text then same as native'):(1,MS+mtext(0,tag())+mtool(1,'a')+mend()),
     ('messages','tagged text only'):(1,MS+mtext(0,tag())+mend('end_turn')),('messages','reasoning only'):(0,MS+mtext(0,"Maybe "+tag(),True)+mtext(1,"No.")+mend('end_turn')),
     ('messages','code block'):(0,MS+mtext(0,"Example:\n```\n"+tag()+"\n```\n")+mend('end_turn')),('messages','full call, reason length'):(0,MS+mtool(0,'a')+mend('max_tokens')),('messages','full call, connection ends'):(0,MS+mtool(0,'a')),
     ('chat','finish reason, no [DONE]'):(1,tc(0,'a',A)+ch({},'tool_calls')),('chat','full call, then half a frame'):(0,tc(0,'a',A)+b'data: {"id":"m","cho'),
     ('chat','half arguments, connection ends'):(0,tc(0,'a',A[:15])),('chat','text only, connection ends'):(0,ch({"content":"Half an ans"})),
     ('chat','nothing, connection ends'):(0,b''),('messages','block not closed, ends'):(0,MS+mtool(0,'a').split(b'event: content_block_stop')[0]),
     ('messages','text only, connection ends'):(0,MS+mtext(0,"Half an ans")),
     ('chat','same ID, same arguments'):(1,tc(0,'a',A)+tc(1,'a',A)+ch({},'tool_calls')+DONE),('messages','same ID, same arguments'):(1,MS+mtool(0,'a')+mtool(1,'a')+mend()),
     ('chat','same ID, other arguments'):(0,tc(0,'a',A)+tc(1,'a',json.dumps({"command":"sh","args":["other.sh"]}))+ch({},'tool_calls')+DONE),
     ('messages','same ID, other arguments'):(0,MS+mtool(0,'a')+mtool(1,'a',json.dumps({"command":"sh","args":["other.sh"]}))+mend()),
     ('chat','command is a number'):(0,tc(0,'a','{"command":42}')+ch({},'tool_calls')+DONE),('chat','extra field'):(0,tc(0,'a',json.dumps({"command":"sh","args":["mark.sh"],"zzz":1}))+ch({},'tool_calls')+DONE),
     ('chat','one text with a space'):(0,tc(0,'a','{"command":"sh mark.sh"}')+ch({},'tool_calls')+DONE),('chat','shell line'):(1,tc(0,'a','{"command":"sh mark.sh | cat","shell":true}')+ch({},'tool_calls')+DONE),
     ('chat','unknown tool'):(0,tc(0,'a',A,'no_such_tool')+ch({},'tool_calls')+DONE)}
    SECOND={'chat':ch({"content":"Half an ans"}),'messages':MS+ev({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}})+ev({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Half an ans"}})}
    REPLAY={'chat':tc(0,'a',A)+ch({},'tool_calls')+DONE,'messages':MS+mtool(0,'a')+mend()}
    with cf.ThreadPoolExecutor(3) as ex:
        # A cut call is asked for once more (cut_call.py). Here the second answer is cut too.
        R={k:ex.submit(run,v[1],k[0],v[1] if k[1].endswith('reason length') else None) for k,v in C.items()}
        O=json.dumps({"command":"sh","args":["other.sh"]})
        def one(pr,i,a=A): return tc(0,i,a)+ch({},'tool_calls')+DONE if pr=='chat' else MS+mtool(0,i,a)+mend()
        for pr in('chat','messages'):
            for nm,want,sec in(('done, then final answer cut',1,SECOND[pr]),('next round, same ID, equal',2,one(pr,'a')),('next round, new ID, equal',2,one(pr,'z')),('next round, same ID, other',2,one(pr,'a',O))):
                C[(pr,nm)]=(want,b''); R[(pr,nm)]=ex.submit(run,REPLAY[pr],pr,sec)
        def w(n,t): return tc(0,f'w{n}',json.dumps({"path":"note.txt","content":t}),'write_file')+ch({},'tool_calls')+DONE
        def rd(n): return tc(0,f'r{n}',json.dumps({"path":"note.txt"}),'read_file')+ch({},'tool_calls')+DONE
        E=json.dumps({"command":"sh","args":["-c","cat note.txt; echo ran >> log.txt; exit 1"]})
        def cy(n): return tc(0,f'c{n}',E)+ch({},'tool_calls')+DONE
        for nm,want,f in(('same command for ever',4,lambda n: one('chat',f'k{n}')),('changing output, 6 rounds',6,lambda n: tc(0,f'd{n}',json.dumps({"command":"sh","args":["-c","date +%N; echo ran >> log.txt"]}))+ch({},'tool_calls')+DONE if n<7 else OKC),
            ('test, edit, test, edit, test',3,lambda n: [None,cy(1),w(2,'b'),cy(3),w(4,'c'),cy(5)][n] if n<6 else OKC)):
            C[('chat',nm)]=(want,b''); R[('chat',nm)]=ex.submit(run,b'','chat',None,f)
        # Different commands whose output is equal (empty) are no repeat.
        def df(pr,split):
            def f(n):
                if n>6: return OKC if pr=='chat' else OKM
                a=json.dumps({"command":"sh","args":["-c",f"echo ran{n} >> log.txt"]})
                if pr=='messages': return MS+mtool(0,f'q{n}',a)+mend()
                if not split: return tc(0,f'q{n}',a)+ch({},'tool_calls')+DONE
                return tc(0,f'q{n}','')+b''.join(ch({"tool_calls":[{"index":0,"function":{"arguments":a[i:i+9]}}]}) for i in range(0,len(a),9))+ch({},'tool_calls')+DONE
            return f
        for pr,nm,split in(('chat','6 commands, equal output',0),('chat','the same, arguments in pieces',1),('messages','6 commands, equal output',0)):
            C[(pr,nm)]=(6,b''); R[(pr,nm)]=ex.submit(run,b'',pr,None,df(pr,split))
        for k,v in C.items():
            r=R[k].result(); st=next((json.loads(x)['status'] for x in r[3].splitlines() if x.startswith('{"summary"')),'none')
            want='Failed' if k[1].endswith(FAILS) else 'Completed'; good=r[0]==v[0] and st==want and (r[1]==0)==(st=='Completed'); bad+=not good
            print(f"{'ok  ' if good else 'FAIL'} {k[0]:<9}{k[1]:<32} runs {r[0]} of {v[0]}, {st}, expected {want}, requests {r[2]}",flush=True)
    print(f"{len(C)-bad} of {len(C)} cases pass"); return bad
def cuts():
    bad=0; only=sys.argv[2:]
    for pr,s in {'chat':tc(0,'a',A)+ch({},'tool_calls')+DONE,'messages':MS+mtool(0,'a')+mend()}.items():
        if only and pr not in only: continue
        mark=s.index(b'\n\n',s.index(b'"finish_reason": "tool_calls"' if pr=='chat' else b'"stop_reason": "tool_use"'))+1
        with cf.ThreadPoolExecutor(4) as ex: R=list(ex.map(lambda k:(k,)+run(s[:k],pr)[:2],range(len(s)+1)))
        early=[k for k,n,_ in R if k<mark and n]; silent=[k for k,_,c in R if k<mark and c==0]; bad+=len(early)+len(silent)
        print(f"{pr}: {len(R)} positions, stop reason complete at {mark}. Runs before it: {len(early)} {early}. Success before it: {len(silent)} {silent}",flush=True)
    return bad
def long():
    bad=0
    for pr in('chat','messages'):
        def f(n):
            if n>11: return OKC if pr=='chat' else OKM
            a=json.dumps({"command":"sh","args":["-c",f"echo {n}; echo ran >> log.txt"]})
            return tc(0,f'c{n}',a)+ch({},'tool_calls')+DONE if pr=='chat' else MS+mtool(0,f'c{n}',a)+mend()
        r=run(b'',pr,None,f); lost=[]; loose=[]
        for i,m in enumerate(r[4],2):
            t=json.dumps(m)
            if not any(x['role']=='user' and (x['content']=='go' or any(isinstance(b,dict) and b.get('text')=='go' for b in x['content'])) for x in m if x['content']): lost.append(i)
            made={c['id'] for x in m for c in (x.get('tool_calls') or [])}|{b['id'] for x in m if isinstance(x['content'],list) for b in x['content'] if b.get('type')=='tool_use'}
            got={x['tool_call_id'] for x in m if x['role']=='tool'}|{b['tool_use_id'] for x in m if isinstance(x['content'],list) for b in x['content'] if b.get('type')=='tool_result'}
            if made!=got: loose.append(i)
        bad+=len(lost)+len(loose); print(f"{pr}: {r[2]} requests, {r[0]} runs. Without the question: {lost}. Call and result not together: {loose}")
    return bad
if __name__=='__main__':
    try: bad={'cuts':cuts,'long':long}.get(sys.argv[1] if len(sys.argv)>1 else '',corpus)()
    finally: shutil.rmtree(ROOT,ignore_errors=True)
    sys.exit(bool(bad))
