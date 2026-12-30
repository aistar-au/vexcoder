# Runtime implementation checklist

[ADR-055](../adr/ADR-055-runtime-result-ownership.md) · [Audit and sources](REF-02-runtime-direction-audit.md) · [Review receipts](../tests/fixtures/runtime_audit/README.md) · [Patch specification](REF-03-runtime-implementation.md)

[Proposed #507 stdio transport](REF-05-stdio-transport.md) and [correctness audit](REF-05-correctness-audit.md) extend this checklist. Earlier REF-05 references to local inference retain their original meaning.

## Required order

The cross-PR merge checklist lives in [PR #496](https://github.com/aistar-au/vexcoder/pull/496). This file defines the tests to run at each boundary. Review the specification independently of implementation. Verify the [commit and tree locks](REF-03-runtime-implementation.md#review-inputs) and the [read control](REF-03-upstream.md#independent-read-check). Review #505 against main after #496, including ADR-023, ADR-033, the index and the file inventory.

- [ ] Use pinned builds before P03, without importing either branch into main. Record independent deterministic results for [#500 serialized reads](REF-03-runtime-implementation.md#targeted-reads-and-memory) and [#502 pruning](REF-03-runtime-implementation.md#old-read-clearing). Check actual outgoing bytes on both APIs, Unicode continuations, simultaneous pulses, exact edited bytes, real question boundaries, the protected suffix, paired calls and the seven recorded-response cases. After either cut, every reference must resolve in the outgoing request.
- [ ] Track live grades, performance, missing evidence and permission to merge [separately](REF-03-runtime-implementation.md#current-implementation-order). Keep incomplete cells open. Resolve the tool budget at 4,096 and 8,192 before the CPU study.
- [ ] **P03 on main.** After #496, #505 and the deterministic prerequisites, implement and merge P03 independently of #503 and issue closure. Require [schema correctness](REF-03-runtime-implementation.md#p03-schema-correctness) on the integration SHA. Compare generated, committed and served schemas with published v1. Run Rust and Python against the same positive and negative corpus. Reject malformed requests and out-of-order SSE before mutation.
- [ ] Establish Messages v1 and Chat Completions first. Require [native and written call conformance](REF-03-runtime-implementation.md#p03-tool-call-schemas) for both, including XML-style parameters, function JSON, tagged JSON, split input, conflicting forms and inert text. Run `plan_03_wire` and `plan_03_call_schemas` before advancing.
- [ ] Keep #503 in draft on its separate review base until #496, #505 and P03 land. Update #503 against that main. Preserve the [private pruning assertions](REF-03-runtime-implementation.md#p03-schema-correctness) and rerun both protocols, recorded responses, inventory and full CI on the integrated SHA. Obtain review before merge. Track live model accuracy in [#510](https://github.com/aistar-au/vexcoder/issues/510) separately from merge permission. After merge verify readback on main for each issue separately. Close only the issue whose criteria pass.
- [x] After #503 integration and the deterministic #500 and #502 readback on main, begin P05. Live model accuracy continues separately in #510. Require [single parser, single egress and single internal API](REF-03-runtime-implementation.md#single-parser-single-egress-single-internal-api). Prove each [protocol boundary](REF-03-runtime-implementation.md#protocol-conformance-matrix) with its own fixture. Reject independent result synthesis and provider parsing in every consumer. [P05 evidence](https://github.com/aistar-au/vexcoder/issues/495#issuecomment-8209798690) records both runs on [44a693b2](https://github.com/aistar-au/vexcoder/commit/44a693b2a7091b36b0c92f122219f74a8e537fac) and the [#523 merge](https://github.com/aistar-au/vexcoder/commit/0e0f19ffe98fe3af085bd9450c7bca2d97880f3c).

The numbered sections group regression cases. Follow the [phase dependencies](REF-04-runtime-contract.md#15-landing-order) and rerun affected cases on each new integration SHA.

## 1. Reproduce the failures on one revision

- [ ] Verify the [review inputs](REF-03-runtime-implementation.md#review-inputs) and record the new integration tree and locked versions. Recheck the [five candidate diffs](REF-02-runtime-direction-audit.md#pull-requests-and-integration-evidence) and defer the #494 projection port to P07. Preserve the #493 and #494 failure controls.
- [ ] Build one integration tree. Resolve generated inventory changes once. Record the tree ID and run `cargo check --locked --workspace --all-targets`.
- [ ] Turn the [six probes](REF-02-runtime-direction-audit.md#results-measured-in-isolated-test-copies) into regression tests. Count model requests, tool invocations and document entries independently.
- [ ] Record the failing assertion for each reproduced defect. Keep the passing Rust test for malformed timestamps.

## 2. Isolate reads and remove duplicate writes

- [ ] Preserve the #500 conversation-owned [read anchors](../src/tools/pulse_ledger.rs) and enforce task and pulse isolation. Pass the owning ledger through [read routing](../src/state/conversation/tools/routing.rs) and [edit selection](../src/tools/operator/file_ops.rs).
- [ ] Repeat an ambiguous edit in task B after task A reads the target. Require rejection until B reads it. Clear B’s anchors and verify A retains its own.
- [ ] Trace `ToolCallCompleted` through [send_message_with_policy](../src/state/conversation/send_message.rs) and [push_tool_result_block](../src/state/conversation/streaming.rs). Remove the second document mutation. Preserve the model’s tool response.
- [ ] Feed one completion through the conversation fixture. Require exactly one document result before rendering. ([#453](https://github.com/aistar-au/vexcoder/issues/453), [#463](https://github.com/aistar-au/vexcoder/issues/463), [#469](https://github.com/aistar-au/vexcoder/issues/469))

## 3. Order and reduce events per task

- [ ] Give each task one [RuntimeEnvelopeNormalizer](../src/runtime/json_handoff.rs) before [mode dispatch](../src/runtime/loop.rs). Preserve validated identities from [ingress](../src/api/stream/ingress_adapter.rs). Assign missing local identities once.
- [ ] Start each pulse at sequence 1. Pass two consecutive pulses through [process_sse_frame](../src/api/stream/sse_framing.rs). Reject gaps, reused frame IDs and mismatched tasks before mutation.
- [ ] Correlate provider and MCP responses by source and call ID. Preserve structured evidence, text, citations and errors. Complete two calls with distinct IDs and identical output in reverse order and retain both results in start order.
- [ ] Route accepted results through [TaskDocumentCondenser](../src/runtime/task_document/condenser.rs) alone. Ignore verified repeats during replay. Reject conflicting completions. Assert one live effect and zero replay effects. ([#450](https://github.com/aistar-au/vexcoder/issues/450), [#452](https://github.com/aistar-au/vexcoder/issues/452), [#453](https://github.com/aistar-au/vexcoder/issues/453), [#456](https://github.com/aistar-au/vexcoder/issues/456))

## 4. Drive three views from one execution

- [ ] Extend [the schema fixture](../src/server/tests/schema.rs) to capture one single-round request and its ordered envelopes. Fail on a second model POST.
- [ ] Encode the authorized capture once as SSE in [the Local API](../src/local_api.rs). Remove the second normalization pass.
- [ ] Render the reduced document in [the TUI](../src/app/model_update.rs). Remove corresponding result writes. Keep input, approval responses and viewport controls local.
- [ ] Apply the same capture to `BatchProjection` in [batch mode](../src/batch_mode.rs). Emit one record per pulse and one summary. Verify `vex -p hello -m jsonl exec` separately with the Local API stopped.
- [ ] Compare decoded SSE, document and batch results for answer, ordered calls, usage, changes, validation and outcome. Repeat for denial, cancellation, failure and limits. Block cutover on any mismatch. ([#495](https://github.com/aistar-au/vexcoder/issues/495))

## 5. Preserve evidence across compaction and restart

- [ ] Filter private data before storage. Save permitted evidence by task, pulse and call before [bounding excerpts](../src/tool_evidence.rs). Keep [numbered results](REF-04-runtime-contract.md#45-results-stay-readable) within 1 MiB each, 4 MiB per task in memory and 16 MiB per task on disk. Recheck access on retrieval.
- [ ] Apply the [window and pruning rules](REF-04-runtime-contract.md#41-request-budget). An absent report alone cannot reject a request. Test the effective budget and the refusal path separately. Compact a 40-line result, restart and recover line 39 through `read_file` with `result:7` without rerunning the original tool. Deny expired and cross-task reads.
- [ ] Persist IDs, accepted position and each pulse outcome in [the snapshot](../src/runtime/task_document/task_state_bridge.rs). Restore cancellation as cancellation. Keep missing historical outcomes unknown. Resume at the next unused pulse.
- [ ] Publish matching evidence and working-set generations before the checkpoint. Inject write, sync and rename failures at [normal completion](../src/app/pulse.rs) and explicit compaction. Preserve the last valid checkpoint and report degraded recovery separately from execution. ([#454](https://github.com/aistar-au/vexcoder/issues/454), [#460](https://github.com/aistar-au/vexcoder/issues/460))

## 6. Validate the API and bound delivery

- [ ] Repeat P03 on live requests and SSE against `GET /v1/schema`. Reject `bad-date` in both Rust and [the CI validator](../scripts/check_runtime_envelope.py). Test old readers before emitting `repository_scope`. Version incompatible changes.
- [ ] Bound [pulse delivery](../src/server/handlers/mod.rs) by bytes and event count. Simulate stalled readers, disconnects and serialization failures. Preserve the committed result and expose incomplete delivery. Never retry a pulse POST to recover output.
- [ ] Recover [watch lag](../src/server/handlers/session.rs) from a fresh snapshot. Report closed [frontend channels](../src/runtime/context.rs). Verify a passive disconnect leaves the outcome unchanged.
- [ ] Fail closed on controller loss. An API approval expires at 600 seconds on a monotonic clock. Require HTTP 409, `approval_expired` and zero effects for a late reply. TUI approvals have no timeout. Test closed, expired, revoked and mismatched decisions through `POST /v1/approve`. Require zero privileged effects. ([#451](https://github.com/aistar-au/vexcoder/issues/451), [#457](https://github.com/aistar-au/vexcoder/issues/457), [#458](https://github.com/aistar-au/vexcoder/issues/458), [#459](https://github.com/aistar-au/vexcoder/issues/459))

## 7. Enforce repository and process boundaries

- [ ] Exercise the production tool registry against a local bare remote. Verify executable identity, repository scope, credential admission and revocation immediately before dispatch. Consume each grant once.
- [ ] Test native Git, provider and MCP operations for allowed and denied access. Preserve command-specific exit codes. Record uncertain mutations and require reconciliation before retry.
- [ ] Run two [leased worktrees](../src/runtime/worktree_lease/lifecycle.rs) concurrently. Deny out-of-scope writes. Preserve dirty and unintegrated work on cleanup failure. Keep the task branch after release. Only prune a stale registration after proving lease ownership.
- [ ] Give each child an explicit directory and environment. Check distinct synthetic markers across model input, SSE, TUI, reports, persistence, telemetry and child environments. Require zero unauthorized matches and unchanged parent state.
- [ ] Cancel and time out child processes. Verify all descendants and handles close. Keep Windows agent execution on pipes until identity, containment, draining and byte integrity pass. ([#464](https://github.com/aistar-au/vexcoder/issues/464), [#465](https://github.com/aistar-au/vexcoder/issues/465), [#466](https://github.com/aistar-au/vexcoder/issues/466), [#467](https://github.com/aistar-au/vexcoder/issues/467), [#468](https://github.com/aistar-au/vexcoder/issues/468), [#472](https://github.com/aistar-au/vexcoder/issues/472), [#485](https://github.com/aistar-au/vexcoder/issues/485))

## 8. Require integrated checks

- [ ] Run `make gate-fast`, `bash scripts/check_forbidden_names.sh` and `python3 scripts/check_runtime_envelope.py` on the same revision.
- [ ] Add the regression fixtures to [architecture CI](../.github/workflows/arch-contracts.yml). Force a duplicate result in an isolated fixture and verify the check fails. Restore the fixture and verify it passes.
- [ ] Require the observed `tool-evidence-contract` status on PRs and run it on main. Record base, head, platform, fixture version, counts and job links. Recheck after any head changes. ([#455](https://github.com/aistar-au/vexcoder/issues/455), [#474](https://github.com/aistar-au/vexcoder/issues/474))

## 9. Verify native scrollback after step 8

- [ ] Keep mutable rows in the live viewport. Send only committed entries through one [Ratatui writer](../src/tui_frontend.rs). Acknowledge confirmed insertions before drawing.
- [ ] Inject setup, partial insertion, draw and [restoration](../src/tui_handle.rs) failures. Preserve pending entries and stop on uncertain writes. Verify cleanup and cursor restoration.
- [ ] Resize with overlays, wrapping and wide characters. Compare the locked build with the [upstream resize fix](https://github.com/ratatui/ratatui/commit/b45e20c16291a9369affb7d963cda7f2ed97d701). Verify every committed entry appears once in PTY/VT tests and on supported physical displays. ([#449](https://github.com/aistar-au/vexcoder/issues/449))

## 10. Verify the integration revision

- [ ] Repeat step 8 on the integration revision. Attach the results from steps 2–9 to [the integration checklist](https://github.com/aistar-au/vexcoder/issues/474). Leave each unverified item open.

## Independent maintenance

- [ ] Regenerate the [path inventory](completed/REPO-RAW-URL-MAP.md) from tracked paths. Check portability and identical output on a second run. ([#484](https://github.com/aistar-au/vexcoder/issues/484))
- [ ] Split oversized test modules by behavior. Compare test inventories before and after the split and run [the growth check](../scripts/check_test_module_growth.py). ([#489](https://github.com/aistar-au/vexcoder/issues/489))
