# ADR-049: Shared Prefix Prompt Caching and Fork Controls

**Status:** Active (shared-prefix rendering and cache hints exist; remaining validation pending)  
**Chain:** ADR-030, ADR-032, ADR-033, ADR-045

The [earlier text](https://github.com/aistar-au/vexcoder/blob/b12aebd8d022639d1ad40abe7955e4d2f6c578cd/adr/ADR-049-shared-prefix-prompt-caching-and-fork-controls.md) holds the rationale and alternatives.

## Context

Each turn sent repository context as one user message, although most of it repeats between turns. `ApiMessage.cache_hint` and `runtime/multiplex_prefix.rs` existed without a connection to the turn start. `/fork` had no visible control.

## Decision

- `ContextAssembler::render_shared_prefix` defines the reusable prefix. Git status and the recent diff stay outside it, so ordinary edits keep its identity.
- A turn start carries the full rendered prompt and the shared prefix.
- `ApiClient::shared_prefix_fingerprint` hashes the effective system prompt, the offered tool schemas and the workspace context.
- `ConversationManager` writes that fingerprint to `ApiMessage.cache_hint` on the user message that starts the turn.
- The runtime owns one cache boundary for every transport. Provider-specific cache controls must derive from it.
- The composer shows a `Fork` action. `Alt+F` sends the existing `/fork` command and keeps the focus in the composer.

Persisting prefix state per task and sharing it with delegated tasks remain future work.

## Verification (2026-12-11)

[`render_shared_prefix`](../src/runtime/context_assembler/mod.rs) and [`cache_hint`](../crates/vexcoder-api-types/src/lib.rs) are in current source. Automated checks remain pending for the prefix lifetime, prompt changes after compaction and the fork control. [ADR-052](ADR-052-canonical-tool-evidence-and-internal-api-conformance.md) governs cache context that includes tool-evidence references.

## References

- [Crossterm 0.29 events](https://docs.rs/crossterm/0.29.0/crossterm/event/index.html)
