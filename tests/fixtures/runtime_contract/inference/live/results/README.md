# Recorded runs of machine 3

Whole tasks of the local 3-bit coder on 4 cores without a graphics card. One folder for each revision of the program. The recorder and its checks are in the revision named in `setup.json`, folder `inference/live`.

| File | Content |
|---|---|
| `setup.json` | Program, model, server, options and machine, with SHA-256. The program of the server is written as `props-server` |
| `runs.jsonl` | Time, memory and disk reads of each run, in the order of the runs |
| `check.txt` | Output of `scenes.py check`: every row, passed or failed |
| `*.record.json.gz` | Every request, answer, event and change. Only the path of the work folder is replaced, by `WORK` |
| `records.sha256` | SHA-256 of each record as it was written and as it is published |

A failed run stays here as it is. It is not repeated with the same program.

| Program | Run | Result |
|---|---|---|
| `48a2aa6` | fix, chat | Failed. The last test ran after the round limit and its result did not reach the model |
| `9ddc6c2` | fix, chat | Failed. The last change ran after the round limit, so the model did not test it. `write_file` on a file that existed said completed and wrote nothing, which `check.txt` does not show |
| `9ddc6c2` | fix, messages | Passed |
| `3d71415` | fix, chat and messages | Passed. 9 requests, largest prompt 6,423, nothing removed. The corrections since `9ddc6c2` were not reached |
| `3d71415` | survey, chat and messages | Passed. Four results were removed before the last request and not read again |
| `3d71415` | same, chat and messages | Passed. Four commands with the same empty output, each ran once. `changed_files` at the end of the pulse is empty, although the commands wrote a file |
| `3d71415` | correct, chat and messages | Passed. Five results were removed at 6,297 tokens, between the two changes, and not read again. 10 rounds of 12 |
| `3d71415` | edit, chat and messages | Passed |
| `3d71415` | broken, chat and messages | Passed. The incomplete change was refused before the approval, and the model made it again |

With seed 1 the two protocols made the same calls in each scene. Twelve runs are therefore six cases, each over two protocols. The corrections for calls after the round limit, for `write_file` on a file that exists and for the note about removed commands were not reached.
