# ADR-025: Runtime JSON Handoff Contract

**Status:** Complete (historical ingress cutover; current schema conformance under ADR-052)  
**Chain:** ADR-023, ADR-024, ADR-028

## Decision

- `RuntimeEnvelope` is the normalized internal event type produced at the ingress boundary.
- JSON handoff serializes `RuntimeEnvelope` to JSONL for cross-process transport.
- All consumers receive envelopes; no consumer inspects provider-native event formats.
- Complete; see ADR-047 amendments for subsequent envelope extensions.

## Published v1 contract

[`GET /v1/schema`](../src/server/http.rs) serves [request_schema](../schemas/runtime_request_v1.json) and [envelope_schema](../schemas/runtime_envelope_v1.json). The [Rust wire types](../src/runtime/json_handoff.rs) use `pulse`, `pulse_start` and `pulse_end` exclusively. Clients generated from the former schema should regenerate against this v1 bundle.

Serde controls serialization and field names. Schemars generates both Draft 2020-12 artifacts. Vexcoder owns the vocabulary, constraints and [regression fixtures](../src/server/tests/schema.rs). Regenerate both files with `UPDATE_RUNTIME_SCHEMA=1 cargo test --lib runtime_schema_matches_types`. The same test without the variable checks byte equality. The [transport check](../scripts/check_runtime_envelope.py) uses an upstream validator against the served bundle. See [ADR-052](ADR-052-canonical-tool-evidence-and-internal-api-conformance.md) for integrated acceptance.

## Serialization references retained from the historical record

- [`serde_json`](https://docs.rs/serde_json) — envelope serialization and the [JSON standard, RFC 8259](https://www.rfc-editor.org/rfc/rfc8259).
