"""Measure ten sequential reads and the final answer in one Chat session."""
import argparse
import contextlib
import json
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace

import harness as h
from harness import need, sha
import pilot
import run
import scripted

WINDOW, OUTPUT = 8192, 1024
FILES = [f"f{i}.rs" for i in range(10)]
TASK = ("Read " + ", ".join(FILES) + " in this order. Use read_file once per file, "
        "offset 1 and limit 400. Make one call per reply. Then give a short summary.")
SETTINGS = dict(VEX_CONTEXT_TOKENS=str(WINDOW), VEX_MAX_TOKENS=str(OUTPUT),
                VEX_READ_FILE_MAX_LINES="400", VEX_TOOLS="targeted", VEX_READ_WORKERS="1",
                VEX_MAX_TOOL_ROUNDS="16")


def counts(stream):
    """Use the server's explicit counts. An absent count is different from zero."""
    found = {}
    for line in stream.splitlines():
        if not line.startswith("data:") or line[5:].strip() == "[DONE]":
            continue
        frame = json.loads(line[5:])
        for key, fields in (("usage", {"prompt": "prompt_tokens"}),
                            ("timings", {"reused": "cache_n", "processed": "prompt_n"})):
            values = frame.get(key)
            if values is None:
                continue
            for name, field in fields.items():
                value = values.get(field)
                need(type(value) is int and value >= 0, "missing or invalid " + field)
                if field == "prompt_n":
                    # The server reports progress until the final prompt count.
                    found[name] = value
                else:
                    need(found.setdefault(name, value) == value, "conflicting " + field)
            if key == "usage":
                cached = (values.get("prompt_tokens_details") or {}).get("cached_tokens")
                if cached is not None:
                    need(type(cached) is int and found.setdefault("cached", cached) == cached, "cached_tokens")
    need({"prompt", "reused", "processed"} <= found.keys(), "missing usage or timings")
    need(found.pop("cached", found["reused"]) == found["reused"], "cache counts differ")
    need(0 < found["prompt"] == found["reused"] + found["processed"], "prompt count differs")
    need(found["prompt"] + OUTPUT <= WINDOW, "request outside the window")
    return found


def synthetic(api, number, call, size):
    # Distinct known values on the wire exercise the reader without a model.
    prompt, reused = 2000 + 200 * number, 11 * number
    stream = scripted.stream(api, number, call, prompt)
    timing = scripted.data(dict(timings=dict(cache_n=reused, prompt_n=prompt - reused)))
    return stream.replace("data: [DONE]", timing + "data: [DONE]")


@contextlib.contextmanager
def endpoint(live):
    if live:
        yield run.local(live)
        return
    calls = [("read_file", dict(path=path, offset=1, limit=400)) for path in FILES]
    server = scripted.serve("chat", calls, WINDOW, response=synthetic)
    try:
        yield f"http://127.0.0.1:{server.server_port}"
    finally:
        server.shutdown()
        server.server_close()


def lines(i):
    # A complete file and its page header must fit in one tool result.
    return "".join(f"{i}{n:03}\n" for n in range(400))


def fixture(room):
    root, home = room / "files", room / "home"
    root.mkdir()
    home.mkdir()
    for i, path in enumerate(FILES):
        (root / path).write_text(lines(i))
    env = dict(PATH=os.environ["PATH"], HOME=str(home), XDG_CONFIG_HOME=str(home),
               GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_NOSYSTEM="1", NO_PROXY="127.0.0.1")
    return SimpleNamespace(root=root, words=TASK, env=env,
                           digest=lambda: {name: sha((root / name).read_bytes()) for name in FILES})


def inspect(out):
    rounds = sorted(out.glob("round-*"))
    need(len(rounds) == 11, "expected ten reads and one final request")
    signals = [json.loads(line)["signal"] for line in (out / "pulse.jsonl").read_text().splitlines()]
    starts = [x for x in signals if x["type"] == "tool_call_started"]
    ends = [x for x in signals if x["type"] in ("tool_call_completed", "tool_call_failed")]
    need(len(starts) == len(ends) == len(FILES), "expected ten calls and ten results")
    need(signals[-1]["type"] == "pulse_end" and signals[-1]["status"] == "completed",
         "session did not complete")
    rows = []
    for i, folder in enumerate(rounds):
        need(folder.name == f"round-{i:02}", "request order")
        body = json.loads((folder / "request.json").read_bytes())
        need(body["max_tokens"] == OUTPUT, "output reserve")
        raw = (folder / "response.sse").read_bytes()
        need(raw.rstrip().endswith(b"data: [DONE]"), "incomplete response")
        need(pilot.calls_in(raw) == (["read_file"] if i < 10 else []), "wrong tool sequence")
        row = dict(request=i + 1, **counts(raw.decode()))
        if i:
            call, result = starts[i-1], ends[i-1]
            args, path = call["arguments"], FILES[i-1]
            need(call["tool_name"] == "read_file" and args["path"] == path, "file order")
            need(args.get("offset", 1) == 1 and args.get("limit", 400) == 400, "read range")
            need(result["type"] == "tool_call_completed" and result["tool_call_id"] == call["tool_call_id"],
                 "failed or unmatched read")
            latest = [m for m in body["messages"] if m["role"] == "tool"][-1]
            expected = lines(i - 1)
            need(expected in result["output"] and expected in latest["content"], "incomplete read " + path)
            row.update(previous_file=path, visible_lines=len(expected.splitlines()))
        rows.append(row)
    return rows


def evidence(out):
    return {str(p.relative_to(out)): sha(p.read_bytes()) for p in sorted(out.rglob("*"))
            if p.is_file() and p.name not in ("manifest.json", "manifest.sha256")}


def readback(out):
    raw = (out / "manifest.json").read_bytes()
    need(sha(raw) == (out / "manifest.sha256").read_text().split()[0], "manifest digest")
    result = json.loads(raw)
    need(result["files"] == evidence(out), "recording changed")
    need(result["requests"] == inspect(out), "request counts changed")
    return result


def exercise(client, out, live=None):
    need(client.is_file(), "supply a built client")
    out.mkdir(parents=True)
    with tempfile.TemporaryDirectory() as room, endpoint(live) as model:
        project = fixture(Path(room))
        before = project.digest()
        props = run.http(model, "props")
        need(props["total_slots"] == 1 and props["default_generation_settings"]["n_ctx"] == WINDOW,
             "expected one 8192-token slot")
        h.put(out / "props.json", props)
        with h.relay(out, "chat", model, 901, project) as (url, _):
            _, approvals = h.pulse(project, out, url, client.resolve(), SETTINGS, lambda pid: None,
                                   lambda tool, args: False, client_ends=True)
        need(not approvals and project.digest() == before, "expected a read-only session")
    need(not (out / "relay-error.txt").exists(), "relay failure")
    result = dict(source="live" if live else "scripted", client=sha(client.read_bytes()), context=WINDOW,
                  output=OUTPUT, paths=FILES, fixture=before, requests=inspect(out), files=evidence(out))
    h.put(out / "manifest.json", result)
    (out / "manifest.sha256").write_text(sha((out / "manifest.json").read_bytes()) + "  manifest.json\n")
    return readback(out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--client", type=Path, required=True)
    parser.add_argument("--live", metavar="URL", help="use an authorised loopback server instead of scripted replies")
    args = parser.parse_args()
    os.umask(0o077)
    os.environ["NO_PROXY"] = "127.0.0.1"
    report = exercise(args.client, args.out, args.live)
    print(report["source"], "request prompt reused processed")
    for row in report["requests"]:
        print(*(row[name] for name in ("request", "prompt", "reused", "processed")))
