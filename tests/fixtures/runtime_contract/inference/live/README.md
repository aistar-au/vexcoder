# Recorded runs through the local API

Two parts: two runs of one small task with `5aed2b8`, and [whole tasks](#whole-tasks) for later programs.

## Two runs with 5aed2b8

[Specification](../../../../../TASKS/REF-05-16gb-local-inference.md), section 3.1. These runs check that a real model works with the runtime contract. They say nothing about speed and are not part of the comparison in `../matrix.json`.

| | chat-compat | messages-v1 |
| --- | --- | --- |
| Program | commit `5aed2b8`, SHA-256 `77527f85b6bd09fc4adaae4baf627bb3ef285ea24b73f6d6f063c450c971c867` | the same |
| Task | Read `settings.toml`, change one value, read it again, answer from the file | the same |
| Requests to the model, tool calls | 4, 3 | 4, 3 |
| Checks that fail | 0 | 0 |
| Events of the local API | 333 | 333 |
| Peak memory of the server | 12,920 MiB | 13,409 MiB |

Setup as in [the other records](../README.md): the same model file, server options, window of 8,192 and seed 1. The project was a new Git repository with one file. The approval was given over the API.

| File | Content |
| --- | --- |
| `chat.record.json`, `messages.record.json` | Every request to the model, every answer as it was streamed, every event of the local API, the file before and after |
| `live.py` | `record` makes a record, `mock` does it with a scripted server, `check` reads only the records |
| `check.txt` | Output of `check` |

```bash
cd tests/fixtures/runtime_contract/inference/live
python3 live.py check .
VEX=../../../../../target/debug/vex python3 live.py mock /tmp/trial chat
```

`check` needs the Python package `jsonschema`. It is a research tool and no part of the program.

**What the check compares.** The question and the newest results are in every request. Each call of the server is the same call in the runtime. The arguments fit the schema that was sent. One runtime name goes from the start of a call to its result, the API and the next request. The status is typed, although the file contains the words denied, cancelled and error. The file on disk has the one change. Every event fits `schemas/runtime_envelope_v1.json`. Eight kinds of damage to a copy of each record were tried, and `check` rejected all 16.

**Credentials.** The records hold only the names of the request headers. The runs used no real key.

### Not shown

- One run for each protocol. This is no rate of success.
- No context was removed, because the task is short. Section 3.1 has a run where it was.
- An approval does not name its call, and the name that the provider gave a call is not kept. Both belong to issue 453.
- The local API used the default window of 8,192, which is the window of the server here. It does not ask the server. This is defect B21.
- Both answers say that both values were updated. The model changed one, and the other already had its value. The two numbers are right.
- No denied, cancelled or cut call. The cases in `../../ingress` cover those with a scripted server.

## Whole tasks

[How to check these records without a model](REVIEW.md).

`scenes.py` records a whole task and judges it from the record. `tasks.py` holds the tasks, `runs.sh` starts a fresh server for each run, `setup.py` keeps the SHA-256 of the program, model, server and recorder. These are research tools. The rules they found are tests in `tests/runtime_integration/`.

| Scene | What is hard |
| --- | --- |
| `edit` | Read, change, read again |
| `broken` | The recorder takes the new text out of the first change, so the program has to refuse it and the model has to repair it |
| `cut` | The answer limit is 800 tokens and the file needs more |
| `same` | Four different commands with the same empty output |
| `fix`, `correct` | Two mistakes in two files, a failing test. `correct` asks for it in other words |
| `reread` | Three long files, then the first one again after its first reading has left the prompt |
| `survey` | A question about this repository, with the answer in two files |

```bash
cd tests/fixtures/runtime_contract/inference/live
VEX=PROGRAM SERVER=SERVER_PROGRAM MODEL=MODEL_FILE ./runs.sh OUT "edit chat 1" "edit messages 1"
python3 scenes.py check OUT/*-1
SCENE=edit VEX=PROGRAM python3 scenes.py mock /tmp/trial chat
```

`OUT` has to be outside the repository. A run passes only if every row of `check` is ok and the hard part really happened. Each failed row names its cause: parsing, admission, execution, result delivery, context management or inference. The commands that the recorder allows are in `PROGRAMS`. A denied command is a decision of the recorder and no defect of the program.

### Other hardware

[`hardware.sh`](hardware.sh) runs the scenes on Linux and macOS with the recorder in Rust: without a graphics processor, with some layers on it or with all. The [Mac guide](../../../../../docs/src/macos-16gb.md) has the commands. It checks the sums again at each start, stops if the server did not place the model as asked, and repeats a run whose record is not whole. It was tried on Linux, **not yet on a Mac** and not with a graphics processor.

### In Rust

`tests/runtime_integration/live*.rs` records and judges the same scenes with the test provider and the event types of the program. `scenes.json` holds the tasks. `results/PROGRAM/verdicts.json` holds the failed rows of each published record, and an ordinary test run judges the records again. `VEX_LIVE_RESULTS` names one more folder.

```bash
LIVE_SCENE=edit LIVE_PROTOCOL=chat LIVE_SERVER=http://127.0.0.1:8080 LIVE_RECORD=/tmp/edit-1-chat.record.json LIVE_PROGRAM=PROGRAM \
  cargo test --test runtime_integration record_a_task_of_a_real_model -- --ignored --nocapture
```

| Folder of `results` | Runs |
| --- | --- |
| `cf25281` | Before the corrections. `broken`, seed 1, as plain files. 13 more runs compressed: `fix` and `correct` fail in all eight, `cut`, `reread` and `survey` pass. `verdicts-compressed.json` has their causes, `records.sha256` the sums of the unpacked files |
| `3d71415` | `reread` and `cut`, seeds 1 to 3, both protocols, and `cut` 4 on chat-compat. All 13 pass. `reread` seed 1 is a plain file that the tests judge. The others are compressed to keep the repository small: unpack them into one folder with a `verdicts.json` and name it in `VEX_LIVE_RESULTS` |
| `3d71415/again` | `fix`, messages-v1, seed 3, a second time after it had failed on another machine. It fails again. Not counted |
| `3d71415/rounds-24` | Runs with `VEX_MAX_TOOL_ROUNDS=24`. `fix`, seed 3, passes on both protocols, `survey`, seed 3, on chat-compat. The first 12 requests of `survey` have the same messages as in the failed run |
| `137ddd1` | All eight scenes with the canonical runtime API joined, seed 1, both protocols, recorded by the Rust recorder. All 16 pass. Four starts before them, `reread` and `survey`, are not published and not counted: the server did not start, because another one still had its port, and they ended within a second |
| `4d784a3` | The same with the correction of the cut call, limit of 12 rounds: all scenes with seed 1, `fix` and `survey` with seed 3 on both protocols, `cut` with seed 3 on chat-compat. All 21 pass. Three of them needed the last of the 12 rounds: `correct` seed 1 on messages-v1 and `survey` seed 3 on both |
| `99e0caf` | The same program with the default of 24 rounds, no variable set: `fix`, `survey` and `correct` with seed 3, `survey` with seed 5, `broken` and `edit` with seed 1. All 12 pass. The five runs that `3d71415` failed with 12 rounds are among them: `fix` 3 on messages-v1, `survey` 3 and 5 on both. None of the 12 used more than 12 rounds |
| `88105d6` | The same source on another machine, 24 rounds: `fix` 1 and 2, `survey` 1 and `cut` 2, both protocols. 7 of 8 pass, `cut` 2 fails on chat-compat |
| `ee695a9-l4` | The 32 runs of `99e0caf` and `88105d6` again, with the whole model on a graphics card of 24 GB. 31 of 32 pass, `correct` 1 fails on messages-v1. [Receipt](results/ee695a9-l4/RECEIPT.md) |
| `ee695a9-l4-seeds` | The same program, card and model with seeds that no run had before: all eight scenes, both protocols, 17 whole rounds and two runs. 266 of 274 pass. All records are in one archive. [Receipt](results/ee695a9-l4-seeds/RECEIPT.md) |
| `3d71415/pairs-12`, `3d71415/pairs-24` | `survey`, seeds 4 and 5, both protocols, with 12 and with 24 rounds in the same folder path. Messages of requests 1 to 12 are equal. With 12, seed 5 fails on both. With 24, all pass |

The other runs of `3d71415`, 56 with the default limit, are in commit `40d5d90`, folder `results/3d71415-machine-3`, with the three failures.

Both judges give the same verdicts for all of these records. `scenes.py` was corrected for that in two places, only in the part that judges. The Rust judge has one more row: a change that is reported as done must be in the file. The Python tools stay until the Rust recorder has recorded each scene.

## The seven Git tools

`git_tools.py` runs seven cases on both protocols: status, unstaged and staged changes over
several pages, log, show, add and commit. The task never names a tool. Git itself says what is
right, and the Rust parser and argument check read each recorded answer again. `VEX_REV` is the
commit, `VEX_SERVER` the model server, `VEX_LAB_ROOT` the folder with the model. `SEEDS` repeats
the cases. Every case leaves an archive in `save`, also when it fails.
