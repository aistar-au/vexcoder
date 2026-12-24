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
- Running since 12:31: live/queue3.sh (vex-3d71415: reread and cut, seeds 2 and 3, both protocols).
  To resume: bash S/live/queue3.sh (S = scratchpad; finished runs are skipped; a file S/live/STOP stops it after the current run)
- Machine 3, vex-3d71415, seed 1: fix, survey and same pass on both protocols; records on claude/ref05-equal-events, results/3d71415-machine-3. Running: correct, then edit, broken; then seeds 2 and 3, fix first.
- Tracker with 3d71415: 10 of 14 pass, each accepted by the Python and the Rust judge: cut, fix, survey, same and reread on both protocols. reread also passes with vex-cf25281, so it does not tell the two apart.
- To write into REF-05 3.8: changed_files of pulse_end holds the files of the file tools, not those that a command changed (seen in same).
- To publish at the end: results/3d71415, reread and same as plain records for the Rust test, the others as gz.
- Decided: the limit of 12 tool rounds stays, fix needed 9 requests with 3d71415.
- Machine 2: claude/ref05-one-path, joined with 3d71415 as 137ddd1, not pushed, its push question is open. It runs all eight scenes on both protocols with 137ddd1, then joins the recovery branch.
- Branch claude/ref05-stack-3-recovery, pushed at b9cf141, based on 3d71415: recovery room after a refused call (18e698d), all eight scenes as Rust scripts (d900881), REF-05 text B25 to B33 and window sizing (c384df6). 1,020 tests, only the signing test fails.
- Outstanding: joined program, final matrix, REF-05 text, published records with verdicts.
- Next: judge reread; live table for REF-05 3.1 from collect.py; judge machine 3's records with the Rust judge.
