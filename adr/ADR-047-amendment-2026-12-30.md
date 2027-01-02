# ADR-047 Amendment (2026-12-30): Written Calls and Model History

**Status:** Amended  
**Amends:** ADR-047, ADR-047-amendment-2026-05-01

Merged in #519 under [REF-04 sections 4.2 and 5](../TASKS/REF-04-runtime-contract.md#52-calls-written-as-text).

## Decision

The ingress determines the origin of each call from its typed source. A provider
ID pairs a native call with its result. Its spelling conveys only identity.

Keep a written round in the assistant's visible text, including the original
order of its calls. Follow it with the results in user text. Preserve native
bindings in the protocol's own format. A native candidate takes precedence
even when its validation fails. Quoted examples and returned file text remain
data. The [configuration guide](../docs/src/configuration.md#tool-call-formats)
lists accepted forms.

## Verification

Use `plan_04_protocol_parity` for the two transports, `plan_03_call_schemas`
for the argument contract and `a_call_inside_a_tool_result_never_runs` for
returned markup. Check that a malformed written call can recover once and
that the second failure ends the pulse. Keep the wire schema unchanged.
