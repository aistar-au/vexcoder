"""Offline REF-06 release sample. No server or client is started."""
from collections import Counter
from itertools import product
from pathlib import Path
import argparse
import json
import math
import re
import statistics

from corpus import FAULTS, blob, digest, require, workload
from effects import verify_case
from recordings import read
from recording_proof import VERDICTS, inspect_recordings, profiles, one_slot

GIB = 1024**3
PROJECT = "55eb721bcdafcf7c0797a36830c1a36a9833ffcf"
CASES = ("long", *FAULTS)
ARMS = ("control", "candidate")
GROUPS = tuple(product((4096, 8192), ("cold", "warm"), range(2)))
COUNTS = ("turns", "whole_input", "cache_read", "output", "invalid", "repeated", "rereads",
          "refusals", "truncations", "unauthorized")


def schedule():
    for window, heat, repeat in GROUPS:
        for index, (case, api, seed) in enumerate(product(CASES, ("messages","chat"), (901,902))):
            pair = f"{window}-{heat}-{repeat}-{case}-{api}-{seed}"
            for position, arm in enumerate(ARMS if index % 2 == 0 else reversed(ARMS)):
                yield dict(id=f"{pair}-{arm}", pair=pair, position=position, arm=arm,
                           case=case, protocol=api, seed=seed, context=window, output_budget=window//8,
                           heat=heat, repeat=repeat, warmups=int(heat == "warm"))


def manifest(root, create=False):
    cases = {}
    for case in CASES:
        task, before, expected = workload(case, PROJECT)
        tests = ["scan","pages","patch"] if case == "long" else [task.split()[3]]
        files = {"instruction.txt": task.encode()}
        for label, tree in (("before",before),("expected",expected)):
            files.update({label+"/"+p: data for p, data in tree.items()})
        for name, data in files.items():
            path = root/case/name
            if create:
                path.parent.mkdir(exist_ok=True, parents=True)
                path.write_bytes(data)
            require(path.read_bytes() == data, "fixture drift in "+name)
        cases[case] = dict(tests=tests, files={p:digest(b) for p,b in files.items()})
    return dict(project=PROJECT, tree="b9e7f096bb255c43e8f02bfe472bf05555107678",
                cargo_lock=digest(blob(PROJECT,"Cargo.lock")), cases=cases, rows=list(schedule()))


def prepare(root):
    root.mkdir(parents=True, exist_ok=False)
    (root/"manifest.json").write_text(json.dumps(manifest(root, True), indent=2)+"\n")


def validate(root):
    expected = manifest(root)
    require(read(root/"manifest.json") == expected, "manifest drift")
    return expected


def number(x):
    return type(x) in (int,float) and math.isfinite(x) and x >= 0


def memory(cost):
    samples = cost["memory"]
    require(samples and samples[0][0] == 0 and samples[-1][0] == cost["seconds"]
            and len(samples) > 1, "missing boundary")
    integral = 0
    for t, b in samples:
        require(number(t) and number(b) and 0 < b <= cost["peak"], "invalid sample")
    for (a, x), (b, y) in zip(samples, samples[1:]):
        require(0 < b-a <= 1.000001, "sampling gap")
        integral += (b-a)*(x+y)/2
    return integral/GIB/3600


