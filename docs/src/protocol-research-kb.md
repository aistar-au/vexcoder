# Protocol Schema Normalization KB: Single-Egress, Single-Parser, Single-IR

This reference defines schema-correctness invariants and structural normalization rules for supporting two wire protocols—the **Messages v1 protocol** (Provider A style, block-oriented) and the **Chat Completions protocol** (Provider B style, role/choice-oriented)—behind a **single outbound egress boundary**, a **single canonical response/stream parser**, and a **single normalized internal IR** in a Rust agentic CLI/TUI runtime.

> **Scope note:** This document is a vendor-neutral engineering reference for contract reviews and schema design. Executable source code, schema validators, and accepted repository ADRs remain authoritative.

## Architectural Boundary Model

```text
  Internal IR (Single API)
     │            ▲
     ▼            │
[Single Egress]  [Single Parser]
  wire gate        SSE + JSON
     │            ▲
     ▼            │
  Provider A / Provider B wire endpoints
```

Three strict invariants prevent protocol drift across CLI, TUI, headless JSON, and local HTTP surfaces:

1. **Single outbound wire egress boundary:** Every outbound HTTP request passes through one serialization gate per wire protocol, translating from validated internal request structs into strict wire DTOs. Internal bookkeeping fields (such as cache fingerprints, pulse identifiers, or local approval metadata) never ride on the wire.
2. **Single canonical streaming/response parser:** Both streaming SSE and non-streaming JSON fallbacks terminate in one ingress normalizer producing a single versioned envelope (`RuntimeEnvelope`, `ADR-025` / `ADR-052`). No downstream surface inspects raw wire chunks.
3. **Single internal normalized IR:** Conversation history, compaction, tool-evidence ledgers, telemetry, and UI projection read and write one typed domain model. Provider-specific opaque tokens (such as verification signatures or encrypted reasoning blobs) travel inside an isolated, provider-tagged attachment slot rather than leaking into general text fields.

## Structural Normalization Matrix

| Semantic Dimension | Messages v1 Wire Shape (Provider A) | Chat Completions Wire Shape (Provider B) | Canonical Internal IR Rule |
| --- | --- | --- | --- |
| **Auth & version headers** | Key header or bearer token; explicit API version header; optional workspace/feature headers. | Bearer token; no mandatory API version header. | Resolved at the single egress gate from profile config; never stored in message history. |
| **System / instruction slot** | Top-level instruction field (plain string or typed text-block array with optional cache markers). | In-history message with a developer-priority role (preferred for reasoning models) or legacy system role. | Single top-level `system_instructions` field in the IR; egress places it either at top level (A) or as the leading message (B). |
| **Message & content model** | Alternating `user`/`assistant` turns; `content` is shorthand string or typed block array (`text`, `image`, `document`, `tool_use`, `tool_result`, `thinking`, `redacted_thinking`). | Multi-role array (`developer`, `system`, `user`, `assistant`, `tool`); `assistant` splits visible text, refusal text, and `tool_calls[]`. | Ordered sequence of typed `TurnBlock` items; empty text blocks rejected or pruned before egress. |
| **Tool invocation & result** | `tool_use` block (`id`, `name`, JSON object `input`) in assistant turn; paired `tool_result` block (`tool_use_id`) inside a subsequent `user` turn. | `tool_calls[]` (`id`, `function.name`, JSON **string** `arguments`) in assistant turn; separate `role: "tool"` messages keyed by `tool_call_id`. | Typed `ToolCall` with parsed-once structured input plus `ToolResult` keyed by internal `CallId` mapped bijectively to `WireToolId`. |
| **SSE event framing** | Named `event:`/`data:` frames: message start (input/cache usage) → ping → block start → block delta → block stop → message delta (stop reason, output usage) → message stop. | Unnamed `data:`-only JSON chunks carrying indexed `choices[].delta` updates; optional final usage chunk; terminal `[DONE]` sentinel. | One `DeltaAccumulator` state machine emitting normalized block lifecycle events with bounded per-ID queues. |
| **Reasoning / thinking** | Explicit reasoning blocks carrying readable summary text plus an opaque integrity signature, or encrypted/redacted blocks with opaque data. | Effort-level request parameter; raw reasoning text withheld; usage reports reasoning token count separately. | Separate `ReasoningPart` enum (`VisibleSigned`, `RedactedOpaque`, `UsageOnly`); never flattened into assistant prose. |
| **Prompt caching metadata** | Explicit ephemeral breakpoint markers with short/long TTLs at top level or on blocks; cumulative hierarchy: tools → instructions → messages. | Implicit prefix caching plus optional explicit breakpoint objects and cache routing key. | Single runtime-owned `SharedPrefix` fingerprint (`ADR-049`). Egress maps it to wire markers where supported and strips internal `cache_hint` otherwise. |
| **Stop / finish reasons** | Exhaustive terminal reason set: natural end, token limit, stop sequence, tool call, paused turn, refusal (with structured details), context limit, schema failure. | Exhaustive terminal reason set: natural stop, length limit, tool calls, content filter, deprecated function call. | Unified `StopReason` enum preserving raw wire discriminator for telemetry while mapping to exact control-flow actions. |
| **Error & validation rules** | Structured HTTP error body with typed error code; rejects invalid turn ordering, missing token cap, unsupported prefill, or mismatched compaction signatures. | Structured HTTP error body; rejects deprecated token-cap names, unsupported effort values, or custom sampling fields on reasoning models. | Typed `TransportError` taxonomy distinguishing retryable overload/rate-limit, client schema rejection, auth failure, and stream truncation. |

