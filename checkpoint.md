# Checkpoint, machine 1 (24 December 2026, window 10:25 to 22:25 UTC)

- Branch: claude/ref05-stack-2-readbacks, pushed at 9ddc6c2e32c6bd8b91b895f8c801a10a34f23155 (accounting corrected; 1,007 tests, 50/50, 100/100, 34/34, 2/2).
- Frozen programs (scratchpad/bin, can be rebuilt from the commit; the checksum depends on the build path):
  - vex-cf25281, SHA-256 1d80d3a3ad74798f42d95b33c5d0f5ae960cf368e307b602015b0eb471de19a4
  - vex-48a2aa6, SHA-256 64c7fee2c4bc5cc58e8badf9a0df15245a4922d09056a71356d654e7bc583658
- Finished live records, vex-cf25281, scratchpad/live/cf25281/out: edit seeds 1 to 3 and broken seed 1 pass on both protocols, cut seed 1 fails on both.
- Finished live record, vex-48a2aa6: cut chat seed 1 passes (live/48a2aa6/out/cut-1).
- Running: scratchpad/live/queue1.sh (vex-9ddc6c2: cut and reread on both protocols; then vex-cf25281 with the corrected recorder: cut on both, reread chat).
  To resume: bash S/live/queue1.sh (S = scratchpad; finished runs are skipped; a file S/live/STOP stops it after the current run)
- Machine 3: the other seven scenes, both protocols, seed 1, vex built from 48a2aa6.
- Machine 2: claude/ref05-one-path, not pushed, its push question is open.
- Outstanding: integration with machine 2, final matrix, REF-05 text, Rust versions of the recorder and the receipt check.
- Next: judge each finished run, then the Rust recorder, then the test merge with machine 2.
