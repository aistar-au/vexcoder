# Checkpoint, machine 1 (24 December 2026, window 10:25 to 22:25 UTC)

- Branch: claude/ref05-stack-2-readbacks, pushed at 3d71415a0dd6a586bc938219c346d0391699c4d2 (1,015 tests, only the known signing test of the container fails; 50/50, 100/100, 34/34, 2/2).
- Frozen programs (scratchpad/bin, can be rebuilt from the commit; the checksum depends on the build path):
  - vex-cf25281, SHA-256 1d80d3a3ad74798f42d95b33c5d0f5ae960cf368e307b602015b0eb471de19a4
  - vex-9ddc6c2, SHA-256 c3964a496850ea21f3056c4664cd3f4dede490079c11e959dd645807fb5483db
  - vex-3d71415, SHA-256 3922bb9f9f621773e32f5610ae853267fc456e03e6efa1d6beecea841c842868
  - vex-48a2aa6, SHA-256 64c7fee2c4bc5cc58e8badf9a0df15245a4922d09056a71356d654e7bc583658
- Finished live records, vex-cf25281, scratchpad/live/cf25281/out: edit seeds 1 to 3 and broken seed 1 pass on both protocols, cut seed 1 fails on both.
- Finished live record, vex-48a2aa6: cut chat seed 1 passes (live/48a2aa6/out/cut-1).
- Finished live records, vex-cf25281 with the corrected recorder: cut seed 1 passes on both protocols (live/cf25281/out-tool2).
- Finished live record, vex-3d71415: cut seed 1 passes on both protocols (live/3d71415/out/cut-1).
- Machine 3, vex-9ddc6c2: fix messages seed 1 passes, fix chat seed 1 fails (also with 48a2aa6).
- Finished: cut and reread with vex-3d71415, seeds 1 to 3, both protocols, 12 of 12 pass. Published on the recovery branch, live/results/3d71415.
- vex-cf25281, fix chat 2: FAILS (615 s, 11 requests), result delivery: the end of the test output reached no request. vex-3d71415 passes the same scene, protocol and seed.
- FIRST FAILURE of vex-3d71415 (report of machine 3): fix messages 3 ends at the limit of 12 rounds. Edits in rounds 11 and 12 are right, the test run after them was refused by the limit. 25 of 26 on machine 3.
- SECOND FAILURE of vex-3d71415 (report of machine 3): survey chat 3, context management. The lines with 12 and 24 were in request 9, a cut removed them before request 11, rounds 11 and 12 read other parts again. 25 of 27 on machine 3.
- Finding, not changed: admission.rs cut_history also cuts to half for the request that asks for the final answer, where no next cut follows in that pulse. About 1,490 tokens stayed unused there. It is not the cause of this failure.
- After queue6: bash S/live/queue7.sh = survey chat 3 with 24 rounds.
- survey messages 3 failed like chat 3 (same calls). Machine 3: 25 of 28 runs, records at 6144756, judged here by both judges with equal causes.
- CONTROL: fix messages 3 with 12 rounds on machine 1 also FAILS at the limit (1,054 s, 13 requests). Both files right on disk, the last test run refused.
- Python judge corrected (live/tool3, and uncommitted in wt-read scenes.py): a refused test call is not a test run. The Rust judge was right. The recorder of the live runs (live/tool2) is unchanged.
- 24 ROUNDS: fix messages 3 PASSES (1,186 s, 16 requests, 15 rounds, both judged rows right). Edits in rounds 11 and 12, the passing test in round 13. Same program, same seed as the failed control. One run; the model's calls differ from the control from round 8 on.
- SEED 3 COMPLETE with vex-3d71415 (machine 3, 006f041): 9 of 12 pass. All its runs: 33 of 36, both judges here agree. Plus 12 of 12 here (cut, reread) = 45 of 48.
- 24 ROUNDS: fix chat 3 PASSES (775 s, 11 rounds, so the limit did not matter in this run).
- vex-cf25281, correct chat 2: FAILS (556 s, 13 requests), admission, refused as read-only.
- Machine 3 next: slots and --cpu-moe, then fix and survey with seeds 4 and 5, 12 rounds against 24, matched.
- Slots measured by machine 3 (b31ec9e): --ctx-size is the total, one slot stays the setting for 16 GB. --cpu-moe changes nothing without a graphics processor.
- NOT AN EXACT PAIR: the 12 and 24 round runs of fix messages 3 here have different folder names, and the name is in the test output from request 7 on. Requests 1 to 6 are equal. Machine 3 runs exact pairs with seeds 4 and 5 (same folder path, equality checked).
- vex-cf25281, fix chat 3: FAILS (698 s, 13 requests), result delivery, one of two mistakes corrected, the tests did not run after it. All 7 runs of fix and correct with this program fail.
- PUBLISHED: bf4bfe6 on claude/ref05-stack-3-recovery has the before/after tables (REF-05 3.1) and the records of cf25281, the control and the 24-round runs. Comparison complete: cf25281 fails 8 of 8 runs of fix and correct, 3d71415 passes the same 8.
- Both judges agree on all records. Python judge corrected in three small places (judge only).
- 24 ROUNDS, EXACT PAIR: survey chat 3 PASSES (1,121 s, 18 requests, 17 rounds). Messages of requests 1 to 12 equal to the failed run. Published on claude/ref05-stack-3-recovery.
- Machine 3: fix, seeds 4 and 5, 12 rounds: 4 of 4 pass with 9 rounds, no 24-round partner needed (its report, records follow). fix over five seeds: 9 of 10. vex-3d71415 now 49 of 52. Machine 3 runs correct, seeds 4 and 5.
- Machine 3: correct, seeds 4 and 5, 12 rounds: 4 of 4 pass, 9 or 10 rounds (f475ac7). correct over five seeds: 10 of 10. It now runs fix messages 3 and chat 3 with 24 rounds in the same path as its failed run, then survey messages 3 with 24.
- survey 4, exact pairs here: passes with 12 rounds (all 12 used, 584 and 495 s) and with 24 (14 used, 686 and 670 s), chat and messages.
- FAILURE: survey chat 5 with 12 rounds (733 s, 13 requests, 12 rounds used, a 13th call refused). Causes: admission (the limit), context management. All needed lines were in request 12 (5,947 tokens) and had left in request 13. Request 13 would have had about 6,770 of 6,656 tokens. The oldest exchange goes first and it held the lines with 12 and 24, so a smaller cut would NOT have saved it. Its 24-round partner runs.
- Idea, NOT done: the request for the final answer still carries the tool definitions (about 2,500 tokens), although no call may run there (B31). Without them nothing would have been cut. Price: the start of the prompt changes and is read again. Needs a decision and a check of the chat templates.
- The pairs of survey 4 are exact on both protocols (messages of requests 1 to 12 equal, ids ignored).
- survey messages 5 with 12 rounds FAILS like chat 5 (708 s). survey chat 5 with 24 rounds PASSES (897 s, 17 rounds), requests that differ from the failed run: [13].
- Machine 3 (report, not pushed yet), 24 rounds, exact pairs with its failed runs: fix messages 3 PASSES (947 s, 13 rounds), survey messages 3 PASSES (1,088 s, 17 rounds). fix chat 3 passes, not an exact pair (test duration in the output). It now runs same, edit, broken, seeds 4 and 5.
- SUM, vex-3d71415, 12 rounds: 55 of 60 runs. Of the five failures, four have a 24-round partner and all four pass. The fifth, survey messages 5, runs.
- survey messages 5 with 24 rounds PASSES (945 s, 17 rounds). ALL FIVE failed runs have an exact 24-round partner that passes. Published in REF-05 3.1.
- Running here: live/run.sh, vex-3d71415, 12 rounds: cut and reread, seeds 4 and 5, both protocols, into live/3d71415/out (finished runs are skipped).
- Text for REF-05 3.1: scratchpad/ref05-live.md, tables come from table.py when all runs are in.
- Running since 13:43: live/queue4.sh (vex-cf25281, the uncorrected program: correct, fix, survey, both protocols, seed 1, as comparison).
  To resume: bash S/live/queue4.sh (S = scratchpad; finished runs are skipped; a file S/live/STOP stops after the current run)
