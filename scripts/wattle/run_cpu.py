"""Run the full Wattle profile on one CPU server, with wall time only."""
from pathlib import Path
import argparse, hashlib, json, os, subprocess, sys, time
HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE/'scripts/live-driver'), str(HERE/'tests/fixtures/read_acceptance'), str(HERE/'edit-file-arm')]
import wattle, schema_check, harness, pilot, sample80, stage4, scripted
from scripted_arm import prove

def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def save(path, value):
    path.write_text(json.dumps(value, sort_keys=True, indent=2))

def assignments():
    rows = []
    for name in wattle.runs(cpu=True):
        _, task, arm, api, value = name.split(".")
        if arm == "both":
            rows.append(dict(id=name, pair=f"{task}.{api}.{value}", position=0,
                             arm="candidate", case=task, protocol=api, seed=int(value),
                             context=4096, output_budget=512, heat="cold", repeat=0, warmups=0))
    return rows

def settings(entry, words, tests):
    words, files, env = original_settings(entry, words, tests)
    env.update(VEX_MODEL_PROFILE=str(HERE/"wattle-local-balanced.toml"), VEX_FORCE_MUTATING_TURN="1")
    return words, files, env

original_settings = sample80.settings

def check(folder, truth):
    errors, first = wattle.drift(folder)
    requests = [json.loads(p.read_bytes()) for p in sorted(folder.glob("round-*/forwarded.json"))]
    mismatches, _, _ = schema_check.record(requests, truth)
    if not first or errors or mismatches:
        raise ValueError((errors, mismatches, first))

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("repo","client","server","model","out"):
        parser.add_argument(name, type=lambda s: Path(s).resolve())
    a = parser.parse_args()
    if sha(HERE/"wattle.py") != "7ebc0ad8d0385e3b8d7add9f990cd61a8c7df9f55faabe34185eab5bcde58916":
        raise ValueError("Wattle digest differs")
    if sha(a.model) != pilot.MODEL or pilot.SERVER not in subprocess.check_output([a.server,"--version"],stderr=subprocess.STDOUT,text=True):
        raise ValueError("Check model and server revisions")
    truth = schema_check.source(a.repo)
    subprocess.run([sys.executable,"-IB",HERE/"wattle.py","selftest",a.repo],check=True)
    out = a.out
    out.mkdir(parents=True,exist_ok=True)
    binary = sha(a.client)
    rev = subprocess.check_output(["git","rev-parse","4ccc8401^{commit}"],cwd=a.repo,text=True).strip()
    rows = assignments()
    config = dict(rows=rows,cases={r['case']:dict(tests=[wattle.failing(r['case'])]) for r in rows})
    command = [str(a.server),"-m",str(a.model),"--alias","local/default","--host","127.0.0.1","--port","{port}",
               "-np","1","-c","{context}","--cache-prompt","--cache-reuse","0","--cache-ram","0","--no-context-shift",
               "--jinja","--seed","800","--device","none","-ngl","0","--no-kv-offload","--no-op-offload",
               "-t","4","-tb","4","--no-repack","-lm","mmap"]
    profile = out/"profile.json"
    identity = dict(candidate=binary, candidate_commit=rev, control=None, slot=1, model=pilot.MODEL,
                    server_args=command,server_binary=sha(a.server),force_mutating_turn=True,
                    client_profile=sha(HERE/"wattle-local-balanced.toml"),memory=None)
    if profile.exists() and any(json.loads(profile.read_bytes())[k]!=v for k,v in identity.items()):
        raise ValueError("Use a separate output directory for changed inputs")
    save(out/"manifest.json",config)
    save(out/"round80.json",dict(rows=rows))
    save(profile,dict(identity,manifest=sha(out/"manifest.json")))
    base = harness.base_repository(out,a.repo,pilot.PIN)
    sample80.load = lambda p: json.loads((p/"manifest.json").read_bytes())
    sample80.settings = settings
    stage4.workload = lambda task,pin: wattle.workload(a.repo,task)
    subprocess.run(["cargo","test","--locked","--lib","--no-run","-j","4"],cwd=base,env=dict(os.environ,**pilot.cargo(out)),check=True)
    proof = out/"preflight"
    proof.mkdir(exist_ok=True)
    if not (proof/"target").exists():
        (proof/"target").symlink_to(out/"target",target_is_directory=True)
    if not (proof/rows[0]["id"]/"scripted-proof.json").exists():
        prove(sample80,sample80,scripted,stage4,pilot,harness,proof,base,out,profile,rows[0],a.client)
    check(proof/rows[0]["id"],truth)
    for entry in rows:
        name = entry["id"]
        if (out/name).exists() or (out/(name+".started")).exists():
            continue
        with (out/(name+".started")).open("x") as f:
            f.write(str(time.time()))
        try:
            sample80.run(out,out,base,profile,name,a.client,
                         lambda:sample80.fresh_server(command,4096,out/(name+".log")),None)
            check(out/name,truth)
            row, = [r for r in wattle.check(out,cpu=True)[0] if r["id"]==name]
            save(out/(name+".end"),row)
            print(name,row["grade"],flush=True)
        except Exception as exc:
            save(out/(name+".error"),dict(error=str(exc),status="ungraded"))
            print(name,"ungraded",exc,flush=True)

if __name__ == "__main__":
    main()
