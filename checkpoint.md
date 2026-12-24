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
- Finished live record, vex-3d71415: cut messages seed 1 passes (live/3d71415/out/cut-1).
- Machine 3, vex-9ddc6c2: fix messages seed 1 passes, fix chat seed 1 fails (also with 48a2aa6).
- Running since 11:41: live/queue2.sh (vex-3d71415: cut and reread on both protocols; then vex-cf25281: reread chat).
  To resume: bash S/live/queue2.sh (S = scratchpad; finished runs are skipped; a file S/live/STOP stops it after the current run)
- Machine 3: 3d71415, scenes fix, survey, same, correct, edit, broken, both protocols, seed 1, then seed 2.
- Machine 2: claude/ref05-one-path, not pushed, its push question is open. It joins 3d71415 on its machine and then runs the scenes with the joined program.
- In work, not committed, scratchpad/wt-read: the room for a cut call stays when the complete call is refused (two findings of machine 2), and all eight live scenes as scripts in Rust (live_script.rs). Goes to a new branch claude/ref05-stack-3-recovery, based on 3d71415. To do when no inference runs: compile, test, counter-check, push.
- Outstanding: joined program, final matrix, REF-05 text, published records with verdicts.
- Next: judge each finished run (S/live/judge.sh and the Rust judge with VEX_LIVE_RESULTS), REF-05 text is ready: ref05-new.py FILE COMMIT, then the live table from collect.py.