- Machine 3, vex-3d71415: seeds 1 and 2 complete, 24 of 24 pass, records at 80fe9ce on claude/ref05-equal-events. Since 14:14: seed 3.
- Tracker with 3d71415: 14 of 14 pass with seed 1, each record accepted by the Python and the Rust judge. reread also passes with vex-cf25281, so it does not tell the two apart.
- Seed 2 with 3d71415 complete: 16 of 16 pass (both judges). survey 2 used all 12 rounds on both protocols, the last three without progress, and answered completely.
- COMPARISON, vex-cf25281 (uncorrected), seed 1, chat: correct FAILS (admission: the change is refused as 'appears read-only', and the test run too), fix FAILS (result delivery: 5 of 38 lines of the test run reached the model, no change was made), survey passes (13 requests against 8; 55 of 201 lines of a read arrived). On messages, correct and fix fail for the same causes. vex-3d71415 passes all three on both.
- Found, open, no defect of correctness: codebase_search ranks common words as high as a rare name (30 hits without VEX_MAX_TOOL_ROUNDS in survey 2), and of its 10 hits only the first two and the last fit into one result of 2,500 characters.
- ROUND LIMIT, a decision for the user: fix chat 3 with 3d71415 passes, but it used all 12 rounds and the last three made progress (second edit, a refused command, the right test run). The margin was zero. Recommended: 24 for local models too, as for others; one constant in history.rs and an amendment of ADR-023. The rule against three rounds without progress stays. Not changed, because it doubles the longest time of a pulse on a slow machine. VEX_MAX_TOOL_ROUNDS sets it today.
- First live run with the corrected note about a removed command: fix chat 3 (report of machine 3).
- Machine 2: FINAL CANDIDATE 4d784a3e189c9a6e3adf9d5d60a8f521ea37f828 on claude/ref05-one-path (all corrections joined, 1,076 tests pass, only the signing test fails; its report). Not pushed, its push question is open; the user has the bundle (SHA-256 c7b560b5...). 137ddd1 passed 16 of 16 live. Program 4d784a3, seed 1: SEED 1 COMPLETE, 16 of 16 pass on both protocols (its report; Rust judge all 16, Python judge the first 12). SEED 3: fix and survey pass on both protocols, 20 of 20 final runs, both judges (its report). Three of the 20 used all 12 rounds and needed the last. Then seed 3: cut, correct, broken, edit, same, reread, then seed 2. correct messages used all 12 rounds, the passing test was in round 12.
- Branch claude/ref05-stack-3-recovery, pushed at b585cae, based on 3d71415: recovery room after a refused call (18e698d), all eight scenes as Rust scripts (d900881), REF-05 text B25 to B33 and window sizing (c384df6). 1,020 tests, only the signing test fails.
- Outstanding: seeds 2 and 3, joined program, final matrix, REF-05 text, published records with verdicts.
- Next: S/both.sh judges all records of 3d71415 with both judges; live table for REF-05 3.1 from collect.py.

