"""One first attempt of the REF-06 sample. Read the schedule from the reviewed scorecard."""
import argparse
import contextlib
import json
import os
from pathlib import Path
import re
import secrets
import signal
import subprocess as sp
import tempfile
import time

import harness as h
from harness import need, put, sha
import pilot
from release_capture import GroupSample, Memory, costs, group_sample, seal
from run import http, local, idle
import stage4


def load(fixtures):
    return stage4.validate(fixtures)


def slot(props, window):
    need(type(props.get("total_slots")) is int and props["total_slots"] == 1, "expected one slot")
    need(props["default_generation_settings"]["n_ctx"] == window, "wrong context")


def checks(project, tests, folder):
    folder.mkdir(exist_ok=True)
    filters = {"scan":"tools::scan::", "pages":"tools::pages::", "patch":"state::conversation::tests::patch"}
    results = []
    for name in tests:
        args = ["cargo","test","--offline","--locked","--lib",filters.get(name,name)]
        if name not in filters:
            args.extend(["--","--exact"])
        proc = sp.run(args, cwd=project.root, env=project.env, stdout=sp.PIPE,
                      stderr=sp.STDOUT, timeout=pilot.CHECK_LIMIT)
        (folder/(name.replace(":", "_")+".log")).write_bytes(proc.stdout)
        counts = re.findall(rb"^test .+ \.\.\. (ok|FAILED)$", proc.stdout, re.M)
        need(counts and (proc.returncode == 0 or b"FAILED" in counts), "missing Rust results")
        results.append(dict(test=name, command=args, count=len(counts), exit=proc.returncode))
    return results


def snapshot(project, folder):
    folder.mkdir()
    state = project.state()
    for name in project.paths:
        path = folder/name
        path.parent.mkdir(parents=True, exist_ok=True)
        source = project.root/name
        need(source.is_file() and not source.is_symlink(), "missing source file")
        path.write_bytes(source.read_bytes())
    others = [":(exclude)"+p for p in (*project.paths, *project.added, ".vex")]
    diff = project.git("diff", "--binary", "HEAD", "--", ".", *others)
    extra = project.git("ls-files","--others","--exclude-standard","-z","--",".",*others)
    return dict(head=state["head"], index=state["index"], modes=state["mode"],
                unrelated_digest=sha(diff+b"\\0"+extra))


def settings(entry, words, tests):
    gated = entry["arm"] == "candidate"
    long = entry["case"] == "long"
    files = {}
    if gated:
        args = ["test","--offline","--locked","--lib"]
        args.extend(["--","tools::scan::","tools::pages::","state::conversation::tests::patch"]
                    if long else [tests[0],"--","--exact"])
        files = pilot.gate_files(("cargo",args,pilot.CHECK_LIMIT))
        words = pilot.policy(words, pilot.SIX) if long else (
            '[task]\nintent="edit"\ninstruction='+json.dumps(words)+'\n')
    env = dict(pilot.CLIENT_ENV, VEX_CONTEXT_TOKENS=str(entry["context"]),
               VEX_MAX_TOKENS=str(entry["output_budget"]), VEX_MAX_TOOL_ROUNDS="64")
    return words, files, env


def capture(folder, project, entry, client, endpoint, env, identity, sample):
    api, seed = entry["protocol"], entry["seed"]
    metrics = {"first_useful": None}
    memory = Memory(folder, sample)

    def observed(signal):
        if signal["type"] == "tool_call_completed" and metrics["first_useful"] is None:
            metrics["first_useful"] = time.monotonic()-memory.rows[0]["at"]
        if signal["type"] == "pulse_end":
            metrics.update(memory.finish())

    def allowed(tool, args):
        return (tool in ("edit_file","apply_patch") and isinstance(args,dict)
                and args.get("path") in project.paths)

    with h.relay(folder, api, endpoint, seed, project, recording=identity) as (url, rounds):
        try:
            signals, proposals = h.pulse(project, folder, url, client, env, lambda _: memory.start(),
                                         allowed, entry["arm"] == "candidate", observed)
        finally:
            if memory.worker.is_alive():
                memory.finish()
    need(rounds and not (folder/"relay-error.txt").exists(), "missing exchange")
    put(folder/"proposals.json", proposals)
    # A separate observer can publish a high-water mark for this capture.
    receipt = folder/"retained.json"
    metrics["retained"] = None
    if receipt.is_file():
        data = stage4.read(receipt)
        need(data["recording"] == identity and type(data["bytes"]) is int and data["bytes"] >= 0,
             "wrong retained memory receipt")
        metrics["retained"] = data["bytes"]
    return costs(rounds, signals, proposals, metrics), signals[-1]["status"]


@contextlib.contextmanager
def assignment_receipt(folder, entry, profile, build):
    """Keep the first attempt even if collection ends during the warm-up."""
    identity, started = secrets.token_hex(20), time.time_ns()
    try:
        yield identity, started
    except (KeyboardInterrupt, SystemExit, Exception) as error:
        if not (folder/"attempt.json").exists():
            folder.mkdir(parents=True, exist_ok=True)
            seal(folder, entry, identity, started, profile, build, "cancelled", {},
                 "interrupted", type(error).__name__)
        raise


