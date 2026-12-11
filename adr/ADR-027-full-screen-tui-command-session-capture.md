# ADR-027: Full-Screen TUI Command-Session Capture

**Status:** Amended by ADR-031 and ADR-053 (historical full-screen design)  
**Chain:** ADR-013, ADR-018, ADR-019

## Decision

- Full-screen TUI captures all command output in the app-owned transcript; no host scrollback.
- Deprecates `HostScrollbackSink` (ADR-018) and the ADR-019 follow-up correctness pass.
- All transcript rendering routes through the owned-surface path (ADR-031).

## Current applicability (2026-12-11)

The design above describes an app-owned full-screen transcript, not the current primary inline viewport. [ADR-031](ADR-031-operator-surface-ui-overhaul.md) documents `Viewport::Inline` and `insert_before` as live; [ADR-053](ADR-053-ratatui-inline-viewport-and-scrollback-integrity.md) defines the corresponding verification requirements. The full-screen history model must not be used to disable native scrollback in the primary inline view. See [#449](https://github.com/aistar-au/vexcoder/issues/449).
