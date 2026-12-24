"""Which streams are asked for again without streaming, and what a question does that is too long.

VEX=target/debug/vex python3 fallback.py
"""
import sys,json,http.server,threading,os,shutil,tempfile,subprocess; sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import cases as h
def go(first,plain,question='go',refuse=False):
    log=[]
    class H(http.server.BaseHTTPRequestHandler):
        protocol_version='HTTP/1.1'
        def log_message(*a): pass
        def send(s,c,t,b): s.send_response(c); s.send_header('Content-Type',t); s.send_header('Content-Length',str(len(b))); s.end_headers(); s.wfile.write(b)
        def do_GET(s): s.send(200,'application/json',json.dumps({"default_generation_settings":{"n_ctx":8192},"total_slots":1}).encode()) if s.path=='/props' else s.send(404,'text/plain',b'')
        def do_POST(s):
            b=json.loads(s.rfile.read(int(s.headers['Content-Length'])))
            if 'count' in s.path or 'token' in s.path: return s.send(404,'text/plain',b'')
            log.append((bool(b.get('stream')),len(json.dumps(b['messages']))))
            if refuse: return s.send(400,'application/json',json.dumps({"error":{"code":400,"message":"the request exceeds the available context size, try increasing it","type":"exceed_context_size_error","n_prompt_tokens":20000,"n_ctx":8192}}).encode())
            if b.get('stream'): return s.send(200,'text/event-stream',first if sum(x[0] for x in log)==1 else h.OKM)
            s.send(200 if plain else 500,'application/json',json.dumps({"id":"f","type":"message","role":"assistant","model":"m","content":[{"type":"text","text":"from fallback"}],"stop_reason":"end_turn","stop_sequence":None,"usage":{"input_tokens":1,"output_tokens":1}}).encode())
    srv=http.server.ThreadingHTTPServer(('127.0.0.1',0),H); threading.Thread(target=srv.serve_forever,daemon=True).start()
    w=tempfile.mkdtemp(dir=h.ROOT); os.makedirs(w+'/.vex'); os.makedirs(w+'/home'); open(w+'/mark.sh','w').write('echo ran >> log.txt\n'); subprocess.run(['git','init','-q',w])
    open(w+'/.vex/config.toml','w').write(f'model_url = "http://127.0.0.1:{srv.server_port}/v1/messages"\nmodel_name = "local/default"\n')
    p=subprocess.run([h.VEX,'-f','-p',question,'-m','jsonl','exec'],cwd=w,env={**{k:v for k,v in os.environ.items() if 'proxy' not in k.lower()},'HOME':w+'/home'},capture_output=True,text=True,timeout=90)
    srv.shutdown(); ran=len(open(w+'/log.txt').read().split()) if os.path.exists(w+'/log.txt') else 0
    st=[json.loads(x) for x in p.stdout.splitlines() if x.startswith('{')]
    return dict(ran=ran,exit=p.returncode,stream=[x[0] for x in log],status=next((x['status'] for x in st if x.get('summary')),None),text=(st[0].get('response') or '')[:60] if st else '',err=p.stderr.strip()[-150:],sizes=[x[1] for x in log] if len(question)>99 else None)
os.makedirs(h.ROOT,exist_ok=True)
head=h.MS; t=h.mtext(0,'Half an ans'); c=h.mtool(0,'a')
for n,a in {'header only':(head,True),'header only, fallback fails':(head,False),'header and half an answer':(head+t,True),'header and a whole call':(head+c,True),'header and half a call':(head+c[:len(c)//2],True),
  'question too long':(b'',True,'word '*16000,True)}.items(): print(f'{n:<30}',go(*a),flush=True)
shutil.rmtree(h.ROOT,ignore_errors=True)