## Checklist of the final candidate d58c946 (program 4d784a3, SHA-256 d7423b4b1230c656f6612bc065a17ce43e8fe57bb7fb936765049e0f638a479d). Report of machine 2, code not seen by machine 1

| | State |
| --- | --- |
| 1 One normalization path | Shown |
| 2 One schema-validation boundary | Shown for tool arguments. Outgoing events are made from the types and compared with the schema in tests, not validated when sent |
| 3 One execution path and call identity | Shown |
| 4 One event contract and egress writer | Shown for the local API. Headless writes its own records |
| 5 Accurate correlated readbacks | Shown |
| 6 Truthful pagination | Shown |
| 7 Bounded recovery of malformed and cut calls | Shown |
| 8 Admission with the window of the server | Shown (B21 is corrected there) |
| 9 No false repetition, no double execution | Shown |
| 10 Authoritative end | Shown for TUI and local API. Not for headless: round limit and cancel |
| 11 Live tasks on both protocols | Shown: 20 of 20 with the final program, seed 1 complete, seed 3 fix and survey |
| 12 Safe CPU configuration | Shown on Linux x86 only |
| 13 Rust regressions, hosted gates | 1,076 pass, 1 signing failure. Hosted CI, nextest, Windows: not shown |
| 14 Receipts published | 3d71415 yes. Joined program not yet |

