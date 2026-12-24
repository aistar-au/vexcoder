"""Asks a running props server the same thing with and without the old stop text, on both routes."""
import json,urllib.request as u,sys
B='http://127.0.0.1:8080'; STOP=["\n```\n"]
def post(p,b):
    r=u.Request(B+p,json.dumps(b).encode(),{'Content-Type':'application/json'}); return json.load(u.urlopen(r,timeout=200))
F={"path":{"type":"string"},"content":{"type":"string"}}
SCH={"type":"object","properties":F,"required":["path","content"]}
Q={'text':'Show hello world in Rust in a ```rust code block, then the command to run it in a ``` block without a language, then write the sentence "That is all."',
   'tool':'Use write_file to create NOTES.md. It must hold the title "# Run", a ``` code block with "cargo run", and after the block the line "That is all."'}
for route in('chat','messages'):
  for kind,q in Q.items():
    for stop in(STOP,None):
      b={"messages":[{"role":"user","content":q}],"max_tokens":220,"temperature":0,"seed":1}
      if kind=='tool': b['tools']=[{"type":"function","function":{"name":"write_file","description":"Write a file","parameters":SCH}}] if route=='chat' else [{"name":"write_file","description":"Write a file","input_schema":SCH}]
      if stop: b['stop' if route=='chat' else 'stop_sequences']=stop
      r=post('/v1/chat/completions' if route=='chat' else '/v1/messages',b)
      if route=='chat':
        c=r['choices'][0]; why=c['finish_reason']; m=c['message']; txt=m.get('content') or ''; call=[t['function']['arguments'] for t in m.get('tool_calls') or []]
      else:
        why=f"{r['stop_reason']} / {r.get('stop_sequence')!r}"; txt=''.join(x.get('text','') for x in r['content']); call=[json.dumps(x['input']) for x in r['content'] if x['type']=='tool_use']
      out=call[0] if call else txt
      print(route,kind,'stop' if stop else 'none',"| reason",why,"| fences",out.count('```'),"| last line there",'That is all.' in out,"| calls",len(call),"| end",repr(out[-50:]),flush=True)
