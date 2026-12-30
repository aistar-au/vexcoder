"""Compare the two published v1 schemas using the CI validator settings."""

import json
import subprocess

from jsonschema import Draft202012Validator

main = "0b43a89fb604ffddbc7fa9fc10e69b5102245383"
admission = "57bb514eaa8082db57e4f6e7d466f9d84d2aa36a"
signal = {
    "type": "approval_request",
    "capability": "network",
    "scope": "once",
    "tool_name": "repository_preflight",
}
scope = {
    "task": "task-a",
    "host": "github.com",
    "account": "operator",
    "repository": "team/project",
    "operation": "repository_read",
}
frame = dict(
    version=1,
    task_id="task-a",
    pulse=1,
    seq=2,
    frame_id="evt:task-a:1:2",
    source="runtime",
    emitted_at="2026-12-12T00:00:00.000Z",
    request_id="r1",
    signal=signal,
)
bad_date = dict(
    frame,
    task_id="t",
    seq=1,
    frame_id="evt:t:1:1",
    signal={"type": "pulse_start"},
    emitted_at="bad-date",
)
del bad_date["request_id"]
for revision in (main, admission):
    raw = subprocess.check_output(
        ["git", "show", revision + ":schemas/runtime_envelope_v1.json"]
    )
    schema = json.loads(raw)
    validator = Draft202012Validator(schema)
    print(revision, "schema", schema["$id"])
    print("approval without scope extension", validator.is_valid(frame))
    print("approval with scope extension",
          validator.is_valid(dict(frame, signal=dict(signal, repository_scope=scope))))
    print("invalid start timestamp", validator.is_valid(bad_date))
