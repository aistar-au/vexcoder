"""Measure cold and warm server pairs under the issue 500 protocol.

Use a fresh output directory and one slot. Set STOP_AT to the Unix start deadline.
"""
import ctypes
import contextlib, json, os, platform, shlex, statistics, subprocess as sp, sys, threading, time, urllib.request

from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import real_edits as edits

ARMS = [(protocol, readers) for protocol in edits.ENDPOINTS for readers in (1, 2)]
LINUX = platform.system() == "Linux"


def said(*command):
    try:
        return sp.check_output(command, text=True, stderr=sp.STDOUT).strip()
    except (OSError, sp.CalledProcessError):
        return None


def swap():
    """Pages in and out since the start of the machine, in bytes."""
    if LINUX:
        rows = dict(line.split() for line in Path("/proc/vmstat").read_text().splitlines())
        page = os.sysconf("SC_PAGE_SIZE")
        return dict(into=int(rows["pswpin"]) * page, out=int(rows["pswpout"]) * page)
    rows = dict(line.split(":", 1) for line in (said("vm_stat") or "").splitlines()[1:] if ":" in line)
    page = int(said("sysctl", "-n", "hw.pagesize") or 0)
    pages = lambda name: int(rows[name].strip(" .")) * page if name in rows else None
    return dict(into=pages("Swapins"), out=pages("Swapouts"))


def available():
    if LINUX:
        rows = dict(line.split(":", 1) for line in Path("/proc/meminfo").read_text().splitlines())
        return int(rows["MemAvailable"].split()[0]) * 1024
    level = said("sysctl", "-n", "kern.memorystatus_level")
    return int(level) * int(said("sysctl", "-n", "hw.memsize")) // 100 if level else None


class Watch:
    """The memory of the two process trees, every fifth of a second. Shared pages count in both."""

    def __init__(self, server):
        self.pids, self.peaks, self.least, self.on = {"server": server}, {}, None, True
        self.swap = swap()
        self.thread = threading.Thread(target=self.look, daemon=True)
        self.thread.start()

    def look(self):
        while self.on:
            rows = [tuple(map(int, line.split())) for line in (said("ps", "-axo", "pid=,ppid=,rss=") or "").splitlines()]
            for name, root in list(self.pids.items()):
                tree, more = {root}, True
                while more:
                    new = {pid for pid, owner, _ in rows if owner in tree} - tree
                    tree, more = tree | new, bool(new)
                self.peaks[name] = max(self.peaks.get(name, 0), 1024 * sum(rss for pid, _, rss in rows if pid in tree))
            now = available()
            self.least = now if self.least is None else min(self.least, now or self.least)
            time.sleep(0.2)

    def end(self):
        self.on = False
        self.thread.join()
        now = swap()
        moved = {name: None if None in (now[name], self.swap[name]) else now[name] - self.swap[name] for name in now}
        return dict(peak_tree_rss_bytes=self.peaks, least_available_bytes=self.least, swap_delta_bytes=moved)


@contextlib.contextmanager
def serving(folder, seed):
    args = [os.environ["SERVER"], "-m", os.environ["MODEL"], "--alias", "local/default", "--host", "127.0.0.1",
            "-np", "1", "-c", os.environ.get("CONTEXT", "4096"), "--cache-prompt", "--cache-reuse", "0", "--cache-ram", "0",
            "--no-context-shift", "--jinja", "--seed", str(seed), *shlex.split(os.environ.get("ARGS", ""))]
    edits.put(folder / "server.json", args)
    with (folder / "server.log").open("w") as log:
        def ready(port):
            for name in ("health", "props"):
                with urllib.request.urlopen(f"http://127.0.0.1:{port}/{name}", timeout=5) as reply:
                    body = reply.read()
            (folder / "props.json").write_bytes(body)

        launch = lambda port: sp.Popen([*args, "--port", str(port)], stdout=log, stderr=sp.STDOUT)
        process, port = edits.on_a_free_port(launch, ready, 300)
        try:
            yield f"http://127.0.0.1:{port}", process.pid
        finally:
            edits.stop(process)


def useful(folder, task, kind):
    """Seconds from the question to the first result that has what was asked for."""
    signals = [json.loads(line) for line in (folder / "pulse.jsonl").read_text().splitlines()]
    intervals = (folder / "intervals.jsonl").read_text().splitlines()
    if kind in edits.ANSWERS:
        wanted = {"middle": edits.ANSWERS[kind], "compare": "changed 11,"}[kind]
    else:
        old = json.loads((folder / "changed.json").read_text())
        wanted = old[0]
    for interval, event in zip(intervals, signals, strict=True):
        signal = event["signal"]
        if signal["type"] == "tool_call_completed" and signal["status"] == "complete" and wanted in signal["output"]:
            return float(interval)
    return None


