# ADR-050: Doc-Codepath and Context Drift Detection

**Status:** Active (single file map and path-membership check implemented; other follow-ups pending)
**Chain:** ADR-028 (module sharding), ADR-049 (shared-prefix prompt caching)
**PR:** #435 (`work/vexcoder-transcript-ansi-overstrike`)

## Context

Agent runs that depend on the repository's documented file map repeatedly resolve symbols at obsolete paths and re-read files that the manifest fails to enumerate. The cost is two-fold: redundant tool rounds during context assembly, and incorrect base anchors during edit planning.

The following findings describe the May 2026 audit baseline, when `CONTRIBUTING.md` still carried a separate source-path table and the canonical map contained 417 entries. Current enforcement and corrections are recorded in the December 2026 amendment below.

A line-by-line audit of merged PRs #428, #429, #431, #433, #434 against both manifests yields the following invariants and drift cases.

### Observed drift cases

1. **Renamed module not propagated.** `src/api/eventsource{,/non_stream,/tests,/tests/local_retry,/tests/stream_lifecycle}.rs` (5 paths) appear in `REPO-RAW-URL-MAP.md` but no longer exist on disk. Their replacements `src/api/stream_ingress*` (5 paths) exist but are absent from the map. Path-set cardinality is unchanged, so the count-parity check in `doc-ref-check.yml` passes while the path-set diff is non-empty.

2. **Sub-crate extraction not propagated.** `CONTRIBUTING.md` row for `src/types/api_types.rs` resolves to a path that has been removed; the symbol set now lives in `crates/vexcoder-api-types/src/lib.rs`. `src/types.rs` re-exports via `pub use vexcoder_api_types::*;`.

3. **Submodule fan-out not enumerated.** Of 23 distinct paths edited across PRs #428–#434, 21 are absent from `CONTRIBUTING.md`'s inline table. Examples: `src/state/conversation/tools/{formatting,routing,validation,tests}.rs`, `src/state/conversation/tests/{history,streaming,tool_execution,read_file_guard}.rs`, `src/api/stream_ingress.rs` and its peer files, `src/api/stream/text_normaliser.rs`, `src/runtime/json_handoff/protocol_ingress.rs`, `src/app/tests/{transcript,input}.rs`, `src/app/tests/model_turn/tool_rendering.rs`, `tests/live_server_test/tool_calls.rs`. The inline table enumerates parent module files only and does not index the peer files into which those modules have been factored.

4. **Tests-directory shape mismatch.** `CONTRIBUTING.md` row for `src/state/conversation/tests.rs` describes a flat file. The current shape is a directory `src/state/conversation/tests/` with `mod.rs` plus nine peer test modules.

5. **Recent ADR not indexed.** `adr/ADR-049-shared-prefix-prompt-caching-and-fork-controls.md` exists on `main` and is not in `REPO-RAW-URL-MAP.md`. Header count remains 417 because an unrelated path was removed in the same window, again masking the drift under count parity.

### Context-budget observation

The local PR-435 sketch in `../memory.md` identifies a second invariant: recurring operator notes must stay in a disk-backed memory file and enter the model prompt only through a bounded injection path. The repository implementation maps that requirement to `src/session_notes.rs`, `src/api/client/mod.rs`, and `src/config/load/`: `notes_path` is rejected in repo-local config, the default notes path is XDG-style `memory.md`, and `max_memory_tokens` prevents unbounded notes content from entering the system prompt. This mirrors the external pattern observed in comparable coding-agent surfaces: persistent Markdown guidance is file-backed, scoped by repository or path, and loaded into context according to precedence and budget rules rather than copied into every prompt manually.

### Root cause

The repository's current invariant is path-set count, not path-set membership. A rename that preserves cardinality, or a removal balanced by an unrelated addition, avoids the check. Documentation drift detection literature treats this exact pattern as a count-versus-content mismatch and recommends diff-driven membership comparison rather than scalar coverage [DDD-1, ARCH-1].

## Decision

### Normative requirements

