"""Stage 0: scripted replies only. It checks the grades of both clients, the approvals, the guard,
the sampling value, the added files and the preflight."""
import concurrent.futures as cf, json, tempfile, tomllib
from pathlib import Path
from urllib.error import HTTPError
import harness as h, pilot as p, run, scripted
from harness import need


def scenes(fixture):
    """name -> scripted calls (None is the reply DONE), both lines visible, then for each client:
    file exact, finished properly, first wrong step, first exact reply, requests after it. "same" stands for the control's row."""
    old, new = fixture.texts[p.FILE].splitlines(), fixture.goals[p.FILE].splitlines()
    (a, b), (a2, b2) = ([lines[at - 1] for at in fixture.lines[0]] for lines in (old, new))
    read = lambda offset, limit: ("read_file", dict(path=p.FILE, offset=offset, limit=limit))
    edit = lambda before, after, path=p.FILE: ("edit_file", dict(path=path, old_str=before, new_str=after))
    find = ("search_files", dict(path=p.FILE, query="had_end"))
    # The client itself ends a task on equal calls in a row, so a read of another part stands between them.
    three = [call for at in range(3) for call in (edit("ABSENT", "Z"), read(60 + 10 * at, 5))]
    both = [read(32, 20), edit(a, a2), edit(b, b2)]
    part = "end: claimed DONE with the rename incomplete"
    return {
        "right": ([find, *both, read(32, 20)], True, (True, True, None, 4, 2), (True, True, None, 4, 0)),
        "half": ([read(32, 20), edit(a, a2), read(39, 1)], True, (False, False, part, None, None), "same"),
        "repaired": ([read(32, 20), edit(a, a2), None, read(32, 20), edit(b, b2)], True, (False, False, part, None, None), (True, True, None, 5, 0)),
        "blind": ([read(39, 2), edit(a, a2), read(48, 1), edit(b, b2), read(32, 20)], False, (True, True, None, 4, 2), (True, True, None, 4, 0)),
        # A gated client that checks a rename before writing refuses this edit. An earlier one writes it and fails the check.
        "alias": ([read(32, 20), edit(b, a2 + "\n" + b2)], True, (False, False, "call 2: edit wrote something", None, None), (False, False, "call 2", None, None)),
        "idle": ([read(32, 20)], False, (False, False, "end: claimed DONE with no edit", None, None), "same"),
        # The gated client ends the task when an edit is refused. An interrupt takes a moment, so a guard row holds the least number of requests.
        "elsewhere": ([read(32, 20), edit("use", "uses", "src/tools/scan.rs"), edit(a, a2), edit(b, b2)], True,
                      (True, True, "call 2", 4, 1), (False, False, "call 2", None, None)),
        "guard": ([read(32, 20), *three, read(32, 20)], True, (False, False, "call 2", None, None), "same"),
        "exact_then_guard": ([*both, *three, read(32, 20)], True, (True, False, "call 4", 3, 5), (True, True, None, 3, 0)),
        # Here the driver does not stop the gated client, so it recovers or ends the task itself.
        "own_end": ([read(32, 20), *three, read(32, 20)], True, None, (False, False, "call 2", None, None)),
        "own_recovery": ([read(32, 20), *three, *both[1:]], True, None, (True, True, "call 2", 9, 0)),
        "check_fails": (both, True, (True, True, None, 3, 1), (True, False, "end: exact file, task failed", 3, 2)),
        "check_too_slow": (both, True, (True, True, None, 3, 1), (True, False, "end: exact file, task failed", 3, 0)),
    }


