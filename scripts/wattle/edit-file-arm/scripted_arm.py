"""Prove a correct edit on the actual client, with scripted replies and Rust checks."""
from pathlib import Path
import contextlib
import difflib
import json

def prove(driver, sample, scripted, stage4, pilot, h, out, base, fixtures, profile, entry, client):
    case,api,window=entry['case'],entry['protocol'],entry['context']
    _,before,goal=stage4.workload(case,pilot.PIN)
    file,=[k for k in before if before[k]!=goal[k]]
    old,new=[v[file].decode().splitlines(keepends=True) for v in (before,goal)]
    changes=[v for v in difflib.SequenceMatcher(None,old,new,autojunk=False).get_opcodes() if v[0]!='equal']
    _,a,b,c,d=changes[0]
    assert len(changes)==1
    start=max(0,a-3)
    end=min(len(old),b+3)
    read=('read_file',dict(path=file,offset=start+1,limit=end-start+6))
    change=('edit_file',dict(path=file,old_str=''.join(old[start:end]),new_str=''.join(old[start:a]+new[c:d]+old[b:end])))
    @contextlib.contextmanager
    def endpoint():
        server=scripted.serve(api,[read,change,read,None],window)
        try:
            yield f'http://127.0.0.1:{server.server_port}'
        finally:
            server.shutdown()
            server.server_close()
    sample.run(out,fixtures,base,profile,entry['id'],client,endpoint,lambda:(10,20,0,40))
    folder=out/entry['id']
    get=lambda n:json.loads((folder/n).read_bytes())
    a=get('attempt.json')
    verify=[x['exit'] for x in get('checks.json')]
    before_exits=[x['exit'] for x in get('baseline.json')]
    exact=all((folder/'after'/k).read_bytes()==v for k,v in goal.items())
    assert a['complete'] and exact and verify and all(x==0 for x in verify)
    assert before_exits and all(x!=0 for x in before_exits)
    proof=dict(client=a['build'],scripted=True,all_exact=exact,case=case,api=api,window=window,
               before_failed=True,after_exits=verify,manifest=a['manifest_sha256'])
    h.put(folder/'scripted-proof.json',proof)
    return proof
