# ADR-050: Doc-Codepath and Context Drift Detection

**Status:** Active (single file map and path-membership check implemented; other follow-ups pending)
**Chain:** ADR-028 (module sharding), ADR-049 (shared-prefix prompt caching)
**PR:** #435 (`work/vexcoder-transcript-ansi-overstrike`)

The [earlier text](https://github.com/aistar-au/vexcoder/blob/b12aebd8d022639d1ad40abe7955e4d2f6c578cd/adr/ADR-050-doc-codepath-drift-detection.md) holds the audit, edit sites, sources and December amendments.

## Context

The documentation check compared path counts. A moved module, or balanced additions and removals, kept the count equal while paths went stale.

## Decision

- R1: [REPO-RAW-URL-MAP](../TASKS/completed/REPO-RAW-URL-MAP.md) is the canonical file map. `CONTRIBUTING.md` lists entry points only.
- R2: [`doc-ref-check.yml`](../.github/workflows/doc-ref-check.yml) MUST compare the map with `git ls-files` and fail on any difference.
- R3, R4: A moved module or an extracted crate MUST update the map in the same PR.
- R5: Path lists in the `CONTRIBUTING.md` shard prompts MUST be regenerated from the map at release boundaries.
- Each ADR number has one primary record across `adr/` and `adr/completed/`. Named amendments accompany it.

R1, R2 and the ADR index check have run since 2026-12-11.

## Pending follow-ups

- R2, wrapping: `word_wrap_transcript_row` returns ANSI-styled rows unwrapped. Wrap them by recorded span ranges.
- R3, Markdown: replace `has_paired_marker` and `has_paired_backtick` with one `pulldown-cmark` pass.
- R4, loop detection: include the tool output in the round signature.
- R6, reads: accept a token budget in `read_file` and return the next position.
- R7, cache prefix: keep every block up to the active cache breakpoint unchanged during compaction, undo and pruning.

PR #435 closed heading detection, the in-process stream test and read anchors. See [ADR-032 amendment 05-01](ADR-032-amendment-2026-05-01.md) for current anchors.
