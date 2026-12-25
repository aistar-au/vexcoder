"""A long file is read in parts. Clients of the local API and the model get the same range and next offset.

VEX=target/debug/vex python3 read_parts.py
"""
import json,os,re,shutil,sys,tempfile
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import cases as c, cut_call as x
ROWS=120; RANGE=r'\(long\.txt: lines (\d+)-(\d+) of (\d+), \d+ bytes from \d+, version \w+(?:, next offset (\d+)|, end of the file)\)'
script,make=x.call,tempfile.mkdtemp
def call(pr,k,args,reason,name='write_file'):
    """The model reads on at the next offset, 50 lines at a time."""
    return script(pr,k,json.dumps({"path":"long.txt","offset":1+50*k}),reason,'read_file')
def workspace(*a,**k):
    d=make(*a,**k); open(d+'/long.txt','w').write('\n'.join(f'row {n}' for n in range(1,ROWS+1))); return d
def main():
    os.makedirs(c.ROOT,exist_ok=True); x.call,tempfile.mkdtemp=call,workspace; failed=0
    want=[('1','50','120','51'),('51','100','120','101'),('101','120','120','')]
    for pr in('chat','messages'):
        log,events=x.pulse(pr,16384,['show']*3,True); sig=[e.get('signal',e) for e in events]; bad=[]
        for kind in('transcript_block_start','tool_call_completed'):
            got=[re.search(RANGE,json.dumps(s)) for s in sig if s.get('type')==kind]; got=[tuple(v or '' for v in m.groups()) for m in got if m]
            if got!=want: bad.append(f'{kind}: {got}')
        model=json.dumps(log[-1][0]['messages']); got=[tuple(v or '' for v in m) for m in re.findall(RANGE,model)]
        if got!=want: bad.append(f'model: {got}')
        if 'changed since the last read' in model: bad.append('the file did not change')
        if any(f'row {n}' not in model for n in range(1,ROWS+1)): bad.append('a line is missing')
        failed+=bool(bad); print('FAIL' if bad else 'ok  ',pr,'; '.join(bad))
    print(f'{2-failed} of 2 cases pass'); return failed
if __name__=='__main__':
    try: bad=main()
    finally: shutil.rmtree(c.ROOT,ignore_errors=True)
    sys.exit(bool(bad))
