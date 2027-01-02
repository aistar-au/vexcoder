# ADR-047: Block-Delta Default, Protocol Discovery, and Dual-Protocol Support

**Status:** Accepted  
**Chain:** ADR-015, ADR-003, ADR-029, ADR-043

The [earlier text](https://github.com/aistar-au/vexcoder/blob/b12aebd8d022639d1ad40abe7955e4d2f6c578cd/adr/ADR-047-block-delta-protocol-discovery-dual-protocol-support.md) links each limit to its source revision.

## Context

Messages v1 had no default streaming format. Discovery probed at request time, and block-delta and choices-delta streams were normalized separately.

## Decision

- Messages v1 streams `content_block_start`, `content_block_delta` and `content_block_stop`. Chat-compatible streams accumulate `choices[].delta.tool_calls[]` by index.
- Discovery probes `GET /v1/messages`, then `GET /v1/chat/completions`, with `Accept: text/event-stream`. It requires `200 OK` and an SSE response, and caches the result in `ServerInfo`. Selection order: explicit protocol, configured endpoint, discovered protocol, configured default.
- `generate_tool_call_id()` in `json_handoff.rs` assigns each `tx_` ID.
- Each task owns a [`DeltaAccumulator`](../src/runtime/delta_accumulator.rs). It retains up to 32 deltas and 64 KiB of partial argument text per call.
- After a fragment, or before admission, an estimate above the eviction threshold evicts the least recently active unfinished call. Admission refuses the new call while the estimate stays above it. Finished entries count for the accumulator's lifetime.
- Local and served tasks share a 256 MiB default. Served configuration reads `delta_accumulator_eviction_threshold_mib` and accepts the previous spelling as an alias. Supplying both is a duplicate-field error.

## Verification

[`argument_parity.rs`](../src/runtime/json_handoff/publication/tests/argument_parity.rs) checks that a 42,011-byte argument survives intact and that both writers reject the same malformed continuation at an unchanged sequence number. The separate 64 MiB [retained-read budget](../src/tools/memory.rs) covers every conversation in the process.

## References

- [Server-Sent Events](https://html.spec.whatwg.org/multipage/server-sent-events.html)
- [RFC 7231 section 5.3.2](https://www.rfc-editor.org/rfc/rfc7231#section-5.3.2), `Accept`
