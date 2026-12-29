# Live driver

Runs stages 2 and 3 of [REF-06](../../TASKS/REF-06-verified-completion.md), section F, against a model server on this machine. The stage 2 task renames one local variable. The stage 3 task makes six such renames in three files. Two clients get the same original text. `control` is client `461f4742`. `gated` is the same client plus the gate of #513. The driver of stage 1, which compared two prompts, is this folder at `438f96ff`.

It needs Linux or macOS, Git, Python 3.11 or later, the Rust toolchain and both built clients. The driver itself opens connections only to `127.0.0.1` and writes only to the folder that you name. The first test build can download crates into the usual Cargo folder.

## 1. Fixture and clients

```bash
git fetch origin 55eb721bcdafcf7c0797a36830c1a36a9833ffcf
```

Build each client in its own worktree. The control is `461f474200b04178b3215fc3b0cfc54a404b6e70`. Record the commit of the gated client. It needs the targeted tool profile, the gate on `/v1/pulses` and the `instruction` field of the `[task]` policy.

The gated client gets the task as a policy table with the original text in `instruction`. Its worktree also gets two files, which stay out of the check for unchanged files:

- `.agents/skills/registry.toml` declares the `rename` skill with `absent_identifier` and `rename_only`.
- `.vex/validate.toml` holds one command, `cargo test --locked --lib patch`, with a limit of 300 seconds. For stage 3 the same command takes the filters `tools::scan`, `tools::pages` and `patch`, so one build serves all three.

## 2. Stage 0, without a model

```bash
python3 scripts/live-driver/run.py stage0 ~/live-out --client CONTROL/vex --gated-client GATED/vex
```

It plays 60 scripted tasks, thirteen scenes with one rename and three with six, on both APIs and both clients. It checks every grade, the approvals, the text that the model gets, the sampling value, the added files, a validation that fails or is too slow, the stop after three identical failed edits and the wait for an idle slot. A quick command stands for the focused test here. It must end with `60 of 60`.

`the client sent no model request` on every gated row means that this client refuses the policy, for example because it does not know `instruction`.

## 3. Model server

Build the reference server program from source `b73db588`. `MODEL_SERVER` below stands for it. Use the model file of 11331542176 bytes with SHA-256 `7add73b0607b498f79157a5f4e4ccddc14ad7afd61d76655e064e1e92476267e`. For a CPU host:

```bash
MODEL_SERVER -m model.gguf --alias local/default --host 127.0.0.1 --port 8080 -np 1 -c 4096 --cache-prompt --cache-reuse 0 --cache-ram 0 --no-context-shift --jinja --seed 800 --device none -ngl 0 --no-repack
```

`--no-repack` lowers the private memory of the server and leaves room for the test build.

**Sampling value.** On Messages this server source drops a value at the top level and takes it from `extra_params`. The driver sends `"extra_params": {"seed": 901}` there and a top-level `seed` on Chat, so one server serves all cells. Before each attempt it sends one short request on the route of the cell. The server must then report the same value, or the attempt does not start. The manifest keeps it as `reported_seed`.

Then let the server count the tokens of the stage 0 requests. This generates nothing.

```bash
python3 scripts/live-driver/run.py fit ~/live-out --url http://127.0.0.1:8080
```

## 4. Attempts

```bash
python3 scripts/live-driver/run.py stage2 ~/live-out --client CONTROL/vex --gated-client GATED/vex --url http://127.0.0.1:8080 --model model.gguf --server-pid PID messages-901-control messages-901-gated
```

- Without cell names it runs all eight, one at a time. The client that goes first alternates: the control for the 901 pairs, the gated client for the 902 pairs. Keep that order when you name cells.
- Keep both clients of one API and sampling value on the same host.
- Before the first attempt it runs the focused test in two new worktrees and writes both times to `build.json`. The first time is cold only if `target` in the output folder and any compiler cache are empty. The run does not start if the test fails or takes 300 seconds. Attempts share that build folder.
- Before each attempt it checks the window, server source, chat template and model file name, waits for an idle slot and empties it. The model digest is checked once at the start.
- `--server-pid` adds the memory of the server to the record.
- `--client-ends` never stops the gated client for three identical failed edits, so the record shows how that client ends the task. `identical_failures` still notes them. The control keeps the stop.
- A file named `STOP` in the output folder ends the run before the next attempt.
- An attempt ends after 45 minutes. Two setup faults in a row end the run. So does the first gated attempt that completes with a wrong file.
- An existing cell folder is never replaced. A cell that failed before its start has no folder and can run later.

**Stage 3.** Use `stage3` in place of `stage2`, with a new output folder. The cells have the same names. The task text is that of the locked #502 fixture. Both clients get 64 tool rounds, the most that the client allows, and an attempt ends after two hours. The three wanted files are computed from the fixture and compared whole.

## 5. Results

Each cell folder has `manifest.json`, its SHA-256, a memory record and all requests and replies.

| Field | Meaning |
| --- | --- |
| `file_exact` | Every file of the task has exactly the wanted bytes and nothing else changed. |
| `renames_exact` | How many of the renames have the wanted text on all their lines. |
| `finished_properly` | Control: the file is exact, the task completed and the last answer was DONE. Gated: the file is exact and the task completed. |
| `wrong_completion` | The gated client completed the task with a wrong file. |
| `first_exact_reply` | The model reply, counted from 1, after which the file first was exact. |
| `requests_after_exact` | Model requests sent after that reply. The gated client should have 0. |
| `visible` | Whether both original lines were in the request that led to the first proposed edit. Stage 2 only. |
| `graded` | False only after an outside interruption or a setup fault. |
| `guard_stop` | Three identical failed edits. This is a graded failure. |

