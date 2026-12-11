# ADR-030: Runtime Task State and Orchestrator Control Flow

**Status:** Accepted (invariant fixes merged 2026-03-17; verification 2026-03-28)  
**Chain:** ADR-023, ADR-025, ADR-027, ADR-028, ADR-029

## Context

Task truth was divided between provider event order and in-memory state, causing the application facade to act as orchestrator and allowing UI components to bypass task state.

## Decision

- Runtime is the task-state-owned orchestrator: provider event → normalize → update task state → orchestrator decides next action.
- Provider events are never task truth; stream completion does not end the task.
- Managed command sessions outlive individual provider stream chunks.
- Tool and command results re-enter task state before the next model pulse.
- Downstream consumers (UI, batch, export) read shared `RuntimeEnvelope` events only; not provider-native names.
- Application facade is not the orchestrator; it delegates to the runtime.
- Six mandatory invariants: (1) task state owns truth, (2) provider events normalized at ingress, (3) orchestrator gates next pulse, (4) tool results update state before retry, (5) UI reads envelopes, (6) facade delegates.

## References

- [`tokio`](https://docs.rs/tokio) — async task runtime
- [`serde_json`](https://docs.rs/serde_json) — envelope serialization

## Current result-state assessment (2026-12-11)

The original task-state ownership decision remains the required architecture. However, [`send_message.rs`](../src/state/conversation/send_message.rs) applies provider completion and failure events to the task document, and [`push_tool_result_block`](../src/state/conversation/streaming.rs) may apply an additional result update. [#453](https://github.com/aistar-au/vexcoder/issues/453) therefore requires exact result counts under duplicate delivery, parallel completion and replay. [ADR-045](ADR-045-replay-first-task-document-and-single-writer-state.md) remains a proposed full replay design; prior acceptance did not establish the later single-reducer implementation.