## Live, 3d71415

| Scene, seed | Result, chat / messages | Requests | Largest prompt | Prompt tokens read | Time |
| --- | --- | ---: | ---: | ---: | ---: |
| `edit`, 1 | pass / pass | 4 / 4 | 3,755 / 3,755 | 3,648 / 3,648 | 174 s / 176 s |
| `edit`, 2 | pass / pass | 4 / 4 | 3,755 / 3,755 | 3,648 / 3,648 | 206 s / 161 s |
| `broken`, 1 | pass / pass | 6 / 6 | 3,920 / 3,920 | 3,769 / 3,769 | 203 s / 183 s |
| `broken`, 2 | pass / pass | 6 / 6 | 3,902 / 3,902 | 3,712 / 3,712 | 191 s / 213 s |
| `cut`, 1 | pass / pass | 6 / 5 | 4,818 / 4,777 | 4,673 / 4,628 | 775 s / 748 s |
| `cut`, 2 | pass / pass | 6 / 4 | 4,895 / 4,635 | 4,680 / 4,536 | 816 s / 648 s |
| `cut`, 3 | pass / pass | 4 / 6 | 4,635 / 4,863 | 4,536 / 4,673 | 619 s / 724 s |
| `same`, 1 | pass / pass | 8 / 8 | 4,092 / 4,092 | 3,875 / 3,875 | 216 s / 213 s |
| `same`, 2 | pass / pass | 9 / 9 | 4,273 / 4,273 | 3,986 / 3,986 | 260 s / 297 s |
| `fix`, 1 | pass / pass | 9 / 9 | 6,423 / 6,423 | 5,900 / 5,900 | 414 s / 368 s |
| `fix`, 2 | pass / pass | 9 / 9 | 6,385 / 6,385 | 5,889 / 5,889 | 494 s / 482 s |
| `correct`, 1 | pass / pass | 11 / 11 | 6,297 / 6,297 | 8,103 / 8,040 | 582 s / 527 s |
| `correct`, 2 | pass / pass | 11 / 11 | 6,273 / 6,273 | 8,077 / 8,021 | 697 s / 656 s |
| `reread`, 1 | pass / pass | 5 / 5 | 6,024 / 6,024 | 8,636 / 8,636 | 389 s / 369 s |
| `reread`, 2 | pass / pass | 5 / 5 | 6,021 / 6,021 | 8,636 / 8,636 | 392 s / 420 s |
| `reread`, 3 | pass / pass | 5 / 5 | 6,023 / 6,023 | 8,636 / 8,636 | 395 s / 374 s |
| `survey`, 1 | pass / pass | 8 / 8 | 6,242 / 6,242 | 7,878 / 7,878 | 433 s / 428 s |
| `survey`, 2 | pass / pass | 13 / 13 | 6,283 / 6,283 | 11,512 / 11,512 | 660 s / 724 s |

## 18:21 UTC, decisions of the user

- 24 tool rounds for a local model are decided. The change, tests, ADR-023 and REF-05 are written in the worktree of `stack-3-recovery`, not compiled yet: a live run is still going.
- Machine 2 may push its branch. Its session needs the answer of the user there.
- Second correction, separate commit: a final answer request to a local server has no tool definitions. Written, not compiled. To measure: `survey`, seed 5, both protocols, limit 12.

## 18:55 UTC

