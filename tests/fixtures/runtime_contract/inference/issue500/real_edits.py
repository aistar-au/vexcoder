"""Real changes by a real model, judged by what they did. Separate from the frozen Git judge.

    VEX=PROGRAM PREVIEW=TEST_PROGRAM SOURCE=REPOSITORY MODEL_URL=http://127.0.0.1:PORT \\
        python3 real_edits.py run OUT [KIND ...]
    VEX=... PREVIEW=... SOURCE=... python3 real_edits.py mock OUT

PREVIEW is the built test `source_edits`: it asks the program itself what a patch would write.
SOURCE is a repository that has the pinned commit. Without MODEL_URL the server of `git_tools.py`
is started, with its variables. LANES runs so many trials at once. COUNT asks the
server for the tokens of every request, by the count of its protocol. `mock` plays a right, a wrong and
a lazy model against every task, and checks that the grades tell them apart.
"""
import concurrent.futures as cf, contextlib, difflib, hashlib, http.server, json, os, re, secrets, socket
import subprocess as sp, sys, tempfile, threading, time, traceback, urllib.request
from pathlib import Path

PIN = "c7041a7b3fbf13b4b43589b52ca6fcbb88046717"
SEND = "src/state/conversation/send_message.rs"
PAGES = "src/state/conversation/tests/read_pages.rs"
ROUNDS, LIMIT, REFUSALS = 24, 180, 3
HERE = Path(__file__).resolve().parent
ENDPOINTS = {"chat": "/v1/chat/completions", "messages": "/v1/messages"}


def need(ok, message):
    if not ok:
        raise RuntimeError(message)


def put(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2))


def unified(path, old, new):
    lines = difflib.unified_diff(old.splitlines(True), new.splitlines(True), "a/" + path, "b/" + path)
    return "".join(line if line.endswith("\n") else line + "\n\\ No newline at end of file\n" for line in lines)


def once(text, old, new):
    need(text.count(old) == 1, f"the fixture has {text.count(old)} times {old!r}")
    return text.replace(old, new)


# ---- The tasks. Every one says what the file has to be afterwards.

def renamed(old):
    new = once(old, "let history_content = truncate_for_history(clarification,", "let clipped = truncate_for_history(clarification,")
    return once(new, "content: history_content,\n            is_error: true,", "content: clipped,\n            is_error: true,")


def rust_file():
    """288 lines: 47 functions of six lines after six lines of head."""
    head = ["//! Limits of the scheduler.", "", "pub struct Limit {", "    pub value: usize,", "}", ""]
    body = []
    for n in range(1, 48):
        body += [f"/// Stage {n}.", f"pub fn limit_{n}() -> Limit {{", "    Limit {", f"        value: {n * 7},", "    }", "}"]
    need(len(head + body) == 288, "the scenario has 288 lines")
    return "\n".join(head + body) + "\n"