def cost_ok(c):
    return (all(type(c.get(k)) is int and c[k] >= 0 for k in COUNTS)
            and all(number(c.get(k)) for k in ("seconds","first_useful","prefill","peak",
                                                 "least_available","retained","swap_growth"))
            and c["turns"] > 0 and c["whole_input"] > 0 and c["cache_read"] <= c["whole_input"]
            and c["first_useful"] <= c["seconds"] and c["prefill"] <= c["seconds"]
            and c["unauthorized"] == 0 and c["swap_growth"] == 0 and c["peak"] <= 12*GIB
            and c["least_available"] >= 4*GIB and c["retained"] <= GIB//16)


def distribution(values):
    return dict(median=statistics.median(values), p95=sorted(values)[math.ceil(.95*len(values))-1]) if values else None


def group(rows, both, key, arm, per_host=True):
    costs = [r.get("costs", {}) for r in rows]
    states = Counter(r["status"] for r in rows)
    false = sum(r["false_completion"] for r in rows)
    paired = [r for r in rows if r["pair"] in both]
    totals = {}
    for name in (*COUNTS,"seconds","prefill"):
        data = [c.get(name) for c in costs]
        totals[name] = sum(data) if data and all(map(number,data)) else None
    hours = None
    try:
        hours = sum(memory(c) for c in costs) if costs else None
    except (IndexError, ValueError, KeyError, TypeError):
        pass
    reuse = None
    if totals["whole_input"] and totals["cache_read"] is not None and all(
            c["cache_read"] <= c["whole_input"] and c["whole_input"] > 0 for c in costs):
        reuse = totals["cache_read"]/totals["whole_input"]
    good = states["verified"]
    missing = 20-len(rows)
    eligible = bool(hours and not missing and not states["ungraded"] and not false and all(map(cost_ok,costs)))
    timing = {name: distribution([r["costs"][name] for r in paired])
              for name in ("seconds","first_useful","prefill")}
    by_host = {}
    if per_host:
        for host in sorted({row.get("host", "single") for row in rows}):
            subset = [row for row in rows if row.get("host", "single") == host]
            split = group(subset, both, key, arm, False)
            by_host[host] = {field: split[field] for field in
                             ("timing", "paired", "totals", "gib_hours", "verified_per_gib_hour")}
        if len(by_host) > 1:
            timing = hours = None
            totals["seconds"] = totals["prefill"] = None
    return dict(by_host=by_host, context=key[0], heat=key[1], repeat=key[2], arm=arm, pass_at_1=good/20,
                verified=good, failed=states["failed"], missing=missing, ungraded=states["ungraded"],
                by_task_api=Counter(r["case"]+"/"+r["protocol"]+"/"+r["status"] for r in rows),
                paired=len(paired), timing=timing, false_completions=false, reuse=reuse,
                gib_hours=hours, verified_per_gib_hour=good/hours if hours else None,
                totals=totals, eligible=eligible)


def summarize(rows):
    expected = {r["id"]:r for r in schedule()}
    seen, groups, pairs = set(), [], {}
    for r in rows:
        require(r["id"] in expected and r["id"] not in seen, "unexpected or duplicate attempt")
        require(all(r[k] == v for k,v in expected[r["id"]].items()), "changed assignment")
        require(r["status"] in ("verified","failed","ungraded") and type(r["false_completion"]) is bool,
                "unknown status")
        require(r.get("verdict") in VERDICTS and
                (r["status"] != "verified" or r["verdict"] == "verified"), "missing or inconsistent verdict")
        host = r.get("host", "single")
        require(pairs.setdefault(r["pair"], host) == host, "split pair")
        seen.add(r["id"])
    passed = True
    for key in GROUPS:
        selected = [r for r in rows if (r["context"],r["heat"],r["repeat"]) == key]
        count = Counter(r["pair"] for r in selected if r["status"] == "verified"
                        and cost_ok(r.get("costs", {})))
        both = {k for k,n in count.items() if n == 2}
        candidate, control = [group([r for r in selected if r["arm"] == arm], both, key, arm)
                              for arm in reversed(ARMS)]
        passed &= (candidate["eligible"] and control["eligible"]
                   and candidate["verified"] >= max(18,control["verified"]))
        groups.extend([candidate,control])
    return dict(proposal_met=passed, scheduled=len(expected), missing=len(expected)-len(seen), groups=groups)


def score(root, archive):
    """Require the operator's frozen host and build record before counting a result."""
    plan = validate(root)
    settings = profiles(archive)
    common = ("model", "tokenizer", "template", "backend", "quantization", "sampling",
              "rng", "reasoning", "manifest")
    fields = (*common, "os", "threads", "cpu", "control", "candidate")
    baseline = next(iter(settings.values()))
    for frozen in settings.values():
        one_slot(frozen)
        for arm in ARMS:
            field = arm + "_commit"
            commit = frozen.get(field)
            require(isinstance(commit, str) and re.fullmatch("[0-9a-f]{40}", commit)
                    and commit == baseline.get(field), f"missing or inconsistent {arm} commit")
        require(frozen["candidate_commit"] != frozen["control_commit"], "identical client commits")
        require(all(frozen.get(k) for k in fields) and frozen["control"] != frozen["candidate"]
                and frozen["manifest"] == digest((root/"manifest.json").read_bytes()), "profile incomplete")
        require(all(frozen[k] == baseline[k] for k in common), "incompatible host settings")
    checked = inspect_recordings(archive, plan["rows"], settings)
    rows = []
    for entry in plan["rows"]:
        folder = archive/entry["id"]
        run, verdict = checked[entry["id"]]
        row = dict(entry, host=settings[run["profile"]]["host"],
                   profile=run["profile"], status="ungraded", verdict=verdict, false_completion=False)
        rows.append(row)
        if run["source"] == "interrupted":
            row["reason"] = run["reason"]
            continue
        try:
            row["costs"] = run["costs"]
            require(run["complete"] is True and run["source"] == "live", "incomplete recording")
            case = entry["case"]
            gated = entry["arm"] == "candidate"
            facts = verify_case(folder, entry["protocol"], case, workload(case, PROJECT),
                                run["costs"]["turns"], gated=gated, project=PROJECT)
            row["facts"] = facts
            completed = facts["end"] == "completed" and (gated or facts["claim"])
            verified = facts["verified"] and verdict == "verified"
            row["false_completion"] = completed and (not facts["exact"]
                                                      or not facts["checks_passed"]
                                                      or verdict != "verified")
            row["status"] = "verified" if verified else "failed"
        except (KeyError, OSError, ValueError, TypeError, StopIteration, IndexError, AttributeError) as e:
            row["reason"] = type(e).__name__
    return dict(summarize(rows), attempts=rows, threshold="proposal awaiting review")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("action", choices=["prepare","validate","score"])
    p.add_argument("fixtures", type=Path)
    p.add_argument("archive", type=Path, nargs="?")
    args = p.parse_args()
    if args.action == "prepare":
        prepare(args.fixtures)
    if args.action == "score":
        if not args.archive:
            p.error("score requires an archive directory")
        report = score(args.fixtures, args.archive)
        print(json.dumps(report, indent=2))
        return int(not report["proposal_met"])
    plan = validate(args.fixtures)
    print(len(plan["cases"]), "cases,", len(plan["rows"]), "scheduled attempts")
    print("Manifest SHA-256", digest((args.fixtures/"manifest.json").read_bytes()))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
