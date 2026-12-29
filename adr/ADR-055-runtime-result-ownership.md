# ADR-055 – Runtime result ownership across surfaces

**Status** Proposed · [#495](https://github.com/aistar-au/vexcoder/issues/495) · [Implementation checklist](../TASKS/REF-02-runtime-implementation-checklist.md) · [Audit](../TASKS/REF-02-runtime-direction-audit.md)

## Implementation sequence

[Required order](../TASKS/REF-02-runtime-implementation-checklist.md#required-order) governs the numbered regression groups. Verify the deterministic prerequisites of #500 and #502, then require [P03 schema correctness](../TASKS/REF-03-runtime-implementation.md#p03-schema-correctness) for Messages v1, Chat Completions and [written call protocols](../TASKS/REF-03-runtime-implementation.md#p03-tool-call-schemas). After #503 integration and deterministic readback for both issues on main, require [one parser, one egress and one normalized API](../TASKS/REF-03-runtime-implementation.md#single-parser-single-egress-single-internal-api) before migrating result consumers.

1. [ ] [Pin the base and candidate heads](../TASKS/REF-02-runtime-implementation-checklist.md#1-reproduce-the-failures-on-one-revision). Reproduce the audit failures on one combined revision.
2. [ ] [Scope read anchors to each task and pulse](../TASKS/REF-02-runtime-implementation-checklist.md#2-isolate-reads-and-remove-duplicate-writes). Remove the duplicate completion write.
3. [ ] [Give each task one owner for `RuntimeEnvelope` normalization before dispatch](../TASKS/REF-02-runtime-implementation-checklist.md#3-order-and-reduce-events-per-task). Assign stable IDs. Start each pulse at sequence 1. Apply each result once through `TaskDocumentCondenser`.
4. [ ] [Capture one single-round execution](../TASKS/REF-02-runtime-implementation-checklist.md#4-drive-three-views-from-one-execution). Feed the same ordered events to Local API SSE, the TUI document and the headless report. Run headless without a server. Require zero replay effects.
5. [ ] [Store authorized evidence before compaction](../TASKS/REF-02-runtime-implementation-checklist.md#5-preserve-evidence-across-compaction-and-restart). Restore IDs, positions and per-pulse outcomes. Report failed checkpoints separately.
6. [ ] [Repeat v1 validation for delivery](../TASKS/REF-02-runtime-implementation-checklist.md#6-validate-the-api-and-bound-delivery). Bound observer queues. Preserve results on disconnect. Deny undelivered approvals.
7. [ ] [Check grants at dispatch](../TASKS/REF-02-runtime-implementation-checklist.md#7-enforce-repository-and-process-boundaries). Isolate worktrees, credentials and child processes. Verify cleanup.
8. [ ] [Require the integrated result, replay, isolation and recovery tests in CI](../TASKS/REF-02-runtime-implementation-checklist.md#8-require-integrated-checks).
9. [ ] [Keep live rows in the viewport](../TASKS/REF-02-runtime-implementation-checklist.md#9-verify-native-scrollback-after-step-8). Insert committed rows once. Test partial writes, resizing and physical scrollback.
10. [ ] [Verify the integration revision](../TASKS/REF-02-runtime-implementation-checklist.md#10-verify-the-integration-revision). Record test results and platform coverage under [#474](https://github.com/aistar-au/vexcoder/issues/474).
