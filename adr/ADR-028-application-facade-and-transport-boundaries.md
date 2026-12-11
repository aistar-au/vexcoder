# ADR-028: Application Facade and Transport Boundaries

**Status:** Active (Git/GitHub seams accepted; [#465](https://github.com/aistar-au/vexcoder/issues/465) pending)
**Chain:** ADR-018, ADR-019, ADR-024, ADR-025, ADR-026, ADR-027

## Context

Transport, application and version-sensitive dependency APIs require independent boundaries.

## Decision

- CLI and transport call the facade; facade delegates to orchestration and runtime. Transport owns binding and negotiation, not task truth. Normalize provider events into ADR-025 envelopes.
- Maximize upstream capability coverage with minimum first-party implementation. Native Git MUST own repository operations, worktrees, refs, signing, credential helpers and remote protocols.
- Use one bounded Git execution/discovery seam: explicit argv/CWD, cancellation, timeout, output limits, exit status, redaction and stable porcelain output. Distinguish worktree, common Git directory and non-Git workspace.
- Gix MAY serve measured read optimizations with native Git parity tests. Consolidate overlapping git2/Gix discovery; remove dependencies only after capability and locked-graph verification.
- GitHub CLI and official MCP providers use one registry, authorization and typed evidence boundary. Select one provider per operation; verify remote outcomes before retrying ambiguous writes. Native SDKs require documented coverage or standalone need.
- Do not introduce a parallel Git, GitHub or OAuth protocol engine.

## Verification

[#465](https://github.com/aistar-au/vexcoder/issues/465), [#468](https://github.com/aistar-au/vexcoder/issues/468) and dependency-direction tests require equivalent behavior, supported capabilities and exact-revision receipts.

## References

- [git-rev-parse](https://git-scm.com/docs/git-rev-parse)
- [git-status](https://git-scm.com/docs/git-status)
- [GitHub CLI API](https://cli.github.com/manual/gh_api)
- [GitHub MCP server](https://github.com/github/github-mcp-server)
