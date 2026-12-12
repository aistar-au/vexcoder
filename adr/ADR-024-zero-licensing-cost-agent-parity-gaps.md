# ADR-024: Zero-Licensing-Cost Agent Parity Gaps

**Status:** Active (Git/GitHub decision accepted; PG-03 and [#463](https://github.com/aistar-au/vexcoder/issues/463) pending)
**Chain:** ADR-022, ADR-023, ADR-014, ADR-006

## Context

Local coding agents require repository, remote collaboration, isolation and session capabilities without mandatory hosted licensing.

## Decision

- Preserve layered enterprise/user/trusted-project/default configuration, neutral keys and project instructions.
- Retain headless execution with status-derived exit codes, OS sandboxing and capability approval. Network admission follows ADR-042/048.
- Expose native Git repository, history, branch, worktree, remote, integration, recovery, signing, submodule and sparse/partial checkout operations; LFS when installed. ADR-034 governs isolation.
- Expose GitHub CLI and official GitHub MCP capabilities: repositories, issues, PRs, reviews, Actions, releases, projects, security and supported hosted workflows. Optional providers advertise supported features; load relevant schemas on demand. ADR-028/042 govern dispatch and authorization.
- Preserve MCP stdio/HTTP, model switching, file injection, shell passthrough, custom commands, tool enumeration, diff, pre/post hooks and shell completions.
- Preserve notes, JSONL export, resume, token accounting, workspace tools, indexed search, skills discovery and release distribution.

[Hook configuration](../src/config/hooks.rs) accepts `on_fail = "abort"`, `"warn"` (default) or `"ignore"` for `pre_tool` and `post_tool`. The [sandbox selector](../src/runtime/sandbox.rs) exposes `bubblewrap` (Linux `bwrap`), `container`, `macos-exec` and `passthrough`. Passthrough provides no OS isolation. Availability and admission depend on the host and policy.

## Verification

[#463](https://github.com/aistar-au/vexcoder/issues/463) requires a capability inventory and executable Git/GitHub acceptance. Existing parity work remains recorded in ACTIVE-ROADMAP; PG-03 remains pending.

## References

- [Git reference](https://git-scm.com/docs)
- [GitHub CLI](https://cli.github.com/manual/)
- [GitHub MCP server](https://github.com/github/github-mcp-server)
- [MCP specification](https://modelcontextprotocol.io/specification/)
- [RFC 8259](https://www.rfc-editor.org/rfc/rfc8259)