def requests(folder):
    log = folder / "requests.jsonl"
    rows = [json.loads(line) for line in log.read_text().splitlines()] if log.exists() else []
    rows = [row for row in rows if row.get("operation") == "api.attempt"]
    total = lambda name: sum(row[name] for row in rows) if rows and all(row.get(name) is not None for row in rows) else None
    names = ("whole_input", "cache_read", "cache_creation", "fresh_input", "output")
    if not rows:
        exchanges = sum(1 for _ in folder.glob("round-*/request.json"))
        return dict(attempts=exchanges, **dict.fromkeys(names), rewrites=None)
    return dict(attempts=len(rows), **{name: total(name) for name in names}, rewrites=sum(len(row["rewrites"]) for row in rows))


def disk_bytes(pid):
    """Storage reads charged to this process, including its other local I/O."""
    try:
        if LINUX:
            for line in Path(f"/proc/{pid}/io").read_text().splitlines():
                if line.startswith("read_bytes:"):
                    return int(line.split()[1])
        elif sys.platform == "darwin":
            # rusage_info_v2 from sys/resource.h
            class Usage(ctypes.Structure):
                _fields_ = [("uuid", ctypes.c_ubyte * 16), ("earlier", ctypes.c_uint64 * 16),
                            ("disk_read", ctypes.c_uint64), ("disk_write", ctypes.c_uint64)]
            usage = Usage()
            query = ctypes.CDLL("/usr/lib/libproc.dylib").proc_pid_rusage
            if query(pid, 2, ctypes.byref(usage)) == 0:
                return usage.disk_read
    except (AttributeError, OSError, ValueError):
        pass
    return None


class Counters:
    """One fresh client per trial. A pulse without its end has no measurements."""
    def __init__(self, pids):
        self.pids = pids
        self.pid = self.before = self.after = None
        self.complete = False

    def start(self, pid):
        self.pid = self.pids["vex"] = pid
        self.before = disk_bytes(pid)
        return self.finish

    def finish(self):
        self.after = disk_bytes(self.pid)
        self.complete = True

    def collect(self, folder):
        archive = folder / "read-counters.json"
        if self.pid is not None:
            edits.put(archive, dict(pid=self.pid, before=self.before, after=self.after, complete=self.complete))
        elif archive.exists():
            raw = json.loads(archive.read_text())
            self.pid, self.before, self.after, self.complete = (raw[k] for k in ("pid", "before", "after", "complete"))
        row = dict(bytes_scanned=None, os_disk_reads=None, retained_bytes=None, peak_read_bytes=None)
        if not self.complete:
            return row
        if self.before is not None and self.after is not None and 0 <= self.before <= self.after:
            row["os_disk_reads"] = self.after - self.before
        log = folder / "vex.log"
        if log.exists():
            with log.open(errors="replace") as stream:
                reports = [line.split()[1:] for line in stream if line.startswith("VEX_READ_METRICS ")]
            if len(reports) == 1 and len(reports[0]) == 4 and all(n.isdecimal() for n in reports[0]):
                pid, scanned, kept, peak = map(int, reports[0])
                if pid == self.pid and kept <= peak:
                    row.update(bytes_scanned=scanned, retained_bytes=kept, peak_read_bytes=peak)
        return row


def claim(folder, deadline, now):
    if now >= deadline:
        raise TimeoutError("The start window ended")
    folder.mkdir(parents=True)


def server_settings(folder):
    command = json.loads((folder / "server.json").read_text())
    flags = [arg for arg in command if arg in ("--no-repack", "-nr", "--repack")]
    return dict(command=command, no_repack=bool(flags and flags[-1] != "--repack"))


class Continuity:
    def __init__(self):
        self.gaps = 0

    def record(self, row):
        self.gaps = 0 if row["graded"] else self.gaps + 1
        if self.gaps >= 3:
            raise RuntimeError("Three consecutive rows lack a grade. Review the records.")


