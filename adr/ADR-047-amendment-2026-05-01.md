# ADR-047 Amendment (2026-05-01): Tagged XML Tool-Call Normalization at Ingress and Structured-Round Protocol Selection

**Status:** Amended  
**Amends:** ADR-047, ADR-047-amendment-2026-04-20  
**PR:** #429 (`work/vexcoder-remove-tagged-xml-fallback`)

## Amendment

### 1. Tagged XML tool calls normalized entirely at ingress (PR #429)

Before PR #429, the runtime contained a dual-path seam in `send_message.rs`: if the model emitted XML-encoded tool calls (`<function=name><parameter=key>value</parameter></function>`), they were parsed in the message-send loop rather than at the ingress boundary. This violated the invariant established by ADR-047-amendment-2026-04-20 that "provider compatibility grammars are confined to immediate ingress."

PR #429 removes this seam entirely:

- `StreamTextNormaliser` now handles Hermes/Qwen3-Instruct JSON format (`<tool_call>{"name":"X","arguments":{...}}</tool_call>`) in addition to parameter-tagged XML and Qwen3-Coder outer-wrapper format.
- `protocol_ingress.rs` synthesizes native `ToolCallStarted` signals from all three tagged-tool-call surface formats.
- `has_native_tool_calls` flag in `ProtocolIngressState` suppresses XML synthesis when the same turn already delivered a native `tool_calls` block, preventing duplicate tool call cards when a model echoes its call in both channels.
- All downstream consumers — TUI, batch, export — receive only `RuntimeEnvelope` events; no consumer branch inspects raw tagged XML. The `scrub_materialized_tool_markup` methods in `TuiMode` and batch adapter are now empty stubs, retained only for call-site compatibility.

### 2. Structured-round protocol selection

A round uses the structured form when the client supports structured tool calls and the reply held no written call:

```rust
let use_structured_round =
    self.client.supports_structured_tool_protocol() && calls.written().is_empty();
```

The ingress determines the origin of each call from its typed source, as set out in the [written calls amendment](ADR-047-amendment-2026-12-30.md). The spelling of an ID conveys only identity.
