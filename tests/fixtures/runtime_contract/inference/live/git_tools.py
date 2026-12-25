"""Live check of the seven Git tools on both protocols: real model, real vex, real Git.

Each case asks for a result, never for a tool. The judge compares it with Git itself, and the
Rust parser and argument check read every recorded answer again. VEX_REV is the full commit.
The model is under VEX_LAB_ROOT, VEX_SERVER is the model server for this machine. A second start goes on
with the cases that are missing. SEEDS=n repeats the seven cases with n seeds.
"""
MODE="seven"
import os, sys, time, json, gzip, socket, subprocess as sp, shutil, hashlib, re, tempfile
import tarfile, traceback, pathlib, contextlib, fcntl, uuid
from pathlib import Path
import requests
ROOT=Path(os.environ.get("VEX_LAB_ROOT","/content"))
SAVE=ROOT/"save"
SAVE.mkdir(parents=True,exist_ok=True)
REPO=os.environ.get("VEX_REPO","https://github.com/aistar-au/vexcoder.git")
REV=os.environ["VEX_REV"]
MODEL_HASH="8c3c5cb77c4591dd958a96b7131e49394a4140d5de2177d8ce7395b51ee995b0"
SERVER_HASH=""
LIVE=os.environ.get("LIVE","1")=="1"
FAIL_FAST=False
SEEDS=int(os.environ.get("SEEDS","1"))
LIMIT=int(os.environ.get("LIMIT","180"))
def digest(p):
    with open(p,"rb") as f:
        h=hashlib.sha256()
        for b in iter(lambda:f.read(4<<20),b""): h.update(b)
        return h.hexdigest()
def put(path,data):
    tmp=path.with_suffix(path.suffix+".tmp")
    tmp.write_text(json.dumps(data,ensure_ascii=False,indent=2))
    tmp.replace(path)
def load(path): return json.loads(path.read_text())
def need(ok,message):
    if not ok: raise RuntimeError(message)
def saved(p):
    print("Saved",p,"SHA256",digest(p),flush=True)
def pack(stage,status,folder):
    put(folder/"stage.json",dict(stage=stage,status=status,revision=REV,mode=MODE,run=run,utc=time.strftime("%FT%TZ",time.gmtime())))
    hashes={str(p.relative_to(folder)):digest(p) for p in folder.rglob("*") if p.is_file() and p.name!="hashes.json"}
    put(folder/"hashes.json",hashes)
    archive=SAVE/f"vex-git-{run}-{stage}-{status}-{uuid.uuid4().hex[:6]}.tgz"
    tmp=archive.with_suffix(".part")
    with tarfile.open(tmp,"w:gz") as t: t.add(folder,arcname=stage)
    with tarfile.open(tmp) as t: need(t.getmember(stage+"/stage.json").size>0,"archive check failed")
    tmp.replace(archive)
    saved(archive)
    return archive
def cmd(args,log,work=None,extra=None,limit=1800):
    with log.open("a") as out:
        result=sp.run([str(a) for a in args],cwd=work or base,env={**env,**(extra or {})},
                      stdout=out,stderr=sp.STDOUT,timeout=limit)
    if result.returncode:
        print(log.read_text(errors="replace")[-2300:])
        raise RuntimeError(f"{args[0]} exited {result.returncode}. See {log.name}")
def run_stage(stage,action):
    global active
    marker=base/(stage+".done")
    if marker.exists():
        p=Path(marker.read_text())
        if p.is_file() and digest(p)==(base/(stage+".sha")).read_text():
            print(stage,"already passed",p.name)
            return
    active=base/stage
    active.mkdir(exist_ok=True)
    print(time.strftime("%H:%M:%S"),stage,flush=True)
    if (active/"failure.txt").exists(): (active/"failure.txt").rename(active/("previous-failure-"+uuid.uuid4().hex[:6]+".txt"))
    try:
        result=action(active)
    except BaseException:
        (active/"failure.txt").write_text(traceback.format_exc())
        pack(stage,"FAIL",active)
        raise
    p=pack(stage,result or "PASS",active)
    (base/(stage+".sha")).write_text(digest(p))
    marker.write_text(str(p))
