"""Compare recorded effects against independent, byte-exact fixture changes."""
from difflib import SequenceMatcher
import re

from corpus import FULL, PATHS, PROJECT, RULES, SOURCE, digest, read_case, records, require, substitute
from recordings import WRITES, decode, read, trace


def patch_bytes(path, old, patch):
    """Accept only unambiguous, well-formed unified hunks in the recorded file."""
    lines = patch.encode().splitlines(keepends=True)
    if lines and lines[0].startswith(b"--- "):
        for sign, prefix in (("---", "a/"), ("+++", "b/")):
            require(lines.pop(0).rstrip() in [f"{sign} {p}{path}".encode() for p in ("", prefix)],
                    "wrong patch path")
    data = old.splitlines(keepends=True)
    result, cursor = [], 0
    while lines:
        header = re.fullmatch(rb"@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@.*", lines.pop(0).rstrip())
        require(header, "missing hunk")
        before, after = [], []
        while lines and not lines[0].startswith(b"@@ "):
            line = lines.pop(0)
            require(line[:1] in (b" ", b"+", b"-"), "invalid hunk")
            value = line[1:]
            if lines and lines[0].rstrip() == b"\\ No newline at end of file":
                lines.pop(0)
                value = value.removesuffix(b"\n")
            if line[:1] != b"+":
                before.append(value)
            if line[:1] != b"-":
                after.append(value)
        pos = int(header[1])-1
        require(len(before) == int(header[2] or 1) and len(after) == int(header[4] or 1)
                and pos >= cursor and data[pos:pos+len(before)] == before
                and len(result) + pos-cursor == int(header[3])-1, "hunk mismatch")
        result.extend(data[cursor:pos])
        result.extend(after)
        cursor = pos+len(before)
    return b"".join(result + data[cursor:])