def run(out, fixtures, base, profile, assignment, client, start, sample, scripted_check=None):
    plan = load(fixtures)
    entry, = [r for r in plan["rows"] if r["id"] == assignment]
    frozen = stage4.read(profile)
    digest = sha(profile.read_bytes())
    build = sha(client.read_bytes())
    need(frozen["manifest"] == sha((fixtures/"manifest.json").read_bytes()), "wrong manifest")
    need(build == frozen[entry["arm"]] and frozen["control"] != frozen["candidate"], "wrong build")
    stage4.one_slot(frozen)
    case = entry["case"]
    instruction, initial, goal = stage4.workload(case, pilot.PIN)
    tests = plan["cases"][case]["tests"]
    words, files, env = settings(entry, instruction, tests)
    check = scripted_check or checks
    paths = [p for p in initial if initial[p] != goal[p]]
    need(not (out/assignment).exists(), "assignment already recorded")
    peer, = [r for r in plan["rows"] if r["pair"] == entry["pair"] and r != entry]
    if (out/peer["id"]).exists():
        need(stage4.read(out/peer["id"]/"attempt.json")["profile"] == digest, "split pair")
    elif not scripted_check:
        need(entry["position"] == 0, "run the scheduled first arm first")
    with start() as server:
        endpoint = local(server)
        props = http(endpoint,"props")
        slot(props, entry["context"])
        with assignment_receipt(out/assignment, entry, digest, build) as original:
            for warmup in ([True,False] if entry["warmups"] else [False]):
                slots = idle(endpoint)
                need(len(slots) == 1 and slots[0]["n_ctx"] == entry["context"], "wrong slot")
                folder = (out/"warmups" if warmup else out)/assignment
                folder.mkdir(parents=True)
                identity, started = (secrets.token_hex(20), time.time_ns()) if warmup else original
                with tempfile.TemporaryDirectory() as room:
                    project = h.Project(Path(room).resolve(), base, pilot.PIN, pilot.TREE, pilot.SOURCES,
                                        initial, words, files, pilot.cargo(out))
                    try:
                        for name, value in initial.items():
                            (project.root/name).write_bytes(value)
                        before = snapshot(project, folder/"before")
                        put(folder/"task.json", dict(words=words, tests=tests, paths=paths, recording=identity,
                                                     assignment=entry, warmup=warmup, props=props))
                        baseline = check(project, tests, folder/"input-checks")
                        put(folder/"baseline.json", baseline)
                        need(all(c["count"] and (c["exit"] == 0) == (case == "long")
                                 for c in baseline) and len(baseline) == len(tests), "invalid baseline")
                        need(project.digest() == {p:sha(b) for p,b in initial.items()}, "baseline changed source")
                        project.paths = tuple(paths)
                        if hasattr(sample, "reset"):
                            sample.reset()
                        metrics, end = capture(folder, project, entry, client, endpoint, env, identity, sample)
                        project.paths = tuple(initial)
                        after = snapshot(project, folder/"after")
                        put(folder/"state.json", dict(before=before, after=after))
                        results = check(project, tests, folder/"output-checks")
                        put(folder/"checks.json", results)
                        exact = project.digest() == {p:sha(v) for p,v in goal.items()}
                        need(len(results) == len(tests), "missing output check")
                        success = exact and before == after and all(r["exit"] == 0 and r["count"] for r in results)
                        success = success and all((folder/"after"/p).read_bytes() == b for p,b in goal.items())
                        status = {"completed":"verified" if success else "failed", "cancelled":"cancelled",
                                  "max_turns_reached":"limit", "finished_unverified":"unverified"}.get(end,"failed")
                        source = "scripted" if scripted_check else ("warmup" if warmup else "live")
                        seal(folder, entry, identity, started, digest, build, status, metrics, source)
                    finally:
                        sp.run(["git","worktree","remove","--force",str(project.root)],cwd=base,check=True)


@contextlib.contextmanager
def fresh_server(command, context, log):
    """Launch one local process for the warm-up and its measured attempt."""
    need(isinstance(command, list) and "{port}" in command and "{context}" in command and
         "--no-repack" in command and "--host" in command
         and command[command.index("--host")+1] == "127.0.0.1", "expected loopback command")
    with log.open("xb") as stream:
        def launch(port):
            values = {"{port}":str(port), "{context}":str(context)}
            return sp.Popen([values.get(arg,arg) for arg in command], stdin=sp.DEVNULL,
                            stdout=stream, stderr=sp.STDOUT)

        def ready(port):
            http(f"http://127.0.0.1:{port}", "props", timeout=2)

        server, port = h.on_a_free_port(launch, ready, 300)
        try:
            yield f"http://127.0.0.1:{port}"
        finally:
            h.stop(server)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("fixtures","archive","profile","client","group"):
        parser.add_argument(name, type=Path)
    parser.add_argument("assignment")
    args = parser.parse_args()
    archive, profile = args.archive.resolve(), args.profile.resolve()
    settings = stage4.profiles(archive)
    frozen = settings[sha(profile.read_bytes())]
    entry, = [r for r in load(args.fixtures)["rows"] if r["id"] == args.assignment]
    need(frozen["manifest"] == sha((args.fixtures/"manifest.json").read_bytes()), "fixture digest")
    need(args.group.resolve() != Path("/sys/fs/cgroup") and
         str(os.getpid()) in (args.group/"cgroup.procs").read_text().split(),
         "run inside a fresh accounting group")
    group_sample(args.group)
    base = h.base_repository(archive, Path(__file__).resolve().parents[2], pilot.PIN)
    log = archive/(args.assignment+".server.log")

    def start():
        return fresh_server(frozen["server_args"], entry["context"], log)

    def interrupted(signum, frame):
        raise SystemExit(128 + signum)

    signal.signal(signal.SIGTERM, interrupted)
    with GroupSample(args.group) as sample:
        run(archive, args.fixtures, base, profile, args.assignment, args.client.resolve(),
            start, sample)


if __name__ == "__main__":
    main()