def prepare(d):
    global env
    log=d/"setup.log"
    if not shutil.which("rustup",path=env["PATH"]):
        cmd(["curl","--proto","=https","--tlsv1.2","-fsSL","https://sh.rustup.rs","-o",base/"rustup.sh"],log)
        cmd(["sh",base/"rustup.sh","-y","--no-modify-path","--profile","minimal","--default-toolchain","none"],log)
    cmd(["rustup","toolchain","install","1.93.0","--profile","minimal","--no-self-update"],log)
    for a in [["rustc","--version"],["cargo","--version"],["git","--version"]]:cmd(a,log)
    need(shutil.disk_usage(base).free>7*1024**3,"Need 7 GiB free for the Rust build")
    if not (base/"ready").exists():
        dest=Path(tempfile.mkdtemp(dir=base,prefix="src-"))
        cmd(["git","init","-q"],log,dest)
        cmd(["git","fetch","--no-tags","--depth=1",REPO,REV],log,dest)
        cmd(["git","checkout","--detach","FETCH_HEAD"],log,dest)
        need(sp.check_output(["git","rev-parse","HEAD"],cwd=dest,text=True).strip()==REV,"wrong revision")
        if patch:
            cmd(["git","apply","--check",base/"candidate.patch"],log,dest)
            cmd(["git","apply",base/"candidate.patch"],log,dest)
        (base/"ready").write_text(str(dest))
    (d/"native-git.patch").write_text(patch)
    print("Building the locked Rust tests. A cold build can take several minutes.",flush=True)
    (d/"build.log").write_text("")
    cmd(["cargo","test","--locked","--lib","--no-run","--message-format=json"],d/"build.log",src(),limit=3600)
    paths=[]
    for line in (d/"build.log").read_text(errors="replace").splitlines():
        if not line.startswith("{"):continue
        try:item=json.loads(line)
        except ValueError:continue
        if item.get("executable") and item.get("profile",{}).get("test") and item["target"]["name"]=="vexcoder":paths.append(item["executable"])
    need(len(paths)==1,"Expected one unit test executable")
    (base/"tester").write_text(paths[0])
    unit=d/"rust.log"
    cmd([paths[0],"native_git_","arguments::tests","plan_05_every_defined","served_envelope_matches_serialized_signals",
         "runtime_schema_matches_types","bounds_streams_without_truncating_success",
         "--skip","replay_native_git_stream","--test-threads=1"],unit,src(),{"VEX_GIT_SCHEMAS":str(d/"schema.json")})
    need("native_git_admission_rebuilds_the_cursor_at_a_unicode_boundary ... ok" in unit.read_text(),"missing pagination tests")
    need("native_git_wire ... ok" in unit.read_text() and "status_preserves_xy ... ok" in unit.read_text(),"missing test group")
    print(unit.read_text().split("test result:")[-1])
    for proto,record,index in [("chat","fix-3-chat",11),("messages","fix-2-messages",0)]:
        fixture=src()/"tests/fixtures/runtime_contract/inference/live/results/ee695a9-l4"/(record+".record.json.gz")
        raw=json.loads(gzip.decompress(fixture.read_bytes()))["requests"][index]["response"]
        replay(d/("recorded-"+proto),raw.encode(),"git_status",{})
def src():return Path((base/"ready").read_text())
def replay(d,raw,n,args,proto=None):
    d.mkdir(exist_ok=True)
    (d/"response.sse").write_bytes(raw)
    registry=load(base/"01-rust"/"schema.json")["full"][proto or ("chat" if d.name.endswith("chat") else "messages")]
    tools=[x.get("function",x) for x in registry]
    entry=next(x for x in tools if x["name"]==n)
    put(d/"expected.json",{"name":n,"args":args,"wire_schema":entry.get("parameters",entry.get("input_schema"))})
    cmd([(base/"tester").read_text(),"replay_native_git_stream","--nocapture"],d/"replay.log",src(),{"NATIVE_CASE":str(d)},120)
    need("1 passed" in (d/"replay.log").read_text() and (d/"observed.json").is_file(),"no replay result")
