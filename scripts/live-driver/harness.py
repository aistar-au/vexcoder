"""One attempt: a clean worktree, a recording relay in front of the model server, one task over the local API."""
import contextlib, hashlib, http.server, json, os, secrets, socket, subprocess as sp, tempfile, threading, time
import traceback, urllib.request
from pathlib import Path
from urllib.error import HTTPError

ENDPOINTS = {"chat": "/v1/chat/completions", "messages": "/v1/messages"}
LIMIT = 1500  # seconds without a byte from the server


def need(ok, message):
    if not ok:
        raise RuntimeError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def put(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2))


def with_seed(api, body, seed):
    """The Messages route of the server drops a sampling value at the top level. It takes it from `extra_params`."""
    if api == "messages":
        return dict(body, extra_params=dict(body.get("extra_params") or {}, seed=seed))
    return dict(body, seed=seed)


def base_repository(out, repository, pin):
    """The pinned tree in a repository of its own, so that no attempt touches the given one."""
    base = out / "base"
    if not base.exists():
        have = sp.run(["git", "cat-file", "-e", pin + "^{commit}"], cwd=repository, capture_output=True)
        need(have.returncode == 0, f"{pin} is missing. Run: git fetch origin {pin}")
        base.mkdir(parents=True)
        source = Path(repository).resolve().as_uri()
        for args in (["init", "-q"], ["-c", "protocol.version=2", "fetch", "-q", "--no-tags", "--depth=1", source, pin], ["checkout", "-q", "--detach", pin]):
            sp.run(["git", *args], cwd=base, check=True)
        (base / ".git/info/exclude").write_text(".vex/\n")
    return base


class Project:
    """A disposable worktree of the pinned tree, and everything about it that must not change."""

    def __init__(self, room, base, pin, tree, sources, paths, words, files={}, env={}):
        """`paths` are the files that the task may change. `files` are added to the worktree and stay out of the check for unchanged files."""
        self.root, home, self.paths, self.words, self.added = room / "repo", room / "home", tuple(paths), words, tuple(files)
        home.mkdir()
        self.env = dict(PATH=os.environ["PATH"], HOME=str(home), XDG_CONFIG_HOME=str(home), GIT_CONFIG_GLOBAL="/dev/null",
                        GIT_CONFIG_NOSYSTEM="1", LC_ALL="C.UTF-8", TZ="UTC", **env)
        sp.run(["git", "worktree", "add", "-q", "--detach", str(self.root), pin], cwd=base, env=self.env, check=True)
        for name, digest in sources.items():
            need(sha((self.root / name).read_bytes()) == digest, "fixture digest " + name)
        for name, text in files.items():
            need(not (self.root / name).exists(), "the fixture has its own " + name)
            (self.root / name).parent.mkdir(parents=True, exist_ok=True)
            (self.root / name).write_text(text)
        self.before = self.state()
        need(self.before["head"] == pin and self.before["index"] == tree and not self.before["status"], "fixture tree")

    def git(self, *args):
        return sp.run(["git", *args], cwd=self.root, env=self.env, capture_output=True, check=True).stdout

    def digest(self):
        return {path: sha((self.root / path).read_bytes()) for path in self.paths}

    def state(self):
        skip = [":(exclude)" + name for name in (".vex", *self.added)]
        status = self.git("status", "--porcelain", "--", ".", *skip).decode().splitlines()
        return dict(head=self.git("rev-parse", "HEAD").decode().strip(), index=self.git("write-tree").decode().strip(),
                    mode={path: (self.root / path).stat().st_mode for path in self.paths}, sha256=self.digest(), status=status)