R1. The canonical file manifest is `TASKS/completed/REPO-RAW-URL-MAP.md`. The inline table in `CONTRIBUTING.md` MUST be reduced to a load-bearing subset (entry points only) or removed; it MUST NOT enumerate paths the canonical manifest already covers.

R2. `doc-ref-check.yml` MUST be extended with a path-set membership check:

```bash
# Pseudocode for the membership pass
git ls-files | sort -u > /tmp/tracked
grep -oE 'aistar-au/vexcoder/main/[^>]+' TASKS/completed/REPO-RAW-URL-MAP.md \
  | sed 's|aistar-au/vexcoder/main/||' | sort -u > /tmp/mapped
diff /tmp/tracked /tmp/mapped
```

The job MUST fail when the symmetric difference is non-empty. The existing count-parity step is retained as a fast pre-check.

R3. Renames that move a module across paths MUST update `REPO-RAW-URL-MAP.md` in the same PR. The doc-ref-check failure mode SHOULD reference the offending PR by name.

R4. Sub-crate extractions (e.g., the api-types extraction in #429) MUST add a `crates/<name>/src/lib.rs` row and remove the prior `src/<area>/*.rs` rows in the same PR.

R5. Agent shard prompts in `CONTRIBUTING.md` (the prompts that begin "Shard:") MUST be regenerated from the canonical manifest at release boundaries; static path lists in those prompts are themselves drift surfaces.

### Non-goals

- This ADR does not change the manifest format or the raw-URL anchoring. Both remain as defined.
- This ADR does not amend the agent dispatch workflow.

## Rationale

A count-parity check is a necessary but not sufficient invariant. Two operations that preserve cardinality (rename, balanced add/remove) leave the manifest semantically wrong while leaving the workflow's signal passing. The drift cases above are evidence: each was authored under passing CI while still producing an obsolete agent path.

A membership check has the property that any symbol-bearing rename is forced to update the manifest by definition, because the symmetric difference is non-zero until the row moves. Membership is the smallest invariant that catches all observed drift cases without introducing semantic understanding of file contents.

The choice of `REPO-RAW-URL-MAP.md` as canonical (over the inline `CONTRIBUTING.md` table) follows from the workflow's anchor: the workflow already validates that file. Two manifests with overlapping ownership and one CI anchor are a weaker invariant than one manifest with the same anchor.

The literature on documentation drift treats freshness metrics (file age, count parity, time since last update) as proxies that fail under semantic change [DDD-1]. Architecture-drift work makes the same point at a coarser grain: divergence between described and realized structure accumulates silently until a downstream consumer (here, an agent) acts on the obsolete description [ARCH-1].

## Consequences

- This PR updates `REPO-RAW-URL-MAP.md` for the five `stream_ingress` paths and ADR-049, and removes the replaced `eventsource` rows from the canonical manifest.
- Implemented on 2026-12-11: the documentation workflow now checks every tracked path and raw URL against the map. The competing source-path table in `CONTRIBUTING.md` has been replaced with a small entrypoint list and the canonical reference.
- Agent profiles whose prompts hard-code path lists become drift surfaces. Either the lists are regenerated from the manifest at release time, or the prompts are reduced to module-root references and a pointer to the manifest.

## References

- DDD-1: Doc-drift detection in CI as a diff-driven check rather than a freshness metric (`understandingdata.com/posts/doc-drift-detection-ci/`).
- ARCH-1: Architecture drift and erosion as the divergence between intended and realized structure (ScienceDirect, 2023; ACM ICISDM 2020).
- RAT-1: Ratatui FAQ on text rendering and ANSI handling (`ratatui.rs/faq/`), context for the parent PR.

## Amendment 2026-05-08 — PR #435 follow-through and remediation map

Closes the manifest drift cases enumerated in §"Observed drift cases" and records the exact code-path locations for the five harness-level remediations identified in the PR-435 debug report. The intent of this amendment is to remove rediscovery cost from any subsequent agent or contributor: each follow-up is named by file and (where stable) line range so that no exploration phase is required.

### Manifest membership — closed in this PR

- `TASKS/completed/REPO-RAW-URL-MAP.md`: the five `eventsource` rows (157–161) are replaced by their `stream_ingress` successors at the same row indices. Six previously absent paths are inserted at fractional indices `54a`, `54b`, `63a`, `79a`, `79b`, `81a` (ADR-049). The pre-existing ADR-050 row is renumbered from `81a` to `81b`. The path-set symmetric difference against `git ls-files` is now empty (verified by `comm -3`).
- The api-types sub-crate row noted in §"Observed drift cases" claim 2 is already present in the canonical manifest under its actual path `crates/vexcoder-api-types/src/lib.rs`; no further action is required for that row in this PR.

### R1 — Transcript renderer + hermetic test (closed in this PR)

- `src/ui/render/transcript.rs:287`: `looks_like_inline_markdown` now matches CommonMark Spec 0.30 §4.2 — accepts 1–6 `#` characters followed by space, tab, or end-of-line; rejects ≥7 hashes. Verified by §4.2 examples 62, 63, 79.
- `tests/live_server_test.rs`: the live-server-dependent stream test is replaced by an in-process `axum` mock (`spawn_messages_v1_stream_server`, `streaming_messages_v1_text_handler`) emitting the standard SSE envelope sequence. Pattern follows `tokio-rs/axum/examples/testing/src/main.rs`.

### R5 (partial) — Read-file anchor extended with offset (closed in this PR)

- `src/state/conversation/send_message.rs:62`: `last_read_file_path: Option<String>` is replaced by `last_read_file_anchor: Option<(String, Option<u64>)>`. The corresponding storage sites at lines ~605 and ~824 capture `input.get("offset").and_then(serde_json::Value::as_u64)`. The clarification site at lines ~651–656 emits `at offset N` when the anchor's offset component is `Some`. This closes the post-compaction "empty path retry" failure mode observed in the PR-435 debug transcript.

### Deferred follow-ups with named edit sites

The remaining recommendations are scoped to subsystems outside this PR's stated boundary. Each is recorded here with an exact entry point so a follow-up PR can act without rediscovery.

- **R2 — Span-aware wrapping**. Anchor: `src/ui/render/transcript.rs` `word_wrap_transcript_row` and `word_wrap_plain_row`. Current behaviour: early return when `contains_ansi_escape(text)` is true. Target behaviour: flatten the styled `Line` into a string while recording per-span byte ranges, wrap under a `WordSplitter` that does not split CSI sequences, then reconstruct styled spans from the recorded ranges. Comparable Rust TUI implementations use this flatten-record-wrap-reconstruct structure for styled text. Adopt the structural approach, not any verbatim symbols.
- **R3 — Markdown discrimination over time**. Anchor: `src/ui/render/transcript.rs:295–308` (`has_paired_marker`, `has_paired_backtick`). Target: replace the heuristic with a single inline-only pass through `pulldown-cmark` (already implied by the parent `super::markdown_to_inline_line` call) so that fenced code, blockquotes, and list bullets are handled by the same parser that renders them. The current heuristic admits no false negatives that the parent renderer would reject downstream, so this is an optimisation rather than a correctness gap.
- **R4 — Result-aware loop detection**. Anchor: `src/state/conversation/send_message.rs:56–60` — the existing fields `previous_round_signature`, `seen_read_only_signatures`, `repeated_read_only_rounds` already track tool-call signatures across rounds. Target: extend the signature to a hash of `(tool_name, canonicalised_input, canonicalised_output)` and inject a corrective system message after `repeated_read_only_rounds` exceeds a configurable threshold (proposed default: 3). Published tool-use guidance describes automatic tool-result clearing as one long-session loop-control mechanism; this ADR makes an equivalent local-server control explicit.
- **R6 — Token-budgeted read_file**. Anchor: the `read_file` tool registration at `src/export.rs:180` and the input shape consumed in `src/tool_preview.rs:272–280`. Target: accept an optional `max_tokens` parameter that bounds the returned slice to the largest contiguous region fitting that budget, and return a sentinel `next_offset` when truncated. This eliminates the eight-round paginated-read pattern observed in the PR-435 debug transcript against `release.yml` (509 lines, 17 041 bytes). Required reciprocal change: tool schema in `src/export.rs` and the tool dispatcher under `src/state/conversation/tools/`.
- **R7 — Cache-prefix invariant**. Anchor: ADR-049 (`adr/ADR-049-shared-prefix-prompt-caching-and-fork-controls.md`). Target: assert the invariant that no message-mutation operation (compaction, undo, prune) may rewrite blocks at or before the active cache breakpoint inside the 5-minute or 1-hour TTL window. Published prompt-caching documentation specifies this constraint as a 100-percent identical-prefix requirement up to and including the cache-control breakpoint, with a 20-block lookback. Compaction sites of interest are `condense_old_tool_results` (called from `send_message.rs:67`) and the prune anchor logic introduced in PR #433 (commit `df7913e`).

### References (added)

- ATX-1: CommonMark Spec 0.30 §4.2 ATX headings, examples 62, 63, 79 (`spec.commonmark.org/0.30/`).
- WRAP-1: Comparable Rust TUI wrapping implementations — functional outline of flatten-record-wrap-reconstruct; URL-aware adaptive variants are separate refinements.
- ANSI-1: ratatui/ansi-to-tui README — SGR coverage; cursor controls and `\r` not interpreted; callers must strip upstream.
- AXUM-1: tokio-rs/axum testing example (`axum/examples/testing/src/main.rs`); axum-test crate (mock transport idiom).
- LOOP-1: Liu et al., *Lost in the Middle: How Language Models Use Long Contexts* (arXiv:2307.03172) — context-position degradation.
- LOOP-2: The model vendor's *advanced tool use* guidance — automatic tool-result clearing for long-session loop mitigation.
- CACHE-1: Upstream prompt-caching documentation — 5-minute / 1-hour TTLs, 20-block lookback, prefix-invariance rules.

## Amendment 2026-12-11 — Complete file inventory restored and membership verified

The merge commit for [PR #446](https://github.com/aistar-au/vexcoder/pull/446) contained a complete file map of 430 entries matching its 430 tracked files. [PR #447](https://github.com/aistar-au/vexcoder/pull/447) changed this map to one entry, while the repository's tracked files increased. The [restoration commit](https://github.com/aistar-au/vexcoder/commit/315f73285511e6e5b8bd788d3fae629bb014c743) recovered the 430 historical entries, included the 10 subsequent tracked files and updated line counts for changed paths.

The [documentation workflow](../.github/workflows/doc-ref-check.yml) compares the complete path set to `git ls-files`, rejects duplicate or missing entries, checks row numbers and canonical raw URLs, and checks the declared count. Earlier header-only validation could report success despite missing most rows.

R1 and R2 are implemented. The May 2026 observations and follow-up items are retained for historical traceability; those remaining improvements have not been declared implemented.

## Amendment 2026-12-11 — One primary record per ADR number

The [ADR index](ADR-README.md) now references one authoritative primary file per decision number, whether in `adr/` or `adr/completed/`. The five superseded copies of ADR-013, ADR-018, ADR-025, ADR-026 and ADR-027 were retired from the tracked tree after their unique references were retained; the earlier text remains in [the pre-cleanup Git revision](https://github.com/aistar-au/vexcoder/tree/d18b8f6c9b996375cb2d8859f60cd6b1e864a232/adr/completed).

The [documentation verification workflow](../.github/workflows/doc-ref-check.yml) compares the current ADR inventory to the index and rejects repeated primary decision numbers across directories. Named `ADR-NNN-amendment-*.md` entries remain permitted, with a corresponding primary record required. The workflow also exercises two synthetic cases: a repeated primary ID must be rejected, while a separate amendment must not count as another primary record.