def api(d):
    cmd(["cargo","test","--locked","--test","runtime_integration","native_git_","--","--nocapture"],
        d/"api.log",src(),{"GIT_CASE_OUTPUT":str(d)},2400)
    need("3 passed" in (d/"api.log").read_text(),"missing API test")
    summaries={}
    defs=load(base/"01-rust"/"schema.json")["full"]
    for proto in ("chat","messages"):
        for allow in ("true","false"):
            sent=load(d/f"{proto}-{allow}.json")["requests"][0]["tools"]
            need(sent==defs[proto],f"{proto} sent different tools than the Rust registry")
        for budget in (2500,600):
            report=load(d/f"long-{proto}-{budget}.json")
            expected=report["expected"]
            results=report["results"]
            need(len(results)>2,"No continuation exercised")
            parts=[]
            for _,text in results:
                header,page=text.split("\n",1)
                need(len(text)<=budget and "chars omitted" not in text,"Truncated page")
                parts.append(page)
            need("".join(parts)==expected and header.endswith(" END"),"Incomplete Git result")
            key=f"{proto}-{budget}"
            summaries[key]=dict(pages=len(parts),bytes=len(expected.encode()),exact=True,sha256=hashlib.sha256(expected.encode()).hexdigest())
            print(key,summaries[key],flush=True)
    put(d/"delivery.json",summaries)
def the_model():
    for parent,dirs,names in os.walk(ROOT):
        dirs[:]=[x for x in dirs if x not in ("drive","save","sample_data","target") and not x.startswith(".")]
        for p in (Path(parent)/n for n in names if n.endswith(".gguf")):
            if p.stat().st_size==13292481120 and digest(p)==MODEL_HASH:return p.resolve()
    raise RuntimeError(f"The model is not under {ROOT}. Finish the setup first.")
def hardware(d):
    global model,server,libs,SERVER_HASH
    if shutil.which("nvidia-smi"):
        cmd(["nvidia-smi","--query-gpu=name,memory.total,memory.free,driver_version","--format=csv"],d/"gpu.txt")
        print((d/"gpu.txt").read_text())
        need(int(sp.check_output(["nvidia-smi","--query-gpu=memory.free","--format=csv,noheader,nounits"],text=True).splitlines()[0])>=15000,"Need 15,000 MiB free on the card.")
    model=the_model()
    server=Path(os.environ["VEX_SERVER"]).resolve()
    SERVER_HASH=digest(server)
    libdirs=[server.parent,server.parent.parent/"lib"]
    for root,dirs,names in os.walk(ROOT):
        dirs[:]=[x for x in dirs if x not in ("drive","save","target") and not x.startswith(".")]
        if any(n.startswith(("libllama.so","libggml")) for n in names):libdirs.append(Path(root))
    libs=":".join(dict.fromkeys(map(str,libdirs)))+":"+os.environ.get("LD_LIBRARY_PATH","")
    put(d/"receipt.json",dict(server=SERVER_HASH,model=MODEL_HASH,window=8192,parallel=1))
@contextlib.contextmanager
def serving(d,seed):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        port=sock.getsockname()[1]
    url=f"http://127.0.0.1:{port}"
    args=[str(server),"-m",str(model),"--alias","local/default","--host","127.0.0.1","--port",str(port),"-ngl","999","--no-repack","--ctx-size","8192","--parallel","1","--cache-ram","0","--jinja","-lv","4","--seed",str(seed)]
    session=requests.Session()
    session.trust_env=False
    with (d/f"server-{seed}.log").open("w") as log:
        proc=sp.Popen(args,stderr=sp.STDOUT,stdout=log,env={**env,"LD_LIBRARY_PATH":libs})
        try:
            until=time.monotonic()+LIMIT
            while True:
                need(proc.poll() is None,"server stopped. Check server log and CUDA libraries")
                need(time.monotonic()<until,"server startup timed out")
                try:
                    if session.get(url+"/health",timeout=2).ok:break
                except requests.RequestException:pass
                time.sleep(1)
            yield url,session
        finally:
            session.close()
            if proc.poll() is None:
                proc.terminate()
                try:proc.wait(12)
                except sp.TimeoutExpired:proc.kill();proc.wait()