@contextlib.contextmanager
def relay(trial, api, model, seed, project, recording=None):
    """Keeps every request and reply, adds the sampling value, and notes the file before each request."""
    rounds, endpoint = [], ENDPOINTS[api]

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
                need(self.path == endpoint, "unexpected protocol")
                folder = trial / f"round-{len(rounds):02}"
                folder.mkdir()
                rounds.append(folder)
                if recording:
                    put(folder / "exchange.json", dict(recording=recording, started_ns=time.time_ns(),
                                                       ordinal=len(rounds)-1, id=secrets.token_hex(16)))
                put(folder / "state-before.json", project.digest())
                (folder / "request.json").write_bytes(raw)
                body = with_seed(api, json.loads(raw), seed)
                own = ("host", "connection", "content-length", "accept-encoding", "transfer-encoding")
                sent = {name: value for name, value in self.headers.items() if name.lower() not in own}
                start, first = time.monotonic(), None
                payload = json.dumps(body).encode()
                if recording:
                    (folder / "forwarded.json").write_bytes(payload)
                request = urllib.request.Request(model + endpoint, payload, sent)
                with urllib.request.urlopen(request, timeout=LIMIT) as reply, (folder / "response.sse").open("wb") as out:
                    self.send_response(reply.status)
                    self.send_header("Content-Type", reply.headers.get("Content-Type", "text/event-stream"))
                    self.end_headers()
                    while chunk := reply.read1(4096):
                        first = first or time.monotonic() - start
                        out.write(chunk)
                        self.wfile.write(chunk)
                put(folder / "timing.json", dict(seconds=time.monotonic() - start, first_byte=first, seed=seed))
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
    """Another program can take the free port first. A child that ended is started again, at most five times."""
    until, ended = time.monotonic() + limit, []
    while len(ended) < 5:
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        child = launch(port)
        try:
            while child.poll() is None:
                need(time.monotonic() < until, f"no client after {limit} s, ended before: {ended}")
                with contextlib.suppress(OSError):
                    ready(port)
                    if child.poll() is None:
                        return child, port
                time.sleep(0.08)
        except BaseException:
            stop(child)
            raise
        ended.append((port, child.returncode))
    raise RuntimeError(f"every client ended, see vex.log: {ended}")


def stop(child):
    child.terminate()
    try:
        child.wait(5)
    except sp.TimeoutExpired:
        child.kill()
        child.wait()


class Guard:
    """Each failed edit is matched to its own arguments by call ID. The third identical failure ends the attempt."""

    def __init__(self):
        self.inputs, self.counts, self.seen, self.stopped = {}, {}, set(), False

    def observe(self, signal):
        if signal.get("tool_name") != "edit_file":
            return False
        if signal["type"] == "tool_call_started":
            need(signal["tool_call_id"] not in self.inputs, "duplicate edit ID")
            self.inputs[signal["tool_call_id"]] = json.dumps(signal.get("arguments"), sort_keys=True)
        if signal["type"] != "tool_call_failed":
            return False
        need(signal["tool_call_id"] not in self.seen, "duplicate failure")
        self.seen.add(signal["tool_call_id"])
        key = self.inputs[signal["tool_call_id"]]
        self.counts[key] = self.counts.get(key, 0) + 1
        return self.counts[key] == 3

    def interrupt(self, send, base, key, trial):
        """A task that ended a moment earlier answers 404. That is noted and does not change the grade."""
        if self.stopped:
            return
        self.stopped = True
        try:
            send(base + "interrupt", key, dict(type="interrupt", task_id="task-edit", request_id="stop"))
        except HTTPError as error:
            if error.code != 404:
                raise
            (Path(trial) / "interrupt-404").touch()


