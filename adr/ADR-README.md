# Architecture Decision Records

Amended ADRs target ≤250 words counted across the whole file (wc -w, including headings, metadata and references).

ADR files follow the format: `ADR-XXX-<slug>.md`. Records under active maintenance live in `adr/`. Implementation-complete ADRs may remain in `adr/` until archival is finished; archived completed records live in `adr/completed/`. A numbered decision has exactly one primary file across both directories. Separately named `ADR-XXX-amendment-*.md` files may accompany that decision.

Full implementation roadmap: [ACTIVE-ROADMAP](../TASKS/ACTIVE-ROADMAP.md). For the current internal API and Ratatui acceptance requirements, follow [ADR-052](ADR-052-canonical-tool-evidence-and-internal-api-conformance.md) / [#450](https://github.com/aistar-au/vexcoder/issues/450) and [ADR-053](ADR-053-ratatui-inline-viewport-and-scrollback-integrity.md) / [#449](https://github.com/aistar-au/vexcoder/issues/449). These records are active until their executable acceptance checks pass.

**File authority:** one primary file per ADR number is indexed here; each amendment has its own index entry. The primary record is authoritative regardless of directory. Five older duplicate copies (ADR-013, ADR-018, ADR-025, ADR-026 and ADR-027) were retired after their unique material was preserved. Their previous contents remain accessible in [Git history at the pre-cleanup revision](https://github.com/aistar-au/vexcoder/tree/d18b8f6c9b996375cb2d8859f60cd6b1e864a232/adr/completed). The [documentation workflow](../.github/workflows/doc-ref-check.yml) rejects a second primary record for the same number, including when one copy is under `completed/`.

## Status Vocabulary

| Status | Meaning |
| :--- | :--- |
| **Proposed** | Under discussion; implementation may be in progress |
| **Active** | Decision adopted or in progress; one or more implementation or verification requirements remain |
| **Accepted** | Binding design decision; current implementation conformance must be supported by test evidence |
| **Locked** | Accepted and immutable — requires a new ADR to amend |
| **Complete** | Scoped changes completed at a referenced revision; later source changes may require another conformance review |
| **Amended** | Base decision unchanged; specific items updated by an amendment ADR |
| **Deprecated by ADR-XXX** | Replaced; retained as a deprecated design record |

## Open ADRs

| ADR | Title | Status |
| :--- | :--- | :--- |
| [ADR-021](ADR-021-codebase-audit-unused-code-duplication-shared-code-opportunities.md) | Codebase audit — unused code | Accepted |
| [ADR-022](ADR-022-free-open-coding-agent-roadmap.md) | Free/open coding agent roadmap | Proposed (Phases G–H pending) |
| [ADR-022 amend 03-03](ADR-022-amendment-2026-03-03.md) | Command-execution scope | Amended |
| [ADR-022 amend 03-13](ADR-022-amendment-2026-03-13.md) | Capability-based approval | Amended |
| [ADR-022 amend 04-20](ADR-022-amendment-2026-04-20.md) | Phase G–H gate | Amended |
| [ADR-023](ADR-023-deterministic-edit-loop.md) | Deterministic edit loop | Amended |
| [ADR-023 amend 05-01](ADR-023-amendment-2026-05-01.md) | Repeated read-only signature detection | Amended |
| [ADR-023 amend 05-03](ADR-023-amendment-2026-05-03.md) | Final-answer fallback at tool-round limit | Amended |
| [ADR-024](ADR-024-zero-licensing-cost-agent-parity-gaps.md) | Zero-licensing-cost parity gaps | Active (PG-03; [#463](https://github.com/aistar-au/vexcoder/issues/463)) |
| [ADR-028](ADR-028-application-facade-and-transport-boundaries.md) | Application facade and transport boundaries | Active ([#465](https://github.com/aistar-au/vexcoder/issues/465)) |
| [ADR-029](ADR-029-stream-parser-completeness-and-session-persistence.md) | Stream parser completeness | Accepted |
| [ADR-030](ADR-030-runtime-task-state-and-orchestrator-control-flow.md) | Runtime task state and orchestrator control flow | Accepted |
| [ADR-031](ADR-031-operator-surface-ui-overhaul.md) | Operator surface UI overhaul | Accepted |
| [ADR-032](ADR-032-prompt-area-interactivity-and-context-guard.md) | Prompt area interactivity and context guard | Accepted |
| [ADR-032 amend 05-01](ADR-032-amendment-2026-05-01.md) | Read-file continuation guidance | Amended |
| [ADR-033](ADR-033-hybrid-retrieval-context-architecture.md) | Hybrid retrieval context architecture | Accepted |
| [ADR-033 amend 05-12](ADR-033-amendment-2026-05-12.md) | Locate-then-edit cache | Amended |
| [ADR-034](ADR-034-multi-agent-parallel-task-execution.md) | Multi-agent parallel task execution | Active ([#464](https://github.com/aistar-au/vexcoder/issues/464), [#469](https://github.com/aistar-au/vexcoder/issues/469)) |
| [ADR-035](ADR-035-undo-checkpoints-and-binary-safe-rollback.md) | Undo checkpoints and binary-safe rollback | Accepted |
| [ADR-038](ADR-038-memory-first-architecture-with-minimal-disk-io.md) | Memory-first architecture with minimal disk I/O | Accepted |
| [ADR-038 amend 04-13](ADR-038-amendment-2026-04-13.md) | Task-state cold-start memory bounds | Amended |
| [ADR-039](ADR-039-neutral-cli-voice-and-spatial-status-language.md) | Neutral CLI voice and spatial status language | Proposed (Batches B–D pending) |
| [ADR-040](ADR-040-real-time-local-pulse-telemetry.md) | Real-time local pulse telemetry | Proposed |
| [ADR-041](ADR-041-transcript-renderer-wiring-and-compact-tool-paragraphs.md) | Transcript renderer and compact tool paragraphs | Accepted |
| [ADR-042](ADR-042-tool-registration-and-approval-layer.md) | Tool registration and approval layer | Active (amended 2026-12-12; #459, [#466](https://github.com/aistar-au/vexcoder/issues/466)) |
| [ADR-043](ADR-043-structured-output-parser-adoption-gates.md) | Structured output parser adoption gates | Active |
| [ADR-044](ADR-044-test-suite-scalability-and-fixture-patterns.md) | Test suite scalability and fixture patterns | Active (test-layout checks outstanding) |
| [ADR-045](ADR-045-replay-first-task-document-and-single-writer-state.md) | Replay-first task document and single-writer state | Proposed |
| [ADR-046](ADR-046-agent-peer-message-channel.md) | Agent peer message channel | Accepted |
| [ADR-047](ADR-047-block-delta-protocol-discovery-dual-protocol-support.md) | Block-delta protocol discovery and dual-protocol support | Accepted |
| [ADR-047 amend 04-16](ADR-047-amendment-2026-04-16.md) | API-first runtime event envelope | Amended |
| [ADR-047 amend 04-16 add](ADR-047-amendment-2026-04-16-addendum.md) | Envelope addendum | Amended |
| [ADR-047 amend 04-20](ADR-047-amendment-2026-04-20.md) | RuntimeEnvelope consumer boundary | Amended |
| [ADR-047 amend 05-01](ADR-047-amendment-2026-05-01.md) | Tagged tool calls normalized at ingress | Amended |
| [ADR-047 amend 05-03](ADR-047-amendment-2026-05-03.md) | Runtime tool ID for single block-start event | Amended |
| [ADR-047 amend 12-30](ADR-047-amendment-2026-12-30.md) | Written calls and model history | Amended |
| [ADR-048](ADR-048-operator-permissions-overlay-and-mode-precedence.md) | Operator permissions overlay and mode precedence | Proposed |
| [ADR-049](ADR-049-shared-prefix-prompt-caching-and-fork-controls.md) | Shared-prefix prompt caching and fork controls | Active (shared prefix exists; runtime verification pending) |
| [ADR-050](ADR-050-doc-codepath-drift-detection.md) | Source-map and documentation path verification | Active (file inventory check implemented; other follow-ups pending) |
| [ADR-051](ADR-051-durable-working-set-record-and-context-continuity.md) | Durable working-set and context continuity | Accepted (Phases 1–5 merged; #460, [#462](https://github.com/aistar-au/vexcoder/issues/462) pending) |
| [ADR-052](ADR-052-canonical-tool-evidence-and-internal-api-conformance.md) | Canonical tool evidence and internal API conformance | Active (implementation pending; #450–#455) |
| [ADR-053](ADR-053-ratatui-inline-viewport-and-scrollback-integrity.md) | Ratatui inline viewport and scrollback integrity | Active (implementation pending; #449) |
| [ADR-054](ADR-054-upstream-sandbox-admission-and-execution-boundary.md) | Upstream sandbox admission and native process isolation | Proposed ([#472](https://github.com/aistar-au/vexcoder/issues/472)) |
| [ADR-055](ADR-055-runtime-result-ownership.md) | Runtime result ownership across surfaces | Proposed ([#495](https://github.com/aistar-au/vexcoder/issues/495), [implementation checklist](../TASKS/REF-02-runtime-implementation-checklist.md), [audit](../TASKS/REF-02-runtime-direction-audit.md)) |
| [ADR-056](ADR-056-diagnose-failed-edits-before-spending-more-compute.md) | Diagnose failed edits before spending more compute | Active ([#510](https://github.com/aistar-au/vexcoder/issues/510)) |
| [ADR-056 amend 01-02](ADR-056-amendment-2027-01-02.md) | Repair verification and validation memory | Proposed ([#510](https://github.com/aistar-au/vexcoder/issues/510)) |

## Top-Level ADRs Pending Archival

| ADR | Title | Status |
| :--- | :--- | :--- |
| [ADR-013](ADR-013-tui-completion-deployment-plan.md) | Historical TUI deployment plan | Amended by ADR-031/053 (obsolete launch and test references) |
| [ADR-018](ADR-018-managed-tui-scrollback-streaming-cell-overlays.md) | Managed TUI scrollback | Deprecated by ADR-027 |
| [ADR-025](ADR-025-runtime-json-handoff-contract.md) | Runtime JSON handoff cutover | Complete historically; current conformance in ADR-052 |
| [ADR-026](ADR-026-localapiserver-transport-binding.md) | LocalApiServer transport binding | Complete |
| [ADR-027](ADR-027-full-screen-tui-command-session-capture.md) | Historical full-screen view | Amended by ADR-031/053 for current inline viewport |

## Archived Completed ADR Records

| ADR | Title | Status |
| :--- | :--- | :--- |
| [ADR-001](completed/ADR-001-tdm-agentic-checklist-strategy.md) | TDM agentic checklist strategy | Accepted |
| [ADR-002](completed/ADR-002-lexical-path-normalization.md) | Lexical path normalization | Accepted |
| [ADR-003](completed/ADR-003-dual-protocol-api-auto-detection.md) | Dual-protocol API auto-detection | Accepted |
| [ADR-004](completed/ADR-004-runtime-seam-headless-first.md) | Runtime seam headless-first | Deprecated by ADR-006/007 |
| [ADR-005](completed/ADR-005-cfg-test-mock-injection.md) | `cfg(test)` mock injection | Accepted |
| [ADR-006](completed/ADR-006-runtime-mode-contracts.md) | Runtime mode contracts | Accepted |
| [ADR-007](completed/ADR-007-runtime-accepted-work-path-no-alt-routing.md) | Accepted work path no-alt-routing | Accepted |
| [ADR-008](completed/ADR-008-runtime-cutover-parity-guardrails.md) | Runtime cutover parity guardrails | Accepted |
| [ADR-009](completed/ADR-009-runtime-core-tui-interaction-contract.md) | TUI interaction contract | Accepted |
| [ADR-010](completed/ADR-010-runtime-core-tui-viewport-and-transcript.md) | TUI viewport and transcript | Accepted |
| [ADR-011](completed/ADR-011-runtime-core-tui-render-loop-and-lifecycle.md) | TUI render loop and lifecycle | Accepted |
| [ADR-012](completed/ADR-012-runtime-core-tui-deployment-gate.md) | Historical TUI deployment requirement | Historical acceptance; launch flag and test no longer in current tree |
| [ADR-014](completed/ADR-014-runtime-core-policy-dedup-and-enforcement.md) | Policy dedup and enforcement | Accepted |
| [ADR-015](completed/ADR-015-local-endpoint-text-protocol-default.md) | Local endpoint text-protocol default | Accepted |
| [ADR-016](completed/ADR-016-local-tool-loop-guard-and-correction.md) | Local tool-loop guard and correction | Accepted |
| [ADR-017](completed/ADR-017-append-single-session-runtime.md) | Append single-session runtime | Deprecated by ADR-018 |
| [ADR-019](completed/ADR-019-adr-018-follow-up-correctness-cutover-cleanup.md) | ADR-018 correctness cutover | Deprecated by ADR-027 |
| [ADR-020](completed/ADR-020-looping-architecture-enriched-response-correctness.md) | Historical enriched-response decision | Historical acceptance; current evidence fidelity under ADR-052 and #450 |
