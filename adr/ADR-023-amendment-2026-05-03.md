# ADR-023 Amendment (2026-05-03): Final-Answer Fallback at the Tool-Round Limit

**Status:** Amended
**Amends:** ADR-023, ADR-023-amendment-2026-05-01
**PR:** #429 (`work/vexcoder-remove-tagged-xml-fallback`)

The [earlier text](https://github.com/aistar-au/vexcoder/blob/b12aebd8d022639d1ad40abe7955e4d2f6c578cd/adr/ADR-023-amendment-2026-05-03.md) holds the traces, commands and outputs.

## Context

A local model with a 16,384-token window paged through a 509-line file with unique calls and reached the 12-round limit before answering. In a later turn, retained history steered the answer back to the earlier file.

## Decision

- In the first round past `max_tool_rounds`, `send_message` sets `final_answer_attempted` and appends `RuntimeCorePolicy::final_answer_instruction()`. A text reply becomes the answer.
- Since 2026-12-24, tool calls in that reply stay unrun. The next round returns the loop-guard message and records `PulseOutcome::MaxTurnsReached`. The flag lasts for one user request.
- On a local endpoint with default compaction settings, a follow-up that needs workspace evidence reduces earlier turns to one summary of at most 384 tokens. The text under `[current request]` takes precedence.
- The summary draws on earlier user requests and tool evidence. `compact_for_context_overflow_preserving` keeps the active request during an overflow retry.

`src/state/conversation/history.rs` owns compaction. `src/state/conversation/tests/history/` holds its regressions.

## Verification

With `VEX_MAX_TOOL_ROUNDS=3`, round 4 returned a 479-token answer after 233 seconds. The same run had ended as `MaxTurnsReached` before the change. A three-turn probe reduced history from 17 messages to 1, then from 7 to 1. Each answer stayed on the requested workflow file.