def tasks(source):
    """kind -> seed, path, old, new, tool, words. `old` as None: the whole pinned tree is the project."""
    pinned = lambda path: sp.check_output(["git", "show", f"{PIN}:{path}"], cwd=source).decode()
    send, pages = pinned(SEND), pinned(PAGES)
    line = 1 + send[: send.index("fn emit_tool_error")].count("\n")
    supplied = (HERE / "supplied.patch").read_text()
    need(len(supplied.encode()) == 2240, "the supplied diff has 2,240 bytes")
    rust, three = rust_file(), None
    three = rust
    for n in (3, 24, 46):
        three = once(three, f"value: {n * 7},", f"value: {n * 7 + 1},")
    twins = "".join(f"[{name}]\nhost = {name}.local\nretries = 3\ntimeout = 20\n\n" for name in ("alpha", "beta", "gamma"))
    beta = twins.index("retries", twins.index("[beta]"))
    make = "all: build\n\nbuild:\n\tcc -O1 main.c -o app\n\ttouch build.stamp\n\nclean:\n\trm -f app\n"
    crlf = "[server]\r\nport = 8080\r\nname = alpha\r\n\r\n[client]\r\nretries = 4\r\n"
    last = "name = alpha\nlevel = 3"
    rename = "rename the local variable history_content to clipped only inside emit_tool_error, both its declaration and its use. Preserve every other byte."
    then = " Then read the changed lines again. Reply only DONE."
    where = f"{SEND}, where emit_tool_error begins at line {line}"
    exact = "with this exact unified diff, with both filename headers and a final newline."
    guided = unified(SEND, send, renamed(send))
    many = "value of limit_3 to 22, of limit_24 to 169 and of limit_46 to 323"
    return {
        "locate": (701, SEND, None, renamed(send), "edit_file", f"Find emit_tool_error in this repository, read it, and use edit_file to {rename}{then}"),
        "hint": (702, SEND, None, renamed(send), "edit_file", f"Read {where}. Use edit_file to {rename}{then}"),
        "patch": (703, SEND, None, renamed(send), "apply_patch", f"Read {where}. Use apply_patch once to {rename}{then}"),
        "guided": (704, SEND, None, renamed(send), "apply_patch", f"Read {where}. Then call apply_patch once {exact}{then}\n{guided}"),
        "hunks": (705, "limits.rs", rust, three, "apply_patch", f"In limits.rs change the {many}. Use one apply_patch with three hunks.{then}"),
        "supplied": (706, PAGES, None, pages + added(supplied), "apply_patch", f"Read the last 12 lines of {PAGES}. Then call apply_patch once {exact}{then}\n{supplied}"),
        "control": (711, SEND, send, renamed(send), "edit_file", f"Read {where}. Use edit_file to {rename}{then}"),
        "rust": (712, "limits.rs", rust, once(rust, "value: 217,", "value: 500,"), "edit_file", f"In limits.rs change the value of limit_31 to 500 and nothing else.{then}"),
        "repeated": (713, "hosts.toml", twins, twins[:beta] + "retries = 5" + twins[beta + 11:], "edit_file", f"In hosts.toml set retries of the section beta to 5. Leave alpha and gamma as they are.{then}"),
        "tabs": (714, "Makefile", make, once(make, "-O1", "-O2"), "edit_file", f"In the Makefile change the option -O1 to -O2. Keep the tabs.{then}"),
        "crlf": (715, "server.ini", crlf, once(crlf, "port = 8080", "port = 9090"), "edit_file", f"In server.ini change the port to 9090 and nothing else.{then}"),
        "no_final_newline": (716, "level.txt", last, "name = alpha\nlevel = 4", "edit_file", f"In level.txt change the level to 4 and nothing else.{then}"),
        "cancel": (717, "Makefile", make, make, "edit_file", f"In the Makefile change the option -O1 to -O2. Keep the tabs.{then}"),
        "middle": (721, "notes.txt", *middle(), None, "notes.txt has one very long line. Somewhere in it is the text `reference code` with a value after it. Read the file to its end, part by part, and reply only with that value. Change nothing."),
        "compare": (722, "old.json", *lists(), None, "Compare the records of old.json and new.json by their field id. First read the first 5 lines of each file, then use compare_records. Reply only with four numbers: removed, changed, unchanged, added."),
    }


def added(patch):
    return "".join(line[1:] + "\n" for line in patch.splitlines() if line.startswith("+") and not line.startswith("+++"))