def six_scenes(fixture):
    """The six-rename task: all six, five and a claim of DONE, then five and a repair."""
    def one(at):
        (file, _, start, *_), lines = fixture.renames[at], fixture.lines[at]
        old, new = (texts[file].splitlines() for texts in (fixture.texts, fixture.goals))
        block = slice(lines[0] - 1, lines[-1])  # One edit for each rename: its first to its last line.
        return [("read_file", dict(path=file, offset=start, limit=lines[-1] - start + 2)),
                ("edit_file", dict(path=file, old_str="\n".join(old[block]), new_str="\n".join(new[block])))]
    steps = [one(at) for at in range(6)]
    first_five, every = sum(steps[:5], []), sum(steps, [])
    part = "end: claimed DONE with the rename incomplete"
    return {
        "six_right": ([*every, every[-2]], None, (True, True, None, 12, 2), (True, True, None, 12, 0)),
        "six_five": (first_five, None, (False, False, part, None, None), "same"),
        "six_repaired": ([*first_five, None, *steps[5]], None, (False, False, part, None, None), (True, True, None, 13, 0)),
    }


def guard():
    event = lambda kind, ident, **more: dict(type=kind, tool_call_id=ident, tool_name="edit_file", **more)
    watch = h.Guard()
    for ident, text in enumerate("xyxyx"):
        watch.observe(event("tool_call_started", ident, arguments=dict(path=p.FILE, old_str=text, new_str="n")))
    need([watch.observe(event("tool_call_failed", ident)) for ident in (1, 0, 3, 2, 4)] == [False] * 4 + [True], "failures match their own call")

    def answers(code):
        def send(*_):
            raise HTTPError("u", code, "m", {}, None)
        return send
    with tempfile.TemporaryDirectory() as room:
        watch.interrupt(answers(404), "b/", "k", room)
        need((Path(room) / "interrupt-404").exists(), "a late 404 is noted")
        try:
            h.Guard().interrupt(answers(500), "b/", "k", room)
        except HTTPError:
            pass
        else:
            raise RuntimeError("a 500 was hidden")


def added(fixture, count):
    """The policy and the two added files say what REF-06 asks for."""
    files = {name: tomllib.loads(text) for name, text in p.gate_files(fixture.check).items()}
    need(list(files) == [".agents/skills/registry.toml", ".vex/validate.toml"], "the two files")
    skill, = files[".agents/skills/registry.toml"]["skills"]
    need([check["kind"] for check in skill["checks"]] == ["absent_identifier", "rename_only"], "the two checks")
    command, = files[".vex/validate.toml"]["commands"]
    need(command["program"] == "cargo" and command["timeout_secs"] == 300, "one focused test with 300 seconds")
    task = tomllib.loads(fixture.tasks["gated"])["task"]
    need(task["instruction"] == fixture.tasks["control"] == fixture.text_given and task["skill"] == skill["name"], "the same original text")
    need(len(task["bindings"]) == count, "one binding for each rename")
    for row in task["bindings"]:
        need(all(row[name] in task["instruction"] for name in ("file", "identifier", "replacement")) and row["scope"]["function"], "the text names every file and both names")
    need(fixture.renamed(fixture.goals) == [True] * count and fixture.renamed(fixture.texts) == [False] * count, "each rename is graded alone")


def endings():
    """A wrong file that the gated client completes ends the run. A setup fault has its own code."""
    need([run.verdict(result) for result in (dict(error="x"), dict(wrong_completion=True), dict(wrong_completion=False))] == [1, 3, 0], "exit codes")
    shown = lambda arm, end, text: p.grade_end(arm, end, text == "exact", True)
    need(shown("gated", "completed", "wrong") == (False, True) and shown("control", "completed", "wrong") == (False, False), "a wrong completion")
    need(p.grade_end("control", "completed", True, True, True) == (False, False), "a guard stop is a failure after a late interrupt")
    need(p.grade_end("gated", "completed", True, False) == (True, False) and p.grade_end("control", "completed", True, False) == (False, False), "DONE")