## Schema Invariants and Round-Trip Correctness

Every boundary transition must preserve these verifiable invariants:

1. **Alternating turns and tool-result coalescing:** Messages v1 expects alternating `user` and `assistant` turns and merges adjacent same-role entries server-side. When egress converts internal turns that hold multiple parallel tool results, all results for the preceding assistant tool-call batch must coalesce into one `user` turn (Provider A) or emit one `role: "tool"` message per call ID in matching order (Provider B). Unmatched `tool_use` / `tool_result` IDs must fail fast at the egress gate rather than sending an invalid request.
2. **Empty-block rejection and empty terminal turns:** Reject or drop zero-length text blocks before serialization—empty text blocks cannot carry cache breakpoints and can confuse post-tool continuation turns. If a provider returns a natural-end stop with empty content after tool results, treat it as a valid terminal state requiring either structural repair or a new explicit continuation prompt; never replay an empty assistant turn.
3. **Sampling and reasoning parameter compatibility:** Reasoning-enabled models often reject custom `temperature` or `top_p` values, reject deprecated token-limit field names (requiring a combined reasoning-plus-output cap), reject explicit choice counts, or reject specific stop-sequence fields. The single egress gate must apply a capability matrix per model profile rather than blindly forwarding default sampling fields.
4. **Opaque reasoning block fidelity:** Signed thinking blocks and encrypted redacted blocks have cryptographic integrity guarantees on same-provider replay. Internal storage must keep their raw opaque payload byte-exact without trimming, reformatting, or re-keying. When switching to a different provider or incompatible model family, drop incompatible opaque attachments cleanly at egress rather than emitting malformed prose.
5. **Prefill and continuation safety:** Do not emit trailing partial assistant messages to endpoints that forbid prefill or when structured JSON output constraints are active. When structured-output enforcement fails at the provider, discard the entire candidate response and forbid executing any tool calls contained inside it.
6. **Cache-prefix stability (`ADR-049`):** Keep deterministic, shared context (tool schemas, system instructions, stable workspace prefix) ahead of volatile per-turn suffixes (timestamps, working-tree status, diffs). Never place an explicit cache breakpoint on volatile blocks; bounded lookback windows miss prior entries once too many blocks accumulate past the last write.
7. **Streaming refusal and terminal-reason gating:** A safety classifier can close an SSE stream normally with a refusal terminal reason after partial text or tool-call deltas have already arrived. The parser must buffer side-effectful tool calls until the terminal reason confirms tool invocation rather than refusal, truncation, or schema failure.

## Rust Typed-Schema Design Patterns

### 1. Newtypes for Identity and Boundaries
- Separate `CallId` (internal runtime identifier, e.g., `tx_`-prefixed) from `WireToolId` (provider-assigned tool-call identifier) so lookups cannot silently cross namespaces.
- Wrap `TurnSeq`, `CacheFingerprint`, and `ModelProfileId` in distinct tuple structs instead of bare `String` or `u64` parameters.
- Store raw streamed tool-call argument buffers in a bounded newtype (`BoundedJsonBuffer`) enforcing the maximum byte limit before invoking `serde_json::from_slice` once.

### 2. Exhaustive Enums and Unknown-Field Policy
- **Internal IR and outbound egress DTOs:** Prefer `#[serde(deny_unknown_fields)]` on canonical internal envelopes and generated schema fixtures so accidental drift or leaked internal fields fail loudly in CI. Use exhaustive `match` statements (no wildcard `_ =>` arm) on `StopReason`, `TurnBlock`, and `TransportError` so new variants force conscious handling across every consumer.
- **Inbound wire DTOs:** Use tagged enums (`#[serde(tag = "type", rename_all = "snake_case")]`) with a dedicated `#[serde(other)] Unknown` or opaque extension bucket (`serde_json::Map<String, Value>`) on ingress so benign additive fields from upstream APIs do not crash live streaming sessions.
- **Persistence compatibility (`ADR-029`):** Guard additive fields on persisted session/task records with `#[serde(default)]` so older saved logs continue to deserialize cleanly.