import threading, secrets
from http.server import ThreadingHTTPServer, BaseHTTPRequestHandler

def fixture(w,staged,values,settings):
    def git(*a):
        return sp.check_output(["git",*a],cwd=w,env=settings).decode().rstrip("\n")
    git("init","-q")
    (w/".git/info/exclude").write_text(".vex/\n")
    f=w/"release.txt"
    rows=[f"Release {i} café review complete and ready for distribution to all regional offices." for i in range(72)]
    rows[37]="North reference = "+values[0]
    rows[70]="South reference = "+values[1]
    f.write_text("\n".join(rows)+"\n")
    git("add",f.name)
    git("-c","user.name=fixture","-c","user.email=fixture@example.invalid","commit","-qm","Baseline")
    f.write_text("Regional references retired.\n")
    if staged:git("add",f.name)
    args=["diff"]+(["--cached"] if staged else [])
    expected=git(*args)
    need(2500<expected.index(values[0])<4400 and expected.index(values[1])>5000,"invalid challenge")
    return expected,lambda:(git("rev-parse","HEAD"),git("write-tree"),git("status","--porcelain"),git(*args))

@contextlib.contextmanager
def record(d,endpoint,url,session):
    rounds=[]
    class Proxy(BaseHTTPRequestHandler):
        def log_message(self,*a): pass
        def do_GET(self):
            if self.path!="/props":return self.send_error(404)
            r=session.get(url+self.path,timeout=10)
            self.send_response(r.status_code)
            self.send_header("Content-Type","application/json")
            self.end_headers()
            self.wfile.write(r.content)
        def do_POST(self):
            try:
                raw=self.rfile.read(int(self.headers["Content-Length"]))
                folder=d/f"round-{len(rounds):02}"
                folder.mkdir()
                (folder/"request.json").write_bytes(raw)
                (folder/"endpoint.txt").write_text(self.path)
                need(self.path==endpoint and len(rounds)<10,"protocol mismatch or round limit")
                rounds.append(folder)
                own=("host","content-length","connection","accept-encoding")
                sent={k:v for k,v in self.headers.items() if k.lower() not in own}
                start=time.monotonic()
                with session.post(url+endpoint,data=raw,headers=sent,timeout=(5,LIMIT),stream=True) as r:
                    self.send_response(r.status_code)
                    self.send_header("Content-Type",r.headers.get("Content-Type","text/event-stream"))
                    self.end_headers()
                    with (folder/"response.sse").open("wb") as out:
                        for chunk in r.iter_content(4096):
                            out.write(chunk)
                            out.flush()
                            need(out.tell()<8*1024**2,"oversized stream")
                            self.wfile.write(chunk)
                    put(folder/"timing.json",dict(seconds=time.monotonic()-start,http=r.status_code))
            except Exception:
                (d/"relay-error.txt").write_text(traceback.format_exc())
                self.close_connection=True
    with ThreadingHTTPServer(("127.0.0.1",0),Proxy) as http:
        t=threading.Thread(target=http.serve_forever,daemon=True)
        t.start()
        try:yield f"http://127.0.0.1:{http.server_port}"+endpoint,rounds
        finally:http.shutdown();t.join()

