#!/usr/bin/env python3
"""Research tool. Reads the timing lines of a props server log (-lv 4). Not part of the program.

requests.py reduce SERVER_LOG > timing.txt
requests.py table timing.txt [run.json]

run.json may hold {"ended": "timed out", "peak_mib": 13312}. A value that was not measured
is shown as "unavailable". The table fails when a request has no number or appears twice.
"""
import json
import re
import sys

KEEP = re.compile(
    r"new prompt, n_ctx_slot|cached n_tokens =|prompt eval time =|\|\s+eval time =|stop processing: n_tokens"
)
NONE = "unavailable"


def number(pattern, text, kind=int):
    found = re.search(pattern, text)
    return kind(found[1]) if found else None


def requests(text):
    end = None
    seen = set()
    for part in re.split(r"(?m)^(?=[^\n]*new prompt, n_ctx_slot)", text)[1:]:
        task = number(r"\| task (\d+) \|", part)
        prompt = number(r"task\.n_tokens = (\d+)", part)
        if task is None or prompt is None or task in seen:
            sys.exit(f"request without number or seen twice: {part[:120]}")
        seen.add(task)
        reused = number(r"cached n_tokens = (\d+)", part)
        after = number(r"stop processing: n_tokens = (\d+)", part)
        yield {
            "task": task,
            "window": number(r"n_ctx_slot = (\d+)", part),
            "prompt": prompt,
            "reused": reused,
            "read": None if reused is None else prompt - reused,
            "lost": None if None in (end, reused) else max(0, end - reused),
            "read_ms": number(r"prompt eval time =\s+([\d.]+) ms", part, float),
            "generated": number(r"\|\s+eval time =\s+[\d.]+ ms /\s+(\d+)", part),
            "generated_ms": number(r"\|\s+eval time =\s+([\d.]+) ms", part, float),
            "cut": number(r"truncated = (\d)", part),
            "end": after,
        }
        end = after


def show(value, scale=None):
    if value is None:
        return NONE
    return f"{value / scale:.1f}" if scale else f"{value:,}"


def table(rows, run):
    print("| Request | Prompt | Reused | Read | Lost | Reading, s | Generated | Generating, s | Left | Ended |")
    print("| ---: " * 9 + "| --- |")
    for index, r in enumerate(rows, 1):
        share = "" if r["reused"] is None else f", {100 * r['reused'] / r['prompt']:.1f}%"
        left = None if r["end"] is None else r["window"] - r["end"]
        ended = {None: "stopped by the run", 0: "by the model", 1: "window full"}[r["cut"]]
        print(
            f"| {index} | {show(r['prompt'])} | {show(r['reused'])}{share} | {show(r['read'])} "
            f"| {show(r['lost']) if index > 1 else '-'} | {show(r['read_ms'], 1000)} | {show(r['generated'])} "
            f"| {show(r['generated_ms'], 1000)} | {show(left)} | {ended} |"
        )
    print(f"\nRequests: {len(rows)}. Window: {show(rows[0]['window'])}. Peak resident memory: ", end="")
    print(f"{show(run.get('peak_mib'))} MiB. Run ended: {run.get('ended', NONE)}.")


if __name__ == "__main__":
    if len(sys.argv) < 3 or sys.argv[1] not in ("reduce", "table"):
        sys.exit(__doc__)
    text = open(sys.argv[2], errors="replace").read()
    if sys.argv[1] == "reduce":
        print("\n".join(line for line in text.splitlines() if KEEP.search(line)))
    else:
        info = json.load(open(sys.argv[3])) if len(sys.argv) > 3 else {}
        table(list(requests(text)), info)
