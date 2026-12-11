# ADR-053: Ratatui Inline Viewport and Scrollback Integrity

**Status:** Active (decision accepted; implementation and CI verification pending) ([#449](https://github.com/aistar-au/vexcoder/issues/449))
**Chain:** ADR-027, ADR-041, ADR-052

## Context

[Scrollback insertion](../src/tui_frontend.rs#L71-L92) ignores `insert_before` errors but advances snapshots. [Drawing](../src/tui_frontend.rs#L570-L643) discards errors; [append-only detection](../src/tui_frontend.rs#L680-L714) rejects mutable streaming rows.

## Decision

Ratatui consumes finalized, identity-stable transcript rows from ADR-052. A single Ratatui writer performs native `insert_before` and `draw` with checked results. Failed or partial writes cannot acknowledge unwritten rows; recovery must not duplicate potentially emitted output. Reflow uses verified viewport geometry and preserves shell scrollback.

## Verification

[#455](https://github.com/aistar-au/vexcoder/issues/455) must establish internal API correctness first. [#449](https://github.com/aistar-au/vexcoder/issues/449) then requires PTY/VT tests for resizing, cursor, overlays, write failures and scrollback. [Ratatui #2666](https://github.com/ratatui/ratatui/issues/2666) and [PR #2670](https://github.com/ratatui/ratatui/pull/2670) document an upstream horizontal-resize fix absent from `0.30.2`.
