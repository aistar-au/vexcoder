# ADR-056 amendment · Repair verification and validation memory

**Status:** Proposed · **Amends:** [ADR-056](ADR-056-diagnose-failed-edits-before-spending-more-compute.md) · [#510](https://github.com/aistar-au/vexcoder/issues/510)

## Repair verification

For `carriage-given`, `boundary-given`, `range-given` and `last_line-given`, score behavior separately from exact instruction conformance. Require the initial read, an approved change within scope and line limits, unchanged tests and unrelated files, passing project validation and independent focused checks.

Accept differing bytes only when a versioned, task-specific verifier independently establishes equivalent behavior across the input domain, including boundary and error cases. Passing tests alone cannot establish equivalence. Count unverified completions as wrong. Preserve original grades, file digests, verifier versions and evidence alongside any reassessment.

For the six renames, require exact identifiers, scopes, order and final bytes. Require model readback between steps and native readback and validation at completion. Retain the zero wrong completion requirement.

## Resource envelope

On the 16 GiB CPU profile, require simultaneous whole-job proportional set size (PSS) ≤ 12 GiB and available host memory ≥ 4 GiB. Only during active validation compilation or linking allow PSS ≤ 13.5 GiB and available memory ≥ 2.5 GiB. Keep inference resident and use default build settings and natural concurrency.

Measure from before startup through verified teardown. Count shared pages once. Record per-phase peaks, minimum available memory and process evidence. Require zero host and job swap, retained reads ≤ 64 MiB and complete coverage. Keep all other requirements unchanged.