- **24 rounds**: `2ca4226`, pushed. Machine 2 joined it in `99e0caf` (pushed, nothing in main) and runs the acceptance with 24 rounds. Program SHA-256 `d9f25bab...`. Hosted run 51647720297: the two known Windows failures are expected, both in test code.
- `stack-3-recovery` head `c224acc`: review guide, `hardware.sh` for the Mac, Windows fixes of the tests, judge correction (lines printed by a command). Of 87 records one verdict changed: `same` 5 chat.
- **Final request without tool definitions** (`stack-4-final-request`): `survey` 5 chat passes with 12 rounds, exact pair, failed before. Last prompt 4,231 tokens, nothing cut. Cost 1,906 more tokens to read, 33 s. Running: `survey` 5 messages, then the full suite, then `survey` 4 on both. Runs: `live/final-r12/out`, chain `between2.sh`.
- Uncommitted in the worktree of stack-4: the rule of both judges for a last request without tools.
- The user may run `hardware.sh` on a Mac. No answer yet.

## 19:10 UTC

- `stack-4-final-request` = `0306ff84dbdc5a5d4c3143e6a14c382a5374b45b`, pushed: `survey` 5 passes on both protocols with 12 rounds (exact pairs), both judges know the last request without tools, REF-05 has the table. Not joined anywhere.
- `stack-3-recovery` = `3875b0ea93db8c03fa73dc0232945a336d5b0d95`: 68 of 73 runs with 12 rounds.
- Running here: `survey` 4 chat, then messages (`between2.sh`), records of `final-r12` to publish after that.
- Machine 2: `88105d6` pushed, not compiled; live acceptance with program of `99e0caf`. Machine 3: `40d5d90`, memory and context rows until about 20:40.

## 19:33 UTC

- `stack-3-recovery` = `51dc9415eea1b0b98a2ac1a6943cc0ed9df66761`: the five findings on `hardware.sh` are corrected, ten cases with a scripted server pass. The Mac guide has the steps for the MoE model of the records.
- The commands of arch-contracts and doc-ref-check pass on `88105d6` here, base `20ca177`. `test-targets` stops at the signing test of this container; the hosted job test-all-targets passes for the same commit.
- Final request without tool definitions: 4 of 4 (`survey` 4 and 5, both protocols). Records in `results/6c7cdb4`, staged in the worktree of stack-4 with the join of `51dc941`, commit after the suite `final3`.
- Running here: `hardware.sh` with the real server and the MoE model on the CPU, `edit` 1 on both protocols (`live/hw-cpu`), then the suite.

## 19:43 UTC

- `stack-4-final-request` = `9d755f9f430e83194be768e96b21a8c884cd3d03`, pushed, with the four records (4 of 4) and the full suite (1,024 pass, signing fails).
- `hardware.sh` with the real server on this CPU: `edit` 1 passes on both protocols, 182 s and 160 s.
- Machine 3: memory table in `277fba2`, compared with the raw logs, equal.
- Running here: integrated program of `88105d6` (`bin/vex-one`, `e572e658...`), folder `live/one`: `fix` 1, `survey` 1, `cut` 2, both protocols each. Command: `bash live/run.sh $S/live/one $S/live/tool2 $S/live/one/out "fix chat 1" ...`; finished runs are skipped.
- No new run after 21:00 UTC.

## 20:04 UTC, integrated program with 24 rounds

- Pass: machine 2 `fix` 3 messages, `survey` 5 both, `survey` 3 chat. Machine 3 `same` 1 and `reread` 1 both, `cut` 1 chat. Machine 1 `fix` 1 both.
- **Fail: `cut` 1 messages (machine 3), cause Inference.** File right, call ran once. The final answer repeated the file and reached the 800 tokens of this scene. Ends as failed, as REF-05 3.2 says. Not repeated.
- Decision for the user: a cut final answer after finished work gets no second request.
- The user has the Mac guide (chat, 19:48) and may send `vex-runs.tgz`.

## 20:35 UTC

