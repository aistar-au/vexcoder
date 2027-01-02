# ADR-033 Amendment (2026-05-12): Phase 2.5, Locate-then-Edit Ledger

**Status:** Amended
**Amends:** ADR-033
**Branch:** `work/vexcoder-edit-location-cache`

The [earlier text](https://github.com/aistar-au/vexcoder/blob/b12aebd8d022639d1ad40abe7955e4d2f6c578cd/adr/ADR-033-amendment-2026-05-12.md) holds the first design, revised on 2026-12-25.

## Context

`edit_file` refused an `old_str` with several matches even when the model had just read the intended lines.

## Decision

- Each conversation owns one `PulseLedger` in `crate::tools::pulse_ledger`. This layer keeps `state` and `tools` independent of `runtime::context*` (ADR-007).
- An entry records the path, file version, returned lines and the bytes still in the request. `LocatedRead` passes the lines and bytes to an edit.
- A unique match applies directly. A repeated `old_str` resolves only when every line of one match is still shown.
- A match within three lines of a read counts as a competing place. This margin refuses ambiguous edits and grants no authority over nearby text.
- Every returned line counts as seen. Once an entry of a file is evicted, its reads resolve no repeated text.

## Scope (#502)

Only a paged read supplies evidence. In a default session `read_file` returns plain text, so a repeated `old_str` stays ambiguous and the refusal lists the matching lines.

`edit_file` and unified patches change files of up to 4 MiB (4,194,304 bytes). Paged reads and searches accept larger files. `edit_file` refuses full-file replacement, an empty `old_str` and oversized snippets. Semantic indexes, new diff formats, a model-visible `EditAnchor` and persistence across sessions remain out of scope.

## References

ADR-023 (uniqueness), ADR-038 (file cache), ADR-050 (read anchors)