def pair(out, base, kind, task, protocol, readers, continuity):
    folder = out / f"{task[0]}-{kind}" / f"{protocol}-{readers}"
    done = folder / "pair.json"
    deadline = float(os.environ["STOP_AT"])
    claim(folder, deadline, time.time())
    rows = []
    extra = dict(VEX_MAX_TOKENS=str(int(os.environ.get("CONTEXT", "4096")) // 8), VEX_READ_METRICS="1", VEX_READ_WORKERS=str(readers), VEX_CONTEXT_TOKENS=os.environ.get("CONTEXT", "4096"), VEX_TOOLS=os.environ.get("TOOLS", "targeted"))
    with serving(folder, task[0]) as (url, pid):
        for heat in ("cold", "warm"):
            claim(folder / heat, deadline, time.time())
            watch = Watch(pid)
            counters = Counters(watch.pids)
            try:
                result = edits.trial(folder / heat, base, url, kind, task, protocol, extra, counters.start)
            finally:
                memory = watch.end()
            trial = folder / heat / f"{task[0]}-{kind}" / protocol
            row = dict(kind=kind, seed=task[0], protocol=protocol, readers=readers, heat=heat, **memory, **server_settings(folder))
            row.update({name: result.get(name) for name in ("fulfilled", "false_success", "error", "seconds", "turns", "request_bytes", "server", "answer")})
            row.update(calls=len(result.get("calls") or []), requests=requests(trial), **counters.collect(trial))
            row["first_useful_seconds"] = useful(trial, task, kind) if "error" not in result else None
            counts = result.get("counted") or []
            row["graded"] = bool(result.get("grades") and result.get("end") and counts
                                 and len(counts) == result.get("turns") and all(isinstance(n, int) and n > 0 for n in counts)
                                 and row["seconds"] and all(row[k] is not None for k in ("bytes_scanned","retained_bytes","os_disk_reads")))
            edits.put(folder / heat / "row.json", row)
            rows.append(row)
            continuity.record(row)
    edits.put(done, rows)
    return rows


def compare(rows):
    """Paired differences of the whole task, only between two trials that were both right."""
    key = lambda row, *names: tuple(row[name] for name in names)
    lines = []
    for title, name, one, other, same in (("warm - cold", "heat", "cold", "warm", ("repeat", "kind", "protocol", "readers")), ("two - one reader", "readers", 1, 2, ("repeat", "kind", "protocol", "heat"))):
        for repeat in sorted({row["repeat"] for row in rows}):
            first = {key(row, *same): row for row in rows if row[name] == one and row["repeat"] == repeat}
            pairs = [(first[key(row, *same)], row) for row in rows if row[name] == other and key(row, *same) in first]
            good = [(a, b) for a, b in pairs if a["graded"] and b["graded"] and a["fulfilled"] and b["fulfilled"]]
            gaps = [b["seconds"] - a["seconds"] for a, b in good]
            lines.append(dict(what=title, repeat=repeat, pairs=len(pairs), both_right=len(good), median_seconds=round(statistics.median(gaps), 2) if gaps else None, each=[round(gap, 2) for gap in gaps]))
    return lines


def main():
    out, kinds = Path(sys.argv[1]).resolve(), sys.argv[2:]
    claim(out, float(os.environ["STOP_AT"]), time.time())
    base = edits.prepare(out)
    all_tasks = edits.tasks(base)
    total = os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES")
    machine = dict(system=platform.platform(), processors=os.cpu_count(), memory_bytes=total, available_bytes=available(), units="bytes",
                   server=said(os.environ["SERVER"], "--version"), model=os.environ["MODEL"], model_bytes=Path(os.environ["MODEL"]).stat().st_size, gpu="CPU only")
    edits.put(out / "machine.json", machine)
    rows = []
    continuity = Continuity()
    for turn, kind in enumerate(kinds):
        for repeat in range(int(os.environ.get("REPEATS", "2"))):
            order = ARMS[(turn + repeat) % 4 :] + ARMS[: (turn + repeat) % 4]
            for protocol, readers in order:
                for row in pair(out / f"repeat-{repeat}", base, kind, all_tasks[kind], protocol, readers, continuity):
                    rows.append(dict(row, repeat=repeat))
                    print(repeat, kind, protocol, readers, row["heat"], "ok" if row["fulfilled"] else "FAIL", row["seconds"], "s", row["error"] or "", flush=True)
                edits.put(out / "rows.json", rows)
        if kind == "locate":
            sample = [row for row in rows if row["kind"] == "locate"]
            if len(sample) != 16:
                raise RuntimeError("The locate sample needs every assignment.")
    edits.put(out / "compare.json", compare(rows))
    for line in compare(rows):
        print(line)
    print(sum(bool(row["fulfilled"]) for row in rows), "of", len(rows), "fulfilled")


if __name__ == "__main__":
    main()
