"""Stage 0: scripted replies only. It checks the grades, the approvals, the guard and the wait for an idle slot."""
import concurrent.futures as cf, json, tempfile
from pathlib import Path
from urllib.error import HTTPError
import harness as h, pilot as p, run, scripted
from harness import need


def scenes(fixture):
    """name -> calls, both lines visible, file exact, finished properly, first wrong step, first exact reply"""
    old, new = fixture.text.splitlines(), fixture.goal.splitlines()
    (a, b), (a2, b2) = ([lines[at - 1] for at in fixture.lines] for lines in (old, new))
    read = lambda offset, limit: ("read_file", dict(path=p.FILE, offset=offset, limit=limit))
    edit = lambda before, after, path=p.FILE: ("edit_file", dict(path=path, old_str=before, new_str=after))
    find = ("search_files", dict(path=p.FILE, query="had_end"))
    # The client itself ends a task on equal calls in a row, so a read of another part stands between them.
    three = [call for at in range(3) for call in (edit("ABSENT", "Z"), read(60 + 10 * at, 5))]
    return {
        "right": ([find, read(32, 20), edit(a, a2), edit(b, b2), read(32, 20)], True, True, True, None, 4),
        "half": ([read(32, 20), edit(a, a2), read(39, 1)], True, False, False, "end: claimed DONE with the rename incomplete", None),
        "blind": ([read(39, 2), edit(a, a2), read(48, 1), edit(b, b2), read(32, 20)], False, True, True, None, 4),
        "alias": ([read(32, 20), edit(b, a2 + "\n" + b2)], True, False, False, "call 2: edit wrote something", None),
        "idle": ([read(32, 20)], False, False, False, "end: claimed DONE with no edit", None),
        "elsewhere": ([read(32, 20), edit("use", "uses", "src/tools/scan.rs"), edit(a, a2), edit(b, b2)], True, True, True, "call 2", 4),
        "guard": ([read(32, 20), *three, read(32, 20)], True, False, False, "call 2", None),
        "exact_then_guard": ([read(32, 20), edit(a, a2), edit(b, b2), *three, read(32, 20)], True, True, False, "call 4", 3),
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


def slot(fixture):
    """The preflight waits for a slot that still works, and refuses another window."""
    props = dict(build_info="b1-" + p.SERVER, chat_template="", model_path="m.gguf")
    pause, template, run.time.sleep, p.TEMPLATE = run.time.sleep, p.TEMPLATE, lambda _: None, h.sha(b"")
    try:
        for window, busy, good in ((p.WINDOW, 3, True), (8192, 0, False)):
            server = scripted.serve("chat", [], window, props, busy)
            try:
                run.preflight(f"http://127.0.0.1:{server.server_port}", "m.gguf")
                need(good and server.looks == busy + 1, "the slot was not waited for")
            except RuntimeError as error:
                need(not good and "one slot" in str(error), str(error))
            finally:
                server.shutdown()
    finally:
        run.time.sleep, p.TEMPLATE = pause, template


def check(out, fixture, client):
    guard()
    slot(fixture)
    print("ok guard, late 404, wait for an idle slot")
    folder, known = out / "stage0", scenes(fixture)
    need(not folder.exists(), f"{folder} exists")

    def one(job):
        name, api, arm = job
        calls, visible, exact, finished, wrong, reply = known[name]
        server = scripted.serve(api, calls, p.WINDOW)
        try:
            result = p.attempt(folder / name, fixture, f"http://127.0.0.1:{server.server_port}", client, api, 901, arm)
        finally:
            server.shutdown()
        if "error" in result:
            return job, [result["error"]]
        said = result["first_wrong"]
        tests = dict(visible=result["visible"]["both"] == visible, exact=result["file_exact"] == exact, finished=result["finished_properly"] == finished,
                     reply=result["first_exact_reply"] == reply, graded=result["graded"], guard=result["guard_stop"] == ("guard" in name),
                     wrong=(said or "").startswith(wrong) if wrong else said is None, memory=result["memory"]["client_mib"])
        return job, [f"{test}: {json.dumps(result.get(test))}" for test, ok in tests.items() if not ok]
    with cf.ThreadPoolExecutor(4) as lanes:
        rows = list(lanes.map(one, [(name, api, arm) for name in known for api in h.ENDPOINTS for arm in p.ARMS]))
    for job, bad in rows:
        print("ok  " if not bad else "FAIL", *job, *bad)
    good = sum(not bad for _, bad in rows)
    print(good, "of", len(rows))
    return 0 if good == len(rows) else 1