- Machine 1, integrated program: `fix` 1, `survey` 1 (430 s, 435 s) pass on both protocols, `cut` 2 chat done, `cut` 2 messages running. Then `fix` 2 on both, last start before 21:00.

## 20:40 UTC, first runs on a Mac (reported by the user, records not seen yet)

- Integrated program, MoE model, `edit` 1 on chat and messages: pass on the CPU and with 2 layers on Metal. Metal 170 s and 165 s, CPU about 173 s and 189 s. Server memory 10,144 and 10,339 MiB, swap unchanged. GPU: 500 MiB model, 16 MiB cache, about 655 MiB in all. That is 1 of 48 repeating layers and the output layer.
- Open: does the sum of the converted file match `8c3c5cb7...`? Records wanted: `vex-runs.tgz`.
- Running there: `fix` 3 messages, `survey` 5 both, `survey` 3 chat, Metal and then CPU.
- Integrated program in the cloud: 14 of 16. Both failures are `cut` with a closing text over 800 tokens.

- 20:48 UTC: the Mac's converted model is a **separate file**: SHA-256 `4644cde984d90702f7e0e75c9b4b382521a745a830f91454f7348594a6e659ec`, 13,292,481,120 bytes, same source `2841aa31...2533`. Its runs are not exact pairs with the cloud. CPU against Metal on the Mac is one model file.

## 20:50 UTC

- Machine 3 `6ff29f99`: 11 of 12 with the integrated program, checked here with both judges. `correct` 1 messages used 17 rounds; the first change of a file came with call 13, so a limit of 12 would have ended it with no change made. This is the first run of the integrated program that needs the new limit.
- Machine 1: `fix` 2 chat passes (460 s), `fix` 2 messages is the last run. In all 21 of 23, with 4 of machine 2 as reported.

## 20:57 UTC

- Integrated program, all live runs finished: **30 of 32** (machine 1 7 of 8 in `66d7db1`, machine 2 12 of 12 in `c206394`, machine 3 11 of 12 in `6ff29f99`). Both failures: `cut`, closing text over 800 tokens, file right.
- Mac: the user's local session makes `vex-runs.tgz` and a text file after eight runs, and the user attaches them. No access to the Mac from here: the user declined the permission. Do not ask again.

## 21:04 UTC

- Final checklist: REF-05 8.3 in `84069caa900dca53e1aaf75b823940012d5c51d1`. Rows 1 to 10 read here in the code of `c206394`.
- Machine 3 is finished: `91c8c976`. Machine 2: hosted CI 8 of 8, its local checks are still to report.
- Left: records from the Mac, closing report after 22:25 UTC, delete the scheduled task.

## 21:12 UTC

- Machine 2 is finished: `ee695a9a127adcf5e477648cba642b60e9599071`, hosted CI 8 of 8, 1,078 tests pass, signing fails in the container. All 32 records judged there too: 30 pass.
- The commands of arch-contracts and doc-ref-check pass here on `ee695a9` (base `20ca177`; test-targets is the hosted job).
- Running: the whole REVIEW.md block from a fresh clone.
- 21:15 UTC, Mac as reported: `fix` 3 messages passes with 2 layers on Metal, 640 s (cloud CPU 681 s), about 16 tokens/s read, 4.9 written.

## 21:24 UTC, the exact model file on a Mac

- Cause of the other sum: combined multiply-add. The conversion library here has none (x86-64 baseline), an ARM compiler uses it by default. Tested with a small model, ARM tool under emulation: default 1,015,309 bytes differ, with `-ffp-contract=off` 0 bytes differ (gcc 13). clang is being tested.
- Releases are not allowed for this session, so no upload. The user said yes to a free upload, then rerun the Mac tests with the exact file in new folders.

- 21:31 UTC: clang 18: default 297 bytes differ, with the option 0. Mac guide corrected in stack-3-recovery. The user gets the steps in chat: stop the queue after the current run, convert again, new folders moe-exact-*.

- 21:35 UTC hourly check: nothing running here, machines 2 and 3 finished with no open work. Open: Mac checksum and records from the user; closing report after 22:25 UTC, then delete the scheduled task.

