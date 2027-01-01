# ADR-047 Amendment (2026-05-01): Tagged XML Tool-Call Normalization at Ingress and Structured-Round Protocol Selection

**Status:** Amended  
**Amends:** ADR-047, ADR-047-amendment-2026-04-20  
**PR:** #429 (`work/vexcoder-remove-tagged-xml-fallback`)

## Amendment

### 1. Tagged XML tool calls normalized entirely at ingress (PR #429)

Before #429, the message loop parsed tagged tool calls in assistant text. The [ingress amendment](ADR-047-amendment-2026-04-20.md) confines compatibility grammars to ingress.

PR #429 moved normalization to ingress. The [written calls amendment](ADR-047-amendment-2026-12-30.md) specifies how the runtime now distinguishes the two sources.

- The text normalizer recognizes tagged JSON, parameter tags and wrapped calls in eligible assistant text.
- Ingress records a written call as `CallOrigin::Written`. A native candidate takes precedence even when validation rejects it.
- `RoundCalls::bind` assigns a runtime ID and keeps the provider ID for the matching native result.
- Downstream consumers receive normalized events. They do not parse the tagged calls again.

### 2. Structured-round protocol selection

A round uses the structured form when the client supports structured tool calls and the reply held no written call:

```rust
let use_structured_round =
    self.client.supports_structured_tool_protocol() && calls.written().is_empty();
```

Call origin comes from the typed source. The spelling of an ID conveys only identity.
