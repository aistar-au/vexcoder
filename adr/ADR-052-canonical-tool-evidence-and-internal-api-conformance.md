# ADR-052: Canonical Tool Evidence and Internal API Conformance

**Status:** Active (decision accepted; implementation and CI verification pending) ([#450](https://github.com/aistar-au/vexcoder/issues/450))
**Chain:** ADR-025, ADR-045, ADR-051

## Context

[ADR-025](ADR-025-runtime-json-handoff-contract.md) defines the authoritative v1 `pulse`, `pulse_start` and `pulse_end` vocabulary. Serde names the wire fields and Schemars generates both schemas served at `GET /v1/schema`. [Typed evidence](https://github.com/aistar-au/vexcoder/commit/550538483527f211be785484861e338207942a9a) now preserves [provider results and citations](../src/runtime/json_handoff.rs#L394-L430) and [structured MCP results](../src/mcp/evidence.rs). The [conversation loop](../src/state/conversation/send_message.rs#L333-L368) and [stream helper](../src/state/conversation/streaming.rs#L268-L305) can still apply one completion twice. [ADR-055](ADR-055-runtime-result-ownership.md) proposes how to share the resulting sequence across surfaces.

## Decision

Use one versioned, schema-validated envelope and canonical result reducer. Preserve typed payloads, call identity, provenance, errors and retrievable evidence references. Model context, compaction, Local API and TUI consume bounded projections, not competing result stores. Tool output remains untrusted data.

## Verification

[#451](https://github.com/aistar-au/vexcoder/issues/451)–[#455](https://github.com/aistar-au/vexcoder/issues/455) require emitted SSE to validate against the `envelope_schema` from `GET /v1/schema` using an upstream Draft 2020-12 validator and repository-owned fixtures, single-result replay, post-compaction retrieval, and a required CI status check before [#449](https://github.com/aistar-au/vexcoder/issues/449) acceptance.
