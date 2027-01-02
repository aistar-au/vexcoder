# ADR-042: Tool Registration and Approval Layer

**Status:** Active (#459, #466 pending)
**Chain:** ADR-029, ADR-040, ADR-048, ADR-052
**Amended:** 2026-12-12; supersedes [OAuth retention](https://github.com/aistar-au/vexcoder/blob/4d85b0a/adr/ADR-042-tool-registration-and-approval-layer.md).

## Context

Local and remote tools share one admission boundary.

## Decision

- Poll `GET /props` or `GET /v1/models`; expose `n_ctx`, `n_batch`, model ID. In `src/api/client/mod.rs`, cap tokens at floor(3 * n_ctx / 4) for positive context, otherwise 16,384; configured maximum may reduce it; minimum 128 within ceiling.
- Return typed unknown-tool errors. In `src/state/conversation/tools/mod.rs`, map `run_shell_command`, `bash`, `call_command`, `call_bash` to `run_command`. Preserve `EditLoopOutcome::ApprovalDenied` in `src/runtime/edit_loop.rs`; Full/Plan/Chat permit full/read-only/no tools subject to policy.
- Apply schema, confirmation, scoped approval, sandbox and ADR-052 evidence in that order. Bind host/account/repository/task/operation; explicitly admit merge, force, credential changes, workflow dispatch.
- Require native Git helpers/SSH and authenticated `gh` for GitHub features. Reject absent prerequisites or mismatched authorization before mutation; name installation, `gh auth login` or `GH_TOKEN`.
- Limit `src/credentials.rs` to model credentials; retain local HS256 in `src/net/jwt.rs`. Delegate GitHub authentication; MUST NOT implement OAuth, token storage or App JWT minting.
- Admit optional MCP through `src/mcp.rs`; verify transport credential compatibility. Transfer `gh auth token` through subprocess environment only; exclude tokens from argv, model context, logs, transcripts and evidence. Apply ADR-028 to upstream clients.
- Load schemas on demand; treat tool output as untrusted.

## Verification

- [ ] #459/#466: verify scope, expiry, absent gh, account mismatch, redaction and non-interactive rejection.

## References

- [Git credentials](https://git-scm.com/docs/gitcredentials)
- [gh auth](https://cli.github.com/manual/gh_auth)
- [gh auth token](https://cli.github.com/manual/gh_auth_token)
- [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700.html)
