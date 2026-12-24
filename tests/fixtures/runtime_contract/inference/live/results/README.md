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
| `3d71415` | all six scenes, chat and messages, seeds 1 and 2 | Passed, 24 of 24. See the next table |
| `3d71415` | fix, chat, seed 3 | Passed with all 12 rounds |
| `3d71415` | fix, messages, seed 3 | Failed: round limit |
| `3d71415` | survey, chat and messages, seed 3 | Failed: context management |
| `3d71415` | same, correct, edit and broken, chat and messages, seed 3 | Passed, 8 of 8 |
| `3d71415` | fix and correct, chat and messages, seeds 4 and 5 | Passed, 8 of 8 |
| `3d71415` | same, edit and broken, chat and messages, seeds 4 and 5 | Passed, 12 of 12 with the corrected judge. 10 of 12 with the original one: same seed 5, see below |
| `3d71415` with 24 rounds | fix, chat and messages, and survey messages, seed 3 | Passed, 3 of 3 |
| `99e0caf`, integrated | same and reread, seeds 1 and 3, cut and correct, seed 1, chat and messages | Passed, 11 of 12. Failed: cut messages 1, the final answer was cut |

## `3d71415`, seeds 1 and 2

| Scene | Requests | Largest prompt | Results removed | Note |
|---|---|---|---|---|
| fix | 9, 9 | 6,423, 6,385 | 0, 0 | |
| survey | 8, 13 | 6,242, 6,283 | 4, 7 | Seed 2 used all 12 rounds. Three searches by meaning missed the function, one search for the text found it. The model obeyed the request for a final answer |
| same | 8, 9 | 4,092, 4,273 | 0, 0 | Four commands with the same empty output, each ran once. `changed_files` at the end of the pulse is empty, although the commands wrote a file |
| correct | 11, 11 | 6,297, 6,273 | 5, 5 | Removed between the two changes and not read again |
| edit | 4, 4 | 3,755, 3,755 | 0, 0 | The same calls and counts with both seeds |
| broken | 6, 6 | 3,920, 3,902 | 0, 0 | The incomplete change was refused before the approval, and the model made it again |

For one seed the two protocols made the same calls in each scene, so 24 runs are twelve cases, each over two protocols. The times of seed 2 are often longer for the same work: the speed of the machine changed. Not reached with these two seeds: a call after the round limit, `write_file` on a file that exists, and the note about a removed command.

## `3d71415`, seed 3

9 of 12 runs passed. All three seeds together: 33 of 36 runs, and 16 of 18 cases, where a case is a scene with a seed and both protocols have to pass.

- fix, chat: passed in 808 s. Round 11 was a command in the wrong form, which was refused. Round 12 was the last chance for the test. The note about a removed command, with its exit code, was in the prompt.
- fix, messages: both changes are correct in the files, but the model could not test them. Rounds 7 to 10 repeated three reads and a test, the changes came in rounds 11 and 12, and call 13 was refused because the limit was reached. `check.txt` counts that refusal under admission, although the program did what it should. The judge of this revision also reported result delivery, because it took the refused call for a test run. That was an error of the judge. `check.txt` is made with the correction: in the list of tests after the last change, only calls that ran count. The answer does not claim that the tests passed.
- survey, chat and messages, with the same calls and the same answer: request 9 held the whole answer, and the model went on reading. The read with the default values was removed before request 11, and the search hit with the function before the last request. The answer names another function.

The two protocols parted here at round 9 of fix.

| Scene | Requests | Largest prompt | Results removed | Seconds, chat and messages |
|---|---|---|---|---|
| fix | 13, 13 | 6,331, 6,324 | 7, 7 | 808, 836 |
| survey | 13, 13 | 6,304, 6,304 | 10, 10 | 815, 761 |
| same | 8, 8 | 4,128, 4,128 | 0, 0 | 261, 200 |
| correct | 10, 10 | 6,188, 6,188 | 4, 4 | 587, 623 |
| edit | 4, 4 | 3,755, 3,755 | 0, 0 | 189, 176 |
| broken | 6, 6 | 3,901, 3,901 | 0, 0 | 227, 237 |

In this table the two values are chat and messages.

## `3d71415`, fix and correct with seeds 4 and 5

These runs ask whether the limit of 12 rounds matters beyond seed 3. The plan was a second run with 24 rounds for each run that uses all 12. None did, so there is no run with 24 rounds here. That says that 12 rounds were enough in these cases. It does not say what 24 rounds would change.

| Scene, seed | Rounds used | Requests | Largest prompt | Results removed | Seconds, chat and messages |
|---|---|---|---|---|---|
| fix 4 | 9, 9 | 10, 10 | 6,385, 6,385 | 4, 4 | 645, 583 |
| fix 5 | 9, 9 | 10, 10 | 6,506, 6,514 | 5, 5 | 591, 711 |
| correct 4 | 10, 10 | 11, 11 | 6,318, 6,318 | 4, 4 | 697, 661 |
| correct 5 | 9, 9 | 10, 10 | 6,204, 6,523 | 4, 5 | 548, 523 |

