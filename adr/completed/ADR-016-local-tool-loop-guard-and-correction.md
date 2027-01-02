# ADR-016: Local Tool-Loop Guard and Correction

**Status:** Accepted  

## Decision

- The conversation layer caps tool rounds per pulse. `VEX_MAX_TOOL_ROUNDS` replaced the original `VEX_MAX_TOOL_CALLS` (default 20); [ADR-023](../ADR-023-deterministic-edit-loop.md) sets its range.
- At the cap, the runtime asks for a final answer, as the [ADR-023 amendment](../ADR-023-amendment-2026-05-03.md) specifies.
- Cap applies per conversation pulse, not per session.
