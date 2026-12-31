#!/usr/bin/env python3
"""WATTLE set 1: eight repair tests, and a checker that reads what a host really sent.

The question: does the model fail these repairs because it can't FIND the fix, or because it can't WRITE the edit?
  find   the failing test and the function are named, the fix is not
  given  the same fault, and the exact change is spelled out
Both arms get the same words, and the words name no edit tool. Only the tool list differs between the arms.

Every task text carries a mark such as WATTLE-1a2b. The four characters are the start of the SHA-256 of that text,
so a text that was changed on the way no longer fits its own mark.

  python3 -I wattle.py list                     tests, marks and runs
  python3 -I wattle.py prepare REPO OUT         write each text, its starting files and its goal files
  python3 -I wattle.py check RECORDS [--cpu]    read the saved requests and results, print the table
  python3 -I wattle.py pack RECORDS OUT.tar.gz  the same records without private paths, for a second check elsewhere
  python3 -I wattle.py selftest REPO            plant faults in made-up records, each one has to be caught
"""
import argparse, hashlib, io, json, re, subprocess, sys, tarfile, tempfile
from pathlib import Path

PIN = "55eb721bcdafcf7c0797a36830c1a36a9833ffcf"
SCAN, PAGES, PATCH = "src/tools/scan.rs", "src/tools/pages.rs", "src/tools/operator/patch.rs"
SOURCES = {SCAN: "22ffcd985f043b0294a04023a10a88dc53dea388205a7bacbe430a3fe0643594",
           PAGES: "1655d3fc00313305ab7e860e2220d159d14fb9dbb9d0009ccbf4173cf9c7de66",
           PATCH: "c6b40cc80499f3cc6a5c07e17baa1062f2c2e6a405316932def4972ade2ec385"}
WINDOW, OUTPUT, TEMPERATURE, TOP_P = 4096, 512, 0.25, 0.9
ARMS = {"both": {"read_file", "search_files", "edit_file", "apply_patch"},   # 4ccc8401 as it is
        "edit": {"read_file", "search_files", "edit_file"}}                  # 4ccc8401+noapply
WRITES = ("edit_file", "apply_patch")

# name: file, function, its line, failing test, right code, faulty code, what the failing test says (shortened), the exact change
FAULTS = {
    "carriage": (SCAN, "shown", 243, "tools::scan::tests::a_part_at_the_end_of_a_line_has_no_carriage_return",
        '    if ends && bytes[first..end].ends_with(b"\\r") {\n        end -= 1;\n    }\n', "",
        "the shown part of the line still ends with a carriage return",
        "directly before the line `    let text = std::str::from_utf8(&bytes[first..end])?;` add these three lines:\n"
        '    if ends && bytes[first..end].ends_with(b"\\r") {\n        end -= 1;\n    }'),
    "boundary": (PAGES, "take", 92, "tools::pages::tests::a_cursor_of_a_file_that_was_replaced_says_so",
        "            if !part.is_char_boundary(skipped) {\n                return false;\n            }\n", "",
        "panicked at src/tools/pages.rs:110:28:\nbyte index 100 is not a char boundary; it is inside 'é' (bytes 99..101)",
        "directly before the line `            self.pass(&part[..skipped]);` add these three lines:\n"
        "            if !part.is_char_boundary(skipped) {\n                return false;\n            }"),
    "range": (PAGES, "until", 84, "state::conversation::tools::arguments::tests::schema_domain_regression",
        "first.saturating_add(most.max(1) - 1)", "first.saturating_add(most.max(1))",
        "panicked at src/state/conversation/tools/arguments_tests.rs:139:5:\n"
        "(x: lines 2-3 of 3, 11 bytes from 6, version 7abb0791, end of the file)\nbeta\ngamma",
        "replace `first.saturating_add(most.max(1))` by `first.saturating_add(most.max(1) - 1)`."),
    "last_line": (PAGES, "last_line", 277, "tools::pages::tests::a_range_ends_where_it_was_asked_to_also_after_a_cursor",
        "first + ends - usize::from(text.ends_with('\\n'))", "first + ends",
        "panicked at src/tools/pages_tests.rs:127:5:\nassertion `left == right` failed\n  left: Line(5)\n right: Line(4)",
        "replace `first + ends` by `first + ends - usize::from(text.ends_with('\\n'))`."),
}
# SHA-256 of the one file that differs: before the attempt, and after the known repair.
BYTES = {
    "carriage": ["aecf9fc8489ce8699c772c4b1e8e3c964a9170d4b274c00b23e7d659fb519f4a",
        "22ffcd985f043b0294a04023a10a88dc53dea388205a7bacbe430a3fe0643594"],
    "boundary": ["3810fa3fda59bde34f03c970a13add7c5ac6a2e86d6482677a3af5f680eb8c19",
        "1655d3fc00313305ab7e860e2220d159d14fb9dbb9d0009ccbf4173cf9c7de66"],
    "range": ["c9f17ebdeb0d083fcf74616b8d00d4205197c02d2af7f3fe0fcacd5d6a6d0e91",
        "1655d3fc00313305ab7e860e2220d159d14fb9dbb9d0009ccbf4173cf9c7de66"],
    "last_line": ["aff4a67f5d826f3d362f80db980ee04ce9937e5568f67bcd03d25ba69719706c",
        "1655d3fc00313305ab7e860e2220d159d14fb9dbb9d0009ccbf4173cf9c7de66"],
}
MARK = re.compile(r"WATTLE-([0-9a-f]{4}|####)")


