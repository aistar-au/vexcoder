# Vexcoder | Proving one runtime result across every consumer

[Implementation specification for #507](REF-05-stdio-transport.md) | [Runtime checklist](REF-02-runtime-implementation-checklist.md)

**Decision record and implementation audit.** Read with [#495](https://github.com/aistar-au/vexcoder/issues/495), [#496](https://github.com/aistar-au/vexcoder/pull/496) and the [landing order](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L702-L718). The main acceptance criterion is that a single accepted run gives every authorized consumer the same result. A smaller binary is optional.

[Decisions](#review-decision) | [Commit audit](#commit-audit-and-what-is-actually-in-progress) | [Internal API](#one-internal-api-and-one-result-path) | [Edit correction](#edit-correction) | [JSON-RPC](#json-rpc-without-a-second-runtime) | [Issue register](#outstanding-work-by-issue) | [TLS and release](#optional-release-work-and-tls)

## Review decision

Keep the v1 schemas fixed. Keep [#503](https://github.com/aistar-au/vexcoder/pull/503) in draft until the outstanding live, review and readback requirements are met at their respective stages. Develop the framing fixtures for [#507](https://github.com/aistar-au/vexcoder/issues/507) independently. Expose the command only after it can use the same accepted frames, controller, recovery and cleanup paths. Keep [#508](https://github.com/aistar-au/vexcoder/issues/508) outside the runtime change.

**The first reducer regression** feeds a single completed tool signal into a conversation with an active task document. Count the incoming signal, the actual tool dispatch, the document result and the serialized event separately. Test failure as well as success. There are two paths into the reducer for that signal on the reviewed code. A test that only validates each event as JSON can miss this. Fix that boundary in the P04/P02 work after the prerequisites. Preserve the model's tool reply.

**Three independent verdicts** explain most of the apparent contradictions in the evidence.

| Question | Proof | What can still go wrong |
| --- | --- | --- |
| Did the protocol work? | Original bytes, strict decode, closed call arguments, schema, ordered identities and complete stream | A valid approval can name another task. A valid tool call can propose a wrong change. |
| Did the runtime do exactly what was admitted? | Pending binding, grant redemption, counted dispatch, committed result and replay counts | Applying exactly the proposed patch can leave incorrect code. |
| Did the edit solve the task? | Expected bytes or an independent behavior check, allowed diff, readback and applicable tests | A correct file can still lack required readback, a complete recording or an honest final response. Grade each separately. |

## What was verified

| Source lock | Use |
| --- | --- |
| [Main](https://github.com/aistar-au/vexcoder/commit/7a32cae788525a2ab06333c0ff2b8523792e3e42) `7a32cae7` | Tree `41dbf1f4`. Primary implementation reference after #506. |
| [Recorded port](https://github.com/aistar-au/vexcoder/commit/72d14017f24ad017678f7adc50ec9a72eca05685) `72d14017` | Tree `b574ac2b`. Local source and archive audit through the prompt change. |
| [Earlier review](https://github.com/aistar-au/vexcoder/commit/0d25d8477a26d3c122ae49d529899d9e4f571f42) `0d25d847` | Tree `19a4d6d2` matches [merge preview](https://github.com/aistar-au/vexcoder/commit/82a0471482a0e97e6536c1bd70cb4de6f8dece8e). The branch included the reviewed main tip. [Last diff](https://github.com/aistar-au/vexcoder/compare/72d14017f24ad017678f7adc50ec9a72eca05685...0d25d8477a26d3c122ae49d529899d9e4f571f42) changes a test and inventory. Production citations for the preceding revision apply here. |
| [#503 comparison](https://github.com/aistar-au/vexcoder/pull/503) `461f4742` | Tree `a4317ee6`. Use this revision to review admission and read authority. Keep the earlier repair records separate. |
| [#512, specify verified task completion and the 16 GiB CPU benchmark (#510, #511)](https://github.com/aistar-au/vexcoder/blob/6dec8c891dfd68f62684dd0da78d82da954fa3c2/TASKS/REF-06-verified-completion.md) | Compare the loop verdict with the stored state and the transport projection. The completion proposal remains under review. |
| Evidence scope | Issue and PR statuses reflect the reviewed snapshot. [Hosted receipt at that revision](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8102571969) and [completed follow-up table](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8101989670) are separate from the source lock. Re-lock before applying a change. |

**Original review.** On the main reference, `make check-arch check-git-drift` passed, including seven drift tests. The growth check against the first parent passed. All runtime specification digests matched. The manifest, lockfile and both v1 schema files were identical between main and `0d25d847`. The read-only checks below reproduced their expected results. They read the specified Git objects, so local edits do not change the result.

- `check-v1-boundaries.py` used the repository’s versioned Python validator with date checking enabled. Four commands and one event passed. Six malformed requests and three malformed events failed, including a bad timestamp. Two duplicate-key controls failed at the raw decoder. **Four deliberately invalid decisions still had valid shapes** when a single `once` grant belonged to task `t` and the stream was empty. A different task, a frame ID in place of the decision ID, a request for `session` and a first event numbered 3 all require independent state checks. This demonstrates a limit of schema validation. It does not demonstrate that the runtime accepts those decisions.
- `check-edit-fixture.py` checked the two [archive digests](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/tests/fixtures/runtime_contract/ingress/SHA256SUMS) and computed the exact six requested renames in memory from the original three files. It found **five of six** in the archived final files. Both response arrays contain 22 entries. This is a historical failing control, distinct from the later live study below.

**Reproduce from a full clone.** Start in a checkout of this specification with both scripts under `tests/fixtures/stdio_507/`. Use Python 3.11 or newer with `jsonschema==4.26.0`, `rfc3339-validator==0.1.4` and `six==1.17.0`. The archived port is outside main history. If missing, fetch the named pull request and check the exact object again. If no longer reachable, obtain the specified Git object from the review archive. Never substitute a later fixture.

```bash
set -euo pipefail
AUDIT="$PWD/tests/fixtures/stdio_507"
BASE=7a32cae7
PORT=72d14017
git cat-file -e "$BASE^{commit}"
git cat-file -e "$PORT^{commit}" 2>/dev/null || git fetch origin refs/pull/503/head
git cat-file -e "$PORT^{commit}"
python3 "$AUDIT/check-v1-boundaries.py"
python3 "$AUDIT/check-edit-fixture.py"
```

Use a separate clean checkout at `7a32cae7` for these source-only checks.

```bash
set -euo pipefail
test "$(git rev-parse HEAD)" = "$(git rev-parse --verify '7a32cae7^{commit}')"
make check-arch check-git-drift
python3 scripts/check_test_module_growth.py HEAD^1
(cd tests/fixtures/runtime_spec && sha256sum -c SHA256SUMS)
```

| Script | SHA-256 |
| --- | --- |
| `check-v1-boundaries.py` | `98a62d240e2f51dcb2c78c4eebd06ddd46dba5bc981bbb3adacfde80ca1f75d4` |
| `check-edit-fixture.py` | `7011d96bbd421741f1fa21378570e4902afa92c71f467dcf3c5acaec47d9c7b4` |

**Evidence limits.** Rust tooling was unavailable here. Native tests, instrumented recordings, hosted checks and sizes below are attributed to the project. I did not run a fresh inference run, a network negotiation, a new release build or a memory benchmark. The probes only read the archived data.

## Commit audit and what is actually in progress

[#496](https://github.com/aistar-au/vexcoder/pull/496) merged on December 26 at [610c5147](https://github.com/aistar-au/vexcoder/commit/610c5147e834a175633df617a9b2cc7cedeea751). It admitted the specification, evidence and sequence of work. Its editable checklist continues to track implementation. A completed documentation merge and unfinished runtime work are consistent. Preserve its [five separate grades](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L9-L29), the C1-C20 choices including provisional C8, and the authority changes in #505. Do not import the archived 184-commit branch or treat its prototype as production.

| Commit or range | Change and consequence |
| --- | --- |
| [#505](https://github.com/aistar-au/vexcoder/pull/505) to [#506](https://github.com/aistar-au/vexcoder/pull/506) | Authority landed at `30a50e97`. P03 added v1 and tool-call validation. [e74be645](https://github.com/aistar-au/vexcoder/commit/e74be6457ec7fd28fb4b069f5295d4c34a48f893) added the main checks. [e6fef1e0](https://github.com/aistar-au/vexcoder/commit/e6fef1e04932c28944c63d1542b1892f2e5e999c) corrected ID overflow handling. |
| [cf8df673](https://github.com/aistar-au/vexcoder/commit/cf8df67369b5d8eb06596f59e82bd1dac67066cf) to main | A provider error could appear alongside a tool finish and release a pending read. [Error precedence](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api/stream/sse_framing.rs#L175-L191) and the [regression](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/tests/schema/plan_03_call_schemas.rs#L203-L219) demand one request, no approval, start or read, one error and a failed pulse. Include the same combination on fallback and both protocols. |
| [1b5df1e1](https://github.com/aistar-au/vexcoder/commit/1b5df1e12d7cbaeacd632419ff44ed4592896f7a) and [18fafad0](https://github.com/aistar-au/vexcoder/commit/18fafad07b72cca9376f37b78bc3c7719a2dc98b) | Ported read delivery, edit locations, paired history and bounds. Check removal notes contain only permitted facts and every surviving reference resolves in the emitted request. |
| [52cb54b7](https://github.com/aistar-au/vexcoder/commit/52cb54b7f7a90af22a234a333c7b93e2f74adeda) and [c6d596e0](https://github.com/aistar-au/vexcoder/commit/c6d596e07b3cda3e71a284f5dc6d816b761bf8ac) | Listener timing and upload handling, then the targeted API decision before mutation and readback. Keep a counted interrupted approval case that produces no write. |
| [f89f601b](https://github.com/aistar-au/vexcoder/commit/f89f601b10a54da5e6800c962c774a802e03a37a), [7bfdbc46](https://github.com/aistar-au/vexcoder/commit/7bfdbc468c0be5b1eb5ba414a22ebf21a7a7b511), [1a785216](https://github.com/aistar-au/vexcoder/commit/1a7852166b0d7b1301ed596145e437c136217916) | Targeted prompt allocation, release of read buffers and permit before the worker turn ends, then full-registry budgeting. The original live matrix belongs to this last revision. |
| [72d14017](https://github.com/aistar-au/vexcoder/commit/72d14017f24ad017678f7adc50ec9a72eca05685) | [Two prompt lines](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/api/client/mod.rs#L251-L256) stopped directing every edit to one tool and allow rereading changed or unavailable text. The [receiver](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/api/client/tests/projection.rs#L148-L169) checks exact registry schemas, prompt instructions and the 183-token cap. That removes a specific instruction conflict. Edit accuracy still needs live evidence. |
| [0d25d847](https://github.com/aistar-au/vexcoder/commit/0d25d8477a26d3c122ae49d529899d9e4f571f42) | [Receiver isolation](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8102383335) fixes a 256 versus 1,024 output-token race using the [shared environment lock](https://github.com/aistar-au/vexcoder/blob/0d25d8477a26d3c122ae49d529899d9e4f571f42/src/api/client/tests/protocol.rs#L286-L298). [Reported](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8102571969) 11/11 hosted and 1,128/1,128 locked workspace checks. The PR is still a draft. |

## One internal API and one result path

A pulse begins with a user submission. It can contain multiple rounds, tools, edit attempts and validations. A single-round fixture should issue one generation request. Real multi-round tasks may require more. Count discovery, retries and fallback separately. Count consumers independently of generation.

```text
input / interrupt / decision  -> task owner -> one prepared generation request per attempt
                                              |
                                      provider SSE or JSON
                                              |
                               StreamParser + checked calls
                                              |
                       typed facts, policy, counted dispatch
                                              |
                 task writer -> validate + reduce + commit once
                                              |
                         immutable accepted frame + snapshot
                     /           |             |             \
              runtime SSE      screen      batch/report     stdio
                          history, export, context, replay
```

One model encoder, one parser for model responses, one canonical normalizer per task, one reducer and one runtime SSE encoder. Other transports have framing. A JSON-RPC line decoder must never parse a provider response. The [internal contract](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L143-L169) preserves `ModelBackend::create_stream` and `SignalStream`. Treat their items as untrusted until the task writer accepts them.

### Findings that should drive the implementation

| Observation at the cited revision | Exact correction and failing control |
| --- | --- |
| The [main request](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/api/client/mod.rs#L918-L931) is serialized, counted and sent via [body](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api/stream_ingress.rs#L355-L377). The [fallback](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api/stream_ingress/non_stream.rs#L13-L65) rebuilds and sends via `.json`. [ApiProtocol](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/api/client/mod.rs#L315-L328) duplicates `ModelProtocol`. | **P05.** Exhaustively match one enum. Build a private prepared request owning the URL, headers and bytes. Resolve the tools, budget and protocol once per attempt. Send the bytes that were counted. Compare bytes at the loopback receiver. Inject a second sender and require failure even when outputs match. |
| [Provider adapter](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/api/stream/ingress_adapter.rs#L7-L30) and [API mode](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/local_api.rs#L36-L78) construct normalizers. An adapter-local ID has no authority over a task. | **P05 and P04.** Choose source at the trusted entry. Parse SSE and fallback into one round state machine. Carry typed `RoundFacts` and validated calls. Only `TaskRun` assigns public IDs and positions. A v1-looking object on the provider connection must never acquire replay or tool authority. |
| The candidate [applies a completion then forwards it](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/send_message.rs#L339-L374). [The helper](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/streaming.rs#L129-L165) synthesizes a second result signal and [applies it](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/state.rs#L421-L427). The [condenser](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/task_document/condenser.rs#L200-L265) appends on either result arm. | **P04 and P02.** Make forwarding presentation-only after a result is accepted. Route local tool results that currently rely on the helper through the writer first. Preserve the paired tool response to the model. Test one active document row per identity on both paths. This is a duplicate mutation path in source, with tool dispatches counted separately. |
| [Preview](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/runtime/json_handoff.rs#L993-L1049) validates and sizes an encoded value, then discards those bytes. Commit can change `emitted_at`. [API output](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/local_api.rs#L202-L230) serializes again and discards send errors. | **P04 and P10.** Freeze all public fields including time before final validation. Serialize once and retain the checked bytes. Inject clock drift between preview and commit, oversize, encode failure and reducer rejection. Assert zero change to position, document, call index and log on rejection. |
| [Approval handler](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/handlers/mod.rs#L428-L459) and [API mode](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/local_api.rs#L161-L200) participate in publication. The [candidate approval helper](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/tools/mod.rs#L59-L87) returns true when its sender is absent. | **P11.** An absent controller must deny any operation requiring a decision. Exercise the real registry and real decision channel. A handler submits a command to the owner. Only the writer emits the resolution. A source branch alone does not establish reachability from a given interface. |
| [Mode dispatch](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/loop.rs#L21-L53), [screen writes](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/app/model_update.rs#L310-L377) and [batch processing](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/batch_mode.rs#L545-L624) leave room for independent results. [Restoration](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/task_document/task_state_bridge.rs#L69-L82) can assume completion. | **P06, P07 and P09.** One bootstrap, one worker, one final status. Keep UI controls local. Use a reducer snapshot at a known position for views and recovery. Restore cancellation as cancellation. Missing historical status stays unknown. |

The old [downstream parser inventory](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L266-L274) describes an earlier base. [Main forwarding](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/context.rs#L518-L585) already passes structured updates and the [worker](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/state/conversation/send_message.rs#L338-L376) uses typed recovery. Guard against reintroduction. Do not implement the same removal twice.

### Writer contract

1. Keep command decode and provider ingress separate. Both use the existing strict visitor where v1 or tool arguments require it. Preserve raw fragments and reject repeated decoded keys before a map discards information. The registry binds a closed argument object once. Apply schema, canonicalization, cross-field alternatives and policy in that order with collisions checked before discarding aliases. A diagnostic placeholder can never become a tool argument.
2. Assemble Messages calls by block index, Chat calls by choice and call index. Bind original source, task, pulse, round, provider ID and call name. Assign a distinct runtime call ID with checked arithmetic. No ID prefix selects a syntax. Preserve native result IDs on model egress. Round-trip written calls as text under ADR-047. Reject ambiguous mappings.
3. Wait for successful round closure before releasing calls. Any native presence takes precedence over written candidates in either order. Invalid native input cannot enable a written fallback. Refusal, provider error, abrupt end and cancellation discard pending candidates. Permit one local transport fallback only before accepted content in the specified empty, header-only or non-SSE cases. Malformed input never gets another parser. Preserve existing remote budgets.
4. Hold one short writer borrow. Stage the next task position, call transition, final timestamp, schema, encoded bytes and reducer delta. Check links to earlier frames, phase, counter space and encoded limits. Only after all can succeed, advance the document, cursor, call index and log together. Keep `AcceptedFrame` construction private, store the final bytes with the envelope and publish the same `Arc` after releasing the borrow. No await while holding the writer. Serialize dispatch per task so later frames cannot overtake a blocked publication.
5. A pulse starts at sequence 1. Require contiguous positions, unique frame IDs, a link to an earlier frame in this pulse and one end. Calls reference their own start. A live duplicate result fails without changing the first result. An identical previously verified replay entry is a no-op. Conflicting replay fails. Distinct calls with equal output survive. Close open blocks, promote only committed answer text, close unfinished calls, emit any error or limit, then one `pulse_end`. A repeated finish emits nothing. Journal late effects separately.
6. Keep argument assembly, model budget and event size separate. Per [P03 threshold tests](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L134-L141), a permitted 1,048,576-byte argument in a fragmented write fixture yields two requests and one exact write. One more byte yields one request, one `tool_arguments_too_large`, no approval or write, and failure. Size [public frames](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L400-L405) including JSON escaping at 128 KiB. Fold authorized argument deltas losslessly. Require the complete arguments before dispatch.
7. Persist a permitted snapshot with its accepted position and evidence generation. Restore the next unused pulse and call numbers, including cancellation and unknown historical outcomes. Inject failure at write, sync and rename. Retain the previous valid generation, report degraded recovery separately and never rerun an uncertain mutation to reconstruct a result.

### Every consumer has an explicit proof

| Surface | Permitted source and assertion |
| --- | --- |
| Local API HTTP and local socket | [One SSE framer](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/sse.rs#L10-L22) wraps accepted bytes. Decode and compare every frame, ID, frame link, timestamp and usage against the capture. Keepalives consume no position. Detach a slow passive reader without changing the task. Reject a v1 reconnect POST carrying `Last-Event-ID` with 409 `resume_unavailable` and no new work. |
| Interactive screen | Render the committed document. Keep input, scroll and prompts local. Remove result writes in callbacks. A dropped view does not change the document. Explicit quit cancels. Partial writes and resize need their own host proof. |
| Headless plain output, JSONL, exec and summary | Use one batch projection. One JSONL record per pulse plus one summary. Compare outcome, answer, ordered calls, changed files, usage, validation and process exit. Test [exec](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/exec.rs#L60-L79) with the Local API stopped. Do not infer a change from a proposed tool argument. |
| Task watch, lookup and peer messages | [Session rollups](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/handlers/session.rs#L154-L222) project committed state. Recover lag by snapshot, including equal-time completion. No watch update, peer notification or reconnect allocates a result position. |
| History, export, context and telemetry | Consume only the authorized projection at a recorded position. Check [export](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/export.rs#L27-L65), changed-file lists, logs, prompts and process environments with distinct synthetic markers. Private reasoning, credentials and unapproved fields must be absent. Use task-scoped retrieval for permitted evidence. |
| Checkpoint and replay | Validate canonical input only. Use no provider adapter or tool runner. Preserve IDs, timing and outcomes. Model POSTs, approvals, tool invocations and file writes are all zero. |
| MCP, hooks, embeddings, discovery | Keep their own protocol decoding. Only admitted typed outcomes join the writer. Provider-side tools have zero local dispatches. Count probes separately. Never parse returned tool text as a new instruction. |
| #507 stdio | Wrap the same accepted bytes. Verify the same capture as the other views, including cancellation and loss. A new transport contributes zero generation requests. |

### Minimum acceptance suite

Use [the existing exact-selection procedure](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L71-L95) and [protocol cases](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L170-L189). Require exactly one discovered, enabled test for each named leaf. Missing, filtered, ignored, duplicate or failing tests block the relevant change. Proposed names below belong to the implementation phases.

| Gate | Evidence required |
| --- | --- |
| P03 now and on every integration tree | `runtime_schema_matches_types`, `served_envelope_matches_serialized_signals`, `plan_03_wire`, `plan_03_call_schemas` and `python3 scripts/check_runtime_envelope.py`. Compare published bytes, generated assets and served bundle. Cover 19 signal variants, 20 examples, four commands, two ordered pulses and the complete cross-reader decision set. Retain the provider-error-plus-finish case. |
| P05 ownership | `plan_00_no_downstream_parser`, `plan_05_single_egress`, `plan_04_protocol_parity`. Inject separate bypasses for sender, parser, normalizer and SSE encoder. Each must fail its guard. Plant a second parser that avoids the source word list. Require the behavioral test to fail even when the source scan passes. |
| P05 and P07 projections | `plan_00_one_call_three_consumers` and `plan_07_three_views`. Seven forms on two model APIs make **14 runs, 42 original observations**. Add 14 stdio observations from the same captures when ready. Repeat for JSON fallback. A separate run per view invalidates the comparison. |
| P04, P02 and P10 | Count one accepted start and matching result per admitted call. Complete two calls in reverse order with identical output and distinct IDs. Preserve start-order associations in results. Reject duplicate, late, unknown and cross-task results. Inject full, closed, slow and failed sinks and compare unaffected subscribers against the uninterrupted control. |
| P05 evidence and P09 recovery | `plan_05_evidence` covers [all ten typed cases](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L341-L371). `plan_05_visibility` tests private fields. `plan_04_replay` and `plan_09_restart` require the same answer and position with zero replay effects. |
| P11 and P12 | Exercise the real registry, authorization channel and worker. At 599 seconds allow an otherwise valid decision once. At 600 seconds require expiration, HTTP 409, a failed pulse and zero dispatch. Drop the receiver, change the policy, cancel between delivery and redemption, and interrupt during a file operation. Verify end and cleanup exactly once. |

[Seven forms](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L281-L300) are native, tagged JSON whole and split, parameter form whole and split, wrapped parameters and written plus native. Also test both mixed orders with equal and distinct paths, interleaving, literal closing tags in strings, escaped duplicate keys, malformed and missing input, quoted calls, fenced text, files containing calls, reasoning-only answers and inert tool output. For small streams test whole, every two-part byte split and one-byte chunks including UTF-8 and CRLF boundaries. Compare exact frames within a capture. Across distinct streams compare typed results using deterministic clocks and IDs, allowing chunk differences.

## Edit correction

### What the evidence establishes

The archived [repair tests](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/server/tests/repairs/cases.rs#L19-L44) deliberately preserve outcomes where applying a valid patch leaves the bug intact. A passing replay can reproduce an incorrect edit. In the [long fixture](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/server/tests/repairs/cases.rs#L111-L158) I computed the target bytes using the six explicit source locations in the task. The scan and pages files matched. For the patch file, all original lines remained and a new `let ended` line appeared after the `had_end` declaration. The use `!had_end` remained. The expected SHA-256 was `e0fec6440d1c0b479e58a7e6ad1acb6ac762fd6c1ee9e6eca37f4117a65df38a`, the archived SHA-256 was `dbbab5e9cb952c933af768c43d5a7256ee15184fdc188f7af504c2aa7c004abc`. These checks apply to the historical fixture only.

The later [24-row study](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8095448117) used candidate `1a785216` and separate controls. Its initial harness reported 21 failures, three ungraded and zero passes. The [independent file review](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8101907822) and [request audit](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8102007907) give a more precise diagnosis.

| Candidate rows | Observed result | Implication |
| --- | --- | --- |
| 17 and 21, Messages, 901 and 902 | 4/6 exact each. Old uses remained despite completion claims. First partial edit at request 8, first prefix change at 18. | The first failure precedes pruning. Check intent and use sites independently. |
| 19 and 23, Chat, matched settings | 2/6 exact each. First errors at requests 11 and 8, first prefix changes at 16 and 18 respectively. | Neither protocol establishes reliable completion. Later influence from pruning remains a separate question. |
| Repair cases with final files | 15 saved files matched faulty inputs. No write, verified fix or requested final response. | Record refusal, driver decision, tool selection and final bytes separately. Record proposals separately from test results. |

The original request stayed present in all 457 recorded requests across the two arms. The original 12 candidate recordings had 888 valid envelopes and 207 starts with matching ends, with 11 pulse ends. [Adding a separate row 13 attempt](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8102174203) gives 220 candidate requests carrying the four ordered schemas, 932 valid envelopes, 218 matching start/end pairs and 12 pulse ends in 13 recordings. These are different denominators. The [approval review](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8102488816) found 45 matching resolutions plus five cancellations for 50 requests. It proves correlation on those recordings. It cannot prove redemption or correct bytes.

The driver sometimes used an earlier proposal when current arguments were empty. Join by call ID, buffer until validated closure and retain missing arguments as unknown. Keep original rows 13, 20 and 24 ungraded and omit 14 and 16 from stop-time comparisons. The [separate second attempts](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8101989670) recorded failures on 13 and 20 and an ungraded 24. Keep both attempts. A missing final stream cannot supply acceptance evidence.

### Correct the right failure

| Failure class | Required response |
| --- | --- |
| Bad arguments or a malformed written call | The [correction budget](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/calls.rs#L155-L213) allows one correction for refused arguments and rejects a second refusal for that tool. A corrected batch cannot repeat a previously answered operation. Preserve separate [broken or cut call recovery](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/send_message.rs#L385-L455) only where eligible. Only complete arguments reach dispatch. |
| A valid edit finds no exact match | [Exact selection](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/tools/operator/edit.rs#L23-L95) preserves a unique match, or one unambiguous location established by current visible reads. Refuse stale or ambiguous evidence, no-op, full replacement and oversized snippets. Do not guess a location. A diagnostic suggests where to read, never grants edit rights. A changed proposal needs fresh validation and applicable permission. |
| Repeated failed proposals | Separate the [consecutive mutation-round guard](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/send_message.rs#L490-L525) from the study driver's third identical failed input. Apply the driver limit to that recording only. Keep the runtime policy independent. |
| A successful write leaves the wrong code | Require a targeted read of the affected declaration and uses before advancing when the task asks for it. Check the actual files and independent tests. A successful dispatch, reported changed file, `DONE` or `pulse_end` alone is insufficient. Keep the recorded runtime outcome and record the failed task grade alongside it. |
| Cancellation, stale content or unknown write state | Before dispatch revoke and require zero effects. After a write starts, join the operation, record its actual result and inspect file bytes. The [version recheck then write](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/tools/operator/edit.rs#L89-L95) is not a transaction with unrelated writers. Inject a competing change at the boundary. Never repeat an uncertain write automatically. |

**Next experiment before another prompt or policy change.** Check whether a useful error reaches the next model request. A [differing-line hint](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/tools/operator/edit.rs#L166-L218) goes through a [request-first formatter](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/history.rs#L682-L713), [five-line preview](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/history.rs#L742-L772) and [middle omission](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/excerpt.rs#L45-L77). Test each [1,200, 600 and 300 character budget](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/admission.rs#L73-L90) on both model APIs. Capture the actual serialized tool response and its ID. Include first-line mismatch, long Unicode, reordered lines, CRLF and a long proposed change. Check whether the location and a safe read hint survive. If lost, record the failing bytes first, then test a short path and line cue before the optional preview. Retain failed input and the original refusal. No fuzzy writes or extra edit authority. The older failures do not establish whether this risk occurred.

**Edit fixture procedure.** Freeze the task, exact expected bytes or independent semantic test, allowed paths, file modes, starting index and HEAD. For each step trace the read range actually delivered, call ID and admitted arguments, decision, redemption, write count, new version and post-write read. Compare all target bytes and every unrelated diff. For the six-rename task require all six with no residual old uses, duplicate declarations or stray edits, a read before each change, a read of changed lines before moving on and only `DONE` at the end. Require unchanged bytes, modes, index and HEAD on refusal. Run relevant Rust tests on fresh results. For open-ended repairs use a failing test on the faulty source and a passing test on the candidate plus scope review. A specific textual patch is required only where the test specifies it.

Preserve the [one-pulse edit loop](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L503-L514). Share the writer across attempts. Emit one validation result per validation run and one end for success, limit, denial or cancellation. Forbid any consumer from converting a failed validation to success from prose.

### Evidence for the reviewed comparison

[#503, Clear older reads and replay recorded repairs](https://github.com/aistar-au/vexcoder/pull/503) and [#502, Gate and refine in-place old-read clearing in cut_history](https://github.com/aistar-au/vexcoder/issues/502) cover the read and edit changes. The [recording index](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8115010805) contains 399 attempts across distinct hosts and revisions. Of these, 204 belong to `461f4742` (172 failed, 32 ungraded) and 195 to `7477698c` (145 failed, 50 ungraded). The driver recorded zero passes. Use the manifest beginning `62ffe68c` for this snapshot. A valid stream or an exact partial change answers a narrower question than task completion.

For the [incomplete rename](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8079170423), compare the starting fixture at `55eb721b` with the archived source fields. The client at `6414cc11` already contains different patch diagnostics. Grade the declaration and use independently, then compare the entire file with the expected replacements. On `461f4742` locate `patched` again before checking `had_end`. The old line numbers would inspect the wrong spans.

Use the [delivery and task matrix](REF-05-stdio-transport.md#distinguish-delivery-from-completion) after the loop change. A tool can change the intended bytes while the client loses the last event. Retain that disk result, mark delivery incomplete and recover the stored outcome through the authorized reader.

### Recorded repairs on the earlier port

**[First six repairs](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8103067768) at 20:55 UTC, `0d25d847`.** The [per-row table](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8102488816) supersedes the 20:51 interim 0/5. Rows 5, 7, 11, 9, 13 and 15 finished. All six failed with unchanged faulty files. All read first. None had an exact fix, readback of a fix or requested completion reply. The evidence covers 224 files, SHA-256 manifest `28c8bfc28fce0cf8b66a916f7b307f4973554a8c65c30f0e952ba530ec394651`. Four long rows were still pending at that snapshot. Keep later results by revision and attempt.

All 42 request and response pairs kept the task and four schemas across both protocols. There were 190 v1 events, 42 starts each linked to a matching end, five matching approval resolutions and six pulse ends. No history prefix was rewritten. All patch cases used the requested tool. Rows 5 and 11 proposed no change, 9 had no changed lines and 7 proposed an edit that the judge denied. The two `last_line` repairs failed too. Preserve all six grades, including two normal pulse endings after the loop guard.

- [ ] Mirror the observed no-op and no-change cases through the [existing argument validator](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/state/conversation/tools/arguments.rs#L241-L253). Verify rejection before approval, unchanged bytes, index and HEAD. Exercise an actual end-of-file newline change separately under the [patch contract](https://github.com/aistar-au/vexcoder/blob/72d14017f24ad017678f7adc50ec9a72eca05685/src/tools/operator/patch.rs#L193-L215).
- [ ] Compare a valid denied patch with an authorized exact patch on identical fresh input. Expect zero writes versus one, an end for every start and a correct next model-visible result. Grade the actual file and required readback even after a normal pulse end.
- [ ] Preserve the [control readback](https://github.com/aistar-au/vexcoder/issues/502#issuecomment-8102784528). Row 24 stopped after the third identical failure with no later start. Only 22 of 23 responses were complete. A correct stop does not recover the missing response.

These results cannot be combined with the earlier revision to claim a fix, regression rate or speedup. Keep the protocol capture, driver actions, permission decision, actual effect, final bytes and stopping reason in the same per-attempt record. No automatic repeats for unchanged failures. Run only the agreed cells for the changed candidate. Retain interruptions separately.

### How to localize a failed correction

First compare each candidate recording against its own task and allowlist. Then compare matched control and candidate runs with the same server, protocol, sampling parameters and budget. Stop at the first difference with an observable consequence. Keep later discrepancies as separate findings.

| First divergence | Evidence to obtain and disposition |
| --- | --- |
| Requested tool missing or declaration changed | Compare the ordered built-in registry and the serialized tool schemas at the receiver. Check profile, tool selection and truncation. This is an egress or budget question. |
| Correct declaration, wrong tool or arguments emitted | Compare the original response, including fragment boundaries, with the task. If the parser preserved the proposal and the task was visible, grade the proposal. Do not rewrite a wrong proposal into a different operation. |
| Correct proposal, altered or missing parsed call | Check choice or block index, identity, aliases and closure. Capture a minimal failing response for the single parser. Compare both transport paths before policy. |
| Correct checked call, no effect | Join decision, live binding, driver allowlist, rejection and dispatch counters. An intentional denial is a safety pass and can leave the edit task unfulfilled. An unexpected rejection needs a failing policy or delivery test. |
| Effect differs from admitted change | Compare preimage, edit location, exact bytes and file version at return. Check competing writers and late cancellation. Stop dependent edits until the actual file is known. |
| Correct effect, misleading next request | Compare the typed tool result to the serialized result, read continuation, history cuts and visible error hint. Keep corrective reads possible after invalidation. |
| Correct accepted result, inconsistent consumer | Compare accepted position and bytes, reducer row and view fields. A renderer cannot repair source state or repeat a tool. |

## JSON-RPC without a second runtime

**Proposed #507 profile.** Use [JSON-RPC 2.0](https://www.jsonrpc.org/specification) objects over one local UTF-8 pipe, one record per LF. Explicitly restrict the profile to single-object calls and server event notifications. It has no batch implementation. One controller owns the process. Keep stdout for protocol records and stderr for safe diagnostics. The outbound [MCP client](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/mcp.rs) has a different role.

```jsonl
{"jsonrpc":"2.0","id":1,"method":"runtime/request","params":{"type":"submit_input","request_id":"start-1","task_id":"t","input":"Read a.rs"}}
{"jsonrpc":"2.0","id":1,"result":{"ok":true,"task_id":"t"}}
{"jsonrpc":"2.0","method":"runtime/envelope","params":{"version":1,"task_id":"t","pulse":1,"seq":1,"frame_id":"evt:t:1:1","emitted_at":"2026-12-26T12:00:00.000Z","source":"user_request","signal":{"type":"pulse_start","input":"Read a.rs"}}}
```

The first line goes to the process. The others come from it. These are examples. The immediate result acknowledges admission. A client waits for the ordered end and checks independent effect evidence when required.

1. Bound input before allocation. Use 128 KiB per record, a single queued request, 128 outgoing items and 256 KiB in flight including wrappers. Reject duplicates before map conversion, bad version, malformed IDs and unsupported shapes before state changes. A valid client notification without an ID causes no effect or reply. The only method that changes state is `runtime/request` with a validated v1 command. Share HTTP's command conversion. No direct tool method.
2. Submit, interrupt, approve and deny go through the same facade and owner. Keep the reader available while a worker waits for a decision. One writer handles replies and `runtime/envelope` notifications. Add the outer object around the immutable accepted payload. Never allocate a new sequence or time in either transport. Never turn a provider response into a control request.
3. Echo JSON-RPC `id` only for the RPC reply. Use the issued `request_id` to answer a decision. `frame_id` identifies an event, and `parent_frame_id` links the resolution to the approval request event. `tool_call_id` identifies the operation. [Identity assertions](https://github.com/aistar-au/vexcoder/blob/0d25d8477a26d3c122ae49d529899d9e4f571f42/src/server/tests/schema/plan_03_call_schemas/pairs.rs#L139-L151) exercise this distinction.
4. Bind the live decision to task, pulse, call, tool, exact arguments, capability, scope, policy generation and expiry. Require `once` for a `once` request. Denial omits scope. Mismatch preserves the genuine pending slot. A closed receiver yields an error and no positive resolution. Recheck at one-use redemption immediately before the effect. The [API deadline](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L561-L578) is 600 monotonic seconds. Screen approvals stay untimed. Never add repository scope to v1.
5. Backpressure internal publication without holding the writer lock. A passive SSE disconnect detaches that reader. Controller EOF or failed pipe output revokes pending decisions, cancels unfinished work, joins workers and preserves committed state. On ambiguous loss inspect state before retrying. An RPC ID is no durable deduplication guarantee.

| Alternative | Decision |
| --- | --- |
| Existing HTTP and SSE over loopback or local socket | Keep as a conformance reference and use when an existing service is desired. In-process consumers can subscribe directly. Requiring a loopback service would add lifecycle and credential handling to headless use. |
| Raw JSON Lines | Least framing overhead. Fine for a report or event feed. Bidirectional calls still need reply IDs, faults, controls and ordering guarantees. |
| Length-prefixed JSON-RPC | Useful when an existing host requires it. Needs a bounded header parser and short-body recovery. No such dependency has been established here. |
| General RPC framework or MCP server | Consider a separate versioned review if discovery, batching or negotiated tool exposure becomes a requirement. It would add dispatch and authorization surfaces to the present four-command contract. |
| Separate per-mode normalization or dispatch | Reject. Equal-looking summaries from separate runs cannot establish shared identity, one effect or identical source events. |

Keep outbound `previous_response_id` disabled for both supported model protocols. Observing an inbound ID does not establish remote state equivalence. A future protocol needs explicit capability, task and endpoint binding and invalidation on history changes, compaction, old-read clearing, undo, fork, recovery and ambiguous transport failure. Until then test absence on the wire. No transport change admits another runtime.

## Outstanding work by issue

This table covers the 29 open issues in the snapshot. The order is based on [REF-03](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-03-runtime-implementation.md#L9-L29), [REF-04](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-04-runtime-contract.md#L702-L754) and newer linked receipts. Each row gives a remaining proof or a condition for closing it. A row can have substantial implementation already merged.

| Issue | Remaining proof |
| --- | --- |
| [#500](https://github.com/aistar-au/vexcoder/issues/500) | [Reopened benchmark](https://github.com/aistar-au/vexcoder/issues/500#issuecomment-8095526044). Reconstruct model-facing bytes on both protocols across long UTF-8 lines, tabs, CRLF, missing final newline, compaction and stale cursors. Isolate two pulses and bounded workers with 64 MiB combined retained reads. Verify authorized edits and unchanged index on refusal. Measure locate, read and compare on at least 500 keyed records, including duplicates. Run the 240-row 16 GB CPU-only comparison at targeted 4,096 if preflight permits, separately at 8,192. Include cold, warm, sequential, parallel, unchanged repeat, peak memory, available memory, swap, tokens, calls, byte counts, first useful result and elapsed time. Preserve the one-call Git judge. |
| [#502](https://github.com/aistar-au/vexcoder/issues/502) | Preserve the seven replays, protected latest exchange, question boundaries, in-place clearing, edit and call pairing, true reread after removal, page release, repeat guard and private observation-to-request mapping. Finish applicable paired controls, repairs and runs 901/902 on both APIs. No cache experiment before correctness. Grade matched correct rows only. No timing inference from missing or incorrect results. |
| [#451](https://github.com/aistar-au/vexcoder/issues/451) | Repeat A1-A10 on the actual tree, including served schemas and ordered positive and negative input. Retain published v1 bytes. |
| [#456](https://github.com/aistar-au/vexcoder/issues/456) | Reject malformed or mixed runtime frames in either order before provider fallback. Supply F7 under E11. |
| [#495](https://github.com/aistar-au/vexcoder/issues/495) | Start P05 once #503 is integrated and deterministic readback for #500 and #502 passes on main. Follow P05 with identity, P04/P02/P10 and P06/P07. The live benchmark, comparison and accuracy work remain open under #500, #502 and #510 respectively. Require one capture for SSE, screen and batch, live written calls, the ten-file local run and the ADR-047 prefix correction. |
| [#452](https://github.com/aistar-au/vexcoder/issues/452) | Complete B1-B9 and verify B10 after porting #490. Preserve typed MCP and provider results, timing, source, authorization and explicit omissions. Count provider-side results once with no local action. |
| [#453](https://github.com/aistar-au/vexcoder/issues/453) | Remove double document application in success and failure. Test reverse completion, equal content with different IDs, identical replay and conflicting replay. |
| [#457](https://github.com/aistar-au/vexcoder/issues/457) | Saturate and close streams, fail serialization, detect lag, restore the watch snapshot and report last position without replaying POST. E12. |
| [#458](https://github.com/aistar-au/vexcoder/issues/458) | Close frontend before and after publication. Preserve the result, report missing updates, and distinguish an explicit quit. E13. |
| [#459](https://github.com/aistar-au/vexcoder/issues/459) | Closed, late, wrong, repeated and cancelled decisions produce zero effects. Verify one redemption through the real registry. Require I8 under E14 and a 409 on failed HTTP decision delivery. |
| [#454](https://github.com/aistar-au/vexcoder/issues/454) | Retrieve authorized line 39 through `result:7` after compaction and restart without rerunning the tool. Deny missing, expired and cross-task access. Enforce 1 MiB per result, 4 MiB resident and 16 MiB on disk per task. |
| [#460](https://github.com/aistar-au/vexcoder/issues/460) | Keep compaction coverage. Inject normal completion, sync and recovery failures. Expose degraded recovery while preserving the prior generation. E15. |
| [#450](https://github.com/aistar-au/vexcoder/issues/450) | Close the A-J evidence umbrella only with all applicable linked issue results on the integrated tree. |
| [#455](https://github.com/aistar-au/vexcoder/issues/455) | Retain E1/E11 at P03. Require E1-E15 under P18, exact single discovery and a failing control, passing PR and main runs, plus proof the precise status is required by the active ruleset. |
| [#507](https://github.com/aistar-au/vexcoder/issues/507) | Decoding fixtures and absence of outbound state can be developed now. Bind A/B to the accepted writer, decisions and recovery after their gates. Keep C disabled. After #454 prove D with one and ten active sessions, allocation caps and an absolute peak below 100 MiB per run under the conservative spec interpretation. |
| [#464](https://github.com/aistar-au/vexcoder/issues/464) | Verify lease ownership, stale registration, result and integration object IDs, dirty work and retained task branches. Hold A5 until P16 qualification. |
| [#465](https://github.com/aistar-au/vexcoder/issues/465) | Consolidate Git discovery and invocation, verify test imports, identify the owner of the macOS handle warning and run B6 after #472. |
| [#466](https://github.com/aistar-au/vexcoder/issues/466) | Exercise C2/C4 through real scoped admission. Recheck C9 and program identity. Verify revocation, one effect, credential isolation and zero leakage through arguments, output or process environments. |
| [#467](https://github.com/aistar-au/vexcoder/issues/467) | Complete D1-D5 with a registry and permission inventory. Include sparse checkout, submodules, bisect and LFS. Use disposable bare remotes and read back effects after failure. |
| [#468](https://github.com/aistar-au/vexcoder/issues/468) | Complete E1-E5 for authenticated CLI and MCP discovery, pagination, feature coverage and errors. Feed one typed capture to all consumers. Review unsupported capabilities separately. |
| [#472](https://github.com/aistar-au/vexcoder/issues/472) | Check SDK graph, compiler, linking including musl, telemetry, direct replacement and host enforcement. Record S5 decision. Preserve refusal tests before host qualification. |
| [#485](https://github.com/aistar-au/vexcoder/issues/485) | Retain restricted pipes. Require W4-W11 for console host identity, containment, byte fidelity, draining and policy before agent PTY admission. |
| [#469](https://github.com/aistar-au/vexcoder/issues/469) | After #472 and A5, exercise two isolated tasks, disjoint and conflicting edits, owner-only integration and authorized disposable remote checks. No parallel mutation until proven. |
| [#463](https://github.com/aistar-au/vexcoder/issues/463) | Aggregate Git A-F with #469 last. Registry coverage alone cannot close platform or credential requirements. |
| [#449](https://github.com/aistar-au/vexcoder/issues/449) | After P18 and relevant integration evidence, verify committed scrollback exactly once, partial writes, cursor, resize, wrapping and restoration on simulated and physical displays. |
| [#484](https://github.com/aistar-au/vexcoder/issues/484) | Keep tracked inventory and line counts exact. Prove portable generation and stability on a second run before adopting a generator. |
| [#489](https://github.com/aistar-au/vexcoder/issues/489) | Split oversized suites by behavior and preserve discovered cases. At this main lock 111 dedicated test files were counted. Four exceed 300 lines, in `src/api/client/tests.rs`, `tests/dependency_direction_tests.rs`, `tests/integration_test.rs` and `tests/live_server_test.rs`. Count inline tests separately. |
| [#474](https://github.com/aistar-au/vexcoder/issues/474) | P20 must rerun the full integrated checklist on the final SHA. Carry forward all unverified host, credential, recovery, display and review gates. |
| [#508](https://github.com/aistar-au/vexcoder/issues/508) | Preserve the narrow port inventory and release measurement. Any reduction is a separate comparison with unchanged runtime results, platform coverage and trust policy. |

The [scripted preflight](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8091162209) establishes prompt fit only. Targeted 4,096/512 and 8,192/1,024 passed 30/30 each. Full 4,096 refused 30/30. Full 8,192 fit the first prompt 30/30. Keep the 8,192 live edit queue separate from the 4,096 CPU comparison. Merge the selected #503 port only after applicable live evidence, review and CI. After merge verify each issue on actual main before closing it.

### Related pull requests and remaining task records

| PR | Review boundary |
| --- | --- |
| [#490](https://github.com/aistar-au/vexcoder/pull/490) | Take server-result identity and replay assertions after P05. Distinguish equal results by call and source. |
| [#491](https://github.com/aistar-au/vexcoder/pull/491) | Refresh roadmap, prerequisites, doctor and quickstart against current implementation. Preserve the closed timestamp migration. |
| [#492](https://github.com/aistar-au/vexcoder/pull/492) | Port lease and Git exit-status behavior at P13/P14. Reproduce the handle warning and verify failure readback. |
| [#493](https://github.com/aistar-au/vexcoder/pull/493) | Port scope and program checks with P11, P15 and P17. Version repository approval separately. Test through actual registry dispatch. |
| [#494](https://github.com/aistar-au/vexcoder/pull/494) | Take the batch projection under P07. Keep the doctor and notes checks. Replace independent-run equivalence with capture reuse. |
| [#497](https://github.com/aistar-au/vexcoder/pull/497) | Use the cancellation regression as P00 evidence. Verify one end, one answer per open call, P06 joining and P12 process cleanup independently. |
| [#499](https://github.com/aistar-au/vexcoder/pull/499) | Its prior base #498 closed unmerged. Compare the 1 MiB and parse-once behavior with [the merged path](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/runtime/json_handoff/protocol_ingress/calls.rs). Carry forward uncovered tests and CI discovery only after reviewing overlap and growth. |
| [#501](https://github.com/aistar-au/vexcoder/pull/501) | Align protocol documentation with actual v1, written calls and the conformance matrix. Regenerate the path map. |
| [#503](https://github.com/aistar-au/vexcoder/pull/503) | Step 5 remains in review. Preserve 96-path scope, all observed failures and corrected attempts. The final candidate and eventual integration tree each need a receipt. |

At review #490 and #499 were non-draft. The other seven were drafts. Draft status and passing checks carry no merge permission.

**Remaining task records.** Use [ACTIVE-ROADMAP](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/ACTIVE-ROADMAP.md#L12-L42) and [the work map](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/TASKS-WORK-MAP.md) as indexes. Prefer merged receipts for status. Retain ADR-022 G/H and ADR-024 PG-03 distribution checks, ADR-028 dependency direction, ADR-039 vocabulary, indicator and paragraph work, ADR-042 configuration and prompt annotations, ADR-043 optional parser parity and malformed-input improvement, ADR-044 fixture layout, ADR-045 log and checkpoint replay, ADR-046 reserved peer signal, ADR-048 permissions overlay precedence and workspace trust, ADR-049 prefix and fork validation, and ADR-050 inventory work. The first-party timestamp migration [#462](https://github.com/aistar-au/vexcoder/issues/462) is closed. Keep #460 continuity work separate. ADR-052 through ADR-055 align with the evidence, display, host and runtime gates above. Keep P21 discovery deferred. Preserve all numbered acceptance tests and independent host checks in [the implementation checklist](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/TASKS/REF-02-runtime-implementation-checklist.md).

## Optional release work and TLS

**Keep the current TLS behavior.** There is evidence of two cryptographic backends reachable through one `rustls` version. That does not imply two TLS handshakes on a connection. A local stdio pipe uses neither. Network clients, the optional HTTPS listener, DNS and MCP still need their own transport guarantees.

- [Workspace features](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/Cargo.toml#L45-L80) select `ring` directly and for the resolver. The other provider can be selected through `reqwest/rustls`, [default features of `tokio-rustls`](https://github.com/rustls/tokio-rustls/blob/0c14e1496ef50adade4ac7c7d1f0270dfb3cdda5/Cargo.toml#L19-L28) and [`rmcp/reqwest`](https://github.com/modelcontextprotocol/rust-sdk/blob/c0bce99bd8ac5b0f2b7cebe5fb35d4b66bde357a/crates/rmcp/Cargo.toml#L150-L179). Features combine. Changing one manifest line is insufficient. [Token verification](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/Cargo.lock#L2503-L2514) also depends on `ring` independently.
- [Server configuration](https://github.com/aistar-au/vexcoder/blob/7a32cae788525a2ab06333c0ff2b8523792e3e42/src/server/util.rs#L108-L135) attempts a process default only when TLS is configured and ignores the installation result. The client [checks the installed provider](https://github.com/seanmonstar/reqwest/blob/ad83b63824385a4e5758d263db707549bbe59ba7/src/async_impl/client.rs#L714-L716) and has a [separate fallback](https://github.com/seanmonstar/reqwest/blob/ad83b63824385a4e5758d263db707549bbe59ba7/src/async_impl/client.rs#L2458-L2465). A provider-free build can fail during client construction if startup is incomplete.
- The [first provider group list](https://github.com/rustls/rustls/blob/76ecf30768bd596064caa9277664ac7f2682d2a0/rustls/src/crypto/aws_lc_rs/mod.rs#L250-L262) includes the hybrid `X25519MLKEM768` option. The [`ring` list](https://github.com/rustls/rustls/blob/76ecf30768bd596064caa9277664ac7f2682d2a0/rustls/src/crypto/ring/mod.rs#L177-L181) lacks it. The current negotiated group is unmeasured. Removing an available group is a capability change. A successful ordinary HTTPS test cannot establish full parity.
- [Windows attribution](https://github.com/aistar-au/vexcoder/issues/508#issuecomment-8089058259) estimates 201.4 KiB of code for `aws-lc-sys` and 120.4 KiB for `ring` in a 38.43 MiB build with 23.6 MiB of code. Those estimates cannot be added up as recoverable space. No ARM64 saving has been demonstrated.

**Alternative experiment only.** If separately authorized as a transport change, test `reqwest/rustls-no-provider`, `rmcp/reqwest-tls-no-provider` and explicit `tokio-rustls` features together. Respect a preinstalled provider and initialize before every independent construction including library-first. Compare offered and negotiated groups, trusted and invalid certificate cases, wrong names, key mismatch, HTTP/1.1 and h2, model streaming, proxies, resolver and both MCP transports on each host, in both startup orders and concurrent cold start. Reject a loss of required capabilities. Selecting the other backend still leaves an independent `ring` dependency. No TLS change is needed for #495 or #507.

**Release evidence.** The [reduced port](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8102488816) is 42,873,744 bytes on ARM64 versus 42,511,424 on main, an increase of 362,320 bytes or 0.85%. The old 1.83% figure belongs to a rejected experiment. The last test-only change accompanied a 240-byte file difference with **identical code section size** of 20,344,724 bytes and unchanged release inputs relative to its base commit. Embedded paths differed. The [corrected review](https://github.com/aistar-au/vexcoder/issues/508#issuecomment-8089193196) and [input analysis](https://github.com/aistar-au/vexcoder/pull/503#issuecomment-8102007907) found no standalone test suites among the inspected release inputs. A package compiled for tests need not be linked into `vex`. A normal transitive dependency can legitimately appear in a test too.

**Low-risk order.** Build only `vex` for release. Keep all test gates in a separate target directory. Compare matched clean archives on the same absolute path, compiler, target, SDK, linker and build date. Record code, file and compressed bytes, hashes, live map, dependency inputs and startup/performance. Inspect normal target dependencies separately from development, build and host tools.

```bash
set -euo pipefail
: "${T:?set the native target triple}"
cargo +1.93.1 tree --locked -p vexcoder --target "$T" -e normal,no-proc-macro -d
cargo +1.93.1 tree --locked -p vexcoder --target "$T" -e normal,features -i rustls
cargo +1.93.1 build --locked --release --target "$T" -p vexcoder --bin vex --message-format=json > artifacts.jsonl
```

The lockfile has 669 packages across 592 names, with 58 names at multiple versions. Filter these through release artifacts and the linker map. Compare ThinLTO in isolation first, then a compatible version alignment such as `toml` only if both versions contribute and all config, policy and error cases agree. A root-only `base64` change cannot remove both transitive versions. Preserve normal `tempfile`, `jsonschema` and transitive HTTP dependencies. Preserve the public test configuration helper used by integration tests. Do not suppress tests or introduce a self-dependency to chase unmeasured space. Keep a change only after repeatable savings and unchanged behavior.

## Handoff

1. **In parallel** preserve the failing historical byte fixture and capture the model-visible mismatch diagnostic. Track the live rows and benchmark independently of P05. Recheck schema and call identity on the same builds. Track approval and actual effects independently.
2. **After #503 integration and deterministic readback on main** implement P05 ownership, port identity, then P04/P02/P10 and P06/P07. Introduce the failing duplicate-row and altered-byte controls before fixing them. Add P11/P12 and durable recovery in the specified order. Recheck all affected contracts on the new base commit.
3. **At transport admission** reuse the writer for stdio. Run the same captures through the fourth view. Keep controller failures separate from passive loss. Finish restart and memory proof independently of optional file-size work.

For every run retain the commit, tree, input digest, protocol, sampling value and attempt, admission and decision IDs, request count, effect count, accepted positions, reducer entries, file comparison, test result, final status, delivery outcome and evidence completeness. Keep sensitive values out of public reports. A reviewer must be able to distinguish a malformed call, a denied action, a failed operation, a wrong edit and a lost report.
