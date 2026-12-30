"""Check the combined binary with only a loopback model fixture."""

import http.server
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import threading

binary = Path("target/debug/vex").resolve()
hits = []
policy = """[task]
intent='edit'
skill='rename'
instruction='Rename a to b in a.rs.'
[[task.bindings]]
file='a.rs'
identifier='a'
replacement='b'
scope={function='f'}"""
before = "fn f(){let a=0;use_it(a);}\n"
after = "fn f(){let b=0;use_it(b);}\n"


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
        if edit:
            args = json.dumps({"path": "a.rs", "content": after})
            call = {"index": 0, "id": "change", "type": "function",
                    "function": {"name": "apply_patch", "arguments": args}}
            data = b""
            for delta, end in [({"tool_calls": [call]}, None), ({}, "tool_calls")]:
                item = {"index": 0, "delta": delta, "finish_reason": end}
                data += b"data: " + json.dumps({"choices": [item]}).encode() + b"\n\n"
            data += b"data: [DONE]\n\n"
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
    root = Path(td)
    skills = root / ".agents/skills"
    skills.mkdir(parents=True)
    (skills / "registry.toml").write_text("""[[skills]]
name='rename'
version='1'
source='workspace'
path='rename'
checks=[{kind='absent_identifier'},{kind='rename_only'}]
""")
    (root / ".vex").mkdir()
    (root / ".vex/validate.toml").write_text(
        "[[commands]]\nlabel='check'\nprogram=" + json.dumps(sys.executable)
        + "\nargs=['-c','import pathlib; assert pathlib.Path(\"a.rs\").read_text() == "
        + repr(after).replace("'", '"') + "']\n"
    )
    for fmt in ("text", "jsonl"):
        for edit in (False, True):
            prior = len(hits)
            (root / "a.rs").write_text(before)
            instruction = policy if edit else "hello"
            proc = subprocess.run(
                [binary, "-f", "-p", instruction, "-m", fmt, "exec"], env=env, cwd=td,
                stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30,
            )
            print(fmt, "edit", edit, "exit", proc.returncode, "fixture requests", len(hits) - prior)
            assert (root / "a.rs").read_text() == (after if edit else before), proc
            assert proc.returncode == (0 if edit else 1), proc
            assert len(hits) == prior + (1 if edit else 3), proc
            text = proc.stdout
            if fmt == "jsonl":
                pulse, summary = map(json.loads, text.splitlines())
                assert summary["status"] == ("Completed" if edit else "Failed")
                text = pulse["response"]
            if edit:
                assert "Validation passed" in text, text
            else:
                assert "ok" in text and "task is incomplete" in text, text
    server.shutdown()
