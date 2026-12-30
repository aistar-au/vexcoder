#!/usr/bin/env python3
"""run.py stage0 OUT --client VEX --gated-client VEX
run.py stage2 OUT --client VEX --gated-client VEX --url http://127.0.0.1:PORT --model FILE [--server-pid N] [CELL ...]
run.py stage3 OUT ...the same options, for the six-rename task
run.py fit OUT --url http://127.0.0.1:PORT

See README.md. A CELL is api-seed-client, such as messages-901-gated. Without one, all eight run in order."""
import argparse, hashlib, json, os, signal, subprocess as sp, sys, time, urllib.parse, urllib.request
from pathlib import Path
import harness as h, pilot as p
from harness import need, sha

HERE = Path(__file__).resolve().parent


def http(url, path, body=None, timeout=60):
    data = None if body is None else json.dumps(body).encode()
    with urllib.request.urlopen(urllib.request.Request(f"{url}/{path}", data, {"Content-Type": "application/json"}), timeout=timeout) as reply:
        return json.loads(reply.read())


def local(url):
    parts = urllib.parse.urlsplit(url)
    need(parts.scheme == "http" and parts.hostname == "127.0.0.1" and parts.port and not parts.path.strip("/"), "the server must be http://127.0.0.1:PORT")
    return f"http://127.0.0.1:{parts.port}"


def idle(url, limit=300):
    """A cancelled reply can hold the slot for a while, so the next attempt waits for it."""
    until = time.monotonic() + limit
    while True:
        slots = http(url, "slots")
        if not any(slot["is_processing"] for slot in slots):
            return slots
        need(time.monotonic() < until, f"the slot is busy for {limit} s")
        time.sleep(2)


def reported_seed(url, api, seed):
    """One short request on the route of the cell. The server then names the sampling value that it used."""
    body = dict(model="local/default", max_tokens=1, stream=False, messages=[dict(role="user", content="Say yes.")])
    http(url, h.ENDPOINTS[api].lstrip("/"), h.with_seed(api, body, seed), 300)
    used = idle(url)[0].get("params", {}).get("seed")
    need(used == seed, f"the server used the sampling value {used} on {api}, not {seed}")
    return used


def preflight(url, model, api, seed):
    slots, props = idle(url), http(url, "props")
    settings = props["default_generation_settings"]
    need(len(slots) == props["total_slots"] == 1 and slots[0]["n_ctx"] == settings["n_ctx"] == p.WINDOW, f"one slot with {p.WINDOW} tokens is needed")
    need(props["build_info"].split("-")[-1].startswith(p.SERVER), "another server build: " + props["build_info"])
    need(sha(props["chat_template"].encode()) == p.TEMPLATE, "another chat template")
    need(Path(props["model_path"]).name == Path(model).name, "the server has another model file open")
    used = reported_seed(url, api, seed)
    # One token of unrelated text empties the slot, so no attempt starts with the prefix of the one before.
    reset = http(url, "completion", dict(prompt=f"Pebbles beside a stream. {time.time_ns()}", n_predict=1, temperature=0, seed=71, cache_prompt=True, stream=False), 120)
    need(reset["tokens_predicted"] == 1, "slot reset")
    names = ("temperature", "top_k", "top_p", "min_p", "repeat_penalty", "seed")
    return dict(server_build=props["build_info"], template=p.TEMPLATE, reported_seed=used, server_sampling={name: settings["params"].get(name) for name in names})


def the_model(path):
    file = Path(path)
    need(file.stat().st_size == p.MODEL_BYTES, "another model size")
    with file.open("rb") as data:
        need(hashlib.file_digest(data, "sha256").hexdigest() == p.MODEL, "another model digest")


def verdict(result):
    """The exit code of one attempt: 1 is a setup fault, 3 is a wrong file that the gated client called complete."""
    return 1 if "error" in result else 3 if result["wrong_completion"] else 0


