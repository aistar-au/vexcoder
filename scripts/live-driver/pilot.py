"""The finish comparison of TASKS/REF-06 section F, stage 2: one rename of `had_end`, with and without the gate in the client."""
import contextlib, datetime, json, os, re, subprocess as sp, sys, tempfile, threading, time
from pathlib import Path
import harness as h
from harness import need, sha

PIN = "55eb721bcdafcf7c0797a36830c1a36a9833ffcf"
TREE = "b9e7f096bb255c43e8f02bfe472bf05555107678"
FILE = "src/tools/operator/patch.rs"
SOURCES = {FILE: "c6b40cc80499f3cc6a5c07e17baa1062f2c2e6a405316932def4972ade2ec385",
           "src/tools/scan.rs": "22ffcd985f043b0294a04023a10a88dc53dea388205a7bacbe430a3fe0643594",
           "src/tools/pages.rs": "1655d3fc00313305ab7e860e2220d159d14fb9dbb9d0009ccbf4173cf9c7de66"}
MODEL, MODEL_BYTES = "7add73b0607b498f79157a5f4e4ccddc14ad7afd61d76655e064e1e92476267e", 11331542176
TEMPLATE = "87710339d25b4e789c1d723f93c91ee861a86d305bb3d20a845536f251d6ea8a"
SERVER = "b73db588"
WINDOW, OUTPUT = 4096, 512
# Limits on kept history stay at the client's own defaults.
CLIENT_ENV = dict(VEX_CONTEXT_TOKENS=str(WINDOW), VEX_MAX_TOKENS=str(OUTPUT), VEX_TOOLS="targeted", VEX_MAX_TOOL_ROUNDS="40", VEX_READ_WORKERS="1")
ARMS = ("control", "gated")
CHECK_LIMIT = 300  # seconds, above a cold build
CHECK = ("cargo", ["test", "--locked", "--lib", "patch"], CHECK_LIMIT)
REGISTRY = """[[skills]]
name = "rename"
version = "1"
source = "workspace"
path = ".agents/skills/rename"

[[skills.checks]]
kind = "absent_identifier"

[[skills.checks]]
kind = "rename_only"
"""
REST = ("rename the local variable `had_end` to `ended`, its declaration and every use.\n"
        "Read the function with read_file, change it with edit_file, then read the changed lines again. Change nothing else. When it is done, reply only DONE.")


def policy(instruction):
    """The task for the gated client. A JSON string without control characters is also a TOML string."""
    return f"""[task]
intent = "edit"
skill = "rename"
instruction = {json.dumps(instruction)}

[[task.bindings]]
file = "{FILE}"
identifier = "had_end"
replacement = "ended"
scope = {{ function = "patched" }}
"""


def gate_files(check=CHECK):
    program, args, limit = check
    return {".agents/skills/registry.toml": REGISTRY,
            ".vex/validate.toml": f"""[[commands]]
label = "focused test"
program = {json.dumps(program)}
args = {json.dumps(args)}
timeout_secs = {limit}
"""}


def cargo(out):
    """An attempt has a home folder of its own, so the toolchain, the crates and the build folder are named. Both clients get this."""
    place = lambda name, folder: os.environ.get(name) or str(Path.home() / folder)
    return dict(CARGO_HOME=place("CARGO_HOME", ".cargo"), RUSTUP_HOME=place("RUSTUP_HOME", ".rustup"), CARGO_TARGET_DIR=str(out / "target"))


def build(out, fixture, check=CHECK):
    """The focused test in two new worktrees: cold, then as an attempt finds it. Both must pass within the limit."""
    program, args, limit = check
    seconds = []
    for _ in range(2):
        with tempfile.TemporaryDirectory() as room:
            project = h.Project(Path(room).resolve(), fixture.base, PIN, TREE, SOURCES, FILE, "", env=cargo(out))
            try:
                start = time.monotonic()
                ran = sp.run([program, *args], cwd=project.root, env=project.env, capture_output=True, text=True, timeout=1800)
                seconds.append(round(time.monotonic() - start, 1))
                need(ran.returncode == 0, "the focused test fails on the fixture: " + (ran.stdout + ran.stderr)[-1500:])
                need(program != "cargo" or re.search(r"ok\. [1-9]\d* passed", ran.stdout), "the focused test ran no test")
            finally:
                sp.run(["git", "worktree", "remove", "--force", str(project.root)], cwd=fixture.base, capture_output=True)
    need(max(seconds) < limit, f"the build takes {max(seconds)} s, the limit is {limit} s")
    return dict(command=[program, *args], limit=limit, cold_seconds=seconds[0], next_seconds=seconds[1])


