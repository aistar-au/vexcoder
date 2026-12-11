# ADR-052: Canonical Tool Evidence and Internal API Conformance

**Status:** Active (decision accepted; implementation and CI verification pending) ([#450](https://github.com/aistar-au/vexcoder/issues/450))
**Chain:** ADR-025, ADR-045, ADR-051

## Context

[RuntimeEnvelope](../src/runtime/json_handoff.rs#L26-L160) emits `pulse` while its [schema](../schemas/runtime_envelope_v1.json#L7-L27) requires `turn`. [Provider ingress](../src/runtime/json_handoff/protocol_ingress.rs#L925-L1008) discards tool results and citations; [MCP](../src/mcp.rs#L341-L376) flattens structured content; [conversation processing](../src/state/conversation/send_message.rs#L332-L362) can apply completions twice.

## Decision

Use one versioned, schema-validated envelope and canonical result reducer. Preserve typed payloads, call identity, provenance, errors and retrievable evidence references. Model context, compaction, Local API and TUI consume bounded projections, not competing result stores. Tool output remains untrusted data.

## Verification

[#451](https://github.com/aistar-au/vexcoder/issues/451)–[#455](https://github.com/aistar-au/vexcoder/issues/455) require emitted SSE to validate against `/schemas`, single-result replay, post-compaction retrieval, and a required CI status check before [#449](https://github.com/aistar-au/vexcoder/issues/449) acceptance.