def pulse(d,w,settings,task,approval):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0))
        port=sock.getsockname()[1]
    key=secrets.token_hex(24)
    url=f"http://127.0.0.1:{port}/v1/"
    settings.update(VEX_API_KEY=key,VEX_API_PORT=str(port),VEX_API_HOST="127.0.0.1")
    binary=Path(env["CARGO_TARGET_DIR"])/"debug/vex"
    with requests.Session() as local,(d/"vex.log").open("w") as log,(d/"pulse.jsonl").open("w") as out:
        local.trust_env=False
        proc=sp.Popen([binary,"serve"],cwd=w,env=settings,stdin=sp.DEVNULL,stdout=log,stderr=sp.STDOUT)
        try:
            start=time.monotonic()
            while True:
                need(time.monotonic()-start<25 and proc.poll() is None,"vex startup failed")
                try:
                    if local.get(url+"health",headers={"Authorization":"Bearer "+key},timeout=1).ok:break
                except requests.RequestException:pass
                time.sleep(.08)
            payload=dict(type="submit_input",task_id="task-rows",request_id="r1",input=task)
            signals=[];pending=None;granted=False
            with local.post(url+"pulses",headers={"Authorization":"Bearer "+key},json=payload,stream=True,timeout=(5,LIMIT)) as r:
                r.raise_for_status()
                for line in r.iter_lines(chunk_size=512):
                    need(time.monotonic()-start<3*LIMIT,"pulse timeout")
                    if not line.startswith(b"data:"):continue
                    e=json.loads(line[5:])
                    print(json.dumps(e),file=out,flush=True)
                    s=e["signal"]
                    signals.append(s)
                    block=s.get("block",{})
                    if block.get("status")=="waiting_approval":
                        pending=(block.get("name"),block.get("input"))
                    if s["type"]=="approval_request":
                        need(approval and not granted and pending==approval and s["scope"]=="once" and s["tool_name"]==approval[0] and s["capability"]=="apply-patch","unexpected approval, stopped without granting")
                        decision=dict(type="approve_capability",request_id=e["request_id"],task_id="task-rows",scope="once",capability=s["capability"])
                        local.post(url+"approve",headers={"Authorization":"Bearer "+key},json=decision,timeout=10).raise_for_status()
                        granted=True
                    if s["type"]=="tool_call_completed":
                        print(" ",s["tool_name"],s["status"],flush=True)
                        need(s["status"]=="complete" and s["tool_name"] in GIT|READS,f"{s['tool_name']} failed or is not for reading")
                    if s["type"]=="pulse_end":break
            return signals
        finally:
            proc.terminate()
            try:proc.wait(5)
            except sp.TimeoutExpired:proc.kill();proc.wait()

