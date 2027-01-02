# ADR-033: Hybrid Retrieval Context Architecture

**Status:** Accepted (all four phases merged)  
**Chain:** ADR-032, ADR-031, ADR-029

## Context

Unstructured `read_file` calls were the sole context-gathering mechanism, producing oversized context windows for large repos. A phased retrieval pipeline replaces full-file reads with ranked structural results.

## Decision

- Phase 1: `codebase_search` tool indexes Rust symbols via [`tree-sitter`](https://docs.rs/tree-sitter); returns named items (functions, structs, enums, impls) with `file:line` references.
- Search ranking: exact name, partial name, scope, then content terms with a BM25 weight and optional semantic scores.
- `VEX_SEARCH_MAX_RESULTS` caps results (default 10).
- Phase 2: Optional vector embeddings when provider is configured; not required for operation.
- Phase 3: above 200 lines `write_file` recommends `apply_patch` or `edit_file`. Above 500 lines it refuses the write. `VEX_DIFF_PREFERRED_ABOVE_LINES` and `VEX_WRITE_FILE_MAX_LINES` set the limits.
- Phase 4: a compaction pass summarizes conversation history older than N pulses.
- All four phases are accepted and in effect as of 2026-03-26.

## References

- [`tree-sitter`](https://docs.rs/tree-sitter): structural indexing
- [`tiktoken`](https://docs.rs/tiktoken): token counting for budget enforcement