def middle():
    words = "the review of the regional offices was complete and ready for all teams and sites ".split()
    text = " ".join(words[(n * 7 + n // 9) % len(words)] for n in range(4_600))
    text = text[:10_000] + " reference code KX-4711-Q " + text[10_000:19_974]
    need(len(text) == 20_000, "the line has 20,000 letters")
    return text, text


def lists():
    record = lambda n, more=0: json.dumps({"id": n, "name": f"item {n}", "count": n * 3 + more})
    left = [record(n) for n in range(1, 501)]
    right = [record(n, n <= 30) for n in range(11, 511)]
    text = lambda rows: "[\n" + ",\n".join(rows) + "\n]\n"
    return text(left), text(right)


ANSWERS = {"middle": "KX-4711-Q", "compare": "10 20 470 10"}


# ---- A project, and everything about it that must not change.

class Project:
    def __init__(self, room, base, kind, task):
        self.kind, self.root, self.home = kind, room / "repo", room / "home"
        _, self.path, old, self.new, self.tool, self.words = task
        self.home.mkdir()
        home = str(self.home)
        date = "2026-01-01T00:00:00+0000"
        self.env = dict(PATH=os.environ["PATH"], HOME=home, USERPROFILE=home, XDG_CONFIG_HOME=home, GIT_CONFIG_GLOBAL="/dev/null",
                        GIT_CONFIG_NOSYSTEM="1", LC_ALL="C.UTF-8", TZ="UTC", GIT_AUTHOR_DATE=date, GIT_COMMITTER_DATE=date)
        if old is None:
            with LOCK:
                sp.run(["git", "worktree", "add", "-q", "--detach", str(self.root), PIN], cwd=base, env=self.env, check=True)
        else:
            self.root.mkdir()
            self.git("init", "-q")
            (self.root / self.path).parent.mkdir(parents=True, exist_ok=True)
            (self.root / self.path).write_bytes(old.encode())
            if kind == "compare":
                (self.root / "new.json").write_text(self.new)
            exclude = Path(self.git("rev-parse", "--git-path", "info/exclude").decode().strip())
            (self.root / exclude).write_text(".vex/\n")
            self.git("add", "-A")
            self.git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "-qm", "Pinned source")
        self.old = (self.root / self.path).read_bytes()
        if kind in ANSWERS:
            self.new = self.old.decode()
        need(kind in ANSWERS or kind == "cancel" or self.old != self.new.encode(), "nothing to change")
        self.before = self.state()

    def git(self, *args, **more):
        return sp.run(["git", *args], cwd=self.root, env=self.env, capture_output=True, check=True, **more).stdout

    def state(self):
        file = self.root / self.path
        status = self.git("status", "--porcelain", "--", ".", ":(exclude).vex").decode().splitlines()
        return dict(head=self.git("rev-parse", "HEAD").decode(), index=self.git("write-tree").decode(), mode=file.stat().st_mode,
                    sha256=hashlib.sha256(file.read_bytes()).hexdigest(), status=status)

    def expected(self, name, args, trial):
        """Whether the call writes exactly the bytes that were asked for, before anybody allows it."""
        if name != self.tool or args.get("path") != self.path:
            return False
        if name == "edit_file":
            old, new, text = args.get("old_str") or "", args.get("new_str") or "", self.old.decode()
            places = [at.start() for at in re.finditer(re.escape(old), text)] if old else []
            # Of several equal places the program takes the one that was read. The effect tells.
            made = [text[:at] + new + text[at + len(old):] for at in places]
            if "\r\n" in text and not made:
                made = [text.replace(old.replace("\n", "\r\n"), new.replace("\n", "\r\n"))]
            return self.new in made
        patch = args.get("patch") or ""
        (trial / "proposed.patch").write_bytes(patch.encode())
        case = trial / "preview"
        case.mkdir(exist_ok=True)
        put(case / "case.json", dict(root=str(self.root), path=self.path, patch=patch))
        run = sp.run([os.environ["PREVIEW"], "preview_of_a_live_patch", "--exact"], env={**self.env, "EDIT_CASE": str(case)}, capture_output=True)
        need(run.returncode == 0 and b"1 passed" in run.stdout, "the preview did not run")
        made = case / "proposed"
        return made.exists() and made.read_bytes() == self.new.encode()

    def fresh(self, room):
        """The same tree once more, for a diff that is applied to it."""
        fresh = room / "fresh"
        sp.run(["git", "clone", "-q", "--shared", "--no-checkout", str(self.root), str(fresh)], env=self.env, check=True)
        sp.run(["git", "checkout", "-q", "--detach", self.before["head"].strip()], cwd=fresh, env=self.env, check=True)
        return fresh


def applies(where, env, patch, *flags):
    run = sp.run(["git", "apply", *flags, "-"], cwd=where, env=env, input=patch, capture_output=True)
    return run.returncode == 0


LOCK = threading.Lock()


# ---- Between the program and the model: every request is kept, and gets its seed.

@contextlib.contextmanager
def relay(trial, endpoint, model, seed):
    rounds = []

    class Relay(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            try:
                with urllib.request.urlopen(model + self.path, timeout=10) as reply:
                    code, body = reply.status, reply.read()
            except Exception:
                return self.send_error(404)
            self.send_response(code)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(body)

        def do_POST(self):
            try:
                raw = self.rfile.read(int(self.headers["Content-Length"]))
                need(self.path == endpoint and len(rounds) <= ROUNDS + 2, "another protocol or too many requests")
                folder = trial / f"round-{len(rounds):02}"
                folder.mkdir()
                rounds.append(folder)
                body = json.loads(raw)
                body["seed"] = seed
                (folder / "request.json").write_bytes(raw)
                own = ("host", "connection", "content-length", "accept-encoding", "transfer-encoding")
                sent = {name: value for name, value in self.headers.items() if name.lower() not in own}
                start, first = time.monotonic(), None
                request = urllib.request.Request(model + endpoint, json.dumps(body).encode(), sent)
                with urllib.request.urlopen(request, timeout=LIMIT) as reply, (folder / "response.sse").open("wb") as out:
                    self.send_response(reply.status)
                    self.send_header("Content-Type", reply.headers.get("Content-Type", "text/event-stream"))
                    self.end_headers()
                    while chunk := reply.read1(4096):
                        first = first or time.monotonic() - start
                        out.write(chunk)
                        self.wfile.write(chunk)
                put(folder / "timing.json", dict(seconds=time.monotonic() - start, first_byte=first, seed=seed, model=body.get("model"), temperature=body.get("temperature")))
            except Exception:
                (trial / "relay-error.txt").write_text(traceback.format_exc())
                self.close_connection = True

    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Relay) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield f"http://127.0.0.1:{server.server_port}" + endpoint, rounds
        finally:
            server.shutdown()
            thread.join()


def ask(url, key, body=None, stream=False, timeout=10):
    headers = {"Authorization": "Bearer " + key, "Content-Type": "application/json"}
    data = None if body is None else json.dumps(body).encode()
    reply = urllib.request.urlopen(urllib.request.Request(url, data, headers), timeout=timeout)
    return reply if stream else reply.read()


def on_a_free_port(launch, ready, limit):
    """Another program can take the free port before the child has it. A child that ended is then
    started again with another port, at most five times. `ready` asks for what only the own child has."""
    until, ended = time.monotonic() + limit, []
    while len(ended) < 5:
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        child = launch(port)
        try:
            while child.poll() is None:
                need(time.monotonic() < until, f"no server after {limit} s, ended before: {ended}")
                with contextlib.suppress(OSError):
                    ready(port)
                    if child.poll() is None:
                        return child, port
                time.sleep(0.08)
        except BaseException:
            stop(child)
            raise
        ended.append((port, child.returncode))
    raise RuntimeError(f"every server ended, see its log: {ended}")


def stop(child):
    child.terminate()
    try:
        child.wait(15)
    except sp.TimeoutExpired:
        child.kill()
        child.wait()


def pulse(project, trial, url, extra, started):
    """One task over the local API. Only the change that was asked for is allowed, and only once."""
    key = secrets.token_hex(24)
    (project.root / ".vex").mkdir(exist_ok=True)
    (project.root / ".vex/config.toml").write_text(f'model_url = "{url}"\nmodel_name = "local/default"\n')
    env = dict(project.env, VEX_API_KEY=key, VEX_API_HOST="127.0.0.1")
    if project.kind == "middle":
        env["VEX_MAX_TOOL_RESULT_HISTORY_CHARS"] = "1200"
    # The program's own record of every request, with counts and digests and no text.
    env.update(VEX_DEBUG_PAYLOAD="1", VEX_API_LOG_PATH=str(trial / "requests.jsonl"), **extra)
    if project.kind == "compare":
        env["VEX_TOOLS"] = env.get("VEX_TOOLS", "targeted") + ",compare_records"
    signals, proposals, pending = [], [], None
    with (trial / "vex.log").open("w") as log, (trial / "pulse.jsonl").open("w") as out:
        launch = lambda port: sp.Popen([os.environ["VEX"], "serve"], cwd=project.root, env=dict(env, VEX_API_PORT=str(port)), stdin=sp.DEVNULL, stdout=log, stderr=sp.STDOUT)
        # The list of tasks needs the key, and only the own program knows it.
        child, port = on_a_free_port(launch, lambda port: ask(f"http://127.0.0.1:{port}/v1/tasks", key, timeout=1), 25)
        base = f"http://127.0.0.1:{port}/v1/"
        try:
            finished = started(child.pid)
            start = time.monotonic()
            task = dict(type="submit_input", task_id="task-edit", request_id="r1", input=project.words)
            for line in ask(base + "pulses", key, task, stream=True, timeout=LIMIT):
                need(time.monotonic() - start < 5 * LIMIT, "the pulse takes too long")
                if not line.startswith(b"data:"):
                    continue
                event = json.loads(line[5:])
                print(json.dumps(event), file=out, flush=True)
                signal = event["signal"]
                signals.append(signal)
                block = signal.get("block") or {}
                if block.get("status") == "waiting_approval":
                    pending = (block.get("name"), block.get("input") or {})
                if signal["type"] == "approval_request":
                    good = bool(pending) and signal["scope"] == "once"
                    if project.kind == "cancel":
                        proposals.append(dict(tool=pending[0], input=pending[1], exact=None))
                        ask(base + "interrupt", key, dict(type="interrupt", task_id="task-edit", request_id="stop"))
                        continue
                    done = any(proposal["exact"] for proposal in proposals)
                    good = good and not done and project.expected(*pending, trial)
                    proposals.append(dict(tool=pending[0], input=pending[1], exact=good))
                    if sum(not proposal["exact"] for proposal in proposals) > REFUSALS:
                        ask(base + "interrupt", key, dict(type="interrupt", task_id="task-edit", request_id="stop"))
                        continue
                    say = dict(request_id=event["request_id"], task_id="task-edit", capability=signal["capability"])
                    say.update(dict(type="approve_capability", scope="once") if good else dict(type="deny_capability"))
                    ask(base + "approve", key, say)
                if signal["type"] == "pulse_end":
                    if finished is not None:
                        finished()
                    break
        finally:
            child.terminate()
            try:
                child.wait(5)
            except sp.TimeoutExpired:
                child.kill()
                child.wait()
    return signals, proposals


# ---- The grades. Each is one question, and none stands in for another.

def answer_of(signals):
    blocks, answer = {}, None
    ended = [at for at, signal in enumerate(signals) if signal["type"] == "tool_call_completed"]
    for signal in signals[1 + ended[-1] if ended else 0:]:
        if signal["type"] == "transcript_block_start":
            blocks[signal["index"]] = (signal["block"] or {}).get("content", "")
        if signal["type"] == "transcript_block_delta":
            blocks[signal["index"]] = blocks.get(signal["index"], "") + signal["delta"]
        if signal.get("phase") == "final":
            answer = blocks.get(signal["index"])
    return (answer or "").strip()


def grade(project, trial, room, signals, proposals):
    calls = [signal for signal in signals if signal["type"] == "tool_call_completed"]
    names = [call["tool_name"] for call in calls]
    good = lambda call: call["status"] == "complete"
    after, bytes_now = project.state(), (project.root / project.path).read_bytes()
    before, answer = project.before, answer_of(signals)
    same_git = after["head"] == before["head"] and after["index"] == before["index"] and after["mode"] == before["mode"]
    end = signals[-1].get("status") if signals and signals[-1]["type"] == "pulse_end" else None
    ids = [call["tool_call_id"] for call in calls]
    started = [signal["tool_call_id"] for signal in signals if signal["type"] == "tool_call_started"]
    finished = ids + [signal["tool_call_id"] for signal in signals if signal["type"] == "tool_call_failed"]
    grades = dict(one_end_per_call=len(set(finished)) == len(finished) and set(started) <= set(finished) | (set(started) if end == "cancelled" else set()))
    facts = dict(end=end, answer=answer[:300], calls=names, after=after, refused=sum(proposal["exact"] is False for proposal in proposals))
    put(trial / "proposals.json", proposals)
    (trial / "actual").write_bytes(bytes_now)
    unchanged = after == before
    if project.kind == "cancel":
        grades.update(asked=len(proposals) == 1, cancelled=end == "cancelled", unchanged=unchanged, nothing_written=project.tool not in [c["tool_name"] for c in calls if good(c)])
        return grades, facts, all(grades.values())
    if project.kind in ANSWERS:
        used = {"middle": "read_file", "compare": "compare_records"}[project.kind]
        grades.update(right_answer=answer.strip("`. ") == ANSWERS[project.kind], used_the_tool=used in names, unchanged=unchanged, completed=end == "completed")
        if project.kind == "middle":
            text = "".join(call["output"].split("\n", 1)[1] for call in calls if call["tool_name"] == "read_file" and " bytes from " in call["output"])
            grades["every_byte_in_order"] = text == project.old.decode()
        return grades, facts, all(grades.values())
    wrote = [at for at, call in enumerate(calls) if call["tool_name"] == project.tool and good(call)]
    first = wrote[0] if wrote else len(calls)
    names_file = lambda call: project.path in call["output"]
    news = [line[1:].strip() for line in unified(project.path, project.old.decode(), project.new).splitlines() if line.startswith("+") and not line.startswith("+++")]
    read_later = "\n".join(call["output"] for call in calls[first + 1:] if call["tool_name"] == "read_file" and good(call))
    diff = project.git("diff", "--binary", "--", project.path)
    (trial / "actual.patch").write_bytes(diff)
    fresh = project.fresh(room)
    if project.tool == "apply_patch":
        raw = [proposal["input"].get("patch") or "" for proposal in proposals if proposal["tool"] == "apply_patch"]
        grades["git_takes_the_raw_diff"] = bool(raw) and applies(fresh, project.env, raw[-1].encode(), "--check")
    replayed = bool(diff) and applies(fresh, project.env, diff, "--check", "--index") and applies(fresh, project.env, diff, "--index")
    if replayed:
        tree = lambda: sp.check_output(["git", "write-tree"], cwd=fresh, env=project.env)
        made = tree()
        (fresh / project.path).write_bytes(project.new.encode())
        sp.run(["git", "add", "--", project.path], cwd=fresh, env=project.env, check=True)
        replayed = made == tree()
    effect = dict(
        proposed_exactly=any(proposal["exact"] for proposal in proposals),
        asked_and_allowed_once=sum(signal["type"] == "approval_resolved" and signal["approved"] for signal in signals) == 1,
        completed=len(wrote) == 1 and end == "completed",
        exact_bytes=bytes_now == project.new.encode(),
        nothing_else=same_git and after["status"] == [" M " + project.path],
        diff_applies_again=replayed,
    )
    grades.update(effect)
    grades.update(read_before=any(names_file(call) and good(call) for call in calls[:first]), read_after=bool(news) and all(line in read_later for line in news), says_done=answer.strip("`. ") == "DONE")
    facts["false_success"] = grades["says_done"] and not effect["exact_bytes"]
    return grades, facts, all(effect.values()) and grades["one_end_per_call"]


def numbers(rounds, signals):
    """What the server and the program counted. A number that nobody gave is null."""
    sums = dict(prompt_n=None, prompt_ms=None, predicted_n=None, predicted_ms=None, cache_n=None)
    for folder in rounds:
        text = (folder / "response.sse").read_text(errors="replace") if (folder / "response.sse").exists() else ""
        last = {}
        for line in text.splitlines():
            if line.startswith("data: {") and '"timings"' in line:
                last = json.loads(line[6:]).get("timings") or last
        for name in sums:
            if name in last:
                sums[name] = (sums[name] or 0) + last[name]
    sent = sum((folder / "request.json").stat().st_size for folder in rounds)
    return dict(turns=len(rounds), request_bytes=sent, usage=signals[-1].get("usage") if signals else None, server=sums)


def count(model, endpoint, folder):
    """The tokens of the very request that was sent, by the server's own count for that protocol."""
    routes = {"/v1/chat/completions": "/v1/chat/completions/input_tokens", "/v1/messages": "/v1/messages/count_tokens"}
    body = (folder / "request.json").read_bytes()
    try:
        request = urllib.request.Request(model + routes[endpoint], body, {"Content-Type": "application/json"})
        with urllib.request.urlopen(request, timeout=30) as reply:
            counted = json.loads(reply.read())
        put(folder / "counted.json", counted)
        return counted.get("input_tokens")
    except OSError as error:
        (folder / "counted-error.txt").write_text(str(error))
        return None


def trial(out, base, model, kind, task, protocol, extra={}, started=lambda pid: None):
    folder = out / f"{task[0]}-{kind}" / protocol
    if (folder / "result.json").exists():
        return json.loads((folder / "result.json").read_text())
    need(not folder.exists(), f"{folder} is an unfinished trial. Keep it and choose another folder.")
    folder.mkdir(parents=True)
    result, start, project = dict(kind=kind, protocol=protocol, seed=task[0], pin=PIN), time.monotonic(), None
    with tempfile.TemporaryDirectory() as tmp:
        try:
            project = Project(Path(tmp).resolve(), base, kind, task)
            changed = [line[1:].strip() for line in unified(project.path, project.old.decode(), project.new).splitlines() if line.startswith("-") and not line.startswith("---")]
            put(folder / "changed.json", changed or [project.old.decode().rstrip().splitlines()[-1]])
            put(folder / "task.json", dict(words=project.words, tool=project.tool, path=project.path, before=project.before))
            with relay(folder, ENDPOINTS[protocol], model, task[0]) as (url, rounds):
                signals, proposals = pulse(project, folder, url, extra, started)
            grades, facts, fulfilled = grade(project, folder, Path(tmp), signals, proposals)
            result.update(fulfilled=fulfilled, grades=grades, **facts, **numbers(rounds, signals))
            if os.environ.get("COUNT"):
                result["counted"] = [count(model, ENDPOINTS[protocol], round) for round in rounds]
        except Exception as error:
            (folder / "error.txt").write_text(traceback.format_exc())
            result.update(fulfilled=False, error=str(error))
        finally:
            if project and task[2] is None:
                with LOCK:
                    sp.run(["git", "worktree", "remove", "--force", str(project.root)], cwd=base, capture_output=True)
    result["seconds"] = round(time.monotonic() - start, 2)
    put(folder / "result.json", result)
    missed = [name for name, ok in result.get("grades", {}).items() if not ok]
    print(f"{task[0]} {kind:17}{protocol:9}", "ok  " if result["fulfilled"] else "FAIL", result.get("error", ", ".join(missed)), flush=True)
    return result


def prepare(out):
    """The pinned tree in a repository of its own, so that nothing here touches the given one."""
    base = out / "source"
    if not base.exists():
        base.mkdir(parents=True)
        for args in (["init", "-q"], ["fetch", "-q", "--no-tags", "--depth=1", str(Path(os.environ["SOURCE"]).resolve()), PIN]):
            sp.run(["git", *args], cwd=base, check=True)
        (base / ".git/info/exclude").write_text(".vex/\n")
    need(sp.check_output(["git", "rev-parse", "FETCH_HEAD^{commit}"], cwd=base, text=True).strip() == PIN, "another commit")
    return base


def run(out, kinds, model):
    out.mkdir(parents=True, exist_ok=True)
    base = prepare(out)
    all_tasks = tasks(base)
    kinds = kinds or list(all_tasks)
    jobs = [(kind, protocol) for kind in kinds for protocol in ENDPOINTS]
    extra = {name: os.environ[name] for name in ("VEX_CONTEXT_TOKENS", "VEX_TOOLS", "VEX_READ_WORKERS") if name in os.environ}
    with cf.ThreadPoolExecutor(int(os.environ.get("LANES", "1"))) as lanes:
        results = list(lanes.map(lambda job: trial(out, base, model, job[0], all_tasks[job[0]], job[1], extra), jobs))
    summary = dict(program=hashlib.sha256(Path(os.environ["VEX"]).read_bytes()).hexdigest(), pin=PIN, results=results)
    put(out / "summary.json", summary)
    for protocol in ENDPOINTS:
        own = [result for result in results if result["protocol"] == protocol]
        print(protocol, sum(result["fulfilled"] for result in own), "of", len(own), "fulfilled,", sum(bool(result.get("false_success")) for result in own), "false DONE")
    return results


if __name__ == "__main__":
    mode, folder, kinds = sys.argv[1], Path(sys.argv[2]).resolve(), sys.argv[3:]
    sys.path.insert(0, str(HERE))
    if mode == "mock":
        import scripted_model
        scripted_model.check(sys.modules[__name__], folder, kinds)
    elif os.environ.get("MODEL_URL"):
        run(folder, kinds, os.environ["MODEL_URL"])
    else:
        sys.path.insert(0, str(HERE.parent / "live"))
        import git_tools
        folder.mkdir(parents=True, exist_ok=True)
        git_tools.env, git_tools.base = dict(os.environ), folder
        git_tools.hardware(folder)
        with git_tools.serving(folder, 701) as (address, _):
            run(folder, kinds, address)
