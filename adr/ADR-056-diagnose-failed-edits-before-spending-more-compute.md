# ADR-056: Diagnose failed edits before spending more compute

**Status:** Active ([#510](https://github.com/aistar-au/vexcoder/issues/510))

## Decision

[Existing procedures](https://github.com/aistar-au/vexcoder/blob/881db58a88243eea63a73269281e8f331bd2131a/adr/ADR-056-diagnose-failed-edits-before-spending-more-compute.md) remain binding except below. Preserve original verdicts, manifests, assignments and costs. Replay failures offline. Cap attempts at 200,000 tokens including cached input.

## Candidate schedule

Across 320 cells, require >=218/256 verified `-given` repairs overall and >=12/16 per group-round. Report the 64 `let` substitutions separately without threshold. Require zero wrong completions, unauthorized effects and ungraded rows.

At 90% per attempt, >=18/20 across 16 group-rounds has 0.2% odds, so rebuilds never ended. Count misses, safe stops and compilation failures without stopping. End at the 39th `-given` miss, a group-round's fifth, a wrong completion, unauthorized effect or client fault.

Verify infrastructure aborts independently using sealed traces and host or transport logs. Require interruption before completion, unchanged files and no disqualifying failure. Timeouts alone are insufficient. After recovery, replace each once with identical assignment, seed, build and settings. Link both receipts; score only the replacement.

## Verification

For `-given` repairs, require initial reads, approved scoped edits within line limits, unchanged tests and unrelated files, module-suite validation and independent checks. Record exactness separately. Differing bytes without independent, versioned, task-specific equivalence proof covering boundaries and errors count as wrong completions.

Require six ordered `let` identifier substitutions covering every scoped occurrence, model reads between steps, exact final bytes, native readback and validation.

## Resource envelope

Retain synchronized, deduplicated whole-job PSS measurement. Require zero swap, <=12 GiB PSS and >=4 GiB available, or <=13.5 and >=2.5 only during validation compilation or linking.