def pulse(project, trial, url, client, extra, started, allowed, client_ends=False, observe=None):
    """One task over the local API. `allowed` decides each approval. With `client_ends` a third identical failed edit is noted only."""
    key = secrets.token_hex(24)
    (project.root / ".vex").mkdir(exist_ok=True)
    (project.root / ".vex/config.toml").write_text(f'model_url = "{url}"\nmodel_name = "local/default"\n')
    env = dict(project.env, VEX_API_KEY=key, VEX_API_HOST="127.0.0.1", VEX_DEBUG_PAYLOAD="1", VEX_API_LOG_PATH=str(trial / "requests.jsonl"), **extra)
    guard, signals, proposals, seen, waiting = Guard(), [], [], {}, {}
    with (trial / "vex.log").open("w") as log, (trial / "pulse.jsonl").open("w") as out:
        launch = lambda port: sp.Popen([str(client), "serve"], cwd=project.root, env=dict(env, VEX_API_PORT=str(port)), stdin=sp.DEVNULL, stdout=log, stderr=sp.STDOUT)
        child, port = on_a_free_port(launch, lambda port: ask(f"http://127.0.0.1:{port}/v1/tasks", key, timeout=1), 25)
        base = f"http://127.0.0.1:{port}/v1/"
        try:
            started(child.pid)
            task = dict(type="submit_input", task_id="task-edit", request_id="r1", input=project.words)
            for line in ask(base + "pulses", key, task, stream=True, timeout=LIMIT):
                if not line.startswith(b"data:"):
                    continue
                event = json.loads(line[5:])
                print(json.dumps(event), file=out, flush=True)
                signal = event["signal"]
                signals.append(signal)
                if observe:
                    observe(signal)
                if signal["type"] == "tool_call_started":
                    seen[event["frame_id"]] = signal
                if signal["type"] == "tool_call_status_updated" and signal["status"] == "waiting_approval":
                    call = seen[event["parent_frame_id"]]
                    need(call["tool_call_id"] == signal["tool_call_id"], "wrong approval status")
                    waiting[event["parent_frame_id"]] = call
                if signal["type"] == "approval_request" and not guard.stopped:
                    call = waiting.pop(event["parent_frame_id"])
                    need(call["tool_name"] == signal["tool_name"], "wrong approval tool")
                    good = signal["scope"] == "once" and allowed(call["tool_name"], call["arguments"])
                    proposals.append(dict(tool=call["tool_name"], input=call["arguments"], allowed=good))
                    say = dict(request_id=event["request_id"], task_id="task-edit", capability=signal["capability"])
                    say.update(dict(type="approve_capability", scope="once") if good else dict(type="deny_capability"))
                    ask(base + "approve", key, say)
                if guard.observe(signal):
                    (trial / ("identical-failures" if client_ends else "third-failure")).touch()
                    if not client_ends:
                        guard.interrupt(ask, base, key, trial)
                if signal["type"] == "pulse_end":
                    break
        finally:
            stop(child)
    need(signals and signals[-1]["type"] == "pulse_end", "missing pulse end")
    return signals, proposals


def numbers(rounds):
    """What the server counted. A number that it did not give stays null."""
    sums = dict(prompt_n=None, prompt_ms=None, predicted_n=None, predicted_ms=None, cache_n=None)
    for folder in rounds:
        file, last = folder / "response.sse", {}
        for line in file.read_text(errors="replace").splitlines() if file.exists() else ():
            if line.startswith("data: {") and '"timings"' in line:
                last = json.loads(line[6:]).get("timings") or last
        for name in sums:
            if name in last:
                sums[name] = (sums[name] or 0) + last[name]
    return dict(turns=len(rounds), server=sums)


def trial(folder, make_project, base, model, api, seed, client, extra, started, allowed, grade, client_ends=False):
    """Runs one attempt into a new folder. An exception is a setup fault, and its text is kept."""
    folder.mkdir(parents=True)
    result, start, project = {}, time.monotonic(), None
    with tempfile.TemporaryDirectory() as room:
        try:
            project = make_project(Path(room).resolve(), base)
            put(folder / "task.json", dict(words=project.words, paths=project.paths, before=project.before))
            with relay(folder, api, model, seed, project) as (url, rounds):
                signals, proposals = pulse(project, folder, url, client, extra, started, allowed, client_ends)
            put(folder / "proposals.json", proposals)
            need(rounds, "the client sent no model request. See pulse.jsonl. A gated client must accept the task policy.")
            result.update(grade(project, folder, signals), **numbers(rounds))
        except Exception as error:
            (folder / "error.txt").write_text(traceback.format_exc())
            result["error"] = str(error)
        finally:
            if project:
                sp.run(["git", "worktree", "remove", "--force", str(project.root)], cwd=base, capture_output=True)
    result["seconds"] = round(time.monotonic() - start, 2)
    return result