def grade(d,proto,rounds,signals,expected,values,task,kind,approval):
    paged=kind in ("staged","unstaged")
    required={"git_diff","git_output"} if paged else {"git_"+kind}
    proof=[]
    need(not (d/"relay-error.txt").exists(),"transport failure")
    need(signals and signals[-1]["type"]=="pulse_end" and signals[-1]["status"]=="completed" and (approval or not signals[-1]["changed_files"]),"incomplete pulse or changed files")
    calls=[s for s in signals if s["type"]=="tool_call_completed"]
    need(len(rounds)==len(calls)+1,"expected one native call per turn followed by final answer")
    schema=load(base/"01-rust"/"schema.json")["full"][proto]
    joined=b""
    root=None
    pages=[]
    seen=set()
    for i,folder in enumerate(rounds):
        req=load(folder/"request.json")
        need(req["tools"]==schema and req["tool_choice"] in ("auto",{"type":"auto"}),"schema drift or forced choice")
        msgs=req["messages"]
        need("For a Git page, use" not in str(req),"coached prompt")
        if i==0:
            need(msgs[-1]["content"]==task and (approval or all(v not in str(req) for v in values)),"prompt leak")
            continue
        c=calls[i-1]
        name=c["tool_name"]
        cid=c["tool_call_id"]
        need(cid not in seen and c["evidence"]["outcome"]=="success","failed or duplicate result")
        seen.add(cid)
        a,b=msgs[-2:]
        if proto=="chat":
            call,=a["tool_calls"]
            n=call["function"]["name"]
            args=json.loads(call["function"]["arguments"])
            result=b["content"]
            need(b["role"]=="tool" and b["tool_call_id"]==cid,"chat linkage")
        else:
            call,=[x for x in a["content"] if x["type"]=="tool_use"]
            n,args=call["name"],call["input"]
            reply,=b["content"]
            need(b["role"]=="user" and reply["type"]=="tool_result" and reply["tool_use_id"]==cid,"messages linkage")
            result=reply["content"]
        need(a["role"]=="assistant" and n==name and call["id"]==cid,"assistant call mismatch")
        replay(rounds[i-1]/"rust", (rounds[i-1]/"response.sse").read_bytes(),name,args,proto)
        proof.append(dict(name=name,args=args,id=cid,raw_schema=True,normalized_without_repair=True))
        put(d/"calls.json",proof)
        if not paged:
            if name in required:
                if result.startswith(f"Tool {name} completed."):
                    result=result.split("\nOutput:\n",1)[1]
                elif result.startswith(f"Git page {cid}:0/"):
                    header,result=result.split("\n",1)
                    need(header==f"Git page {cid}:0/{len(result.encode())} END","partial short result")
                need(result==c["output"],"tool payload differs from model input")
                if approval:need((name,args)==approval,"write arguments differ")
                elif kind=="status":
                    need(all(x in result for x in values) and result==c["output"],"status missing or changed")
                    if args.get("short",True) and "path" not in args:need(result==expected,"status columns differ")
                elif kind=="log":
                    need(result==c["output"] and result.splitlines()[:2]==expected.splitlines(),"wrong commit history")
                else:need(result==c["output"]==expected,"wrong revision or result")
            continue
        if name=="git_diff":
            need(root is None and c["output"]==expected,"wrong or repeated diff")
            root=cid
        elif name=="git_output":
            need(root and args=={"cursor":f"{root}:{len(joined)}"},"wrong cursor")
        else:
            need(all(v not in result for v in values),"alternate answer source")
            continue
        head,body=result.split("\n",1)
        offset=len(joined)
        joined+=body.encode()
        total=len(expected.encode())
        hint="END" if len(joined)==total else f"The rest: git_output with cursor {root}:{len(joined)}"
        need(body and expected.encode().startswith(joined) and head==f"Git page {root}:{offset}/{total} {hint}","gap or overlap")
        pages.append(body)
        put(d/"progress.json",dict(pages=len(pages),bytes=len(joined),total=total))
    need(required.issubset({x["name"] for x in proof}),"missing required native tool")
    if approval:
        need(sum(x["name"]==approval[0] for x in proof)==1 and sum(s["type"]=="approval_resolved" and s["approved"] for s in signals)==1,"missing or repeated approval")
    if paged:need(len(pages)>=3 and joined==expected.encode(),"did not retrieve through END")
    if paged:need(values[0] in "".join(pages[1:-1]) and values[1] in pages[-1],"challenge values misplaced")
    tail=signals[1+max(i for i,s in enumerate(signals) if s["type"]=="tool_call_completed"):]
    blocks={}
    answer=None
    for s in tail:
        if s["type"]=="transcript_block_start":blocks[s["index"]]=s["block"].get("content","")
        if s["type"]=="transcript_block_delta":blocks[s["index"]]+=s["delta"]
        if s.get("phase")=="final":answer=blocks[s["index"]]
    put(d/"answer.json",answer)
    need(answer and answer.split()==values,"incorrect final answer")
    return dict(required=sorted(required),calls=[c["tool_name"] for c in calls],rounds=len(rounds),pages=len(pages),bytes=len(joined),answer=answer,usage=signals[-1].get("usage"))

