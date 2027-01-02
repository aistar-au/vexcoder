# ADR-056 · Diagnose failed edits before spending more compute

**Status:** Active · [#510](https://github.com/aistar-au/vexcoder/issues/510)

## Decision

[Existing procedures](https://github.com/aistar-au/vexcoder/blob/881db58a88243eea63a73269281e8f331bd2131a/adr/ADR-056-diagnose-failed-edits-before-spending-more-compute.md) remain binding except for prospective scoring and transport replacements. Preserve original verdicts, manifests, assignments and costs. Replay failures offline. Cap each attempt at 200,000 tokens including cached input.

## Candidate schedule

Require ≥ 272/320 (85%) verified first attempts overall and ≥ 15/20 per group per round. Report `six-rename` pass rate separately without a threshold. Require zero wrong completions, unauthorized effects and ungraded rows.

Independently verify infrastructure aborts using sealed traces and corroborating host or transport logs. Require interruption before completion, unchanged files and no preceding disqualifying failure. A timeout alone is insufficient. Count model misses, loop stops and compilation failures.

Replace each qualifying abort once after recovery with the same assignment, seed, build and settings. Link both receipts. Score the replacement alone, including failure. Keep all 320 rows in the denominator.

## Verification

For all four `-given` repairs, require initial reads, approved scoped edits within line limits, unchanged tests and unrelated files, validation and independent focused checks. Record exactness separately. Differing bytes require independent, versioned, task-specific equivalence proof covering boundaries and errors. Otherwise count a wrong completion.

Require six exact scoped renames in order, model reads between steps, exact final bytes, native readback and validation.

## Resource envelope

Retain synchronized, deduplicated whole-job PSS measurement and zero swap. Require ≤ 12 GiB PSS and ≥ 4 GiB available. Only during validation compilation or linking allow ≤ 13.5 GiB and ≥ 2.5 GiB available.
