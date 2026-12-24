import subprocess,sys,time,json,urllib.request,re,os
W='PATH'; PORT=18099
def post(path,body,t=1800):
    r=urllib.request.Request(f'http://127.0.0.1:{PORT}{path}',json.dumps(body).encode(),{'Content-Type':'application/json'})
    return json.load(urllib.request.build_opener(urllib.request.ProxyHandler({})).open(r,timeout=t))
def start(name,model,args):
    cmd=[W+'/build/bin/NAME-server','-m',f'{W}/models/{model}.gguf','--host','127.0.0.1','--port',str(PORT),'--device','none',*([] if os.environ.get('REPACK') else ['--no-repack']),'--cache-ram','0','-lv','4']+args
    log=open(f'{W}/logs/{name}.log','w'); log.write('CMD '+' '.join(cmd)+'\n'); log.flush()
    p=subprocess.Popen(cmd,stdout=log,stderr=subprocess.STDOUT)
    t0=time.time()
    while True:
        if p.poll() is not None: print(name,'EXIT',p.returncode); return None
        try:
            urllib.request.build_opener(urllib.request.ProxyHandler({})).open(f'http://127.0.0.1:{PORT}/health',timeout=2); return p
        except Exception: time.sleep(.5)
        if time.time()-t0>900: p.kill(); print(name,'TIMEOUT'); return None
def status(p): return {k:int(v) for k,v in re.findall(r'(VmRSS|RssAnon|RssFile|VmHWM):\s+(\d+)',open(f'/proc/{p.pid}/status').read())}
def io(p): return int(re.search(r'read_bytes: (\d+)',open(f'/proc/{p.pid}/io').read())[1])
def stop(p):
    p.terminate()
    try: p.wait(60)
    except Exception: p.kill(); p.wait()
