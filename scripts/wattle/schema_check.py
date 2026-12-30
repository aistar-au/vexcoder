#!/usr/bin/env python3
"""Reads saved WATTLE records only. Were the tool schemas right, and did each call of the model fit its schema?

  python3 -I schema_check.py REPO RECORDS
"""
import json, re, subprocess, sys
from pathlib import Path

CLIENT = "4ccc8401"
TYPES = dict(string=str, integer=int, boolean=bool, object=dict, array=list)


def source(repo):
    """Name and input schema of each tool, from the client's own source."""
    text = subprocess.check_output(["git", "show", CLIENT + ":src/api/client/tools.rs"], cwd=repo, text=True)
    found = {}
    for m in re.finditer(r'"name": "(\w+)"', text):
        at = text.find('"input_schema":', m.end())
        following = text.find('"name": "', m.end())
        if at < 0 or 0 <= following < at or m[1] in found:
            continue
        try:
            found[m[1]] = json.JSONDecoder().raw_decode(re.sub(r",(\s*[}\]])", r"\1", text[at + 15:at + 6000]).lstrip())[0]
        except ValueError:
            continue
    return found


def offered(request):
    out = {}
    for t in request["tools"]:
        t = t.get("function", t)
        out[t["name"]] = t.get("input_schema", t.get("parameters"))
    return out


def faults(args, schema):
    if not isinstance(args, dict):
        return ["the arguments are no object"]
    out = [f"{k} is missing" for k in schema.get("required", []) if k not in args]
    known = schema.get("properties", {})
    for k, v in args.items():
        if k not in known:
            if schema.get("additionalProperties") is False:
                out.append(f"unknown field {k}")
            continue
        want = TYPES.get(known[k].get("type"))
        if want and (not isinstance(v, want) or want is int and isinstance(v, bool)):
            out.append(f"{k} is no {known[k]['type']}")
        elif isinstance(v, str) and len(v) < known[k].get("minLength", 0):
            out.append(f"{k} is empty")
        elif isinstance(v, int) and not known[k].get("minimum", v) <= v <= known[k].get("maximum", v):
            out.append(f"{k} is out of range")
    return out


def calls(messages):
    for m in messages:
        if m["role"] != "assistant":
            continue
        for c in m["content"] if isinstance(m.get("content"), list) else ():
            if c.get("type") == "tool_use":
                yield c["id"], c["name"], c["input"]
        for c in m.get("tool_calls") or ():
            try:
                yield c["id"], c["function"]["name"], json.loads(c["function"]["arguments"])
            except ValueError:
                yield c["id"], c["function"]["name"], None


def record(requests, truth=None):
    """Problems with the schemas that were sent, and with the calls that came back."""
    sent, seen, bad = [], {}, []
    for n, request in enumerate(requests, 1):
        tools = offered(request)
        for name, schema in tools.items():
            if truth is not None and schema != truth.get(name):
                sent.append(f"request {n}: the schema of {name} differs from the client's source")
        for key, name, args in calls(request["messages"]):
            if key not in seen:
                seen[key] = name
                why = faults(args, tools[name]) if name in tools else ["this tool was not offered"]
                bad += [f"{name}: {w}" for w in why]
    return sent, len(seen), bad


def main(repo, records):
    truth = source(repo)
    assert {"read_file", "search_files", "edit_file", "apply_patch"} <= set(truth), "tools not found in the source"
    print("| Mark, test and run | Schemas as in the source | Calls | Calls that fit their schema |\n|---|---|---|---|")
    notes = []
    for folder in sorted(Path(records).glob("WATTLE-*")):
        files = sorted(folder.glob("round-*/forwarded.json"))
        sent, count, bad = record([json.loads(f.read_bytes()) for f in files], truth)
        print(f"| {folder.name} | {'yes' if files and not sent else 'NO'} | {count} | {'all' if count and not bad else 'none made' if not count else 'NOT ALL'} |")
        notes += [f"- {folder.name}: {x}" for x in [*sent, *bad]]
    print("\n".join(["", *notes]) if notes else "\nNo schema problem found.")


if __name__ == "__main__":
    main(*sys.argv[1:3])
