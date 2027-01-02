# ADR-012: TUI Deployment Gate

**Status:** Accepted  

## Decision

- TUI activates only when `--ui` flag is present or `VEX_UI=1` is set.
- `tests/tui_integration.rs` verified the gate with a real console emulator.

## Current applicability (2027-01-02)

The flag, the variable and the test are not in the current tree. [ADR-013](../ADR-013-tui-completion-deployment-plan.md) names the active requirements.
