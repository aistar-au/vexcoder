# ADR-054: Upstream Sandbox Admission and Native Process Isolation

**Status:** Proposed ([#472](https://github.com/aistar-au/vexcoder/issues/472))
**Chain:** ADR-024, ADR-028, ADR-034, ADR-042, ADR-048, ADR-052.

## Context

Local agent workloads require OS-enforced isolation and native developer tool coverage.

## Proposed decision

- Vexcoder MUST own task leases, scoped approval, bounded Git process invocation and canonical evidence. The upstream sandbox MUST enforce the admitted OS policy.
- Evaluate MXC V1 first. A5 and F require admitted isolation independent of vendor.
- Derive permissions from trusted configuration, approved operations and verified leases. Reject unsupported policies, unavailable backends and unsupported capabilities before workload launch.
- Evaluate Windows ProcessContainer with enforced filesystem/network policy and standard streams. Reject unsupported agent PTY before launch. Standard streams provide no PTY; the CLI's Ratatui surface is independent. Require secure PTY parity or explicit approval of restricted platform capabilities.
- Replace pre-release drivers and configuration directly after admission; retain one invocation interface and one upstream enforcement implementation.

## Verification

[#472](https://github.com/aistar-au/vexcoder/issues/472) requires locked dependency graphs, unchanged advisory policy, compiler compatibility, telemetry routing verification, native Git/credential and isolation/PTY fixtures. Obtain owner approval before changing status. #462 and #471 proceed independently. A5/F require admitted enforcement; preserve #459 and ADR-052 evidence prerequisites.

## References

- [MXC V1 SDK](https://github.com/microsoft/mxc/blob/v1.2.0/src/mxc-sdk/README.md)
- [V1 API](https://github.com/microsoft/mxc/blob/v1.2.0/docs/api-reference/rust/v1/api.md)
- [Telemetry](https://github.com/microsoft/mxc/blob/v1.2.0/docs/telemetry.md)
- [Git worktrees](https://git-scm.com/docs/git-worktree)
