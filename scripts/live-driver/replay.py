"""Replay recorded requests with today's wording and with proposed wording. One reply per case and sampling value.

Needs Python and a running model server on this machine. It changes no file outside --out.
    python3 replay.py --values 902 903 --out replay.jsonl
A case that already has a result in --out is skipped, so a stopped run can go on."""
import argparse
import hashlib
import json
import time
import urllib.request
from pathlib import Path

CASES = Path(__file__).with_name("replay-cases.json")
SOURCE = Path(__file__).with_name("replay-patch.rs.txt")


def renames_only(old, new):
    """The edit fits the file once and changes nothing but the name on line 39, line 48 or both."""
    source = SOURCE.read_bytes().decode().replace("\r\n", "\n")
    if old == new or source.count(old) != 1:
        return False
    before, after = source.split("\n"), source.replace(old, new).split("\n")
    return len(before) == len(after) and all(
        a == b or line in (39, 48) and b == a.replace("had_end", "ended") for line, (a, b) in enumerate(zip(before, after), 1))


def right_but_apart(calls):
    """One edit renames line 39 and line 48 correctly, but joins them although other lines lie between."""
    if len(calls) != 1 or calls[0]["name"] != "edit_file" or calls[0]["input"].get("path") != "src/tools/operator/patch.rs":
        return False
    old, new = (calls[0]["input"].get(name, "").split("\n") for name in ("old_str", "new_str"))
    source, at = SOURCE.read_bytes().decode().replace("\r\n", "\n").split("\n"), 0
    if len(old) != len(new) or old == new:
        return False
    for before, after in zip(old, new):
        places = [n for n, line in enumerate(source) if n >= at and line == before]
        if len(places) != 1 or not (before == after or places[0] in (38, 47) and after == before.replace("had_end", "ended")):
            return False
        at = places[0] + 1
    return True


def grade(wanted, calls):
    """`right_edit`: line 48 of patch.rs is renamed and nothing else. `moves_on`: no edit goes to the two finished files.
    `right_rename`: every call is an edit of patch.rs that only renames."""
    edits = [call["input"] for call in calls if call["name"] == "edit_file"]
    if wanted == "right_rename":
        return bool(edits) and len(calls) == len(edits) and all(
            edit.get("path") == "src/tools/operator/patch.rs" and renames_only(edit.get("old_str", ""), edit.get("new_str", "")) for edit in edits)
    if wanted == "right_edit":
        return len(calls) == len(edits) == 1 and edits[0].get("path") == "src/tools/operator/patch.rs" \
            and "!had_end" in edits[0].get("old_str", "") and edits[0]["old_str"].replace("!had_end", "!ended") == edits[0].get("new_str")
    return bool(calls) and all(edit.get("path") == "src/tools/operator/patch.rs" for edit in edits)


def ask(url, request, value, limit):
    """The Messages route of the server takes the sampling value from `extra_params`."""
    body = dict(request, stream=False, extra_params=dict(seed=value))
    head = {"content-type": "application/json"}
    with urllib.request.urlopen(urllib.request.Request(url + "/v1/messages", json.dumps(body).encode(), head), timeout=limit) as reply:
        return json.load(reply)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--port", type=int, default=8080)
    parser.add_argument("--values", type=int, nargs="+", required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--only", default="", help="cases whose name starts with this text")
    parser.add_argument("--limit", type=int, default=900, help="seconds for one reply")
    args = parser.parse_args()
    raw = CASES.read_bytes()
    cases, digest = json.loads(raw), hashlib.sha256(raw).hexdigest()
    done = {(row["case"], row["value"]) for row in map(json.loads, args.out.read_text(encoding="utf-8").splitlines())} if args.out.exists() else set()
    with args.out.open("a", encoding="utf-8") as out:
        for value in args.values:
            for case in cases:
                if (case["name"], value) in done or not case["name"].startswith(args.only):
                    continue
                start = time.time()
                reply = ask(f"http://127.0.0.1:{args.port}", case["request"], value, args.limit)
                calls = [block for block in reply["content"] if block["type"] == "tool_use"]
                row = dict(case=case["name"], value=value, wanted=case["wanted"], good=grade(case["wanted"], calls), apart=right_but_apart(calls), seconds=round(time.time() - start, 1),
                           stop=reply.get("stop_reason"), usage=reply.get("usage"), content=reply["content"], cases_sha256=digest)
                print(json.dumps(row), file=out, flush=True)
                print(value, "good" if row["good"] else "right but apart" if row["apart"] else "not good", row["seconds"], case["name"], [call["name"] for call in calls], flush=True)


if __name__ == "__main__":
    main()