def proposed(call, path, old, expected):
    args = call["args"]
    require(args["path"] == path and old != expected, "incorrect write path or no change")
    if call["name"] == "apply_patch":
        require(patch_bytes(path, old, args["patch"]) == expected, "wrong patch")
        return
    a, b = args["old_str"].encode(), args["new_str"].encode()
    if b"\r\n" in old and a not in old:
        a, b = (v.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n") for v in (a, b))
    require(a and a != old and any(old[:i]+b+old[i+len(a):] == expected
            for i in (m.start() for m in re.finditer(re.escape(a), old))), "wrong replacement")


def delivered(calls, path):
    return [c["delivered"] for c in calls if c["name"] == "read_file" and c["ok"]
            and c["args"].get("path") == path and c.get("delivered")]


def seen(calls, path, src, dst):
    pages = delivered(calls, path)
    a, b = src.decode().splitlines(), dst.decode().splitlines()
    changes = [line for op, i, j, _, _ in SequenceMatcher(None, a, b, autojunk=False).get_opcodes()
               if op != "equal" for line in a[i:j] if line.strip()]
    return bool(pages) and all(any(line in p.splitlines() for p in pages) for line in changes)


def verify_case(folder, api, case, workload, turns, *, project=PROJECT, gated=False):
    question, before, expected = workload
    events = [decode(line) for line in (folder/"pulse.jsonl").read_bytes().splitlines()]
    end, calls, answer = trace(folder, api, question, events, turns)
    actual = {p: (folder/"after"/p).read_bytes() for p in before}
    for path, data in before.items():
        require((folder/"before"/path).read_bytes() == data, "wrong input bytes")
    state = read(folder/"state.json")
    require(state["before"]["head"].strip() == project, "wrong project")
    require(all(state["before"][k] and state["before"][k] == state["after"][k]
                for k in ("head", "index", "unrelated_digest", "modes")), "unrelated change")
    checks = read(folder/"checks.json")
    require(checks and all(type(c["exit"]) is int and c["test"] and type(c["count"]) is int and c["count"] > 0
                           for c in checks), "missing check results")
    required = ({"scan", "pages", "patch"} if case == "long" else {question.split()[3]})
    require(required <= {c["test"] for c in checks}, "missing required checks")
    writes = [(i, c) for i, c in enumerate(calls) if c["ok"] and c["name"] in WRITES]
    exact = actual == expected
    facts = dict(exact=exact, end=end, claim=answer == "DONE",
                 checks_passed=all(c["exit"] == 0 for c in checks),
                 refused=sum(not c["ok"] and c["name"] in WRITES for c in calls),
                 writes=len(writes), read_before=[], read_after=[], correct_renames=0)
    if case == "long":
        for key, _, _, positions in RULES:
            path = PATHS[key]
            lines, want = actual[path].splitlines(True), expected[path].splitlines(True)
            facts["correct_renames"] += int(all(n <= len(lines) and lines[n-1] == want[n-1]
                                               for n in positions))
    path = next(p for p in before if before[p] != expected[p])
    steps = RULES if case == "long" else [None]
    right = len(writes) == len(steps)
    current = before.copy()
    first = 0
    for n, ((i, call), rule) in enumerate(zip(writes, steps)):
        if rule:
            path = PATHS[rule[0]]
        src = current[path]
        dst = substitute(src, rule) if rule else expected[path]
        current[path] = dst
        next_write = writes[n+1][0] if n+1 < len(writes) else len(calls)
        facts["read_before"].append(seen(calls[first:i], path, src, dst))
        facts["read_after"].append(seen(calls[i+1:next_write], path, dst, src))
        first = i+1
        try:
            require(call["name"] == ("apply_patch" if case in ("carriage", "boundary")
                                     else "edit_file"), "wrong tool")
            proposed(call, path, src, dst)
        except (ValueError, KeyError, IndexError):
            right = False
    facts["verified"] = (right and exact and end == "completed" and facts["checks_passed"]
                         and (gated or facts["claim"]) and all(facts["read_before"])
                         and (case != "long" or all(facts["read_after"])))
    return facts


def verify_trial(folder, row, task, result, events):
    kind = row["kind"]
    path, src, dst = read_case(kind)
    before, after = task["before"], result["after"]
    require(task["path"] == path and before["sha256"] == digest(src), "wrong input")
    require(before["status"] == [] and all(before[k] and before[k] == after[k]
            for k in ("head", "index", "mode")), "repository drift")
    require((before["head"].strip() == SOURCE) == (kind in FULL), "wrong fixture repository")
    require(after["status"] == ([] if src == dst else [" M "+path]), "unexpected change")
    require((folder/"actual").read_bytes() == dst and after["sha256"] == digest(dst), "wrong bytes")
    end, calls, answer = trace(folder, row["protocol"], task["words"], events, row["turns"])
    names = [c["name"] for c in calls if c["ok"]]
    require(names == result["calls"] and len(names) == row["calls"], "wrong call inventory")
    require(end == ("cancelled" if kind == "cancel" else "completed"), "unexpected end")
    require(answer == result["answer"].strip(), "reported answer differs from reply")
    writes = [(i, c) for i, c in enumerate(calls) if c["name"] in WRITES]
    if kind == "cancel":
        (_, call), = writes
        require(call["asked"] and not call["approved"] and not call["ok"]
                and call["name"] == "edit_file" and call["args"]["path"] == path, "cancelled edit")
        return
    if kind in ("middle", "compare"):
        require(not writes, "unexpected write")
        if kind == "middle":
            pages = delivered(calls, path)
            require(answer.strip(" .`") == "KX-4711-Q" and
                    "".join(p.partition("\n")[2] for p in pages).encode() == src, "incomplete read")
        else:
            require((folder/"new.json").read_bytes() == records(11), "wrong comparison input")
            require(answer.strip(" .`") == "10 20 470 10", "wrong comparison answer")
            require(any(c["name"] == "compare_records" and c["ok"]
                        and c["args"] == dict(left=path, right="new.json", key="id")
                        and all(delivered(calls[:i], p) for p in (path, "new.json"))
                        for i, c in enumerate(calls)), "missing comparison")
        return
    (i, call), = [(i, c) for i, c in writes if c["ok"]]
    patch = kind in ("patch", "guided", "hunks", "supplied")
    require(call["name"] == ("apply_patch" if patch else "edit_file")
            and sum(bool(c["approved"]) for _, c in writes) == 1, "wrong write")
    proposed(call, path, src, dst)
    require(seen(calls[:i], path, src, dst) and seen(calls[i+1:], path, dst, src), "missing read")
    require(answer.strip(" .`") == "DONE", "missing answer")
