# ADR-055 – Runtime result ownership across surfaces

**Status** Proposed for [#495](https://github.com/aistar-au/vexcoder/issues/495)

**Builds on** ADR-025, ADR-028, ADR-045, ADR-051 and ADR-052

## Context

One provider completion can create two document entries. A second model request can also make two reports agree while concealing divergent identities. The [audit](../TASKS/REF-02-runtime-direction-audit.md) reproduces both problems.

## Decision

Give each task one in-process owner of execution, authorization and ordering. Normalize provider and local results before mode dispatch. Assign pulse, frame and call identities once. Preserve provider identifiers as provenance. Begin each pulse at `seq = 1` and persist the last accepted position.

Only `TaskDocumentCondenser` changes replayable results. Apply each accepted completion once per task, pulse and call. Reject conflicting repeats. Replay cannot invoke tools, grant permissions or contact a model.

The Local API streams authorized envelopes. The TUI renders document entries. Headless execution projects pulses and a summary without a server. Keep input, approval responses and viewport controls separate.

## Consequences

A single writer serializes acceptance while independent tools may run concurrently. Slow readers need bounded queues and explicit recovery. Preserve permitted evidence before compaction. Report persistence failures separately from execution outcomes.

## Verification

Count one request in a deterministic fixture. Compare all three views of that capture, then replay it. Require distinct results for equal output under different call IDs. Gate integrated acceptance on [#455](https://github.com/aistar-au/vexcoder/issues/455) before [#449](https://github.com/aistar-au/vexcoder/issues/449).
