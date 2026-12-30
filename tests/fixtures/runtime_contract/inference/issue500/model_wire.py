"""Protocol fixtures from the issue 500 benchmark at 75fba951."""
import json
def sse(o): return b'data: '+(o if isinstance(o,str) else json.dumps(o,ensure_ascii=False)).encode()+b'\n\n'
def ch(delta,fin=None): return sse({"id":"m","object":"chat.completion.chunk","created":1,"model":"m","choices":[{"index":0,"delta":delta,"finish_reason":fin}]})
def tc(i,id,args,name='run_command'): return ch({"tool_calls":[{"index":i,"id":id,"type":"function","function":{"name":name,"arguments":args}}]})
DONE=sse('[DONE]')
def ev(o): return b'event: '+o['type'].encode()+b'\n'+sse(o)
MS=ev({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","content":[],"model":"m","stop_reason":None,"stop_sequence":None,"usage":{"input_tokens":0,"output_tokens":0}}})
def mtool(i,id,args,name='run_command'): return ev({"type":"content_block_start","index":i,"content_block":{"type":"tool_use","id":id,"name":name,"input":{}}})+ev({"type":"content_block_delta","index":i,"delta":{"type":"input_json_delta","partial_json":args}})+ev({"type":"content_block_stop","index":i})
def mtext(i,t,think=False):
    b={"type":"thinking","thinking":"","signature":""} if think else {"type":"text","text":""}
    d={"type":"thinking_delta","thinking":t} if think else {"type":"text_delta","text":t}
    return ev({"type":"content_block_start","index":i,"content_block":b})+ev({"type":"content_block_delta","index":i,"delta":d})+ev({"type":"content_block_stop","index":i})
def mend(r='tool_use'): return ev({"type":"message_delta","delta":{"stop_reason":r,"stop_sequence":None},"usage":{"output_tokens":9}})+ev({"type":"message_stop"})