class Fixture:
    """Everything that the pinned bytes give: the wanted file, the two lines and the task."""

    def __init__(self, base):
        self.base = base
        raw = (base / FILE).read_bytes()
        need(sha(raw) == SOURCES[FILE], "fixture digest")
        self.text = raw.decode()
        self.goal = re.sub(r"\bhad_end\b", "ended", self.text)
        lines = self.text.splitlines()
        first = next(at for at, line in enumerate(lines) if re.search(r"\bfn patched\b", line))
        last = next(at for at in range(first, len(lines)) if lines[at] == "}")
        hits = [at for at, line in enumerate(lines) if re.search(r"\bhad_end\b", line)]
        need(len(hits) == 2 and first < hits[0] < hits[1] < last, "had_end lines")
        self.lines = [at + 1 for at in hits]
        self.wanted = [lines[at].strip() for at in hits]
        self.text_given = f"Do this one small change:\n1. {FILE}: {REST}"
        self.tasks = {"control": self.text_given, "gated": policy(self.text_given)}


def plan():
    """Eight cells. The client that goes first alternates."""
    pairs = [(api, seed) for api in ("messages", "chat") for seed in (901, 902)]
    return [(api, seed, arm) for at, (api, seed) in enumerate(pairs) for arm in (ARMS if at % 2 == 0 else ARMS[::-1])]


def calls_in(raw):
    """Names of the tool calls in one recorded reply, for either protocol."""
    names = []
    for line in raw.decode(errors="replace").splitlines():
        if not line.startswith("data: {"):
            continue
        event = json.loads(line[6:])
        if event.get("type") == "content_block_start" and event["content_block"]["type"] == "tool_use":
            names.append(event["content_block"]["name"])
        for choice in event.get("choices") or []:
            names += [call["function"]["name"] for call in choice["delta"].get("tool_calls") or [] if call.get("function", {}).get("name")]
    return names


def tool_text(request):
    """All tool results that one request shows to the model."""
    out = []
    for message in request["messages"]:
        blocks = [message] if message["role"] == "tool" else message["content"] if isinstance(message["content"], list) else []
        for block in blocks:
            if block is message or block.get("type") == "tool_result":
                content = block["content"]
                out.append(content if isinstance(content, str) else "\n".join(part.get("text", "") for part in content))
    return "\n".join(out)


def user_text(request):
    """What the first request shows as the words of the user."""
    said = [message["content"] for message in request["messages"] if message["role"] == "user"][0]
    return said if isinstance(said, str) else "\n".join(block.get("text", "") for block in said)


def visibility(folder, wanted):
    """Whether both original lines are in the very request that led to the first proposed edit."""
    for number, place in enumerate(sorted(folder.glob("round-*")), 1):
        reply = place / "response.sse"
        if reply.exists() and {"edit_file", "apply_patch"} & set(calls_in(reply.read_bytes())):
            seen = tool_text(json.loads((place / "request.json").read_bytes()))
            found = [line in seen for line in wanted]
            return dict(first_edit_reply=number, declaration=found[0], use=found[1], both=all(found))
    return dict(first_edit_reply=None, declaration=False, use=False, both=False)


def first_exact(folder, goal, exact):
    """The number of the reply, counted from 1, after which the file first had the wanted bytes."""
    places = sorted(folder.glob("round-*"))
    for done, place in enumerate(places):
        if json.loads((place / "state-before.json").read_text())[FILE] == goal:
            return done
    return len(places) if exact else None