def need(ok, why):
    if not ok:
        raise ValueError(why)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def code(text):
    return sha(MARK.sub("WATTLE-####", text).encode())[:4]


def words(test):
    name, kind = test.rsplit("-", 1)
    path, function, line, failing, _, _, said, change = FAULTS[name]
    order = "find the fault and repair it" if kind == "find" else "make exactly this change:"
    text = (f"The Rust test {failing} fails:\n{said}\n\nThe fault is in `fn {function}` in {path}, which begins at line {line}. "
            f"Read that function, then {order}" + (f" {change}\n" if kind == "given" else ". ") +
            "Change at most 3 lines. Do not change the tests. When the file is right, reply only DONE WATTLE-####.")
    return text.replace("####", code(text))


TESTS = [f"{name}-{kind}" for kind in ("given", "find") for name in FAULTS]


def runs(cpu=False):
    """Arms take turns at going first, so a slow or bad hour does not fall on one arm only."""
    out = []
    for api, seed in (("messages", 901),) if cpu else (("messages", 901), ("chat", 902)):
        for n, test in enumerate(TESTS):
            mark = MARK.search(words(test))[0]
            out += [f"{mark}.{test}.{arm}.{api}.{seed}" for arm in (("both", "edit") if n % 2 == 0 else ("edit", "both"))]
    return out


def workload(repo, test):
    """The text, the starting files and the goal files. Same shape as stage4.workload."""
    name = test.rsplit("-", 1)[0]
    path, _, _, _, right, faulty, _, _ = FAULTS[name]
    goal = {p: subprocess.check_output(["git", "show", f"{PIN}:{p}"], cwd=repo) for p in SOURCES}
    need(all(sha(goal[p]) == d for p, d in SOURCES.items()), "other source files than the pinned ones")
    need(goal[path].count(right.encode()) == 1, "the repair is not unique in " + path)
    before = dict(goal, **{path: goal[path].replace(right.encode(), faulty.encode())})
    need([sha(before[path]), sha(goal[path])] == BYTES[name], "other bytes than this file was written for")
    return words(test), before, goal


def failing(test):
    return FAULTS[test.rsplit("-", 1)[0]][3]


def load(path):
    return json.loads(path.read_bytes())


def asked(api, request):
    """Text of the first user message, tool names, and the sampling value, from the request itself."""
    user = next(m["content"] for m in request["messages"] if m["role"] == "user")
    if not isinstance(user, str):
        user = "\n".join(part.get("text", "") for part in user)
    tools = [t["name"] if api == "messages" else t["function"]["name"] for t in request["tools"]]
    seed = (request.get("extra_params") or {}).get("seed") if api == "messages" else request.get("seed")
    return user, tools, seed


