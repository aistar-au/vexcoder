"""A scripted model server on 127.0.0.1, for the checks that need no model."""
import http.server, json, threading

BYTES = 3.5  # Request bytes for one token of the model, as measured on the six-rename requests: 3.4 to 3.8.


def data(value):
    return "data: " + json.dumps(value) + "\n\n"


def stream(api, number, call, size):
    """One reply: a tool call, or the text DONE when `call` is None. The client trims its history by `size`, the prompt tokens that a server reports."""
    ident = f"local{number}"
    if api == "chat":
        chunk = lambda delta, end=None: data(dict(id="chatcmpl-" + ident, model="local/default", object="chat.completion.chunk",
                                                  choices=[dict(index=0, delta=delta, finish_reason=end)]))
        delta = dict(role="assistant")
        if call:
            delta["tool_calls"] = [dict(index=0, id=ident, type="function", function=dict(name=call[0], arguments=json.dumps(call[1])))]
        else:
            delta["content"] = "DONE"
        usage = data(dict(id="chatcmpl-" + ident, model="local/default", object="chat.completion.chunk", choices=[],
                          usage=dict(prompt_tokens=size, completion_tokens=25, total_tokens=size + 25)))
        return chunk(delta) + chunk({}, "tool_calls" if call else "stop") + usage + "data: [DONE]\n\n"
    emit = lambda kind, **more: f"event: {kind}\n" + data(dict(type=kind, **more))
    block = dict(type="tool_use", id=ident, name=call[0], input={}) if call else dict(type="text", text="")
    delta = dict(type="input_json_delta", partial_json=json.dumps(call[1])) if call else dict(type="text_delta", text="DONE")
    message = dict(id="msg" + ident, type="message", role="assistant", model="local/default", content=[], usage=dict(input_tokens=size, output_tokens=0))
    return (emit("message_start", message=message) + emit("content_block_start", index=0, content_block=block)
            + emit("content_block_delta", index=0, delta=delta) + emit("content_block_stop", index=0)
            + emit("message_delta", delta=dict(stop_reason="tool_use" if call else "end_turn"), usage=dict(output_tokens=25)) + emit("message_stop"))


def serve(api, calls, window, props={}, busy=0, response=stream):
    """`busy` is how many looks at the slot find it still working."""

    class Scripted(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def reply(self, body, kind="application/json"):
            self.send_response(200)
            self.send_header("Content-Type", kind)
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            if self.path == "/props":
                return self.reply(json.dumps(dict(dict(total_slots=1, default_generation_settings=dict(n_ctx=window, params={})), **props)).encode())
            if self.path == "/slots":
                self.server.looks += 1
                return self.reply(json.dumps([dict(id=0, n_ctx=window, is_processing=self.server.looks <= busy, params=dict(seed=self.server.seed))]).encode())
            self.send_error(404)

        def do_POST(self):
            raw = self.rfile.read(int(self.headers["Content-Length"]))
            body = json.loads(raw)
            # As the real server does: Messages drops a value at the top level.
            self.server.seed = (body.get("extra_params") or {} if "messages" in self.path else body).get("seed", 800)
            if self.path == "/completion":
                return self.reply(b'{"tokens_predicted": 1}')
            if not body.get("stream"):
                return self.reply(b"{}")
            self.server.bodies.append(body)
            number, self.server.number = self.server.number, self.server.number + 1
            self.reply(response(api, number, calls[number] if number < len(calls) else None, round(len(raw) / BYTES)).encode(), "text/event-stream")

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Scripted)
    server.number, server.looks, server.seed, server.bodies = 0, 0, None, []
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server
