"""One recorded request, two wordings of its last notice. It answers one question for one edit ID (ADR-056).

Edit ID: 7a410b29ca21279145bb831cccc9016275bbc3d837cb2d21cf79f5912de559dc + task-edit/1/tx_15_0001
File and rename: src/tools/operator/patch.rs, had_end to ended. Recorded client: 04180531. Corrected notice: 69ae019c.
Question: does a notice with whole lines or line numbers stop edits whose old text is not in the file?

    python3 replay_notice.py --request round-14/request.json --values 901 902 --out host.jsonl
Needs Python and a running model server on this machine. It sends requests only and changes no file outside --out.
It stops at --minutes or --tokens. A pair that already has both results in --out is skipped."""
import argparse
import hashlib
import json
import time
from pathlib import Path

import replay

REQUEST = "c1d744176daa8bf5da957de4ed7b6461b843a4af77f95aac2061f51b3ac34ba8"
PATCH = "src/tools/operator/patch.rs"
HEAD = f"""Updated snippet in src/tools/pages.rs at line 304.
Next, in {PATCH}: rename had_end to ended in these lines, one line per edit:
"""
READ = f"\nRead {PATCH} with read_file before editing."
RECORDED = HEAD + "39:     let had_end = old.last().is_none_…\n48: … next, mut open_end) = (0, !had_end);" + READ
CORRECTED = HEAD + "39\n48:     let (mut next, mut open_end) = (0, !had_end);" + READ


def grade(calls):
    """What the first reply does. An unusable edit has old text that is not in the file once, or a wrong change."""
    if not calls:
        return "no call"
    name, given = calls[0]["name"], calls[0]["input"]
    if name in ("read_file", "search_files") and given.get("path") == PATCH:
        return "looks first"
    if name == "edit_file" and given.get("path") == PATCH:
        return "right edit" if replay.renames_only(given.get("old_str", ""), given.get("new_str", "")) else "unusable edit"
    return "other"


def swap(node, text):
    """Replaces the recorded notice in every string and returns the new value and how often it was there."""
    if isinstance(node, str):
        return node.replace(RECORDED, text), node.count(RECORDED)
    if isinstance(node, dict):
        parts = {key: swap(value, text) for key, value in node.items()}
        return {key: value for key, (value, _) in parts.items()}, sum(count for _, count in parts.values())
    if isinstance(node, list):
        parts = [swap(value, text) for value in node]
        return [value for value, _ in parts], sum(count for _, count in parts)
    return node, 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--request", type=Path, required=True)
    parser.add_argument("--sha256", default=REQUEST)
    parser.add_argument("--port", type=int, default=8080)
    parser.add_argument("--values", type=int, nargs="+", required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--minutes", type=float, default=17)
    parser.add_argument("--tokens", type=int, default=55000)
    parser.add_argument("--check", action="store_true", help="check the input and send nothing")
    args = parser.parse_args()
    raw = args.request.read_bytes()
    if hashlib.sha256(raw).hexdigest() != args.sha256:
        raise SystemExit("This is not the recorded request.")
    arms = {}
    for arm, text in (("recorded", RECORDED), ("corrected", CORRECTED)):
        arms[arm], count = swap(json.loads(raw), text)
        if count != 1:
            raise SystemExit(f"The recorded notice is in the request {count} times, not once.")
    print("input ok, notices of", len(RECORDED), "and", len(CORRECTED), "characters", flush=True)
    if args.check:
        return
    rows = [json.loads(line) for line in args.out.read_text(encoding="utf-8").splitlines()] if args.out.exists() else []
    done, tokens, seconds = {(r["arm"], r["value"]) for r in rows}, sum(r["tokens"] for r in rows), sum(r["seconds"] for r in rows)
    largest = max((r["tokens"] for r in rows), default=4096)
    with args.out.open("a", encoding="utf-8") as out:
        for at, value in enumerate(args.values):
            for arm in ("recorded", "corrected") if at % 2 == 0 else ("corrected", "recorded"):
                if (arm, value) in done:
                    continue
                if tokens + largest > args.tokens or seconds >= args.minutes * 60:
                    print(f"limit reached: {tokens} tokens, {seconds / 60:.1f} minutes")
                    return
                start = time.time()
                reply = replay.ask(f"http://127.0.0.1:{args.port}", arms[arm], value, max(1, args.minutes * 60 - seconds))
                used, spent = reply["usage"], round(time.time() - start, 1)
                count = sum(used.get(name) or 0 for name in ("input_tokens", "cache_read_input_tokens", "output_tokens"))
                calls = [block for block in reply["content"] if block["type"] == "tool_use"]
                row = dict(arm=arm, value=value, result=grade(calls), seconds=spent, tokens=count, stop=reply.get("stop_reason"), usage=used, content=reply["content"])
                print(json.dumps(row), file=out, flush=True)
                tokens, seconds, largest = tokens + count, seconds + spent, max(largest, count)
                print(value, arm, row["result"], spent, flush=True)
    print(f"finished: {tokens} tokens, {seconds / 60:.1f} minutes")


if __name__ == "__main__":
    main()
