"""Check the combined binary with only a loopback model fixture."""

import http.server
import json
from pathlib import Path
import subprocess
import tempfile
import threading

binary = Path("target/debug/vex").resolve()
hits = []


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        assert self.path == "/v1/chat/completions" and "Authorization" not in self.headers
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert body["model"] == "fixture"
        hits.append(self.path)
        data = (
            b'data: {"choices":[{"index":0,"delta":{"content":"ok"},"finish_reason":null}]}\n\n'
            b'data: {"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}\n\n'
            b'data: [DONE]\n\n'
        )
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


with http.server.HTTPServer(("127.0.0.1", 0), Handler) as server, tempfile.TemporaryDirectory() as td:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    env = dict(
        HOME=td, USERPROFILE=td, PATH=td, VEX_KEYRING_DISABLED="1",
        VEX_MODEL_NAME="fixture", VEX_MODEL_PROTOCOL="chat-compat",
        VEX_MODEL_URL=f"http://127.0.0.1:{server.server_port}/v1/chat/completions",
    )
    for fmt in ("text", "jsonl"):
        prior = len(hits)
        proc = subprocess.run(
            [binary, "-p", "hello", "-m", fmt, "exec"], env=env, cwd=td,
            stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30,
        )
        print(fmt, "exit", proc.returncode, "model POSTs", len(hits) - prior)
        print(proc.stdout.strip())
        assert proc.returncode == 0 and len(hits) == prior + 1
        if fmt == "jsonl":
            pulse, summary = map(json.loads, proc.stdout.splitlines())
            assert pulse["response"] == "ok" and summary["status"] == "Completed"
        else:
            assert "ok" in proc.stdout
    server.shutdown()
