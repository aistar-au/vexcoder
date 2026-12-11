# ADR-013: TUI Completion and Deployment Plan

**Status:** Amended by ADR-031 and ADR-053 (historical TUI rollout)  
**Chain:** ADR-009, ADR-010, ADR-011, ADR-012

## Decision

- Full-screen TUI activated via `--ui` flag; batch/headless paths remain unchanged.
- Deployment gated on passing `tests/tui_integration.rs` with a real console emulator.
- All phases complete; see `adr/completed/` records for archived and deprecated design context.

## Current applicability (2026-12-11)

The historical `--ui` launch flag and `tests/tui_integration.rs` requirement are not present in the current repository. They do not define the active inline-viewport acceptance path. Refer to [ADR-031](ADR-031-operator-surface-ui-overhaul.md), [ADR-053](ADR-053-ratatui-inline-viewport-and-scrollback-integrity.md), and [#449](https://github.com/aistar-au/vexcoder/issues/449) for current rendering and PTY test requirements.