The records hold the prompts and the source text of the fixture. They also hold the temporary paths of the machine, so check them before you publish them.

## Limits

- The driver allows only `edit_file` on the files of the task. The gated client ends its task when an edit is refused, while the control continues.
- The memory record holds the client and the server. The compiler of the focused test shows only in the free memory of the machine.

## Replay a recorded request

`replay.py` sends one recorded request at a time and grades the single reply. It needs Python and the model server, and changes no project file. Use it to compare wording before a full attempt.

    python3 scripts/live-driver/replay.py --values 902 903 --out replay.jsonl

`replay-cases.json` holds 21 Messages requests from two stage 3 attempts, Messages 901 with `97b5a023` and with `c49314cb`: the retry, the repeated edit and three refused edits, each as recorded and with proposed wording. `--only refused` runs the refused edits alone, and `--only hidden` runs them with the refused calls left out of the prompt. "Right but apart" is a correct edit of two lines that are not next to each other in the file. `replay-patch.rs.txt` is the file those edits apply to. Compare results only from the same model file and server build.

## Ten files in one session (#503)

Use a built client with the targeted tools. Check the scripted server first.

```bash
export VEX_TEST_CLIENT=/absolute/path/to/vex
python3 -B scripts/live-driver/test_ten_files.py
python3 -B scripts/live-driver/ten_files.py ../ten-scripted --client "$VEX_TEST_CLIENT"
```

One Chat pulse reads f0.rs through f9.rs in order and answers on request eleven.
Each file has 400 distinct four-digit lines. These compact rows fit one tool
result. The older probe's longer Rust lines fill a page before line 400.
The check requires all 400 lines in the result and the next request. Keep these
measurements separate from the older estimates.

The scripted server supplies synthetic counters to test collection. Only an
authorised live run on an idle loopback server with one 8,192-token slot can
measure the real cache. Use a fresh output folder and the same client.

```bash
python3 -B scripts/live-driver/ten_files.py ../ten-live --client "$VEX_TEST_CLIENT" --live http://127.0.0.1:8080
```

The relay retains each request before adding seed 901 and saves each reply.
For every request the report reads usage.prompt_tokens, timings.cache_n
(reused) and timings.prompt_n (processed). Missing or inconsistent numbers,
an incomplete read, a different order or a prompt over budget stop grading.
The output reserve is 1,024. Keep the raw files, manifest and its SHA-256.

## Release sample

Use the [scorecard at e500b9e6](https://github.com/aistar-au/vexcoder/tree/e500b9e6/tests/fixtures/read_acceptance)
in a separate checkout. Set `SCORECARD` to the root of that checkout and
`VEX_TEST_CLIENT` to an absolute path to the test client. From this directory
the following checks use only scripted replies and temporary worktrees.

```sh
export PYTHONPATH="$SCORECARD/tests/fixtures/read_acceptance"
python3 -B -m unittest test_release_sample test_ten_files
python3 -B "$PYTHONPATH/stage4.py" prepare "$FIXTURES"
python3 -B "$PYTHONPATH/stage4.py" validate "$FIXTURES"
```

The manifest assigns both clients of a pair in a fixed order, at 4096 or
8192 tokens. It covers six renames and the carriage, boundary, range and
last_line repairs. The scripted repair controls substitute independent byte
checks for Cargo. They use the actual CLI and record `source=scripted`.
Release attempts require the original Rust failure before admission, then
the named check and the independent file comparison.

For an approved study, freeze each host profile as specified in STAGE4.md.
Include `server_args`, a JSON array of executable and arguments for a fresh
server with `--host 127.0.0.1`, `--no-repack`, one slot and the literal
arguments `{port}` and `{context}` for the port and context values. Prepare
the offline Cargo cache first. Use a new Linux cgroup v2 for each invocation
with the runner already inside it. The server, client and tests inherit the
group. Run one assignment at a time, starting with position zero of each pair.

```sh
python3 -B release_sample.py "$FIXTURES" "$ARCHIVE" "$PROFILE" "$CLIENT" "$GROUP" "$ASSIGNMENT"
```

A cold attempt starts with a fresh server. A warm attempt first runs the
same assignment in a separate worktree on that server. Its ungraded files
go under `warmups/`. The relay saves the request before and after adding
the seed. Each exchange has its own identity, start time and raw reply.
After the initial Cargo checks, reset `memory.peak` and `memory.swap.peak`
for each pulse. Read both peaks through the descriptors used for the reset,
as specified in the [cgroup v2 guide](https://docs.kernel.org/admin-guide/cgroup-v2.html#memory).
The runner needs write access to both peak files. Sampling brackets the pulse
and runs every 0.4 seconds. A gap above one second stops collection. Memory
values use bytes.

After the server passes its slot check, an interruption during preparation,
warm-up or capture leaves a cancelled receipt with the available files.
The runner reports the original error. The scorecard counts the assignment
as ungraded and keeps it in the denominator. Preserve the directory for
review. An abrupt loss of power can still prevent publication of the receipt.

An independent retained-read observer may write `retained.json` to the
attempt directory before the pulse ends. Supply `recording` from task.json
and `bytes` as the measured maximum. A missing value stays null and blocks
release credit. Keep interrupted directories for review. Run the independent
scorecard on the complete archive before drawing conclusions.
