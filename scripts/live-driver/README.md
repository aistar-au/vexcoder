# Live driver

Runs the location pilot of [REF-06](../../TASKS/REF-06-verified-completion.md), section F, against a model server on this machine. The task renames one local variable. The `control` prompt names only the file. The `candidate` prompt adds the function and its line range.

It needs Linux or macOS, Git, Python 3.11 or later and a built `vex`. It has no other dependency, opens connections only to `127.0.0.1` and writes only to the folder that you name.

## 1. Fixture and client

```bash
git fetch origin 55eb721bcdafcf7c0797a36830c1a36a9833ffcf
```

Build the client revision under study in its own worktree. Stage 1 used `461f474200b04178b3215fc3b0cfc54a404b6e70`. A client needs the targeted tool profile, which that revision has.

## 2. Stage 0, without a model

```bash
python3 scripts/live-driver/run.py stage0 ~/live-out --client PATH/TO/vex
```

It plays 32 scripted tasks and checks every grade, the approvals, the stop after three identical failed edits and the wait for an idle slot. It must end with `32 of 32`.

## 3. Model server

Build the reference server program from source `b73db588`. `MODEL_SERVER` below stands for it. Use the model file of 11331542176 bytes with SHA-256 `7add73b0607b498f79157a5f4e4ccddc14ad7afd61d76655e064e1e92476267e`. For a CPU host:

```bash
MODEL_SERVER -m model.gguf --alias local/default --host 127.0.0.1 --port 8080 -np 1 -c 4096 --cache-prompt --cache-reuse 0 --cache-ram 0 --no-context-shift --jinja --seed 800 --device none -ngl 0
```

**Messages ignores the sampling value of a request.** This server source passes it on for Chat only. For Messages it uses the value of `--seed`. Start the server with `--seed 901` for the Messages 901 cells and again with `--seed 902` for the Messages 902 cells. Otherwise both give the same replies, as in stage 1. The manifest records the server's own value under `server_sampling`.

Then let the server count the tokens of the stage 0 requests. This generates nothing.

```bash
python3 scripts/live-driver/run.py fit ~/live-out --url http://127.0.0.1:8080
```

## 4. Attempts

```bash
python3 scripts/live-driver/run.py stage1 ~/live-out --client PATH/TO/vex --url http://127.0.0.1:8080 --model model.gguf --server-pid PID messages-901-control messages-901-candidate
```

- Without cell names it runs all eight, one at a time. The prompt that goes first alternates.
- Keep both prompts of one API and sampling value on the same host.
- Before each attempt it checks the window, server source, chat template and model file name, waits for an idle slot and empties it. The model digest is checked once at the start.
- `--server-pid` adds the memory of the server to the record.
- A file named `STOP` in the output folder ends the run before the next attempt.
- An attempt ends after 45 minutes. Two setup faults in a row end the run.
- An existing cell folder is never replaced. A cell that failed before its start has no folder and can run later.

## 5. Results

Each cell folder has `manifest.json`, its SHA-256, a memory record and all requests and replies.

| Field | Meaning |
| --- | --- |
| `file_exact` | The file has exactly the wanted bytes and nothing else changed. |
| `finished_properly` | The file is exact, the task completed and the last answer was DONE. |
| `first_exact_reply` | The model reply, counted from 1, after which the file first was exact. |
| `visible` | Whether both original lines were in the request that led to the first proposed edit. |
| `graded` | False only after an outside interruption or a setup fault. |
| `guard_stop` | Three identical failed edits. This is a graded failure. |

The records hold the prompts and the source text of the fixture. They also hold the temporary paths of the machine, so check them before you publish them.

## Differences from the driver that ran stage 1

- Remote hosts, remote memory readers and their addresses are gone.
- The guard compares the whole edit. The first driver compared the path and `old_str`. All guard stops in stage 1 were equal under both rules.
- A guard stop is graded, and `file_exact` and `finished_properly` are separate.
- Token counts come from the server instead of a separate counting program.
