# ADR-054: Upstream Sandbox Admission and Execution Boundary

**Status:** Proposed ([#472](https://github.com/aistar-au/vexcoder/issues/472))
**Chain:** ADR-024, ADR-028, ADR-034, ADR-042, ADR-048, ADR-052.

## Context

Local agents require OS-enforced isolation without duplicating upstream security implementations or restricting native developer workflows unnecessarily.

## Proposed decision

- Vexcoder owns task leases, capability approval, bounded native Git execution and canonical evidence. Its executor composes with upstream OS enforcement; neither replaces the other.
- Evaluate MXC V1 first. Admission requires reviewed dependency, licence, MSRV, telemetry and platform evidence. No vendor is mandatory for A5 or integrated acceptance.
- Derive permissions from trusted configuration, approved operations and verified worktree ownership. Unsupported policies, backend failures and unavailable capabilities MUST reject execution. No unrestricted fallback.
- Windows interim evaluation uses policy-enforced ProcessContainer pipes. Reject agent PTY requests before launch; inherited console streams are not PTY. Do not substitute IsolationSession or weaken permissions. The CLI's own TUI is independent. Secure PTY parity or explicit restricted-platform approval is required before admission.
- Replace superseded drivers and configuration directly after admission. No parallel compatibility implementation.

## Verification

[#472](https://github.com/aistar-au/vexcoder/issues/472) requires locked dependency graphs, unchanged advisory checks, telemetry-free distribution, native Git/credential, isolation, cancellation and terminal fixtures. #462 Jiff replacement and #471 lease repair proceed independently. Final A5 and #469 require the admitted boundary. Preserve #459 and ADR-052 acceptance ordering.

## References

- [MXC V1 SDK](https://github.com/microsoft/mxc/blob/v1.2.0/src/mxc-sdk/README.md)
- [Telemetry](https://github.com/microsoft/mxc/blob/v1.2.0/docs/telemetry.md)
- [Git worktrees](https://git-scm.com/docs/git-worktree)
