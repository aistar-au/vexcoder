# ADR-033 Amendment (2026-05-12): Phase 2.5 — Locate-then-Edit Cache

**Status:** Amended
**Amends:** ADR-033
**Branch:** `work/vexcoder-edit-location-cache`

## Context

ADR-033 phases shipped a ranked retrieval pipeline (`codebase_search` → `file:line` references) and a context-condensing compaction pass, but the gap between locate and edit was never closed: every `edit_file` call still went straight to disk for its `old_str` match, with no awareness that the same file had just been read in the same pulse. The result was a redundant `read_file` between search and edit on the happy path, and an unrecoverable "must be unique" error on any file with multiple matches outside the model's actual area of interest.

This amendment closes that gap by introducing a per-pulse ledger that lives next to the existing `ToolOperator` (in `crate::tools::pulse_ledger`) and that `edit_file` consults for anchored matching. The layer placement is deliberate: the ledger sits in `tools` so both `state::conversation::tools::routing` and `tools::operator` can use it without crossing the ADR-007 boundary that bars `state` and `tools` from depending on `runtime::context*`.

## Amendment

### Phase 2.5 — Locate-then-Edit Ledger

Adds two cooperating mechanisms between Phase 1 retrieval and Phase 3 routing:

1. **Per-pulse `LocatedRead` ledger.** When `read_file` returns through the tool router, the router records a `LocatedRead { path, start_line, end_line, fingerprint }` entry against a process-global mutex-guarded ledger. The `FileFingerprint` (length + mtime) is computed at record time, so stale entries self-invalidate on the next access — matching the "drop leaked snapshots" posture from ADR-023's compaction work. The recorded range is the claimed `[offset, offset + limit - 1]`; if the file ended earlier, the anchor window is slightly wider than the real read, which is harmless.
2. **Anchored unique match in `edit_file`.** When `old_str` matches multiple times in a file, the operator queries the ledger for an entry whose fingerprint still matches the file on disk. If found, candidate matches are restricted to a window of ±3 lines around the recorded `[start_line, end_line]`. A single in-window candidate succeeds; otherwise the call falls back to the existing full-file uniqueness rule. The single-occurrence happy path is unchanged.

The ledger is cleared at the start of every pulse (`send_message_with_policy` boundary) so that anchors never leak across user turns. Compaction events that fire mid-pulse are transparent to the ledger because it is process-global and stores only paths, ranges, and fingerprints — no message content.

### Scope

- **In:** `read_file` cache wiring, `LocatedRead` ledger, ±3-line anchored match in `edit_file`.
- **Out:** semantic / embedding index; AST-driven refactor; new diff format; explicit `EditAnchor` as a model-visible tool input; cross-pulse / cross-session persistence; agent profiles.

### Invariants preserved

- `edit_file` still refuses full-file replacements, empty `old_str`, and oversized snippets.
- A single full-file match still wins immediately; the anchor only narrows when there is ambiguity.
- File-cache budgets (`MAX_CACHE_FILE_BYTES`, `MAX_CACHE_TOTAL_BYTES`, LRU eviction) are unchanged; files outside the cache budget still read directly from disk and still record ledger entries.
- The codebase symbol index (`CODEBASE_INDEX`) is unaffected.

### Token-savings rationale

The win is in the drift-retry case: an `edit_file` whose `old_str` previously hit "appears N times; must be unique" now resolves on the first attempt when the recorded read range singularises the occurrence, saving one full retry turn per such edit. This PR intentionally does not couple the ledger to the in-process file cache to keep `state` and `tools` clear of `runtime::context*` per ADR-007; a follow-up may add cache-aware reads behind a tools-layer facade. Wall-clock and token shape mirrors the bounded-message-count reduction probe published with the ADR-023-amendment-2026-05-03 follow-up.

### Revision (2026-12-25): only lines that are shown

This replaces the ±3-line window, the process-global ledger and the claimed range above.

- **The margin only refuses.** A place within three lines of a read still counts against the others. A repeated `old_str` is resolved only when every one of its lines is still shown to the model. Before, the window let an edit change a line that was no longer in the prompt, or one in the hidden middle of a long line, and it looked only at the first line of the snippet.
- **Seen is not shown.** An entry keeps the range that the read returned and the last line that is still whole in the prompt. Every line of the returned range counts when places are counted, so a shorter view never makes a text look unique.
- **One ledger for each conversation.** A new pulse of one conversation no longer clears the reads of another. When an entry had to be dropped, the reads of that file no longer resolve a repeated text.

### Scope of the read ledger (#502)

Every successful `read_file` returns a page. Only a targeted session uses it as
evidence for a repeated match. In a default session, even a read of one
occurrence leaves repeated `old_str` ambiguous. The refusal lists matching lines so the next edit can
include enough context to select one. A unique match still works directly.

In a targeted session, the ledger checks the file version and the complete lines
still present in the request. The three-line margin can rule out a match.
It grants no authority to edit nearby text.

The existing file may contain at most 4 MiB (4,194,304 bytes) for a change
with `edit_file` or a unified patch. Larger files remain available for
paged reads and searches.

## References

- ADR-023 — deterministic edit loop (uniqueness rule).
- ADR-038 — memory-first in-process file cache.
- ADR-050 — read-file offset carry-forward across compaction (companion metadata pattern).