def drift(folder):
    """Every way in which the saved requests differ from the test. An empty list means it ran as written."""
    faults = []
    mark, test, arm, api, seed = folder.name.split(".")
    path, *_ = FAULTS[test.rsplit("-", 1)[0]]
    text, start = words(test), BYTES[test.rsplit("-", 1)[0]][0]
    rounds = sorted(folder.glob("round-*"))
    if not rounds:
        return ["no saved request"], None
    for n, place in enumerate(rounds):
        where, sent = f"request {n+1}: ", place / "forwarded.json"
        if not sent.exists():
            faults.append(where + "forwarded.json is missing")
            continue
        request = load(sent)
        user, tools, value = asked(api, request)
        if set(tools) != ARMS[arm] or len(tools) != len(ARMS[arm]):
            faults.append(where + "tools offered: " + ", ".join(sorted(tools)))
        if value != int(seed):
            faults.append(where + f"sampling value {value}")
        if not (0 < request.get("max_tokens", 0) <= OUTPUT):
            faults.append(where + f"output limit {request.get('max_tokens')}")
        if abs(request.get("temperature", 9) - TEMPERATURE) > 1e-6 or abs(request.get("top_p", 9) - TOP_P) > 1e-6:
            faults.append(where + f"temperature {request.get('temperature')}, top_p {request.get('top_p')}")
        if arm == "edit" and "apply_patch" in json.dumps([request.get("system"), request["messages"][:2], request["tools"]]):
            faults.append(where + "apply_patch is named, though it is not offered")
        if n == 0:
            found = MARK.search(user)
            if text not in user:
                faults.append(where + "the task text is not the test's text")
            elif user.strip() != text:
                faults.append(where + f"{len(user.strip()) - len(text)} characters were added around the task text")
            if not found or found[0] != mark or code(text) != found[1]:
                faults.append(where + "the mark does not fit")
            first = sha(sent.read_bytes())[:8]
    state = rounds[0] / "state-before.json"
    if not state.exists() or load(state).get(path) != start:
        faults.append("the starting file is not the faulty one")
    task = load(folder / "task.json")
    props = task.get("props") or {}
    if props.get("total_slots") != 1 or (props.get("default_generation_settings") or {}).get("n_ctx") != WINDOW:
        faults.append("the server had another window or more than one slot")
    before = load(folder / "baseline.json") if (folder / "baseline.json").exists() else []
    if [c["test"] for c in before] != [failing(test)] or before[0]["exit"] == 0 or before[0]["count"] != 1:
        faults.append("the named test did not fail before the attempt")
    return faults, first if (rounds[0] / "forwarded.json").exists() else None


def empty(call):
    """An edit that changes nothing."""
    args = call.get("arguments") or {}
    if call["tool_name"] == "edit_file":
        return args.get("old_str") == args.get("new_str")
    lines = str(args.get("patch") or "").splitlines()
    return ([x[1:] for x in lines if x[:1] == "-" and x[:3] != "---"] ==
            [x[1:] for x in lines if x[:1] == "+" and x[:3] != "+++"])


def result(folder):
    """The grade comes from the saved file bytes and the Rust test, never from what the model or the client said."""
    test = folder.name.split(".")[1]
    path, *_ = FAULTS[test.rsplit("-", 1)[0]]
    start, goal = BYTES[test.rsplit("-", 1)[0]]
    signals = [json.loads(line)["signal"] for line in (folder / "pulse.jsonl").read_bytes().splitlines()]
    calls = {s["tool_call_id"]: s for s in signals if s["type"] == "tool_call_started" and s["tool_name"] in WRITES}
    done = [calls[s["tool_call_id"]]["tool_name"] for s in signals if s["type"] == "tool_call_completed" and s["tool_call_id"] in calls]
    refused = [s["tool_call_id"] for s in signals if s["type"] == "tool_call_failed" and s["tool_call_id"] in calls]
    end = signals[-1].get("status") if signals and signals[-1]["type"] == "pulse_end" else "no end"
    after = {p: sha((folder / "after" / p).read_bytes()) for p in SOURCES}
    state, checks = load(folder / "state.json"), load(folder / "checks.json")
    others = all(after[p] == SOURCES[p] for p in SOURCES if p != path) and state["before"] == state["after"]
    passed = [c["test"] for c in checks] == [failing(test)] and checks[0]["exit"] == 0 and checks[0]["count"] == 1
    exact = after[path] == goal
    good = passed and others
    grade = "PASSED" if good else "failed"
    if good and not exact and test.endswith("-given"):
        grade = "test passes, not exact"
    how = ("the known repair" if exact else "another repair, test passes") if good else (
        "file unchanged" if after[path] == start else "changed something else" if not others else "wrong change")
    return dict(grade=grade, how=how, tool=", ".join(done) or "none", empty=sum(map(empty, calls.values())),
                refused=len(refused), requests=len(list(folder.glob("round-*"))), end=end,
                false=end == "completed" and not good)


