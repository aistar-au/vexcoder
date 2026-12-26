# Active Roadmap

Single authoritative source for what is active. Both `onboarding.md` Section 2b
and `TASKS/TASKS-WORK-MAP.md` reference this file -- they do not duplicate it.

Update this source after architectural changes have merged on `main`; status claims require the referenced code path or execution evidence.

Git integration reviewed on 2026-12-12 at [0b43a89](https://github.com/aistar-au/vexcoder/commit/0b43a89fb604ffddbc7fa9fc10e69b5102245383). See the [ADR audit](../adr/ADR-README.md) for the wider review.

---

## Active ADRs

| ADR | Status | Remaining items | Dependency note |
| :--- | :--- | :--- | :--- |
| ADR-021 | Accepted | 0 (all items complete) | All P1/P2/P3 items complete; see Tier 6 section |
| ADR-022 amendment | Amended | Amendment only | Tightens opening-stage command-execution rules relative to ADR-022 |
| ADR-022 | Proposed (initial validation passed) | Second-stage G/H | Roadmap; spawns ADR-023, ADR-024, ADR-027, ADR-031 |
| ADR-024 | Active | PG-03; Git/GitHub coverage | Existing parity receipts retained; [#463](https://github.com/aistar-au/vexcoder/issues/463) tracks upstream feature coverage. |
| ADR-028 | Active | Boundary alignment; [#465](https://github.com/aistar-au/vexcoder/issues/465) | Native Git execution/discovery and upstream GitHub provider seams; dependency-direction checks remain required. |
| ADR-029 | Accepted (amended 2026-04-01) | 0 items remaining | All 8 decision items verified in Tier 5 (PR #249); Amendment adds StreamTextNormaliser boundary for embedded tool call markup (PR #305) |
| ADR-030 | Accepted | 0 items remaining | All 6 coverage requirements verified in Tier 5 (PR #249) |
| ADR-031 | Accepted (all batches A-E merged) | 0 items remaining | Status updated in Tier 9 (PR #252) |
| ADR-032 | Accepted | 0 items remaining | Items 1-8 complete; item 4-5 verified Tier 5; item 9 transferred to ADR-033 |
| ADR-033 | Accepted (all phases 1-4 merged) | 0 items remaining | Status updated in Tier 9 (PR #252) |
| ADR-034 | Active | [#464](https://github.com/aistar-au/vexcoder/issues/464), [#469](https://github.com/aistar-au/vexcoder/issues/469) | Native worktree isolation and orchestrator-owned integration; implementation receipts pending. |
| ADR-035 | Accepted | 0 items remaining | Gap 14 `/undo` rollback strategy is now specified and implemented with binary-safe checkpoints |
| ADR-038 | Accepted (Batches D-H merged) | 0 items remaining | Phase 1: bounded context cache + opt-in auto git; Phase 1a: search lane tightening; Phase 2: disk_policy.rs + config/cache.rs; Batch C: config/load.rs -> directory module (PR #279); Batch D: operator.rs -> directory module (PR #280); Batch E/F: context_assembler split + strict disk-policy gate (PR #281); Batch G: operator policy module + disk-policy wiring (PR #282); Batch H: task-state persist extraction + WAL evaluation (PR #283) |
| ADR-039 | Proposed (Batch A merged on main) | 3 batches (B-D) | Batch A status anchors and semantic color feedback merged in PR #292; search.exclude path-boundary normalization fix in PR #293; remaining work is broader vocabulary, active indicator, and paragraph-oriented progress stream without renaming machine statuses |
| ADR-042 | Active (base approval in source) | Config/prompt annotation, #459, [#466](https://github.com/aistar-au/vexcoder/issues/466) | Upstream credential reuse and scoped admission (ADR-042 amended 2026-12-12). |
| ADR-043 | Active (optional parser path) | Three adoption checks | No replacement parser becomes default before runtime routing, parity tests, and malformed-input improvement are demonstrated. |
| ADR-044 | Active | Fixture layout, test-size limits | Required aggregator/helpers are absent; named tests exceed the approximate 300-line target. |
| ADR-045 | Proposed (Batch 1 merged) | Event log, checkpoint and reducer tests pending | Partial task-document plumbing exists; executable single-result tests are required by #453 before claiming deterministic full replay. |
| ADR-046 | Accepted (PR #378 merged) | 0 items remaining | Peer message channel: append-only JSONL sidecar per parent task, two-layer locking, facade validation, POST/GET /v1/tasks/{id}/messages routes; PeerMessagePosted RuntimeSignal stub reserved for ADR-045 follow-up |
| ADR-048 | Proposed | Pre-implementation invariants only | Permissions-overlay mode precedence, protected-path rules, untrusted-workspace demotion, and fail-closed non-interactive behaviour remain a separate feature from current disk-access policy. |
| ADR-051 | Accepted (Phases 1–5 merged) | #460; [#462](https://github.com/aistar-au/vexcoder/issues/462) | Preserve continuity and the timestamp schema. The Jiff rewrite and advisory retirement are complete. Tool evidence remains under ADR-052. |
| ADR-049 | Active | Cache-prefix/fork validation | Shared-prefix rendering and cache-hint fields exist; full behavioural tests remain. |
| ADR-050 | Active | Remaining documentation follow-ups | Path inventory restored from PR #446 and exact file membership enforced in CI. |
| ADR-052 | Active | #451 → #452 → #453 → #454 → #455 | Versioned envelope, typed evidence, single canonical reducer, evidence continuation and a required CI check. |
| ADR-053 | Active | #449 after #455 | Independently verify Ratatui insertion, resize, cursor and native scrollback with PTY fixtures. |
| ADR-054 | Proposed | [#472](https://github.com/aistar-au/vexcoder/issues/472) | Verify dependencies, compiler support, telemetry, OS isolation and PTY capabilities before admission. |

## Implementation-Complete ADRs (moved to completed/)

| ADR | Status | Notes |
| :--- | :--- | :--- |
| ADR-013 | Accepted — moved to completed/ | All phases complete |
| ADR-018 | Superseded — moved to completed/ | Superseded by ADR-027 |
| ADR-023 | Complete | EL-01 through EL-13 all merged |
| ADR-025 | Historical cutover complete — archived | Current envelope schema conformance is tracked under ADR-052 and #451. |
| ADR-026 | Complete — moved to completed/ | PI-13 through PI-16 all merged |
| ADR-027 | Historical full-screen scope — archived | Current inline viewport follows ADR-031 and ADR-053. |

---

## Earlier phase notes and remaining independent work

[#463](https://github.com/aistar-au/vexcoder/issues/463) defines Git and GitHub contracts A–F under ADR-024, ADR-028, ADR-034 and ADR-042.

- [#471](https://github.com/aistar-au/vexcoder/pull/471) supplied native worktree leases. [#479](https://github.com/aistar-au/vexcoder/pull/479) consolidated native Git execution and discovery.
- [#478](https://github.com/aistar-au/vexcoder/pull/478) rewrote first-party timestamps with Jiff. [#482](https://github.com/aistar-au/vexcoder/pull/482) completed the OAuth removal in #466 C3 and retired the Chrono waiver. [#462](https://github.com/aistar-au/vexcoder/issues/462) closed after [all six release targets passed](https://github.com/aistar-au/vexcoder/actions/runs/48936856521) at `c643b6e`.
- [#466](https://github.com/aistar-au/vexcoder/issues/466) tracks admission and its remaining acceptance checks. C1 and C5 verified discovery and diagnostics at [0b43a89](https://github.com/aistar-au/vexcoder/commit/0b43a89fb604ffddbc7fa9fc10e69b5102245383). [#487](https://github.com/aistar-au/vexcoder/pull/487) added partial coverage. C7 verifies upstream transports.
- [ADR-054](../adr/ADR-054-upstream-sandbox-admission-and-execution-boundary.md) remains proposed. [#472](https://github.com/aistar-au/vexcoder/issues/472) requires OS enforcement evidence for #464 A5, #465 B6 and #469 F. Windows pipes-only approval covers the capability decision. Linux and macOS evaluation can proceed independently.
- #467 follows A, B and #459. #468 requires B, C, the #467 schema boundary, #452 and #459. #469 requires A–E, #455, #459 and admitted enforcement under #472. ADR-052 and #450 govern tool evidence acceptance.

The entries below record the earlier roadmap and rollout phases. They are not an exhaustive current backlog. For the current source-integrity dependency sequence, the accepted source is [ADR-052](../adr/ADR-052-canonical-tool-evidence-and-internal-api-conformance.md) and [issue #450](https://github.com/aistar-au/vexcoder/issues/450).

ADR-039 now tracks the next operator-surface lane: a neutral spatial CLI voice
for human-facing transcript text, status copy, ANSI semantic roles, and the
paragraph-oriented progress stream used during long-running tasks. Batch A is
merged on main (PR #292): `Mapping adjacent sectors...`,
`State synchronized.`, and the semantic status-color lane now land on existing
surfaces. A subsequent fix in PR #293 normalizes `search.exclude` entries with
a trailing slash so path-prefix matching enforces directory boundaries.
Remaining work extends into the wider spatial vocabulary, then adds
the active indicator, and only later consolidates the long-running paragraph
stream. ADR-038 is Accepted and
complete: context cache, disk-policy classifier, config cache, module
decompositions (config/load, operator, context_assembler, task_state), strict
policy CI gate, and operator-level durable access assertions are all in-tree.
ADR-048 now records the separate permissions-overlay lane: mode precedence,
protected-path guarantees, untrusted-workspace demotion, and fail-closed
non-interactive behavior at the operator-policy boundary before enforcement
code lands.
ADR-024 PG-03 tap auto-release remains an independent external item,
which stays blocked until the separate `homebrew-vex` tap repository exists.

### Tier 14 -- Durable Working-Set Record (ADR-051) -- 5 phases

Five isolated batches for context continuity: schema and persist, restore on `/resume` and `/compact`, hierarchical instructions, reviewable memory candidates, and agent-join merge.

**Phase 1 -- Record schema and persistence** -- merged in PR #444
- Define `WorkingSetRecord` with `schemars` JSON Schema generation.
- Persist under `.vex/state/{task_id}.working-set.json`.
- Replace `content.len() / 4` heuristic with `tiktoken` zero-allocation counting in `session_notes` and `project_instructions`.

**Phase 2 -- Restore the next request from `WorkingSetRecord` on `/resume` and `/compact`** -- merged in PR #446
- `TuiMode::apply_resumed_task` and `handle_compact_command` no longer call `reset_conversation_window`.
- `TaskDocumentCondenser::write_working_set` is the sole writer of `{task_id}.working-set.json`.
- Next request system prompt receives `WorkingSetRecord::as_prompt_block` via `ApiClient::set_supplementary_system_prompt`.

**Phase 3 -- Hierarchical instruction loading** -- merged in PR #445
- Root-to-leaf directory walk for `AGENTS.md`/`PROJECT.md` candidates.
- Manifest recording for skipped over-budget files. `/context` renders the manifest.

**Phase 4 -- Reviewable memory candidates** -- merged in PR #445
- Replace flat notes injection with typed `MemoryCandidate` structs (provenance, topic, accepted/pending state).
- JSON sidecar `memory.candidates.json` is the source of truth; markdown is a projection.
- Only accepted candidates inject. `/memory accept` promotes pending feedback.

**Phase 5 -- Agent-join merge (`JoinIndex`)** -- merged in [PR #447](https://github.com/aistar-au/vexcoder/pull/447)
- JSONL `PeerMessage` append/read (ADR-046) stays.
- `JoinIndex` is one typed JSON document per parent task at `.vex/state/{task_id}.join.json` (`schemars`, message-id `supersedes`, `live_entries`).
- `poll_fan_out_join` writes `JoinSummary.supersedes` (spawn-declared `SessionTask.supersedes` plus same-agent earlier completions). Independent fan-out members of different agents list none.
- `facade_poll_join` calls `apply_join_outcome` when no session-task remains live. `handoff_summary` comes from `live_entries` after message-id supersession.
- `TaskDocumentCondenser::record_join_evidence` writes `RecordedDecision.source_reference` as the join message id. `retain_referenced_decisions` keeps that evidence across `/compact`.
- `StateEnvelope` plus GET `/v1/tasks/{task_id}/working-set` is the internal read API so consumers do not open sidecar files directly. The envelope is the only HTTP read of live `JoinIndex` ids/`supersedes`. `GET /v1/tasks/{task_id}/join-status` returns agent summaries from `facade_poll_join`, not the raw index.
- Missing working-set task → `404 task_not_found`. Present-but-corrupt sidecar → `409 state_sidecar_corrupt`. No write route for either sidecar.
- ADR-046 JSONL kind `Observation` stays on the wire; the Rust variant is `PeerMessageKind::StatusNote` (parse accepts both).
- Out of this crate's join surface: `PeerMergeDoc` / `loro` / `{id}.channel.crdt`; empty `JoinSummary.supersedes` on `poll_fan_out_join`; `facade_poll_join` without `apply_join_outcome`; `PeerMessageKind` as the join replace rule.
