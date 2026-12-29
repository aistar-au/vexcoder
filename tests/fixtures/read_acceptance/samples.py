"""Deterministic raw exchanges for the offline checker tests."""
import difflib
import json
from recordings import read
from corpus import PATHS, RULES, digest, records, read_case, substitute, workload


def put(folder, name, data):
    (folder/name).write_text(json.dumps(data))


def sse(api, call, answer):
    if api == "chat":
        delta = dict(content=answer)
        if call:
            i, name, args = call
            delta = dict(tool_calls=[dict(index=0, id=i, type="function",
                         function=dict(name=name, arguments=json.dumps(args)))])
        stream = [dict(choices=[dict(index=0, delta=delta, finish_reason="tool_calls" if call else "stop")])]
    else:
        stream = [dict(type="message_start", message=dict(id="m", role="assistant", content=[]))]
        if call:
            i, name, args = call
            block = dict(type="tool_use", name=name, id=i, input={})
            delta = dict(type="input_json_delta", partial_json=json.dumps(args))
        else:
            block, delta = dict(type="text", text=""), dict(type="text_delta", text=answer)
        stream.extend([dict(type="content_block_start", index=0, content_block=block),
                       dict(type="content_block_delta", index=0, delta=delta),
                       dict(type="content_block_stop", index=0),
                       dict(type="message_delta", delta=dict(stop_reason="tool_use" if call else "end_turn")),
                       dict(type="message_stop")])
    return "".join("data: " + json.dumps(f) + "\n\n" for f in stream) + ("data: [DONE]\n\n" if api == "chat" else "")


class Trial:
    def __init__(self, folder, api, question):
        self.folder, self.api = folder, api
        self.messages = [dict(role="user", content=question)]
        self.events, self.names = [], []
        self.turns = self.sent = 0
        self.emit("pulse_start")

    def emit(self, kind, **data):
        self.events.append(dict(task_id="t", pulse=1, seq=len(self.events)+1, request_id="r"+str(self.turns),
                                signal=dict(type=kind, **data)))

    def send(self, call=None, answer=""):
        folder = self.folder/f"round-{self.turns:02}"
        folder.mkdir(parents=True)
        put(folder, "request.json", dict(messages=self.messages, stream=True))
        put(folder, "counted.json", dict(input_tokens=21))
        self.sent += (folder/"request.json").stat().st_size
        (folder/"response.sse").write_bytes(sse(self.api, call, answer).encode())
        self.turns += 1

    def tool(self, name, args, out, cancel=False):
        i = str(self.turns)
        self.send((i, name, args))
        fields = dict(tool_name=name, tool_call_id="runtime-"+i)
        self.emit("tool_call_started", arguments=args, **fields)
        if name in ("edit_file", "apply_patch"):
            self.emit("approval_request", tool_name=name, capability="write", scope="once")
            if not cancel:
                self.emit("approval_resolved", capability="write", scope="once", approved=True)
        if cancel:
            self.emit("tool_call_failed", output="cancelled", status="error", **fields)
            return
        self.names.append(name)
        self.emit("tool_call_completed", output=out, status="complete", **fields)
        if self.api == "chat":
            fn = dict(name=name, arguments=json.dumps(args))
            self.messages.extend([dict(role="assistant", tool_calls=[dict(id=i, function=fn)]),
                                  dict(role="tool", tool_call_id=i, content=out)])
        else:
            self.messages.extend([dict(role="assistant", content=[dict(type="tool_use", id=i, name=name, input=args)]),
                                  dict(role="user", content=[dict(type="tool_result", tool_use_id=i, content=out)])])

    def page(self, path, data):
        self.tool("read_file", dict(path=path), f"{len(data)} bytes from {path}\n"+data.decode())

    def change(self, path, src, dst, patch=False, cancel=False):
        self.page(path, src)
        a, b = (t.decode().splitlines(True) for t in (src, dst))
        if patch:
            diff = "".join(difflib.unified_diff(a, b, "a/"+path, "b/"+path))
            self.tool("apply_patch", dict(path=path, patch=diff), "changed")
        else:
            match = difflib.SequenceMatcher(None, a, b, autojunk=False)
            ops = [op for op in match.get_opcodes() if op[0] != "equal"]
            old = "".join(a[ops[0][1]:ops[-1][2]])
            new = "".join(b[ops[0][3]:ops[-1][4]])
            self.tool("edit_file", dict(path=path, old_str=old, new_str=new), "changed", cancel)
        if not cancel:
            self.page(path, dst)

    def close(self, answer):
        if answer:
            self.send(answer=answer)
        self.emit("pulse_end", status="completed" if answer else "cancelled")
        (self.folder/"pulse.jsonl").write_text("".join(json.dumps(e)+"\n" for e in self.events))


