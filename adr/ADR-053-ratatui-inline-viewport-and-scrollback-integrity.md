# ADR-053: Ratatui Inline Viewport and Scrollback Integrity

**Status:** Active (decision accepted; implementation and CI verification pending) ([#449](https://github.com/aistar-au/vexcoder/issues/449))
**Chain:** ADR-027, ADR-041, ADR-052

## Context

[Scrollback insertion](../src/tui_frontend.rs#L71-L92) ignores `insert_before` errors but advances snapshots. [Drawing](../src/tui_frontend.rs#L570-L643) discards errors; [append-only detection](../src/tui_frontend.rs#L680-L714) rejects mutable streaming rows.

## Decision

Ratatui consumes finalized, identity-stable transcript rows from ADR-052. A single Ratatui writer performs native `insert_before` and `draw` with checked results. Failed or partial writes cannot acknowledge unwritten rows; recovery must not duplicate potentially emitted output. Reflow uses verified viewport geometry and preserves shell scrollback.

## Verification

[#455](https://github.com/aistar-au/vexcoder/issues/455) must establish internal API correctness first. [#449](https://github.com/aistar-au/vexcoder/issues/449) then requires PTY/VT tests for resizing, cursor, overlays, write failures and scrollback. The lockfile at the [audited baseline](https://github.com/aistar-au/vexcoder/blob/fa3f43c5ad40be189a0389e244e9d718f3dc31b0/Cargo.lock#L5167-L5196) used Ratatui `0.30.0` and `ratatui-core` `0.1.0`. The [dependency receipt](https://github.com/aistar-au/vexcoder/issues/449#issuecomment-7607839847) verified Ratatui `0.30.2` with `ratatui-core` `0.1.2`. That release still has the horizontal-shrink behavior documented in [Ratatui #2666](https://github.com/ratatui/ratatui/issues/2666). The upstream resize fix merged in [PR #2670](https://github.com/ratatui/ratatui/pull/2670) after that release. Record the locked versions for each PTY/VT run.
