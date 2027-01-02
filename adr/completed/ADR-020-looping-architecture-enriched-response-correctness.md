# ADR-020: Looping Architecture and Enriched Response Correctness

**Status:** Accepted  

## Decision

- Multi-tool round correctness: all tool results collected before the next model pulse; no partial-round routing.
- `ToolStatus::Error` is a first-class result type. The model receives a structured error for every failed call.
- `format_tool_result_for_history` in `src/state/conversation/history.rs` adds structured, per-call context.

## References

- [`serde_json`](https://docs.rs/serde_json): tool result serialization
