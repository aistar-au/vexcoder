# ADR-025: Runtime JSON Handoff Contract

**Status:** Complete (historical ingress cutover; current schema conformance under ADR-052)  
**Chain:** ADR-023, ADR-024, ADR-028

## Decision

- `RuntimeEnvelope` is the normalized internal event type produced at the ingress boundary.
- JSON handoff serializes `RuntimeEnvelope` to JSONL for cross-process transport.
- All consumers receive envelopes; no consumer inspects provider-native event formats.
- Complete; see ADR-047 amendments for subsequent envelope extensions.

## Current conformance note (2026-12-11)

The ingress cutover was completed historically, but [the published schema](../schemas/runtime_envelope_v1.json) still requires `turn` while the [Rust API](../src/runtime/json_handoff.rs) emits `pulse`. [ADR-052](ADR-052-canonical-tool-evidence-and-internal-api-conformance.md), [#451](https://github.com/aistar-au/vexcoder/issues/451), and [#452](https://github.com/aistar-au/vexcoder/issues/452) govern current schema and tool-result verification. Historical completion does not establish present wire conformance.

## Serialization references retained from the historical record

- [`serde_json`](https://docs.rs/serde_json) — envelope serialization and the [JSON standard, RFC 8259](https://www.rfc-editor.org/rfc/rfc8259).
