# ADR-052: Canonical Tool Evidence and Internal API Conformance

**Status:** Active (decision accepted; implementation and CI verification pending) ([#450](https://github.com/aistar-au/vexcoder/issues/450))
**Chain:** ADR-025, ADR-045, ADR-051

## Context

[RuntimeEnvelope](../src/runtime/json_handoff.rs#L26-L160) emits `pulse` while its [schema](../schemas/runtime_envelope_v1.json#L7-L27) requires `turn`. [Provider ingress](../src/runtime/json_handoff/protocol_ingress.rs#L925-L1008) discards tool results and citations; [MCP](../src/mcp.rs#L341-L376) flattens structured content; [conversation processing](../src/state/conversation/send_message.rs#L332-L362) can apply completions twice.

## Decision

Use one versioned, schema-validated envelope and canonical result reducer. Preserve typed payloads, call identity, provenance, errors and retrievable evidence references. Model context, compaction, Local API and TUI consume bounded projections, not competing result stores. Tool output remains untrusted data.

## Verification

[#451](https://github.com/aistar-au/vexcoder/issues/451) through [#454](https://github.com/aistar-au/vexcoder/issues/454) cover the schema served by `GET /v1/schema`, typed evidence, single-result replay and post-compaction retrieval. [#456](https://github.com/aistar-au/vexcoder/issues/456) through [#460](https://github.com/aistar-au/vexcoder/issues/460) cover inbound parsing, API event transmission, frontend updates, approval acknowledgements and working-set persistence.

[#455](https://github.com/aistar-au/vexcoder/issues/455) requires those contracts to pass executable fixtures at the same integrated revision. Before [#449](https://github.com/aistar-au/vexcoder/issues/449) production acceptance, verify that the exact reported `tool-evidence-contract` check is required on `main` and that a contract violation fails it.

Share each issue's baseline fixture as one unified Git patch against the exact audited commit. In a clean isolated checkout of that commit, run `git apply --check <fixture.patch>` and then `git apply <fixture.patch>` before running the recorded test command. Apply fixtures only through these commands. Avoid individual file edits or copied code fragments because they can change the reproduction. Record any local build prerequisite separately from the fixture.
