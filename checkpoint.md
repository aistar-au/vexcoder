# Checkpoint, machine 1 (24 December 2026, window 10:25 to 22:25 UTC)

- Branch: claude/ref05-stack-2-readbacks, pushed at bee6b20676ef31ccb6f527c325c6fe4f2d094ece. Program source 48a2aa6.
- Frozen programs (scratchpad/bin, can be rebuilt from the commit; the checksum depends on the build path):
  - vex-cf25281, SHA-256 1d80d3a3ad74798f42d95b33c5d0f5ae960cf368e307b602015b0eb471de19a4
  - vex-48a2aa6, SHA-256 64c7fee2c4bc5cc58e8badf9a0df15245a4922d09056a71356d654e7bc583658
- Finished live records, vex-cf25281, scratchpad/live/cf25281/out: edit seeds 1 to 3 and broken seed 1 pass on both protocols, cut seed 1 fails on both.
- Running: vex-48a2aa6, "cut chat 1" and "cut messages 1", into scratchpad/live/48a2aa6/out. Judge with scratchpad/live/judge.sh DIR.
  To resume: bash S/live/run.sh S/live/48a2aa6 S/live/tool2 S/live/48a2aa6/out "cut chat 1" "cut messages 1" (S = scratchpad; finished runs are skipped)
- Machine 3: the other seven scenes, both protocols, seed 1, vex built from 48a2aa6.
- Machine 2: claude/ref05-one-path, not pushed, its push question is open.
- Outstanding: token accounting (cause, correction in token_budget.rs, 8 Python cases: 2 in cut_call.py, 6 in budget.py), integration with machine 2, final matrix, REF-05 text, Rust versions of the recorder and the receipt check.
- Next: count local tokens and tokenizer tokens per kind of text from the saved records, then correct TokenRatio.
