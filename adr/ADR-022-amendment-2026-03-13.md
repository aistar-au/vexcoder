# ADR-022 Amendment (2026-03-13)

**Status:** Amended  
**Amends:** ADR-022

## Amendment

- Capability-based approval granted per `Capability` variant, not per tool name.
- `ApprovalScope::Once` grants one call, `ApprovalScope::Task` the current task and `ApprovalScope::Session` the session. `GitAdd` and `GitCommit` ask for every call.
- Every scope requires explicit user action. Repeated denials leave the scope unchanged.
