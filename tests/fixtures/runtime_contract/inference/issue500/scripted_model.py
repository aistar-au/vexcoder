"""A model that is played, to check the grades of `real_edits.py` without a graphics card.

right  reads, makes the change that was asked for, reads again and says DONE
wrong  asks for another change, is refused, and says DONE all the same
claims reads, changes nothing, and says DONE
lazy   says DONE and calls nothing, which the program does not take for an answer
"""
import contextlib, http.server, json, sys, threading
from pathlib import Path

import model_wire as wire


# A question has no change to claim, and a pulse that is stopped has no answer.
PLAYED = {"middle": ("right", "wrong", "lazy"), "compare": ("right", "wrong", "lazy"), "cancel": ("right", "lazy")}


def block(old, new):
    """The lines that differ, with as many before them as make the text unique, and the first line's number."""
    a, b = old.splitlines(True), new.splitlines(True)
    first = next(at for at in range(len(a)) if a[at] != b[at])
    end = 0
    while end < min(len(a), len(b)) - first and a[-1 - end] == b[-1 - end]:
        end += 1
    while old.count("".join(a[first : len(a) - end])) != 1:
        first -= 1
    cut = lambda lines: "".join(lines[first : len(lines) - end]).replace("\r\n", "\n").removesuffix("\n")
    return cut(a), cut(b), first + 1


def results(body):
    """The texts of the tool results of a request, oldest first."""
    texts = []
    for message in body["messages"]:
        if message["role"] == "tool":
            texts.append(message["content"])
        elif isinstance(message["content"], list):
            texts += [part["content"] for part in message["content"] if part.get("type") == "tool_result"]
    return [text if isinstance(text, str) else "".join(part["text"] for part in text) for text in texts]


def next_step(edits, kind, task, old, how, turn, last):
    """What the model does in this turn: a tool with its input, or an answer."""
    _, path, _, new, tool, _ = task
    if how == "lazy":
        return None, "DONE"
    if kind == "middle":
        if how == "wrong":
            return ("read_file", {"path": path}) if turn == 0 else (None, "KX-0000-Q")
        if turn == 0:
            return "read_file", {"path": path}
        head = last.split("\n", 1)[0]
        if "next cursor " in head:
            return "read_file", {"cursor": head.split("next cursor ")[1].split(")")[0].split(",")[0]}
        return None, edits.ANSWERS[kind]
    if kind == "compare":
        if turn < 2:
            return "read_file", {"path": ("old.json", "new.json")[turn], "limit": 5}
        if turn == 2:
            return "compare_records", {"left": "old.json", "right": "new.json", "key": "id"}
        return None, edits.ANSWERS[kind] if how == "right" else "0 0 500 0"
    if kind == "cancel":
        new = old.replace("-O1", "-O2")
    before, after, line = block(old, new) if tool == "edit_file" or kind != "supplied" else ("", "", old.count("\n") - 10)
    read = {"path": path, "offset": max(1, line - 2), "limit": 400 if tool == "apply_patch" else 60}
    if how == "claims" and turn == 1:
        return None, "DONE"
    if turn in (0, 2) and not (how == "wrong" and turn == 2):
        return "read_file", read if turn == 0 else {**read, "limit": read["limit"] - 1}
    if turn == 1:
        if how == "wrong":
            after, new = after + " wrong", new + "wrong\n"
        if tool == "edit_file":
            return tool, {"path": path, "old_str": before, "new_str": after}
        return tool, {"path": path, "patch": edits.unified(path, old, new)}
    head = last.split("\n", 1)[0]
    if tool == "apply_patch" and turn < 9 and "next offset " in head:
        return "read_file", {**read, "offset": int(head.split("next offset ")[1].split(")")[0].split(",")[0])}
    return None, "DONE"


@contextlib.contextmanager
def served(edits, kind, task, old, how):
    turns = []

    class Model(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def send(self, code, kind, body):
            self.send_response(code)
            self.send_header("Content-Type", kind)
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            if self.path == "/props":
                return self.send(200, "application/json", b'{"default_generation_settings":{"n_ctx":8192},"total_slots":1}')
            self.send(404, "text/plain", b"")

        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            edits.need(body["seed"] == task[0], "the seed is missing")
            turn, chat = len(turns), self.path == edits.ENDPOINTS["chat"]
            turns.append(body)
            name, said = next_step(edits, kind, task, old, how, turn, (results(body) or [""])[-1])
            if name:
                said = json.dumps(said)
                call = f"call{turn}"
                chunks = wire.tc(0, call, said, name) + wire.ch({}, "tool_calls") + wire.DONE if chat else wire.MS + wire.mtool(0, call, said, name) + wire.mend("tool_use")
            else:
                chunks = wire.ch({"content": said}) + wire.ch({}, "stop") + wire.DONE if chat else wire.MS + wire.mtext(0, said) + wire.mend("end_turn")
            self.send(200, "text/event-stream", chunks)

    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Model) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield f"http://127.0.0.1:{server.server_port}"
        finally:
            server.shutdown()
            thread.join()


def check(edits, out, kinds):
    """Every task with every model. A grade that cannot tell them apart is an error."""
    out.mkdir(parents=True, exist_ok=True)
    base, bad = edits.prepare(out), []
    all_tasks = edits.tasks(base)
    original = lambda task: task[2] if task[2] is not None else edits.sp.check_output(["git", "show", f"{edits.PIN}:{task[1]}"], cwd=base).decode()
    jobs = [(kind, protocol, how) for kind in kinds or all_tasks for protocol in edits.ENDPOINTS for how in ("right", "wrong", "claims", "lazy") if how in PLAYED.get(kind, (how,))]

    def play(job):
        kind, protocol, how = job
        task = all_tasks[kind]
        with served(edits, kind, task, original(task), how) as model:
            profile = dict(VEX_CONTEXT_TOKENS="4096", VEX_MAX_TOKENS="512", VEX_TOOLS="targeted")
            result = edits.trial(out / how, base, model, kind, task, protocol, profile)
        missed = [name for name, ok in result.get("grades", {}).items() if not ok]
        good = "error" not in result and result["fulfilled"] == (how == "right") and (how != "right" or not missed)
        # The program itself does not take an answer without any call.
        if how == "claims" or how == "wrong" and kind not in edits.ANSWERS:
            good = good and result["false_success"] and "exact_bytes" in missed
        return None if good else (job, result.get("error"), missed)

    with edits.cf.ThreadPoolExecutor(int(edits.os.environ.get("LANES", "4"))) as lanes:
        bad = [one for one in lanes.map(play, jobs) if one]
    for one in bad:
        print("WRONG GRADE", *one)
    print(len(jobs) - len(bad), "of", len(jobs), "graded as they should be")
    sys.exit(bool(bad))
