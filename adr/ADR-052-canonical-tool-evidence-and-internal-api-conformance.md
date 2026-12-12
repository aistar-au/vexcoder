# ADR-052: Canonical Tool Evidence and Internal API Conformance

**Status:** Active (decision accepted; implementation and CI verification pending) ([#450](https://github.com/aistar-au/vexcoder/issues/450))
**Chain:** ADR-025, ADR-045, ADR-051

## Context

[ADR-025](ADR-025-runtime-json-handoff-contract.md) defines the authoritative v1 `pulse`, `pulse_start` and `pulse_end` vocabulary. Serde names the wire fields and Schemars generates both schemas served at `GET /v1/schema`. [Provider ingress](../src/runtime/json_handoff/protocol_ingress.rs#L925-L1008) discards tool results and citations; [MCP](../src/mcp.rs#L341-L376) flattens structured content; [conversation processing](../src/state/conversation/send_message.rs#L332-L362) can apply completions twice.

## Decision

Use one versioned, schema-validated envelope and canonical result reducer. Preserve typed payloads, call identity, provenance, errors and retrievable evidence references. Model context, compaction, Local API and TUI consume bounded projections, not competing result stores. Tool output remains untrusted data.

## Verification

[#451](https://github.com/aistar-au/vexcoder/issues/451)–[#455](https://github.com/aistar-au/vexcoder/issues/455) require emitted SSE to validate against the `envelope_schema` from `GET /v1/schema` using an upstream Draft 2020-12 validator and repository-owned fixtures, single-result replay, post-compaction retrieval, and a required CI status check before [#449](https://github.com/aistar-au/vexcoder/issues/449) acceptance.