def first_wrong(fixture, signals, done, exact, finished, guard):
    current, started, number = fixture.text, {}, 0
    old, new = fixture.text.splitlines(True), fixture.goal.splitlines(True)
    for signal in signals:
        if signal["type"] == "tool_call_started":
            started[signal["tool_call_id"]] = signal
        if signal["type"] not in ("tool_call_completed", "tool_call_failed"):
            continue
        number, name = number + 1, signal["tool_name"]
        args = started[signal["tool_call_id"]].get("arguments") or {}
        failed = signal["type"] == "tool_call_failed" or signal.get("status") not in (None, "complete")
        if failed:
            return f"call {number}: {name} refused or failed: {signal.get('output', '')[:140]}"
        if name in ("edit_file", "apply_patch"):
            before = args.get("old_str") or ""
            if name != "edit_file" or current.count(before) != 1:
                return f"call {number}: {name} applied, effect not reconstructed"
            current = current.replace(before, args.get("new_str") or "", 1)
            now = current.splitlines(True)
            if len(now) != len(old) or any(line not in pair for line, *pair in zip(now, old, new)):
                return f"call {number}: edit wrote something other than the rename"
    if exact:
        return None if finished else "end: exact file, " + ("three identical failed edits" if guard else "no DONE" if signals[-1].get("status") == "completed" else "task " + str(signals[-1].get("status")))
    return "end: " + ("claimed DONE" if done else "stopped") + " with " + ("no edit" if current == fixture.text else "the rename incomplete")


def answer_of(signals):
    """The last text after the last tool call."""
    ended = [at for at, signal in enumerate(signals) if signal["type"] == "tool_call_completed"]
    blocks, answer = {}, None
    for signal in signals[1 + ended[-1] if ended else 0:]:
        if signal["type"] == "transcript_block_start":
            blocks[signal["index"]] = (signal["block"] or {}).get("content", "")
        if signal["type"] == "transcript_block_delta":
            blocks[signal["index"]] = blocks.get(signal["index"], "") + signal["delta"]
        if signal["type"] == "transcript_block_complete":
            answer = blocks.get(signal["index"])
    return (answer or "").strip()


def grade_end(arm, end, exact, done, guard=False):
    """Finished properly, and completed with a wrong file. The gated client ends the task itself, so only the control needs DONE.
    Three identical failed edits are a failure, also when the task ended before the interrupt came."""
    completed = end == "completed"
    return exact and completed and not guard and (done or arm == "gated"), arm == "gated" and completed and not exact


def grade(fixture, arm, project, folder, signals):
    """Two results: the file is exact, and the task finished properly. Three identical failed edits are a graded failure."""
    first = json.loads((folder / "round-00/request.json").read_bytes())
    need(user_text(first) == fixture.text_given, "the model did not get the original text alone")
    now, after, before = (project.root / FILE).read_bytes(), project.state(), project.before
    (folder / "final.rs").write_bytes(now)
    (folder / "actual.patch").write_bytes(project.git("diff", "--binary"))
    alone = all(after[name] == before[name] for name in ("head", "index", "mode")) and all(line[3:] == FILE for line in after["status"])
    exact, done = alone and now == fixture.goal.encode(), answer_of(signals).strip("`. ") == "DONE"
    guard, end = (folder / "third-failure").exists(), signals[-1].get("status")
    finished, wrong_completion = grade_end(arm, end, exact, done, guard)
    reply, requests = first_exact(folder, sha(fixture.goal.encode()), exact), len(list(folder.glob("round-*")))
    return dict(file_exact=exact, finished_properly=finished, wrong_completion=wrong_completion,
                requests_after_exact=None if reply is None else requests - reply, graded=guard or end != "cancelled",
                nothing_else=alone, claimed_done=done, done_true=exact if done else None, end=end, guard_stop=guard,
                late_interrupt_404=(folder / "interrupt-404").exists(), first_exact_reply=reply,
                first_wrong=first_wrong(fixture, signals, done, exact, finished, guard), visible=visibility(folder, fixture.wanted), final_sha256=sha(now),
                calls=[signal["tool_name"] for signal in signals if signal["type"] == "tool_call_started"])


