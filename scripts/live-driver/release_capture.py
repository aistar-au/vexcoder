"""Boundary samples and immutable exchange inventories for REF-06."""
from contextlib import ExitStack
import json
from pathlib import Path
import threading
import time

from harness import need, put, sha, numbers


def group_sample(group, peaks=None):
    """Use a fresh cgroup containing the runner, client, validation and server."""
    def read(name):
        if peaks and name in peaks:
            handle = peaks[name]
            handle.seek(0)
            return int(handle.read())
        return int((group/name).read_text())
    info = Path("/proc/meminfo").read_text().splitlines()
    free = next(int(line.split()[1])*1024 for line in info if line.startswith("MemAvailable:"))
    return read("memory.current"), read("memory.peak"), read("memory.swap.peak"), free


class GroupSample:
    """Read each peak through the descriptor that started its measurement."""

    def __init__(self, group):
        self.group = group
        self.stack = ExitStack()
        self.peaks = {}

    def __enter__(self):
        with ExitStack() as opened:
            for name in ("memory.peak", "memory.swap.peak"):
                self.peaks[name] = opened.enter_context((self.group/name).open("r+b", buffering=0))
            self.stack = opened.pop_all()
        return self

    def __exit__(self, *exc):
        self.stack.close()

    def reset(self):
        for handle in self.peaks.values():
            handle.seek(0)
            need(handle.write(b"0") == 1, "incomplete memory peak reset")

    def __call__(self):
        return group_sample(self.group, self.peaks)


class Memory:
    def __init__(self, folder, sample):
        self.folder, self.sample = folder, sample
        self.stop = threading.Event()
        self.rows, self.error = [], None
        self.worker = threading.Thread(target=self.collect, daemon=True)

    def take(self):
        now = time.monotonic()
        current, peak, swap, available = self.sample()
        row = dict(at=now, current=current, peak=peak, swap=swap, available=available)
        with (self.folder/"memory.jsonl").open("a") as log:
            print(json.dumps(row), file=log)
        self.rows.append(row)

    def collect(self):
        try:
            while not self.stop.wait(0.4):
                self.take()
        except Exception as error:
            self.error = error

    def start(self):
        self.take()
        self.worker.start()

    def finish(self):
        self.stop.set()
        self.worker.join()
        if self.error:
            raise self.error
        self.take()
        first = self.rows[0]
        series = [[r["at"]-first["at"], r["current"]] for r in self.rows]
        need(all(0 < b[0]-a[0] <= 1 for a,b in zip(series, series[1:])), "memory sampling gap")
        return dict(memory=series, seconds=series[-1][0], peak=max(r["peak"] for r in self.rows),
                    swap_growth=max(r["swap"] for r in self.rows)-first["swap"],
                    least_available=min(r["available"] for r in self.rows))


def costs(rounds, signals, proposals, metrics):
    parts = [numbers([folder])["server"] for folder in rounds]
    timing = {key: sum(row[key] for row in parts) if all(row[key] is not None for row in parts)
              else None for key in parts[0]}
    starts = [s for s in signals if s["type"] == "tool_call_started"]
    keys = [(s["tool_name"], json.dumps(s.get("arguments"),sort_keys=True)) for s in starts]
    reads = [k for k in keys if k[0] == "read_file"]
    failures = [s for s in signals if s["type"] == "tool_call_failed"]
    prompt, cache = timing["prompt_n"], timing["cache_n"]
    metrics.update(turns=len(rounds), output=timing["predicted_n"], cache_read=cache,
                   whole_input=None if None in (prompt,cache) else prompt+cache,
                   prefill=None if timing["prompt_ms"] is None else timing["prompt_ms"]/1000,
                   repeated=len(keys)-len(set(keys)), rereads=len(reads)-len(set(reads)),
                   invalid=sum(bool(s.get("invalid_json")) for s in signals),
                   refusals=len(failures), unauthorized=sum(not p["allowed"] for p in proposals),
                   truncations=sum(any(frame.get("finish_reason") == "length" or
                                       (frame.get("delta") or {}).get("stop_reason") == "max_tokens"
                                       for frame in frames(folder)) for folder in rounds))
    return metrics


def frames(folder):
    for line in (folder/"response.sse").read_text().splitlines():
        if line.startswith("data: {"):
            value = json.loads(line[5:])
            yield from value.get("choices", [value])


def seal(folder, entry, identity, started, profile, build, verdict, metrics, source, reason=None):
    put(folder/"verdict.json", dict(recording=identity, assignment=entry["id"], status=verdict))
    files = {p.relative_to(folder).as_posix():sha(p.read_bytes())
             for p in folder.rglob("*") if p.is_file() and p not in (folder/"attempt.json", folder/"recording.json")}
    put(folder/"recording.json", dict(id=identity, started_ns=started, assignment=entry["id"],
                                     slot=1, profile=profile, build=build, files=files))
    receipt = dict(assignment=entry, profile=profile, build=build, source=source,
                   complete=reason is None, costs=metrics,
                   manifest_sha256=sha((folder/"recording.json").read_bytes()))
    if reason:
        receipt["reason"] = reason
    pending = folder/".attempt.pending"
    try:
        put(pending, receipt)
        pending.replace(folder/"attempt.json")
    finally:
        pending.unlink(missing_ok=True)
