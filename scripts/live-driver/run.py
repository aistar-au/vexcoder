#!/usr/bin/env python3
"""run.py stage0 OUT --client VEX
run.py stage1 OUT --client VEX --url http://127.0.0.1:PORT --model FILE [--server-pid N] [CELL ...]
run.py fit OUT --url http://127.0.0.1:PORT

See README.md. A CELL is api-seed-arm, such as messages-901-control. Without one, all eight run in order."""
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


def preflight(url, model):
    slots, props = idle(url), http(url, "props")
    settings = props["default_generation_settings"]
    need(len(slots) == props["total_slots"] == 1 and slots[0]["n_ctx"] == settings["n_ctx"] == p.WINDOW, f"one slot with {p.WINDOW} tokens is needed")
    need(props["build_info"].split("-")[-1].startswith(p.SERVER), "another server build: " + props["build_info"])
    need(sha(props["chat_template"].encode()) == p.TEMPLATE, "another chat template")
    need(Path(props["model_path"]).name == Path(model).name, "the server has another model file open")
    # One token of unrelated text empties the slot, so no attempt starts with the prefix of the one before.
    reset = http(url, "completion", dict(prompt=f"Pebbles beside a stream. {time.time_ns()}", n_predict=1, temperature=0, seed=71, cache_prompt=True, stream=False), 120)
    need(reset["tokens_predicted"] == 1, "slot reset")
    names = ("temperature", "top_k", "top_p", "min_p", "repeat_penalty", "seed")
    return dict(server_build=props["build_info"], template=p.TEMPLATE, server_sampling={name: settings["params"].get(name) for name in names})


def the_model(path):
    file = Path(path)
    need(file.stat().st_size == p.MODEL_BYTES, "another model size")
    with file.open("rb") as data:
        need(hashlib.file_digest(data, "sha256").hexdigest() == p.MODEL, "another model digest")


def loop(out, args, cells, limit=2700):
    """One attempt at a time, each in its own process. Two setup faults in a row end the run."""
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
        faults = faults + 1 if code else 0
        if code:
            print("SETUP FAULT", faults, "in a row", flush=True)
        if faults == 2:
            print("stopped: two setup faults in a row", flush=True)
            break
    print("END", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("mode", choices=("stage0", "stage1", "fit", "one"))
    parser.add_argument("out", type=Path)
    parser.add_argument("cells", nargs="*")
    parser.add_argument("--client")
    parser.add_argument("--url")
    parser.add_argument("--model")
    parser.add_argument("--server-pid", type=int)
    parser.add_argument("--repository", default=str(HERE.parents[1]))
    args = parser.parse_args()
    os.umask(0o077)
    os.environ["NO_PROXY"] = "127.0.0.1"
    out = args.out.resolve()
    need(HERE.parents[1] not in [out, *out.parents], "choose a folder outside the checkout")
    if args.mode == "fit":
        import fit
        return fit.check(out, local(args.url))
    need(args.client and os.access(args.client, os.X_OK), "--client must name a built vex")
    client = Path(args.client).resolve()
    out.mkdir(parents=True, exist_ok=True)
    fixture = p.Fixture(h.base_repository(out, args.repository, p.PIN))
    if args.mode == "stage0":
        import stage0
        return stage0.check(out, fixture, client)
    known = {"-".join(map(str, cell)): cell for cell in p.plan()}
    need(set(args.cells) <= set(known), "unknown cell")
    cells = [known[name] for name in args.cells or known]
    url = local(args.url)
    if args.mode == "one":
        setup = dict(preflight(url, args.model), model=p.MODEL)
        result = p.attempt(out, fixture, url, client, *cells[0], server_pid=args.server_pid, setup=setup)
        print("RESULT", json.dumps({name: result.get(name) for name in ("graded", "file_exact", "finished_properly", "first_exact_reply", "turns", "first_wrong", "seconds", "error")}), flush=True)
        return 1 if "error" in result else 0
    need(args.model, "--model must name the file that the server has open")
    need(not any((out / "-".join(map(str, cell))).exists() for cell in cells), "a cell has a folder already. Attempts are never replaced.")
    the_model(args.model)
    more = ["--client", str(client), "--url", url, "--model", args.model]
    loop(out, more + (["--server-pid", str(args.server_pid)] if args.server_pid else []), cells)


if __name__ == "__main__":
    sys.exit(main())
