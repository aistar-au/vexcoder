"""Offline inventory and measurement checks for the separate #500 and #502 studies.

Read-only. Review host provenance and measurements separately.
"""
import argparse
from collections import Counter
from itertools import product
import json
import math
from pathlib import Path
import statistics
from repairs import APIS, coverage, repairs, digest
from recordings import decode, pulse, read
from effects import verify_trial
from measure import measure

SEEDS = dict(zip(
    "locate hint patch guided hunks supplied control rust repeated tabs crlf "
    "no_final_newline cancel middle compare".split(),
    [701,702,703,704,705,706,711,712,713,714,715,716,717,721,722], strict=True))
KEY = ("repeat", "kind", "protocol", "readers", "heat")


def plan():
    # Keep cold and warm adjacent. Match the order of matrix.py at 98ab5560.
    arms = list(product(("chat", "messages"), (1, 2)))
    for repeat in range(2):
        for i, (kind, seed) in enumerate(SEEDS.items()):
            start = (i + repeat) % len(arms)
            for api, readers in arms[start:] + arms[:start]:
                for heat in ("cold","warm"):
                    yield dict(repeat=repeat, kind=kind, protocol=api,
                               readers=readers, heat=heat, seed=seed)


def index(rows, fields):
    found = {}
    for row in rows:
        key = tuple(row[k] for k in fields)
        if any(type(v) not in (str,int) for v in key) or key in found:
            raise ValueError(f"invalid or repeated row {key}")
        found[key] = row
    return found


def positive(x):
    return type(x) in (int,float) and math.isfinite(x) and x > 0


def measured(row):
    # Never substitute the old driver duration, which included preparation.
    duration = row.get("submission_seconds")
    useful = row.get("first_useful_seconds")
    if not positive(duration) or not positive(useful) or useful > duration:
        return "interval"
    if not positive(row.get("turns")) or not positive(row.get("request_bytes")):
        return "request counts"
    if row.get("requests", {}).get("attempts") != row["turns"]:
        return "attempt count"
    for fields, names in [
        (row, ("bytes_scanned","os_disk_reads","retained_bytes","recovered_bytes","calls")),
        (row.get("requests",{}), ("fresh_input","cache_read","output")),
        (row.get("swap_delta_bytes",{}), ("into","out")),
    ]:
        for name in names:
            if type(fields.get(name)) is not int or fields[name] < 0:
                return "missing " + name
    if not all(positive(row.get("peak_tree_rss_bytes",{}).get(k)) for k in ("server","vex")):
        return "RSS"
    if not positive(row.get("least_available_bytes")) or row["least_available_bytes"] < 4*1024**3:
        return "memory reserve"
    if row["retained_bytes"] > 64*1024**2 or any(row["swap_delta_bytes"].values()):
        return "read or swap pressure"
    return None


def inspect(root, row):
    kind, api = row["kind"], row["protocol"]
    if row.get("seed") != SEEDS[kind]:
        return "wrong seed"
    if row.get("error") or row.get("fulfilled") is not True or row.get("false_success"):
        return "failed attempt"
    label = f"{SEEDS[kind]}-{kind}"
    base = root / f"repeat-{row['repeat']}" / label / f"{api}-{row['readers']}"
    trial = base / row["heat"] / label / api
    result, task = read(trial/"result.json"), read(trial/"task.json")
    if any(result[k] != row[k] for k in ("kind","seed","protocol","turns","request_bytes","fulfilled")):
        return "row differs from archive"
    if result.get("error") or result.get("false_success") or not result["grades"] or not all(
            grade is True for grade in result["grades"].values()):
        return "failed grade"
    events = [decode(line) for line in (trial/"pulse.jsonl").read_bytes().splitlines()]
    verify_trial(trial, row, task, result, events)
    sent = 0
    for n in range(result["turns"]):
        folder = trial/f"round-{n:02}"
        body = read(folder/"request.json")
        if not body.get("messages") or not (folder/"response.sse").stat().st_size:
            return "empty exchange"
        if (folder/"counted-error.txt").exists() or not positive(read(folder/"counted.json").get("input_tokens")):
            return "missing token count"
        sent += (folder/"request.json").stat().st_size
    if sent != row["request_bytes"]:
        return "request bytes"
    samples = trial/"samples.json"
    if samples.exists():
        row.update(measure(read(samples)))
    if problem := measured(row):
        return problem
    if not row.get("host") or not digest(row.get("profile_digest")) or not digest(row.get("fixture_digest")):
        return "missing comparison inputs"
    if row.get("context") != 4096 or row.get("preflight_fit") is not True or row.get("cpu_only") is not True:
        return "unconfirmed profile"
    return None


def matrix(root):
    expected = index(plan(), KEY)
    rows = index(read(root/"rows.json"), KEY)
    if rows.keys() - expected.keys():
        raise ValueError("unexpected rows")
    issues, times = {}, {}
    for key in expected:
        if key not in rows:
            issues[key] = "missing row"
            continue
        try:
            problem = inspect(root, rows[key])
        except (KeyError, TypeError, OSError, ValueError, StopIteration, IndexError, AttributeError, OverflowError) as exc:
            problem = f"incomplete evidence ({type(exc).__name__})"
        if problem:
            issues[key] = problem
        else:
            times[key] = rows[key]["submission_seconds"]
    # Group by protocol, heat and repeat. Do not combine different profiles.
    pairs = []
    for repeat,api,heat in product(range(2),APIS,("cold","warm")):
        deltas = []
        for kind in SEEDS:
            one,two = [(repeat,kind,api,n,heat) for n in (1,2)]
            if one in times and two in times:
                if any(rows[one][k]!=rows[two][k] for k in ("host","profile_digest","fixture_digest")):
                    issues[two]="different comparison inputs"
                    continue
                deltas.append(times[two]-times[one])
        pairs.append(dict(repeat=repeat,protocol=api,heat=heat,pairs=len(deltas),
                          median_delta_s=statistics.median(deltas) if deltas else None))
    return dict(rows=len(rows), exclusions=Counter(issues.values()),
                problems=[[*k,v] for k,v in issues.items()], provisional_pairs=pairs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("study", choices=("500","502"))
    parser.add_argument("archive", type=Path, nargs="?")
    args = parser.parse_args()
    if args.archive is None:
        print(json.dumps(list(plan() if args.study=="500" else repairs()),indent=2))
        return 0
    if args.study=="500":
        report = matrix(args.archive)
        incomplete = bool(report["problems"])
    else:
        report = coverage(read(args.archive), args.archive.parent)
        incomplete = bool(report["missing"] or report["ungraded"] or report["unsuccessful"])
    print(json.dumps(report,indent=2))
    return int(incomplete)


if __name__ == "__main__":
    raise SystemExit(main())