With 12 rounds and five seeds, fix passed 9 of 10 runs and correct 10 of 10. All runs of this program together: 41 of 44, and 20 of 22 cases.

## `3d71415` with 24 rounds, seed 3

Folder: `3d71415-rounds-24-machine-3`. The program is the same. A script sets `VEX_MAX_TOOL_ROUNDS=24`, because the recorder removes such variables. The folder path was the same as in the runs with 12 rounds, because paths are part of the test output. The runs with 12 rounds stay in `3d71415-machine-3`.

| Run | 12 rounds | 24 rounds | Rounds used of 24 | Equal requests from the start |
|---|---|---|---|---|
| fix messages 3 | Failed, 836 s | Passed, 947 s | 13 | 12 of 12, an exact pair |
| survey messages 3 | Failed, 761 s | Passed, 1,088 s | 17 | 12 of 12, an exact pair |
| fix chat 3 | Passed | Passed, 904 s | 11 | 6, not an exact pair |

Requests are compared after the random ids of the calls are replaced by their order.

- In the two exact pairs only the limit is different, so the limit decided the result.
- survey messages 3 passes because it reads again. Rounds 11 to 17 repeat calls whose results had been removed from the prompt. More rounds do not change that removal.
- The runs of fix chat 3 part at request 7. The test output says `Ran 12 tests in 0.003s` in one and `0.002s` in the other. The same seed, program and path do not give the same run once a test duration is in the prompt. A single result of fix or correct carries that chance.

## `3d71415`, same, edit and broken with seeds 4 and 5

| Scene, seed | Rounds used of 12 | Seconds, chat and messages |
|---|---|---|
| same 4 | 7, 7 | 276, 236 |
| edit 4 | 3, 3 | 203, 190 |
| broken 4 | 5, 5 | 224, 230 |
| same 5 | 10, 10 | 300, 294 |
| edit 5 | 3, 3 | 170, 204 |
| broken 5 | 5, 5 | 195, 216 |

Two verdicts for same seed 5. `check.txt` is the original judge: FAIL on both protocols, "the model was shown what its answer rests on". `check-corrected.txt` is the judge of commit c224acca: both pass. In both runs the four commands ran once each in order, `marks.txt` has the four lines, and the answer names them in order. The model read the file with `cat marks.txt`, and the original judge looks only for the line numbers of `read_file`. The whole output was in the last request. The correction is for the scene `same` only.

All records in both folders were judged again with the corrected judge. Only these two verdicts changed. `verdicts-compressed.json` has the causes of the corrected judge for the second judge, which is written in Rust.

All runs of this program with 12 rounds in `3d71415-machine-3`: 53 of 56, and 26 of 28 cases. The three failures are fix messages 3 and survey 3 on both protocols.

## `99e0caf`, the integrated program, seeds 1 and 3

Folder: `99e0caf-machine-3`. This program puts the work of the machines together. The limit is 24 rounds, its default for a local model, and no variable is set. The recorder is the test binary of the same commit, and each run has a fresh server. `check.txt` is the judge of commit c224acca. SHA-256 of the program: `d9f25bab6cfc9ad6908371d98d67e8d312a80bd71698764ceeb07cc36a9f1bf7`. Machine 2 built the same bytes.

11 of 12 runs passed, and 5 of 6 cases. All 12 runs reached what their scene asks for.

| Scene, seed | Result, chat and messages | Rounds used of 24 | Largest prompt | Results removed | Seconds |
|---|---|---|---|---|---|
| same 1 | Passed, passed | 7, 7 | 4,099, 4,099 | 0, 0 | 217, 214 |
| reread 1 | Passed, passed | 4, 4 | 6,024, 6,024 | 2, 2 | 427, 426 |
| cut 1 | Passed, **failed** | 4, 5 | 4,736, 4,794 | 0, 0 | 698, 785 |
| correct 1 | Passed, passed | 12, 17 | 6,342, 6,518 | 5, 8 | 599, 809 |
| same 3 | Passed, passed | 6, 6 | 4,029, 4,029 | 0, 0 | 204, 198 |
| reread 3 | Passed, passed | 4, 4 | 6,023, 6,023 | 2, 2 | 414, 387 |

- cut messages 1, cause inference: `write_file` was cut at 800 tokens and did not run. The model had 1,600 tokens for the next try, and the complete call ran once. The file is right and has the same bytes as in the run over chat. Then the model repeated the whole file in its final answer. This answer was cut at 800 tokens, and the program ended the pulse as failed with "The answer is incomplete". That is the specified end of a cut text without a call: REF-05, 3.2. The scene sets the limit of 800 tokens on purpose. The run counts as failed and was not repeated.
- The two runs of cut 1 are no comparison of the protocols: the model listed a folder once more over messages.
- correct messages 1 needed more than the 12 rounds of the older programs. It made its second change in round 15 and the passing test in round 17.
- reread: the first log had left the prompt. The model read it again and got all 30 lines, not a note that the file had not changed.
- In each run the recorder writes one panic of `live_relay.rs`, "EOF while parsing a value". The program first asks the path of the model with an empty request to find the protocol, and this recorder does not expect that. All requests of the task are in the records. Commit c224acca corrects the recorder.