def loop(out, args, cells, limit):
    """One attempt at a time, each in its own process. Two setup faults in a row or one completion with a wrong file end the run."""
    faults = 0
    for number, cell in enumerate(cells, 1):
        name = "-".join(map(str, cell))
        if (out / "STOP").exists():
            print("STOP file", flush=True)
            break
        print(time.strftime("%H:%M:%S"), number, "of", len(cells), name, flush=True)
        child = sp.Popen([sys.executable, "-B", str(HERE / "run.py"), "one", str(out), *args, name], start_new_session=True)
        try:
            code = child.wait(limit)
        except BaseException as error:
            os.killpg(child.pid, signal.SIGKILL)
            child.wait()
            (out / name).mkdir(exist_ok=True)
            h.put(out / name / "interrupted.json", dict(graded=False, reason=type(error).__name__))
            print("INTERRUPTED, ungraded", flush=True)
            if not isinstance(error, sp.TimeoutExpired):
                raise
            continue
        if code == 3:
            print("stopped: the gated client completed a wrong file", flush=True)
            break
        faults = faults + 1 if code else 0
        if code:
            print("SETUP FAULT", faults, "in a row", flush=True)
        if faults == 2:
            print("stopped: two setup faults in a row", flush=True)
            break
    print("END", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("mode", choices=("stage0", "stage2", "stage3", "fit", "one"))
    parser.add_argument("out", type=Path)
    parser.add_argument("cells", nargs="*")
    parser.add_argument("--client")
    parser.add_argument("--gated-client")
    parser.add_argument("--url")
    parser.add_argument("--model")
    parser.add_argument("--server-pid", type=int)
    parser.add_argument("--client-ends", action="store_true", help="never stop the gated client for identical failed edits")
    parser.add_argument("--task", choices=tuple(p.RENAMES), default="one", help=argparse.SUPPRESS)
    parser.add_argument("--repository", default=str(HERE.parents[1]))
    args = parser.parse_intermixed_args()
    os.umask(0o077)
    os.environ["NO_PROXY"] = "127.0.0.1"
    out = args.out.resolve()
    need(HERE.parents[1] not in [out, *out.parents], "choose a folder outside the checkout")
    if args.mode == "fit":
        import fit
        return fit.check(out, local(args.url))
    for name in (args.client, args.gated_client):
        need(name and os.access(name, os.X_OK), "--client and --gated-client must each name a built vex")
    clients = dict(control=Path(args.client).resolve(), gated=Path(args.gated_client).resolve())
    need(len({sha(path.read_bytes()) for path in clients.values()}) == 2, "both clients are the same program")
    out.mkdir(parents=True, exist_ok=True)
    task = dict(stage2="one", stage3="six").get(args.mode, args.task)
    base = h.base_repository(out, args.repository, p.PIN)
    fixture = p.Fixture(base, task)
    if args.mode == "stage0":
        import stage0
        return stage0.check(out, {name: p.Fixture(base, name) for name in p.RENAMES}, clients)
    known = {"-".join(map(str, cell)): cell for cell in p.plan()}
    need(set(args.cells) <= set(known), "unknown cell")
    cells = [known[name] for name in args.cells or known]
    url = local(args.url)
    built = out / "build.json"
    if args.mode == "one":
        setup = dict(preflight(url, args.model, *cells[0][:2]), model=p.MODEL, build=json.loads(built.read_text()))
        result = p.attempt(out, fixture, url, clients, *cells[0], server_pid=args.server_pid, setup=setup, client_ends=args.client_ends)
        print("RESULT", json.dumps({name: result.get(name) for name in ("graded", "file_exact", "renames_exact", "finished_properly", "end", "identical_failures", "first_exact_reply", "requests_after_exact", "wrong_completion", "turns", "first_wrong", "seconds", "error")}), flush=True)
        return verdict(result)
    need(args.model, "--model must name the file that the server has open")
    need(not any((out / "-".join(map(str, cell))).exists() for cell in cells), "a cell has a folder already. Attempts are never replaced.")
    the_model(args.model)
    if built.exists():
        need(json.loads(built.read_text())["command"] == [fixture.check[0], *fixture.check[1]], "this folder belongs to another stage")
    else:
        print("building the focused test", flush=True)
        h.put(built, p.build(out, fixture))
    print("focused test", built.read_text(), flush=True)
    more = ["--client", str(clients["control"]), "--gated-client", str(clients["gated"]), "--url", url, "--model", args.model, "--task", task] + ["--client-ends"] * args.client_ends
    loop(out, more + (["--server-pid", str(args.server_pid)] if args.server_pid else []), cells, dict(one=2700, six=7200)[task])


if __name__ == "__main__":
    sys.exit(main())
