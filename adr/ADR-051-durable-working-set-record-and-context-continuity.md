# ADR-051: Durable Working-Set Record and Context Continuity

**Status:** Accepted (Phases 1-5 merged). Tool-evidence continuity remains subject to [ADR-052](ADR-052-canonical-tool-evidence-and-internal-api-conformance.md) and [#454](https://github.com/aistar-au/vexcoder/issues/454).
**Chain:** ADR-023, ADR-024, ADR-029, ADR-033, ADR-038, ADR-045, ADR-046, ADR-049
**Implementation checklist:** `TASKS/PN-01-working-set-record.md`

The [earlier text](https://github.com/aistar-au/vexcoder/blob/b12aebd8d022639d1ad40abe7955e4d2f6c578cd/adr/ADR-051-durable-working-set-record-and-context-continuity.md) holds crate evidence, types, alternatives and test names.

## Context

`/resume` restored the TUI view but cleared model history. Budgets used `len / 4`. One oversized instruction file disabled its layer.

## Decision

- `WorkingSetRecord` is the only continuity protocol. `TaskDocumentCondenser::write_working_set` alone writes `.vex/state/{task_id}.working-set.json`. `/resume` and `/compact` seed the next request from it.
- The record stays local and readable, independent of provider-side compaction.
- `token_count.rs` counts with `tiktoken`, by default `o200k_base`.
- `load_hierarchical_instructions` walks from root to working directory and places closer files later. `/context` lists files skipped for budget.
- Only `Accepted` memory candidates reach the prompt. Over budget, the lowest priority is omitted first.
- `JoinIndex` stores delegated results at `.vex/state/{task_id}.join.json`. Later messages supersede earlier ones. One process owns each join. ADR-046 messages stay separate.
- `GET /v1/tasks/{id}/working-set` returns `404 task_not_found` or `409 state_sidecar_corrupt`.
- Checked-in schemas must match `schemars` output.

## Current source (2027-01-02)

`UtcTimestamp` wraps Jiff and keeps RFC 3339 strings ([#462](https://github.com/aistar-au/vexcoder/issues/462), closed). [#460](https://github.com/aistar-au/vexcoder/issues/460) tracks sidecar write failures.

## Verification

[PN-01](../TASKS/PN-01-working-set-record.md) names the tests. The [agent guide](../TASKS/ADR-051-AGENT-GUIDE.md) lists the interfaces.