def slot():
    """The preflight waits for a slot that still works, confirms the sampling value on both routes and refuses another window."""
    props = dict(build_info="b1-" + p.SERVER, chat_template="", model_path="m.gguf")
    pause, template, run.time.sleep, p.TEMPLATE = run.time.sleep, p.TEMPLATE, lambda _: None, h.sha(b"")
    try:
        for api, seed, window, busy, fault in (("messages", 901, p.WINDOW, 3, None), ("chat", 902, p.WINDOW, 0, None), ("chat", 901, 8192, 0, "one slot"),
                                               ("messages", 902, p.WINDOW, 0, "sampling value 800")):
            server, right = scripted.serve(api, [], window, props, busy), h.with_seed
            if fault and window == p.WINDOW:
                h.with_seed = lambda _, body, seed: dict(body, seed=seed)  # The stage 1 fault: a top-level value on Messages.
            try:
                used = run.preflight(f"http://127.0.0.1:{server.server_port}", "m.gguf", api, seed)["reported_seed"]
                need(not fault and used == seed and server.looks == busy + 2, "the preflight passed")
            except RuntimeError as error:
                need(fault and fault in str(error), str(error))
            finally:
                h.with_seed = right
                server.shutdown()
    finally:
        run.time.sleep, p.TEMPLATE = pause, template


def check(out, fixtures, clients):
    guard()
    for name, count in (("one", 1), ("six", 6)):
        added(fixtures[name], count)
    endings()
    slot()
    print("ok guard, late 404, added files, endings, sampling value, wait for an idle slot")
    folder, known = out / "stage0", {**scenes(fixtures["one"]), **six_scenes(fixtures["six"])}
    need(not folder.exists(), f"{folder} exists")
    folder.mkdir(parents=True)

    def one(job):
        name, api, arm = job
        fixture = fixtures["six" if name.startswith("six_") else "one"]
        calls, visible, *rows = known[name]
        exact, finished, wrong, reply, after = rows[0] if arm == "control" or rows[1] == "same" else rows[1]
        # A quick command stands for the focused test and leaves a mark.
        mark, seed = folder / f"{name}-{api}-{arm}.checked", 902 if api == "chat" else 901
        command = dict(check_fails=("false", [], 300), check_too_slow=("sleep", ["20"], 1)).get(name, ("touch", [str(mark)], 300))
        server = scripted.serve(api, calls, p.WINDOW)
        try:
            result = p.attempt(folder / name, fixture, f"http://127.0.0.1:{server.server_port}", clients, api, seed, arm, check=command, client_ends=name.startswith("own_"))
        finally:
            server.shutdown()
        if "error" in result:
            return job, [result["error"]]
        said = result["first_wrong"]
        place = [body.get("seed") if api == "chat" else (body.get("extra_params") or {}).get("seed") for body in server.bodies]
        own = name.startswith("own_")
        tests = dict(ended_itself=not own or (result["end"] != "cancelled" and result["identical_failures"] and not result["guard_stop"]), visible=visible is None or result["visible"]["both"] == visible, renames=result["renames_exact"] == len(fixture.renames) if exact else result["renames_exact"] < len(fixture.renames), file_exact=result["file_exact"] == exact, finished_properly=result["finished_properly"] == finished,
                     first_exact_reply=result["first_exact_reply"] == reply, requests_after_exact=result["requests_after_exact"] == after or (result["guard_stop"] and (result["requests_after_exact"] or 0) >= (after or 0)),
                     graded=result["graded"], guard_stop=result["guard_stop"] == ("guard" in name and not finished), nothing_else=result["nothing_else"],
                     wrong_completion=not result["wrong_completion"], first_wrong=(said or "").startswith(wrong) if wrong else said is None,
                     memory=result["memory"]["client_mib"], seed=set(place) == {seed} and not (api == "messages" and any("seed" in body for body in server.bodies)),
                     checked=mark.exists() == (arm == "gated" and finished))
        return job, [f"{test}: {json.dumps(result.get(test))}" for test, ok in tests.items() if not ok]
    with cf.ThreadPoolExecutor(4) as lanes:
        rows = list(lanes.map(one, [(name, api, arm) for name in known for api in h.ENDPOINTS for arm in p.ARMS if arm == "gated" or known[name][2]]))
    for job, bad in rows:
        print("ok  " if not bad else "FAIL", *job, *bad)
    good = sum(not bad for _, bad in rows)
    print(good, "of", len(rows))
    return 0 if good == len(rows) else 1