- 21:45 UTC, reported by the user: the Mac now has the exact model file (sum 8c3c5cb7…95b0, 93 s). 12 runs started: exact-cpu, then exact-metal-2, 4 threads. The earlier Mac results were deleted there, so the earlier times are reports without records. Waiting for vex-runs.tgz.

## Replay of recorded answers (asked by the user, checked here)

- Script in the scratchpad (replay/). The 32 final records replayed without a model against the integrated program in about 23 s on 4 cores: same verdict for all 32, `broken` included. Controls: 6 rounds fails 18 more; program of cf25281 with the same answers fails 16 more. Differences in prompts only from workspace paths.
- Not in the repository. A changed prompt makes the recorded answer no evidence.

- User: Duet prepares rented GPU machines. No replay test authorised yet.

## 22:36 UTC, session window closed

- Verified subset: REF-05 8.3 and the result folders named there. Hosted checks read again: 20ca177 12 of 12, 8aab6ea 12 of 12, ee695a9 8 of 8.
- Outstanding: Mac records, GPU records, joining 9d755f9, second request for a cut closing text, path in the list_directory error, replay test. Scheduled task deleted.

- 23:07 UTC: kit reviewed (files equal, review 30 of 32, resume works, its GPU check refuses a server without GPU; CPU smoke stopped at the wish of the user). gpu/vex-gpu.sh written and tested here without CUDA up to the first case. No GPU run yet.

- 23:20 UTC: Mac records received, 12 of 12 pass both judges, published in stack-3-recovery 07e9acf1709962860073e76aa14103c81e0e31c9. The user will add a card at Modal and run the GPU set. Only NVIDIA is open.

- 25 Dec 01:50 UTC: T4 run built everything and the exact model, then stopped before case 1: port 8080 in use; continue with PORT=18080, vex-gpu.sh fixed. L4 records (32, ee695a9) checked here: sums equal to branch claude/vexcoder-gpu-run-prep-ud9bca 2098528c, both judges 31 of 32 (correct-1-messages: inference). That branch also changes src (repeated text, frame limit); no hosted checks. Do not publish the L4 records twice.

- 25 Dec 02:08 UTC: general script gpu/vex-live.sh (sha256 eb0c8e59...) tested here: CPU, full setup with given model, edit-1-chat [] in 178 s, repeat skips in 22 s. Untested: NVIDIA, Metal, download and conversion. Other session: 88d888e9 five edit/search faults verified (967 unit tests pass, each new test fails alone on the old code); no second parser/schema/event path. It is changing input to count the whole prompt: check send_message.rs:396, judge.rs:112, repeated usage events, chat cached_tokens. T4 run going with PORT=18080.

- 25 Dec 02:20 UTC: T4 run 8 of 8 so far. User wants next, after T4 is verified: Rust tests of real code edits in a Rust file of about 300 lines, find without regex, fast, and a real git patch for apply_patch (today it takes the whole file, no diff). Candidate file src/api/stream/sse_framing.rs (306 lines). Other session has scenes locate, twins, crlf for edit_file. New commits 215e203f and 6d61526e under test here. TPU: pinned server has no backend for it.

- 25 Dec 03:00 UTC: gpu/vex-live.sh now downloads beside the builds, runs in the background (start, watch, status, stop), keeps programs and results in SAVE (Drive). Guide: gpu/colab-guide.md. Test of the restore runs here. User asked for a Colab terminal guide; send both after the test passes.

- 25 Dec 03:20 UTC: T4 records verified (30 of 32, both judges), published in stack-3-recovery b4b7256b as results/ee695a9-t4. Extra L4 seeds: 274 cases, 266 pass both judges, sums ok, not published. Upload vex-gpu-results-2 and -2_2 are the same file. Token-change counterchecks B and C fail as wanted. Verifying cc1e282a (history_removed event, rust/patch scenes, fixed-string search): scratch verify.out. Restore test of vex-live.sh still to run after that.