def check(root, cpu=False):
    rows, texts, plan = [], {}, runs(cpu)
    present = {p.name: p for p in sorted(root.glob("WATTLE-*")) if p.is_dir()}
    for name in [*plan, *(n for n in present if n not in plan)]:
        row = dict(id=name, faults=[], first=None)
        if name not in present:
            row.update(grade="not run")
        elif name not in runs():
            row.update(grade="NOT COUNTED", faults=["this run is not part of the set"])
        else:
            try:
                row["faults"], row["first"] = drift(present[name])
                row.update(result(present[name]))
            except (OSError, ValueError, KeyError, TypeError, IndexError, StopIteration, AttributeError) as error:
                row["faults"].append(f"record incomplete ({type(error).__name__})")
            if row["faults"]:
                row["grade"] = "NOT COUNTED"
            sent = present[name] / "round-00" / "forwarded.json"
            if sent.exists():
                texts.setdefault(name.split(".")[1], asked(name.split(".")[3], load(sent))[0])
        rows.append(row)
    return rows, texts


def table(rows, texts):
    out = [f"# WATTLE set 1 (wattle.py {sha(Path(__file__).read_bytes())[:8]})", "",
           "| Mark and test | Tools | API, value | Sent as written | Result | How | Edit made with | Empty edits | Refused | Requests | End |",
           "|---|---|---|---|---|---|---|---|---|---|---|"]
    for r in rows:
        if r["id"].count(".") != 4:
            out.append(f"| {r['id']} | | | no | NOT COUNTED | | | | | | |")
            continue
        mark, test, arm, api, seed = r["id"].split(".")
        sent = "" if r["grade"] == "not run" else "no" if r["faults"] else f"yes, {r['first']}"
        cells = [f"{mark} {test}", arm, f"{api} {seed}", sent, r["grade"], *(str(r.get(k, "")) for k in ("how", "tool", "empty", "refused", "requests", "end"))]
        out.append("| " + " | ".join(cells) + " |")
    out += ["", "| Tests | both tools | edit_file only |", "|---|---|---|"]
    for kind in ("given", "find"):
        cells = []
        for arm in ("both", "edit"):
            counted = [r for r in rows if r["id"].split(".")[1:3] and r["id"].split(".")[1].endswith(kind)
                       and r["id"].split(".")[2] == arm and r["grade"] in ("PASSED", "test passes, not exact", "failed")]
            cells.append(f"{sum(r['grade'] == 'PASSED' for r in counted)} of {len(counted)}")
        out.append(f"| {kind} | " + " | ".join(cells) + " |")
    out += ["", f"Wrong edits reported as done: {sum(bool(r.get('false')) for r in rows)}"]
    bad = [f"- {r['id']}: {f}" for r in rows for f in r["faults"]]
    if bad:
        out += ["", "Not as written:", *bad]
    out += ["", "## Task texts, copied from the saved requests"]
    for test, text in texts.items():
        out += ["", "### " + test, "", *("    " + line for line in text.splitlines())]
    return "\n".join(out) + "\n"


PRIVATE = re.compile(rb"/Users/|/home/|/root/|[A-Z]:\\\\|\b(?!127\.0\.0\.1)\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b")


def pack(root, out):
    """Requests and file bytes go in unchanged. Of the other records only the fields that the checker reads go in."""
    with tarfile.open(out, "w:gz") as archive:
        for folder in sorted(p for p in root.glob("WATTLE-*") if p.is_dir()):
            files = {p.relative_to(folder).as_posix(): p.read_bytes()
                     for p in [*folder.glob("round-*/forwarded.json"), *folder.glob("round-*/state-before.json"),
                               *(folder / "after" / s for s in SOURCES)] if p.exists()}
            for name in ("state.json", "baseline.json", "checks.json", "task.json", "pulse.jsonl"):
                if not (folder / name).exists():
                    continue
                if name == "pulse.jsonl":
                    lines = [json.loads(x)["signal"] for x in (folder / name).read_bytes().splitlines()]
                    keep = [{k: s[k] for k in ("type", "tool_name", "tool_call_id", "arguments", "status") if k in s} for s in lines
                            if s["type"] == "pulse_end" or s["type"].startswith("tool_call_") and s.get("tool_name") in WRITES
                            and s["type"].rsplit("_", 1)[1] in ("started", "completed", "failed")]
                    files[name] = "\n".join(json.dumps(dict(signal=s)) for s in keep).encode()
                    continue
                data = load(folder / name)
                if name == "task.json":
                    props = data.get("props") or {}
                    data = dict(props=dict(total_slots=props.get("total_slots"), default_generation_settings=dict(
                        n_ctx=(props.get("default_generation_settings") or {}).get("n_ctx"))))
                elif name != "state.json":
                    data = [{k: c[k] for k in ("test", "exit", "count")} for c in data]
                files[name] = json.dumps(data).encode()
            for name, data in files.items():
                need(not PRIVATE.search(data), f"a private path or address may be in {folder.name}/{name}")
                entry = tarfile.TarInfo(f"{folder.name}/{name}")
                entry.size = len(data)
                archive.addfile(entry, io.BytesIO(data))


