# ADR-034: Multi-Agent Parallel Tasks

**Status:** Active (native worktree contract accepted; [#464](https://github.com/aistar-au/vexcoder/issues/464), [#469](https://github.com/aistar-au/vexcoder/issues/469) pending)
**Chain:** ADR-024, ADR-025, ADR-026, ADR-030, ADR-033, ADR-045, ADR-051

## Context

Concurrent coding tasks require independently verifiable worktree and branch ownership.

## Decision

- The orchestrator owns the task lifecycle and is the only component that starts agents. Profiles, teams and isolation are declared in `.vex/agents.toml`.
- Native `git worktree` MUST allocate one verified worktree and unique task branch per mutable agent, from an explicit base OID. Detached worktrees are for exact-revision diagnostics or read-only tasks; read-only tasks MAY share the origin.
- A lease records task/owner, repository/common directory, base OID, branch, path and lifecycle. Failed creation MUST return error without publishing a successful lease. Worktrees do not replace sandbox enforcement.
- Verify persisted leases against `git worktree list --porcelain -z`; use native lock/unlock, repair and prune with verified ownership. Ordinary removal MUST preserve dirty work and unintegrated commits; forced discard requires explicit authorization. No recursive filesystem fallback.
- Record resulting commits, validation, integration revision and PR/check identity through existing task state and ADR-052 evidence. Release only after durable disposition. Operator commands delegate to orchestrator; observations do not mutate state.

## Verification

Real Git fixtures MUST cover concurrent leases, failed creation, dirty removal, interrupted operations, restart, external state directories and integration conflicts. [#464](https://github.com/aistar-au/vexcoder/issues/464) precedes [#469](https://github.com/aistar-au/vexcoder/issues/469); no completion claim without receipts.

## References

- [git-worktree](https://git-scm.com/docs/git-worktree)
- [git-rev-parse](https://git-scm.com/docs/git-rev-parse)
- [git-merge](https://git-scm.com/docs/git-merge)
