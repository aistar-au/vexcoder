# ADR-056 · Diagnose failed edits before spending more compute

**Status:** Active · [#510](https://github.com/aistar-au/vexcoder/issues/510)

## Decision

[Existing procedures](https://github.com/aistar-au/vexcoder/blob/22fe4abd48208838a34229c11bdd847f424f964a/adr/ADR-056-diagnose-failed-edits-before-spending-more-compute.md) remain binding except for repair equivalence and validation memory below.

Record edit ID, file, rename, revision and live manifest digest. Replay offline. Start with a failing regression. Preserve tools, schemas, disjoint assignments and failures. Prioritize approved builds. Cap runs at 200,000 tokens including cached input.

## Candidate schedule

Require ≥ 18/20 verified first attempts per group per round across 320 rows, with zero wrong completions, unauthorized effects or ungraded rows.

For `carriage-given`, `boundary-given`, `range-given` and `last_line-given`, require initial reads, approved edits within scope and line limits, unchanged tests and unrelated files, passing validation and independent focused checks. Accept differing bytes only with independent, versioned, task-specific proof of equivalent behavior including boundaries and errors; otherwise count as wrong. Record exact conformance separately. Preserve original verdicts and evidence.

Require six exact scoped renames in order, model reads between steps, exact final bytes, native readback and validation.

## Resource envelope

For cold and warm 16 GiB CPU trials, measure synchronized, deduplicated whole-job PSS from pre-startup through verified teardown; log VmRSS as diagnostic only. Keep inference resident. Use unedited-base preflight, default builds and natural concurrency.

Require PSS ≤ 12 GiB and available host memory ≥ 4 GiB; only during validation compilation or linking allow ≤ 13.5 GiB and ≥ 2.5 GiB. Record phase peaks and minimum availability. Require zero host and job swap, complete coverage and retained reads ≤ 64 MiB.