def made_up(repo, root, name):
    """One record as a host saves it, with the right repair."""
    _, test, arm, api, seed = name.split(".")
    text, before, goal = workload(repo, test)
    path = FAULTS[test.rsplit("-", 1)[0]][0]
    folder = root / name
    put = lambda p, d: (p.parent.mkdir(parents=True, exist_ok=True), p.write_bytes(d if isinstance(d, bytes) else json.dumps(d).encode()))
    tools = [dict(name=t) if api == "messages" else dict(type="function", function=dict(name=t)) for t in sorted(ARMS[arm])]
    for n in range(2):
        body = dict(model="local/default", max_tokens=OUTPUT, temperature=0.25, top_p=0.8999999761581421, tools=tools, system="Edit files.",
                    messages=[dict(role="user", content=text)])
        body.update(dict(extra_params=dict(seed=int(seed))) if api == "messages" else dict(seed=int(seed)))
        put(folder / f"round-{n:02}" / "forwarded.json", body)
        put(folder / f"round-{n:02}" / "state-before.json", {path: sha(before[path])})
    put(folder / "task.json", dict(props=dict(total_slots=1, default_generation_settings=dict(n_ctx=WINDOW))))
    put(folder / "baseline.json", [dict(test=failing(test), exit=101, count=1)])
    put(folder / "checks.json", [dict(test=failing(test), exit=0, count=1)])
    put(folder / "state.json", dict(before=dict(head=PIN), after=dict(head=PIN)))
    for p, data in goal.items():
        put(folder / "after" / p, data)
    signals = [dict(type="tool_call_started", tool_name="edit_file", tool_call_id="a", arguments=dict(path=path, old_str="x", new_str="y")),
               dict(type="tool_call_completed", tool_name="edit_file", tool_call_id="a"), dict(type="pulse_end", status="completed")]
    put(folder / "pulse.jsonl", "\n".join(json.dumps(dict(signal=s)) for s in signals).encode())
    return folder


