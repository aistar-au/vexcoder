# ADR-056: Diagnose failed edits before spending more compute

**Status:** Active ([#510](https://github.com/aistar-au/vexcoder/issues/510))

## Decision

[Existing procedures](https://github.com/aistar-au/vexcoder/blob/881db58a88243eea63a73269281e8f331bd2131a/adr/ADR-056-diagnose-failed-edits-before-spending-more-compute.md) remain binding except below. Preserve original verdicts, manifests, assignments and costs. Replay failures offline. Cap attempts at 200,000 tokens including cached input.

## Candidate schedule

Require >=272/320 verified first attempts and >=15/20 per group per round. Report `let` substitutions separately without threshold. Require zero wrong completions, unauthorized effects and ungraded rows.

At 90% per attempt, >=18/20 in all 16 group-rounds has a 0.2% chance, so rebuilds never ended. Count model misses, safe stops and compilation failures without stopping the build. End at the 49th miss, a group-round's sixth, a wrong completion, unauthorized effect or client fault.

Verify infrastructure aborts independently using sealed traces and host or transport logs. Require interruption before completion, unchanged files and no disqualifying failure. Timeouts alone are insufficient. After recovery, replace each once with identical assignment, seed, build and settings. Link both receipts; score only the replacement.

## Verification

For `-given` repairs, require initial reads, approved scoped edits within line limits, unchanged tests and unrelated files, validation and independent focused checks. Record exactness separately. Differing bytes without independent, versioned, task-specific equivalence proof covering boundaries and errors count as wrong completions.

Require six ordered `let` identifier substitutions covering every scoped occurrence, model reads between steps, exact final bytes, native readback and validation.

## Resource envelope

Retain synchronized, deduplicated whole-job PSS measurement. Require zero swap, <=12 GiB PSS and >=4 GiB available, or <=13.5 and >=2.5 only during validation compilation or linking.