def sample(folder, row):
    kind, api = row["kind"], row["protocol"]
    path, src, dst = read_case(kind)
    trial = Trial(folder, api, kind)
    answer = dict(middle="KX-4711-Q", compare="10 20 470 10", cancel="").get(kind, "DONE")
    if kind in ("middle", "compare"):
        trial.page(path, src)
        if kind == "compare":
            trial.page("new.json", records(11))
            (folder/"new.json").write_bytes(records(11))
            trial.tool("compare_records", dict(left=path, right="new.json", key="id"), answer)
    elif kind == "cancel":
        trial.change(path, src, read_case("tabs")[2], cancel=True)
    else:
        trial.change(path, src, dst, kind in ("guided", "hunks", "patch", "supplied"))
    trial.close(answer)
    row.update(turns=trial.turns, request_bytes=trial.sent, calls=len(trial.names))
    row["requests"]["attempts"] = trial.turns
    (folder/"actual").write_bytes(dst)
    before = dict(head=row.pop("head"), index="b", mode=33188, status=[], sha256=digest(src))
    put(folder, "task.json", dict(before=before, path=path, words=kind))
    put(folder, "result.json", dict(row, calls=trial.names, grades=dict(exact=True), answer=answer,
        after=dict(before, status=[] if src == dst else [" M "+path], sha256=digest(dst))))


def repair(root, row):
    case = row["case"].split("-")[0]
    question, initial, expected = workload(case)
    folder = root/row["case"]/row["protocol"]/row["revision"]
    trial = Trial(folder, row["protocol"], question)
    for label, files in (("before", initial), ("after", expected)):
        for path, data in files.items():
            file = folder/label/path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(data)
    state = dict(head=row["project"], index="index", unrelated_digest="other", modes="modes")
    put(folder, "state.json", dict(before=state, after=state))
    if case == "long":
        tests = ["scan","pages","patch"]
        for rule in RULES:
            path = PATHS[rule[0]]
            new = substitute(initial[path], rule)
            trial.change(path, initial[path], new)
            initial[path] = new
    else:
        tests = [question.split()[3]]
        path = next(k for k in expected if initial[k] != expected[k])
        trial.change(path, initial[path], expected[path], case in ("boundary","carriage"))
    trial.close("DONE")
    put(folder, "checks.json", [dict(test=t, count=1, exit=0) for t in tests])
    row["turns"] = trial.turns
    return folder


def seal(folder):
    """Freeze the exact fixture bytes independently of the scorecard."""
    manifest = read(folder/"recording.json")
    manifest["files"] = {p.relative_to(folder).as_posix(): digest(p.read_bytes())
                         for p in folder.rglob("*") if p.is_file()
                         and p not in (folder/"attempt.json", folder/"recording.json")}
    put(folder, "recording.json", manifest)
    run = read(folder/"attempt.json")
    run["manifest_sha256"] = digest((folder/"recording.json").read_bytes())
    put(folder, "attempt.json", run)


def record(folder, receipt, number):
    start = 1_800_000_000_000_000_000 + number*10_000_000_000
    key = f"recording-{number}"
    put(folder, "attempt.json", receipt)
    put(folder, "recording.json", dict(id=key, started_ns=start, assignment=receipt["assignment"]["id"],
                                      profile=receipt["profile"], build=receipt["build"], slot=1))
    for i in range(receipt["costs"]["turns"]):
        put(folder/f"round-{i:02}", "exchange.json",
            dict(id=f"{key}-{i}", recording=key, started_ns=start+i+1, ordinal=i))
    put(folder, "verdict.json", dict(recording=key, assignment=receipt["assignment"]["id"],
                                     status="verified"))
    seal(folder)
