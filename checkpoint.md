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
- Running: live/queue3.sh (last run: cut messages 3), then live/queue4.sh (vex-cf25281, the uncorrected program: correct, fix, survey, both protocols, seed 1, as comparison).
  To resume: bash S/live/queue3.sh; bash S/live/queue4.sh (S = scratchpad; finished runs are skipped; a file S/live/STOP stops after the current run)
- Machine 3, vex-3d71415: seed 1 complete, 12 of 12 pass, records on claude/ref05-equal-events, results/3d71415-machine-3. Since 12:49: seed 2 of all six scenes, fix first, then seed 3.
- Tracker with 3d71415: 14 of 14 pass with seed 1, each record accepted by the Python and the Rust judge. reread also passes with vex-cf25281, so it does not tell the two apart.
- To publish at the end: results/3d71415, reread and same as plain records for the Rust test, the others as gz.
- Seed 2 so far with 3d71415: cut and reread pass on both protocols (both judges), fix on both and survey chat pass (report of machine 3). survey chat 2 used all 12 rounds, the last three without progress, and answered completely.
- Decided: the limit of 12 tool rounds stays, fix needed 9 requests with 3d71415.
- Machine 2: claude/ref05-one-path 137ddd1 (joined with 3d71415), not pushed, its push question is open. Live with 137ddd1, seed 1, Rust recorder: 8 of 16 done, all pass (edit, broken, cut and same on both protocols; its report). Then it joins 18e698d and d900881.
- Branch claude/ref05-stack-3-recovery, pushed at 97d17fb, based on 3d71415: recovery room after a refused call (18e698d), all eight scenes as Rust scripts (d900881), REF-05 text B25 to B33 and window sizing (c384df6). 1,020 tests, only the signing test fails.
- Outstanding: seeds 2 and 3, joined program, final matrix, REF-05 text, published records with verdicts.
- Next: S/both.sh judges all records of 3d71415 with both judges; live table for REF-05 3.1 from collect.py.

## Live, 3d71415

| Scene, seed | Result, chat / messages | Requests | Largest prompt | Prompt tokens read | Time |
| --- | --- | ---: | ---: | ---: | ---: |
| `edit`, 1 | pass / pass | 4 / 4 | 3,755 / 3,755 | 3,648 / 3,648 | 174 s / 176 s |
| `broken`, 1 | pass / pass | 6 / 6 | 3,920 / 3,920 | 3,769 / 3,769 | 203 s / 183 s |
| `cut`, 1 | pass / pass | 6 / 5 | 4,818 / 4,777 | 4,673 / 4,628 | 775 s / 748 s |
| `same`, 1 | pass / pass | 8 / 8 | 4,092 / 4,092 | 3,875 / 3,875 | 216 s / 213 s |
| `fix`, 1 | pass / pass | 9 / 9 | 6,423 / 6,423 | 5,900 / 5,900 | 414 s / 368 s |
| `correct`, 1 | pass / pass | 11 / 11 | 6,297 / 6,297 | 8,103 / 8,040 | 582 s / 527 s |
| `reread`, 1 | pass / pass | 5 / 5 | 6,024 / 6,024 | 8,636 / 8,636 | 389 s / 369 s |
| `reread`, 2 | pass / pass | 5 / 5 | 6,021 / 6,021 | 8,636 / 8,636 | 392 s / 420 s |
| `survey`, 1 | pass / pass | 8 / 8 | 6,242 / 6,242 | 7,878 / 7,878 | 433 s / 428 s |