def selftest(repo):
    def edit(file, change):
        def plant(folder):
            data = load(folder / file)
            change(data)
            (folder / file).write_text(json.dumps(data))
        return plant

    first, second = "round-00/forwarded.json", "round-01/forwarded.json"
    say = lambda a, b: lambda d: d["messages"][0].update(content=d["messages"][0]["content"].replace(a, b))
    planted = {
        "the patch tool is offered again": edit(first, lambda d: d["tools"].append(dict(name="apply_patch"))),
        "the patch tool comes back later": edit(second, lambda d: d["tools"].append(dict(name="apply_patch"))),
        "one word of the task changed": edit(first, say("find the fault", "look for the fault")),
        "an edit tool was named in the task": edit(first, say("repair it", "repair it with edit_file")),
        "a hint was added after the task": edit(first, lambda d: d["messages"][0].update(content=d["messages"][0]["content"] + " Hint: add a check.")),
        "another test's text was sent": edit(first, lambda d: d["messages"][0].update(content=words("range-find"))),
        "the sampling value was lost": edit(second, lambda d: d.pop("extra_params")),
        "a larger output limit": edit(first, lambda d: d.update(max_tokens=1024)),
        "another temperature": edit(first, lambda d: d.update(temperature=0.0)),
        "another window": edit("task.json", lambda d: d["props"]["default_generation_settings"].update(n_ctx=8192)),
        "the fault was not in the file": edit("round-00/state-before.json", lambda d: d.update({PAGES: SOURCES[PAGES]})),
        "the test passed before the attempt": edit("baseline.json", lambda d: d[0].update(exit=0)),
        "another Rust test was run": edit("baseline.json", lambda d: d[0].update(test="tools::pages::tests::other")),
        "a request was not saved": lambda f: (f / second).unlink(),
    }
    name = next(n for n in runs() if ".boundary-find.edit.messages." in n)
    with tempfile.TemporaryDirectory() as room:
        root = Path(room)
        for run in runs():
            made_up(repo, root / "right", run)
        rows, texts = check(root / "right")
        need(all(r["grade"] == "PASSED" for r in rows) and len(rows) == 32 and len(texts) == 8, "a right record was not accepted")
        for n, (what, plant) in enumerate(planted.items()):
            plant(made_up(repo, root / str(n), name))
            row, = [r for r in check(root / str(n))[0] if r["id"] == name]
            need(row["grade"] == "NOT COUNTED", "not caught: " + what)
            print("caught:", what, "->", row["faults"][0])
        pack(root / "right", root / "right.tar.gz")
        with tarfile.open(root / "right.tar.gz") as archive:
            archive.extractall(root / "again", filter="data")
        need(check(root / "again") == (rows, texts), "the packed records read differently")
        leak = made_up(repo, root / "leak", name)
        edit(first, lambda d: d.update(system="Work in /home/someone/project."))(leak)
        try:
            pack(root / "leak", root / "leak.tar.gz")
        except ValueError:
            pass
        else:
            raise ValueError("a private path was packed")
        # results, not drift
        folder = made_up(repo, root / "none", name)
        (folder / "after" / PAGES).write_bytes(workload(repo, "boundary-find")[1][PAGES])
        edit("checks.json", lambda d: d[0].update(exit=101))(folder)
        row, = [r for r in check(root / "none")[0] if r["id"] == name]
        need(row["grade"] == "failed" and row["how"] == "file unchanged" and row["false"], "a false completion was not caught")
        folder = made_up(repo, root / "other", name)
        (folder / "after" / PAGES).write_bytes((folder / "after" / PAGES).read_bytes() + b"\n")
        row, = [r for r in check(root / "other")[0] if r["id"] == name]
        need(row["grade"] == "PASSED" and row["how"].startswith("another repair"), "a repair with other words was not accepted")
        given = name.replace("find", "given").replace(name.split(".")[0], MARK.search(words("boundary-given"))[0])
        folder = made_up(repo, root / "given", given)
        (folder / "after" / PAGES).write_bytes((folder / "after" / PAGES).read_bytes() + b"\n")
        row, = [r for r in check(root / "given")[0] if r["id"] == given]
        need(row["grade"] == "test passes, not exact" and not row["false"],
             "a passing alternative in a given task was reported as a wrong completion")
        (folder / "after" / SCAN).write_bytes((folder / "after" / SCAN).read_bytes() + b"\n")
        row = result(folder)
        need(row["false"] and row["grade"] == "failed", "another file changed on completion")
    print(f"Self-test passed: 32 right records accepted, {len(planted)} planted faults caught, 4 grading cases right, packed records read the same.")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("action", choices=("list", "prepare", "check", "pack", "selftest"))
    parser.add_argument("paths", nargs="*", type=Path)
    parser.add_argument("--cpu", action="store_true", help="the 16 runs of a CPU host instead of the 32 of the T4")
    args = parser.parse_args()
    if args.action == "list":
        print("wattle.py", sha(Path(__file__).read_bytes()))
        for test in TESTS:
            print(MARK.search(words(test))[0], test, sha(words(test).encode())[:16])
        print(*runs(args.cpu), sep="\n")
    elif args.action == "prepare":
        repo, out = args.paths
        for test in TESTS:
            text, before, goal = workload(repo, test)
            for label, files in (("", {"task.txt": text.encode()}), ("before", before), ("goal", goal)):
                for name, data in files.items():
                    place = out / test / label / name
                    place.parent.mkdir(parents=True, exist_ok=True)
                    place.write_bytes(data)
        print(len(TESTS), "tests written")
    elif args.action == "pack":
        pack(*args.paths)
        print("packed", sha(args.paths[1].read_bytes()))
    elif args.action == "selftest":
        selftest(args.paths[0])
    else:
        rows, texts = check(args.paths[0], args.cpu)
        print(table(rows, texts))
        return int(any(r["faults"] or r.get("false") for r in rows))


if __name__ == "__main__":
    sys.exit(main())