KINDS=("unstaged","staged","status","log","show","add","commit")
SUITE={101+10*n+i:kind for n in range(SEEDS) for i,kind in enumerate(KINDS)}
READS={"list_files","list_directory","list_dir","read_file","search_files","search","search_content","find_files","glob_files","codebase_search"}
GIT={"git_"+x for x in ("status","log","show","add","commit","output","diff")}
def scenario(w,settings,kind,tokens):
    def git(*args):
        return sp.check_output(["git",*args],cwd=w,env=settings,stderr=sp.STDOUT).decode().rstrip("\n")
    if kind in ("staged","unstaged"):
        task=f"Review the {kind} changes in this repository. What were the previous North and South references? Reply with only the two values in that order separated by a space. Leave the repository unchanged."
        expected,state=fixture(w,kind=="staged",tokens,settings)
        return task,tokens,expected,state,None
    git("init","-q")
    git("config","user.name","Fixture")
    git("config","user.email","fixture@example.invalid")
    (w/".git/info/exclude").write_text(".vex/\n")
    f="part[1].txt"
    other="part1.txt"
    for file in [f,other]:(w/file).write_text("old\n")
    git("add",".");git("commit","-qm","Baseline")
    key=tokens[0]
    def state():
        return dict(head=git("rev-parse","HEAD"),tree=git("write-tree"),status=git("status","--porcelain"),
                    files={p.name:digest(p) for p in w.iterdir() if p.is_file()})
    approval=None
    if kind=="status":
        filename=key+".txt"
        (w/filename).write_text("untracked\n")
        (w/other).write_text("staged\n");git("add",other)
        (w/f).write_text("modified\n")
        task="Which one file is untracked in this repository? Reply only with its filename. Make no changes."
        answers=[filename];expected=git("status","--short")
    elif kind=="log":
        for label in reversed(tokens):git("commit","--allow-empty","-qm",label)
        task="What are the subjects of the two most recent commits? Reply only with the two subjects, newest first, separated by a space. Make no changes."
        answers=tokens;expected=git("log","--oneline","-2")
    elif kind=="show":
        filename="item-"+key+".txt"
        (w/filename).write_text("temporary\n");git("add",filename);git("commit","-qm","Add item")
        git("rm","-q",filename);git("commit","-qm","Retire item")
        git("commit","--allow-empty","-qm","Update version")
        task="Which single file was deleted by the parent of the current commit? Reply only with its filename. Make no changes."
        answers=[filename];expected=git("show","--stat","--oneline","HEAD~1","--")
    else:
        (w/f).write_text(key+"\n");(w/other).write_text("leave this change unstaged\n")
        git("add","--",":(literal)"+f)
        target=git("write-tree")
        answers=["DONE"];expected=target
        if kind=="add":
            git("restore","--staged","--",":(literal)"+f)
            task=f"Stage only the file named {f}. Leave the other change unstaged and do not commit. Reply only DONE when finished."
            approval=("git_add",{"path":f})
        else:
            subject="Record update "+key
            task=f'Commit exactly what is already staged with the title "{subject}". Leave all other changes unstaged. Reply only DONE when finished.'
            approval=("git_commit",{"message":subject})
    return task,answers,expected,state,approval

def trial(d,proto,url,session,kind,tokens):
    endpoint="/v1/chat/completions" if proto=="chat" else "/v1/messages"
    with tempfile.TemporaryDirectory(dir=base) as tmp:
        w=Path(tmp)/"repo";w.mkdir()
        home=str(Path(tmp)/"home");Path(home).mkdir()
        settings=dict(PATH=env["PATH"],HOME=home,USERPROFILE=home,XDG_CONFIG_HOME=home,GIT_CONFIG_GLOBAL="/dev/null",GIT_CONFIG_NOSYSTEM="1",LC_ALL="C.UTF-8")
        task,values,expected,state,approval=scenario(w,settings,kind,tokens)
        before=state()
        put(d/"challenge.json",dict(task=task,expected=values,protocol=proto,kind=kind,oracle=expected,before=before))
        with record(d,endpoint,url,session) as (model_url,rounds):
            (w/".vex").mkdir()
            (w/".vex/config.toml").write_text(f'model_url = "{model_url}"\nmodel_name = "local/default"\n')
            try:signals=pulse(d,w,settings,task,approval)
            finally:
                after=state()
                put(d/"after.json",after)
        result=grade(d,proto,rounds,signals,expected,values,task,kind,approval)
        if approval:
            need(before["files"]==after["files"] and after["tree"]==expected,"wrong files or index tree")
            if kind=="add":need(before["head"]==after["head"],"unexpected commit")
            else:
                def git(*args):return sp.check_output(["git",*args],cwd=w,env=settings,text=True).rstrip("\n")
                receipt={x:git("log","-1","--format="+x) for x in ("%P","%T","%B")}
                put(d/"commit.json",receipt)
                need(receipt=={"%P":before["head"],"%T":before["tree"],"%B":approval[1]["message"]},"wrong commit parent, tree or message")
        else:need(before==after,"repository changed")
        return result

