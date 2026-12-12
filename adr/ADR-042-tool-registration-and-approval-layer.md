# ADR-042: Tool Registration and Approval Layer

**Status:** Active (base approval implemented; [#459](https://github.com/aistar-au/vexcoder/issues/459), [#466](https://github.com/aistar-au/vexcoder/issues/466) pending)
**Chain:** ADR-029, ADR-040, ADR-048, ADR-052

## Context

Local and remote tools require one capability-based admission boundary.

## Decision

- Poll `GET /props` or `GET /v1/models`; derive token budget from server context and expose `n_ctx`, `n_batch`, model ID.
- Unknown tools return structured errors. The [conversation dispatcher](../src/state/conversation/tools/mod.rs) maps `run_shell_command`, `bash`, `call_command` and `call_bash` to `run_command`. The [edit loop](../src/runtime/edit_loop.rs) represents denial as `EditLoopOutcome::ApprovalDenied`. Full/Plan/Chat allow full/read-only/no tools respectively, subject to policy.
- Apply schema → confirmation → scoped approval → sandbox → typed evidence. Git/GitHub tools use the same boundary; distinguish read, mutation, network, protected-branch and destructive actions. Enforce host/account/repository/task scope; deny missing authorization non-interactively.
- Reuse native Git credential helpers and authorized GitHub CLI accounts. Keep model, GitHub and MCP credentials separate. Retain native OAuth capability; use maintained upstream OAuth/RMCP implementations, OS keyring and RFC 9700 security practices. No tokens in model context, argv, transcripts, evidence or logs.
- Expose relevant upstream tools on demand; tool output remains untrusted data. Merge, force, credential changes and workflow dispatch require explicit admission.

The [token resolver](../src/api/client/mod.rs) applies a ceiling of `floor(3 × n_ctx / 4)` when the advertised context is positive, otherwise 16,384. The configured maximum may be lower. The usual minimum of 128 applies only when the ceiling permits it.

## Verification

[#459](https://github.com/aistar-au/vexcoder/issues/459) and [#466](https://github.com/aistar-au/vexcoder/issues/466) require denied-scope, account mismatch, expiry, redaction and non-interactive rejection tests. Configuration/prompt conformance remains tracked in ACTIVE-ROADMAP.

## References

- [Git credentials](https://git-scm.com/docs/gitcredentials)
- [gh auth](https://cli.github.com/manual/gh_auth)
- [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700.html)
- [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252.html)
- [RFC 8628](https://www.rfc-editor.org/rfc/rfc8628.html)
- [MCP authorization](https://modelcontextprotocol.io/specification/2025-11-25/basic/authorization)