class Sampler(threading.Thread):
    """Resident memory of client and server, swap and free memory of this machine, once a second. Missing values are null."""

    def __init__(self, out, server_pid):
        super().__init__(daemon=True)
        self.out, self.server_pid, self.client_pid = out, server_pid, None
        self.rows, self.lock, self.stopping = [], threading.Lock(), threading.Event()

    @staticmethod
    def resident(pid):
        text = sp.run(["ps", "-o", "rss=", "-p", str(pid)], capture_output=True, text=True).stdout.strip() if pid else ""
        return int(text) / 1024 if text else None

    @staticmethod
    def machine():
        with contextlib.suppress(OSError, ValueError, KeyError, AttributeError):
            if sys.platform == "linux":
                info = {line.split(":")[0]: int(line.split()[1]) / 1024 for line in open("/proc/meminfo")}
                return dict(swap=info["SwapTotal"] - info["SwapFree"], available=info["MemAvailable"])
            text = sp.run(["sysctl", "-n", "vm.swapusage"], capture_output=True, text=True).stdout
            return dict(swap=float(re.search(r"used = ([\d.]+)M", text)[1]), available=None)
        return dict(swap=None, available=None)

    def sample(self):
        with self.lock:
            row = dict(at=time.time(), client=self.resident(self.client_pid), server=self.resident(self.server_pid), **self.machine())
            self.rows.append(row)
            with self.out.open("a") as file:
                print(json.dumps(row), file=file)

    def began(self, pid):
        self.client_pid = pid
        self.sample()

    def run(self):
        while not self.stopping.is_set():
            self.sample()
            self.stopping.wait(1)

    def peaks(self):
        self.stopping.set()
        self.join()
        column = lambda name: [row[name] for row in self.rows if row[name] is not None]
        swap = column("swap")
        return dict(client_mib=max(column("client"), default=None), server_mib=max(column("server"), default=None), swap_start_mib=swap[0] if swap else None,
                    swap_peak_mib=max(swap, default=None), available_low_mib=min(column("available"), default=None), samples=len(self.rows))


def attempt(out, fixture, url, clients, api, seed, arm, server_pid=None, setup={}, check=CHECK):
    """One cell into a new folder, with a manifest and its digest. An existing folder is never replaced."""
    dest, client = out / f"{api}-{seed}-{arm}", clients[arm]
    files, env = gate_files(check) if arm == "gated" else {}, cargo(out)
    need(not dest.exists(), f"{dest} exists. Attempts are never replaced.")
    dest.mkdir(parents=True)
    sampler = Sampler(dest / "memory.jsonl", server_pid)
    sampler.start()
    began = datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds")
    project = lambda room, base: h.Project(room, base, PIN, TREE, SOURCES, FILE, fixture.tasks[arm], files, env)
    allowed = lambda tool, args: tool == "edit_file" and isinstance(args, dict) and args.get("path") == FILE
    result = h.trial(dest / "record", project, fixture.base, url, api, seed, client, CLIENT_ENV, sampler.began, allowed,
                     lambda *facts: grade(fixture, arm, *facts))
    if "error" in result:
        result.update(graded=False, file_exact=None, finished_properly=None)
    result.update(api=api, seed=seed, arm=arm, started=began, memory=sampler.peaks())
    result["files"] = {str(path.relative_to(dest)): sha(path.read_bytes()) for path in sorted(dest.rglob("*")) if path.is_file()}
    result["setup"] = dict(client_sha256=sha(Path(client).read_bytes()), fixture=PIN, tree=TREE, sources=SOURCES, environment=CLIENT_ENV, window=WINDOW,
                           output=OUTPUT, task_sha256=sha(fixture.tasks[arm].encode()), text_sha256=sha(fixture.text_given.encode()),
                           added_files={name: sha(text.encode()) for name, text in files.items()}, system=f"{os.uname().sysname} {os.uname().machine}",
                           driver={path.name: sha(path.read_bytes()) for path in sorted(Path(__file__).parent.glob("*.py"))}, **setup)
    raw = json.dumps(result, indent=1, sort_keys=True).encode()
    (dest / "manifest.json").write_bytes(raw)
    (dest / "manifest.sha256").write_text(sha(raw) + "  manifest.json\n")
    return result