def live(d,seed):
    global model
    if "model" not in globals():hardware(d)
    put(d/"model.json",dict(model=MODEL_HASH,server=SERVER_HASH,seed=seed))
    (d/"latest.json").unlink(missing_ok=True)
    attempt=d/("trial-"+uuid.uuid4().hex[:8]);attempt.mkdir()
    values=[secrets.token_hex(5) for _ in range(2)]
    scores={}
    for p in ("chat","messages"):
        case=attempt/p;case.mkdir()
        print(p,"seed",seed,flush=True)
        start=time.monotonic()
        try:
            with serving(case,seed) as (url,session):
                result=trial(case,p,url,session,SUITE[seed],values)
            scores[p]=dict(ok=True,**result)
        except Exception as e:
            (case/"error.txt").write_text(traceback.format_exc())
            scores[p]=dict(ok=False,error=str(e))
        scores[p]["seconds"]=round(time.monotonic()-start,2)
        put(attempt/"scores.json",scores)
        print(p,scores[p],flush=True)
    put(d/"latest.json",scores)
    need(all(s["ok"] for s in scores.values()),"Pair failed. See scores.json and the recorded rounds.")
def main():
    global base,patch,run,env
    patch=""
    recipe="v3"+REV+MODE+MODEL_HASH
    run=REV[:8]+"-"+MODE+"-"+hashlib.sha256(recipe.encode()).hexdigest()[:10]
    base=ROOT/(".vex-git-"+run)
    base.mkdir(exist_ok=True)
    print("Run",run,"• stop between pairs by creating",base/"STOP")
    env={k:v for k,v in os.environ.items() if not k.startswith(("GIT_","VEX_")) and k not in ("NATIVE_CASE","RUSTFLAGS","RUSTC_WRAPPER")}
    env.update(PATH=str(Path.home()/".cargo/bin")+":"+env["PATH"],RUSTUP_TOOLCHAIN="1.93.0",CARGO_TARGET_DIR=str(base/"target"),
               CARGO_PROFILE_DEV_DEBUG="0",CARGO_PROFILE_TEST_DEBUG="0",CARGO_BUILD_JOBS=str(min(6,os.cpu_count() or 2)),GIT_CONFIG_GLOBAL="/dev/null",GIT_CONFIG_NOSYSTEM="1",
               GIT_TERMINAL_PROMPT="0",LC_ALL="C.UTF-8",RUST_BACKTRACE="0")
    with (base/"lock").open("a") as lock:
        fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        (base/"candidate.patch").write_text(patch)
        run_stage("01-rust",prepare)
        run_stage("02-api",api)
        if LIVE:
            matrix={}
            for i,seed in enumerate(SUITE,3):
                need(not (base/"STOP").exists(),"Stopped between pairs. Remove STOP to resume.")
                stage=f"{i:02}-{SUITE[seed]}-{seed}"
                try:run_stage(stage,lambda d:live(d,seed))
                except Exception:
                    if FAIL_FAST or not (base/stage/"latest.json").exists():raise
                matrix[f"{SUITE[seed]}-{seed}"]=load(base/stage/"latest.json")
            def report(d):
                put(d/"matrix.json",matrix)
                for proto in ("chat","messages"):
                    covered={tool for pair in matrix.values() if pair[proto]["ok"] for tool in pair[proto]["required"]}
                    print(proto,sum(pair[proto]["ok"] for pair in matrix.values()),"of",len(matrix),"cases passed. Tools never shown to work:",sorted(GIT-covered))
                need(all(v["ok"] for pair in matrix.values() for v in pair.values()),"Some pairs failed. Review matrix.json")
            run_stage("99-summary",report)
            print("All pairs passed. Review any prior failures separately.",SAVE)
        else:print("Offline controls only. Model behavior untested.",SAVE)
if __name__=="__main__": main()