### 3. Single-Parser SSE State-Machine Invariants
- Enforce a monotonic per-block lifecycle in `DeltaAccumulator`: `Unopened -> Open -> Delta* -> Closed`. Reject or normalize out-of-order deltas, duplicate close events, and unclosed tool blocks at stream termination.
- Enforce bounded per-ID delta queues (capacity 32 per `ADR-047`) and TTL eviction for abandoned streams to bound memory under stalled connections.
- Handle keep-alive pings, inline stream error events, and interrupted streams missing final usage chunks explicitly; never synthesize zeroed billing totals as if they were authoritative.
- Keep protocol discovery (`GET` probe preferring Messages v1, falling back to Chat Completions only on probe failure) isolated in the client bootstrap path and cached per session (`src/api/client/protocol_discovery.rs`).

### 4. Single-Egress Serialization Gate
- Construct outbound wire payloads exclusively through `From<&ValidatedRequest>` or dedicated builder functions inside `src/api/client/` that consume a validated internal request and strip every internal-only field (`cache_hint`, ledger cursors, local approval tokens).
- Run structural pre-flight validation inside the gate: alternating-turn check, 1-to-1 tool-call/result ID pairing, non-empty content-block check, bounded argument size check, and model-capability parameter filtering.

### 5. Property, Snapshot, and Contract Test Gates
- **JSON Schema conformance:** Validate emitted `RuntimeEnvelope` SSE frames against the served Draft 2020-12 schema fixture (`schemas/runtime_envelope_v1.json`) in CI (`ADR-052`).
- **Round-trip and normalization tests:** Add parameterized `rstest` fixtures (`ADR-044`) verifying both wire protocols normalize to identical internal IR sequences for text, parallel tool calls, malformed/truncated JSON arguments, streaming refusals, and empty terminal responses.
- **Egress redaction assertions:** Assert directly on serialized outbound JSON bytes that internal-only fields (such as `cache_hint`) never appear on wire payloads.
- **Property checks:** Exercise arbitrary chunk-boundary splits (including split multi-byte UTF-8 and partial JSON strings) to guarantee the SSE parser produces identical normalized events regardless of TCP framing.
- **File-size discipline (`ADR-044`):** Keep each test module at or under the ~300-line ceiling by splitting protocol fixtures by behavior (ingress, egress, tool pairing, error taxonomy).

## Related Repository ADRs

- [`adr/ADR-025-runtime-json-handoff-contract.md`](../../adr/ADR-025-runtime-json-handoff-contract.md) — single versioned `RuntimeEnvelope` v1 contract.
- [`adr/ADR-029-stream-parser-completeness-and-session-persistence.md`](../../adr/ADR-029-stream-parser-completeness-and-session-persistence.md) — stream event variants, usage accounting, and `#[serde(default)]` persistence compatibility.
- [`adr/ADR-044-test-suite-scalability-and-fixture-patterns.md`](../../adr/ADR-044-test-suite-scalability-and-fixture-patterns.md) — parameterized fixtures and test-module size ceiling.
- [`adr/ADR-047-block-delta-protocol-discovery-dual-protocol-support.md`](../../adr/ADR-047-block-delta-protocol-discovery-dual-protocol-support.md) — block-delta default, `DeltaAccumulator`, bounded queues, and session-cached discovery.
- [`adr/ADR-049-shared-prefix-prompt-caching-and-fork-controls.md`](../../adr/ADR-049-shared-prefix-prompt-caching-and-fork-controls.md) — runtime-owned shared prefix boundary and `cache_hint`.
- [`adr/ADR-050-doc-codepath-drift-detection.md`](../../adr/ADR-050-doc-codepath-drift-detection.md) — exact tracked-file manifest verification (`TASKS/completed/REPO-RAW-URL-MAP.md`).
- [`adr/ADR-052-canonical-tool-evidence-and-internal-api-conformance.md`](../../adr/ADR-052-canonical-tool-evidence-and-internal-api-conformance.md) — canonical tool evidence and single result reducer.

## Generic Protocol Specifications

1. **Server-Sent Events Standard (WHATWG HTML Living Standard):** [https://html.spec.whatwg.org/multipage/server-sent-events.html](https://html.spec.whatwg.org/multipage/server-sent-events.html) — Canonical framing rules for `event:`, `data:`, line endings, and reconnection semantics.
2. **JSON Schema Draft 2020-12:** [https://json-schema.org/draft/2020-12](https://json-schema.org/draft/2020-12) — Validation specification used for tool-input schemas and `RuntimeEnvelope` contract gates.
3. **HTTP Semantics (RFC 9110):** [https://www.rfc-editor.org/rfc/rfc9110](https://www.rfc-editor.org/rfc/rfc9110) — Content negotiation (`Accept: text/event-stream`), status codes, and retry semantics.
4. **Serde Data Model & Field Attributes:** [https://serde.rs/attributes.html](https://serde.rs/attributes.html) — Reference for `#[serde(tag = "...")]`, `#[serde(deny_unknown_fields)]`, `#[serde(default)]`, and `#[serde(other)]`.
